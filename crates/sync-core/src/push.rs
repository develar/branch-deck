//! The push of virtual branches, forced and leased on the remote heads the user saw (`push_lease.rs`): the intent
//! `Push` of the engine and the push of a start (`operations::push`, `operations::land_execute`), and `brd push`, each
//! freezing its commits and leases (`PreparedPush::leased`) and sending them through one leased push (`PreparedPush::push_leased`).
//! A stack goes in one atomic `git push`, all of it or nothing; a remote that moved meanwhile is fetched and reported,
//! never overwritten blindly: the push goes again over what it has now, once, only when nothing of it is lost
//! (`RemoteStatusUpdate::pushes_again`, `PreparedPush::over_moved`, which `operations::push::send` runs for the
//! app and `brd push` alike). The stack branch of a whole stack (`{prefix}/stack/<root>`) goes the same way. A remote
//! that fails for a moment (`transient_refusal`: a mirror of the remote failed, a ref lock failed) gets the same push
//! again after a wait (`PUSH_RETRY_WAITS`), only while every lease is proven to hold.

use crate::push_lease::{LeaseSource, PushOptions, PushRef, PushedRefStatus, fetch_remote_branches, push_refs};
use crate::push_size::{PushTooLarge, check_push_size};
use crate::remote_status::{AncestorCommits, StackParent, StatusBranch, compute_remote_statuses};
use crate::transfer_progress::TransferProgress;
use anyhow::{Context, Result};
use domain_types::RemoteStatusUpdate;
use domain_types::stack::BlockReason;
use git_executor::git_command_executor::GitCommandExecutor;
use git_ops::pushed_tracking::{PushedTracking, catch_up_pushed_tracking};
use git_ops::revs::ref_tips;
use std::collections::{BTreeMap, HashMap};
use std::time::Duration;
use tracing::{info, instrument, warn};

/// The remote the pushes of the virtual branches go to: the remote-tracking refs `refs/remotes/origin/<full name>` they
/// move are the ones a session replaces in its sync inputs
pub const PUSH_REMOTE: &str = "origin";

/// The waits before a push goes again after the remote failed for a moment (`transient_refusal`): three more attempts
/// at most, about 50 s in all
pub const PUSH_RETRY_WAITS: [Duration; 3] = [Duration::from_secs(5), Duration::from_secs(15), Duration::from_secs(30)];

/// The words of a remote that failed for a moment, lower case: a mirror of the remote failed to take or to fetch the
/// push (`Failed to update mirror repository …`, `Error fetching mirror repository …`), or the remote failed to lock a
/// ref (`LOCK_FAILURE`)
const TRANSIENT_WORDS: [&str; 4] = [
  "failed to update mirror repository",
  "error fetching mirror repository",
  "fetch did not succeed",
  "lock_failure",
];

/// The words of a refusal that a second attempt does not change, lower case: the push is too large
const PERMANENT_WORDS: [&str; 3] = ["too large", "pack exceeds", "exceeds maximum"];

/// Whether `said`, what git and the remote said of a refused or failed push, names a failure of the remote that goes
/// away: a mirror of the remote or a ref lock failed. A hook, a protected branch or a pack too large is not transient
#[must_use]
pub fn transient_refusal(said: &str) -> bool {
  let said = said.to_lowercase();
  TRANSIENT_WORDS.iter().any(|words| said.contains(words)) && !PERMANENT_WORDS.iter().any(|words| said.contains(words))
}

/// Why the last sync did not build a branch (`SyncReport::not_built`), in words
pub const fn not_built_reason(reason: BlockReason) -> &'static str {
  match reason {
    BlockReason::Problem => "a stack problem",
    BlockReason::Conflict => "a merge conflict",
    BlockReason::Error => "a sync error",
    BlockReason::Blocked => "its parent is not built",
  }
}

/// The refusal of the push of a branch the last sync did not build: `{name} is not synced (…)`, as `brd push` says it
pub fn not_synced_refusal(name: &str, reason: BlockReason) -> String {
  format!("{name} is not synced ({})", not_built_reason(reason))
}

