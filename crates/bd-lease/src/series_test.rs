use crate::lease_test::Fixture;
use bd_cli::fixture_test::{assert_covered, assert_error, canonical, make_lease_idle, run_json};
use pretty_assertions::assert_eq;
use serde_json::json;
use std::path::Path;
use test_utils::git_test_utils::git_command;

fn git_in(dir: &Path, args: &[&str]) -> String {
  let output = git_command().args(args).current_dir(dir).output().expect("git");
  assert!(output.status.success(), "git {args:?} failed: {}", String::from_utf8_lossy(&output.stderr));
  String::from_utf8_lossy(&output.stdout).trim().to_string()
}

fn commit_in(dir: &Path, file: &str, content: &str, subject: &str) -> String {
  std::fs::write(dir.join(file), content).unwrap();
  git_in(dir, &["add", file]);
  git_in(dir, &["commit", "-m", subject]);
  git_in(dir, &["rev-parse", "HEAD"])
}

#[test_log::test]
fn full_cycle_lease_get_park_return_list_drop_and_archive() {
  let fixture = Fixture::new();
  let (_, schema) = fixture.run(&["schema", "--all"]);

  let base_head = git_in(fixture.repo.path(), &["rev-parse", "HEAD"]);

  // 1. Lease get -> commit -> park --return
  let got = fixture.get(&["--holder", "worker-1"]);
  let slot_path = got["path"].as_str().unwrap().to_string();
  let commit1 = commit_in(Path::new(&slot_path), "f1.txt", "v1\n", "feat: round 1");

  let (exit_code, parked1) = fixture.run_in(Path::new(&slot_path), &["lease", "park", "task-alpha", "--return"]);
  assert_eq!(exit_code, 0, "{parked1}");
  assert_covered(&schema["outputs"]["lease_park"], &schema["outputs"]["lease_park"], &parked1, "lease_park");
  assert_eq!(parked1["name"], json!("task-alpha"));
  assert_eq!(parked1["ref"], json!("refs/branch-deck/series/task-alpha"));
  assert_eq!(parked1["rev"], json!(1));
  assert_eq!(parked1["commit_sha"], json!(commit1));
  assert_eq!(parked1["base_sha"], json!(base_head));
  assert_eq!(parked1["ahead"], json!(1));
  assert_eq!(parked1["dry_run"], json!(false));
  assert!(parked1["returned"].is_object(), "lease should be returned: {parked1}");

  // Lease is now free in status
  let (exit_code, status) = fixture.run(&["lease", "status"]);
  assert_eq!(exit_code, 0, "{status}");
  assert_eq!(status["slots"][0]["state"], json!("free"), "{status}");

  // 2. List active series
  let (exit_code, listed) = fixture.run(&["series", "list", "--base", "master"]);
  assert_eq!(exit_code, 0, "{listed}");
  assert_covered(&schema["outputs"]["series_list"], &schema["outputs"]["series_list"], &listed, "series_list");
  assert_eq!(listed["series"].as_array().unwrap().len(), 1);
  let item = &listed["series"][0];
  assert_eq!(item["name"], json!("task-alpha"));
  assert_eq!(item["ref"], json!("refs/branch-deck/series/task-alpha"));
  assert_eq!(item["commit_sha"], json!(commit1));
  assert_eq!(item["rev"], json!(1));
  assert_eq!(item["ahead"], json!(1));
  assert_eq!(item["behind"], json!(0));
  assert_eq!(item["landed"], json!(false));
  assert_eq!(item["subject"], json!("feat: round 1"));
  assert_eq!(item["history_revs"], json!([]));

  // 3. Second lease -> park rev 2 -> rev increments and rev 1 goes to series-history
  let got2 = fixture.get(&["--holder", "worker-2"]);
  let slot_path2 = got2["path"].as_str().unwrap().to_string();
  let commit2 = commit_in(Path::new(&slot_path2), "f1.txt", "v2\n", "feat: round 2");

  // Dry run first: writes nothing, keeps lease
  let (exit_code, dry) = fixture.run_in(Path::new(&slot_path2), &["lease", "park", "task-alpha", "--dry-run"]);
  assert_eq!(exit_code, 0, "{dry}");
  assert_eq!(dry["rev"], json!(2));
  assert_eq!(dry["dry_run"], json!(true));
  assert_eq!(dry["previous_rev"], json!(1));
  assert_eq!(dry["history_ref"], json!("refs/branch-deck/series-history/task-alpha/1"));

  let (exit_code, parked2) = fixture.run_in(Path::new(&slot_path2), &["lease", "park", "task-alpha", "--return"]);
  assert_eq!(exit_code, 0, "{parked2}");
  assert_eq!(parked2["rev"], json!(2));
  assert_eq!(parked2["previous_rev"], json!(1));
  assert_eq!(parked2["previous_commit_sha"], json!(commit1));
  assert_eq!(parked2["history_ref"], json!("refs/branch-deck/series-history/task-alpha/1"));
  assert!(parked2["returned"].is_object());

  let (exit_code, listed2) = fixture.run(&["series", "list", "--base", "master"]);
  assert_eq!(exit_code, 0, "{listed2}");
  assert_eq!(listed2["series"][0]["rev"], json!(2));
  assert_eq!(listed2["series"][0]["commit_sha"], json!(commit2));
  assert_eq!(listed2["series"][0]["history_revs"], json!([1]));

  // 4. Archive removes active + history refs and creates archive/<YYYY-MM>/<name>
  let (exit_code, archived) = fixture.run(&["series", "archive", "task-alpha"]);
  assert_eq!(exit_code, 0, "{archived}");
  assert_covered(&schema["outputs"]["series_archive"], &schema["outputs"]["series_archive"], &archived, "series_archive");
  let archive_ref = archived["archive_ref"].as_str().unwrap();
  assert!(
    archive_ref.starts_with("refs/branch-deck/archive/") && archive_ref.ends_with("/task-alpha"),
    "{archive_ref}"
  );
  assert_eq!(archived["dropped_history_revs"], json!([1]));
  assert_eq!(git_in(fixture.repo.path(), &["rev-parse", archive_ref]), commit2);

  let (exit_code, listed_empty) = fixture.run(&["series", "list", "--base", "master"]);
  assert_eq!(exit_code, 0, "{listed_empty}");
  assert_eq!(listed_empty["series"], json!([]));

  // 5. Import and Drop
  let (exit_code, imported) = fixture.run(&["series", "import", "migrated-1", &commit1, "--rev", "5", "--base", "master"]);
  assert_eq!(exit_code, 0, "{imported}");
  assert_covered(&schema["outputs"]["series_import"], &schema["outputs"]["series_import"], &imported, "series_import");
  assert_eq!(imported["rev"], json!(5));
  assert_eq!(imported["commit_sha"], json!(commit1));

  let (exit_code, dropped) = fixture.run(&["series", "drop", "migrated-1"]);
  assert_eq!(exit_code, 0, "{dropped}");
  assert_covered(&schema["outputs"]["series_drop"], &schema["outputs"]["series_drop"], &dropped, "series_drop");
  assert_eq!(dropped["rev"], json!(5));

  // Dropping again fails cleanly
  let (exit_code, missing) = fixture.run(&["series", "drop", "migrated-1"]);
  assert_error(&missing, exit_code, (2, "invalid_arguments"));
}

