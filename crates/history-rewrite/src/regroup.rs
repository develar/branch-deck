//! Regrouping commits: one history rewrite that sets the `(prefix)` of many commits, for a whole plan, a branch rename
//! or a restack, the issue groups (`issue_groups.rs`) that group commits without a rewrite, and the stack parents
//! (`stack_parents.rs`) that stack branches without one; a rename carries the line of a parked branch (`parked.rs`). The
//! plan is applied in memory to every subject ahead of the baseline and the result is validated before anything is
//! written; fixups follow their targets; the rewrite only happens on the HEAD the plan was computed for, and HEAD, the
//! issue groups, the stack parents and the parked branches move in one ref transaction. Message-only: the trees, the index and the working tree stay as they are
//! (docs/design/git-operations.md).

use crate::autosquash::plan_autosquash;
use crate::baseline::NoBaseline;
use crate::commit_grouper::{GroupingInputs, issue_group_of};
use crate::commit_ids::{IdMatch, match_commit_id};
use crate::fixup_targets::check_fixup_targets;
use crate::issue_groups::{ISSUE_GROUPS, ISSUE_GROUPS_REF, validate_issue_group_name, validate_issue_key, validate_leaf_name};
use crate::move_commits::{validate_branch_name, with_branch_prefix};
use crate::needs::{NEEDS, NEEDS_DROP_MESSAGE, NEEDS_REF};
use crate::parked::{PARKED, PARKED_DROP_MESSAGE, PARKED_REF};
use crate::repository_lock::{LockWait, MovedHead, Prepared, RepositoryLock, RepositoryLocked, RewriteOptions, Witness, ensure_expected_head, lock_prepared};
use crate::reword::{normalize_message, prepare_reword_at};
use crate::snapshot::{Grouped, Snapshot, group_commits};
use crate::stack::{StackForest, problem_view};
use crate::stack_parents::{STACK_PARENTS, STACK_PARENTS_DROP_MESSAGE, STACK_PARENTS_REF};
use crate::store_lines::{LineStore, StoreLineProblem, StoreLines, StoreMoved, format_store_lines, read_store_head, undo_over_drops};
use domain_types::commit::Commit;
use domain_types::error::ErrorCode;
use domain_types::rewrite::RegroupPlan;
use domain_types::stack::{StackProblem, StackProblemView, stack_path};
use git_executor::git_command_executor::GitCommandExecutor;
use git_ops::commit_list::UnrelatedHistory;
use git_ops::commit_signing::{Signing, commit_signing};
use git_ops::commit_writer::{StoreCommit, WrittenCommits, WrittenStore, write_commits_with_notes, write_store_commits};
use git_ops::ref_transaction::RefTransaction;
use git_ops::revs::{DETACHED, checked_out_branch, checked_out_ref, is_object_id, read_head, short_id, with_dirs_of};
use git_ops::reword_commits::PreparedReword;
use git_ops::rewrite_guard::HeadMoved;
use git_ops::squash_commits::{CheckedRestore, check_restore};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use sync_utils::commit_subject::parse_subject;
use sync_utils::issue_pattern::find_issue_number;
use tracing::{info, instrument};

#[derive(Debug, Clone, Default)]
pub struct RegroupOptions<'a> {
  /// The HEAD the plan was made for (`brd status` printed it); abbreviated ids are fine. Another HEAD is `HeadMoved`,
  /// also for a regroup that changes only the issue groups
  pub expect_head: Option<String>,
  /// Accept a HEAD that has commits on top of `expect_head`, which is still a commit ahead of the baseline: the commits
  /// appended since then are regrouped with the others (`RegroupOutcome::appended`)
  pub allow_append: bool,
  /// Compute and validate the result, write nothing
  pub dry_run: bool,
  /// How the regroup waits for another holder of the lock (`RewriteOptions::lock_wait`)
  pub lock_wait: LockWait<'a>,
  /// The repository lock the caller holds, so that it can write more under it (`brd group --sync`); `None` takes the
  /// lock for the regroup only
  pub held_lock: Option<&'a RepositoryLock>,
  /// In a lease of the pool, the full ref of the branch its commits land on (`refs/heads/master`): the regroup reads the
  /// commits ahead of it instead of the ones ahead of the baseline, and a detached HEAD, as a lease has, is its target
  /// (`brd reword`). `None` elsewhere: a detached HEAD is `DetachedHead`
  pub lease_home: Option<String>,
}

impl<'a> RegroupOptions<'a> {
  /// The lock of the regroup as a rewrite takes it (`RewriteOptions::lock_prepared`)
  fn rewrite_options(&self) -> RewriteOptions<'a> {
    RewriteOptions {
      expect_head: self.expect_head.clone(),
      lock_wait: self.lock_wait,
      held_lock: self.held_lock,
    }
  }
}

/// A commit ahead of the baseline after the regroup
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegroupedCommit {
  pub id: String,
  /// The id after the rewrite; the same as `id` for a dry run and for commits older than every changed one
  pub new_id: String,
  pub previous_message: String,
  pub message: String,
  pub changed: bool,
  /// The branch the commit is grouped into afterwards (the leaf); `None` if unassigned
  pub group: Option<String>,
  /// The branch the commit was grouped into before
  pub previous_group: Option<String>,
}

#[derive(Debug, Clone)]
pub struct RegroupOutcome {
  pub previous_head: String,
  /// The HEAD after the rewrite; `previous_head` for a dry run or when no message changed
  pub new_head: String,
  /// The issue groups and the stack parents afterwards
  pub grouping: GroupingInputs,
  /// How the issue groups change; `None` when they stay as they are
  pub issue_groups: Option<MapChange>,
  /// How the stack parents change; `None` when they stay as they are
  pub stack_parents: Option<MapChange>,
  /// How the parked branches change (a rename carries the line of a parked branch); `None` when they stay as they are
  pub parked: Option<MapChange>,
  /// How the declared needs change (a rename carries them, as key and as value); `None` when they stay as they are
  pub needs: Option<MapChange>,
  /// Every commit ahead of the baseline, oldest first
  pub commits: Vec<RegroupedCommit>,
  /// How the branches stack afterwards
  pub forest: StackForest,
  /// Problems of the result that already existed before it: reported, not refused. `(branch, problem)`
  pub kept_problems: Vec<(String, StackProblemView)>,
  /// The branches whose declared parent had commits before and has none afterwards: they stay stacked on it and are
  /// built on the nearest ancestor with commits, or the baseline, until it has commits again
  pub orphaned_children: Vec<String>,
  /// With `RegroupOptions::allow_append`: the commits on top of the expected HEAD, oldest first (ids before the rewrite)
  pub appended: Vec<String>,
}

impl RegroupOutcome {
  pub fn changed_count(&self) -> usize {
    self.commits.iter().filter(|commit| commit.changed).count()
  }
}

/// How a regroup changes a line map: the issue groups (issue key -> branch name), the stack parents (child -> parent)
/// or the parked branches (branch -> note)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapChange {
  /// The commit of the store before; `None` when the ref did not exist
  pub previous_commit: Option<String>,
  /// The commit written; `None` for a dry run
  pub new_commit: Option<String>,
  /// The entries before
  pub previous_entries: BTreeMap<String, String>,
  /// The entries afterwards: the change sets or removes only the keys it names (and a rename the entries of the old
  /// name); a key that groups or stacks no branch on this HEAD stays, for another branch or worktree
  pub entries: BTreeMap<String, String>,
  /// The lines of the store that are not used, written back as they are, without those of a key the change sets or
  /// removes
  pub kept_lines: Vec<String>,
}

/// What `brd undo` moves back, as a regroup printed it: the parts of the refs it moved, joined by `+` in this order:
/// `H1..H2` for a rewrite, `groups:G1..G2` for the issue groups, `stacks:S1..S2` for the stack parents, `parked:P1..P2`
/// for the parked branches. A `G1`, `S1` or `P1` of zeros stands for a store that did not exist
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UndoToken {
  /// `(previous head, new head)`
  pub head: Option<(String, String)>,
  /// `(previous commit, new commit)` of `ISSUE_GROUPS_REF`; the previous one is `None` when there was no store
  pub issue_groups: Option<(Option<String>, String)>,
  /// `(previous commit, new commit)` of `STACK_PARENTS_REF`; the previous one is `None` when there was no store
  pub stack_parents: Option<(Option<String>, String)>,
  /// `(previous commit, new commit)` of `PARKED_REF`; the previous one is `None` when there was no store
  pub parked: Option<(Option<String>, String)>,
  /// `(previous commit, new commit)` of `NEEDS_REF`; the previous one is `None` when there was no store
  pub needs: Option<(Option<String>, String)>,
}

const GROUPS_TOKEN: &str = "groups:";
const STACKS_TOKEN: &str = "stacks:";
const PARKED_TOKEN: &str = "parked:";
const NEEDS_TOKEN: &str = "needs:";

impl UndoToken {
  /// The token of what a regroup wrote; `None` for a dry run and when nothing changed
  pub fn of(outcome: &RegroupOutcome) -> Option<Self> {
    let head = (outcome.new_head != outcome.previous_head).then(|| (outcome.previous_head.clone(), outcome.new_head.clone()));
    let written = |change: &Option<MapChange>| {
      change
        .as_ref()
        .and_then(|change| change.new_commit.clone().map(|new| (change.previous_commit.clone(), new)))
    };
    let token = Self {
      head,
      issue_groups: written(&outcome.issue_groups),
      stack_parents: written(&outcome.stack_parents),
      parked: written(&outcome.parked),
      needs: written(&outcome.needs),
    };
    (token.head.is_some() || token.issue_groups.is_some() || token.stack_parents.is_some() || token.parked.is_some() || token.needs.is_some()).then_some(token)
  }

