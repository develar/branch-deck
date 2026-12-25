//! The sync of the virtual branches (`sync_branches`): the guards, the facts and the grouping read once, one build per
//! branch in parallel beside the detection of the archived branches and the builds of the stack branches, then one
//! notes write and the stack branches' refs; the events reach the app as they happen (docs/design/git-operations.md,
//! "Virtual branch sync").

use crate::baseline::{BaselineCheck, BaselineUpstream, CheckInputs, KnownBaseline, check_known_baseline_update};
use crate::branch_processor::{BranchJob, BranchNotes, BranchSyncContext, BuildOutcome, BuiltBranch, ExistingCommits, build_branch, finish_branch};
use crate::cache_memo::ConflictMemo;
use crate::commit_changes::record_commit_changes;
use crate::commit_homes::CommitHomes;
use crate::commit_owners::CommitOwners;
use crate::companions::{CompanionNeed, read_companion_needs};
use crate::config_snapshot::ConfigSnapshot;
use crate::conflict_chain::{ChainMemo, conflict_ref, move_conflict_refs};
use crate::github_repository::GitHubRepository;
use crate::issue_navigation::load_issue_navigation_config;
use crate::landed::record_sync;
use crate::lease_state::LeaseGuard;
use crate::regenerate::{HeldTip, OriginalCommit, RegenerateFacts, chain_of, regenerate_files};
use crate::remote_status::RemoteStatusMemo;
use crate::repo_facts::{CommandFacts, RepoFacts, read_repo_facts};
use crate::stack_branch::{BuildResult, FinishedStacks, StackBranchSync, StackBuilds, StackFinish, build_planned, finish_stack_branches, plan_stack_branches};
use crate::synced_mark::mark_synced;
use anyhow::{Result, anyhow};
use branch_integration::archive::ARCHIVE_RETENTION_DAYS;
use branch_integration::common::ListedBranch;
use branch_integration::detection_notes::STACK_NOTES_REF;
use branch_integration::detector::{ArchivedBranches, archive_and_clean_up_listed, detect_archived_branches};
use branch_integration::strategy::DetectionStrategy;
use domain_types::branch_names::{BranchKind, managed_branch_kind, strip_branch_namespace, to_final_branch_name};
use domain_types::commit::Commit;
use domain_types::error::{ErrorCode, ErrorDetails, UnrelatedHistoryDetails};
use domain_types::issue_navigation::IssueNavigationConfig;
use domain_types::pull_request::MergedPullRequests;
use domain_types::rewrite::AutosquashPlan;
use domain_types::session::StoreTips;
use domain_types::stack::{BlockReason, BranchStack, StackBlock, StackBranchUpdate};
use domain_types::{BranchError, BranchOrigin, BranchSyncStatus, GroupedBranchInfo, ProgressReporter, SyncEvent, UnappliedBranchInfo};
use git_executor::concurrency::ProcessPermits;
use git_executor::git_command_executor::GitCommandExecutor;
use git_ops::branch_description::Description;
use git_ops::commit_list::{UnrelatedHistory, get_frozen_commit_list_with_handler, on_local_baseline};
use git_ops::commit_signing::Signing;
use git_ops::commit_writer::{delete_stale_temp_refs, write_cache_notes};
use git_ops::generated::CopyMerge;
use git_ops::landed_pairing::CommitKey;
use git_ops::notes::write_commit_notes_with;
use git_ops::revs::{current_branch, with_dirs_of};
use git_ops::rewrite_guard::find_operation_in_progress;
use git_ops::tree_id_cache::TreeIdCache;
use git_ops::update_branch::with_attribute_files;
use git_ops::update_resolve::LostBindingRule;
use git_ops::word_resolve::ResolveMode;
use history_rewrite::autosquash::plan_autosquash;
use history_rewrite::commit_grouper::{CommitGrouper, GroupedCommits, GroupingInputs};
use history_rewrite::needs::{companion_targets, local_targets, needs_drop};
use history_rewrite::parked::parked_drop;
use history_rewrite::snapshot::read_grouping_inputs;
use history_rewrite::stack::{PendingDetection, StackForest, describe_block, describe_problem, empty_parent_states_listed, place_branches};
use history_rewrite::stack_parents::{integrated_children, may_archive_any, stack_parents_drop};
use history_rewrite::store_lines::drop_store_lines;
use indexmap::IndexMap;
use object_cache::cache::ObjectCache;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap, HashMap, HashSet};
use std::sync::{Arc, Mutex};
use sync_utils::commit_subject::{first_marker, parse_subject};
use sync_utils::issue_pattern::{find_issue_number, find_issue_range, has_issue_reference};
use sync_utils::span::in_current_span;
use tokio::sync::oneshot;
use tokio::task::JoinSet;
use tracing::{debug, error, info, instrument, warn};

/// Where the sync takes the issue navigation configuration from
pub enum IssueConfigSource {
  /// Read `.idea/vcs.xml` from the repository
  Load,
  /// Use an already loaded configuration; `None` means the repository has none
  Cached(Option<IssueNavigationConfig>),
}

/// Options for configuring sync behavior
pub struct SyncOptions {
  /// Issue navigation configuration source
  pub issue_config: IssueConfigSource,
  /// Detection strategy for integration detection
  pub detection_strategy: DetectionStrategy,
  /// Archive cleanup retention in days (older fully integrated archived branches are deleted)
  pub archive_retention_days: u64,
  /// Which archived branches the sync checks
  pub archive_checks: ArchiveChecks,
  /// Check every mapping note against the tree of its virtual commit, not only by the source it records (`bd --no-cache`)
  pub verify_mapping_notes: bool,
  /// The object cache of the repository, shared by the app and `bd`: the sync reads and writes the conflict views
  /// there (`ConflictMemo`); a disabled one (the default, `bd --no-cache`) analyses every conflict
  pub object_cache: ObjectCache,
  /// The git config the caller read for the same operation (`bd` and the app's command, which resolve the branch prefix
  /// from it); `None`: the sync reads it
  pub config: Option<ConfigSnapshot>,
  /// HEAD's branch and the remotes the caller read for the same operation (`bd`, `RepoContext::command_facts`): the
  /// guards and the facts of the sync take them instead of a `symbolic-ref` and a `remote -v`; `None`: the sync reads
  /// them (the app's session)
  pub facts: Option<CommandFacts>,
  /// A test seam, set only by the E2E server (`test-server`): whether its fake Patronus knows the repository
  /// (`LandingRemote::patronus`), whose `origin` is a local path there. git rewrites a URL of `insteadOf` in what
  /// `remote -v` lists, so a Space URL rewritten to the path would not reach the sync. `None` everywhere else: Patronus
  /// knows the repositories it lands (`LandingSetting::patronus_lands`)
  pub test_patronus: Option<bool>,
  /// The guard of the writes of the sync into the files of the lease of the worktree (`lease_state`): the mark it names
  /// its prefix in once it succeeded (`synced_mark`) and the landed state it records (`landed::record_sync`). Any time
  /// by default, as `brd sync` writes; the app's session writes only while the slot of a lease pool holds the lease the
  /// run began under, as a slot leased again during the run is a worktree this run did not sync
  pub lease: LeaseGuard,
  /// The lost-binding rule of the update check of the sync (`trial_check::lost_bindings::REPLAY_RULE`, which sync-core
  /// can't reach): a clean rebase whose replay loses a binding is a conflict in the header as at the click
  /// (`UpdatePlan::check_lost_bindings`); `None` checks no binding
  pub lost_bindings: Option<&'static dyn LostBindingRule>,
  /// The merged pull requests the update check of the sync pairs with after a conflict (`CheckInputs::merged`): the
  /// app's session passes those of its listing, so the header and the click decide on the same facts; `None` pairs
  /// without them (`brd sync`)
  pub merged_pull_requests: Option<Arc<dyn MergedPullRequests>>,
}

impl Default for SyncOptions {
  fn default() -> Self {
    Self {
      issue_config: IssueConfigSource::Load,
      detection_strategy: branch_integration::strategy::get_detection_strategy(),
      archive_retention_days: ARCHIVE_RETENTION_DAYS,
      archive_checks: ArchiveChecks::All,
      verify_mapping_notes: false,
      object_cache: ObjectCache::disabled(),
      config: None,
      facts: None,
      test_patronus: None,
      lease: LeaseGuard::any(),
      lost_bindings: None,
      merged_pull_requests: None,
    }
  }
}

/// Which archived branches a sync checks; the archives that a stack parent, a parked branch or a need names, whose
/// results change what the sync drops, always
pub enum ArchiveChecks {
  /// Every archive: `brd sync`
  All,
  /// Only the archives the metadata names: the sync before a command of `brd`, which an archive no check reached yet
  /// would hold for its first check
  Needed,
  /// The archives the metadata names, the others handed to the caller to check after the sync: the app's session
  Deferred(oneshot::Sender<DeferredArchiveDetection>),
}

/// Archive checks that the caller can run after the foreground sync ends.
pub struct DeferredArchiveDetection {
  archived: ArchivedBranches,
  baseline: String,
  strategy: DetectionStrategy,
  retention_days: u64,
}

impl DeferredArchiveDetection {
  /// The archives whose results can arrive after the foreground sync.
  pub fn names(&self) -> &[String] {
    self.archived.names()
  }

