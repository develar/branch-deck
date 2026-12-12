use crate::branch_stats::{BranchInput, BranchStats, branch_stats};
use crate::landed::{LandedBySummary, landed_branches};
use crate::robot_list::{read_failing_checks, read_robots};
use crate::session_facts::know_robots;
use bd_core::branch_view::{ParentSourceName, StackBlockSummary, StackIssue, read_grouping, stack_issues};
use bd_core::context::{Environment, RepoContext, RepoOptions};
use bd_core::error::CliError;
use bd_core::failing_check_summary::FailingCheckSummary;
use bd_core::next_step_summary::NextStepSummary;
use bd_core::output::{ResolvedByWords, SchemaVersion, ShortIds};
use bd_core::services::session_key;
use bd_core::stack_summary::StackSummary;
use domain_policy::facts::{Repository, Robots};
use domain_policy::landed::LandedFacts;
use domain_policy::landing_route::{GitHubFacts, RouteFacts, TargetRules, route};
use domain_policy::next_step::PatronusStanding;
use domain_policy::parked::parked_state;
use domain_types::branch_names::{BranchKind, baseline_on_remote, strip_branch_namespace, to_final_branch_name};
use domain_types::error::ErrorCode;
use domain_types::landing::{LandingFix, LandingRefusal, NeedState, Subject};
use domain_types::landing_route::{LandingRemote, LandingRoute, LandingSetting};
use domain_types::next_step::StepKind;
use domain_types::patronus::PatronusRobotStatus;
use domain_types::repository_view::LandingNeeds;
use domain_types::session::{Fact, FactState, LandedSection, PullRequestsView, RobotsHead, RobotsView, stack_readiness_key, stack_root_of_readiness_key};
use domain_types::settings::PrefixSource;
use domain_types::stack::{ParentState, StackBranchUpdate};
use domain_types::{BranchOrigin, GroupedBranchInfo};
use git_ops::commit_utils::get_commits_info;
use history_rewrite::needs::companion_targets;
use history_rewrite::store_lines::StoreLineProblem;
use repository_model::branch_table::{BranchTable, RemoteFact, RemoteFacts, declared_needs, unlanded_companions};
use repository_model::derive::{StepSources, declared_needs_of, grouped_rows, landed_states, next_steps};
use repository_model::one_shot::OneShot;
use repository_model::patronus_view::landed_commits;
use repository_model::table::TableState;
use schemars::JsonSchema;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use sync_core::companions::{companion_prefix, need_repositories, read_companion_needs};
use sync_core::grouping::BranchGrouping;
use sync_core::stack_branch::read_stack_branches;
use tracing::debug;
use trial_check::landing_gate::landing_needs_of;

#[derive(Debug, Default, clap::Args)]
#[expect(clippy::struct_excessive_bools, reason = "independent command line flags")]
pub struct StatusArgs {
  /// Only this branch, its commits paged by --limit/--offset
  #[arg(long)]
  pub branch: Option<String>,
  /// Only the unassigned commits, paged by --limit/--offset
  #[arg(long, conflicts_with = "branch")]
  pub unassigned: bool,
  /// Page size: of the branches, or of the commits with --branch or --unassigned
  #[arg(long)]
  pub limit: Option<usize>,
  /// The first item of the page, counted from 0
  #[arg(long, default_value_t = 0)]
  pub offset: usize,
  /// Per branch: files, lines, top directories, authors, dates, issue keys and a diffstat of the synced branch
  #[arg(long)]
  pub stats: bool,
  /// Count lock files and generated files in the --stats lines
  #[arg(long, requires = "stats")]
  pub include_generated: bool,
  /// A compact view: per branch the name, commit count, issue key, newest subject and stack state, then the
  /// unassigned commits
  #[arg(long, conflicts_with_all = ["branch", "stats"])]
  pub brief: bool,
  /// The status of each companion repository too (`companions`, `brd companion`): a need of a branch here can name
  /// their branches
  #[arg(long, conflicts_with_all = ["branch", "unassigned", "brief"])]
  pub companions: bool,
}

/// `brd status`: the branches Branch Deck would sync and the unassigned commits
#[derive(Debug, Serialize, JsonSchema)]
pub struct StatusOutput {
  pub schema: SchemaVersion,
  pub repository: String,
  pub prefix: String,
  /// Where `prefix` came from: `cli` (`--prefix`), `repository_config` (this repository's `branchdeck.branchPrefix`),
  /// `app_setting` (General → Branch prefix of the app), `global_config` (the global or system `branchdeck.branchPrefix`)
  pub prefix_source: PrefixSource,
  pub head: Head,
  /// The branch the commits are ahead of, e.g. `origin/master`
  pub baseline: String,
  pub branch_count: usize,
  pub unassigned_count: usize,
  /// The branches with commits, each after its parent; omitted without branches
  #[serde(skip_serializing_if = "Vec::is_empty")]
  pub forest: Vec<String>,
  /// Newest first; omitted with --unassigned
  #[serde(skip_serializing_if = "Option::is_none")]
  pub branches: Option<Vec<BranchStatus>>,
  /// Newest first; omitted with --branch
  #[serde(skip_serializing_if = "Option::is_none")]
  pub unassigned: Option<Vec<CommitSummary>>,
  /// The stack branch of each stack that forks (`{prefix}/stack/<root>`, all its commits in
  /// one branch), then those kept for their remote branch; as the last sync left them, by what the object cache knows
  /// of their builds; omitted with --branch or --unassigned
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub stacks: Vec<StackSummary>,
  /// The keys of the issue groups (`refs/branch-deck/issue-groups`) that group no commit ahead of the baseline on this
  /// branch. The map is shared by every branch and worktree, so they may group the commits of another one: nothing
  /// removes them on its own
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub idle_issue_groups: Vec<String>,
  /// The lines of the issue groups that are not used: not `KEY<TAB>name`, an invalid key or name, a key listed twice
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub issue_group_problems: Vec<StoreLine>,
  /// The children of the stack parents (`refs/branch-deck/stack-parents`) that stack no
  /// branch ahead of the baseline on this branch. The map is shared by every branch and worktree, so they may stack a
  /// branch of another one; a sync drops the line of a branch once it is integrated
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub idle_stack_parents: Vec<String>,
  /// The lines of the stack parents that are not used: not `child<TAB>parent`, an invalid name, a branch that is its
  /// own parent, a child listed twice
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub stack_parent_problems: Vec<StoreLine>,
  /// The parked branches (`refs/branch-deck/parked`) that group no commit ahead of the baseline on this branch. The map is
  /// shared by every branch and worktree, so they may park a branch of another one; a sync drops the line of a branch
  /// once it is integrated, `brd unpark` drops any
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub idle_parked: Vec<String>,
  /// The branches `brd unapply` kept (`{prefix}/unapplied/<name>`), newest first: their commits are not in HEAD, they land
  /// nothing; `brd push --unapplied <name>` keeps a copy on the remote
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub unapplied: Vec<UnappliedSummary>,
  /// With --companions: the status of each companion repository a need here can name (of a companion its primary and
  /// the other companions of the primary), or why it can not be read
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub companions: Vec<CompanionStatus>,
}

