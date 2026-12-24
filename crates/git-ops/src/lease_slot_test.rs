use crate::lease_slot::{
  CHANGES_PATCH, CheckoutWorkers, FSMONITOR_FROM, LeaseFsmonitor, LfsFiles, PreserveRefusal, STAGED_PATCH, SlotDaemon, SlotMove, UntrackedFiles, attach_new_branch, checkout_slot,
  clean_cloned_slot, discard_slot_changes, fsmonitor_vouches, keeps_daemon, lease_config, linked_worktree, move_clean_slot, preserve_slot_changes, register_slot,
  slot_change_entries, slot_changes, start_fsmonitor_daemon, unlock_slot, worktrees_under,
};
use std::path::{Path, PathBuf};
use test_utils::fsmonitor_daemon::FsmonitorDaemon;
use test_utils::git_test_utils::{TestRepo, append_config};
use test_utils::process_budget::{assert_processes, counting};

/// A repository with a commit, and the path of a slot that is not there yet in a directory of its own
struct Fixture {
  repo: TestRepo,
  head: String,
  dir: tempfile::TempDir,
  slot: PathBuf,
}

impl Fixture {
  fn new() -> Self {
    let repo = TestRepo::new();
    let head = repo.create_commit("Initial commit", "README.md", "# Test");
    let dir = tempfile::tempdir().unwrap();
    let slot = dir.path().join("slot");
    Self { repo, head, dir, slot }
  }

  fn register(&self, locked: bool) {
    register_slot(self.repo.git_executor(), self.repo.path_str(), &self.slot, &self.head, locked).unwrap();
  }

  fn unlock(&self) {
    unlock_slot(self.repo.git_executor(), self.repo.path_str(), &self.slot).unwrap();
  }
}

/// A new slot by a clone is away between the move of the `.git` file of its registration and the move of the clone to
/// its path (`swap_git_link`); a `worktree prune` beside it (a get ran one then; the user's, a gc's) deleted its admin
/// directory, and the get failed with "is not a linked worktree after its clone". The registration is locked until the
/// clone is in place, and prunable again after `unlock_slot`
#[test]
fn a_prune_while_a_cloned_slot_is_away_keeps_its_registration_until_the_unlock() {
  let fixture = Fixture::new();
  let away = fixture.dir.path().join("slot.cloning");
  let prune_while_away = || {
    std::fs::rename(&fixture.slot, &away).unwrap();
    fixture.repo.git(&["worktree", "prune"]);
    std::fs::rename(&away, &fixture.slot).unwrap();
  };

  fixture.register(true);
  prune_while_away();
  assert!(linked_worktree(&fixture.slot).is_some(), "a prune beside it keeps the registration");

  fixture.unlock();
  assert!(!fixture.repo.git(&["worktree", "list", "--porcelain"]).contains("locked"));
  prune_while_away();
  assert!(linked_worktree(&fixture.slot).is_none(), "an unlocked slot whose directory is gone is pruned as before");
}

/// A slot deleted by hand leaves its registration: a new slot at its path takes it over (`--force`), with no `worktree
/// prune`, whose run beside the `worktree add` of another get deleted the admin directory that add had just made
#[test]
fn a_new_slot_takes_over_the_registration_of_a_slot_deleted_by_hand() {
  let fixture = Fixture::new();
  let delete_by_hand = || std::fs::remove_dir_all(&fixture.slot).unwrap();
  let registrations = || {
    let listed = fixture.repo.git(&["worktree", "list", "--porcelain"]);
    listed.lines().filter(|line| line.starts_with("worktree ")).count()
  };

  fixture.register(false);
  delete_by_hand();
  fixture.register(false);
  assert_eq!(registrations(), 2, "the main worktree and the slot, once");

  delete_by_hand();
  fixture.register(true);
  fixture.unlock();
  assert!(linked_worktree(&fixture.slot).is_some());
  assert_eq!(registrations(), 2, "the main worktree and the slot, once");
}

