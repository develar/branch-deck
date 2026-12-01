//! Update Project: fetch the baseline from its remote and bring the checked out branch onto it, keeping unrelated
//! local changes (docs/design/git-operations.md, "Update project"), and its undo. The upstream, the fetch and the
//! check that every sync runs against the last fetched state are `baseline`.

use crate::resolve_copies::{Materialize, lease_notes_dir, prepare_dir};
use crate::resolve_session::{DroppedCommit, Record, SessionOutcome, ViewDetail, own_session, regenerate_files, start_resolve, view_session, with_empty_drops, with_subjects};
use anyhow::{Result, anyhow, bail};
use domain_types::branch_names::managed_branch_kind;
use domain_types::conflict::GeneratedFile;
use domain_types::landed::LandedBranch;
use domain_types::pull_request::{KnownMergedPullRequests, MergedPullRequests};
use domain_types::update_project::{KeptLostBinding, UpdateCheck, UpdateLostBinding, UpdateProjectResult, UpdateState};
use git_executor::git_command_executor::GitCommandExecutor;
use git_ops::commit_signing::{Signing, commit_signing};
use git_ops::landed_pairing::{LandedCandidate, LandedDrop, LandedReads, PathSets};
use git_ops::lfs::prefetch_lfs_objects;
use git_ops::revs::{Worktree, current_worktree, is_object_id, known_dirs, ref_exists, with_dirs_and_refs_of, with_dirs_of};
use git_ops::update_branch::{
  GuardRefusal, LandedLookup, UndoCheck, UpdatePlan, UpstreamRef, apply_update, apply_update_undo, check_update_before_lock_with_signing, check_update_guards_on,
  check_update_undo, finish_pending_update, pending_update, recheck_update,
};
use git_ops::update_resolve::{LostBindingFinding, PreparedStart, SESSION_REF_GLOB, prepare_session_start, session_ref};
use git_ops::word_resolve::ResolveMode;
use history_rewrite::commit_grouper::GroupingInputs;
use history_rewrite::repository_lock::{CHECKS_WITHOUT_THE_LOCK, LockWait, lock_checked_undo, lock_for_files};
use std::path::Path;
use std::time::Duration;
use sync_core::baseline::{BaselineCheck, BaselineUpstream, check_baseline_update_checking, fetch_baseline, last_fetch_time, read_check_inputs};
use sync_core::branch_prefix::get_branch_prefix_from_git_config_sync;
use sync_core::landed::{LandedQuery, find_landed, local_revs, record_update, remaining_revs, restore_before_update};
use sync_core::lease_state::LeaseGuard;
use sync_core::repo_facts::{Baseline, read_baseline};
use sync_core::transfer_progress::TransferProgress;
use sync_utils::timestamp::unix_now;
use tracing::{info, instrument, warn};
use trial_check::lost_bindings::REPLAY_RULE;

/// An update of the app's (`operations::update`)
#[derive(Debug, Clone)]
pub struct UpdateProjectParams {
  pub repository_path: String,
  /// Fetch the baseline first; false updates onto the tracking ref as the last fetch left it. The app fetches in the
  /// operation of the session (`Intent::FetchBaseline`) first, so the network never holds HEAD, then updates without
  /// a fetch
  pub fetch: bool,
  /// The guard of the record of what landed (`landed::record_update`): the lease of the view the update was asked on
  pub lease: LeaseGuard,
  /// The lost bindings the user keeps unbound (Update Anyway of the dialog of their conflict): an update whose replay
  /// loses only these applies, and its result names them (`UpdateProjectResult::kept_lost_bindings`)
  pub keep: Vec<KeptLostBinding>,
  /// The merged pull requests of the session's listing, copied before the core runs: a replay that conflicts pairs the
  /// commits a pull request pushed with its merge commit (`UpdateOptions::merged`); `None` pairs without them
  pub pull_requests: Option<KnownMergedPullRequests>,
}

/// The step an update is at
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdatePhase {
  Fetching,
  /// Another operation holds the repository lock (`bd`, a regroup); sent only when the update has to wait for it
  Waiting,
  Checking,
  Updating,
}

/// What an update reports while it runs
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateProgress {
  pub phase: UpdatePhase,
  /// How far the fetch is; `None` until git reports a stage, and in the other phases
  pub fetch: Option<TransferProgress>,
}

impl From<UpdatePhase> for UpdateProgress {
  fn from(phase: UpdatePhase) -> Self {
    Self { phase, fetch: None }
  }
}

