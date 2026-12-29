//! Whether a failure in a running robot wakes the agent that waits for it (openspec/specs/cli/robot-watch/spec.md): a
//! failed test by its history on other branches and by its error, a failed compilation, another problem of a build. A
//! failure that others have too, or that looks like the machine and not like the code, waits for the retry of Patronus.
//!
//! The thresholds are measured on 30 hours of the IntelliJ monorepo (December 2026): 1171 failures of tests in 184
//! robots, a failure of a robot that merged counted as not its own, one that failed on the retry too as its own. A test
//! that fails on no other branch and with no error of the machine woke for 123 of its own and 52 others; one other
//! branch with the failure added 26 others and nothing of its own.

use std::collections::BTreeSet;

/// With fewer runs elsewhere, none of them failed, the history of a test says nothing (a new test, a renamed one). One
/// failure among them says enough: an exception that `TeamCity` lists as a test has no other runs
pub const MIN_HISTORY_RUNS: usize = 5;
/// On so many other branches a configuration that does not compile is broken itself. People break the compilation of
/// their own branches all the time, so a few of them say nothing
pub const BROKEN_CONFIGURATION_BRANCHES: usize = 10;
/// The lines of an error that say what failed; below them is the output of the test
const ERROR_LINES: usize = 6;
/// What an error of the machine, the network or the time says, in lower case: a test that only waits long enough, a
/// download, a disk, what an earlier test left behind
const ENVIRONMENT_ERRORS: [&str; 24] = [
  "timed out",
  "timeout",
  "unknownhostexception",
  "connection refused",
  "connection reset",
  "closedchannelexception",
  "connectexception",
  "socketexception",
  "could not install",
  "could not resolve",
  "could not download",
  "could not get",
  "searched in the following locations",
  "execution is failed",
  "no space left",
  "too many open files",
  "outofmemoryerror",
  "filesystemexception",
  "cannot create child file",
  "thread leaked",
  "uncaught exceptions",
  "non-idempotent computation",
  "air state reset",
  "driver error",
];

/// A run of the test, or of the build configuration, on some branch
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HistoryRun<'a> {
  /// Its order among the runs: the id of the build
  pub build: u64,
  /// None: the default branch
  pub branch: Option<&'a str>,
  /// On the default branch (master)
  pub baseline: bool,
  pub failed: bool,
}

/// What the runs on the branches of others say
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct History {
  pub runs: usize,
  /// The other branches with a failure, without the baseline
  pub branches: usize,
  pub baseline_failures: usize,
  /// The newest run on the baseline failed
  pub baseline_broken: bool,
}

/// A failed test, neither muted nor ignored in `TeamCity`
#[derive(Clone, Copy, Debug)]
pub struct FailedTest<'a> {
  /// None: it could not be read
  pub history: Option<History>,
  /// None: it could not be read
  pub error: Option<&'a str>,
  /// The retry of Patronus failed on it too
  pub again: bool,
}

/// What a failure does to the agent that waits
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
  Wake(Wake),
  Silent(Silent),
}

/// Why a failure wakes
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wake {
  /// It fails on no other branch
  OnlyHere { runs: usize },
  /// Too few runs elsewhere to tell
  LittleHistory { runs: usize },
  /// The history could not be read
  NoHistory,
  /// The retry failed too
  Again,
  /// The code does not compile
  Compilation,
}

/// Why a failure does not wake
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Silent {
  /// It fails on the branches of others too
  Elsewhere(History),
  /// It fails elsewhere, and the newest run of the baseline failed: the retry says nothing more
  BaselineBroken(History),
  /// The error is one of the machine, the network or the time
  Environment,
  /// The configuration does not compile on many branches of others
  ConfigurationBroken { branches: usize },
  /// Another problem of a build, until the retry has it too
  FirstProblem,
  /// The sources could not be checked out, or a build it needs failed
  NotTheCode,
}

/// The history without the runs on `robot_branch` and the other robots of its owner: the second robot of one broken
/// change would else find its own failure "elsewhere"
#[must_use]
pub fn history_of<'a>(runs: impl IntoIterator<Item = HistoryRun<'a>>, robot_branch: &str) -> History {
  let own = own_branches(robot_branch);
  let mut history = History::default();
  let mut branches = BTreeSet::new();
  let mut newest_baseline = None;
  for run in runs {
    if run.branch.is_some_and(|branch| own.contains(branch)) {
      continue;
    }
    history.runs += 1;
    if run.baseline {
      history.baseline_failures += usize::from(run.failed);
      if newest_baseline.is_none_or(|(build, _)| build < run.build) {
        newest_baseline = Some((run.build, run.failed));
      }
    } else if run.failed {
      branches.insert(run.branch);
    }
  }
  history.branches = branches.len();
  history.baseline_broken = newest_baseline.is_some_and(|(_, failed)| failed);
  history
}