/// A push whose commits and leases are fixed under the repository lock (`PreparedPush::leased`, by the engine on the
/// frozen tips, which `brd push` runs too): each ref goes as the commit it was at then
/// (`<commit>:refs/heads/<name>`), leased on the remote head the user saw, so a branch that moves before the push changes
/// nothing of what goes. Its network part is `push`, its push again over a moved remote `over_moved`
/// (`operations::push::send` runs both)
#[derive(Debug, Clone)]
pub struct PreparedPush {
  repository_path: String,
  baseline: String,
  /// `branchdeck.pushSizeLimit` as the push was prepared; `None` for no check
  size_limit: Option<u64>,
  remote: String,
  options: PushOptions,
  branches: Vec<LeasedBranch>,
  /// The waits before the push goes again after the remote failed for a moment (`PUSH_RETRY_WAITS`)
  retry_waits: Vec<Duration>,
}

impl PreparedPush {
  /// The push of `branches` (parents first, the stack branches of whole stacks after them) whose commits and leases the
  /// caller fixed itself under the repository lock (the engine, `brd push` on the tips of the sync it ran under it): to
  /// `target.remote` with `options`
  #[must_use]
  pub fn leased(target: &PushTarget<'_>, branches: Vec<LeasedBranch>, options: PushOptions) -> Self {
    Self {
      repository_path: target.repository_path.to_string(),
      baseline: target.baseline.to_string(),
      size_limit: target.size_limit,
      remote: target.remote.to_string(),
      options,
      branches,
      retry_waits: PUSH_RETRY_WAITS.to_vec(),
    }
  }

  /// The push with other waits before it goes again after the remote failed for a moment: a test waits none
  #[must_use]
  pub fn with_retry_waits(mut self, retry_waits: Vec<Duration>) -> Self {
    self.retry_waits = retry_waits;
    self
  }

  /// The refs of the push, parents first, as they go
  #[must_use]
  pub fn branches(&self) -> &[LeasedBranch] {
    &self.branches
  }

  fn target(&self) -> PushTarget<'_> {
    PushTarget {
      repository_path: &self.repository_path,
      remote: &self.remote,
      baseline: &self.baseline,
      size_limit: self.size_limit,
    }
  }

  /// The network part of every push: one `git push --porcelain --progress` of the prepared commits, `--atomic` for more
  /// than one ref
  ///
  /// # Errors
  /// What git failed with
  #[instrument(skip_all, fields(repository_path = %self.repository_path, branches = self.branches.len()))]
  pub fn push_leased(&self, git_executor: &GitCommandExecutor, on_progress: &mut dyn FnMut(TransferProgress)) -> Result<LeasedPush> {
    send_leased(git_executor, &self.target(), &self.branches, self.options, &self.retry_waits, on_progress)
  }

  /// The push again over what the remote has now, after `refused` (the answer of this push) found remote branches
  /// moved since the status the user saw: the same commits, every ref leased on the head fetched after the refusal,
  /// when the remote of each one that moved has no commits its branch lacks and the branch has work for it
  /// (`RemoteStatusUpdate::pushes_again`); `None` for a push that went, or when a moved remote has someone's
  /// commits or the branch as it is, which the answer tells instead
  #[must_use]
  pub fn over_moved(&self, refused: &LeasedPush) -> Option<Self> {
    let LeasedPush::RemoteMoved { moved, remote_statuses } = refused else {
      return None;
    };
    if remote_statuses.len() != self.branches.len() || !moved.iter().all(|index| remote_statuses.get(*index).is_some_and(RemoteStatusUpdate::pushes_again)) {
      return None;
    }
    let branches = self
      .branches
      .iter()
      .zip(remote_statuses)
      .map(|(branch, status)| LeasedBranch {
        push: PushRef {
          lease: status.remote_tip.clone(),
          source: if status.remote_tip.is_some() { LeaseSource::Expected } else { LeaseSource::Absent },
          ..branch.push.clone()
        },
        ..branch.clone()
      })
      .collect();
    Some(Self { branches, ..self.clone() })
  }

  /// The remote statuses of the pushed branches now, in their order
  ///
  /// # Errors
  /// What git failed with
  pub fn statuses(&self, git_executor: &GitCommandExecutor) -> Result<Vec<RemoteStatusUpdate>> {
    leased_statuses(git_executor, &self.target(), &self.branches).context("Failed to compute remote status")
  }
}