/// How an update runs
#[derive(Debug, Clone, Copy)]
pub struct UpdateOptions<'a> {
  /// Fetch the baseline first; without, the update goes onto the last fetched state
  pub fetch: bool,
  /// How the update waits for the repository lock, which it takes after the fetch: `bd` at most its timeout, the app
  /// as long as the holder lives
  pub lock_wait: LockWait<'a>,
  /// A local branch to update onto instead of the baseline, never fetched: the home of a lease (`brd lease pick`). The
  /// update may run on a detached HEAD, and writes no landed report: nothing reached the baseline by it
  pub onto: Option<&'a str>,
  /// The guard of the record of what landed (`landed::record_update`): the lease the update began under
  /// (`lease_pool::epoch::lease_guard`)
  pub lease: &'a LeaseGuard,
  /// The lost bindings kept unbound (`UpdateProjectParams::keep`); none for `brd`, whose session keeps names by round
  pub keep: &'a [KeptLostBinding],
  /// Where the check asks for the merged pull requests after a conflict (`LandedLookup::by_key_with`), before the lock:
  /// the session's listing in the app, one search of GitHub in `brd update`; `None` pairs without them
  pub merged: Option<&'a dyn MergedPullRequests>,
}

/// The fetch of an update failed; nothing was changed
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("Failed to fetch {upstream}: {message}")]
pub struct FetchFailed {
  /// The baseline, e.g. `origin/master`
  pub upstream: String,
  pub message: String,
}

/// The baseline is a local branch: there is no upstream to update from
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("The baseline {baseline} is a local branch: there is no upstream to update from")]
pub struct NoUpstream {
  pub baseline: String,
}

/// Fetch the baseline, check the update and apply it if it is clean. A conflict or a block is a result, not an error:
/// nothing is changed, and the check says why. The lock is waited for as `lock_wait` says
#[instrument(skip(git_executor, params, on_progress), fields(repository_path = %params.repository_path))]
pub fn update_project_core(
  git_executor: &GitCommandExecutor,
  params: &UpdateProjectParams,
  on_progress: &dyn Fn(UpdateProgress),
  lock_wait: LockWait,
) -> Result<UpdateProjectResult> {
  let options = UpdateOptions {
    fetch: params.fetch,
    lock_wait,
    onto: None,
    lease: &params.lease,
    keep: &params.keep,
    merged: params.pull_requests.as_ref().map(|known| known as &dyn MergedPullRequests),
  };
  update_project_with(git_executor, &params.repository_path, options, on_progress)
}

/// `update_project_core` with options. The fetch and the check run first, without the repository lock, so a slow
/// network never blocks another writer; a check that moves nothing (up to date, blocked, a conflict) is the answer
/// without the lock; otherwise its witness and the update run under the lock, so the app, `bd` and their rewrites
/// never interleave with an update. A held lock is a `RepositoryLocked` error, a failed fetch `FetchFailed`, a local
/// baseline `NoUpstream`, a refused guard `GuardRefusal`
#[instrument(skip(git_executor, on_progress))]
pub fn update_project_with(git_executor: &GitCommandExecutor, repo_path: &str, options: UpdateOptions, on_progress: &dyn Fn(UpdateProgress)) -> Result<UpdateProjectResult> {
  // the guards, the lock, the pending moves and the index of the dry run take the directories read here
  let git_executor = &with_dirs_of(git_executor, repo_path)?;
  match update_project_impl(git_executor, repo_path, options, on_progress, Resolve::No)? {
    BdUpdate::Update { result, .. } => Ok(*result),
    BdUpdate::Session(_) => Err(anyhow!("an update without a resolve session started one")),
  }
}

/// What `brd update` did: an update as the app's, with every local commit it dropped and its subject and proof (those the
/// replay left out because the upstream proves it has them, and those the replay dropped as empty, `landed`) and the
/// generated files that its local commits and the upstream both changed (`regenerate`, the generator runs again), or a
/// step of a resolve session
#[derive(Debug)]
pub enum BdUpdate {
  Update {
    result: Box<UpdateProjectResult>,
    dropped: Vec<DroppedCommit>,
    regenerate: Vec<GeneratedFile>,
  },
  Session(Box<SessionOutcome>),
}

