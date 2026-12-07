use bd_cli::fixture_test::{
  ACP_AGENT, ACP_HOST, LEDGER, LEDGER_TEST, MANAGER_TEST, PREFIX, assert_covered, bd_in, branch, commit_all, commit_changed_declaration, commit_changed_member,
  commit_dangling_reference, commit_override_of_overload, environment, file_commits, git, repo_on_baseline, repo_with_baseline, repo_with_commits, run_in, run_json, with_header,
  write,
};
use git_ops::revs::short_id;
use pretty_assertions::assert_eq;
use serde_json::{Value, json};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use test_utils::git_test_utils::TestRepo;
use test_utils::history::HistoryCommit;

/// `<mode>|<repository>|<plan file>` of `bd_check_in_a_child`
const CHILD_ENV: &str = "BD_CHECK_STDIN_CHILD";

/// `(a)` creates a file and changes it; `(c)` is unrelated
fn repo() -> (TestRepo, Vec<String>) {
  let commits = file_commits(&[
    ("(a) Add shared", "shared.txt", "one\n"),
    ("(a) Change shared", "shared.txt", "two\n"),
    ("(c) Add other", "other.txt", "x\n"),
  ]);
  repo_on_baseline(&[("README.md", "readme\n")], &commits, ".")
}

fn check(repo: &TestRepo, plan: &Value, extra: &[&str]) -> (i32, Value) {
  let file = tempfile::NamedTempFile::new().unwrap();
  std::fs::write(file.path(), plan.to_string()).unwrap();
  let mut args = vec!["check", "--plan", file.path().to_str().unwrap()];
  args.splice(0..0, extra.iter().copied());
  run_in(repo, &args)
}

/// The schema of `brd check` covers every field of `output`
fn assert_check_schema(repo: &TestRepo, output: &Value) {
  let (_, schema) = run_in(repo, &["schema", "--all"]);
  assert_covered(&schema["outputs"]["check"], &schema["outputs"]["check"], output, "check");
}

/// `commit_dangling_reference`, whose commit that changes the use changes another file too, so only the change of the
/// one file can move: `(the commit that moves the constant, the commit that changes the use)`
fn dangling_reference_in_two_files(repo: &TestRepo) -> (String, String) {
  let (removed_by, _) = commit_dangling_reference(repo);
  write(repo, "plugins/editor/tests/flow/Other.kt", "package flow\n");
  git(repo, &["add", "-A"]);
  git(repo, &["commit", "-q", "--amend", "--no-edit"]);
  (removed_by, repo.head())
}

/// A repository for stacked branches
fn stacked_repo() -> TestRepo {
  repo_with_baseline(&[("README.md", "readme\n")])
}

/// Write `content` to `path` and commit it
fn commit_file(repo: &TestRepo, subject: &str, path: &str, content: &str, time: i64) -> String {
  write(repo, path, content);
  commit_all(repo, subject, time)
}

/// Refs, notes and HEAD: a check changes none of them
fn state(repo: &TestRepo) -> (String, String, String) {
  (
    git(repo, &["for-each-ref", "--format=%(refname) %(objectname)"]),
    git(repo, &["notes", "list"]),
    repo.head(),
  )
}

#[test_log::test]
fn fix_finds_the_regroup_after_which_the_plan_applies_and_writes_nothing() {
  let (repo, ids) = repo();
  let before = state(&repo);
  // the plan sends the change of shared away from the commit that adds the file
  let (exit_code, output) = check(&repo, &json!({ "branches": { "b": [ids[1]] } }), &[]);
  assert_eq!((exit_code, output.get("fix")), (1, None), "{output}");
  let file = tempfile::NamedTempFile::new().unwrap();
  std::fs::write(file.path(), json!({ "branches": { "b": [ids[1]] } }).to_string()).unwrap();
  let (exit_code, output) = run_in(&repo, &["check", "--fix", "--plan", file.path().to_str().unwrap()]);
  assert_eq!(exit_code, 1, "the plan itself still conflicts: {output}");
  let fix = &output["fix"];
  assert_eq!(fix["search"], "complete", "{output}");
  let component = &fix["components"][0];
  assert_eq!(component["fixed"], json!(["b"]), "{output}");
  // the whole plan: the user's move and the fix on top of it
  let plan = &component["plan"];
  let (exit_code, checked) = check(&repo, plan, &[]);
  assert_eq!(exit_code, 0, "the fix applies: {plan} {checked}");
  assert_eq!(state(&repo), before, "a check with --fix writes objects only");
}

#[test_log::test]
fn a_conflicting_plan_names_the_commit_and_what_it_needs() {
  let (repo, ids) = repo();
  let before = state(&repo);
  let (exit_code, output) = check(&repo, &json!({ "branches": { "b": [ids[1]] } }), &[]);
  assert_eq!(exit_code, 1, "{output}");
  let base = git(&repo, &["rev-parse", "origin/master"]);
  assert_eq!(
    output,
    with_header(
      &repo,
      json!({
        "head": short_id(&ids[2]),
        "baseline": "origin/master",
        "base_commit": short_id(&base),
        "rewritten": 1,
        "ok": false,
        "branches": [
          { "name": "a", "built_on": null, "commit_count": 1, "result": "ok" },
          {
            "name": "b",
            "built_on": null,
            "commit_count": 1,
            "result": "conflict",
            "conflict": {
              "commit": short_id(&ids[1]),
              "subject": "(b) Change shared",
              "files": ["shared.txt"],
              "missing_commits": [short_id(&ids[0])],
            },
          },
          { "name": "c", "built_on": null, "commit_count": 1, "result": "ok" },
        ],
        "unassigned_count": 0,
      })
    )
  );
  assert_eq!(state(&repo), before, "a check writes objects only");
}

#[test_log::test]
fn stacking_resolves_the_conflict() {
  let (repo, ids) = repo();
  let before = state(&repo);
  let (exit_code, output) = check(&repo, &json!({ "branches": { "a/b": [ids[1]] } }), &[]);
  assert_eq!(exit_code, 0, "{output}");
  assert_eq!(output["ok"], json!(true));
  let b = output["branches"].as_array().unwrap().iter().find(|branch| branch["name"] == json!("b")).unwrap();
  assert_eq!((&b["parent"], &b["built_on"], &b["result"]), (&json!("a"), &json!("a"), &json!("ok")));
  assert_eq!(state(&repo), before);
}