  /// Check the remaining archives against the baseline read by the sync. Blocking.
  ///
  /// # Errors
  /// The detection or its reporter failed. Completed checks remain cached.
  pub fn run(self, git: &GitCommandExecutor, repo: &str, prefix: &str, progress: &dyn ProgressReporter) -> Result<()> {
    detect_archived_branches(
      git,
      repo,
      prefix,
      &self.baseline,
      self.archived,
      self.strategy,
      self.retention_days,
      progress,
      &ProcessPermits::for_operation(),
    )?;
    Ok(())
  }
}

/// The summary of a branch that belongs to an issue: the commit message after the issue reference.
/// Searches in reverse order to skip cleanup commits and find meaningful ones
fn compute_branch_summary(commits: &[Commit]) -> String {
  // newest first in the grouping
  branch_summary(commits.iter().rev().map(|commit| commit.stripped_subject.as_str()))
}

/// The summary of a branch, of its subjects oldest first: the first that is no cleanup, refactoring or formatting,
/// without its issue key (a `[category]` or `type:` before the key stays); else the first that is not empty
pub fn branch_summary<'a>(subjects: impl IntoIterator<Item = &'a str>) -> String {
  let mut fallback_summary: Option<String> = None;
  for subject in subjects {
    // the issue key goes, with the separator after it; what comes before it stays
    let (lead, text) = match find_issue_range(subject) {
      Some((start, end)) => (&subject[..start], subject[end..].trim_start_matches([' ', ':']).trim()),
      None => ("", subject),
    };

    // Skip empty summaries
    if text.is_empty() {
      continue;
    }

    // Check if it's a cleanup/refactor/format commit AFTER stripping issue prefix
    // Use ASCII case-insensitive comparison for efficiency
    // `get` instead of slicing: the byte length of the keyword may fall inside a multi-byte character
    let starts_with_keyword = |keyword: &str| text.get(..keyword.len()).is_some_and(|start| start.eq_ignore_ascii_case(keyword));
    let summary = || format!("{lead}{text}");
    if starts_with_keyword("cleanup") || starts_with_keyword("refactor") || starts_with_keyword("format") {
      // Save the first non-empty summary as fallback (even if it's cleanup)
      fallback_summary.get_or_insert_with(summary);
      continue;
    }

    // Found a non-cleanup summary, return it
    return summary();
  }

  // If all commits are cleanup/refactor/format, use the fallback (first non-empty)
  fallback_summary.unwrap_or_default()
}

/// A branch is an issue branch only while no commit names it with an explicit prefix and every commit carries its
/// name as the key, read as the grouper reads it (after the autosquash markers); a commit of another key came in
/// through the issue groups
fn branch_origin(branch_name: &str, commits: &[Commit]) -> BranchOrigin {
  if commits.iter().any(|c| parse_subject(&c.subject).prefix.is_some()) {
    BranchOrigin::Prefix
  } else if commits.iter().any(|c| find_issue_number(parse_subject(&c.subject).rest) != Some(branch_name)) {
    BranchOrigin::IssueGroup
  } else {
    BranchOrigin::Issue
  }
}

/// The issue of an issue branch is its name, as of a prefix branch named like an issue (`(ABC-123) Fix`); another
/// prefix branch belongs to an issue when all its commits carry the same key
fn branch_issue_key(branch_name: &str, origin: BranchOrigin, commits: &[Commit]) -> Option<String> {
  if origin == BranchOrigin::Issue || find_issue_number(branch_name) == Some(branch_name) {
    return Some(branch_name.to_string());
  }
  let (first, rest) = commits.split_first()?;
  let key = find_issue_number(&first.stripped_subject)?;
  rest.iter().all(|c| find_issue_number(&c.stripped_subject) == Some(key)).then(|| key.to_string())
}

/// The grouped branches for the table and `bd`, newest first by where each begins in the history: the branch whose
/// oldest commit is the newest comes first (`grouped_commits` is in the order of the oldest commit of each branch,
/// oldest first). Not by a time: a rewrite keeps every commit it keeps in its place (a squash keeps the oldest commit, a
/// fixup folds into an older target), but gives each commit above the oldest one it rewrites a new committer time,
/// which would move the rows of the whole table (openspec/specs/branch/stacked-branches/spec.md, UI). `stacks` places the
/// branches, `description_titles` (branch -> title) are the titles of their descriptions
pub(crate) fn prepare_branches_for_ui(
  grouped_commits: &IndexMap<String, Vec<Commit>>,
  branch_emails: &HashMap<String, Option<String>>,
  stacks: Option<&IndexMap<String, BranchStack>>,
  description_titles: &HashMap<String, String>,
) -> Vec<GroupedBranchInfo> {
  let mut grouped_branches_for_ui = Vec::with_capacity(grouped_commits.len());

  for (branch_name, commits) in grouped_commits.iter().rev() {
    let origin = branch_origin(branch_name, commits);
    let issue_key = branch_issue_key(branch_name, origin, commits);
    let summary = if issue_key.is_some() || has_issue_reference(branch_name) {
      compute_branch_summary(commits)
    } else {
      String::new()
    };

    // Single pass to find latest commit time only (author emails are pre-computed)
    let mut latest_commit_time = 0u32;
    for c in commits {
      // Track latest committer timestamp
      if c.committer_timestamp > latest_commit_time {
        latest_commit_time = c.committer_timestamp;
      }
    }

    // Get pre-computed most frequent author email for this branch
    let branch_my_email = branch_emails.get(branch_name).cloned().flatten();

    grouped_branches_for_ui.push(GroupedBranchInfo {
      name: branch_name.clone(),
      latest_commit_time,
      summary,
      description_title: description_titles.get(branch_name).cloned(),
      all_commits_have_issue_references: {
        if commits.is_empty() {
          false
        } else if origin == BranchOrigin::Issue {
          // If branch is grouped by issue reference, all commits likely have issue references
          // (they were grouped for this reason, so this is a strong heuristic)
          true
        } else {
          // For non-issue branches (like "(feature-auth)"), check each commit
          commits.iter().all(|c| has_issue_reference(&c.stripped_subject))
        }
      },
      my_email: branch_my_email,
      origin,
      issue_key,
      stack: stacks.and_then(|stacks| stacks.get(branch_name)).cloned(),
      commits: commits
        .iter()
        .rev() // Reverse to show newest commits first within branch
        .cloned()
        .collect(),
    });
  }

  grouped_branches_for_ui
}

/// What a sync did, for a caller that goes on with its result (`brd sync`, then `brd push` or `brd safe-push`) instead of
/// reading the repository again; the app takes the events. Everything the sync read at its start, and the virtual
/// branch tips it left
#[derive(Debug, Clone, Default)]
pub struct SyncReport {
  /// The baseline as the sync named it (`origin/master`)
  pub baseline: String,
  /// The commit of the baseline the sync compared with
  pub baseline_commit: String,
  /// The remote branch behind the baseline; `None` for a local baseline
  pub upstream: Option<BaselineUpstream>,
  /// The configured remotes, as `git remote` lists them
  pub remotes: Vec<String>,
  /// HEAD when the sync started
  pub head: String,
  /// The checked out branch
  pub branch: String,
  /// The issue groups and the stack parents the sync grouped the commits with
  pub grouping: GroupingInputs,
  /// The grouped branches as `BranchesGrouped` sent them: newest first, each with its commits and its placement
  /// (`GroupedBranchInfo.stack`)
  pub branches: Vec<GroupedBranchInfo>,
  /// How the branches stack: `StackForest::order` has the parents first
  pub forest: StackForest,
  /// Full name (`<prefix>/virtual/<branch>`) -> tip of the virtual branch of each grouped branch after the sync: the
  /// head it wrote or kept, the tip another process moved it to, or for a branch not rebuilt (a conflict, a block) the
  /// tip it had; a branch without a virtual branch is absent. The tip of a branch of `not_built` is no build of its
  /// commits
  pub tips: HashMap<String, String>,
  /// Branch -> why this sync did not build it: a merge conflict, an error (a stack problem, a failed build, a ref another
  /// process moved meanwhile) or a parent that is not built. Its virtual branch is a build of commits it may no longer
  /// have, so nothing pushes it (`push::not_synced_refusal`)
  pub not_built: HashMap<String, BlockReason>,
  /// Full name -> tip of its remote branch on `origin`, as the sync read them at its start
  pub remote_tips: HashMap<String, String>,
  /// Original id -> the virtual copy the sync wrote of it (`CommitSynced`); a commit not here kept the copy its mapping
  /// note names
  pub copies: HashMap<String, String>,
  /// The `branchdeck.*` settings and the branch descriptions (`brd describe`), as the sync read them
  pub config: ConfigSnapshot,
  /// The stack branches as the `StackBranchUpdate` events sent them: of each stack that forks, then those kept for
  /// their remote branch
  pub stack_branches: Vec<StackBranchUpdate>,
  /// `<companion>:<branch>` -> how each branch of a companion repository a declared need names stands
  /// (`companions::companion_needs`), as the detection read it; empty while no need names a companion
  pub companion_needs: BTreeMap<String, CompanionNeed>,
  /// Another process moved (or deleted) a virtual branch or a stack branch while this sync built it
  /// (`BranchMove::MovedElsewhere`): the branch reports an error and its tip is not this sync's build, so the app syncs
  /// once more, quietly, and the row says `Syncing` until then. `brd sync` reports the error and leaves the retry to
  /// the caller
  pub retry: bool,
  /// The commit the branches without a parent are built on, as the sync read it; `None` without branches. A trial
  /// build after the sync starts from it without reading it again
  pub base: Option<BuildBase>,
  /// The GitHub repository of the branches, as the sync read it with the remotes (`LandingRemote::github`): a command
  /// after the sync takes it instead of reading the Space settings again
  pub github: Option<GitHubRepository>,
  /// The branch the robots push into and a pull request goes into (`patronus::target_branch_of`): the branch the
  /// baseline tracks on origin or on the remote of `github`; `None` for a local baseline or one of another remote. A
  /// start takes it instead of reading the upstream again
  pub target_branch: Option<String>,
  /// The generated files the words merged in the copies that the tips of the built branches and of the built stack
  /// branches still hold (`regenerate`): their push and their start ask first
  pub regenerate: RegenerateFacts,
}

