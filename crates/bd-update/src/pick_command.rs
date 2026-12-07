//! `brd pick` and `brd undo pick:…`: the commits of another worktree landed on the branch checked out here, without
//! `git cherry-pick` (openspec/specs/cli/pick/spec.md). The core (`update_core::pick`) takes the repository lock, which every
//! worktree shares, replays the commits in memory, and moves the branch (and, with --follow, the source worktree)
//! through the guarded working-tree update; a conflict or local changes in the way change nothing. A pick that writes is
//! recorded in the operations registry of the repository first (`Intent::Pick`, of `--remote` the rewrite `PickRemote`,
//! `bd_core::operation_record`). With `[commit] check` of `.branchdeck.toml` of the target, the core checks the
//! message of each picked commit by the commit rules (`commit_rules`) and refuses a STRICT one (`message_format`). Each
//! step goes to stderr as it starts, with the time since the pick began (`bd_core::progress`), and the pick waits for
//! the repository lock while its holder lives, up to `--lock-wait`

use crate::update_command::{core_error, uncommitted_overlap, undo_core_error};
use bd_core::bd_command::{CLI_NAME, shell_word};
use bd_core::context::{Environment, RepoContext};
use bd_core::error::{CONFLICT_EXIT, CliError, MessageFormatOutput, MessageSeverity, MessageVerdictOutput, NextStep};
use bd_core::operation_record::{asked_on, recorded};
use bd_core::output::{SchemaVersion, ShortIds};
use bd_core::progress::{CommandSteps, StepOutput, lock_wait_of};
use bd_core::suggest_plan::SuggestPlan;
use bd_core::sync_command::sync;
use bd_core::text_input::{message_reason_text, reason_text};
use commit_rules::{Severity, load_rules, read_commit_check};
use domain_types::branch_names::to_final_branch_name;
use domain_types::error::ErrorCode;
use domain_types::operation::Intent;
use domain_types::rewrite::RewriteIntent;
use git_executor::git_command_executor::GitCommandExecutor;
use git_ops::pick::{FollowState, PickRefusal, PickState, PresentBy};
use git_ops::revs::{RepositoryDirs, current_branch, short_id};
use history_rewrite::repository_lock::{LockWait, RewriteOptions};
use lease_pool::check_record::{CheckState, NAMED_PATHS, TreeCheck, check_tree, newest_repository_record};
use lease_pool::lease_clean::{PickCheck, read_pick_check};
use schemars::JsonSchema;
use serde::Serialize;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use sync_utils::timestamp::format_utc_timestamp;
use update_core::pick::{
  BaselineParentRefused, DependencyFix, GroupedBy, MessageFormatRefused, MessageGate, MessageVerdict, PickDependency, PickFrom, PickParams, PickResult, PickStep, PickUndoToken,
  RemotePick, UncheckedTreeRefused, UndonePick, pick_core, undo_pick_core,
};

#[derive(Debug, Default, clap::Args)]
pub struct PickArgs {
  /// A directory of the worktree whose commits land here: those its HEAD has that this branch lacks
  #[arg(long, value_name = "DIR", conflicts_with_all = ["revisions", "remote"], required_unless_present_any = ["revisions", "remote"])]
  pub from: Option<PathBuf>,
  /// One commit, `<rev>`, or a range, `<a>..<b>`, instead of --from
  #[arg(value_name = "REVISIONS", conflicts_with = "remote")]
  pub revisions: Option<String>,
  /// The virtual branch whose remote branch has commits it lacks (someone else pushed to it): brd fetches it and picks
  /// those commits here, with the branch's `(name)` prefix on the ones that group elsewhere
  #[arg(long, value_name = "BRANCH")]
  pub remote: Option<String>,
  /// With --remote: pick only if the fetched remote branch is at this commit, the one the user saw
  #[arg(long, value_name = "ID", requires = "remote")]
  pub expect_remote: Option<String>,
  /// Move the worktree of --from onto the new tip too, its files following; its local changes on other paths stay
  #[arg(long, requires = "from")]
  pub follow: bool,
  /// Pick only if HEAD is still this commit
  #[arg(long, value_name = "ID")]
  pub expect_head: Option<String>,
  /// Print what the pick would do, and for --from whether a green build or test recorded the tree (`check`); nothing is
  /// written but git objects
  #[arg(long)]
  pub dry_run: bool,
  /// Land a tree that no green build or test recorded, where `.branchdeck.toml` sets `pick_requires_check`: say why,
  /// the output repeats it (`unchecked`). Only once the user agreed or the change cannot break a build (docs only)
  #[arg(long, value_name = "REASON", alias = "unchecked", value_parser = reason_text, conflicts_with = "remote")]
  pub allow_unchecked: Option<String>,
  /// Land commits whose message the commit rules of `[commit] check` of `.branchdeck.toml` reject as STRICT: say why,
  /// the output repeats it (`message_format_allowed`). Only once the user agreed, or when brd and the rules disagree
  #[arg(long, value_name = "REASON", value_parser = message_reason_text, conflicts_with = "remote")]
  pub allow_message_format: Option<String>,
  /// How long the pick waits in all for the repository lock while another process holds it (540 by default, below
  /// the 600 s of a Bash call): stderr names the holder at once and every 10 s; past it the answer is `locked`
  #[arg(long, value_name = "SECS")]
  pub lock_wait: Option<u64>,
}