#[test_log::test]
fn the_current_grouping_and_invalid_plans() {
  let (repo, ids) = repo();
  // no --plan: the current grouping
  let (exit_code, output) = run_in(&repo, &["check"]);
  assert_eq!((exit_code, &output["ok"], &output["rewritten"]), (0, &json!(true), &json!(0)), "{output}");

  let (exit_code, output) = check(&repo, &json!({ "branches": { "b": ["0123456789"] } }), &[]);
  assert_eq!((exit_code, &output["error"]["code"]), (2, &json!("not_ahead_of_baseline")));
  let (exit_code, output) = check(&repo, &json!({ "branches": { "b": [ids[0]] }, "unassign": [ids[0]] }), &[]);
  assert_eq!((exit_code, &output["error"]["code"]), (2, &json!("invalid_plan")));
}

/// An agent's or a CI's stdin is an open pipe that sends nothing: `brd check` without `--plan` never reads it
#[test_log::test]
fn without_a_plan_an_open_stdin_is_not_read() {
  let (repo, _) = repo();
  let mut child = check_in_a_child("current", repo.path(), Path::new(""));
  // open until the child ends: a read of it would never end
  let stdin = child.stdin.take().unwrap();
  let deadline = Instant::now() + Duration::from_mins(1);
  let status = loop {
    if let Some(status) = child.try_wait().unwrap() {
      break status;
    }
    if Instant::now() > deadline {
      child.kill().unwrap();
      panic!("brd check waits for its stdin");
    }
    std::thread::sleep(Duration::from_millis(20));
  };
  drop(stdin);
  assert!(status.success(), "{status}");
}

#[test_log::test]
fn a_plan_on_stdin_with_plan_dash_is_the_plan_of_a_file() {
  let (repo, ids) = repo();
  let plan = json!({ "branches": { "b": [ids[1]], "d": [ids[2]] } }).to_string();
  let file = tempfile::NamedTempFile::new().unwrap();
  std::fs::write(file.path(), &plan).unwrap();
  let mut child = check_in_a_child("dash", repo.path(), file.path());
  // the end of stdin ends the plan
  child.stdin.take().unwrap().write_all(plan.as_bytes()).unwrap();
  let status = child.wait().unwrap();
  assert!(status.success(), "{status}");
}

/// This test binary running only `bd_check_in_a_child` in `mode`, its stdin a pipe
fn check_in_a_child(mode: &str, repo: &Path, plan: &Path) -> std::process::Child {
  Command::new(std::env::current_exe().unwrap())
    .args(["--exact", "check_test::bd_check_in_a_child", "--nocapture"])
    .env(CHILD_ENV, format!("{mode}|{}|{}", repo.display(), plan.display()))
    .stdin(Stdio::piped())
    .spawn()
    .unwrap()
}

/// The child of `check_in_a_child`, `brd check` on the stdin of this process; does nothing in a normal run.
/// `current`: no `--plan`, the current grouping; `dash`: `--plan -` gives what `--plan <file>` gives
#[test_log::test]
fn bd_check_in_a_child() {
  let Ok(spec) = std::env::var(CHILD_ENV) else { return };
  let mut parts = spec.splitn(3, '|');
  let (mode, repo, plan) = (parts.next().unwrap(), Path::new(parts.next().unwrap()), parts.next().unwrap());
  let run = |args: &[&str]| run_json(&environment(repo), &[&["--prefix", PREFIX, "check"], args].concat());
  if mode == "current" {
    let (exit_code, output) = run(&[]);
    assert_eq!((exit_code, &output["ok"], &output["rewritten"]), (0, &json!(true), &json!(0)), "{output}");
  } else {
    // the plan, not the current grouping: b lacks the commit that adds its file
    let (exit_code, from_stdin) = run(&["--plan", "-"]);
    assert_eq!((exit_code, &from_stdin["rewritten"]), (1, &json!(2)), "{from_stdin}");
    assert_eq!((exit_code, from_stdin), run(&["--plan", plan]));
  }
}

#[test_log::test]
fn cached_check_equals_uncached() {
  let (repo, ids) = repo();
  let plan = json!({ "branches": { "b": [ids[1]], "d": [ids[2]] } });
  let (_, uncached) = check(&repo, &plan, &["--no-cache"]);
  let (_, cold) = check(&repo, &plan, &[]);
  let (_, warm) = check(&repo, &plan, &[]);
  assert_eq!(cold, uncached);
  assert_eq!(warm, uncached);
}

/// A plan file with the byte order mark that Windows PowerShell 5.1 writes
#[test_log::test]
fn a_plan_with_a_byte_order_mark_is_read() {
  let (repo, ids) = repo();
  let file = tempfile::NamedTempFile::new().unwrap();
  let plan = json!({ "branches": { "a": [ids[0], ids[1]], "c": [ids[2]] } });
  std::fs::write(file.path(), format!("\u{feff}{plan}")).unwrap();
  let (exit_code, output) = run_in(&repo, &["check", "--plan", file.path().to_str().unwrap()]);
  assert_eq!((exit_code, &output["ok"]), (0, &json!(true)), "{output}");
}

/// The Safe Push failure of 2026-10-16: git merges `fake-agent`, which moved a constant, but a file of its tree still
/// uses the old one; the commit that changes the use is in `lane-document`
#[test_log::test]
fn a_branch_that_removes_a_used_declaration_is_dangling_reference() {
  let repo = repo_with_baseline(&[("README.md", "readme\n")]);
  let (removed_by, fixed_by) = commit_dangling_reference(&repo);
  let before = state(&repo);

  let (exit_code, output) = run_in(&repo, &["check"]);
  assert_eq!(exit_code, 1, "{output}");
  assert_eq!(output["ok"], json!(false));
  let fake_agent = output["branches"].as_array().unwrap().iter().find(|branch| branch["name"] == json!("fake-agent")).unwrap();
  assert_eq!(
    fake_agent,
    &json!({
      "name": "fake-agent",
      "built_on": null,
      "commit_count": 1,
      "result": "dangling_reference",
      "dangling_references": [{
        "kind": "removed_declaration",
        "identifier": "CONTROL_URL_ENV",
        "file": ACP_HOST,
        "line": 7,
        "removed_by": short_id(&removed_by),
        "fixed_by": short_id(&fixed_by),
        "mutual": true,
        "via": "syntax_tree",
        "declared_in": { "file": ACP_AGENT, "line": 4 },
        "fix": { "kind": "move_commit", "branches": { "fake-agent": [short_id(&fixed_by)] } },
      }],
    })
  );
  assert_eq!(state(&repo), before, "a check changes no ref, note or HEAD");
  assert_check_schema(&repo, &output);

  // the fix in the same branch: ok
  let plan = json!({ "branches": { "fake-agent": [removed_by, fixed_by] } });
  let (exit_code, output) = check(&repo, &plan, &[]);
  assert_eq!(exit_code, 0, "{output}");
}

