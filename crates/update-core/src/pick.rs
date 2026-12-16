//! `brd pick`: the commits of another worktree landed on the checked out branch, the source worktree following with
//! `follow` (`git_ops::pick`, openspec/specs/cli/pick/spec.md), and the undo of both. The check runs before the repository lock,
//! the witness and the moves under it. After the moves, one read of how the branch groups tells the group of each
//! picked commit, the branches whose stack parent a `(parent/leaf)` prefix changes, and the picked commits whose branch
//! is not built on the branches they need. With the commit rules of the repository (`MessageGate`), the check reads
//! the message and the paths of each picked commit once and refuses a STRICT violation before the lock. A source whose
//! tree no green check recorded (`PickParams::land_nothing`) may only follow: each check refuses a pick that lands a commit.
//! Each step is told to the caller as it starts (`PickStep`): `brd pick` prints it on stderr with its time.

use anyhow::{Result, anyhow};
use commit_rules::{MessageRules, Severity};
use domain_types::branch_names::to_final_branch_name;
use domain_types::commit::{Commit, SubjectParts};
use domain_types::rewrite::PickRemoteCommitsResult;
use domain_types::stack::stack_path;
use file_diffs::service::FileDiffs;
use git_executor::git_command_executor::GitCommandExecutor;
use git_ops::commit_list::{get_commit_list_at, read_messages_and_paths};
use git_ops::commit_signing::{Signing, commit_signing};
use git_ops::copy_commit::virtual_message_of;
use git_ops::lfs::{WorktreeMove, prefetch_lfs_objects};
use git_ops::pick::{
  AppliedPick, PickCheck, PickPlan, PickRefusal, PickRequest, PickSource, PickState, PickedCommit, SubjectPrefix, TargetFacts, WorktreeBases, apply_pick, apply_pick_locked,
  check_pick_undo, check_pick_with_signing, recheck_pick,
};
use git_ops::revs::{RepositoryDirs, git_common_dir, is_object_id, short_id, with_dirs_of, with_repository_dirs};
use git_ops::update_branch::{FilesBlocked, UndoBlocked};
use git_ops::update_branch::{UndoCheck, apply_update_undo, finish_pending_update, pending_mark, pending_update};
use history_rewrite::baseline::NoBaseline;
use history_rewrite::commit_grouper::{GroupingInputs, issue_group_of};
use history_rewrite::repository_lock::{CHECKS_WITHOUT_THE_LOCK, LockWait, Prepared, RepositoryLock, RewriteOptions, Witness, lock_prepared_move};
use history_rewrite::snapshot::{Grouped, group_commits, read_grouping_inputs};
use history_rewrite::stack::stack_top;
use object_cache::cache::ObjectCache;
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::Path;
use std::time::Duration;
use sync_core::push_lease::fetch_remote_branches;
use sync_core::remote_status::{AncestorCommits, StackParent, StatusBranch, dropped_commits};
use sync_core::repo_facts::read_baseline;
use sync_utils::commit_subject::{parse_subject, stripped_subject};
use tracing::{debug, info, instrument, warn};
use trial_check::dependencies::compute_dependencies;
use trial_check::diff_scan::read_commit_diffs_cached;

/// Where `brd pick` takes the commits from
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PickFrom {
  /// The HEAD of the worktree that holds this directory
  Worktree(String),
  /// `<rev>` or `<a>..<b>`
  Revisions(String),
  /// The commits a remote virtual branch has that the branch lacks (`brd pick --remote`, Pick Remote Commits)
  Remote(RemotePick),
}

/// The virtual branch whose remote commits a pick takes in: someone else pushed to it (openspec/specs/cli/pick/spec.md, "Remote
/// commits"). The pick fetches it, takes the commits a push would drop (`commits_behind`, all of them), and gives the
/// copies of those that group elsewhere the `(group)` prefix, so they land in the branch
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemotePick {
  /// `<name>` of `{prefix}/virtual/<name>`
  pub group: String,
  /// `{prefix}/virtual/<name>`
  pub full_name: String,
  /// The full name of the virtual branch it is built on (`BranchStack::effective_base`)
  pub parent: Option<String>,
  /// The author whose commits are the branch's (`GroupedBranchInfo::my_email`)
  pub my_email: Option<String>,
  /// The remote head the caller saw: a fetch that finds another one takes nothing (`PickRefusal::RemoteMoved`), as the
  /// lease of a push. `None` takes what the fetch finds
  pub expected_remote: Option<String>,
}

#[derive(Debug, Clone)]
pub struct PickParams {
  /// The target: a directory of the worktree whose checked out branch gets the commits
  pub repository_path: String,
  pub from: PickFrom,
  /// Move the source worktree onto the new tip too
  pub follow: bool,
  /// Check only: nothing is written but git objects, and no lock is taken
  pub dry_run: bool,
  /// The branch the target must have checked out (`brd lease pick`), else `PickRefusal::BranchSwitched`
  pub expect_branch: Option<String>,
  /// The commit the HEAD of the source worktree must be (`brd lease pick`), else `PickRefusal::SourceMoved`
  pub expect_source_head: Option<String>,
  /// The commit rules of the target that the message of each picked commit must pass; `None` checks none
  pub messages: Option<MessageGate>,
  /// No green build or test recorded the tree of the source (`pick_requires_check`): the pick lands no commit. A check
  /// that would land one or that conflicts refuses the pick (`UncheckedTreeRefused`), before the lock and again under
  /// it. A pick that lands nothing still moves the source onto the tip with `follow`
  pub land_nothing: bool,
  /// The directories of the worktree of `PickFrom::Worktree` as the caller read them (`brd lease pick`: the lease's);
  /// `None` reads them once at the entry. Every step on the source takes them from the executor (`with_repository_dirs`)
  pub source_dirs: Option<RepositoryDirs>,
}

/// The commit rules of a pick (`[commit] check` of `.branchdeck.toml`, `commit_rules`): the message each picked commit
/// lands with on the baseline (`virtual_message_of`: without its `(branch)` prefix) and the paths it changes give its
/// severity
#[derive(Debug, Clone)]
pub struct MessageGate {
  pub rules: MessageRules,
  /// Refuse a STRICT violation (`MessageFormatRefused`), nothing landed; `false` for `--allow-message-format`. A dry run
  /// never refuses
  pub refuse: bool,
}

/// A picked commit whose message the commit rules reject
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageVerdict {
  /// The commit in the source, its full id
  pub commit: String,
  pub subject: String,
  /// `Warning` or `Strict`; an ignored one is no verdict
  pub severity: Severity,
}

