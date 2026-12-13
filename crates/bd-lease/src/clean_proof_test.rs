use crate::clones_lock_test::{get_with_steps, kinds};
#[cfg(target_os = "macos")]
use crate::lease_test::slot_git;
use crate::lease_test::{Fixture, path_of};
use lease_pool::lease::{CleanProof, LeaseStore};
use pretty_assertions::assert_eq;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
#[cfg(target_os = "macos")]
use std::time::Duration;
use test_utils::git_test_utils::append_config;

/// The rules that delete `out/dev-run`, committed with the `.gitignore` that ignores `out/`, so the return deletes an
/// ignored tree
const RULES: &str = "[lease]\nclean = [\n  { delete = \"out/dev-run\" },\n]\n";

/// A fixture whose master holds the clean rules `RULES` and the `.gitignore` that ignores what they delete, and whose
/// config names `ignore` of its home as the global ignore file (`global_excludes`)
fn fixture_with_rules() -> Fixture {
  let fixture = Fixture::new();
  fixture
    .repo
    .create_commit_with_files("Add the clean rules", &[(".gitignore", "/out/\n"), (".branchdeck.toml", RULES)]);
  std::fs::write(global_excludes(&fixture), "*.swp\n").unwrap();
  append_config(fixture.repo.path(), &[("core.excludesFile", &global_excludes(&fixture).to_string_lossy())]);
  fixture
}

/// The global ignore file of git that `fixture_with_rules` names
fn global_excludes(fixture: &Fixture) -> PathBuf {
  fixture.home.path().join("ignore")
}

/// The proof the state of `fixture` holds for the free slot `path`
fn proof_of(fixture: &Fixture, path: &str) -> Option<CleanProof> {
  let store: LeaseStore = serde_json::from_slice(&std::fs::read(fixture.state_file()).unwrap()).unwrap();
  store.slots.into_iter().find(|slot| slot.path == path).and_then(|slot| slot.clean_proof)
}

/// A slot that `fixture` leased and returned, with a file in the tree its rules delete
fn returned_slot(fixture: &Fixture) -> String {
  let path = path_of(&fixture.get(&[]));
  std::fs::create_dir_all(Path::new(&path).join("out/dev-run")).unwrap();
  std::fs::write(Path::new(&path).join("out/dev-run/log.txt"), "run\n").unwrap();
  fixture.give_back(&path);
  path
}

/// The kinds of the steps of a get of `fixture` by `holder`, and whether it reused a slot
fn get_steps(fixture: &Fixture, holder: &str) -> (Vec<&'static str>, bool) {
  let steps = Mutex::new(Vec::new());
  let got = get_with_steps(fixture, holder, &steps).unwrap();
  (kinds(&steps), got.reused)
}

/// A return whose `status` found nothing records the proof of the clean slot: on macOS the mark of the event log, the
/// tree its rules deleted that git ignores, the link of the notes and the global ignore file of the config; the next get of the slot replays the events since
/// then, finds only those of the return, runs no `status` and takes the proof out of the state. Elsewhere no event
/// log: no proof, and the get runs the `status`
#[test_log::test]
fn a_free_slot_proven_clean_since_its_return_is_leased_without_a_status() {
  let fixture = fixture_with_rules();
  let path = returned_slot(&fixture);
  let proof = proof_of(&fixture, &path);

  let (steps, reused) = get_steps(&fixture, "agent");
  assert!(reused);
  if cfg!(target_os = "macos") {
    let proof = proof.expect("a proof of the return");
    assert_eq!(proof.ignored, ["out/dev-run/", "notes.local"], "{proof:?}");
    let excludes = proof.global_excludes.as_ref().expect("the global ignore file");
    assert_eq!(Path::new(&excludes.path), global_excludes(&fixture), "{proof:?}");
    assert_eq!(steps, ["reserve", "prove clean", "checkout"]);
  } else {
    assert_eq!(proof, None);
    assert_eq!(steps, ["reserve", "status", "checkout"]);
  }
  assert_eq!(proof_of(&fixture, &path), None, "the get takes the proof out of the state");
}

/// A return that found local changes and discarded them records no proof: the next get runs the `status`
#[test_log::test]
fn a_return_that_discards_changes_records_no_proof() {
  let fixture = Fixture::new();
  let path = path_of(&fixture.get(&[]));
  std::fs::write(Path::new(&path).join("left.txt"), "left behind\n").unwrap();
  let (code, returned) = fixture.run_in(Path::new(&path), &["lease", "return", "--confirm-preserved"]);
  assert_eq!(code, 0, "{returned}");
  assert_eq!(proof_of(&fixture, &path), None);

  let (steps, reused) = get_steps(&fixture, "agent");
  assert_eq!((steps, reused), (vec!["reserve", "status", "checkout"], true));
}