/// A branch of a leased push (`push_leased`): its push, and what its remote status is computed from
#[derive(Debug, Clone)]
pub struct LeasedBranch {
  /// The virtual branch name ("auth")
  pub name: String,
  pub push: PushRef,
  /// `{prefix}/virtual/<parent>` of a stacked branch: the commits up to it are the parent's, not the branch's
  pub parent_ref: Option<String>,
  /// The branch's author (`GroupedBranchInfo::my_email`): its remote status after the push counts that author's
  /// commits as the user's, as a sync does; `None` counts none
  pub my_email: Option<String>,
}

/// Where a leased push goes, and what the remote statuses after it compare with
#[derive(Debug, Clone, Copy)]
pub struct PushTarget<'a> {
  pub repository_path: &'a str,
  pub remote: &'a str,
  /// The baseline of the remote statuses ("origin/master")
  pub baseline: &'a str,
  /// The bytes the push may add (`branchdeck.pushSizeLimit`, `ConfigSnapshot::push_size_limit`); `None` for no check
  pub size_limit: Option<u64>,
}

/// What a leased push did
#[derive(Debug)]
pub enum LeasedPush {
  /// The remote took every branch (a dry run: would take them); remote ref -> its report
  Pushed(HashMap<String, PushedRefStatus>),
  /// The remote branches at `moved` (indexes into the branches, parents first) were not where their leases expected
  /// them, so nothing was pushed. Every branch was fetched; `remote_statuses` say what the remote has now, in the order
  /// of the branches
  RemoteMoved { moved: Vec<usize>, remote_statuses: Vec<RemoteStatusUpdate> },
  /// Every lease held, yet the remote refused the push (a hook, a protected branch, a pack too large, or a failure of
  /// the remote that stayed through every attempt, `transient_refusal`): nothing was pushed. `summary` is what git said
  /// of each refused ref and what the remote said why, for an error message
  Refused { summary: String },
  /// A dry run the remote would refuse: nothing is fetched on a dry run, so which lease failed is not known
  WouldReject,
  /// The files the push adds exceed `PushTarget::size_limit`: it did not talk to the remote, a dry run neither
  TooLarge(PushTooLarge),
}

/// The remote-tracking refs of a push that went, as git's push should have left them: one `for-each-ref`, and only when
/// git left one at the head the push replaced (another git held its lock as the push ended) one `update-ref` that
/// moves it to the pushed head (`git_ops::pushed_tracking`)
fn catch_up_tracking(git_executor: &GitCommandExecutor, target: &PushTarget<'_>, branches: &[LeasedBranch]) -> Result<()> {
  let tracking_refs: Vec<String> = branches.iter().map(|branch| format!("refs/remotes/{}/{}", target.remote, branch.push.full_name)).collect();
  let patterns: Vec<&str> = tracking_refs.iter().map(String::as_str).collect();
  let mut tips = ref_tips(git_executor, target.repository_path, &patterns)?;
  let now: BTreeMap<String, Option<String>> = tracking_refs.iter().map(|name| (name.clone(), tips.remove(name))).collect();
  let pushed: Vec<PushedTracking<'_>> = branches
    .iter()
    .zip(&tracking_refs)
    .map(|(branch, tracking_ref)| PushedTracking {
      tracking_ref,
      replaced: branch.push.lease.as_deref(),
      pushed: &branch.push.tip,
    })
    .collect();
  catch_up_pushed_tracking(git_executor, target.repository_path, &pushed, &now);
  Ok(())
}