  /// A token as `of` prints it: full ids (40 or 64 hex digits), one `..` per pair, each part at most once and in the
  /// order of `of`, and a previous map of zeros only of the length of the new one; anything else is `None`
  pub fn parse(text: &str) -> Option<Self> {
    let pair = |text: &str| -> Option<(String, String)> {
      let (previous, new) = text.split_once("..")?;
      (is_object_id(previous) && is_object_id(new) && previous.len() == new.len()).then(|| (previous.to_string(), new.to_string()))
    };
    let map = |text: &str| pair(text).map(|(previous, new)| ((!previous.bytes().all(|b| b == b'0')).then_some(previous), new));
    let mut token = Self {
      head: None,
      issue_groups: None,
      stack_parents: None,
      parked: None,
      needs: None,
    };
    // the index of the last part read: 1 head, 2 issue groups, 3 stack parents, 4 parked branches, 5 declared needs
    let mut last = 0;
    for part in text.split('+') {
      let index = if let Some(rest) = part.strip_prefix(GROUPS_TOKEN) {
        token.issue_groups = Some(map(rest)?);
        2
      } else if let Some(rest) = part.strip_prefix(STACKS_TOKEN) {
        token.stack_parents = Some(map(rest)?);
        3
      } else if let Some(rest) = part.strip_prefix(PARKED_TOKEN) {
        token.parked = Some(map(rest)?);
        4
      } else if let Some(rest) = part.strip_prefix(NEEDS_TOKEN) {
        token.needs = Some(map(rest)?);
        5
      } else {
        token.head = Some(pair(part)?);
        1
      };
      if index <= last {
        return None;
      }
      last = index;
    }
    // a zero head is no commit
    let zero_head = token
      .head
      .as_ref()
      .is_some_and(|(previous, new)| [previous, new].iter().any(|id| id.bytes().all(|b| b == b'0')));
    (!zero_head).then_some(token)
  }
}

impl std::fmt::Display for UndoToken {
  fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    let mut parts = Vec::with_capacity(5);
    if let Some((previous, new)) = &self.head {
      parts.push(format!("{previous}..{new}"));
    }
    let maps = [
      (GROUPS_TOKEN, &self.issue_groups),
      (STACKS_TOKEN, &self.stack_parents),
      (PARKED_TOKEN, &self.parked),
      (NEEDS_TOKEN, &self.needs),
    ];
    for (name, (previous, new)) in maps.into_iter().filter_map(|(name, pair)| pair.as_ref().map(|pair| (name, pair))) {
      let previous = previous.clone().unwrap_or_else(|| "0".repeat(new.len()));
      parts.push(format!("{name}{previous}..{new}"));
    }
    f.write_str(&parts.join("+"))
  }
}

#[derive(Debug, thiserror::Error)]
pub enum RegroupError {
  /// The plan is malformed, or its result has a problem the plan introduced
  #[error("{message}")]
  InvalidPlan { message: String, commits: Vec<String> },
  /// Ids that are not commits ahead of the baseline
  #[error("Not commits ahead of the baseline: {}", .commits.join(", "))]
  NotAheadOfBaseline { commits: Vec<String> },
  /// The rewrite would change what fixups fold into (`fixup_targets.rs`); the text names no action, each surface adds
  /// its own (`brd fold`, the app's Squash Fixups)
  #[error("{}: {}", .refusal.reason(), .commits.join(", "))]
  FixupsStranded { refusal: FixupRefusal, commits: Vec<String> },
  #[error(transparent)]
  HeadMoved(HeadMoved),
  /// The issue groups changed since they were read
  #[error(transparent)]
  GroupsMoved(StoreMoved),
  /// The stack parents changed since they were read
  #[error(transparent)]
  StacksMoved(StoreMoved),
  /// The parked branches changed since they were read
  #[error(transparent)]
  ParkedMoved(StoreMoved),
  /// The declared needs changed since they were read
  #[error(transparent)]
  NeedsMoved(StoreMoved),
  #[error(transparent)]
  Locked(RepositoryLocked),
  #[error("{0}")]
  OperationInProgress(String),
  #[error("{0}")]
  DetachedHead(String),
  #[error("{0:#}")]
  Other(anyhow::Error),
}

impl RegroupError {
  pub(crate) fn invalid(message: impl Into<String>, commits: Vec<String>) -> Self {
    Self::InvalidPlan { message: message.into(), commits }
  }

  /// `GroupsMoved`, `StacksMoved`, `ParkedMoved` or `NeedsMoved`, by the store whose ref moved
  fn store_moved(moved: StoreMoved) -> Self {
    if moved.store_ref == STACK_PARENTS.store_ref {
      Self::StacksMoved(moved)
    } else if moved.store_ref == PARKED.store_ref {
      Self::ParkedMoved(moved)
    } else if moved.store_ref == NEEDS.store_ref {
      Self::NeedsMoved(moved)
    } else {
      Self::GroupsMoved(moved)
    }
  }

  /// The stable code of the error; `None` for a failure without a code of its own (git, IO), which `bd` prints as
  /// `git_error` and the app answers as `internal`. A refusal of fixups is `invalid_plan`: each surface adds its action
  pub fn code(&self) -> Option<ErrorCode> {
    Some(match self {
      Self::InvalidPlan { .. } | Self::FixupsStranded { .. } => ErrorCode::InvalidPlan,
      Self::NotAheadOfBaseline { .. } => ErrorCode::NotAheadOfBaseline,
      Self::HeadMoved(_) => ErrorCode::HeadMoved,
      Self::GroupsMoved(_) => ErrorCode::GroupsMoved,
      Self::StacksMoved(_) => ErrorCode::StacksMoved,
      Self::ParkedMoved(_) => ErrorCode::ParkedMoved,
      Self::NeedsMoved(_) => ErrorCode::NeedsMoved,
      Self::Locked(_) => ErrorCode::Locked,
      Self::OperationInProgress(_) => ErrorCode::OperationInProgress,
      Self::DetachedHead(_) => ErrorCode::DetachedHead,
      Self::Other(error) if error.downcast_ref::<NoBaseline>().is_some() => ErrorCode::NoBaseline,
      Self::Other(error) if error.downcast_ref::<UnrelatedHistory>().is_some() => ErrorCode::UnrelatedHistory,
      Self::Other(_) => return None,
    })
  }

  /// The words of an undo that this error refuses because a ref moved on since the rewrite (`ErrorCode::in_undo`
  /// makes it `undo_stale`): what moved, without the advice to retry; `None` for any other error, whose words stay
  pub fn undo_message(&self) -> Option<String> {
    match self {
      Self::HeadMoved(moved) => Some(moved.undo_message()),
      Self::GroupsMoved(moved) | Self::StacksMoved(moved) | Self::ParkedMoved(moved) | Self::NeedsMoved(moved) => Some(moved.undo_message()),
      _ => None,
    }
  }

  /// The commits the error is about
  pub fn commits(&self) -> &[String] {
    match self {
      Self::InvalidPlan { commits, .. } | Self::NotAheadOfBaseline { commits } | Self::FixupsStranded { commits, .. } => commits,
      _ => &[],
    }
  }
}

/// How a rewrite of messages would strand fixups (`RegroupError::FixupsStranded`)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FixupRefusal {
  /// A `fixup!`, `squash!` or `amend!` marker added or removed
  MarkerChanged,
  /// Fixups that would fold into another target or none
  Retargeted,
  /// Fixups that name their target by its id, which the rewrite changes
  NamedById,
  /// An `amend!` that waits to replace the message of a reworded commit at the next fold
  AmendWaits,
}

impl FixupRefusal {
  /// The reason, without what to do about it
  pub const fn reason(self) -> &'static str {
    match self {
      Self::MarkerChanged => "A reword may not add or remove a fixup!, squash! or amend! marker, which decides what folds where",
      Self::Retargeted => "Fixups would fold into another target or none",
      Self::NamedById => "Fixups name their target by its id, which the rewrite changes",
      Self::AmendWaits => "An amend! waits to replace the message of a reworded commit at the next fold",
    }
  }
}

impl MovedHead for RegroupError {
  fn head_moved(&self) -> bool {
    matches!(self, Self::HeadMoved(_))
  }
}

impl From<anyhow::Error> for RegroupError {
  fn from(error: anyhow::Error) -> Self {
    if let Some(moved) = error.downcast_ref::<HeadMoved>() {
      return Self::HeadMoved(moved.clone());
    }
    if let Some(moved) = error.downcast_ref::<StoreMoved>() {
      return Self::store_moved(moved.clone());
    }
    if let Some(locked) = error.downcast_ref::<RepositoryLocked>() {
      return Self::Locked(locked.clone());
    }
    Self::Other(error)
  }
}

/// Where each commit of a plan goes: `Some(path)` or `None` for no prefix
pub(crate) type Assignment = Vec<(String, Option<String>)>;

/// Issue key -> branch name
pub type IssueGroupEntries = BTreeMap<String, String>;

/// What a regroup changes, before it is validated
#[derive(Default)]
pub(crate) struct Change {
  pub(crate) assignment: Assignment,
  /// Full id -> the whole new message (`reword.rs`), cleaned up as `git commit` does before the assignment applies
  pub(crate) messages: HashMap<String, String>,
  /// Issue key -> branch name afterwards; `None` leaves the issue groups as they are
  pub(crate) issue_groups: Option<IssueGroupEntries>,
  /// The keys the plan groups: each must group a commit afterwards
  pub(crate) grouped_keys: BTreeSet<String>,
  /// The keys the plan ungroups
  pub(crate) ungrouped_keys: BTreeSet<String>,
  /// Child -> parent afterwards; `None` leaves the stack parents as they are
  pub(crate) stack_parents: Option<BTreeMap<String, String>>,
  /// The children whose line the change sets or removes
  pub(crate) stack_children: BTreeSet<String>,
  /// Branch -> note afterwards; `None` leaves the parked branches as they are
  pub(crate) parked: Option<BTreeMap<String, String>>,
  /// The branches whose line the change sets or removes
  pub(crate) parked_branches: BTreeSet<String>,
  /// Branch -> needed branches afterwards; `None` leaves the declared needs as they are
  pub(crate) needs: Option<BTreeMap<String, String>>,
  /// The branches whose needs line the change sets or removes
  pub(crate) needs_branches: BTreeSet<String>,
}

impl From<Assignment> for Change {
  fn from(assignment: Assignment) -> Self {
    Self { assignment, ..Self::default() }
  }
}

/// Apply `plan` in one history rewrite
pub fn regroup_commits_core(git_executor: &GitCommandExecutor, repository_path: &str, plan: &RegroupPlan, options: &RegroupOptions) -> Result<RegroupOutcome, RegroupError> {
  regroup_commits_accepted(git_executor, repository_path, plan, options, |_| Ok(()))
}