/// A change of a free slot of a fixture, as a case of `a_change_since_the_return_runs_the_status` makes it
#[cfg(target_os = "macos")]
type Change = dyn Fn(&Fixture, &Path);

/// Each change of a free slot since its return that the proof does not cover refuses it, by its own reason: a write
/// outside what the return left ignored, a `.gitignore`, a `git add` (the index alone), a commit (HEAD alone),
/// `info/exclude`, the global ignore file, a mark too old to replay (no replay runs), a history the log refuses and a
/// write right before the get, which the cookie of the replay brings. The get then runs the `status`. A write under the ignored tree, and a `.gitignore` in it, which git never reads,
/// refuse nothing
#[cfg(target_os = "macos")]
#[test_log::test]
fn a_change_since_the_return_runs_the_status() {
  let cases: [(&str, &Change, Result<(), &str>); 10] = [
    (
      "a write under the ignored tree",
      &|_, slot| {
        std::fs::create_dir_all(slot.join("out/dev-run/sub")).unwrap();
        std::fs::write(slot.join("out/dev-run/sub/.gitignore"), "*\n").unwrap();
      },
      Ok(()),
    ),
    (
      "a write outside it",
      &|_, slot| std::fs::write(slot.join("new.txt"), "new\n").unwrap(),
      Err("new.txt changed"),
    ),
    (
      "a .gitignore",
      &|_, slot| std::fs::write(slot.join(".gitignore"), "/out/\n/new.txt\n").unwrap(),
      Err("the ignore file .gitignore changed"),
    ),
    (
      "a git add",
      &|_, slot| drop(slot_git(&slot.to_string_lossy(), &["add", "--chmod=+x", "a.txt"])),
      Err("the index changed"),
    ),
    (
      "a commit",
      &|_, slot| drop(slot_git(&slot.to_string_lossy(), &["commit", "-q", "--allow-empty", "-m", "Stray"])),
      Err("HEAD moved"),
    ),
    (
      "info/exclude",
      &|fixture, _| {
        let exclude = fixture.repo.path().join(".git/info/exclude");
        let text = std::fs::read_to_string(&exclude).unwrap_or_default();
        std::fs::write(exclude, format!("{text}/stray/\n")).unwrap();
      },
      Err("info/exclude changed"),
    ),
    (
      "the global ignore file",
      &|fixture, _| std::fs::write(global_excludes(fixture), "*.swp\n/stray/\n").unwrap(),
      Err("the global excludes file changed"),
    ),
    (
      "a mark older than the replay allows",
      &|fixture, slot| set_mark(fixture, slot, 1),
      Err("the mark is too old to replay"),
    ),
    (
      "a mark from the future",
      &|fixture, slot| set_mark(fixture, slot, u64::MAX),
      Err("the event log refused the history: Future"),
    ),
    (
      "a write right before the get",
      &|_, slot| std::fs::write(slot.join("late.txt"), "late\n").unwrap(),
      Err("late.txt changed"),
    ),
  ];
  for (case, change, expected) in cases {
    let fixture = fixture_with_rules();
    let path = returned_slot(&fixture);
    change(&fixture, Path::new(&path));
    let proof = proof_of(&fixture, &path).expect("a proof of the return");
    let cookies = fixture.home.path().join("cookies");
    let verdict = proof.verdict(Path::new(&path), &cookies, Duration::from_mins(10)).map_err(|refusal| refusal.to_string());
    assert_eq!(verdict, expected.map_err(str::to_string), "{case}");
    let (steps, _) = get_steps(&fixture, case);
    if expected.is_ok() {
      assert_eq!(steps, ["reserve", "prove clean", "checkout"], "{case}");
    } else {
      assert!(steps.starts_with(&["reserve", "prove clean", "status"]), "{case}: {steps:?}");
    }
  }
}

/// A socket that listens where git's fsmonitor daemon of the slot `slot` listens, so `fsmonitor--daemon status` says
/// that a daemon watches the slot; with the directory of the short link it is bound through, as the path of the git dir
/// of a slot is longer than a socket address holds. A socket left there before goes first, as a daemon that starts
/// makes its socket anew
#[cfg(target_os = "macos")]
fn listen_as_daemon(slot: &str) -> (std::os::unix::net::UnixListener, tempfile::TempDir) {
  let git_dir = slot_git(slot, &["rev-parse", "--absolute-git-dir"]);
  let link = tempfile::Builder::new().prefix("bd").tempdir_in("/tmp").unwrap();
  std::os::unix::fs::symlink(git_dir.trim(), link.path().join("g")).unwrap();
  let socket = link.path().join("g").join(git_ops::lease_slot::FSMONITOR_SOCKET);
  let _ = std::fs::remove_file(&socket);
  (std::os::unix::net::UnixListener::bind(&socket).unwrap(), link)
}