/// A repository with two commits: `a.txt` in the first, `b.txt` added by the second; HEAD detached at the first, with an
/// untracked file outside the diff, so a move must leave it
struct MoveFixture {
  repo: TestRepo,
  first: String,
  second: String,
}

impl MoveFixture {
  fn new() -> Self {
    let repo = TestRepo::new();
    let first = repo.create_commit("Add a", "a.txt", "a\n");
    let second = repo.create_commit("Add b", "b.txt", "b\n");
    repo.git(&["checkout", "--quiet", "--detach", &first]);
    std::fs::write(repo.path().join("outside.txt"), "outside\n").unwrap();
    Self { repo, first, second }
  }

  fn head(&self) -> (String, String) {
    let head = self.repo.git(&["rev-parse", "HEAD"]);
    let branch = self.repo.git(&["rev-parse", "--symbolic-full-name", "HEAD"]);
    (head, branch)
  }
}

/// A slot at the commit already costs the `rev-parse` of its HEAD and writes nothing; another detached HEAD moves by
/// the diff (`reset --merge`), which writes the paths of the diff and leaves every other file, and the index matches
#[test]
fn a_clean_slot_moves_by_the_diff_and_one_at_the_commit_stays() {
  let fixture = MoveFixture::new();
  let slot = fixture.repo.path_str();
  let a_mtime = std::fs::metadata(fixture.repo.path().join("a.txt")).unwrap().modified().unwrap();

  let git = counting();
  assert_eq!(
    move_clean_slot(&git, slot, &fixture.first, (CheckoutWorkers::default(), SlotDaemon::Repository)).unwrap(),
    SlotMove::Kept
  );
  assert_processes(&git, &[("rev-parse", 1)]);

  let git = counting();
  assert_eq!(
    move_clean_slot(&git, slot, &fixture.second, (CheckoutWorkers::default(), SlotDaemon::Repository)).unwrap(),
    SlotMove::Switched
  );
  assert_processes(&git, &[("reset", 1), ("rev-parse", 1)]);
  assert_eq!(fixture.head(), (fixture.second.clone(), "HEAD".to_string()));
  assert_eq!(std::fs::read_to_string(fixture.repo.path().join("b.txt")).unwrap(), "b\n");
  assert_eq!(
    std::fs::metadata(fixture.repo.path().join("a.txt")).unwrap().modified().unwrap(),
    a_mtime,
    "a file outside the diff stays"
  );
  assert!(fixture.repo.path().join("outside.txt").exists());
  assert_eq!(fixture.repo.git(&["status", "--porcelain", "--untracked-files=no"]), "");
}

/// A HEAD on a branch is detached first, so the move leaves the branch where it was
#[test]
fn a_slot_on_a_branch_is_detached_before_the_move_and_its_branch_stays() {
  let fixture = MoveFixture::new();
  let slot = fixture.repo.path_str();
  fixture.repo.git(&["checkout", "--quiet", "-b", "kept", &fixture.first]);

  assert_eq!(
    move_clean_slot(fixture.repo.git_executor(), slot, &fixture.second, (CheckoutWorkers::default(), SlotDaemon::Repository)).unwrap(),
    SlotMove::Switched
  );
  assert_eq!(fixture.head(), (fixture.second.clone(), "HEAD".to_string()));
  assert_eq!(fixture.repo.git(&["rev-parse", "refs/heads/kept"]), fixture.first);

  fixture.repo.git(&["checkout", "--quiet", "kept"]);
  assert_eq!(
    move_clean_slot(fixture.repo.git_executor(), slot, &fixture.first, (CheckoutWorkers::default(), SlotDaemon::Repository)).unwrap(),
    SlotMove::Kept
  );
  assert_eq!(fixture.head(), (fixture.first.clone(), "HEAD".to_string()));
}