/// The branches of the robots of one owner
enum OwnBranches<'a> {
  /// `refs/patronus/<owner>-`
  Of(&'a str),
  /// A robot of an application has no owner in its branch
  This(&'a str),
}

impl OwnBranches<'_> {
  fn contains(&self, branch: &str) -> bool {
    match self {
      Self::Of(prefix) => branch.starts_with(prefix),
      Self::This(own) => branch == *own,
    }
  }
}

/// `refs/patronus/<owner>-<robot id>/checks`, or `refs/patronus/<robot id>/checks` for an application
fn own_branches(robot_branch: &str) -> OwnBranches<'_> {
  const ROOT: &str = "refs/patronus/";
  const ROBOT_ID: usize = 36;
  robot_branch
    .strip_suffix("/checks")
    .and_then(|branch| branch.len().checked_sub(ROBOT_ID))
    .and_then(|end| robot_branch.get(..end))
    .filter(|prefix| prefix.len() > ROOT.len() && prefix.starts_with(ROOT))
    .map_or(OwnBranches::This(robot_branch), OwnBranches::Of)
}

/// A failed test
#[must_use]
pub fn triage_test(test: FailedTest<'_>) -> Verdict {
  let elsewhere = test.history.filter(|history| history.branches > 0 || history.baseline_failures > 0);
  if test.again {
    return match elsewhere {
      Some(history) if history.baseline_broken => Verdict::Silent(Silent::BaselineBroken(history)),
      _ => Verdict::Wake(Wake::Again),
    };
  }
  if let Some(history) = elsewhere {
    return Verdict::Silent(Silent::Elsewhere(history));
  }
  if test.error.is_some_and(is_environment_error) {
    return Verdict::Silent(Silent::Environment);
  }
  Verdict::Wake(match test.history {
    None => Wake::NoHistory,
    Some(History { runs, .. }) if runs < MIN_HISTORY_RUNS => Wake::LittleHistory { runs },
    Some(History { runs, .. }) => Wake::OnlyHere { runs },
  })
}

/// Whether the first lines of the error of a test blame the machine, the network or the time, not the code
#[must_use]
pub fn is_environment_error(error: &str) -> bool {
  let said = error.lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with("at ")).take(ERROR_LINES);
  said.map(str::to_lowercase).any(|line| ENVIRONMENT_ERRORS.iter().any(|known| line.contains(known)))
}

/// A problem of a failed build that no failed test explains
#[derive(Clone, Copy, Debug)]
pub struct FailedBuildProblem<'a> {
  /// The type `TeamCity` gives it
  pub kind: &'a str,
  pub details: &'a str,
  /// For a compilation: on how many branches of others the configuration does not compile; None: it could not be read
  pub broken_on: Option<usize>,
  /// The retry of Patronus has the problem too
  pub again: bool,
}

/// Whether the code did not compile. A failed `TestRunner` is a test that ended without a report, which Bazel reports
/// the same way
#[must_use]
pub fn is_compilation(kind: &str, details: &str) -> bool {
  kind == "TC_COMPILATION_ERROR" && !details.contains("\"TestRunner\"")
}

/// A problem of a failed build
#[must_use]
pub fn triage_build(problem: FailedBuildProblem<'_>) -> Verdict {
  match problem.kind {
    // the tests say it, or the build it needs does
    "TC_FAILED_TESTS" | "SNAPSHOT_DEPENDENCY_ERROR" | "SNAPSHOT_DEPENDENCY_ERROR_BUILD_PROCEEDS_TYPE" | "ARTIFACT_DEPENDENCY_ERROR"
    // git of an agent: it failed twice in seven robots that merged
    | "UPDATE_SOURCES" | "CHECKING_FOR_CHANGES_ERROR" => Verdict::Silent(Silent::NotTheCode),
    kind if problem.again || is_compilation(kind, problem.details) => match problem.broken_on {
      Some(branches) if !problem.again && branches >= BROKEN_CONFIGURATION_BRANCHES => Verdict::Silent(Silent::ConfigurationBroken { branches }),
      _ if is_compilation(kind, problem.details) => Verdict::Wake(Wake::Compilation),
      _ => Verdict::Wake(Wake::Again),
    },
    _ => Verdict::Silent(Silent::FirstProblem),
  }
}