/// Whether a conflict of `update_project_impl` starts a resolve session
#[derive(Debug, Clone, Copy)]
enum Resolve<'a> {
  No,
  /// With the copies in this directory (`--dir`), else in the worktree's git dir
  Yes {
    dir: Option<&'a Path>,
    worktree: &'a Worktree,
  },
}

/// `brd update`: `update_project_with`, but a conflict starts a resolve session under the same lock, with its copies in
/// `dir` (`--dir`) or in the worktree's git dir. With a session open already, nothing is fetched or changed: the open
/// round is shown again, and its missing copies written
#[instrument(skip(git_executor))]
pub fn update_and_resolve(git_executor: &GitCommandExecutor, repo_path: &str, options: UpdateOptions, dir: Option<&Path>) -> Result<BdUpdate> {
  // the `rev-parse` of the directories lists the session refs too, at the entry of the command (`brd`'s `RepoContext`)
  // or here: without the one of this worktree there is no session to read (no `cat-file`); with it the read is the
  // session's own, which a session that closed meanwhile answers none. One that opened since the listing is the race of
  // a read right before the update: its start creates the session ref (CAS), so a second start fails
  let (git_executor, session_refs) = with_dirs_and_refs_of(git_executor, repo_path, SESSION_REF_GLOB)?;
  let git_executor = &git_executor;
  let worktree = current_worktree(git_executor, repo_path)?;
  let listed = session_refs.is_none_or(|refs| refs.contains(&session_ref(&worktree.id)));
  if listed && let Some(session) = own_session(git_executor, repo_path, &worktree)? {
    if dir.is_some() {
      bail!("A resolve session is open already; --dir applies when a session starts");
    }
    let view = view_session(git_executor, repo_path, &session, Some(Materialize::Missing), ViewDetail::Full)?;
    return Ok(BdUpdate::Session(Box::new(SessionOutcome::Round(view))));
  }
  update_project_impl(git_executor, repo_path, options, &|_| {}, Resolve::Yes { dir, worktree: &worktree })
}

/// Refuses an update of a branch Branch Deck writes, under the branch prefix of the git config (`GuardRefusal::ManagedBranch`):
/// checked out by hand, a virtual branch would be rebased instead of the user's branch, and the next sync would archive
/// the others. A branch without `/` is never one, and costs no `git config`
fn refuse_managed_branch(git_executor: &GitCommandExecutor, repo_path: &str, branch: &str) -> Result<()> {
  if !branch.contains('/') {
    return Ok(());
  }
  let prefix = get_branch_prefix_from_git_config_sync(git_executor, repo_path)?.prefix;
  if managed_branch_kind(branch, &prefix).is_some() {
    return Err(GuardRefusal::ManagedBranch(branch.to_string()).into());
  }
  Ok(())
}