/// The status of a companion repository (`brd status --companions`)
#[derive(Debug, Serialize, JsonSchema)]
pub struct CompanionStatus {
  /// The name a need gives it (`<name>:<branch>`)
  pub name: String,
  pub path: String,
  /// Its `brd status`, by its own branch prefix or this one's
  #[serde(skip_serializing_if = "Option::is_none")]
  pub status: Option<Box<StatusOutput>>,
  /// Why its status could not be read: its path is gone, it is no git repository, its status failed
  #[serde(skip_serializing_if = "Option::is_none")]
  pub error: Option<String>,
}

/// A branch an unapply kept, as the listing of the branches under the prefix has it
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct UnappliedSummary {
  /// `{prefix}/unapplied/<name>`
  pub name: String,
  /// `<name>`, the branch it was (a `-N` suffix when that name was taken); `brd push --unapplied` takes it
  pub branch: String,
  pub tip: String,
  /// The subject of its tip
  pub subject: String,
  /// Its remote branch, when it was pushed
  #[serde(skip_serializing_if = "Option::is_none")]
  pub remote: Option<UnappliedRemote>,
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct UnappliedRemote {
  /// The tip of the remote branch
  pub head: String,
  /// The remote branch is at the tip
  pub up_to_date: bool,
}

/// The unapplied branches of the listing, with the tips of their remote branches and the subjects of their tips: one
/// `log --no-walk` when there are any (the listing reads no commit)
fn unapplied_summaries(context: &RepoContext, grouping: &BranchGrouping) -> Result<Vec<UnappliedSummary>, CliError> {
  let listed: Vec<_> = grouping
    .listed
    .iter()
    .filter_map(|listed| Some((listed, strip_branch_namespace(&listed.name, &context.prefix, BranchKind::Unapplied)?)))
    .collect();
  let tips: Vec<&str> = listed.iter().map(|(listed, _)| listed.tip.as_str()).collect();
  let commits = get_commits_info(&context.git, &context.repository, &tips)?;
  let short = context.short_ids(
    listed
      .iter()
      .flat_map(|(listed, _)| std::iter::once(listed.tip.as_str()).chain(grouping.remote_tips.get(&listed.name).map(String::as_str))),
  );
  Ok(
    listed
      .into_iter()
      .map(|(listed, branch)| UnappliedSummary {
        name: listed.name.clone(),
        branch: branch.to_string(),
        tip: short.get(&listed.tip).to_string(),
        subject: commits.get(&listed.tip).map_or_default(|commit| commit.subject.clone()),
        remote: grouping.remote_tips.get(&listed.name).map(|head| UnappliedRemote {
          head: short.get(head).to_string(),
          up_to_date: *head == listed.tip,
        }),
      })
      .collect(),
  )
}

/// Why a branch is parked: kept local, `brd push` and `brd safe-push` refuse it until the user unparks it
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct ParkedSummary {
  /// Why, as the user wrote it; empty without a note
  pub note: String,
  /// The parked branch it is built on, whose commits it carries; omitted when its own line parks it
  #[serde(skip_serializing_if = "Option::is_none")]
  pub with: Option<String>,
}

/// A line of a store that is not used, and why
#[derive(Debug, Serialize, JsonSchema)]
pub struct StoreLine {
  pub line: String,
  pub message: String,
}

/// `brd status --brief`: the branches of `brd status` without their commits, small enough to read whole
#[derive(Debug, Serialize, JsonSchema)]
pub struct StatusBrief {
  pub schema: SchemaVersion,
  pub repository: String,
  pub prefix: String,
  /// As in `brd status`
  pub prefix_source: PrefixSource,
  pub head: Head,
  pub baseline: String,
  pub branch_count: usize,
  pub unassigned_count: usize,
  /// As in `brd status`
  #[serde(skip_serializing_if = "Vec::is_empty")]
  pub forest: Vec<String>,
  /// Newest first; omitted with --unassigned
  #[serde(skip_serializing_if = "Option::is_none")]
  pub branches: Option<Vec<BriefBranch>>,
  /// Newest first
  pub unassigned: Vec<CommitSummary>,
  /// The stack branches, as `brd status` lists them
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub stacks: Vec<StackSummary>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub idle_issue_groups: Vec<String>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub issue_group_problems: Vec<StoreLine>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub idle_stack_parents: Vec<String>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub stack_parent_problems: Vec<StoreLine>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub idle_parked: Vec<String>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub unapplied: Vec<UnappliedSummary>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct BriefBranch {
  pub name: String,
  pub commit_count: usize,
  /// The issue key of its subjects; omitted when it is `name`, an issue branch
  #[serde(skip_serializing_if = "Option::is_none")]
  pub issue_key: Option<String>,
  /// The issue keys whose issue group it is
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub issue_keys: Vec<String>,
  /// The subject of its newest commit, without the `(prefix)`
  pub newest: String,
  /// The parent its commits declare, else its stack parent
  #[serde(skip_serializing_if = "Option::is_none")]
  pub parent: Option<String>,
  /// Where `parent` comes from
  #[serde(skip_serializing_if = "Option::is_none")]
  pub parent_source: Option<ParentSourceName>,
  /// The merged Safe Push that landed it, as `brd status` names it (`landed_by`), without the commits
  #[serde(skip_serializing_if = "Option::is_none")]
  pub landed_by: Option<BriefLandedBy>,
  /// Kept local: never push it
  #[serde(skip_serializing_if = "Option::is_none")]
  pub parked: Option<ParkedSummary>,
  /// Why it is not built: its parent can't be built on
  #[serde(skip_serializing_if = "Option::is_none")]
  pub blocked_by: Option<StackBlockSummary>,
  /// The declared parent has no commits: the branch is built on the nearest active ancestor or the baseline
  #[serde(default, skip_serializing_if = "std::ops::Not::not")]
  pub pr_base_changed: bool,
  /// Why the branch can't be placed in the stack
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub problems: Vec<StackIssue>,
  /// As in `brd status`: the checks of its running robot whose finished attempts all failed
  #[serde(skip_serializing_if = "Option::is_none")]
  pub failing_checks: Option<Vec<FailingCheckSummary>>,
}

/// `landed_by` of `brd status --brief`
#[derive(Debug, Serialize, JsonSchema)]
pub struct BriefLandedBy {
  /// The branch whose Safe Push landed it, or the root of the whole stack (`whole_stack`)
  pub branch: String,
  #[serde(default, skip_serializing_if = "std::ops::Not::not")]
  pub whole_stack: bool,
  /// How many commits were added after the landed ones: the only work left; 0 when all of it landed
  pub after: usize,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct Head {
  pub id: String,
  /// The checked out branch; `null` when HEAD is detached
  pub branch: Option<String>,
}

/// What the Safe Push of a branch needs before it starts: a commit outside what it lands that its build needs
/// (`landing_needs`), or a branch the user declared lands before it (`brd need`)
#[derive(Debug, Serialize, JsonSchema)]
pub struct LandingNeed {
  /// `missing_declaration`: a commit of what lands uses a name that only this commit adds; `dangling_reference`: a
  /// commit of what lands removes or changes a declaration a use still has, which only this commit changes;
  /// `lost_binding`: a commit of what lands removes the import or the private declaration of a name its file still uses
  /// in the tree that lands (no commit fixes it, so no `needs`);
  /// `unlanded_need`: the user declared that another branch lands before this one and it is not in master yet
  pub code: &'static str,
  /// The name the build needs; omitted for a declared need, which is about a branch, not a name
  #[serde(skip_serializing_if = "Option::is_none")]
  pub identifier: Option<String>,
  /// Where the use is: `src/b/Use.kt:3`; omitted for a declared need
  #[serde(skip_serializing_if = "Option::is_none")]
  pub at: Option<String>,
  /// The commit the build needs; omitted for a declared need
  #[serde(skip_serializing_if = "Option::is_none")]
  pub needs: Option<String>,
  /// The branch it needs: the branch of `needs`, or the branch the user declared lands first
  /// (`<companion>:<branch>` for one of a companion); omitted for an unassigned commit
  #[serde(skip_serializing_if = "Option::is_none")]
  pub needs_branch: Option<String>,
  /// Of a declared need: how the branch it names stands, `active`, `unapplied`, `missing` or `companion_unreadable`
  #[serde(skip_serializing_if = "Option::is_none")]
  pub state: Option<&'static str>,
  /// Of a declared need the branch inherits: the branch of the stack that declared it, which this one lands with
  #[serde(skip_serializing_if = "Option::is_none")]
  pub inherited_from: Option<String>,
  /// Why it is refused, in one sentence
  pub reason: String,
  /// What lands it with the branch: `brd restack <root> <branch>` (ask the user first); `move <commit> into <branch>` of
  /// an unassigned commit; `brd safe-push <branch>` (`--whole-stack`) where the branch it needs is built on what lands,
  /// whose start lands both; of a declared need `brd unstack <branch>`, and nothing but its landing for a need of its
  /// own
  #[serde(skip_serializing_if = "Option::is_none")]
  pub fix: Option<String>,
  /// The robot id of the running Safe Push that lands `needs_branch`: it tests that branch without this one, so a start
  /// beside it fails all the same
  #[serde(skip_serializing_if = "Option::is_none")]
  pub landing_in: Option<String>,
}

impl LandingNeed {
  fn new(context: &RepoContext, refusal: &LandingRefusal, short: &ShortIds) -> Self {
    let (code, identifier, at) = match refusal {
      LandingRefusal::MissingDeclaration { identifier, file, line, .. } => ("missing_declaration", Some(identifier.clone()), Some(format!("{file}:{line}"))),
      LandingRefusal::DanglingReference { identifier, file, line, .. } => ("dangling_reference", Some(identifier.clone()), Some(format!("{file}:{line}"))),
      LandingRefusal::LostBinding { identifier, file, line, .. } => ("lost_binding", Some(identifier.clone()), Some(format!("{file}:{line}"))),
      LandingRefusal::UnlandedNeed { .. } => ("unlanded_need", None, None),
    };
    let needed = refusal.needed();
    let (state, inherited_from, declared) = match refusal {
      LandingRefusal::UnlandedNeed { needs, state, inherited_from, .. } => (Some(state_name(state)), inherited_from.clone(), Some(needs.clone())),
      _ => (None, None, None),
    };
    Self {
      code,
      identifier,
      at,
      needs: needed.map(|needed| short.get(&needed.id).to_string()),
      needs_branch: declared.or_else(|| needed.filter(|needed| !needed.branch.is_empty()).map(|needed| needed.branch.clone())),
      state,
      inherited_from,
      reason: refusal.reason(),
      fix: refusal.fix().map(|fix| match fix {
        LandingFix::Restack { branch, onto } => format!("{} restack {branch} {onto}", context.bd),
        LandingFix::MoveCommit { commit, into } => format!("move {} into {into}", short.get(&commit.id)),
        LandingFix::Unstack { branch, .. } => format!("{} unstack {branch}", context.bd),
        LandingFix::Start { subject } => start_command(context, subject),
      }),
      landing_in: refusal.landing_in().map(|robot| robot.robot_id.clone()),
    }
  }
}

/// `brd safe-push <branch>`, `--whole-stack` of the whole stack of a root: the start of a cycle's fix (`LandingFix::Start`)
fn start_command(context: &RepoContext, subject: &Subject) -> String {
  match subject {
    Subject::Branch { name } => format!("{} safe-push {name}", context.bd),
    Subject::WholeStack { root } => format!("{} safe-push {root} --whole-stack", context.bd),
  }
}

/// How the branch a declared need names stands (`NeedState`)
const fn state_name(state: &NeedState) -> &'static str {
  match state {
    NeedState::Active => "active",
    NeedState::Unapplied => "unapplied",
    NeedState::Missing => "missing",
    NeedState::CompanionUnreadable { .. } => "companion_unreadable",
  }
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct BranchStatus {
  /// The group name: the `(prefix)` of the subjects, their issue group or their issue key
  pub name: String,
  /// What groups its commits: `prefix` when a commit has the `(prefix)`, else `issue_group` when the issue groups put
  /// commits of other keys into it, else `issue`
  pub origin: OriginName,
  /// The issue keys whose issue group it is (`refs/branch-deck/issue-groups`)
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub issue_keys: Vec<String>,
  /// The virtual branch, `refs/heads/{prefix}/virtual/{name}`
  #[serde(rename = "ref")]
  pub reference: String,
  /// The parent its commits declare (`(parent/name)`), else its line in the stack parents
  /// (`refs/branch-deck/stack-parents`)
  #[serde(skip_serializing_if = "Option::is_none")]
  pub parent: Option<String>,
  /// Where `parent` comes from: `prefix` when a prefix declares it, `store` when only the stack parents do
  #[serde(skip_serializing_if = "Option::is_none")]
  pub parent_source: Option<ParentSourceName>,
  /// Whether the declared parent has commits, else how it stands; a parent without commits in any state is passed
  #[serde(skip_serializing_if = "Option::is_none")]
  pub parent_state: Option<ParentStateName>,
  /// The branch it is built on; omitted when it is built on the baseline
  #[serde(skip_serializing_if = "Option::is_none")]
  pub effective_base: Option<String>,
  /// Why it is not built: its parent can't be built (a problem, a conflict, a failure or a block)
  #[serde(skip_serializing_if = "Option::is_none")]
  pub blocked_by: Option<StackBlockSummary>,
  /// The declared parent has no commits (any `parent_state` but `active`): the branch is built on the nearest active
  /// ancestor (`effective_base`) or the baseline, and the base of its pull request is not the declared parent
  #[serde(default, skip_serializing_if = "std::ops::Not::not")]
  pub pr_base_changed: bool,
  /// Why the branch can't be placed in the stack: conflicting parents, a cycle, a case collision, …
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub problems: Vec<StackIssue>,
  /// The title of `branch.<name>.description` (`brd describe`)
  #[serde(skip_serializing_if = "Option::is_none")]
  pub description: Option<DescriptionTitle>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub issue_key: Option<String>,
  /// The newest committer time of its commits, Unix seconds
  pub latest_time: u32,
  pub commit_count: usize,
  /// The tip of the virtual branch as last synced; `null` if it was never synced
  pub tip: Option<String>,
  /// A merged Safe Push landed it, until the update archives it: its own, one of a branch built on it, or of the whole
  /// stack, decided by content (the commits the robot tested against the branch's). With an empty `after` all of it is
  /// in the target: `brd push` leaves it out (`skipped`) and `brd safe-push` refuses it (`landed`); else `after` is the
  /// only work left. Asked of Patronus where it lands the repository, with a Space token; omitted otherwise
  #[serde(skip_serializing_if = "Option::is_none")]
  pub landed_by: Option<LandedBySummary>,
  /// What its Safe Push needs before it starts: the branches the user declared land before it or a branch it is built
  /// on (`brd need`, `unlanded_need`, on every route), then what its build needs of a commit outside what it lands (the
  /// refusals `brd safe-push` would give its start, from one trial check of every branch, on Space only). Empty: its
  /// build has what it uses and nothing declared waits. Omitted with --brief, and off Patronus or when the check can't run
  /// unless a declared need refuses it
  #[serde(skip_serializing_if = "Option::is_none")]
  pub landing_needs: Option<Vec<LandingNeed>>,
  /// The user parked it (`brd park`), or a branch it is built on: kept local, `brd push` and `brd safe-push` refuse it.
  /// Never push or unpark it on your own
  #[serde(skip_serializing_if = "Option::is_none")]
  pub parked: Option<ParkedSummary>,
  /// What the app's row offers next (`domain_policy::next_step`, openspec/specs/branch/next-step/spec.md): the row of the table, the
  /// step, the fact it waits for, its pull request, why a Safe Push or a Dry Run can't start. `brd status` reads no pull
  /// request, readiness or why a robot failed: a step that needs them waits for them (row 0); `brd safe-push --dry-run`
  /// reads them. Omitted off Patronus (the row has no slot) and with --unassigned
  #[serde(skip_serializing_if = "Option::is_none")]
  pub next_step: Option<NextStepSummary>,
  /// While its robot runs (`next_step.status` `robot_running`), else the Safe Push of another subject that lands it
  /// (`lands_with`), each check of that robot whose finished attempts all failed: Patronus retries it, so the robot runs on, maybe for an hour, and says only once no attempt is left that it
  /// will fail. `[]` when none; omitted without a running robot, off Patronus, or when its checks can't be read. Also with
  /// --brief. The checks are kept a minute, the failures of an attempt for good
  #[serde(skip_serializing_if = "Option::is_none")]
  pub failing_checks: Option<Vec<FailingCheckSummary>>,
  /// With --stats
  #[serde(skip_serializing_if = "Option::is_none")]
  pub stats: Option<BranchStats>,
  /// Newest first; subjects without the `(prefix)`
  pub commits: Vec<CommitSummary>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum OriginName {
  Prefix,
  Issue,
  IssueGroup,
}

impl From<BranchOrigin> for OriginName {
  fn from(origin: BranchOrigin) -> Self {
    match origin {
      BranchOrigin::Prefix => Self::Prefix,
      BranchOrigin::Issue => Self::Issue,
      BranchOrigin::IssueGroup => Self::IssueGroup,
    }
  }
}

/// How the declared parent stands; every state but `active` is passed: the branch is built on the nearest active
/// ancestor or the baseline (`pr_base_changed`)
#[derive(Debug, Clone, Copy, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ParentStateName {
  /// The parent has commits
  Active,
  /// No commit is grouped into the parent and its archived branch is integrated
  Integrated,
  /// The parent was unapplied
  Unapplied,
  /// No commit is grouped into the parent
  Missing,
}

impl From<ParentState> for ParentStateName {
  fn from(state: ParentState) -> Self {
    match state {
      ParentState::Active => Self::Active,
      ParentState::Integrated => Self::Integrated,
      ParentState::Unapplied => Self::Unapplied,
      ParentState::Missing => Self::Missing,
    }
  }
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct DescriptionTitle {
  pub title: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct CommitSummary {
  pub id: String,
  pub subject: String,
  /// The conflict of git that its virtual copy resolved by words, as its mapping note says; omitted otherwise
  #[serde(skip_serializing_if = "Option::is_none")]
  pub resolved_by_words: Option<ResolvedByWords>,
}

/// The table of a grouping without a sync (`brd status`, `brd robot`): the tips the refs hold, the remote tips the grouping
/// read, no remote status
pub(crate) fn grouping_table(context: &RepoContext, grouping: &BranchGrouping, stacks: &[StackBranchUpdate]) -> BranchTable {
  BranchTable {
    prefix: context.prefix.clone(),
    baseline: grouping.baseline_branch.clone(),
    // `brd status` starts nothing
    target_branch: None,
    // a grouping without a sync built no copy on a commit of the baseline
    baseline_commit: String::new(),
    branches: grouping.branches.clone(),
    tips: grouping.listed.iter().map(|branch| (branch.name.clone(), branch.tip.clone())).collect(),
    // a grouping without a sync: the tips are what the refs hold
    not_built: HashMap::new(),
    copies: HashMap::new(),
    stack_branches: stacks.to_vec(),
    parked: grouping.grouping.parked.entries.clone(),
    needs: declared_needs(&grouping.grouping.needs.entries),
    companion_needs: companion_needs_of(context, grouping),
    // no sync: the remote tips the grouping read, no remote status
    remote: RemoteFacts {
      branches: grouping
        .branches
        .iter()
        .map(|branch| {
          let full_name = to_final_branch_name(&context.prefix, &branch.name).unwrap_or_default();
          let fact = RemoteFact {
            remote_tip: grouping.remote_tips.get(&full_name).cloned(),
            ..RemoteFact::default()
          };
          (branch.name.clone(), fact)
        })
        .collect(),
      stacks: BTreeMap::new(),
    },
    // no sync: no landing report
    in_baseline: BTreeSet::new(),
    // no sync: no copy is known to hold a generated file the words merged
    regenerate: BTreeMap::new(),
    stack_regenerate: BTreeMap::new(),
  }
}

/// `(offset, limit)` of a listing
type Page = (usize, Option<usize>);

fn page<T>(items: impl IntoIterator<Item = T>, (offset, limit): Page) -> impl Iterator<Item = T> {
  items.into_iter().skip(offset).take(limit.unwrap_or(usize::MAX))
}

pub fn status(context: &RepoContext, args: &StatusArgs, environment: &Environment) -> Result<StatusOutput, CliError> {
  let grouping = read_grouping(context, args.branch.as_deref())?;
  let (head_id, head_branch) = (&grouping.head, grouping.head_branch.clone());

  // the brief view prints neither
  let tips = if args.brief { HashMap::new() } else { virtual_tips(context, &grouping) };
  let config = context.config()?;
  let all_stacks = read_stack_branches(&context.prefix, &grouping, &context.cache(), config.resolve_mode()?, config.signing()?);
  // what merged Safe Pushes landed, until the update archives it, by content: the robots kept in the object cache while
  // they hold, else one list and one poll (`robot_list`)
  let (landed, landing_needs, mut steps, mut failing) = if args.unassigned || grouping.branches.is_empty() {
    (
      HashMap::new(),
      LandingNeedsOf {
        checked: false,
        refusals: HashMap::new(),
      },
      HashMap::new(),
      FailingChecksOf::default(),
    )
  } else {
    let table = grouping_table(context, &grouping, &all_stacks);
    let read = read_robots(context, environment, &table.robot_sources());
    let mut facts = OneShot::new(session_key(context), TableState::default(), table.clone());
    know_robots(&mut facts, &context.git, read.robots);
    // what the Safe Push of each branch needs, where a Safe Push lands it: one trial session of every branch
    let needs_known = !args.brief && check_landing_needs(context, &mut facts)?;
    let found = needs_known.then(|| {
      facts
        .view()
        .branches
        .iter()
        .filter_map(|(name, branch)| match &branch.landing_needs {
          LandingNeeds::Known { refusals } => Some((name.clone(), refusals.clone())),
          LandingNeeds::Unknown => None,
        })
        .collect::<HashMap<String, Vec<LandingRefusal>>>()
    });
    // the order the user declared is known on every route as soon as the grouping is read: its refusals come first
    let declared = if args.brief {
      BTreeMap::new()
    } else {
      declared_needs_of(&table, |need| unapplied_branch(&grouping, &context.prefix, need), facts.view())
    };
    let landing_needs = with_declared_needs(found, &declared);
    let steps = if args.brief {
      HashMap::new()
    } else {
      next_steps_of_status(&grouping, &table, &facts, read.head, needs_known, &declared, &route_of_status(context, &grouping)?)
    };
    let failing = failing_checks_of_status(context, environment, &facts);
    (landed_branches(&facts), landing_needs, steps, failing)
  };
  let stacks = if args.branch.is_some() || args.unassigned { Vec::new() } else { all_stacks };
  let descriptions = if args.brief { HashMap::new() } else { config.descriptions().clone() };
  let placement = |name: &str| grouping.placements.as_ref().and_then(|placements| placements.get(name));
  let short = context.short_ids(
    grouping
      .branches
      .iter()
      .flat_map(|branch| branch.commits.iter())
      .chain(&grouping.unassigned)
      .map(|commit| commit.id.as_str())
      .chain(tips.values().map(String::as_str))
      .chain(stacks.iter().flat_map(StackSummary::ids))
      .chain(grouping.base.as_deref())
      .chain(std::iter::once(head_id.as_str())),
  );
  let summary = |commit: &domain_types::commit::Commit| CommitSummary {
    id: short.get(&commit.id).to_string(),
    subject: commit.stripped_subject.clone(),
    resolved_by_words: ResolvedByWords::of_commit(commit),
  };

  // --branch and --unassigned page the commits they list, else the branches are paged
  let paged = (args.offset, args.limit);
  let whole = (0, None);
  let (branch_page, commit_page) = if args.branch.is_some() { (whole, paged) } else { (paged, whole) };
  let reference_of = |name: &str| to_final_branch_name(&context.prefix, name).map_or_else(|_| String::new(), |name| format!("refs/heads/{name}"));
  let issue_groups = &grouping.grouping.issue_groups;
  let issue_keys_of = |name: &str| -> Vec<String> {
    issue_groups
      .entries
      .iter()
      .filter(|(key, group)| *group == name && !grouping.idle_issue_groups.contains(key))
      .map(|(key, _)| key.clone())
      .collect()
  };
  let listed: Vec<&GroupedBranchInfo> = if args.unassigned {
    Vec::new()
  } else {
    let selected = grouping.branches.iter().filter(|branch| args.branch.as_ref().is_none_or(|name| &branch.name == name));
    page(selected, branch_page).collect()
  };
  let mut stats = if args.stats {
    let inputs: Vec<BranchInput> = listed
      .iter()
      .map(|branch| BranchInput {
        name: &branch.name,
        commits: &branch.commits,
        tip: tips.get(&reference_of(&branch.name)).map(String::as_str),
      })
      .collect();
    branch_stats(context, grouping.base.as_deref(), &inputs, args.include_generated, &short)?
  } else {
    HashMap::new()
  };
  let repo = Repository::of_grouping(&grouping.branches, &grouping.grouping.parked.entries);
  let branches = (!args.unassigned).then(|| {
    listed
      .iter()
      .map(|branch| {
        let reference = reference_of(&branch.name);
        BranchStatus {
          tip: tips.get(&reference).map(|tip| short.get(tip).to_string()),
          name: branch.name.clone(),
          origin: branch.origin.into(),
          issue_keys: issue_keys_of(&branch.name),
          reference,
          parent: placement(&branch.name).and_then(|stack| stack.declared_parent.clone()),
          parent_source: placement(&branch.name).and_then(|stack| stack.parent_source).map(ParentSourceName::from),
          parent_state: placement(&branch.name).and_then(|stack| stack.parent_state).map(ParentStateName::from),
          effective_base: placement(&branch.name).and_then(|stack| stack.effective_base.clone()),
          blocked_by: placement(&branch.name)
            .and_then(|stack| stack.blocked_by.as_ref())
            .map(|block| StackBlockSummary::of(&block.parent, block.reason)),
          pr_base_changed: placement(&branch.name).is_some_and(|stack| stack.pr_base_changed),
          problems: placement(&branch.name).map_or_else(Vec::new, |stack| stack_issues(&branch.name, stack, &short)),
          description: descriptions
            .get(&reference_of(&branch.name))
            .map(|description| DescriptionTitle { title: description.title.clone() }),
          issue_key: branch.issue_key.clone(),
          latest_time: branch.latest_commit_time,
          commit_count: branch.commits.len(),
          stats: stats.remove(&branch.name),
          landed_by: landed.get(&branch.name).map(|landed| LandedBySummary::new(context, landed, &short)),
          landing_needs: landing_needs
            .of(&branch.name)
            .map(|refusals| refusals.iter().map(|refusal| LandingNeed::new(context, refusal, &short)).collect()),
          parked: parked_state(&repo, &branch.name).map(|parked| ParkedSummary {
            note: parked.note,
            with: parked.with,
          }),
          next_step: steps.remove(&branch.name),
          failing_checks: failing.branches.remove(&branch.name),
          commits: page(&branch.commits, commit_page).map(summary).collect(),
        }
      })
      .collect()
  });
  let unassigned_page = if args.unassigned { paged } else { whole };
  let unassigned = args.branch.is_none().then(|| page(&grouping.unassigned, unassigned_page).map(summary).collect());

  Ok(StatusOutput {
    schema: SchemaVersion,
    repository: context.repository.clone(),
    prefix: context.prefix.clone(),
    prefix_source: context.prefix_source,
    head: Head {
      id: short.get(head_id).to_string(),
      branch: head_branch,
    },
    baseline: grouping.baseline_branch.clone(),
    branch_count: grouping.branches.len(),
    unassigned_count: grouping.unassigned.len(),
    forest: grouping.forest.order.clone(),
    branches,
    unassigned,
    stacks: stacks
      .iter()
      .map(|stack| StackSummary {
        next_step: steps.remove(&stack_readiness_key(&stack.root)),
        failing_checks: failing.stacks.remove(&stack.root),
        ..StackSummary::new(stack, grouping.branches.iter().flat_map(|branch| &branch.commits), &short)
      })
      .collect(),
    idle_issue_groups: grouping.idle_issue_groups.clone(),
    issue_group_problems: store_lines(&issue_groups.problems),
    idle_stack_parents: grouping.idle_stack_parents.clone(),
    stack_parent_problems: store_lines(&grouping.grouping.stack_parents.problems),
    idle_parked: grouping
      .grouping
      .parked
      .entries
      .keys()
      .filter(|name| !grouping.branches.iter().any(|branch| &branch.name == *name))
      .cloned()
      .collect(),
    unapplied: unapplied_summaries(context, &grouping)?,
    companions: if args.companions { companion_statuses(context, environment)? } else { Vec::new() },
  })
}

/// The status of every repository a need here can name (`companions::need_repositories`), each by its own context: its
/// branch prefix as the companion reader takes it (`companion_prefix`), the other options of this command
fn companion_statuses(context: &RepoContext, environment: &Environment) -> Result<Vec<CompanionStatus>, CliError> {
  let repositories = need_repositories(&context.git, &context.repository, &context.config()?);
  let statuses = repositories.into_iter().map(|(name, path)| {
    let prefix = companion_prefix(&context.git, &path, &context.prefix);
    let options = RepoOptions {
      repo: Some(Path::new(&path)),
      prefix: Some(&prefix),
      full_ids: !context.short_ids,
      no_cache: false,
    };
    let read = if Path::new(&path).is_dir() {
      RepoContext::resolve(environment, &options).and_then(|companion| status(&companion, &StatusArgs::default(), environment))
    } else {
      Err(CliError::new(ErrorCode::InvalidArguments, format!("{path} is gone")))
    };
    let (status, error) = match read {
      Ok(status) => (Some(Box::new(status)), None),
      Err(error) => (None, Some(error.message)),
    };
    CompanionStatus { name, path, status, error }
  });
  Ok(statuses.collect())
}

/// How each branch of a companion a need of `grouping` names stands, as the last sync of the companion left it; nothing
/// while no need names one, or the config can not be read
fn companion_needs_of(context: &RepoContext, grouping: &BranchGrouping) -> BTreeMap<String, NeedState> {
  let needed: Vec<String> = companion_targets(&grouping.grouping.needs.entries).into_iter().collect();
  if needed.is_empty() {
    return BTreeMap::new();
  }
  let Ok(config) = context.config() else {
    return BTreeMap::new();
  };
  unlanded_companions(&read_companion_needs(&context.git, &context.repository, &config, &context.prefix, &needed))
}

/// The landing needs of every branch of `facts` (and their footprints) into its view, on Space: one trial session of
/// every branch (`landing_needs_of`); whether they are known, a check that failed leaving them unknown
pub(crate) fn check_landing_needs(context: &RepoContext, facts: &mut OneShot) -> Result<bool, CliError> {
  if context.patronus_repository()?.is_none() {
    return Ok(false);
  }
  let needs = landing_needs_of(&context.git, &context.cache(), &context.repository, &context.prefix, &landed_commits(facts.view()))
    .inspect_err(|error| debug!(error = %format!("{error:#}"), "no landing needs"))
    .ok();
  let known = needs.is_some();
  if let Some(needs) = needs {
    facts.landing_needs(|_| Ok(needs));
  }
  Ok(known)
}

/// What `brd status` says each branch needs before its Safe Push starts, by branch: the declared needs of `declared`
/// first, then what the landing gate found (`found`, Space only)
fn with_declared_needs(found: Option<HashMap<String, Vec<LandingRefusal>>>, declared: &BTreeMap<String, Vec<LandingRefusal>>) -> LandingNeedsOf {
  let checked = found.is_some();
  let mut refusals = found.unwrap_or_default();
  for (name, declared) in declared.iter().filter(|(_, declared)| !declared.is_empty()) {
    refusals.entry(name.clone()).or_default().splice(0..0, declared.iter().cloned());
  }
  LandingNeedsOf { checked, refusals }
}

/// The refusals of the start of each branch `brd status` names
struct LandingNeedsOf {
  /// The landing gate ran (Space, no --brief): a branch it did not refuse needs nothing. Else only a declared need is known
  checked: bool,
  refusals: HashMap<String, Vec<LandingRefusal>>,
}

impl LandingNeedsOf {
  /// What `branch` needs: every refusal where the gate ran, else its declared needs, omitted without one
  fn of(&self, branch: &str) -> Option<&[LandingRefusal]> {
    match self.refusals.get(branch) {
      Some(refusals) => Some(refusals),
      None => self.checked.then_some(&[]),
    }
  }
}

/// An unapply of this repository keeps a branch of this name (`{prefix}/unapplied/<name>`), as the listing of the
/// grouping has it
pub(crate) fn unapplied_branch(grouping: &BranchGrouping, prefix: &str, name: &str) -> bool {
  grouping
    .listed
    .iter()
    .filter_map(|listed| strip_branch_namespace(&listed.name, prefix, BranchKind::Unapplied))
    .any(|branch| branch == name)
}

/// The route of the repository into master as the app's session decides it (`domain_policy::landing_route::route`),
/// over what the grouping read of git (the push URLs of its listing) and the setting of the command's config; GitHub is
/// not asked, so the gate of a push into a repository on GitHub waits for it, as the steps that need a pull request do
pub(crate) fn route_of_status(context: &RepoContext, grouping: &BranchGrouping) -> Result<LandingRoute, CliError> {
  let setting = context
    .config()?
    .landing()
    .map_err(|error| CliError::new(ErrorCode::InvalidArguments, format!("{error:#}")))?;
  let remote = LandingRemote {
    setting,
    patronus: LandingSetting::patronus_lands(setting, grouping.landing.patronus_host, grouping.landing.patronus_default),
    ..grouping.landing.clone()
  };
  Ok(route(&RouteFacts {
    remote: &remote,
    baseline: &grouping.baseline_branch,
    github: GitHubFacts::Pending,
    rules: TargetRules::Pending,
    refused: None,
    update: None,
    landing_in_flight: false,
  }))
}

/// The failing checks of the running robots `brd status` names, by branch and by the root of a whole stack
#[derive(Default)]
struct FailingChecksOf {
  branches: HashMap<String, Vec<FailingCheckSummary>>,
  stacks: HashMap<String, Vec<FailingCheckSummary>>,
}

/// The failing checks of the running robot (not one that cancels) of each branch and whole stack of `facts`, as the
/// Patronus view matches them (`BranchPatronus::robot_id`), of a branch without one the running Safe Push of another
/// subject that lands it (`lands_with`, `BranchPatronus::span`): one read for all of them (`read_failing_checks`)
fn failing_checks_of_status(context: &RepoContext, environment: &Environment, facts: &OneShot) -> FailingChecksOf {
  let running = |id: &Option<String>| {
    id.as_ref()
      .filter(|id| facts.robot(id).is_some_and(|robot| robot.status == PatronusRobotStatus::Running))
      .cloned()
  };
  let view = facts.view();
  let branches: Vec<(String, String)> = view
    .branches
    .iter()
    .filter_map(|(name, branch)| {
      let landing = branch.span.as_ref().map(|span| span.by.robot_id.clone());
      Some((name.clone(), running(&branch.robot_id).or_else(|| running(&landing))?))
    })
    .collect();
  let stacks: Vec<(String, String)> = view.stacks.iter().filter_map(|(root, stack)| Some((root.clone(), running(&stack.robot_id)?))).collect();
  let ids: Vec<String> = branches.iter().chain(&stacks).map(|(_, id)| id.clone()).collect::<BTreeSet<_>>().into_iter().collect();
  let read = read_failing_checks(context, environment, &ids);
  let summaries = |subjects: Vec<(String, String)>| -> HashMap<String, Vec<FailingCheckSummary>> {
    subjects
      .into_iter()
      .filter_map(|(subject, id)| Some((subject, read.get(&id)?.iter().map(FailingCheckSummary::from).collect())))
      .collect()
  };
  FailingChecksOf {
    branches: summaries(branches),
    stacks: summaries(stacks),
  }
}

/// The next step of every branch and whole stack of `table`, as the app's rows show it, over what `brd status` read
/// (`with_status_sources`)
fn next_steps_of_status(
  grouping: &BranchGrouping,
  table: &BranchTable,
  facts: &OneShot,
  head: Fact<RobotsHead>,
  needs_known: bool,
  declared: &BTreeMap<String, Vec<LandingRefusal>>,
  route: &LandingRoute,
) -> HashMap<String, NextStepSummary> {
  with_status_sources(grouping, table, facts, head, needs_known, declared, route, next_steps)
    .into_iter()
    // off Patronus a row has no slot: nothing to say
    .filter(|(_, view)| view.step.kind != StepKind::Hidden)
    .map(|(key, view)| {
      let what = stack_root_of_readiness_key(&key).map_or_else(|| key.clone(), |root| Subject::whole_stack(root).words());
      (key, NextStepSummary::of_view(&view, &what, facts.robots()))
    })
    .collect()
}

/// What `decide` makes of the step sources of `table` over what `brd status` and `brd plan` read: the robots and how
/// Patronus answered (`head`), the Patronus view and its landing needs (`needs_known`: the check ran), the route of
/// the repository; no pull request, readiness or why a robot failed, which the steps that need them wait for
#[expect(clippy::too_many_arguments, reason = "what the commands read, each its own fact")]
pub(crate) fn with_status_sources<T>(
  grouping: &BranchGrouping,
  table: &BranchTable,
  facts: &OneShot,
  head: Fact<RobotsHead>,
  needs_known: bool,
  declared: &BTreeMap<String, Vec<LandingRefusal>>,
  route: &LandingRoute,
  decide: impl FnOnce(&StepSources<'_>) -> T,
) -> T {
  let rows = grouped_rows(table);
  let robots = RobotsView {
    head,
    robots: facts.robots().iter().map(|robot| (robot.id.clone(), robot.clone())).collect(),
    ..RobotsView::default()
  };
  let view_state = FactState::Fresh;
  let patronus = PatronusStanding::of(&robots.head, &view_state);
  let landing_needs = if needs_known { FactState::Fresh } else { FactState::Unknown };
  let pull_requests = PullRequestsView {
    head: Fact {
      state: FactState::Unknown,
      ..Fact::default()
    },
    ..PullRequestsView::default()
  };
  let robots_of = Robots::new(facts.robots());
  let baseline = LandedSection::default();
  let landed = LandedFacts {
    baseline: &baseline,
    view: Some(facts.view()),
    robots: &robots_of,
    pushed: None,
    branches: Some(&table.branches),
  };
  let landed = landed_states(table, &table.remote, &landed, &pull_requests);
  let readiness = |_: &str| None;
  let sources = StepSources {
    route,
    landing: &grouping.landing,
    table,
    remote: &table.remote,
    rows: &rows,
    view: facts.view(),
    robots: &robots,
    patronus: &patronus,
    landing_needs: &landing_needs,
    pull_requests: &pull_requests,
    open_pull_requests: &BTreeMap::new(),
    landed: &landed,
    readiness: &readiness,
    target: baseline_on_remote(&grouping.baseline_branch),
    view_stacks: None,
    // the view of its own table
    view_state: &view_state,
    declared,
  };
  decide(&sources)
}

fn store_lines(problems: &[StoreLineProblem]) -> Vec<StoreLine> {
  problems
    .iter()
    .map(|problem| StoreLine {
      line: problem.line.clone(),
      message: problem.message.clone(),
    })
    .collect()
}

/// Full ref -> commit id of the existing virtual branches, from the branches the grouping listed
fn virtual_tips(context: &RepoContext, grouping: &BranchGrouping) -> HashMap<String, String> {
  let namespace = format!("{}/virtual/", context.prefix.trim_end_matches('/'));
  grouping
    .listed
    .iter()
    .filter(|branch| branch.name.starts_with(&namespace))
    .map(|branch| (format!("refs/heads/{}", branch.name), branch.tip.clone()))
    .collect()
}

/// `brd status --brief`: `brd status` cut down to one line of facts per branch
pub fn status_brief(context: &RepoContext, args: &StatusArgs, environment: &Environment) -> Result<StatusBrief, CliError> {
  let full = status(context, args, environment)?;
  let branches = full.branches.map(|branches| {
    branches
      .into_iter()
      .map(|branch| BriefBranch {
        newest: branch.commits.into_iter().next().map_or_default(|commit| commit.subject),
        issue_key: branch.issue_key.filter(|key| *key != branch.name),
        issue_keys: branch.issue_keys,
        name: branch.name,
        commit_count: branch.commit_count,
        parent: branch.parent,
        parent_source: branch.parent_source,
        landed_by: branch.landed_by.map(|landed| BriefLandedBy {
          branch: landed.branch,
          whole_stack: landed.whole_stack,
          after: landed.after.len(),
        }),
        parked: branch.parked,
        blocked_by: branch.blocked_by,
        pr_base_changed: branch.pr_base_changed,
        problems: branch.problems,
        failing_checks: branch.failing_checks,
      })
      .collect()
  });
  Ok(StatusBrief {
    schema: SchemaVersion,
    repository: full.repository,
    prefix: full.prefix,
    prefix_source: full.prefix_source,
    head: full.head,
    baseline: full.baseline,
    branch_count: full.branch_count,
    unassigned_count: full.unassigned_count,
    forest: full.forest,
    branches,
    unassigned: full.unassigned.unwrap_or_default(),
    stacks: full.stacks,
    idle_issue_groups: full.idle_issue_groups,
    issue_group_problems: full.issue_group_problems,
    idle_stack_parents: full.idle_stack_parents,
    stack_parent_problems: full.stack_parent_problems,
    idle_parked: full.idle_parked,
    unapplied: full.unapplied,
  })
}
