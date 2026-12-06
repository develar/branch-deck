use bd_cli::fixture_test::{assert_covered, assert_error, environment, file_commits, git, hold_the_lock, repo_on_baseline, run_in, run_json, write};
use git_ops::revs::short_id;
use pretty_assertions::assert_eq;
use serde_json::json;
use test_utils::git_test_utils::TestRepo;

/// `(auth) Add a`, `(ui) Add b` and `(auth) Add c` ahead of `origin/master`, each adding its file; the ids, oldest first
fn repo() -> (TestRepo, Vec<String>) {
  repo_on_baseline(
    &[("README.md", "readme\n")],
    &file_commits(&[("(auth) Add a", "a.txt", "a\n"), ("(ui) Add b", "b.txt", "b\n"), ("(auth) Add c", "c.txt", "c\n")]),
    ".",
  )
}

fn subjects(repo: &TestRepo) -> String {
  git(repo, &["log", "--format=%s", "origin/master..HEAD"])
}

/// `brd fixup <target>` commits what the index stages as `(prefix) fixup! <subject>` of its target, by an id or a
/// revision; its dry run writes nothing; the index and the working tree stay as they were
#[test_log::test]
fn fixup_commits_the_staged_change_and_its_dry_run_writes_nothing() {
  let (repo, ids) = repo();
  let head = repo.head();
  write(&repo, "a.txt", "a fixed\n");
  git(&repo, &["add", "a.txt"]);
  write(&repo, "b.txt", "b in progress\n");

  let (exit_code, output) = run_in(&repo, &["fixup", "HEAD~2", "--dry-run"]);
  assert_eq!(exit_code, 0, "{output}");
  assert_eq!(
    (&output["dry_run"], &output["subject"], &output["target"], &output["new_head"], output.get("commit")),
    (&json!(true), &json!("(auth) fixup! Add a"), &json!(short_id(&ids[0])), &json!(short_id(&head)), None),
    "{output}"
  );
  assert_eq!(repo.head(), head);

  let (exit_code, output) = run_in(&repo, &["fixup", short_id(&ids[0]), "--expect-head", "HEAD"]);
  assert_eq!(exit_code, 0, "{output}");
  assert_eq!(subjects(&repo), "(auth) fixup! Add a\n(auth) Add c\n(ui) Add b\n(auth) Add a");
  assert_eq!((&output["commit"], &output["previous_head"]), (&json!(short_id(&repo.head())), &json!(short_id(&head))));
  assert_eq!(git(&repo, &["status", "--porcelain"]), "M b.txt");
  let (_, schema) = run_json(&environment(repo.path()), &["schema", "--all"]);
  assert_covered(&schema["outputs"]["fixup"], &schema["outputs"]["fixup"], &output, "fixup");
}

/// `brd fixup --fold` folds the new fixup into its target at once: the target has the change, HEAD's tree is the tree
/// of the fixup commit, and the undo token of the fold restores the fixup commit; a fold that conflicts leaves the
/// fixup commit and says why in `after_error`
#[test_log::test]
fn fixup_fold_folds_the_fixup_into_its_target() {
  let (repo, ids) = repo();
  write(&repo, "a.txt", "a fixed\n");
  git(&repo, &["add", "a.txt"]);

  let (exit_code, output) = run_in(&repo, &["fixup", &ids[0], "--fold"]);
  assert_eq!(exit_code, 0, "{output}");
  assert_eq!(subjects(&repo), "(auth) Add c\n(ui) Add b\n(auth) Add a");
  assert_eq!(git(&repo, &["show", "HEAD~2:a.txt"]), "a fixed");
  let fixup_commit = output["commit"].as_str().unwrap().to_string();
  assert_eq!(output["new_head"], json!(short_id(&repo.head())));
  let token = output["fold"]["undo_token"].as_str().unwrap();
  let (exit_code, undo) = run_in(&repo, &["undo", token]);
  assert_eq!(exit_code, 0, "{undo}");
  assert_eq!(short_id(&repo.head()), fixup_commit);
  let (_, schema) = run_json(&environment(repo.path()), &["schema", "--all"]);
  // the fold undone: fold the fixup commit again, so the output with its fold is checked against the schema
  let (exit_code, folded) = run_in(&repo, &["fold"]);
  assert_eq!(exit_code, 0, "{folded}");
  assert_covered(&schema["outputs"]["fixup"], &schema["outputs"]["fixup"], &output, "fixup");

  // c.txt comes after `(auth) Add a`: the fold of a fixup of it that changes c.txt conflicts
  write(&repo, "c.txt", "c changed\n");
  git(&repo, &["add", "c.txt"]);
  let (exit_code, output) = run_in(&repo, &["fixup", "HEAD~2", "--fold"]);
  assert_eq!((exit_code, &output["after_error"]["code"]), (4, &json!("squash_conflict")), "{output}");
  assert_eq!(git(&repo, &["log", "-1", "--format=%s"]), "(auth) fixup! Add a", "the fixup commit stays");
}

/// A target not ahead of the baseline, an index that stages nothing, another HEAD, the lock held: refused, HEAD stays
#[test_log::test]
fn fixup_refuses_a_target_not_ahead_nothing_staged_and_another_head() {
  let (repo, ids) = repo();
  let head = repo.head();
  let baseline = git(&repo, &["rev-parse", "origin/master"]);

  let (exit_code, output) = run_in(&repo, &["fixup", &ids[0]]);
  assert_error(&output, exit_code, (2, "invalid_arguments"));
  write(&repo, "a.txt", "a fixed\n");
  git(&repo, &["add", "a.txt"]);
  let (exit_code, output) = run_in(&repo, &["fixup", &baseline]);
  assert_error(&output, exit_code, (2, "not_ahead_of_baseline"));
  let (exit_code, output) = run_in(&repo, &["fixup", "no-such-revision"]);
  assert_error(&output, exit_code, (2, "invalid_arguments"));
  let (exit_code, output) = run_in(&repo, &["fixup", &ids[0], "--expect-head", &ids[1]]);
  assert_error(&output, exit_code, (3, "head_moved"));
  let held = hold_the_lock(&repo);
  let (exit_code, output) = run_in(&repo, &["fixup", &ids[0]]);
  assert_error(&output, exit_code, (3, "locked"));
  drop(held);
  git(&repo, &["checkout", "-q", "--detach"]);
  let (exit_code, output) = run_in(&repo, &["fixup", &ids[0]]);
  assert_error(&output, exit_code, (4, "detached_head"));
  assert_eq!(repo.head(), head);
}