/// `regroup_commits_core` with one more check of the validated result before anything is written: `accept` refuses
/// it with an error, e.g. a plan field the caller handles (the descriptions of `brd group`)
#[instrument(skip(git_executor, plan, options, accept), fields(branches = plan.branches.len(), unassign = plan.unassign.len(), dry_run = options.dry_run))]
pub fn regroup_commits_accepted(
  git_executor: &GitCommandExecutor,
  repository_path: &str,
  plan: &RegroupPlan,
  options: &RegroupOptions,
  accept: impl FnMut(&RegroupOutcome) -> Result<(), RegroupError>,
) -> Result<RegroupOutcome, RegroupError> {
  regroup_accepted(git_executor, repository_path, options, |snapshot| resolve_plan(snapshot, plan), accept)
}

/// Apply the plan that `plan` makes from the snapshot: a plan that depends on how the commits group now (`move_plan.rs`)
/// is computed for exactly the HEAD it rewrites, once more under the lock when a ref moved after the snapshot
pub fn regroup_planned(
  git_executor: &GitCommandExecutor,
  repository_path: &str,
  options: &RegroupOptions,
  mut plan: impl FnMut(&Snapshot) -> Result<RegroupPlan, RegroupError>,
) -> Result<RegroupOutcome, RegroupError> {
  regroup_with(git_executor, repository_path, options, |snapshot| resolve_plan(snapshot, &plan(snapshot)?))
}

/// Rename branch `old_leaf` to `new_leaf` (a leaf, without `/`): every commit whose prefix path names `old_leaf` gets it
/// replaced, its children included; the issue groups named `old_leaf` are renamed without a rewrite; an issue branch
/// named `old_leaf` becomes the issue group `old_leaf -> new_leaf`, also without a rewrite. The
/// stack parents rename `old_leaf` as a child, and as the parent of a child with commits on this HEAD: a child of
/// another worktree keeps its parent. A parked `old_leaf` parks `new_leaf` with its note (a parked `new_leaf` keeps its
/// own). An existing name merges the branches
#[instrument(skip(git_executor))]
pub fn rename_branch_core(
  git_executor: &GitCommandExecutor,
  repository_path: &str,
  old_leaf: &str,
  new_leaf: &str,
  options: &RegroupOptions,
) -> Result<RegroupOutcome, RegroupError> {
  validate_branch_name(new_leaf).map_err(|e| RegroupError::invalid(format!("{e:#}"), Vec::new()))?;
  if new_leaf.contains('/') {
    return Err(RegroupError::invalid(format!("The new name {new_leaf:?} must be a branch name, not a path"), Vec::new()));
  }
  regroup_with(git_executor, repository_path, options, |snapshot| {
    let entries = &snapshot.grouping.issue_groups.entries;
    let mut issue_branch_key = None;
    let mut assignment = Assignment::new();
    for commit in &snapshot.commits {
      let parsed = parse_subject(&commit.subject);
      let path = match parsed.prefix {
        Some(prefix) => stack_path(prefix).ok(),
        // an issue group is renamed in the issue groups below
        None if issue_group_of(&commit.subject, entries).is_some() => None,
        // an issue branch becomes an issue group below
        None if snapshot.groups.get(&commit.id).is_some_and(|group| group.as_deref() == Some(old_leaf)) => {
          issue_branch_key = Some(old_leaf);
          None
        }
        None => None,
      };
      if let Some(path) = path.filter(|path| path.iter().any(|level| level == old_leaf)) {
        let renamed: Vec<&str> = path.iter().map(|level| if level == old_leaf { new_leaf } else { level.as_str() }).collect();
        assignment.push((commit.id.clone(), Some(renamed.join("/"))));
      }
    }
    let grouped_through_map = snapshot
      .commits
      .iter()
      .any(|commit| issue_group_of(&commit.subject, entries).is_some_and(|(_, name)| name == old_leaf));
    if assignment.is_empty() && !grouped_through_map && issue_branch_key.is_none() {
      return Err(RegroupError::invalid(
        format!("No branch named {old_leaf:?} among the commits ahead of the baseline"),
        Vec::new(),
      ));
    }
    let mut renamed: IssueGroupEntries = entries
      .iter()
      .map(|(key, name)| (key.clone(), if name == old_leaf { new_leaf.to_string() } else { name.clone() }))
      .chain(issue_branch_key.map(|key| (key.to_string(), new_leaf.to_string())))
      .collect();
    // a key renamed into its own name is its issue branch again
    renamed.retain(|key, name| key != name || name != new_leaf);
    let issue_groups = (renamed != *entries).then_some(renamed);
    let stack_parents = renamed_stack_parents(snapshot, old_leaf, new_leaf)?;
    let parked = renamed_parked(&snapshot.grouping.parked.entries, old_leaf, new_leaf);
    let (needs, needs_branches) = renamed_needs(&snapshot.grouping.needs.entries, old_leaf, new_leaf);
    Ok(Change {
      assignment,
      issue_groups,
      stack_children: stack_parents.as_ref().map_or_else(BTreeSet::new, |_| [old_leaf, new_leaf].map(str::to_string).into()),
      stack_parents,
      parked_branches: parked.as_ref().map_or_else(BTreeSet::new, |_| [old_leaf, new_leaf].map(str::to_string).into()),
      parked,
      needs,
      needs_branches,
      ..Change::default()
    })
  })
}

/// The stack parents after renaming `old_leaf` to `new_leaf`: as a child (the rename names it on this HEAD, also as a
/// level without commits of its own), and as the parent of a child with commits on this HEAD; `None` when nothing
/// changes. Merging into a branch with another parent is `invalid_plan`
fn renamed_stack_parents(snapshot: &Snapshot, old_leaf: &str, new_leaf: &str) -> Result<Option<BTreeMap<String, String>>, RegroupError> {
  let before = &snapshot.grouping.stack_parents.entries;
  let with_commits: HashSet<&str> = snapshot.groups.values().filter_map(Option::as_deref).collect();
  let mut renamed: BTreeMap<String, String> = BTreeMap::new();
  for (child, parent) in before {
    let parent = if parent == old_leaf && with_commits.contains(child.as_str()) {
      new_leaf.to_string()
    } else {
      parent.clone()
    };
    let child = if child == old_leaf { new_leaf.to_string() } else { child.clone() };
    if child == parent {
      return Err(RegroupError::invalid(
        format!("Renaming {old_leaf} to {new_leaf} would make {child} its own parent"),
        Vec::new(),
      ));
    }
    if let Some(other) = renamed.get(&child).filter(|other| **other != parent) {
      return Err(RegroupError::invalid(
        format!("Renaming {old_leaf} to {new_leaf} would give {child} two stack parents: {other}, {parent}"),
        Vec::new(),
      ));
    }
    renamed.insert(child, parent);
  }
  Ok((renamed != *before).then_some(renamed))
}

/// The parked branches after renaming `old_leaf` to `new_leaf`: the line of `old_leaf` goes to `new_leaf`, unless
/// `new_leaf` is parked already (a merge keeps its note); `None` when `old_leaf` is not parked
fn renamed_parked(before: &BTreeMap<String, String>, old_leaf: &str, new_leaf: &str) -> Option<BTreeMap<String, String>> {
  let mut renamed = before.clone();
  let note = renamed.remove(old_leaf)?;
  renamed.entry(new_leaf.to_string()).or_insert(note);
  Some(renamed)
}

/// The declared needs after renaming `old_leaf` to `new_leaf`: as the branch that needs (the key, merged into an
/// existing line of `new_leaf`) and as a local branch it needs (the value); `None` when `old_leaf` is in neither. The
/// second element names the lines the change sets or removes
fn renamed_needs(before: &BTreeMap<String, String>, old_leaf: &str, new_leaf: &str) -> (Option<BTreeMap<String, String>>, BTreeSet<String>) {
  let renamed_value = |value: &str, branch: &str| -> Option<String> {
    let mut needs: BTreeSet<&str> = value.split_whitespace().map(|need| if need == old_leaf { new_leaf } else { need }).collect();
    // a branch renamed into the name it needs would need itself: the line goes
    needs.remove(branch);
    (!needs.is_empty()).then(|| needs.into_iter().collect::<Vec<_>>().join(" "))
  };
  let mut renamed: BTreeMap<String, String> = BTreeMap::new();
  for (branch, value) in before {
    let branch = if branch == old_leaf { new_leaf } else { branch.as_str() };
    let Some(value) = renamed_value(value, branch) else { continue };
    renamed
      .entry(branch.to_string())
      .and_modify(|kept| {
        let mut merged: BTreeSet<&str> = kept.split_whitespace().chain(value.split_whitespace()).collect();
        merged.remove(branch);
        *kept = merged.into_iter().collect::<Vec<_>>().join(" ");
      })
      .or_insert(value);
  }
  if renamed == *before {
    return (None, BTreeSet::new());
  }
  let touched = before
    .keys()
    .chain(renamed.keys())
    .filter(|branch| before.get(*branch) != renamed.get(*branch))
    .cloned()
    .collect();
  (Some(renamed), touched)
}

/// Whether a commit ahead of the baseline is grouped into `branch`
fn has_commits(snapshot: &Snapshot, branch: &str) -> bool {
  snapshot.groups.values().any(|group| group.as_deref() == Some(branch))
}

/// A stack change: one branch on another, a branch made a root, a branch taken out of its stack, or several branches
/// stacked oldest-first
#[derive(Debug, Clone, Copy)]
pub enum Restack<'a> {
  On {
    leaf: &'a str,
    parent: &'a str,
  },
  Off {
    leaf: &'a str,
  },
  /// The branch made a root, the branches stacked on it restacked onto its parent (roots, of a root): the rest of the
  /// stack stays whole
  TakeOut {
    leaf: &'a str,
  },
  Together {
    names: &'a [String],
  },
}

