//! The start of git's maintenance in a repository whose `maintenance.auto` is false (docs/design/git-operations.md,
//! "The maintenance lock"): a return, a give-back or a pack of a run starts it (`branchdeck.leaseMaintenance`).
//!
//! `git maintenance` holds `objects/maintenance.lock` while it runs, and keeps the file open. A run that finds the lock
//! exits with 0 and does nothing, so the lock of a run that was killed (SIGKILL) turns the maintenance off for good: in
//! idea-1 for 55 days, 2820 packs and 1.9M loose objects. So the lock is looked at first: one that no process owns
//! goes, and a start that git would skip is not told as a start. No lock costs one `stat`.

use crate::index_lock::{LockIdentity, remove_if_same};
use anyhow::Result;
use git_executor::git_command_executor::GitCommandExecutor;
use std::path::Path;
use std::time::{Duration, SystemTime};
use sync_utils::process_scan::{ProcessScan, processes_with_open_file};
use tracing::{debug, warn};

/// How old a lock must be before anyone asks who owns it: longer than any run, the first repack of a large repository
/// took 39 minutes
const STALE_AFTER: Duration = Duration::from_hours(24);

/// What `start_deferred_maintenance` did
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MaintenanceStart {
  /// `git maintenance run` was started; not while the lock of another run is there, as git would skip it
  pub started: bool,
  /// A lock older than a day that was in the way; none for a younger one, the lock of a run that goes on
  pub lock: Option<MaintenanceLock>,
}

/// A lock of git's maintenance older than a day
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MaintenanceLock {
  pub path: String,
  pub age: Duration,
  pub state: MaintenanceLockState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MaintenanceLockState {
  /// No process owned it: removed, and the maintenance started
  Removed,
  /// A process may own it, or it could not be removed
  Kept,
  /// The processes can't be told here (Windows, a sandbox), so it stays: the user removes it
  Unchecked,
}

/// Start git's maintenance as a commit would, once a return freed its slot: `maintenance run --auto --detach` in the
/// common dir `git_common_dir`, so the detached run keeps no slot as its working directory. `--auto` runs only the tasks
/// whose thresholds passed (a geometric repack, loose objects), usually none; the run returns once it detached. A lock
/// that no process owns is removed first; none starts while another lock is there
pub fn start_deferred_maintenance(git_executor: &GitCommandExecutor, git_common_dir: &str) -> Result<MaintenanceStart> {
  start_past_lock(git_executor, git_common_dir, is_owned)
}

/// `start_deferred_maintenance`, where `is_owned` tells whether a process may own the lock
fn start_past_lock(git_executor: &GitCommandExecutor, git_common_dir: &str, is_owned: impl FnOnce(&Path) -> Option<bool>) -> Result<MaintenanceStart> {
  let path = Path::new(git_common_dir).join("objects").join("maintenance.lock");
  let lock = match LockIdentity::of(&path) {
    None => None,
    Some(identity) => {
      let age = identity.modified.and_then(|modified| SystemTime::now().duration_since(modified).ok()).unwrap_or_default();
      if age < STALE_AFTER {
        debug!(path = %path.display(), age_s = age.as_secs(), "git's maintenance runs already: none is started");
        return Ok(MaintenanceStart::default());
      }
      let state = match is_owned(&path) {
        Some(false) if remove_if_same(&path, &identity) => MaintenanceLockState::Removed,
        Some(_) => MaintenanceLockState::Kept,
        None => MaintenanceLockState::Unchecked,
      };
      warn!(path = %path.display(), age_s = age.as_secs(), ?state, "a lock older than a day keeps git's maintenance from running");
      Some(MaintenanceLock {
        path: path.display().to_string(),
        age,
        state,
      })
    }
  };
  let started = lock.as_ref().is_none_or(|lock| lock.state == MaintenanceLockState::Removed);
  if started {
    git_executor.execute_command(&["maintenance", "run", "--auto", "--detach"], git_common_dir)?;
  }
  Ok(MaintenanceStart { started, lock })
}

/// Whether a process may own the lock at `path`: one has it open, or a `git maintenance` or a `git gc` runs, of any
/// repository, as its directory does not tell its repository. `None` when that can't be told
fn is_owned(path: &Path) -> Option<bool> {
  if !processes_with_open_file(path)?.is_empty() {
    return Some(true);
  }
  let ProcessScan::Done { processes, .. } = ProcessScan::scan() else { return None };
  Some(
    processes
      .iter()
      .any(|process| process.is_git() && process.argv.iter().any(|arg| matches!(arg.as_str(), "maintenance" | "gc"))),
  )
}

#[cfg(test)]
#[path = "deferred_maintenance_test.rs"]
mod deferred_maintenance_test;