/// The commit rules reject the message of a picked commit as STRICT: nothing landed
#[derive(Debug, Clone, thiserror::Error)]
#[error("the commit rules of the repository reject the message of {}", .verdicts.iter().map(|verdict| format!("{} ({})", short_id(&verdict.commit), verdict.subject)).collect::<Vec<_>>().join(", "))]
pub struct MessageFormatRefused {
  /// Every commit the rules reject, the WARNING ones too
  pub verdicts: Vec<MessageVerdict>,
  /// What a message must look like
  pub hint: Option<String>,
  /// Where the form is documented
  pub documentation: Option<String>,
}

/// The source has no green check, so the pick could only follow (`PickParams::land_nothing`), and the check found
/// commits to land: nothing landed
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("no green build or test recorded the tree of the source, and the pick would land its commits")]
pub struct UncheckedTreeRefused;

/// `UncheckedTreeRefused` when `land_nothing` is set and `plan` lands a commit or conflicts
fn refuse_unchecked(plan: &PickPlan, land_nothing: bool) -> Result<()> {
  if land_nothing && (!plan.check.picked.is_empty() || matches!(plan.check.state, PickState::Conflict(_))) {
    return Err(anyhow::Error::new(UncheckedTreeRefused));
  }
  Ok(())
}

/// A picked commit whose `(parent/leaf)` prefix names the baseline or the checked out branch of the target as a parent
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BaselineParentCommit {
  /// The commit in the source, its full id
  pub commit: String,
  pub subject: String,
  /// The level of the prefix that names the baseline or the branch, `master` of `(master/leaf)`
  pub parent: String,
  /// The subject without that level and the ones above it, `(leaf) …`: the branch is built on the baseline anyway
  pub fixed_subject: String,
}

/// A picked commit stacks its branch on the baseline or on the checked out branch of the target, which is no virtual
/// branch (openspec/specs/cli/pick/spec.md): nothing landed, a dry run too. A branch without a parent is built on the baseline
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("the prefix of {} names the baseline or the checked out branch as a parent", .commits.iter().map(|commit| format!("{} ({})", short_id(&commit.commit), commit.subject)).collect::<Vec<_>>().join(", "))]
pub struct BaselineParentRefused {
  pub commits: Vec<BaselineParentCommit>,
}

/// The picked commits whose prefix declares one of `names` (the short name of the baseline, the checked out branch) as
/// a parent: a level above the leaf of `(a/b/leaf)`
fn baseline_parents(picked: &[PickedCommit], names: &[&str]) -> Vec<BaselineParentCommit> {
  picked
    .iter()
    .filter_map(|commit| {
      let parsed = parse_subject(&commit.subject);
      let path = stack_path(parsed.prefix?).ok()?;
      let (_, parents) = path.split_last()?;
      let last = parents.iter().rposition(|level| names.contains(&level.as_str()))?;
      Some(BaselineParentCommit {
        commit: commit.commit.clone(),
        subject: commit.subject.clone(),
        parent: path[last].clone(),
        fixed_subject: format!("({}) {}", path[last + 1..].join("/"), parsed.rest.trim_start()),
      })
    })
    .collect()
}

/// The verdicts of the commit rules on the picked commits of a check, read once per set of commits: a check made again
/// with the same commits (the target moved meanwhile) reads no git. Every check also refuses a prefix whose parent is
/// the baseline or the checked out branch (`BaselineParentRefused`), with or without rules
struct MessageCheck<'a> {
  gate: Option<&'a MessageGate>,
  /// The parents of the prefixes are checked; not for a remote pick, which takes the commits of others
  check_parents: bool,
  /// The short name of the baseline, `master` of `origin/master`; `None` without one
  baseline: Option<&'a str>,
  /// The picked commits and their verdicts, of the last check
  last: Option<(Vec<String>, Vec<MessageVerdict>)>,
}

impl MessageCheck<'_> {
  /// The verdicts on the picked commits of `plan` (one `log` for all of them when they are new), and with `refuse` the
  /// refusal of a STRICT one. A plan that lands nothing has none
  fn verify(&mut self, git_executor: &GitCommandExecutor, target: &str, plan: &PickPlan, refuse: bool) -> Result<()> {
    if self.check_parents {
      let names: Vec<&str> = self.baseline.into_iter().chain([plan.check.branch.as_str()]).collect();
      let commits = baseline_parents(&plan.check.picked, &names);
      if !commits.is_empty() {
        return Err(anyhow::Error::new(BaselineParentRefused { commits }));
      }
    }
    let Some(gate) = self.gate else { return Ok(()) };
    if plan.check.state != PickState::Clean || plan.check.picked.is_empty() {
      self.last = None;
      return Ok(());
    }
    let ids: Vec<String> = plan.check.picked.iter().map(|commit| commit.commit.clone()).collect();
    if self.last.as_ref().is_none_or(|(last, _)| *last != ids) {
      let verdicts = message_verdicts(git_executor, target, &gate.rules, &plan.check.picked)?;
      self.last = Some((ids, verdicts));
    }
    let verdicts = self.last.as_ref().map_or(&[][..], |(_, verdicts)| verdicts.as_slice());
    if refuse && gate.refuse && verdicts.iter().any(|verdict| verdict.severity == Severity::Strict) {
      return Err(anyhow::Error::new(MessageFormatRefused {
        verdicts: verdicts.to_vec(),
        hint: gate.rules.hint.clone(),
        documentation: gate.rules.documentation.clone(),
      }));
    }
    Ok(())
  }

  fn verdicts(self) -> Vec<MessageVerdict> {
    self.last.map_or_else(Vec::new, |(_, verdicts)| verdicts)
  }
}

/// The verdicts of `rules` on `picked`: the messages and the paths of all of them from one `log`
fn message_verdicts(git_executor: &GitCommandExecutor, target: &str, rules: &MessageRules, picked: &[PickedCommit]) -> Result<Vec<MessageVerdict>> {
  let ids: Vec<&str> = picked.iter().map(|commit| commit.commit.as_str()).collect();
  let read = read_messages_and_paths(git_executor, target, &ids)?;
  Ok(
    read
      .iter()
      .zip(picked)
      .filter_map(|(commit, picked)| {
        let subject = commit.message.lines().next().unwrap_or_default();
        let message = virtual_message_of(&stripped_subject(subject), &commit.message);
        let severity = rules.check(&message, &commit.paths)?;
        Some(MessageVerdict {
          commit: commit.id.clone(),
          subject: picked.subject.clone(),
          severity,
        })
      })
      .collect(),
  )
}

