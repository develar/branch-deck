use crate::lease::LeaseRefusal;
use crate::lease::canonical_path;
use crate::lease::{Lease, LeaseState, LeaseStore, Slot};
use crate::lease_notes::{
  NOTES_LINK, NOTES_MARKER, NotesRoots, all_notes, close_notes, expire_notes, expire_pool_notes, expires_at, is_holder_notes, new_notes_root, note_files, notes_dir, now_seconds,
  open_holder_notes, open_notes, read_notes, record_path, seam, slot_notes_root,
};
use git_executor::git_command_executor::GitCommandExecutor;
use git_ops::lease_slot::{STATE_DIR, legacy_notes_root};
use pretty_assertions::assert_eq;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Duration;
use sync_utils::paths::display_path;

/// A slot, the common dir of its repository and the root of the notes, each a directory of `dir`, the pool directory:
/// the root is `notes` in it, as the slot `<dir>/1/repo` tells
struct Pool {
  dir: tempfile::TempDir,
  slot: PathBuf,
  git_common_dir: PathBuf,
  root: PathBuf,
}

impl Pool {
  fn new() -> Self {
    let dir = tempfile::tempdir().unwrap();
    let (slot, git_common_dir) = (dir.path().join("1/repo"), dir.path().join("repo/.git"));
    std::fs::create_dir_all(&slot).unwrap();
    std::fs::create_dir_all(&git_common_dir).unwrap();
    let root = slot_notes_root(&slot, Some(dir.path()), None).unwrap();
    // a root Branch Deck made, as a get makes it
    write(&root.join(NOTES_MARKER), "");
    Self { dir, slot, git_common_dir, root }
  }

  fn lease(holder: &str) -> Lease {
    Lease::marker("lease", holder, LeaseState::Ready)
  }

  fn open(&self, lease: &Lease) -> PathBuf {
    open_notes(&self.root, &self.slot, &self.git_common_dir, lease).unwrap().dir
  }

  /// The places of the notes by the state that has the slot
  fn roots(&self) -> NotesRoots {
    NotesRoots::of(&self.git_common_dir, &store_of(&self.slot, None), None, None)
  }

  fn notes_local(&self) -> PathBuf {
    self.slot.join(NOTES_LINK)
  }
}

/// A state of a pool with `slot`, leased to `lease` or free
fn store_of(slot: &Path, lease: Option<&Lease>) -> LeaseStore {
  LeaseStore {
    slots: vec![Slot {
      name: "repo1".to_string(),
      path: slot.to_string_lossy().into_owned(),
      dirty: false,
      dirty_check: None,
      clean_proof: None,
      returned: None,
      returned_at: None,
      lease: lease.cloned(),
      series: None,
      reclaimed: None,
    }],
    ..LeaseStore::default()
  }
}

const DAY: u64 = 24 * 60 * 60;

fn write(path: &Path, text: &str) {
  std::fs::create_dir_all(path.parent().unwrap()).unwrap();
  std::fs::write(path, text).unwrap();
}

/// The get links `notes.local` to the notes of its lease, outside the worktree; the return removes the link and the
/// notes stay, with the return in their record; the next get of the slot sees an empty `notes.local` of its own
#[test]
fn the_notes_of_a_lease_outlive_its_return_and_the_next_lease_starts_empty() {
  let pool = Pool::new();
  let first = Pool::lease("first");
  let dir = pool.open(&first);
  assert_eq!(dir, notes_dir(&pool.root, &first.id));
  assert!(pool.notes_local().symlink_metadata().unwrap().file_type().is_symlink());
  write(&pool.notes_local().join("logs/gate.log"), "green\n");
  assert_eq!(std::fs::read_to_string(dir.join("logs/gate.log")).unwrap(), "green\n");

  let closed = close_notes(&pool.roots(), &pool.slot, &first.id).expect("the notes of the lease");
  assert!(pool.notes_local().symlink_metadata().is_err(), "the return removes the link");
  assert!(closed.record.returned_at.is_some(), "{closed:?}");
  assert_eq!(std::fs::read_to_string(dir.join("logs/gate.log")).unwrap(), "green\n");

  let second = Pool::lease("second");
  let next = pool.open(&second);
  assert!(std::fs::read_dir(pool.notes_local()).unwrap().next().is_none(), "the next holder starts empty");
  assert_ne!(next, dir);
  let holders: Vec<String> = all_notes(&pool.root).into_iter().map(|notes| notes.record.holder).collect();
  assert_eq!(holders.len(), 2, "{holders:?}");
  assert!(holders.contains(&"first".to_string()) && holders.contains(&"second".to_string()), "{holders:?}");
}