#[test_log::test]
fn park_refuses_ahead_zero_and_dirty_worktree_leaving_lease_untouched() {
  let fixture = Fixture::new();
  let got = fixture.get(&["--holder", "worker-guard"]);
  let slot_path = got["path"].as_str().unwrap().to_string();

  // ahead == 0 refused with not_ahead_of_baseline
  let (exit_code, refused_empty) = fixture.run_in(Path::new(&slot_path), &["lease", "park", "bare-main", "--return"]);
  assert_error(&refused_empty, exit_code, (2, "not_ahead_of_baseline"));

  // Lease is still held and no series ref was created
  let (exit_code, status) = fixture.run(&["lease", "status"]);
  assert_eq!(exit_code, 0, "{status}");
  assert_eq!(status["slots"][0]["state"], json!("ready"), "{status}");
  let (_, listed) = fixture.run(&["series", "list", "--base", "master"]);
  assert_eq!(listed["series"], json!([]));

  // Commit + dirty file -> refused with dirty_worktree
  commit_in(Path::new(&slot_path), "work.txt", "clean\n", "feat: real work");
  std::fs::write(Path::new(&slot_path).join("dirty.txt"), "untracked\n").unwrap();

  let (exit_code, refused_dirty) = fixture.run_in(Path::new(&slot_path), &["lease", "park", "dirty-series", "--return"]);
  assert_error(&refused_dirty, exit_code, (4, "dirty_worktree"));
  assert_eq!(refused_dirty["error"]["paths"], json!(["dirty.txt"]));

  // Lease still untouched
  let (_, status) = fixture.run(&["lease", "status"]);
  assert_eq!(status["slots"][0]["state"], json!("ready"));

  // Clean up dirty file -> park succeeds
  std::fs::remove_file(Path::new(&slot_path).join("dirty.txt")).unwrap();
  let (exit_code, parked) = fixture.run_in(Path::new(&slot_path), &["lease", "park", "dirty-series", "--return"]);
  assert_eq!(exit_code, 0, "{parked}");
  assert!(parked["returned"].is_object());
}

