//! Update Project: bring the checked out branch onto its upstream, as `git pull --rebase` would, without touching
//! unrelated local changes (docs/design/git-operations.md, "Update project"). The local commits are replayed in memory
//! with `git replay`, a dry run on a copy of the index proves the working tree can follow, and only then does the branch
//! move; the files follow through `worktree_update`, the one exemption from "never write the working tree". This module
//! is the only caller of `worktree_update`: the update (`apply_update`), the pick of another worktree's commits
//! (`pick::apply_pick`, a branch or a detached HEAD), the unapply and the reapply of a virtual branch (`unapply`,
//! `reapply`) and their undo (`apply_update_undo`, `apply_move_undo_with`).

use crate::commit_signing::{Signing, sign_range};
use crate::commit_utils::{blob_id, file_blob_id};
use crate::commit_writer::{WrittenCommits, current_committer, write_notes_to_refs};
use crate::crlf::conversions;
use crate::index_lock::{INDEX_LOCK_WAIT, IndexLock, IndexLocked};
use crate::landed_by_pull_request::MergedAsk;
use crate::landed_pairing::{
  AfterConflict, BeforeReplay, LandedCandidate, LandedDrop, LandedPairing, LandedReads, LandedScope, PathSets, pair_after_conflict, pair_before_replay, read_landed_with_paths,
  units_already_in,
};
use crate::lfs::WorktreeMove;
use crate::paths::{COMMIT_FORMAT, ChangedPath, MAX_ATTRIBUTED_FILES, changed_paths, commits_touching, parse_commits};
use crate::ref_transaction::{REFLOG_PREFIX, RefTransaction};
use crate::replay::{RunsReplay, first_conflict_in_runs, replay_of, replay_range_with_env};
use crate::revs::{DetachedHead, Worktree, current_branch, current_worktree, fork_point, is_ancestor, known_dirs, merge_base, resolve_commit};
use crate::rewrite_guard::{HeadMoved, ensure_no_merges, ensure_no_operation_in_progress};
use crate::update_resolve::{LostBindingFinding, LostBindingRule, RESOLVE_NOTES_REF, ReplayTips, ReplayedLostBindings};
use crate::word_replay::{WordsOutcome, replay_resolving_words, resolve_note};
use crate::word_resolve::ResolveMode;
use crate::worktree_update::{IndexLeftBehind, WorktreeUpdate, dry_run_worktree_update, prepare_worktree_update};
use anyhow::{Result, anyhow, bail};
use bstr::ByteSlice;
use domain_types::error::ErrorCode;
use domain_types::pull_request::MergedPullRequests;
use domain_types::update_project::{AppliedUpdate, FirstConflict, KeptLostBinding, UpdateCheck, UpdateCommit, UpdateKind, UpdateLostBinding, UpdateResolvedCommit, UpdateState};

use git_executor::git_command_executor::GitCommandExecutor;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, SystemTime};
use sync_utils::list_cut::kept;
use tracing::{debug, info, instrument};

/// The blocking paths a check reports (101 when only one more: `list_cut::kept`); `path_count` counts all
pub const MAX_BLOCKED_PATHS: usize = 100;

/// `UpdateState::Blocked` with the first `MAX_BLOCKED_PATHS` of `paths`, all of them when only one more
pub fn blocked_state(mut paths: Vec<String>) -> UpdateState {
  let path_count = u32::try_from(paths.len()).unwrap_or(u32::MAX);
  paths.truncate(kept(paths.len(), MAX_BLOCKED_PATHS));
  UpdateState::Blocked { paths, path_count }
}

/// The upstream of the checked out branch
#[derive(Debug, Clone, Copy)]
pub struct UpstreamRef<'a> {
  /// Full name of the remote-tracking ref, e.g. `refs/remotes/origin/master`
  pub tracking_ref: &'a str,
  /// Short name, e.g. `origin/master`
  pub name: &'a str,
  /// Where the tracking ref pointed before the fetch that just moved it, if that was a forced update
  pub previous: Option<&'a str>,
  /// The upstream is a local branch, `refs/heads/<name>`: the home of a lease, which `brd lease pick` updates the lease
  /// onto. The update may run on a detached HEAD (named `HEAD` in the check, `HeadRef::of`), and the fork point in
  /// the branch's reflog sees through a move that was rolled back or undone (`branch_fork_point`)
  pub local: bool,
}

/// What a check is for
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckPurpose {
  /// Only the state is shown (the check inside every sync). The local commits are replayed with a fixed committer
  /// date, so repeated checks of the same state write the same objects instead of new ones each time; such a plan
  /// can't be applied.
  Preview,
  /// The plan is applied next
  Apply,
}

/// Which local commits a check leaves out of its replay: before any replay, those the upstream proves it has
/// (`landed_pairing::pair_before_replay`: the twins, the same patch under another key by the same authors); when the
/// replay conflicts, also the commits of the same patch id by other authors (`landed_pairing::with_patch_identical`),
/// then, while it still conflicts, the candidates by identity, e.g. those a
/// Safe Push robot pushed with their fixups folded in (the target alone then adds other content than the upstream has).
/// A candidate is left out only if the result provably keeps its change.
#[derive(Clone, Copy)]
pub enum LandedLookup<'a> {
  /// None: the check leaves nothing out
  Off,
  /// The ladder of `landed_pairing::pair_landed`, its twins before the replay
  ByKey,
  /// `ByKey`, and after a conflict the candidates by the merged pull requests the lookup answers
  /// (`landed_by_pull_request`)
  WithPullRequests(PullRequestLookup<'a>),
}

/// Where the pairing after a conflict asks for the merged pull requests: the app's session, one search of `brd update`
#[derive(Clone, Copy)]
pub struct PullRequestLookup<'a> {
  pub merged: &'a dyn MergedPullRequests,
}

impl<'a> LandedLookup<'a> {
  /// `WithPullRequests` of `merged`, `ByKey` without one
  #[must_use]
  pub fn by_key_with(merged: Option<&'a dyn MergedPullRequests>) -> Self {
    merged.map_or(Self::ByKey, |merged| Self::WithPullRequests(PullRequestLookup { merged }))
  }

  /// The merged pull requests the pairing asks after a conflict
  fn merged(self) -> Option<&'a dyn MergedPullRequests> {
    match self {
      Self::WithPullRequests(lookup) => Some(lookup.merged),
      Self::Off | Self::ByKey => None,
    }
  }
}

impl std::fmt::Debug for LandedLookup<'_> {
  fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    f.write_str(match self {
      Self::Off => "Off",
      Self::ByKey => "ByKey",
      Self::WithPullRequests(_) => "WithPullRequests",
    })
  }
}

/// A fixed committer date for preview replays
const PREVIEW_COMMITTER_DATE: [(&str, &str); 1] = [("GIT_COMMITTER_DATE", "@0 +0000")];

/// A checked update; `apply_update` applies a clean one
#[derive(Debug)]
#[expect(clippy::struct_excessive_bools, reason = "independent facts of one check: the files, the blocks, the index, the lost bindings")]
pub struct UpdatePlan {
  pub check: UpdateCheck,
  purpose: CheckPurpose,
  /// HEAD after the update, for a clean one
  new_head: Option<String>,
  /// HEAD after the replay, also when local changes block it; `None` up to date and on a conflict
  replayed_head: Option<String>,
  /// HEAD after the replay of a clean rebase, before the signature pass: what the lost bindings of the replay are read
  /// on (`unsigned_head`)
  unsigned_head: Option<String>,
  /// The lost bindings of a clean replay (`into_lost_bindings_conflict`): a resolve session starts at their round
  lost: Option<LostBindingsStart>,
  /// The replay may lose a binding: a file it changes is one a local commit changes too (`ReplayOutcome::Applies`)
  may_lose_bindings: bool,
  /// The lost bindings of the names the caller kept (`check_lost_bindings`): an update that applies keeps them unbound
  kept_lost: Vec<LostBindingFinding>,
  /// The entry of the check in the preview cache, of a preview: the lost bindings are cached with its replay
  preview_key: Option<ReplayKey>,
  /// The update changes HEAD's tree, so the index and the working tree must follow
  files_change: bool,
  /// The paths a clean update changes, whose local changes `recheck_update` reads under the lock
  changed: Vec<ChangedPath>,
  /// The check left the local changes to `recheck_update` (`check_update_before_lock`); `apply_update` refuses it
  blocks_unchecked: bool,
  /// `recheck_update` refreshed the stat data of the user's index for its exact dry run, under the lock the move runs
  /// under: the move refreshes it no more (`FileMove::refreshed`)
  index_refreshed: bool,
  /// The revisions excluded from the replayed range besides the upstream (previous upstream tips)
  excluded: Vec<String>,
  /// What the check read, kept apart from the public `check`: a resolve session starts from these (`update_resolve`)
  pub(crate) checked: CheckedState,
  /// The plan of the replay, when the pairing left a commit out or the replay conflicted; `None` on a clean replay of
  /// every local commit
  replay: Option<ReplayPlan>,
  /// What the pairing read (`LandedLookup::ByKey` of a rebase), for the landed report of the check
  landed: Option<Arc<PairingReads>>,
  /// The signature pass of the replay, kept until the branch ref transaction
  signed: Option<WrittenCommits>,
}

/// What the pairing of a check left out (`landed_pairing::pair_before_replay`, after a conflict `pair_landed`): the
/// local commits it keeps and the pairing. The check stores it; a resolve session replays it, without a pairing of its
/// own
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplayPlan {
  /// The local commits the replay keeps, oldest first: the proven drops left out
  pub local: Vec<String>,
  /// The indices of `local` where a run of consecutive commits starts after one left out: a replay covers one run
  pub run_starts: Vec<usize>,
  pub pairing: LandedPairing,
  /// The index in `local` of the first commit that conflicts (`UpdateState::Conflict`); `None` when the replay
  /// applies. A resolve session opens its first round there, without a search
  pub first_conflict: Option<usize>,
}

impl ReplayPlan {
  /// The plan of `pairing`: its local commits without its drops, in runs
  fn of(pairing: LandedPairing) -> Self {
    let left_out: HashSet<&str> = pairing.drops.iter().map(|drop| drop.commit.as_str()).collect();
    let mut local: Vec<String> = Vec::with_capacity(pairing.local.len());
    let mut run_starts = Vec::new();
    for (index, commit) in pairing.local.iter().enumerate() {
      if left_out.contains(commit.as_str()) {
        continue;
      }
      // a gap before it: a run of consecutive commits starts here
      if index > 0 && !local.is_empty() && local.last() != Some(&pairing.local[index - 1]) {
        run_starts.push(local.len());
      }
      local.push(commit.clone());
    }
    Self {
      local,
      run_starts,
      pairing,
      first_conflict: None,
    }
  }

  /// The local commits left out: the upstream proves it has them
  pub fn left_out(&self) -> &[LandedDrop] {
    &self.pairing.drops
  }
}

/// What a resolve session starts from when the clean replay of its check lost bindings: the tip the replay wrote, every
/// local commit on it, and the lost bindings (`update_resolve::LostBindingFinding`) of its round
#[derive(Debug, Clone)]
pub struct LostBindingsStart {
  pub tip: String,
  pub findings: Vec<LostBindingFinding>,
}

/// The branch and the commits a check read
#[derive(Debug, Clone)]
pub(crate) struct CheckedState {
  pub(crate) branch: String,
  pub(crate) upstream: String,
  /// The upstream is a local branch (`UpstreamRef::local`)
  pub(crate) local_upstream: bool,
  pub(crate) head: String,
  pub(crate) upstream_head: String,
  pub(crate) base: String,
}

impl UpdatePlan {
  /// Whether the files follow the update it applies: a clean update that changes them
  pub const fn moves_files(&self) -> bool {
    matches!(self.check.state, UpdateState::Clean { .. }) && self.files_change
  }

  /// The move of the working tree of `worktree` that the update applies, when its files follow (`moves_files`): what the
  /// objects of Git LFS are fetched for before the lock (`lfs::prefetch_lfs_objects`)
  pub fn worktree_move(&self, worktree: &str) -> Option<WorktreeMove> {
    let to = self.new_head.as_ref().filter(|_| self.moves_files())?;
    Some(WorktreeMove {
      worktree: worktree.to_string(),
      from: self.checked.head.clone(),
      to: to.clone(),
      branch: Some(self.checked.branch.clone()),
    })
  }

  /// Whether this is the check before an apply that found a conflict: the start of a resolve session
  pub(crate) fn is_applicable_conflict(&self) -> bool {
    self.purpose == CheckPurpose::Apply && matches!(self.check.state, UpdateState::Conflict { .. })
  }

  /// HEAD after the replay of the local commits, also when local changes block the update; `None` up to date and on a
  /// conflict
  pub fn replayed_head(&self) -> Option<&str> {
    self.replayed_head.as_deref()
  }

  /// The revisions excluded from the local commits besides the upstream (previous upstream tips)
  pub fn excluded(&self) -> &[String] {
    &self.excluded
  }

  /// The plan of the replay, when the pairing left a commit out or the replay conflicted (`ReplayPlan`); a resolve
  /// session starts from it
  pub const fn replay_plan(&self) -> Option<&ReplayPlan> {
    self.replay.as_ref()
  }

  /// The local commits the replay left out because the upstream proves it has them
  pub fn landed_drops(&self) -> &[LandedDrop] {
    self.replay.as_ref().map_or(&[], ReplayPlan::left_out)
  }

  /// The candidates of the pairing (`LandedPairing::candidates`): after the replay a gone commit of one landed as its
  /// upstream commit
  pub fn landed_candidates(&self) -> &[LandedCandidate] {
    self.replay.as_ref().map_or(&[], |replay| &replay.pairing.candidates)
  }

  /// What the pairing of the check read, for the landed report (`sync_core::landed::find_landed`); `None` when it
  /// paired nothing (no rebase, `LandedLookup::Off`)
  pub fn landed_reads(&self) -> Option<&LandedReads> {
    self.landed.as_deref().map(|landed| &landed.reads)
  }

  /// The sets of paths that the pairing of the check read before its replay (`BeforeReplay::paths`), for the landed
  /// report (`sync_core::landed::find_landed`): the squash of the commits a clean replay left empty is named without a
  /// read of them; `None` when it paired nothing
  pub fn landed_paths(&self) -> Option<&PathSets> {
    self.landed.as_deref().map(|landed| &landed.paths)
  }

  /// What the pairing after the conflict of the check asked of the merged pull requests (`MergedAsk`); `None` when it
  /// asked nothing: the landed report of a preview is kept by it too (`sync_core::landed::find_landing`)
  pub fn landed_asked(&self) -> Option<MergedAsk> {
    self.landed.as_deref().and_then(|landed| landed.asked)
  }

  /// HEAD after the replay of a clean rebase without the signature pass, with the identities of the local commits: the
  /// copies a caller reads the lost bindings of (`trial_check::lost_bindings::replay_lost_bindings`); `None` for any
  /// other check
  pub fn unsigned_head(&self) -> Option<&str> {
    self
      .unsigned_head
      .as_deref()
      .filter(|_| matches!(self.check.state, UpdateState::Clean { kind: UpdateKind::Rebase }))
  }

  /// The lost bindings the kept names of `check_lost_bindings` accepted: an applied update keeps them unbound
  pub fn kept_lost_bindings(&self) -> &[LostBindingFinding] {
    &self.kept_lost
  }

  /// The lost bindings of a clean rebase by `rule` (`LostBindingRule::replayed` on `unsigned_head`, but the `kept`
  /// names): a finding makes the plan a conflict (`into_lost_bindings_conflict`). Nothing is read for any other check,
  /// nor when no file the update changes is one a local commit changes (the paths of the local commits come with the
  /// `log` of the pairing, `read_landed_with_paths`), so most updates pay nothing. A preview keeps what the rule found
  /// with its replay in the preview cache: a sync of the same state asks it no more
  ///
  /// # Errors
  /// The rule or git failed
  pub fn check_lost_bindings(&mut self, git_executor: &GitCommandExecutor, repo_path: &str, rule: &dyn LostBindingRule, kept: &[KeptLostBinding]) -> Result<()> {
    let Some(tip) = self.unsigned_head().map(str::to_string) else { return Ok(()) };
    if !self.may_lose_bindings {
      return Ok(());
    }
    let cached = self.preview_key.as_ref().and_then(|key| preview_cache().lost_bindings(key));
    let replayed = if let Some(cached) = cached {
      debug!("update check: the lost bindings of this state are cached");
      cached
    } else {
      let tips = ReplayTips {
        tip: &tip,
        head: &self.check.head,
        upstream_head: &self.check.upstream_head,
        excluded: &self.excluded,
      };
      let replayed = rule.replayed(git_executor, repo_path, tips, kept)?;
      if let Some(key) = &self.preview_key {
        preview_cache().put_lost_bindings(key, replayed.clone());
      }
      replayed
    };
    self.kept_lost = replayed.kept;
    if replayed.found.is_empty() {
      return Ok(());
    }
    self.into_lost_bindings_conflict(git_executor, repo_path, replayed.found, replayed.originals)
  }

  /// The start of a session from a clean replay that lost bindings (`into_lost_bindings_conflict`)
  pub const fn lost_bindings_start(&self) -> Option<&LostBindingsStart> {
    self.lost.as_ref()
  }