/// `update_project_with`; with `Resolve::Yes`, a conflict starts a resolve session
fn update_project_impl(git_executor: &GitCommandExecutor, repo_path: &str, options: UpdateOptions, on_progress: &dyn Fn(UpdateProgress), resolve: Resolve<'_>) -> Result<BdUpdate> {
  let signing = commit_signing(git_executor, repo_path)?;
  // onto a local branch the guards run in the check, which reads HEAD
  let upstream = if let Some(branch) = options.onto {
    local_upstream(git_executor, repo_path, branch)?
  } else {
    let Baseline { name, upstream, branch, .. } = read_baseline(git_executor, repo_path)?;
    let upstream = upstream.ok_or_else(|| anyhow::Error::new(NoUpstream { baseline: name }))?;
    // refuse before the network: the check would refuse after it anyway; the branch is the one the baseline read found
    let branch = check_update_guards_on(git_executor, repo_path, branch.as_deref())?;
    refuse_managed_branch(git_executor, repo_path, &branch)?;
    upstream
  };
  let local = options.onto.is_some();

  let (previous, fetched_at) = if options.fetch && !local {
    on_progress(UpdatePhase::Fetching.into());
    let mut on_fetch_progress = |fetch| {
      on_progress(UpdateProgress {
        phase: UpdatePhase::Fetching,
        fetch: Some(fetch),
      });
    };
    // the app's update stops a wait for the fetch of another process as it stops its wait for the repository lock
    let canceled = || matches!(options.lock_wait, LockWait::WhileHeld(waiter) if waiter.canceled());
    let previous = fetch_baseline(git_executor, repo_path, &upstream, &mut on_fetch_progress, &canceled).map_err(|e| {
      anyhow::Error::new(FetchFailed {
        upstream: upstream.name.clone(),
        message: format!("{e:#}"),
      })
    })?;
    (previous, Some(unix_now()))
  } else {
    (None, last_fetch_time(git_executor, repo_path))
  };

  let upstream_ref = UpstreamRef {
    tracking_ref: &upstream.tracking_ref,
    name: &upstream.name,
    previous: previous.as_deref(),
    local,
  };
  // the check (the replay, the resolution by words, the landed candidates) on the HEAD and the upstream it reads once,
  // before the lock: the lock is held only for the witness, the local changes and the move
  on_progress(UpdatePhase::Checking.into());
  let mut prepared = prepare_update(git_executor, repo_path, upstream_ref, signing, options)?;
  // nothing to move (up to date, blocked, or a conflict that starts no session): the check is the answer, and no lock
  // is waited for, unless a crash left files to follow
  if moves_nothing(&prepared.plan.check.state, resolve) && pending_update(git_executor, repo_path)?.is_none() {
    prepared.plan.discard(git_executor, repo_path);
    let mut check = prepared.plan.check;
    check.fetched_at = fetched_at;
    info!(state = ?check.state, "update not applied, checked without the lock");
    return Ok(BdUpdate::Update {
      result: Box::new(UpdateProjectResult {
        check,
        applied: None,
        landed: Vec::new(),
        kept_lost_bindings: Vec::new(),
      }),
      dropped: Vec::new(),
      regenerate: Vec::new(),
    });
  }
  // a conflict that starts a session: its first round (the replays up to the conflict the check found, the merge, the
  // words) is computed before the lock too
  let mut start = session_start(git_executor, repo_path, &prepared, resolve, signing)?;
  let mut checks = 1;
  let lock = loop {
    let locked = (|| -> Result<_> {
      // the objects of Git LFS of the move are fetched before the lock, so the smudge filter under it reads the store only,
      // and the index lock of another process is waited for before it, not under it
      // a conflict that starts a session fetches what its finish needs: the start may finish under this lock, the words
      // resolving every round
      let moves = Vec::from_iter(
        prepared
          .plan
          .worktree_move(repo_path)
          .or_else(|| start.as_ref().map(|start| start.worktree_move(repo_path))),
      );
      prefetch_lfs_objects(git_executor, &moves, &|| options.lock_wait.canceled())?;
      let lock = lock_for_files(options.lock_wait, git_executor, repo_path, prepared.plan.moves_files(), &|| {
        on_progress(UpdatePhase::Waiting.into());
      })?;
      // an update or undo that a crash stopped before its files followed: they follow first
      let recovered = finish_pending_update(git_executor, repo_path)?.is_some();
      let holds = !recovered && recheck_update(git_executor, repo_path, &mut prepared.plan, upstream_ref)?;
      Ok((lock, recovered, holds))
    })();
    let (lock, recovered, holds) = locked.inspect_err(|_| {
      discard_start(git_executor, repo_path, start.as_ref());
      prepared.plan.discard(git_executor, repo_path);
    })?;
    if holds {
      break lock;
    }
    // HEAD or the upstream moved during the check (another session's update, a commit), or files followed under the
    // lock: the lock is released and the update checks once more without it, every time the witness misses, so no other
    // writer waits for its replay; past `CHECKS_WITHOUT_THE_LOCK` checks it is only logged. The step is the check again,
    // no longer the wait for another operation
    discard_start(git_executor, repo_path, start.take().as_ref());
    on_progress(UpdatePhase::Checking.into());
    if recovered || checks >= CHECKS_WITHOUT_THE_LOCK {
      info!(recovered, "the update is checked once more without the lock");
    }
    prepared.plan.discard(git_executor, repo_path);
    drop(lock);
    info!("the branch or its upstream moved during the check: it checks again without the lock");
    prepared = prepare_update(git_executor, repo_path, upstream_ref, signing, options)?;
    start = session_start(git_executor, repo_path, &prepared, resolve, signing)?;
    checks += 1;
  };
  let Prepared { grouping, mut plan, .. } = prepared;
  plan.check.fetched_at = fetched_at;

  if let (Some(start), Resolve::Yes { dir, worktree }) = (start, resolve) {
    // without `--dir`, in a slot of the lease pool the copies go into the notes of the lease (`lease_notes_dir`)
    let dir = match dir {
      Some(dir) => prepare_dir(git_executor, repo_path, dir, &worktree.git_dir).map(Some),
      None => Ok(known_dirs(git_executor, repo_path).and_then(|dirs| lease_notes_dir(Path::new(&dirs.top_level), Path::new(&dirs.git_common_dir), &worktree.git_dir))),
    };
    let dir = dir.inspect_err(|_| start.discard(git_executor, repo_path))?;
    let record = Record {
      grouping: Some(&grouping),
      lease: options.lease,
    };
    let outcome = start_resolve(git_executor, repo_path, start, record, dir, lock)?;
    return Ok(BdUpdate::Session(Box::new(outcome)));
  }
  let state = plan.check.state.clone();
  let moved = match state {
    UpdateState::Clean { .. } => {
      on_progress(UpdatePhase::Updating.into());
      match apply_update(git_executor, repo_path, &plan) {
        Ok(moved) => Some(moved),
        Err(error) => {
          plan.discard(git_executor, repo_path);
          return Err(error);
        }
      }
    }
    UpdateState::UpToDate => {
      plan.discard(git_executor, repo_path);
      None
    }
    UpdateState::Conflict { .. } | UpdateState::Blocked { .. } => {
      info!(state = ?state, "update not applied");
      plan.discard(git_executor, repo_path);
      None
    }
  };
  // the update is done: what it did and what it landed are a report, read without the lock on the ids the move froze
  drop(lock);
  let applied = moved.map(|moved| moved.report(git_executor, repo_path)).transpose()?;
  let landed = applied.as_ref().filter(|_| !local).map_or_default(|applied| {
    let report = LandedReport {
      check: &plan.check,
      excluded: plan.excluded(),
      new_head: &applied.new_head,
      proven: plan.landed_drops(),
      candidates: plan.landed_candidates(),
      reads: plan.landed_reads(),
      paths: plan.landed_paths(),
      not_landed: &[],
    };
    record_landed_update(git_executor, repo_path, &report, &grouping, options.lease)
  });
  // what `bd` lists of the drops and of the generated files: the app shows `landed`
  let (dropped, regenerate) = match &applied {
    Some(applied) if matches!(resolve, Resolve::Yes { .. }) => {
      let UpdateCheck { base, upstream_head, .. } = &plan.check;
      (
        with_empty_drops(with_subjects(git_executor, repo_path, plan.landed_drops()), &landed),
        regenerate_files(git_executor, repo_path, base, upstream_head, &applied.new_head, &[]),
      )
    }
    _ => (Vec::new(), Vec::new()),
  };
  Ok(BdUpdate::Update {
    result: Box::new(UpdateProjectResult {
      kept_lost_bindings: if applied.is_some() {
        plan.kept_lost_bindings().iter().map(update_lost_binding).collect()
      } else {
        Vec::new()
      },
      check: plan.check,
      applied,
      landed,
    }),
    dropped,
    regenerate,
  })
}

