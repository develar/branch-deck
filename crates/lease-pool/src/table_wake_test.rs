use crate::host_slots::TableWake;
use notify::Event;
use notify::event::{EventKind, Flag, ModifyKind, RenameMode};
use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

/// The end of a wait that an event ends first: no run reaches it
const UNHURRIED: Duration = Duration::from_secs(60);

const FILES: [&str; 1] = ["heavy.json"];

fn modified(path: &Path) -> Event {
  Event::new(EventKind::Modify(ModifyKind::Any)).add_path(path.to_path_buf())
}

/// The lock of the table of the tests
const LOCK: &str = crate::host_turn::LOCK_FILE;

/// Whether `event`, sent before the wait, ends a wait of `dir` for `timeout`
fn wakes(dir: &Path, event: notify::Result<Event>, timeout: Duration) -> bool {
  let (sender, events) = mpsc::channel();
  let wake = TableWake::of_events(dir, &FILES, &[LOCK], events);
  sender.send(event).unwrap();
  wake.wait(timeout)
}

/// A wait for the heavy turn ends at an event of its table, and at any event that may be one: the temporary file whose
/// rename over the table under load came as the only event, the directory itself, a lost event (`MUST_SCAN_SUBDIRS`)
/// and an error of the watcher; an event below the directory does not end it
#[test]
fn a_wait_ends_at_an_event_of_its_table_and_at_any_event_that_may_be_one() {
  let dir = tempfile::tempdir().unwrap();
  let heavy = dir.path().join("heavy.json");
  assert!(wakes(dir.path(), Ok(modified(&heavy)), UNHURRIED), "the table");
  for event in [
    Ok(modified(&dir.path().join(".heavy.json.tmpQ7x"))),
    Ok(modified(dir.path())),
    Ok(Event::new(EventKind::Other).set_flag(Flag::Rescan)),
    Err(notify::Error::generic("the queue of the watcher overflowed")),
  ] {
    assert!(wakes(dir.path(), event, UNHURRIED), "may be a change of the table");
  }
  // an event that does not wake leaves the wait to its end
  assert!(
    !wakes(dir.path(), Ok(modified(&dir.path().join("runs/run-1/exit.json"))), Duration::from_millis(50)),
    "below the directory"
  );
}

/// A take of the lock of the table changes none of its files, and its events end no wait: the lock itself (inotify tells
/// a close after an open for a write), its holder record and the temporary file of the record, which each take writes,
/// renames and deletes, the take of the look of the waiter too. The head of the heavy queue took the lock at each look,
/// and these events woke it at once again: about 60 looks a second for hours, each a wake of every run that waited. An
/// event of the table with them, and the temporary file of the table, still end it
#[test]
fn a_take_of_the_lock_of_the_table_ends_no_wait() {
  let dir = tempfile::tempdir().unwrap();
  let holder = dir.path().join(history_rewrite::repository_lock::holder_name(LOCK));
  let temporary = dir
    .path()
    .join(format!(".{}.{}.407434.tmp", holder.file_name().unwrap().to_string_lossy(), std::process::id()));
  let renamed = |from: &Path, to: &Path| {
    Event::new(EventKind::Modify(ModifyKind::Name(RenameMode::Both)))
      .add_path(from.to_path_buf())
      .add_path(to.to_path_buf())
  };
  for event in [
    modified(&dir.path().join(LOCK)),
    modified(&temporary),
    renamed(&temporary, &holder),
    Event::new(EventKind::Remove(notify::event::RemoveKind::File)).add_path(holder.clone()),
  ] {
    assert!(!wakes(dir.path(), Ok(event.clone()), Duration::from_millis(50)), "a take of the lock: {event:?}");
  }
  let heavy = dir.path().join("heavy.json");
  let of_table = dir.path().join(format!(".heavy.json.{}.7.tmp", std::process::id()));
  for event in [
    modified(&of_table),
    renamed(&of_table, &heavy),
    modified(&holder).add_path(heavy.clone()),
    modified(&dir.path().join("host.json")),
  ] {
    assert!(wakes(dir.path(), Ok(event.clone()), UNHURRIED), "may be a change of the table: {event:?}");
  }
}