/// `--allow-dangling` counts a dangling reference as building, as `brd safe-push --allow-dangling` starts anyway: the
/// branch keeps its `result` and the reference, `ok` and the exit code take it; a conflict still fails. The change of
/// the use in `lane-document` imports the class `fake-agent` adds, a missing declaration, which `--allow-missing` takes
#[test_log::test]
fn allow_dangling_keeps_the_reference_and_exits_0() {
  let dangling = repo_with_baseline(&[("README.md", "readme\n")]);
  let (removed_by, _) = commit_dangling_reference(&dangling);

  let (exit_code, output) = run_in(&dangling, &["check", "--allow-dangling"]);
  assert_eq!((exit_code, &output["ok"]), (1, &json!(false)), "{output}");
  assert_eq!(branch(&output, "lane-document")["result"], json!("missing_declaration"), "{output}");
  let (exit_code, output) = run_in(&dangling, &["check", "--allow-dangling", "--allow-missing"]);
  assert_eq!((exit_code, &output["ok"]), (0, &json!(true)), "{output}");
  let fake_agent = branch(&output, "fake-agent");
  assert_eq!(fake_agent["result"], json!("dangling_reference"), "{output}");
  assert_eq!(fake_agent["dangling_references"][0]["removed_by"], json!(short_id(&removed_by)), "{output}");
  assert_check_schema(&dangling, &output);

  let (conflicting, ids) = repo();
  let plan = tempfile::NamedTempFile::new().unwrap();
  std::fs::write(plan.path(), json!({ "branches": { "b": [ids[1]] } }).to_string()).unwrap();
  let (exit_code, output) = run_in(&conflicting, &["check", "--allow-dangling", "--plan", plan.path().to_str().unwrap()]);
  assert_eq!((exit_code, &branch(&output, "b")["result"]), (1, &json!("conflict")), "{output}");
}

/// A branch that makes a function suspend, whose tree has a call of it that another branch deleted: the old form takes
/// the call and the new one doesn't, so it is a dangling reference of the kind `changed_declaration`
#[test_log::test]
fn a_branch_that_changes_a_used_declaration_is_dangling_reference() {
  let repo = repo_with_baseline(&[("README.md", "readme\n")]);
  let (deleted_by, changed_by) = commit_changed_declaration(&repo);
  let (exit_code, output) = run_in(&repo, &["check"]);
  assert_eq!(exit_code, 1, "{output}");
  assert_eq!(
    branch(&output, "suspend"),
    &json!({
      "name": "suspend",
      "built_on": null,
      "commit_count": 1,
      "result": "dangling_reference",
      "dangling_references": [{
        "kind": "changed_declaration",
        "identifier": "cleanup",
        "file": LEDGER_TEST,
        "line": 8,
        "removed_by": short_id(&changed_by),
        "fixed_by": short_id(&deleted_by),
        "via": "syntax_tree",
        "declared_in": { "file": LEDGER, "line": 4 },
      }],
    })
  );
  assert_eq!(branch(&output, "journey")["result"], json!("ok"), "{output}");
  assert_check_schema(&repo, &output);

  // the deletion in the same branch: ok
  let plan = json!({ "branches": { "suspend": [deleted_by, changed_by] } });
  let (exit_code, output) = check(&repo, &plan, &[]);
  assert_eq!(exit_code, 0, "{output}");
}

/// A changed return type, which the summary can't judge a use by: only a `possible_changed_declaration` warning, with
/// the commit that changed the use, and exit 0
#[test_log::test]
fn a_changed_return_type_is_a_possible_changed_declaration() {
  let repo = repo_with_baseline(&[("README.md", "readme\n")]);
  let (deleted_by, changed_by) = commit_changed_member(&repo, "fun cleanup(): Int");
  let (exit_code, output) = run_in(&repo, &["check"]);
  assert_eq!(exit_code, 0, "{output}");
  assert_eq!(branch(&output, "suspend")["result"], json!("ok"), "{output}");
  assert_eq!(
    output["warnings"],
    json!([{
      "kind": "possible_changed_declaration",
      "branch": "suspend",
      "identifier": "cleanup",
      "file": LEDGER_TEST,
      "line": 8,
      "removed_by": short_id(&changed_by),
      "fixed_by": short_id(&deleted_by),
      "via": "syntax_tree",
      "declared_in": { "file": LEDGER, "line": 4 },
    }])
  );
  assert_check_schema(&repo, &output);
}

/// The commit that changes the use changes another file too: the fix moves the change of the one file, and the command
/// as printed makes every branch build
#[test_log::test]
fn a_mutual_dangling_reference_is_fixed_by_the_move_hunk_it_names() {
  let repo = repo_with_baseline(&[("README.md", "readme\n")]);
  let brd = bd_in(&repo);
  let (removed_by, fixed_by) = dangling_reference_in_two_files(&repo);

  let (exit_code, output) = run_in(&repo, &["check"]);
  assert_eq!(exit_code, 1, "{output}");
  let fake_agent = branch(&output, "fake-agent");
  let command = format!("{brd} move-hunk {} {} {ACP_HOST}", short_id(&fixed_by), short_id(&removed_by));
  assert_eq!(fake_agent["dangling_references"][0]["fix"], json!({ "kind": "move_hunk", "command": command }));

  run_as_printed_and_check(&repo, &command);
}

/// Runs `command`, a `brd` command as `brd check` prints it, then `brd check`, which every branch passes
fn run_as_printed_and_check(repo: &TestRepo, command: &str) {
  // as printed: its `--prefix` too
  let args: Vec<&str> = command.strip_prefix("brd ").unwrap().split(' ').collect();
  let (exit_code, moved) = run_json(&environment(repo.path()), &args);
  assert_eq!(exit_code, 0, "{moved}");
  let (exit_code, output) = run_in(repo, &["check"]);
  assert_eq!((exit_code, &output["ok"]), (0, &json!(true)), "{output}");
}