/// The inode of the file at `path` on Unix: a rename keeps it, a copy across volumes makes a new one
#[cfg_attr(unix, expect(clippy::unnecessary_wraps, reason = "none on the other systems"))]
fn file_id(path: &Path) -> Option<u64> {
  #[cfg(unix)]
  return Some(std::os::unix::fs::MetadataExt::ino(&std::fs::metadata(path).unwrap()));
  #[cfg(not(unix))]
  {
    let _ = path;
    None
  }
}

/// That the file `moved` was copied across the volumes, a new file, or else renamed, the file of `before`
fn assert_moved(before: Option<u64>, moved: &Path, across_volumes: bool) {
  if let (Some(before), Some(after)) = (before, file_id(moved)) {
    assert_eq!(
      before != after,
      across_volumes,
      "across volumes {across_volumes}: {} was copied: {}",
      moved.display(),
      before != after
    );
  }
}

/// The entries of the root of the notes without a record (the records and the marker of the root left out)
fn unrecorded(pool: &Pool) -> Vec<String> {
  std::fs::read_dir(&pool.root)
    .unwrap()
    .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
    .filter(|name| name != NOTES_MARKER && Path::new(name).extension().is_none_or(|extension| extension != "json") && !pool.root.join(format!("{name}.json")).exists())
    .collect()
}

/// Where the system makes no link, `notes.local` is a directory of the worktree, and the return moves its entries into
/// the notes of the lease, also where the slot and the notes are on two volumes, which no rename crosses
#[test]
fn without_a_link_the_return_moves_the_notes_out_of_the_worktree() {
  for across_volumes in [false, true] {
    let pool = Pool::new();
    seam::NO_LINKS.set(true);
    seam::ACROSS_VOLUMES.set(across_volumes);
    let lease = Pool::lease("windows");
    let dir = pool.open(&lease);
    assert!(pool.notes_local().symlink_metadata().unwrap().is_dir());
    assert!(!read_notes(&pool.root, &lease.id).unwrap().record.linked);
    write(&pool.notes_local().join("probe/a.txt"), "a\n");
    write(&pool.notes_local().join("b.log"), "b\n");
    let before = file_id(&pool.notes_local().join("probe/a.txt"));

    close_notes(&pool.roots(), &pool.slot, &lease.id).expect("the notes of the lease");
    assert_moved(before, &dir.join("probe/a.txt"), across_volumes);
    assert!(
      pool.notes_local().symlink_metadata().is_err(),
      "across volumes {across_volumes}: the directory is moved out"
    );
    assert_eq!(std::fs::read_to_string(dir.join("probe/a.txt")).unwrap(), "a\n");
    assert_eq!(std::fs::read_to_string(dir.join("b.log")).unwrap(), "b\n");
    assert_eq!(unrecorded(&pool), Vec::<String>::new(), "across volumes {across_volumes}: no copy is left");
  }
}

/// A `notes.local` that an earlier lease left in the slot (a brd before the notes, a return that could not move it) goes
/// into notes of its own, returned: the next holder never reads it as its own, also across two volumes
#[test]
fn what_an_earlier_lease_left_in_notes_local_is_set_aside() {
  for across_volumes in [false, true] {
    let pool = Pool::new();
    seam::ACROSS_VOLUMES.set(across_volumes);
    write(&pool.notes_local().join("logs/stress.log"), "an earlier run\n");
    let before = file_id(&pool.notes_local().join("logs/stress.log"));
    let lease = Pool::lease("next");
    pool.open(&lease);
    assert!(
      std::fs::read_dir(pool.notes_local()).unwrap().next().is_none(),
      "across volumes {across_volumes}: the next holder starts empty"
    );
    let left = all_notes(&pool.root)
      .into_iter()
      .find(|notes| notes.record.lease_id.starts_with("left-"))
      .expect("the notes set aside");
    assert!(left.record.returned_at.is_some(), "{left:?}");
    assert_eq!(std::fs::read_to_string(left.dir.join("logs/stress.log")).unwrap(), "an earlier run\n");
    assert_moved(before, &left.dir.join("logs/stress.log"), across_volumes);
    assert_eq!(unrecorded(&pool), Vec::<String>::new(), "across volumes {across_volumes}: no copy is left");
  }
}