/// The one leased push of the app and of `brd push`: first the size check of the files the push adds
/// (`check_push_size`, under `target.size_limit`), then the push of every branch (`push_once`). When the remote failed
/// for a moment (`transient_refusal`) and every lease is proven to hold, the same push goes again after the next wait
/// of `retry_waits`, which `on_progress` tells. A refusal with the leases fetched and held is that proof; a push that
/// failed (an error of git) fetches the branches first and goes again only when no remote branch moved. A dry run
/// never goes again: it fetches nothing.
#[instrument(skip(git_executor, branches, retry_waits, on_progress), fields(remote = %target.remote, branches = branches.len()))]
fn send_leased(
  git_executor: &GitCommandExecutor,
  target: &PushTarget<'_>,
  branches: &[LeasedBranch],
  options: PushOptions,
  retry_waits: &[Duration],
  on_progress: &mut dyn FnMut(TransferProgress),
) -> Result<LeasedPush> {
  if let Some(limit) = target.size_limit {
    let tips: Vec<&str> = branches.iter().map(|branch| branch.push.tip.as_str()).collect();
    if let Some(too_large) = check_push_size(git_executor, target.repository_path, &tips, target.remote, limit)? {
      return Ok(LeasedPush::TooLarge(too_large));
    }
  }
  let mut waits = retry_waits.iter().enumerate();
  loop {
    let answer = push_once(git_executor, target, branches, options, &mut |progress| on_progress(progress));
    let transient = match &answer {
      Ok(LeasedPush::Refused { summary }) => transient_refusal(summary).then(|| summary.clone()),
      Err(error) if !options.dry_run => {
        let said = format!("{error:#}");
        (transient_refusal(&said) && leases_hold(git_executor, target, branches)).then_some(said)
      }
      _ => None,
    };
    let (Some(said), Some((index, wait))) = (transient, waits.next()) else {
      return answer;
    };
    let attempt = index + 2;
    info!(attempt, wait_seconds = wait.as_secs(), said = %said, "the remote failed for a moment and every lease holds: the push goes again");
    on_progress(TransferProgress {
      percent: 0,
      transferred: None,
      speed: None,
      line: format!(
        "The remote failed for a moment; push attempt {attempt} of {} in {} s…",
        retry_waits.len() + 1,
        wait.as_secs()
      ),
    });
    std::thread::sleep(*wait);
  }
}

/// Whether every remote branch of the push is still at its lease, after a push that failed: the branches are fetched
/// (`fetch_remote_branches`) and their remote heads compared with the leases. A fetch that fails proves nothing: `false`
fn leases_hold(git_executor: &GitCommandExecutor, target: &PushTarget<'_>, branches: &[LeasedBranch]) -> bool {
  match moved_branches(git_executor, target, branches) {
    Ok((moved, _)) => moved.is_empty(),
    Err(error) => {
      warn!(error = %format!("{error:#}"), "the push failed and the fetch of its branches too: it does not go again");
      false
    }
  }
}

/// The branches whose remote head is not their lease, indexes into `branches`, after one fetch of every branch
/// (`fetch_remote_branches`), and the remote statuses of every branch after it, in their order
fn moved_branches(git_executor: &GitCommandExecutor, target: &PushTarget<'_>, branches: &[LeasedBranch]) -> Result<(Vec<usize>, Vec<RemoteStatusUpdate>)> {
  let full_names: Vec<String> = branches.iter().map(|branch| branch.push.full_name.clone()).collect();
  fetch_remote_branches(git_executor, target.repository_path, target.remote, &full_names)
    .context("The remote rejected the push, and fetching the branches to show what it has failed. Nothing was pushed")?;
  let remote_statuses = leased_statuses(git_executor, target, branches).context("Failed to compute remote status")?;
  let moved: Vec<usize> = branches
    .iter()
    .zip(&remote_statuses)
    .enumerate()
    .filter(|(_, (branch, status))| status.remote_tip != branch.push.lease)
    .map(|(index, _)| index)
    .collect();
  Ok((moved, remote_statuses))
}