  /// Turn a clean rebase whose replay lost bindings (`found`, by the order of the local commits, as the caller's rule
  /// read them on `unsigned_head`) into a conflict that moves nothing: the first local commit with one, with the files of
  /// its lost bindings and the upstream commits that change them (one `log --no-walk` and one `log` of the upstream), and
  /// the lost bindings (`FirstConflict::lost_bindings`). A resolve session starts from it at the lost-bindings round of
  /// that commit, on the tip the replay wrote. `local` are the local commits the replay replayed, oldest first, for a
  /// replay that left none out (no `ReplayPlan`)
  ///
  /// # Errors
  /// The plan is no clean rebase, git failed
  pub fn into_lost_bindings_conflict(&mut self, git_executor: &GitCommandExecutor, repo_path: &str, found: Vec<LostBindingFinding>, local: Vec<String>) -> Result<()> {
    let Some(tip) = self.unsigned_head().map(str::to_string) else {
      bail!("Only the check of a clean rebase can lose bindings");
    };
    let Some(original) = found.first().map(|lost| lost.original.clone()) else {
      bail!("No lost binding to turn into a conflict");
    };
    let lost: Vec<&LostBindingFinding> = found.iter().filter(|lost| lost.original == original).collect();
    let mut files: Vec<String> = Vec::new();
    for finding in &lost {
      if !files.contains(&finding.file) {
        files.push(finding.file.clone());
      }
    }
    let mut commit = local_commits(git_executor, repo_path, &["--no-walk", &original])?
      .pop()
      .ok_or_else(|| anyhow!("git log printed no commit {original}"))?;
    commit.files.clone_from(&files);
    let upstream_range = format!("{}..{}", self.check.base, self.check.upstream_head);
    let upstream_commits = commits_touching(git_executor, repo_path, &[&upstream_range], &files, Some(MAX_UPSTREAM_COMMITS))?;
    debug!(commit = %original, lost = lost.len(), "the replay loses bindings");
    self.check.state = UpdateState::Conflict {
      first_conflict: FirstConflict {
        commit,
        file_count: u32::try_from(files.len()).unwrap_or(u32::MAX),
        files,
        upstream_commits,
        lost_bindings: lost
          .iter()
          .map(|lost| UpdateLostBinding {
            file: lost.file.clone(),
            name: lost.name.clone(),
            binding: lost.binding,
            use_line: lost.use_line,
            binding_line: lost.binding_line,
          })
          .collect(),
      },
    };
    self.check.resolved_by_words.clear();
    if self.replay.is_none() {
      self.replay = Some(ReplayPlan::of(LandedPairing::unpaired(local)));
    }
    // the session signs its tip at its finish; the signature pass of the check is of no use
    self.discard(git_executor, repo_path);
    self.new_head = None;
    self.replayed_head = None;
    self.files_change = false;
    self.changed.clear();
    self.blocks_unchecked = false;
    self.lost = Some(LostBindingsStart { tip, findings: found });
    Ok(())
  }

  /// Delete the temporary ref of the signature pass when the prepared update is abandoned
  pub fn discard(&mut self, git_executor: &GitCommandExecutor, repo_path: &str) {
    if let Some(signed) = self.signed.take() {
      signed.discard(git_executor, repo_path);
    }
  }
}

/// Check, without the network and without writing anything, whether the checked out branch can be updated to
/// `upstream`. Refuses (an error) while a rebase, merge, cherry-pick or revert is in progress, on a detached HEAD, and
/// if the local commits contain a merge.
///
/// The local commits are `HEAD ^upstream ^<previous tips>`: the previous tips are the tip before a forced fetch and the
/// fork point from the tracking ref's reflog, so commits that a force-push removed upstream are not replayed back, as
/// with `git pull --rebase`.
#[instrument(skip(git_executor))]
///
/// A replay that conflicts is tried again without the commits `landed` names, e.g. those a Safe Push robot pushed
/// with their fixups folded in: the target alone then adds other content than the upstream has. Then, with
/// `ResolveMode::On`, commit by commit with each conflict of git resolved by words, all or nothing (`word_replay`).
pub fn check_update(
  git_executor: &GitCommandExecutor,
  repo_path: &str,
  upstream: UpstreamRef<'_>,
  purpose: CheckPurpose,
  landed: LandedLookup<'_>,
  resolve: ResolveMode,
) -> Result<UpdatePlan> {
  check_update_with_signing(git_executor, repo_path, upstream, purpose, landed, resolve, Signing::Off)
}

/// `check_update` with the signing mode read once by the operation core
#[instrument(skip(git_executor))]
pub fn check_update_with_signing(
  git_executor: &GitCommandExecutor,
  repo_path: &str,
  upstream: UpstreamRef<'_>,
  purpose: CheckPurpose,
  landed: LandedLookup<'_>,
  resolve: ResolveMode,
  signing: Signing,
) -> Result<UpdatePlan> {
  check_update_read(git_executor, repo_path, upstream, purpose, landed, resolve, Blocks::Now, signing)
}

/// `check_update` for an apply whose caller takes the repository lock only after it (Update Project): the replay, the
/// resolution by words and the landed candidates run without the lock on the HEAD and the upstream read once; the
/// local changes on the paths the update writes are left to `recheck_update`, which the caller runs under the lock, and
/// `apply_update` refuses the plan before it
#[instrument(skip(git_executor))]
pub fn check_update_before_lock(
  git_executor: &GitCommandExecutor,
  repo_path: &str,
  upstream: UpstreamRef<'_>,
  landed: LandedLookup<'_>,
  resolve: ResolveMode,
) -> Result<UpdatePlan> {
  check_update_before_lock_with_signing(git_executor, repo_path, upstream, landed, resolve, Signing::Off)
}

/// `check_update_before_lock` with the signing mode read once by the operation core
#[instrument(skip(git_executor))]
pub fn check_update_before_lock_with_signing(
  git_executor: &GitCommandExecutor,
  repo_path: &str,
  upstream: UpstreamRef<'_>,
  landed: LandedLookup<'_>,
  resolve: ResolveMode,
  signing: Signing,
) -> Result<UpdatePlan> {
  check_update_read(git_executor, repo_path, upstream, CheckPurpose::Apply, landed, resolve, Blocks::UnderTheLock, signing)
}

/// The check of the state `read_checked_head` reads
#[expect(clippy::too_many_arguments, reason = "the update check takes one signing decision with the state it checks")]
fn check_update_read(
  git_executor: &GitCommandExecutor,
  repo_path: &str,
  upstream: UpstreamRef<'_>,
  purpose: CheckPurpose,
  landed: LandedLookup<'_>,
  resolve: ResolveMode,
  blocks: Blocks,
  signing: Signing,
) -> Result<UpdatePlan> {
  let (branch, head, upstream_head) = read_checked_head(git_executor, repo_path, upstream.tracking_ref, upstream.local)?;
  let checked = CheckedHead {
    branch: &branch,
    head: &head,
    upstream_head: &upstream_head,
  };
  check_update_with(git_executor, repo_path, checked, upstream, purpose, landed, resolve, blocks, signing)
}

/// The guards, then the checked out branch (`HEAD` for a detached HEAD, only onto a `local` upstream), HEAD and the
/// upstream's tip: one `rev-parse` of two revisions, which takes no `--end-of-options`, so the tracking ref from the
/// configuration is checked to be a full ref name here
fn read_checked_head(git_executor: &GitCommandExecutor, repo_path: &str, tracking_ref: &str, local: bool) -> Result<(String, String, String)> {
  let branch = if local {
    HeadRef::read(git_executor, repo_path)?.name().to_string()
  } else {
    check_update_guards(git_executor, repo_path)?
  };
  let tracking_ref = full_ref_name(tracking_ref)?;
  let ids = git_executor.execute_command_lines(&["rev-parse", "HEAD^{commit}", &format!("{tracking_ref}^{{commit}}")], repo_path)?;
  let [head, upstream_head] = <[String; 2]>::try_from(ids).map_err(|ids| anyhow!("Unexpected rev-parse output: {ids:?}"))?;
  Ok((branch, head, upstream_head))
}

/// When an apply's check reads the local changes on the paths the update writes
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Blocks {
  /// In the check
  Now,
  /// In `recheck_update`, under the lock the check ran without
  UnderTheLock,
}

/// `name` if it is a full ref name by git's rules (`refs/…`, `check-ref-format`): never an option, a range or a
/// revision expression where git reads a revision
fn full_ref_name(name: &str) -> Result<&str> {
  if name.starts_with("refs/") && gix_validate::reference::name(name.as_bytes().as_bstr()).is_ok() {
    Ok(name)
  } else {
    bail!("{name:?} is not a full ref name")
  }
}

/// What the caller of `check_update_of` read and checked already
#[derive(Debug, Clone, Copy)]
pub struct CheckedHead<'a> {
  /// The checked out branch; the guards of `check_update_guards` passed for it
  pub branch: &'a str,
  /// The commit of HEAD
  pub head: &'a str,
  /// The commit of the upstream's tracking ref
  pub upstream_head: &'a str,
}

/// `check_update` of a state the caller read with its own guards (the check inside a sync): no guard, branch or commit
/// is read again
#[instrument(skip(git_executor))]
pub fn check_update_of(
  git_executor: &GitCommandExecutor,
  repo_path: &str,
  checked: CheckedHead<'_>,
  upstream: UpstreamRef<'_>,
  purpose: CheckPurpose,
  landed: LandedLookup<'_>,
  resolve: ResolveMode,
) -> Result<UpdatePlan> {
  check_update_with(git_executor, repo_path, checked, upstream, purpose, landed, resolve, Blocks::Now, Signing::Off)
}

#[expect(clippy::too_many_arguments, reason = "check_update_of and when its blocks are read")]
fn check_update_with(
  git_executor: &GitCommandExecutor,
  repo_path: &str,
  checked: CheckedHead<'_>,
  upstream: UpstreamRef<'_>,
  purpose: CheckPurpose,
  landed: LandedLookup<'_>,
  resolve: ResolveMode,
  blocks: Blocks,
  signing: Signing,
) -> Result<UpdatePlan> {
  let (branch, head, upstream_head) = (checked.branch.to_string(), checked.head.to_string(), checked.upstream_head.to_string());
  let Some(base) = merge_base(git_executor, repo_path, &head, &upstream_head)? else {
    bail!("{branch} and {} have no common history", upstream.name);
  };

  let checked = CheckedState {
    branch: branch.clone(),
    upstream: upstream.name.to_string(),
    local_upstream: upstream.local,
    head: head.clone(),
    upstream_head: upstream_head.clone(),
    base: base.clone(),
  };
  let mut plan = UpdatePlan {
    check: UpdateCheck {
      branch,
      upstream: upstream.name.to_string(),
      head: head.clone(),
      upstream_head: upstream_head.clone(),
      base: base.clone(),
      state: UpdateState::UpToDate,
      fetched_at: None,
      resolved_by_words: Vec::new(),
    },
    purpose,
    new_head: None,
    replayed_head: None,
    unsigned_head: None,
    lost: None,
    may_lose_bindings: false,
    kept_lost: Vec::new(),
    preview_key: None,
    files_change: false,
    changed: Vec::new(),
    blocks_unchecked: false,
    index_refreshed: false,
    excluded: Vec::new(),
    checked,
    replay: None,
    landed: None,
    signed: None,
  };
  if base == upstream_head {
    return Ok(plan);
  }

  let kind = if base == head { UpdateKind::FastForward } else { UpdateKind::Rebase };
  if kind == UpdateKind::Rebase {
    plan.excluded = previous_upstream_tips(git_executor, repo_path, upstream, &upstream_head, &head, &base)?;
  }
  let key = ReplayKey {
    repo_path: repo_path.to_string(),
    head: head.clone(),
    upstream_head,
    excluded: plan.excluded.clone(),
    resolve,
  };
  // a replay whose pairing asked the merged pull requests holds while they answer alike
  let merged = landed.merged();
  let still = |outcome: &ReplayOutcome| outcome.landed().and_then(|landed| landed.asked).is_none_or(|asked| asked.answered_alike(merged));
  let (outcome, mut probe) = match purpose {
    CheckPurpose::Preview => {
      let (cached, probe) = preview_cache().get(&key);
      let outcome = if let Some(outcome) = cached.filter(still) {
        debug!("update check: the replay of this state is cached");
        outcome
      } else {
        replay_outcome(git_executor, repo_path, &plan, kind, purpose, landed, resolve)?
      };
      (outcome, probe)
    }
    // a conflict doesn't depend on the committer date of the replay: the click on Update after the sync that found it
    // doesn't replay again, and the sync after a conflicting click doesn't either
    CheckPurpose::Apply => {
      let (cached, probe) = preview_cache().get(&key);
      if let Some(outcome @ ReplayOutcome::Conflict { .. }) = cached.filter(still) {
        debug!("update check: the conflict of this state is cached");
        (outcome, probe)
      } else {
        let outcome = replay_outcome(git_executor, repo_path, &plan, kind, purpose, landed, resolve)?;
        if matches!(outcome, ReplayOutcome::Conflict { .. }) {
          preview_cache().put(key.clone(), outcome.clone(), probe);
        }
        (outcome, LocalProbe::default())
      }
    }
  };

  plan.landed = outcome.landed().cloned();
  let (new_head, changed, blocked) = match &outcome {
    ReplayOutcome::Conflict { first_conflict, plan: replay, .. } => {
      plan.check.state = UpdateState::Conflict {
        first_conflict: first_conflict.clone(),
      };
      plan.replay = Some(replay.clone());
      (None, &[][..], Vec::new())
    }
    ReplayOutcome::Applies {
      new_head,
      changed,
      resolved,
      plan: replay,
      may_lose_bindings,
      ..
    } => {
      plan.may_lose_bindings = *may_lose_bindings;
      plan.check.resolved_by_words.clone_from(resolved);
      plan.replay.clone_from(replay);
      let blocked = match purpose {
        _ if changed.is_empty() => Vec::new(),
        CheckPurpose::Preview => preview_blocking_paths(git_executor, repo_path, changed, &mut probe)?,
        CheckPurpose::Apply if blocks == Blocks::UnderTheLock => {
          plan.blocks_unchecked = true;
          Vec::new()
        }
        CheckPurpose::Apply => blocking_paths(git_executor, repo_path, &head, new_head, changed)?,
      };
      (Some(new_head.clone()), changed.as_slice(), blocked)
    }
  };
  let files_change = !changed.is_empty();
  if purpose == CheckPurpose::Preview {
    preview_cache().put(key.clone(), outcome.clone(), probe);
    plan.preview_key = Some(key);
  }
  let Some(mut new_head) = new_head else { return Ok(plan) };
  plan.replayed_head = Some(new_head.clone());
  plan.unsigned_head = Some(new_head.clone());
  if !blocked.is_empty() {
    plan.check.state = blocked_state(blocked);
    return Ok(plan);
  }

  if purpose == CheckPurpose::Apply
    && kind == UpdateKind::Rebase
    && signing == Signing::On
    && let Some(signed) = sign_range(git_executor, repo_path, Some(&plan.check.upstream_head), &new_head, signing)?
  {
    if let Some(tip) = signed.ids.last() {
      new_head.clone_from(tip);
    }
    plan.signed = Some(signed);
  }

  plan.check.state = UpdateState::Clean { kind };
  plan.replayed_head = Some(new_head.clone());
  plan.new_head = Some(new_head);
  plan.files_change = files_change;
  plan.changed = changed.to_vec();
  Ok(plan)
}

/// The witness of `check_update_before_lock`, for its caller under the lock before `apply_update`: `false` when the
/// branch, HEAD or the upstream moved since, so the caller checks again; else, for a clean update that changes files,
/// the local changes on the paths it writes (`blocking_paths`, the exact dry run), now that nobody else moves HEAD. The
/// guards and one `rev-parse` of both, then the dry run only when files change
#[instrument(skip(git_executor, plan))]
pub fn recheck_update(git_executor: &GitCommandExecutor, repo_path: &str, plan: &mut UpdatePlan, upstream: UpstreamRef<'_>) -> Result<bool> {
  let (branch, head, upstream_head) = read_checked_head(git_executor, repo_path, upstream.tracking_ref, upstream.local)?;
  let checked = &plan.checked;
  if branch != checked.branch || head != checked.head || upstream_head != checked.upstream_head {
    debug!(%branch, %head, %upstream_head, "the branch or its upstream moved during the check");
    return Ok(false);
  }
  if plan.blocks_unchecked
    && let (UpdateState::Clean { .. }, Some(new_head)) = (&plan.check.state, &plan.new_head)
  {
    // the one stat pass under the lock: the refresh of the user's index, which the dry run copies and the move then
    // takes as it is
    let blocked = blocking_paths_against(git_executor, repo_path, &head, new_head, &plan.changed, None, Refresh::Index)?;
    plan.index_refreshed = true;
    if !blocked.is_empty() {
      plan.check.state = blocked_state(blocked);
      plan.new_head = None;
      plan.files_change = false;
    }
  }
  plan.blocks_unchecked = false;
  Ok(true)
}

/// The part of a check that depends only on the commits: the replay and the paths it changes
#[derive(Debug, Clone)]
enum ReplayOutcome {
  Conflict {
    first_conflict: FirstConflict,
    /// With `ReplayPlan::first_conflict`
    plan: ReplayPlan,
    landed: Option<Arc<PairingReads>>,
  },
  Applies {
    new_head: String,
    changed: Vec<ChangedPath>,
    /// The local commits that the words resolved, oldest first
    resolved: Vec<UpdateResolvedCommit>,
    /// The plan, when the pairing left a commit out or the replay conflicted
    plan: Option<ReplayPlan>,
    landed: Option<Arc<PairingReads>>,
    /// A file the update changes is one a local commit changes too: only then can the replay lose a binding
    /// (`UpdatePlan::check_lost_bindings`); true when the check read no paths of the local commits
    may_lose_bindings: bool,
  },
}

impl ReplayOutcome {
  /// What the pairing read (`UpdatePlan::landed_reads`, `UpdatePlan::landed_paths`)
  const fn landed(&self) -> Option<&Arc<PairingReads>> {
    match self {
      Self::Conflict { landed, .. } | Self::Applies { landed, .. } => landed.as_ref(),
    }
  }
}

