use crate::lease_test::{Fixture, path_of, proofs, slot_git, slot_path, states};
use bd_cli::fixture_test::{PREFIX, assert_covered, assert_error, canonical, git, record_check};
use bd_core::bd_command::{CLI_NAME, shell_word};
use pretty_assertions::assert_eq;
use serde_json::{Value, json};
use std::path::Path;

fn commit_in(path: &str, subject: &str, file: &str) {
  std::fs::write(Path::new(path).join(file), format!("{subject}\n")).unwrap();
  slot_git(path, &["add", file]);
  slot_git(path, &["commit", "-q", "-m", subject]);
}

fn display(path: &Path) -> String {
  canonical(path).to_string_lossy().into_owned()
}

/// The lease at `path` as the commands of a pick name it: the top level git prints (`C:/…` on Windows, where the get
/// prints `C:\…`)
fn lease_word(path: &str) -> String {
  shell_word(&test_utils::git_test_utils::git_canonical_path(Path::new(path)))
}

/// `brd lease pick` in the slot at `path`
fn lease_pick(fixture: &Fixture, path: &str, args: &[&str]) -> (i32, Value) {
  fixture.run_in(Path::new(path), &[&["--prefix", PREFIX, "lease", "pick"][..], args].concat())
}

/// The get names where the commits of the lease land and what the session runs, before its first edit
#[test_log::test]
fn the_get_names_the_home_of_the_lease_and_the_commands_of_the_session() {
  let fixture = Fixture::new();
  let got = fixture.get(&["--holder", "lane-1"]);
  let path = path_of(&got);
  assert_eq!(got["home"], json!({ "checkout": display(fixture.repo.path()), "branch": "master" }));
  assert_eq!(
    got["next"],
    json!([
      format!("{CLI_NAME} -C {} lease pick", shell_word(&path)),
      format!("{CLI_NAME} -C {} lease pick --return", shell_word(&path)),
      format!("brd lease notes --lease-id {}", got["lease_id"].as_str().unwrap()),
    ])
  );
  assert!(
    got["next"].as_array().unwrap().iter().all(|command| command.as_str().unwrap().starts_with(CLI_NAME)),
    "{got}"
  );
  // a source on a detached HEAD names no branch to land on: no pick in `next`
  fixture.give_back(&path);
  git(&fixture.repo, &["checkout", "-q", "--detach"]);
  let got = fixture.get(&[]);
  assert_eq!(got["home"], json!({ "checkout": display(fixture.repo.path()), "branch": null }));
  let lease_id = got["lease_id"].as_str().unwrap();
  assert_eq!(
    got["next"],
    json!([format!("brd lease return --lease-id {lease_id}"), format!("brd lease notes --lease-id {lease_id}")])
  );
  assert!(
    got["next"].as_array().unwrap().iter().all(|command| command.as_str().unwrap().starts_with(CLI_NAME)),
    "{got}"
  );
  let (exit_code, output) = lease_pick(&fixture, &path_of(&got), &[]);
  assert_error(&output, exit_code, (4, "no_home_branch"));
}

/// The commits of the lease land on the branch it was cut from, onto a tip that moved since, and the lease follows; a
/// pick with nothing to land only moves the lease onto the tip of the home branch
#[test_log::test]
fn a_lease_pick_lands_the_commits_on_the_home_branch_and_the_lease_follows() {
  let fixture = Fixture::new();
  let path = path_of(&fixture.get(&[]));
  commit_in(&path, "(lane) Add a", "lane-a.txt");
  fixture.repo.create_commit("(peer) Add p", "p.txt", "p\n");

  let (exit_code, dry) = lease_pick(&fixture, &path, &["--dry-run"]);
  assert_eq!((exit_code, &dry["state"], &dry["followed"]["state"]), (0, &json!("picked"), &json!("would_move")), "{dry}");
  let before = fixture.repo.head();
  let (exit_code, output) = lease_pick(&fixture, &path, &[]);
  assert_eq!(
    (exit_code, &output["state"], &output["branch"], &output["followed"]["state"]),
    (0, &json!("picked"), &json!("master"), &json!("moved")),
    "{output}"
  );
  assert_landed_on(&fixture, "(lane) Add a", &before);
  assert_eq!(slot_git(&path, &["rev-parse", "HEAD"]), fixture.repo.head(), "the lease follows");

  // another session lands a commit: the lease only follows
  let peer = fixture.repo.create_commit("(peer) Add q", "q.txt", "q\n");
  let (exit_code, output) = lease_pick(&fixture, &path, &[]);
  assert_eq!(
    (exit_code, &output["state"], &output["followed"]["state"]),
    (0, &json!("up_to_date"), &json!("moved")),
    "{output}"
  );
  assert_eq!((fixture.repo.head(), slot_git(&path, &["rev-parse", "HEAD"])), (peer.clone(), peer));
  fixture.give_back(&path);
}

/// The home checkout switched to another branch since the get: the pick lands nothing and names it, and `brd workspace`
/// in the lease shows the switch; once the branch is back the pick lands
#[test_log::test]
fn a_lease_pick_refuses_a_home_that_switched_its_branch() {
  let fixture = Fixture::new();
  let path = path_of(&fixture.get(&[]));
  commit_in(&path, "(lane) Add a", "lane-a.txt");
  git(&fixture.repo, &["switch", "-q", "-c", "other"]);
  let other = fixture.repo.head();

  let (exit_code, output) = lease_pick(&fixture, &path, &[]);
  assert_error(&output, exit_code, (4, "home_branch_switched"));
  assert!(output["error"]["message"].as_str().unwrap().contains("other"), "{output}");
  assert_eq!(fixture.repo.head(), other, "nothing landed");
  let (exit_code, workspace) = fixture.run_in(Path::new(&path), &["workspace"]);
  assert_eq!(
    (exit_code, &workspace["home"]["branch"], &workspace["home"]["switched_to"]),
    (0, &json!("master"), &json!("other")),
    "{workspace}"
  );

  git(&fixture.repo, &["switch", "-q", "master"]);
  let (exit_code, workspace) = fixture.run_in(Path::new(&path), &["workspace"]);
  assert_eq!((exit_code, workspace["home"].get("switched_to")), (0, None), "{workspace}");
  let (exit_code, output) = lease_pick(&fixture, &path, &[]);
  assert_eq!((exit_code, &output["state"]), (0, &json!("picked")), "{output}");
}