/// A get whose notes fail after their directory is made (here the record can't be written) leaves no notes: no
/// directory without a record, no link in the slot
#[test]
fn a_get_whose_notes_fail_leaves_none() {
  let pool = Pool::new();
  let lease = Pool::lease("failing");
  std::fs::create_dir_all(record_path(&pool.root, &lease.id)).unwrap();

  open_notes(&pool.root, &pool.slot, &pool.git_common_dir, &lease).unwrap_err();

  assert!(notes_dir(&pool.root, &lease.id).symlink_metadata().is_err(), "the directory of the notes is removed");
  assert!(pool.notes_local().symlink_metadata().is_err(), "the link is removed");
}

/// A directory of the notes without a record (a get that stopped before it wrote one) expires `keep` after its
/// modification time, never one of a held lease nor with `keep` 0, and a plan deletes nothing
#[test]
fn a_directory_without_a_record_expires_by_its_age() {
  let pool = Pool::new();
  let (orphan, held) = (pool.root.join("orphan"), pool.root.join("held"));
  write(&orphan.join("partial.log"), "partial\n");
  std::fs::create_dir_all(&held).unwrap();
  let holding: HashSet<String> = ["held".to_string()].into();
  let keep = Duration::from_hours(24);
  let later = now_seconds() + keep.as_secs() + 60;

  assert!(expire_notes(&pool.roots(), &holding, keep, now_seconds(), false).is_empty(), "not yet");
  assert!(expire_notes(&pool.roots(), &holding, Duration::ZERO, later, false).is_empty(), "keep 0");
  let planned = expire_notes(&pool.roots(), &holding, keep, later, true);
  assert_eq!(
    planned.iter().map(|notes| (notes.lease_id.as_str(), notes.holder.as_deref())).collect::<Vec<_>>(),
    [("orphan", None)]
  );
  assert!(orphan.is_dir(), "a plan deletes nothing");

  let expired = expire_notes(&pool.roots(), &holding, keep, later, false);
  assert_eq!(expired.len(), 1, "{expired:?}");
  assert!(expired[0].bytes > 0 && expired[0].error.is_none(), "{expired:?}");
  assert!(!orphan.exists() && held.is_dir());
}

/// The keeper deletes nothing where the state of the pool can't be read: without it no lease is known to be held. Here
/// the notes are in the old place of a brd before, which the keeper expires too
#[test]
fn no_notes_expire_where_the_state_of_the_pool_cannot_be_read() {
  let pool = Pool::new();
  let old_root = legacy_notes_root(&pool.git_common_dir);
  let lease = Pool::lease("held long");
  let dir = open_notes(&old_root, &pool.slot, &pool.git_common_dir, &lease).unwrap().dir;
  let mut record = read_notes(&old_root, &lease.id).unwrap().record;
  record.leased_at = 1;
  std::fs::write(record_path(&old_root, &lease.id), serde_json::to_vec(&record).unwrap()).unwrap();
  std::fs::write(pool.git_common_dir.join(STATE_DIR).join("leases.json"), "not the state").unwrap();

  assert_eq!(expire_pool_notes(&GitCommandExecutor::new(), &pool.git_common_dir, None), Vec::new());

  assert!(dir.is_dir() && read_notes(&old_root, &lease.id).is_some(), "the notes stay");
  std::fs::remove_file(pool.git_common_dir.join(STATE_DIR).join("leases.json")).unwrap();
  assert_eq!(
    expire_pool_notes(&GitCommandExecutor::new(), &pool.git_common_dir, None).len(),
    1,
    "without the state file no lease is held"
  );
}

