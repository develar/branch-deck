use super::*;
use crate::run::Runs;
use pretty_assertions::assert_eq;
use std::cell::Cell;
use std::path::PathBuf;
use std::process::Command;
use sync_utils::fs_retry;
use test_utils::git_test_utils::TestRepo;

/// The pieces of `input`, each with whether it is partial
fn pieces(input: &[u8]) -> Vec<(Vec<u8>, bool)> {
  let mut pieces = Vec::new();
  read_pieces(input, &mut |piece, partial| pieces.push((piece.to_vec(), partial)));
  pieces
}

/// The bytes of `pieces` in their stream: each piece, then its line end unless it is partial
fn joined(pieces: &[(Vec<u8>, bool)]) -> Vec<u8> {
  pieces
    .iter()
    .flat_map(|(piece, partial)| piece.iter().copied().chain((!partial).then_some(b'\n')))
    .collect()
}

fn piece(bytes: &[u8], partial: bool) -> (Vec<u8>, bool) {
  (bytes.to_vec(), partial)
}

#[test]
fn a_line_comes_without_its_line_end_and_a_last_line_without_one_comes_partial() {
  let input = b"one\ntwo\r\n\nthree";
  let got = pieces(input);
  assert_eq!(got, [piece(b"one", false), piece(b"two\r", false), piece(b"", false), piece(b"three", true)]);
  assert_eq!(joined(&got), input, "no byte goes or changes, a carriage return included");
  assert_eq!(pieces(b""), []);
  assert_eq!(pieces(b"\xff\xfe\n"), [piece(b"\xff\xfe", false)], "bytes that are not UTF-8 stay");
}

#[test]
fn a_long_line_comes_in_partial_pieces() {
  let mut input = vec![b'x'; MAX_EVENT_BYTES * 2 + 5];
  input.push(b'\n');
  input.extend_from_slice(b"next\n");
  let got = pieces(&input);
  assert_eq!(
    got.iter().map(|(piece, partial)| (piece.len(), *partial)).collect::<Vec<_>>(),
    [(MAX_EVENT_BYTES, true), (MAX_EVENT_BYTES, true), (5, false), (4, false)]
  );
  assert_eq!(joined(&got), input);
  let exact = [vec![b'y'; MAX_EVENT_BYTES], b"\n".to_vec()].concat();
  assert_eq!(pieces(&exact), [(vec![b'y'; MAX_EVENT_BYTES], false)], "a line of exactly the limit is one piece");
  let unended = vec![b'z'; MAX_EVENT_BYTES + 1];
  assert_eq!(joined(&pieces(&unended)), unended, "a long last line without a line end gets none");
}

/// A character across the bound of a piece, 1, 2 and 3 bytes before it, goes whole into the next piece
#[test]
fn a_character_across_the_bound_goes_whole_into_the_next_piece() {
  for before in 1..=3 {
    let input = [vec![b'x'; MAX_EVENT_BYTES - before], "😀\n".as_bytes().to_vec()].concat();
    let got = pieces(&input);
    assert_eq!(
      got,
      [(vec![b'x'; MAX_EVENT_BYTES - before], true), ("😀".as_bytes().to_vec(), false)],
      "{before} bytes before the bound"
    );
    assert_eq!(joined(&got), input);
  }
}

#[test]
fn an_exit_code_of_a_signal_is_128_plus_its_number() {
  let status = Command::new("/bin/sh").args(["-c", "kill -TERM $$"]).status().expect("ran");
  assert_eq!(exit_code(status), 128 + libc::SIGTERM);
  let status = Command::new("/bin/sh").args(["-c", "exit 4"]).status().expect("ran");
  assert_eq!(exit_code(status), 4);
}