/// The proof of a return records the socket of git's fsmonitor daemon of the slot, and the token in the index is that
/// daemon's. While that daemon listens the proof holds; a daemon that stopped (its socket left, as a reboot or a kill
/// leaves it) or one that started anew (a new socket) refuses it, as another daemon answers the token with every file,
/// and the get runs the `status`, which writes the index. So does a proof of a brd before the record, which names no
/// socket
#[cfg(target_os = "macos")]
#[test_log::test]
fn a_fsmonitor_daemon_that_stopped_or_started_anew_since_the_return_runs_the_status() {
  let fixture = fixture_with_rules();
  let path = path_of(&fixture.get(&[]));
  let first = listen_as_daemon(&path);
  fixture.give_back(&path);
  let git = git_executor::git_command_executor::GitCommandExecutor::new();
  let daemon_verdict = |proof: &CleanProof| proof.daemon_verdict(&git, &path, None).map_err(|refusal| refusal.to_string());
  let names_a_socket = |proof: &CleanProof| proof.daemon.as_ref().is_some_and(|daemon| daemon.exists);

  let proof = proof_of(&fixture, &path).expect("a proof of the return");
  assert!(names_a_socket(&proof), "{proof:?}");
  assert_eq!(daemon_verdict(&proof), Ok(()));
  assert_eq!(get_steps(&fixture, "same daemon").0, ["reserve", "prove clean", "checkout"]);
  fixture.give_back(&path);

  let refused = Err("the fsmonitor daemon is not the one of the return".to_string());
  drop(first);
  let proof = proof_of(&fixture, &path).expect("a proof of the return");
  assert_eq!(daemon_verdict(&proof), refused);
  assert_eq!(get_steps(&fixture, "stopped daemon").0, ["reserve", "prove clean", "status", "checkout"]);
  fixture.give_back(&path);

  let proof = proof_of(&fixture, &path).expect("a proof of the return");
  assert!(names_a_socket(&proof), "the return records the socket the stopped daemon left: {proof:?}");
  let _second = listen_as_daemon(&path);
  assert_eq!(daemon_verdict(&proof), refused);
  assert_eq!(get_steps(&fixture, "new daemon").0, ["reserve", "prove clean", "status", "checkout"]);
  fixture.give_back(&path);

  edit_proof(&fixture, Path::new(&path), |proof| proof.daemon = None);
  assert_eq!(daemon_verdict(&proof_of(&fixture, &path).expect("a proof of the return")), refused);
  assert_eq!(get_steps(&fixture, "older proof").0, ["reserve", "prove clean", "status", "checkout"]);
}

/// A proof whose return saw no daemon holds while none runs, but not beside a daemon that came up since, as the pool
/// starts it at the end of the return: the index holds no token of it, so the `status` of the get writes one. Where the
/// get asked the daemon already (`SlotDaemon::runs`) the verdict takes that answer and asks no second time
#[cfg(target_os = "macos")]
#[test_log::test]
fn a_daemon_that_came_up_after_the_return_refuses_a_proof_that_names_no_socket() {
  let fixture = fixture_with_rules();
  let path = path_of(&fixture.get(&[]));
  fixture.give_back(&path);
  let git = git_executor::git_command_executor::GitCommandExecutor::new();
  let proof = proof_of(&fixture, &path).expect("a proof of the return");
  assert!(proof.daemon.as_ref().is_some_and(|daemon| !daemon.exists), "{proof:?}");
  let daemon_verdict = |runs: Option<bool>| proof.daemon_verdict(&git, &path, runs).map_err(|refusal| refusal.to_string());
  assert_eq!(daemon_verdict(None), Ok(()));
  assert_eq!(daemon_verdict(Some(false)), Ok(()));
  assert_eq!(daemon_verdict(Some(true)), Err("the fsmonitor daemon is not the one of the return".to_string()));
}

/// The proof of the free slot `slot` of `fixture` changed by `change` in its state
#[cfg(target_os = "macos")]
fn edit_proof(fixture: &Fixture, slot: &Path, change: impl FnOnce(&mut CleanProof)) {
  let file = fixture.state_file();
  let mut store: LeaseStore = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
  let free = store.slots.iter_mut().find(|free| Path::new(&free.path) == slot).unwrap();
  change(free.clean_proof.as_mut().unwrap());
  std::fs::write(&file, serde_json::to_vec(&store).unwrap()).unwrap();
}

/// The event id of the mark of the proof of the free slot `slot` of `fixture` set to `event_id` in its state
#[cfg(target_os = "macos")]
fn set_mark(fixture: &Fixture, slot: &Path, event_id: u64) {
  edit_proof(fixture, slot, |proof| proof.event_id = event_id);
}