/// What groups a picked commit on the target, by its subject
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupedBy {
  /// Its `(name)` prefix
  Prefix,
  /// The issue group of its issue key (`refs/branch-deck/issue-groups`)
  IssueGroup,
  /// Its issue key
  Issue,
  /// Nothing: an unassigned commit, written without a prefix
  None,
}

/// The branch a picked commit lands in, and why
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickedGroup {
  pub group: Option<String>,
  pub grouped_by: GroupedBy,
}

/// A picked commit whose prefix puts it into a branch that is not built on every branch it needs: its hunks change
/// lines (or a file) that commits of those branches wrote, so the branch can't sync
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickDependency {
  /// The copy on the branch (with a dry run: the one the pick writes)
  pub commit: String,
  pub subject: String,
  /// The branch its prefix names
  pub prefix_branch: String,
  /// The branches it needs that `prefix_branch` is not built on, sorted
  pub depends_on: Vec<String>,
  /// The regroup that builds it on what it needs; `None` when no branch is built on all of them
  pub fix: Option<DependencyFix>,
}

/// How a picked commit gets the branches it needs; offered, never applied by the pick
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DependencyFix {
  /// Move the commit into this branch, which is built on all of them (a `brd group` plan)
  Move(String),
  /// The commit needs its own branch too: stack `prefix_branch` on this branch (`brd restack <prefix_branch> <parent>`),
  /// which is built on all of them and on the current parent
  Restack(String),
}

#[derive(Debug)]
pub struct PickResult {
  pub check: PickCheck,
  /// Per commit of `check.picked`, in its order
  pub groups: Vec<PickedGroup>,
  /// The picked commits whose branch is not built on what they need; only for a prefix that names a branch the target
  /// has already
  pub dependencies: Vec<PickDependency>,
  /// Branch -> the parent that a `(parent/leaf)` prefix of a picked commit declares for a branch the target has
  /// already, with no or another parent before the pick
  pub reparented: BTreeMap<String, String>,
  /// `None` for a dry run and for a pick that is not clean
  pub applied: Option<AppliedPick>,
  /// The picked commits whose message the commit rules reject, in their order: WARNING ones, and STRICT ones of a dry
  /// run or of a gate that does not refuse
  pub messages: Vec<MessageVerdict>,
}

impl PickResult {
  /// The undo token of an applied pick that moved anything; the source worktree is part of it when it moved
  pub fn undo_token(&self) -> Option<PickUndoToken> {
    let applied = self.applied.as_ref()?;
    let follow = self
      .check
      .follow
      .as_ref()
      .filter(|follow| follow.head != applied.new_head && applied.followed == Some(git_ops::pick::FollowState::Moved));
    let token = PickUndoToken {
      head: (applied.new_head != self.check.head).then(|| (self.check.head.clone(), applied.new_head.clone())),
      follow: follow.map(|follow| FollowToken {
        worktree_id: follow.worktree_id.clone(),
        previous_head: follow.head.clone(),
        new_head: applied.new_head.clone(),
      }),
    };
    (token.head.is_some() || token.follow.is_some()).then_some(token)
  }
}

/// A step of a pick, told to the caller as it starts (`pick_core`'s `progress`): `brd pick` prints it on stderr with the
/// time since it began and lists it in its answer (`steps`), so a pick of minutes shows where the time went. None is
/// told between the move of the target's branch and the end of the moves of the files: a write to a closed pipe there
/// must not be able to stop the pick halfway
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PickStep<'a> {
  /// The check: the range, the replay, the check of the files of both worktrees. `onto`: the branch the pick expects
  /// (`PickParams::expect_branch`); `round` from 1; `locked` under the repository lock
  Check { onto: Option<&'a str>, round: usize, locked: bool },
  /// Another process holds the repository lock: the wait for it starts
  WaitForLock,
  /// Another process holds the index lock of a worktree the pick moves, seen under the repository lock: the pick
  /// released that lock and waits for git's outside it
  WaitForIndex,
  /// Under the lock, the witness held: the branch moves and the files of the target follow, then those of the source
  Move { branch: &'a str, target: &'a str, follow: Option<&'a str> },
  /// After the lock: how the picked commits group on the target (`landing`)
  Landing,
}

impl fmt::Display for PickStep<'_> {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::Check { onto, round, locked } => {
        write!(f, "checking the commits against {}", onto.unwrap_or("the checked out branch"))?;
        match (round, locked) {
          (1, false) => Ok(()),
          (_, false) => write!(f, " (round {round})"),
          (_, true) => write!(f, " (round {round}, under the repository lock)"),
        }
      }
      Self::WaitForLock => f.write_str("waiting for the repository lock"),
      Self::WaitForIndex => f.write_str("waiting for the index lock of another process, outside the repository lock"),
      Self::Move { branch, target, follow } => {
        write!(f, "moving {branch} and the files of {target}")?;
        match follow {
          Some(follow) => write!(f, ", then the files of {follow}"),
          None => Ok(()),
        }
      }
      Self::Landing => f.write_str("reading how the commits land"),
    }
  }
}

/// The remote the virtual branches are pushed to and fetched from
const REMOTE: &str = "origin";