/// The get keeps the link out of git: `/notes.local` in `info/exclude`, once, after what the file had
#[test]
fn the_notes_are_excluded_once() {
  let pool = Pool::new();
  write(&pool.git_common_dir.join("info/exclude"), "*.swp");
  pool.open(&Pool::lease("one"));
  pool.open(&Pool::lease("two"));
  let exclude = std::fs::read_to_string(pool.git_common_dir.join("info/exclude")).unwrap();
  assert!(exclude.starts_with("*.swp\n"), "{exclude}");
  assert_eq!(exclude.lines().filter(|line| *line == "/notes.local").count(), 1, "{exclude}");
}

/// The notes of a returned lease expire `keep` after the return, never those of a held lease, never with `keep` 0; a
/// plan deletes nothing
#[test]
fn the_notes_expire_after_the_return_and_never_while_the_lease_is_held() {
  let pool = Pool::new();
  let (returned, held) = (Pool::lease("returned"), Pool::lease("held"));
  let returned_dir = pool.open(&returned);
  write(&returned_dir.join("old.log"), "old\n");
  let held_dir = pool.open(&held);
  close_notes(&pool.roots(), &pool.slot, &returned.id);
  let returned_at = read_notes(&pool.root, &returned.id).unwrap().record.returned_at.unwrap();
  let holding: HashSet<String> = [held.id.clone()].into();
  let keep = Duration::from_hours(14 * 24);
  assert_eq!(expires_at(&read_notes(&pool.root, &held.id).unwrap().record, &holding, keep), None);
  assert_eq!(expires_at(&read_notes(&pool.root, &returned.id).unwrap().record, &holding, Duration::ZERO), None);

  assert!(expire_notes(&pool.roots(), &holding, keep, returned_at + keep.as_secs() - 1, false).is_empty(), "not yet");
  let planned = expire_notes(&pool.roots(), &holding, keep, returned_at + keep.as_secs(), true);
  assert_eq!(planned.iter().map(|notes| notes.lease_id.as_str()).collect::<Vec<_>>(), [returned.id.as_str()]);
  assert!(returned_dir.is_dir(), "a plan deletes nothing");

  let expired = expire_notes(&pool.roots(), &holding, keep, returned_at + keep.as_secs(), false);
  assert_eq!(expired.len(), 1, "{expired:?}");
  assert!(expired[0].bytes > 0 && expired[0].error.is_none(), "{expired:?}");
  assert!(!returned_dir.exists() && read_notes(&pool.root, &returned.id).is_none());
  assert!(held_dir.is_dir() && read_notes(&pool.root, &held.id).is_some(), "the held lease keeps its notes");
}

/// The notes of a lease whose changes a get or a reclaim preserved expire `keep` after the later of the return and the
/// preserve: a reclaim killed after the record of the preserve and before the return leaves notes without a return,
/// which would expire at once by the time of the get
#[test]
fn the_notes_of_preserved_changes_expire_after_the_preserve_too() {
  let pool = Pool::new();
  let lease = Lease {
    leased_at: 10,
    ..Pool::lease("preserved")
  };
  pool.open(&lease);
  let notes = read_notes(&pool.root, &lease.id).unwrap();
  let preserved = crate::idle_changes::Preserved {
    dir: display_path(&notes.dir.join(crate::idle_changes::PRESERVED_DIR)),
    base: "b".repeat(40),
    paths: 2,
    bytes: 100,
    staged: false,
    expires_at: None,
  };
  crate::lease_notes::write_preserved(&notes, Some(&preserved)).unwrap();
  let record = read_notes(&pool.root, &lease.id).unwrap().record;
  let preserved_at = record.preserved_at.unwrap();
  assert_eq!(record.preserved, Some(preserved));
  let keep = Duration::from_hours(24);
  assert_eq!(
    expires_at(&record, &HashSet::new(), keep),
    Some(preserved_at + keep.as_secs()),
    "no return: from the preserve"
  );
  let returned = crate::lease_notes::NotesRecord {
    returned_at: Some(preserved_at + 5),
    ..record
  };
  assert_eq!(
    expires_at(&returned, &HashSet::new(), keep),
    Some(preserved_at + 5 + keep.as_secs()),
    "the later of the two"
  );
}

