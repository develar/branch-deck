use bd_cli::fixture_test::{assert_error, bd_in, canonical, git, github_that_merged, hold_the_lock, run_in, run_prefixed, squashed_under_noreply, write};
use git_ops::lease_slot::STATE_DIR;
use pretty_assertions::assert_eq;
use serde_json::{Value, json};
use std::path::Path;
use test_utils::git_test_utils::{LAUNCH_START, TestRepo, append_config, launch_without_old_path};
#[cfg(unix)]
use test_utils::history::HistoryCommit;
use test_utils::history::{numbered_lines, one_file_each};

const SHARED: &str = "one\ntwo\nthree\n";

/// An upstream with `shared.txt` and its clone, the clone's `(auth)` commit and the upstream's change on line 2
fn conflicting_clone() -> (TestRepo, TestRepo) {
  let (upstream, clone) = TestRepo::upstream_and_clone(&[("shared.txt", SHARED), ("other.txt", "other\n")]);
  clone.create_commit("(auth) Change line 2", "shared.txt", "one\nmine\nthree\n");
  upstream.create_commit("Change line 2 upstream", "shared.txt", "one\ntheirs\nthree\n");
  (upstream, clone)
}

fn rename_rename_clone(base_path: &str, onto_path: &str, commit_path: &str, base: &str, onto: &str, commit: &str) -> (TestRepo, TestRepo) {
  let (upstream, clone) = TestRepo::upstream_and_clone(&[(base_path, base), ("other.txt", "other\n")]);
  git(&upstream, &["mv", base_path, onto_path]);
  upstream.create_commit("Rename and change upstream", onto_path, onto);
  git(&clone, &["mv", base_path, commit_path]);
  clone.create_commit("(auth) Rename and change locally", commit_path, commit);
  (upstream, clone)
}

fn read(path: &str) -> String {
  std::fs::read_to_string(path).unwrap()
}

fn file_of<'a>(output: &'a Value, path: &str) -> &'a Value {
  output["session"]["files"]
    .as_array()
    .unwrap()
    .iter()
    .find(|file| file["path"] == json!(path))
    .unwrap_or_else(|| panic!("{path} in {output}"))
}

fn edit_of(output: &Value, path: &str) -> String {
  file_of(output, path)["edit"].as_str().unwrap().to_string()
}

fn worktree_status(repo: &TestRepo) -> String {
  git(repo, &["status", "--porcelain", "--untracked-files=all"])
}

fn update_after_sync(clone: &TestRepo) -> Value {
  let (sync_code, synced) = run_in(clone, &["sync"]);
  assert_eq!(sync_code, 0, "{synced}");
  let (exit_code, output) = run_in(clone, &["update"]);
  assert_error(&output, exit_code, (4, "unsupported_conflict"));
  output
}

#[test_log::test]
fn a_conflict_opens_a_round_and_the_edited_copy_finishes_the_update() {
  let (upstream, clone) = conflicting_clone();
  let head = clone.head();

  let (exit_code, round) = run_in(&clone, &["update"]);
  assert_eq!(exit_code, 1, "{round}");
  assert_eq!(
    (&round["state"], &round["session"]["round"], &round["session"]["replayed"], &round["session"]["total"]),
    (&json!("conflict"), &json!(1), &json!(0), &json!(1))
  );
  assert_eq!(round["session"]["commit"]["subject"], json!("(auth) Change line 2"));
  // this brd in this repository, its `-C` once
  assert_eq!(round["session"]["next"], json!(format!("{} update --continue --round 1", bd_in(&clone))), "{round}");
  let file = file_of(&round, "shared.txt");
  assert_eq!((&file["kind"], &file["markers"]), (&json!("content"), &json!(1)), "{round}");
  assert_eq!(read(file["onto"].as_str().unwrap()), "one\ntheirs\nthree\n");
  assert_eq!(read(file["commit"].as_str().unwrap()), "one\nmine\nthree\n");
  assert_eq!(read(file["before"].as_str().unwrap()), SHARED);
  assert!(read(round["session"]["commit"]["patch"].as_str().unwrap()).contains("+mine"));
  assert_eq!(file["upstream_commits"][0]["subject"], json!("Change line 2 upstream"));
  // nothing moved, the working tree is as it was
  assert_eq!(clone.head(), head);
  assert_eq!(worktree_status(&clone), "");
  assert!(git(&clone, &["for-each-ref", "--format=%(refname)", "refs/branch-deck/resolve/"]).contains("refs/branch-deck/resolve/main"));

  // a rerun prints the same round
  let (exit_code, again) = run_in(&clone, &["update"]);
  assert_eq!(
    (exit_code, &again["session"]["round"], edit_of(&again, "shared.txt")),
    (1, &json!(1), edit_of(&round, "shared.txt")),
    "{again}"
  );

  std::fs::write(edit_of(&round, "shared.txt"), "one\ntheirs and mine\nthree\n").unwrap();
  let (exit_code, done) = run_in(&clone, &["--full-ids", "update", "--continue", "--round", "1"]);
  assert_eq!(exit_code, 0, "{done}");
  assert_eq!(done["state"], json!("rebase"));
  assert_eq!(done["resolutions"][0]["files"][0], json!({ "path": "shared.txt", "how": "edited" }));
  assert_eq!(done["verify"], json!({ "paths": ["shared.txt"] }), "an edited file is built and tested: {done}");
  assert_eq!(git(&clone, &["rev-parse", "HEAD~1"]), upstream.head());
  assert_eq!(std::fs::read_to_string(clone.path().join("shared.txt")).unwrap(), "one\ntheirs and mine\nthree\n");
  assert_eq!(worktree_status(&clone), "");
  assert_eq!(git(&clone, &["log", "-1", "--format=%s"]), "(auth) Change line 2");
  assert_eq!(git(&clone, &["for-each-ref", "refs/branch-deck/"]), "");
  assert!(git(&clone, &["notes", "--ref=refs/notes/branch-deck/resolve", "show", "HEAD"]).contains("edited\tshared.txt"));
  assert!(!Path::new(&edit_of(&round, "shared.txt")).exists(), "the copies are removed");
  assert!(!clone.path().join(".git").join(STATE_DIR).join("resolve").exists());

  // the undo of the update takes it back
  let (exit_code, undo) = run_in(&clone, &["undo", done["undo_token"].as_str().unwrap()]);
  assert_eq!(exit_code, 0, "{undo}");
  assert_eq!(clone.head(), head);
}

/// brd with a git wrapper: `arms` are `case " $* " in` arms that run before the real git, with `{dir}` replaced by the
/// directory of the wrapper (its log and marks)
#[cfg(unix)]
struct Wrapped {
  directory: tempfile::TempDir,
  environment: bd_core::context::Environment,
}

#[cfg(unix)]
impl Wrapped {
  fn new(repo: &TestRepo, arms: &str) -> Self {
    let directory = tempfile::tempdir().unwrap();
    let script = directory.path().join("git");
    let arms = arms.replace("{dir}", directory.path().to_str().unwrap());
    let text = format!(
      "#!/bin/sh\necho \"$*\" >> '{}/log'\ncase \" $* \" in {arms}\nesac\nexec git \"$@\"\n",
      directory.path().display()
    );
    std::fs::write(&script, text).unwrap();
    std::fs::set_permissions(&script, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let mut environment = bd_cli::fixture_test::environment(repo.path());
    environment.git = Some(script.to_str().unwrap().to_string());
    Self { directory, environment }
  }

  fn run(&self, args: &[&str]) -> (i32, Value) {
    let mut all = vec!["--prefix", bd_cli::fixture_test::PREFIX];
    all.extend_from_slice(args);
    let _ = std::fs::remove_file(self.directory.path().join("log"));
    bd_cli::fixture_test::run_json(&self.environment, &all)
  }

  /// The git commands of the last run that start with `subcommand`
  fn count(&self, subcommand: &str) -> usize {
    let log = std::fs::read_to_string(self.directory.path().join("log")).unwrap_or_default();
    log
      .lines()
      .filter(|line| line.split(' ').find(|word| !word.starts_with('-') && !word.contains('=')) == Some(subcommand))
      .count()
  }

  fn mark(&self, name: &str) {
    std::fs::write(self.directory.path().join(name), "").unwrap();
  }
}

/// The wrapper arms that fail the files of the finish and then its rollback, once: the branch moved, the files did not
#[cfg(unix)]
const FILES_AND_ROLLBACK_FAIL: &str = "*\" read-tree -m -u --no-recurse-submodules \"*) if [ -f '{dir}/fail' ]; then exit 1; fi;;\n\
     *\" update-ref -m branch-deck: update project rolled back \"*) if [ -f '{dir}/fail' ]; then rm -f '{dir}/fail'; exit 1; fi;;";

/// Open the round of `conflicting_clone` through `wrapped` and resolve it in its copy
#[cfg(unix)]
fn resolve_round(wrapped: &Wrapped) {
  let (_, round) = wrapped.run(&["update"]);
  std::fs::write(edit_of(&round, "shared.txt"), "one\ntheirs mine\nthree\n").unwrap();
}

/// The subjects of the commits on top of the upstream, newest first
fn local_subjects(clone: &TestRepo, upstream: &TestRepo) -> String {
  git(clone, &["log", "--format=%s", &format!("{}..HEAD", upstream.head())])
}

/// Resolve `shared.txt` of `round`, the last one, and finish: `replayed` local commits on the upstream
fn resolve_the_last_round(clone: &TestRepo, round: &Value, content: &str, replayed: usize) {
  std::fs::write(edit_of(round, "shared.txt"), content).unwrap();
  let (exit_code, done) = run_in(clone, &["update", "--continue"]);
  assert_eq!((exit_code, &done["replayed"]), (0, &json!(replayed)), "{done}");
}

/// `--continue` with the wrapper's `fail` mark: the finish fails after the branch moved onto `upstream`
#[cfg(unix)]
fn fail_the_finish(wrapped: &Wrapped, clone: &TestRepo, upstream: &TestRepo) {
  wrapped.mark("fail");
  let (exit_code, output) = wrapped.run(&["update", "--continue"]);
  assert_eq!(exit_code, 5, "{output}");
  assert_eq!(git(clone, &["rev-parse", "HEAD~1"]), upstream.head(), "the branch moved");
}

/// A linked worktree `wt` of `clone` on the new branch `other`; the directory lives as long as the guard
fn linked_worktree(clone: &TestRepo) -> (tempfile::TempDir, std::path::PathBuf) {
  let linked = tempfile::tempdir().unwrap();
  let linked_path = linked.path().join("wt");
  git(clone, &["worktree", "add", "-q", "-b", "other", linked_path.to_str().unwrap()]);
  (linked, linked_path)
}

/// Run brd in the directory `path`
fn run_at(path: &Path, args: &[&str]) -> (i32, Value) {
  bd_cli::fixture_test::run_json(&bd_cli::fixture_test::environment(path), &[&["--prefix", bd_cli::fixture_test::PREFIX][..], args].concat())
}

/// `n` local commits, each adding `f<i>.txt`; the one at `conflict_at` (1-based) changes line 2 of `shared.txt`, which
/// the upstream changes too
#[cfg(unix)]
fn clone_with_commits(n: usize, conflict_at: usize) -> (TestRepo, TestRepo) {
  let (upstream, clone) = TestRepo::upstream_and_clone(&[("shared.txt", SHARED)]);
  // the local commits in one `fast-import`
  let commits: Vec<HistoryCommit> = (1..=n)
    .map(|i| {
      let subject = format!("(auth) Commit {i}");
      if i == conflict_at {
        HistoryCommit::new(subject, &[("shared.txt", "one\nmine\nthree\n")])
      } else {
        HistoryCommit::new(subject, &[(&format!("f{i}.txt"), &format!("{i}\n"))])
      }
    })
    .collect();
  clone.commit_history("refs/heads/master", &commits);
  upstream.create_commit("Change line 2 upstream", "shared.txt", "one\ntheirs\nthree\n");
  (upstream, clone)
}

/// ⌈log₂ n⌉
#[cfg(unix)]
fn search_replays(n: usize) -> usize {
  usize::try_from(n.next_power_of_two().trailing_zeros()).unwrap()
}

/// The update of `n` local commits whose commit `conflict_at` conflicts finds it with a binary search, and its
/// `--continue` replays the rest once
#[cfg(unix)]
fn assert_the_first_conflict_is_found(n: usize, conflict_at: usize) {
  let (upstream, clone) = clone_with_commits(n, conflict_at);
  // the replays of the session alone: the check replays the commits once more to resolve them by words
  append_config(clone.path(), &[("branchdeck.resolveByWords", "false")]);
  let wrapped = Wrapped::new(&clone, "");
  let (exit_code, round) = wrapped.run(&["update"]);
  assert_eq!(exit_code, 1, "{round}");
  assert_eq!((&round["session"]["replayed"], &round["session"]["total"]), (&json!(conflict_at - 1), &json!(n)), "{round}");
  assert_eq!(round["session"]["commit"]["subject"], json!(format!("(auth) Commit {conflict_at}")));
  // the replay of the check and its search for the first conflict, then one replay of the commits before it in the
  // session, which opens the round there without a search of its own
  assert!(wrapped.count("replay") <= 2 + search_replays(n), "{n}/{conflict_at}: {} replays", wrapped.count("replay"));

  std::fs::write(edit_of(&round, "shared.txt"), "one\ntheirs\nmine\nthree\n").unwrap();
  let (exit_code, done) = wrapped.run(&["update", "--continue"]);
  assert_eq!((exit_code, &done["state"], &done["replayed"]), (0, &json!("rebase"), &json!(n)), "{done}");
  // one replay of the rest, none after the last commit
  assert_eq!(wrapped.count("replay"), usize::from(conflict_at < n));
  assert_eq!(git(&clone, &["rev-list", "--count", &format!("{}..HEAD", upstream.head())]), n.to_string());
  assert_eq!(worktree_status(&clone), "");
}

/// A test per place of the conflict: they share nothing, so each runs beside the others
#[cfg(unix)]
mod the_first_conflict_is_found_with_a_binary_search {
  #[test_log::test]
  fn in_a_single_commit() {
    super::assert_the_first_conflict_is_found(1, 1);
  }

  #[test_log::test]
  fn in_the_middle_of_ten() {
    super::assert_the_first_conflict_is_found(10, 7);
  }

  #[test_log::test]
  fn at_the_first_of_ten() {
    super::assert_the_first_conflict_is_found(10, 1);
  }