impl SyncReport {
  /// Whether HEAD is the local baseline branch itself, as the sync walked the commits (`is_on_local_baseline`)
  #[must_use]
  pub fn is_on_local_baseline(&self) -> bool {
    on_local_baseline(&self.baseline, &self.branch)
  }
}

/// What a build reads of the commit it starts on (`TreeIdCache::get_committer_timestamp`): the parent of the oldest
/// commit ahead of the baseline
#[derive(Debug, Clone)]
pub struct BuildBase {
  pub commit: String,
  pub tree: String,
  pub committer_timestamp: u32,
}

/// Result of the sequential first phase of a sync
struct PreparedSync {
  /// The report without the tips, which the branch tasks write
  report: SyncReport,
  /// What the sync read about the repository at its start
  facts: RepoFacts,
  branches: IndexMap<String, Vec<Commit>>,
  branch_emails: HashMap<String, Option<String>>,
  /// Parent of the oldest commit ahead of the baseline; `None` without commits (or when that commit is a root)
  first_parent_id: Option<String>,
  /// The trees of the commits the commit list read, and the tree and the date of `first_parent_id`
  tree_id_cache: TreeIdCache,
  /// Whether the copies resolve the conflicts of git by words (`branchdeck.resolveByWords`)
  resolve: ResolveMode,
  signing: Signing,
  /// The remote tips and the baseline commit for the remote statuses; `None` without branches
  remote_tips: Option<RemoteTips>,
  /// Where each branch goes
  stacks: IndexMap<String, BranchStack>,
  /// The children of the stack parents that no branch on this HEAD reaches: the detection of the archived branches drops
  /// the lines of those that are integrated
  idle_stack_parents: Vec<String>,
  /// The parked branches that group no commit on this HEAD: the detection of the archived branches drops the lines of
  /// those that are integrated
  idle_parked: Vec<String>,
  /// The branches of this repository a declared need names that group no commit on this HEAD: the detection of the
  /// archived branches drops them from the needs that name them (`needs_drop`)
  idle_needs: Vec<String>,
  /// The branches of companion repositories a declared need names (`<companion>:<branch>`): the detection reads how
  /// they stand and drops the integrated ones from the needs
  companion_needed: Vec<String>,
  /// The stack branches: the stacks that fork, and the listed stack branches the sync keeps or deletes
  stack_branches: StackBranchSync,
  /// The unapplied branches the sync listed, newest first
  unapplied: Vec<ListedBranch>,
  /// The update check, started once the baseline is known; sends `BaselineStatus` whenever it is done
  update_check: tokio::task::JoinHandle<Result<()>>,
}

/// The remote tips of the grouped virtual branches, the stack branches and the unapplied branches, and the baseline
/// commit, read once per sync for the remote statuses
struct RemoteTips {
  baseline: String,
  /// Full name of the virtual branch, the stack branch or the unapplied branch -> tip of its remote branch on `origin`
  remote: HashMap<String, String>,
}

/// A sync waits while HEAD is not the branch the user works on: git in the middle of a rebase, merge, cherry-pick or
/// revert, a detached HEAD, or a checked out branch that Branch Deck writes itself (under the prefix: a virtual, an
/// archived, an unapplied or a stack branch). The history of HEAD then lacks the commits of groups, and the sync would
/// archive their virtual branches (docs/design/git-operations.md, "Guards"). It waits too while the commits ahead of
/// the baseline do not build on it (`UnrelatedHistory`): they would be the whole history of HEAD. Nothing is changed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SyncDeferred {
  #[error("Not synced: {0} is in progress")]
  OperationInProgress(&'static str),
  #[error("Not synced: HEAD is detached")]
  DetachedHead,
  /// The checked out branch, by its full name
  #[error("Not synced: {0} is a branch Branch Deck manages")]
  ManagedBranch(String),
  /// HEAD's `branch` reaches `root`, a root commit the `baseline` (by its name) lacks
  /// (`git_ops::commit_list::UnrelatedHistory`)
  #[error("{}", if *.shallow { format!("Not synced: the history of {branch} ahead of {baseline} is shallow") } else { format!("Not synced: {branch} has history unrelated to {baseline}") })]
  UnrelatedHistory { branch: String, baseline: String, root: String, shallow: bool },
}

impl SyncDeferred {
  /// The stable code of the refusal
  pub const fn code(&self) -> ErrorCode {
    match self {
      Self::OperationInProgress(_) => ErrorCode::OperationInProgress,
      Self::DetachedHead => ErrorCode::DetachedHead,
      Self::ManagedBranch(_) => ErrorCode::ManagedBranch,
      Self::UnrelatedHistory { .. } => ErrorCode::UnrelatedHistory,
    }
  }

  /// The data of the code: the history of `UnrelatedHistory`
  #[must_use]
  pub fn details(&self) -> Option<ErrorDetails> {
    match self {
      Self::UnrelatedHistory { branch, baseline, root, shallow } => Some(ErrorDetails::UnrelatedHistory(Box::new(UnrelatedHistoryDetails {
        head: branch.clone(),
        baseline: baseline.clone(),
        root: root.clone(),
        shallow: *shallow,
      }))),
      Self::OperationInProgress(_) | Self::DetachedHead | Self::ManagedBranch(_) => None,
    }
  }
}

/// Refuses a sync with `SyncDeferred` while HEAD is not on a branch the user works on, a branch under `branch_prefix`
/// included; returns the branch. One `symbolic-ref`, and a `rev-parse` when the operation knows no directories
/// (`with_dirs_of`)
pub fn check_sync_guards(git_executor: &GitCommandExecutor, repository_path: &str, branch_prefix: &str) -> Result<String> {
  check_sync_guards_on(git_executor, repository_path, branch_prefix, None)
}

/// `check_sync_guards` with HEAD's branch of the facts the caller read (`known`): no `symbolic-ref` then
fn check_sync_guards_on(git_executor: &GitCommandExecutor, repository_path: &str, branch_prefix: &str, known: Option<&CommandFacts>) -> Result<String> {
  if let Some(operation) = find_operation_in_progress(git_executor, repository_path)? {
    return Err(SyncDeferred::OperationInProgress(operation).into());
  }
  let branch = if let Some(facts) = known {
    facts.branch.clone()
  } else {
    current_branch(git_executor, repository_path)?
  };
  let branch = branch.ok_or(SyncDeferred::DetachedHead)?;
  if managed_branch_kind(&branch, branch_prefix).is_some() {
    return Err(SyncDeferred::ManagedBranch(branch).into());
  }
  Ok(branch)
}

