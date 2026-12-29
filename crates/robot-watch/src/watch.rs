//! The loop of a wait: a reading a minute until something happened that an agent has to act on

use crate::event::{EndStatus, Failure, Happened, RobotName, SilentFailure, WatchEvent, error_lines, message};
use crate::failed_builds::read_failed_builds;
use crate::failed_tests::{Builds, CountedTests, read_failed_tests};
use crate::queued_builds::read_queued_builds;
use crate::source::{ReadCause, ReadError, Robot, Sources, TeamCity};
use crate::state::{Decision, StateDir, WatchState};
use domain_types::patronus::PatronusRobotStatus;
use patronus::client::TeamCityCheckDto;
use serde::Serialize;
use std::path::Path;
use std::time::Duration;
use tokio::runtime::Runtime;
use tracing::{info, warn};

/// How long the wait pauses between two readings
pub const PAUSE: Duration = Duration::from_mins(1);
/// Failures that come this soon after the first one are told with it: one broken change fails many tests at once
pub const GATHER: Duration = Duration::from_mins(2);
/// How many readings in a row may fail before the wait gives up: a robot runs for hours, a network breaks off for
/// minutes
pub const MAX_FAILURES: u32 = 10;
/// The failures without a wake-up that an event lists
const MAX_SILENT: usize = 50;
/// The failed tests that name a failed check without `TeamCity`
const MAX_NAMES: usize = 3;

/// The time of a wait: a test moves its robot in `pause`
pub trait Clock {
  /// Unix seconds
  fn now(&self) -> u64;
  fn pause(&mut self, duration: Duration);
}

/// The time of the machine
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
  fn now(&self) -> u64 {
    u64::from(sync_utils::timestamp::unix_now())
  }

  fn pause(&mut self, duration: Duration) {
    std::thread::sleep(duration);
  }
}

/// What a wait says while it goes on
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "progress", rename_all = "snake_case")]
pub enum Progress {
  /// A reading ended
  Read {
    /// Unix seconds
    at: u64,
    robot: String,
    url: String,
    silent: Vec<SilentFailure>,
  },
  /// A failure was decided
  Decided { name: String, wake: bool, why: String },
  /// What the wait cannot do, once
  Note { text: String },
  /// A reading failed and is asked again
  Failed { error: String },
}

impl Progress {
  /// The line on stderr: JSON for a tool that follows every reading (`all`), else words, and nothing for a reading that
  /// ended well
  #[must_use]
  pub fn line(&self, all: bool) -> Option<String> {
    if all {
      return serde_json::to_string(self).ok();
    }
    match self {
      Self::Read { .. } => None,
      Self::Decided { name, wake, why } => Some(format!("{}: {name}: {why}", if *wake { "tells" } else { "silent" })),
      Self::Note { text } => Some(text.clone()),
      Self::Failed { error } => Some(format!("asks again: {error}")),
    }
  }
}

/// What a wait needs beside its state
pub struct Wait<'a> {
  pub sources: &'a Sources,
  pub states: &'a StateDir,
  pub runtime: &'a Runtime,
  pub clock: &'a mut dyn Clock,
  /// The command that waits on from a state
  pub next: &'a dyn Fn(&Path) -> String,
  pub progress: &'a mut dyn FnMut(Progress),
}

/// What the readings of one wait keep
#[derive(Default)]
struct Readings {
  teamcity: Option<TeamCity>,
  counted: CountedTests,
}

