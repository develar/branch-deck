//! `brd robot`: the status of the Patronus robot of a virtual branch, as `brd safe-push` finds it, for an agent that
//! watches a robot the user started or restarted, and, when it failed or fails while it runs, why and which commits of
//! the checked-out branch it tested (`openspec/specs/branch/safe-push-failure-prompt/spec.md`): the same failure and commit map
//! as the app's Copy Prompt for Agent. Read only: no repository lock and no sync; the commit map compares the virtual
//! branch as the last sync built it. Its facts come through a one-shot session of the grouping (`SessionFacts`), each
//! read once: the robots to find the one of the branch, and for a merged Safe Push the pull requests (the robots beside
//! them with `--robot`), whose open ones the merge closes in the app (`closes`, listed, never closed by `bd`).

use crate::push_command::github_repository_of;
use crate::robot_list::keep_listed;
use crate::safe_push_command::{RobotSummary, patronus_error, robot_summary};
use crate::session_facts::{SessionFacts, listed_robots};
use crate::status::grouping_table;
use bd_core::bd_command::{CLI_NAME, bd_command, shell_word};
use bd_core::branch_view::read_grouping;
use bd_core::context::{Environment, RepoContext};
use bd_core::error::CliError;
use bd_core::output::{SchemaVersion, ShortIds};
use bd_core::services::{BdServices, github_service, patronus_client, patronus_service};
use bd_core::stack_summary::whole_stack;
use domain_policy::facts::Repository;
use domain_policy::holds::is_active;
use domain_policy::landed::{Landing, Of, pull_requests_to_close};
use domain_policy::robot_match::RobotIndex;
use domain_policy::shown::extends;
use domain_policy::stack::{WholeStack, build_ancestors};
use domain_types::branch_names::to_final_branch_name;
use domain_types::error::ErrorCode;
use domain_types::landing::Subject;
use domain_types::patronus::{PatronusPushMode, PatronusRobot, PatronusRobotDetails, PatronusRobotStatus};
use domain_types::pull_request::PullRequestAvailability;
use domain_types::robot_failure::{FailedBuild, FailedCheck, OmittedFailures, RobotCommit, RobotCommitState, RobotFailure, RobotFailureKind, RobotFailureProblem};
use operations::needs::{FactNeed, RobotsOf};
use patronus::service::PatronusService;
use patronus::teamcity_cli::{PROCESS_TIMEOUT, TeamCityCli};
use patronus::token::find_token;
use repository_model::branch_table::BranchTable;
use repository_model::derive::landed_subject;
use repository_model::table::TableState;
use robot_watch::event::WatchEvent;
use robot_watch::source::{ReadCause, Sources};
use robot_watch::state::{StateDir, WatchState};
use robot_watch::target::robot_id;
use robot_watch::watch::{Clock, MAX_FAILURES, PAUSE, Wait};
use schemars::JsonSchema;
use serde::Serialize;
use std::collections::HashMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use sync_core::github_repository::GitHubRepository;
use sync_core::patronus::PatronusRepository;
use sync_core::robot_commits::robot_failure_report;
use sync_core::stack_branch::read_stack_branches;
use sync_utils::timestamp::unix_now;
use tokio::runtime::Runtime;

#[derive(Debug, Clone, Default, clap::Args)]
#[expect(clippy::struct_excessive_bools, reason = "independent flags of the command line")]
pub struct RobotArgs {
  /// The branch the robot runs on. Without it `--robot --wait` waits for any robot, in any directory
  #[arg(required_unless_present = "robot")]
  pub branch: Option<String>,
  /// Also the failed builds of a failure: their problems, failed tests with messages and, through the `teamcity` CLI
  /// when it is logged in, the log tails; a few seconds
  #[arg(long)]
  pub full: bool,
  /// This robot instead of the newest one of the branch: its id, or the URL of its page
  #[arg(long, value_name = "ID")]
  pub robot: Option<String>,
  /// The robot of the whole stack of the branch, as `brd safe-push --whole-stack` starts it: on the stack branch
  /// `{prefix}/stack/<root>` of its top-level root, or for a straight chain on its last branch
  #[arg(long)]
  pub whole_stack: bool,
  /// Wait until something happens to the robot that has to be acted on, then print it: a test or a build the change
  /// broke, while the robot still runs, a failure that passed on the retry, or its end. `next` waits on. It takes
  /// hours: run it in the background
  #[arg(long)]
  pub wait: bool,
  /// With `--wait`: go on from the state that the last wait printed as `after`, so nothing is told twice
  #[arg(long, value_name = "FILE", requires = "wait")]
  pub after: Option<PathBuf>,
  /// With `--wait`: a JSON line on stderr for every reading and every decision, for a tool that follows the wait
  #[arg(long, requires = "wait")]
  pub progress: bool,
}