/// Phase 1 (blocking): issue config, baseline, commit grouping. Sends `IssueNavigationConfig`, `UnassignedCommits`,
/// then `BranchesGrouped` (also when empty, so the UI drops stale branches) and `Fixups` (also empty, so the plan
/// clears) before any per-branch event can exist.
/// Nothing is sent or changed before the walk of the commits ahead: a sync it refuses (`SyncDeferred::UnrelatedHistory`)
/// reports nothing, as the guards. The update check runs beside the rest of the sync, from the end of the walk: its
/// `BaselineStatus` can come at any point of the event stream.
/// The phase makes the tree cache, with the conflict views of `object_cache` for the resolve mode of the config, and seeds
/// it with the trees of the commit list and the date of the base
#[expect(clippy::too_many_arguments, reason = "the inputs of the first phase of a sync")]
fn prepare_sync<P: ProgressReporter + Clone + 'static>(
  git_executor: &GitCommandExecutor,
  repository_path: &str,
  branch_prefix: &str,
  issue_config: IssueConfigSource,
  config: Option<ConfigSnapshot>,
  command_facts: Option<CommandFacts>,
  test_patronus: Option<bool>,
  detection_strategy: DetectionStrategy,
  archive_retention_days: u64,
  object_cache: &ObjectCache,
  (lease, lost_bindings, merged_pull_requests): (&LeaseGuard, Option<&'static dyn LostBindingRule>, Option<Arc<dyn MergedPullRequests>>),
  progress: &P,
) -> Result<PreparedSync> {
  // the directories once: the guards find the markers of an operation in progress, the facts `FETCH_HEAD` and the
  // landed state in them
  let git_executor = &with_dirs_of(git_executor, repository_path)?;
  // before any event: a deferred sync reports nothing
  let current_branch = check_sync_guards_on(git_executor, repository_path, branch_prefix, command_facts.as_ref())?;
  let known_remotes = command_facts.map(|facts| facts.remotes);
  // Use cached issue config if available (including a cached "none"), otherwise load it
  let issue_config = match issue_config {
    IssueConfigSource::Cached(cached) => {
      debug!("Using cached issue navigation config");
      cached
    }
    IssueConfigSource::Load => {
      debug!("Loading issue navigation config");
      load_issue_navigation_config(repository_path)
    }
  };

  // the baseline (the upstream, origin/master, origin/main, or local master/main) with its commit, HEAD and the
  // branches under the prefix, once for every step below
  let facts = read_repo_facts(git_executor, repository_path, &current_branch, branch_prefix, known_remotes)?;
  let baseline_branch = facts.baseline.clone();
  // the descriptions, then the issue groups; the update check groups the landed commits with them
  let config = match config {
    Some(config) => config,
    None => ConfigSnapshot::read(git_executor, repository_path)?,
  };
  let grouping = read_grouping_inputs(git_executor, repository_path)?;
  let resolve = config.resolve_mode()?;
  let signing = config.signing()?;
  let landing = facts.landing_remote(git_executor, repository_path, &config, test_patronus)?;
  let review_experimental = config.review_experimental();
  let companions = crate::companions::repository_links(git_executor, repository_path, &config);
  // the conflict views of the unchanged branches come from the object cache, the new ones go there
  let tree_id_cache = if object_cache.is_enabled() {
    TreeIdCache::with_merge_memo(Arc::new(ConflictMemo::new(object_cache.clone(), resolve)))
  } else {
    TreeIdCache::new()
  };
  // Use streaming commit processing, and the order of the history, for the stack branches
  let mut grouper = CommitGrouper::new_with(&grouping);
  let mut ahead: Vec<Commit> = Vec::new();
  // the ids the facts froze, not the names: a fetch or a commit meanwhile changes nothing of what this sync groups
  let on_local_baseline = facts.is_on_local_baseline();
  // a root ahead of the baseline refuses the walk at once: the range would be the whole history of HEAD
  get_frozen_commit_list_with_handler(git_executor, repository_path, &facts.baseline_commit, &facts.head, on_local_baseline, |commit| {
    ahead.push(commit);
    Ok(())
  })
  .map_err(|error| match error.downcast::<UnrelatedHistory>() {
    Ok(UnrelatedHistory { root, shallow, .. }) => SyncDeferred::UnrelatedHistory {
      branch: current_branch.clone(),
      baseline: baseline_branch.clone(),
      root,
      shallow,
    }
    .into(),
    Err(error) => error,
  })?;
  // when the content of each commit last changed, from the versions the last sync of this worktree saw
  record_commit_changes(git_executor, repository_path, object_cache, &current_branch, &mut ahead);
  let commit_ids: Vec<String> = ahead.iter().map(|commit| commit.id.clone()).collect();
  // a fixup among them: only then is the plan of the fixups computed, of what the walk read
  let has_fixups = ahead.iter().any(|commit| first_marker(&commit.subject).is_some());
  for commit in ahead {
    grouper.add_commit(commit);
  }

  progress.send(SyncEvent::IssueNavigationConfig { config: issue_config })?;
  // the temporary refs of a process killed in a write (and the shared ref of Branch Deck 0.21 and earlier) keep their
  // objects alive; the listing found them, so the delete costs a process only when there are some
  delete_stale_temp_refs(git_executor, repository_path, &facts.stale_temp_refs);
  // on the blocking pool of the runtime this phase runs on
  let update_check = tokio::runtime::Handle::current().spawn_blocking(in_current_span({
    // with the files of attributes outside the worktree, under which the probe of the check answers in the next sync
    let git_executor = with_attribute_files(git_executor, repository_path, config.attributes_file());
    let repository_path = repository_path.to_string();
    let baseline_branch = baseline_branch.clone();
    let known = facts.known_baseline();
    let grouping = grouping.clone();
    let progress = progress.clone();
    let lease = lease.clone();
    let merged = merged_pull_requests;
    move || {
      let inputs = CheckInputs {
        grouping: &grouping,
        resolve,
        lost_bindings,
        merged: merged.as_deref(),
      };
      send_baseline_status(&git_executor, &repository_path, baseline_branch, known.as_ref(), inputs, &lease, &progress)
    }
  }));

  // The virtual branches are rebuilt on top of the parent of the oldest commit
  let first_parent_id = grouper.first_parent_id.take();
  let commit_count = grouper.commit_count;
  let (
    GroupedCommits {
      branches,
      unassigned,
      branch_emails,
      idle_stack_parents,
      ..
    },
    forest,
  ) = grouper.finish_with_stacks();
  info!(commit_count, total_branches = branches.len(), "Fetched and grouped commits");
  let positions: HashMap<&str, usize> = commit_ids.iter().enumerate().map(|(index, id)| (id.as_str(), index)).collect();
  let fixups = plan_fixups(has_fixups, &branches, &unassigned, &positions, &grouping);

  // Always send unassigned commits (even if empty) to ensure the frontend updates; newest first
  progress.send(SyncEvent::UnassignedCommits {
    commits: unassigned.into_iter().rev().collect(),
  })?;

  let description_titles = if branches.is_empty() {
    HashMap::new()
  } else {
    description_titles(config.descriptions(), branch_prefix)
  };
  let detection = PendingDetection {
    baseline_branch: &baseline_branch,
    baseline_commit: Some(&facts.baseline_commit),
    strategy: detection_strategy,
    cache: true,
    retention_days: archive_retention_days,
  };
  let empty_parents = empty_parent_states_listed(git_executor, repository_path, branch_prefix, &facts.branches, &forest, detection)?;
  let stacks = place_branches(&forest, &empty_parents);

  let commits: HashMap<&str, &[Commit]> = branches.iter().map(|(name, commits)| (name.as_str(), commits.as_slice())).collect();
  let plans = plan_stack_branches(branch_prefix, &forest.order, &stacks, &commits, &positions);
  let stack_branches = StackBranchSync::new(plans, &facts.branches, branch_prefix, &facts.remote_tips);
  let unapplied: Vec<ListedBranch> = facts
    .branches
    .iter()
    .filter(|branch| strip_branch_namespace(&branch.name, branch_prefix, BranchKind::Unapplied).is_some())
    .cloned()
    .collect();
  let remote_tips = if branches.is_empty() && stack_branches.kept.is_empty() && unapplied.is_empty() {
    None
  } else {
    // the remote branches of the grouped branches, the reported stack branches and the unapplied branches: the push
    // times are read for them, not for remote branches whose group is gone
    let remote = branches
      .keys()
      .filter_map(|name| to_final_branch_name(branch_prefix, name).ok())
      .chain(stack_branches.full_names().map(str::to_string))
      .chain(unapplied.iter().map(|branch| branch.name.clone()))
      .filter_map(|full_name| Some((full_name.clone(), facts.remote_tips.get(&full_name)?.clone())))
      .collect();
    Some(RemoteTips {
      baseline: facts.baseline_commit.clone(),
      remote,
    })
  };

  let grouped = prepare_branches_for_ui(&branches, &branch_emails, Some(&stacks), &description_titles);
  let idle_parked: Vec<String> = grouping.parked.entries.keys().filter(|name| !branches.contains_key(*name)).cloned().collect();
  let idle_needs: Vec<String> = local_targets(&grouping.needs.entries).into_iter().filter(|name| !branches.contains_key(name)).collect();
  let companion_needed: Vec<String> = companion_targets(&grouping.needs.entries).into_iter().collect();
  let github = landing.github.repository().and_then(GitHubRepository::of_full_name);
  let target_branch = facts.target_branch(github.as_ref());
  let mut report = SyncReport {
    baseline: baseline_branch.clone(),
    baseline_commit: facts.baseline_commit.clone(),
    upstream: facts.upstream.clone(),
    remotes: facts.remotes.clone(),
    head: facts.head.clone(),
    branch: current_branch.clone(),
    grouping: grouping.clone(),
    branches: grouped.clone(),
    forest,
    tips: HashMap::new(),
    not_built: HashMap::new(),
    copies: HashMap::new(),
    remote_tips: facts.remote_tips.clone(),
    config,
    stack_branches: Vec::new(),
    companion_needs: BTreeMap::new(),
    retry: false,
    base: None,
    github,
    target_branch: target_branch.clone(),
    regenerate: RegenerateFacts::default(),
  };
  progress.send(SyncEvent::BranchesGrouped {
    branches: grouped,
    baseline_branch,
    head: facts.head.clone(),
    branch: current_branch,
    store_tips: StoreTips {
      issue_groups: grouping.issue_groups.commit.clone(),
      stack_parents: grouping.stack_parents.commit.clone(),
      parked: grouping.parked.commit.clone(),
    },
    issue_groups: grouping.issue_groups.entries,
    stack_parents: grouping.stack_parents.entries,
    parked: grouping.parked.entries,
    needs: grouping.needs.entries,
    stack_branches: stack_branches.reported_roots(),
    target_branch,
    landing: Box::new(landing),
    review_experimental,
    companions,
  })?;
  // with the rows of the grouping, in the same flush of the session
  progress.send(SyncEvent::Fixups { plan: fixups })?;

  let tree_id_cache = seeded_tree_cache(tree_id_cache, branches.values().flatten());
  // every branch built on the base copies its first commit with the base's date: one read, not one per parallel build
  if !branches.is_empty()
    && let Some(base) = &first_parent_id
  {
    tree_id_cache.get_committer_timestamp(git_executor, repository_path, base)?;
    report.base = tree_id_cache.known_commit(base).map(|(tree, committer_timestamp)| BuildBase {
      commit: base.clone(),
      tree,
      committer_timestamp,
    });
  }

  Ok(PreparedSync {
    report,
    facts,
    branches,
    branch_emails,
    first_parent_id,
    tree_id_cache,
    resolve,
    signing,
    remote_tips,
    stacks,
    idle_stack_parents,
    idle_parked,
    idle_needs,
    companion_needed,
    stack_branches,
    unapplied,
    update_check,
  })
}