/// `brd pick`
#[derive(Debug, Serialize, JsonSchema)]
pub struct PickOutput {
  pub schema: SchemaVersion,
  pub repository: String,
  pub prefix: String,
  /// The checked out branch the commits land on
  pub branch: String,
  /// `picked` (with --dry-run: the commits would be picked), `up_to_date` (the branch has every commit already), or
  /// `conflict` (exit 1: a commit does not apply; nothing was changed)
  pub state: PickOutcome,
  pub dry_run: bool,
  /// The worktree of --from, its top level; omitted for revisions
  #[serde(skip_serializing_if = "Option::is_none")]
  pub source_worktree: Option<String>,
  /// The commit the range starts after: the fork point of the worktree from the branch, or `<a>` of `<a>..<b>`
  pub base: String,
  /// HEAD before the pick
  pub previous_head: String,
  /// HEAD afterwards (with --dry-run: would be); `previous_head` when nothing moves
  pub new_head: String,
  /// The commits replayed onto the branch, oldest first
  pub picked: Vec<PickedOutput>,
  /// The commits whose change the branch has already: left out, never an empty commit; with `conflict` only those left
  /// out by their patch id
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub already_present: Vec<PresentOutput>,
  /// Picked commits whose prefix names a branch that is not built on the branches they need (their hunks change what
  /// commits of those branches wrote): that branch can't sync. Also with --dry-run, to fix the prefix before the pick
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub dependencies: Vec<DependencyOutput>,
  /// Branch -> its parent now: a `(parent/leaf)` prefix of a picked commit stacked a branch the branch had already, a
  /// root or on another parent before
  #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
  pub reparented: BTreeMap<String, String>,
  /// With --follow: how the worktree of --from followed
  #[serde(skip_serializing_if = "Option::is_none")]
  pub followed: Option<FollowedOutput>,
  /// With `conflict`: the first commit that does not apply, and what to do
  #[serde(skip_serializing_if = "Option::is_none")]
  pub conflict: Option<PickConflictOutput>,
  /// Whether a green build or test recorded the tree of HEAD of the worktree of --from (`bd-checks.jsonl` of its git
  /// dir): with --dry-run, and with `pick_requires_check` of `.branchdeck.toml`, which refuses a pick that lands a
  /// commit without one (`unchecked_tree`); a pick that lands nothing only follows
  #[serde(skip_serializing_if = "Option::is_none")]
  pub check: Option<TreeCheckOutput>,
  /// `--allow-unchecked <reason>` of a pick that landed commits: the reason they landed without a check; stderr names
  /// it once. Omitted for a dry run, a conflict and a pick that landed nothing
  #[serde(skip_serializing_if = "Option::is_none")]
  pub unchecked: Option<String>,
  /// The picked commits whose message the commit rules of `[commit] check` reject but that land (with --dry-run: would
  /// land or refuse): `warning` ones, and `strict` ones of --dry-run or of --allow-message-format
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub message_warnings: Vec<MessageVerdictOutput>,
  /// `--allow-message-format <reason>`: why the STRICT ones land as they are
  #[serde(skip_serializing_if = "Option::is_none")]
  pub message_format_allowed: Option<String>,
  /// Why the commit rules of `[commit] check` were not checked: `.patronus/config.yaml` is missing, has no
  /// `commitMessageFormat`, does not parse, or has a rule that does not compile. Patronus still checks the push
  #[serde(skip_serializing_if = "Option::is_none")]
  pub message_check_skipped: Option<String>,
  /// `pick:<previous_head>..<new_head>` with full ids, `+follow:<worktree>:<previous>..<new>` when the worktree moved:
  /// `brd undo` moves both back; omitted when nothing moved
  #[serde(skip_serializing_if = "Option::is_none")]
  pub undo_token: Option<String>,
  /// Each step as stderr printed it, with when it started (`at_ms`, since the pick began): the checks, the wait for
  /// the repository lock with its holder, the moves, the read of the landing; of `brd lease pick` also the update of
  /// the lease after a conflict and the pick after it
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub steps: Vec<StepOutput>,
  /// The newest commit of the range, a full id: the HEAD of the worktree of --from as the pick read it, or `<b>`
  #[serde(skip)]
  pub source_head: String,
  /// The commits of the range that the pick landed or found on the branch, full ids: every commit of it for a pick that
  /// wrote (`picked` and `up_to_date`), none for a conflict and a dry run. `brd lease pick --return` takes them as landed
  #[serde(skip)]
  pub landed_range: Vec<String>,
}

impl PickOutput {
  /// 1 for a conflict, else 0
  pub const fn exit_code(&self) -> i32 {
    if self.conflict.is_some() { CONFLICT_EXIT } else { 0 }
  }
}