/// Stack branches in the stack parents, or make a branch a root, without a rewrite: only commits whose prefix declares
/// another parent get a bare `(leaf)`. An issue branch and an issue group are stacked like any branch
#[instrument(skip(git_executor))]
pub fn restack_core(git_executor: &GitCommandExecutor, repository_path: &str, restack: &Restack<'_>, options: &RegroupOptions) -> Result<RegroupOutcome, RegroupError> {
  if let Restack::On { parent, .. } = restack {
    validate_branch_name(parent).map_err(|e| RegroupError::invalid(format!("{e:#}"), Vec::new()))?;
    if parent.contains('/') {
      return Err(RegroupError::invalid(format!("The parent {parent:?} must be a branch name, not a path"), Vec::new()));
    }
  }
  regroup_with(git_executor, repository_path, options, |snapshot| {
    let (set, unstacked) = match restack {
      Restack::On { leaf, parent } => {
        if !has_commits(snapshot, leaf) {
          return Err(RegroupError::invalid(
            format!("No branch named {leaf:?} among the commits ahead of the baseline"),
            Vec::new(),
          ));
        }
        (BTreeMap::from([(leaf.to_string(), parent.to_string())]), BTreeSet::new())
      }
      Restack::Off { leaf } => (BTreeMap::new(), BTreeSet::from([leaf.to_string()])),
      Restack::TakeOut { leaf } => take_out_edges(snapshot, leaf)?,
      Restack::Together { names } => (together_chain(snapshot, names)?, BTreeSet::new()),
    };
    with_stack_parents(snapshot, Change::default(), set, unstacked)
  })
}

/// The edges that take `leaf` out of its stack: of a branch with a parent, its children onto that parent and its own
/// line removed; of a root, the lines of its children removed, each a root then
fn take_out_edges(snapshot: &Snapshot, leaf: &str) -> Result<(BTreeMap<String, String>, BTreeSet<String>), RegroupError> {
  validate_leaf_name(leaf, "branch name").map_err(|message| RegroupError::invalid(message, Vec::new()))?;
  let forest = &snapshot.forest;
  let children = forest.children_of(leaf);
  if children.is_empty() {
    return Err(RegroupError::invalid(format!("No branch is stacked on {leaf}: unstack it instead"), Vec::new()));
  }
  Ok(match forest.declared_parent(leaf) {
    Some(parent) => (
      children.into_iter().map(|child| (child.to_string(), parent.to_string())).collect(),
      BTreeSet::from([leaf.to_string()]),
    ),
    None => (BTreeMap::new(), children.into_iter().map(str::to_string).collect()),
  })
}

/// The edges that stack `names` oldest-first, leaving an existing ancestor edge alone
fn together_chain(snapshot: &Snapshot, names: &[String]) -> Result<BTreeMap<String, String>, RegroupError> {
  if names.len() < 2 {
    return Err(RegroupError::invalid("Stack Together needs at least two branches", Vec::new()));
  }

  let mut seen = BTreeSet::new();
  for name in names {
    validate_leaf_name(name, "branch name").map_err(|message| RegroupError::invalid(message, Vec::new()))?;
    if !seen.insert(name.as_str()) {
      return Err(RegroupError::invalid(format!("Branch {name:?} was selected more than once"), Vec::new()));
    }
  }

  let mut oldest_positions = HashMap::new();
  for (position, commit) in snapshot.commits.iter().enumerate() {
    if let Some(Some(branch)) = snapshot.groups.get(&commit.id) {
      oldest_positions.entry(branch.as_str()).or_insert(position);
    }
  }
  let mut ordered = Vec::with_capacity(names.len());
  for name in names {
    let Some(position) = oldest_positions.get(name.as_str()) else {
      return Err(RegroupError::invalid(
        format!("No branch named {name:?} among the commits ahead of the baseline"),
        Vec::new(),
      ));
    };
    ordered.push((name.as_str(), *position));
  }
  ordered.sort_by_key(|(_, position)| *position);

  let forest = &snapshot.forest;
  let mut set = BTreeMap::new();
  for pair in ordered.windows(2) {
    let (parent, child) = (pair[0].0, pair[1].0);
    let already_ancestor = forest.chain(child).into_iter().skip(1).any(|ancestor| ancestor == parent);
    if !already_ancestor {
      set.insert(child.to_string(), parent.to_string());
    }
  }
  if set.is_empty() {
    let names = ordered.iter().map(|(name, _)| *name).collect::<Vec<_>>().join(", ");
    return Err(RegroupError::invalid(format!("{names} are stacked together already"), Vec::new()));
  }

  let mut parents: BTreeMap<String, String> = forest
    .nodes
    .iter()
    .filter_map(|(name, node)| node.declared_parent.as_ref().map(|parent| (name.clone(), parent.clone())))
    .collect();
  parents.extend(set.iter().map(|(child, parent)| (child.clone(), parent.clone())));
  for child in set.keys() {
    let mut ancestors = BTreeSet::new();
    let mut current = child.as_str();
    while let Some(parent) = parents.get(current) {
      if !ancestors.insert(current) || ancestors.contains(parent.as_str()) {
        return Err(RegroupError::invalid(
          format!("Stacking the selected branches would create a cycle involving {child}"),
          Vec::new(),
        ));
      }
      current = parent;
    }
  }

  Ok(set)
}

/// `change` that also sets the stack parents `set` (child -> parent) and removes the lines of `unstacked`: a commit that
/// `change` does not assign and whose prefix declares another parent for such a child (its own branch, or a deeper
/// path such as `(a/login/oauth)`) loses the levels above the child, and those levels become stack parents, so that
/// dropping them unstacks no other branch; so do the levels above the leaf of a commit that `change` gives the bare
/// leaf of its path
fn with_stack_parents(snapshot: &Snapshot, mut change: Change, set: BTreeMap<String, String>, unstacked: BTreeSet<String>) -> Result<Change, RegroupError> {
  if set.is_empty() && unstacked.is_empty() {
    return Ok(change);
  }
  for (child, parent) in &set {
    if child == parent {
      return Err(RegroupError::invalid(format!("{child} can't be its own parent"), Vec::new()));
    }
    if unstacked.contains(child) {
      return Err(RegroupError::invalid(format!("{child} is both stacked and unstacked"), Vec::new()));
    }
  }
  let before = &snapshot.grouping.stack_parents;
  let mut entries = before.entries.clone();
  let paths: Vec<(&Commit, Vec<String>)> = snapshot
    .commits
    .iter()
    .filter_map(|commit| {
      let path = stack_path(parse_subject(&commit.subject).prefix?).ok()?;
      (path.len() > 1).then_some((commit, path))
    })
    .collect();
  for name in &unstacked {
    validate_leaf_name(name, "branch name").map_err(|message| RegroupError::invalid(message, Vec::new()))?;
    let declared = paths.iter().any(|(_, path)| path[1..].contains(name));
    let line = entries.remove(name).is_some() || before.problems.iter().any(|problem| problem.key.as_ref() == Some(name));
    if !declared && !line {
      return Err(RegroupError::invalid(format!("{name} is not stacked"), Vec::new()));
    }
  }
  for (child, parent) in &set {
    entries.insert(child.clone(), parent.clone());
  }
  let assigned: HashMap<&str, Option<&str>> = change.assignment.iter().map(|(id, target)| (id.as_str(), target.as_deref())).collect();
  // a branch whose commits the change gives the bare leaf loses its parent level on purpose
  let bare: HashSet<&str> = assigned.values().flatten().copied().filter(|target| !target.contains('/')).collect();
  let keep_levels_above = |path: &[String], level: usize, entries: &mut BTreeMap<String, String>| {
    for pair in path[..level].windows(2) {
      let (parent, child) = (&pair[0], &pair[1]);
      if !set.contains_key(child) && !unstacked.contains(child) && !bare.contains(child.as_str()) {
        entries.entry(child.clone()).or_insert_with(|| parent.clone());
      }
    }
  };
  let mut cut = Assignment::new();
  for (commit, path) in paths {
    if let Some(target) = assigned.get(commit.id.as_str()) {
      // a commit the change gives the bare leaf of its path loses the levels above the leaf: they stay stack parents
      if *target == path.last().map(String::as_str) {
        keep_levels_above(&path, path.len() - 1, &mut entries);
      }
      continue;
    }
    // the deepest level whose parent the change changes: cutting there drops every level above it
    let Some(level) = (1..path.len())
      .rev()
      .find(|&level| unstacked.contains(&path[level]) || set.get(&path[level]).is_some_and(|parent| *parent != path[level - 1]))
    else {
      continue;
    };
    keep_levels_above(&path, level, &mut entries);
    cut.push((commit.id.clone(), Some(path[level..].join("/"))));
  }
  change.assignment.extend(cut);
  change.stack_children = set.into_keys().chain(unstacked).collect();
  change.stack_parents = Some(entries);
  Ok(change)
}

/// Move back what a regroup wrote, as its `UndoToken` names it, in one ref transaction with compare-and-swap: the
/// checked out branch from the new to the previous head, and the issue groups, the stack parents and the parked branches
/// from the new to the previous commit (or away, when there was none). Message-only rewrites keep HEAD's tree, so the
/// index and the working tree stay valid. The checks (`prepare_undo`) come before the repository lock; under it only
/// the witness of the refs they read and the transaction, the checks once more when a ref moved meanwhile
#[instrument(skip(git_executor))]
pub fn undo_regroup_core(git_executor: &GitCommandExecutor, repository_path: &str, token: &UndoToken, lock_wait: LockWait) -> Result<(), RegroupError> {
  // the guards and the lock take the directories read here
  let git_executor = &with_dirs_of(git_executor, repository_path)?;
  let prepare = || prepare_undo(git_executor, repository_path, token);
  let (prepared, lock) = lock_prepared((lock_wait, None), git_executor, repository_path, prepare()?, prepare)?;
  match prepared.write(git_executor, repository_path, token) {
    // an undo of the stores alone has the compare-and-swap of the stores it read as its witness: a store that moved
    // after the checks (a sync dropped the lines of integrated branches) is checked once more, under the lock now
    Err(RegroupError::GroupsMoved(_) | RegroupError::StacksMoved(_) | RegroupError::ParkedMoved(_) | RegroupError::NeedsMoved(_)) if lock.is_some() && token.head.is_none() => {
      prepare()?.write(git_executor, repository_path, token)?;
    }
    written => written?,
  }
  info!(
    head = token.head.is_some(),
    issue_groups = token.issue_groups.is_some(),
    stack_parents = token.stack_parents.is_some(),
    parked = token.parked.is_some(),
    needs = token.needs.is_some(),
    "Undid a regroup"
  );
  Ok(())
}