/// The conflicting copy of `path` in the open round of `update` (the `update` of `brd lease pick`, or a `brd update`)
fn edit_of(update: &Value, path: &str) -> String {
  update["session"]["files"]
    .as_array()
    .unwrap()
    .iter()
    .find(|file| file["path"] == json!(path))
    .and_then(|file| file["edit"].as_str())
    .unwrap_or_else(|| panic!("{path} in {update}"))
    .to_string()
}

/// A lease whose commit, with a body, conflicts with what another session landed on master since the get, and the lease
fn conflicting_lease() -> (Fixture, String) {
  let fixture = Fixture::new();
  let path = path_of(&fixture.get(&[]));
  std::fs::write(Path::new(&path).join("b.txt"), "(lane) Change b\n").unwrap();
  slot_git(&path, &["commit", "-q", "-a", "-m", "(lane) Change b", "-m", "Why b changes."]);
  fixture.repo.create_commit("(peer) Change b", "b.txt", "peer\n");
  (fixture, path)
}

/// A dry run that finds a conflict opens no session, so it sends the agent to the pick that does, never to a
/// `brd update --continue` of a session that is not there
#[test_log::test]
fn a_dry_run_of_a_conflicting_lease_pick_names_the_pick_that_opens_the_conflict() {
  let (fixture, path) = conflicting_lease();
  let (exit_code, output) = lease_pick(&fixture, &path, &["--dry-run"]);
  assert_eq!((exit_code, &output["state"], output.get("update")), (1, &json!("conflict"), None), "{output}");
  let next = output["conflict"]["next"].as_str().unwrap();
  assert!(next.contains("no conflict is open") && next.contains("lease pick` without --dry-run"), "{next}");
  assert!(!next.contains("--continue"), "{next}");
}

/// A conflict lands nothing and comes back to the lease: the lease is updated onto the tip of master, the update opens
/// a resolve session there, and the lease stays where it was until `brd update --continue` applies it; then `brd lease
/// pick` lands the resolved commit. A return and a pick while the session is open are refused
#[test_log::test]
fn a_lease_pick_that_conflicts_opens_a_resolve_session_in_the_lease_and_lands_after_it() {
  let (fixture, path) = conflicting_lease();
  let (home, lease) = (fixture.repo.head(), slot_git(&path, &["rev-parse", "HEAD"]));

  let (exit_code, output) = lease_pick(&fixture, &path, &[]);
  assert_eq!(
    (exit_code, &output["state"], &output["update"]["state"]),
    (1, &json!("conflict"), &json!("conflict")),
    "{output}"
  );
  assert_eq!((fixture.repo.head(), slot_git(&path, &["rev-parse", "HEAD"])), (home.clone(), lease), "nothing moved");
  assert_eq!(output["update"]["upstream"], json!("master"));
  // the steps of the whole lease pick, the update after the conflict too
  let steps: Vec<&str> = output["steps"].as_array().unwrap().iter().map(|step| step["step"].as_str().unwrap()).collect();
  let update_step = format!("updating the lease onto master ({})", output["previous_head"].as_str().unwrap());
  assert_eq!(steps, ["checking the commits against master", update_step.as_str()], "{output}");
  // the message is in the patch of the round, so the answer leaves out its body, which `brd update --status` names
  let commit = &output["update"]["session"]["commit"];
  assert_eq!(commit.get("body"), None, "{output}");
  assert!(std::fs::read_to_string(commit["patch"].as_str().unwrap()).unwrap().contains("Why b changes."), "{output}");
  let (_, status) = fixture.run_in(Path::new(&path), &["--prefix", PREFIX, "update", "--status"]);
  assert_eq!(status["session"]["commit"]["body"], json!("Why b changes."), "{status}");
  let next = output["conflict"]["next"].as_str().unwrap();
  // both commands run in the lease, where the resolve session is: one `-C`, the lease, never the home checkout
  let lease_bd = format!("brd -C {} --prefix {PREFIX}", lease_word(&path));
  assert!(next.contains(&format!("`{lease_bd} update --continue`")), "{next}");
  assert!(next.contains(&format!("`{lease_bd} lease pick` again")), "{next}");
  assert_eq!(next.matches(" -C ").count(), 2, "{next}");

  let (exit_code, refused) = fixture.run_in(Path::new(&path), &["lease", "return"]);
  assert_error(&refused, exit_code, (4, "resolve_in_progress"));
  let (exit_code, refused) = lease_pick(&fixture, &path, &[]);
  assert_error(&refused, exit_code, (4, "resolve_in_progress"));
  let (_, schema) = fixture.run(&["schema", "--all"]);
  let outputs = &schema["outputs"];
  assert_covered(&outputs["lease_pick"], &outputs["lease_pick"], &output, "lease_pick");

  // the copies of the session are in the notes of the lease, in the pool directory, by the path the link resolves to
  let notes = canonical(&Path::new(&path).join("notes.local"));
  let edit = edit_of(&output["update"], "b.txt");
  assert!(Path::new(&edit).starts_with(notes.join("resolve")), "{edit}");
  assert!(!Path::new(&edit).starts_with(fixture.repo.path().join(".git").join("worktrees")), "{edit}");
  std::fs::write(&edit, "peer and lane\n").unwrap();
  let (exit_code, done) = fixture.run_in(Path::new(&path), &["--prefix", PREFIX, "update", "--continue", "--round", "1"]);
  assert_eq!((exit_code, &done["state"]), (0, &json!("rebase")), "{done}");
  assert!(!notes.join("resolve").exists(), "the finish removes the copies");
  // the update names the lease by its top level, which has forward slashes on Windows
  let repository = done["repository"].as_str().unwrap();
  assert_eq!(display(Path::new(repository)), display(Path::new(&path)));
  // the brd of the update names the lease already, so its `next` has the one `-C` of `RepoContext::bd`, never a second,
  // and the `--prefix` of its command line
  assert_eq!(
    done["next"],
    json!([format!("{CLI_NAME} -C {} --prefix {PREFIX} lease pick", shell_word(repository))]),
    "{done}"
  );
  assert_eq!(slot_git(&path, &["rev-parse", "HEAD~1"]), home, "the lease is on the tip of master");

  let (exit_code, output) = lease_pick(&fixture, &path, &[]);
  assert_eq!((exit_code, &output["state"], output.get("update")), (0, &json!("picked"), None), "{output}");
  assert_eq!(std::fs::read_to_string(fixture.repo.path().join("b.txt")).unwrap(), "peer and lane\n");
  fixture.give_back(&path);
}

