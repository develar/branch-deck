//! What a wait ends with: what happened to the robot, as JSON for a tool and as a message for the agent it wakes

use domain_policy::failure_triage::{History, Silent, Wake};
use schemars::JsonSchema;
use serde::Serialize;
use std::path::PathBuf;

/// The lines of a message at most: it lands in the context of an agent that does something else
const MAX_MESSAGE_LINES: usize = 20;
/// The lines of the error of a failure
pub const MAX_ERROR_LINES: usize = 3;
/// The bytes of a line of an error: it can be a whole serialized object
const MAX_ERROR_LINE: usize = 200;

/// The end of a wait
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
pub struct WatchEvent {
  /// What happened since the last wait, the failures first
  pub events: Vec<Happened>,
  /// The failures that did not wake, each with why
  #[serde(skip_serializing_if = "Vec::is_empty")]
  pub silent: Vec<SilentFailure>,
  /// The same for an agent, at most 20 lines
  pub message: String,
  /// The state of this wait, for `--after`; left out once the robot ended
  #[serde(skip_serializing_if = "Option::is_none")]
  pub after: Option<PathBuf>,
  /// The command that waits on; left out once the robot ended
  #[serde(skip_serializing_if = "Option::is_none")]
  pub next: Option<String>,
}

/// One thing that happened to the robot
#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Happened {
  /// A test failed because of the change, as far as its history says
  TestFailed { failure: Failure },
  /// A build failed, not on a test
  BuildFailed { failure: Failure },
  /// A check failed, and without the `teamcity` CLI nothing says whether the change broke it
  CheckFailed { failure: Failure },
  /// No agent of `TeamCity` can run a queued build, for the 10 minutes before: the robot waits for it for ever
  NoAgent { name: String, url: String },
  /// A failure that was told passed on the retry, or Patronus ignores it
  NoLongerFails { name: String, why: String },
  /// A required check failed for good: the robot runs on and cannot succeed
  CannotSucceed { problems: Vec<String> },
  /// The robot ended
  Ended { status: EndStatus, problems: Vec<String> },
}

impl Happened {
  /// A failure to fix, which more of them may follow at once
  #[must_use]
  pub const fn is_failure(&self) -> bool {
    matches!(self, Self::TestFailed { .. } | Self::BuildFailed { .. } | Self::CheckFailed { .. })
  }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Failure {
  pub name: String,
  pub url: String,
  /// Why it wakes, with the numbers of the history
  pub why: String,
  /// The first lines of the error
  #[serde(skip_serializing_if = "Vec::is_empty")]
  pub error: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, JsonSchema)]
pub struct SilentFailure {
  pub name: String,
  pub why: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum EndStatus {
  Success,
  Failure,
  Canceled,
}

/// The robot in a message
#[derive(Clone, Copy, Debug)]
pub struct RobotName<'a> {
  pub name: &'a str,
  pub url: &'a str,
}

/// The first lines of an error, without the empty ones and the stack trace
#[must_use]
pub fn error_lines(error: &str) -> Vec<String> {
  let mut lines: Vec<String> = Vec::new();
  for line in error.lines().map(str::trim) {
    if line.starts_with("at ") && !lines.is_empty() {
      break;
    }
    if line.is_empty() {
      continue;
    }
    lines.push(cut(line));
    if lines.len() == MAX_ERROR_LINES {
      break;
    }
  }
  lines
}

/// `text` as one short line: `TeamCity` lists an exception as a test, whose name is then its message
fn cut(text: &str) -> String {
  let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
  if line.len() <= MAX_ERROR_LINE {
    return line;
  }
  format!("{}…", &line[..line.floor_char_boundary(MAX_ERROR_LINE)])
}

/// Why a failure wakes
#[must_use]
pub fn wake_words(wake: Wake) -> String {
  match wake {
    Wake::OnlyHere { runs } => format!("fails on no other branch in {}", counted(runs, "run", "runs")),
    Wake::LittleHistory { runs: 0 } => "not checked: no other branch ran it".to_string(),
    Wake::LittleHistory { runs } => format!("not checked: only {} on other branches", counted(runs, "run", "runs")),
    Wake::NoHistory => "not checked: TeamCity did not give its history".to_string(),
    Wake::Again => "the retry failed too".to_string(),
    Wake::Compilation => "the code does not compile".to_string(),
  }
}