/// The undo of a regroup, checked before the repository lock: the moves of the stores, the commits written over the
/// drops of a sync, and the checked move of the branch back
struct PreparedUndo {
  also: RefTransaction,
  /// The commits written over the drops of a sync (on temporary refs)
  over_drops: Vec<WrittenStore>,
  restore: Option<CheckedRestore>,
  /// `(store ref, the commit it moves from)` of each store it moves
  stores_from: Vec<(&'static str, String)>,
  stacks_from: Option<String>,
  parked_from: Option<String>,
  needs_from: Option<String>,
}

impl Prepared for PreparedUndo {
  /// HEAD and the stores it moves back, when it moves HEAD's branch; an undo of the stores alone reads none, the
  /// compare-and-swap of its transaction is its witness (`undo_regroup_core`)
  fn witness(&self) -> Witness {
    let Some(restore) = &self.restore else {
      return Witness::default();
    };
    Witness {
      head: Some((restore.head().to_string(), restore.branch().to_string())),
      refs: self.stores_from.iter().map(|(store_ref, from)| ((*store_ref).to_string(), Some(from.clone()))).collect(),
      elsewhere: Vec::new(),
    }
  }

  fn discard(&self, git_executor: &GitCommandExecutor, repository_path: &str) {
    for written in &self.over_drops {
      written.discard(git_executor, repository_path);
    }
  }
}

impl PreparedUndo {
  /// Move the branch back and the stores, each with compare-and-swap, in one transaction; a failure discards what the
  /// checks wrote and is explained by the ref that moved
  fn write(&self, git_executor: &GitCommandExecutor, repository_path: &str, token: &UndoToken) -> Result<(), RegroupError> {
    let undone = match &self.restore {
      None => self.also.commit(git_executor, repository_path, "undo").map_err(RegroupError::Other),
      Some(restore) => restore.apply(git_executor, repository_path, "undo", &self.also).map_err(|e| RegroupError::Other(e.into())),
    };
    undone.map_err(|error| {
      self.discard(git_executor, repository_path);
      let expected = Expected {
        head: token.head.as_ref().map(|(_, new)| new.as_str()),
        branch: None,
        issue_groups: token.issue_groups.as_ref().map(|(_, new)| Some(new.as_str())),
        stack_parents: self.stacks_from.as_deref().map(Some),
        parked: self.parked_from.as_deref().map(Some),
        needs: self.needs_from.as_deref().map(Some),
      };
      moved_or(git_executor, repository_path, &expected, error)
    })
  }
}

/// The checks of the undo of `token`, nothing moved: each store at the commit the regroup wrote (or only drops of a sync
/// on it, which the undo writes over), HEAD at the new head with the same tree as the previous one
fn prepare_undo(git_executor: &GitCommandExecutor, repository_path: &str, token: &UndoToken) -> Result<PreparedUndo, RegroupError> {
  let mut prepared = PreparedUndo {
    also: RefTransaction::new(),
    over_drops: Vec::new(),
    restore: None,
    stores_from: Vec::new(),
    stacks_from: None,
    parked_from: None,
    needs_from: None,
  };
  let checked = check_undo(git_executor, repository_path, token, &mut prepared);
  if checked.is_err() {
    prepared.discard(git_executor, repository_path);
  }
  checked.map(|()| prepared)
}

/// `prepare_undo` into `prepared`, which keeps what it wrote when it fails
fn check_undo(git_executor: &GitCommandExecutor, repository_path: &str, token: &UndoToken, prepared: &mut PreparedUndo) -> Result<(), RegroupError> {
  if let Some(pair) = &token.issue_groups {
    undo_store_write(git_executor, repository_path, &ISSUE_GROUPS, pair, &mut prepared.also)?;
    prepared.stores_from.push((ISSUE_GROUPS_REF, pair.1.clone()));
  }
  if let Some(pair) = &token.stack_parents {
    let from = undo_dropped_store_write(
      git_executor,
      repository_path,
      (&STACK_PARENTS, STACK_PARENTS_DROP_MESSAGE),
      pair,
      &mut prepared.also,
      &mut prepared.over_drops,
    )?;
    prepared.stores_from.push((STACK_PARENTS_REF, from.clone()));
    prepared.stacks_from = Some(from);
  }
  if let Some(pair) = &token.parked {
    let from = undo_dropped_store_write(
      git_executor,
      repository_path,
      (&PARKED, PARKED_DROP_MESSAGE),
      pair,
      &mut prepared.also,
      &mut prepared.over_drops,
    )?;
    prepared.stores_from.push((PARKED_REF, from.clone()));
    prepared.parked_from = Some(from);
  }
  if let Some(pair) = &token.needs {
    let from = undo_dropped_store_write(
      git_executor,
      repository_path,
      (&NEEDS, NEEDS_DROP_MESSAGE),
      pair,
      &mut prepared.also,
      &mut prepared.over_drops,
    )?;
    prepared.stores_from.push((NEEDS_REF, from.clone()));
    prepared.needs_from = Some(from);
  }
  if let Some((previous_head, new_head)) = &token.head {
    let restore = check_restore(git_executor, repository_path, new_head, previous_head).map_err(|error| RegroupError::from(anyhow::Error::from(error)))?;
    prepared.restore = Some(restore);
  }
  Ok(())
}

/// `undo_store_write` of a store that a sync drops lines of (`drop_store_lines`): when only such drops followed the
/// write, the undo is a new commit on top of them (`undo_over_drops`), written now and moved in `also`. The commit the
/// transaction moves the store from
fn undo_dropped_store_write(
  git_executor: &GitCommandExecutor,
  repository_path: &str,
  (store, drop_message): (&LineStore, &str),
  pair: &(Option<String>, String),
  also: &mut RefTransaction,
  over_drops: &mut Vec<WrittenStore>,
) -> Result<String, RegroupError> {
  match undo_store_write(git_executor, repository_path, store, pair, also) {
    Ok(()) => Ok(pair.1.clone()),
    // a sync dropped the lines of integrated branches since: undo the write on top of those drops
    Err(
      RegroupError::StacksMoved(StoreMoved { actual: Some(actual), .. })
      | RegroupError::ParkedMoved(StoreMoved { actual: Some(actual), .. })
      | RegroupError::NeedsMoved(StoreMoved { actual: Some(actual), .. }),
    ) if let Some(content) = undo_over_drops(git_executor, repository_path, store, drop_message, (pair.0.as_deref(), &pair.1), &actual)? => {
      let update = store.update(Some(&actual), &content);
      let written = write_store_commits(git_executor, repository_path, std::slice::from_ref(&update.commit), None, None)?;
      update.add_to(also, &written.ids[0]);
      written.delete_temp_refs(also);
      over_drops.push(written);
      Ok(actual)
    }
    Err(error) => Err(error),
  }
}

/// Check that the ref of `store` is at the new commit of `(previous, new)`, a write on the previous one, and add its move
/// back to `also`; a ref that is elsewhere is `GroupsMoved`, `StacksMoved`, `ParkedMoved` or `NeedsMoved`
fn undo_store_write(
  git_executor: &GitCommandExecutor,
  repository_path: &str,
  store: &LineStore,
  (previous, new): &(Option<String>, String),
  also: &mut RefTransaction,
) -> Result<(), RegroupError> {
  let store_ref = store.store_ref;
  // every write puts the new map commit on the previous one, so the parent proves that the token names a map write
  let actual = read_store_head(git_executor, repository_path, store_ref)?;
  match &actual {
    Some((commit, _)) if commit != new => {}
    Some((_, parents)) if parents.first() == previous.as_ref() && parents.len() <= 1 => {}
    Some(_) => {
      return Err(RegroupError::invalid(
        format!("{new} is not a write of the {} on {}", store.name, previous.as_deref().unwrap_or("nothing")),
        Vec::new(),
      ));
    }
    None => {}
  }
  if actual.as_ref().map(|(commit, _)| commit) != Some(new) {
    return Err(RegroupError::store_moved(store.moved(Some(new.clone()), actual.map(|(commit, _)| commit))));
  }
  match previous {
    Some(previous) => also.update(store_ref, previous, Some(new)),
    None => also.delete(store_ref, Some(new)),
  };
  Ok(())
}

/// Read the snapshot, turn it into a change, validate the result and write it: the reworded commits, the issue groups
/// and the stack parents in one ref transaction with compare-and-swap on HEAD and on each store
pub(crate) fn regroup_with(
  git_executor: &GitCommandExecutor,
  repository_path: &str,
  options: &RegroupOptions,
  assign: impl FnMut(&Snapshot) -> Result<Change, RegroupError>,
) -> Result<RegroupOutcome, RegroupError> {
  regroup_accepted(git_executor, repository_path, options, assign, |_| Ok(()))
}

/// `regroup_with`, with `accept` to refuse the validated result before anything is written. The snapshot, the change
/// and the new objects come before the repository lock (`prepare_regroup`); under it only the witness of the snapshot's
/// refs and the transaction (`lock_prepared`), and a regroup computed once more when a ref moved meanwhile
fn regroup_accepted(
  git_executor: &GitCommandExecutor,
  repository_path: &str,
  options: &RegroupOptions,
  mut assign: impl FnMut(&Snapshot) -> Result<Change, RegroupError>,
  mut accept: impl FnMut(&RegroupOutcome) -> Result<(), RegroupError>,
) -> Result<RegroupOutcome, RegroupError> {
  // the guards and the lock take the directories read here
  let git_executor = &with_dirs_of(git_executor, repository_path)?;
  let signing = if options.dry_run {
    Signing::Off
  } else {
    commit_signing(git_executor, repository_path)?
  };
  let mut prepare = || prepare_regroup(git_executor, repository_path, options, &mut assign, &mut accept, signing);
  let prepared = match prepare() {
    Ok(prepared) if prepared.write.is_none() => return Ok(prepared.outcome),
    // a dry run takes no lock
    Err(error) if options.dry_run => return Err(error),
    prepared => prepared,
  };
  let (prepared, _lock) = options.rewrite_options().lock_prepared(git_executor, repository_path, prepared, prepare)?;
  prepared.write(git_executor, repository_path)
}

/// A regroup computed on the snapshot it read, before the repository lock: its outcome, the refs it read, and the new
/// commits of the branch and of the stores on temporary refs
struct PreparedRegroup {
  outcome: RegroupOutcome,
  head: String,
  branch: String,
  /// The commit of the issue groups, the stack parents, the parked branches and the declared needs the snapshot read,
  /// in this order
  store_commits: [Option<String>; 4],
  /// `(store ref, its commit before)` of each store the regroup writes, in the order of the new store commits
  moved_stores: Vec<(&'static str, Option<String>)>,
  /// What it wrote; `None` when nothing changes (a dry run writes nothing either)
  write: Option<RegroupWrite>,
}

/// The new objects of a regroup, on temporary refs
enum RegroupWrite {
  /// The reworded commits of the branch, with the commits of the stores
  Reword(PreparedReword),
  /// Only the commits of the stores, computed for this HEAD
  Stores(WrittenCommits),
}

impl RegroupWrite {
  fn store_commits(&self) -> &[String] {
    match self {
      Self::Reword(prepared) => prepared.store_commits(),
      Self::Stores(written) => &written.store_commits,
    }
  }
}

impl Prepared for PreparedRegroup {
  fn witness(&self) -> Witness {
    let [issue_groups, stack_parents, parked, needs] = self.store_commits.clone();
    Witness {
      head: Some((self.head.clone(), self.branch.clone())),
      refs: vec![
        (ISSUE_GROUPS_REF.to_string(), issue_groups),
        (STACK_PARENTS_REF.to_string(), stack_parents),
        (PARKED_REF.to_string(), parked),
        (NEEDS_REF.to_string(), needs),
      ],
      elsewhere: Vec::new(),
    }
  }