/// In a lease `brd update` onto the baseline is refused, it would move the lease past its home; a dry run and the
/// steps of a resolve session go on, and `brd update --abort` closes the session that a pick opened
#[test_log::test]
fn an_update_in_a_lease_is_refused_and_its_session_is_closed_with_abort() {
  let (fixture, path) = conflicting_lease();
  let (exit_code, output) = fixture.run_in(Path::new(&path), &["--prefix", PREFIX, "update"]);
  assert_error(&output, exit_code, (4, "lease_follows_home"));
  let message = output["error"]["message"].as_str().unwrap();
  assert!(message.contains("lease pick") && message.contains("lease follow"), "{output}");
  // the follow without landing is the next step, in the lease, with the `--prefix` of the command line
  assert_eq!(
    output["error"]["next_steps"],
    json!([{ "command": format!("{CLI_NAME} -C {} --prefix {PREFIX} lease follow", lease_word(&path)), "needs_approval": false }]),
    "{output}"
  );
  // a dry run reads only: not the lease refuses it, the check of the baseline does, as on any detached HEAD
  let (exit_code, output) = fixture.run_in(Path::new(&path), &["--prefix", PREFIX, "update", "--dry-run"]);
  assert_error(&output, exit_code, (4, "detached_head"));

  let (exit_code, _) = lease_pick(&fixture, &path, &[]);
  assert_eq!(exit_code, 1);
  let (exit_code, status) = fixture.run_in(Path::new(&path), &["--prefix", PREFIX, "update", "--status"]);
  assert_eq!(exit_code, 0, "{status}");
  let resolve = canonical(&Path::new(&path).join("notes.local")).join("resolve");
  assert!(resolve.is_dir(), "the copies are in the notes of the lease");
  let (exit_code, aborted) = fixture.run_in(Path::new(&path), &["--prefix", PREFIX, "update", "--abort"]);
  assert_eq!((exit_code, &aborted["branch"]), (0, &json!("HEAD")), "{aborted}");
  assert!(!resolve.exists(), "the abort removes the copies");
  // the session is gone: the return refuses only the commit that did not land
  let (exit_code, refused) = fixture.run_in(Path::new(&path), &["lease", "return"]);
  assert_error(&refused, exit_code, (4, "unlanded_commits"));
}

/// `brd lease follow` in the slot at `path`
fn lease_follow(fixture: &Fixture, path: &str) -> (i32, Value) {
  fixture.run_in(Path::new(path), &["--prefix", PREFIX, "lease", "follow"])
}

/// A get in a lease, whose HEAD is detached, takes the home of that lease: with nothing of its own there, or placed with
/// `--at` where its commits are not. So the new lease follows and lands, and goes back
#[test_log::test]
fn a_lease_of_a_lease_lands_on_the_home_branch_of_the_first() {
  let fixture = Fixture::new();
  let first = path_of(&fixture.get(&[]));
  let home = json!({ "checkout": display(fixture.repo.path()), "branch": "master" });
  let get_in = |args: &[&str]| {
    let (exit_code, output) = fixture.run_in(Path::new(&first), &[&["lease", "get"][..], args].concat());
    assert_eq!(exit_code, 0, "{output}");
    output
  };

  let second = get_in(&[]);
  assert_eq!(second["home"], home, "{second}");
  fixture.give_back(&path_of(&second));

  commit_in(&first, "(other) Add o", "o.txt");
  let second = get_in(&["--at", "master"]);
  assert_eq!(second["home"], home, "{second}");
  let path = path_of(&second);
  commit_in(&path, "(lane) Add a", "lane-a.txt");
  let peer = fixture.repo.create_commit("(peer) Add p", "p.txt", "p\n");
  let (exit_code, output) = lease_follow(&fixture, &path);
  assert_eq!((exit_code, &output["upstream"], output["replayed"].as_u64()), (0, &json!("master"), Some(1)), "{output}");
  let (exit_code, output) = lease_pick(&fixture, &path, &["--return"]);
  assert_eq!(exit_code, 0, "{output}");
  assert_eq!(
    git(&fixture.repo, &["log", "--format=%s", &format!("{peer}..master")]),
    "(lane) Add a",
    "the commit of the first lease stays there"
  );
}