/// Pick the commits of `params.from` onto the branch checked out at `params.repository_path`. The check (the range, the
/// replay, the check of the paths both moves change) runs before the repository lock, which every
/// worktree shares, and a check that moves nothing (a conflict, local changes in the way, every commit present) is the
/// answer without it. Under the lock only the witness (`recheck_pick`: the branch, both HEADs, the upstream, the local
/// changes on the paths the moves write), then the move of the target and of the source (`land`). After the lock, how
/// the branch groups with the picked commits (`landing`), from the head and the commits the check froze: a report that
/// decides nothing, so its `log` and the diffs of its dependency check never make another writer wait. `cache` and
/// `file_diffs` give those diffs; `progress` hears each step as it starts (`PickStep`)
#[instrument(skip(git_executor, options, cache, file_diffs, progress))]
pub fn pick_core(
  git_executor: &GitCommandExecutor,
  params: &PickParams,
  options: &RewriteOptions<'_>,
  cache: &ObjectCache,
  file_diffs: &FileDiffs,
  progress: &dyn Fn(&PickStep<'_>),
) -> Result<PickResult> {
  let target = params.repository_path.as_str();
  // the steps on the target and on the source worktree take their directories from here, read once
  let git_executor = with_dirs_of(git_executor, target)?;
  let git_executor = &match (&params.from, &params.source_dirs) {
    (PickFrom::Worktree(dir), Some(dirs)) => with_repository_dirs(&git_executor, dir, dirs.clone()),
    (PickFrom::Worktree(dir), None) => with_dirs_of(&git_executor, dir)?,
    (PickFrom::Revisions(_) | PickFrom::Remote(_), _) => git_executor,
  };
  let signing = if params.dry_run { Signing::Off } else { commit_signing(git_executor, target)? };
  // the baseline, its upstream with its tip and HEAD's branch from one read, which the first check takes too
  let (baseline, upstream, facts) = match read_baseline(git_executor, target) {
    Ok(read) => {
      let upstream = read.upstream.map(|upstream| upstream.tracking_ref);
      let known = upstream.is_none() || read.upstream_tip.is_some();
      (Some(read.name), upstream, known.then_some((read.branch, read.upstream_tip)))
    }
    Err(e) if e.downcast_ref::<NoBaseline>().is_some() => (None, None, None),
    Err(e) => return Err(e),
  };
  let remote = match &params.from {
    PickFrom::Remote(remote) => Some(remote_commits(git_executor, target, baseline.as_deref(), remote)?),
    PickFrom::Worktree(_) | PickFrom::Revisions(_) => None,
  };
  let source = match (&params.from, &remote) {
    (PickFrom::Worktree(dir), _) => PickSource::Worktree(dir),
    (PickFrom::Revisions(text), _) => PickSource::Revisions(text),
    (PickFrom::Remote(_), Some(remote)) => PickSource::Commits(&remote.ids),
    (PickFrom::Remote(_), None) => unreachable!("the commits of a remote pick are read above"),
  };
  let request = PickRequest {
    source,
    upstream: upstream.as_deref(),
    follow: params.follow,
    expect_branch: params.expect_branch.as_deref(),
    expect_source_head: params.expect_source_head.as_deref(),
    prefix: match (&params.from, &remote) {
      (PickFrom::Remote(pick), Some(remote)) if !remote.prefixed.is_empty() => Some(SubjectPrefix {
        group: &pick.group,
        commits: &remote.prefixed,
      }),
      _ => None,
    },
    target: facts.as_ref().map(|(branch, upstream_head)| TargetFacts {
      branch: branch.as_deref(),
      upstream_head: upstream_head.as_deref(),
    }),
    bases: None,
  };
  // the branch of the baseline, without its remote
  let baseline_branch = baseline.as_deref().map(|name| match &upstream {
    Some(_) => name.split_once('/').map_or(name, |(_, branch)| branch),
    None => name,
  });
  let mut messages = MessageCheck {
    gate: params.messages.as_ref(),
    check_parents: !matches!(params.from, PickFrom::Remote(_)),
    baseline: baseline_branch,
    last: None,
  };
  let (plan, applied) = if params.dry_run {
    progress(&PickStep::Check {
      onto: request.expect_branch,
      round: 1,
      locked: false,
    });
    let plan = check_pick_with_signing(git_executor, target, &request, signing)?;
    options.ensure_head(git_executor, target, &plan.check.head)?;
    messages.verify(git_executor, target, &plan, false)?;
    (plan, None)
  } else {
    let mut worktrees = vec![target];
    if let (true, PickFrom::Worktree(source)) = (params.follow, &params.from) {
      worktrees.push(source);
    }
    let checks = Checks {
      messages: &mut messages,
      signing,
      land_nothing: params.land_nothing,
    };
    land(git_executor, &worktrees, &request, options, checks, progress)?
  };
  let landing = if plan.check.picked.is_empty() {
    Landing::default()
  } else {
    progress(&PickStep::Landing);
    let diffs = Diffs { cache, file_diffs };
    match landing(git_executor, target, baseline.as_deref(), &plan.check.head, &plan.check.picked, &diffs) {
      Ok(landing) => landing,
      // the pick is done: its result and undo token stand without the report
      Err(e) if applied.is_some() => {
        warn!(error = %format!("{e:#}"), "cannot read how the picked commits land");
        Landing::default()
      }
      Err(e) => return Err(e),
    }
  };
  Ok(PickResult {
    check: plan.check,
    groups: landing.groups,
    dependencies: landing.dependencies,
    reparented: landing.reparented,
    applied,
    messages: messages.verdicts(),
  })
}

/// The app's Pick Remote Commits of a virtual branch (`pick_remote_commits`, openspec/specs/repository/outgoing/spec.md, "Remote
/// commits of others"): the branch as the row shows it, and the remote head the row's status was computed against
#[derive(Debug, Clone, serde::Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct PickRemoteCommitsParams {
  pub repository_path: String,
  pub branch_name: String,
  /// The branch it is built on (`BranchStack::effective_base`)
  #[serde(default)]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub parent_branch: Option<String>,
  /// The author whose commits are the branch's
  #[serde(default)]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub my_email: Option<String>,
  /// The remote tip of the row's status: a fetch that finds another one picks nothing
  pub expected_remote: Option<String>,
}

/// A commit of a remote pick that conflicts with the checked out branch: nothing was changed
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{subject} ({}) does not apply onto the branch: {} conflict. Nothing was picked", short_id(commit), files.join(", "))]
pub struct RemotePickConflict {
  pub commit: String,
  pub subject: String,
  pub files: Vec<String>,
}

/// Pick Remote Commits of the app: `pick_core` of `PickFrom::Remote` for the branch of `params` under `branch_prefix`; a
/// conflict (`RemotePickConflict`) or local changes in the way (`FilesBlocked`) change nothing and are errors here
pub fn pick_remote_commits_core(
  git_executor: &GitCommandExecutor,
  params: &PickRemoteCommitsParams,
  branch_prefix: &str,
  options: &RewriteOptions<'_>,
  cache: &ObjectCache,
  file_diffs: &FileDiffs,
) -> Result<PickRemoteCommitsResult> {
  let full_name = |name: &str| to_final_branch_name(branch_prefix, name);
  let pick = PickParams {
    repository_path: params.repository_path.clone(),
    from: PickFrom::Remote(RemotePick {
      group: params.branch_name.clone(),
      full_name: full_name(&params.branch_name)?,
      parent: params.parent_branch.as_deref().map(full_name).transpose()?,
      my_email: params.my_email.clone(),
      expected_remote: params.expected_remote.clone(),
    }),
    follow: false,
    dry_run: false,
    expect_branch: None,
    expect_source_head: None,
    source_dirs: None,
    messages: None,
    land_nothing: false,
  };
  let result = pick_core(git_executor, &pick, options, cache, file_diffs, &|_| {})?;
  match &result.check.state {
    PickState::Clean => {}
    PickState::Conflict(conflict) => {
      return Err(anyhow::Error::new(RemotePickConflict {
        commit: conflict.commit.id.clone(),
        subject: conflict.commit.subject.clone(),
        files: conflict.files.clone(),
      }));
    }
    PickState::Blocked { paths, .. } => return Err(anyhow::Error::new(FilesBlocked { paths: paths.clone() })),
  }
  let new_head = result.applied.as_ref().map_or_else(|| result.check.new_head.clone(), |applied| applied.new_head.clone());
  Ok(PickRemoteCommitsResult {
    previous_head: result.check.head.clone(),
    new_head,
    picked: result.check.picked.iter().map(PickedCommit::copied).collect(),
    undo_token: result.undo_token().map(|token| token.to_string()),
  })
}