/// A later commit of `lane-document` changes the use again: the move of the hunk would leave it without the lines it
/// changes, so `lane-document` would conflict. The trial build sees it, and no fix is offered (the incident of
/// 2026-10-17, where the printed `brd move-hunk` would have broken a branch)
#[test_log::test]
fn a_move_hunk_fix_that_breaks_another_branch_is_not_offered() {
  let repo = repo_with_baseline(&[("README.md", "readme\n")]);
  // the conflict after the move resolves by its words; without the resolve it stays a conflict of git
  git(&repo, &["config", "branchdeck.resolveByWords", "false"]);
  let (removed_by, fixed_by) = dangling_reference_in_two_files(&repo);
  let host = std::fs::read_to_string(repo.path().join(ACP_HOST)).unwrap();
  write(&repo, ACP_HOST, host.replace("CONTROL_URL_ENV to url", "CONTROL_URL_ENV to url, \"mode\" to \"lane\""));
  commit_all(&repo, "(lane-document) IJAI-9005 Pass the lane mode", 1_700_000_300);
  let before = state(&repo);

  let (exit_code, output) = run_in(&repo, &["check"]);
  assert_eq!(exit_code, 1, "{output}");
  let fake_agent = branch(&output, "fake-agent");
  assert_eq!(fake_agent["result"], json!("dangling_reference"), "{output}");
  assert_eq!(fake_agent["dangling_references"][0]["mutual"], json!(true));
  assert_eq!(fake_agent["dangling_references"][0].get("fix"), None, "{output}");
  // its change of the use imports the class fake-agent adds
  assert_eq!(branch(&output, "lane-document")["result"], json!("missing_declaration"));
  assert_eq!(state(&repo), before, "the trial moves no ref and writes no note");

  // what the trial saw: after the move, lane-document conflicts
  let (exit_code, moved) = run_in(&repo, &["move-hunk", &fixed_by, &removed_by, ACP_HOST]);
  assert_eq!(exit_code, 0, "{moved}");
  let (_, output) = run_in(&repo, &["check"]);
  assert_eq!(branch(&output, "lane-document")["result"], json!("conflict"), "{output}");
}

/// A use that no commit here changes: only possible, a warning, exit 0
#[test_log::test]
fn a_possible_dangling_reference_is_a_warning_and_exit_0() {
  let (repo, [base]) = repo_with_commits(
    &[("README.md", "readme\n")],
    &[HistoryCommit::new(
      "Add util",
      &[
        ("src/util/Util.kt", "package util\n\nfun controlUrl(): String = \"\"\n"),
        ("src/flow/Start.kt", "package flow\n\nfun start() = 1\n"),
      ],
    )
    .at(1_700_000_050)],
  );
  git(&repo, &["update-ref", "refs/remotes/origin/master", &base]);
  let removed_by = {
    write(&repo, "src/util/Util.kt", "package util\n");
    commit_all(&repo, "(cleanup) Drop controlUrl", 1_700_000_100)
  };
  // another branch adds a use: HEAD has it too, and nothing removes it
  write(&repo, "src/flow/Start.kt", "package flow\n\nfun start() = util.controlUrl()\n");
  commit_all(&repo, "(flow) Use controlUrl", 1_700_000_200);
  // HEAD is broken too, so no dangling reference: the split adds no failure
  let (exit_code, output) = run_in(&repo, &["check"]);
  assert_eq!((exit_code, output.get("warnings")), (0, None), "{output}");

  // a use on the baseline after the base: Patronus merges onto it
  git(&repo, &["checkout", "-q", "-b", "upstream", &base]);
  write(&repo, "src/flow/Late.kt", "package flow\n\nfun late() = util.controlUrl()\n");
  let upstream = commit_all(&repo, "Use it late", 1_700_000_300);
  git(&repo, &["checkout", "-q", "master"]);
  git(&repo, &["update-ref", "refs/remotes/origin/master", &upstream]);
  let (exit_code, output) = run_in(&repo, &["check"]);
  assert_eq!(exit_code, 0, "{output}");
  assert_eq!(
    output["warnings"],
    json!([{
      "kind": "possible_dangling_reference",
      "branch": "cleanup",
      "identifier": "controlUrl",
      "file": "src/flow/Late.kt",
      "line": 3,
      "removed_by": short_id(&removed_by),
      "on_baseline": true,
      "via": "syntax_tree",
      "declared_in": { "file": "src/util/Util.kt", "line": 3 },
    }])
  );
}

#[test_log::test]
fn check_build_runs_the_command_on_each_branch_tree() {
  let (repo, _) = repo();
  // each tree has its own files: `(a)` has shared.txt, `(c)` doesn't; each command in the syntax of the shell brd runs
  let shared = if cfg!(windows) {
    "if exist shared.txt (echo %BD_BRANCH%) else (exit 1)"
  } else {
    "test -f shared.txt && echo \"$BD_BRANCH\""
  };
  let (exit_code, output) = run_in(&repo, &["check", "--build", shared]);
  assert_eq!(exit_code, 1, "{output}");
  let results: Vec<(&Value, &Value, &Value)> = output["branches"]
    .as_array()
    .unwrap()
    .iter()
    .map(|branch| (&branch["name"], &branch["result"], &branch["build"]["exit_code"]))
    .collect();
  assert_eq!(results, [(&json!("a"), &json!("ok"), &json!(0)), (&json!("c"), &json!("build_failed"), &json!(1))]);
  assert_eq!(output["ok"], json!(false));

  // --build-paths extracts only those paths, and the output of a failure is kept
  let list = if cfg!(windows) { "dir /b & exit 3" } else { "ls; exit 3" };
  let (exit_code, output) = run_in(&repo, &["check", "--build", list, "--build-paths", "other.txt"]);
  assert_eq!(exit_code, 1, "{output}");
  let c = output["branches"].as_array().unwrap().iter().find(|branch| branch["name"] == json!("c")).unwrap();
  assert_eq!(c["build"], json!({ "exit_code": 3, "output": "other.txt" }));
}

/// A file outside the trees that a build command appends a line to per run (`sh` and `cmd` alike): the runs are its lines.
/// Its quoted path also checks that cmd gets the command line as written, with its quotes
struct BuildRuns {
  _dir: tempfile::TempDir,
  path: std::path::PathBuf,
}

impl BuildRuns {
  fn new() -> Self {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("runs");
    Self { _dir: dir, path }
  }

  /// The command that counts a run, then exits with `exit_code`
  fn command(&self, exit_code: i32) -> String {
    let count = format!("echo run >> \"{}\"", self.path.display());
    if exit_code == 0 { count } else { format!("{count} && exit {exit_code}") }
  }

  fn count(&self) -> usize {
    std::fs::read_to_string(&self.path).map_or(0, |text| text.lines().count())
  }
}

/// `(name, result, build.cached)` of each branch of a `brd check --build` output
fn build_results(output: &Value) -> Vec<(String, String, bool)> {
  output["branches"]
    .as_array()
    .unwrap()
    .iter()
    .map(|branch| {
      let name = branch["name"].as_str().unwrap().to_string();
      let result = branch["result"].as_str().unwrap().to_string();
      (name, result, branch["build"]["cached"] == json!(true))
    })
    .collect()
}

fn results(expected: &[(&str, &str, bool)]) -> Vec<(String, String, bool)> {
  expected
    .iter()
    .map(|(name, result, cached)| ((*name).to_string(), (*result).to_string(), *cached))
    .collect()
}