/// An untracked file in a path of the diff refuses the move with git's words, and nothing moved: the caller checks out
/// every file instead
#[test]
fn an_untracked_file_in_a_path_of_the_diff_refuses_the_move() {
  let fixture = MoveFixture::new();
  std::fs::write(fixture.repo.path().join("b.txt"), "in the way\n").unwrap();

  let moved = move_clean_slot(
    fixture.repo.git_executor(),
    fixture.repo.path_str(),
    &fixture.second,
    (CheckoutWorkers::default(), SlotDaemon::Repository),
  )
  .unwrap();
  let SlotMove::Refused(reason) = moved else { panic!("{moved:?}") };
  assert!(reason.contains("b.txt"), "{reason}");
  assert_eq!(fixture.head(), (fixture.first.clone(), "HEAD".to_string()));
  assert_eq!(std::fs::read_to_string(fixture.repo.path().join("b.txt")).unwrap(), "in the way\n");
}

/// A new branch is created at the commit and HEAD attached to it in one transaction, reading no file; a branch that
/// exists fails it and HEAD stays detached
#[test]
fn a_new_branch_is_attached_in_one_transaction_and_an_existing_one_fails_it() {
  let fixture = MoveFixture::new();
  let slot = fixture.repo.path_str();

  let git = counting();
  attach_new_branch(&git, slot, "feature", &fixture.first).unwrap();
  assert_processes(&git, &[("update-ref", 1)]);
  assert_eq!(fixture.head(), (fixture.first.clone(), "refs/heads/feature".to_string()));

  fixture.repo.git(&["checkout", "--quiet", "--detach", &fixture.first]);
  assert!(attach_new_branch(fixture.repo.git_executor(), slot, "feature", &fixture.first).is_err());
  assert_eq!(fixture.head(), (fixture.first.clone(), "HEAD".to_string()));
}

/// The `opendir` calls of one `status` that may not write the index (the executor's default) in `repo`, from its trace2
/// in `trace`: how many directories the untracked cache did not answer
fn opened_directories(repo: &TestRepo, trace: &Path) -> u64 {
  std::fs::write(trace, "").unwrap();
  repo.git(&["status", "--porcelain=v1", "-z", "--untracked-files=normal"]);
  std::fs::read_to_string(trace)
    .unwrap()
    .lines()
    .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
    .filter(|event| event["event"] == "data" && event["category"] == "read_directory" && event["key"] == "opendir")
    .filter_map(|event| event["value"].as_str().and_then(|value| value.parse().ok()))
    .next_back()
    .unwrap_or_else(|| panic!("no read_directory in the trace"))
}

/// The clean of a clone and the discard of a return list the untracked files with a `status` that writes the index of
/// the slot: the next `status` finds the untracked cache filled. The clean answers the changes its last `status` found,
/// so a clone needs no second `status`
#[test]
fn the_clean_of_a_clone_and_a_discard_leave_the_untracked_cache_warm() {
  let repo = TestRepo::new();
  append_config(repo.path(), &[("core.untrackedCache", "true")]);
  let files: Vec<(String, String)> = (0..20).map(|n| (format!("dir{n}/sub/file.txt"), format!("{n}\n"))).collect();
  let files: Vec<(&str, &str)> = files.iter().map(|(path, content)| (path.as_str(), content.as_str())).collect();
  repo.create_commit_with_files("Add the directories", &files);
  let trace = tempfile::tempdir().unwrap();
  let trace = trace.path().join("trace2.json");
  // the counters of `read_directory` are nested deeper than the 2 levels trace2 keeps by default
  let _env = test_utils::env_vars::EnvVars::set(&[("GIT_TRACE2_EVENT", trace.as_os_str()), ("GIT_TRACE2_EVENT_NESTING", std::ffi::OsStr::new("10"))]);
  // git leaves a directory changed in the second of the index write out of the cache; a real slot's are older
  let hour_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
  for (dir, _) in &files {
    for dir in Path::new(dir).ancestors().skip(1).filter(|dir| !dir.as_os_str().is_empty()) {
      test_utils::git_test_utils::set_modified(&repo.path().join(dir), hour_ago);
    }
  }
  let empty_cache = || {
    repo.git(&["update-index", "--no-untracked-cache"]);
    repo.git(&["update-index", "--untracked-cache"]);
  };

  std::fs::write(repo.path().join("dir0/sub/file.txt"), "changed\n").unwrap();
  std::fs::write(repo.path().join("left.txt"), "left\n").unwrap();
  empty_cache();
  assert!(opened_directories(&repo, &trace) > 40, "an empty cache opens every directory");
  let changes = clean_cloned_slot(repo.git_executor(), repo.path_str(), UntrackedFiles::Normal).unwrap();
  assert_eq!(changes, ["dir0/sub/file.txt"]);
  assert!(!repo.path().join("left.txt").exists());
  let warm = opened_directories(&repo, &trace);
  assert!(warm <= 2, "a status after the clean opened {warm} directories");

  std::fs::write(repo.path().join("left.txt"), "left\n").unwrap();
  empty_cache();
  discard_slot_changes(repo.git_executor(), repo.path_str(), UntrackedFiles::Normal).unwrap();
  assert_eq!(repo.git(&["status", "--porcelain"]), "");
  let warm = opened_directories(&repo, &trace);
  assert!(warm <= 2, "a status after the discard opened {warm} directories");
}