/// What the pairing of a check read that its landed report reads too: the commits of both sides and the sets of paths
/// of those no twin took; and what its pairing after a conflict asked of the merged pull requests, by which a cached
/// replay holds only while they answer alike
#[derive(Debug)]
struct PairingReads {
  reads: LandedReads,
  paths: PathSets,
  asked: Option<MergedAsk>,
}

/// Replay the local commits onto the upstream (a fast-forward needs no replay) and list the paths HEAD's tree changes.
/// The local commits the upstream proves it has are left out before the replay (`pair_before_replay`,
/// `LandedLookup::ByKey`), as `git rebase` leaves out a commit of the same patch id: a clean merge of such a commit onto
/// other context can add its lines a second time. When the replay conflicts, the pairing adds the commits of the same
/// patch id by other authors once (`ReplayPlan`): the
/// replay without the drops, then without the candidates too (`replay_without_landed`), then by words; the outcome
/// keeps the plan
fn replay_outcome(
  git_executor: &GitCommandExecutor,
  repo_path: &str,
  plan: &UpdatePlan,
  kind: UpdateKind,
  purpose: CheckPurpose,
  landed: LandedLookup<'_>,
  resolve: ResolveMode,
) -> Result<ReplayOutcome> {
  let UpdateCheck { head, upstream_head, base, .. } = &plan.check;
  let mut resolved = Vec::new();
  let mut replay_plan = None;
  let mut pairing_reads: Option<PairingReads> = None;
  let mut local_paths: Option<HashSet<String>> = None;
  let new_head = match kind {
    UpdateKind::FastForward => upstream_head.clone(),
    UpdateKind::Rebase => {
      let mut exclude = vec![upstream_head.as_str()];
      exclude.extend(plan.excluded.iter().map(String::as_str));
      ensure_no_merges(git_executor, repo_path, head, &exclude)?;

      let negated: Vec<String> = exclude.iter().map(|rev| format!("^{rev}")).collect();
      let mut revs = vec![head.as_str()];
      revs.extend(negated.iter().map(String::as_str));
      let env: &[(&str, &str)] = match purpose {
        CheckPurpose::Preview => &PREVIEW_COMMITTER_DATE,
        CheckPurpose::Apply => &[],
      };
      let twins = match landed {
        LandedLookup::ByKey | LandedLookup::WithPullRequests(_) => {
          let (reads, paths) = read_landed_with_paths(git_executor, repo_path, landed_scope(plan))?;
          local_paths = Some(paths);
          let BeforeReplay { pairing, paths } = pair_before_replay(git_executor, repo_path, &reads)?;
          pairing_reads = Some(PairingReads { reads, paths, asked: None });
          Some(pairing)
        }
        LandedLookup::Off => None,
      };
      // the local commits the upstream proves it has are never replayed onto it
      let tried = twins.as_ref().map_or(0, |twins| twins.drops.len());
      let first = match &twins {
        Some(twins) if tried > 0 => replay_skipping(git_executor, repo_path, upstream_head, &revs, &twins.local, &drop_ids(&twins.drops), env)?,
        _ => replay_range_with_env(git_executor, repo_path, upstream_head, &revs, env)?,
      };
      if let Some(new_head) = first {
        if tried > 0 {
          info!(left_out = tried, "the update leaves out the local commits the upstream proves it has");
          replay_plan = twins.map(ReplayPlan::of);
        }
        new_head
      } else {
        let pairing = match (twins, &mut pairing_reads) {
          (Some(twins), Some(read)) => {
            let AfterConflict { pairing, asked } = pair_after_conflict(git_executor, repo_path, landed_scope(plan), &read.reads, twins, &read.paths, landed.merged())?;
            read.asked = asked;
            pairing
          }
          _ => unpaired(git_executor, repo_path, &revs)?,
        };
        let replay = ReplayPlan::of(pairing);
        let mut replayed = replay_without_landed(git_executor, repo_path, upstream_head, &revs, env, &replay, tried)?;
        let mut stopped = None;
        if replayed.is_none() && resolve == ResolveMode::On {
          match replay_by_words(git_executor, repo_path, upstream_head, &replay, env, purpose)? {
            WordsOutcome::Replayed(words) => {
              replayed = Some(words.tip);
              resolved = words.resolved;
            }
            WordsOutcome::Stopped { index, tip } => stopped = Some((index, tip)),
          }
        }
        let Some(new_head) = replayed else {
          let (index, tip) = match stopped {
            Some(stopped) => stopped,
            None => find_first_conflict(git_executor, repo_path, upstream_head, &replay, env)?,
          };
          return conflict_outcome(git_executor, repo_path, base, upstream_head, replay, index, &tip, pairing_reads.map(Arc::new));
        };
        replay_plan = Some(replay);
        new_head
      }
    }
  };
  let changed = changed_paths(git_executor, repo_path, head, &new_head)?;
  // a fast-forward replays nothing
  let may_lose_bindings = kind == UpdateKind::Rebase && local_paths.is_none_or(|paths| changed.iter().any(|change| paths.contains(String::from_utf8_lossy(&change.path).as_ref())));
  Ok(ReplayOutcome::Applies {
    new_head,
    changed,
    resolved,
    plan: replay_plan,
    landed: pairing_reads.map(Arc::new),
    may_lose_bindings,
  })
}

/// What the pairing of `plan` reads
fn landed_scope(plan: &UpdatePlan) -> LandedScope<'_> {
  let UpdateCheck { head, upstream_head, base, .. } = &plan.check;
  LandedScope {
    head,
    upstream_head,
    base,
    excluded: &plan.excluded,
  }
}

/// The local commits of `local_revs` without a pairing (`LandedLookup::Off`): one `rev-list`
fn unpaired(git_executor: &GitCommandExecutor, repo_path: &str, local_revs: &[&str]) -> Result<LandedPairing> {
  let mut args = vec!["rev-list", "--reverse"];
  args.extend_from_slice(local_revs);
  args.push("--");
  Ok(LandedPairing::unpaired(git_executor.execute_command_lines(&args, repo_path)?))
}

/// The local commits of `drops`
fn drop_ids(drops: &[LandedDrop]) -> Vec<String> {
  drops.iter().map(|drop| drop.commit.clone()).collect()
}

/// The first conflicting commit of the kept local commits of `plan` onto `upstream_head`, whose replay conflicted:
/// one `replay` per run that applies, a binary search in the first run that conflicts, each probe from the longest
/// clean prefix so far (`replay::first_conflict_in_runs`). The index in `plan.local` and the tip it conflicts onto
fn find_first_conflict(git_executor: &GitCommandExecutor, repo_path: &str, upstream_head: &str, plan: &ReplayPlan, env: &[(&str, &str)]) -> Result<(usize, String)> {
  let replay = replay_of(git_executor, repo_path, &plan.local, env);
  // a single run is the replay that conflicted
  let known_conflict = plan.run_starts.is_empty();
  match first_conflict_in_runs(&plan.run_starts, 0, plan.local.len(), upstream_head.to_string(), known_conflict, replay)? {
    RunsReplay::Conflict { index, tip } => Ok((index, tip)),
    RunsReplay::Clean(_) => bail!("The replay of the local commits conflicted, but each of its runs replays"),
  }
}

/// The conflict of a replay at the commit at `index` of `plan.local`, onto `tip`: the files of its merge, the commit and
/// the upstream commits that change those files
#[expect(clippy::too_many_arguments, reason = "the conflict keeps what the pairing read")]
fn conflict_outcome(
  git_executor: &GitCommandExecutor,
  repo_path: &str,
  base: &str,
  upstream_head: &str,
  mut plan: ReplayPlan,
  index: usize,
  tip: &str,
  landed: Option<Arc<PairingReads>>,
) -> Result<ReplayOutcome> {
  let id = &plan.local[index];
  let paths = first_conflict_files(git_executor, repo_path, tip, id)?;
  let file_count = u32::try_from(paths.len()).unwrap_or(u32::MAX);
  let paths = &paths[..kept(paths.len(), MAX_ATTRIBUTED_FILES)];
  let files: Vec<String> = paths.iter().map(|path| display_path(path)).collect();
  let mut commit = local_commits(git_executor, repo_path, &["--no-walk", id])?
    .pop()
    .ok_or_else(|| anyhow!("git log printed no commit {id}"))?;
  commit.files.clone_from(&files);
  // a path that is not UTF-8 can't be a pathspec argument: it is listed, without commits
  let pathspecs: Vec<String> = paths.iter().filter_map(|path| path.to_str().ok()).map(str::to_string).collect();
  let upstream_commits = if pathspecs.is_empty() {
    Vec::new()
  } else {
    let upstream_range = format!("{base}..{upstream_head}");
    commits_touching(git_executor, repo_path, &[&upstream_range], &pathspecs, Some(MAX_UPSTREAM_COMMITS))?
  };
  debug!(commit = %id, file_count, upstream_commits = upstream_commits.len(), "update conflicts");
  plan.first_conflict = Some(index);
  Ok(ReplayOutcome::Conflict {
    first_conflict: FirstConflict {
      commit,
      files,
      file_count,
      upstream_commits,
      lost_bindings: Vec::new(),
    },
    plan,
    landed,
  })
}

/// The replay of the kept local commits of `plan` onto the upstream with each conflict of git resolved by words: the
/// committer of `git replay`, with the fixed date of a preview. `None` when a commit does not resolve
fn replay_by_words(
  git_executor: &GitCommandExecutor,
  repo_path: &str,
  upstream_head: &str,
  plan: &ReplayPlan,
  env: &[(&str, &str)],
  purpose: CheckPurpose,
) -> Result<WordsOutcome> {
  let committer = current_committer(git_executor, repo_path)?;
  let committer = match purpose {
    // `Name <email> <seconds> <tz>`: the date of `PREVIEW_COMMITTER_DATE`
    CheckPurpose::Preview => format!("{} 0 +0000", committer.rsplitn(3, ' ').nth(2).unwrap_or(&committer)),
    CheckPurpose::Apply => committer,
  };
  replay_resolving_words(git_executor, repo_path, upstream_head, &plan.local, &plan.run_starts, env, &committer)
}

/// For a replay that conflicts: replay again without the drops of `plan`, which the upstream proves it has, unless the
/// replay that conflicted already left out all of them (`tried`: those of `pair_before_replay` come first), then also
/// without each set of candidates in order (`LandedPairing::candidate_sets`). A set of candidates counts only if the
/// change of each candidate it leaves out is already there (`left_out_safely`); else the set is tried once more without
/// the candidates whose change would be lost. So a commit amended after it was pushed, or a fixup made after, is never
/// lost, and does not keep the other candidates in; the update conflicts as before only when nothing gives a clean
/// result (`None`)
fn replay_without_landed(
  git_executor: &GitCommandExecutor,
  repo_path: &str,
  upstream_head: &str,
  local_revs: &[&str],
  env: &[(&str, &str)],
  plan: &ReplayPlan,
  tried: usize,
) -> Result<Option<String>> {
  let pairing = &plan.pairing;
  let drops = drop_ids(plan.left_out());
  let replay = |set: &[String]| -> Result<Option<String>> {
    let dropped: Vec<String> = drops.iter().chain(set).cloned().collect();
    replay_skipping(git_executor, repo_path, upstream_head, local_revs, &pairing.local, &dropped, env)
  };
  if drops.len() > tried
    && let Some(new_head) = replay(&[])?
  {
    info!(left_out = drops.len(), "the update leaves out local commits the upstream proves it has");
    return Ok(Some(new_head));
  }
  for set in pairing.candidate_sets() {
    let Some(new_head) = replay(&set)? else {
      continue;
    };
    let candidates: Vec<&LandedCandidate> = pairing.candidates.iter().filter(|candidate| set.contains(&candidate.commit)).collect();
    let safe = left_out_safely(git_executor, repo_path, [&new_head, upstream_head], &candidates, &set)?;
    if safe.iter().all(|safe| *safe) {
      info!(left_out = drops.len() + set.len(), "the update leaves out local commits the upstream already has");
      return Ok(Some(new_head));
    }
    // once more without the candidates whose change would be lost
    let lost: HashSet<&str> = candidates
      .iter()
      .zip(&safe)
      .filter(|(_, safe)| !**safe)
      .flat_map(|(candidate, _)| candidate.unit())
      .collect();
    let fewer: Vec<String> = set.iter().filter(|commit| !lost.contains(commit.as_str())).cloned().collect();
    debug!(lost = lost.len(), left_out = fewer.len(), "leaving some landed candidates out loses a local change");
    if fewer.is_empty() {
      continue;
    }
    let Some(new_head) = replay(&fewer)? else {
      continue;
    };
    let rest: Vec<&LandedCandidate> = candidates.iter().zip(&safe).filter(|(_, safe)| **safe).map(|(candidate, _)| *candidate).collect();
    if left_out_safely(git_executor, repo_path, [&new_head, upstream_head], &rest, &fewer)?
      .iter()
      .all(|safe| *safe)
    {
      info!(
        left_out = drops.len() + fewer.len(),
        "the update leaves out the local commits the upstream already has, and keeps the others"
      );
      return Ok(Some(new_head));
    }
  }
  Ok(None)
}

/// Whether leaving out each of `candidates` (the commits of `set`) loses nothing: the change of its unit is already in
/// the result (`tips[0]`), or the replay leaves out its whole unit and the change is already in the upstream (`tips[1]`), so the
/// commits replayed after it build on it there (`landed_pairing::units_already_in`). Each candidate alone, so the drops
/// and the other local commits never take part. One `merge-tree --stdin` and one `rev-parse`, none without candidates
fn left_out_safely(git_executor: &GitCommandExecutor, repo_path: &str, tips: [&str; 2], candidates: &[&LandedCandidate], set: &[String]) -> Result<Vec<bool>> {
  let already = units_already_in(git_executor, repo_path, candidates, &tips)?;
  Ok(
    candidates
      .iter()
      .zip(already)
      .map(|(candidate, already)| already[0] || (already[1] && candidate.unit().all(|commit| set.iter().any(|left_out| left_out == commit))))
      .collect(),
  )
}

/// Replay the `local` commits (oldest first, `local_revs`) onto `onto` without `dropped`: each run of kept commits
/// between two dropped ones is replayed onto the result of the previous run, as a drop does. `None` on a conflict or if
/// a dropped commit is not a local one.
fn replay_skipping(
  git_executor: &GitCommandExecutor,
  repo_path: &str,
  onto: &str,
  local_revs: &[&str],
  local: &[String],
  dropped: &[String],
  env: &[(&str, &str)],
) -> Result<Option<String>> {
  let index: HashMap<&str, usize> = local.iter().enumerate().map(|(position, id)| (id.as_str(), position)).collect();
  let mut positions = Vec::with_capacity(dropped.len());
  for id in dropped {
    let Some(&position) = index.get(id.as_str()) else { return Ok(None) };
    positions.push(position);
  }
  positions.sort_unstable();
  positions.dedup();

  let mut tip = onto.to_string();
  // the kept run before each dropped commit, then the one after the last
  let mut previous: Option<usize> = None;
  for end in positions.iter().copied().map(Some).chain([None]) {
    let first = previous.map_or(0, |p| p + 1);
    let last = end.unwrap_or(local.len());
    if first < last {
      let to = end.map_or_else(|| local_revs[0].to_string(), |end| format!("{}^", local[end]));
      let mut revs = vec![to];
      match previous {
        Some(p) => revs.push(format!("^{}", local[p])),
        None => revs.extend(local_revs[1..].iter().map(|rev| (*rev).to_string())),
      }
      let revs: Vec<&str> = revs.iter().map(String::as_str).collect();
      let Some(new_tip) = replay_range_with_env(git_executor, repo_path, &tip, &revs, env)? else {
        return Ok(None);
      };
      tip = new_tip;
    }
    previous = end;
  }
  Ok(Some(tip))
}

/// Identifies a replay: the same HEAD, upstream and excluded tips replay to the same result
#[derive(Debug, Clone, PartialEq, Eq)]
struct ReplayKey {
  repo_path: String,
  head: String,
  upstream_head: String,
  excluded: Vec<String>,
  /// A replay that resolves by words gives another result than one that conflicts
  resolve: ResolveMode,
}

/// Per repository: the replay of the last preview check, and what the local probe found. A sync on every window focus
/// checks the same state again and again; only the local changes can differ, and the probe rechecks only the files
/// whose stat data changed. The probe outlives the replay: after a fetch, only the newly changed paths are read.
#[derive(Default)]
struct PreviewCache {
  entries: Mutex<Vec<PreviewEntry>>,
}

struct PreviewEntry {
  repo_path: String,
  replay: (ReplayKey, ReplayOutcome),
  probe: LocalProbe,
  /// What the lost-binding rule found of the replay (`UpdatePlan::check_lost_bindings`), once asked
  lost: Option<ReplayedLostBindings>,
}

/// At most this many repositories keep a cached check
const PREVIEW_CACHE_SIZE: usize = 8;

impl PreviewCache {
  /// The cached replay of `key`, if any, and the probe of its repository
  fn get(&self, key: &ReplayKey) -> (Option<ReplayOutcome>, LocalProbe) {
    let entries = self.entries.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let Some(entry) = entries.iter().find(|entry| entry.repo_path == key.repo_path) else {
      return (None, LocalProbe::default());
    };
    let outcome = (entry.replay.0 == *key).then(|| entry.replay.1.clone());
    (outcome, entry.probe.clone())
  }

  fn put(&self, key: ReplayKey, outcome: ReplayOutcome, probe: LocalProbe) {
    let mut entries = self.entries.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    // the lost bindings of the same replay stay
    let lost = entries
      .iter()
      .find(|entry| entry.repo_path == key.repo_path && entry.replay.0 == key)
      .and_then(|entry| entry.lost.clone());
    entries.retain(|entry| entry.repo_path != key.repo_path);
    if entries.len() >= PREVIEW_CACHE_SIZE {
      entries.remove(0);
    }
    entries.push(PreviewEntry {
      repo_path: key.repo_path.clone(),
      replay: (key, outcome),
      probe,
      lost,
    });
  }