/// A lease cut from the unlanded commits of another lease has no home: its pick would land them too. The refusal names
/// the two commands that land both
#[test_log::test]
fn a_lease_of_the_unlanded_commits_of_a_lease_has_no_home_and_says_what_lands_it() {
  let fixture = Fixture::new();
  let first = path_of(&fixture.get(&[]));
  commit_in(&first, "(other) Add o", "o.txt");
  let (_, second) = fixture.run_in(Path::new(&first), &["lease", "get"]);
  assert_eq!(second["home"]["branch"], Value::Null, "{second}");
  let path = path_of(&second);
  commit_in(&path, "(lane) Add a", "lane-a.txt");

  for (exit_code, output) in [lease_follow(&fixture, &path), lease_pick(&fixture, &path, &[])] {
    assert_error(&output, exit_code, (4, "no_home_branch"));
    let message = output["error"]["message"].as_str().unwrap();
    assert!(message.contains(&format!("-C {} --prefix {PREFIX} lease pick`", lease_word(&first))), "{message}");
    assert!(message.contains(&format!("pick --from {} --follow`", lease_word(&path))), "{message}");
  }

  // the two commands
  let (exit_code, output) = lease_pick(&fixture, &first, &[]);
  assert_eq!(exit_code, 0, "{output}");
  let (exit_code, output) = fixture.run(&["--prefix", PREFIX, "pick", "--from", &path, "--follow"]);
  assert_eq!(exit_code, 0, "{output}");
  assert_eq!(git(&fixture.repo, &["log", "-2", "--format=%s", "master"]), "(lane) Add a\n(other) Add o");
}

/// `brd lease follow` moves the lease onto the tip of its home branch and lands nothing: the unlanded commit of the
/// lease is replayed onto what another session landed, the home branch stays where it was; a follow with nothing new is
/// `up_to_date`, and a lease with nothing of its own fast-forwards. A branch of the lease (`-b`) moves the same way. Then
/// `brd lease pick` lands the replayed commit
#[test_log::test]
fn a_lease_follow_moves_the_lease_onto_the_tip_and_lands_nothing() {
  let fixture = Fixture::new();
  let path = path_of(&fixture.get(&["-b", "lane"]));
  commit_in(&path, "(lane) Add a", "lane-a.txt");
  let peer = fixture.repo.create_commit("(peer) Add p", "p.txt", "p\n");

  let (exit_code, output) = lease_follow(&fixture, &path);
  assert_eq!(
    (exit_code, &output["state"], &output["upstream"], &output["branch"], output["replayed"].as_u64()),
    (0, &json!("rebase"), &json!("master"), &json!("lane"), Some(1)),
    "{output}"
  );
  assert_eq!(fixture.repo.head(), peer, "nothing landed");
  assert_eq!(slot_git(&path, &["rev-parse", "HEAD~1"]), peer, "the lease is on the tip of master");
  assert_eq!(slot_git(&path, &["log", "-1", "--format=%s"]), "(lane) Add a");
  assert_eq!(slot_git(&path, &["symbolic-ref", "--short", "HEAD"]), "lane", "the branch of the lease moved");
  assert!(Path::new(&path).join("p.txt").exists(), "the files follow");
  assert_eq!(
    output["next"],
    json!([format!("{CLI_NAME} -C {} --prefix {PREFIX} lease pick", lease_word(&path))]),
    "{output}"
  );
  let (_, schema) = fixture.run(&["schema", "--all"]);
  assert_covered(&schema["outputs"]["lease_follow"], &schema["outputs"]["lease_follow"], &output, "lease_follow");

  let (exit_code, output) = lease_follow(&fixture, &path);
  assert_eq!((exit_code, &output["state"]), (0, &json!("up_to_date")), "{output}");

  let (exit_code, output) = lease_pick(&fixture, &path, &[]);
  assert_eq!((exit_code, &output["state"]), (0, &json!("picked")), "{output}");
  assert_landed_on(&fixture, "(lane) Add a", &peer);

  let tip = fixture.repo.create_commit("(peer) Add q", "q.txt", "q\n");
  let (exit_code, output) = lease_follow(&fixture, &path);
  assert_eq!((exit_code, &output["state"]), (0, &json!("fast_forward")), "{output}");
  assert_eq!(slot_git(&path, &["rev-parse", "HEAD"]), tip);
  fixture.give_back(&path);
}

/// A follow whose commit conflicts with the tip of the home branch lands nothing and opens a resolve session in the
/// lease, as the conflict of `brd lease pick` does: the lease stays until `brd update --continue` finishes it, whose
/// `next` is `brd lease pick`; while it is open a follow is `resolve_in_progress`. Home never moves. Outside a lease
/// the follow is `no_lease`
#[test_log::test]
fn a_lease_follow_that_conflicts_opens_a_resolve_session_in_the_lease() {
  let (fixture, path) = conflicting_lease();
  let (home, lease) = (fixture.repo.head(), slot_git(&path, &["rev-parse", "HEAD"]));

  let (exit_code, output) = lease_follow(&fixture, &path);
  assert_eq!((exit_code, &output["state"], &output["upstream"]), (1, &json!("conflict"), &json!("master")), "{output}");
  assert_eq!((fixture.repo.head(), slot_git(&path, &["rev-parse", "HEAD"])), (home.clone(), lease), "nothing moved");
  let (exit_code, refused) = lease_follow(&fixture, &path);
  assert_error(&refused, exit_code, (4, "resolve_in_progress"));

  std::fs::write(edit_of(&output, "b.txt"), "peer and lane\n").unwrap();
  let (exit_code, done) = fixture.run_in(Path::new(&path), &["--prefix", PREFIX, "update", "--continue", "--round", "1"]);
  assert_eq!((exit_code, &done["state"]), (0, &json!("rebase")), "{done}");
  assert_eq!(
    done["next"],
    json!([format!("{CLI_NAME} -C {} --prefix {PREFIX} lease pick", shell_word(done["repository"].as_str().unwrap()))]),
    "{done}"
  );
  assert_eq!(slot_git(&path, &["rev-parse", "HEAD~1"]), home, "the lease is on the tip of master");
  assert_eq!(fixture.repo.head(), home, "nothing landed");

  let (exit_code, output) = fixture.run(&["--prefix", PREFIX, "lease", "follow"]);
  assert_error(&output, exit_code, (2, "no_lease"));
}

