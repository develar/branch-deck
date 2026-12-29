//! What a wait has told and decided. Each wait that ends with an event writes a new file, which its `next` names
//! (`--after`): a wait that starts from an older file tells again what a lost message said, and never leaves it out.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use sync_utils::atomic_file::{AtomicWrite, write_atomically};
use sync_utils::fs_retry;
use tracing::warn;

/// The states and the decisions, under the home directory
const STATE_DIR: &str = ".branch-deck/robot-watch";
/// Every decision of every wait with its numbers, one JSON object per line: what the thresholds are tuned on
const DECISIONS: &str = "decisions.jsonl";
/// A robot ran for hours: a state of a week ago is of none that runs
const KEPT: Duration = Duration::from_hours(7 * 24);

/// A failure as the wait knows it
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Known {
  /// The test, or the build configuration with its problem
  pub name: String,
  /// The builds it failed in: a second one is the retry
  pub builds: Vec<u64>,
  /// The agent was told
  pub told: bool,
  /// Why it wakes or stays silent, with the numbers
  pub why: String,
  /// The agent was told that it does not fail any more
  #[serde(default)]
  pub gone: bool,
}

/// A queued build that no agent can run
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stuck {
  /// Unix seconds of the first reading that saw it so
  pub since: u64,
  /// The agent was told
  pub told: bool,
}

/// The state of a wait for one robot
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WatchState {
  pub robot: String,
  /// The branch its checks run on, once read
  #[serde(default)]
  pub branch: Option<String>,
  /// By the id of the test and the configuration it ran in
  #[serde(default)]
  pub tests: BTreeMap<String, Known>,
  /// By the configuration and the type of the problem
  #[serde(default)]
  pub builds: BTreeMap<String, Known>,
  /// The queued builds that no agent can run, by their id
  #[serde(default)]
  pub stuck: BTreeMap<u64, Stuck>,
  /// The failed checks told without `TeamCity`
  #[serde(default)]
  pub checks: Vec<String>,
  /// The agent was told that the robot cannot succeed any more
  #[serde(default)]
  pub failing: bool,
}

impl WatchState {
  #[must_use]
  pub fn new(robot: String) -> Self {
    Self { robot, ..Self::default() }
  }

  /// The state that `--after` names, of `robot`
  ///
  /// # Errors
  /// What is wrong with the file, for the user
  pub fn load(path: &Path, robot: &str) -> Result<Self, String> {
    let content = std::fs::read(path).map_err(|e| format!("Cannot read the state of the wait {}: {e}", path.display()))?;
    let state: Self = serde_json::from_slice(&content).map_err(|e| format!("Not a state of a wait: {}: {e}", path.display()))?;
    if state.robot == robot {
      Ok(state)
    } else {
      Err(format!("The state {} is of the robot {}, not of {robot}", path.display(), state.robot))
    }
  }
}

/// Where the waits keep their states
#[derive(Clone, Debug)]
pub struct StateDir(PathBuf);

impl StateDir {
  #[must_use]
  pub fn of_home(home: &Path) -> Self {
    Self(home.join(STATE_DIR))
  }

  /// Writes `state` as a new file and removes those of a week ago
  ///
  /// # Errors
  /// What failed, for the user
  pub fn save(&self, state: &WatchState) -> Result<PathBuf, String> {
    let stamp = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |now| now.as_nanos());
    let path = self.0.join(format!("{}-{stamp}-{}.json", state.robot, std::process::id()));
    let failed = |e: std::io::Error| format!("Cannot write the state of the wait {}: {e}", path.display());
    std::fs::create_dir_all(&self.0).map_err(failed)?;
    let content = serde_json::to_vec(state).map_err(|e| failed(e.into()))?;
    write_atomically(&path, &content, AtomicWrite::default()).map_err(failed)?;
    self.prune();
    Ok(path)
  }

  fn prune(&self) {
    let Ok(entries) = std::fs::read_dir(&self.0) else { return };
    for entry in entries.flatten() {
      let old = entry
        .metadata()
        .and_then(|metadata| metadata.modified())
        .is_ok_and(|modified| modified.elapsed().is_ok_and(|age| age > KEPT));
      if old && let Err(e) = fs_retry::remove_file(entry.path()) {
        warn!(path = %entry.path().display(), error = %e, "cannot remove an old state of a wait");
      }
    }
  }

  /// Adds one decision to the log; a log that cannot be written never stops a wait
  pub fn log_decision(&self, decision: &Decision<'_>) {
    let written = serde_json::to_string(decision).map_err(std::io::Error::from).and_then(|line| {
      std::fs::create_dir_all(&self.0)?;
      let mut log = std::fs::OpenOptions::new().create(true).append(true).open(self.0.join(DECISIONS))?;
      log.write_all(format!("{line}\n").as_bytes())
    });
    if let Err(e) = written {
      warn!(error = %e, "cannot log a decision of a wait");
    }
  }
}

/// One line of the log of the decisions
#[derive(Debug, Serialize)]
pub struct Decision<'a> {
  /// Unix seconds
  pub at: u64,
  pub robot: &'a str,
  pub what: &'a str,
  pub builds: &'a [u64],
  pub wake: bool,
  pub why: &'a str,
}