/// The first round of the resolve session that the conflicting check of `prepared` starts (`Resolve::Yes`); `None` for
/// any other check
fn session_start(git_executor: &GitCommandExecutor, repo_path: &str, prepared: &Prepared, resolve: Resolve<'_>, signing: Signing) -> Result<Option<PreparedStart>> {
  match (&prepared.plan.check.state, resolve) {
    (UpdateState::Conflict { .. }, Resolve::Yes { worktree, .. }) => {
      prepare_session_start(git_executor, repo_path, &prepared.plan, worktree, prepared.resolve_mode, signing, &REPLAY_RULE).map(Some)
    }
    _ => Ok(None),
  }
}

/// Abandon the first round of a session that will not start from it
fn discard_start(git_executor: &GitCommandExecutor, repo_path: &str, start: Option<&PreparedStart>) {
  if let Some(start) = start {
    start.discard(git_executor, repo_path);
  }
}

/// The local branch `branch` as the upstream of an update onto it (`UpdateOptions::onto`); no remote, never fetched
fn local_upstream(git_executor: &GitCommandExecutor, repo_path: &str, branch: &str) -> Result<BaselineUpstream> {
  let tracking_ref = format!("refs/heads/{branch}");
  if !ref_exists(git_executor, repo_path, &tracking_ref) {
    bail!("There is no branch {branch} to update onto");
  }
  Ok(BaselineUpstream {
    remote: String::new(),
    remote_ref: tracking_ref.clone(),
    tracking_ref,
    name: branch.to_string(),
  })
}