  fn discard(&self, git_executor: &GitCommandExecutor, repository_path: &str) {
    match &self.write {
      Some(RegroupWrite::Reword(prepared)) => prepared.discard(git_executor, repository_path),
      Some(RegroupWrite::Stores(written)) => written.discard(git_executor, repository_path),
      None => {}
    }
  }
}

/// The snapshot, the change `assign` makes of it, validated and accepted, and the new commits written on temporary refs
/// (none for a dry run): everything a regroup reads and computes, on the HEAD and the store commits read once
fn prepare_regroup(
  git_executor: &GitCommandExecutor,
  repository_path: &str,
  options: &RegroupOptions,
  assign: &mut impl FnMut(&Snapshot) -> Result<Change, RegroupError>,
  accept: &mut impl FnMut(&RegroupOutcome) -> Result<(), RegroupError>,
  signing: Signing,
) -> Result<PreparedRegroup, RegroupError> {
  let snapshot = Snapshot::read_for(git_executor, repository_path, options.lease_home.as_deref())?;
  let appended = match ensure_expected_head(options.expect_head.as_deref(), &snapshot.head, || snapshot.branch.clone()) {
    Ok(()) => Vec::new(),
    Err(moved) => {
      // a peer's commits on top of the expected HEAD change no commit the plan was made for
      let position = match match_commit_id(&moved.expected, snapshot.commits.iter().map(|commit| commit.id.as_str())) {
        IdMatch::One(id) if options.allow_append => snapshot.commits.iter().position(|commit| commit.id == id),
        _ => None,
      };
      let Some(position) = position else {
        return Err(RegroupError::HeadMoved(moved));
      };
      snapshot.commits[position + 1..].iter().map(|commit| commit.id.clone()).collect()
    }
  };

  let change = assign(&snapshot)?;
  let mut outcome = apply_in_memory(&snapshot, change)?;
  outcome.appended = appended;
  accept(&outcome)?;
  let grouping = &snapshot.grouping;
  let mut prepared = PreparedRegroup {
    outcome,
    head: snapshot.head.clone(),
    branch: snapshot.branch.clone(),
    store_commits: [
      grouping.issue_groups.commit.clone(),
      grouping.stack_parents.commit.clone(),
      grouping.parked.commit.clone(),
      grouping.needs.commit.clone(),
    ],
    moved_stores: Vec::new(),
    write: None,
  };
  let outcome = &prepared.outcome;
  if options.dry_run || (outcome.changed_count() == 0 && outcome.issue_groups.is_none() && outcome.stack_parents.is_none() && outcome.parked.is_none() && outcome.needs.is_none()) {
    return Ok(prepared);
  }

  let content_of = |change: &Option<MapChange>| change.as_ref().map(|change| format_store_lines(&change.entries, &change.kept_lines));
  let changed = [
    (&ISSUE_GROUPS, &grouping.issue_groups.commit, content_of(&outcome.issue_groups)),
    (&STACK_PARENTS, &grouping.stack_parents.commit, content_of(&outcome.stack_parents)),
    (&PARKED, &grouping.parked.commit, content_of(&outcome.parked)),
    (&NEEDS, &grouping.needs.commit, content_of(&outcome.needs)),
  ];
  let stores: Vec<StoreCommit<'_>> = changed
    .iter()
    .filter_map(|(store, previous, content)| Some(store.update(previous.as_deref(), content.as_deref()?).commit))
    .collect();
  let moved_stores = changed
    .iter()
    .filter(|(_, _, content)| content.is_some())
    .map(|(store, previous, _)| (store.store_ref, (*previous).clone()))
    .collect();
  let reworded = if outcome.changed_count() > 0 {
    let commits: HashMap<String, Commit> = snapshot.commits.iter().map(|commit| (commit.id.clone(), commit.clone())).collect();
    let rewrites = outcome
      .commits
      .iter()
      .filter(|commit| commit.changed)
      .map(|commit| (commit.id.as_str(), commit.message.as_str()));
    let detached = snapshot.branch == DETACHED;
    prepare_reword_at(
      git_executor,
      repository_path,
      (&snapshot.baseline, detached),
      &commits,
      rewrites,
      &snapshot.head,
      &stores,
      signing,
    )?
  } else {
    None
  };
  let write = match reworded {
    Some(prepared) => Some(RegroupWrite::Reword(prepared)),
    // only the stores change: they were computed for this HEAD
    None if !stores.is_empty() => Some(RegroupWrite::Stores(write_commits_with_notes(
      git_executor,
      repository_path,
      &[],
      None,
      &stores,
      None,
      Signing::Off,
    )?)),
    None => None,
  };
  prepared.moved_stores = moved_stores;
  prepared.write = write;
  Ok(prepared)
}

impl PreparedRegroup {
  /// Move HEAD's branch (or verify it, when only the stores change) and the stores in one transaction with
  /// compare-and-swap on each, under the repository lock: the outcome with the new ids
  fn write(mut self, git_executor: &GitCommandExecutor, repository_path: &str) -> Result<RegroupOutcome, RegroupError> {
    let Some(write) = self.write.take() else {
      return Ok(self.outcome);
    };
    let mut transaction = RefTransaction::new();
    for ((store_ref, previous), new_commit) in self.moved_stores.iter().zip(write.store_commits()) {
      match previous {
        Some(previous) => transaction.update(store_ref, new_commit, Some(previous)),
        None => transaction.create(store_ref, new_commit),
      };
    }
    let written = match &write {
      RegroupWrite::Reword(prepared) => prepared.apply(git_executor, repository_path, transaction),
      RegroupWrite::Stores(written) => {
        transaction.verify(&checked_out_ref(&self.branch), &self.head);
        written.delete_temp_refs(&mut transaction);
        transaction
          .commit(git_executor, repository_path, "regroup")
          .inspect_err(|_| written.discard(git_executor, repository_path))
      }
    };
    if let Err(error) = written {
      let [issue_groups, stack_parents, parked, needs] = &self.store_commits;
      let moves = |store_ref: &str| self.moved_stores.iter().any(|(moved, _)| *moved == store_ref);
      let expected = Expected {
        head: Some(&self.head),
        branch: Some(&self.branch),
        issue_groups: moves(ISSUE_GROUPS_REF).then_some(issue_groups.as_deref()),
        stack_parents: moves(STACK_PARENTS_REF).then_some(stack_parents.as_deref()),
        parked: moves(PARKED_REF).then_some(parked.as_deref()),
        needs: moves(NEEDS_REF).then_some(needs.as_deref()),
      };
      return Err(moved_or(git_executor, repository_path, &expected, error.into()));
    }
    let mut outcome = self.outcome;
    if let RegroupWrite::Reword(prepared) = &write {
      for commit in &mut outcome.commits {
        if let Some(new_id) = prepared.mapping().get(&commit.id) {
          commit.new_id.clone_from(new_id);
        }
      }
      outcome.new_head = prepared.new_head().to_string();
    } else {
      outcome.new_head.clone_from(&self.head);
    }
    // the store commits come back in the order of the stores written
    let mut store_commits = write.store_commits().iter().cloned();
    for change in [&mut outcome.issue_groups, &mut outcome.stack_parents, &mut outcome.parked, &mut outcome.needs]
      .into_iter()
      .flatten()
    {
      change.new_commit = store_commits.next();
    }
    info!(
      changed = outcome.changed_count(),
      new_head = %outcome.new_head,
      issue_groups = outcome.issue_groups.is_some(),
      stack_parents = outcome.stack_parents.is_some(),
      parked = outcome.parked.is_some(),
      needs = outcome.needs.is_some(),
      "Regrouped commits"
    );
    Ok(outcome)
  }
}

/// Where a write expected the refs it moves
#[expect(clippy::option_option, reason = "`None`: the write leaves the store; `Some(None)`: the store did not exist")]
struct Expected<'a> {
  /// HEAD
  head: Option<&'a str>,
  /// The checked out branch, for the message
  branch: Option<&'a str>,
  /// The commit of the issue groups, when the write moves them; `Some(None)` when they did not exist
  issue_groups: Option<Option<&'a str>>,
  /// The commit of the stack parents, when the write moves them; `Some(None)` when they did not exist
  stack_parents: Option<Option<&'a str>>,
  /// The commit of the parked branches, when the write moves them; `Some(None)` when they did not exist
  parked: Option<Option<&'a str>>,
  /// The commit of the declared needs, when the write moves them; `Some(None)` when they did not exist
  needs: Option<Option<&'a str>>,
}

/// A failed write as the ref that moved explains it: HEAD (`HeadMoved`), the issue groups (`GroupsMoved`), the stack
/// parents (`StacksMoved`), the parked branches (`ParkedMoved`), the declared needs (`NeedsMoved`), else `error`
fn moved_or(git_executor: &GitCommandExecutor, repository_path: &str, expected: &Expected<'_>, error: RegroupError) -> RegroupError {
  if let Some(expected_head) = expected.head
    && let Ok(Some((head, _))) = read_head(git_executor, repository_path)
    && head != expected_head
  {
    return RegroupError::HeadMoved(HeadMoved {
      branch: expected
        .branch
        .map_or_else(|| checked_out_branch(git_executor, repository_path).unwrap_or_else(|_| "HEAD".to_string()), str::to_string),
      expected: expected_head.to_string(),
      actual: head,
    });
  }
  let moved = |store: &LineStore, expected: Option<Option<&str>>| -> Option<StoreMoved> {
    let expected = expected?;
    let actual = read_store_head(git_executor, repository_path, store.store_ref).ok()?.map(|(commit, _)| commit);
    (actual.as_deref() != expected).then(|| store.moved(expected.map(str::to_string), actual))
  };
  match moved(&ISSUE_GROUPS, expected.issue_groups)
    .or_else(|| moved(&STACK_PARENTS, expected.stack_parents))
    .or_else(|| moved(&PARKED, expected.parked))
    .or_else(|| moved(&NEEDS, expected.needs))
  {
    Some(moved) => RegroupError::store_moved(moved),
    None => error,
  }
}

/// `plan` applied to the snapshot in memory and validated, as a dry run of `regroup_commits_core` does
pub fn plan_in_memory(snapshot: &Snapshot, plan: &RegroupPlan) -> Result<RegroupOutcome, RegroupError> {
  apply_in_memory(snapshot, resolve_plan(snapshot, plan)?)
}

/// Resolve the ids of a plan against the snapshot (full or abbreviated, each at most once) and apply its issue groups
fn resolve_plan(snapshot: &Snapshot, plan: &RegroupPlan) -> Result<Change, RegroupError> {
  for path in plan.branches.keys() {
    validate_path(path)?;
  }
  let PlannedGroups {
    entries: issue_groups,
    grouped_keys,
    ungrouped_keys,
  } = plan_issue_groups(&snapshot.grouping.issue_groups, plan)?;
  // the levels of a path are stack parents and a commit that needs a prefix gets the leaf
  let mut stack_lines: BTreeMap<String, String> = BTreeMap::new();
  for path in plan.branches.keys() {
    let levels = stack_path(path).map_err(|e| RegroupError::invalid(e.to_string(), Vec::new()))?;
    for pair in levels.windows(2) {
      let (parent, child) = (&pair[0], &pair[1]);
      if let Some(other) = stack_lines.insert(child.clone(), parent.clone()).filter(|other| other != parent) {
        return Err(RegroupError::invalid(
          format!("The paths of the plan give {child} two parents: {other}, {parent}"),
          Vec::new(),
        ));
      }
    }
  }

  let mut unknown = Vec::new();
  let mut ambiguous = Vec::new();
  let mut resolve = |id: &str| -> Option<String> {
    match match_commit_id(id, snapshot.commits.iter().map(|commit| commit.id.as_str())) {
      IdMatch::One(full) => Some(full.to_string()),
      IdMatch::None => {
        unknown.push(id.to_string());
        None
      }
      IdMatch::Ambiguous => {
        ambiguous.push(id.to_string());
        None
      }
    }
  };
  let subjects: HashMap<&str, &str> = snapshot.commits.iter().map(|commit| (commit.id.as_str(), commit.subject.as_str())).collect();
  let mut assignment = Assignment::new();
  for (path, ids) in &plan.branches {
    let levels: Vec<&str> = path.split('/').collect();
    for id in ids {
      if let Some(full) = resolve(id) {
        let target = stacked_target(subjects.get(full.as_str()).copied(), &levels);
        assignment.push((full, Some(target)));
      }
    }
  }
  for id in &plan.unassign {
    if let Some(full) = resolve(id) {
      assignment.push((full, None));
    }
  }
  refuse_unresolved(ambiguous, unknown)?;

  let mut seen: HashMap<&str, &Option<String>> = HashMap::new();
  let mut in_both = Vec::new();
  let mut duplicates = Vec::new();
  for (id, target) in &assignment {
    if let Some(previous) = seen.insert(id, target) {
      if previous.is_some() == target.is_some() {
        duplicates.push(short_id(id).to_string());
      } else {
        in_both.push(short_id(id).to_string());
      }
    }
  }
  if !in_both.is_empty() {
    return Err(RegroupError::invalid(
      format!("Commits both in a branch and in `unassign`: {}", in_both.join(", ")),
      in_both,
    ));
  }
  if !duplicates.is_empty() {
    return Err(RegroupError::invalid(format!("Commits listed more than once: {}", duplicates.join(", ")), duplicates));
  }
  let change = Change {
    assignment,
    issue_groups,
    grouped_keys,
    ungrouped_keys,
    ..Change::default()
  };
  with_stack_parents(snapshot, change, stack_lines, plan.unstack.iter().cloned().collect())
}

/// The ids of a request that name several commits (`invalid_plan`) or none ahead of the baseline
/// (`not_ahead_of_baseline`), in this order
pub(crate) fn refuse_unresolved(ambiguous: Vec<String>, unknown: Vec<String>) -> Result<(), RegroupError> {
  if !ambiguous.is_empty() {
    return Err(RegroupError::invalid(format!("Ambiguous commit ids: {}", ambiguous.join(", ")), ambiguous));
  }
  if !unknown.is_empty() {
    return Err(RegroupError::NotAheadOfBaseline { commits: unknown });
  }
  Ok(())
}

/// The prefix of a commit (with `subject`) that a plan puts at the stack path `levels`: the bare leaf, as the path
/// stacks the leaf in the stack parents, unless the prefix of the commit is that path already
fn stacked_target(subject: Option<&str>, levels: &[&str]) -> String {
  let leaf = levels.last().copied().unwrap_or_default();
  let current = subject.and_then(|subject| parse_subject(subject).prefix.and_then(|prefix| stack_path(prefix).ok()));
  match current {
    Some(current) if levels.len() > 1 && current.iter().map(String::as_str).eq(levels.iter().copied()) => levels.join("/"),
    _ => leaf.to_string(),
  }
}

/// The issue groups a plan asks for
#[derive(Default)]
struct PlannedGroups {
  /// The entries afterwards; `None` for a plan without `issue_groups` and `ungroup_issues`
  entries: Option<IssueGroupEntries>,
  grouped_keys: BTreeSet<String>,
  ungrouped_keys: BTreeSet<String>,
}

/// The issue groups after the `issue_groups` and `ungroup_issues` of a plan, and the keys it groups and ungroups. A key
/// may be in one group of a plan only, and not in `ungroup_issues` too; a key to ungroup must be in an issue group, or
/// in a line of the store that is not used
fn plan_issue_groups(before: &StoreLines, plan: &RegroupPlan) -> Result<PlannedGroups, RegroupError> {
  if plan.issue_groups.is_empty() && plan.ungroup_issues.is_empty() {
    return Ok(PlannedGroups::default());
  }
  let invalid = |message: String| RegroupError::invalid(message, Vec::new());
  let mut named: BTreeMap<&str, &str> = BTreeMap::new();
  let mut twice: BTreeSet<&str> = BTreeSet::new();
  for (name, keys) in &plan.issue_groups {
    validate_issue_group_name(name).map_err(invalid)?;
    for key in keys {
      validate_issue_key(key).map_err(invalid)?;
      if named.insert(key, name).is_some_and(|other| other != name) {
        twice.insert(key);
      }
    }
  }
  if !twice.is_empty() {
    return Err(invalid(format!("Issue keys in two issue groups of the plan: {}", join(&twice))));
  }
  let mut entries = before.entries.clone();
  let (mut both, mut not_grouped) = (BTreeSet::new(), BTreeSet::new());
  for key in &plan.ungroup_issues {
    validate_issue_key(key).map_err(invalid)?;
    if named.contains_key(key.as_str()) {
      both.insert(key.as_str());
    } else if entries.remove(key).is_none() && !before.problems.iter().any(|problem| problem.key.as_ref() == Some(key)) {
      not_grouped.insert(key.as_str());
    }
  }
  if !both.is_empty() {
    return Err(invalid(format!("Issue keys both in an issue group and in `ungroup_issues`: {}", join(&both))));
  }
  if !not_grouped.is_empty() {
    return Err(invalid(format!("Issue keys in no issue group: {}", join(&not_grouped))));
  }
  for (key, name) in &named {
    entries.insert((*key).to_string(), (*name).to_string());
  }
  Ok(PlannedGroups {
    entries: Some(entries),
    grouped_keys: named.into_keys().map(str::to_string).collect(),
    ungrouped_keys: plan.ungroup_issues.iter().cloned().collect(),
  })
}

fn join(keys: &BTreeSet<&str>) -> String {
  keys.iter().copied().collect::<Vec<_>>().join(", ")
}

/// A branch path a plan may name: Git-safe, levels without empty ones
fn validate_path(path: &str) -> Result<(), RegroupError> {
  validate_branch_name(path).map_err(|e| RegroupError::invalid(format!("{e:#}"), Vec::new()))?;
  let levels = stack_path(path).map_err(|e| RegroupError::invalid(e.to_string(), Vec::new()))?;
  if levels.join("/") != path {
    return Err(RegroupError::invalid(format!("{path:?} is not a valid stack path"), Vec::new()));
  }
  Ok(())
}

/// The messages and groups after the change, with the fixups moved along with their targets, validated
fn apply_in_memory(snapshot: &Snapshot, change: Change) -> Result<RegroupOutcome, RegroupError> {
  let Change {
    assignment,
    messages,
    issue_groups,
    grouped_keys,
    ungrouped_keys,
    stack_parents,
    stack_children,
    parked,
    parked_branches,
    needs,
    needs_branches,
  } = change;
  let mut targets: HashMap<String, Option<String>> = assignment.into_iter().collect();
  let before = &snapshot.grouping;
  let mut after = GroupingInputs {
    issue_groups: StoreLines {
      commit: before.issue_groups.commit.clone(),
      entries: issue_groups.clone().unwrap_or_else(|| before.issue_groups.entries.clone()),
      problems: Vec::new(),
    },
    stack_parents: StoreLines {
      commit: before.stack_parents.commit.clone(),
      entries: stack_parents.clone().unwrap_or_else(|| before.stack_parents.entries.clone()),
      problems: Vec::new(),
    },
    parked: StoreLines {
      commit: before.parked.commit.clone(),
      entries: parked.clone().unwrap_or_else(|| before.parked.entries.clone()),
      problems: Vec::new(),
    },
    needs: StoreLines {
      commit: before.needs.commit.clone(),
      entries: needs.clone().unwrap_or_else(|| before.needs.entries.clone()),
      problems: Vec::new(),
    },
  };

  // a fixup goes where its target goes, or it would no longer fold into it
  let autosquash = plan_autosquash(snapshot.head.clone(), &snapshot.commits, before);
  for group in &autosquash.groups {
    if let Some(target) = targets.get(&group.target).cloned() {
      for fixup in &group.folded {
        targets.entry(fixup.commit_id.clone()).or_insert_with(|| target.clone());
      }
    }
  }

  let regrouped: Vec<Commit> = snapshot
    .commits
    .iter()
    .map(|commit| {
      // a new message that cleans up to the old one changes nothing
      let reworded = messages
        .get(&commit.id)
        .map(|message| normalize_message(message))
        .filter(|message| *message != normalize_message(&commit.message));
      let commit = reworded.map_or_else(|| commit.clone(), |message| with_message(commit, message));
      match targets.get(&commit.id) {
        // the commit is in that branch already without a prefix, by its issue group or its issue key: a prefix would
        // only repeat it
        Some(Some(path)) if is_grouped_without_prefix(&commit.subject, path, &after.issue_groups.entries) => commit,
        Some(target) => {
          let message = with_branch_prefix(&commit.message, target.as_deref());
          with_message(&commit, message)
        }
        None => commit,
      }
    })
    .collect();
  let Grouped {
    groups,
    forest,
    idle_issue_groups,
  } = group_commits(&regrouped, &after);

  // the plan may not separate a fixup from its target; separations it didn't touch are left alone
  let moved = |id: &str| targets.contains_key(id) || groups.get(id) != snapshot.groups.get(id);
  let separated: Vec<String> = autosquash
    .groups
    .iter()
    .filter(|group| moved(&group.target) || group.folded.iter().any(|fixup| moved(&fixup.commit_id)))
    .flat_map(|group| {
      let groups = &groups;
      let target_group = groups.get(&group.target);
      group.folded.iter().filter(move |fixup| groups.get(&fixup.commit_id) != target_group)
    })
    .map(|fixup| short_id(&fixup.commit_id).to_string())
    .collect();
  if !separated.is_empty() {
    // the issue groups move a commit by its key, and a fixup by hash has none
    let hint = if issue_groups.is_some() {
      " (a fixup without the issue key of its target, as `fixup! <id>`, can't follow it into an issue group: give both a prefix)"
    } else {
      ""
    };
    return Err(RegroupError::invalid(
      format!("Fixups must stay in the branch of their target{hint}: {}", separated.join(", ")),
      separated,
    ));
  }
  check_fixup_targets(snapshot, &regrouped, &autosquash, &after)?;

  let issue_groups_change = if issue_groups.is_none() {
    None
  } else {
    let grouping_nothing: Vec<&str> = idle_issue_groups.iter().map(String::as_str).filter(|key| grouped_keys.contains(*key)).collect();
    if !grouping_nothing.is_empty() {
      return Err(RegroupError::invalid(
        format!("No commit without a prefix carries {}: the issue group would group nothing", grouping_nothing.join(", ")),
        Vec::new(),
      ));
    }
    let (change, kept) = map_change(
      before.issue_groups.commit.as_ref(),
      &before.issue_groups.entries,
      &before.issue_groups.problems,
      &after.issue_groups.entries,
      &ungrouped_keys,
    );
    after.issue_groups.problems = kept;
    change
  };
  if issue_groups_change.is_none() {
    after.issue_groups = before.issue_groups.clone();
  }
  let stack_parents_change = if stack_parents.is_none() {
    None
  } else {
    let (change, kept) = map_change(
      before.stack_parents.commit.as_ref(),
      &before.stack_parents.entries,
      &before.stack_parents.problems,
      &after.stack_parents.entries,
      &stack_children,
    );
    after.stack_parents.problems = kept;
    change
  };
  if stack_parents_change.is_none() {
    after.stack_parents = before.stack_parents.clone();
  }
  let parked_change = if parked.is_none() {
    None
  } else {
    let (change, kept) = map_change(
      before.parked.commit.as_ref(),
      &before.parked.entries,
      &before.parked.problems,
      &after.parked.entries,
      &parked_branches,
    );
    after.parked.problems = kept;
    change
  };
  if parked_change.is_none() {
    after.parked = before.parked.clone();
  }
  let needs_change = if needs.is_none() {
    None
  } else {
    let (change, kept) = map_change(
      before.needs.commit.as_ref(),
      &before.needs.entries,
      &before.needs.problems,
      &after.needs.entries,
      &needs_branches,
    );
    after.needs.problems = kept;
    change
  };
  if needs_change.is_none() {
    after.needs = before.needs.clone();
  }

  let forest_before = &snapshot.forest;
  let mut kept_problems = Vec::new();
  let problems_before: HashSet<(String, String)> = forest_before
    .nodes
    .iter()
    .flat_map(|(name, node)| node.problems.iter().map(|problem| (name.clone(), problem_key(problem))))
    .collect();
  let mut introduced = Vec::new();
  let mut problem_ids = Vec::new();
  for (name, node) in &forest.nodes {
    for problem in &node.problems {
      if problems_before.contains(&(name.clone(), problem_key(problem))) {
        kept_problems.push((name.clone(), problem_view(&forest, name, problem)));
      } else {
        // the plan is refused, so nothing is to fix yet: the reason, without the fixes
        introduced.push(problem_view(&forest, name, problem).reason);
        problem_ids.extend(problem_commits(problem).iter().map(|id| short_id(id).to_string()));
      }
    }
  }
  if !introduced.is_empty() {
    problem_ids.sort();
    problem_ids.dedup();
    return Err(RegroupError::invalid(format!("The plan would break the stacks: {}", introduced.join("; ")), problem_ids));
  }

  let has_commits = |forest: &StackForest, name: &str| forest.nodes.get(name).is_some_and(|node| node.has_commits);
  let orphaned_children = forest
    .nodes
    .iter()
    .filter(|(_, node)| node.has_commits)
    .filter_map(|(name, node)| node.declared_parent.as_deref().map(|parent| (name, parent)))
    .filter(|(_, parent)| has_commits(forest_before, parent) && !has_commits(&forest, parent))
    .map(|(name, _)| name.clone())
    .collect();

  let commits = snapshot
    .commits
    .iter()
    .zip(&regrouped)
    .map(|(before, after)| RegroupedCommit {
      id: before.id.clone(),
      new_id: before.id.clone(),
      previous_message: before.message.clone(),
      changed: after.message != before.message,
      message: after.message.clone(),
      group: groups.get(&before.id).cloned().flatten(),
      previous_group: snapshot.groups.get(&before.id).cloned().flatten(),
    })
    .collect();
  Ok(RegroupOutcome {
    previous_head: snapshot.head.clone(),
    new_head: snapshot.head.clone(),
    grouping: after,
    issue_groups: issue_groups_change,
    stack_parents: stack_parents_change,
    parked: parked_change,
    needs: needs_change,
    commits,
    forest,
    kept_problems,
    orphaned_children,
    appended: Vec::new(),
  })
}

/// The change of a line map from `previous_entries` to `entries`, `None` when it stays as it is, and the problem lines
/// it keeps: the unused lines stay as they are, except those of a key the change sets or `removed`
fn map_change(
  previous_commit: Option<&String>,
  previous_entries: &BTreeMap<String, String>,
  problems: &[StoreLineProblem],
  entries: &BTreeMap<String, String>,
  removed: &BTreeSet<String>,
) -> (Option<MapChange>, Vec<StoreLineProblem>) {
  let kept: Vec<StoreLineProblem> = problems
    .iter()
    .filter(|problem| problem.key.as_ref().is_none_or(|key| !entries.contains_key(key) && !removed.contains(key)))
    .cloned()
    .collect();
  let changed = entries != previous_entries || kept.as_slice() != problems;
  let change = changed.then(|| MapChange {
    previous_commit: previous_commit.cloned(),
    new_commit: None,
    previous_entries: previous_entries.clone(),
    entries: entries.clone(),
    kept_lines: kept.iter().map(|problem| problem.line.clone()).collect(),
  });
  (change, kept)
}

/// Whether a subject without a prefix is grouped into `path` already: by its issue group, or by its issue key without
/// one
fn is_grouped_without_prefix(subject: &str, path: &str, issue_groups: &BTreeMap<String, String>) -> bool {
  let parsed = parse_subject(subject);
  parsed.prefix.is_none() && find_issue_number(parsed.rest).is_some_and(|key| issue_groups.get(key).map_or(key, String::as_str) == path)
}

/// `commit` with `message`; the grouper reads the prefix from `subject`
fn with_message(commit: &Commit, message: String) -> Commit {
  let mut changed = commit.clone();
  changed.subject = message.lines().next().unwrap_or_default().to_string();
  changed.stripped_subject.clone_from(&changed.subject);
  changed.has_body = sync_utils::commit_body::has_body(&message);
  changed.message = message;
  changed
}

/// What makes two problems the same problem, whatever commits declare it
fn problem_key(problem: &StackProblem) -> String {
  match problem {
    StackProblem::ConflictingParents(parents) => {
      let mut names: Vec<&str> = parents.iter().map(|parent| parent.parent.as_str()).collect();
      names.sort_unstable();
      format!("conflicting_parents:{}", names.join(","))
    }
    StackProblem::Cycle(branches) => {
      let mut names: Vec<&str> = branches.iter().map(String::as_str).collect();
      names.sort_unstable();
      format!("cycle:{}", names.join(","))
    }
    StackProblem::SelfParent(_) => "self_parent".to_string(),
    StackProblem::LeafCollision(other) => format!("leaf_collision:{other}"),
    StackProblem::Syntax(_) => "syntax".to_string(),
  }
}

/// The commits that declare a problem
pub fn problem_commits(problem: &StackProblem) -> Vec<String> {
  match problem {
    StackProblem::ConflictingParents(parents) => parents.iter().flat_map(|parent| parent.commits.iter().cloned()).collect(),
    StackProblem::SelfParent(commits) | StackProblem::Syntax(commits) => commits.clone(),
    StackProblem::Cycle(_) | StackProblem::LeafCollision(_) => Vec::new(),
  }
}

#[cfg(all(test, unix))]
#[path = "regroup_test.rs"]
mod regroup_test;