/// The plan of the fixups of the grouped commits (`plan_autosquash`), as a squash makes it of the commits ahead of the
/// baseline: their references in the order of the walk (`positions`), nothing copied; empty, and nothing ordered,
/// without a commit whose subject has a marker (`has_fixups`)
fn plan_fixups(has_fixups: bool, branches: &IndexMap<String, Vec<Commit>>, unassigned: &[Commit], positions: &HashMap<&str, usize>, grouping: &GroupingInputs) -> AutosquashPlan {
  if !has_fixups {
    return AutosquashPlan::default();
  }
  let mut ordered: Vec<&Commit> = branches.values().flatten().chain(unassigned).collect();
  ordered.sort_unstable_by_key(|commit| positions.get(commit.id.as_str()).copied().unwrap_or(usize::MAX));
  plan_autosquash(&ordered, grouping)
}

/// Branch -> the title of its description (`brd describe`), for each virtual branch under `{branch_prefix}/` that has
/// one
fn description_titles(descriptions: &HashMap<String, Description>, branch_prefix: &str) -> HashMap<String, String> {
  descriptions
    .iter()
    .filter_map(|(reference, description)| {
      let name = strip_branch_namespace(reference.strip_prefix("refs/heads/")?, branch_prefix, BranchKind::Virtual)?;
      (!description.title.is_empty()).then(|| (name.to_string(), description.title.clone()))
    })
    .collect()
}

/// What a branch task of `process_branches` returns
enum TaskOutput {
  Built(String, Result<BuildOutcome>),
  Finished(String, Result<BranchNotes>),
}

/// The branches of one sync and what they wait for, as `process_branches` schedules them
struct Schedule {
  /// Not started yet, by branch index
  jobs: HashMap<usize, BranchJob>,
  /// Branch -> the indexes of the branches built on its new head
  children: HashMap<String, Vec<usize>>,
  /// Branch index -> length of the longest chain of branches waiting on it, the branch included
  chain_lengths: HashMap<usize, usize>,
  /// Started first: the longest chain, then the oldest branch
  ready: BinaryHeap<(usize, Reverse<usize>)>,
}

impl Schedule {
  fn ready(&mut self, index: usize) {
    self.ready.push((self.chain_lengths[&index], Reverse(index)));
  }

  /// The children of `branch`, with its new `head` as their base, are ready
  fn release_children(&mut self, branch: &str, head: &str) {
    for index in self.children.remove(branch).unwrap_or_default() {
      if let Some(job) = self.jobs.get_mut(&index) {
        head.clone_into(&mut job.base_commit);
        job.on_parent = true;
      }
      self.ready(index);
    }
  }

  /// The descendants of `branch` are not rebuilt; returns them with what blocks each one
  fn block_descendants(&mut self, branch: &str, reason: BlockReason) -> Vec<(BranchJob, StackBlock)> {
    let mut blocked = Vec::new();
    let mut pending = vec![(branch.to_string(), reason)];
    while let Some((parent, reason)) = pending.pop() {
      for index in self.children.remove(&parent).unwrap_or_default() {
        if let Some(job) = self.jobs.remove(&index) {
          pending.push((job.branch_name.clone(), BlockReason::Blocked));
          blocked.push((job, StackBlock { parent: parent.clone(), reason }));
        }
      }
    }
    blocked
  }
}

/// The identities of the commits of the branches each stacked branch is built on (its effective base, then that one's,
/// down to the baseline), for its remote status: a remote commit of the branch with one of them is an older version of
/// an ancestor's commit, restacked, not dropped. Only branches with an effective base are in the map. From the commits
/// the sync grouped, so no git process.
fn ancestor_keys(branches: &IndexMap<String, Vec<Commit>>, stacks: &IndexMap<String, BranchStack>) -> HashMap<String, HashSet<CommitKey>> {
  let base_of = |name: &str| stacks.get(name).and_then(|stack| stack.effective_base.as_deref());
  let mut result = HashMap::new();
  for name in branches.keys() {
    let mut parent = base_of(name);
    if parent.is_none() {
      continue;
    }
    let mut keys = HashSet::new();
    let mut seen = HashSet::from([name.as_str()]);
    while let Some(ancestor) = parent
      && seen.insert(ancestor)
    {
      let commits = branches.get(ancestor).map_or(&[][..], Vec::as_slice);
      keys.extend(
        commits
          .iter()
          .map(|commit| CommitKey::from_message(&commit.author_email, commit.author_timestamp, &commit.message)),
      );
      parent = base_of(ancestor);
    }
    result.insert(name.clone(), keys);
  }
  result
}

/// Report a branch that is not rebuilt this sync: its status and its commits as blocked
fn report_not_built(progress: &dyn ProgressReporter, job: &BranchJob, status: BranchSyncStatus, reason: String) {
  let _ = progress.send(SyncEvent::CommitsBlocked {
    branch_name: job.branch_name.clone(),
    blocked_commit_hashes: job.commits.iter().map(|commit| commit.id.clone()).collect(),
  });
  let _ = progress.send(SyncEvent::BranchStatusUpdate {
    branch_name: job.branch_name.clone(),
    status,
    error: Some(BranchError::Generic(reason)),
  });
}

/// What `process_branches` did
#[derive(Default)]
struct ProcessedBranches {
  /// Full name -> the tip after its finish of each finished branch (`BranchNotes::tip`)
  tips: HashMap<String, Option<String>>,
  /// Branch -> why it was not built: a stack problem or a failure (`Error`), a merge conflict, a block by its parent
  failed: HashMap<String, BlockReason>,
  /// The finished branches whose ref another process moved while the sync built them (`BranchNotes::moved_elsewhere`)
  moved_elsewhere: Vec<String>,
  /// Branch -> the tip of each finished branch the sync built and the generated files the words merged in its own copies
  /// (`BranchNotes::merges`)
  merges: BranchMerges,
}