#[test_log::test]
fn park_enforces_pick_requires_check_and_commit_message_rules() {
  let fixture = Fixture::new();
  commit_in(
    fixture.repo.path(),
    ".branchdeck.toml",
    "[lease]\npick_requires_check = true\n\n[commit]\ncheck = [\"^(feat|fix): .+\"]\n",
    "chore: configure gates",
  );

  let got = fixture.get(&["--holder", "worker-gates"]);
  let slot_path = got["path"].as_str().unwrap().to_string();
  commit_in(Path::new(&slot_path), "x.txt", "1\n", "bad subject without type");

  // 1. Refused by pick_requires_check
  let (exit_code, err) = fixture.run_in(Path::new(&slot_path), &["lease", "park", "gated"]);
  assert_error(&err, exit_code, (4, "unchecked_tree"));

  // 2. Bypass check -> refused by [commit] check
  let (exit_code, err) = fixture.run_in(Path::new(&slot_path), &["lease", "park", "gated", "--allow-unchecked", "docs only change"]);
  assert_error(&err, exit_code, (4, "message_format"));

  // 3. Bypass both -> succeeds
  let (exit_code, parked) = fixture.run_in(
    Path::new(&slot_path),
    &[
      "lease",
      "park",
      "gated",
      "--allow-unchecked",
      "docs only change",
      "--allow-message-format",
      "legacy message approved",
      "--return",
    ],
  );
  assert_eq!(exit_code, 0, "{parked}");
  assert_eq!(parked["unchecked"], json!("docs only change"));
  assert_eq!(parked["message_format_allowed"], json!("legacy message approved"));
  assert!(parked["returned"].is_object());
}