/// The undo of Pick Remote Commits (`undo_pick_remote_commits`): the undo token its result named
#[derive(Debug, Clone, serde::Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct UndoPickRemoteCommitsParams {
  pub repository_path: String,
  pub undo_token: String,
}

/// The undo of the app's Pick Remote Commits: `undo_pick_core` of its token (`brd undo` of it does the same)
pub fn undo_pick_remote_commits_core(git_executor: &GitCommandExecutor, params: &UndoPickRemoteCommitsParams, lock_timeout: Duration) -> Result<()> {
  let token = PickUndoToken::parse(&params.undo_token).ok_or_else(|| anyhow!("Not an undo token of a pick: {}", params.undo_token))?;
  undo_pick_core(git_executor, &params.repository_path, &token, lock_timeout).map(drop)
}

/// The commits of a remote pick: the commits a push of the branch would drop, oldest first, and those of them whose
/// subject groups elsewhere (they take the prefix of the branch)
struct RemoteCommits {
  ids: Vec<String>,
  prefixed: Vec<String>,
}

/// Fetches the remote branch of `remote` (before the lock: a fetch never runs under it) and reads what it has that the
/// branch lacks: the commits a push would drop, by the walk of the remote status (`sync_core::remote_status`). A fetched
/// head that is not `expected_remote` refuses the pick, as it refuses a push; none to take refuses it too
fn remote_commits(git_executor: &GitCommandExecutor, target: &str, baseline: Option<&str>, remote: &RemotePick) -> Result<RemoteCommits> {
  let baseline = baseline.ok_or_else(|| anyhow::Error::new(PickRefusal::InvalidSource("The repository has no baseline on a remote".to_string())))?;
  fetch_remote_branches(git_executor, target, REMOTE, std::slice::from_ref(&remote.full_name))?;
  let branch = StatusBranch {
    local_ref: &remote.full_name,
    branch_name: &remote.group,
    parent: remote.parent.as_deref().map(|base| StackParent {
      base,
      ancestors: AncestorCommits::ReadWhenNeeded,
    }),
    my_email: remote.my_email.as_deref(),
  };
  let behind = dropped_commits(git_executor, target, REMOTE, branch, baseline)?;
  if let Some(expected) = &remote.expected_remote
    && behind.remote_tip.as_ref() != Some(expected)
  {
    return Err(anyhow::Error::new(PickRefusal::RemoteMoved(format!(
      "{} moved on the remote since: it is at {} now. Nothing was picked; look at what it has, then pick again",
      remote.group,
      behind.remote_tip.as_deref().map_or("no commit", short_id)
    ))));
  }
  if behind.commits.is_empty() {
    return Err(anyhow::Error::new(PickRefusal::NothingToPick(format!(
      "The remote branch of {} has no commit the branch lacks: nothing to pick",
      remote.group
    ))));
  }
  let grouping = read_grouping_inputs(git_executor, target)?;
  let prefixed = behind
    .commits
    .iter()
    .filter(|commit| grouping.branch_of(&commit.subject).as_deref() != Some(remote.group.as_str()))
    .map(|commit| commit.id.clone())
    .collect();
  Ok(RemoteCommits {
    ids: behind.commits.into_iter().map(|commit| commit.id).collect(),
    prefixed,
  })
}

/// What each check of a pick verifies besides the replay: the commit rules, the signing of the copies, and whether the
/// pick may only follow (`PickParams::land_nothing`)
struct Checks<'a, 'b> {
  messages: &'a mut MessageCheck<'b>,
  signing: Signing,
  land_nothing: bool,
}