/// Rebuild every virtual branch on the blocking pool, each task in a slot of `permits` (shared with the integration
/// detection and the stack branches, which run beside), then write the mapping notes and the stack notes of all of them
/// in one `fast-import` run. A stacked branch starts once its parent's head is written, built on that head; a branch
/// waiting for its parent holds no slot. A parent that fails blocks its descendants. Returns the tips of the finished
/// branches and the branches not built, or the first failure, naming its branch.
async fn process_branches<P: ProgressReporter + Clone + 'static>(
  context: BranchSyncContext<P>,
  branches: IndexMap<String, Vec<Commit>>,
  mut branch_emails: HashMap<String, Option<String>>,
  base_commit: String,
  stacks: IndexMap<String, BranchStack>,
  permits: ProcessPermits,
) -> Result<ProcessedBranches> {
  let context = Arc::new(context);
  let mut failed: HashMap<String, BlockReason> = HashMap::new();
  let mut moved_elsewhere = Vec::new();
  let max_running = permits.capacity();
  let grouped_refs: HashSet<String> = branches
    .keys()
    .filter_map(|name| to_final_branch_name(&context.branch_prefix, name).ok())
    .map(|full_name| conflict_ref(&full_name))
    .collect();
  let mut schedule = Schedule {
    jobs: HashMap::with_capacity(branches.len()),
    children: HashMap::new(),
    chain_lengths: HashMap::with_capacity(branches.len()),
    ready: BinaryHeap::new(),
  };

  let mut waiting_on: HashMap<usize, String> = HashMap::new();
  for (branch_idx, (branch_name, commits)) in branches.into_iter().enumerate() {
    let stack = stacks.get(&branch_name);
    let job = BranchJob {
      my_email: branch_emails.remove(&branch_name).flatten(),
      branch_name,
      commits,
      branch_idx,
      base_commit: base_commit.clone(),
      on_parent: false,
    };
    if let Some(stack) = stack {
      if let Some(problem) = stack.problems.first() {
        report_not_built(&context.progress, &job, BranchSyncStatus::Error, describe_problem(&job.branch_name, problem));
        failed.insert(job.branch_name, BlockReason::Problem);
        continue;
      }
      if let Some(block) = &stack.blocked_by {
        let parent_problem = stacks.get(&block.parent).and_then(|parent| parent.problems.first());
        report_not_built(&context.progress, &job, BranchSyncStatus::Blocked, describe_block(block, parent_problem));
        failed.insert(job.branch_name, BlockReason::Blocked);
        continue;
      }
      if let Some(parent) = &stack.effective_base {
        waiting_on.insert(branch_idx, parent.clone());
        schedule.children.entry(parent.clone()).or_default().push(branch_idx);
      }
    }
    schedule.jobs.insert(branch_idx, job);
  }

  // the chain lengths, leaves first; a branch's children all come after it in the stack order
  let index_of: HashMap<String, usize> = schedule.jobs.iter().map(|(index, job)| (job.branch_name.clone(), *index)).collect();
  let mut by_depth: Vec<usize> = schedule.jobs.keys().copied().collect();
  let depth = |mut index: usize| {
    let mut depth = 0;
    while let Some(parent) = waiting_on.get(&index).and_then(|parent| index_of.get(parent)) {
      depth += 1;
      index = *parent;
    }
    depth
  };
  by_depth.sort_by_key(|index| Reverse(depth(*index)));
  for index in by_depth {
    let length = 1
      + schedule.children.get(&schedule.jobs[&index].branch_name).map_or(0, |children| {
        children.iter().map(|child| schedule.chain_lengths.get(child).copied().unwrap_or(1)).max().unwrap_or(0)
      });
    schedule.chain_lengths.insert(index, length);
  }
  let roots: Vec<usize> = schedule.jobs.keys().copied().filter(|index| !waiting_on.contains_key(index)).collect();
  for index in roots {
    schedule.ready(index);
  }

  // the conflict refs to move: of the conflicting branches, of the built ones, and of the branches no longer grouped;
  // a branch not built for another reason (blocked, a stack problem, an error) keeps its ref as it is
  let mut conflict_refs: HashMap<String, Option<String>> = context
    .conflict_tips
    .keys()
    .filter(|reference| !grouped_refs.contains(*reference))
    .map(|reference| (reference.clone(), None))
    .collect();
  let mut tasks = JoinSet::new();
  let mut to_finish: Vec<BuiltBranch> = Vec::new();
  let mut first_error = None;
  let mut merges = HashMap::new();
  let mut notes = Vec::new();
  let mut stack_notes = Vec::new();
  let mut tips = HashMap::new();
  loop {
    // builds first: branches wait for their parents' heads, not for their refs
    while tasks.len() < max_running {
      if let Some((_, Reverse(index))) = schedule.ready.pop() {
        let Some(job) = schedule.jobs.remove(&index) else { continue };
        let (context, permits) = (Arc::clone(&context), permits.clone());
        tasks.spawn_blocking(in_current_span(move || {
          let _permit = permits.acquire();
          let branch_name = job.branch_name.clone();
          TaskOutput::Built(branch_name, build_branch(&context, job))
        }));
      } else if let Some(built) = to_finish.pop() {
        let (context, permits) = (Arc::clone(&context), permits.clone());
        tasks.spawn_blocking(in_current_span(move || {
          let _permit = permits.acquire();
          let branch_name = built.branch_name().to_string();
          TaskOutput::Finished(branch_name, finish_branch(&context, built))
        }));
      } else {
        break;
      }
    }

    let Some(joined) = tasks.join_next().await else { break };
    let failure = match joined {
      Ok(TaskOutput::Built(branch_name, Ok(BuildOutcome::Built(built)))) => {
        schedule.release_children(&branch_name, &built.head);
        to_finish.push(*built);
        None
      }
      Ok(TaskOutput::Built(branch_name, Ok(BuildOutcome::Failed(reason, kept)))) => {
        if let Some(kept) = kept {
          conflict_refs.insert(conflict_ref(&kept.full_branch_name), kept.last_copy);
        }
        Some((branch_name, reason))
      }
      Ok(TaskOutput::Built(branch_name, Err(e)) | TaskOutput::Finished(branch_name, Err(e))) => {
        error!(branch = %branch_name, error = ?e, "Branch processing failed");
        first_error.get_or_insert_with(|| e.context(format!("Failed to sync branch {branch_name}")));
        Some((branch_name, BlockReason::Error))
      }
      Ok(TaskOutput::Finished(branch_name, Ok(branch_notes))) => {
        if branch_notes.moved_elsewhere {
          moved_elsewhere.push(branch_name);
        } else if let Some(tip) = &branch_notes.tip.1 {
          merges.insert(branch_name, (tip.clone(), branch_notes.merges));
        }
        notes.extend(branch_notes.mappings);
        stack_notes.extend(branch_notes.stack_note);
        // a branch that builds keeps no copies
        conflict_refs.insert(conflict_ref(&branch_notes.tip.0), None);
        tips.insert(branch_notes.tip.0, branch_notes.tip.1);
        None
      }
      Err(e) => {
        error!(error = %e, "Branch processing task failed");
        first_error.get_or_insert_with(|| anyhow!("Branch processing task failed: {e}"));
        None
      }
    };
    if let Some((branch_name, reason)) = failure {
      for (job, block) in schedule.block_descendants(&branch_name, reason) {
        report_not_built(&context.progress, &job, BranchSyncStatus::Blocked, describe_block(&block, None));
        failed.insert(job.branch_name, BlockReason::Blocked);
      }
      failed.insert(branch_name, reason);
    }
  }
  // a branch whose parent's task panicked is still waiting
  for job in schedule.jobs.values() {
    report_not_built(&context.progress, job, BranchSyncStatus::Blocked, "Blocked: the parent branch failed".to_string());
    failed.insert(job.branch_name.clone(), BlockReason::Blocked);
  }

  // the notes only save the merges of the commits; a commit of the branch that is the copy is kept without its note
  // (checked against its tree, see `copy_commit`), and the copies are deterministic, so a lost note costs time, not ids
  // a stacked branch's base lets the integration detection of its archived branch look at its own commits only
  // a write that lost to another writer (`brd sync` beside the app's) runs once more, then is a warning; an identity git
  // cannot form fails the sync (`no_identity`): without the notes every sync would merge the commits again
  tokio::task::spawn_blocking(in_current_span(move || {
    move_conflict_refs(&context.git_executor, &context.repository_path, &context.conflict_tips, &conflict_refs);
    write_cache_notes("mapping", || {
      write_commit_notes_with(&context.git_executor, &context.repository_path, &notes, Some((STACK_NOTES_REF, &stack_notes)))
    })
  }))
  .await
  .map_err(|e| anyhow!("Writing the commit notes failed: {e}"))??;
  match first_error {
    Some(e) => Err(e),
    None => Ok(ProcessedBranches {
      tips,
      failed,
      moved_elsewhere,
      merges,
    }),
  }
}

/// The build of each stack branch of `stacks` on the blocking pool, each task in a slot of `permits`, beside the builds
/// of the virtual branches: in the order of the plans, `None` for a plan its placement blocks or whose task panicked.
/// `existing` has the base of the sync and the commits the branches hold; without a base nothing is built
async fn build_stack_branches(
  git_executor: GitCommandExecutor,
  repository_path: String,
  stacks: Arc<StackBranchSync>,
  builds: Arc<StackBuilds>,
  tree_id_cache: TreeIdCache,
  existing: Option<Arc<ExistingCommits>>,
  permits: ProcessPermits,
) -> Vec<Option<BuildResult>> {
  let mut results: Vec<Option<BuildResult>> = stacks.plans.iter().map(|_| None).collect();
  let Some(existing) = existing else { return results };
  let mut tasks = JoinSet::new();
  for index in (0..stacks.plans.len()).filter(|index| stacks.plans[*index].blocked_by.is_none()) {
    let (stacks, builds, tree_id_cache, permits, existing) = (Arc::clone(&stacks), Arc::clone(&builds), tree_id_cache.clone(), permits.clone(), Arc::clone(&existing));
    let (git_executor, repository_path) = (git_executor.clone(), repository_path.clone());
    tasks.spawn_blocking(in_current_span(move || {
      let _permit = permits.acquire();
      let plan = &stacks.plans[index];
      let listed_tip = stacks.tips.get(&plan.full_name).map(String::as_str);
      (index, build_planned(&git_executor, &repository_path, &tree_id_cache, &builds, plan, listed_tip, &existing))
    }));
  }
  while let Some(joined) = tasks.join_next().await {
    match joined {
      Ok((index, result)) => results[index] = result,
      Err(e) => error!(error = %e, "Stack branch task failed"),
    }
  }
  results
}

/// The progress of a sync that keeps the copies it reports (`CommitSynced`) for `SyncReport::copies`
#[derive(Clone)]
struct CopyRecorder<P> {
  inner: P,
  copies: Arc<Mutex<HashMap<String, String>>>,
}

impl<P: ProgressReporter> ProgressReporter for CopyRecorder<P> {
  fn send(&self, event: SyncEvent) -> Result<()> {
    if let SyncEvent::CommitSynced { commit_hash, new_hash, .. } = &event
      && let Ok(mut copies) = self.copies.lock()
    {
      copies.insert(commit_hash.clone(), new_hash.clone());
    }
    self.inner.send(event)
  }
}

