//! `brd agents wait` (openspec/specs/cli/agents/spec.md, "wait"; docs/design/agent-runs.md, "The waiters"): the ends a
//! cursor was not told of. The supervisor appends each end to `ends.jsonl` after its record; the waiter watches the
//! agents directory (`sync_utils::dir_watch`), whose events are a hint, and looks again at least every `RECHECK`
//! without one, never sleeping between looks. A cursor (`cursors/<name>.json`, changed under its lock) keeps the last
//! run of each agent it told of; a new one starts at the ends there are, so its first wait waits for a new end

use crate::agents_dir::{AgentsDir, ENDS_FILE, is_valid_name};
use crate::records::{EndLine, RECORD_SCHEMA, now, read_json, write_json};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::fs::OpenOptions;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use sync_utils::dir_watch::{RECHECK, WatchedDir, watch};

/// The cursor of a wait without `--cursor`
pub const DEFAULT_CURSOR: &str = "default";

/// `cursors/<name>.json`
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CursorFile {
  #[serde(default)]
  pub schema: u32,
  /// Unix seconds of its first wait
  #[serde(default)]
  pub created_at: u64,
  /// The last run of each agent it told of
  #[serde(default)]
  pub told: BTreeMap<String, u32>,
  #[serde(flatten)]
  pub other: Map<String, Value>,
}

/// The agents of a wait when no end of them can come, given the ends of the look
pub type IdleCheck<'a> = dyn Fn(&[EndLine]) -> std::io::Result<Option<Vec<String>>> + 'a;

/// An end that the cursor was not told of
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Untold {
  pub name: String,
  pub run: u32,
}

/// What a wait ended with
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Waited {
  /// These ends, now told
  Ended(Vec<Untold>),
  /// No end came and none of the agents runs or has a prompt queued: these
  Idle(Vec<String>),
  /// No end came before the timeout
  TimedOut,
}

/// The ends of `ends.jsonl`, oldest first; a line that does not parse is left out
///
/// # Errors
/// The file cannot be read
pub fn ends(agents: &AgentsDir) -> std::io::Result<Vec<EndLine>> {
  let none_yet = |error: std::io::Error| if error.kind() == std::io::ErrorKind::NotFound { Ok(String::new()) } else { Err(error) };
  let text = std::fs::read_to_string(agents.ends_file()).or_else(none_yet)?;
  Ok(text.lines().filter_map(|line| serde_json::from_str(line).ok()).collect())
}

/// Whether `name` names a cursor: as the name of an agent
pub fn is_valid_cursor(name: &str) -> bool {
  is_valid_name(name)
}

/// The cursor `name` of `agents`, its file and its lock
struct Cursor {
  file: PathBuf,
  lock: PathBuf,
}

impl Cursor {
  fn of(agents: &AgentsDir, name: &str) -> Self {
    Self {
      file: agents.cursors_dir().join(format!("{name}.json")),
      lock: agents.cursors_dir().join(format!("{name}.lock")),
    }
  }

  /// Under the lock of the cursor: the ends of `names` (every agent for none) that it was not told of, then marked told.
  /// A new cursor is told of every end there is first
  fn take_untold(&self, agents: &AgentsDir, names: &[String]) -> std::io::Result<(Vec<Untold>, Vec<EndLine>)> {
    std::fs::create_dir_all(agents.cursors_dir())?;
    let lock = OpenOptions::new().create(true).truncate(false).write(true).open(&self.lock)?;
    lock.lock()?;
    let ends = ends(agents)?;
    let mut cursor = if let Some(cursor) = read_json::<CursorFile>(&self.file)? {
      cursor
    } else {
      let mut told = BTreeMap::new();
      for end in &ends {
        let last = told.entry(end.name.clone()).or_insert(0);
        *last = (*last).max(end.run);
      }
      let cursor = CursorFile {
        schema: RECORD_SCHEMA,
        created_at: now(),
        told,
        other: Map::new(),
      };
      write_json(&self.file, &cursor)?;
      cursor
    };
    let mut untold: Vec<Untold> = ends
      .iter()
      .filter(|end| names.is_empty() || names.contains(&end.name))
      .filter(|end| end.run > cursor.told.get(&end.name).copied().unwrap_or(0))
      .map(|end| Untold {
        name: end.name.clone(),
        run: end.run,
      })
      .collect();
    untold.dedup();
    if !untold.is_empty() {
      for end in &untold {
        let last = cursor.told.entry(end.name.clone()).or_insert(0);
        *last = (*last).max(end.run);
      }
      write_json(&self.file, &cursor)?;
    }
    Ok((untold, ends))
  }
}