  /// What the lost-binding rule found of the cached replay of `key`, once asked
  fn lost_bindings(&self, key: &ReplayKey) -> Option<ReplayedLostBindings> {
    let entries = self.entries.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    entries.iter().find(|entry| entry.replay.0 == *key).and_then(|entry| entry.lost.clone())
  }

  fn put_lost_bindings(&self, key: &ReplayKey, lost: ReplayedLostBindings) {
    let mut entries = self.entries.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(entry) = entries.iter_mut().find(|entry| entry.replay.0 == *key) {
      entry.lost = Some(lost);
    }
  }
}

/// The stat data that tells whether a file may have changed since it was read, as git's index does
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct FileStamp {
  len: u64,
  modified: Option<SystemTime>,
  #[cfg(unix)]
  inode: u64,
}

impl FileStamp {
  fn of(metadata: &std::fs::Metadata) -> Self {
    Self {
      len: metadata.len(),
      modified: metadata.modified().ok(),
      #[cfg(unix)]
      inode: std::os::unix::fs::MetadataExt::ino(metadata),
    }
  }

  /// Whether a file with this stamp, read at `read_at`, can't have changed without changing the stamp: like git's
  /// racy check, a file modified shortly before it was read may change again within the timestamp granularity
  fn is_trusted(&self, read_at: SystemTime) -> bool {
    self.modified.is_some_and(|modified| modified + RACY_MARGIN <= read_at)
  }
}

const RACY_MARGIN: Duration = Duration::from_secs(2);

/// What the preview found about the local state of the changed paths
#[derive(Debug, Clone, Default)]
pub(crate) struct LocalProbe {
  index_path: Option<String>,
  /// The index file `index_ids` were read from: git writes a new file (a new inode) on every change
  index_stamp: Option<FileStamp>,
  /// Per changed path and per `.gitattributes` of its directories: the blob of its index entry, `None` without one
  index_ids: HashMap<Vec<u8>, Option<IndexBlob>>,
  /// Per hashed file: its stamp, when it was hashed and its blob ids
  files: HashMap<Vec<u8>, HashedFile>,
  /// `info/attributes` of the git directory the worktrees share, read once
  info_attributes: Option<PathBuf>,
  /// What the probe read of the config of the worktree, once (`read_config`)
  config: Option<ProbeConfig>,
  /// The stamp of the index file in which `ls-files -u` found no unmerged entry: the same file has none still
  merged_index: Option<FileStamp>,
}

/// What the index holds of what the preview of its paths does not model (`LocalProbe::index_state`)
#[derive(Debug, Clone, PartialEq, Eq)]
enum IndexState {
  /// Neither: the preview tells
  Modelled,
  /// A sparse checkout: the exact dry run tells
  Sparse,
  /// These paths are unmerged: `read-tree -m` refuses every move until they are resolved
  Unmerged(Vec<String>),
}

/// The config of a worktree that `LocalProbe::index_state` reads once
#[derive(Debug, Clone)]
struct ProbeConfig {
  sparse_checkout: bool,
  /// The global file of attributes, for a probe whose executor has none (`with_attribute_files`); `None` when the
  /// preview can't place it
  attributes: Option<AttributeFiles>,
}

/// The global file of attributes of the preview of `path`, `None` for none, as its operation placed it
/// (`with_attribute_files`), or the probe read it (`LocalProbe::read_config`)
#[derive(Debug, Clone)]
struct AttributeFiles {
  path: String,
  global: Option<PathBuf>,
}

/// `core.attributesFile` as the config an operation read has it (`with_attribute_files`)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttributesFileSetting<'a> {
  Unset,
  /// A key without a value, which git refuses
  NoValue,
  /// The value as it is written
  Value(&'a str),
}

/// Where git reads the global file of attributes
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum GlobalAttributes {
  File(PathBuf),
  /// An empty value, or no home for the default place
  NoFile,
  /// A value the preview can't place: `~user/`, `%(prefix)/`, a key without a value
  Unplaced,
}

/// `git_executor` for the previews of `repo_path` whose probe outlives the check (the check inside a sync, the preview
/// of `brd update`), with the global file of attributes (`global_attributes` of `setting`), which the probe watches
/// beside those of the repository and the system file of the git binary (`GitCommandExecutor::system_attributes`, asked
/// once a preview has a tracked file to check). Without it (another caller, a global file the preview can't place) the
/// probe answers for no file in a later check
#[must_use]
pub fn with_attribute_files(git_executor: &GitCommandExecutor, repo_path: &str, setting: AttributesFileSetting<'_>) -> GitCommandExecutor {
  let global = match global_attributes(Path::new(repo_path), setting) {
    GlobalAttributes::File(file) => Some(file),
    GlobalAttributes::NoFile => None,
    GlobalAttributes::Unplaced => return git_executor.clone(),
  };
  git_executor.with_fact(AttributeFiles {
    path: repo_path.to_string(),
    global,
  })
}

/// The global file of attributes git reads in the worktree `root`: the file `core.attributesFile` names (`setting`), a
/// relative path from the root, `~/` from the home, none for an empty value; unset, `$XDG_CONFIG_HOME/git/attributes`
/// or `~/.config/git/attributes`
pub(crate) fn global_attributes(root: &Path, setting: AttributesFileSetting<'_>) -> GlobalAttributes {
  let home = || std::env::var_os("HOME").filter(|home| !home.is_empty()).map(PathBuf::from);
  let value = match setting {
    AttributesFileSetting::Unset => {
      let config = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .or_else(|| home().map(|home| home.join(".config")));
      return config.map_or(GlobalAttributes::NoFile, |config| GlobalAttributes::File(config.join("git/attributes")));
    }
    AttributesFileSetting::NoValue => return GlobalAttributes::Unplaced,
    AttributesFileSetting::Value("") => return GlobalAttributes::NoFile,
    AttributesFileSetting::Value(value) => value,
  };
  if let Some(rest) = value.strip_prefix('~') {
    let rest = match rest.strip_prefix('/') {
      Some(rest) => rest,
      None if rest.is_empty() => rest,
      // `~user/`
      None => return GlobalAttributes::Unplaced,
    };
    // git refuses `~/` without a home
    return home().map_or(GlobalAttributes::Unplaced, |home| GlobalAttributes::File(home.join(rest)));
  }
  if value.starts_with("%(") {
    return GlobalAttributes::Unplaced;
  }
  GlobalAttributes::File(root.join(value))
}

/// The files of attributes that decide how git converts a file of the working tree, as a key of what the probe read
/// under them: the `.gitattributes` of each directory of its path, `info/attributes` of the shared git directory, the
/// global and the system file (`with_attribute_files`). Each stamped once per preview; a `.gitattributes` of the working
/// tree only as a regular file, as git reads it (it follows no link there)
struct AttributeSources {
  root: PathBuf,
  /// `info/attributes`, the global and the system file with their stamps; `None` when the probe can't watch them
  fixed: Option<Vec<(PathBuf, Option<FileStamp>)>>,
  /// Per `.gitattributes` of the working tree, by its path from the root
  tree: HashMap<Vec<u8>, Option<FileStamp>>,
}

/// The key of the attribute sources of a path: a hash of their stamps, and when the newest of them changed; `watched`
/// false for sources the probe can't watch, so it answers for no file
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct AttributesKey {
  hash: u64,
  modified: Option<SystemTime>,
  watched: bool,
}

impl AttributesKey {
  /// Whether no source changed within the racy margin of `read_at`: as a file, one rewritten in place within the
  /// granularity of its time keeps its stamp
  fn is_trusted(&self, read_at: SystemTime) -> bool {
    self.watched && self.modified.is_none_or(|modified| modified + RACY_MARGIN <= read_at)
  }
}

impl AttributeSources {
  /// The sources of the preview of `repo_path`: `info_attributes`, the global file of `with_attribute_files` and the
  /// system file of the git binary; none of them when its operation placed no global file
  fn new(git_executor: &GitCommandExecutor, repo_path: &str, info_attributes: Option<&Path>, read: Option<&AttributeFiles>) -> Self {
    let stamp = |file: PathBuf| {
      let stamp = std::fs::metadata(&file).ok().map(|metadata| FileStamp::of(&metadata));
      (file, stamp)
    };
    let placed = git_executor.fact::<AttributeFiles>().or(read);
    let fixed = placed.filter(|files| files.path == repo_path).map(|files| {
      let system = git_executor.system_attributes(repo_path);
      info_attributes
        .map(Path::to_path_buf)
        .into_iter()
        .chain(files.global.clone())
        .chain(system)
        .map(stamp)
        .collect()
    });
    Self {
      root: PathBuf::from(repo_path),
      fixed,
      tree: HashMap::new(),
    }
  }

  /// The stamp of the `.gitattributes` at `name` (from the root), `None` without a regular file there
  fn tree_stamp(&mut self, name: &[u8]) -> Option<FileStamp> {
    let root = &self.root;
    self
      .tree
      .entry(name.to_vec())
      .or_insert_with(|| {
        let file = root.join(name.to_path().ok()?);
        std::fs::symlink_metadata(file)
          .ok()
          .filter(std::fs::Metadata::is_file)
          .map(|metadata| FileStamp::of(&metadata))
      })
      .clone()
  }

  /// The key of `path` (from the root), from the stamps of its sources
  fn key(&mut self, path: &[u8]) -> AttributesKey {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    let mut modified = None;
    let Some(fixed) = &self.fixed else {
      return AttributesKey {
        hash: 0,
        modified,
        watched: false,
      };
    };
    for (file, stamp) in fixed {
      std::hash::Hash::hash(&(file, stamp), &mut hasher);
      modified = modified.max(stamp.as_ref().and_then(|stamp| stamp.modified));
    }
    for name in attribute_files(path) {
      let stamp = self.tree_stamp(&name);
      std::hash::Hash::hash(&(&name, &stamp), &mut hasher);
      modified = modified.max(stamp.and_then(|stamp| stamp.modified));
    }
    AttributesKey {
      hash: std::hash::Hasher::finish(&hasher),
      modified,
      watched: true,
    }
  }

  /// Whether a `.gitattributes` of the directories of `path` is in the index (`index_ids`) but no regular file of the
  /// working tree: git then reads its index blob, `hash-object`, which reads no index, nothing
  fn lacks_a_tracked_file(&mut self, path: &[u8], index_ids: &HashMap<Vec<u8>, Option<IndexBlob>>) -> bool {
    attribute_files(path).any(|name| index_ids.get(&name).is_some_and(Option::is_some) && self.tree_stamp(&name).is_none())
  }
}

/// The `.gitattributes` of each directory of `path`, from the root, as the index names them
pub(crate) fn attribute_files(path: &[u8]) -> impl Iterator<Item = Vec<u8>> + '_ {
  let dirs = path.iter().enumerate().filter(|(_, byte)| **byte == b'/').map(|(i, _)| &path[..=i]);
  std::iter::once(&path[..0]).chain(dirs).map(|dir| [dir, b".gitattributes"].concat())
}

/// The blob of an index entry
#[derive(Debug, Clone, PartialEq, Eq)]
struct IndexBlob {
  id: String,
  size: u64,
}

/// A file the preview hashed
#[derive(Debug, Clone)]
struct HashedFile {
  stamp: FileStamp,
  read_at: SystemTime,
  /// The attribute sources it was hashed under: the filters and the conversion are theirs
  attributes: AttributesKey,
  /// Its blob id with the clean filters (`hash-object --stdin-paths`)
  id: String,
  /// The blob id of its bytes as they are (`commit_utils::file_blob_id`), read only once `id` differed from the old blob
  /// and the file has its length
  raw: Option<String>,
  /// Whether git keeps its bytes as they are when its blob holds them (`crlf::Conversion::keeps_a_crlf_blob`), read once
  /// it is the old blob as it is
  kept: Option<bool>,
}

/// How a hashed file compares with an old blob
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sameness {
  /// Its id with the clean filters is the blob
  Filtered,
  /// Its bytes as they are are the blob, its filtered id is another: git keeps such a file only by the safer autocrlf
  /// (`crlf`), which its attributes tell
  AsItIs,
  Differs,
  /// Only the id of its bytes as they are can tell, and it is not read
  Unread,
}

impl HashedFile {
  /// Whether this hash answers for the file now: the same stamp and attribute sources, neither changed within the racy
  /// margin of the hash
  fn answers(&self, stamp: &FileStamp, attributes: AttributesKey) -> bool {
    self.stamp == *stamp && self.attributes == attributes && self.stamp.is_trusted(self.read_at) && attributes.is_trusted(self.read_at)
  }

  fn compare(&self, old_id: &str) -> Sameness {
    if self.id == old_id {
      return Sameness::Filtered;
    }
    match &self.raw {
      Some(raw) if raw == old_id => Sameness::AsItIs,
      Some(_) => Sameness::Differs,
      None => Sameness::Unread,
    }
  }
}

impl LocalProbe {
  /// Forget the paths the update no longer changes, and the `.gitattributes` of no directory of theirs, so the probe
  /// stays as large as the update
  fn retain(&mut self, changed: &[ChangedPath]) {
    let paths: HashSet<&[u8]> = changed.iter().map(|c| c.path.as_slice()).collect();
    let sources: HashSet<Vec<u8>> = changed.iter().flat_map(|c| attribute_files(&c.path)).collect();
    self.index_ids.retain(|path, _| paths.contains(path.as_slice()) || sources.contains(path));
    self.files.retain(|path, _| paths.contains(path.as_slice()));
  }

  /// The path of the index file of the worktree, read once, and with it `info/attributes`
  fn index_path(&mut self, git_executor: &GitCommandExecutor, repo_path: &str) -> Result<String> {
    if let Some(path) = &self.index_path {
      return Ok(path.clone());
    }
    let path = match known_dirs(git_executor, repo_path) {
      Some(dirs) => dirs.git_path("index").to_string_lossy().into_owned(),
      None => git_executor.execute_command(&["rev-parse", "--path-format=absolute", "--git-path", "index"], repo_path)?,
    };
    self.info_attributes = Some(info_attributes_of(git_executor, repo_path, Path::new(&path)));
    self.index_path = Some(path.clone());
    Ok(path)
  }

  /// `core.sparseCheckout` and `core.attributesFile` of the worktree, from one `git config` read once: the global file
  /// of attributes lets the probe answer for a file in the check under the lock that the check before it hashed, for an
  /// operation that placed none on its executor (`with_attribute_files`, of a sync)
  fn read_config(&mut self, git_executor: &GitCommandExecutor, repo_path: &str) -> Result<&ProbeConfig> {
    if self.config.is_none() {
      let output = git_executor
        .cmd(&["config", "-z", "--get-regexp", r"^core\.(sparsecheckout|attributesfile)$"], repo_path)
        .accept(&[1])
        .text()?;
      // `<key>\n<value>\0`, or `<key>\0` without a value; the last one of a key wins
      let mut sparse_checkout = false;
      let mut attributes_file: Option<Option<String>> = None;
      for entry in output.split('\0').filter(|entry| !entry.is_empty()) {
        let (key, value) = entry.split_once('\n').map_or((entry, None), |(key, value)| (key, Some(value)));
        match key {
          "core.sparsecheckout" => sparse_checkout = value.is_none_or(is_true),
          "core.attributesfile" => attributes_file = Some(value.map(str::to_string)),
          _ => {}
        }
      }
      let setting = match &attributes_file {
        None => AttributesFileSetting::Unset,
        Some(None) => AttributesFileSetting::NoValue,
        Some(Some(value)) => AttributesFileSetting::Value(value),
      };
      let attributes = match global_attributes(Path::new(repo_path), setting) {
        GlobalAttributes::File(file) => Some(Some(file)),
        GlobalAttributes::NoFile => Some(None),
        GlobalAttributes::Unplaced => None,
      };
      self.config = Some(ProbeConfig {
        sparse_checkout,
        attributes: attributes.map(|global| AttributeFiles {
          path: repo_path.to_string(),
          global,
        }),
      });
    }
    Ok(self.config.as_ref().expect("read above"))
  }

  /// Whether the index holds what the preview does not model: a sparse checkout (its sparse directory entries and
  /// skip-worktree files, `core.sparseCheckout`), which only the exact dry run tells, or an unmerged entry on any path (a
  /// stash pop that conflicted, with no merge in progress), which makes a two-way `read-tree -m` refuse the whole index:
  /// its paths block every move. One `ls-files -u -z`, none again while the index file keeps the stamp it had when it
  /// found none
  fn index_state(&mut self, git_executor: &GitCommandExecutor, repo_path: &str) -> Result<IndexState> {
    if self.read_config(git_executor, repo_path)?.sparse_checkout {
      return Ok(IndexState::Sparse);
    }
    let index_path = self.index_path(git_executor, repo_path)?;
    // read before the entries: an index written meanwhile has another stamp, and the next check reads it again
    let stamp = std::fs::metadata(&index_path).ok().map(|metadata| FileStamp::of(&metadata));
    if stamp.is_some() && self.merged_index == stamp {
      return Ok(IndexState::Modelled);
    }
    self.merged_index = None;
    // `<mode> <id> <stage>\t<path>\0`, a path once per stage
    let output = git_executor.cmd(&["ls-files", "-u", "-z"], repo_path).bytes()?;
    let mut unmerged: Vec<String> = Vec::new();
    for path in output.split(|&b| b == 0).filter_map(|entry| entry.split_once_str("\t").map(|(_, path)| path)) {
      let path = display_path(path);
      if unmerged.last() != Some(&path) {
        unmerged.push(path);
      }
    }
    if !unmerged.is_empty() {
      debug!(?unmerged, "the index has unmerged entries: git updates no file");
      return Ok(IndexState::Unmerged(unmerged));
    }
    self.merged_index = stamp;
    Ok(IndexState::Modelled)
  }
}