/// `brd robot --robot <id> --wait`, without a branch
#[derive(Debug, Serialize, JsonSchema)]
pub struct RobotWaitOutput {
  pub schema: SchemaVersion,
  pub robot: WaitedRobot,
  #[serde(flatten)]
  pub wait: WatchEvent,
}

/// The robot a wait was for
#[derive(Debug, Serialize, JsonSchema)]
pub struct WaitedRobot {
  pub id: String,
  pub url: String,
}

/// `brd robot`
#[derive(Debug, Serialize, JsonSchema)]
pub struct RobotOutput {
  pub schema: SchemaVersion,
  pub repository: String,
  pub prefix: String,
  pub branch: String,
  /// The robot of the branch (a running one first, then the newest of the last 7 days), or the one of `--robot`;
  /// `null` when the branch has none. A newer robot of a branch stacked on this one, or of the whole stack, wins: it
  /// builds this branch too. With `--whole-stack`, the robot of the whole stack
  pub robot: Option<RobotState>,
  /// The branch whose robot `robot` is, when a branch stacked on this one ran it; left out for the branch's own
  #[serde(skip_serializing_if = "Option::is_none")]
  pub robot_branch: Option<String>,
  /// The root of the stack whose stack branch `robot` runs on (`{prefix}/stack/<root>`): a Safe Push of the whole stack,
  /// which builds every branch of it; left out for a robot of a branch
  #[serde(skip_serializing_if = "Option::is_none")]
  pub stack_root: Option<String>,
  /// Why the robot failed, or fails while it runs (a required check failed); left out otherwise
  #[serde(skip_serializing_if = "Option::is_none")]
  pub failure: Option<FailureOutput>,
  /// With a failure: the commits of the branch against those the robot tested, newest first, by the ids of the
  /// checked-out branch (the agent fixes those; no id the CI reports is local); left out for a robot of the whole stack,
  /// whose stack branch has no mapping notes
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub commits: Vec<RobotCommitOutput>,
  /// The robot's commit is not in the repository (started on another machine, or pruned): every commit is `unknown`
  #[serde(default, skip_serializing_if = "std::ops::Not::not")]
  pub source_missing: bool,
  /// The checked-out branch has commits of the branch that the virtual branch lacks (not synced since): they are not
  /// in `commits`
  #[serde(default, skip_serializing_if = "std::ops::Not::not")]
  pub virtual_behind_head: bool,
  /// With a failure: the checked-out branch, whose commits `commits` names; left out when HEAD is detached
  #[serde(skip_serializing_if = "Option::is_none")]
  pub head_branch: Option<String>,
  /// A merged Safe Push: the open pull requests of the branches it landed whole (a branch it is built on, every branch
  /// of its whole stack, its own unless it started from its comment), each holding nothing the branch lacks, which the app closes with a comment
  /// (`domain_policy::landed::pull_requests_to_close`); `bd` closes none. Compared with the tips the refs hold, no sync.
  /// Left out for a robot that didn't merge, off GitHub and while GitHub doesn't list the pull requests
  #[serde(skip_serializing_if = "Option::is_none")]
  pub closes: Option<Vec<ClosedPullRequest>>,
  /// The number of the open shown review of the branch this Safe Push lands a fix of: once it merged, its commits go
  /// onto the review (`brd request-review <branch>`, the app by itself) and its reviewers are asked again. Left out for
  /// a branch without one, a Dry Run, off GitHub and while GitHub doesn't list the pull requests
  #[serde(skip_serializing_if = "Option::is_none")]
  pub extends: Option<u32>,
  /// With `--wait`: what happened to the robot, as `events`, `silent`, `message`, `after` and `next`; left out for a
  /// robot that had ended before
  #[serde(flatten)]
  pub wait: Option<WatchEvent>,
}