/// Outside a leased slot there is no home: the shared checkout itself refuses
#[test_log::test]
fn a_lease_pick_outside_a_lease_is_refused() {
  let fixture = Fixture::new();
  let (exit_code, output) = fixture.run(&["--prefix", PREFIX, "lease", "pick"]);
  assert_error(&output, exit_code, (2, "no_lease"));
}

/// A fixture whose home checkout commits `pick_requires_check = true` before the get, so the lease has it too
fn gated_fixture() -> Fixture {
  let fixture = Fixture::new();
  fixture.repo.create_commit("Require a check", ".branchdeck.toml", "[lease]\npick_requires_check = true\n");
  fixture
}

/// The tree of the lease's HEAD
fn tree_of(path: &str) -> String {
  slot_git(path, &["rev-parse", "HEAD^{tree}"])
}

/// The message of the `unchecked_tree` refusal of `brd lease pick` in the lease at `path`
fn unchecked_message(fixture: &Fixture, path: &str) -> String {
  let (exit_code, output) = lease_pick(fixture, path, &[]);
  assert_error(&output, exit_code, (4, "unchecked_tree"));
  output["error"]["message"].as_str().unwrap().to_string()
}

/// `brd lease pick` that must exit with `exit_code`, and the given field of its `check`
fn checked_pick(fixture: &Fixture, path: &str, args: &[&str], exit_code: i32, field: &str) -> (Value, Value) {
  let (exit, output) = lease_pick(fixture, path, args);
  assert_eq!(exit, exit_code, "{output}");
  let field = output["check"][field].clone();
  (output, field)
}

/// With `pick_requires_check`, a tree that no green build or test recorded lands nothing (`unchecked_tree`): no record,
/// a red one, or a green one of an older tree, which the refusal names with the files changed since; --dry-run reports
/// the check and never refuses; a green record of the tree lands it
#[test_log::test]
fn a_lease_pick_refuses_a_tree_that_no_green_check_recorded() {
  let fixture = gated_fixture();
  let path = path_of(&fixture.get(&[]));
  let before = tree_of(&path);
  commit_in(&path, "(lane) Add a", "lane-a.txt");
  let tree = tree_of(&path);
  let home = fixture.repo.head();

  let message = unchecked_message(&fixture, &path);
  assert!(
    message.contains("no green build or test ran") && message.contains("lease pick --allow-unchecked '<reason>'"),
    "{message}"
  );
  assert!(!message.contains("The last check"), "{message}");
  let (dry, state) = checked_pick(&fixture, &path, &["--dry-run"], 0, "state");
  assert_eq!((&dry["state"], state), (&json!("picked"), json!("missing")), "{dry}");

  record_check(&path, &tree, 3);
  record_check(&path, &before, 0);
  let message = unchecked_message(&fixture, &path);
  assert!(
    message.contains("The last check ran on tree")
      && message.contains("(`bt build //plugins/editor/...`), and 1 file changed since, which no check saw as they are in HEAD: lane-a.txt."),
    "{message}"
  );
  // the check of the record runs again in the lease, then the pick
  let (exit_code, output) = lease_pick(&fixture, &path, &[]);
  assert_error(&output, exit_code, (4, "unchecked_tree"));
  let steps = bd_cli::fixture_test::next_steps(&output["error"]);
  assert_eq!(steps[0], (format!("cd {} && bt build //plugins/editor/...", lease_word(&path)), false), "{output}");
  assert!(steps.len() == 2 && steps[1].0.ends_with(" lease pick") && !steps[1].1, "{output}");
  let (dry, last) = checked_pick(&fixture, &path, &["--dry-run"], 0, "record");
  assert_eq!(
    (&dry["check"]["state"], &last["changed_files"], &last["changed_paths"]),
    (&json!("stale"), &json!(1), &json!(["lane-a.txt"])),
    "{dry}"
  );
  assert_eq!(fixture.repo.head(), home, "nothing landed");

  record_check(&path, &tree, 0);
  let (dry, checked) = checked_pick(&fixture, &path, &["--dry-run"], 0, "tree");
  assert_eq!((&dry["check"]["state"], checked), (&json!("ok"), json!(tree)), "{dry}");
  let (output, state) = checked_pick(&fixture, &path, &[], 0, "state");
  assert_eq!((&output["state"], state), (&json!("picked"), json!("ok")), "{output}");
  let (_, schema) = fixture.run(&["schema", "--all"]);
  assert_covered(&schema["outputs"]["lease_pick"], &schema["outputs"]["lease_pick"], &dry, "lease_pick");
  fixture.give_back(&path);
}

/// `--allow-unchecked` lands a tree without a check and the output repeats the reason; `--unchecked`, its name before,
/// is the same flag; a blank reason is refused. A pick that lands nothing (a dry run, nothing to land, a conflict) does
/// not repeat it. Without `pick_requires_check` the pick reads no record and prints no `check`
#[test_log::test]
fn allow_unchecked_lands_without_a_check_and_says_why() {
  let fixture = gated_fixture();
  let path = path_of(&fixture.get(&[]));
  commit_in(&path, "(lane) Add a", "lane-a.txt");
  let (exit_code, output) = lease_pick(&fixture, &path, &["--allow-unchecked", " "]);
  assert_error(&output, exit_code, (2, "invalid_arguments"));
  let (exit_code, output) = lease_pick(&fixture, &path, &["--allow-unchecked", "docs only"]);
  assert_eq!(
    (exit_code, &output["state"], &output["unchecked"], output.get("check")),
    (0, &json!("picked"), &json!("docs only"), None),
    "{output}"
  );
  commit_in(&path, "(lane) Add b", "lane-b.txt");
  let (exit_code, output) = lease_pick(&fixture, &path, &["--dry-run", "--unchecked", "docs only"]);
  assert_eq!((exit_code, &output["state"], output.get("unchecked")), (0, &json!("picked"), None), "{output}");
  let (exit_code, output) = lease_pick(&fixture, &path, &["--unchecked", "docs only"]);
  assert_eq!((exit_code, &output["unchecked"]), (0, &json!("docs only")), "{output}");
  let (exit_code, output) = lease_pick(&fixture, &path, &["--unchecked", "docs only"]);
  assert_eq!((exit_code, &output["state"], output.get("unchecked")), (0, &json!("up_to_date"), None), "{output}");
  fixture.give_back(&path);

  let (fixture, path) = conflicting_lease();
  let (exit_code, output) = lease_pick(&fixture, &path, &["--allow-unchecked", "docs only"]);
  assert_eq!((exit_code, &output["state"], output.get("unchecked")), (1, &json!("conflict"), None), "{output}");

  let fixture = Fixture::new();
  let path = path_of(&fixture.get(&[]));
  commit_in(&path, "(lane) Add a", "lane-a.txt");
  let (exit_code, output) = lease_pick(&fixture, &path, &[]);
  assert_eq!((exit_code, &output["state"], output.get("check")), (0, &json!("picked"), None), "{output}");
}