/// One attempt of the leased push: one `git push --porcelain` of every branch to `target.remote`, each with its lease
/// (`push_refs`), `--atomic` for a stack, so the remote takes all of them or none. A refused push fetches every branch
/// (`moved_branches`, not on a dry run) and compares the fetched heads with the leases: the branches whose remote moved
/// are named, with the remote statuses after the fetch; when none moved, the remote refused for another reason. A push
/// that went checks its remote-tracking refs (`catch_up_tracking`).
fn push_once(
  git_executor: &GitCommandExecutor,
  target: &PushTarget<'_>,
  branches: &[LeasedBranch],
  options: PushOptions,
  on_progress: &mut dyn FnMut(TransferProgress),
) -> Result<LeasedPush> {
  let refs: Vec<PushRef> = branches.iter().map(|branch| branch.push.clone()).collect();
  // the remote policy keeps the user's credential helpers but never prompts: the push must not block on input
  let report = push_refs(git_executor, target.repository_path, target.remote, &refs, options, Some(on_progress))?;
  let report_of = |branch: &LeasedBranch| report.refs.get(&format!("refs/heads/{}", branch.push.full_name));
  let refused: Vec<&LeasedBranch> = branches.iter().filter(|branch| report_of(branch).is_none_or(|report| !report.accepted())).collect();
  if refused.is_empty() {
    if !options.dry_run {
      catch_up_tracking(git_executor, target, branches)?;
    }
    return Ok(LeasedPush::Pushed(report.refs));
  }
  if options.dry_run {
    return Ok(LeasedPush::WouldReject);
  }

  let (moved, remote_statuses) = moved_branches(git_executor, target, branches)?;
  if moved.is_empty() {
    // the leases held: the remote refused the push for another reason, e.g. a hook, a protected branch or a pack too
    // large for it; the report of a ref only names the kind, what the remote said names the reason. The refs of one
    // report are named together: an atomic push refused by a mirror reports every ref with the same words
    let mut by_report: Vec<(&str, Vec<&str>)> = Vec::new();
    for branch in &refused {
      let said = report_of(branch).map_or("no report", |report| report.summary.as_str());
      match by_report.iter_mut().find(|(report, _)| *report == said) {
        Some((_, names)) => names.push(&branch.push.full_name),
        None => by_report.push((said, vec![&branch.push.full_name])),
      }
    }
    let mut summary = by_report.iter().map(|(said, names)| format!("{} {said}", names.join(", "))).collect::<Vec<_>>().join("; ");
    if !report.messages.is_empty() {
      warn!(messages = ?report.messages, "the remote refused the push");
      summary = format!("{summary}. {}", report.messages.join(" · "));
    }
    return Ok(LeasedPush::Refused { summary });
  }
  info!(moved = ?moved.iter().map(|index| &branches[*index].name).collect::<Vec<_>>(), "a remote branch moved, nothing pushed");
  Ok(LeasedPush::RemoteMoved { moved, remote_statuses })
}

/// The remote statuses of the branches of a push, in their order (`compute_remote_statuses`); outside the sync the
/// parent's ref is its current head
fn leased_statuses(git_executor: &GitCommandExecutor, target: &PushTarget<'_>, branches: &[LeasedBranch]) -> Result<Vec<RemoteStatusUpdate>> {
  let statuses: Vec<StatusBranch> = branches
    .iter()
    .map(|branch| StatusBranch {
      local_ref: &branch.push.full_name,
      branch_name: &branch.name,
      parent: branch.parent_ref.as_deref().map(|base| StackParent {
        base,
        ancestors: AncestorCommits::ReadWhenNeeded,
      }),
      my_email: branch.my_email.as_deref(),
    })
    .collect();
  compute_remote_statuses(git_executor, target.repository_path, target.remote, &statuses, target.baseline)
}
