use crate::lease_clean::{Cleaned, Profiles, Trash, holds_gone_runs, sweep_gone_until};
#[cfg(not(target_os = "macos"))]
use crate::trash_sweep::set_io_throttle;
use crate::trash_sweep::{Swept, TrashSweeper, lock_path, sweep_trash};
use pretty_assertions::assert_eq;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// A file of `size` bytes at `path` under `root`
fn file(root: &Path, path: &str, size: usize) {
  let path = root.join(path);
  std::fs::create_dir_all(path.parent().unwrap()).unwrap();
  std::fs::write(path, vec![b'x'; size]).unwrap();
}

/// The names of the entries of `dir`, sorted
fn names(dir: &Path) -> Vec<String> {
  let mut names: Vec<String> = std::fs::read_dir(dir)
    .unwrap()
    .flatten()
    .map(|entry| entry.file_name().to_string_lossy().into_owned())
    .collect();
  names.sort();
  names
}

/// The rule `delete tests/results` with what it moved into the trash and what it defers in the checkout
fn rule(trashed: Vec<PathBuf>, deferred: Vec<PathBuf>) -> Cleaned {
  Cleaned {
    rule: "delete tests/results".to_string(),
    freed_bytes: 0,
    elapsed: Duration::ZERO,
    error: None,
    trashed,
    deferred,
    profiles: Profiles::default(),
  }
}

/// A return whose sweeper starts leaves the trash of its run to it as a left one, and deletes only what its rules defer
/// in the checkout, with their bytes; the sweeper then deletes the trash. `true` ends at once and deletes nothing: the
/// trash it leaves shows that the return did not wait for a delete
#[test]
#[cfg(unix)]
fn a_return_leaves_its_trash_to_the_sweeper_and_deletes_only_what_its_rules_defer() {
  let dir = tempfile::tempdir().unwrap();
  let root = dir.path().join("trash");
  file(dir.path(), "slot/tests/results/trace.zip", 16384);
  file(dir.path(), "slot/target/debug/build/unit/out/old.rcgu.o", 8192);
  let trash = Trash::new(&root);
  let moved = trash.move_in(&dir.path().join("slot/tests/results")).unwrap();
  let deferred = dir.path().join("slot/target/debug/build/unit/out/old.rcgu.o");
  let mut cleaned = vec![rule(vec![moved], vec![deferred.clone()])];

  let (left, pid) = trash.empty_by(&mut cleaned, (&TrashSweeper::of(PathBuf::from("/usr/bin/true"), None), 0));

  assert!(left.is_empty() && pid.is_some(), "{left:?} {pid:?}");
  assert!(!deferred.exists(), "the deferred object goes before the answer");
  assert!(
    cleaned[0].freed_bytes >= 8192 && cleaned[0].freed_bytes < 16384,
    "only the deferred object counts: {}",
    cleaned[0].freed_bytes
  );
  let names = names(&root);
  assert!(names.len() == 1 && names[0].starts_with("left-"), "{names:?}");
  assert!(root.join(&names[0]).join("0/trace.zip").is_file(), "the sweeper deletes the trace, not the return");

  assert_eq!(sweep_trash(&root, 0).unwrap(), Swept::Done);
  assert_eq!(std::fs::read_dir(&root).unwrap().count(), 0, "the sweeper deleted the trash of the return");
}

/// The sweeper deletes the trash that a run left and the trash of a gone run, keeps the trash of a run that lives, and
/// exits
#[test]
fn a_sweeper_deletes_the_left_and_the_gone_trash_and_keeps_a_live_one() {
  let dir = tempfile::tempdir().unwrap();
  let root = dir.path().join("trash");
  // no process has the pid 0 with the start time 1
  file(&root, "0-1-gone/0/trace.zip", 8192);
  file(&root, "left-0-1-stopped/0/trace.zip", 8192);
  file(dir.path(), "output/trace.zip", 8192);
  let live = Trash::new(&root);
  live.move_in(&dir.path().join("output")).unwrap();

  assert_eq!(sweep_trash(&root, 0).unwrap(), Swept::Done);

  assert_eq!(names(&root), vec![live.dir().file_name().unwrap().to_string_lossy().into_owned()]);
  assert!(!holds_gone_runs(&root));
}