/// The check and the moves of a pick into `worktrees[0]`, the source following when it is `worktrees[1]`. The check runs
/// without the lock, then the wait for the index locks of other processes (`PickPlan::wait_for_index_locks`, so nobody
/// waits for the repository lock while this pick waits for git's), and under it the witness: a target or a source that
/// moved in between (another session's pick, a regroup, a fetch), or an index lock that appeared since the wait
/// (`PickPlan::index_held`), sends the pick back to check again, `CHECKS_WITHOUT_THE_LOCK` times, then once under the lock. A
/// witness that missed after a wait for another holder of the lock checks under that lock at once: the holder was most
/// likely another pick, which moved the target, and a check without the lock would wait for the next one. A check
/// under the lock whose moves meet the index lock of another process (an IDE's `git status` that the move of the holder
/// started) releases the repository lock, waits for git's outside it (`PickStep::WaitForIndex`) and checks under the
/// lock again, so the moves never wait for an index lock under it but after `CHECKS_WITHOUT_THE_LOCK` such waits. An
/// interrupted move of either worktree (its mark, `pending_update`) has its files follow under the lock before a check
/// reads them. `apply_pick` of a check that moves nothing runs no git, so it needs no lock. Each step is told to
/// `progress` as it starts, the move before the witness's compare-and-swap, none during the moves
fn land(
  git_executor: &GitCommandExecutor,
  worktrees: &[&str],
  request: &PickRequest<'_>,
  options: &RewriteOptions<'_>,
  checks: Checks<'_, '_>,
  progress: &dyn Fn(&PickStep<'_>),
) -> Result<(PickPlan, Option<AppliedPick>)> {
  let target = worktrees[0];
  let Checks { messages, signing, land_nothing } = checks;
  // a check that moves nothing: its apply runs no git
  let apply = |plan: &PickPlan| (plan.check.state == PickState::Clean).then(|| apply_pick(git_executor, target, plan)).transpose();
  // under the lock: the move is told before its compare-and-swap, nothing after it until the moves end
  let apply_locked = |plan: &mut PickPlan, lock: Option<RepositoryLock>| {
    if plan.check.state == PickState::Clean && plan.moves_anything() {
      progress(&PickStep::Move {
        branch: &plan.check.branch,
        target,
        follow: plan.check.follow.as_ref().map(|follow| follow.worktree.as_str()),
      });
    }
    apply_pick_locked(git_executor, target, plan, lock)
  };
  // the first check takes what the entry read of the target; a check again reads it, and keeps the base of the range
  // where nothing it was found on moved (`WorktreeBases`)
  let bases = WorktreeBases::default();
  let first = PickRequest { bases: Some(&bases), ..*request };
  let again = PickRequest { target: None, ..first };
  let check = |round: usize, locked: bool| {
    progress(&PickStep::Check {
      onto: request.expect_branch,
      round,
      locked,
    });
    let request = if round == 1 && !locked { &first } else { &again };
    check_pick_with_signing(git_executor, target, request, signing)
  };
  let waited = Cell::new(false);
  let on_wait = || {
    waited.set(true);
    progress(&PickStep::WaitForLock);
  };
  let mut kept = None;
  let mut round = 1;
  while round <= CHECKS_WITHOUT_THE_LOCK {
    if options.held_lock.is_some() || any_pending(git_executor, worktrees)? {
      break;
    }
    let mut plan = check(round, false)?;
    round += 1;
    options.ensure_head(git_executor, target, &plan.check.head)?;
    refuse_unchecked(&plan, land_nothing)?;
    messages.verify(git_executor, target, &plan, true)?;
    if plan.check.state != PickState::Clean || !plan.moves_anything() {
      let applied = apply(&plan)?;
      return Ok((plan, applied));
    }
    // the objects of Git LFS of the moves before the lock: the smudge filter under it reads the store only
    prefetch_lfs_objects(git_executor, &plan.worktree_moves(target), &|| options.lock_wait.canceled())?;
    plan.wait_for_index_locks(git_executor, target)?;
    waited.set(false);
    let lock = options.lock_with(git_executor, target, &on_wait)?;
    if finish_pending(git_executor, worktrees)? || !recheck_pick(git_executor, target, &mut plan)? {
      if waited.get() {
        info!("the target or the source moved while the pick waited for the repository lock: it checks again under it");
        kept = Some(lock);
        break;
      }
      info!("the target or the source moved during the check of the pick: it checks again");
      drop(lock);
      continue;
    }
    if plan.index_held(git_executor, target) {
      info!("the index lock of another process appeared while the pick took the repository lock: it waits outside it");
      drop(lock);
      continue;
    }
    let applied = apply_locked(&mut plan, lock)?;
    return Ok((plan, applied));
  }
  let mut lock = match kept {
    Some(lock) => lock,
    None => options.lock_with(git_executor, target, &on_wait)?,
  };
  let mut index_waits = 0;
  loop {
    finish_pending(git_executor, worktrees)?;
    let mut plan = check(round, true)?;
    round += 1;
    options.ensure_head(git_executor, target, &plan.check.head)?;
    // a check under the lock: new picked commits are read here, the same ones not again
    refuse_unchecked(&plan, land_nothing)?;
    messages.verify(git_executor, target, &plan, true)?;
    // no wait for git's index lock under the repository lock: the moves of this check came after no wait for it (a
    // witness that missed after a wait for the lock, the rounds that ran out), so one that is there now is waited for
    // outside the lock, and the check runs under it again; after `CHECKS_WITHOUT_THE_LOCK` such waits the moves wait.
    // A lock of the caller (`held_lock`) is not this pick's to release: its moves wait
    if options.held_lock.is_none()
      && index_waits < CHECKS_WITHOUT_THE_LOCK
      && plan.check.state == PickState::Clean
      && plan.moves_anything()
      && plan.index_held(git_executor, target)
    {
      info!("the index lock of another process is there under the repository lock: the pick waits for it outside the lock");
      index_waits += 1;
      drop(lock);
      progress(&PickStep::WaitForIndex);
      plan.wait_for_index_locks(git_executor, target)?;
      lock = options.lock_with(git_executor, target, &on_wait)?;
      continue;
    }
    let applied = apply_locked(&mut plan, lock)?;
    return Ok((plan, applied));
  }
}

/// Whether a move of one of `worktrees` was interrupted before its files followed: reads only
fn any_pending(git_executor: &GitCommandExecutor, worktrees: &[&str]) -> Result<bool> {
  for worktree in worktrees {
    if pending_update(git_executor, worktree)?.is_some() {
      return Ok(true);
    }
  }
  Ok(false)
}

/// Let the files of an interrupted move of each of `worktrees` follow, under the lock; whether one was
fn finish_pending(git_executor: &GitCommandExecutor, worktrees: &[&str]) -> Result<bool> {
  let mut finished = false;
  for worktree in worktrees {
    finished |= finish_pending_update(git_executor, worktree)?.is_some();
  }
  Ok(finished)
}

/// Where the diffs of the dependency check come from
struct Diffs<'a> {
  cache: &'a ObjectCache,
  file_diffs: &'a FileDiffs,
}

/// How the picked commits land in the groups of the target
#[derive(Default)]
struct Landing {
  groups: Vec<PickedGroup>,
  dependencies: Vec<PickDependency>,
  reparented: BTreeMap<String, String>,
}

/// How the picked commits group on the target, from one read before the move: the grouping inputs (one
/// `cat-file --batch`) and the commits ahead of the baseline (one `log`), grouped without and with the copies on top.
/// Only when a prefix of a picked commit names a branch the target has, the diffs of the commits ahead and of the copies
/// (`read_commit_diffs_cached`) give the edges by lines (`compute_dependencies`, no symbols)
fn landing(git_executor: &GitCommandExecutor, target: &str, baseline: Option<&str>, head: &str, picked: &[PickedCommit], diffs: &Diffs) -> Result<Landing> {
  let grouping = read_grouping_inputs(git_executor, target)?;
  let groups: Vec<PickedGroup> = picked.iter().map(|commit| picked_group(&grouping, &commit.subject)).collect();
  let Some(baseline) = baseline else {
    return Ok(Landing { groups, ..Landing::default() });
  };
  // the target as the check saw it: after the move, HEAD has the picked commits already
  let mut commits = get_commit_list_at(git_executor, target, baseline, head)?;
  let before = group_commits(&commits, &grouping);
  let existing: BTreeSet<&str> = before.groups.values().flatten().map(String::as_str).collect();
  let picked_at = commits.len();
  commits.extend(picked.iter().map(copy_commit));
  let after = group_commits(&commits, &grouping);

  let mut reparented = BTreeMap::new();
  for group in groups.iter().filter_map(|group| group.group.as_deref()).filter(|group| existing.contains(group)) {
    if let Some(parent) = after.forest.declared_parent(group)
      && before.forest.declared_parent(group) != Some(parent)
    {
      reparented.insert(group.to_string(), parent.to_string());
    }
  }

  // the picked commits whose prefix names a branch the target has
  let checked: Vec<(usize, &str)> = groups
    .iter()
    .enumerate()
    .filter(|(_, group)| group.grouped_by == GroupedBy::Prefix)
    .filter_map(|(index, group)| group.group.as_deref().filter(|group| existing.contains(group)).map(|group| (index, group)))
    .collect();
  let dependencies = if checked.is_empty() {
    Vec::new()
  } else {
    let ids: Vec<String> = commits.iter().map(|commit| commit.id.clone()).collect();
    let edges = compute_dependencies(&read_commit_diffs_cached(git_executor, target, diffs.cache, diffs.file_diffs, &ids)?);
    checked
      .into_iter()
      .filter_map(|(index, group)| {
        let position = picked_at + index;
        let needs: BTreeSet<&str> = edges
          .iter()
          .filter(|edge| edge.from == position)
          .filter_map(|edge| after.groups.get(&ids[edge.to]).and_then(Option::as_deref))
          .collect();
        dependency(&picked[index], group, &needs, &after)
      })
      .collect()
  };
  debug!(dependencies = dependencies.len(), reparented = reparented.len(), "the landing of the pick");
  Ok(Landing { groups, dependencies, reparented })
}