fn preview_cache() -> &'static PreviewCache {
  static CACHE: OnceLock<PreviewCache> = OnceLock::new();
  CACHE.get_or_init(PreviewCache::default)
}

/// The reflog message of an update, without `REFLOG_PREFIX`; `check_update_undo` looks for it
pub const UPDATE_OPERATION: &str = "update project";

/// A move of HEAD that the files follow, by the reflog messages of the move and of its undo (without `REFLOG_PREFIX`):
/// the undo and the finish of an interrupted move look for them
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MoveOperation {
  pub done: &'static str,
  pub undo: &'static str,
}

/// Update Project and its undo
pub const UPDATE: MoveOperation = MoveOperation {
  done: UPDATE_OPERATION,
  undo: UNDO_OPERATION,
};

/// `brd pick` (of the target and of the worktree that follows it) and its undo
pub const PICK: MoveOperation = MoveOperation { done: "pick", undo: "undo pick" };

/// The unapply of a virtual branch (`unapply`) and its undo
pub const UNAPPLY: MoveOperation = MoveOperation {
  done: "unapply",
  undo: "undo unapply",
};

/// The drop of commits for good (`brd drop`, the app's Drop Commit) and its undo
pub const DROP: MoveOperation = MoveOperation { done: "drop", undo: "undo drop" };

/// The reapply of an unapplied branch (`reapply`) and its undo
pub const REAPPLY: MoveOperation = MoveOperation {
  done: "reapply",
  undo: "undo reapply",
};

/// Every move the files follow: the finish of an interrupted one accepts their messages
const MOVE_OPERATIONS: [MoveOperation; 5] = [UPDATE, PICK, UNAPPLY, REAPPLY, DROP];

/// The fork point of `commit` in the reflog of `branch`, whose tip is `tip`, without a value that only a move of brd put
/// into the reflog and that its rollback or its undo took back (`undone_move_base`): a fast-forward pick that rolled
/// back left the source's own tip there, and `merge-base --fork-point` would answer that tip, so the range of the source
/// would be empty and a follow would drop its commits. Such a value gives way to the value before the move, when the
/// move only added commits to it. A fork point on the tip's history is no undone move: one `merge-base --is-ancestor`,
/// none when it is `on_tip`, a commit the caller found on that history; only another one costs a read of the reflog
pub(crate) fn branch_fork_point(git_executor: &GitCommandExecutor, repo_path: &str, branch: &str, tip: &str, commit: &str, on_tip: Option<&str>) -> Result<Option<String>> {
  let reflog_ref = format!("refs/heads/{branch}");
  let Some(found) = fork_point(git_executor, repo_path, &reflog_ref, commit)? else {
    return Ok(None);
  };
  // `on_tip`: a commit the caller found on the history of `tip` already
  if on_tip == Some(found.as_str()) || is_ancestor(git_executor, repo_path, &found, tip)? {
    return Ok(Some(found));
  }
  // `<selector>\0<new value>\0<message>` per entry, newest first; a reflog message is one line
  let lines = git_executor.execute_command_lines(&["log", "-g", "--format=%gd%x00%H%x00%gs", &reflog_ref, "--"], repo_path)?;
  let entries: Vec<ReflogEntry> = lines.iter().filter_map(|line| ReflogEntry::parse(line)).collect();
  if let Some(before) = undone_move_base(&entries, &found)
    && is_ancestor(git_executor, repo_path, &before, &found)?
  {
    info!(%branch, fork_point = %found, base = %before, "the fork point is a move that was rolled back or undone");
    return Ok(Some(before));
  }
  Ok(Some(found))
}

/// An entry of a reflog
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ReflogEntry {
  /// `n` of `<ref>@{n}`: 0 is the newest
  pub index: usize,
  /// The value the entry moved the ref to
  pub id: String,
  pub message: String,
}

impl ReflogEntry {
  /// `<ref>@{<n>}\0<id>\0<message>`
  fn parse(line: &str) -> Option<Self> {
    let mut fields = line.splitn(3, '\0');
    let (selector, id, message) = (fields.next()?, fields.next()?, fields.next()?);
    let index = selector.rsplit_once("@{")?.1.strip_suffix('}')?.parse().ok()?;
    Some(Self {
      index,
      id: id.to_string(),
      message: message.to_string(),
    })
  }
}

/// The value before the moves that put `value` into the reflog `entries` (newest first), when each of them was undone:
/// every entry that moved the ref to `value` is a move of `MOVE_OPERATIONS`, and the entry right after it is its
/// rollback (`<move> rolled back`) or its undo, back to the value before it. `None` when an entry put `value` there
/// otherwise (the user, a rewrite, a rollback or an undo itself), when the newest entry is one of them (the ref is
/// there), or when the indices around one are not consecutive: `log -g` skips an entry whose commit is gone, so the
/// next entry is unknown
pub(crate) fn undone_move_base(entries: &[ReflogEntry], value: &str) -> Option<String> {
  let mut before = None;
  for (position, entry) in entries.iter().enumerate().filter(|(_, entry)| entry.id == value) {
    let message = entry.message.strip_prefix(REFLOG_PREFIX)?;
    let operation = MOVE_OPERATIONS.iter().find(|operation| operation.done == message)?;
    let newer = &entries[position.checked_sub(1)?];
    let older = entries.get(position + 1)?;
    if newer.index + 1 != entry.index || entry.index + 1 != older.index || newer.id != older.id {
      return None;
    }
    let undone = newer.message.strip_prefix(REFLOG_PREFIX)?;
    if undone != operation.undo && undone != format!("{} rolled back", operation.done) {
      return None;
    }
    before.get_or_insert_with(|| older.id.clone());
  }
  before
}

/// How a message names the operation of a move: `pick`, `unapply`, `reapply`, `drop` or `update`
fn noun(operation: &str) -> &'static str {
  [PICK, UNAPPLY, REAPPLY, DROP]
    .into_iter()
    .find(|move_| operation.contains(move_.done))
    .map_or("update", |move_| move_.done)
}

/// `a pick`, `an unapply`: a move as a message names it with its article
fn with_article(operation: &str) -> String {
  let noun = noun(operation);
  let article = if noun.starts_with(['a', 'e', 'i', 'o', 'u']) { "an" } else { "a" };
  format!("{article} {noun}")
}

/// Move the branch to the checked update, then let the index and the working tree follow. If the files can't follow
/// (a file changed since the check), the branch moves back and nothing is changed. The caller holds the repository
/// lock for the move only: what the update did (`MovedUpdate::report`) is read after the release
#[instrument(skip(git_executor, plan), fields(branch = %plan.check.branch))]
pub fn apply_update<'a>(git_executor: &GitCommandExecutor, repo_path: &str, plan: &'a UpdatePlan) -> Result<MovedUpdate<'a>> {
  let (UpdateState::Clean { kind }, Some(new_head)) = (&plan.check.state, &plan.new_head) else {
    bail!("Nothing to apply: the update is not clean");
  };
  if plan.purpose == CheckPurpose::Preview {
    bail!("A preview check can't be applied");
  }
  if plan.blocks_unchecked {
    bail!("The local changes of this check are not read yet: recheck_update under the lock first");
  }
  let check = &plan.check;
  let mut with = RefTransaction::new();
  if let Some(signed) = &plan.signed {
    signed.delete_temp_refs(&mut with);
  }
  let none = RefTransaction::new();
  move_branch_and_files_carrying(
    git_executor,
    repo_path,
    &FileMove {
      head_ref: &HeadRef::of(&check.branch),
      head: &check.head,
      new_head,
      files_change: plan.files_change,
      refreshed: plan.index_refreshed,
      operation: UPDATE_OPERATION,
      with: &with,
      rollback_with: &none,
    },
  )?;
  info!(?kind, %new_head, "updated the branch");
  Ok(MovedUpdate { plan, kind: *kind, new_head })
}

/// An update that `apply_update` moved: the branch and the files are at its new head
#[derive(Debug)]
#[must_use = "report what the update did"]
pub struct MovedUpdate<'a> {
  plan: &'a UpdatePlan,
  kind: UpdateKind,
  new_head: &'a str,
}

impl MovedUpdate<'_> {
  /// What the update did, read on the ids the move froze, so it needs no repository lock: the notes of the commits it
  /// resolved by words (an audit record) and how many commits it replayed and dropped as upstream already
  pub fn report(self, git_executor: &GitCommandExecutor, repo_path: &str) -> Result<AppliedUpdate> {
    let check = &self.plan.check;
    write_resolved_notes(git_executor, repo_path, &check.resolved_by_words);
    let (replayed, dropped_already_upstream) = match self.kind {
      UpdateKind::FastForward => (0, 0),
      UpdateKind::Rebase => {
        let replayed = count(git_executor, repo_path, &[self.new_head, &format!("^{}", check.upstream_head)])?;
        let mut revs = vec![check.head.clone(), format!("^{}", check.upstream_head)];
        revs.extend(self.plan.excluded.iter().map(|rev| format!("^{rev}")));
        let local = count(git_executor, repo_path, &revs.iter().map(String::as_str).collect::<Vec<_>>())?;
        (replayed, local.saturating_sub(replayed))
      }
    };
    debug!(replayed, dropped_already_upstream, "counted the update");
    Ok(AppliedUpdate {
      kind: self.kind,
      new_head: self.new_head.to_string(),
      replayed,
      dropped_already_upstream,
    })
  }
}

/// The notes of the commits an applied update resolved by words (`RESOLVE_NOTES_REF`), as a resolve session writes
/// them: an audit record, so a failure only leaves them out
fn write_resolved_notes(git_executor: &GitCommandExecutor, repo_path: &str, resolved: &[UpdateResolvedCommit]) {
  let notes: Vec<(String, String)> = resolved.iter().map(|commit| (commit.new_id.clone(), resolve_note(commit))).collect();
  if let Err(e) = write_notes_to_refs(git_executor, repo_path, &[(RESOLVE_NOTES_REF, &notes)]) {
    tracing::warn!(error = %e, "failed to write the notes of the commits resolved by words");
  }
}

/// The reflog message of the undo of an update, without `REFLOG_PREFIX`
const UNDO_OPERATION: &str = "undo update";

/// A checked undo of an update: the move of the checked out branch from the update's new head back to its previous
/// head, the files following. Only `check_update_undo` builds one, and `apply_update_undo` applies it with its own
/// reflog message, so no other crate can move HEAD to another commit through the working-tree exemption
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateUndo {
  head_ref: HeadRef,
  operation: MoveOperation,
  /// The update's new head, where HEAD is
  head: String,
  /// The update's previous head, where HEAD moves
  new_head: String,
  blocked: Vec<String>,
  files_change: bool,
}

impl UpdateUndo {
  /// The checked out branch; `HEAD` for the detached HEAD of a worktree that followed a pick
  pub fn branch(&self) -> &str {
    self.head_ref.name()
  }

  /// The commit HEAD is at, which the undo moves it back from
  pub fn head(&self) -> &str {
    &self.head
  }

  /// Whether the files follow the undo: the index and the working tree change
  pub const fn files_change(&self) -> bool {
    self.files_change
  }

  /// The move of the working tree of `worktree` that the undo applies, when its files follow
  pub fn worktree_move(&self, worktree: &str) -> Option<WorktreeMove> {
    self.files_change.then(|| WorktreeMove {
      worktree: worktree.to_string(),
      from: self.head.clone(),
      to: self.new_head.clone(),
      branch: self.head_ref.branch().map(str::to_string),
    })
  }

  /// The local paths that stop the files from following, as `UpdateState::Blocked` lists them; empty if they can
  pub fn blocked(&self) -> &[String] {
    &self.blocked
  }
}

/// What `check_update_undo` found
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UndoCheck {
  /// The update is the last move of the branch: the undo can be applied, or is blocked
  Ready(UpdateUndo),
  /// The branch is back at the previous head by the undo of this update, the last move of the branch
  AlreadyUndone { branch: String },
}

/// The update of a token is not the last move of the branch
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub struct NotAnUpdate {
  pub message: String,
}

/// Local changes sit on paths the undo of a move would write (an update, a pick, an unapply, a reapply); nothing was
/// changed
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("Uncommitted, staged or untracked files sit on paths the undo would write: {}", .paths.join(", "))]
pub struct UndoBlocked {
  pub paths: Vec<String>,
}

/// Check the undo of an update that moved the checked out branch from `previous_head` to `new_head`: the move back,
/// with the old and the new tree swapped, so the dry run refuses every path changed since the update and an ignored
/// file in the way of a file that comes back. The last entry of the branch's reflog must be that update
/// (`NotAnUpdate` otherwise), so a token can't move the branch to any other commit; HEAD elsewhere is `HeadMoved`.
/// When the last two entries are this update and its undo, the undo is done already (`UndoCheck::AlreadyUndone`). A
/// detached HEAD, which only an update onto a local branch moves (a lease, `UpstreamRef::local`), is undone by the
/// reflog of `HEAD`
#[instrument(skip(git_executor))]
pub fn check_update_undo(git_executor: &GitCommandExecutor, repo_path: &str, previous_head: &str, new_head: &str) -> Result<UndoCheck> {
  let head_ref = HeadRef::read(git_executor, repo_path)?;
  check_move_undo(git_executor, repo_path, UPDATE, &head_ref, previous_head, new_head)
}

/// `check_update_undo` of a move of `head_ref` by `operation`, whose guards passed: the last entry of the reflog of the
/// branch (of `HEAD` when detached) must be that move
pub(crate) fn check_move_undo(
  git_executor: &GitCommandExecutor,
  repo_path: &str,
  operation: MoveOperation,
  head_ref: &HeadRef,
  previous_head: &str,
  new_head: &str,
) -> Result<UndoCheck> {
  let name = head_ref.name().to_string();
  // `<new id>\0<message>` per entry, newest first; the move and the undo write the reflog (`--create-reflog`)
  let (output, exit_code) = git_executor.execute_command_with_status(&["log", "-g", "-n2", "--format=%H%x00%gs", &head_ref.reflog_ref(), "--"], repo_path)?;
  let entries: Vec<(&str, &str)> = if exit_code == 0 {
    output.lines().filter_map(|line| line.split_once('\0')).collect()
  } else {
    Vec::new()
  };
  let [move_message, undo_message] = [operation.done, operation.undo].map(|operation| format!("{REFLOG_PREFIX}{operation}"));
  let actual = git_executor.execute_command(&["rev-parse", "HEAD^{commit}"], repo_path)?;
  if actual == previous_head && matches!(entries.as_slice(), [(to, message), (from, _)] if *to == previous_head && *message == undo_message && *from == new_head) {
    return Ok(UndoCheck::AlreadyUndone { branch: name });
  }
  if actual != new_head {
    return Err(anyhow::Error::new(HeadMoved {
      branch: name,
      expected: new_head.to_string(),
      actual,
    }));
  }
  // the value before the last entry: also for a reflog that the move started (`--create-reflog`), with one entry
  let is_that_move = matches!(entries.first(), Some((to, message)) if *to == new_head && *message == move_message)
    && resolve_commit(git_executor, repo_path, &format!("{}@{{1}}", head_ref.reflog_ref()))?.as_deref() == Some(previous_head);
  if !is_that_move {
    return Err(anyhow::Error::new(NotAnUpdate {
      message: format!(
        "The last move of {name} is not {} from {} to {}; only the last {} can be undone",
        with_article(operation.done),
        crate::revs::short_id(previous_head),
        crate::revs::short_id(new_head),
        noun(operation.done)
      ),
    }));
  }
  let changed = changed_paths(git_executor, repo_path, new_head, previous_head)?;
  let blocked = if changed.is_empty() {
    Vec::new()
  } else {
    blocking_paths(git_executor, repo_path, new_head, previous_head, &changed)?
  };
  Ok(UndoCheck::Ready(UpdateUndo {
    head_ref: head_ref.clone(),
    operation,
    head: new_head.to_string(),
    new_head: previous_head.to_string(),
    blocked,
    files_change: !changed.is_empty(),
  }))
}

/// Move the branch back as checked (`branch-deck: undo update`, `undo pick`), then let the index and the working tree
/// follow; refused while local changes block it. If the files can't follow (a file changed since the check), the branch
/// moves forward again and nothing is changed
#[instrument(skip(git_executor))]
pub fn apply_update_undo(git_executor: &GitCommandExecutor, repo_path: &str, undo: &UpdateUndo) -> Result<()> {
  apply_move_undo_with(git_executor, repo_path, undo, &RefTransaction::new(), &RefTransaction::new())
}

/// `apply_update_undo` with more ref changes in the move back and in its rollback: the unapplied branch that the undo of
/// an unapply deletes and the undo of a reapply creates again
pub(crate) fn apply_move_undo_with(git_executor: &GitCommandExecutor, repo_path: &str, undo: &UpdateUndo, with: &RefTransaction, rollback_with: &RefTransaction) -> Result<()> {
  if !undo.blocked.is_empty() {
    bail!("Local changes block the undo: {}", undo.blocked.join(", "));
  }
  move_branch_and_files_carrying(
    git_executor,
    repo_path,
    &FileMove {
      head_ref: &undo.head_ref,
      head: &undo.head,
      new_head: &undo.new_head,
      files_change: undo.files_change,
      refreshed: false,
      operation: undo.operation.undo,
      with,
      rollback_with,
    },
  )
}

/// A guard of an update or its undo refused before anything was read or written
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum GuardRefusal {
  /// A rebase, merge, cherry-pick or revert is in progress
  #[error("{0}")]
  OperationInProgress(String),
  /// HEAD is detached
  #[error("{0}")]
  DetachedHead(String),
  /// The checked out branch, by its full name, is one Branch Deck writes under the branch prefix (a virtual, an archived,
  /// an unapplied or a stack branch): an update would rebase a copy, not the user's branch
  #[error("Not updated: {0} is a branch Branch Deck manages; check out the baseline's branch")]
  ManagedBranch(String),
}