/// A cloned slot holds copies of the nested repositories of its template, which `clean -fd` keeps: the clean of a clone
/// removes them (`clean -ffd`). A discard keeps a nested repository, the work of the holder, and fails naming it
#[test]
fn the_clean_of_a_clone_removes_a_nested_repository_and_a_discard_names_it() {
  let repo = TestRepo::new();
  repo.create_commit("Initial commit", "README.md", "# Test");
  let nest = |name: &str| {
    let nested = repo.path().join(name);
    std::fs::create_dir_all(&nested).unwrap();
    repo.git(&["-C", nested.to_str().unwrap(), "init", "--quiet"]);
    std::fs::write(nested.join("file.txt"), "nested\n").unwrap();
  };

  nest(".claude/worktrees/copy");
  std::fs::write(repo.path().join("left.txt"), "left\n").unwrap();
  let changes = clean_cloned_slot(repo.git_executor(), repo.path_str(), UntrackedFiles::Normal).unwrap();
  assert_eq!(changes, Vec::<String>::new());
  assert!(!repo.path().join(".claude/worktrees/copy").exists() && !repo.path().join("left.txt").exists());
  assert_eq!(repo.git(&["status", "--porcelain", "--untracked-files=all"]), "");

  nest("work");
  let error = discard_slot_changes(repo.git_executor(), repo.path_str(), UntrackedFiles::Normal).unwrap_err();
  assert!(format!("{error:#}").contains("e.g. work/"), "{error:#}");
  assert!(repo.path().join("work/file.txt").exists(), "a discard keeps a nested repository");
}

/// The linked worktrees below a directory, as their admin directories name them without git: an absolute and a relative
/// `gitdir` (`--relative-paths`) below it, never one outside it, the directory itself, or one whose directory is gone
#[test]
fn the_worktrees_under_a_directory_are_those_its_admin_directories_name_below_it() {
  let fixture = Fixture::new();
  let root = fixture.repo.path();
  let common_dir = root.join(".git");
  let add = |path: &Path, relative: bool| {
    let path = path.to_str().unwrap();
    if relative {
      fixture.repo.git(&["worktree", "add", "--quiet", "--relative-paths", "--detach", path]);
    } else {
      fixture.repo.git(&["worktree", "add", "--quiet", "--detach", path]);
    }
  };
  add(&root.join(".claude/worktrees/a"), false);
  add(&root.join("build/b"), true);
  add(&root.join("gone"), false);
  std::fs::remove_dir_all(root.join("gone")).unwrap();
  // outside the directory, and the directory itself as the registration of a slot
  fixture.register(false);

  assert_eq!(worktrees_under(&common_dir, root), [".claude/worktrees/a", "build/b"]);
  assert_eq!(worktrees_under(&common_dir, &root.join(".claude")), ["worktrees/a"]);
  assert_eq!(worktrees_under(&common_dir, &fixture.slot), Vec::<String>::new());
  assert_eq!(worktrees_under(&common_dir, fixture.dir.path()), ["slot"]);
}