/// A second sweeper finds the lock of the first held and exits at once, with the trash as it was
#[test]
fn a_second_sweeper_does_not_start_while_one_runs() {
  let dir = tempfile::tempdir().unwrap();
  let root = dir.path().join("trash");
  file(&root, "0-1-gone/0/trace.zip", 8192);
  let held = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(lock_path(&root)).unwrap();
  held.try_lock().unwrap();

  assert_eq!(sweep_trash(&root, 0).unwrap(), Swept::Busy);
  assert_eq!(names(&root), vec!["0-1-gone"]);

  drop(held);
  assert_eq!(sweep_trash(&root, 0).unwrap(), Swept::Done);
  assert_eq!(std::fs::read_dir(&root).unwrap().count(), 0);
}

/// A sweeper that cannot start leaves the delete to the return, as without a sweeper: the trash goes before the answer,
/// with its bytes
#[test]
fn a_sweeper_that_cannot_start_leaves_the_delete_to_the_return() {
  let dir = tempfile::tempdir().unwrap();
  let root = dir.path().join("trash");
  file(dir.path(), "slot/tests/results/trace.zip", 16384);
  file(&root, "0-1-gone/0/trace.zip", 8192);
  let trash = Trash::new(&root);
  let moved = trash.move_in(&dir.path().join("slot/tests/results")).unwrap();
  let mut cleaned = vec![rule(vec![moved], Vec::new())];

  let (left, pid) = trash.empty_by(&mut cleaned, (&TrashSweeper::of(dir.path().join("no-brd"), None), 0));

  assert_eq!((left, pid), (Vec::<String>::new(), None));
  assert!(cleaned[0].freed_bytes >= 16384, "{}", cleaned[0].freed_bytes);
  assert_eq!(std::fs::read_dir(&root).unwrap().count(), 0, "the trash of the return and of the gone run");
}

/// A sweep that stops gives the rest of the directory it claimed back to the sweep of any run, under a name of its own
/// run that the trash of no other run has
#[test]
fn a_stopped_sweep_gives_back_what_it_claimed() {
  let dir = tempfile::tempdir().unwrap();
  let root = dir.path().join("trash");
  for n in 0..300 {
    file(&root, &format!("0-1-gone/{n}"), 1);
  }

  let (_, complete) = sweep_gone_until(&root, &|| true);

  assert!(!complete);
  let names = names(&root);
  let own = format!("left-{}-", std::process::id());
  assert!(names.len() == 1 && names[0].starts_with(&own), "{names:?}");
  assert!(holds_gone_runs(&root));
}

/// On macOS the sweeper throttles its disk I/O; elsewhere it makes no call, and its niceness lowers its I/O. nextest
/// runs each test in a process of its own, so the policy stays in this test
#[test]
fn the_sweeper_throttles_its_disk_io_on_macos() {
  let dir = tempfile::tempdir().unwrap();
  let root = dir.path().join("trash");
  file(&root, "0-1-gone/0/trace.zip", 8192);

  assert_eq!(sweep_trash(&root, 0).unwrap(), Swept::Done);

  #[cfg(target_os = "macos")]
  assert_eq!(io_policy(), 3, "IOPOL_THROTTLE");
  #[cfg(not(target_os = "macos"))]
  assert!(!set_io_throttle(true));
}

/// A volume with less free space than one and a half of its minimum, where a get or the keeper relieves it, ends the
/// throttle of the sweeper at its next look: the space of the trash is needed now
#[test]
fn the_sweeper_takes_its_full_io_below_one_and_a_half_of_the_minimum() {
  let dir = tempfile::tempdir().unwrap();
  let root = dir.path().join("trash");
  file(&root, "0-1-gone/0/trace.zip", 8192);

  // no volume has the free space of this minimum
  assert_eq!(sweep_trash(&root, u64::MAX).unwrap(), Swept::Done);

  assert_eq!(std::fs::read_dir(&root).unwrap().count(), 0);
  #[cfg(target_os = "macos")]
  assert_eq!(io_policy(), 0, "IOPOL_DEFAULT");
  #[cfg(not(target_os = "macos"))]
  assert!(!set_io_throttle(false));
}

/// The disk I/O policy of this process (`getiopolicy_np`)
#[cfg(target_os = "macos")]
#[expect(unsafe_code, reason = "getiopolicy_np(3), which neither std nor libc wraps")]
fn io_policy() -> libc::c_int {
  unsafe extern "C" {
    fn getiopolicy_np(iotype: libc::c_int, scope: libc::c_int) -> libc::c_int;
  }
  // SAFETY: getiopolicy_np takes plain integers and touches no memory of this process.
  unsafe { getiopolicy_np(0, 0) }
}