impl GuardRefusal {
  /// The code of the refusal, the same in `bd` and in the app
  pub const fn code(&self) -> ErrorCode {
    match self {
      Self::OperationInProgress(_) => ErrorCode::OperationInProgress,
      Self::DetachedHead(_) => ErrorCode::DetachedHead,
      Self::ManagedBranch(_) => ErrorCode::ManagedBranch,
    }
  }
}

/// The guards of an update and of its undo: no operation in progress, HEAD on a branch. Returns the branch; a refusal
/// is a `GuardRefusal`
pub fn check_update_guards(git_executor: &GitCommandExecutor, repo_path: &str) -> Result<String> {
  ensure_no_operation_in_progress(git_executor, repo_path).map_err(|e| anyhow::Error::new(GuardRefusal::OperationInProgress(format!("{e:#}"))))?;
  current_branch(git_executor, repo_path)?.ok_or_else(|| anyhow::Error::new(GuardRefusal::DetachedHead(DetachedHead.to_string())))
}

/// `check_update_guards` of a caller that read the branch of HEAD a moment ago (`branch`, `None` for a detached HEAD):
/// no `symbolic-ref` again
pub fn check_update_guards_on(git_executor: &GitCommandExecutor, repo_path: &str, branch: Option<&str>) -> Result<String> {
  ensure_no_operation_in_progress(git_executor, repo_path).map_err(|e| anyhow::Error::new(GuardRefusal::OperationInProgress(format!("{e:#}"))))?;
  branch
    .map(str::to_string)
    .ok_or_else(|| anyhow::Error::new(GuardRefusal::DetachedHead(DetachedHead.to_string())))
}

/// HEAD is no longer on the branch the move was checked for: a `git switch` since the check; nothing was changed
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("HEAD is {} now, not on {expected}; nothing was changed", .actual.as_deref().map_or_else(|| "detached".to_string(), |actual| format!("on {actual}")))]
pub struct BranchSwitched {
  pub expected: String,
  /// The branch HEAD is on now; `None` for a detached HEAD
  pub actual: Option<String>,
}

/// `BranchSwitched` unless HEAD is on `branch`
pub(crate) fn ensure_head_on(git_executor: &GitCommandExecutor, repo_path: &str, branch: &str) -> Result<()> {
  let actual = current_branch(git_executor, repo_path)?;
  if actual.as_deref() == Some(branch) {
    return Ok(());
  }
  Err(anyhow::Error::new(BranchSwitched {
    expected: branch.to_string(),
    actual,
  }))
}

/// HEAD of a worktree that followed a pick was detached, and is on a branch now: a `git switch` since the check;
/// nothing was changed
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("HEAD is on {actual} now, no longer detached; nothing was changed")]
pub struct HeadAttached {
  pub actual: String,
}

/// What a move of HEAD moves: the branch HEAD is on (the transaction updates `HEAD` with deref, so git moves the
/// branch), or a detached HEAD itself (`option no-deref`): the worktree of a `brd pick --follow`
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum HeadRef {
  Branch(String),
  Detached,
}

impl HeadRef {
  /// HEAD of the worktree of `repo_path` as it is now, after the guard that no rebase, merge, cherry-pick or revert is
  /// in progress there (`GuardRefusal`): the state files are per worktree
  pub(crate) fn read(git_executor: &GitCommandExecutor, repo_path: &str) -> Result<Self> {
    ensure_no_operation_in_progress(git_executor, repo_path).map_err(|e| anyhow::Error::new(GuardRefusal::OperationInProgress(format!("{e:#}"))))?;
    Ok(current_branch(git_executor, repo_path)?.map_or(Self::Detached, Self::Branch))
  }

  /// The `HeadRef` that `name` names: `HEAD` is a detached HEAD (git refuses a branch of that name), any other name a
  /// branch. A check and a resolve session record what they read this way
  pub(crate) fn of(name: &str) -> Self {
    if name == "HEAD" { Self::Detached } else { Self::Branch(name.to_string()) }
  }

  /// The branch; `None` when detached
  pub(crate) fn branch(&self) -> Option<&str> {
    match self {
      Self::Branch(branch) => Some(branch),
      Self::Detached => None,
    }
  }

  /// The branch, or `HEAD` when detached: how messages name what moved
  pub(crate) fn name(&self) -> &str {
    match self {
      Self::Branch(branch) => branch,
      Self::Detached => "HEAD",
    }
  }

  /// The ref whose reflog records the moves: the branch, or `HEAD`
  fn reflog_ref(&self) -> String {
    match self {
      Self::Branch(branch) => format!("refs/heads/{branch}"),
      Self::Detached => "HEAD".to_string(),
    }
  }

  /// `BranchSwitched` unless HEAD is still on the branch; `HeadAttached` unless it is still detached
  fn ensure(&self, git_executor: &GitCommandExecutor, repo_path: &str) -> Result<()> {
    match self {
      Self::Branch(branch) => ensure_head_on(git_executor, repo_path, branch),
      Self::Detached => match current_branch(git_executor, repo_path)? {
        None => Ok(()),
        Some(actual) => Err(anyhow::Error::new(HeadAttached { actual })),
      },
    }
  }

  /// The move of HEAD from `old` to `new` in `transaction`
  fn update<'a>(&self, transaction: &'a mut RefTransaction, new: &str, old: &str) -> &'a mut RefTransaction {
    match self {
      Self::Branch(_) => transaction.update("HEAD", new, Some(old)),
      Self::Detached => transaction.update_no_deref("HEAD", new, Some(old)),
    }
  }
}

/// Move HEAD from `head` to `new_head`, then let the index and the working tree follow. The transaction updates `HEAD`
/// itself (deref), so git moves the branch HEAD points at, the one whose files the update writes. That must be
/// `branch`, the one checked: after `prepare` git holds the locks of HEAD and of the branch, and `symbolic-ref HEAD`,
/// read under them, decides between `commit` and `abort` (`RefTransaction::commit_while`). A `git switch` can't change
/// HEAD while the locks are held, so a switch at any point since the check is `BranchSwitched` with nothing changed.
/// (git refuses `symref-verify HEAD` next to either form of the update.) No read of HEAD comes before the transaction:
/// when `prepare` fails (a switch to a branch at another commit fails its old value), HEAD is read once more, so the
/// switch is still `BranchSwitched`. If the files can't follow, the branch moves back under the same check and the
/// error says that nothing was changed
/// A detached HEAD (`HeadRef::Detached`) moves the same way: `option no-deref`, and under the locks HEAD must still be
/// detached (`HeadAttached`).
pub(crate) fn move_branch_and_files(
  git_executor: &GitCommandExecutor,
  repo_path: &str,
  head_ref: &HeadRef,
  head: &str,
  new_head: &str,
  files_change: bool,
  operation: &str,
) -> Result<()> {
  let none = RefTransaction::new();
  move_branch_and_files_carrying(
    git_executor,
    repo_path,
    &FileMove {
      head_ref,
      head,
      new_head,
      files_change,
      refreshed: false,
      operation,
      with: &none,
      rollback_with: &none,
    },
  )
}

/// `move_branch_and_files` with more ref changes in the move and in its rollback (`FileMove::with`): the unapplied
/// branch that an unapply creates and a reapply deletes, in the transaction that moves HEAD
pub(crate) fn move_branch_and_files_carrying(git_executor: &GitCommandExecutor, repo_path: &str, move_: &FileMove<'_>) -> Result<()> {
  let &FileMove {
    head_ref,
    head,
    new_head,
    files_change,
    refreshed,
    operation,
    ..
  } = move_;
  // the mark of files that have not followed yet: created with the move, deleted when they did or with the rollback
  let mut with = RefTransaction::new();
  with.extend(move_.with);
  let mut rollback_with = RefTransaction::new();
  rollback_with.extend(move_.rollback_with);
  let worktree = if files_change { Some(current_worktree(git_executor, repo_path)?) } else { None };
  let pending = worktree.as_ref().map(|worktree| {
    let pending = pending_ref(worktree);
    with.create(&pending, head);
    rollback_with.delete(&pending, Some(head));
    pending
  });
  // the git dir is known: a lock of another process is waited for before the branch moves
  let lock = worktree.as_ref().map_or_else(
    || IndexLock::of(git_executor, repo_path),
    |worktree| IndexLock::at(git_executor, repo_path, &worktree.git_dir),
  );
  move_with_index_lock(
    git_executor,
    repo_path,
    &lock,
    &FileMove {
      head_ref,
      head,
      new_head,
      files_change,
      refreshed,
      operation,
      with: &with,
      rollback_with: &rollback_with,
    },
  )?;
  if let Some(pending) = pending {
    let mut done = RefTransaction::new();
    done.delete(&pending, Some(head));
    // the files followed: a failure here only leaves the mark, which the next update clears
    if let Err(e) = done.commit(git_executor, repo_path, &format!("{operation} files followed")) {
      tracing::warn!(error = %format!("{e:#}"), "can't delete the mark of the pending files");
    }
  }
  Ok(())
}

/// The refs that mark an update, a pick (or their undo) whose files have not followed the move of HEAD yet, one per
/// worktree: `<prefix><worktree id>`, pointing at the commit the index and the files are at
pub const PENDING_UPDATE_PREFIX: &str = "refs/branch-deck/update-pending/";

/// The mark of pending files of `worktree`
fn pending_ref(worktree: &Worktree) -> String {
  format!("{PENDING_UPDATE_PREFIX}{}", worktree.id)
}

/// An update or its undo of this worktree moved the branch, but a crash stopped it before the files followed; the mark
/// points at the commit the files are at. `None` without one. Reads only
pub fn pending_update(git_executor: &GitCommandExecutor, repo_path: &str) -> Result<Option<String>> {
  resolve_commit(git_executor, repo_path, &pending_mark(git_executor, repo_path)?)
}

/// The full name of the mark of pending files of the worktree of `repo_path`, which exists only while a move of it
/// waits for its files: a check of a move before the repository lock assumes it absent, and the witness under the lock
/// reads it with HEAD (`history_rewrite::repository_lock::lock_prepared_move`). No process with the directories known
pub fn pending_mark(git_executor: &GitCommandExecutor, repo_path: &str) -> Result<String> {
  Ok(pending_ref(&current_worktree(git_executor, repo_path)?))
}

/// The files of an interrupted update can't be finished here: the branch moved on since; nothing was changed
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub struct PendingUpdate {
  pub message: String,
}

/// Finish an update, a pick (or their undo) that a crash stopped between the move of HEAD and its files: when the last
/// move of the branch (of `HEAD` when detached: a worktree that followed a pick) is that move, from the mark's commit
/// to HEAD, the files follow now through the guarded update (`files_follow`: refused with `FilesBlocked` and the branch
/// moved back when local changes are in the way), or only the mark goes when they did follow already. Anything else is
/// `PendingUpdate`. Returns the commits `(from, to)` when a mark was there; runs under the repository lock before every
/// update, pick and undo
pub fn finish_pending_update(git_executor: &GitCommandExecutor, repo_path: &str) -> Result<Option<(String, String)>> {
  let pending = pending_ref(&current_worktree(git_executor, repo_path)?);
  let Some(from) = resolve_commit(git_executor, repo_path, &pending)? else {
    return Ok(None);
  };
  let head_ref = HeadRef::read(git_executor, repo_path)?;
  let name = head_ref.name();
  let head = git_executor.execute_command(&["rev-parse", "HEAD^{commit}"], repo_path)?;
  // `<new id>\0<message>` of the last move of the branch, then the value before it
  let (last, _) = git_executor.execute_command_with_status(&["log", "-g", "-n1", "--format=%H%x00%gs", &head_ref.reflog_ref(), "--"], repo_path)?;
  let before = resolve_commit(git_executor, repo_path, &format!("{}@{{1}}", head_ref.reflog_ref()))?;
  let operation = last
    .split_once('\0')
    .filter(|(to, _)| *to == head)
    .and_then(|(_, message)| message.strip_prefix(REFLOG_PREFIX))
    .and_then(|message| {
      MOVE_OPERATIONS
        .iter()
        .flat_map(|operation| [operation.done, operation.undo])
        .find(|operation| *operation == message)
    })
    .filter(|_| before.as_deref() == Some(from.as_str()));
  let Some(operation) = operation else {
    return Err(anyhow::Error::new(PendingUpdate {
      message: format!(
        "An update or pick of {name} was interrupted before its files followed (they are at {}), and {name} moved since. Look at \
         `git status` with the user; `git update-ref -d {pending} {from}` removes the mark",
        crate::revs::short_id(&from)
      ),
    }));
  };
  let changed = changed_paths(git_executor, repo_path, &from, &head)?;
  if !changed.is_empty() && index_left_behind(git_executor, repo_path, &changed)? {
    let mut rollback_with = RefTransaction::new();
    rollback_with.delete(&pending, Some(&from));
    files_follow(git_executor, repo_path, &head_ref, &from, &head, &changed, operation, &rollback_with)?;
  }
  let mut done = RefTransaction::new();
  done.delete(&pending, Some(&from));
  done.commit(git_executor, repo_path, "update files followed")?;
  info!(%name, operation, "the files of an interrupted move followed");
  Ok(Some((from, head)))
}

/// Whether the index still holds the old side of a changed path (`cat-file --batch-check` of `:<path>`): the files did
/// not follow a move. A path that is neither side (staged since) counts as followed
pub(crate) fn index_left_behind(git_executor: &GitCommandExecutor, repo_path: &str, changed: &[ChangedPath]) -> Result<bool> {
  let input = index_names(changed.iter().map(|c| c.path.as_slice()));
  let output = git_executor.cmd(&["cat-file", "--batch-check=%(objectname)", "-Z"], repo_path).stdin(&input).bytes()?;
  Ok(
    changed
      .iter()
      .zip(output.split(|&b| b == 0))
      .any(|(c, id)| if c.was_added() { id.ends_with(b" missing") } else { id == c.old_id().as_bytes() }),
  )
}

/// `:<path>\0` per path, the names of their index entries for `cat-file -Z`, the path bytes as git stores them
fn index_names<'a>(paths: impl Iterator<Item = &'a [u8]>) -> Vec<u8> {
  let mut input = Vec::new();
  for path in paths {
    input.push(b':');
    input.extend_from_slice(path);
    input.push(0);
  }
  input
}

/// A move of `move_branch_and_files_with`
pub(crate) struct FileMove<'a> {
  pub head_ref: &'a HeadRef,
  pub head: &'a str,
  pub new_head: &'a str,
  pub files_change: bool,
  /// The exact check of the move refreshed the stat data of the user's index right before it, under the same lock
  /// (`Refresh::Index`): the move refreshes it no more
  pub refreshed: bool,
  pub operation: &'a str,
  /// More ref changes in the transaction of the move (the state of a resolve session, its notes)
  pub with: &'a RefTransaction,
  /// The changes that undo `with`, in the transaction that moves the branch back
  pub rollback_with: &'a RefTransaction,
}

/// `move_branch_and_files` with more ref changes in the move and in its rollback, without the mark of pending files:
/// the finish of a resolve session (`update_resolve`) moves its state with the branch. Only this module,
/// `update_resolve`, `pick`, `unapply` and `reapply` move a HEAD that the files follow (`MOVE_CALLERS` of
/// `worktree_safety_test.rs`)
pub(crate) fn move_branch_and_files_with(git_executor: &GitCommandExecutor, repo_path: &str, move_: &FileMove<'_>) -> Result<()> {
  move_with_index_lock(git_executor, repo_path, &IndexLock::of(git_executor, repo_path), move_)
}

/// `move_branch_and_files_with` through `lock`, the index lock of the worktree. When the files change, they are
/// prepared before the branch moves (`WorktreeUpdate::prepare`): the index of the paths the move changes, with the
/// index lock taken by this process and held until the index followed, so a lock of another process is waited for
/// while nothing has moved (`IndexLocked`, the code `locked`, when it stays); then the CAS move, then the files and
/// the index. Where the whole index merges instead, the wait and the refresh of the stat data come before the CAS
/// move and `read-tree -m -u` waits too: a lock that stays past its wait moves the branch back
fn move_with_index_lock(git_executor: &GitCommandExecutor, repo_path: &str, lock: &IndexLock<'_>, move_: &FileMove<'_>) -> Result<()> {
  let &FileMove {
    head_ref,
    head,
    new_head,
    files_change,
    refreshed,
    operation,
    with,
    rollback_with,
  } = move_;
  let name = head_ref.name();
  let files = if files_change {
    Some(WorktreeUpdate::prepare(git_executor, repo_path, head, new_head, lock, refreshed).map_err(|e| index_error(e, operation, "nothing was changed"))?)
  } else {
    None
  };
  let head_as_checked = || head_ref.ensure(git_executor, repo_path);
  let mut transaction = RefTransaction::new();
  head_ref.update(&mut transaction, new_head, head).create_reflog().extend(with);
  if let Err(e) = transaction.commit_while(git_executor, repo_path, operation, head_as_checked) {
    if e.downcast_ref::<BranchSwitched>().is_some() || e.downcast_ref::<HeadAttached>().is_some() {
      return Err(e);
    }
    // `prepare` failed before the check ran: a switch to a branch at another commit fails the old value of HEAD
    if let Err(switched) = head_ref.ensure(git_executor, repo_path)
      && (switched.downcast_ref::<BranchSwitched>().is_some() || switched.downcast_ref::<HeadAttached>().is_some())
    {
      return Err(switched);
    }
    let actual = git_executor.execute_command(&["rev-parse", "HEAD"], repo_path).unwrap_or_default();
    if !actual.is_empty() && actual != head {
      return Err(anyhow::Error::new(HeadMoved {
        branch: name.to_string(),
        expected: head.to_string(),
        actual,
      }));
    }
    if let Some(lock) = held_ref_lock(git_executor, repo_path, head_ref) {
      return Err(anyhow::Error::new(RefLocked { path: lock }));
    }
    bail!("{name} changed during the {}, nothing was changed: {e:#}", noun(operation));
  }

  if let Some(files) = files
    && let Err(e) = files.apply()
  {
    // the files are at the new commit and could not be taken back: the branch stays with them, and the mark of the
    // move, where it has one, lets the next update or pick finish it
    if e.downcast_ref::<IndexLeftBehind>().is_some() {
      return Err(e.context(format!("The {} of {name} is not finished", noun(operation))));
    }
    let undo = MoveBack {
      head_ref,
      head,
      new_head,
      operation,
      rollback_with,
    };
    return Err(undo.after(git_executor, repo_path, e, "nothing was changed"));
  }
  Ok(())
}