/// Sync virtual branches: group the commits ahead of the baseline by prefix, rebuild one virtual branch per group,
/// and detect integration of archived branches concurrently. All git work runs on the blocking pool. Returns what the
/// sync read and the tips it left (`SyncReport`); the events say the rest.
#[instrument(skip(git_executor, progress, options), fields(repository_path = %repository_path, branch_prefix = %branch_prefix, cached_issue_config = matches!(options.issue_config, IssueConfigSource::Cached(_))))]
pub async fn sync_branches<P: ProgressReporter + Clone + 'static>(
  git_executor: &GitCommandExecutor,
  repository_path: &str,
  branch_prefix: &str,
  progress: P,
  options: SyncOptions,
) -> Result<SyncReport> {
  let SyncOptions {
    issue_config,
    detection_strategy,
    archive_retention_days,
    archive_checks,
    verify_mapping_notes,
    object_cache,
    config,
    facts: command_facts,
    test_patronus,
    lease,
    lost_bindings,
    merged_pull_requests,
  } = options;
  // every git process of the sync, its tasks included, is counted; the summary is logged at its end
  let git_executor = &git_executor.with_process_stats("sync");
  let copies = Arc::new(Mutex::new(HashMap::new()));
  let progress = CopyRecorder {
    inner: progress,
    copies: Arc::clone(&copies),
  };
  // the builds and the detection run beside each other, within one limit
  let permits = ProcessPermits::for_operation();
  let task = SyncTask {
    git_executor: git_executor.clone(),
    repository_path: repository_path.to_string(),
    branch_prefix: branch_prefix.to_string(),
    progress: progress.clone(),
  };

  // Phase 1: sequential, BranchesGrouped is on the wire before any per-branch task starts
  let PreparedSync {
    mut report,
    facts,
    branches,
    branch_emails,
    first_parent_id,
    tree_id_cache,
    resolve,
    signing,
    remote_tips,
    stacks,
    idle_stack_parents,
    idle_parked,
    idle_needs,
    companion_needed,
    stack_branches,
    unapplied,
    update_check,
  } = task
    .spawn({
      let (object_cache, lease) = (object_cache.clone(), lease.clone());
      move |git_executor, repository_path, branch_prefix, progress| {
        prepare_sync(
          git_executor,
          repository_path,
          branch_prefix,
          issue_config,
          config,
          command_facts,
          test_patronus,
          detection_strategy,
          archive_retention_days,
          &object_cache,
          (&lease, lost_bindings, merged_pull_requests),
          progress,
        )
      }
    })
    .await
    .map_err(|e| anyhow!("Sync preparation task failed: {e}"))??;

  // The archive step before any virtual branch is rebuilt: a rebuilt `(foo/bar)` can't be created while the virtual
  // branch of the former `(foo)` still exists (git's directory/file rule). Only ref writes, fast. Its failure fails
  // the detection only, the branches are still rebuilt.
  let active_branches: HashSet<String> = branches.keys().cloned().collect();
  let lease_paths = facts.lease.clone();
  let RepoFacts {
    baseline: baseline_branch,
    baseline_commit,
    branches: listed_branches,
    conflict_tips,
    ..
  } = facts;
  let existing_tips = virtual_tips(&listed_branches, branch_prefix);
  let archived = task
    .spawn(move |git_executor, repository_path, branch_prefix, progress| {
      archive_and_clean_up_listed(
        git_executor,
        repository_path,
        branch_prefix,
        &listed_branches,
        &active_branches,
        archive_retention_days,
        progress,
      )
    })
    .await
    .map_err(|e| anyhow!("Archive task failed: {e}"))
    .flatten();
  // the subjects of the unapplied branches, which the archive step read with the notes of their tips
  let unapplied_subjects: HashMap<String, String> = archived.as_ref().map_or_default(|archived| {
    unapplied
      .iter()
      .filter_map(|branch| Some((branch.tip.clone(), archived.subject(&branch.tip)?.to_string())))
      .collect()
  });

  // Phase 2: integration detection and branch processing run concurrently, beside the update check
  let detection_permits = permits.clone();
  let config = report.config.clone();
  let detection = task.spawn(move |git_executor, repository_path, branch_prefix, progress| {
    let mut archived = archived?;
    // only the archives the metadata names change what the sync drops below
    let needed = |full_name: &str| may_archive_any(full_name, idle_stack_parents.iter().chain(&idle_parked).chain(&idle_needs), branch_prefix);
    match archive_checks {
      ArchiveChecks::All => {}
      ArchiveChecks::Needed => archived.retain(needed),
      ArchiveChecks::Deferred(deferred) => {
        let mut remaining = archived.clone();
        remaining.retain(|name| !needed(name));
        let _ = deferred.send(DeferredArchiveDetection {
          archived: remaining,
          baseline: baseline_commit.clone(),
          strategy: detection_strategy,
          retention_days: archive_retention_days,
        });
        archived.retain(needed);
      }
    }
    let reported = detect_archived_branches(
      git_executor,
      repository_path,
      branch_prefix,
      &baseline_commit,
      archived,
      detection_strategy,
      archive_retention_days,
      progress,
      &detection_permits,
    )?;
    // a branch of a companion a need names, as the last sync of the companion left it: no process without one
    let companions = read_companion_needs(git_executor, repository_path, &config, branch_prefix, &companion_needed);
    // an integrated branch stacks nothing anywhere any more, is parked nowhere, and a declared need of it is met, of
    // this repository and of a companion: the three stores in one drop
    let stacked = integrated_children(&idle_stack_parents, &reported, branch_prefix);
    let parked = integrated_children(&idle_parked, &reported, branch_prefix);
    let mut needed = integrated_children(&idle_needs, &reported, branch_prefix);
    needed.extend(companions.iter().filter(|(_, need)| **need == CompanionNeed::Integrated).map(|(name, _)| name.as_str()));
    drop_store_lines(git_executor, repository_path, &[stack_parents_drop(&stacked), parked_drop(&parked), needs_drop(&needed)]);
    anyhow::Ok(companions)
  });

  // the tips the grouped branches have now; the finished ones replace theirs
  report.tips = branches
    .keys()
    .filter_map(|name| {
      let full_name = to_final_branch_name(branch_prefix, name).ok()?;
      Some((full_name.clone(), existing_tips.get(&full_name)?.clone()))
    })
    .collect();
  // the remote statuses of the virtual branches and of the stack branches, on the commits read once
  let remote_statuses = remote_tips.map(|RemoteTips { baseline, remote }| {
    Arc::new(RemoteStatusMemo::new(
      git_executor.clone(),
      repository_path,
      object_cache.clone(),
      "origin",
      baseline.clone(),
      remote,
      CommitHomes::of_sync(&branches, &unapplied, branch_prefix, &baseline),
    ))
  });
  let stack_branches = Arc::new(stack_branches);
  let stack_builds = Arc::new(StackBuilds::new(object_cache.clone(), resolve, signing));
  // the commits of the virtual branches and the stack branches as they are, read once by the first build that needs them
  let existing_commits = first_parent_id
    .as_deref()
    .map(|base| Arc::new(ExistingCommits::new(base, existing_tips.values().chain(stack_branches.tips.values()).cloned())));
  // the stack branches are built beside the virtual branches, from the same originals and trees
  let stack_building = build_stack_branches(
    git_executor.clone(),
    repository_path.to_string(),
    Arc::clone(&stack_branches),
    Arc::clone(&stack_builds),
    tree_id_cache.clone(),
    existing_commits.clone(),
    permits.clone(),
  );
  let context_statuses = remote_statuses.clone();
  let finish_permits = permits.clone();
  // what the generated files the words merged are told with: the branch each branch is built on, the commits ahead of
  // the baseline with their branches, HEAD and the baseline
  let parents: HashMap<String, String> = stacks.iter().filter_map(|(name, stack)| Some((name.clone(), stack.effective_base.clone()?))).collect();
  let originals: HashMap<String, OriginalCommit> = report
    .branches
    .iter()
    .flat_map(|branch| {
      branch.commits.iter().map(|commit| {
        (
          commit.id.clone(),
          OriginalCommit {
            branch: branch.name.clone(),
            subject: commit.subject.clone(),
          },
        )
      })
    })
    .collect();
  let held_inputs = (report.head.clone(), report.baseline_commit.clone());
  let branch_processing = async {
    if branches.is_empty() {
      info!("No commits ahead of baseline, only checking for integrated branches");
      return Ok(ProcessedBranches::default());
    }
    let parent_commit_hash = first_parent_id.clone().ok_or_else(|| anyhow!("The oldest commit ahead of the baseline has no parent"))?;
    let context = BranchSyncContext {
      repository_path: repository_path.to_string(),
      branch_prefix: branch_prefix.to_string(),
      baseline_branch,
      total_branches: branches.len(),
      progress: progress.clone(),
      git_executor: git_executor.clone(),
      tree_id_cache,
      existing_commits,
      existing_tips,
      remote_statuses: context_statuses,
      conflict_chains: object_cache.is_enabled().then(|| ChainMemo::new(object_cache, resolve)),
      resolve,
      conflict_tips,
      ancestor_keys: ancestor_keys(&branches, &stacks),
      verify_mapping_notes,
      signing,
      owners: CommitOwners::new(&branches, |name| stacks.get(name).and_then(|stack| stack.effective_base.as_deref())),
    };
    process_branches(context, branches, branch_emails, parent_commit_hash, stacks, permits.clone()).await
  };
  let processing = async {
    let (processed, stack_results) = tokio::join!(branch_processing, stack_building);
    let processed = processed?;
    let mut not_built = processed.failed.clone();
    let branch_moved_elsewhere = !processed.moved_elsewhere.is_empty();
    not_built.extend(processed.moved_elsewhere.into_iter().map(|name| (name, BlockReason::Error)));
    // the stack branches once their members are built: the refs, the deletes and the events; then the unapplied
    // branches with their remote statuses
    let stack_updates = task
      .spawn(move |git_executor, repository_path, branch_prefix, progress| {
        let failed = processed.failed;
        let finish = StackFinish {
          git_executor,
          repository_path,
          permits: &finish_permits,
          remote_statuses: remote_statuses.as_deref(),
          failed: &failed,
        };
        let FinishedStacks {
          updates,
          moved_elsewhere,
          merges: stack_merges,
        } = finish_stack_branches(&finish, &stack_branches, stack_results);
        let regenerate = held_merges(
          git_executor,
          repository_path,
          &held_inputs,
          (&processed.merges, &parents),
          (&stack_merges, &updates),
          &originals,
        );
        for update in &updates {
          let _ = progress.send(SyncEvent::StackBranchUpdate(Box::new(update.clone())));
        }
        let _ = progress.send(SyncEvent::UnappliedBranchesFound {
          branches: unapplied_branches(&unapplied, &unapplied_subjects, branch_prefix, remote_statuses.as_deref(), &finish_permits),
        });
        // their writes to the object cache, here on the blocking pool
        drop(remote_statuses);
        drop(stack_builds);
        (updates, moved_elsewhere, regenerate)
      })
      .await
      .map_err(|e| anyhow!("Stack branch task failed: {e}"))?;
    anyhow::Ok((processed.tips, not_built, stack_updates, branch_moved_elsewhere))
  };

  // join (not try_join) so a failure on one side doesn't orphan the other
  let (processing_result, detection_result, update_check_result) = tokio::join!(processing, detection, update_check);
  let (tips, not_built, (stack_updates, stack_moved_elsewhere, regenerate), branch_moved_elsewhere) = processing_result?;
  report.not_built = not_built;
  report.regenerate = regenerate;
  report.retry = branch_moved_elsewhere || stack_moved_elsewhere;
  for (full_name, tip) in tips {
    match tip {
      Some(tip) => report.tips.insert(full_name, tip),
      None => report.tips.remove(&full_name),
    };
  }
  report.stack_branches = stack_updates;
  report.copies = copies.lock().map_or_default(|copies| copies.clone());
  update_check_result.map_err(|e| anyhow!("Update check task failed: {e}"))??;
  report.companion_needs = detection_result.map_err(|e| anyhow!("Integration detection task failed: {e}"))??;
  // the worktree was synced: a session of the app opened later, or one that hears the stamp of `brd`, syncs of itself;
  // only while the lease of its slot holds (`SyncOptions::lease`). On the blocking pool: the mark waits for the lock of
  // the lease, which another process may hold, and a worker of the runtime waits for nothing
  let prefix = branch_prefix.to_owned();
  tokio::task::spawn_blocking(in_current_span(move || mark_synced(&lease, &lease_paths, &prefix)))
    .await
    .map_err(|e| anyhow!("The mark of the sync failed: {e}"))?;
  Ok(report)
}