#[test_log::test]
fn a_build_that_passed_on_a_tree_is_not_run_again() {
  let (repo, _) = repo();
  let runs = BuildRuns::new();
  let command = runs.command(0);
  let (exit_code, output) = run_in(&repo, &["check", "--build", &command]);
  assert_eq!((exit_code, runs.count()), (0, 2), "{output}");
  assert_eq!(build_results(&output), results(&[("a", "ok", false), ("c", "ok", false)]));

  let (exit_code, output) = run_in(&repo, &["check", "--build", &command]);
  assert_eq!((exit_code, runs.count()), (0, 2), "{output}");
  assert_eq!(build_results(&output), results(&[("a", "ok", true), ("c", "ok", true)]));
  assert_eq!(branch(&output, "a")["build"], json!({ "exit_code": 0, "cached": true }));
  assert_check_schema(&repo, &output);

  // a new commit of the same tree (`BD_COMMIT` differs) is the same build; a changed tree is another
  git(&repo, &["commit", "-q", "--amend", "-m", "(c) Add the other file"]);
  let (_, output) = run_in(&repo, &["check", "--build", &command]);
  assert_eq!((runs.count(), build_results(&output)), (2, results(&[("a", "ok", true), ("c", "ok", true)])));
  commit_file(&repo, "(c) Change other", "other.txt", "y\n", 1_700_000_400);
  let (_, output) = run_in(&repo, &["check", "--build", &command]);
  assert_eq!((runs.count(), build_results(&output)), (3, results(&[("a", "ok", true), ("c", "ok", false)])));

  // with --build-paths only the extracted objects count: `(a)` lacks other.txt, so its new file changes nothing
  let (_, output) = run_in(&repo, &["check", "--build", &command, "--build-paths", "other.txt"]);
  assert_eq!((runs.count(), build_results(&output)), (5, results(&[("a", "ok", false), ("c", "ok", false)])));
  commit_file(&repo, "(a) Add more", "more.txt", "more\n", 1_700_000_500);
  let (_, output) = run_in(&repo, &["check", "--build", &command, "--build-paths", "other.txt"]);
  assert_eq!((runs.count(), build_results(&output)), (5, results(&[("a", "ok", true), ("c", "ok", true)])));

  // --no-cache neither reads nor writes the passes
  let (_, output) = run_in(&repo, &["--no-cache", "check", "--build", &command]);
  assert_eq!((runs.count(), build_results(&output)), (7, results(&[("a", "ok", false), ("c", "ok", false)])));
}

#[test_log::test]
fn a_failed_build_runs_again() {
  let (repo, _) = repo();
  let runs = BuildRuns::new();
  let command = runs.command(1);
  for count in [2, 4] {
    let (exit_code, output) = run_in(&repo, &["check", "--build", &command]);
    assert_eq!((exit_code, runs.count()), (1, count), "{output}");
    assert_eq!(build_results(&output), results(&[("a", "build_failed", false), ("c", "build_failed", false)]));
  }
}

/// `BD_BRANCH` is part of the key: another branch whose extracted objects are the same (README.md of the baseline) runs
#[test_log::test]
fn a_build_of_another_branch_with_the_same_tree_runs() {
  let repo = repo_with_baseline(&[("README.md", "readme\n")]);
  commit_file(&repo, "(a) Add shared", "shared.txt", "one\n", 1_700_000_000);
  let runs = BuildRuns::new();
  let command = runs.command(0);
  let build = ["check", "--build", command.as_str(), "--build-paths", "README.md"];
  let (_, output) = run_in(&repo, &build);
  assert_eq!((runs.count(), build_results(&output)), (1, results(&[("a", "ok", false)])));

  commit_file(&repo, "(c) Add other", "other.txt", "x\n", 1_700_000_100);
  let (_, output) = run_in(&repo, &build);
  assert_eq!((runs.count(), build_results(&output)), (2, results(&[("a", "ok", true), ("c", "ok", false)])));
  let (_, output) = run_in(&repo, &build);
  assert_eq!((runs.count(), build_results(&output)), (2, results(&[("a", "ok", true), ("c", "ok", true)])));
}

#[test_log::test]
fn rebuild_runs_the_command_on_a_cached_tree() {
  let (repo, _) = repo();
  let runs = BuildRuns::new();
  let command = runs.command(0);
  run_in(&repo, &["check", "--build", &command]);
  let (_, output) = run_in(&repo, &["check", "--build", &command]);
  assert_eq!((runs.count(), build_results(&output)), (2, results(&[("a", "ok", true), ("c", "ok", true)])));

  let (_, output) = run_in(&repo, &["check", "--build", &command, "--rebuild"]);
  assert_eq!((runs.count(), build_results(&output)), (4, results(&[("a", "ok", false), ("c", "ok", false)])));
  let (_, output) = run_in(&repo, &["check", "--build", &command]);
  assert_eq!((runs.count(), build_results(&output)), (4, results(&[("a", "ok", true), ("c", "ok", true)])));
}

/// A parent that needs a commit of its own child: `brd check` names the case and the fixes that build, each one a plan
/// for `brd group`
#[test_log::test]
fn a_parent_that_needs_its_child_is_an_inverted_stack() {
  let repo = stacked_repo();
  let child_commit = commit_file(&repo, "(a/b) Add shared", "shared.txt", "one\n", 1_700_000_100);
  let parent_commit = commit_file(&repo, "(a) Change shared", "shared.txt", "two\n", 1_700_000_200);
  commit_file(&repo, "(a) Add own", "own.txt", "own\n", 1_700_000_300);

  let (exit_code, output) = run_in(&repo, &["check"]);
  assert_eq!(exit_code, 1, "{output}");
  let a = branch(&output, "a");
  assert_eq!(a["conflict"]["missing_commits"], json!([short_id(&child_commit)]));
  assert_eq!(
    a["inverted_stack"],
    json!({
      "branch": "a",
      "child": "b",
      "needs": [{ "commit": short_id(&parent_commit), "needs": short_id(&child_commit) }],
      "fixes": [
        { "kind": "move_to_child", "branches": { "a/b": [short_id(&parent_commit)] } },
        { "kind": "swap", "branches": { "b/a": [] }, "unstack": ["b"] },
      ],
    })
  );
  assert_check_schema(&repo, &output);

  // each fix, applied as printed, builds
  let head = repo.head();
  for fix in a["inverted_stack"]["fixes"].as_array().unwrap() {
    git(&repo, &["reset", "-q", "--hard", &head]);
    let mut plan = fix.clone();
    plan.as_object_mut().unwrap().remove("kind");
    let file = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(file.path(), plan.to_string()).unwrap();
    let (exit_code, grouped) = run_in(&repo, &["group", "--plan", file.path().to_str().unwrap()]);
    assert_eq!(exit_code, 0, "{fix}: {grouped}");
    let (exit_code, output) = run_in(&repo, &["check"]);
    assert_eq!((exit_code, &output["ok"]), (0, &json!(true)), "{fix}: {output}");
  }
}