/// Before the repository lock, for a move whose files change: wait while another process holds the index lock of the
/// worktree (`IndexLock::wait_while_locked`, at most `INDEX_LOCK_WAIT`; a lock no process owns is removed), so that the
/// wait keeps no other writer waiting for the repository lock; `IndexLocked` (the code `locked`) when the lock stays,
/// nothing changed. The path of the lock comes from the directories of the executor (`with_dirs_of`): without them
/// nothing is waited for, and the move waits under the lock as before
///
/// # Errors
/// `IndexLocked`
pub fn wait_for_index(git_executor: &GitCommandExecutor, repo_path: &str) -> Result<()> {
  IndexLock::known(git_executor, repo_path).wait_while_locked(INDEX_LOCK_WAIT)
}

/// Whether another process holds the index lock of the worktree now: the one look under the repository lock of a move
/// that `wait_for_index` waited for before it. A lock that appeared meanwhile sends the core out of the lock to wait
/// (`history_rewrite::repository_lock::lock_prepared`), so it does not wait for git's lock under its own
pub fn index_held(git_executor: &GitCommandExecutor, repo_path: &str) -> bool {
  IndexLock::known(git_executor, repo_path).is_held()
}

/// The move back of a branch whose files could not follow
struct MoveBack<'a> {
  head_ref: &'a HeadRef,
  head: &'a str,
  new_head: &'a str,
  operation: &'a str,
  rollback_with: &'a RefTransaction,
}

impl MoveBack<'_> {
  /// Move the branch back after `error`, the failure of its files, and say so: `IndexLocked` keeps its type (the code
  /// `locked`), any other failure is a file changed since the check (`FilesRefused`); `outcome` says what the move back
  /// left
  fn after(&self, git_executor: &GitCommandExecutor, repo_path: &str, error: anyhow::Error, outcome: &str) -> anyhow::Error {
    if let Err(rollback_error) = roll_back(git_executor, repo_path, self.head_ref, self.head, self.new_head, self.operation, self.rollback_with) {
      return anyhow!("{rollback_error:#}; {error:#}");
    }
    if error.downcast_ref::<IndexLocked>().is_some() {
      return index_error(error, self.operation, &format!("{} moved back, {outcome}", self.head_ref.name()));
    }
    anyhow::Error::new(FilesRefused {
      operation: noun(self.operation),
      outcome: outcome.to_string(),
      refusal: format!("{error:#}"),
    })
  }
}

/// `read-tree -m -u` refused the files of a move after the branch moved, and the branch moved back: a local change
/// that the check did not see, or that came after it. A pick answers it with the paths of the exact dry run
/// (`pick::apply_pick_locked`)
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("Files changed during the {operation}; {outcome}: {refusal}")]
pub struct FilesRefused {
  pub operation: &'static str,
  /// What the move back left
  pub outcome: String,
  /// git's message
  pub refusal: String,
}

/// `IndexLocked` of a move with what the move did, the type kept for the code of the error (`locked`); any other error as
/// it is
fn index_error(error: anyhow::Error, operation: &str, outcome: &str) -> anyhow::Error {
  if error.downcast_ref::<IndexLocked>().is_some() {
    error.context(format!("The files of the {} could not follow, {outcome}", noun(operation)))
  } else {
    error
  }
}

/// A lock file of git is in the way of a ref move: another git process holds it, or a killed one left it; nothing was
/// changed
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error(
  "{path} exists: another git process changes the branch, or a killed one left the lock; nothing was changed. Retry; if it stays, \
   remove the file once no git runs"
)]
pub struct RefLocked {
  pub path: String,
}

/// The lock file of HEAD or of the branch that exists now, if any: why a move that did not move HEAD failed. The files
/// are checked, not git's translated message
fn held_ref_lock(git_executor: &GitCommandExecutor, repo_path: &str, head_ref: &HeadRef) -> Option<String> {
  let mut args = vec!["rev-parse", "--path-format=absolute", "--git-path", "HEAD.lock"];
  let branch_lock = match head_ref {
    HeadRef::Branch(branch) => Some(format!("refs/heads/{branch}.lock")),
    HeadRef::Detached => None,
  };
  if let Some(branch_lock) = &branch_lock {
    args.extend(["--git-path", branch_lock]);
  }
  let paths = git_executor.execute_command_lines(&args, repo_path).ok()?;
  paths.into_iter().find(|path| Path::new(path).exists())
}

/// Move the branch back from `new_head` to `head` with `rollback_with`, under the same check as the move; the files did
/// not follow
fn roll_back(git_executor: &GitCommandExecutor, repo_path: &str, head_ref: &HeadRef, head: &str, new_head: &str, operation: &str, rollback_with: &RefTransaction) -> Result<()> {
  let mut rollback = RefTransaction::new();
  head_ref.update(&mut rollback, head, new_head).create_reflog().extend(rollback_with);
  rollback
    .commit_while(git_executor, repo_path, &format!("{operation} rolled back"), || head_ref.ensure(git_executor, repo_path))
    .map_err(|e| anyhow!("The files could not follow, and {} could not be moved back to {head}: {e:#}", head_ref.name()))
}

/// Local changes sit on paths the files of a moved branch must take; the branch moved back, nothing else changed
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("Uncommitted, staged or untracked files sit on paths the update writes: {}", .paths.join(", "))]
pub struct FilesBlocked {
  pub paths: Vec<String>,
}

/// Let the files follow a move of HEAD (`head_ref`) from `head` to `new_head` by `operation` that a crash interrupted
/// before the files followed (the finish of a resolve session, `update_resolve`). First by the index of the changed
/// paths, which takes a file that has the new content already as followed (`WorktreeUpdate::prepare_interrupted`: a
/// crash between the files and the index of a move, or in the middle of its files), so such a move is finished, not
/// moved back. Where that does not apply or git refuses it, with nothing written: the exact check of `changed`, then
/// the guarded update on the whole index. When local changes block it (`FilesBlocked`) or the update fails, HEAD moves
/// back with `rollback_with`
#[expect(clippy::too_many_arguments, reason = "the move, its files and its rollback")]
pub(crate) fn files_follow(
  git_executor: &GitCommandExecutor,
  repo_path: &str,
  head_ref: &HeadRef,
  head: &str,
  new_head: &str,
  changed: &[ChangedPath],
  operation: &str,
  rollback_with: &RefTransaction,
) -> Result<()> {
  head_ref.ensure(git_executor, repo_path)?;
  let lock = IndexLock::of(git_executor, repo_path);
  match WorktreeUpdate::prepare_interrupted(git_executor, repo_path, head, new_head, &lock).and_then(|files| files.map(WorktreeUpdate::apply).transpose()) {
    Ok(Some(())) => return Ok(()),
    Ok(None) => {}
    Err(e) if e.downcast_ref::<IndexLeftBehind>().is_some() => return Err(e),
    Err(e) => debug!(error = %format!("{e:#}"), "the index of the changed paths could not finish the move: the exact check decides"),
  }
  let blocked = blocking_paths_against(git_executor, repo_path, head, new_head, changed, Some(head), Refresh::Copy)?;
  if !blocked.is_empty() {
    roll_back(git_executor, repo_path, head_ref, head, new_head, operation, rollback_with)?;
    return Err(anyhow::Error::new(FilesBlocked { paths: blocked }));
  }
  let followed = WorktreeUpdate::prepare_whole(git_executor, repo_path, head, new_head, &lock).and_then(WorktreeUpdate::apply);
  if let Err(e) = followed {
    let undo = MoveBack {
      head_ref,
      head,
      new_head,
      operation,
      rollback_with,
    };
    return Err(undo.after(git_executor, repo_path, e, &format!("{} moved back to {}", head_ref.name(), crate::revs::short_id(head))));
  }
  Ok(())
}

/// The previous upstream tips to exclude from the local commits: the tip before a forced fetch, and the fork point of
/// HEAD in the tracking ref's reflog. Tips that are the merge base already are left out.
fn previous_upstream_tips(git_executor: &GitCommandExecutor, repo_path: &str, upstream: UpstreamRef<'_>, upstream_head: &str, head: &str, base: &str) -> Result<Vec<String>> {
  let mut tips = Vec::new();
  if let Some(previous) = upstream.previous
    && previous != base
    && resolve_commit(git_executor, repo_path, previous)?.is_some()
  {
    tips.push(previous.to_string());
  }
  let fork_point = match upstream.tracking_ref.strip_prefix("refs/heads/") {
    Some(branch) if upstream.local => branch_fork_point(git_executor, repo_path, branch, upstream_head, head, None)?,
    _ => fork_point(git_executor, repo_path, upstream.tracking_ref, head)?,
  };
  if let Some(fork_point) = fork_point
    && fork_point != base
    && !tips.contains(&fork_point)
  {
    tips.push(fork_point);
  }
  Ok(tips)
}

/// The files whose merge conflicts when `commit` is cherry-picked onto `tip`: one `merge-tree`, the files as git stores
/// them
fn first_conflict_files(git_executor: &GitCommandExecutor, repo_path: &str, tip: &str, commit: &str) -> Result<Vec<Vec<u8>>> {
  let merge_base = format!("--merge-base={commit}^");
  // `<tree>\0<file>\0...`, exit code 1 on conflicts; the files untrimmed
  let output = git_executor
    .cmd(&["merge-tree", "--write-tree", "--name-only", "-z", "--no-messages", &merge_base, tip, commit], repo_path)
    .accept(&[1])
    .bytes()?;
  let mut files: Vec<Vec<u8>> = output.split(|&b| b == 0).skip(1).filter(|file| !file.is_empty()).map(<[u8]>::to_vec).collect();
  files.dedup();
  Ok(files)
}

/// The upstream commits listed for the files of the first conflict: a monorepo upstream can have thousands
const MAX_UPSTREAM_COMMITS: usize = 50;

/// The commits of `revs` (`log` options too), oldest first, without files
fn local_commits(git_executor: &GitCommandExecutor, repo_path: &str, revs: &[&str]) -> Result<Vec<UpdateCommit>> {
  let mut args = vec!["log", "--reverse", "-z", COMMIT_FORMAT];
  args.extend_from_slice(revs);
  args.push("--");
  let output = git_executor.execute_command(&args, repo_path)?;
  Ok(parse_commits(&output))
}

/// A path as the output shows it: as is when it is UTF-8, else with U+FFFD for the bytes that are not; only shown, never
/// used to name a file or an object
fn display_path(path: &[u8]) -> String {
  path.to_str_lossy().into_owned()
}

/// The local paths that stop the working tree from following HEAD from `old` to `new` (tree-ish), empty if it can
/// follow: the paths of a refused dry run on a copy of the index, or files that git ignores but sit where the update
/// adds a file (`read-tree -u` would silently overwrite them, as `git checkout` does). Exact, but the dry run refreshes
/// the whole index: the check before an update.
pub(crate) fn blocking_paths(git_executor: &GitCommandExecutor, repo_path: &str, old: &str, new: &str, changed: &[ChangedPath]) -> Result<Vec<String>> {
  blocking_paths_against(git_executor, repo_path, old, new, changed, None, Refresh::Copy)
}

/// Whose stat data the exact dry run of `blocking_paths_against` refreshes: one full stat pass either way
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Refresh {
  /// A copy of the user's index, refreshed, which the dry run reads: a check that writes nothing (a dry run of `bd`, a
  /// check before the lock), whose move refreshes the user's index itself
  Copy,
  /// The user's index, refreshed first (`prepare_worktree_update`, which waits for the index lock of another process),
  /// and its copy as it is: the check under the lock of its move (`recheck_update`), which then refreshes it no more
  Index,
}

/// `blocking_paths` of a move whose files follow it under the repository lock (`brd pick`), before the lock and once
/// more under it: `preview_blocking_paths` of the changed paths, at a cost that grows with them, not with the index, and
/// the exact dry run only when the preview finds a path, as it leans to blocked where the two differ, or in a sparse
/// checkout, which the preview does not model; an unmerged entry of the index blocks with its paths, on whatever path
/// (`LocalProbe::index_state`). `probe` keeps what the check before the lock read, so the check under it reads only what changed since. The move
/// itself checks every path again before it writes one (`apply_worktree_update`), and a refusal there moves the branch
/// back (`FilesRefused`)
pub(crate) fn blocking_paths_by_preview(
  git_executor: &GitCommandExecutor,
  repo_path: &str,
  old: &str,
  new: &str,
  changed: &[ChangedPath],
  probe: &mut LocalProbe,
) -> Result<Vec<String>> {
  if changed.is_empty() {
    return Ok(Vec::new());
  }
  match probe.index_state(git_executor, repo_path)? {
    IndexState::Unmerged(paths) => return Ok(paths),
    IndexState::Modelled if preview_blocking_paths(git_executor, repo_path, changed, probe)?.is_empty() => return Ok(Vec::new()),
    IndexState::Modelled | IndexState::Sparse => {}
  }
  blocking_paths(git_executor, repo_path, old, new, changed)
}

/// `blocking_paths`; with `local_base`, the local changes are those against that commit, not against HEAD: after HEAD
/// moved without the files, the index and the files of the old HEAD are not local changes. `refresh` says whose stat
/// data the dry run refreshes
fn blocking_paths_against(
  git_executor: &GitCommandExecutor,
  repo_path: &str,
  old: &str,
  new: &str,
  changed: &[ChangedPath],
  local_base: Option<&str>,
  refresh: Refresh,
) -> Result<Vec<String>> {
  if refresh == Refresh::Index {
    prepare_worktree_update(git_executor, repo_path, &IndexLock::known(git_executor, repo_path))?;
  }
  if let Some(refusal) = dry_run_worktree_update(git_executor, repo_path, old, new, refresh == Refresh::Copy)? {
    let mut paths = overlapping_local_changes(git_executor, repo_path, changed)?;
    if let Some(local_base) = local_base {
      // tracked paths that differ from `local_base` in the index or the working tree; untracked ones stay
      let output = git_executor.cmd(&["diff-index", "--name-only", "-z", local_base, "--"], repo_path).bytes()?;
      let differ: HashSet<&[u8]> = output.split(|&b| b == 0).filter(|path| !path.is_empty()).collect();
      let tracked: HashSet<&[u8]> = changed.iter().filter(|c| c.status != 'A').map(|c| c.path.as_slice()).collect();
      paths.retain(|path| differ.contains(path.as_slice()) || !tracked.contains(path.as_slice()));
    }
    if paths.is_empty() {
      bail!("The files can't be updated: {refusal}");
    }
    return Ok(paths.iter().map(|path| display_path(path)).collect());
  }
  let root = Path::new(repo_path);
  let deleted = DeletedPaths::of(changed);
  Ok(
    changed
      .iter()
      .filter(|c| c.status == 'A' && is_in_the_way(root, &c.path, &deleted))
      .map(|c| display_path(&c.path))
      .collect(),
  )
}

/// Mode of a submodule (gitlink): `read-tree --no-recurse-submodules` doesn't touch its files
const GITLINK_MODE: &str = "160000";
const SYMLINK_MODE: &str = "120000";