/// Wait for the ends of `names` (every agent for none) that `cursor` was not told of, up to `timeout`; `idle` answers
/// the agents of the wait when none of them runs, has a prompt queued or an end missing from the ends it is given, so
/// that no end can come
///
/// # Errors
/// The files of the agents cannot be read or written
pub fn wait_for_ends(agents: &AgentsDir, names: &[String], cursor: &str, timeout: Option<Duration>, idle: &IdleCheck<'_>) -> std::io::Result<Waited> {
  let cursor = Cursor::of(agents, cursor);
  let deadline = timeout.map(|timeout| Instant::now() + timeout);
  let (sender, events) = std::sync::mpsc::channel();
  let _watch = watch(agents.root(), sender);
  let watched = WatchedDir::new(agents.root());
  loop {
    let (untold, ends) = cursor.take_untold(agents, names)?;
    if !untold.is_empty() {
      return Ok(Waited::Ended(untold));
    }
    // the records are read after the ends: an end whose line is not among them yet is one the waiter waits for
    if let Some(idle) = idle(&ends)? {
      return Ok(Waited::Idle(idle));
    }
    let left = deadline.map_or(RECHECK, |deadline| deadline.saturating_duration_since(Instant::now()).min(RECHECK));
    if deadline.is_some_and(|deadline| Instant::now() >= deadline) {
      return Ok(Waited::TimedOut);
    }
    let look_at = Instant::now() + left;
    // the events until the next look: one of the ends wakes it at once, any other waits on
    loop {
      let wait = look_at.saturating_duration_since(Instant::now());
      match events.recv_timeout(wait) {
        Ok(event) if watched.wake_of(&event, &[ENDS_FILE]).wakes() => break,
        Ok(_) => {}
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => break,
        // no watch: the looks alone
        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
          std::thread::sleep(wait);
          break;
        }
      }
    }
  }
}

/// Wait until `ended` answers true, up to `deadline`: on each change of `ends.jsonl`, and at least every `RECHECK`.
/// Whether it did
///
/// # Errors
/// What `ended` failed on
pub fn wait_until(agents: &AgentsDir, deadline: Instant, ended: &dyn Fn() -> std::io::Result<bool>) -> std::io::Result<bool> {
  let (sender, events) = std::sync::mpsc::channel();
  let _watch = watch(agents.root(), sender);
  loop {
    if ended()? {
      return Ok(true);
    }
    let left = deadline.saturating_duration_since(Instant::now());
    if left.is_zero() {
      return Ok(false);
    }
    // any event of the directory or the look: `ended` reads what it needs
    if matches!(events.recv_timeout(left.min(RECHECK)), Err(std::sync::mpsc::RecvTimeoutError::Disconnected)) {
      std::thread::sleep(left.min(RECHECK));
    }
  }
}

/// `30s`, `10m`, `4h`, `1d` or a number of seconds
///
/// # Errors
/// Another text
pub fn parse_duration(text: &str) -> Result<Duration, String> {
  let text = text.trim();
  let split = text.find(|c: char| !c.is_ascii_digit()).unwrap_or(text.len());
  let (number, unit) = text.split_at(split);
  let number: u64 = number.parse().map_err(|_error| format!("`{text}` is no duration: 30s, 10m, 4h"))?;
  let seconds = match unit {
    "" | "s" => 1,
    "m" => 60,
    "h" => 3600,
    "d" => 86_400,
    _ => return Err(format!("`{text}` is no duration: 30s, 10m, 4h")),
  };
  Ok(Duration::from_secs(number * seconds))
}
