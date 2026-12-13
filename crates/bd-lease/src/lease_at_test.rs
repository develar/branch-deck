use crate::host_slots_test::{context, host_fixture, params};
use crate::lease_test::{Fixture, commit_in, path_of, slot_git, slot_path, states};
use bd_cli::fixture_test::{PREFIX, assert_error, git, make_lease_idle};
use lease_pool::host_slots::fill;
use pretty_assertions::assert_eq;
use serde_json::json;
use std::path::Path;

/// The repository of `fixture` with a bare `origin` it was cloned from, and a second clone that pushes a commit there:
/// the shared checkout sits one commit behind `origin/master`, whose id is returned
pub(crate) fn origin_ahead(fixture: &Fixture) -> (tempfile::TempDir, String) {
  let repo = &fixture.repo;
  let beside = tempfile::tempdir().unwrap();
  let bare = beside.path().join("origin.git");
  let work = beside.path().join("work");
  let (bare_text, work_text) = (bare.to_str().unwrap(), work.to_str().unwrap());
  let executor = repo.git_executor();
  executor.execute_command(&["clone", "-q", "--bare", repo.path_str(), bare_text], repo.path_str()).unwrap();
  git(repo, &["remote", "set-url", "origin", bare_text]);
  git(repo, &["fetch", "-q", "origin"]);
  executor.execute_command(&["clone", "-q", bare_text, work_text], repo.path_str()).unwrap();
  std::fs::write(work.join("ahead.txt"), "ahead\n").unwrap();
  for args in [
    &["add", "ahead.txt"][..],
    &["-c", "user.name=a", "-c", "user.email=a@example.com", "commit", "-q", "-m", "Ahead of the checkout"],
    &["push", "-q", "origin", "HEAD:master"],
  ] {
    executor.execute_command(args, work_text).unwrap();
  }
  let ahead = executor.execute_command(&["rev-parse", "HEAD"], work_text).unwrap().trim().to_string();
  (beside, ahead)
}

fn head_of(path: &str) -> String {
  slot_git(path, &["rev-parse", "HEAD"]).trim().to_string()
}

/// `--at origin/master` fetches the remote branch first and places the slot at its tip, not at the HEAD of the checkout
/// that sits behind it; `source_head` names the commit placed, a new branch starts there, and the checkout is untouched
#[test_log::test]
fn a_get_at_a_remote_tracking_ref_fetches_it_and_places_the_slot_at_its_tip() {
  let fixture = Fixture::new();
  let (_beside, ahead) = origin_ahead(&fixture);
  let behind = fixture.repo.head();
  assert_ne!(ahead, behind);

  let got = fixture.get(&["--holder", "fresh", "--at", "origin/master", "-b", "feat/fresh"]);
  let path = path_of(&got);
  assert_eq!((&got["source_head"], head_of(&path)), (&json!(ahead), ahead.clone()));
  assert_eq!(slot_git(&path, &["rev-parse", "feat/fresh"]).trim(), ahead);
  assert!(Path::new(&path).join("ahead.txt").exists());
  assert_eq!(git(&fixture.repo, &["rev-parse", "origin/master"]).trim(), ahead);
  assert_eq!(fixture.repo.head(), behind);
}

/// A get with no `--at` reads `branchdeck.leaseAt`; `--at HEAD` places the slot at the checkout's HEAD, with no fetch
#[test_log::test]
fn a_get_reads_branchdeck_lease_at_and_at_head_ignores_it() {
  let fixture = Fixture::new();
  let (_beside, ahead) = origin_ahead(&fixture);
  git(&fixture.repo, &["config", "branchdeck.leaseAt", "origin/master"]);

  let configured = fixture.get(&["--holder", "configured"]);
  assert_eq!(configured["source_head"], json!(ahead));
  fixture.give_back(&path_of(&configured));

  let at_head = fixture.get(&["--holder", "plain", "--at", "HEAD"]);
  assert_eq!(at_head["source_head"], json!(fixture.repo.head()));
}

/// A rev that names no commit refuses as invalid arguments, and a remote that cannot be fetched refuses as a git error
/// without a slot at a stale copy of its branch
#[test_log::test]
fn a_get_at_a_rev_that_cannot_be_placed_refuses_and_leases_nothing() {
  let fixture = Fixture::new();
  let (exit_code, output) = fixture.run(&["lease", "get", "--at", "no-such-rev"]);
  assert_error(&output, exit_code, (2, "invalid_arguments"));

  git(&fixture.repo, &["remote", "set-url", "origin", "/nonexistent/origin.git"]);
  let (exit_code, output) = fixture.run(&["lease", "get", "--at", "origin/master"]);
  assert_error(&output, exit_code, (5, "git_error"));
  assert!(output["error"]["message"].as_str().unwrap().contains("--at HEAD"), "{output}");
  assert_eq!(fixture.status()["slots"], json!([]));
}