/// Neither fix builds both: the parent's next commit needs the one that would move into the child, and the child needs
/// a commit of the parent. The case is named with the reason instead of an empty list alone
#[test_log::test]
fn an_inverted_stack_that_no_fix_builds_says_why() {
  let repo = stacked_repo();
  let child_commit = commit_file(&repo, "(a/b) Add shared", "shared.txt", "one\n", 1_700_000_100);
  commit_file(&repo, "(a) Add own", "own.txt", "own\n", 1_700_000_150);
  let parent_commit = commit_file(&repo, "(a) Change shared", "shared.txt", "two\n", 1_700_000_200);
  commit_file(&repo, "(a) Change shared again", "shared.txt", "three\n", 1_700_000_250);
  commit_file(&repo, "(a/b) Change own", "own.txt", "own 2\n", 1_700_000_300);

  let (exit_code, output) = run_in(&repo, &["check"]);
  assert_eq!(exit_code, 1, "{output}");
  assert_eq!(
    branch(&output, "a")["inverted_stack"],
    json!({
      "branch": "a",
      "child": "b",
      "needs": [{ "commit": short_id(&parent_commit), "needs": short_id(&child_commit) }],
      "fixes": [],
      "reason": "neither moving its commits into the child nor stacking it on the child builds both: `brd check --fix` searches the regroups",
    }),
    "{output}"
  );
}

/// The incident as it was: `lane-document` stacked on `fake-agent`, whose build needs the child's change of the use.
/// The change needs the class the parent adds, so the parent can't stack on the child: no swap is offered
#[test_log::test]
fn a_mutual_dangling_reference_of_a_stack_is_an_inverted_stack_without_a_swap() {
  let repo = stacked_repo();
  let (_, fixed_by) = commit_dangling_reference(&repo);
  let plan = json!({ "branches": { "fake-agent/lane-document": [fixed_by] } });
  let (exit_code, output) = check(&repo, &plan, &[]);
  assert_eq!(exit_code, 1, "{output}");
  let fake_agent = branch(&output, "fake-agent");
  assert_eq!(fake_agent["result"], json!("dangling_reference"));
  assert_eq!(fake_agent["inverted_stack"]["child"], json!("lane-document"));

  assert!(
    !fake_agent["inverted_stack"]["fixes"]
      .as_array()
      .unwrap()
      .iter()
      .map(|fix| &fix["kind"])
      .any(|kind| kind == &json!("swap")),
    "{output}"
  );
}

/// The crate of develar/branch-deck#251 before the range: `TOO_BIG` private in `src/socket.rs`
const AIR_PAGE: [(&str, &str); 5] = [
  ("README.md", "readme\n"),
  ("page/Cargo.toml", "[package]\nname = \"air-page\"\nversion = \"0.1.0\"\n"),
  ("page/src/lib.rs", "pub mod native;\npub mod socket;\n\n#[cfg(test)]\nmod tests;\n"),
  ("page/src/socket.rs", "pub const CLOSE_LINGER: u64 = 1;\n\nconst TOO_BIG: u16 = 1009;\n"),
  ("page/src/tests.rs", "mod pump;\n"),
];

/// The stack of develar/branch-deck#251: `b` (`native-webview`) on `a` (`a2ui-v1`); the commit of `b` makes `TOO_BIG`
/// `pub` beside a change of another file, and a later commit of `a` uses it from the module of a test. The ids of the
/// two commits
fn commit_visibility_cycle(repo: &TestRepo) -> (String, String) {
  write(repo, "page/src/socket.rs", "pub const CLOSE_LINGER: u64 = 1;\n\npub const TOO_BIG: u16 = 1009;\n");
  write(repo, "page/src/native.rs", "pub fn native() -> u8 {\n  1\n}\n");
  let widens = commit_all(repo, "(a/b) Serve the native page", 1_700_000_100);
  commit_file(repo, "(a) Add the frame", "page/src/frame.rs", "pub fn frame() -> u8 {\n  2\n}\n", 1_700_000_150);
  let uses = commit_file(
    repo,
    "(a) Test the pump",
    "page/src/tests/pump.rs",
    "use crate::socket::{CLOSE_LINGER, TOO_BIG};\n\nfn pump() -> u16 {\n  TOO_BIG\n}\n",
    1_700_000_200,
  );
  (widens, uses)
}

/// The Safe Push failure of develar/branch-deck#251: the parent uses an item that only a commit of its child makes
/// `pub`. `brd check` names the missing declaration with the file whose change it needs, and the inverted stack with
/// what the parent needs and the fixes a trial build proves: the commit of the use into the child, the parent on the
/// child, and the change of `socket.rs` into the commit of the use, which, run as printed, makes every branch build
#[test_log::test]
fn a_parent_that_needs_its_childs_visibility_is_an_inverted_stack_with_a_hunk_to_move() {
  let repo = repo_with_baseline(&AIR_PAGE);
  let brd = bd_in(&repo);
  let (widens, uses) = commit_visibility_cycle(&repo);

  let (exit_code, output) = run_in(&repo, &["check"]);
  assert_eq!(exit_code, 1, "{output}");
  let a = branch(&output, "a");
  assert_eq!(a["result"], json!("missing_declaration"), "{output}");
  assert_eq!(
    output["missing_declarations"],
    json!([{
      "branch": "a",
      "identifier": "TOO_BIG",
      "file": "page/src/tests/pump.rs",
      "line": 1,
      "used_by": short_id(&uses),
      "declared_by": short_id(&widens),
      "change_file": "page/src/socket.rs",
      "declared_in": "b",
      "evidence": "import",
    }])
  );
  let command = format!("{brd} move-hunk {} {} page/src/socket.rs", short_id(&widens), short_id(&uses));
  assert_eq!(
    a["inverted_stack"],
    json!({
      "branch": "a",
      "child": "b",
      "needs": [{ "commit": short_id(&uses), "needs": short_id(&widens), "file": "page/src/socket.rs" }],
      "fixes": [
        { "kind": "move_to_child", "branches": { "a/b": [short_id(&uses)] } },
        { "kind": "swap", "branches": { "b/a": [] }, "unstack": ["b"] },
        { "kind": "move_hunk", "command": command },
      ],
    }),
    "{output}"
  );
  assert_check_schema(&repo, &output);

  run_as_printed_and_check(&repo, &command);
}