/// A green record of the tree before a clean update of the lease onto its home branch carries over: the pick lands
/// the updated tree, and `check` says `carried_over` with the commits of the home branch that no check saw
#[test_log::test]
fn a_lease_pick_lands_a_check_that_carries_over_a_clean_update() {
  let fixture = gated_fixture();
  let path = path_of(&fixture.get(&[]));
  commit_in(&path, "(lane) Add a", "lane-a.txt");
  let lane = slot_git(&path, &["rev-parse", "HEAD"]);
  record_check(&path, &tree_of(&path), 0);
  fixture.repo.create_commit("Peer", "peer.txt", "peer\n");
  slot_git(&path, &["checkout", "-q", "--detach", "master"]);
  slot_git(&path, &["cherry-pick", &lane]);

  let (dry, state) = checked_pick(&fixture, &path, &["--dry-run"], 0, "state");
  assert_eq!((state, &dry["check"]["untested_master_commits"]), (json!("carried_over"), &json!(1)), "{dry}");
  let (_, schema) = fixture.run(&["schema", "--all"]);
  assert_covered(&schema["outputs"]["lease_pick"], &schema["outputs"]["lease_pick"], &dry, "lease_pick");
  let (output, state) = checked_pick(&fixture, &path, &[], 0, "state");
  assert_eq!((&output["state"], state), (&json!("picked"), json!("carried_over")), "{output}");
  fixture.give_back(&path);
}

/// A conflict whose update applies at once moves the lease onto a new tree: with `pick_requires_check` the pick does
/// not land it before a build, the conflict says so, and once a green record names the new tree the pick lands it
#[test_log::test]
fn an_update_that_applies_after_a_conflict_waits_for_a_check_of_the_new_tree() {
  let fixture = gated_fixture();
  let path = landed_in_other_context(&fixture);
  record_check(&path, &tree_of(&path), 0);

  let (output, state) = checked_pick(&fixture, &path, &[], 1, "state");
  assert_eq!(
    (&output["state"], &output["update"]["state"], state),
    (&json!("conflict"), &json!("rebase"), json!("stale")),
    "{output}"
  );
  let next = output["conflict"]["next"].as_str().unwrap();
  assert!(next.contains("no build or test ran on") && next.contains("lease pick` again"), "{next}");

  record_check(&path, &tree_of(&path), 0);
  let (output, state) = checked_pick(&fixture, &path, &[], 0, "state");
  assert_eq!((&output["state"], state), (&json!("picked"), json!("ok")), "{output}");
  fixture.give_back(&path);
}

/// The author, the author time and the subject that `landed_in_other_context` gives both copies of the lane's commit
const LANDED_AUTHOR: [(&str, &str); 3] = [
  ("GIT_AUTHOR_NAME", "Lane"),
  ("GIT_AUTHOR_EMAIL", "lane@example.com"),
  ("GIT_AUTHOR_DATE", "1700000000 +0000"),
];

/// A lease whose first commit changes `e` in `e.txt` and whose second adds `lane-c.txt`, while master got a peer's
/// change of the line above and then the first commit as it landed on top of it (the same author, author time, subject
/// and changed lines, but another context, so another patch id): its pick conflicts on `e.txt`, and its update drops
/// the commit by its changed lines and replays the second, with no conflict left and nothing resolved
fn landed_in_other_context(fixture: &Fixture) -> String {
  fixture.repo.create_commit("Add e", "e.txt", "c\nd\ne\nf\n");
  let path = path_of(&fixture.get(&[]));
  std::fs::write(Path::new(&path).join("e.txt"), "c\nd\nE\nf\n").unwrap();
  let committed = test_utils::git_test_utils::git_command()
    .args(["commit", "-q", "-a", "-m", "(lane) Change e"])
    .envs(LANDED_AUTHOR)
    .current_dir(&path)
    .output()
    .unwrap();
  assert!(committed.status.success(), "{committed:?}");
  commit_in(&path, "(lane) Add c", "lane-c.txt");
  fixture.repo.create_commit("(peer) Change d", "e.txt", "c\nD\ne\nf\n");
  std::fs::write(fixture.repo.path().join("e.txt"), "c\nD\nE\nf\n").unwrap();
  fixture.repo.commit_with(&["-a", "-m", "(lane) Change e"], &LANDED_AUTHOR);
  path
}