  #[test_log::test]
  fn at_the_last_of_ten() {
    super::assert_the_first_conflict_is_found(10, 10);
  }
}

/// The second local commit changes the line again: after the first round, it conflicts with the resolution
#[test_log::test]
fn a_second_conflict_opens_a_second_round_with_its_own_copies() {
  let (_upstream, clone) = conflicting_clone();
  // the words of the second conflict resolve it: a round of its own needs the resolve by words off
  append_config(clone.path(), &[("branchdeck.resolveByWords", "false")]);
  clone.create_commit("(auth) Change line 2 again", "shared.txt", "one\nmine again\nthree\n");
  let (_, round1) = run_in(&clone, &["update"]);
  std::fs::write(edit_of(&round1, "shared.txt"), "one\ntheirs mine\nthree\n").unwrap();

  let (exit_code, round2) = run_in(&clone, &["update", "--continue", "--round", "1"]);
  assert_eq!(
    (exit_code, &round2["session"]["round"], &round2["session"]["replayed"]),
    (1, &json!(2), &json!(1)),
    "{round2}"
  );
  // a round doesn't repeat the earlier rounds: a long session would print each of them again and again; the finish and
  // `--status` list them
  assert_eq!(round2["session"].get("resolutions"), None, "{round2}");
  let file = file_of(&round2, "shared.txt");
  assert_eq!(read(file["onto"].as_str().unwrap()), "one\ntheirs mine\nthree\n");
  assert_ne!(edit_of(&round2, "shared.txt"), edit_of(&round1, "shared.txt"));
  assert!(!Path::new(&edit_of(&round1, "shared.txt")).exists(), "the copies of round 1 are gone");
  // the round of the next step
  let (exit_code, stale) = run_in(&clone, &["update", "--continue", "--round", "1"]);
  // a stale read: `brd update` prints the open round, and the same command for it succeeds
  assert_error(&stale, exit_code, (3, "round_moved"));
  assert_eq!(stale["error"]["retryable"], json!(true));

  std::fs::write(edit_of(&round2, "shared.txt"), "one\ntheirs mine again\nthree\n").unwrap();
  let (exit_code, done) = run_in(&clone, &["update", "--continue", "--round", "2"]);
  assert_eq!((exit_code, done["resolutions"].as_array().map(Vec::len)), (0, Some(2)), "{done}");
  assert_eq!(std::fs::read_to_string(clone.path().join("shared.txt")).unwrap(), "one\ntheirs mine again\nthree\n");
  assert_eq!(git(&clone, &["log", "--format=%s", "-2"]), "(auth) Change line 2 again\n(auth) Change line 2");
}

#[test_log::test]
fn markers_an_edit_outside_a_block_and_a_missing_file_are_refused() {
  let (_upstream, clone) = conflicting_clone();
  let (_, round) = run_in(&clone, &["update"]);
  let edit = edit_of(&round, "shared.txt");
  let merged = read(&edit);
  let session = || git(&clone, &["rev-parse", "refs/branch-deck/resolve/main"]);
  let before = session();

  let (exit_code, output) = run_in(&clone, &["update", "--continue"]);
  assert_error(&output, exit_code, (2, "unresolved_markers"));
  assert_eq!(output["error"]["paths"], json!(["shared.txt"]));

  std::fs::write(&edit, "ONE\ntheirs mine\nthree\n").unwrap();
  let (exit_code, output) = run_in(&clone, &["update", "--continue"]);
  assert_error(&output, exit_code, (2, "resolution_outside_conflict"));

  std::fs::remove_file(&edit).unwrap();
  let (exit_code, output) = run_in(&clone, &["update", "--continue"]);
  assert_error(&output, exit_code, (2, "missing_resolution"));
  assert_eq!(session(), before, "a refusal moves nothing");

  // `--status --materialize` brings the missing copy back
  let (exit_code, status) = run_in(&clone, &["update", "--status", "--materialize"]);
  assert_eq!((exit_code, &status["session"]["round"]), (0, &json!(1)), "{status}");
  assert_eq!(read(&edit), merged);
  std::fs::write(&edit, "edited\n").unwrap();
  run_in(&clone, &["update", "--status", "--materialize"]);
  assert_eq!(read(&edit), "edited\n", "--materialize writes only the missing copies");
  run_in(&clone, &["update", "--status", "--materialize", "--overwrite-edited"]);
  assert_eq!(read(&edit), merged);
}

/// `Set-Content -Encoding UTF8` of Windows PowerShell 5.1 adds a byte order mark, `Out-File` writes UTF-16: the copy is
/// refused with the way to write it
#[test_log::test]
fn an_edit_copy_with_a_byte_order_mark_or_in_utf16_is_refused() {
  let (_upstream, clone) = conflicting_clone();
  let (_, round) = run_in(&clone, &["update"]);
  let edit = edit_of(&round, "shared.txt");
  let resolved = "one\ntheirs mine\nthree\n";
  let utf16: Vec<u8> = [0xFF, 0xFE].into_iter().chain(resolved.encode_utf16().flat_map(u16::to_le_bytes)).collect();
  for content in [format!("\u{feff}{resolved}").into_bytes(), utf16] {
    std::fs::write(&edit, content).unwrap();
    let (exit_code, output) = run_in(&clone, &["update", "--continue"]);
    assert_error(&output, exit_code, (2, "resolution_outside_conflict"));
    let message = output["error"]["message"].as_str().unwrap();
    assert!(message.contains("byte order mark") && message.contains("[IO.File]::WriteAllText"), "{message}");
  }
  std::fs::write(&edit, resolved).unwrap();
  let (exit_code, done) = run_in(&clone, &["update", "--continue"]);
  assert_eq!(exit_code, 0, "{done}");
}

#[cfg(unix)]
#[test_log::test]
fn a_symlink_at_edit_is_never_followed() {
  let (_upstream, clone) = conflicting_clone();
  let secret = clone.path().join("secret.txt");
  std::fs::write(&secret, "secret\n").unwrap();
  let (_, round) = run_in(&clone, &["update"]);
  let edit = edit_of(&round, "shared.txt");
  std::fs::remove_file(&edit).unwrap();
  std::os::unix::fs::symlink(&secret, &edit).unwrap();

  let (exit_code, output) = run_in(&clone, &["update", "--continue"]);
  assert_error(&output, exit_code, (2, "missing_resolution"));
  // --overwrite-edited (`--force`, its name before) replaces the link instead of writing through it
  run_in(&clone, &["update", "--status", "--materialize", "--force"]);
  assert!(!std::fs::symlink_metadata(&edit).unwrap().file_type().is_symlink());
  assert_eq!(std::fs::read_to_string(&secret).unwrap(), "secret\n");
}

/// The upstream deletes `gone.txt` and changes `kept.txt`; the local commit changes `gone.txt` and deletes `kept.txt`
fn modify_delete_clone() -> (TestRepo, TestRepo) {
  let (upstream, clone) = TestRepo::upstream_and_clone(&[("gone.txt", "gone\n"), ("kept.txt", "kept\n"), ("other.txt", "other\n")]);
  git(&clone, &["rm", "-q", "kept.txt"]);
  clone.create_commit("(auth) Change gone, delete kept", "gone.txt", "gone, changed\n");
  git(&upstream, &["rm", "-q", "gone.txt"]);
  upstream.create_commit("Change kept, delete gone", "kept.txt", "kept, changed\n");
  (upstream, clone)
}

#[test_log::test]
fn modify_delete_is_resolved_with_take_and_delete() {
  let (_upstream, clone) = modify_delete_clone();
  let (exit_code, round) = run_in(&clone, &["update"]);
  assert_eq!(exit_code, 1, "{round}");
  for path in ["gone.txt", "kept.txt"] {
    assert_eq!(file_of(&round, path)["kind"], json!("modify_delete"), "{round}");
  }
  assert_eq!(file_of(&round, "gone.txt").get("onto"), None);
  assert_eq!(file_of(&round, "kept.txt").get("commit"), None);
  // the version left in the tree, unchanged, is no resolution
  let (exit_code, output) = run_in(&clone, &["update", "--continue"]);
  assert_error(&output, exit_code, (2, "missing_resolution"));
  assert_eq!(output["error"]["paths"], json!(["gone.txt", "kept.txt"]));
  let (exit_code, output) = run_in(&clone, &["update", "--continue", "--take", "upstream:gone.txt"]);
  assert_error(&output, exit_code, (2, "invalid_arguments"));
  let (exit_code, output) = run_in(&clone, &["update", "--continue", "--delete", "nope.txt"]);
  assert_error(&output, exit_code, (2, "invalid_arguments"));

  let (exit_code, done) = run_in(&clone, &["update", "--continue", "--take", "commit:gone.txt", "--delete", "kept.txt"]);
  assert_eq!(exit_code, 0, "{done}");
  let hows: Vec<(&Value, &Value)> = done["resolutions"][0]["files"]
    .as_array()
    .unwrap()
    .iter()
    .map(|file| (&file["path"], &file["how"]))
    .collect();
  assert_eq!(hows, [(&json!("gone.txt"), &json!("commit")), (&json!("kept.txt"), &json!("deleted"))]);
  assert_eq!(std::fs::read_to_string(clone.path().join("gone.txt")).unwrap(), "gone, changed\n");
  assert!(!clone.path().join("kept.txt").exists());
  assert_eq!(worktree_status(&clone), "");
}

#[test_log::test]
fn binary_and_file_directory_conflicts_are_refused_and_start_no_session() {
  let (upstream, clone) = TestRepo::upstream_and_clone(&[("bin.dat", "\0one"), ("df", "file\n")]);
  clone.create_commit("(auth) Change the binary", "bin.dat", "\0mine");
  upstream.create_commit("Change the binary upstream", "bin.dat", "\0theirs");
  let output = update_after_sync(&clone);
  assert_eq!(output["error"]["paths"], json!(["bin.dat"]));
  // the refusal names the commit
  assert!(output["error"]["message"].as_str().unwrap().contains("(auth) Change the binary"), "{output}");
  assert!(!output["error"]["message"].as_str().unwrap().contains("terminal"), "{output}");
  let brd = bd_in(&clone);
  assert!(
    output["error"]["message"]
      .as_str()
      .unwrap()
      .contains(&format!("Next: `{brd} update --abort`, then `{brd} unapply auth`")),
    "{output}"
  );
  assert_eq!(git(&clone, &["for-each-ref", "refs/branch-deck/resolve/"]), "");

  git(&clone, &["reset", "-q", "--hard", "origin/master"]);
  clone.create_commit("(auth) Change df", "df", "mine\n");
  git(&upstream, &["rm", "-q", "df"]);
  upstream.create_commit("df becomes a directory", "df/inner.txt", "inner\n");
  let _ = update_after_sync(&clone);
  assert_eq!(git(&clone, &["for-each-ref", "refs/branch-deck/resolve/"]), "");
}

#[test_log::test]
fn an_unsupported_mixed_rename_and_binary_conflict_names_the_pair() {
  let (upstream, clone) = TestRepo::upstream_and_clone(&[("x.txt", SHARED), ("bin.dat", "\0base"), ("other.txt", "other\n")]);
  git(&upstream, &["mv", "x.txt", "y.txt"]);
  upstream.create_commit("Change the binary upstream", "bin.dat", "\0upstream");
  git(&clone, &["mv", "x.txt", "z.txt"]);
  clone.create_commit("(auth) Change the binary locally", "bin.dat", "\0local");
  let (sync_code, synced) = run_in(&clone, &["sync"]);
  assert_eq!(sync_code, 0, "{synced}");

  let (_, schema) = bd_cli::fixture_test::run_json(&bd_cli::fixture_test::environment(clone.path()), &["schema", "--all"]);
  let (exit_code, output) = run_in(&clone, &["update"]);
  assert_error(&output, exit_code, (4, "unsupported_conflict"));
  bd_cli::fixture_test::assert_covered(&schema["outputs"]["error"], &schema["outputs"]["error"], &output, "unsupported rename conflict");
  assert_eq!(
    output["error"]["rename_pairs"],
    json!([{ "from": "x.txt", "onto": "y.txt", "commit": "z.txt" }]),
    "{output}"
  );
  let message = output["error"]["message"].as_str().unwrap();
  assert!(message.contains("x.txt → y.txt / z.txt"), "{message}");
  assert!(message.contains("bin.dat (CONFLICT (binary))"), "{message}");
  assert!(!message.contains("terminal"), "{message}");
  assert!(message.contains(&format!("{} unapply auth", bd_in(&clone))), "{message}");
}

#[test_log::test]
fn an_unsupported_conflict_asks_the_user_when_unapply_dry_run_refuses() {
  let (upstream, clone) = TestRepo::upstream_and_clone(&[("bin.dat", "\0base"), ("other.txt", "other\n")]);
  clone.create_commit("(auth) Change the binary", "bin.dat", "\0auth");
  clone.create_commit("(other) Rewrite the binary", "bin.dat", "\0later");
  upstream.create_commit("Change the binary upstream", "bin.dat", "\0upstream");
  let (sync_code, synced) = run_in(&clone, &["sync"]);
  assert!(matches!(sync_code, 0 | 1), "{synced}");
  let (unapply_code, unapply) = run_in(&clone, &["unapply", "auth", "--dry-run"]);
  assert_error(&unapply, unapply_code, (4, "drop_conflict"));

  let (exit_code, output) = run_in(&clone, &["update"]);
  assert_error(&output, exit_code, (4, "unsupported_conflict"));
  let message = output["error"]["message"].as_str().unwrap();
  assert!(!message.contains("terminal"), "{message}");
  assert!(message.contains(&format!("`{} update --abort` and ask the user", bd_in(&clone))), "{message}");
  assert!(!message.contains("unapply auth"), "{message}");
}

#[test_log::test]
fn a_resolution_without_changes_is_refused_unless_the_agent_keeps_or_drops_it() {
  let (upstream, clone) = conflicting_clone();
  let (_, round) = run_in(&clone, &["update"]);
  assert_eq!(round["session"]["commit"].get("hint"), None);
  let commit = round["session"]["commit"]["commit"].as_str().unwrap().to_string();
  let session = git(&clone, &["rev-parse", "refs/branch-deck/resolve/main"]);
  let (exit_code, output) = run_in(&clone, &["update", "--continue", "--take", "onto:shared.txt"]);
  assert_error(&output, exit_code, (2, "empty_resolution"));
  assert!(output["error"]["message"].as_str().unwrap().contains(&format!("--drop-empty {commit}")), "{output}");
  assert_eq!(output["error"]["ask_user"], json!(true), "{output}");
  assert_eq!(git(&clone, &["rev-parse", "refs/branch-deck/resolve/main"]), session, "a refusal moves nothing");
  let (exit_code, output) = run_in(&clone, &["update", "--continue", "--take", "onto:shared.txt", "--drop-empty", "0000"]);
  assert_error(&output, exit_code, (2, "invalid_arguments"));
  // kept: an empty commit on the upstream
  let (exit_code, kept) = run_in(&clone, &["update", "--continue", "--take", "onto:shared.txt", "--allow-empty", "--dry-run"]);
  assert_eq!((exit_code, &kept["resolutions"][0]["empty"]), (0, &json!("kept")), "{kept}");

  let (exit_code, done) = run_in(&clone, &["--full-ids", "update", "--continue", "--take", "onto:shared.txt", "--drop-empty", &commit]);
  assert_eq!(exit_code, 0, "{done}");
  let local = git(&clone, &["rev-parse", &commit]);
  assert_eq!(
    (&done["replayed"], &done["dropped_count"], &done["dropped"]),
    (&json!(0), &json!(1), &json!([{ "commit": local, "subject": "(auth) Change line 2", "proof": "user" }])),
    "{done}"
  );
  assert_eq!(
    (&done["resolutions"][0]["new_id"], done["resolutions"][0].get("empty"), done.get("verify")),
    (&Value::Null, None, None),
    "a dropped round changed nothing to verify: {done}"
  );
  assert_eq!(done.get("landed"), None, "a dropped commit without a counterpart upstream did not land: {done}");
  assert_eq!(clone.head(), upstream.head());
  assert_eq!(git(&clone, &["notes", "--ref=refs/notes/branch-deck/resolve", "list"]), "", "a dropped commit gets no note");
}

#[test_log::test]
fn peers_commits_on_top_become_more_rounds() {
  let (upstream, clone) = conflicting_clone();
  // the words of the peer's conflict resolve it: a round of its own needs the resolve by words off
  append_config(clone.path(), &[("branchdeck.resolveByWords", "false")]);
  let (_, round) = run_in(&clone, &["update"]);
  // a peer commits in the same tree while the agent resolves: one clean commit, one that conflicts again
  clone.create_commit("(peer) Add peer", "peer.txt", "peer\n");
  clone.create_commit("(peer) Change line 2 too", "shared.txt", "one\nmine and peer\nthree\n");
  std::fs::write(edit_of(&round, "shared.txt"), "one\ntheirs mine\nthree\n").unwrap();

  let (exit_code, round2) = run_in(&clone, &["update", "--continue"]);
  assert_eq!(
    (exit_code, &round2["session"]["round"], &round2["session"]["replayed"], &round2["session"]["total"]),
    (1, &json!(2), &json!(2), &json!(3)),
    "{round2}"
  );
  assert_eq!(round2["session"]["commit"]["subject"], json!("(peer) Change line 2 too"));
  resolve_the_last_round(&clone, &round2, "one\ntheirs mine and peer\nthree\n", 3);
  assert_eq!(local_subjects(&clone, &upstream), "(peer) Change line 2 too\n(peer) Add peer\n(auth) Change line 2");
  assert_eq!(worktree_status(&clone), "");
}

#[test_log::test]
fn a_rewritten_head_makes_the_session_stale_and_abort_removes_it() {
  let (_upstream, clone) = conflicting_clone();
  let (_, round) = run_in(&clone, &["update"]);
  std::fs::write(edit_of(&round, "shared.txt"), "one\ntheirs mine\nthree\n").unwrap();
  git(&clone, &["commit", "-q", "--amend", "-m", "(auth) Reworded"]);
  let head = clone.head();

  let (exit_code, output) = run_in(&clone, &["update", "--continue"]);
  assert_error(&output, exit_code, (4, "session_stale"));
  assert_eq!(output["error"]["retryable"], json!(false));
  assert_eq!(clone.head(), head);

  let (exit_code, aborted) = run_in(&clone, &["update", "--abort"]);
  assert_eq!((exit_code, &aborted["worktree"], &aborted["round"]), (0, &json!("main"), &json!(1)), "{aborted}");
  assert_eq!(git(&clone, &["for-each-ref", "refs/branch-deck/", "refs/notes/"]), "", "no session ref, no notes");
  assert!(!Path::new(&edit_of(&round, "shared.txt")).exists());
  assert!(!clone.path().join(".git").join(STATE_DIR).join("resolve").exists());
  let (exit_code, output) = run_in(&clone, &["update", "--continue"]);
  assert_error(&output, exit_code, (2, "no_session"));
}

#[test_log::test]
fn a_session_belongs_to_its_worktree_and_survives_a_gc_in_another() {
  let (_upstream, clone) = conflicting_clone();
  let (_, round) = run_in(&clone, &["update"]);
  let (_linked, linked_path) = linked_worktree(&clone);
  let linked_repo = |args: &[&str]| {
    bd_cli::fixture_test::run_json(
      &bd_cli::fixture_test::environment(&linked_path),
      &[&["--prefix", bd_cli::fixture_test::PREFIX][..], args].concat(),
    )
  };

  let (exit_code, output) = linked_repo(&["update", "--continue"]);
  assert_error(&output, exit_code, (2, "no_session"));
  let (exit_code, status) = linked_repo(&["update", "--status"]);
  assert_eq!(
    (exit_code, status.get("session"), &status["sessions"][0]["worktree"], &status["sessions"][0]["own"]),
    (0, None, &json!("main"), &json!(false)),
    "{status}"
  );

  // a gc in the other worktree, with every reflog expired, keeps what the session needs
  let linked_git = |args: &[&str]| clone.git_executor().execute_command(args, linked_path.to_str().unwrap()).unwrap();
  linked_git(&["reflog", "expire", "--expire=now", "--all"]);
  linked_git(&["gc", "-q", "--prune=now"]);
  std::fs::write(edit_of(&round, "shared.txt"), "one\ntheirs mine\nthree\n").unwrap();
  let (exit_code, done) = run_in(&clone, &["update", "--continue"]);
  assert_eq!(exit_code, 0, "{done}");
}

#[test_log::test]
fn an_orphaned_session_is_listed_and_aborted_by_its_worktree() {
  let (_upstream, clone) = conflicting_clone();
  let (_linked, linked_path) = linked_worktree(&clone);
  let (exit_code, round) = run_at(&linked_path, &["update"]);
  assert_eq!((exit_code, &round["session"]["worktree"]), (1, &json!("wt")), "{round}");
  git(&clone, &["worktree", "remove", "--force", linked_path.to_str().unwrap()]);

  let (_, status) = run_in(&clone, &["update", "--status"]);
  assert_eq!(
    (&status["sessions"][0]["worktree"], &status["sessions"][0]["orphaned"]),
    (&json!("wt"), &json!(true)),
    "{status}"
  );
  let (exit_code, aborted) = run_in(&clone, &["update", "--abort", "--worktree", "wt"]);
  assert_eq!((exit_code, &aborted["worktree"]), (0, &json!("wt")), "{aborted}");
  assert_eq!(git(&clone, &["for-each-ref", "refs/branch-deck/"]), "");
}

#[test_log::test]
fn a_dry_run_of_continue_checks_and_gives_the_ids_of_the_real_one() {
  let (_upstream, clone) = conflicting_clone();
  let (_, round) = run_in(&clone, &["update"]);
  std::fs::write(edit_of(&round, "shared.txt"), "one\ntheirs mine\nthree\n").unwrap();
  let session = git(&clone, &["rev-parse", "refs/branch-deck/resolve/main"]);

  let (exit_code, checked) = run_in(&clone, &["--full-ids", "update", "--continue", "--dry-run"]);
  assert_eq!((exit_code, &checked["dry_run"]), (0, &json!(true)), "{checked}");
  assert_eq!(git(&clone, &["rev-parse", "refs/branch-deck/resolve/main"]), session, "a dry run moves nothing");
  let resolved = checked["resolutions"][0]["new_id"].clone();
  assert!(resolved.is_string(), "{checked}");
  let (_, again) = run_in(&clone, &["--full-ids", "update", "--continue", "--dry-run"]);
  assert_eq!(again["resolutions"][0]["new_id"], resolved);

  let (exit_code, done) = run_in(&clone, &["--full-ids", "update", "--continue"]);
  assert_eq!((exit_code, &done["resolutions"][0]["new_id"], &done["new_head"]), (0, &resolved, &resolved), "{done}");
}

/// An agent checks its resolution in a loop while the app's Update Project or a rewrite holds the lock: the check
/// answers at once, and only the real `--continue` waits for the lock
#[test_log::test]
fn a_dry_run_of_continue_answers_while_another_process_holds_the_lock() {
  let (_upstream, clone) = conflicting_clone();
  let (_, round) = run_in(&clone, &["update"]);
  std::fs::write(edit_of(&round, "shared.txt"), "one\ntheirs mine\nthree\n").unwrap();
  let held = hold_the_lock(&clone);

  let (exit_code, checked) = run_in(&clone, &["update", "--continue", "--dry-run"]);
  assert_eq!((exit_code, &checked["dry_run"]), (0, &json!(true)), "{checked}");
  assert!(checked["resolutions"][0]["new_id"].is_string(), "{checked}");
  let (exit_code, output) = run_in(&clone, &["update", "--continue"]);
  assert_error(&output, exit_code, (3, "locked"));

  drop(held);
  let (exit_code, done) = run_in(&clone, &["update", "--continue"]);
  assert_eq!(exit_code, 0, "{done}");
}

#[test_log::test]
fn the_copies_go_to_dir_only_outside_every_worktree() {
  let (_upstream, clone) = conflicting_clone();
  let inside = clone.path().join("copies");
  let (exit_code, output) = run_in(&clone, &["update", "--dir", inside.to_str().unwrap()]);
  assert_error(&output, exit_code, (2, "invalid_arguments"));
  assert!(!inside.exists(), "a refused --dir that brd created is removed");

  let outside = tempfile::tempdir().unwrap();
  std::fs::write(outside.path().join("unrelated.txt"), "x").unwrap();
  let (exit_code, output) = run_in(&clone, &["update", "--dir", outside.path().to_str().unwrap()]);
  assert_error(&output, exit_code, (2, "invalid_arguments"));
  #[cfg(unix)]
  {
    let link = outside.path().join("link");
    std::os::unix::fs::symlink(clone.path(), &link).unwrap();
    let (exit_code, output) = run_in(&clone, &["update", "--dir", link.to_str().unwrap()]);
    assert_error(&output, exit_code, (2, "invalid_arguments"));
  }

  let empty = tempfile::tempdir().unwrap();
  let (exit_code, round) = run_in(&clone, &["update", "--dir", empty.path().to_str().unwrap()]);
  assert_eq!(exit_code, 1, "{round}");
  let edit = edit_of(&round, "shared.txt");
  assert!(Path::new(&edit).starts_with(canonical(empty.path())), "{edit}");
  std::fs::write(&edit, "one\ntheirs mine\nthree\n").unwrap();
  let (exit_code, _) = run_in(&clone, &["update", "--continue"]);
  assert_eq!(exit_code, 0);
  assert!(empty.path().exists(), "brd removes only what it wrote");
  assert_eq!(std::fs::read_dir(empty.path()).unwrap().count(), 0);
}

/// The finish fails right at its move once (as a crash between the `applying` state and the move would leave it), and
/// a `git switch` before the move refuses it: both leave the session to finish later
#[cfg(unix)]
#[test_log::test]
fn an_interrupted_finish_is_completed_by_the_next_continue() {
  let (upstream, clone) = conflicting_clone();
  let wrapped = Wrapped::new(
    &clone,
    "*\" update-ref -m branch-deck: update project \"*) if [ -f '{dir}/fail' ]; then rm -f '{dir}/fail'; exit 1; fi;;\n\
     *\" update-ref \"*\"--stdin\"*) if [ -f '{dir}/switch' ]; then rm -f '{dir}/switch'; git symbolic-ref HEAD refs/heads/peer; fi;;",
  );
  let (_, round) = wrapped.run(&["update"]);
  std::fs::write(edit_of(&round, "shared.txt"), "one\ntheirs mine\nthree\n").unwrap();
  let head = clone.head();

  wrapped.mark("fail");
  let (exit_code, output) = wrapped.run(&["update", "--continue"]);
  assert_eq!(exit_code, 5, "{output}");
  assert_eq!(clone.head(), head);
  let (_, status) = run_in(&clone, &["update", "--status"]);
  assert_eq!(status["session"]["state"], json!("applying"), "{status}");

  git(&clone, &["branch", "peer"]);
  wrapped.mark("switch");
  let (exit_code, output) = wrapped.run(&["update", "--continue"]);
  assert_error(&output, exit_code, (3, "head_moved"));
  git(&clone, &["symbolic-ref", "HEAD", "refs/heads/master"]);
  assert_eq!(git(&clone, &["rev-parse", "master", "peer"]), format!("{head}\n{head}"));

  let (exit_code, done) = wrapped.run(&["update", "--continue"]);
  assert_eq!((exit_code, &done["state"]), (0, &json!("rebase")), "{done}");
  assert_eq!(git(&clone, &["rev-parse", "HEAD~1"]), upstream.head());
  assert_eq!(git(&clone, &["for-each-ref", "refs/branch-deck/"]), "");
  assert_eq!(worktree_status(&clone), "");
}

/// The move commits, but the files fail to follow and the rollback fails too: HEAD stays at the new tip with the index
/// and the files of the old one (`applied`), and the next `--continue` lets the files follow
#[cfg(unix)]
#[test_log::test]
fn a_finish_killed_before_the_files_followed_is_recovered() {
  let (upstream, clone) = conflicting_clone();
  let wrapped = Wrapped::new(&clone, FILES_AND_ROLLBACK_FAIL);
  resolve_round(&wrapped);

  fail_the_finish(&wrapped, &clone, &upstream);
  assert_eq!(std::fs::read_to_string(clone.path().join("shared.txt")).unwrap(), "one\nmine\nthree\n");
  let (_, status) = run_in(&clone, &["update", "--status"]);
  assert_eq!(status["session"]["state"], json!("applied"), "{status}");
  let (exit_code, output) = run_in(&clone, &["update", "--abort"]);
  assert_error(&output, exit_code, (4, "finish_pending"));

  let (exit_code, done) = run_in(&clone, &["update", "--continue"]);
  assert_eq!((exit_code, &done["state"]), (0, &json!("rebase")), "{done}");
  assert_eq!(std::fs::read_to_string(clone.path().join("shared.txt")).unwrap(), "one\ntheirs mine\nthree\n");
  assert_eq!(worktree_status(&clone), "");
  assert_eq!(git(&clone, &["for-each-ref", "refs/branch-deck/"]), "");
}

#[test_log::test]
fn local_changes_on_the_finish_keep_the_session_ready() {
  let (_upstream, clone) = conflicting_clone();
  let (_, round) = run_in(&clone, &["update"]);
  std::fs::write(edit_of(&round, "shared.txt"), "one\ntheirs mine\nthree\n").unwrap();
  std::fs::write(clone.path().join("shared.txt"), "a peer's edit\n").unwrap();

  let (exit_code, output) = run_in(&clone, &["update", "--continue"]);
  assert_error(&output, exit_code, (4, "uncommitted_overlap"));
  assert_eq!(output["error"]["paths"], json!(["shared.txt"]));
  let (_, status) = run_in(&clone, &["update", "--status"]);
  assert_eq!(
    (&status["session"]["state"], &status["session"]["resolutions"][0]["files"][0]["how"]),
    (&json!("ready"), &json!("edited")),
    "{status}"
  );
  let (exit_code, pending) = run_in(&clone, &["update"]);
  assert_eq!(
    (exit_code, &pending["state"], &pending["session"]["next"]),
    (1, &json!("pending"), &json!(format!("{} update --continue", bd_in(&clone)))),
    "{pending}"
  );

  std::fs::write(clone.path().join("shared.txt"), "one\nmine\nthree\n").unwrap();
  let (exit_code, done) = run_in(&clone, &["update", "--continue"]);
  assert_eq!((exit_code, done["resolutions"].as_array().map(Vec::len)), (0, Some(1)), "{done}");
}

/// A commit of `files` at one author time, so a commit of the same subject in another repository has its identity
fn commit_at(repo: &TestRepo, subject: &str, files: &[(&str, &str)]) {
  for (path, content) in files {
    std::fs::write(repo.path().join(path), content).unwrap();
    repo.git_executor().execute_command(&["add", path], repo.path_str()).unwrap();
  }
  repo
    .git_executor()
    .cmd(&["commit", "-q", "-m", subject], repo.path_str())
    .env(&[("GIT_AUTHOR_DATE", "1700000000 +0000")])
    .text()
    .unwrap();
}

/// Runs the `next` of `output` with `extra`, with full ids
fn run_next(clone: &TestRepo, output: &Value, extra: &[&str]) -> (i32, Value) {
  let next = output["session"]["next"].as_str().unwrap_or_else(|| panic!("{output}"));
  // as printed, its `--prefix` too
  let mut args = vec!["--full-ids"];
  args.extend(next.split(' ').skip(1));
  args.extend_from_slice(extra);
  bd_cli::fixture_test::run_json(&bd_cli::fixture_test::environment(clone.path()), &args)
}

/// The robot landed the commit with a fixup folded in: its twin lacks the line of the commit, so a drop loses it. The
/// first output asks the user once, `--landed` refuses without `--user`, and drops with it as landed
#[test_log::test]
fn a_twin_that_differs_asks_the_user_and_drops_after_the_yes() {
  let (upstream, clone) = TestRepo::upstream_and_clone(&[("shared.txt", SHARED)]);
  commit_at(&clone, "(auth) Change line 2", &[("shared.txt", "one\nmine\nthree\n")]);
  commit_at(&upstream, "Change line 2", &[("shared.txt", "one\nmine, fixed\nthree\n")]);
  let (local, twin) = (clone.head(), upstream.head());
  let (exit_code, round) = run_in(&clone, &["--full-ids", "update"]);
  assert_eq!(exit_code, 1, "{round}");
  let landed_as = json!({
    "commit": twin,
    "subject": "Change line 2",
    "by": "key",
    "local_only": [{ "path": "shared.txt", "lines": ["+mine"] }],
    "upstream_only": [{ "path": "shared.txt", "lines": ["+mine, fixed"] }],
  });
  assert_eq!(
    (&round["ask_user"], &round["reasons"][0]["code"], &round["session"]["landed_differs"]),
    (
      &json!(true),
      &json!("landed_differs"),
      &json!([{ "commit": local, "subject": "(auth) Change line 2", "landed_as": landed_as }])
    ),
    "{round}"
  );
  assert_eq!(round["session"]["commit"]["landed_as"], landed_as, "{round}");
  assert!(round["session"]["next"].as_str().unwrap().ends_with(&format!("--round 1 --landed {local}")), "{round}");
  assert!(file_of(&round, "shared.txt")["hint"].as_str().unwrap().contains("session.commit.hint"), "{round}");
  assert_eq!(round.get("dropped"), None, "the identity alone proves nothing: {round}");

  // `next` waits for the user's yes
  let (exit_code, output) = run_next(&clone, &round, &[]);
  assert_error(&output, exit_code, (2, "landed_differs"));
  assert_eq!(output["error"]["ask_user"], json!(true), "{output}");
  let (exit_code, done) = run_next(&clone, &round, &["--user"]);
  assert_eq!(exit_code, 0, "{done}");
  assert_eq!(
    done["dropped"],
    json!([{ "commit": local, "subject": "(auth) Change line 2", "upstream": twin, "proof": "landed" }]),
    "{done}"
  );
  assert_eq!(
    (&done["resolutions"][0]["landed_as"], &done["resolutions"][0]["local_only"]),
    (&json!(twin), &json!([{ "path": "shared.txt", "lines": ["+mine"] }])),
    "{done}"
  );
  assert_eq!(
    (&done["landed"][0]["commits"][0]["commit"], &done["landed"][0]["commits"][0]["upstream"]),
    (&json!(local), &json!(twin)),
    "a drop as landed lands as the twin: {done}"
  );
  assert_eq!(clone.head(), upstream.head());
}

/// The twin has every line of the commit and more (the upstream changed a line beside it): a drop loses nothing, so the
/// round's `next` drops it as landed without a question
#[test_log::test]
fn a_twin_with_every_line_of_the_commit_drops_without_a_question() {
  let (upstream, clone) = TestRepo::upstream_and_clone(&[("shared.txt", SHARED)]);
  commit_at(&clone, "(auth) Change line 2", &[("shared.txt", "one\nmine\nthree\n")]);
  commit_at(&upstream, "Change line 2", &[("shared.txt", "one\nmine\nTHREE\n")]);
  let twin = upstream.head();
  upstream.create_commit("Change line 2 again", "shared.txt", "one\ntheirs\nTHREE\n");
  let local = clone.head();
  let (exit_code, round) = run_in(&clone, &["--full-ids", "update"]);
  assert_eq!(exit_code, 1, "{round}");
  assert_eq!(
    (round.get("ask_user"), round["session"].get("landed_differs")),
    (None, None),
    "a drop that loses nothing needs no question: {round}"
  );
  assert_eq!(
    round["session"]["commit"]["landed_as"],
    json!({ "commit": twin, "subject": "Change line 2", "by": "key", "upstream_only": [{ "path": "shared.txt", "lines": ["-three", "+THREE"] }] }),
    "{round}"
  );
  let (exit_code, done) = run_next(&clone, &round, &[]);
  assert_eq!(exit_code, 0, "{done}");
  assert_eq!(
    (&done["dropped"], &done["landed"][0]["commits"][0]["upstream"]),
    (
      &json!([{ "commit": local, "subject": "(auth) Change line 2", "upstream": twin, "proof": "landed" }]),
      &json!(twin)
    ),
    "{done}"
  );
  assert_eq!(done.get("verify"), None, "nothing of the drop is built: {done}");
  assert_eq!(clone.head(), upstream.head());
}

/// `--landed` drops only the commit of a twin round, and only when `onto` for every file leaves it without a change
#[test_log::test]
fn landed_refuses_a_round_without_a_twin_and_a_commit_that_keeps_a_change() {
  let (_upstream, clone) = conflicting_clone();
  let (_, round) = run_in(&clone, &["update"]);
  let commit = round["session"]["commit"]["commit"].as_str().unwrap().to_string();
  let (exit_code, output) = run_in(&clone, &["update", "--continue", "--landed", &commit]);
  assert_error(&output, exit_code, (2, "not_landed_round"));
  assert_eq!(output["error"].get("ask_user"), None, "{output}");

  // the commit changes a file that its twin does not: even after the user's yes, `onto` leaves that change
  let (upstream, clone) = TestRepo::upstream_and_clone(&[("shared.txt", SHARED), ("other.txt", "other\n")]);
  commit_at(&clone, "(auth) Change line 2", &[("shared.txt", "one\nmine\nthree\n"), ("other.txt", "other, mine\n")]);
  commit_at(&upstream, "Change line 2", &[("shared.txt", "one\nmine, fixed\nthree\n")]);
  let (_, round) = run_in(&clone, &["update"]);
  assert_eq!(
    round["session"]["commit"]["landed_as"]["local_only"],
    json!([{ "path": "other.txt", "lines": ["-other", "+other, mine"] }, { "path": "shared.txt", "lines": ["+mine"] }]),
    "{round}"
  );
  let (exit_code, output) = run_next(&clone, &round, &[]);
  assert_error(&output, exit_code, (2, "landed_differs"));
  let (exit_code, output) = run_next(&clone, &round, &["--user"]);
  assert_error(&output, exit_code, (2, "landed_not_empty"));
  assert_eq!(output["error"]["paths"], json!(["other.txt"]), "{output}");
  assert_eq!(round["session"]["round"], json!(1), "a refusal keeps the round");
}

#[test_log::test]
fn session_outputs_match_the_schema() {
  let (_upstream, clone) = conflicting_clone();
  let (_, schema) = bd_cli::fixture_test::run_json(&bd_cli::fixture_test::environment(clone.path()), &["schema", "--all"]);
  let outputs = &schema["outputs"];
  let (_, round) = run_in(&clone, &["update"]);
  bd_cli::fixture_test::assert_covered(&outputs["update"], &outputs["update"], &round, "round");
  let (_, status) = run_in(&clone, &["update", "--status"]);
  bd_cli::fixture_test::assert_covered(&outputs["update_status"], &outputs["update_status"], &status, "status");
  std::fs::write(edit_of(&round, "shared.txt"), "one\ntheirs mine\nthree\n").unwrap();
  let (_, checked) = run_in(&clone, &["update", "--continue", "--dry-run"]);
  bd_cli::fixture_test::assert_covered(&outputs["update"], &outputs["update"], &checked, "checked");
  let (_, aborted) = run_in(&clone, &["update", "--abort"]);
  bd_cli::fixture_test::assert_covered(&outputs["update_abort"], &outputs["update_abort"], &aborted, "abort");
  let (_, round) = run_in(&clone, &["update"]);
  std::fs::write(edit_of(&round, "shared.txt"), "one\ntheirs mine\nthree\n").unwrap();
  let (_, done) = run_in(&clone, &["update", "--continue"]);
  bd_cli::fixture_test::assert_covered(&outputs["update"], &outputs["update"], &done, "finish");
}

#[test_log::test]
fn a_rename_rename_session_matches_the_output_schema() {
  let (_upstream, clone) = rename_rename_clone("x.txt", "y.txt", "z.txt", SHARED, "one\ntheirs\nthree\n", "one\nmine\nthree\n");
  let (_, schema) = bd_cli::fixture_test::run_json(&bd_cli::fixture_test::environment(clone.path()), &["schema", "--all"]);
  let (_, round) = run_in(&clone, &["update"]);
  bd_cli::fixture_test::assert_covered(&schema["outputs"]["update"], &schema["outputs"]["update"], &round, "rename_rename round");
}

/// The finish dies before it deletes the session ref (step 4): the branch moved and the files followed. A peer's commit
/// on top must not strand the session: `--abort` and `--continue` both end it
#[cfg(unix)]
#[test_log::test]
fn a_session_whose_finish_died_after_the_files_followed_ends_after_a_peer_commit() {
  for end_with in ["--continue", "--abort"] {
    let (upstream, clone) = conflicting_clone();
    let wrapped = Wrapped::new(
      &clone,
      "*\" update-ref -m branch-deck: resolve session finished \"*) if [ -f '{dir}/fail' ]; then rm -f '{dir}/fail'; exit 1; fi;;",
    );
    resolve_round(&wrapped);
    fail_the_finish(&wrapped, &clone, &upstream);
    assert_eq!(std::fs::read_to_string(clone.path().join("shared.txt")).unwrap(), "one\ntheirs mine\nthree\n");
    clone.create_commit("(peer) After the update", "peer.txt", "peer\n");

    let (exit_code, output) = run_in(&clone, &["update", end_with]);
    assert_eq!(exit_code, 0, "{end_with}: {output}");
    assert_eq!(git(&clone, &["for-each-ref", "refs/branch-deck/"]), "", "{end_with}");
    assert_eq!(git(&clone, &["log", "-1", "--format=%s"]), "(peer) After the update");
  }
}

/// The files did not follow, and a peer committed the old files on top: brd can't finish, and says so
#[cfg(unix)]
#[test_log::test]
fn a_moved_branch_without_its_files_is_finish_pending() {
  let (_upstream, clone) = conflicting_clone();
  let wrapped = Wrapped::new(&clone, FILES_AND_ROLLBACK_FAIL);
  resolve_round(&wrapped);
  wrapped.mark("fail");
  wrapped.run(&["update", "--continue"]);
  git(&clone, &["commit", "-q", "-m", "(peer) Commit of the old index"]);

  for args in [&["update", "--continue"][..], &["update", "--abort"]] {
    let (exit_code, output) = run_in(&clone, args);
    assert_error(&output, exit_code, (4, "finish_pending"));
    assert!(
      output["error"]["message"].as_str().unwrap().contains("git update-ref -d refs/branch-deck/resolve/main"),
      "{output}"
    );
  }
}

/// Markdown setext headings (`=======`) outside the block are text, and `conflict-marker-size` makes longer markers
#[test_log::test]
fn markers_are_found_by_their_labels() {
  let guide = "Setup\n=======\n\none\ntwo\nthree\n\nUsage\n=======\n";
  let (upstream, clone) = TestRepo::upstream_and_clone(&[("guide.md", guide), ("c.txt", SHARED), (".gitattributes", "*.txt conflict-marker-size=10\n")]);
  clone.create_commit_with_files("(docs) Mine", &[("guide.md", &guide.replace("two", "mine")), ("c.txt", "one\nmine\nthree\n")]);
  upstream.create_commit_with_files("Theirs", &[("guide.md", &guide.replace("two", "theirs")), ("c.txt", "one\ntheirs\nthree\n")]);
  let (exit_code, round) = run_in(&clone, &["update"]);
  assert_eq!(exit_code, 1, "{round}");
  let labels = &round["session"]["marker_labels"];
  let long_edit = read(&edit_of(&round, "c.txt"));
  assert!(long_edit.contains(&format!("<<<<<<<<<< {}", labels["onto"].as_str().unwrap())), "{long_edit}");
  assert_eq!((&file_of(&round, "c.txt")["markers"], &file_of(&round, "guide.md")["markers"]), (&json!(1), &json!(1)));

  // an unchanged copy with long markers is refused, never committed
  std::fs::write(edit_of(&round, "guide.md"), guide.replace("two", "theirs mine")).unwrap();
  let (exit_code, output) = run_in(&clone, &["update", "--continue"]);
  assert_error(&output, exit_code, (2, "unresolved_markers"));
  assert_eq!(output["error"]["paths"], json!(["c.txt"]));
  std::fs::write(edit_of(&round, "c.txt"), "one\ntheirs mine\nthree\n").unwrap();
  let (exit_code, done) = run_in(&clone, &["update", "--continue"]);
  assert_eq!(exit_code, 0, "{done}");
  assert_eq!(std::fs::read_to_string(clone.path().join("guide.md")).unwrap(), guide.replace("two", "theirs mine"));
}

/// The commonest mistake: the agent edits the file in the working tree; the error names the copy to edit
#[test_log::test]
fn an_edit_in_the_working_tree_is_pointed_to_the_copy() {
  let (_upstream, clone) = conflicting_clone();
  let (_, round) = run_in(&clone, &["update"]);
  std::fs::write(clone.path().join("shared.txt"), "one\ntheirs mine\nthree\n").unwrap();
  let (exit_code, output) = run_in(&clone, &["update", "--continue"]);
  assert_error(&output, exit_code, (2, "unresolved_markers"));
  let message = output["error"]["message"].as_str().unwrap();
  assert!(message.contains(&edit_of(&round, "shared.txt")), "{message}");
  assert!(message.contains("shared.txt changed in the working tree"), "{message}");

  // an edit outside a block says where such a change goes
  std::fs::write(edit_of(&round, "shared.txt"), "ONE\ntheirs mine\nthree\n").unwrap();
  let (_, output) = run_in(&clone, &["update", "--continue"]);
  assert!(output["error"]["message"].as_str().unwrap().contains("`fixup! (auth) Change line 2`"), "{output}");
}

#[test_log::test]
fn local_changes_that_will_block_the_finish_are_named_from_the_start() {
  let (_upstream, clone) = conflicting_clone();
  write(&clone, "shared.txt", "a local edit\n");
  // the working tree holds the local edit; the round still opens, with the warning
  git(&clone, &["stash", "-q"]);
  let (exit_code, round) = run_in(&clone, &["update"]);
  git(&clone, &["stash", "pop", "-q"]);
  assert_eq!(exit_code, 1, "{round}");
  let (_, again) = run_in(&clone, &["update"]);
  assert_eq!(again["session"]["blocked_paths"], json!(["shared.txt"]), "{again}");
  assert_eq!((&again["ask_user"], &again["reasons"][0]["code"]), (&json!(true), &json!("blocked_paths")), "{again}");
  // a round of --continue lists them again, without a new question
  let (_, checked) = run_in(&clone, &["update", "--continue", "--take", "onto:shared.txt", "--allow-empty", "--dry-run"]);
  assert_eq!(checked.get("ask_user"), None, "{checked}");
}

/// A file that the update writes and that differs from its blob only by the clean filter (committed with CRLF, the
/// attributes `text=auto eol=lf` after it) is no local change: the session asks the user nothing. A real edit of it
/// blocks the finish
#[test_log::test]
fn a_file_that_differs_from_its_blob_only_by_the_clean_filter_blocks_nothing() {
  let (upstream, clone) = TestRepo::upstream_and_clone(&[("shared.txt", SHARED), ("win.txt", "one\r\ntwo\r\n")]);
  upstream.create_commit("Normalize the line ends of new files", ".gitattributes", "*.txt text=auto eol=lf\n");
  git(&clone, &["pull", "-q", "--ff-only"]);
  clone.create_commit("(auth) Change line 2", "shared.txt", "one\nmine\nthree\n");
  upstream.create_commit_with_files(
    "Change line 2 and win.txt upstream",
    &[("shared.txt", "one\ntheirs\nthree\n"), ("win.txt", "one\r\ntwo\r\nthree\r\n")],
  );
  assert_eq!(worktree_status(&clone), "");

  let (exit_code, round) = run_in(&clone, &["update"]);
  assert_eq!(exit_code, 1, "{round}");
  assert_eq!((round.get("ask_user"), round["session"].get("blocked_paths")), (None, None), "{round}");

  write(&clone, "win.txt", "one\r\ntwo, local\r\n");
  let (_, again) = run_in(&clone, &["update"]);
  assert_eq!(again["session"]["blocked_paths"], json!(["win.txt"]), "{again}");
}

#[test_log::test]
fn the_dir_of_another_worktree_or_session_is_refused_and_a_symlinked_round_is_never_read() {
  let (_upstream, clone) = conflicting_clone();
  let shared = tempfile::tempdir().unwrap();
  let (exit_code, round) = run_in(&clone, &["update", "--dir", shared.path().to_str().unwrap()]);
  assert_eq!(exit_code, 1, "{round}");
  let (_linked, linked_path) = linked_worktree(&clone);
  let (exit_code, output) = run_at(&linked_path, &["update", "--dir", shared.path().to_str().unwrap()]);
  assert_error(&output, exit_code, (2, "invalid_arguments"));
  assert!(Path::new(&edit_of(&round, "shared.txt")).exists(), "the other worktree's copies stay");

  // `r1/edit` replaced by a symlink to a directory outside: never read, never deleted through
  #[cfg(unix)]
  {
    let outside = tempfile::tempdir().unwrap();
    let edit = edit_of(&round, "shared.txt");
    let edit_dir = Path::new(&edit).parent().unwrap().to_path_buf();
    std::fs::write(outside.path().join(Path::new(&edit).file_name().unwrap()), "one\nfrom outside\nthree\n").unwrap();
    std::fs::remove_dir_all(&edit_dir).unwrap();
    std::os::unix::fs::symlink(outside.path(), &edit_dir).unwrap();
    let (exit_code, output) = run_in(&clone, &["update", "--continue"]);
    assert_error(&output, exit_code, (2, "missing_resolution"));
    let (exit_code, _) = run_in(&clone, &["update", "--abort"]);
    assert_eq!(exit_code, 0);
    assert_eq!(std::fs::read_dir(outside.path()).unwrap().count(), 1, "nothing deleted through the symlink");
  }
}

#[test_log::test]
fn aborting_the_live_session_of_another_worktree_needs_allow_live_session() {
  let (_upstream, clone) = conflicting_clone();
  let (_linked, linked_path) = linked_worktree(&clone);
  run_at(&linked_path, &["update"]);

  let (exit_code, output) = run_in(&clone, &["update", "--abort", "--worktree", "wt"]);
  assert_error(&output, exit_code, (2, "invalid_arguments"));
  let (exit_code, output) = run_in(&clone, &["update", "--abort", "--worktree", "w t"]);
  assert_error(&output, exit_code, (2, "invalid_arguments"));
  let (exit_code, output) = run_in(&clone, &["update", "--abort", "--worktree", "wt", "--allow-live-session"]);
  assert_eq!(exit_code, 0, "{output}");
  assert_eq!(git(&clone, &["for-each-ref", "refs/branch-deck/resolve/"]), "");
}

#[test_log::test]
fn stale_temporary_refs_are_swept_when_a_session_starts() {
  let (_upstream, clone) = conflicting_clone();
  // a ref of a process killed an hour ago, and one of now
  let head = clone.head();
  let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
  git(&clone, &["update-ref", "refs/branch-deck/tmp/1-1000-0", &head]);
  git(&clone, &["update-ref", &format!("refs/branch-deck/tmp/1-{now}-0"), &head]);
  run_in(&clone, &["update"]);
  assert_eq!(
    git(&clone, &["for-each-ref", "--format=%(refname)", "refs/branch-deck/tmp/"]),
    format!("refs/branch-deck/tmp/1-{now}-0")
  );
}

/// A rename on either side, or of the whole directory, with a change of the same line on the other side: merge-ort
/// writes `<label>:<path>` after the markers, and the round resolves with an edit
#[test_log::test]
fn a_renamed_file_with_a_conflict_resolves_with_an_edit() {
  // (upstream, local): each a commit as `(message, rename, file)`, a rename `(from, to)` done with `git mv`
  type Change = (&'static str, Option<(&'static str, &'static str)>, &'static str);
  let cases: [(&str, Change, Change); 3] = [
    (
      "upstream rename",
      ("Rename c upstream", Some(("c.txt", "d.txt")), "d.txt"),
      ("(auth) Change c", None, "c.txt"),
    ),
    ("local rename", ("Change c upstream", None, "c.txt"), ("(auth) Rename c", Some(("c.txt", "d.txt")), "d.txt")),
    (
      "directory rename",
      ("Move src to lib", Some(("src", "lib")), "lib/c.txt"),
      ("(auth) Change src/c", None, "src/c.txt"),
    ),
  ];
  for (name, (up_message, up_rename, up_file), (local_message, local_rename, local_file)) in cases {
    let base_file = if name == "directory rename" { "src/c.txt" } else { "c.txt" };
    let (upstream, clone) = TestRepo::upstream_and_clone(&[(base_file, SHARED), ("other.txt", "other\n")]);
    let change = |repo: &TestRepo, message: &str, rename: Option<(&str, &str)>, file: &str, line: &str| {
      if let Some((from, to)) = rename {
        git(repo, &["mv", from, to]);
      }
      repo.create_commit(message, file, &format!("one\n{line}\nthree\n"));
    };
    change(&upstream, up_message, up_rename, up_file, "theirs");
    change(&clone, local_message, local_rename, local_file, "mine");
    let (exit_code, round) = run_in(&clone, &["update"]);
    assert_eq!(exit_code, 1, "{name}: {round}");
    let file = &round["session"]["files"][0];
    assert_eq!((&file["kind"], &file["markers"]), (&json!("content"), &json!(1)), "{name}: {round}");
    let path = file["path"].as_str().unwrap().to_string();
    std::fs::write(file["edit"].as_str().unwrap(), "one\ntheirs mine\nthree\n").unwrap();
    let (exit_code, done) = run_in(&clone, &["update", "--continue"]);
    assert_eq!(exit_code, 0, "{name}: {done}");
    assert_eq!(std::fs::read_to_string(clone.path().join(&path)).unwrap(), "one\ntheirs mine\nthree\n", "{name}");
    assert_eq!(worktree_status(&clone), "", "{name}");
  }
}

/// A take reports what it drops of the other side
#[test_log::test]
fn a_take_reports_the_lines_of_the_other_side_it_drops() {
  let (_upstream, clone) = conflicting_clone();
  run_in(&clone, &["update"]);
  let (exit_code, checked) = run_in(&clone, &["update", "--continue", "--take", "commit:shared.txt", "--dry-run"]);
  assert_eq!(exit_code, 0, "{checked}");
  assert_eq!(checked["resolutions"][0]["files"][0]["dropped_upstream_lines"], json!(["theirs"]), "{checked}");
  assert_eq!(checked["resolutions"][0]["files"][0].get("dropped_commit_lines"), None, "{checked}");
}

/// A local commit that the upstream cherry-picked and then changed further: as `git rebase` does, brd leaves it out by
/// its patch id instead of opening a round for it
#[test_log::test]
fn a_commit_the_upstream_has_with_the_same_patch_is_left_out() {
  let (upstream, clone) = TestRepo::upstream_and_clone(&[("shared.txt", SHARED), ("other.txt", "other\n")]);
  let [_, landed, _] = clone.commits_on(
    "refs/heads/master",
    &one_file_each([
      ("(auth) Add a", "a.txt", "a\n"),
      ("(auth) Change line 2", "shared.txt", "one\nmine\nthree\n"),
      ("(auth) Add b", "b.txt", "b\n"),
    ]),
  );
  let [picked, _] = upstream.commits_on(
    "refs/heads/master",
    &one_file_each([
      ("Change line 2 (picked)", "shared.txt", "one\nmine\nthree\n"),
      ("Change line 2 further", "shared.txt", "one\nmine, further\nthree\n"),
    ]),
  );

  let (exit_code, done) = run_in(&clone, &["--full-ids", "update"]);
  assert_eq!(exit_code, 0, "{done}");
  assert_eq!(done["state"], json!("rebase"));
  assert_eq!(
    done["dropped"],
    json!([{ "commit": landed, "subject": "(auth) Change line 2", "upstream": picked, "proof": "patch_id" }]),
    "{done}"
  );
  assert_eq!((&done["replayed"], &done["dropped_count"]), (&json!(2), &json!(1)), "{done}");
  assert_eq!(local_subjects(&clone, &upstream), "(auth) Add b\n(auth) Add a");
  assert_eq!(std::fs::read_to_string(clone.path().join("shared.txt")).unwrap(), "one\nmine, further\nthree\n");
  assert_eq!(worktree_status(&clone), "");
}

/// The twins of `upstream_and_clone_with_twins` land, each left out by its proof; the local fixup of the first replays
/// on its own, and the only round is the real conflict of `other.txt`
#[test_log::test]
fn twins_in_another_order_are_left_out_by_their_proof_and_land() {
  let (upstream, clone, local, twins) = TestRepo::upstream_and_clone_with_twins(true);
  let (exit_code, round) = run_in(&clone, &["--full-ids", "update"]);
  assert_eq!(
    (exit_code, &round["session"]["round"], &round["session"]["commit"]["subject"]),
    (1, &json!(1), &json!("(ui) Change other")),
    "{round}"
  );
  let proven = json!([
    { "commit": local[0], "subject": "(auth) Change line 5", "upstream": twins[1], "proof": "replayed" },
    { "commit": local[2], "subject": "(auth) Change line 5 of g", "upstream": twins[3], "proof": "changed_lines" },
  ]);
  assert_eq!((&round["dropped"], &round["dropped_count"]), (&proven, &json!(2)), "{round}");
  assert_eq!(round.get("ask_user"), None, "a proof needs no question: {round}");
  std::fs::write(edit_of(&round, "other.txt"), "theirs and mine\n").unwrap();
  // a round of --continue counts the dropped commits; the first output listed them
  let (_, checked) = run_in(&clone, &["--full-ids", "update", "--continue", "--dry-run"]);
  assert_eq!((checked.get("dropped"), &checked["dropped_count"]), (None, &json!(2)), "{checked}");
  let (exit_code, done) = run_in(&clone, &["--full-ids", "update", "--continue"]);
  assert_eq!((exit_code, &done["replayed"], &done["dropped"]), (0, &json!(2), &proven), "{done}");
  let landed: Vec<(&Value, &Value)> = done["landed"][0]["commits"]
    .as_array()
    .unwrap_or_else(|| panic!("{done}"))
    .iter()
    .map(|commit| (&commit["commit"], &commit["upstream"]))
    .collect();
  assert_eq!(landed, [(&json!(local[0]), &json!(twins[1])), (&json!(local[2]), &json!(twins[3]))], "{done}");
  assert_eq!(local_subjects(&clone, &upstream), "(ui) Change other\nfixup! (auth) Change line 5");
  assert_eq!(read(clone.path().join("f.txt").to_str().unwrap()), numbered_lines(&[(2, "two"), (5, "five, fixed")]));
}

/// A left-out commit splits the local commits into runs; the conflict after it still opens its round
#[test_log::test]
fn a_conflict_after_a_left_out_commit_opens_its_round() {
  let (upstream, clone) = TestRepo::upstream_and_clone(&[("shared.txt", SHARED), ("other.txt", "other\n")]);
  clone.commits_on(
    "refs/heads/master",
    &one_file_each([
      ("(auth) Change other", "other.txt", "other, mine\n"),
      ("(auth) Add a", "a.txt", "a\n"),
      ("(auth) Change line 2", "shared.txt", "one\nmine\nthree\n"),
      ("(auth) Add b", "b.txt", "b\n"),
    ]),
  );
  upstream.commits_on(
    "refs/heads/master",
    &one_file_each([
      ("Change other (picked)", "other.txt", "other, mine\n"),
      ("Change other further", "other.txt", "other, mine, further\n"),
      ("Change line 2 upstream", "shared.txt", "one\ntheirs\nthree\n"),
    ]),
  );

  let (exit_code, round) = run_in(&clone, &["update"]);
  assert_eq!(exit_code, 1, "{round}");
  assert_eq!(round["session"]["commit"]["subject"], json!("(auth) Change line 2"));
  assert_eq!((&round["session"]["replayed"], &round["session"]["total"]), (&json!(1), &json!(3)), "{round}");
  assert_eq!(round["dropped"][0]["subject"], json!("(auth) Change other"));
  resolve_the_last_round(&clone, &round, "one\ntheirs mine\nthree\n", 3);
  assert_eq!(local_subjects(&clone, &upstream), "(auth) Add b\n(auth) Change line 2\n(auth) Add a");
}

/// The same rename on both sides merges cleanly; a rename on one side and a delete on the other is a round that a
/// take of either path resolves
#[test_log::test]
fn a_rename_and_a_delete_resolve_with_a_take() {
  let (upstream, clone) = TestRepo::upstream_and_clone(&[("x.txt", "1\n2\n3\n4\n5\n6\n7\n8\n"), ("other.txt", "other\n")]);
  git(&upstream, &["mv", "x.txt", "y.txt"]);
  upstream.create_commit("Rename x", "other.txt", "other, upstream\n");
  git(&clone, &["mv", "x.txt", "y.txt"]);
  clone.create_commit("(auth) Rename x and change it", "y.txt", "1\nmine\n3\n4\n5\n6\n7\n8\n");
  let (exit_code, done) = run_in(&clone, &["update"]);
  assert_eq!((exit_code, &done["state"]), (0, &json!("rebase")), "{done}");

  for (take, kept) in [("onto:x.txt", true), ("commit:y.txt", false)] {
    let (upstream, clone) = TestRepo::upstream_and_clone(&[("x.txt", "1\n2\n3\n4\n5\n6\n7\n8\n"), ("other.txt", "other\n")]);
    git(&upstream, &["mv", "x.txt", "y.txt"]);
    upstream.create_commit("Rename x", "other.txt", "other, upstream\n");
    git(&clone, &["rm", "-q", "x.txt"]);
    clone.create_commit("(auth) Delete x", "other.txt", "other, mine\n");
    let (exit_code, round) = run_in(&clone, &["update"]);
    assert_eq!(exit_code, 1, "{round}");
    let file = file_of(&round, "y.txt");
    assert_eq!((&file["kind"], &file["renamed_from"]), (&json!("rename_delete"), &json!("x.txt")), "{round}");
    // other.txt conflicts too
    std::fs::write(edit_of(&round, "other.txt"), "other, upstream and mine\n").unwrap();
    let (exit_code, done) = run_in(&clone, &["update", "--continue", "--take", take]);
    assert_eq!(exit_code, 0, "{take}: {done}");
    assert_eq!(clone.path().join("y.txt").exists(), kept, "{take}");
    assert!(!clone.path().join("x.txt").exists(), "{take}");
  }
}

#[test_log::test]
fn a_rename_rename_resolves_with_takes_and_delete() {
  for (resolution, onto_kept, commit_kept) in [
    (&["--take", "onto:x.txt", "--allow-empty"][..], true, false),
    (&["--take", "commit:z.txt"][..], false, true),
    (&["--delete", "x.txt"][..], false, false),
  ] {
    let (upstream, clone) = TestRepo::upstream_and_clone(&[("x.txt", SHARED), ("other.txt", "other\n")]);
    git(&upstream, &["mv", "x.txt", "y.txt"]);
    upstream.create_commit("Rename x upstream", "y.txt", "one\nupstream\nthree\n");
    git(&clone, &["mv", "x.txt", "z.txt"]);
    clone.create_commit("(auth) Rename x locally", "z.txt", "one\nlocal\nthree\n");

    let (exit_code, round) = run_in(&clone, &["update"]);
    assert_eq!(exit_code, 1, "{round}");
    let file = file_of(&round, "y.txt");
    assert_eq!(
      (&file["kind"], &file["renamed_from"], &file["commit_path"]),
      (&json!("rename_rename"), &json!("x.txt"), &json!("z.txt")),
      "{round}"
    );
    assert_eq!(read(file["onto"].as_str().unwrap()), "one\nupstream\nthree\n");
    assert_eq!(read(file["commit"].as_str().unwrap()), "one\nlocal\nthree\n");
    assert_eq!(read(file["before"].as_str().unwrap()), SHARED);

    let mut args = vec!["update", "--continue"];
    args.extend_from_slice(resolution);
    let (exit_code, done) = run_in(&clone, &args);
    assert_eq!(exit_code, 0, "{resolution:?}: {done}");
    assert_eq!(clone.path().join("y.txt").exists(), onto_kept, "{resolution:?}: {done}");
    assert_eq!(clone.path().join("z.txt").exists(), commit_kept, "{resolution:?}: {done}");
    assert!(!clone.path().join("x.txt").exists(), "{resolution:?}: {done}");
    if onto_kept {
      assert_eq!(read(clone.path().join("y.txt").to_str().unwrap()), "one\nupstream\nthree\n");
    }
    if commit_kept {
      assert_eq!(read(clone.path().join("z.txt").to_str().unwrap()), "one\nlocal\nthree\n");
    }
    assert_eq!(worktree_status(&clone), "");
  }
}

#[test_log::test]
fn a_rename_rename_writes_the_checked_merge_to_a_third_name() {
  let (upstream, clone) = rename_rename_clone(
    "tests/snapshots/s-v1.1.txt",
    "tests/snapshots/s-v1.2.txt",
    "tests/snapshots/s-v2.1.txt",
    "one\ntwo\nthree\n",
    "one\ntwo\nTHREE\n",
    "ONE\ntwo\nthree\n",
  );
  let before = clone.head();
  let (exit_code, round) = run_in(&clone, &["update"]);
  assert_eq!(exit_code, 1, "{round}");
  let file = file_of(&round, "tests/snapshots/s-v1.2.txt");
  assert_eq!((&file["kind"], &file["markers"]), (&json!("rename_rename"), &json!(0)), "{round}");
  assert_eq!(
    read(file["edit"].as_str().unwrap()),
    "ONE\ntwo\nTHREE\n",
    "the clean merge is already the checked edit copy"
  );
  let (exit_code, missing) = run_in(&clone, &["update", "--continue"]);
  assert_error(&missing, exit_code, (2, "missing_resolution"));

  let rename_args = ["--rename-to", "tests/snapshots/s-v1.2.txt", "tests/snapshots/s-v2.2.txt"];
  let (dry_code, dry) = run_in(&clone, &["--full-ids", "update", "--continue", "--dry-run", rename_args[0], rename_args[1], rename_args[2]]);
  assert_eq!(dry_code, 0, "{dry}");
  assert_eq!(clone.head(), before, "a dry run doesn't move HEAD");
  let (_, still_open) = run_in(&clone, &["update", "--status"]);
  assert_eq!(still_open["session"]["round"], json!(1));

  let (exit_code, done) = run_in(&clone, &["--full-ids", "update", "--continue", rename_args[0], rename_args[1], rename_args[2]]);
  assert_eq!(exit_code, 0, "{done}");
  assert_eq!(
    dry["resolutions"][0]["new_id"], done["resolutions"][0]["new_id"],
    "dry and real updates write the same commit"
  );
  assert_eq!(done["resolutions"][0]["files"][0]["renamed_to"], json!("tests/snapshots/s-v2.2.txt"), "{done}");
  assert_eq!(done["verify"]["paths"], json!(["tests/snapshots/s-v2.2.txt"]), "{done}");
  assert_eq!(read(clone.path().join("tests/snapshots/s-v2.2.txt").to_str().unwrap()), "ONE\ntwo\nTHREE\n");
  for old in ["tests/snapshots/s-v1.1.txt", "tests/snapshots/s-v1.2.txt", "tests/snapshots/s-v2.1.txt"] {
    assert!(!clone.path().join(old).exists(), "{old} remains in the result");
  }
  assert_eq!(git(&clone, &["rev-parse", "HEAD~1"]), upstream.head());
  let note = git(&clone, &["notes", "--ref=refs/notes/branch-deck/resolve", "show", "HEAD"]);
  assert!(note.contains("renamed-to\ttests/snapshots/s-v1.2.txt\ttests/snapshots/s-v2.2.txt"), "{note}");
  assert_eq!(worktree_status(&clone), "");
}

#[test_log::test]
fn an_overlapping_rename_rename_edit_checks_markers_before_writing_the_new_name() {
  let (upstream, clone) = rename_rename_clone("x.txt", "y.txt", "z.txt", SHARED, "one\nupstream\nthree\n", "one\nlocal\nthree\n");
  let (exit_code, round) = run_in(&clone, &["update"]);
  assert_eq!(exit_code, 1, "{round}");
  let file = file_of(&round, "y.txt");
  assert_eq!(file["markers"], json!(1), "{round}");
  let edit_path = file["edit"].as_str().unwrap();
  let edit = read(edit_path);
  assert!(edit.contains(":y.txt") && edit.contains(":z.txt"), "{edit}");
  let args = ["update", "--continue", "--rename-to", "y.txt", "result.txt"];
  let (exit_code, output) = run_in(&clone, &args);
  assert_error(&output, exit_code, (2, "unresolved_markers"));
  std::fs::write(edit_path, "one\nupstream and local\nthree\n").unwrap();
  let (exit_code, done) = run_in(&clone, &args);
  assert_eq!(exit_code, 0, "{done}");
  assert_eq!(read(clone.path().join("result.txt").to_str().unwrap()), "one\nupstream and local\nthree\n");
  assert_eq!(git(&clone, &["rev-parse", "HEAD~1"]), upstream.head());
}

#[test_log::test]
fn three_rename_rename_files_can_be_written_to_three_new_names() {
  let files = [("one.txt", "one\ntwo\nthree\n"), ("two.txt", "four\nfive\nsix\n"), ("three.txt", "seven\neight\nnine\n")];
  let (upstream, clone) = TestRepo::upstream_and_clone(&[files[0], files[1], files[2], ("other.txt", "other\n")]);
  for (base, onto, _) in [
    ("one.txt", "one-up.txt", "one-result.txt"),
    ("two.txt", "two-up.txt", "two-result.txt"),
    ("three.txt", "three-up.txt", "three-result.txt"),
  ] {
    git(&upstream, &["mv", base, onto]);
  }
  upstream.create_commit("Rename three files upstream", "one-up.txt", "one\ntwo\nTHREE\n");
  for (base, _, commit) in [
    ("one.txt", "one-up.txt", "one-local.txt"),
    ("two.txt", "two-up.txt", "two-local.txt"),
    ("three.txt", "three-up.txt", "three-local.txt"),
  ] {
    git(&clone, &["mv", base, commit]);
  }
  clone.create_commit("(auth) Rename three files locally", "one-local.txt", "ONE\ntwo\nthree\n");

  let (exit_code, round) = run_in(&clone, &["update"]);
  assert_eq!(exit_code, 1, "{round}");
  assert_eq!(round["session"]["files"].as_array().unwrap().len(), 3, "{round}");
  let args = [
    "update",
    "--continue",
    "--rename-to",
    "one-up.txt",
    "one-result.txt",
    "--rename-to",
    "two-up.txt",
    "two-result.txt",
    "--rename-to",
    "three-up.txt",
    "three-result.txt",
  ];
  let (exit_code, done) = run_in(&clone, &args);
  assert_eq!(exit_code, 0, "{done}");
  for (path, expected) in [
    ("one-result.txt", "ONE\ntwo\nTHREE\n"),
    ("two-result.txt", "four\nfive\nsix\n"),
    ("three-result.txt", "seven\neight\nnine\n"),
  ] {
    assert_eq!(read(clone.path().join(path).to_str().unwrap()), expected);
  }
  assert_eq!(done["verify"]["paths"].as_array().unwrap().len(), 3, "{done}");
  assert_eq!(git(&clone, &["rev-parse", "HEAD~1"]), upstream.head());
}

#[test_log::test]
fn rename_to_rejects_non_rename_files_invalid_names_collisions_and_multiple_resolutions() {
  let (_upstream, clone) = conflicting_clone();
  let (exit_code, round) = run_in(&clone, &["update"]);
  assert_eq!(exit_code, 1, "{round}");
  for new_path in ["../bad.txt", ".git/config", "other.txt"] {
    let args = ["update", "--continue", "--rename-to", "shared.txt", new_path];
    let (exit_code, output) = run_in(&clone, &args);
    assert_error(&output, exit_code, (2, "invalid_arguments"));
  }
  let (_upstream, clone) = rename_rename_clone("x.txt", "y.txt", "z.txt", SHARED, "one\ntheirs\nthree\n", "one\nmine\nthree\n");
  let (exit_code, round) = run_in(&clone, &["update"]);
  assert_eq!(exit_code, 1, "{round}");
  for new_path in ["../bad.txt", ".git/config", "other.txt"] {
    let args = ["update", "--continue", "--rename-to", "x.txt", new_path];
    let (exit_code, output) = run_in(&clone, &args);
    assert_error(&output, exit_code, (2, "invalid_arguments"));
  }
  for other_resolution in [&["--take", "onto:x.txt"][..], &["--delete", "x.txt"][..]] {
    let mut args = vec!["update", "--continue", "--rename-to", "x.txt", "result.txt"];
    args.extend_from_slice(other_resolution);
    let (exit_code, output) = run_in(&clone, &args);
    assert_error(&output, exit_code, (2, "invalid_arguments"));
    assert!(output["error"]["message"].as_str().unwrap().contains("more than one resolution"), "{output}");
  }

  let (upstream, clone) = TestRepo::upstream_and_clone(&[("x.txt", SHARED), ("a.txt", "four\nfive\nsix\n"), ("other.txt", "other\n")]);
  git(&upstream, &["mv", "x.txt", "y.txt"]);
  git(&upstream, &["mv", "a.txt", "b.txt"]);
  upstream.create_commit("Rename two files upstream", "y.txt", "one\ntheirs\nthree\n");
  git(&clone, &["mv", "x.txt", "z.txt"]);
  git(&clone, &["mv", "a.txt", "c.txt"]);
  clone.create_commit("(auth) Rename two files locally", "z.txt", "one\nmine\nthree\n");
  let (exit_code, round) = run_in(&clone, &["update"]);
  assert_eq!(exit_code, 1, "{round}");
  let args = ["update", "--continue", "--rename-to", "x.txt", "b.txt"];
  let (exit_code, output) = run_in(&clone, &args);
  assert_error(&output, exit_code, (2, "invalid_arguments"));
  let (_, still_open) = run_in(&clone, &["update", "--status"]);
  assert_eq!(still_open["session"]["round"], json!(1));
}

#[test_log::test]
fn rename_to_accepts_either_new_side_name() {
  for (path, exists, deleted) in [("y.txt", true, "z.txt"), ("z.txt", true, "y.txt")] {
    let (_upstream, clone) = rename_rename_clone("x.txt", "y.txt", "z.txt", SHARED, "one\ntheirs\nthree\n", "one\nmine\nthree\n");
    let (exit_code, round) = run_in(&clone, &["update"]);
    assert_eq!(exit_code, 1, "{round}");
    std::fs::write(edit_of(&round, "y.txt"), "one\ntheirs and mine\nthree\n").unwrap();
    let args = ["update", "--continue", "--rename-to", "x.txt", path];
    let (exit_code, done) = run_in(&clone, &args);
    assert_eq!(exit_code, 0, "{done}");
    assert_eq!(clone.path().join(path).exists(), exists, "{done}");
    assert!(!clone.path().join(deleted).exists(), "{done}");
  }
}

/// Every refusal names the round's commit, and says the round and the copies are as they were
#[test_log::test]
fn a_refusal_names_the_commit_and_keeps_the_round() {
  let (_upstream, clone) = conflicting_clone();
  let (_, round) = run_in(&clone, &["update"]);
  let commit = round["session"]["commit"]["commit"].as_str().unwrap().to_string();
  std::fs::write(edit_of(&round, "shared.txt"), "ONE\ntheirs mine\nthree\n").unwrap();
  let (exit_code, output) = run_in(&clone, &["update", "--continue"]);
  assert_error(&output, exit_code, (2, "resolution_outside_conflict"));
  let message = output["error"]["message"].as_str().unwrap();
  assert!(message.starts_with(&format!("Round 1, commit {commit} (auth) Change line 2:")), "{message}");
  assert!(message.contains("Nothing changed: round 1 stays open, and the edit copies keep your edits"), "{message}");
  assert_eq!(output["error"]["commits"], json!([commit]));
  // the status says the copy holds the agent's edit
  let (_, status) = run_in(&clone, &["update", "--status"]);
  assert_eq!(
    (&status["session"]["round"], &status["session"]["files"][0]["edited"]),
    (&json!(1), &json!(true)),
    "{status}"
  );
  assert_eq!(read(&edit_of(&round, "shared.txt")), "ONE\ntheirs mine\nthree\n");
}

/// Synthetic cases shaped by a field run: a `Date:` line both sides changed, a deleted test whose upstream edit belongs
/// in another file now, and the same line added on both sides
#[test_log::test]
fn field_shaped_conflicts_resolve_as_the_hints_say() {
  // a spec whose `Date:` line both sides changed: a content round, resolved by an edit
  let spec = "# Spec\n\nStatus: Draft\nDate: 2026-01-01\n\nText.\n";
  let (upstream, clone) = TestRepo::upstream_and_clone(&[("spec.md", spec)]);
  clone.create_commit("(spec) Update the spec", "spec.md", &spec.replace("2026-01-01", "2026-03-01"));
  upstream.create_commit("Update the spec upstream", "spec.md", &spec.replace("2026-01-01", "2026-02-01"));
  let (exit_code, round) = run_in(&clone, &["update"]);
  assert_eq!(exit_code, 1, "{round}");
  assert_eq!(file_of(&round, "spec.md")["kind"], json!("content"), "{round}");
  std::fs::write(edit_of(&round, "spec.md"), spec.replace("2026-01-01", "2026-03-01")).unwrap();
  let (exit_code, done) = run_in(&clone, &["update", "--continue"]);
  assert_eq!(exit_code, 0, "{done}");
  assert_eq!(done["resolutions"][0]["files"][0]["dropped_upstream_lines"], json!(["Date: 2026-02-01"]), "{done}");

  // the commit deletes a test that the upstream edited; the edit belongs in the new test of the commit
  let (upstream, clone) = TestRepo::upstream_and_clone(&[("old_test.txt", "test one\ntest two\n")]);
  git(&clone, &["rm", "-q", "old_test.txt"]);
  // rewritten, so no rename is found: a rename would carry the upstream edit into the new file by itself
  clone.create_commit("(tests) Move the tests", "new_test.txt", "fn tests() {\n  check(1);\n  check(2);\n}\n");
  upstream.create_commit("Fix test two", "old_test.txt", "test one\ntest two, fixed\n");
  let (exit_code, round) = run_in(&clone, &["update"]);
  assert_eq!(exit_code, 1, "{round}");
  let hint = file_of(&round, "old_test.txt")["hint"].as_str().unwrap().to_string();
  assert!(hint.contains("--take commit:old_test.txt") && hint.contains("`fixup!` commit after the update"), "{hint}");
  let (exit_code, done) = run_in(&clone, &["update", "--continue", "--take", "commit:old_test.txt"]);
  assert_eq!(exit_code, 0, "{done}");
  assert_eq!(done["resolutions"][0]["files"][0]["dropped_upstream_lines"], json!(["test two, fixed"]), "{done}");
  assert!(!clone.path().join("old_test.txt").exists());

  // the same line added on both sides merges cleanly: no round, no block of identical sides
  let build = "deps = [\n  \"a\",\n  \"c\",\n]\n";
  let added = build.replace("  \"c\",", "  \"b\",\n  \"c\",");
  let (upstream, clone) = TestRepo::upstream_and_clone(&[("BUILD", build)]);
  clone.create_commit("(build) Add b", "BUILD", &added);
  upstream.commits_on(
    "refs/heads/master",
    &one_file_each([("Add b upstream", "BUILD", &added), ("Add d upstream", "d.txt", "d\n")]),
  );
  let (exit_code, done) = run_in(&clone, &["update"]);
  assert_eq!((exit_code, &done["state"]), (0, &json!("rebase")), "{done}");
}

/// A clone whose `(auth)` commit changes the first word of line 2 and an upstream that changes its last word: git
/// conflicts, the words resolve
fn words_clone() -> (TestRepo, TestRepo) {
  let (upstream, clone) = TestRepo::upstream_and_clone(&[("shared.txt", "one\nalpha beta gamma\nthree\n"), ("other.txt", "other\n")]);
  clone.create_commit("(auth) Change alpha", "shared.txt", "one\nALPHA beta gamma\nthree\n");
  upstream.create_commit("Change gamma upstream", "shared.txt", "one\nalpha beta GAMMA\nthree\n");
  (upstream, clone)
}

#[test_log::test]
fn an_update_whose_conflict_resolves_by_words_applies_and_names_the_commit() {
  let (upstream, clone) = words_clone();
  let local = clone.head();
  git(&clone, &["fetch", "-q"]);
  let (exit_code, preview) = run_in(&clone, &["--full-ids", "update", "--dry-run"]);
  assert_eq!((exit_code, &preview["state"]), (0, &json!("rebase")), "{preview}");
  assert_eq!(
    preview["resolved"],
    json!([{ "commit": local, "conflicts": 1, "file_count": 1, "files": [{ "path": "shared.txt", "conflicts": 1 }] }])
  );

  let (exit_code, done) = run_in(&clone, &["--full-ids", "update"]);
  assert_eq!((exit_code, &done["state"]), (0, &json!("rebase")), "{done}");
  let new_id = clone.head();
  assert_eq!(
    done["resolved"],
    json!([{ "commit": local, "new_id": new_id, "conflicts": 1, "file_count": 1, "files": [{ "path": "shared.txt", "conflicts": 1 }] }])
  );
  assert_eq!(done.get("session"), None, "{done}");
  assert_eq!(done["verify"], json!({ "paths": ["shared.txt"] }), "nobody saw the merge of the words: {done}");
  assert_eq!(git(&clone, &["rev-parse", "HEAD~1"]), upstream.head());
  assert_eq!(read(clone.path().join("shared.txt").to_str().unwrap()), "one\nALPHA beta GAMMA\nthree\n");
  assert!(git(&clone, &["notes", "--ref=refs/notes/branch-deck/resolve", "show", "HEAD"]).contains("words\tshared.txt"));
}

#[test_log::test]
fn a_round_that_resolves_by_words_is_named_in_the_next_round_the_status_and_the_finish() {
  let (upstream, clone) = words_clone();
  let words = clone.head();
  // a second commit with a conflict that the words leave
  clone.create_commit("(auth) Change other", "other.txt", "mine\n");
  upstream.create_commit("Change other upstream", "other.txt", "theirs\n");

  let (exit_code, round) = run_in(&clone, &["--full-ids", "update"]);
  assert_eq!((exit_code, &round["session"]["round"], &round["session"]["replayed"]), (1, &json!(2), &json!(1)), "{round}");
  assert_eq!(round["session"]["commit"]["subject"], json!("(auth) Change other"));
  let resolved = &round["session"]["resolved"];
  assert_eq!(
    (&resolved[0]["round"], &resolved[0]["commit"], &resolved[0]["conflicts"]),
    (&json!(1), &json!(words), &json!(1)),
    "{round}"
  );

  let (_, status) = run_in(&clone, &["--full-ids", "update", "--status"]);
  assert_eq!(status["session"]["resolved"], *resolved, "{status}");
  let first = &status["session"]["resolutions"][0];
  assert_eq!((&first["round"], &first["words"]), (&json!(1), &json!(1)), "{status}");
  assert_eq!(first["files"][0], json!({ "path": "shared.txt", "how": "words", "conflicts": 1 }));

  std::fs::write(edit_of(&round, "other.txt"), "theirs mine\n").unwrap();
  let (exit_code, done) = run_in(&clone, &["--full-ids", "update", "--continue", "--round", "2"]);
  assert_eq!((exit_code, done["resolutions"].as_array().map(Vec::len)), (0, Some(2)), "{done}");
  assert_eq!(done["resolved"][0]["round"], json!(1), "{done}");
  assert_eq!(done["resolutions"][1]["words"], Value::Null, "{done}");
  assert_eq!(read(clone.path().join("shared.txt").to_str().unwrap()), "one\nALPHA beta GAMMA\nthree\n");
}

const PLANS_HEADER: &str = "# Generated by `plans-tool` - do not edit.\n";

/// A table at `path` (after `header`) that the clone's commit and the upstream both change: the commit renames
/// `_PLAN_OLD`, also in its input `plans.yaml`, and the upstream adds an entry of `_PLAN_OLD` with a new product. git
/// conflicts on the table, and its words resolve it into a table that refers to a name that is gone
fn plans_clone(path: &str, header: &str) -> (TestRepo, TestRepo) {
  plans_clone_with(path, header, &[])
}

/// `plans_clone` with `more` files in the first commit, as the `.gitattributes` that marks the table generated
fn plans_clone_with(path: &str, header: &str, more: &[(&str, &str)]) -> (TestRepo, TestRepo) {
  let table = |name: &str, entries: &str| format!("{header}{name} = [\"a\"]\n\nPLANS = {{\n{entries}}}\n");
  let first = table("_PLAN_OLD", "    \"one\": _PLAN_OLD,\n");
  let mut files = vec![(path, first.as_str()), ("plans.yaml", "old: [a]\none: old\n")];
  files.extend_from_slice(more);
  let (upstream, clone) = TestRepo::upstream_and_clone(&files);
  clone.create_commit_with_files(
    "(plans) Rename the old plan",
    &[(path, &table("_PLAN_NEW", "    \"one\": _PLAN_NEW,\n")), ("plans.yaml", "new: [a]\none: new\n")],
  );
  upstream.create_commit_with_files(
    "Add plan two upstream",
    &[
      (path, &table("_PLAN_OLD", "    \"one\": _PLAN_OLD,\n    \"two\": _PLAN_OLD,\n")),
      ("products.yaml", "two: old\n"),
    ],
  );
  (upstream, clone)
}

fn plans_generated_by() -> Value {
  json!({ "kind": "header", "line": "Generated by `plans-tool` - do not edit." })
}

/// The finish of an update in `done`, which names the table `plans.bzl` to generate again
fn assert_regenerates_plans(done: &Value, exit_code: i32) {
  assert_eq!((exit_code, &done["state"]), (0, &json!("rebase")), "{done}");
  assert_eq!(
    done["verify"]["regenerate"],
    json!([{ "path": "plans.bzl", "generated_by": plans_generated_by() }]),
    "{done}"
  );
}

/// A generated file is never resolved by words: its conflict opens a round whose file says why it is generated and how
/// to resolve it (a side, then the generator), and the finish names it in `verify.regenerate`. The same conflict in a
/// file a person writes still resolves by words
#[test_log::test]
fn a_generated_file_whose_conflict_its_words_resolve_opens_a_round_and_the_finish_names_it_to_regenerate() {
  let (_upstream, clone) = plans_clone("plans.txt", "");
  let (exit_code, done) = run_in(&clone, &["update"]);
  assert_eq!((exit_code, &done["state"], done.get("session")), (0, &json!("rebase"), None), "{done}");
  assert_eq!(done["resolved"][0]["files"], json!([{ "path": "plans.txt", "conflicts": 1 }]), "{done}");

  let (_upstream, clone) = plans_clone("plans.bzl", PLANS_HEADER);
  let (exit_code, round) = run_in(&clone, &["update"]);
  assert_eq!((exit_code, &round["state"], &round["session"]["round"]), (1, &json!("conflict"), &json!(1)), "{round}");
  assert_eq!(round["session"].get("resolved"), None, "no round resolved itself by words: {round}");
  let file = file_of(&round, "plans.bzl");
  assert_eq!((&file["kind"], &file["generated_by"]), (&json!("content"), &plans_generated_by()), "{round}");
  let hint = file["hint"].as_str().unwrap();
  assert!(
    hint.starts_with("plans.bzl is generated (its header \"Generated by `plans-tool` - do not edit.\"): only its generator merges it"),
    "{hint}"
  );
  assert!(hint.contains("--take onto:plans.bzl or --take commit:plans.bzl"), "{hint}");
  assert!(hint.contains("`fixup! (plans) Rename the old plan`"), "{hint}");
  let (_, status) = run_in(&clone, &["update", "--status"]);
  assert_eq!(file_of(&status, "plans.bzl")["generated_by"], plans_generated_by(), "the session keeps it: {status}");

  let (exit_code, done) = run_in(&clone, &["update", "--continue", "--round", "1", "--take", "onto:plans.bzl"]);
  assert_eq!((exit_code, &done["state"]), (0, &json!("rebase")), "{done}");
  assert_eq!(
    done["verify"],
    json!({ "paths": [], "regenerate": [{ "path": "plans.bzl", "generated_by": plans_generated_by() }] }),
    "the file of `onto` lacks the rename of the commit: {done}"
  );
  assert_eq!(read(clone.path().join("plans.yaml").to_str().unwrap()), "new: [a]\none: new\n");
}

/// A round of a file that only its attributes mark generated (`linguist-generated`, no header) names it so
#[test_log::test]
fn a_round_names_a_file_that_its_attributes_mark_generated() {
  let (_upstream, clone) = plans_clone_with("gen/plans.bzl", "", &[(".gitattributes", "gen/** linguist-generated\n")]);
  let (exit_code, round) = run_in(&clone, &["update"]);
  assert_eq!((exit_code, &round["state"]), (1, &json!("conflict")), "{round}");
  let file = file_of(&round, "gen/plans.bzl");
  assert_eq!(file["generated_by"], json!({ "kind": "attribute" }), "{round}");
  assert!(file["hint"].as_str().unwrap().starts_with("gen/plans.bzl is generated (its git attributes"), "{round}");
}

/// A generated file that the commit changes and the upstream deletes: its round takes the commit's file, and the finish
/// names it to generate again, as its hint said
#[test_log::test]
fn a_generated_file_the_upstream_deletes_and_the_round_keeps_is_named_to_regenerate() {
  let plans = |entries: &str| format!("{PLANS_HEADER}PLANS = {{{entries}}}\n");
  let (upstream, clone) = TestRepo::upstream_and_clone(&[("plans.bzl", &plans("")), ("other.txt", "other\n")]);
  clone.create_commit("(plans) Add plan one", "plans.bzl", &plans("\"one\": 1"));
  git(&upstream, &["rm", "-q", "plans.bzl"]);
  upstream.create_commit("Drop the plans upstream", "other.txt", "other, upstream\n");

  let (exit_code, round) = run_in(&clone, &["update"]);
  assert_eq!(exit_code, 1, "{round}");
  let file = file_of(&round, "plans.bzl");
  assert_eq!((&file["kind"], &file["generated_by"]), (&json!("modify_delete"), &plans_generated_by()), "{round}");
  let (exit_code, done) = run_in(&clone, &["update", "--continue", "--round", "1", "--take", "commit:plans.bzl"]);
  assert_regenerates_plans(&done, exit_code);
}

/// One commit changes the input of a generator, the next one only its table, which the upstream changes too: the round
/// of the table takes `onto`, which leaves its commit empty, and the user drops it. The table is the upstream's, its
/// input the local one: the finish names it to generate again, as the hint of the round said
#[test_log::test]
fn a_table_taken_from_onto_in_a_round_the_user_dropped_is_named_to_regenerate() {
  let plans = |one: &str| format!("{PLANS_HEADER}PLANS = {{\n    \"one\": {one},\n}}\n");
  let (upstream, clone) = TestRepo::upstream_and_clone(&[("plans.bzl", &plans("1")), ("plans.yaml", "one: 1\n")]);
  clone.create_commit("(plans) Change the input of plan one", "plans.yaml", "one: 2\n");
  clone.create_commit("(plans) Generate the table", "plans.bzl", &plans("2"));
  let table_commit = clone.head();
  upstream.create_commit("Change plan one upstream", "plans.bzl", &plans("3"));

  let (exit_code, round) = run_in(&clone, &["update"]);
  assert_eq!((exit_code, &round["session"]["commit"]["subject"]), (1, &json!("(plans) Generate the table")), "{round}");
  let (exit_code, empty) = run_in(&clone, &["update", "--continue", "--round", "1", "--take", "onto:plans.bzl"]);
  assert_error(&empty, exit_code, (2, "empty_resolution"));
  let (exit_code, done) = run_in(&clone, &["update", "--continue", "--round", "1", "--take", "onto:plans.bzl", "--drop-empty", &table_commit]);
  assert_regenerates_plans(&done, exit_code);
}

/// A local commit that the upstream has under another subject (the same patch) is dropped: a generated file it changed,
/// which the upstream changed again, is the upstream's in the new HEAD, and nothing is named to generate again for a
/// commit that is gone
#[test_log::test]
fn a_generated_file_of_a_commit_dropped_as_landed_is_not_named_to_regenerate() {
  let plans = |one: &str, two: &str| format!("{PLANS_HEADER}ONE = {one}\n\n\n\nTWO = {two}\n");
  let (upstream, clone) = TestRepo::upstream_and_clone(&[("plans.bzl", &plans("1", "2")), ("other.txt", "other\n")]);
  clone.create_commit("(plans) Change plan one", "plans.bzl", &plans("10", "2"));
  clone.create_commit("(other) Change other", "other.txt", "other, local\n");
  upstream.create_commit("Change the first plan", "plans.bzl", &plans("10", "2"));
  upstream.create_commit("Change the second plan", "plans.bzl", &plans("10", "20"));

  let (exit_code, done) = run_in(&clone, &["update"]);
  assert_eq!((exit_code, &done["state"]), (0, &json!("rebase")), "{done}");
  assert_eq!(done["dropped"][0]["proof"], json!("patch_id"), "{done}");
  assert_eq!(done.get("verify"), None, "{done}");
}

/// A generated file that both sides changed is named to generate again also when git merges it without a conflict; one
/// that the upstream alone changed is the output of its generator as it is
#[test_log::test]
fn an_update_without_a_conflict_names_the_generated_files_both_sides_changed() {
  let plans = |first: &str, last: &str| format!("{PLANS_HEADER}{first}\nb\nc\nd\ne\n{last}\n");
  let (upstream, clone) = TestRepo::upstream_and_clone(&[("plans.bzl", &plans("a", "f")), ("Cargo.lock", "lock\n"), ("other.txt", "other\n")]);
  clone.create_commit("(plans) Change the first plan", "plans.bzl", &plans("A", "f"));
  upstream.create_commit_with_files("Change the last plan upstream", &[("plans.bzl", &plans("a", "F")), ("Cargo.lock", "lock, upstream\n")]);

  let (exit_code, done) = run_in(&clone, &["update"]);
  assert_eq!((exit_code, &done["state"], done.get("resolved")), (0, &json!("rebase"), None), "{done}");
  assert_eq!(read(clone.path().join("plans.bzl").to_str().unwrap()), plans("A", "F"));
  assert_eq!(
    done["verify"],
    json!({ "paths": [], "regenerate": [{ "path": "plans.bzl", "generated_by": plans_generated_by() }] }),
    "{done}"
  );
}

/// `brd update` of `clone` (its round on `shared.txt`), the copy resolved, then `brd update --continue` under the git that
/// logs the state of the lock: the wrapper, the exit code and the output of the continue
#[cfg(unix)]
fn continue_logged(clone: &TestRepo) -> (bd_cli::fixture_test::LockSpanGit, i32, Value) {
  let (_, round) = run_in(clone, &["update"]);
  std::fs::write(edit_of(&round, "shared.txt"), "one\ntheirs mine\nthree\n").unwrap();
  let wrapped = bd_cli::fixture_test::LockSpanGit::new(clone, "");
  let (exit_code, done) = wrapped.run(&["update", "--continue"]);
  (wrapped, exit_code, done)
}

/// The finish of a session releases the repository lock once the branch, the files and the session refs moved: what
/// the update landed is a report, read and written (landed.json) without the lock, as on the clean path of an update
#[cfg(unix)]
#[test_log::test]
fn the_landed_report_of_a_finished_session_runs_after_the_lock() {
  let (upstream, clone) = conflicting_clone();
  let (wrapped, exit_code, done) = continue_logged(&clone);
  assert_eq!((exit_code, &done["replayed"]), (0, &json!(1)), "{done}");
  assert_eq!(git(&clone, &["rev-parse", "HEAD~1"]), upstream.head());
  let commands = wrapped.commands();
  let finished = commands
    .iter()
    .position(|(_, args)| args.contains(" update-ref -m branch-deck: resolve session finished "))
    .unwrap_or_else(|| panic!("the finish moves the session refs: {commands:#?}"));
  assert!(commands[finished].0, "the finish under the lock: {commands:#?}");
  let report = &commands[finished + 1..];
  // the landed candidates of the report: its commits by their author in the upstream range (`find_landed`)
  assert!(
    report.iter().any(|(_, args)| args.contains(" --fixed-strings --author=")),
    "the landed report: {commands:#?}"
  );
  assert!(report.iter().all(|(locked, _)| !*locked), "nothing after the finish under the lock: {commands:#?}");
}

/// The subcommands of the last run of `wrapped` under the repository lock, sorted, each once
#[cfg(unix)]
fn under_the_lock(wrapped: &bd_cli::fixture_test::LockSpanGit) -> Vec<String> {
  let mut under: Vec<String> = wrapped.under_lock().iter().map(|args| bd_cli::fixture_test::subcommand(args).to_string()).collect();
  under.sort_unstable();
  under.dedup();
  under
}

/// What `brd update --continue` runs under the repository lock: the session CAS, the written state commit, the finish
/// (its exact check, the move of the branch and the files, the session refs); replay reads and preparation run before it.
/// Only the landed report runs after it. The lock span of the final move
/// (docs/design/git-operations.md, "Lock spans")
#[cfg(unix)]
#[test_log::test]
fn a_continue_of_a_resolve_session_holds_the_lock_for_its_round_and_its_finish() {
  let (upstream, clone) = conflicting_clone();
  // a commit above the conflict: the continue replays it
  clone.create_commit("(auth) Add more", "more.txt", "more\n");
  let (wrapped, exit_code, done) = continue_logged(&clone);
  assert_eq!(exit_code, 0, "{done}");
  assert_eq!(git(&clone, &["rev-parse", "HEAD~2"]), upstream.head());
  let round_and_finish = ["fast-import", "read-tree", "rev-parse", "symbolic-ref", "update-index", "update-ref"];
  assert_eq!(under_the_lock(&wrapped), round_and_finish, "{:#?}", wrapped.commands());
  let replays = wrapped.locked_runs("replay");
  assert!(
    !replays.is_empty() && replays.iter().all(|locked| !*locked),
    "the replay prepared before the lock: {:#?}",
    wrapped.commands()
  );
}

/// `brd update --abort` holds the repository lock for the read of the session and its delete: the compare-and-swap of
/// the session ref and the sweep of stale temporary refs (docs/design/git-operations.md, "Lock spans")
#[cfg(unix)]
#[test_log::test]
fn an_abort_of_a_resolve_session_locks_only_the_read_of_the_session_and_its_delete() {
  let (_upstream, clone) = conflicting_clone();
  let head = clone.head();
  let (_, round) = run_in(&clone, &["update"]);
  assert!(round["session"].is_object(), "{round}");
  let wrapped = bd_cli::fixture_test::LockSpanGit::new(&clone, "");
  let (exit_code, aborted) = wrapped.run(&["update", "--abort"]);
  assert_eq!(exit_code, 0, "{aborted}");
  assert_eq!(clone.head(), head);
  assert_eq!(under_the_lock(&wrapped), ["cat-file", "for-each-ref", "update-ref"], "{:#?}", wrapped.commands());
}

/// The file of `TestRepo::upstream_and_clone_losing_bindings` after the replay: the local commit's removals and the
/// upstream's `start`, which uses what they removed
fn launch_at_the_tip() -> String {
  launch_without_old_path().replace("  fun more() = name\n", &format!("{LAUNCH_START}  fun more() = name\n"))
}

/// `content` with the import of `rethrow` and the property `backend` back
fn with_the_bindings(content: &str) -> String {
  content
    .replace("import b.keep\n", "import b.keep\nimport b.rethrow\n")
    .replace("  private val name: String,\n", "  private val name: String,\n  private val backend: () -> Int,\n")
}

/// The incident of robot 1137287182 in `brd update`: the clean replay loses a private property and an import whose new
/// uses the upstream added, so a lost-bindings round opens with every commit replayed. Its copy is the file at the tip,
/// without markers; an edit that binds nothing is refused as `lost_binding` and keeps the round; the edit that binds both
/// again becomes one new commit `fixup! <subject>` by the committer on top of the replayed commit, and `next` folds it
#[test_log::test]
fn a_clean_replay_that_loses_bindings_opens_a_lost_bindings_round_whose_fixup_finishes_the_update() {
  let (upstream, clone) = TestRepo::upstream_and_clone_losing_bindings(false);
  let head = clone.head();

  let (exit_code, round) = run_in(&clone, &["--full-ids", "update"]);
  assert_eq!(exit_code, 1, "{round}");
  let session = &round["session"];
  assert_eq!(
    (&round["state"], &session["round"], &session["round_kind"], &session["replayed"], &session["total"]),
    (&json!("conflict"), &json!(1), &json!("lost_bindings"), &json!(1), &json!(1)),
    "{round}"
  );
  assert_eq!(
    session["lost_bindings"],
    json!([
      { "file": "src/Launch.kt", "name": "backend", "binding": "declaration", "binding_line": 8, "use_line": 11, "commit": head },
      { "file": "src/Launch.kt", "name": "rethrow", "binding": "import", "binding_line": 4, "use_line": 12, "commit": head },
    ])
  );
  assert_eq!(session["commit"]["subject"], json!("(launch) Drop the old path"));
  let file = file_of(&round, "src/Launch.kt");
  assert_eq!(file["kind"], json!("lost_binding"));
  assert!(file["hint"].as_str().unwrap().contains("fixup! (launch) Drop the old path"), "{file}");
  let edit = edit_of(&round, "src/Launch.kt");
  assert_eq!(read(&edit), launch_at_the_tip());
  // the file before the copy: the upstream's, with what the commit removes
  assert_eq!(
    read(file["before"].as_str().unwrap()),
    with_the_bindings(&launch_at_the_tip().replace("  fun stays", "  fun old() {\n    backend()\n    rethrow()\n  }\n\n  fun stays"))
  );
  assert_eq!((clone.head(), worktree_status(&clone)), (head.clone(), String::new()));

  std::fs::write(&edit, launch_at_the_tip().replace("  fun stays", "  // the old path is gone\n  fun stays")).unwrap();
  let (exit_code, refused) = run_in(&clone, &["update", "--continue", "--round", "1"]);
  assert_error(&refused, exit_code, (4, "lost_binding"));
  assert_eq!(refused["error"]["paths"], json!(["src/Launch.kt"]), "{refused}");
  assert_eq!(clone.head(), head);

  std::fs::write(&edit, with_the_bindings(&launch_at_the_tip())).unwrap();
  let (exit_code, done) = run_in(&clone, &["--full-ids", "update", "--continue", "--round", "1"]);
  assert_eq!(exit_code, 0, "{done}");
  assert_eq!(done["state"], json!("rebase"));
  // the fixup is on top, but one local commit replayed
  assert_eq!(done["replayed"], json!(1), "{done}");
  assert_eq!(git(&clone, &["log", "-2", "--format=%s"]), "fixup! (launch) Drop the old path\n(launch) Drop the old path");
  assert_eq!(git(&clone, &["rev-parse", "HEAD~2"]), upstream.head());
  let [author, committer] = [git(&clone, &["log", "-1", "--format=%an <%ae>"]), git(&clone, &["log", "-1", "--format=%cn <%ce>"])];
  assert_eq!(author, committer, "the fixup is the committer's");
  assert_eq!(read(clone.path().join("src/Launch.kt").to_str().unwrap()), with_the_bindings(&launch_at_the_tip()));
  assert_eq!(worktree_status(&clone), "");
  let resolution = &done["resolutions"][0];
  assert_eq!((&resolution["round"], &resolution["new_id"]), (&json!(1), &json!(clone.head())), "{done}");
  assert_eq!(resolution["lost_bindings"].as_array().map(Vec::len), Some(2));
  assert_eq!(resolution["files"], json!([{ "path": "src/Launch.kt", "how": "edited" }]));
  assert_eq!(done["verify"], json!({ "paths": ["src/Launch.kt"] }));
  // the fold runs where the update ran: `-C` once
  assert_eq!(done["next"][0], json!(format!("{} fold", bd_in(&clone))), "{done}");
  assert!(git(&clone, &["notes", "--ref=refs/notes/branch-deck/resolve", "show", "HEAD"]).contains("lost-binding\tsrc/Launch.kt\tbackend"));
}

/// A session that a clean replay losing bindings opened, whose replay also left two commits of a pull request empty that
/// the baseline squashed under another key: no pairing ran after a conflict, so the finish reads the changed lines of the
/// two and names the squash for both, in `dropped` (`proof: empty`) and in `landed`
#[test_log::test]
fn a_session_finish_names_the_squash_of_its_commits_that_went_empty() {
  let (upstream, clone) = TestRepo::upstream_and_clone_losing_bindings(false);
  let login = clone.create_commit("(auth) Add login", "login.txt", "login\n");
  let logout = clone.create_commit("(auth) Add logout", "logout.txt", "logout\n");
  let squash = upstream.create_commit_with_files("Auth (#12)", &[("login.txt", "login\n"), ("logout.txt", "logout\n")]);
  let (exit_code, round) = run_in(&clone, &["--full-ids", "update"]);
  assert_eq!((exit_code, &round["session"]["round_kind"]), (1, &json!("lost_bindings")), "{round}");

  let (exit_code, done) = run_in(&clone, &["--full-ids", "update", "--continue", "--keep-name", "backend", "--keep-name", "rethrow"]);
  assert_eq!(exit_code, 0, "{done}");
  assert_eq!(
    done["dropped"],
    json!([
      { "commit": login, "subject": "Add login", "upstream": squash, "proof": "empty" },
      { "commit": logout, "subject": "Add logout", "upstream": squash, "proof": "empty" },
    ]),
    "{done}"
  );
  let landed: Vec<(&Value, &Value)> = done["landed"]
    .as_array()
    .unwrap()
    .iter()
    .flat_map(|branch| branch["commits"].as_array().unwrap())
    .map(|commit| (&commit["subject"], &commit["upstream"]))
    .collect();
  assert_eq!(landed, [(&json!("Add login"), &json!(squash)), (&json!("Add logout"), &json!(squash))], "{done}");
}

/// `brd update --dry-run` reads the lost bindings of its replay as the update does: a conflict (exit 1) that names
/// each, nothing written
#[test_log::test]
fn a_dry_run_names_the_lost_bindings_of_the_replay() {
  let (_upstream, clone) = TestRepo::upstream_and_clone_losing_bindings(false);
  git(&clone, &["fetch", "--quiet", "origin"]);
  let head = clone.head();
  let (exit_code, output) = run_in(&clone, &["update", "--dry-run"]);
  assert_eq!((exit_code, &output["state"]), (1, &json!("conflict")), "{output}");
  let names: Vec<&Value> = output["conflict"]["lost_bindings"].as_array().unwrap().iter().map(|lost| &lost["name"]).collect();
  assert_eq!(names, [&json!("backend"), &json!("rethrow")]);
  assert_eq!(output["conflict"]["files"], json!(["src/Launch.kt"]));
  assert_eq!((clone.head(), git(&clone, &["for-each-ref", "refs/branch-deck/"])), (head, String::new()));
}

/// The incident as it happened: the replay conflicts on a block of the commit while its other hunks drop the import and
/// the property cleanly; the agent resolves the block, and the finish finds the bindings that the copy of the resolved
/// commit lost, so a lost-bindings round of the same commit opens after the round of git
#[test_log::test]
fn a_conflict_round_whose_clean_hunks_drop_the_bindings_is_followed_by_a_lost_bindings_round() {
  let (_upstream, clone) = TestRepo::upstream_and_clone_losing_bindings(true);
  let (exit_code, round) = run_in(&clone, &["update"]);
  assert_eq!(exit_code, 1, "{round}");
  assert_eq!(
    (&round["session"]["round_kind"], &file_of(&round, "src/Launch.kt")["kind"]),
    (&json!("conflict"), &json!("content"))
  );

  // the block resolved as the agent of the incident did: the upstream's side with the commit's change of `more`
  let edit = edit_of(&round, "src/Launch.kt");
  let merged = read(&edit);
  let start = merged.find("<<<<<<<").unwrap();
  let end = merged[start..].find(">>>>>>>").map(|at| start + at).unwrap();
  let end = end + merged[end..].find('\n').unwrap() + 1;
  let onto: String = merged[start..end]
    .lines()
    .skip(1)
    .take_while(|line| !line.starts_with("|||||||"))
    .flat_map(|line| [line, "\n"])
    .collect();
  let resolved = format!("{}{}{}", &merged[..start], onto.replace("name + \"!\"", "name.trim() + \"!\""), &merged[end..]);
  assert!(resolved.contains("  fun start() {\n    backend()\n    rethrow()\n  }\n"), "{resolved}");
  std::fs::write(&edit, &resolved).unwrap();
  let (exit_code, second) = run_in(&clone, &["update", "--continue", "--round", "1"]);
  assert_eq!(exit_code, 1, "{second}");
  let session = &second["session"];
  assert_eq!(
    (&session["round"], &session["round_kind"], &session["replayed"]),
    (&json!(2), &json!("lost_bindings"), &json!(1)),
    "{second}"
  );
  let names: Vec<&Value> = session["lost_bindings"].as_array().unwrap().iter().map(|lost| &lost["name"]).collect();
  assert_eq!(names, [&json!("backend"), &json!("rethrow")]);

  let edit = edit_of(&second, "src/Launch.kt");
  assert_eq!(read(&edit), resolved);
  std::fs::write(&edit, with_the_bindings(&resolved)).unwrap();
  let (exit_code, done) = run_in(&clone, &["update", "--continue", "--round", "2"]);
  assert_eq!(exit_code, 0, "{done}");
  assert_eq!(git(&clone, &["log", "-2", "--format=%s"]), "fixup! (launch) Drop the old path\n(launch) Drop the old path");
  assert_eq!(read(clone.path().join("src/Launch.kt").to_str().unwrap()), with_the_bindings(&resolved));
}

/// `--keep-name` accepts a lost name unbound on the user's word: a name of the round only; with every name kept and no
/// copy edited, the round writes no commit, the update applies as replayed, and `verify.kept_names` names each name
/// for the build. No later finish names a kept name again
#[test_log::test]
fn keep_name_keeps_a_name_unbound_on_the_users_word() {
  let (_upstream, clone) = TestRepo::upstream_and_clone_losing_bindings(false);
  let (exit_code, round) = run_in(&clone, &["update"]);
  assert_eq!((exit_code, &round["session"]["round_kind"]), (1, &json!("lost_bindings")), "{round}");

  let (exit_code, refused) = run_in(&clone, &["update", "--continue", "--keep-name", "other"]);
  assert_error(&refused, exit_code, (2, "invalid_arguments"));
  let (exit_code, refused) = run_in(&clone, &["update", "--continue", "--keep-name", "backend"]);
  assert_error(&refused, exit_code, (4, "lost_binding"));
  assert!(refused["error"]["message"].as_str().unwrap().contains("rethrow"), "{refused}");

  let (exit_code, done) = run_in(&clone, &["update", "--continue", "--keep-name", "backend", "--keep-name", "rethrow"]);
  assert_eq!(exit_code, 0, "{done}");
  assert_eq!(git(&clone, &["log", "-1", "--format=%s"]), "(launch) Drop the old path");
  assert_eq!(read(clone.path().join("src/Launch.kt").to_str().unwrap()), launch_at_the_tip());
  assert_eq!(done["resolutions"][0]["kept_names"], json!(["backend", "rethrow"]));
  assert_eq!(done["resolutions"][0]["new_id"], json!(null));
  assert_eq!(
    done["verify"]["kept_names"],
    json!([{ "file": "src/Launch.kt", "name": "backend", "line": 11 }, { "file": "src/Launch.kt", "name": "rethrow", "line": 12 }])
  );
  assert_eq!(done.get("next"), None, "nothing to fold: {done}");
}

/// branch-deck#265 while another commit conflicts: a commit and its fixup that GitHub squashed under another identity
/// are a candidate of the squash by their changed lines. Its round names the squash (`landed_as`), and `--landed` drops
/// the commit at once, since the upstream has the change of the two as it is; the fixup's replay is empty, and the
/// conflicting commit's round names no squash. Both landed as the squash
#[test_log::test]
fn a_commit_squashed_upstream_with_its_fixup_drops_as_landed_in_its_round_while_another_commit_conflicts() {
  let (upstream, clone) = TestRepo::upstream_and_clone(&[("shared.txt", SHARED), ("f.txt", "a\nb\nc\n")]);
  commit_at(&clone, "(feature) feat: change b", &[("f.txt", "a\nB1\nc\n")]);
  let commit = clone.head();
  commit_at(&clone, "(feature) fixup! feat: change b", &[("f.txt", "a\nB2\nc\n")]);
  let fixup = clone.head();
  commit_at(&clone, "(ui) Change line 2", &[("shared.txt", "one\nmine\nthree\n")]);
  let squash = upstream.create_commit("feat: change b (#1)", "f.txt", "a\nB2\nc\n");
  upstream.create_commit("Change line 2 upstream", "shared.txt", "one\ntheirs\nthree\n");

  let (exit_code, round) = run_in(&clone, &["--full-ids", "update"]);
  assert_eq!(exit_code, 1, "{round}");
  assert_eq!(round["session"]["commit"]["commit"], json!(commit), "{round}");
  assert_eq!(
    (&round["session"]["commit"]["landed_as"]["commit"], round.get("ask_user")),
    (&json!(squash), None),
    "{round}"
  );
  let (exit_code, round) = run_next(&clone, &round, &[]);
  assert_eq!(exit_code, 1, "{round}");
  assert_eq!(
    (&round["session"]["commit"]["subject"], round["session"]["commit"].get("landed_as")),
    (&json!("(ui) Change line 2"), None),
    "{round}"
  );
  std::fs::write(edit_of(&round, "shared.txt"), "one\ntheirs and mine\nthree\n").unwrap();
  let (exit_code, done) = run_next(&clone, &round, &[]);
  assert_eq!(exit_code, 0, "{done}");
  assert_eq!(
    done["dropped"],
    json!([
      { "commit": commit, "subject": "(feature) feat: change b", "upstream": squash, "proof": "landed" },
      { "commit": fixup, "subject": "fixup! feat: change b", "upstream": squash, "proof": "empty" },
    ]),
    "{done}"
  );
  assert_eq!(
    done["landed"][0]["commits"]
      .as_array()
      .unwrap()
      .iter()
      .map(|commit| &commit["upstream"])
      .collect::<Vec<_>>(),
    [&json!(squash), &json!(squash)],
    "{done}"
  );
  assert_eq!(git(&clone, &["log", "--format=%s", "-2"]), "(ui) Change line 2\nChange line 2 upstream");
}

/// A squash under another identity whose line the upstream rewrote since: the changed lines of the commit and its fixup
/// still equal the squash, but the upstream no longer has their change as it is, so its round asks the user, and
/// `--landed` drops it, and then its fixup in the round of its own, only with `--user`
#[test_log::test]
fn landed_of_a_candidate_by_changed_lines_whose_squash_was_rewritten_asks_the_user() {
  let (upstream, clone) = TestRepo::upstream_and_clone(&[("shared.txt", SHARED), ("f.txt", "a\nb\nc\n")]);
  commit_at(&clone, "(feature) feat: change b", &[("f.txt", "a\nB1\nc\n")]);
  commit_at(&clone, "(feature) fixup! feat: change b", &[("f.txt", "a\nB2\nc\n")]);
  let squash = upstream.create_commit("feat: change b (#1)", "f.txt", "a\nB2\nc\n");
  upstream.create_commit("Rework b", "f.txt", "a\nB9\nc\n");

  let (exit_code, round) = run_in(&clone, &["--full-ids", "update"]);
  assert_eq!(exit_code, 1, "{round}");
  assert_eq!(
    (&round["session"]["commit"]["landed_as"]["commit"], &round["ask_user"]),
    (&json!(squash), &json!(true)),
    "{round}"
  );
  assert!(round["session"]["commit"]["hint"].as_str().unwrap().contains("not their change as it is"), "{round}");
  let (exit_code, output) = run_next(&clone, &round, &[]);
  assert_error(&output, exit_code, (2, "landed_differs"));
  let (exit_code, round) = run_next(&clone, &round, &["--user"]);
  assert_eq!(exit_code, 1, "{round}");
  assert_eq!(
    (
      &round["session"]["commit"]["subject"],
      &round["session"]["commit"]["landed_as"]["commit"],
      &round["ask_user"]
    ),
    (&json!("(feature) fixup! feat: change b"), &json!(squash), &json!(true)),
    "{round}"
  );
  let (exit_code, done) = run_next(&clone, &round, &["--user"]);
  assert_eq!(exit_code, 0, "{done}");
  assert_eq!(
    done["dropped"]
      .as_array()
      .unwrap()
      .iter()
      .map(|drop| (&drop["upstream"], &drop["proof"]))
      .collect::<Vec<_>>(),
    [(&json!(squash), &json!("landed")), (&json!(squash), &json!("landed"))],
    "{done}"
  );
  assert_eq!(clone.head(), upstream.head());
}

/// branch-deck#284: GitHub squashed the pull request with an edit of the review of the squashed line, under the noreply
/// address of the user. After the conflict `brd update` asks GitHub once: the round of each commit names the merge commit
/// of the pull request (`by: pull_request`), shows the edit in `upstream_only` and asks the user (the upstream lacks the
/// change as it is); `--landed` refuses without `--user` and drops with it, the fixup in its own round
#[test_log::test]
fn the_round_of_a_pull_request_squashed_with_a_review_edit_shows_the_edit_and_asks_the_user() {
  let (upstream, clone, squash) = squashed_under_noreply("a\nB2 reviewed\nc\n");
  let (_server, fake, environment) = github_that_merged(&clone, &clone.head(), &squash);
  let run = |args: &[&str]| run_prefixed(&environment, &[&["--full-ids"][..], args].concat());
  // as printed, its `--prefix` too
  let next = |output: &Value, extra: &[&str]| {
    let next = output["session"]["next"].as_str().unwrap_or_else(|| panic!("{output}"));
    let mut args = vec!["--full-ids"];
    args.extend(next.split(' ').skip(1));
    args.extend_from_slice(extra);
    bd_cli::fixture_test::run_json(&environment, &args)
  };
  let (exit_code, round) = run(&["update"]);
  assert_eq!(exit_code, 1, "{round}");
  let landed_as = &round["session"]["commit"]["landed_as"];
  assert_eq!(
    (&landed_as["commit"], &landed_as["by"], &landed_as["pull_request"], &landed_as["upstream_only"]),
    (&json!(squash), &json!("pull_request"), &json!(1), &json!([{ "path": "f.txt", "lines": ["+B2 reviewed"] }])),
    "{round}"
  );
  assert_eq!(round["ask_user"], json!(true), "{round}");
  assert_eq!(fake.requests_to("POST", "/graphql").len(), 1, "asked once");

  let (exit_code, output) = next(&round, &[]);
  assert_error(&output, exit_code, (2, "landed_differs"));
  let (mut exit_code, mut output) = next(&round, &["--user"]);
  for _ in 0..2 {
    if exit_code != 1 {
      break;
    }
    assert_eq!(output["session"]["commit"]["landed_as"]["by"], json!("pull_request"), "{output}");
    (exit_code, output) = next(&output, &["--user"]);
  }
  assert_eq!(exit_code, 0, "{output}");
  let dropped: Vec<(&Value, &Value)> = output["dropped"].as_array().unwrap().iter().map(|drop| (&drop["upstream"], &drop["proof"])).collect();
  assert_eq!(dropped, [(&json!(squash), &json!("landed")), (&json!(squash), &json!("landed"))], "{output}");
  assert_eq!(clone.head(), upstream.head());
}