/// The names in the git dir of a worktree, but the private copies of a preserve that are gone again
fn git_dir_names(git_dir: &Path) -> Vec<String> {
  let mut names: Vec<String> = std::fs::read_dir(git_dir)
    .unwrap()
    .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
    .collect();
  names.sort();
  names
}

/// The patches of the local changes of a slot with a split index: `changes.patch` carries the files, `staged.patch` the
/// version the index held where it differs from the file, the proof passes, and the index of the slot, its shared
/// index and its git dir stay as they were. A bound below the patch writes none
#[test]
fn the_patches_of_a_slot_carry_its_files_and_its_index_and_leave_its_split_index_as_it_was() {
  let fixture = Fixture::new();
  append_config(fixture.repo.path(), &[("core.splitIndex", "true")]);
  fixture.register(false);
  let slot = fixture.slot.to_str().unwrap();
  let git = fixture.repo.git_executor();
  checkout_slot(git, slot, &fixture.head, (CheckoutWorkers::default(), SlotDaemon::Repository), LfsFiles::Content).unwrap();
  std::fs::write(fixture.slot.join("README.md"), "# Staged\n").unwrap();
  git.execute_command(&["add", "README.md"], slot).unwrap();
  std::fs::write(fixture.slot.join("README.md"), "# In the file\n").unwrap();
  std::fs::write(fixture.slot.join("new.txt"), "new\n").unwrap();
  let git_dir = linked_worktree(&fixture.slot).unwrap().git_dir;
  assert!(git_dir_names(&git_dir).iter().any(|name| name.starts_with("sharedindex.")), "{:?}", git_dir_names(&git_dir));
  let names = git_dir_names(&git_dir);
  let index = std::fs::read(git_dir.join("index")).unwrap();
  let changes = slot_change_entries(git, slot).unwrap();

  let patches = fixture.dir.path().join("patches");
  let preserved = preserve_slot_changes(git, slot, &patches, 1 << 20).unwrap().unwrap();
  assert_eq!((&preserved.base, preserved.staged), (&fixture.head, true));
  let changed = std::fs::read_to_string(patches.join(CHANGES_PATCH)).unwrap();
  assert!(changed.contains("+# In the file") && changed.contains("+new"), "{changed}");
  let staged = std::fs::read_to_string(patches.join(STAGED_PATCH)).unwrap();
  assert!(staged.contains("+# Staged") && !staged.contains("new.txt"), "{staged}");
  assert_eq!(
    (git_dir_names(&git_dir), std::fs::read(git_dir.join("index")).unwrap()),
    (names, index),
    "the git dir stays"
  );
  assert_eq!(slot_change_entries(git, slot).unwrap(), changes, "the slot stays");

  let small = fixture.dir.path().join("small");
  assert_eq!(
    preserve_slot_changes(git, slot, &small, 10).unwrap(),
    Err(PreserveRefusal::TooLarge { max: 10, largest: None })
  );
  assert!(!small.join(CHANGES_PATCH).exists());
}

/// The lane of the heavy turn and the jobserver are keys of the whole machine: a repository's own config names neither,
/// the global config names both
#[test]
fn the_keys_of_the_machine_come_from_the_global_config_alone() {
  let hermetic = test_utils::hermetic_git::HermeticGit::new();
  let repo = TestRepo::new();
  append_config(
    repo.path(),
    &[
      ("branchdeck.hostLaneClasses", "accio-land*"),
      ("branchdeck.hostLaneCores", "6"),
      ("branchdeck.hostJobserver", "16"),
    ],
  );
  let config = lease_config(repo.git_executor(), repo.path_str()).unwrap();
  assert_eq!((config.host_lane_classes, config.host_lane_cores, config.host_jobserver), (None, None, None));
  std::fs::write(
    hermetic.global_config(),
    "[branchdeck]\n\thostLaneClasses = accio-land*\n\thostLaneCores = 6\n\thostJobserver = 16\n",
  )
  .unwrap();
  let config = lease_config(repo.git_executor(), repo.path_str()).unwrap();
  assert_eq!(
    (config.host_lane_classes.as_deref(), config.host_lane_cores.as_deref(), config.host_jobserver.as_deref()),
    (Some("accio-land*"), Some("6"), Some("16"))
  );
}