#[test_log::test]
fn lease_return_and_reclaim_recognize_parked_series_and_still_refuse_unparked() {
  let fixture = Fixture::new();

  // Case A: `brd lease return` without `--confirm-preserved` accepts parked commits, refuses unparked
  let got = fixture.get(&["--holder", "worker-ret"]);
  let slot_path = got["path"].as_str().unwrap().to_string();
  commit_in(Path::new(&slot_path), "r.txt", "1\n", "feat: parked commit");

  // Unparked commit -> return refuses
  let (exit_code, err) = fixture.run_in(Path::new(&slot_path), &["lease", "return"]);
  assert_error(&err, exit_code, (4, "unlanded_commits"));

  // Park without --return -> plain `brd lease return` now succeeds without --confirm-preserved!
  let (exit_code, parked) = fixture.run_in(Path::new(&slot_path), &["lease", "park", "saved-return"]);
  assert_eq!(exit_code, 0, "{parked}");
  assert!(parked.get("returned").is_none());

  let (exit_code, ret) = fixture.run_in(Path::new(&slot_path), &["lease", "return"]);
  assert_eq!(exit_code, 0, "{ret}");

  // Case B: `brd lease reclaim --idle` reclaims a lease whose commits are parked in a series,
  // and keeps an idle lease with unparked commits
  let got_parked = fixture.get(&["--holder", "idle-parked"]);
  let path_parked = got_parked["path"].as_str().unwrap().to_string();
  commit_in(Path::new(&path_parked), "p.txt", "1\n", "feat: parked idle work");
  let (exit_code, _) = fixture.run_in(Path::new(&path_parked), &["lease", "park", "saved-reclaim"]);
  assert_eq!(exit_code, 0);

  let got_unparked = fixture.get(&["--holder", "idle-unparked"]);
  let path_unparked = got_unparked["path"].as_str().unwrap().to_string();
  commit_in(Path::new(&path_unparked), "u.txt", "1\n", "feat: unparked idle work");

  let state_file = fixture.repo.path().join(".git/branch-deck/leases.json");
  make_lease_idle(&state_file, canonical(Path::new(&path_parked)).to_str().unwrap());
  make_lease_idle(&state_file, canonical(Path::new(&path_unparked)).to_str().unwrap());

  let (exit_code, reclaimed) = run_json(&fixture.environment(fixture.repo.path()), &["lease", "reclaim", "--idle"]);
  assert_eq!(exit_code, 0, "{reclaimed}");
  let reclaimed_holders: Vec<&str> = reclaimed["reclaimed"].as_array().unwrap().iter().map(|entry| entry["holder"].as_str().unwrap()).collect();
  let kept_holders: Vec<&str> = reclaimed["kept"].as_array().unwrap().iter().map(|entry| entry["holder"].as_str().unwrap()).collect();
  assert_eq!(reclaimed_holders, vec!["idle-parked"]);
  assert_eq!(kept_holders, vec!["idle-unparked"]);
}

#[test_log::test]
fn park_handles_advancing_baseline_rebases_and_reset_to_newer_baseline() {
  let fixture = Fixture::new();
  commit_in(
    fixture.repo.path(),
    ".branchdeck.toml",
    "[commit]\ncheck = [\"^(feat|fix): .+\"]\n",
    "chore: configure commit rules",
  );
  let m1 = git_in(fixture.repo.path(), &["rev-parse", "HEAD"]);

  // Acquire 3 leases all starting from baseline M1
  let lease_a = fixture.get(&["--holder", "worker-a"]);
  let path_a = lease_a["path"].as_str().unwrap().to_string();
  let lease_b = fixture.get(&["--holder", "worker-b"]);
  let path_b = lease_b["path"].as_str().unwrap().to_string();
  let lease_c = fixture.get(&["--holder", "worker-c"]);
  let path_c = lease_c["path"].as_str().unwrap().to_string();

  // Baseline advances to M2 with a subject that violates [commit] check (simulating upstream commit)
  let m2 = commit_in(fixture.repo.path(), "upstream2.txt", "m2\n", "upstream commit not matching worker rules");

  // (a) behind > 0 with 1 new commit on M1 succeeds with ahead == 1 and base_sha == M1
  commit_in(Path::new(&path_a), "a.txt", "a1\n", "feat: built on m1");
  let (exit_code, parked_a) = fixture.run_in(Path::new(&path_a), &["lease", "park", "on-m1", "--return"]);
  assert_eq!(exit_code, 0, "{parked_a}");
  assert_eq!(parked_a["ahead"], json!(1));
  assert_eq!(parked_a["base_sha"], json!(m1));
  assert!(parked_a["returned"].is_object());

  // (b) worker B rebases onto M2 and commits C1; then baseline advances further to M3 before parking
  git_in(Path::new(&path_b), &["checkout", "--detach", &m2]);
  commit_in(Path::new(&path_b), "b.txt", "b1\n", "feat: rebased onto m2");
  let _m3 = commit_in(fixture.repo.path(), "upstream3.txt", "m3\n", "another upstream commit");

  let (exit_code, parked_b) = fixture.run_in(Path::new(&path_b), &["lease", "park", "rebased-m2", "--return"]);
  assert_eq!(exit_code, 0, "{parked_b}");
  assert_eq!(parked_b["ahead"], json!(1));
  assert_eq!(parked_b["base_sha"], json!(m2));
  assert!(parked_b["returned"].is_object());

  // (c) worker C resets to newer baseline M2 with 0 new commits -> refused with not_ahead_of_baseline
  git_in(Path::new(&path_c), &["checkout", "--detach", &m2]);
  let (exit_code, refused_c) = fixture.run_in(Path::new(&path_c), &["lease", "park", "bare-m2", "--return"]);
  assert_error(&refused_c, exit_code, (2, "not_ahead_of_baseline"));

  let (exit_code, listed) = fixture.run(&["series", "list", "--base", "master"]);
  assert_eq!(exit_code, 0, "{listed}");
  let names: Vec<&str> = listed["series"].as_array().unwrap().iter().map(|s| s["name"].as_str().unwrap()).collect();
  assert_eq!(names, vec!["on-m1", "rebased-m2"]);
  assert_eq!(listed["series"][0]["ahead"], json!(1));
  assert_eq!(listed["series"][0]["behind"], json!(2));
  assert_eq!(listed["series"][1]["ahead"], json!(1));
  assert_eq!(listed["series"][1]["behind"], json!(1));
}