/// The copy of a picked commit as the grouping sees it: its id and subject
fn copy_commit(commit: &PickedCommit) -> Commit {
  Commit {
    id: commit.new_id.clone(),
    stripped_subject: commit.subject.clone(),
    message: commit.subject.clone(),
    has_body: false,
    author_name: String::new(),
    author_email: String::new(),
    author_timestamp: 0,
    committer_timestamp: 0,
    author_timezone: String::new(),
    committer_timezone: String::new(),
    subject: commit.subject.clone(),
    parent_id: None,
    tree_id: String::new(),
    note: None,
    mapped_commit_id: None,
    mapped_source: None,
    mapped_resolution: None,
    mapped_signed: false,
    changed_time: None,
    subject_parts: SubjectParts::default(),
  }
}

/// The dependency of a picked commit of `group` that needs the commits of the branches `needs`: `None` when `group` is
/// built on each of them (or is one). The fix: the commit moves into the branch of the stack that holds all of them; a
/// commit that needs its own branch too stacks the branch instead, on a branch that holds them and its parent
fn dependency(commit: &PickedCommit, group: &str, needs: &BTreeSet<&str>, after: &Grouped) -> Option<PickDependency> {
  let forest = &after.forest;
  let built_on = forest.chain(group);
  let depends_on: Vec<String> = needs.iter().filter(|need| !built_on.contains(need)).map(|need| (*need).to_string()).collect();
  if depends_on.is_empty() {
    return None;
  }
  let fix = if needs.contains(group) {
    let mut owners: BTreeSet<&str> = needs.iter().copied().filter(|need| *need != group).collect();
    owners.extend(forest.declared_parent(group));
    stack_top(&owners, |branch| forest.chain(branch))
      .filter(|top| !forest.chain(top).contains(&group))
      .map(|top| DependencyFix::Restack(top.to_string()))
  } else {
    stack_top(needs, |branch| forest.chain(branch)).map(|top| DependencyFix::Move(top.to_string()))
  };
  Some(PickDependency {
    commit: commit.new_id.clone(),
    subject: commit.subject.clone(),
    prefix_branch: group.to_string(),
    depends_on,
    fix,
  })
}

/// The branch a commit with this subject lands in on the target, and what decides it
pub fn picked_group(grouping: &GroupingInputs, subject: &str) -> PickedGroup {
  let group = grouping.branch_of(subject);
  let grouped_by = if group.is_none() {
    GroupedBy::None
  } else if parse_subject(subject).prefix.is_some() {
    GroupedBy::Prefix
  } else if issue_group_of(subject, &grouping.issue_groups.entries).is_some() {
    GroupedBy::IssueGroup
  } else {
    GroupedBy::Issue
  };
  PickedGroup { group, grouped_by }
}

/// The undo token of an applied pick: `pick:<previous head>..<new head>` of the target, with
/// `+follow:<worktree id>:<previous head>..<new head>` when the source worktree moved; full ids
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickUndoToken {
  /// The target's move; `None` when only the source moved (a pick again after a follow that failed)
  pub head: Option<(String, String)>,
  pub follow: Option<FollowToken>,
}

/// The move of the source worktree in a `PickUndoToken`
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FollowToken {
  pub worktree_id: String,
  pub previous_head: String,
  pub new_head: String,
}

const PICK_TOKEN: &str = "pick:";
const FOLLOW_PART: &str = "+follow:";

/// `<a>..<b>` of two different full ids of one length
fn parse_move(text: &str) -> Option<(String, String)> {
  let (previous, new) = text.split_once("..")?;
  (is_object_id(previous) && is_object_id(new) && previous.len() == new.len() && previous != new).then(|| (previous.to_string(), new.to_string()))
}

impl PickUndoToken {
  /// A token as `Display` prints it; anything else, abbreviated ids included, is `None`
  pub fn parse(text: &str) -> Option<Self> {
    let rest = text.strip_prefix(PICK_TOKEN)?;
    let (head, follow) = match rest.split_once(FOLLOW_PART) {
      Some((head, follow)) => (head, Some(follow)),
      None => (rest, None),
    };
    let head = if head.is_empty() { None } else { Some(parse_move(head)?) };
    let follow = match follow {
      Some(follow) => {
        let (worktree_id, range) = follow.rsplit_once(':')?;
        let (previous_head, new_head) = parse_move(range)?;
        // a worktree id is a name under `$GIT_COMMON_DIR/worktrees`, never a path
        if worktree_id.is_empty() || worktree_id.contains(['/', '\\']) || worktree_id == "." || worktree_id == ".." {
          return None;
        }
        Some(FollowToken {
          worktree_id: worktree_id.to_string(),
          previous_head,
          new_head,
        })
      }
      None => None,
    };
    (head.is_some() || follow.is_some()).then_some(Self { head, follow })
  }

  /// Whether `text` claims to be a pick token, valid or not
  pub fn is_pick_token(text: &str) -> bool {
    text.starts_with(PICK_TOKEN)
  }
}

impl fmt::Display for PickUndoToken {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(PICK_TOKEN)?;
    if let Some((previous, new)) = &self.head {
      write!(f, "{previous}..{new}")?;
    }
    if let Some(follow) = &self.follow {
      write!(f, "{FOLLOW_PART}{}:{}..{}", follow.worktree_id, follow.previous_head, follow.new_head)?;
    }
    Ok(())
  }
}