/// Whether an update in `state` moves nothing: only a clean one moves the branch, and a conflict only when it starts a
/// resolve session
const fn moves_nothing(state: &UpdateState, resolve: Resolve<'_>) -> bool {
  match state {
    UpdateState::UpToDate | UpdateState::Blocked { .. } => true,
    UpdateState::Conflict { .. } => matches!(resolve, Resolve::No),
    UpdateState::Clean { .. } => false,
  }
}

/// The check of an update and what it read
struct Prepared {
  grouping: GroupingInputs,
  resolve_mode: ResolveMode,
  plan: UpdatePlan,
}

/// The inputs of the check, then the check of `upstream` for an apply. A clean rebase whose replay lost a binding is a
/// conflict (`UpdatePlan::check_lost_bindings` with `trial_check::lost_bindings::REPLAY_RULE`): the copy of a local
/// commit removes the import or the private declaration of a name that the upstream uses again in the same file, git
/// merged it, and the file would not compile. Nothing moves then: the app's update answers the conflict with its lost
/// bindings, `brd update` starts a session at their round. The `keep` names (Update Anyway) are kept unbound. A replay
/// that conflicts asks the merged pull requests of `options` (`UpdateOptions::merged`), here, before the lock
fn prepare_update(git_executor: &GitCommandExecutor, repo_path: &str, upstream: UpstreamRef<'_>, signing: Signing, options: UpdateOptions<'_>) -> Result<Prepared> {
  let (grouping, resolve_mode) = read_check_inputs(git_executor, repo_path)?;
  let landed = LandedLookup::by_key_with(options.merged);
  let mut plan = check_update_before_lock_with_signing(git_executor, repo_path, upstream, landed, resolve_mode, signing)?;
  if let Err(error) = plan.check_lost_bindings(git_executor, repo_path, &REPLAY_RULE, options.keep) {
    plan.discard(git_executor, repo_path);
    return Err(error);
  }
  Ok(Prepared { grouping, resolve_mode, plan })
}

/// A lost binding as the result of an update names it
fn update_lost_binding(lost: &LostBindingFinding) -> UpdateLostBinding {
  UpdateLostBinding {
    file: lost.file.clone(),
    name: lost.name.clone(),
    binding: lost.binding,
    use_line: lost.use_line,
    binding_line: lost.binding_line,
  }
}

/// What an applied update moved, for its landed report
#[derive(Debug, Clone, Copy)]
pub(crate) struct LandedReport<'a> {
  pub check: &'a UpdateCheck,
  pub excluded: &'a [String],
  pub new_head: &'a str,
  /// The local commits the replay left out because the upstream proves it has them: landed as their upstream commit
  pub proven: &'a [LandedDrop],
  /// The candidates of the pairing (`UpdatePlan::landed_candidates`, `SessionState::landed_candidates`): a gone commit of
  /// one landed as its upstream commit
  pub candidates: &'a [LandedCandidate],
  /// What the pairing of the check read (`UpdatePlan::landed_reads`); `None` after a resolve session
  pub reads: Option<&'a LandedReads>,
  /// The sets of paths the pairing of the check read (`UpdatePlan::landed_paths`); `None` after a resolve session
  pub paths: Option<&'a PathSets>,
  /// The local commits that are gone for another reason: a resolution dropped them, and no upstream commit has their
  /// identity. They did not land, and no squash is looked for with them (`LandedQuery::not_landed`)
  pub not_landed: &'a [String],
}

/// What an applied update landed, added to the report. The update is done: a failure here is logged, not returned.
pub(crate) fn record_landed_update(
  git_executor: &GitCommandExecutor,
  repo_path: &str,
  report: &LandedReport<'_>,
  grouping: &GroupingInputs,
  lease: &LeaseGuard,
) -> Vec<LandedBranch> {
  let LandedReport {
    check,
    excluded,
    new_head,
    proven,
    candidates,
    reads,
    paths,
    not_landed,
  } = *report;
  let result = (|| {
    let local = local_revs(check, excluded);
    let remaining = remaining_revs(new_head, &check.upstream_head);
    let landed = find_landed(
      git_executor,
      repo_path,
      LandedQuery {
        local: &local,
        remaining: Some(&remaining),
        base: &check.base,
        upstream_head: &check.upstream_head,
        gone_is_landed: true,
        grouping,
        proven,
        candidates,
        reads,
        paths,
        not_landed,
      },
    )?;
    record_update(git_executor, repo_path, check, new_head, landed.clone(), grouping, lease)?;
    anyhow::Ok(landed)
  })();
  result.unwrap_or_else(|e| {
    warn!(error = %format!("{e:#}"), "can't record the landed commits");
    Vec::new()
  })
}