/// Why a failure does not wake
#[must_use]
pub fn silent_words(silent: Silent) -> String {
  match silent {
    Silent::Elsewhere(history) => format!("{}; waits for the retry", elsewhere(history)),
    Silent::BaselineBroken(history) => format!("{}, and its last run in master failed", elsewhere(history)),
    Silent::Environment => "the error is of the machine, the network or the time; waits for the retry".to_string(),
    Silent::ConfigurationBroken { branches } => format!("does not compile on {branches} other branches; waits for the retry"),
    Silent::FirstProblem => "not a test and not the compilation; waits for the retry".to_string(),
    Silent::NotTheCode => "not the code".to_string(),
  }
}

/// "fails in master (2) and on 3 other branches, in 290 runs"
fn elsewhere(history: History) -> String {
  let master = (history.baseline_failures > 0).then(|| format!("in master ({})", history.baseline_failures));
  let branches = (history.branches > 0).then(|| format!("on {}", counted(history.branches, "other branch", "other branches")));
  let places: Vec<String> = master.into_iter().chain(branches).collect();
  format!("fails {}, in {}", places.join(" and "), counted(history.runs, "run", "runs"))
}

fn counted(count: usize, one: &str, many: &str) -> String {
  format!("{count} {}", if count == 1 { one } else { many })
}

/// What the agent reads
#[must_use]
pub fn message(robot: RobotName<'_>, events: &[Happened], silent: usize) -> String {
  let ended = events.iter().find_map(|event| match event {
    Happened::Ended { status, .. } => Some(*status),
    _ => None,
  });
  let state = match ended {
    None => "still runs",
    Some(EndStatus::Success) => "succeeded",
    Some(EndStatus::Failure) => "failed",
    Some(EndStatus::Canceled) => "was cancelled",
  };
  let mut head = vec![format!("The Patronus robot \"{}\" {state}: {}", cut(robot.name), robot.url)];
  let mut tail = Vec::new();
  let mut failures = Vec::new();
  for event in events {
    match event {
      Happened::TestFailed { failure } => failures.push(failure_lines("Failed test", failure)),
      Happened::BuildFailed { failure } => failures.push(failure_lines("Failed build", failure)),
      Happened::CheckFailed { failure } => failures.push(failure_lines("Failed check", failure)),
      Happened::NoLongerFails { name, why } => failures.push(vec![format!("No failure any more: {}: {why}. Stop the work on it.", cut(name))]),
      Happened::NoAgent { name, url } => failures.push(vec![format!("No agent can run the build {}, for 10 minutes now", cut(name)), format!("  {url}")]),
      Happened::CannotSucceed { problems } => {
        head.push("It cannot succeed any more: a required check failed.".to_string());
        head.extend(problems.iter().take(MAX_ERROR_LINES).map(|problem| format!("- {}", cut(problem))));
      }
      Happened::Ended { problems, .. } => head.extend(problems.iter().take(MAX_ERROR_LINES).map(|problem| format!("- {}", cut(problem)))),
    }
  }
  if silent > 0 {
    tail.push(format!(
      "{} looked flaky or broken elsewhere (`silent`).",
      counted(silent, "other failure", "other failures")
    ));
  }
  if ended.is_none() && events.iter().any(|event| matches!(event, Happened::NoAgent { .. })) {
    tail.push("Tell the user: the robot waits for it until its agents or its requirements change.".to_string());
  }
  if ended.is_none() && events.iter().any(Happened::is_failure) {
    // a failed check without TeamCity can be the flaky test of another team
    let sorted = events.iter().any(|event| matches!(event, Happened::TestFailed { .. } | Happened::BuildFailed { .. }));
    let start = if sorted {
      "Start the fix now."
    } else {
      "Find out first whether your change caused it. If so, start the fix now."
    };
    tail.push(format!("{start} When it is ready, propose to the user to cancel this robot and to start a new one."));
  }
  let mut room = MAX_MESSAGE_LINES.saturating_sub(head.len() + tail.len());
  let count = failures.len();
  let mut lines = head;
  for (index, failure) in failures.into_iter().enumerate() {
    // one line stays for the count of the rest
    let kept = usize::from(index + 1 < count);
    if failure.len() + kept > room {
      lines.push(format!("And {} more in `events`.", count - index));
      break;
    }
    room -= failure.len();
    lines.extend(failure);
  }
  lines.extend(tail);
  lines.join("\n")
}

fn failure_lines(what: &str, failure: &Failure) -> Vec<String> {
  let mut lines = vec![format!("{what}: {} ({})", cut(&failure.name), failure.why)];
  lines.extend(failure.error.iter().map(|line| format!("  {line}")));
  lines.push(format!("  {}", failure.url));
  lines
}
