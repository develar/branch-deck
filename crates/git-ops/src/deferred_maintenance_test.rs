use super::{MaintenanceLockState, MaintenanceStart, STALE_AFTER, is_owned, start_past_lock};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use sync_utils::process_scan::ProcessScan;
use test_log::test;
use test_utils::git_test_utils::{TestRepo, wait_for_maintenance};

/// A lock of git's maintenance in `repo`, `age` old
fn lock(repo: &TestRepo, age: Duration) -> (PathBuf, std::fs::File) {
  let path = repo.path().join(".git").join("objects").join("maintenance.lock");
  let file = std::fs::File::create(&path).unwrap();
  file.set_modified(SystemTime::now() - age).unwrap();
  (path, file)
}

fn start(repo: &TestRepo, is_owned: impl FnOnce(&Path) -> Option<bool>) -> MaintenanceStart {
  start_past_lock(repo.git_executor(), &repo.path().join(".git").display().to_string(), is_owned).unwrap()
}

fn state(start: &MaintenanceStart) -> Option<MaintenanceLockState> {
  start.lock.as_ref().map(|lock| lock.state)
}

#[test]
fn a_maintenance_lock_older_than_a_day_that_no_process_owns_goes_and_the_maintenance_starts() {
  let repo = TestRepo::new();
  let (path, file) = lock(&repo, STALE_AFTER * 2);
  drop(file);
  let answer = start(&repo, |_| Some(false));
  assert_eq!((answer.started, state(&answer)), (true, Some(MaintenanceLockState::Removed)));
  let removed = answer.lock.unwrap();
  assert_eq!(removed.path, path.display().to_string());
  assert!(removed.age >= STALE_AFTER * 2, "{removed:?}");
  // the run that started released its own lock
  wait_for_maintenance(&repo.path().join(".git"));
}

#[test]
fn a_maintenance_lock_younger_than_a_day_stays_and_nothing_starts() {
  let repo = TestRepo::new();
  let (path, _file) = lock(&repo, STALE_AFTER / 2);
  let answer = start(&repo, |_| panic!("the owner of a young lock is not looked for"));
  assert_eq!(answer, MaintenanceStart::default());
  assert!(path.exists());
}

#[test]
fn an_old_maintenance_lock_that_a_process_owns_or_that_can_not_be_checked_stays() {
  let repo = TestRepo::new();
  let (path, _file) = lock(&repo, STALE_AFTER * 2);
  for (owned, expected) in [(Some(true), MaintenanceLockState::Kept), (None, MaintenanceLockState::Unchecked)] {
    let answer = start(&repo, |_| owned);
    assert_eq!((answer.started, state(&answer)), (false, Some(expected)));
    assert!(path.exists());
  }
}

/// This process has the file open, as git keeps the lock of a run open
#[test]
fn an_open_maintenance_lock_is_owned() {
  let repo = TestRepo::new();
  let (path, _file) = lock(&repo, STALE_AFTER * 2);
  assert_eq!(is_owned(&path), ProcessScan::SUPPORTED.then_some(true));
}