/// `branchdeck.leaseAt` is the setting of the agents' leases: a host slot of `brd-host`, filled with it set, stays at the
/// HEAD of the checkout and fetches nothing
#[test_log::test]
fn a_host_slot_ignores_branchdeck_lease_at() {
  let fixture = host_fixture(1);
  let (_beside, ahead) = origin_ahead(&fixture);
  let behind = fixture.repo.head();
  git(&fixture.repo, &["config", "branchdeck.leaseAt", "origin/master"]);
  let context = context(&fixture);
  let filled = fill(&context.git, &params(&fixture, &context), None).unwrap();
  assert_eq!(filled.len(), 1);
  assert_eq!(head_of(&filled[0].path), behind);
  assert_ne!(behind, ahead);
  assert_eq!(git(&fixture.repo, &["rev-parse", "origin/master"]).trim(), behind, "no fetch");
}

/// A slot placed at the fetched tip: the commits of that tip are never the lease's work. The return refuses with the
/// commit the holder made and no other, and an idle lease that made none is taken over as landed
#[test_log::test]
fn a_return_and_a_takeover_count_only_the_work_above_the_fetched_tip() {
  let fixture = Fixture::new();
  let (_beside, ahead) = origin_ahead(&fixture);
  let path = path_of(&fixture.get(&["--holder", "worker", "--at", "origin/master"]));
  let made = commit_in(&path, "(lane) Add c", "lane-c.txt");
  let (exit_code, output) = fixture.run_in(Path::new(&path), &["lease", "return"]);
  assert_error(&output, exit_code, (4, "unlanded_commits"));
  assert_eq!(output["error"]["commits"], json!([made]), "{output}");
  assert_ne!(made, ahead);

  // the commit is gone from the slot: a lease with no work of its own is landed
  slot_git(&path, &["reset", "-q", "--hard", &ahead]);
  make_lease_idle(&fixture.state_file(), &slot_path(&path));
  let got = fixture.get(&["--holder", "next"]);
  assert_eq!(
    (path_of(&got), &got["reused"], &got["took_over"]["holder"]),
    (path, &json!(true), &json!("worker")),
    "{got}"
  );
  assert_eq!(states(&fixture.status()).len(), 1, "no slot was added");
}

/// A remote whose name has a `/` and `origin/HEAD` (a symref) are fetched like `origin/master`
#[test_log::test]
fn a_get_at_the_head_of_a_remote_or_a_remote_with_a_slash_fetches_its_branch() {
  let fixture = Fixture::new();
  let (_beside, ahead) = origin_ahead(&fixture);
  git(&fixture.repo, &["remote", "set-head", "origin", "master"]);
  let by_head = fixture.get(&["--holder", "by-head", "--at", "origin/HEAD"]);
  assert_eq!(by_head["source_head"], json!(ahead));
  fixture.give_back(&path_of(&by_head));

  git(&fixture.repo, &["reset", "-q", "--hard"]);
  git(&fixture.repo, &["update-ref", "refs/remotes/origin/master", &fixture.repo.head()]);
  git(&fixture.repo, &["remote", "rename", "origin", "team/up"]);
  let by_slash = fixture.get(&["--holder", "by-slash", "--at", "team/up/master"]);
  assert_eq!(by_slash["source_head"], json!(ahead));
}

/// The lease stands on the fetched tip, a newer baseline than its home branch, which has an upstream: the first pick is
/// `source_on_newer_baseline` until the home checkout is updated (`brd update`), as with any worktree on a newer baseline
#[test_log::test]
fn a_pick_of_a_lease_at_a_newer_baseline_than_its_home_branch_asks_for_an_update_first() {
  let fixture = Fixture::new();
  let (_beside, _ahead) = origin_ahead(&fixture);
  git(&fixture.repo, &["config", "branch.master.remote", "origin"]);
  git(&fixture.repo, &["config", "branch.master.merge", "refs/heads/master"]);
  let path = path_of(&fixture.get(&["--holder", "worker", "--at", "origin/master"]));
  commit_in(&path, "(lane) Add c", "lane-c.txt");
  let (exit_code, output) = fixture.run_in(Path::new(&path), &["--prefix", PREFIX, "lease", "pick"]);
  assert_error(&output, exit_code, (4, "source_on_newer_baseline"));
  assert!(output["error"]["message"].as_str().unwrap().contains("brd update"), "{output}");
}