#[test_log::test]
fn series_import_peels_annotated_keep_tag_and_is_idempotent() {
  let fixture = Fixture::new();
  let got = fixture.get(&["--holder", "worker-tag"]);
  let slot_path = got["path"].as_str().unwrap().to_string();
  let commit1 = commit_in(Path::new(&slot_path), "k1.txt", "v1\n", "feat: legacy keep commit");
  let commit2 = commit_in(Path::new(&slot_path), "k2.txt", "v2\n", "feat: other commit");

  // Create an annotated refs/tags/keep/* tag as produced by the legacy fleet workflow
  git_in(fixture.repo.path(), &["tag", "-a", "keep/task-99-r4", "-m", "legacy keep tag", &commit1]);

  let (exit_code, imp1) = fixture.run(&["series", "import", "task-99", "refs/tags/keep/task-99-r4", "--rev", "4", "--base", "master"]);
  assert_eq!(exit_code, 0, "{imp1}");
  assert_eq!(imp1["commit_sha"], json!(commit1));
  assert_eq!(imp1["rev"], json!(4));
  assert!(imp1.get("previous_rev").is_none(), "{imp1}");
  assert!(imp1.get("history_ref").is_none(), "{imp1}");

  // Idempotent re-import of the same tag & rev succeeds without polluting history_revs
  let (exit_code, imp2) = fixture.run(&["series", "import", "task-99", "refs/tags/keep/task-99-r4", "--rev", "4", "--base", "master"]);
  assert_eq!(exit_code, 0, "{imp2}");
  assert_eq!(imp2["commit_sha"], json!(commit1));
  assert_eq!(imp2["rev"], json!(4));
  assert!(imp2.get("previous_rev").is_none(), "{imp2}");
  assert!(imp2.get("history_ref").is_none(), "{imp2}");

  let (exit_code, listed) = fixture.run(&["series", "list", "--base", "master"]);
  assert_eq!(exit_code, 0, "{listed}");
  assert_eq!(listed["series"].as_array().unwrap().len(), 1);
  assert_eq!(listed["series"][0]["rev"], json!(4));
  assert_eq!(listed["series"][0]["history_revs"], json!([]));

  // Importing a different commit at the same rev is refused cleanly
  let (exit_code, conflict) = fixture.run(&["series", "import", "task-99", &commit2, "--rev", "4", "--base", "master"]);
  assert_error(&conflict, exit_code, (2, "invalid_arguments"));
}
