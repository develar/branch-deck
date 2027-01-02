use crate::lease_test::{Fixture, path_of};
use bd_cli::fixture_test::{assert_covered, assert_error, canonical, make_lease_idle, run_json};
use pretty_assertions::assert_eq;
use serde_json::{Value, json};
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

#[test_log::test]
fn series_materialize_replays_named_series_and_shas_skips_patch_equivalent_and_never_runs_hooks() {
  let fixture = Fixture::new();
  let (_, schema) = fixture.run(&["schema", "--all"]);
  let base0 = git_in(fixture.repo.path(), &["rev-parse", "HEAD"]);

  // 1. Active series `s-alpha` parked from a lease
  let got_a = fixture.get(&["--holder", "mat-a"]);
  let path_a = got_a["path"].as_str().unwrap().to_string();
  commit_in(Path::new(&path_a), "alpha.txt", "alpha\n", "(alpha) add alpha");
  let (exit_code, _) = fixture.run_in(Path::new(&path_a), &["lease", "park", "s-alpha", "--return"]);
  assert_eq!(exit_code, 0);

  // 2. Standalone commit SHA `sha_beta` (not parked as a named series)
  let got_b = fixture.get(&["--holder", "mat-b"]);
  let path_b = got_b["path"].as_str().unwrap().to_string();
  let sha_beta = commit_in(Path::new(&path_b), "beta.txt", "beta\n", "(beta) add beta");

  // 3. Commit `sha_landed` that gets cherry-picked onto master (patch-equivalent, must be skipped)
  let got_l = fixture.get(&["--holder", "mat-l"]);
  let path_l = got_l["path"].as_str().unwrap().to_string();
  let sha_landed = commit_in(Path::new(&path_l), "landed.txt", "landed\n", "(landed) already landed");

  // 4. Two-commit rev range r_start..r_end
  let got_r = fixture.get(&["--holder", "mat-r"]);
  let path_r = got_r["path"].as_str().unwrap().to_string();
  let r_start = commit_in(Path::new(&path_r), "r0.txt", "r0\n", "base of range");
  commit_in(Path::new(&path_r), "r1.txt", "r1\n", "(range) add r1");
  let r_end = commit_in(Path::new(&path_r), "r2.txt", "r2\n", "(range) add r2");
  let range_spec = format!("{r_start}..{r_end}");

  // Advance master with an unrelated commit + cherry-pick of sha_landed
  commit_in(fixture.repo.path(), "upstream.txt", "up\n", "upstream advance");
  git_in(fixture.repo.path(), &["cherry-pick", &sha_landed]);
  let base_tip = git_in(fixture.repo.path(), &["rev-parse", "HEAD"]);
  assert_ne!(base_tip, base0);

  // Install failing commit hooks in a custom hooks dir to prove materialize never runs git commit hooks
  let hooks_dir = fixture.repo.path().join(".git/test-hooks");
  let hook_marker = fixture.repo.path().join(".git/hook-ran");
  std::fs::create_dir_all(&hooks_dir).unwrap();
  for hook_name in ["pre-commit", "prepare-commit-msg", "commit-msg", "post-commit"] {
    let hook_path = hooks_dir.join(hook_name);
    std::fs::write(&hook_path, format!("#!/bin/sh\ntouch \"{}\"\nexit 1\n", hook_marker.display())).unwrap();
    #[cfg(unix)]
    {
      use std::os::unix::fs::PermissionsExt as _;
      std::fs::set_permissions(&hook_path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
  }
  git_in(fixture.repo.path(), &["config", "core.hooksPath", hooks_dir.to_str().unwrap()]);

  // Dirty the shared working tree
  std::fs::write(fixture.repo.path().join("upstream.txt"), "dirty local edit\n").unwrap();
  std::fs::write(fixture.repo.path().join("scratch.txt"), "untracked\n").unwrap();

  let cand_ref = "refs/branch-deck/queue-candidates/run-42";
  let (exit_code, out) = fixture.run(&[
    "series",
    "materialize",
    "--base",
    &base_tip,
    "--ref",
    cand_ref,
    "--strip-branch-prefix",
    "--no-hooks",
    "s-alpha",
    &sha_beta,
    &sha_landed,
    &range_spec,
  ]);
  assert_eq!(exit_code, 0, "{out}");
  assert_covered(
    &schema["outputs"]["series_materialize"],
    &schema["outputs"]["series_materialize"],
    &out,
    "series_materialize",
  );
  assert_eq!(out["status"], json!("ok"));
  assert_eq!(out["base_sha"], json!(base_tip));
  assert_eq!(out["candidate_ref"], json!(cand_ref));
  assert_eq!(out["applied_series"], json!(["s-alpha", sha_beta, sha_landed, range_spec]));
  assert!(out.get("failed_series").is_none(), "{out}");
  assert_eq!(out["conflicts"], json!([]));

  let candidate_sha = out["candidate_sha"].as_str().unwrap();
  assert_eq!(git_in(fixture.repo.path(), &["rev-parse", cand_ref]), candidate_sha);

  let subjects: Vec<String> = git_in(fixture.repo.path(), &["log", "--reverse", "--format=%s", &format!("{base_tip}..{candidate_sha}")])
    .lines()
    .map(str::to_string)
    .collect();
  assert_eq!(subjects, vec!["add alpha", "add beta", "add r1", "add r2"]);

  // Hooks never ran and working tree stayed dirty as before
  assert!(!hook_marker.exists(), "git commit hook must not run during in-memory materialization");
  assert_eq!(std::fs::read_to_string(fixture.repo.path().join("upstream.txt")).unwrap(), "dirty local edit\n");
  assert_eq!(std::fs::read_to_string(fixture.repo.path().join("scratch.txt")).unwrap(), "untracked\n");

  // Drop the materialized ref (first deletes, second is idempotent)
  let (exit_code, dropped1) = fixture.run(&["series", "materialize", "--drop-ref", cand_ref]);
  assert_eq!(exit_code, 0, "{dropped1}");
  assert_covered(
    &schema["outputs"]["series_materialize_drop"],
    &schema["outputs"]["series_materialize_drop"],
    &dropped1,
    "series_materialize_drop",
  );
  assert_eq!(dropped1["status"], json!("ok"));
  assert_eq!(dropped1["candidate_ref"], json!(cand_ref));
  assert_eq!(dropped1["deleted"], json!(true));
  assert_eq!(dropped1["previous_sha"], json!(candidate_sha));

  let (exit_code, dropped2) = fixture.run(&["series", "materialize", "--drop-ref", cand_ref]);
  assert_eq!(exit_code, 0, "{dropped2}");
  assert_eq!(dropped2["status"], json!("ok"));
  assert_eq!(dropped2["deleted"], json!(false));
  assert!(dropped2.get("previous_sha").is_none(), "{dropped2}");
}

#[test_log::test]
fn series_materialize_conflict_exits_1_leaves_ref_untouched_and_refuses_foreign_refs() {
  let fixture = Fixture::new();
  let (_, schema) = fixture.run(&["schema", "--all"]);
  let base = git_in(fixture.repo.path(), &["rev-parse", "HEAD"]);

  // Park two series that conflict on shared.txt
  let got1 = fixture.get(&["--holder", "conf-1"]);
  let path1 = got1["path"].as_str().unwrap().to_string();
  commit_in(Path::new(&path1), "shared.txt", "line from s1\n", "feat: s1 change");
  let (exit_code, _) = fixture.run_in(Path::new(&path1), &["lease", "park", "s1", "--return"]);
  assert_eq!(exit_code, 0);

  let got2 = fixture.get(&["--holder", "conf-2"]);
  let path2 = got2["path"].as_str().unwrap().to_string();
  commit_in(Path::new(&path2), "shared.txt", "line from s2\n", "feat: s2 change");
  let (exit_code, _) = fixture.run_in(Path::new(&path2), &["lease", "park", "s2", "--return"]);
  assert_eq!(exit_code, 0);

  let cand_ref = "refs/branch-deck/queue-candidates/conflict-1";
  let (exit_code, out) = fixture.run(&["series", "materialize", "--base", "master", "--ref", cand_ref, "s1", "s2"]);
  assert_eq!(exit_code, 1, "{out}");
  assert_covered(
    &schema["outputs"]["series_materialize"],
    &schema["outputs"]["series_materialize"],
    &out,
    "series_materialize",
  );
  assert_eq!(out["status"], json!("conflict"));
  assert_eq!(out["base_sha"], json!(base));
  assert_eq!(out["candidate_ref"], json!(cand_ref));
  assert!(out.get("candidate_sha").is_none(), "{out}");
  assert_eq!(out["applied_series"], json!(["s1"]));
  assert_eq!(out["failed_series"], json!("s2"));
  assert_eq!(out["conflicts"], json!(["shared.txt"]));

  // Target ref was NOT written
  let check = git_command()
    .args(["rev-parse", "--verify", "--quiet", cand_ref])
    .current_dir(fixture.repo.path())
    .output()
    .unwrap();
  assert!(!check.status.success(), "candidate ref must not be created on conflict");

  // Foreign refs outside refs/branch-deck/queue-candidates/ are refused for both --ref and --drop-ref
  let (exit_code, bad_ref) = fixture.run(&["series", "materialize", "--base", "master", "--ref", "refs/heads/forbidden", "s1"]);
  assert_error(&bad_ref, exit_code, (2, "invalid_arguments"));

  let (exit_code, bad_drop) = fixture.run(&["series", "materialize", "--drop-ref", "refs/heads/master"]);
  assert_error(&bad_drop, exit_code, (2, "invalid_arguments"));
  assert_eq!(git_in(fixture.repo.path(), &["rev-parse", "refs/heads/master"]), base);
}

/// The leases of `series`, each a new slot: a commit in every one, then each parks and returns in the order of `series`.
/// The paths of the slots, in that order
fn parked_slots(fixture: &Fixture, series: &[&str]) -> Vec<String> {
  let slots: Vec<String> = series.iter().map(|_| path_of(&fixture.get(&[]))).collect();
  for (slot, name) in slots.iter().zip(series) {
    park_round(fixture, slot, name);
  }
  slots
}

/// A commit in the leased slot `slot`, parked as `series`, and the return of the lease
fn park_round(fixture: &Fixture, slot: &str, series: &str) {
  commit_in(Path::new(slot), "round.txt", &format!("{series} in {slot}\n"), "feat: a round");
  let (exit_code, parked) = fixture.run_in(Path::new(slot), &["lease", "park", series, "--return"]);
  assert_eq!(exit_code, 0, "{parked}");
  assert!(parked["returned"].is_object(), "{parked}");
}

fn series_at(name: &str) -> String {
  format!("refs/branch-deck/series/{name}")
}

/// The series `leases.json` records for the slot at `path`
fn recorded_series(fixture: &Fixture, path: &str) -> Value {
  let state: Value = serde_json::from_str(&std::fs::read_to_string(fixture.state_file()).unwrap()).unwrap();
  let slots = state["slots"].as_array().unwrap();
  slots.iter().find(|slot| slot["path"] == json!(path)).unwrap()["series"].clone()
}

/// The next round of a series takes the slot the series parked from, whatever its holder is called and though slots of
/// others were returned later; of several slots of the series the one returned last. With its slots leased it takes the
/// slot of the series returned longest ago, which is its own from then on
#[test_log::test]
fn the_next_round_of_a_series_takes_its_own_slot_back() {
  let fixture = Fixture::new();
  let slots = parked_slots(&fixture, &["one", "two", "one", "three"]);
  let at = series_at("one");

  assert_eq!(path_of(&fixture.get(&["--holder", "one-r2", "--at", &at])), slots[2], "of two slots the one returned last");
  assert_eq!(path_of(&fixture.get(&["--holder", "anyone", "--at", &at])), slots[0], "then its other one");
  assert_eq!(path_of(&fixture.get(&["--at", &at])), slots[1], "its slots are leased: the one returned longest ago");
  assert_eq!(recorded_series(&fixture, &slots[1]), json!("one"));
  assert_eq!(path_of(&fixture.get(&["--at", &series_at("three")])), slots[3]);
}

/// A get of no series leaves the slots of the series alone while another is free, and then takes the one parked longest
/// ago: the series that parked a moment ago finds its slot
#[test_log::test]
fn a_get_of_no_series_leaves_the_slot_parked_last_to_its_series() {
  let fixture = Fixture::new();
  let plain = path_of(&fixture.get(&[]));
  let slots = parked_slots(&fixture, &["one", "two"]);
  // returned after them all, by a lease of no series
  fixture.give_back(&plain);
  let last = parked_slots(&fixture, &["three"]);
  assert_eq!(last[0], plain, "the slot no series worked in");

  assert_eq!(path_of(&fixture.get(&[])), slots[0], "the series parked longest ago");
  assert_eq!(recorded_series(&fixture, &slots[0]), Value::Null, "a lease of no series");
  assert_eq!(path_of(&fixture.get(&["--at", &series_at("two")])), slots[1]);
  assert_eq!(path_of(&fixture.get(&["--at", &series_at("three")])), plain);
}

/// A slot of the series that is gone from the disk is no slot: the round takes another
#[test_log::test]
fn a_round_whose_slot_is_gone_takes_another() {
  let fixture = Fixture::new();
  let slots = parked_slots(&fixture, &["one", "two"]);
  std::fs::remove_dir_all(&slots[0]).unwrap();
  assert_eq!(path_of(&fixture.get(&["--at", &series_at("one")])), slots[1]);
}

/// The get records the series it was placed at, so a round that ends without a park keeps its slot; a park records its
/// own name instead, a dry run nothing
#[test_log::test]
fn a_slot_names_the_series_of_its_get_then_the_one_it_parked_last() {
  let fixture = Fixture::new();
  let slots = parked_slots(&fixture, &["one", "two"]);
  assert_eq!(recorded_series(&fixture, &slots[0]), json!("one"));
  let at = series_at("one");
  assert_eq!(path_of(&fixture.get(&["--at", &at])), slots[0]);
  fixture.give_back(&slots[0]);
  assert_eq!(path_of(&fixture.get(&["--at", &at])), slots[0], "a round without a park");

  commit_in(Path::new(&slots[0]), "round.txt", "renamed\n", "feat: a round");
  let (exit_code, dry) = fixture.run_in(Path::new(&slots[0]), &["lease", "park", "renamed", "--dry-run"]);
  assert_eq!(exit_code, 0, "{dry}");
  assert_eq!(recorded_series(&fixture, &slots[0]), json!("one"));
  let (exit_code, parked) = fixture.run_in(Path::new(&slots[0]), &["lease", "park", "renamed"]);
  assert_eq!(exit_code, 0, "{parked}");
  assert_eq!(recorded_series(&fixture, &slots[0]), json!("renamed"), "while the lease goes on");
}

/// Two gets of one series at once: one gets the slot of the series, the other another slot, never the same and never a
/// new one
#[test_log::test]
fn two_gets_of_a_series_at_once_share_no_slot() {
  let fixture = Fixture::new();
  let slots = parked_slots(&fixture, &["one", "two", "three"]);
  let at = series_at("one");
  let mut got: Vec<String> = std::thread::scope(|scope| {
    let gets = [0, 1].map(|_| scope.spawn(|| path_of(&fixture.get(&["--at", &at]))));
    gets.map(|get| get.join().unwrap()).into()
  });
  got.sort_by_key(|path| slots.iter().position(|slot| slot == path));
  assert_eq!(got, slots[..2], "its own slot and the one returned longest ago");
}