/// A conflict whose update applies only because the update dropped the conflicting commit as landed resolved no
/// content: the same `brd lease pick` lands the rest at once
#[test_log::test]
fn a_lease_pick_whose_update_drops_the_conflicting_commit_lands_in_one_call() {
  let fixture = Fixture::new();
  let path = landed_in_other_context(&fixture);
  let (exit_code, output) = lease_pick(&fixture, &path, &[]);
  assert_eq!(
    (exit_code, &output["state"], &output["update"]["state"], &output["update"]["dropped"][0]["proof"]),
    (0, &json!("picked"), &json!("rebase"), &json!("changed_lines")),
    "{output}"
  );
  assert_eq!(output["update"].get("resolved"), None, "{output}");
  assert_eq!(git(&fixture.repo, &["log", "-1", "--format=%s"]), "(lane) Add c");
  assert_eq!(slot_git(&path, &["rev-parse", "HEAD"]), fixture.repo.head(), "the lease follows");
  fixture.give_back(&path);
}

/// A conflict whose update applies because its words resolved the conflict of git lands nothing, whether or not a check
/// is required: the merge of words is a guess no build saw, `conflict.next` names the file and says to build and test
/// first, and the next `brd lease pick` lands the merged tree
#[test_log::test]
fn a_lease_pick_whose_update_resolves_by_words_lands_nothing_and_names_the_files() {
  let fixture = Fixture::new();
  fixture.repo.create_commit("Add words", "w.txt", "alpha beta gamma delta\n");
  let path = path_of(&fixture.get(&[]));
  std::fs::write(Path::new(&path).join("w.txt"), "ALPHA beta gamma delta\n").unwrap();
  slot_git(&path, &["commit", "-q", "-a", "-m", "(lane) Change alpha"]);
  let home = fixture.repo.create_commit("(peer) Change delta", "w.txt", "alpha beta gamma DELTA\n");

  let (exit_code, output) = lease_pick(&fixture, &path, &[]);
  assert_eq!(
    (exit_code, &output["state"], &output["update"]["state"], &output["update"]["verify"]["paths"]),
    (1, &json!("conflict"), &json!("rebase"), &json!(["w.txt"])),
    "{output}"
  );
  assert_eq!(output["update"]["resolved"][0]["files"][0]["path"], json!("w.txt"), "{output}");
  let next = output["conflict"]["next"].as_str().unwrap();
  assert!(
    next.starts_with("Nothing landed.") && next.contains("by words in w.txt") && next.contains(&format!("`brd -C {} --prefix {PREFIX} lease pick` again", lease_word(&path))),
    "{next}"
  );
  assert_eq!(fixture.repo.head(), home, "nothing landed");
  assert_eq!(slot_git(&path, &["rev-parse", "HEAD~1"]), home, "the lease is on the tip of master");
  assert_eq!(std::fs::read_to_string(Path::new(&path).join("w.txt")).unwrap(), "ALPHA beta gamma DELTA\n");
  let (_, schema) = fixture.run(&["schema", "--all"]);
  assert_covered(&schema["outputs"]["lease_pick"], &schema["outputs"]["lease_pick"], &output, "lease_pick");

  let (exit_code, output) = lease_pick(&fixture, &path, &[]);
  assert_eq!((exit_code, &output["state"], output.get("update")), (0, &json!("picked"), None), "{output}");
  assert_eq!(std::fs::read_to_string(fixture.repo.path().join("w.txt")).unwrap(), "ALPHA beta gamma DELTA\n");
  fixture.give_back(&path);
}

/// `[commit] check` of the home checkout: `brd lease pick` of a message that the rules reject lands nothing
/// (`message_format`) and names the reword in the lease; the rules see the subject after its `(branch)` prefix; that reword moves the detached lease, and the pick lands it.
/// `--allow-message-format` lands one as it is
#[test_log::test]
fn a_lease_pick_refuses_a_rejected_message_until_the_reword_in_the_lease() {
  let fixture = Fixture::new();
  fixture
    .repo
    .create_commit("Check the commit rules", ".branchdeck.toml", "[commit]\ncheck = [\"(feat|fix|docs)(\\\\(.+\\\\))?: .+\"]\n");
  let path = path_of(&fixture.get(&[]));
  let home = fixture.repo.head();
  commit_in(&path, "(lane) add the date", "lane-a.txt");
  let own = slot_git(&path, &["rev-parse", "HEAD"]);

  let (exit_code, refused) = lease_pick(&fixture, &path, &[]);
  assert_error(&refused, exit_code, (4, "message_format"));
  let message = refused["error"]["message"].as_str().unwrap();
  assert!(
    message.starts_with("brd lease pick: ")
      && message.contains(&format!("-C {} --prefix {PREFIX} reword {}", lease_word(&path), &own[..8]))
      && message.contains("lease pick --allow-message-format"),
    "{message}"
  );
  assert_eq!(fixture.repo.head(), home, "nothing landed");

  let (exit_code, reworded) = fixture.run_in(Path::new(&path), &["--prefix", PREFIX, "reword", &own, "--subject", "(lane) feat(date): add the date"]);
  assert_eq!(exit_code, 0, "{reworded}");
  let (exit_code, picked) = lease_pick(&fixture, &path, &[]);
  assert_eq!((exit_code, &picked["state"]), (0, &json!("picked")), "{picked}");
  assert_eq!(git(&fixture.repo, &["log", "-1", "--format=%s"]), "(lane) feat(date): add the date");

  commit_in(&path, "(lane) add more", "lane-b.txt");
  let (exit_code, picked) = lease_pick(&fixture, &path, &["--allow-message-format", "the user agreed"]);
  assert_eq!((exit_code, &picked["message_format_allowed"]), (0, &json!("the user agreed")), "{picked}");
}