/// The commit of the child changes only the file the parent needs: it moves into the parent, a fix of the plan
#[test_log::test]
fn a_childs_commit_of_only_the_needed_file_moves_into_the_parent() {
  let repo = repo_with_baseline(&AIR_PAGE);
  let widens = commit_file(
    &repo,
    "(a/b) Open the close codes",
    "page/src/socket.rs",
    "pub const CLOSE_LINGER: u64 = 1;\n\npub const TOO_BIG: u16 = 1009;\n",
    1_700_000_100,
  );
  commit_file(
    &repo,
    "(a/b) Serve the native page",
    "page/src/native.rs",
    "pub fn native() -> u8 {\n  1\n}\n",
    1_700_000_120,
  );
  commit_file(&repo, "(a) Add the frame", "page/src/frame.rs", "pub fn frame() -> u8 {\n  2\n}\n", 1_700_000_150);
  commit_file(
    &repo,
    "(a) Test the pump",
    "page/src/tests/pump.rs",
    "use crate::socket::{CLOSE_LINGER, TOO_BIG};\n\nfn pump() -> u16 {\n  TOO_BIG\n}\n",
    1_700_000_200,
  );

  let (exit_code, output) = run_in(&repo, &["check"]);
  assert_eq!(exit_code, 1, "{output}");
  let fixes = branch(&output, "a")["inverted_stack"]["fixes"].clone();
  assert!(
    fixes
      .as_array()
      .unwrap()
      .contains(&json!({ "kind": "move_to_parent", "branches": { "a": [short_id(&widens)] } })),
    "{output}"
  );
  assert!(!fixes.as_array().unwrap().iter().any(|fix| fix["kind"] == json!("move_hunk")), "{output}");
}

/// The output of `brd check`, which fails (exit 1) and finds `branch` `missing_declaration`
fn check_missing(repo: &TestRepo, branch_name: &str) -> Value {
  let (exit_code, output) = run_in(repo, &["check"]);
  assert_eq!((exit_code, &output["ok"]), (1, &json!(false)), "{output}");
  assert_eq!(branch(&output, branch_name)["result"], json!("missing_declaration"));
  output
}

/// `src/channel/open.rs` of the crate `air-apps` with `connect_page` of `parameters`, a method of `Apps`
fn apps_open(parameters: &str) -> String {
  format!("pub(crate) struct Apps;\n\nimpl Apps {{\n  pub(crate) fn connect_page(&self, {parameters}) -> u8 {{\n    1\n  }}\n}}\n")
}

/// `gate` calls a method on a value with the two arguments that only the form `arity` gives the method takes: rustc
/// fails with E0061 on `gate` alone, so the call is a missing declaration of the commit that changes the method
#[test_log::test]
fn a_rust_method_call_that_only_another_branchs_arity_takes_is_a_missing_declaration() {
  let crate_dir = "plugins/air/native/air-apps";
  let open = format!("{crate_dir}/src/channel/open.rs");
  let page_calls = format!("{crate_dir}/src/channel/tests/page_calls.rs");
  let repo = repo_with_baseline(&[
    (&format!("{crate_dir}/Cargo.toml"), "[package]\nname = \"air-apps\"\n"),
    (&format!("{crate_dir}/src/lib.rs"), "mod channel;\n"),
    (&format!("{crate_dir}/src/channel.rs"), "mod open;\n#[cfg(test)]\nmod tests;\n"),
    (&open, &apps_open("ticket: &str")),
  ]);
  let declares = commit_file(&repo, "(arity) Open a page by its instance", &open, &apps_open("apps: &str, instance: &str"), 1_700_000_100);
  let uses = commit_file(
    &repo,
    "(gate) Call the page of the review",
    &page_calls,
    "#[test]\nfn opens() {\n  let mut runner = Runner::new(World::new());\n  let _ = runner.world.apps.connect_page(APPS, \"review:2\");\n}\n",
    1_700_000_200,
  );

  let output = check_missing(&repo, "gate");
  assert_eq!(
    output["missing_declarations"],
    json!([{
      "branch": "gate",
      "identifier": "connect_page",
      "file": page_calls,
      "line": 4,
      "used_by": short_id(&uses),
      "declared_by": short_id(&declares),
      "change_file": open,
      "declared_in": "arity",
      "evidence": "method_arity",
    }])
  );
}

/// `src/table.rs` of the crate `crate-a` with `Table`, whose `impl` holds `methods`
fn host_table(methods: &str) -> String {
  format!("pub struct Table;\n\nimpl Table {{\n  pub fn rows(&self) -> u8 {{\n    1\n  }}\n{methods}}}\n")
}

/// `lazy` calls a method on a parameter of a type of the crate `crate-a` that `typed` adds to the type: rustc fails
/// with E0599 on `lazy` alone (no method named `part`), so the call is a missing declaration of the commit that adds
/// the method
#[test_log::test]
fn a_rust_method_call_on_a_typed_parameter_of_a_method_another_branch_adds_is_a_missing_declaration() {
  let host = "crate-a";
  let ide = "crate-b";
  let table = format!("{host}/src/table.rs");
  let waits = format!("{ide}/src/waits.rs");
  let repo = repo_with_baseline(&[
    (&format!("{host}/Cargo.toml"), "[package]\nname = \"crate-a\"\n"),
    (&format!("{host}/src/lib.rs"), "pub mod table;\n"),
    (&table, &host_table("")),
    (&format!("{ide}/Cargo.toml"), "[package]\nname = \"crate-b\"\n"),
    (&format!("{ide}/src/lib.rs"), "mod waits;\n"),
  ]);
  let part = "  pub fn part(&self, name: &str) -> Option<u8> {\n    None\n  }\n";
  let declares = commit_file(&repo, "(typed) Read the table ops", &table, &host_table(part), 1_700_000_100);
  let uses = commit_file(
    &repo,
    "(lazy) Show the status",
    &waits,
    "pub(crate) fn status(parts: &crate_a::table::Table, needed: bool) -> bool {\n  let shown = parts.part(\"status\");\n  needed && shown.is_some()\n}\n",
    1_700_000_200,
  );

  let output = check_missing(&repo, "lazy");
  assert_eq!(
    output["missing_declarations"],
    json!([{
      "branch": "lazy",
      "identifier": "part",
      "file": waits,
      "line": 2,
      "used_by": short_id(&uses),
      "declared_by": short_id(&declares),
      "change_file": table,
      "declared_in": "typed",
      "evidence": "receiver",
    }])
  );
}