/// The files of the notes, by path, without following a link
#[test]
fn the_files_of_the_notes_are_listed_by_path() {
  let pool = Pool::new();
  let dir = pool.open(&Pool::lease("lister"));
  write(&dir.join("b/c.txt"), "cc\n");
  write(&dir.join("a.log"), "a\n");
  let (files, more) = note_files(&dir);
  let listed: Vec<(&str, u64)> = files.iter().map(|file| (file.path.as_str(), file.bytes)).collect();
  assert_eq!(listed, [("a.log", 2), ("b/c.txt", 3)]);
  assert!(!more);
}

/// The root of the notes follows from the slot: `<pool dir>/notes` of a slot `<pool dir>/<n>/<name>` whose pool directory
/// is the one of the config, one of `~/.branch-deck/pool`, or marked by Branch Deck; a worktree elsewhere (an adopted
/// one, `~/work/2026/repo-wt`, whose `~/work/notes` is the user's) takes `notes` of the pool directory of the get
#[test]
fn the_root_of_the_notes_follows_from_a_slot_of_a_pool_directory_only() {
  let dir = tempfile::tempdir().unwrap();
  let (home, pool_dir) = (dir.path().join("home"), dir.path().join("pools/repo"));
  let default_pool = home.join(".branch-deck/pool/repo-12345678");
  assert_eq!(slot_notes_root(&pool_dir.join("3/repo"), Some(&pool_dir), None), Some(pool_dir.join("notes")));
  assert_eq!(slot_notes_root(&default_pool.join("3/repo"), None, Some(&home)), Some(default_pool.join("notes")));
  let adopted = dir.path().join("work/2026/repo-wt");
  assert_eq!(slot_notes_root(&adopted, Some(&pool_dir), Some(&home)), None, "the user's ~/work/notes is no root");
  assert_eq!(new_notes_root(&adopted, &pool_dir, Some(&home)), pool_dir.join("notes"));
  // a pool directory of an earlier config counts by the marker of its root
  let earlier = dir.path().join("old-pool");
  assert_eq!(slot_notes_root(&earlier.join("1/repo"), Some(&pool_dir), Some(&home)), None);
  write(&earlier.join("notes").join(NOTES_MARKER), "");
  assert_eq!(slot_notes_root(&earlier.join("1/repo"), Some(&pool_dir), Some(&home)), Some(earlier.join("notes")));
}