/// `brd lease pick --return` lands the commits of the lease onto a tip that moved since and returns the lease in the same
/// call: the lease does not follow, the return takes the pick as the proof of its commits (`picked`), the slot is free
/// at the HEAD the pick read (`source_head`), and the undo token moves only the home branch back
#[test_log::test]
fn a_lease_pick_with_return_lands_the_commits_and_frees_the_slot() {
  let fixture = Fixture::new();
  let path = path_of(&fixture.get(&[]));
  let own = commit_in_lease(&path, "(lane) Add a", "lane-a.txt");
  fixture.repo.create_commit("(peer) Add p", "p.txt", "p\n");
  let before = fixture.repo.head();

  let (exit_code, output) = lease_pick(&fixture, &path, &["--return"]);
  assert_eq!(
    (exit_code, &output["state"], output.get("followed"), &output["source_head"]),
    (0, &json!("picked"), None, &json!(own)),
    "{output}"
  );
  let returned = &output["returned"];
  assert_eq!(
    (&returned["landed_check"], proofs(&returned["landed"])),
    (&json!("content"), vec![(own.clone(), "picked".to_string())]),
    "{output}"
  );
  assert_landed_on(&fixture, "(lane) Add a", &before);
  assert_eq!(slot_git(&path, &["rev-parse", "HEAD"]), own, "the slot is free at the HEAD the pick read");
  assert!(states(&fixture.status()).contains(&(slot_path(&path), "free".to_string())), "{}", fixture.status());
  let (_, schema) = fixture.run(&["schema", "--all"]);
  assert_covered(&schema["outputs"]["lease_pick"], &schema["outputs"]["lease_pick"], &output, "lease_pick");

  let token = output["undo_token"].as_str().unwrap();
  assert_eq!(token, format!("pick:{before}..{}", fixture.repo.head()), "the lease did not follow: no `+follow`");
  let (exit_code, undone) = fixture.run(&["--prefix", PREFIX, "undo", token]);
  assert_eq!(exit_code, 0, "{undone}");
  assert_eq!(
    (fixture.repo.head(), slot_git(&path, &["rev-parse", "HEAD"])),
    (before, own),
    "only the home branch moved back"
  );
}

/// A pick with --return whose return refuses keeps the lease, and its answer says so: local changes in the lease stay
/// there (`dirty_worktree`, the exit code of the refusal) though the commits landed; a conflict lands nothing and comes
/// back to the lease as without --return, nothing returned
#[test_log::test]
fn a_lease_pick_with_return_keeps_the_lease_on_local_changes_and_on_a_conflict() {
  let fixture = Fixture::new();
  let path = path_of(&fixture.get(&[]));
  let own = commit_in_lease(&path, "(lane) Add a", "lane-a.txt");
  std::fs::write(Path::new(&path).join("a.txt"), "local\n").unwrap();
  let (exit_code, output) = lease_pick(&fixture, &path, &["--return"]);
  assert_eq!(
    (exit_code, &output["state"], &output["return_refused"]["code"], output.get("returned")),
    (4, &json!("picked"), &json!("dirty_worktree"), None),
    "{output}"
  );
  assert!(
    output["return_refused"]["message"].as_str().unwrap().starts_with("The commits landed, the lease stays: "),
    "{output}"
  );
  assert_eq!(git(&fixture.repo, &["log", "-1", "--format=%s"]), "(lane) Add a");
  assert_eq!(slot_git(&path, &["rev-parse", "HEAD"]), own, "the lease did not follow");
  assert!(states(&fixture.status()).contains(&(slot_path(&path), "ready".to_string())), "{}", fixture.status());
  slot_git(&path, &["checkout", "--", "a.txt"]);
  // the pick was a fast-forward: master holds the commit of the lease
  let returned = fixture.give_back(&path);
  assert_eq!(returned["landed_check"], json!("reachability"), "{returned}");

  let (fixture, path) = conflicting_lease();
  let (exit_code, output) = lease_pick(&fixture, &path, &["--return"]);
  assert_eq!(
    (
      exit_code,
      &output["state"],
      &output["update"]["state"],
      output.get("returned"),
      output.get("return_refused")
    ),
    (1, &json!("conflict"), &json!("conflict"), None, None),
    "{output}"
  );
  assert!(states(&fixture.status()).contains(&(slot_path(&path), "ready".to_string())), "{}", fixture.status());
  let (exit_code, output) = lease_pick(&fixture, &path, &["--return", "--dry-run"]);
  assert_error(&output, exit_code, (2, "invalid_arguments"));
}

/// The return after the pick of --return takes only the commits of the pick's range as landed by it: a commit the lease
/// got after the pick read its HEAD goes through the check of any return, and is refused as unlanded
#[test_log::test]
fn the_return_after_a_pick_checks_a_commit_made_after_the_pick() {
  let fixture = Fixture::new();
  let path = path_of(&fixture.get(&[]));
  let picked = commit_in_lease(&path, "(lane) Add a", "lane-a.txt");
  fixture.repo.create_commit("(peer) Add p", "p.txt", "p\n");
  let (exit_code, output) = bd_cli::fixture_test::run_in(&fixture.repo, &["pick", &picked]);
  assert_eq!((exit_code, &output["state"]), (0, &json!("picked")), "{output}");
  let after = commit_in_lease(&path, "(lane) Add b", "lane-b.txt");

  let environment = fixture.environment(Path::new(&path));
  let context = crate::lease_command::LeaseContext::resolve(&environment, None).unwrap();
  let refused = crate::lease_command::lease_return_after_pick(&context, &crate::lease_command::LeaseReturnArgs::default(), std::slice::from_ref(&picked)).unwrap_err();
  assert_eq!((refused.code, refused.commits), (domain_types::error::ErrorCode::UnlandedCommits, vec![after]));
}

/// The tip of master is the copy of `subject`, on top of `before`, the peer's commit
#[track_caller]
fn assert_landed_on(fixture: &Fixture, subject: &str, before: &str) {
  assert_eq!(git(&fixture.repo, &["log", "-1", "--format=%s"]), subject);
  assert_eq!(git(&fixture.repo, &["rev-parse", "HEAD^"]), before, "on top of the peer's commit");
}

/// Commit `file` in the lease at `path` as `subject`: its id
fn commit_in_lease(path: &str, subject: &str, file: &str) -> String {
  commit_in(path, subject, file);
  slot_git(path, &["rev-parse", "HEAD"])
}