#[test]
fn only_the_new_entries_of_a_fetch_directory_go_to_the_stage() {
  let dir = tempfile::tempdir().expect("a temporary directory");
  let slot = dir.path().join("slot");
  let runs = slot.join("out/bt-runs");
  fs::create_dir_all(runs.join("old")).expect("an old run");
  let fetch = vec!["out/bt-runs".to_owned(), "out/missing".to_owned()];
  let before: Vec<_> = fetch.iter().map(|dir| entries(&slot.join(dir))).collect();
  fs::create_dir_all(runs.join("new/sub")).expect("a new run");
  fs::write(runs.join("new/sub/report.xml"), "<x/>").expect("a report");
  fs::write(runs.join("loose.txt"), "t").expect("a file");
  let stage = dir.path().join("stage");
  assert_eq!(stage_new_entries(&slot, &fetch, &before, &stage), Vec::<String>::new());
  assert_eq!(fs::read_to_string(stage.join("out/bt-runs/new/sub/report.xml")).expect("staged"), "<x/>");
  assert!(stage.join("out/bt-runs/loose.txt").is_file());
  assert!(!stage.join("out/bt-runs/old").exists());
  assert!(runs.join("old").is_dir());
  assert!(!runs.join("new").exists());
  assert!(!stage.join("out/missing").exists());
}

#[test]
fn a_tree_copy_keeps_files_dirs_and_links() {
  let dir = tempfile::tempdir().expect("a temporary directory");
  let source = dir.path().join("source");
  fs::create_dir_all(source.join("a")).expect("a directory");
  fs::write(source.join("a/f"), "f").expect("a file");
  std::os::unix::fs::symlink("a/f", source.join("link")).expect("a link");
  let target: PathBuf = dir.path().join("target");
  copy_tree(&source, &target).expect("copied");
  assert_eq!(fs::read_to_string(target.join("a/f")).expect("the file"), "f");
  assert_eq!(fs::read_link(target.join("link")).expect("the link"), PathBuf::from("a/f"));
}

fn spec_of(commit: &str) -> RunSpec {
  RunSpec {
    run: "1-1".to_owned(),
    repo: "~/repo".to_owned(),
    affinity: "h".to_owned(),
    commit: commit.to_owned(),
    command: vec!["true".to_owned()],
    fetch: vec![],
    ..RunSpec::default()
  }
}

/// A repository with one commit, and a later commit whose object is hidden, as if its pack still travelled. Answers
/// the directory, the repository, the hidden commit, its object path and its hiding place
fn repo_with_a_travelling_commit() -> (tempfile::TempDir, TestRepo, String, PathBuf, PathBuf) {
  let dir = tempfile::tempdir().expect("a temporary directory");
  let repo = TestRepo::new();
  let first = repo.create_commit("first", "a.txt", "a");
  let tree = repo.git(&["rev-parse", &format!("{first}^{{tree}}")]);
  let later = repo.git(&["commit-tree", tree.trim(), "-p", &first, "-m", "later"]).trim().to_owned();
  let object = repo.path().join(".git/objects").join(&later[..2]).join(&later[2..]);
  let hidden = dir.path().join("hidden");
  fs_retry::rename(&object, &hidden).expect("the object hidden");
  (dir, repo, later, object, hidden)
}

/// Whether a commit is in `repo`: a loose object of the commit
fn has(repo: &Path) -> impl Fn(&str) -> Result<bool, Refusal> {
  let objects = repo.join(".git/objects");
  move |commit| Ok(objects.join(&commit[..2]).join(&commit[2..]).is_file())
}

fn limits(deadline_ms: u64, stall_ms: u64) -> PackLimits {
  PackLimits {
    deadline: Duration::from_millis(deadline_ms),
    stall: Duration::from_millis(stall_ms),
  }
}