/// An open pull request a landing landed all of (`closes`): of a merged Safe Push, of a push into the target
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct ClosedPullRequest {
  pub branch: String,
  pub number: u32,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct RobotState {
  #[serde(flatten)]
  pub summary: RobotSummary,
  /// Not finished yet (`running` or `canceling`): `brd robot <branch> --wait` waits for its end
  pub running: bool,
  /// It still runs, but Patronus says it will fail: a required check failed for good. A check of `failure` may yet pass
  /// on another attempt while this is left out
  #[serde(default, skip_serializing_if = "std::ops::Not::not")]
  pub failing: bool,
  /// The merge profile, which decides the checks; left out for the default checks of the target
  #[serde(skip_serializing_if = "Option::is_none")]
  pub profile: Option<RobotProfile>,
  /// The branch of `origin` the robot pushes into, e.g. `master`
  pub target: String,
  /// Unix seconds
  pub started_at: u32,
  /// Unix seconds; left out while it runs
  #[serde(skip_serializing_if = "Option::is_none")]
  pub finished_at: Option<u32>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub cancellation_reason: Option<String>,
  /// The GitHub pull request whose `/patronus` comment started the robot
  #[serde(skip_serializing_if = "Option::is_none")]
  pub pull_request: Option<RobotPullRequest>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct RobotProfile {
  /// What `brd safe-push --profile` takes
  pub id: String,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub name: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct RobotPullRequest {
  pub number: u32,
  pub url: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct FailureOutput {
  pub kind: FailureKind,
  /// The commit `TeamCity` built: the robot's commit rebased onto the target; a full id, not a local commit
  #[serde(skip_serializing_if = "Option::is_none")]
  pub test_revision: Option<String>,
  /// The commit of the target the robot rebased onto, a full id
  #[serde(skip_serializing_if = "Option::is_none")]
  pub target_revision: Option<String>,
  /// The failed checks by their last attempt; of a running robot also the running checks with a failed build
  pub checks: Vec<FailedCheckOutput>,
  /// The problems of severity error, e.g. a conflict of the rebase onto the target
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub problems: Vec<ProblemOutput>,
  /// With `--full`: the failed builds of the failed checks (never a composite one), those that failed not only on tests
  /// first
  #[serde(skip_serializing_if = "Option::is_none")]
  pub builds: Option<Vec<FailedBuildOutput>>,
  /// What the limits left out (5 builds, 40 test names, 20 test messages, each list whole when only one more; cut
  /// texts)
  pub omitted: OmittedOutput,
}

/// What failed, which decides the first step
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FailureKind {
  /// Checks failed: fix the branch
  Checks,
  /// Every failed check only failed to start its builds: the CI, not the branch; the user restarts the robot
  Infrastructure,
  /// Patronus detected a massive failure of tests or builds: the branch may break a core module, or the target is
  /// broken
  Massive,
  /// No check failed, but Patronus reports an error, e.g. the rebase onto the target conflicted (`brd update`)
  Patronus,
  /// Nothing failed and no error is reported: open the robot page
  Unknown,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct FailedCheckOutput {
  /// e.g. "Fast Tests"
  pub name: String,
  /// The `TeamCity` build configuration
  #[serde(skip_serializing_if = "Option::is_none")]
  pub build_configuration_id: Option<String>,
  /// The number of the last attempt, from 1
  pub attempt: u32,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub attempt_limit: Option<u32>,
  /// The `TeamCity` build id of the attempt (not the build number): `teamcity run log <build_id>`
  pub build_id: String,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub build_url: Option<String>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub failed_tests: Option<u32>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub failed_builds: Option<u32>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub failed_to_start: Option<u32>,
  /// Still running: more builds of it may fail
  #[serde(default, skip_serializing_if = "std::ops::Not::not")]
  pub running: bool,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct ProblemOutput {
  pub title: String,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub subsystem: Option<String>,
  /// Markdown, cut to 4 KB
  #[serde(skip_serializing_if = "Option::is_none")]
  pub details: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct FailedBuildOutput {
  /// The build configuration name, e.g. "Compile"
  pub name: String,
  /// e.g. "Product / Tests"
  #[serde(skip_serializing_if = "Option::is_none")]
  pub project: Option<String>,
  pub build_id: String,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub build_url: Option<String>,
  #[serde(default, skip_serializing_if = "std::ops::Not::not")]
  pub failed_to_start: bool,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub problems: Vec<BuildProblemOutput>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub failed_tests: Vec<FailedTestOutput>,
  /// The last messages of the build log, through the `teamcity` CLI; left out without it, and for a build that failed
  /// only on tests
  #[serde(skip_serializing_if = "Option::is_none")]
  pub log_tail: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct BuildProblemOutput {
  /// e.g. `TC_COMPILATION_ERROR`, `TC_EXIT_CODE`, `TC_FAILED_TESTS`
  #[serde(skip_serializing_if = "Option::is_none")]
  pub kind: Option<String>,
  pub details: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct FailedTestOutput {
  /// e.g. `com.intellij.FooTest.testBar`
  pub name: String,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub url: Option<String>,
  /// The failure message and stack trace, cut to 60 lines; left out beyond the messages read
  #[serde(skip_serializing_if = "Option::is_none")]
  pub message: Option<String>,
  /// The test failed in an earlier build already (`TeamCity`'s `firstFailed`, through the `teamcity` CLI): likely not
  /// caused by the branch; left out when unknown
  #[serde(skip_serializing_if = "Option::is_none")]
  pub first_failed_before: Option<bool>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct OmittedOutput {
  /// Failed builds beyond the limit: never 1, a list one longer than its limit is given whole
  pub builds: u32,
  /// Failed tests beyond the limit of names: never 1, as `builds`
  pub tests: u32,
  /// Failed tests listed without their message
  pub messages: u32,
  /// Some text (a message, problem details, a log) was cut
  pub truncated: bool,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct RobotCommitOutput {
  /// The commit of the checked-out branch; left out for a commit only the robot had (`removed`, `landed`)
  #[serde(skip_serializing_if = "Option::is_none")]
  pub commit: Option<String>,
  /// The subject of the commit of the checked-out branch, with its `(prefix)`; of a commit only the robot had, without
  pub subject: String,
  /// Unix seconds
  pub author_time: u32,
  /// The virtual branch of the commit: the robot's, or an ancestor of a stacked branch (its robot builds the whole
  /// stack); left out for a commit only the robot had
  #[serde(skip_serializing_if = "Option::is_none")]
  pub branch: Option<String>,
  pub state: CommitState,
}

/// A commit of the branch against the robot's commits
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CommitState {
  /// The robot tested this commit as it is
  Tested,
  /// A copy on a newer baseline with the same changes: tested
  Rebased,
  /// Changed (amended) since the robot ran: not tested as it is
  Changed,
  /// Added after the robot ran: not tested
  Added,
  /// The robot had it, the branch no longer has it
  Removed,
  /// The robot had it, and the baseline has it now
  Landed,
  /// The robot's commits are unknown (`source_missing`)
  Unknown,
}

/// `brd robot <branch> --wait`: the answer of `robot` once something happened to the robot it found (`robot_watch`), with
/// what happened. A robot started meanwhile does not take its place
///
/// # Errors
/// Those of `robot` and of the wait; a read that may be retried only after `MAX_FAILURES` of them in a row
pub fn robot_after_wait(context: &RepoContext, args: &RobotArgs, environment: &Environment, clock: &mut dyn Clock) -> Result<RobotOutput, CliError> {
  // the failed builds are read once, at the end
  let first = RobotArgs { full: false, ..args.clone() };
  let mut failures = 0;
  let found = loop {
    match robot(context, &first, environment) {
      Ok(output) => break output,
      Err(error) if error.code.retryable() && failures < MAX_FAILURES => failures += 1,
      Err(error) => return Err(error),
    }
    clock.pause(PAUSE);
  };
  let Some(id) = found.robot.as_ref().filter(|state| state.running).map(|state| state.summary.id.clone()) else {
    return if args.full && found.robot.is_some() {
      robot(context, args, environment)
    } else {
      Ok(found)
    };
  };
  let branch = args.branch.as_deref().unwrap_or_default();
  let next = |after: &Path| {
    let command = format!("{} robot {}", context.bd, shell_word(branch));
    wait_command(&command, args, &id, after)
  };
  let wait = wait_for(&id, args, environment, context.runtime()?, clock, &next)?;
  let output = robot(context, &RobotArgs { robot: Some(id), ..args.clone() }, environment)?;
  Ok(RobotOutput { wait: Some(wait), ..output })
}

/// `brd robot --robot <id> --wait` without a branch: any robot, outside its repository too
///
/// # Errors
/// `invalid_arguments` without `--wait`; those of the wait
pub fn wait_for_robot(args: &RobotArgs, environment: &Environment, clock: &mut dyn Clock) -> Result<RobotWaitOutput, CliError> {
  let invalid = |message: String| CliError::new(ErrorCode::InvalidArguments, message);
  if !args.wait || args.whole_stack || args.full {
    return Err(invalid(
      "Without a branch only `--robot <id> --wait` works: name the branch to see how its robot compares with it".to_string(),
    ));
  }
  let id = robot_id(args.robot.as_deref().unwrap_or_default()).map_err(invalid)?;
  let runtime = tokio::runtime::Builder::new_multi_thread()
    .enable_all()
    .build()
    .map_err(|e| CliError::new(ErrorCode::GitError, format!("Cannot start the runtime: {e}")))?;
  let bd = bd_command(environment).map_or_else(|_| CLI_NAME.to_string(), |bd| bd.for_shell());
  let next = |after: &Path| wait_command(&format!("{bd} robot"), args, &id, after);
  let wait = wait_for(&id, args, environment, &runtime, clock, &next)?;
  Ok(RobotWaitOutput {
    schema: SchemaVersion,
    robot: WaitedRobot {
      url: patronus_client(environment).robot_url(&id),
      id,
    },
    wait,
  })
}

fn wait_command(command: &str, args: &RobotArgs, id: &str, after: &Path) -> String {
  let flags = [(args.whole_stack, " --whole-stack"), (args.full, " --full")];
  let flags: String = flags.into_iter().filter(|(set, _)| *set).map(|(_, flag)| flag).collect();
  format!("{command}{flags} --robot {id} --wait --after {}", shell_word(&after.display().to_string()))
}

fn wait_for(id: &str, args: &RobotArgs, environment: &Environment, runtime: &Runtime, clock: &mut dyn Clock, next: &dyn Fn(&Path) -> String) -> Result<WatchEvent, CliError> {
  let invalid = |message: String| CliError::new(ErrorCode::InvalidArguments, message);
  let home = environment.home.clone().ok_or_else(|| invalid("No home directory for the state of the wait".to_string()))?;
  let state = match &args.after {
    Some(path) => WatchState::load(path, id).map_err(invalid)?,
    None => WatchState::new(id.to_string()),
  };
  let states = StateDir::of_home(&home);
  let space_token = environment.space_token.clone();
  let sources = Sources::new(
    patronus_client(environment),
    move || find_token(Some(&home), space_token.clone(), unix_now()),
    environment.teamcity.clone(),
  );
  let wait = Wait {
    sources: &sources,
    states: &states,
    runtime,
    clock,
    next,
    progress: &mut |progress| {
      if let Some(line) = progress.line(args.progress) {
        let _ = writeln!(std::io::stderr().lock(), "{line}");
      }
    },
  };
  wait.run(state).map_err(|error| {
    let code = match error.cause {
      ReadCause::SignedOut => ErrorCode::NotLoggedIn,
      ReadCause::Transient => ErrorCode::PatronusError,
      ReadCause::Permanent => ErrorCode::InvalidArguments,
    };
    CliError::new(code, error.message)
  })
}

/// `brd robot <branch>`
///
/// # Errors
/// An unknown branch, a repository Patronus does not land, no sign-in, or what Patronus refuses
pub fn robot(context: &RepoContext, args: &RobotArgs, environment: &Environment) -> Result<RobotOutput, CliError> {
  let name = args.branch.as_deref().unwrap_or_default();
  // the name must be one a virtual branch can have
  to_final_branch_name(&context.prefix, name).map_err(|e| CliError::new(ErrorCode::InvalidArguments, format!("{e:#}")))?;
  let service = Arc::new(patronus_service(environment)?);
  let space = context
    .patronus_repository()?
    .ok_or_else(|| CliError::new(ErrorCode::NotPatronus, "Patronus does not land the repository: it has no robots of it"))?;
  let runtime = context.runtime()?;
  let grouping = read_grouping(context, None)?;
  let has_row = grouping.branches.iter().any(|branch| branch.name == name);
  let mut output = RobotOutput {
    schema: SchemaVersion,
    repository: context.repository.clone(),
    prefix: context.prefix.clone(),
    branch: name.to_string(),
    robot: None,
    robot_branch: None,
    stack_root: None,
    failure: None,
    commits: Vec::new(),
    source_missing: false,
    virtual_behind_head: false,
    head_branch: None,
    closes: None,
    extends: None,
    wait: None,
  };

  // the branch and those stacked on it: the robot of a descendant builds this branch too
  let repo = Repository::of_grouping(&grouping.branches, &grouping.grouping.parked.entries);
  let descendants: Vec<&str> = repo.order().filter(|candidate| build_ancestors(&repo, candidate).contains(&name)).collect();
  // the stack branches as they stand, without a sync (no git): the whole stack of a stack that forks
  let stacks = if has_row {
    let config = context.config()?;
    read_stack_branches(&context.prefix, &grouping, &context.cache(), config.resolve_mode()?, config.signing()?)
  } else {
    Vec::new()
  };
  let whole = if args.whole_stack {
    Some(whole_stack(&grouping.branches, &grouping.grouping.parked.entries, &stacks, name)?)
  } else {
    None
  };
  // the stack that forks the branch is a branch of: the robot of the whole stack builds it too
  let stack = stacks.iter().find(|stack| stack.members.iter().any(|member| member == name));
  // the robots as the app's session reads them (kept for `brd status`): the user's, and whoever started them those of
  // the pushed branches whose robot builds this branch, it, those stacked on it and the stack branch of its stack
  let mut listed = None;
  let robot_id = if let Some(target) = &args.robot {
    // the id as it is: Patronus says whether it knows it
    robot_id(target).unwrap_or_else(|_| target.clone())
  } else {
    let services = bd_services(context, environment, &service, &space, None);
    let mut facts = SessionFacts::new(context, TableState::default(), BranchTable::default(), services.sources());
    let branches = std::iter::once(name)
      .chain(descendants.iter().copied())
      .filter_map(|branch| to_final_branch_name(&context.prefix, branch).ok());
    let mut sources: Vec<String> = branches
      .chain(stack.map(|stack| stack.branch_name.clone()))
      .filter(|source| grouping.remote_tips.contains_key(source))
      .collect();
    sources.dedup();
    facts.read(context, &[FactNeed::Robots(RobotsOf::Sources(sources.clone()))])?;
    let robots = listed.insert(listed_robots(&facts.session)?.to_vec());
    keep_listed(context, &service, &space, robots, &sources);
    let index = RobotIndex::new(robots);
    let local_tips: HashMap<&str, &str> = grouping.listed.iter().map(|branch| (branch.name.as_str(), branch.tip.as_str())).collect();
    let robot_of = |branch: &str| {
      let full = to_final_branch_name(&context.prefix, branch).ok()?;
      index.branch_robot(branch, local_tips.get(full.as_str()).copied(), grouping.remote_tips.get(&full).map(String::as_str))
    };
    let stack_robot = stack.and_then(|stack| index.stack_robot(&stack.root, stack.tip.as_deref(), grouping.remote_tips.get(&stack.branch_name).map(String::as_str)));
    let found = match &whole {
      Some(WholeStack::Forking { .. } | WholeStack::Unbuilt { .. }) => stack_robot.map(|robot| (None, robot)),
      Some(WholeStack::Chain { leaf, .. }) => robot_of(leaf).map(|robot| ((*leaf != name).then_some(*leaf), robot)),
      None => {
        let own = robot_of(name);
        // the newest robot of a descendant or of the whole stack, when it started after the branch's own
        descendants
          .iter()
          .filter_map(|branch| robot_of(branch).map(|robot| (Some(*branch), robot)))
          .chain(stack_robot.map(|robot| (None, robot)))
          .filter(|(_, robot)| own.is_none_or(|own| robot.start_time > own.start_time))
          .max_by_key(|(_, robot)| robot.start_time)
          .or_else(|| own.map(|robot| (None, robot)))
      }
    };
    match found {
      Some((branch, robot)) => {
        output.robot_branch = branch.map(str::to_string);
        robot.id.clone()
      }
      None if has_row => return Ok(output),
      // a branch that landed has no row, but its robot still tells so: a name with neither is unknown
      None => return Err(unknown_branch(name, &grouping.baseline_branch)),
    }
  };
  let details = runtime.block_on(service.robot_details(&context.prefix, &robot_id)).map_err(patronus_error)?;
  check_robot_of(&context.bd, &details.robot, name, &descendants, stack.map(|stack| stack.root.as_str()), whole.as_ref())?;
  if let Some(other) = details.robot.branch_name.as_deref().filter(|other| *other != name) {
    output.robot_branch = Some(other.to_string());
  }
  output.stack_root.clone_from(&details.robot.stack_root);
  output.robot = Some(robot_state(context, &details));
  let merged = details.robot.status == PatronusRobotStatus::Success;
  let running = matches!(details.robot.status, PatronusRobotStatus::Running | PatronusRobotStatus::Canceling);
  if (merged || running) && details.robot.push_mode != PatronusPushMode::DryRun {
    let table = grouping_table(context, &grouping, &stacks);
    // the branch the robot runs on: its own, or the one stacked on it whose robot it is
    let branch = output.robot_branch.clone().unwrap_or_else(|| name.to_owned());
    let listing = listing_of(context, environment, (&service, &space), table, listed, &details.robot, &branch);
    output.closes = listing.as_ref().filter(|_| merged).map(|listing| listing.closes.clone());
    output.extends = listing.and_then(|listing| listing.extends);
  }

  let Some(mut failure) = failure(runtime, &service, context, &details, args.full, environment)? else {
    return Ok(output);
  };
  // a robot of a temporary ref (the IDE, the CLI) was matched by the tip of this branch: its commits are this branch's.
  // A robot of the whole stack built the commits of every member of it
  let ancestors = if let Some(root) = failure.robot.stack_root.as_deref() {
    stacks.iter().find(|stack| stack.root == root).map_or_default(|stack| stack.members.clone())
  } else {
    let robot_branch = failure.robot.branch_name.get_or_insert_with(|| name.to_string()).clone();
    build_ancestors(&repo, &robot_branch).into_iter().map(str::to_string).collect()
  };
  let report = robot_failure_report(&context.git, &context.repository, &context.prefix, &ancestors, &grouping.baseline_branch, failure)?;
  if let Some(map) = report.commits {
    let short = context.short_ids(map.commits.iter().filter_map(|commit| commit.local_id.as_deref()));
    output.commits = map.commits.iter().map(|commit| commit_output(commit, &short)).collect();
    output.source_missing = map.source_missing;
    output.virtual_behind_head = map.virtual_behind_head;
  }
  output.head_branch = report.head_branch;
  output.failure = Some(failure_output(report.failure));
  Ok(output)
}

/// The services of `brd robot` with the Space repository and, for the pull requests, the GitHub repository it resolved
fn bd_services(context: &RepoContext, environment: &Environment, service: &Arc<PatronusService>, space: &PatronusRepository, github: Option<GitHubRepository>) -> BdServices {
  BdServices {
    patronus: Some(Arc::clone(service)),
    space: Some(space.clone()),
    github_repository: github,
    ..BdServices::new(context, Arc::new(github_service(context, environment)))
  }
}

/// The open pull requests the merge of `robot` closes, as the app decides them (`domain_policy::landed::
/// pull_requests_to_close`): what it landed by the Patronus view of the user's robots over `table`, the table of the
/// grouping, and the pull requests GitHub lists, read as the app's session reads them, side by side in one round of the
/// one-shot session (the robots only when this command listed none: `listed`); `None` off GitHub and while GitHub lists
/// none. `bd` closes none
/// What the listing of the pull requests says of a robot that merged or runs (`listing_of`)
struct RobotListing {
  /// Of a merged one: the open pull requests of the branches it landed whole, but the one it started from
  closes: Vec<ClosedPullRequest>,
  /// The open shown review of its branch whose fix it lands (`domain_policy::shown::extends`)
  extends: Option<u32>,
}

fn listing_of(
  context: &RepoContext,
  environment: &Environment,
  (service, space): (&Arc<PatronusService>, &PatronusRepository),
  table: BranchTable,
  listed: Option<Vec<PatronusRobot>>,
  robot: &PatronusRobot,
  branch: &str,
) -> Option<RobotListing> {
  let repository = github_repository_of(context, &context.config().ok()?).ok()??;
  let services = bd_services(context, environment, service, space, Some(repository));
  let mut facts = SessionFacts::new(context, TableState::default(), table, services.sources());
  let needs: &[FactNeed] = if listed.is_some() {
    &[FactNeed::PullRequests]
  } else {
    &[FactNeed::Robots(RobotsOf::Subject(Subject::branch(branch))), FactNeed::PullRequests]
  };
  facts.read(context, needs).ok()?;
  let pull_requests = facts.session.facts().pull_requests.view();
  if !matches!(pull_requests.head.value, Some(PullRequestAvailability::Available { .. })) {
    return None;
  }
  let pull_requests = pull_requests.clone();
  let extends = (robot.stack_root.is_none())
    .then(|| pull_requests.shown_reviews.get(branch))
    .flatten()
    .filter(|review| extends(review, robot))
    .map(|review| review.pull_request.number);
  if robot.status != PatronusRobotStatus::Success {
    return Some(RobotListing { closes: Vec::new(), extends });
  }
  let mut robots = match listed {
    Some(robots) => robots,
    None => listed_robots(&facts.session).ok()?.to_vec(),
  };
  if !robots.iter().any(|known| known.id == robot.id) {
    robots.push(robot.clone());
  }
  facts.know_robots(robots);
  let table = facts.session.facts().table.value()?;
  let landed = facts.session.view().landed_by_robot.get(&robot.id).map_or(&[][..], Vec::as_slice);
  let closes = pull_requests_to_close(&Landing::Robot { robot, landed }, |branch| {
    table
      .branch(branch)
      .map(|found| landed_subject(table, &table.remote, Of::Branch(&found.name), Some(&pull_requests)))
  });
  Some(RobotListing {
    closes: closes
      .into_iter()
      .map(|close| ClosedPullRequest {
        branch: close.branch,
        number: close.number,
      })
      .collect(),
    extends,
  })
}

/// A robot of `--robot` must build the branch: its own, of a branch stacked on it, or of the whole stack it is a branch
/// of (`stack_root`); with `--whole-stack`, the robot of the whole stack. What the robot tests is its subject
/// (`Subject::of_robot`); a robot of a temporary ref was matched by its tip. `bd` names the repository (`RepoContext::bd`)
/// in the command of the robot's own subject
fn check_robot_of(bd: &str, robot: &PatronusRobot, name: &str, descendants: &[&str], stack_root: Option<&str>, whole: Option<&WholeStack<'_>>) -> Result<(), CliError> {
  let id = &robot.id;
  let Some(subject) = Subject::of_robot(robot) else {
    return Ok(());
  };
  let builds = match (&subject, whole) {
    (Subject::WholeStack { root }, Some(WholeStack::Forking { root: whole_root } | WholeStack::Unbuilt { root: whole_root, .. })) => root == whole_root,
    (Subject::WholeStack { root }, _) => stack_root == Some(root.as_str()),
    (Subject::Branch { name: other }, Some(WholeStack::Chain { leaf, .. })) => other == leaf,
    (Subject::Branch { .. }, Some(WholeStack::Forking { .. } | WholeStack::Unbuilt { .. })) => false,
    (Subject::Branch { name: other }, None) => other == name || descendants.contains(&other.as_str()),
  };
  if builds {
    return Ok(());
  }
  let message = match &subject {
    Subject::WholeStack { root } => format!(
      "Robot {id} runs on {}, not on {name}: `{bd} robot {} --whole-stack --robot {id}`",
      subject.words(),
      shell_word(root)
    ),
    Subject::Branch { name: other } => format!("Robot {id} runs on {other}, not on {name}: `{bd} robot {} --robot {id}`", shell_word(other)),
  };
  Err(CliError::new(ErrorCode::InvalidArguments, message))
}

fn unknown_branch(name: &str, baseline: &str) -> CliError {
  CliError::new(
    ErrorCode::UnknownBranch,
    format!("No branch named {name:?} among the commits ahead of {baseline}, and no robot of it"),
  )
}

/// The failure of a robot that failed, or that runs with a failed required check; `None` otherwise. Fast from the
/// details just read (no request), or with `full` the failed builds too
fn failure(
  runtime: &Runtime,
  service: &PatronusService,
  context: &RepoContext,
  details: &PatronusRobotDetails,
  full: bool,
  environment: &Environment,
) -> Result<Option<RobotFailure>, CliError> {
  let robot = &details.robot;
  let fast = runtime.block_on(service.robot_failure(&context.prefix, &robot.id));
  let failed = match robot.status {
    PatronusRobotStatus::Failure => true,
    PatronusRobotStatus::Running => details.failing || fast.as_ref().is_ok_and(|failure| !failure.checks.is_empty()),
    _ => false,
  };
  if !failed {
    return Ok(None);
  }
  if !full {
    return fast.map(Some).map_err(patronus_error);
  }
  let teamcity = runtime.block_on(async {
    match &environment.teamcity {
      Some(binary) => TeamCityCli::open(binary.clone(), PROCESS_TIMEOUT).await,
      None => TeamCityCli::discover().await,
    }
  });
  runtime
    .block_on(service.robot_failure_full(&context.prefix, &robot.id, teamcity.as_ref()))
    .map(Some)
    .map_err(patronus_error)
}

fn robot_state(context: &RepoContext, details: &PatronusRobotDetails) -> RobotState {
  let robot = &details.robot;
  RobotState {
    summary: robot_summary(context, robot),
    running: is_active(robot),
    failing: is_active(robot) && details.failing,
    profile: details.profile_id.as_ref().map(|id| RobotProfile {
      id: id.clone(),
      name: details.profile_name.clone(),
    }),
    target: robot.target_branch.clone(),
    started_at: robot.start_time,
    finished_at: robot.finish_time,
    cancellation_reason: robot.cancellation_reason.clone(),
    pull_request: robot.pull_request.as_ref().map(|link| RobotPullRequest {
      number: link.number,
      url: link.url.clone(),
    }),
  }
}

fn failure_output(failure: RobotFailure) -> FailureOutput {
  let RobotFailure {
    kind,
    test_revision,
    target_revision,
    checks,
    problems,
    builds,
    omitted,
    ..
  } = failure;
  FailureOutput {
    kind: match kind {
      RobotFailureKind::Checks => FailureKind::Checks,
      RobotFailureKind::Infrastructure => FailureKind::Infrastructure,
      RobotFailureKind::Massive => FailureKind::Massive,
      RobotFailureKind::Patronus => FailureKind::Patronus,
      RobotFailureKind::Unknown => FailureKind::Unknown,
    },
    test_revision,
    target_revision,
    checks: checks.into_iter().map(check_output).collect(),
    problems: problems.into_iter().map(problem_output).collect(),
    builds: builds.map(|builds| builds.into_iter().map(build_output).collect()),
    omitted: omitted_output(&omitted),
  }
}

fn check_output(check: FailedCheck) -> FailedCheckOutput {
  FailedCheckOutput {
    name: check.name,
    build_configuration_id: check.build_configuration_id,
    attempt: check.attempt,
    attempt_limit: check.attempt_limit,
    build_id: check.build_id,
    build_url: check.build_url,
    failed_tests: check.failed_tests,
    failed_builds: check.failed_builds,
    failed_to_start: check.failed_to_start,
    running: check.running,
  }
}

fn problem_output(problem: RobotFailureProblem) -> ProblemOutput {
  ProblemOutput {
    title: problem.title,
    subsystem: problem.subsystem,
    details: problem.details,
  }
}

fn build_output(build: FailedBuild) -> FailedBuildOutput {
  FailedBuildOutput {
    name: build.name,
    project: build.project,
    build_id: build.build_id,
    build_url: build.build_url,
    failed_to_start: build.failed_to_start,
    problems: build
      .problems
      .into_iter()
      .map(|problem| BuildProblemOutput {
        kind: problem.kind,
        details: problem.details,
      })
      .collect(),
    failed_tests: build
      .failed_tests
      .into_iter()
      .map(|test| FailedTestOutput {
        name: test.name,
        url: test.url,
        message: test.message,
        first_failed_before: test.first_failed_before,
      })
      .collect(),
    log_tail: build.log_tail,
  }
}

const fn omitted_output(omitted: &OmittedFailures) -> OmittedOutput {
  OmittedOutput {
    builds: omitted.builds,
    tests: omitted.tests,
    messages: omitted.messages,
    truncated: omitted.truncated,
  }
}

fn commit_output(commit: &RobotCommit, short: &ShortIds) -> RobotCommitOutput {
  RobotCommitOutput {
    commit: commit.local_id.as_deref().map(|id| short.get(id).to_string()),
    subject: commit.subject.clone(),
    author_time: commit.author_time,
    branch: commit.branch.clone(),
    state: match commit.state {
      RobotCommitState::Tested => CommitState::Tested,
      RobotCommitState::Rebased => CommitState::Rebased,
      RobotCommitState::Changed => CommitState::Changed,
      RobotCommitState::Added => CommitState::Added,
      RobotCommitState::Removed => CommitState::Removed,
      RobotCommitState::Landed => CommitState::Landed,
      RobotCommitState::Unknown => CommitState::Unknown,
    },
  }
}