/// The check of the tree of HEAD of the worktree the commits come from: a lease, or the worktree of `brd pick --from`
#[derive(Debug, Serialize, JsonSchema)]
pub struct TreeCheckOutput {
  /// `ok`: a green build or test recorded this tree; `carried_over`: no record names this tree, but the newest one, its
  /// tree merged onto the base of HEAD on the branch the commits land on, is this tree, a clean update of what it
  /// checked; `stale`: records exist, none of this tree, and the newest does not carry over; `missing`: no record
  pub state: TreeCheckState,
  pub tree: String,
  pub head: String,
  /// `carried_over`: the commits of the branch the commits land on between the base the record was built on and the
  /// base of HEAD, which no check saw
  #[serde(skip_serializing_if = "Option::is_none")]
  pub untested_master_commits: Option<u64>,
  /// `ok`: the newest record of the tree; `carried_over`, `stale`: the newest record
  #[serde(skip_serializing_if = "Option::is_none")]
  pub record: Option<CheckRecordOutput>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TreeCheckState {
  Ok,
  CarriedOver,
  Stale,
  Missing,
}

/// A green run that a check tool recorded
#[derive(Debug, Serialize, JsonSchema)]
pub struct CheckRecordOutput {
  pub tree: String,
  /// The run as a command line: `bt build //plugins/editor/...`
  pub command: String,
  /// When the run ended, ms since the epoch
  pub at: u64,
  /// `stale`: how many files differ between this tree and the tree of HEAD; omitted when git knows this tree no longer
  #[serde(skip_serializing_if = "Option::is_none")]
  pub changed_files: Option<usize>,
  /// `stale`: the first 10 of those files, which no check saw as they are in HEAD
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub changed_paths: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PickOutcome {
  Picked,
  UpToDate,
  Conflict,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FollowedState {
  Moved,
  AtTip,
  WouldMove,
  HeadMoved,
  Blocked,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct PickedOutput {
  /// The commit in the source
  pub commit: String,
  /// Its copy on the branch
  pub new_id: String,
  pub subject: String,
  /// The branch Branch Deck groups the copy into; `null` for an unassigned commit
  pub group: Option<String>,
  /// What decides `group`
  pub grouped_by: GroupedByOutput,
}

/// What groups a picked commit on the branch
#[derive(Debug, Clone, Copy, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum GroupedByOutput {
  /// Its `(name)` prefix
  Prefix,
  /// The issue group of its issue key
  IssueGroup,
  /// Its issue key
  Issue,
  /// Nothing: a subject without a prefix or an issue key. Write the `(branch)` prefix when you commit
  None,
}

impl From<GroupedBy> for GroupedByOutput {
  fn from(grouped_by: GroupedBy) -> Self {
    match grouped_by {
      GroupedBy::Prefix => Self::Prefix,
      GroupedBy::IssueGroup => Self::IssueGroup,
      GroupedBy::Issue => Self::Issue,
      GroupedBy::None => Self::None,
    }
  }
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct PresentOutput {
  pub commit: String,
  pub subject: String,
  /// The branch's commit with the same patch; `null` when the branch has the change in another form
  pub on: Option<String>,
  /// `patch_id`: a commit of the branch has its patch id, so it was left out before the replay; `empty`: the replay
  /// dropped it as empty, the branch has the change in another form
  pub by: PresentByOutput,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PresentByOutput {
  PatchId,
  Empty,
}

impl From<PresentBy> for PresentByOutput {
  fn from(by: PresentBy) -> Self {
    match by {
      PresentBy::PatchId => Self::PatchId,
      PresentBy::Empty => Self::Empty,
    }
  }
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct DependencyOutput {
  /// The copy on the branch (with --dry-run: the one the pick writes)
  pub commit: String,
  pub subject: String,
  /// The branch its prefix names
  pub prefix_branch: String,
  /// The branches it needs that `prefix_branch` is not built on
  pub depends_on: Vec<String>,
  /// The plan for `brd group --plan`: the commit moves into the branch of the stack that holds all of them. The plans
  /// of several commits go into one `brd group`, their `branches` merged: a rewrite gives the commits new ids
  #[serde(skip_serializing_if = "Option::is_none")]
  pub plan: Option<SuggestPlan>,
  /// The commit needs its own branch too: `brd restack <prefix_branch> <parent>` stacks the branch on one that holds
  /// all of them and its parent
  #[serde(skip_serializing_if = "Option::is_none")]
  pub restack: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct FollowedOutput {
  /// The worktree, its top level
  pub worktree: String,
  pub previous_head: String,
  pub new_head: String,
  /// `moved`, `at_tip` (it was at the new tip already), `would_move` (--dry-run), or, after the branch moved:
  /// `head_moved` (its HEAD moved or switched since the check) or `blocked` (its files could not follow). The same
  /// `brd pick` again moves only the worktree then
  pub state: FollowedState,
  /// Why it did not move
  #[serde(skip_serializing_if = "Option::is_none")]
  pub message: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct PickConflictOutput {
  pub commit: String,
  pub subject: String,
  /// The commits before it, which apply
  pub clean: Vec<String>,
  /// The files it conflicts on
  pub files: Vec<String>,
  /// How many files `files` leaves out
  #[serde(default, skip_serializing_if = "bd_core::sync_command::is_zero")]
  pub files_omitted: u32,
  /// What to do: the conflict is resolved in the source, on top of the branch
  pub next: String,
}

/// `brd pick`, each step on stderr as it starts
pub fn pick(context: &RepoContext, args: &PickArgs, environment: &Environment) -> Result<PickOutput, CliError> {
  let steps = CommandSteps::new("brd pick", lock_wait_of(args.lock_wait), context.lock_timeout);
  pick_reporting(context, args, environment, &steps)
}

/// `brd pick` whose steps go to `steps`, which also bounds its wait for the repository lock; the answer lists them
pub fn pick_reporting(context: &RepoContext, args: &PickArgs, environment: &Environment, steps: &CommandSteps<'_>) -> Result<PickOutput, CliError> {
  let mut output = pick_into(context, args, environment, None, steps)?;
  output.steps = steps.take();
  Ok(output)
}

/// Where `brd lease pick` lands a lease's commits: the branch the lease was cut from, and the command that picks again
#[derive(Debug, Clone)]
pub struct HomePick {
  /// The branch the target must have checked out, else `home_branch_switched`
  pub branch: String,
  /// `brd -C <lease>`: the brd of the lease, which the `next` of a conflict runs `update --continue` and `lease pick`
  /// with. `RepoContext::bd` names the home checkout, where neither belongs
  pub lease_bd: String,
  /// The check of the lease's tree that `brd lease pick` made already, after the update of a conflict: the gate reads
  /// it instead of asking git again
  pub check: Option<TreeCheck>,
  /// The directories of the lease as `brd lease` read them: no step of the pick on the lease reads them again
  pub dirs: Option<RepositoryDirs>,
}

/// What the gate of `pick_requires_check` let through: the check it made, the HEAD the source must still have under
/// the lock, the one whose tree the check read, and whether that tree has no green check, so the pick may only follow
#[derive(Debug, Default)]
struct Gate {
  check: Option<TreeCheck>,
  expect_source_head: Option<String>,
  land_nothing: bool,
}

/// `pick_requires_check` and `check_carries_over` of `.branchdeck.toml` in `checkout`, the checkout the commits land
/// in: the file of the branch they land on. A file that does not parse is `invalid_arguments`
///
/// # Errors
/// `invalid_arguments` when the file does not parse
pub fn pick_check(checkout: &str) -> Result<PickCheck, CliError> {
  read_pick_check(Path::new(checkout)).map_err(|error| CliError::new(ErrorCode::InvalidArguments, format!("{error:#}")))
}

/// Whether a green build or test recorded the tree of HEAD of the worktree of `dir`: one `rev-parse`; for a stale tree
/// whether the newest record carries over a clean update onto the branch `carry_onto` names (asked only then, `None`
/// to carry nothing), else one `diff-tree` (`lease_pool::check_record::check_tree`)
///
/// # Errors
/// When git cannot read HEAD of the worktree
pub fn tree_check(git: &GitCommandExecutor, dir: &str, carry_onto: impl FnOnce() -> anyhow::Result<Option<String>>) -> Result<TreeCheck, CliError> {
  check_tree(git, dir, carry_onto).map_err(CliError::from)
}

/// The ref of `branch`, a local branch, as a worktree of the repository reads it
#[must_use]
pub fn branch_ref(branch: &str) -> String {
  format!("refs/heads/{branch}")
}

/// The gate of `pick_requires_check` (openspec/specs/cli/pick/spec.md): a pick from a worktree lands only a tree that a green
/// build or test recorded, or that a record carries over by a clean update onto the branch the commits land on (unless
/// `check_carries_over = false`), unless `--allow-unchecked` says why; a pick of revisions names no worktree whose records bd
/// could read, so it needs the reason too. `--remote` passes: the commits someone else pushed, which the user saw. A
/// worktree tree without a green record goes on with `land_nothing`: a pick that lands nothing only follows, and the
/// check of the core refuses one that lands a commit, which `picked` words as `unchecked_tree`
fn gate(context: &RepoContext, from: &PickFrom, args: &PickArgs, home: Option<&HomePick>) -> Result<Gate, CliError> {
  if matches!(from, PickFrom::Remote(_)) {
    return Ok(Gate::default());
  }
  let settings = pick_check(&context.repository)?;
  let gated = args.allow_unchecked.is_none() && settings.required;
  match from {
    PickFrom::Worktree(dir) if gated || args.dry_run => {
      let check = match home.and_then(|home| home.check.clone()) {
        Some(check) => check,
        // the branch the commits land on: the home branch of a lease, else the branch checked out in the target
        None => tree_check(&context.git, dir, || match home {
          _ if !settings.carries_over => Ok(None),
          Some(home) => Ok(Some(branch_ref(&home.branch))),
          None => Ok(current_branch(&context.git, &context.repository)?.as_deref().map(branch_ref)),
        })?,
      };
      Ok(Gate {
        expect_source_head: gated.then(|| check.head.clone()),
        land_nothing: gated && !args.dry_run && !check.state.passes(),
        check: Some(check),
      })
    }
    PickFrom::Revisions(revisions) if gated && !args.dry_run => Err(CliError::new(
      ErrorCode::UncheckedTree,
      format!(
        "brd pick: `.branchdeck.toml` sets `pick_requires_check`, and the revisions {revisions} name no worktree whose green build or test brd could \
         read. Pick them from the worktree that built them (`{bd} pick --from <worktree> --follow`), or land them without a check: `{bd} pick \
         {revisions} --allow-unchecked '<reason>'`.",
        bd = context.bd,
        revisions = shell_word(revisions),
      ),
    )),
    _ => Ok(Gate::default()),
  }
}

/// `unchecked_tree`: the pick from the worktree of `dir` lands nothing, as no green build or test recorded its tree; the
/// message names the command of the path the agent took, `brd lease pick` in a lease, else `brd pick --from`. With a
/// record of the worktree, `next_steps` runs its check again in `dir`, then the pick; without one, the message names the
/// newest record of another worktree of the repository, the check tool that records a run
fn unchecked_tree(context: &RepoContext, dir: &str, check: &TreeCheck, args: &PickArgs, lease: bool) -> CliError {
  let (command, again) = if lease {
    ("brd lease pick", format!("{} lease pick", context.bd_in(dir)))
  } else {
    let follow = if args.follow { " --follow" } else { "" };
    ("brd pick", format!("{} pick --from {}{follow}", context.bd, shell_word(dir)))
  };
  let mut message = format!(
    "{command}: no green build or test ran on the tree of {dir} (tree {}, HEAD {}).",
    short_id(&check.tree),
    short_id(&check.head)
  );
  if let Some(record) = &check.record {
    let at = format_utc_timestamp(u32::try_from(record.at / 1000).unwrap_or(0));
    let _ = write!(message, " The last check ran on tree {} at {at} (`{}`)", short_id(&record.tree), record.describe());
    match check.changed_paths.as_deref() {
      Some(paths) => {
        let count = paths.len();
        let named = paths.iter().take(NAMED_PATHS).map(String::as_str).collect::<Vec<_>>().join(", ");
        let more = count.saturating_sub(NAMED_PATHS);
        let more = if more == 0 { String::new() } else { format!(" and {more} more") };
        let files = if count == 1 { "file" } else { "files" };
        let _ = write!(message, ", and {count} {files} changed since, which no check saw as they are in HEAD: {named}{more}.");
      }
      None => message.push('.'),
    }
  } else if let Some(other) = newest_repository_record(&context.git_common_dir) {
    let _ = write!(
      message,
      " No check ran in this worktree; the last green run of the check tool in another worktree of this repository was `{}`: run that tool on what this change touches.",
      other.describe()
    );
  }
  let _ = write!(
    message,
    " Run the build and the tests on this tree, then `{again}` again. To land without a check: `{again} --allow-unchecked '<reason>'`."
  );
  let mut error = CliError::new(ErrorCode::UncheckedTree, message);
  if let Some(record) = &check.record {
    let words = [&record.tool, &record.command]
      .into_iter()
      .filter(|word| !word.is_empty())
      .chain(&record.patterns)
      .map(|word| shell_word(word))
      .chain(record.host.iter().flat_map(|host| ["--host".to_string(), shell_word(host)]))
      .collect::<Vec<_>>()
      .join(" ");
    error.push_next_step(NextStep::new(format!("cd {} && {words}", shell_word(dir)), false));
    error.push_next_step(NextStep::new(again, false));
  }
  error
}

/// The check of a worktree's tree as `brd pick` and `brd lease pick` print it
#[must_use]
pub fn tree_check_output(check: &TreeCheck) -> TreeCheckOutput {
  TreeCheckOutput {
    state: match check.state {
      CheckState::Ok => TreeCheckState::Ok,
      CheckState::CarriedOver => TreeCheckState::CarriedOver,
      CheckState::Stale => TreeCheckState::Stale,
      CheckState::Missing => TreeCheckState::Missing,
    },
    tree: check.tree.clone(),
    head: check.head.clone(),
    untested_master_commits: check.untested_commits,
    record: check.record.as_ref().map(|record| CheckRecordOutput {
      tree: record.tree.clone(),
      command: record.describe(),
      at: record.at,
      changed_files: check.changed_paths.as_ref().map(Vec::len),
      changed_paths: check.changed_paths.iter().flatten().take(NAMED_PATHS).cloned().collect(),
    }),
  }
}

/// `brd pick`, or with `home` the pick of `brd lease pick` (`args.from` the lease, `args.follow` set): its steps told
/// to `steps`, which waits for the repository lock while its holder lives, up to its bound; the caller takes them for
/// the answer
pub fn pick_into(context: &RepoContext, args: &PickArgs, environment: &Environment, home: Option<&HomePick>, steps: &CommandSteps<'_>) -> Result<PickOutput, CliError> {
  let intent = match (&args.from, &args.revisions, &args.remote) {
    _ if args.dry_run => None,
    (Some(dir), _, _) => Some(Intent::Pick {
      source: environment.cwd.join(dir).to_string_lossy().into_owned(),
    }),
    (None, Some(revisions), _) => Some(Intent::Pick { source: revisions.clone() }),
    (None, None, Some(branch)) => Some(Intent::Rewrite(Box::new(RewriteIntent::PickRemote {
      branch_name: branch.clone(),
      parent_branch: None,
      my_email: None,
      expected_remote: args.expect_remote.clone(),
      witness: asked_on(args.expect_head.as_deref()),
    }))),
    (None, None, None) => None,
  };
  match intent {
    Some(intent) => recorded(context, &intent, || picked(context, args, environment, home, steps)),
    None => picked(context, args, environment, home, steps),
  }
}

/// `pick_into`, recorded unless a dry run
fn picked(context: &RepoContext, args: &PickArgs, environment: &Environment, home: Option<&HomePick>, steps: &CommandSteps<'_>) -> Result<PickOutput, CliError> {
  let from = match (&args.from, &args.revisions, &args.remote) {
    (Some(dir), _, _) => PickFrom::Worktree(environment.cwd.join(dir).to_string_lossy().into_owned()),
    (None, Some(revisions), _) => PickFrom::Revisions(revisions.clone()),
    (None, None, Some(branch)) => PickFrom::Remote(remote_pick(context, branch, args.expect_remote.clone())?),
    (None, None, None) => {
      return Err(CliError::new(
        ErrorCode::InvalidArguments,
        "Name the commits: --from <worktree dir>, <rev>, <a>..<b> or --remote <branch>",
      ));
    }
  };
  let gate = gate(context, &from, args, home)?;
  let (messages, message_check_skipped) = message_gate(context, &from, args)?;
  let params = PickParams {
    repository_path: context.repository.clone(),
    from,
    follow: args.follow,
    dry_run: args.dry_run,
    expect_branch: home.map(|home| home.branch.clone()),
    expect_source_head: gate.expect_source_head,
    messages,
    land_nothing: gate.land_nothing,
    source_dirs: home.and_then(|home| home.dirs.clone()),
  };
  let options = RewriteOptions {
    expect_head: args.expect_head.clone(),
    lock_wait: LockWait::WhileHeld(steps),
    held_lock: None,
  };
  let progress = |step: &PickStep<'_>| steps.tell(step);
  let result = pick_core(&context.git, &params, &options, &context.cache(), context.file_diffs(), &progress).map_err(|error| {
    if error.is::<UncheckedTreeRefused>()
      && let (PickFrom::Worktree(dir), Some(check)) = (&params.from, &gate.check)
    {
      unchecked_tree(context, dir, check, args, home.is_some())
    } else if let Some(refused) = error.downcast_ref::<MessageFormatRefused>() {
      message_format(context, &params.from, refused, home)
    } else if let Some(refused) = error.downcast_ref::<BaselineParentRefused>() {
      baseline_parent(context, &params.from, refused)
    } else {
      steps.bounded(pick_error(error))
    }
  })?;
  let mut output = output(context, &result, args.dry_run, home)?;
  output.check = gate.check.as_ref().map(tree_check_output);
  // said once, by the pick that landed: a conflict or a refusal lands nothing, and the pick of `brd lease pick` after
  // the update of its conflict is the one that lands
  if let Some(reason) = &args.allow_unchecked
    && !args.dry_run
    && output.state == PickOutcome::Picked
  {
    let command = if home.is_some() { "brd lease pick" } else { "brd pick" };
    let _ = writeln!(std::io::stderr().lock(), "{command}: the tree lands without a check: {reason}");
    output.unchecked = Some(reason.clone());
  }
  output.message_format_allowed = args
    .allow_message_format
    .clone()
    .filter(|_| result.messages.iter().any(|verdict| verdict.severity == Severity::Strict));
  output.message_check_skipped = message_check_skipped;
  Ok(output)
}

/// The commit rules of `[commit] check` of `.branchdeck.toml` in the target checkout, the file of the branch the
/// commits land on (as `pick_requires_check`), and why they are not checked when its `.patronus/config.yaml` gives
/// none: that content fails open, Patronus checks the push anyway. `--remote` picks the commits someone else pushed,
/// which no gate checks. A `.branchdeck.toml` that does not parse or a bad `[commit]` is `invalid_arguments`
fn message_gate(context: &RepoContext, from: &PickFrom, args: &PickArgs) -> Result<(Option<MessageGate>, Option<String>), CliError> {
  if matches!(from, PickFrom::Remote(_)) {
    return Ok((None, None));
  }
  let checkout = Path::new(&context.repository);
  let Some(check) = read_commit_check(checkout).map_err(|error| CliError::new(ErrorCode::InvalidArguments, format!("{error:#}")))? else {
    return Ok((None, None));
  };
  match load_rules(checkout, &check) {
    Ok(rules) => Ok((
      Some(MessageGate {
        rules,
        refuse: args.allow_message_format.is_none(),
      }),
      None,
    )),
    Err(skipped) => {
      let _ = writeln!(std::io::stderr().lock(), "brd pick: the commit rules are not checked: {skipped}");
      Ok((None, Some(skipped)))
    }
  }
}

/// A verdict as the output names it, by the short id of its commit
fn verdict_output(verdict: &MessageVerdict, short: &ShortIds) -> MessageVerdictOutput {
  MessageVerdictOutput {
    commit: short.get(&verdict.commit).to_string(),
    subject: verdict.subject.clone(),
    severity: if verdict.severity == Severity::Strict {
      MessageSeverity::Strict
    } else {
      MessageSeverity::Warning
    },
  }
}

/// `message_format`: the commit rules reject the message of a picked commit as STRICT, nothing landed. The message names
/// the reword of each such commit where it was made: in the lease (`brd -C <lease> reword`), in the worktree of --from,
/// or, for revisions, where they live; then the pick again, and `--allow-message-format` to land them as they are
fn message_format(context: &RepoContext, from: &PickFrom, refused: &MessageFormatRefused, home: Option<&HomePick>) -> CliError {
  let short = context.short_ids(refused.verdicts.iter().map(|verdict| verdict.commit.as_str()));
  let strict: Vec<&MessageVerdict> = refused.verdicts.iter().filter(|verdict| verdict.severity == Severity::Strict).collect();
  let named = strict
    .iter()
    .map(|verdict| format!("{} ({})", short.get(&verdict.commit), verdict.subject))
    .collect::<Vec<_>>()
    .join(", ");
  // the commands of a worktree name it with `-C`, as `unchecked_tree` does: `context.bd` names the target already
  let (command, reword_in, again) = match (from, home) {
    (PickFrom::Worktree(dir), Some(_)) => ("brd lease pick", Some(dir.as_str()), format!("{} lease pick", context.bd_in(dir))),
    (PickFrom::Worktree(dir), None) => ("brd pick", Some(dir.as_str()), format!("{} pick --from {} --follow", context.bd, shell_word(dir))),
    (PickFrom::Revisions(revisions), _) => ("brd pick", None, format!("{} pick {}", context.bd, shell_word(revisions))),
    // a remote pick has no gate of messages
    (PickFrom::Remote(_), _) => ("brd pick", None, format!("{} pick", context.bd)),
  };
  let rewords = strict
    .iter()
    .map(|verdict| {
      let id = short.get(&verdict.commit);
      match reword_in {
        Some(dir) => format!("`{} reword {id} --subject '<subject>'`", context.bd_in(dir)),
        None => format!("`{CLI_NAME}{} reword {id} --subject '<subject>'` in the worktree that has it", context.flags),
      }
    })
    .collect::<Vec<_>>()
    .join(", ");
  let message = format!(
    "{command}: the commit rules of the repository (`[commit] check` of .branchdeck.toml) reject the message of {named}; nothing landed. Write each \
     subject after its `(branch)` prefix in the form of the repository (`hint`), reword it where it was made ({rewords}), then run `{again}` again. To \
     land them as they are: `{again} --allow-message-format '<reason>'`, only once the user agreed or when brd and the rules disagree."
  );
  let mut error = CliError::new(ErrorCode::MessageFormat, message);
  error.commits = strict.iter().map(|verdict| short.get(&verdict.commit).to_string()).collect();
  error.extra.get_or_insert_default().message_format = Some(MessageFormatOutput {
    commits: refused.verdicts.iter().map(|verdict| verdict_output(verdict, &short)).collect(),
    hint: refused.hint.clone(),
    documentation: refused.documentation.clone(),
  });
  error
}

/// `baseline_parent`: the prefix of a picked commit names the baseline or the checked out branch as a parent, nothing
/// landed. Each such commit of a worktree gets its `brd reword` as a step, in that worktree (the lease or --from): its
/// own commit in its own worktree, so no approval; a commit of revisions is reworded where it lives
fn baseline_parent(context: &RepoContext, from: &PickFrom, refused: &BaselineParentRefused) -> CliError {
  let short = context.short_ids(refused.commits.iter().map(|commit| commit.commit.as_str()));
  let named = refused
    .commits
    .iter()
    .map(|commit| format!("{} ({}: {} is no virtual branch)", short.get(&commit.commit), commit.subject, commit.parent))
    .collect::<Vec<_>>()
    .join(", ");
  let worktree = match from {
    PickFrom::Worktree(dir) => Some(dir.as_str()),
    PickFrom::Revisions(_) | PickFrom::Remote(_) => None,
  };
  let fix = match worktree {
    Some(_) => "run the `brd reword` of `next_steps`",
    None => "reword each one where it lives to the subject without that parent",
  };
  let message = format!(
    "The prefix of {named} stacks the branch on the baseline or on the checked out branch; nothing landed. A branch without a parent is built on \
     the baseline already: {fix}, then pick again."
  );
  let mut error = CliError::new(ErrorCode::BaselineParent, message);
  error.commits = refused.commits.iter().map(|commit| short.get(&commit.commit).to_string()).collect();
  if let Some(dir) = worktree {
    for commit in &refused.commits {
      error.push_next_step(NextStep::new(
        format!(
          "{} reword {} --subject {}",
          context.bd_in(dir),
          short.get(&commit.commit),
          shell_word(&commit.fixed_subject)
        ),
        false,
      ));
    }
  }
  error
}

/// The branch of `brd pick --remote` as the sync places it: its full name, the branch it is built on and its author. The
/// sync runs first, as for `brd push`, so the branch is built and its remote status is the one brd shows
fn remote_pick(context: &RepoContext, branch: &str, expected_remote: Option<String>) -> Result<RemotePick, CliError> {
  let synced = sync(context)?;
  let info = synced
    .report
    .branches
    .iter()
    .find(|info| info.name == branch)
    .ok_or_else(|| CliError::new(ErrorCode::UnknownBranch, format!("No virtual branch {branch}: `brd status` lists them")))?;
  let full_name = |name: &str| to_final_branch_name(&context.prefix, name).map_err(|e| CliError::new(ErrorCode::UnknownBranch, format!("{e:#}")));
  let parent = info.stack.as_ref().and_then(|stack| stack.effective_base.as_deref()).map(full_name).transpose()?;
  Ok(RemotePick {
    group: branch.to_string(),
    full_name: full_name(branch)?,
    parent,
    my_email: info.my_email.clone(),
    expected_remote,
  })
}

/// The code of a failed pick: a refusal of `git_ops::pick`, else as for an update (`core_error`)
fn pick_error(error: anyhow::Error) -> CliError {
  let code = match error.downcast_ref::<PickRefusal>() {
    Some(PickRefusal::InvalidSource(_)) => ErrorCode::InvalidArguments,
    Some(PickRefusal::RangeUnknown(_)) => ErrorCode::RangeUnknown,
    Some(PickRefusal::SourceOnNewerBaseline(_)) => ErrorCode::SourceOnNewerBaseline,
    Some(PickRefusal::BranchSwitched(_)) => ErrorCode::HomeBranchSwitched,
    Some(PickRefusal::RemoteMoved(_)) => ErrorCode::LeaseRejected,
    Some(PickRefusal::SourceMoved(_)) => ErrorCode::HeadMoved,
    Some(PickRefusal::NothingToPick(_)) => ErrorCode::NothingToPick,
    None => return core_error(error),
  };
  CliError::new(code, format!("{error:#}"))
}

fn output(context: &RepoContext, result: &PickResult, dry_run: bool, home: Option<&HomePick>) -> Result<PickOutput, CliError> {
  let check = &result.check;
  if let PickState::Blocked { worktree, paths, path_count } = &check.state {
    let mut error = uncommitted_overlap(paths.clone(), *path_count as usize, "pick");
    error.message = format!("{worktree}: {}", error.message);
    return Err(error);
  }
  let applied = result.applied.as_ref();
  let new_head = applied.map_or(check.new_head.as_str(), |applied| applied.new_head.as_str());
  let mut ids = vec![check.head.as_str(), new_head, check.base.as_str()];
  ids.extend(check.picked.iter().flat_map(|commit| [commit.commit.as_str(), commit.new_id.as_str()]));
  ids.extend(check.present.iter().flat_map(|commit| std::iter::once(commit.commit.as_str()).chain(commit.on.as_deref())));
  ids.extend(check.follow.iter().map(|follow| follow.head.as_str()));
  ids.extend(result.dependencies.iter().map(|dependency| dependency.commit.as_str()));
  ids.extend(result.messages.iter().map(|verdict| verdict.commit.as_str()));
  if let PickState::Conflict(conflict) = &check.state {
    ids.extend(std::iter::once(conflict.commit.id.as_str()).chain(conflict.clean.iter().map(|commit| commit.id.as_str())));
  }
  let short = context.short_ids(ids);
  let state = match &check.state {
    PickState::Conflict(_) => PickOutcome::Conflict,
    _ if check.picked.is_empty() => PickOutcome::UpToDate,
    _ => PickOutcome::Picked,
  };
  let followed = check.follow.as_ref().map(|follow| {
    let (state, message) = match applied.and_then(|applied| applied.followed.as_ref()) {
      _ if follow.head == check.new_head => (FollowedState::AtTip, None),
      Some(FollowState::Moved) => (FollowedState::Moved, None),
      Some(FollowState::HeadMoved(message)) => (FollowedState::HeadMoved, Some(message.clone())),
      Some(FollowState::Blocked(message)) => (FollowedState::Blocked, Some(message.clone())),
      None => (FollowedState::WouldMove, None),
    };
    FollowedOutput {
      worktree: follow.worktree.clone(),
      previous_head: short.get(&follow.head).to_string(),
      new_head: short.get(new_head).to_string(),
      state,
      message,
    }
  });
  let source_worktree = check.follow.as_ref().map(|follow| follow.worktree.clone());
  let conflict = match &check.state {
    PickState::Conflict(conflict) => Some(PickConflictOutput {
      commit: short.get(&conflict.commit.id).to_string(),
      subject: conflict.commit.subject.clone(),
      clean: conflict.clean.iter().map(|commit| short.get(&commit.id).to_string()).collect(),
      files: conflict.files.clone(),
      files_omitted: conflict.file_count.saturating_sub(u32::try_from(conflict.files.len()).unwrap_or(u32::MAX)),
      next: next_step(context, result, &short, home),
    }),
    _ => None,
  };
  Ok(PickOutput {
    schema: SchemaVersion,
    repository: context.repository.clone(),
    prefix: context.prefix.clone(),
    branch: check.branch.clone(),
    state,
    dry_run,
    source_worktree,
    base: short.get(&check.base).to_string(),
    previous_head: short.get(&check.head).to_string(),
    new_head: short.get(new_head).to_string(),
    picked: check
      .picked
      .iter()
      .zip(&result.groups)
      .map(|(commit, group)| PickedOutput {
        commit: short.get(&commit.commit).to_string(),
        new_id: short.get(&commit.new_id).to_string(),
        subject: commit.subject.clone(),
        group: group.group.clone(),
        grouped_by: group.grouped_by.into(),
      })
      .collect(),
    already_present: check
      .present
      .iter()
      .map(|commit| PresentOutput {
        commit: short.get(&commit.commit).to_string(),
        subject: commit.subject.clone(),
        on: commit.on.as_deref().map(|on| short.get(on).to_string()),
        by: commit.by.into(),
      })
      .collect(),
    dependencies: result.dependencies.iter().map(|dependency| dependency_output(context, dependency, &short)).collect(),
    reparented: result.reparented.clone(),
    followed,
    conflict,
    check: None,
    unchecked: None,
    message_warnings: result.messages.iter().map(|verdict| verdict_output(verdict, &short)).collect(),
    message_format_allowed: None,
    message_check_skipped: None,
    undo_token: result.undo_token().map(|token| token.to_string()),
    steps: Vec::new(),
    source_head: check.source_head.clone(),
    landed_range: if check.state == PickState::Clean && !dry_run {
      check
        .picked
        .iter()
        .map(|commit| &commit.commit)
        .chain(check.present.iter().map(|commit| &commit.commit))
        .cloned()
        .collect()
    } else {
      Vec::new()
    },
  })
}

fn dependency_output(context: &RepoContext, dependency: &PickDependency, short: &ShortIds) -> DependencyOutput {
  let commit = short.get(&dependency.commit).to_string();
  let (plan, restack) = match &dependency.fix {
    Some(DependencyFix::Move(branch)) => (
      Some(SuggestPlan {
        branches: BTreeMap::from([(branch.clone(), vec![commit.clone()])]),
        ..SuggestPlan::default()
      }),
      None,
    ),
    Some(DependencyFix::Restack(parent)) => (None, Some(format!("{} restack {} {parent}", context.bd, dependency.prefix_branch))),
    None => (None, None),
  };
  DependencyOutput {
    commit,
    subject: dependency.subject.clone(),
    prefix_branch: dependency.prefix_branch.clone(),
    depends_on: dependency.depends_on.clone(),
    plan,
    restack,
  }
}

/// What an agent does with a conflict: the source is moved onto the branch and the commit made again there, never with
/// a `git cherry-pick` in the shared checkout
fn next_step(context: &RepoContext, result: &PickResult, short: &ShortIds, home: Option<&HomePick>) -> String {
  let check = &result.check;
  let onto = short.get(&check.head);
  let base = short.get(&check.base);
  let resolve = "resolve it there: regenerate a generated file, never keep one side of a code hunk";
  let no_cherry_pick = "Never `git cherry-pick` here: it leaves CHERRY_PICK_HEAD, which blocks every brd rewrite";
  match (&check.follow, home) {
    (Some(_), Some(home)) => format!(
      "Nothing landed. The lease is updated onto {onto} (`update`): resolve the conflict of its session there ({resolve}), `{bd} update --continue`, \
       build and test, then run `{bd} lease pick` again. {no_cherry_pick}",
      bd = home.lease_bd,
    ),
    (Some(follow), None) => format!(
      "Move the worktree onto {onto} (`git -C {worktree} rebase --onto {onto} {base}`), {resolve}, then run `{bd} pick --from {worktree} --follow` \
       again. {no_cherry_pick}",
      worktree = follow.worktree,
      bd = context.bd,
    ),
    (None, _) => format!("Rebase the commits onto {onto} where they were made, {resolve}, then pick them again. {no_cherry_pick}"),
  }
}

/// `brd undo pick:<previous head>..<new head>[+follow:<worktree>:<previous>..<new>]`; `None` for a token of another kind
pub fn undo_pick(context: &RepoContext, token: &str) -> Option<Result<(PickUndoToken, UndonePick), CliError>> {
  if !PickUndoToken::is_pick_token(token) {
    return None;
  }
  Some(undo_pick_token(context, token))
}

fn undo_pick_token(context: &RepoContext, text: &str) -> Result<(PickUndoToken, UndonePick), CliError> {
  let token = PickUndoToken::parse(text).ok_or_else(|| {
    CliError::new(
      ErrorCode::InvalidArguments,
      format!("{text:?} is not a pick token: pick:<previous head>..<new head>, with the full ids brd pick printed"),
    )
  })?;
  let undone = undo_pick_core(&context.git, &context.repository, &token, context.lock_timeout).map_err(undo_core_error)?;
  Ok((token, undone))
}