#[test]
fn the_pack_wait_ends_at_once_for_a_present_commit_at_its_deadline_at_a_stall_or_at_a_stop() {
  let (dir, repo, missing, _, _) = repo_with_a_travelling_commit();
  let present = repo.head();
  let (run, _lock) = Runs::new(dir.path().join("runs")).create(&spec_of(&missing)).expect("a run");
  let mut said = Vec::new();
  let mut wait = |commit: &str, limits: PackLimits, stop: &dyn Fn() -> bool| {
    wait_for_pack(&run, repo.path(), &spec_of(commit), limits, stop, &mut |line| said.push(line.to_owned()), &has(repo.path()))
  };

  // a commit that the host has already needs no pack: the wait answers before its first look, which would stop it
  let looked = Cell::new(false);
  let stop = || {
    looked.set(true);
    true
  };
  assert!(wait(&present, limits(30_000, 30_000), &stop).expect("no refusal"));
  assert!(!looked.get(), "the wait looked for a pack of a commit that the host has");

  for (limits, failure) in [
    (limits(300, 30_000), "did not come in 0.3 s"),
    (limits(30_000, 300), "sent no chunk for 0.3 s, so its client is gone"),
  ] {
    let refusal = wait(&missing, limits, &|| false).expect_err(failure);
    assert_eq!(refusal.code, Code::PackMissing, "{failure}");
    assert!(refusal.message.starts_with(&format!("the pack of the run 1-1 {failure}")), "{failure}: {}", refusal.message);
  }

  assert!(!wait(&missing, limits(30_000, 30_000), &|| true).expect("no refusal"));
  assert_eq!(said, Vec::<String>::new(), "a short wait says nothing");
}

/// The chunks of a pack keep the wait alive past its stall time, and the mark of the landed pack ends it. A commit that
/// landed without its mark ends it at the stall too.
///
/// The client of the pack answers at the looks of the wait (`stop`, asked before each look at the chunks), as the
/// chunks of a client that keeps up: a thread that noted a chunk every 100 ms lost to the stall of 500 ms whenever the
/// load held it back that long. Only a wait held back between its `stop` and its look at the chunks can still miss
/// one, so the stall is 1 s, as the floor of the pack test of `serve`, and the wait lasts twice it
#[test]
fn the_chunks_of_a_pack_keep_the_wait_alive_and_its_mark_ends_it() {
  let (dir, repo, later, object, hidden) = repo_with_a_travelling_commit();
  let (run, _lock) = Runs::new(dir.path().join("runs")).create(&spec_of(&later)).expect("a run");
  let mut said = Vec::new();
  let started = Instant::now();
  // a chunk at a look 100 ms or more after the last one: a chunk at every look would wake the wait at once again
  let noted = Cell::new(started);
  let client = || {
    if started.elapsed() >= Duration::from_secs(2) {
      // the last chunk and the mark: this look sees the chunk, the next one the mark
      run.note_pack_progress().expect("the last chunk");
      run.mark_packed().expect("the pack landed");
    } else if noted.get().elapsed() >= Duration::from_millis(100) {
      run.note_pack_progress().expect("a chunk noted");
      noted.set(Instant::now());
    }
    false
  };
  run.note_pack_progress().expect("the first chunk");
  let waited = wait_for_pack(
    &run,
    repo.path(),
    &spec_of(&later),
    limits(30_000, 1000),
    &client,
    &mut |line| said.push(line.to_owned()),
    &has(repo.path()),
  );
  assert!(waited.expect("no refusal"));
  assert!(started.elapsed() >= Duration::from_secs(2), "{:?}", started.elapsed());
  assert_eq!(said, vec![format!("waiting for the pack of {later}")]);

  let (other, _lock) = Runs::new(dir.path().join("runs"))
    .create(&RunSpec {
      run: "1-2".to_owned(),
      ..spec_of(&later)
    })
    .expect("another run");
  // the commit lands at the first look of the wait, before its stall, and no mark comes
  let restored = Cell::new(false);
  let land = || {
    if !restored.replace(true) {
      fs_retry::rename(&hidden, &object).expect("the object back");
    }
    false
  };
  let waited = wait_for_pack(&other, repo.path(), &spec_of(&later), limits(30_000, 400), &land, &mut |_| {}, &has(repo.path()));
  assert!(restored.get(), "the wait never looked");
  assert!(waited.expect("the commit came without a mark"));
}