/// `branchdeck.leaseFsmonitor=true`: a slot without a daemon runs its gits as configured until the started daemon
/// watches it; then the `status` of the slot names the daemon with `-c` and leaves its token and the untracked cache in
/// the index, which the next `status` of a tool asks. A repository that sets `core.fsmonitor` decides itself, and `auto`
/// keeps no daemon in a small repository
#[test]
fn the_daemon_of_a_slot_is_named_with_c_once_it_watches_and_leaves_its_token_in_the_index() {
  let repo = TestRepo::new();
  repo.create_commit("Add a", "a.txt", "a\n");
  let slot = repo.path_str();
  let git = repo.git_executor();
  let config = lease_config(git, slot).unwrap();
  assert_eq!(SlotDaemon::of(git, slot, &config), SlotDaemon::Repository, "auto: a small repository keeps no daemon");

  append_config(repo.path(), &[("branchdeck.leaseFsmonitor", "true")]);
  let config = lease_config(git, slot).unwrap();
  let offline = SlotDaemon::of(git, slot, &config);
  assert_eq!(offline, SlotDaemon::Offline);
  assert!(offline.config().is_empty(), "no git waits for a daemon that is not up");

  start_fsmonitor_daemon(git, slot).unwrap();
  // the start returns before the daemon watches
  let _daemon = FsmonitorDaemon::watching(repo.path());
  let online = SlotDaemon::of(git, slot, &config);
  assert_eq!(online, SlotDaemon::Online { untracked_cache: true });
  assert_eq!(online.config()[..4], ["-c", "core.fsmonitor=true", "-c", "core.untrackedCache=true"]);

  std::fs::write(repo.path().join("a.txt"), "changed\n").unwrap();
  std::fs::write(repo.path().join("new.txt"), "new\n").unwrap();
  assert_eq!(slot_changes(git, slot, UntrackedFiles::Normal, online).unwrap(), ["a.txt", "new.txt"]);
  let index = std::fs::read(repo.path().join(".git/index")).unwrap();
  for extension in [&b"FSMN"[..], b"UNTR"] {
    assert!(index.windows(4).any(|window| window == extension), "the index keeps {}", String::from_utf8_lossy(extension));
  }

  append_config(repo.path(), &[("core.fsmonitor", "false")]);
  assert_eq!(
    SlotDaemon::of(git, slot, &lease_config(git, slot).unwrap()),
    SlotDaemon::Repository,
    "the repository's core.fsmonitor decides"
  );
}

/// The fsmonitor vouches for the index of a slot once a `status` that may write it ran, and no longer once the daemon
/// gave a new token, though the same daemon runs on: a `status` that may not write the index changes nothing then, one
/// that may write it does
#[cfg(unix)]
#[test]
fn the_fsmonitor_vouches_for_the_index_until_the_daemon_gives_a_new_token() {
  let repo = TestRepo::new();
  repo.create_commit("Add a", "a.txt", "a\n");
  let slot = repo.path_str();
  let git = repo.git_executor();
  append_config(repo.path(), &[("branchdeck.leaseFsmonitor", "true")]);
  let config = lease_config(git, slot).unwrap();
  start_fsmonitor_daemon(git, slot).unwrap();
  let daemon = FsmonitorDaemon::watching(repo.path());
  let online = SlotDaemon::of(git, slot, &config);
  let vouches = || fsmonitor_vouches(git, slot, online).unwrap();
  let status = || slot_changes(git, slot, UntrackedFiles::Normal, online).unwrap();
  assert!(!vouches(), "an index without a token");

  status();
  assert!(vouches(), "the status wrote the token of the daemon");
  std::fs::write(repo.path().join("untracked.txt"), "new\n").unwrap();
  assert!(vouches(), "an untracked file beside it answers nothing");

  daemon.resync();
  assert!(!vouches(), "the daemon does not know the token of before");
  git.execute_command(&["-c", "core.fsmonitor=true", "status", "--porcelain=v1"], slot).unwrap();
  assert!(!vouches(), "a status that may not write leaves the index as it was");
  status();
  assert!(vouches(), "a status that may write stores the new token");
}