/// `flow` imports a function that `util` adds: git builds both, and the check names the name `flow` misses, which fails
/// `flow` and `ok` (`missing_declaration`, exit 1); `--allow-missing` keeps the result and exits 0. With the symbols on
/// report only it says nothing
#[test_log::test]
fn a_branch_that_uses_a_name_another_branch_adds_is_a_missing_declaration() {
  let repo = repo_with_baseline(&[("README.md", "readme\n")]);
  let declares = commit_file(
    &repo,
    "(util) Add controlUrl",
    "src/a/Util.kt",
    "package a\n\nfun controlUrl(): String = \"\"\n",
    1_700_000_100,
  );
  let uses = commit_file(
    &repo,
    "(flow) Start with controlUrl",
    "src/b/Use.kt",
    "package b\n\nimport a.controlUrl\n\nfun start() = controlUrl()\n",
    1_700_000_200,
  );

  let output = check_missing(&repo, "flow");
  assert_eq!(branch(&output, "util")["result"], json!("ok"));
  assert_eq!(
    output["missing_declarations"],
    json!([{
      "branch": "flow",
      "identifier": "controlUrl",
      "file": "src/b/Use.kt",
      "line": 3,
      "used_by": short_id(&uses),
      "declared_by": short_id(&declares),
      "change_file": "src/a/Util.kt",
      "declared_in": "util",
      "evidence": "import",
    }])
  );
  assert_check_schema(&repo, &output);

  let (exit_code, output) = run_in(&repo, &["check", "--allow-missing"]);
  assert_eq!((exit_code, &output["ok"]), (0, &json!(true)), "{output}");
  assert_eq!(branch(&output, "flow")["result"], json!("missing_declaration"));

  git(&repo, &["config", "branchdeck.symbols", "report"]);
  let (exit_code, output) = run_in(&repo, &["check"]);
  assert_eq!((exit_code, output.get("missing_declarations")), (0, None), "{output}");
}

/// The Safe Push of genui-flakes (2026-11-22): `a2ui` gives a test the plain import of `JBPanelWithEmptyText`, a type of
/// the platform outside the range, and a use; `flakes` adds a bare use in another hunk of the file. git builds both,
/// and the check names the import `flakes` misses (`missing_declaration`, evidence `import`), which fails the check
#[test_log::test]
fn a_branch_that_uses_a_plain_import_another_branch_adds_is_a_missing_declaration() {
  let test = "impl/testSrc/p/RendererTest.kt";
  let class = |imports: &str, after_first: &str, after_third: &str| {
    format!("package p\n{imports}\nclass RendererTest {{\n  fun first() = 1\n{after_first}\n  fun second() = 2\n\n  fun third() = 3\n{after_third}}}\n")
  };
  let import = "\nimport com.intellij.ui.components.JBPanelWithEmptyText\n";
  let panel = "\n  fun panel() = JBPanelWithEmptyText()\n";
  let repo = repo_with_baseline(&[(test, &class("", "", ""))]);
  let imports = commit_file(&repo, "(a2ui) Render the panel", test, &class(import, panel, ""), 1_700_000_100);
  let warm_up = "\n  fun warmUp() {\n    JBPanelWithEmptyText().emptyText.text = \"warm-up\"\n  }\n";
  let uses = commit_file(&repo, "(flakes) Warm up the panel", test, &class(import, panel, warm_up), 1_700_000_200);

  let (exit_code, output) = run_in(&repo, &["check"]);
  assert_eq!((exit_code, &output["ok"]), (1, &json!(false)), "{output}");
  assert_eq!(branch(&output, "flakes")["result"], json!("missing_declaration"), "{output}");
  assert_eq!(branch(&output, "a2ui")["result"], json!("ok"), "{output}");
  assert_eq!(
    output["missing_declarations"],
    json!([{
      "branch": "flakes",
      "identifier": "JBPanelWithEmptyText",
      "file": test,
      "line": 15,
      "used_by": short_id(&uses),
      "declared_by": short_id(&imports),
      "change_file": test,
      "declared_in": "a2ui",
      "evidence": "import",
    }])
  );
  assert_check_schema(&repo, &output);
}

/// The Safe Push failure of 2026-10-17: `xyz` overrides an overload that `abc` adds, git builds both, and the check
/// names the overload `xyz` misses, by the evidence of the override, which fails the check
#[test_log::test]
fn an_override_of_another_branchs_overload_is_a_missing_declaration() {
  let repo = repo_with_baseline(&[("README.md", "readme\n")]);
  let (declares, overrides) = commit_override_of_overload(&repo);

  let (exit_code, output) = run_in(&repo, &["check"]);
  assert_eq!((exit_code, &output["ok"]), (1, &json!(false)), "{output}");
  assert_eq!(
    output["missing_declarations"],
    json!([{
      "branch": "xyz",
      "identifier": "buttons",
      "file": MANAGER_TEST,
      "line": 7,
      "used_by": short_id(&overrides),
      "declared_by": short_id(&declares),
      "change_file": "impl/src/p/Manager.kt",
      "declared_in": "abc",
      "evidence": "override",
    }])
  );
  assert_check_schema(&repo, &output);
}

#[test_log::test]
fn a_fix_out_of_time_says_budget_and_the_trial_limit_needs_fix() {
  let (repo, ids) = repo();
  let file = tempfile::NamedTempFile::new().unwrap();
  std::fs::write(file.path(), json!({ "branches": { "b": [ids[1]] } }).to_string()).unwrap();
  let plan = file.path().to_str().unwrap();
  let (exit_code, output) = run_in(&repo, &["check", "--fix", "--time-budget", "0", "--plan", plan]);
  assert_eq!(exit_code, 1, "{output}");
  assert_eq!((&output["fix"]["search"], &output["fix"]["trials"]), (&json!("budget"), &json!(0)), "{output}");
  assert_eq!(output["fix"]["unresolved"], json!(["b"]), "{output}");
  assert_check_schema(&repo, &output);

  // the first candidate, `b` restacked on `a`, is the fix: one trial completes the search
  let (exit_code, output) = run_in(&repo, &["check", "--fix", "--max-trials", "1", "--plan", plan]);
  assert_eq!(exit_code, 1, "{output}");
  assert_eq!((&output["fix"]["search"], &output["fix"]["trials"]), (&json!("complete"), &json!(1)), "{output}");
  assert_eq!(output["fix"]["components"][0]["steps"], json!([{ "fixes": "b", "kind": "restack", "to": "a" }]), "{output}");

  let (exit_code, output) = run_in(&repo, &["check", "--max-trials", "1", "--plan", plan]);
  assert_eq!((exit_code, &output["error"]["code"]), (2, &json!("invalid_arguments")), "{output}");
}