/// `blocking_paths` for the check inside every sync, at a cost that grows with the changed paths, not with the index:
/// - an added path is blocked by anything on disk there (untracked or ignored), or a file in place of its directory;
/// - a changed or deleted path is blocked if its index entry differs from the old tree (staged: one
///   `cat-file --batch-check` of `:<path>`, a lookup per path, again only once the index file changed), or if its file
///   differs (`hash-object --stdin-paths` with the clean filters, only for the files whose stat data changed since
///   `probe` hashed them). Comparing content, a file that was only touched does not block, without refreshing the index.
/// - a file whose filtered id differs, but whose length is the old blob's, is compared as it is too
///   (`commit_utils::file_blob_id`, the id `hash-object --no-filters` gives, in process): when its bytes are the old blob,
///   it does not block where git keeps them (`crlf::conversions`, one `check-attr` of such files: a blob committed with
///   CRLF under `text=auto`, which `hash-object` normalizes but git does not), and blocks where git converts them
///   (`text`, the old `crlf`, an `eol` without `text=auto`).
/// - a file under a `.gitattributes` that the index has and the working tree lacks blocks: git reads the index blob of
///   such a file, `hash-object` none (the same `cat-file` of `:<dir>/.gitattributes`).
/// - `probe` answers for a file while its stamp and the stamps of its attribute sources (`AttributeSources`: of the
///   repository, and the global and system files of `with_attribute_files`) stay, and none of them changed within the
///   racy margin of its hash: its ids and whether git keeps it as it is.
///
/// The update itself runs the exact dry run again. Where the two differ (a sparse checkout, an executable bit with
/// `core.fileMode=false`, a path with a newline, a file kept as it is under `ident`, a `filter` or a
/// `working-tree-encoding`, which the preview does not model), the preview leans to blocked.
fn preview_blocking_paths(git_executor: &GitCommandExecutor, repo_path: &str, changed: &[ChangedPath], probe: &mut LocalProbe) -> Result<Vec<String>> {
  let root = Path::new(repo_path);
  probe.retain(changed);
  let mut blocked = vec![false; changed.len()];
  let deleted = DeletedPaths::of(changed);
  for (i, c) in changed.iter().enumerate() {
    if c.status == 'A' {
      blocked[i] = is_in_the_way(root, &c.path, &deleted);
    }
  }
  // indices into `changed` of the paths the old tree has
  let tracked: Vec<usize> = (0..changed.len()).filter(|&i| changed[i].status != 'A' && changed[i].old_mode != GITLINK_MODE).collect();
  if tracked.is_empty() {
    return Ok(collect_blocked(changed, &blocked));
  }

  read_index_ids(git_executor, repo_path, changed, &tracked, probe)?;
  let read = probe.config.as_ref().and_then(|config| config.attributes.as_ref());
  let mut sources = AttributeSources::new(git_executor, repo_path, probe.info_attributes.as_deref(), read);
  let mut sparse_checkout: Option<bool> = probe.config.as_ref().map(|config| config.sparse_checkout);
  let mut to_hash = Vec::new();
  // the files whose filtered id is not the old blob, with their length: the id of their bytes as they are tells
  let mut as_they_are: Vec<(usize, u64)> = Vec::new();
  // the files whose bytes as they are are the old blob: their attributes tell whether git keeps them
  let mut kept_by_git = Vec::new();
  let mut links = Vec::new();
  for &i in &tracked {
    let c = &changed[i];
    // staged: the index entry differs from the old tree
    if probe.index_ids.get(&c.path).and_then(Option::as_ref).map(|blob| blob.id.as_str()) != Some(c.old_id.as_str()) {
      blocked[i] = true;
      continue;
    }
    // a path the file system can't name (not UTF-8 on Windows) blocks
    let Ok(file) = c.path.to_path() else {
      blocked[i] = true;
      continue;
    };
    match root.join(file).symlink_metadata() {
      // a deleted file blocks, unless a sparse checkout left it out
      Err(_) => blocked[i] = !*sparse_checkout.get_or_insert_with(|| is_sparse_checkout(git_executor, repo_path)),
      Ok(metadata) if metadata.file_type().is_symlink() => {
        if c.old_mode == SYMLINK_MODE {
          links.push(i);
        } else {
          blocked[i] = true;
        }
      }
      Ok(metadata) if metadata.is_file() && c.old_mode != SYMLINK_MODE && !c.path.contains(&b'\n') => {
        // git reads a tracked `.gitattributes` that the working tree lacks from the index, `hash-object` reads none
        if is_executable(&metadata) != (c.old_mode == "100755") || sources.lacks_a_tracked_file(&c.path, &probe.index_ids) {
          blocked[i] = true;
          continue;
        }
        let stamp = FileStamp::of(&metadata);
        let attributes = sources.key(&c.path);
        match probe.files.get(&c.path) {
          Some(file) if file.answers(&stamp, attributes) => match (file.compare(&c.old_id), file.kept) {
            (Sameness::Filtered, _) => {}
            (Sameness::AsItIs, Some(kept)) => blocked[i] = !kept,
            (Sameness::AsItIs, None) => kept_by_git.push(i),
            (Sameness::Differs, _) => blocked[i] = true,
            (Sameness::Unread, _) => as_they_are.push((i, stamp.len)),
          },
          _ => to_hash.push((i, stamp, attributes)),
        }
      }
      Ok(_) => blocked[i] = true,
    }
  }

  if !to_hash.is_empty() {
    let read_at = SystemTime::now();
    let mut input = Vec::new();
    for (i, _, _) in &to_hash {
      input.extend_from_slice(&changed[*i].path);
      input.push(b'\n');
    }
    let ids = git_executor.cmd(&["hash-object", "--stdin-paths"], repo_path).stdin(&input).bytes()?;
    let ids = String::from_utf8(ids)?;
    for ((i, stamp, attributes), id) in to_hash.into_iter().zip(ids.lines()) {
      if id != changed[i].old_id {
        as_they_are.push((i, stamp.len));
      }
      let file = HashedFile {
        stamp,
        read_at,
        attributes,
        id: id.to_string(),
        raw: None,
        kept: None,
      };
      probe.files.insert(changed[i].path.clone(), file);
    }
  }
  // the bytes as they are, hashed in-process (`hash-object --no-filters`) when the file has the length of the old blob:
  // one that holds it goes on to its attributes; one that can't be read, or changes its length meanwhile, blocks
  for (i, length) in as_they_are {
    let c = &changed[i];
    if probe.index_ids.get(&c.path).and_then(Option::as_ref).is_none_or(|blob| blob.size != length) {
      blocked[i] = true;
      continue;
    }
    let raw = c.path.to_path().ok().and_then(|file| file_blob_id(&c.old_id, &root.join(file)).ok().flatten());
    if raw.as_deref() == Some(c.old_id.as_str()) {
      kept_by_git.push(i);
    } else {
      blocked[i] = true;
    }
    if let (Some(raw), Some(file)) = (raw, probe.files.get_mut(&c.path)) {
      file.raw = Some(raw);
    }
  }
  // the old blob as it is: no change only where git keeps such bytes (the safer autocrlf); the probe keeps the verdict
  // under the attribute sources it was read under
  if !kept_by_git.is_empty() {
    let found = conversions(git_executor, repo_path, kept_by_git.iter().filter_map(|&i| std::str::from_utf8(&changed[i].path).ok()))?;
    for i in kept_by_git {
      let kept = std::str::from_utf8(&changed[i].path)
        .ok()
        .and_then(|path| found.get(path))
        .is_some_and(|conversion| conversion.keeps_a_crlf_blob());
      blocked[i] = !kept;
      if let Some(file) = probe.files.get_mut(&changed[i].path) {
        file.kept = Some(kept);
      }
    }
  }
  for i in links {
    let link = changed[i].path.to_path()?;
    blocked[i] = !symlink_matches(&root.join(link), &changed[i].old_id);
  }
  Ok(collect_blocked(changed, &blocked))
}

/// The local changes that likely block an update from `head` onto `upstream_head` (merge base `base`), known before the
/// replay is done: `preview_blocking_paths` of the paths that the upstream changes since `base` and that differ between
/// `head` and `upstream_head`. A resolve session warns with them early; its finish runs the exact check
pub(crate) fn likely_blocking_paths(git_executor: &GitCommandExecutor, repo_path: &str, head: &str, base: &str, upstream_head: &str) -> Result<Vec<String>> {
  let upstream: HashSet<Vec<u8>> = changed_paths(git_executor, repo_path, base, upstream_head)?.into_iter().map(|c| c.path).collect();
  let changed: Vec<ChangedPath> = changed_paths(git_executor, repo_path, head, upstream_head)?
    .into_iter()
    .filter(|c| upstream.contains(&c.path))
    .collect();
  if changed.is_empty() {
    return Ok(Vec::new());
  }
  preview_blocking_paths(git_executor, repo_path, &changed, &mut LocalProbe::default())
}

fn collect_blocked(changed: &[ChangedPath], blocked: &[bool]) -> Vec<String> {
  changed.iter().zip(blocked).filter(|(_, blocked)| **blocked).map(|(c, _)| display_path(&c.path)).collect()
}

/// Read the index entries of the `tracked` changed paths and of the `.gitattributes` of their directories that `probe`
/// doesn't know for the current index file; all of them once the index file changed
fn read_index_ids(git_executor: &GitCommandExecutor, repo_path: &str, changed: &[ChangedPath], tracked: &[usize], probe: &mut LocalProbe) -> Result<()> {
  let index_path = probe.index_path(git_executor, repo_path)?;
  // read before the entries: an index written meanwhile has another stamp, and the next check reads it again
  let index_stamp = std::fs::metadata(&index_path).ok().map(|metadata| FileStamp::of(&metadata));
  if index_stamp.is_none() || probe.index_stamp != index_stamp {
    probe.index_ids.clear();
    probe.index_stamp = index_stamp;
  }
  // the paths and the `.gitattributes` of their directories, each once
  let mut seen = HashSet::new();
  let unknown: Vec<Vec<u8>> = tracked
    .iter()
    .flat_map(|&i| std::iter::once(changed[i].path.clone()).chain(attribute_files(&changed[i].path)))
    .filter(|name| !probe.index_ids.contains_key(name) && seen.insert(name.clone()))
    .collect();
  if unknown.is_empty() {
    return Ok(());
  }

  // `<id> <size>\0` per entry, `<input> missing\0` for a path not in the index
  let input = index_names(unknown.iter().map(Vec::as_slice));
  let output = git_executor
    .cmd(&["cat-file", "--batch-check=%(objectname) %(objectsize)", "-Z"], repo_path)
    .stdin(&input)
    .bytes()?;
  let mut entries = output.split(|&b| b == 0);
  for path in unknown {
    let blob = entries.next().filter(|entry| !entry.ends_with(b" missing")).and_then(|entry| {
      let (id, size) = entry.to_str().ok()?.split_once(' ')?;
      Some(IndexBlob {
        id: id.to_string(),
        size: size.parse().ok()?,
      })
    });
    probe.index_ids.insert(path, blob);
  }
  Ok(())
}

/// `info/attributes` of the git directory the worktrees share: of the known directories, else of the one that holds the
/// index (`index`), which a linked worktree names in its `commondir` file
fn info_attributes_of(git_executor: &GitCommandExecutor, repo_path: &str, index: &Path) -> PathBuf {
  if let Some(dirs) = known_dirs(git_executor, repo_path) {
    return Path::new(&dirs.git_common_dir).join("info/attributes");
  }
  let git_dir = index.parent().unwrap_or(index);
  let common = std::fs::read_to_string(git_dir.join("commondir")).map_or_else(|_| git_dir.to_path_buf(), |common| git_dir.join(common.trim()));
  common.join("info/attributes")
}

/// A true value of a boolean key of the config, as git reads it: `true`, `yes`, `on` in any case, or a number but 0
fn is_true(value: &str) -> bool {
  ["true", "yes", "on"].iter().any(|word| value.eq_ignore_ascii_case(word)) || value.parse::<i64>().is_ok_and(|number| number != 0)
}

fn is_sparse_checkout(git_executor: &GitCommandExecutor, repo_path: &str) -> bool {
  git_executor
    .execute_command_with_status(&["config", "--type=bool", "--get", "core.sparseCheckout"], repo_path)
    .is_ok_and(|(value, exit_code)| exit_code == 0 && value == "true")
}

#[cfg(unix)]
fn is_executable(metadata: &std::fs::Metadata) -> bool {
  use std::os::unix::fs::PermissionsExt;
  metadata.permissions().mode() & 0o111 != 0
}

#[cfg(not(unix))]
const fn is_executable(_metadata: &std::fs::Metadata) -> bool {
  false
}

/// Whether the symlink points where the blob `id` says: git stores the target as the blob's content
fn symlink_matches(link: &Path, id: &str) -> bool {
  let Ok(target) = std::fs::read_link(link) else { return false };
  target.to_str().is_some_and(|target| blob_id(id, target.as_bytes()) == id)
}

/// Whether something local is in the way of a file the update adds at `path`: anything on disk there, or a file in
/// place of one of its directories. The update itself removes the paths it deletes, so a file it deletes in place of a
/// directory, a directory that holds only files it deletes (`holds_only_deleted`), or the very file it deletes under a
/// name that differs only in case, which a file system that ignores the case (APFS, NTFS) finds at the new name of a
/// rename (`dir/Foo.kt` to `dir/foo.kt`, or `Dir/Foo.kt` to `dir/Foo.kt`; `is_same_entry`), is not in the way. A file in
/// place of a directory, or the reverse, whose names differ in case stays in the way: their names are compared exactly
fn is_in_the_way(root: &Path, path: &[u8], deleted: &DeletedPaths) -> bool {
  // a path the file system can't name (not UTF-8 on Windows): leans to blocked
  let Ok(file) = path.to_path() else { return true };
  if let Ok(metadata) = root.join(file).symlink_metadata() {
    let replaced_directory =
      metadata.is_dir() && deleted.exact.iter().any(|d| d.strip_prefix(path).is_some_and(|rest| rest.starts_with(b"/"))) && holds_only_deleted(&root.join(file), path, deleted);
    let renamed_in_case = || deleted.case_variants(path).iter().any(|d| is_same_entry(root, d, &metadata));
    return !replaced_directory && !renamed_in_case();
  }
  let mut rest = path;
  while let Some(slash) = rest.rfind_byte(b'/') {
    let dir = &rest[..slash];
    if dir.to_path().is_ok_and(|dir| root.join(dir).symlink_metadata().is_ok_and(|metadata| !metadata.is_dir())) {
      return !deleted.contains(dir);
    }
    rest = dir;
  }
  false
}

/// Whether the path `deleted` names the very entry that a lookup of another name found (`found`): the device and the
/// inode of both, not followed through a symlink, of an entry with one link (a hard link under the new name is a file of
/// its own to git, which refuses to overwrite it)
#[cfg(unix)]
fn is_same_entry(root: &Path, deleted: &[u8], found: &std::fs::Metadata) -> bool {
  use std::os::unix::fs::MetadataExt;
  let Ok(file) = deleted.to_path() else { return false };
  root
    .join(file)
    .symlink_metadata()
    .is_ok_and(|metadata| metadata.dev() == found.dev() && metadata.ino() == found.ino() && found.nlink() == 1)
}

/// Whether the path `deleted` names the very entry that a lookup of another name found: it is on disk too. Windows tells
/// no file id in std; a directory whose names it compares by case finds no other name, and where both names are on disk
/// the exact dry run of git refuses the move, which changes nothing
#[cfg(not(unix))]
fn is_same_entry(root: &Path, deleted: &[u8], _found: &std::fs::Metadata) -> bool {
  deleted.to_path().is_ok_and(|file| root.join(file).symlink_metadata().is_ok())
}

/// Whether every file under the directory `dir` (the path `path` of the worktree), in its subdirectories too, is a path
/// the update deletes: git refuses to replace a directory with a file while an untracked or an ignored file is in it.
/// An entry that can't be read or named leans to no
fn holds_only_deleted(dir: &Path, path: &[u8], deleted: &DeletedPaths) -> bool {
  let Ok(entries) = std::fs::read_dir(dir) else { return false };
  for entry in entries {
    let Ok(entry) = entry else { return false };
    let name = entry.file_name();
    let Some(name) = <[u8]>::from_os_str(&name) else { return false };
    let entry_path = [path, b"/", name].concat();
    let Ok(file_type) = entry.file_type() else { return false };
    let holds = if file_type.is_dir() {
      holds_only_deleted(&entry.path(), &entry_path, deleted)
    } else {
      deleted.contains(entry_path.as_slice())
    };
    if !holds {
      return false;
    }
  }
  true
}

/// The paths the update deletes, and by their names in ASCII lower case, read only once an added path is found on disk
struct DeletedPaths<'a> {
  exact: HashSet<&'a [u8]>,
  folded: std::cell::OnceCell<HashMap<Vec<u8>, Vec<&'a [u8]>>>,
}

impl<'a> DeletedPaths<'a> {
  fn of(changed: &'a [ChangedPath]) -> Self {
    Self {
      exact: changed.iter().filter(|c| c.status == 'D').map(|c| c.path.as_slice()).collect(),
      folded: std::cell::OnceCell::new(),
    }
  }

  fn contains(&self, path: &[u8]) -> bool {
    self.exact.contains(path)
  }

  /// The deleted paths whose names differ from `path` only in the case of ASCII letters, as git compares the names
  /// under `core.ignoreCase`; `path` itself is not one
  fn case_variants(&self, path: &[u8]) -> Vec<&'a [u8]> {
    let folded = self.folded.get_or_init(|| {
      let mut folded: HashMap<Vec<u8>, Vec<&'a [u8]>> = HashMap::new();
      for &deleted in &self.exact {
        folded.entry(deleted.to_ascii_lowercase()).or_default().push(deleted);
      }
      folded
    });
    folded
      .get(&path.to_ascii_lowercase())
      .map_or_else(Vec::new, |paths| paths.iter().copied().filter(|&d| d != path).collect())
  }
}

/// The uncommitted, staged and untracked paths (`git status`) on, inside or in place of the changed paths, as bytes
fn overlapping_local_changes(git_executor: &GitCommandExecutor, repo_path: &str, changed: &[ChangedPath]) -> Result<Vec<Vec<u8>>> {
  let output = git_executor
    .cmd(&["status", "--porcelain=v1", "-z", "--no-renames", "--untracked-files=all"], repo_path)
    .bytes()?;
  let changed_paths: HashSet<&[u8]> = changed.iter().map(|c| c.path.as_slice()).collect();
  // the directories of the changed paths: an untracked file there blocks a directory the update adds
  let mut changed_dirs: HashSet<&[u8]> = HashSet::new();
  for c in changed {
    let mut rest = c.path.as_slice();
    while let Some(slash) = rest.rfind_byte(b'/') {
      let dir = &rest[..slash];
      if !changed_dirs.insert(dir) {
        break;
      }
      rest = dir;
    }
  }

  let mut paths = Vec::new();
  // `XY <path>`
  for entry in output.split(|&b| b == 0).filter(|entry| entry.len() > 3) {
    let path = &entry[3..];
    let mut overlaps = changed_paths.contains(path) || changed_dirs.contains(path);
    // a changed file where a local directory holds this path
    let mut rest = path;
    while !overlaps && let Some(slash) = rest.rfind_byte(b'/') {
      let dir = &rest[..slash];
      overlaps = changed_paths.contains(dir);
      rest = dir;
    }
    if overlaps {
      paths.push(path.to_vec());
    }
  }
  Ok(paths)
}

fn count(git_executor: &GitCommandExecutor, repo_path: &str, revs: &[&str]) -> Result<u32> {
  let mut args = vec!["rev-list", "--count"];
  args.extend_from_slice(revs);
  args.push("--");
  let output = git_executor.execute_command(&args, repo_path)?;
  output.parse().map_err(|e| anyhow!("Unexpected rev-list count {output:?}: {e}"))
}

#[cfg(test)]
#[path = "update_branch_test.rs"]
mod update_branch_test;