/// What the undo of a pick did
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UndonePick {
  /// The target moved back; `false` when the token has no move of it, or it was undone before
  pub target_undone: bool,
  /// The source worktree moved back; `false` when the token has no move of it, or it was undone before
  pub follow_undone: bool,
  /// Every move of the token was undone before: nothing changed now
  pub already_undone: bool,
}

/// Undo an applied pick: the target branch moves back from the token's new head to its previous head, and the source
/// worktree that followed moves back too, each with its files, through the same guarded update with the trees swapped
/// (`check_pick_undo`). Both are checked before either moves, before the repository lock; under it only the witness (the
/// HEAD of each worktree with the mark of an interrupted move, `lock_prepared_move`) and the moves. A worktree with
/// such a mark before the check has its files follow under the lock first, and the check runs there. `HeadMoved` when
/// one moved on, `NotAnUpdate` when its last move is not this pick, `UndoBlocked` when local changes sit on a path the
/// undo writes. Undoing again is no error: `already_undone`, and no lock
#[instrument(skip(git_executor))]
pub fn undo_pick_core(git_executor: &GitCommandExecutor, repo_path: &str, token: &PickUndoToken, lock_timeout: Duration) -> Result<UndonePick> {
  // the guards, the lock, the marks and the moves of the target take the directories read here
  let git_executor = &with_dirs_of(git_executor, repo_path)?;
  let source = token
    .follow
    .as_ref()
    .map(|follow| worktree_path(git_executor, repo_path, &follow.worktree_id))
    .transpose()?;
  let mut worktrees = vec![repo_path];
  worktrees.extend(source.as_deref());
  let check = || -> Result<PickUndo> {
    let ready = |path: &str, previous: &str, new: &str| match check_pick_undo(git_executor, path, previous, new)? {
      UndoCheck::Ready(undo) if !undo.blocked().is_empty() => Err(anyhow::Error::new(UndoBlocked { paths: undo.blocked().to_vec() })),
      checked => Ok(checked),
    };
    let target = token.head.as_ref().map(|(previous, new)| ready(repo_path, previous, new)).transpose()?;
    let source = match (&token.follow, &source) {
      (Some(follow), Some(path)) => Some((path.clone(), ready(path, &follow.previous_head, &follow.new_head)?, pending_mark(git_executor, path)?)),
      _ => None,
    };
    Ok(PickUndo { target, source })
  };
  let lock_wait = LockWait::Bounded(lock_timeout);
  let (undo, _lock) = if any_pending(git_executor, &worktrees)? {
    // an interrupted move: its files follow under the lock, then the check reads them
    let lock = lock_wait.lock(git_executor, repo_path)?;
    finish_pending(git_executor, &worktrees)?;
    (check()?, Some(lock))
  } else {
    let checked = check();
    if checked.as_ref().is_ok_and(PickUndo::undone_before) {
      (checked?, None)
    } else {
      lock_prepared_move((lock_wait, None), git_executor, repo_path, checked, || {
        finish_pending(git_executor, &worktrees[1..])?;
        check()
      })?
    }
  };
  if let Some(UndoCheck::Ready(target)) = &undo.target {
    apply_update_undo(git_executor, repo_path, target)?;
  }
  if let Some((path, UndoCheck::Ready(source), _)) = &undo.source {
    apply_update_undo(git_executor, path, source)?;
  }
  let moved = |checked: Option<&UndoCheck>| matches!(checked, Some(UndoCheck::Ready(_)));
  let undone = UndonePick {
    target_undone: moved(undo.target.as_ref()),
    follow_undone: moved(undo.source.as_ref().map(|(_, checked, _)| checked)),
    already_undone: undo.undone_before(),
  };
  info!(?undone, "undid the pick");
  Ok(undone)
}

/// The checked undo of a pick: of the target, and of the source worktree that followed with its top level and the mark
/// of an interrupted move of it; `None` for a move the token has none of
struct PickUndo {
  target: Option<UndoCheck>,
  source: Option<(String, UndoCheck, String)>,
}

impl PickUndo {
  /// Every move of the token was undone before: nothing to write
  fn undone_before(&self) -> bool {
    let ready = |checked: Option<&UndoCheck>| matches!(checked, Some(UndoCheck::Ready(_)));
    !ready(self.target.as_ref()) && !ready(self.source.as_ref().map(|(_, checked, _)| checked))
  }
}

impl Prepared for PickUndo {
  /// The HEAD of the target, and the HEAD and the mark of the source in its directory
  fn witness(&self) -> Witness {
    let mut witness = self.target.as_ref().map_or_default(Prepared::witness);
    if let Some((path, checked, mark)) = &self.source {
      witness.elsewhere.push((path.clone(), checked.witness().with_ref(mark, None)));
    }
    witness
  }

  /// A checked undo writes no object
  fn discard(&self, _git_executor: &GitCommandExecutor, _repository_path: &str) {}

  /// The undo of the target and of the source that followed, each in its directory
  fn worktree_moves(&self, repository_path: &str) -> Vec<WorktreeMove> {
    let mut moves = self.target.as_ref().map_or_else(Vec::new, |target| target.worktree_moves(repository_path));
    if let Some((path, checked, _)) = &self.source {
      moves.extend(checked.worktree_moves(path));
    }
    moves
  }
}

/// The top level of the worktree `id` of the repository of `repo_path`: `main`, the first of `git worktree list`, or a
/// linked one by the `gitdir` file git keeps for it in `$GIT_COMMON_DIR/worktrees/<id>`
fn worktree_path(git_executor: &GitCommandExecutor, repo_path: &str, id: &str) -> Result<String> {
  if id == "main" {
    let output = git_executor.cmd(&["worktree", "list", "--porcelain", "-z"], repo_path).bytes()?;
    let output = String::from_utf8_lossy(&output);
    return output
      .split('\0')
      .find_map(|field| field.strip_prefix("worktree "))
      .map(str::to_string)
      .ok_or_else(|| anyhow!("git worktree list names no main worktree"));
  }
  let common_dir = git_common_dir(git_executor, repo_path)?;
  let gitdir_file = Path::new(&common_dir).join("worktrees").join(id).join("gitdir");
  let gitdir = std::fs::read_to_string(&gitdir_file).map_err(|e| anyhow!("The worktree {id} of the undo token is gone ({}: {e})", gitdir_file.display()))?;
  let gitdir = Path::new(gitdir.trim());
  gitdir
    .parent()
    .and_then(Path::to_str)
    .map(str::to_string)
    .ok_or_else(|| anyhow!("Unexpected gitdir of the worktree {id}: {}", gitdir.display()))
}

#[cfg(test)]
#[path = "pick_test.rs"]
mod pick_test;