/// The check of `brd update --dry-run`: the check inside every sync (`check_baseline_update_checking`), with the lost
/// bindings of its replay and, after a conflict, the merged pull requests `merged`, as the update answers them. `None`
/// for a local baseline
pub fn preview_update(git_executor: &GitCommandExecutor, repo_path: &str, baseline_branch: &str, merged: Option<&dyn MergedPullRequests>) -> Result<Option<BaselineCheck>> {
  check_baseline_update_checking(git_executor, repo_path, baseline_branch, Some(&REPLAY_RULE), merged)
}

/// The undo token of an applied update: `update:<previous head>..<new head>`, with full ids
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateUndoToken {
  pub previous_head: String,
  pub new_head: String,
}

const UPDATE_TOKEN: &str = "update:";

impl UpdateUndoToken {
  /// A token as `Display` prints it; anything else, abbreviated ids included, is `None`
  pub fn parse(text: &str) -> Option<Self> {
    let (previous_head, new_head) = text.strip_prefix(UPDATE_TOKEN)?.split_once("..")?;
    let valid = is_object_id(previous_head) && is_object_id(new_head) && previous_head.len() == new_head.len() && previous_head != new_head;
    valid.then(|| Self {
      previous_head: previous_head.to_string(),
      new_head: new_head.to_string(),
    })
  }

  /// Whether `text` claims to be an update token, valid or not
  pub fn is_update_token(text: &str) -> bool {
    text.starts_with(UPDATE_TOKEN)
  }
}

impl std::fmt::Display for UpdateUndoToken {
  fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    write!(f, "{UPDATE_TOKEN}{}..{}", self.previous_head, self.new_head)
  }
}

/// What an undone update left
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UndoneUpdate {
  /// The branch that moved back
  pub branch: String,
  /// The landed report is the one from before the update again
  pub landed_restored: bool,
  /// The undo was done before: nothing changed now
  pub already_undone: bool,
}

/// Undo an applied update: the branch moves back from the token's new head to its previous head, and the files follow
/// through the same guarded update, with the trees swapped (`check_update_undo`). The check comes before the repository
/// lock, which holds only the witness of HEAD and of the mark of an interrupted move, and the move back
/// (`lock_checked_undo`). Refused with `HeadMoved` when the branch moved (`BranchSwitched` when HEAD switched),
/// `NotAnUpdate` when the last move of the branch is not this update, and `UndoBlocked` when local changes sit on a path
/// the undo writes. The landed report goes back to the one before the update, after the lock. Undoing again is no
/// error: `already_undone`, nothing changes
#[instrument(skip(git_executor))]
pub fn undo_update_core(git_executor: &GitCommandExecutor, repo_path: &str, token: &UpdateUndoToken, lock_timeout: Duration, lease: &LeaseGuard) -> Result<UndoneUpdate> {
  // the guards, the lock, the mark and the move take the directories read here
  let git_executor = &with_dirs_of(git_executor, repo_path)?;
  let (checked, lock) = lock_checked_undo(LockWait::Bounded(lock_timeout), git_executor, repo_path, |git| {
    check_update_undo(git, repo_path, &token.previous_head, &token.new_head)
  })?;
  let undo = match checked {
    UndoCheck::Ready(undo) => undo,
    UndoCheck::AlreadyUndone { branch } => {
      return Ok(UndoneUpdate {
        branch,
        landed_restored: false,
        already_undone: true,
      });
    }
  };
  apply_update_undo(git_executor, repo_path, &undo)?;
  drop(lock);
  // the undo is done: the landed report is a file of its own, written after the lock; a failure is logged, not returned
  let landed_restored = restore_before_update(git_executor, repo_path, undo.branch(), &token.new_head, lease).unwrap_or_else(|e| {
    warn!(error = %format!("{e:#}"), "can't restore the landed report");
    false
  });
  info!(branch = undo.branch(), landed_restored, "undid the update");
  Ok(UndoneUpdate {
    branch: undo.branch().to_string(),
    landed_restored,
    already_undone: false,
  })
}

#[cfg(test)]
#[path = "update_project_test.rs"]
pub(crate) mod update_project_test;