/// A process of the command group that started as the SIGINT of a cancel came, a second before it or later, gets it
/// again; the command itself, an older process, one of another group and one whose start is unknown get none. The
/// starts compare in the unit of the platform, clock ticks since the boot on Linux: a boot at 1000.99 s of the epoch,
/// whose `btime` says 1000, would tell a process forked 0.05 s before the SIGINT at the uptime of 50.05 s 1.04 s early on
/// the wall clock, and leave it out
#[test]
fn a_process_that_started_as_the_sigint_came_is_a_newcomer() {
  let since = StartClock { now: 5005, per_second: 100 };
  let group = 4000;
  assert!(is_newcomer(4001, group, Some(5035), group, since), "forked after the SIGINT");
  assert!(
    is_newcomer(4002, group, Some(5000), group, since),
    "forked as it came, at the end of the second of its boot"
  );
  assert!(is_newcomer(4003, group, Some(4905), group, since), "the slack is a second");
  assert!(!is_newcomer(4004, group, Some(4904), group, since), "it had the SIGINT");
  assert!(!is_newcomer(group, group, Some(5035), group, since), "the command itself");
  assert!(!is_newcomer(4005, 5000, Some(5035), group, since), "another group");
  assert!(!is_newcomer(4006, group, None, group, since), "a start that the system won't tell");
}

/// A process of the command group whose program is another than the one that a SIGINT reached gets it again, at each
/// look: a fork of the shell that got the SIGINT before its `exec` and runs `sleep` now. A newcomer gets one at the
/// first look alone, so a process that a trap started later gets none; a process that runs the program that got the
/// SIGINT, the command itself and a process of another group get none
#[test]
fn a_process_that_started_a_program_after_the_sigint_reached_it_gets_it_again() {
  let since = StartClock { now: 5005, per_second: 100 };
  let group = 4000;
  let script = ["/bin/sh", "-c", "trap 'exit 130' INT; echo started; sleep 60"];
  let sleep = ["sleep", "60"];
  let process = |pid: u32, of_group: u32, started: u64, argv: &[&str]| ProcessInfo {
    pid,
    parent: group,
    group: of_group,
    name: argv[0].to_owned(),
    cwd: None,
    argv: argv.iter().map(|arg| (*arg).to_owned()).collect(),
    started: Some(started),
    terminal: false,
    session_leader: false,
  };
  let program = |argv: &[&str]| -> Vec<String> { argv.iter().map(|arg| (*arg).to_owned()).collect() };
  // before the SIGINT: a fork of the shell that had not run `sleep` yet, a `sleep` that handles the SIGINT, and a
  // process of another group
  let reached = HashMap::from([((4001, 4000), program(&script)), ((4002, 4100), program(&sleep)), ((5001, 4000), program(&script))]);
  let processes = [
    process(group, group, 3000, &script),
    process(4001, group, 4000, &sleep),
    process(4002, group, 4100, &sleep),
    process(4003, group, 5050, &script),
    process(5001, 5000, 4000, &sleep),
  ];
  let pids = |(newcomers, new_programs): (Vec<&ProcessInfo>, Vec<&ProcessInfo>)| -> (Vec<u32>, Vec<u32>) {
    (
      newcomers.iter().map(|process| process.pid).collect(),
      new_programs.iter().map(|process| process.pid).collect(),
    )
  };
  assert_eq!(
    pids(to_interrupt_again(&processes, group, since, true, &reached)),
    (vec![4003], vec![4001]),
    "the first look"
  );
  assert_eq!(pids(to_interrupt_again(&processes, group, since, false, &reached)), (vec![], vec![4001]), "a later look");
}

/// The cores past the host of the lane stay below the cores of the host: a run of the lane never takes twice the host
#[test]
fn the_cores_of_the_lane_stay_below_the_host() {
  assert_eq!(lane_cores_of(Some("6"), 18), Cores::whole(6));
  assert_eq!(lane_cores_of(Some(" 2.5 "), 18), Cores(25));
  assert_eq!(lane_cores_of(Some("40"), 18), Cores::whole(17), "at most one core below the host");
  assert_eq!((lane_cores_of(Some("many"), 18), lane_cores_of(None, 18)), (Cores(0), Cores(0)));
}