/// Without a tracked file at the top level nothing tells whether the fsmonitor vouches for the index, so it does not, and
/// a slot without any file there runs no git, whose `ls-files` without a path would list the whole index
#[test]
fn an_index_without_a_top_level_file_is_not_vouched_for() {
  let repo = TestRepo::new();
  repo.create_commit("Add a", "dir/a.txt", "a\n");
  let git = counting();
  assert!(!fsmonitor_vouches(&git, repo.path_str(), SlotDaemon::Repository).unwrap());
  assert_processes(&git, &[]);
  std::fs::write(repo.path().join("untracked.txt"), "new\n").unwrap();
  assert!(!fsmonitor_vouches(&git, repo.path_str(), SlotDaemon::Repository).unwrap());
  assert_processes(&git, &[("ls-files", 1)]);
}

/// The gits of the pool ask an fsmonitor in a slot where the daemon the pool keeps watches, and where the repository's
/// `core.fsmonitor` is no false: git's daemon, or the hook it names. The last value wins, as in git
#[test]
fn the_gits_of_a_slot_ask_an_fsmonitor_by_the_config() {
  let repo = TestRepo::new();
  let config = || lease_config(repo.git_executor(), repo.path_str()).unwrap();
  let online = SlotDaemon::Online { untracked_cache: true };
  let asks = |daemon: SlotDaemon| daemon.asks_fsmonitor(&config());
  assert_eq!([SlotDaemon::Repository, SlotDaemon::Offline, online].map(asks), [false, false, true], "no core.fsmonitor");
  for (value, on) in [("true", true), ("false", false), ("/hooks/fsmonitor", true), ("0", false)] {
    append_config(repo.path(), &[("core.fsmonitor", value)]);
    assert_eq!(config().fsmonitor, LeaseFsmonitor::Repository { on }, "{value}");
    assert_eq!(asks(SlotDaemon::Repository), on, "{value}");
  }
}

/// `auto` keeps the daemon only where the platform watches without inotify (macOS) and only in a repository of
/// `FSMONITOR_FROM` index entries or more; `true` keeps it everywhere, `false` and the repository's `core.fsmonitor` nowhere
#[test]
fn auto_keeps_the_daemon_only_on_a_platform_without_inotify_and_in_a_large_repository() {
  let large = Some(FSMONITOR_FROM);
  let small = Some(FSMONITOR_FROM - 1);
  for (setting, entries, auto_daemon, kept) in [
    (LeaseFsmonitor::Auto, large, true, true),
    (LeaseFsmonitor::Auto, small, true, false),
    (LeaseFsmonitor::Auto, None, true, false),
    (LeaseFsmonitor::Auto, large, false, false),
    (LeaseFsmonitor::On, None, false, true),
    (LeaseFsmonitor::Off, large, true, false),
    (LeaseFsmonitor::Repository { on: true }, large, true, false),
    (LeaseFsmonitor::Repository { on: false }, large, true, false),
  ] {
    assert_eq!(keeps_daemon(setting, entries, auto_daemon), kept, "{setting:?} {entries:?} {auto_daemon}");
  }
  assert_eq!(crate::lease_slot::AUTO_DAEMON, cfg!(target_os = "macos"));
}