/// Branch -> its tip and the generated files the words merged in its own copies (`ProcessedBranches::merges`)
type BranchMerges = HashMap<String, (String, Vec<CopyMerge>)>;

/// Of each stack branch at its build, the index of its update, its tip and its merges (`FinishedStacks::merges`)
type StackMerges = [(usize, String, Vec<CopyMerge>)];

/// The generated files the words merged that the tips of the sync still hold (`regenerate`): of each built branch with
/// the merges of the built branches it is built on (`parents`), the root first, and of each stack branch at its build.
/// A failure leaves them out with a warning, as a remote status that cannot be computed
fn held_merges(
  git_executor: &GitCommandExecutor,
  repository_path: &str,
  (head, baseline): &(String, String),
  (branches, parents): (&BranchMerges, &HashMap<String, String>),
  (stacks, updates): (&StackMerges, &[StackBranchUpdate]),
  originals: &HashMap<String, OriginalCommit>,
) -> RegenerateFacts {
  let mut keys: Vec<(bool, String)> = Vec::new();
  let mut tips: Vec<HeldTip> = Vec::new();
  let mut names: Vec<&String> = branches.keys().collect();
  names.sort();
  for name in names {
    let (tip, _) = &branches[name];
    let chain = chain_of(name, parents);
    let merges: Vec<CopyMerge> = chain
      .iter()
      .filter_map(|member| branches.get(member))
      .flat_map(|(_, merges)| merges.iter().cloned())
      .collect();
    keys.push((false, name.clone()));
    tips.push(HeldTip {
      tip: tip.clone(),
      merges,
      members: chain.into_iter().collect(),
    });
  }
  for (index, tip, merges) in stacks {
    let Some(update) = updates.get(*index) else { continue };
    keys.push((true, update.root.clone()));
    tips.push(HeldTip {
      tip: tip.clone(),
      merges: merges.clone(),
      members: update.members.iter().cloned().collect(),
    });
  }
  let files = match regenerate_files(git_executor, repository_path, head, baseline, &tips, originals) {
    Ok(files) => files,
    Err(e) => {
      warn!(error = ?e, "cannot tell the generated files the words merged that the tips hold");
      return RegenerateFacts::default();
    }
  };
  let mut facts = RegenerateFacts::default();
  for ((stack, key), files) in keys.into_iter().zip(files) {
    if files.is_empty() {
      continue;
    }
    if stack {
      facts.stacks.insert(key, files);
    } else {
      facts.branches.insert(key, files);
    }
  }
  facts
}

/// What every blocking task of a sync works with, each task with its own copy
#[derive(Clone)]
struct SyncTask<P> {
  git_executor: GitCommandExecutor,
  repository_path: String,
  branch_prefix: String,
  progress: P,
}

impl<P: ProgressReporter + Clone + 'static> SyncTask<P> {
  /// Runs `task` on the blocking pool with the executor, the repository path, the branch prefix and the reporter
  fn spawn<T: Send + 'static>(&self, task: impl FnOnce(&GitCommandExecutor, &str, &str, &P) -> T + Send + 'static) -> tokio::task::JoinHandle<T> {
    let Self {
      git_executor,
      repository_path,
      branch_prefix,
      progress,
    } = self.clone();
    tokio::task::spawn_blocking(in_current_span(move || task(&git_executor, &repository_path, &branch_prefix, &progress)))
  }
}

/// `cache` with the trees the commit list read: the parent of a commit ahead of the baseline is another such commit, so
/// checking a mapping note's source asks git for no tree
pub fn seeded_tree_cache<'a>(cache: TreeIdCache, commits: impl Iterator<Item = &'a Commit>) -> TreeIdCache {
  for commit in commits {
    if !commit.tree_id.is_empty() {
      cache.insert(&commit.id, &commit.tree_id);
    }
  }
  cache
}

/// The unapplied branches as the sync reports them, with the subjects of their tips (`subjects`, tip -> subject): the
/// remote status, on the commits read once, of each one whose remote branch exists (a plain push of it); `None` for the
/// others, which cost no process. The statuses are computed side by side, in the slots of the sync
fn unapplied_branches(
  unapplied: &[ListedBranch],
  subjects: &HashMap<String, String>,
  branch_prefix: &str,
  statuses: Option<&RemoteStatusMemo>,
  permits: &ProcessPermits,
) -> Vec<UnappliedBranchInfo> {
  permits
    .map(unapplied, |listed| {
      let branch = strip_branch_namespace(&listed.name, branch_prefix, BranchKind::Unapplied)?;
      let remote = statuses.filter(|statuses| statuses.has_remote(&listed.name)).and_then(|statuses| {
        statuses
          .status_in_slot(permits, &listed.name, &listed.tip, None)
          .inspect_err(|e| warn!(branch = %listed.name, error = %format!("{e:#}"), "cannot compute the remote status of the unapplied branch"))
          .ok()
      });
      Some(UnappliedBranchInfo {
        name: listed.name.clone(),
        branch: branch.to_string(),
        tip: listed.tip.clone(),
        subject: subjects.get(&listed.tip).cloned().unwrap_or_default(),
        checked_out: listed.checked_out,
        remote,
      })
    })
    .into_iter()
    .flatten()
    .collect()
}

/// Full name -> tip of the virtual branches among `branches`
fn virtual_tips(branches: &[ListedBranch], branch_prefix: &str) -> HashMap<String, String> {
  branches
    .iter()
    .filter(|branch| strip_branch_namespace(&branch.name, branch_prefix, BranchKind::Virtual).is_some())
    .map(|branch| (branch.name.clone(), branch.tip.clone()))
    .collect()
}

/// Check the update of the checked out branch onto the baseline (`known`, as the sync read it; `None` for a local
/// baseline), record what landed since the previous sync while `lease` holds and send `BaselineStatus`. A failed check
/// is logged and reported in the event, it never fails the sync; only a failure to send the event does.
fn send_baseline_status(
  git_executor: &GitCommandExecutor,
  repository_path: &str,
  baseline_branch: String,
  known: Option<&KnownBaseline>,
  inputs: CheckInputs<'_>,
  lease: &LeaseGuard,
  progress: &dyn ProgressReporter,
) -> Result<()> {
  let grouping = inputs.grouping;
  let start = std::time::Instant::now();
  let result = known.map(|known| check_known_baseline_update(git_executor, repository_path, known, inputs)).transpose();
  info!(elapsed_ms = start.elapsed().as_millis(), ok = result.is_ok(), "update check done");
  let (baseline_check, check_error) = match result {
    Ok(baseline_check) => (baseline_check, None),
    Err(e) => {
      warn!(error = %format!("{e:#}"), "update check failed");
      (None, Some(format!("{e:#}")))
    }
  };
  let landed = match (&baseline_check, known) {
    (Some(BaselineCheck { check, .. }), Some(known)) => record_sync(git_executor, repository_path, &known.lease, check, grouping, lease).unwrap_or_else(|e| {
      warn!(error = %format!("{e:#}"), "can't record the landed commits");
      Vec::new()
    }),
    _ => Vec::new(),
  };
  let (update, landing) = baseline_check.map_or((None, Vec::new()), |BaselineCheck { check, landing }| (Some(Box::new(check)), landing));
  progress.send(SyncEvent::BaselineStatus {
    baseline_branch,
    update,
    check_error,
    landing,
    landed,
  })
}

#[cfg(test)]
#[path = "stack_sync_test.rs"]
mod stack_sync_test;