/// `brd lease adopt` without `--move` keeps a worktree where it is, `~/work/2026/repo-wt`: its `~/work/notes` of the
/// user, with a directory and a `.json` of the user older than the keep, is no place of the notes, and no expiry
/// touches it
#[test]
fn the_notes_of_a_user_beside_an_adopted_worktree_are_never_read_nor_deleted() {
  let dir = tempfile::tempdir().unwrap();
  let adopted = dir.path().join("work/2026/repo-wt");
  let git_common_dir = dir.path().join("repo/.git");
  std::fs::create_dir_all(&git_common_dir).unwrap();
  let users = dir.path().join("work/notes");
  write(&users.join("ideas/todo.txt"), "mine\n");
  write(&users.join("plan.json"), r#"{"lease_id":"plan","holder":"me","slot":"/x","leased_at":1,"linked":false}"#);
  write(&users.join("plan/a.txt"), "mine too\n");
  let roots = NotesRoots::of(&git_common_dir, &store_of(&adopted, None), None, Some(&dir.path().join("home")));
  assert!(roots.places().all(|place| !place.starts_with(std::fs::canonicalize(&users).unwrap())), "{roots:?}");
  let expired = expire_notes(&roots, &HashSet::new(), Duration::from_secs(1), now_seconds() + 60 * DAY, false);
  assert_eq!(expired, Vec::new());
  // and where such a root is a place by a mistake of a config, its unrecorded directories stay without the marker
  let expired = expire_notes(&NotesRoots::at(&users), &HashSet::new(), Duration::from_secs(1), now_seconds() + 60 * DAY, false);
  assert_eq!(expired.iter().map(|notes| notes.lease_id.as_str()).collect::<Vec<_>>(), ["plan"]);
  assert!(users.join("ideas/todo.txt").exists());
}

/// Two repositories share one pool directory (an absolute `branchdeck.leasePool`): the expiry of one deletes only its own
/// notes, never the held lease of the other, which its state does not name; a record of a brd before without
/// `repository` is told by its slot
#[test]
fn a_shared_pool_directory_expires_only_the_notes_of_its_own_repository() {
  let pool = Pool::new();
  let other = pool.dir.path().join("other/.git");
  std::fs::create_dir_all(&other).unwrap();
  let (mine, theirs) = (Pool::lease("mine"), Pool::lease("theirs, held"));
  let mine_dir = pool.open(&mine);
  close_notes(&pool.roots(), &pool.slot, &mine.id).unwrap();
  let their_slot = pool.dir.path().join("2/other");
  std::fs::create_dir_all(&their_slot).unwrap();
  let their_dir = open_notes(&pool.root, &their_slot, &other, &theirs).unwrap().dir;
  assert_eq!(read_notes(&pool.root, &theirs.id).unwrap().record.repository, Some(canonical_path(&other)));

  let roots = NotesRoots::of(&pool.git_common_dir, &store_of(&pool.slot, None), None, None);
  let expired = expire_notes(&roots, &HashSet::new(), Duration::from_secs(1), now_seconds() + 60, false);
  assert_eq!(expired.iter().map(|notes| notes.lease_id.as_str()).collect::<Vec<_>>(), [mine.id.as_str()]);
  assert!(!mine_dir.exists() && their_dir.is_dir(), "the held lease of the other repository keeps its notes");
  assert_eq!(roots.all(), Vec::new(), "nor lists them");
}

/// A reader finds the notes in the pool directory first, then those a brd before kept in the common dir, which stay
/// there, read only: nothing moves them, the return closes them where the link of the slot points, and they expire
#[test]
fn the_notes_of_a_brd_before_are_read_where_they_are_and_expire_there() {
  let pool = Pool::new();
  let old_root = legacy_notes_root(&pool.git_common_dir);
  let (old, new) = (Pool::lease("old"), Pool::lease("new"));
  let old_dir = open_notes(&old_root, &pool.slot, &pool.git_common_dir, &old).unwrap().dir;
  write(&pool.notes_local().join("gate.log"), "green\n");
  let roots = NotesRoots::of(&pool.git_common_dir, &store_of(&pool.slot, Some(&old)), None, None);
  assert_eq!(
    roots.places().map(Path::to_path_buf).collect::<Vec<_>>(),
    [
      std::fs::canonicalize(&pool.root).map_or_else(|_| pool.root.clone(), |root| PathBuf::from(display_path(&root))),
      PathBuf::from(display_path(&std::fs::canonicalize(&old_root).unwrap()))
    ]
  );
  let canonical = |path: &Path| std::fs::canonicalize(path).unwrap();
  assert_eq!(roots.find(&old.id).map(|notes| canonical(&notes.dir)), Some(canonical(&old_dir)));

  let closed = close_notes(&roots, &pool.slot, &old.id).unwrap();
  assert_eq!(canonical(&closed.dir), canonical(&old_dir), "closed where the link pointed");
  assert!(read_notes(&old_root, &old.id).unwrap().record.returned_at.is_some());
  assert_eq!(std::fs::read_to_string(old_dir.join("gate.log")).unwrap(), "green\n");

  let new_dir = pool.open(&new);
  assert_eq!(new_dir, notes_dir(&pool.root, &new.id), "a new lease goes into the pool directory");
  let listed: Vec<String> = roots.all().into_iter().map(|notes| notes.record.holder).collect();
  assert_eq!(listed.len(), 2, "{listed:?}");
  let held: HashSet<String> = [new.id].into();
  let expired = expire_notes(&roots, &held, Duration::from_secs(1), now_seconds() + 60, false);
  assert_eq!(expired.iter().map(|notes| notes.lease_id.as_str()).collect::<Vec<_>>(), [old.id.as_str()]);
  assert!(!old_dir.exists() && new_dir.is_dir());
}

/// The expiry deletes only expired notes of each place, nothing else of the pool directory the root is in
#[test]
fn the_expiry_deletes_nothing_beside_the_notes_in_the_pool_directory() {
  let pool = Pool::new();
  let returned = Pool::lease("returned");
  pool.open(&returned);
  close_notes(&pool.roots(), &pool.slot, &returned.id).unwrap();
  let pool_dir = pool.root.parent().unwrap().to_path_buf();
  write(&pool_dir.join("1/repo/kept.txt"), "slot\n");
  write(&pool_dir.join("probe.log"), "beside\n");
  let expired = expire_notes(&pool.roots(), &HashSet::new(), Duration::from_secs(1), now_seconds() + 60, false);
  assert_eq!(expired.len(), 1, "{expired:?}");
  assert!(pool_dir.join("1/repo/kept.txt").exists() && pool_dir.join("probe.log").exists());
  assert!(pool.root.is_dir(), "the root stays");
}

/// `brd notes --holder lead`: the notes of a holder without a lease, made once in the root, `holder-lead` with its record
/// and no link anywhere, then found again by each run, which moves `touched_at`; `all` lists them with the leases
#[test]
fn the_notes_of_a_holder_are_made_once_and_found_again() {
  let pool = Pool::new();
  let (notes, made) = open_holder_notes(&pool.roots(), &pool.root, &pool.git_common_dir, "lead", 100).unwrap();
  assert!(made);
  assert_eq!(notes.dir, PathBuf::from(canonical_path(&notes_dir(&pool.root, "holder-lead"))));
  assert!(notes.dir.is_dir() && is_holder_notes(&notes.record));
  assert_eq!(
    (notes.record.holder.as_str(), notes.record.slot.as_str(), notes.record.leased_at, notes.record.touched_at),
    ("lead", "", 100, Some(100))
  );
  assert_eq!(notes.record.repository, Some(canonical_path(&pool.git_common_dir)));
  assert!(pool.notes_local().symlink_metadata().is_err(), "no link in a checkout");
  assert!(!pool.git_common_dir.join("info/exclude").exists(), "nothing in info/exclude");
  write(&notes.dir.join("brief.md"), "brief\n");

  let (again, made) = open_holder_notes(&pool.roots(), &pool.root, &pool.git_common_dir, "lead", 200).unwrap();
  assert!(!made);
  assert_eq!(again.dir, notes.dir);
  assert_eq!((again.record.leased_at, again.record.touched_at), (100, Some(200)));
  assert_eq!(read_notes(&pool.root, "holder-lead").unwrap().record.touched_at, Some(200));
  assert_eq!(std::fs::read_to_string(again.dir.join("brief.md")).unwrap(), "brief\n");
  assert_eq!(pool.roots().all().iter().map(|notes| notes.record.lease_id.as_str()).collect::<Vec<_>>(), ["holder-lead"]);
}

/// The record of the notes of a holder has no `slot`, which every brd before requires: such a brd reads no record of
/// them, so it neither lists nor expires them by the time of their first run; a record of a lease it still reads
#[test]
fn a_brd_before_reads_no_record_of_the_notes_of_a_holder() {
  /// The fields a brd before requires of a record
  #[derive(serde::Deserialize)]
  #[expect(dead_code, reason = "only whether the record parses matters")]
  struct OldRecord {
    lease_id: String,
    holder: String,
    slot: String,
    leased_at: u64,
    linked: bool,
  }
  let pool = Pool::new();
  open_holder_notes(&pool.roots(), &pool.root, &pool.git_common_dir, "lead", 100).unwrap();
  let lease = Pool::lease("lane");
  pool.open(&lease);
  let holder_record: serde_json::Value = serde_json::from_slice(&std::fs::read(record_path(&pool.root, "holder-lead")).unwrap()).unwrap();
  assert_eq!(holder_record.get("slot"), None, "{holder_record}");
  assert!(serde_json::from_value::<OldRecord>(holder_record).is_err());
  serde_json::from_slice::<OldRecord>(&std::fs::read(record_path(&pool.root, &lease.id)).unwrap()).expect("a record of a lease parses");
  assert_eq!(unrecorded(&pool), Vec::<String>::new(), "the directory has its record beside it");
}

/// A holder names notes only with a plain name: no path (`/`, `..`), no flag, no capital (one spelling where the file
/// system ignores case), at most 64 characters; nothing is made for another
#[test]
fn a_holder_name_that_is_no_plain_name_makes_no_notes() {
  let pool = Pool::new();
  for holder in ["", "../up", "a/b", ".", "..", "-flag", "Lead", "lead.", "two words", "brd-host/1", &"a".repeat(65)] {
    let error = open_holder_notes(&pool.roots(), &pool.root, &pool.git_common_dir, holder, 100).unwrap_err();
    assert!(
      matches!(error.downcast_ref::<LeaseRefusal>(), Some(LeaseRefusal::InvalidNotesHolder(name)) if name == holder),
      "{holder:?}: {error:#}"
    );
  }
  for holder in ["lead", "lane-1", "a", "ijai-7834.lead_2", &"a".repeat(64)] {
    assert!(open_holder_notes(&pool.roots(), &pool.root, &pool.git_common_dir, holder, 100).is_ok(), "{holder:?}");
  }
  assert_eq!(unrecorded(&pool), Vec::<String>::new());
  assert_eq!(pool.roots().all().len(), 5);
}

/// Notes of that holder of another repository, in a root that two share (`branchdeck.leasePool`), are refused and kept
/// as they are; the other repository finds its own
#[test]
fn the_notes_of_a_holder_of_another_repository_are_refused() {
  let pool = Pool::new();
  let other = pool.dir.path().join("other/.git");
  std::fs::create_dir_all(&other).unwrap();
  let (theirs, _) = open_holder_notes(&NotesRoots::at(&pool.root), &pool.root, &other, "lead", 100).unwrap();
  let error = open_holder_notes(&pool.roots(), &pool.root, &pool.git_common_dir, "lead", 200).unwrap_err();
  assert!(
    matches!(error.downcast_ref::<LeaseRefusal>(), Some(LeaseRefusal::NotesOfAnother { holder, .. }) if holder == "lead"),
    "{error:#}"
  );
  assert_eq!(read_notes(&pool.root, "holder-lead").unwrap().record, theirs.record, "the record of the other stays");
  assert!(!open_holder_notes(&NotesRoots::at(&pool.root), &pool.root, &other, "lead", 300).unwrap().1);
}

/// The notes of a holder expire `keep` after their last use: the later of their last `brd notes` and of the newest
/// write in them, so a lead that writes without running `brd notes` again keeps them; never with `keep` 0, and a plan
/// deletes nothing
#[test]
fn the_notes_of_a_holder_expire_after_their_last_use() {
  let pool = Pool::new();
  let t0 = now_seconds();
  let (notes, _) = open_holder_notes(&pool.roots(), &pool.root, &pool.git_common_dir, "lead", t0).unwrap();
  let keep = Duration::from_hours(24);
  let at = |seconds: u64| std::time::UNIX_EPOCH + Duration::from_secs(seconds);
  assert_eq!(expires_at(&notes.record, &HashSet::new(), keep), Some(t0 + DAY), "from the last run at the earliest");
  // a write a day and a half later, deep in the notes
  let log = notes.dir.join("lane-1/gate.log");
  write(&log, "green\n");
  test_utils::git_test_utils::set_modified(&log, at(t0 + DAY + DAY / 2));

  assert!(expire_notes(&pool.roots(), &HashSet::new(), keep, t0 + 2 * DAY, false).is_empty(), "the write holds them");
  assert!(expire_notes(&pool.roots(), &HashSet::new(), Duration::ZERO, t0 + 30 * DAY, false).is_empty(), "keep 0");
  let planned = expire_notes(&pool.roots(), &HashSet::new(), keep, t0 + 3 * DAY, true);
  assert_eq!(
    planned
      .iter()
      .map(|notes| (notes.lease_id.as_str(), notes.holder.as_deref(), notes.returned_at))
      .collect::<Vec<_>>(),
    [("holder-lead", Some("lead"), t0 + DAY + DAY / 2)]
  );
  assert!(notes.dir.is_dir(), "a plan deletes nothing");

  // a run of `brd notes` holds them as a write does
  open_holder_notes(&pool.roots(), &pool.root, &pool.git_common_dir, "lead", t0 + 3 * DAY).unwrap();
  assert!(
    expire_notes(&pool.roots(), &HashSet::new(), keep, t0 + 3 * DAY + DAY / 2, false).is_empty(),
    "the run holds them"
  );
  let expired = expire_notes(&pool.roots(), &HashSet::new(), keep, t0 + 4 * DAY, false);
  assert_eq!(expired.len(), 1, "{expired:?}");
  assert_eq!((expired[0].returned_at, &expired[0].error), (t0 + 3 * DAY, &None));
  assert!(!notes.dir.exists() && read_notes(&pool.root, "holder-lead").is_none());
}