impl Wait<'_> {
  /// Reads the robot until something happened, and tells it once: the state it writes knows what was told.
  ///
  /// # Errors
  /// A reading that asking again cannot answer (no such robot, no sign-in), or one that failed `MAX_FAILURES` times in a
  /// row
  pub fn run(mut self, mut state: WatchState) -> Result<WatchEvent, ReadError> {
    let mut readings = Readings::default();
    let mut failures = 0;
    let mut happened: Vec<Happened> = Vec::new();
    let mut robot: Option<Robot> = None;
    let mut first = None;
    loop {
      match self.read(&mut state, &mut readings) {
        Ok((read, news)) => {
          failures = 0;
          let ended = read.status.is_finished();
          robot = Some(read);
          happened.extend(news);
          let now = self.clock.now();
          let since = first.get_or_insert(now);
          if happened.is_empty() {
            first = None;
          } else if ended || !happened.iter().all(Happened::is_failure) || now.saturating_sub(*since) >= GATHER.as_secs() {
            return self.event(&state, robot.as_ref(), happened);
          }
        }
        // what happened is told first: the next wait finds the same error
        Err(_) if !happened.is_empty() => return self.event(&state, robot.as_ref(), happened),
        Err(error) if error.cause == ReadCause::Transient && failures < MAX_FAILURES => {
          failures += 1;
          (self.progress)(Progress::Failed { error: error.message });
        }
        Err(error) => return Err(error),
      }
      self.clock.pause(if happened.is_empty() { PAUSE } else { GATHER });
    }
  }

  fn event(&self, state: &WatchState, robot: Option<&Robot>, happened: Vec<Happened>) -> Result<WatchEvent, ReadError> {
    let silent = silent_of(state);
    let (name, url) = robot.map_or(("", ""), |robot| (robot.name.as_str(), robot.url.as_str()));
    let ended = happened.iter().any(|event| matches!(event, Happened::Ended { .. }));
    let after = if ended {
      None
    } else {
      Some(self.states.save(state).map_err(|message| ReadError {
        message,
        cause: ReadCause::Permanent,
      })?)
    };
    Ok(WatchEvent {
      message: message(RobotName { name, url }, &happened, silent.len()),
      next: after.as_deref().map(self.next),
      after,
      events: happened,
      silent: silent.into_iter().take(MAX_SILENT).collect(),
    })
  }

  /// One reading: the robot, and what happened to it since `state`, which it brings up to date
  fn read(&mut self, state: &mut WatchState, readings: &mut Readings) -> Result<(Robot, Vec<Happened>), ReadError> {
    let robot = self.runtime.block_on(self.sources.robot(&state.robot))?;
    let ended = end_of(robot.status);
    let mut happened = Vec::new();
    // what failed in a robot that succeeded or was cancelled is nothing to fix
    if !matches!(ended, Some(EndStatus::Success | EndStatus::Canceled)) {
      match self.read_failures(state, readings, &robot) {
        Ok(failures) => happened = failures,
        // the end is told whatever TeamCity does
        Err(error) if ended.is_some() => warn!(error = %error.message, "the failures of an ended robot are not read"),
        Err(error) => return Err(error),
      }
    }
    if let Some(status) = ended {
      happened.push(Happened::Ended {
        status,
        // what a robot that succeeded or was cancelled warned of is nothing to fix
        problems: if status == EndStatus::Failure { robot.problems.clone() } else { Vec::new() },
      });
    } else if robot.failing && !state.failing {
      state.failing = true;
      happened.push(Happened::CannotSucceed {
        problems: failed_checks(&robot.checks).map(|check| check.label().to_string()).collect(),
      });
    }
    (self.progress)(Progress::Read {
      at: self.clock.now(),
      robot: robot.name.clone(),
      url: robot.url.clone(),
      silent: silent_of(state),
    });
    Ok((robot, happened))
  }

  fn read_failures(&mut self, state: &mut WatchState, readings: &mut Readings, robot: &Robot) -> Result<Vec<Happened>, ReadError> {
    // asked again until it answers: the user signs in after the note, and one slow answer must not cost hours
    if !matches!(readings.teamcity, Some(TeamCity::Ready { .. })) {
      let was_told = readings.teamcity.is_some();
      readings.teamcity = self.runtime.block_on(self.sources.teamcity(&robot.checks));
      if let Some(TeamCity::Unavailable { server }) = &readings.teamcity
        && !was_told
      {
        (self.progress)(Progress::Note {
          text: format!(
            "The teamcity CLI is not signed in to {server}, so nothing tells a flaky test from a broken one: the wait ends at every failed check. Sign in: teamcity auth login --server {server}"
          ),
        });
      }
    }
    match &readings.teamcity {
      // no check has a build yet
      None => Ok(Vec::new()),
      Some(TeamCity::Unavailable { .. }) => self.runtime.block_on(read_checks(self.sources, state, &robot.checks)),
      Some(TeamCity::Ready { cli, server }) => {
        let before = state.clone();
        let now = self.clock.now();
        let builds = robot.checks.iter().flat_map(|check| &check.attempts);
        let failed = self.runtime.block_on(async {
          if state.branch.is_none()
            && let Some(attempt) = builds.clone().next()
          {
            state.branch = Some(cli.build_branch(server, &attempt.build_id).await?.unwrap_or_default());
          }
          let builds = Builds {
            cli,
            server,
            branch: state.branch.as_deref().unwrap_or_default(),
            checks: &robot.checks,
          };
          let token = self.sources.token()?.value;
          let (mut happened, with_failed_test) = read_failed_tests(builds, (self.sources.patronus(), &token), &mut state.tests, &mut readings.counted).await?;
          happened.extend(read_failed_builds(builds, &with_failed_test, &mut state.builds).await?);
          happened.extend(read_queued_builds(builds, now, &mut state.stuck).await?);
          Ok::<_, ReadError>(happened)
        });
        // a reading that failed halfway tells nothing, so it must not count as told
        match failed {
          Ok(happened) => {
            self.log_decisions(state, &before);
            Ok(happened)
          }
          Err(error) => {
            *state = before;
            Err(error)
          }
        }
      }
    }
  }

  /// Every decision of a reading with its numbers, for the log and the progress
  fn log_decisions(&mut self, state: &WatchState, before: &WatchState) {
    let news = [(&state.tests, &before.tests), (&state.builds, &before.builds)];
    for (known, before) in news {
      for (_, failure) in known.iter().filter(|(key, failure)| before.get(*key).is_none_or(|before| before.builds != failure.builds)) {
        info!(name = failure.name, wake = failure.told, why = failure.why, "decided a failure of a robot");
        self.states.log_decision(&Decision {
          at: self.clock.now(),
          robot: &state.robot,
          what: &failure.name,
          builds: &failure.builds,
          wake: failure.told,
          why: &failure.why,
        });
        (self.progress)(Progress::Decided {
          name: failure.name.clone(),
          wake: failure.told,
          why: failure.why.clone(),
        });
      }
    }
  }
}

/// Without `TeamCity`: every check with a failed attempt, once, with the tests Patronus names
async fn read_checks(sources: &Sources, state: &mut WatchState, checks: &[TeamCityCheckDto]) -> Result<Vec<Happened>, ReadError> {
  let mut happened = Vec::new();
  let mut told = Vec::new();
  for check in checks {
    let label = check.label();
    let Some(attempt) = check.attempts.iter().filter(|attempt| attempt.status == "FAILURE").max_by_key(|attempt| attempt.number) else {
      continue;
    };
    if state.checks.iter().any(|known| known == label) {
      continue;
    }
    let tests: Vec<String> = match &attempt.id {
      Some(id) => {
        let details = sources.patronus().get_attempt_details(&sources.token()?.value, id).await?;
        let tests = details.builds.into_iter().flat_map(|build| build.failed_tests);
        tests.filter(|test| !test.is_ignored_failure).map(|test| test.name).take(MAX_NAMES).collect()
      }
      None => Vec::new(),
    };
    told.push(label.to_string());
    happened.push(Happened::CheckFailed {
      failure: Failure {
        name: label.to_string(),
        url: attempt.build_url.clone().unwrap_or_default(),
        why: "not checked: the teamcity CLI is not signed in".to_string(),
        error: error_lines(&tests.join("\n")),
      },
    });
  }
  state.checks.extend(told);
  Ok(happened)
}

fn silent_of(state: &WatchState) -> Vec<SilentFailure> {
  let known = state.tests.values().chain(state.builds.values());
  known
    .filter(|failure| !failure.told)
    .map(|failure| SilentFailure {
      name: failure.name.clone(),
      why: failure.why.clone(),
    })
    .collect()
}

const fn end_of(status: PatronusRobotStatus) -> Option<EndStatus> {
  match status {
    PatronusRobotStatus::Success => Some(EndStatus::Success),
    PatronusRobotStatus::Failure => Some(EndStatus::Failure),
    PatronusRobotStatus::Canceled => Some(EndStatus::Canceled),
    PatronusRobotStatus::Running | PatronusRobotStatus::Canceling | PatronusRobotStatus::Unknown => None,
  }
}

fn failed_checks(checks: &[TeamCityCheckDto]) -> impl Iterator<Item = &TeamCityCheckDto> {
  checks.iter().filter(|check| check.status == "FAILURE")
}
