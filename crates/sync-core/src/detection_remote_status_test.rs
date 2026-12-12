use crate::detection_test_helpers::options_with_strategy;
use crate::remote_status::{AncestorCommits, DROPPED_COMMITS_LIMIT, PushTimes, StackParent, StatusBranch, compute_remote_status_for_branch, compute_remote_statuses};
use crate::sync::sync_branches;
use branch_integration::strategy::DetectionStrategy;
use domain_types::{DroppedCommit, LandedRemoteCommit, PushAction, SyncEvent};
use git_executor::git_command_executor::GitCommandExecutor;
use pretty_assertions::assert_eq;
use std::collections::BTreeMap;
use test_log::test;
use test_utils::git_test_utils::{TestRepo, append_config};
use test_utils::history::HistoryCommit;
use test_utils::sync_fixtures::TestReporter;
use test_utils::sync_fixtures::setup_test_repos;

/// Result of extracting remote status from sync events
#[derive(Debug)]
struct RemoteStatusResult {
  pub my_commits_count: u32,
  pub total_commits_count: u32,
  pub commits_behind: u32,
  pub remote_exists: bool,
}

/// Helper function to extract remote status for a specific branch from sync events
fn extract_remote_status_for_branch(events: &[SyncEvent], branch_name: &str) -> Option<RemoteStatusResult> {
  for event in events {
    if let SyncEvent::RemoteStatusUpdate(status_update) = event
      && status_update.branch_name == branch_name
    {
      return Some(RemoteStatusResult {
        my_commits_count: status_update.my_unpushed_count,
        total_commits_count: u32::try_from(status_update.unpushed_commits.len()).unwrap_or(u32::MAX),
        commits_behind: status_update.commits_behind,
        remote_exists: status_update.remote_exists,
      });
    }
  }
  None
}

/// Test scenario builder for remote status tests
struct TestScenario {
  upstream_repo: TestRepo,
  local_repo: TestRepo,
  git_executor: GitCommandExecutor,
  user_email: String,
  user_name: String,
}

impl TestScenario {
  fn new() -> Self {
    let (upstream_repo, local_repo, git_executor) = setup_test_repos();
    Self {
      upstream_repo,
      local_repo,
      git_executor,
      user_email: "user@example.com".to_string(),
      user_name: "Test User".to_string(),
    }
  }

  fn with_author(mut self, email: &str, name: &str) -> Self {
    self.user_email = email.to_string();
    self.user_name = name.to_string();
    self
  }

  fn setup_development_branch(&self) -> &Self {
    self.local_repo.checkout_new_branch("development").unwrap();
    self.configure_author();
    self
  }

  fn configure_author(&self) {
    configure_test_author(&self.local_repo, &self.user_email, &self.user_name);
  }

  /// The author of the user's commits, `Name <email>`
  fn identity(&self) -> String {
    format!("{} <{}>", self.user_name, self.user_email)
  }

  /// `commits` of the user on top of the checked-out `branch`, from one history (`commit_history`)
  fn commit_on<const N: usize>(&self, branch: &str, commits: [HistoryCommit; N]) -> [String; N] {
    let identity = self.identity();
    self.local_repo.commits_on(&format!("refs/heads/{branch}"), &commits.map(|commit| commit.by(&identity)))
  }

  /// `commits` (subject, file, content) of the user on top of the checked-out `branch`, from one history
  fn create_commits(&self, branch: &str, commits: &[(String, &str, &str)]) -> Vec<String> {
    let identity = self.identity();
    let commits: Vec<HistoryCommit> = commits
      .iter()
      .map(|(subject, file, content)| HistoryCommit::new(subject.as_str(), &[(file, content)]).by(&identity))
      .collect();
    self.local_repo.commit_history(&format!("refs/heads/{branch}"), &commits)
  }

  fn simulate_commit_merge_to_master(&self, commit_hash: &str) {
    self.local_repo.checkout("main").unwrap();
    self.local_repo.cherry_pick(commit_hash).unwrap();
    self.local_repo.push("origin", "main").unwrap();
  }

  /// Resets the remote `branch` to `base`, cherry-picks `commits` onto it and fetches the result
  fn rebuild_remote_branch(&self, branch: &str, base: &str, commits: &[String]) {
    self.upstream_repo.checkout(branch).unwrap();
    self.upstream_repo.reset_hard(base).unwrap();
    for commit in commits {
      self.upstream_repo.cherry_pick(commit).unwrap();
    }
    self.local_repo.fetch_prune("origin").unwrap();
  }

  async fn run_sync(&self, branch_prefix: &str) -> TestReporter {
    let progress_reporter = TestReporter::new();
    let result = sync_branches(
      &self.git_executor,
      self.local_repo.path().to_str().unwrap(),
      branch_prefix,
      progress_reporter.clone(),
      options_with_strategy(DetectionStrategy::Rebase),
    )
    .await;
    assert!(result.is_ok(), "Sync should succeed");
    progress_reporter
  }
}

/// The author of the next commits of `repo`, appended to its config: git takes the last `user.email` and `user.name`
fn configure_test_author(repo: &TestRepo, email: &str, name: &str) {
  append_config(repo.path(), &[("user.email", email), ("user.name", name)]);
}

/// Helper function to print remote status for debugging
fn print_remote_status(branch_name: &str, status: &RemoteStatusResult) {
  println!("Remote status for {branch_name}:");
  println!("  My commits: {}", status.my_commits_count);
  println!("  Total commits: {}", status.total_commits_count);
  println!("  Commits behind: {}", status.commits_behind);
  println!("  Remote exists: {}", status.remote_exists);
}

/// Helper function to assert remote status with detailed messaging
fn assert_remote_status(events: &[SyncEvent], branch_name: &str, expected_my_commits: u32, expected_total_commits: u32, expected_commits_behind: u32, test_description: &str) {
  let status = extract_remote_status_for_branch(events, branch_name).unwrap_or_else(|| panic!("Should have received remote status update for {branch_name}"));

  print_remote_status(branch_name, &status);
  println!("Test: {test_description}");

  assert_eq!(
    status.my_commits_count, expected_my_commits,
    "Should have {} my commits for {}: {}",
    expected_my_commits, branch_name, test_description
  );
  assert_eq!(
    status.total_commits_count, expected_total_commits,
    "Should have {} total commits for {}: {}",
    expected_total_commits, branch_name, test_description
  );
  assert_eq!(
    status.commits_behind, expected_commits_behind,
    "Should have {} commits behind for {}: {}",
    expected_commits_behind, branch_name, test_description
  );
}

/// Test that reproduces the "my commits" count bug where commits already in master
/// are incorrectly counted as "my commits to push" in virtual branches.
#[test(tokio::test)]
async fn test_my_commits_count_excludes_baseline_commits() {
  let scenario = TestScenario::new();
  scenario.setup_development_branch();

  // Create two feature commits
  let commits = scenario.create_commits(
    "development",
    &[
      ("(feature-a) Implement feature A".to_string(), "feature_a.rs", "// Feature A implementation"),
      ("(other-feature) Fix important bug".to_string(), "bug_fix.rs", "// Important bug fix"),
    ],
  );

  // Push feature branch to remote first
  scenario.local_repo.checkout("main").unwrap();
  scenario.local_repo.create_branch_at("user/virtual/feature-a", &commits[0]).unwrap();
  scenario.local_repo.push("origin", "user/virtual/feature-a").unwrap();

  // Simulate that the bug fix (commit B) was merged to master
  scenario.simulate_commit_merge_to_master(&commits[1]);

  // Get old master hash (before bug fix was merged)
  let old_master = scenario
    .git_executor
    .execute_command(&["rev-parse", "HEAD~1"], scenario.local_repo.path().to_str().unwrap())
    .unwrap()
    .trim()
    .to_string();

  // Setup remote branch based on OLD master with the feature-a commit
  scenario.upstream_repo.checkout("user/virtual/feature-a").unwrap();
  scenario.upstream_repo.reset_hard(&old_master).unwrap();
  scenario.upstream_repo.cherry_pick(&commits[0]).unwrap();

  // Switch back to development branch before adding local commit
  scenario.local_repo.checkout("development").unwrap();

  // Add one more local commit
  let _commit_c = scenario
    .local_repo
    .create_commit("(feature-a) Add more to feature A", "feature_a_more.rs", "// More feature A stuff");

  scenario.local_repo.fetch_prune("origin").unwrap();

  // Run sync and verify
  let progress_reporter = scenario.run_sync("user").await;
  let events = progress_reporter.get_events();

  assert_remote_status(
    &events,
    "feature-a",
    1,
    1,
    0,
    "commit_a is patch-equivalent to remote, commit_c is new and needs to be pushed, commit_b is in baseline",
  );
}

/// Test that reproduces the exact "my commits" count bug from the io-mockk-update scenario.
#[test(tokio::test)]
async fn test_real_io_mockk_update_bug_scenario() {
  let scenario = TestScenario::new();
  scenario.setup_development_branch();

  // Create commits on the feature branch (simulating io-mockk-update)
  let commits = scenario.create_commits(
    "development",
    &[
      (
        "(io-mockk-update) update MockK to version 1.14.5".to_string(),
        "mockk_update.kt",
        "// MockK version 1.14.5 update",
      ),
      ("(io-mockk-update) fix test compatibility".to_string(), "test_fix.kt", "// Fix tests for new MockK version"),
    ],
  );

  // Create and push the virtual branch
  scenario.local_repo.checkout("main").unwrap();
  let main_base = scenario.local_repo.head();
  scenario.local_repo.create_branch_at("user/virtual/io-mockk-update", &commits[1]).unwrap();
  scenario.local_repo.push("origin", "user/virtual/io-mockk-update").unwrap();

  // Simulate that commit_a gets merged to master
  scenario.simulate_commit_merge_to_master(&commits[0]);

  // Setup remote branch based on OLD master with both commits
  scenario.rebuild_remote_branch("user/virtual/io-mockk-update", &main_base, &commits);
  scenario.local_repo.checkout("development").unwrap();

  // Run sync and verify
  let progress_reporter = scenario.run_sync("user").await;
  let events = progress_reporter.get_events();

  assert_remote_status(
    &events,
    "io-mockk-update",
    0,
    0,
    0,
    "Both commits are on the remote by content: the remote has nothing to receive",
  );
}

/// Direct test of `compute_remote_status_for_branch` function
#[test(tokio::test)]
async fn test_compute_remote_status_directly() {
  let scenario = TestScenario::new();
  scenario.setup_development_branch();

  // Create and push a test commit
  scenario.create_commits("development", &[("(test) Test commit".to_string(), "test.rs", "// Test")]);
  let latest_commit = scenario.local_repo.head();
  scenario.local_repo.create_branch_at("user/virtual/test", &latest_commit).unwrap();
  scenario.local_repo.push("origin", "user/virtual/test").unwrap();

  // Test direct function call
  let result = compute_remote_status_for_branch(
    &scenario.git_executor,
    scenario.local_repo.path().to_str().unwrap(),
    "origin",
    "user/virtual/test",
    "test",
    Some(&scenario.user_email),
    "origin/main", // baseline_branch
    None,
  )
  .unwrap();

  // Since we just pushed, should be up to date
  assert_eq!(result.unpushed_commits.len(), 0, "Should be up to date after push");
  assert_eq!(result.my_unpushed_count, 0, "Should be up to date after push");
  assert_eq!(result.commits_behind, 0, "Should be up to date after push");
  assert_eq!(result.dropped_commits, []);
  assert_eq!(result.remote_tip, Some(latest_commit), "the status names the remote commit it compared with");
  assert!(result.fast_forward);
}

/// Test scenario where a NEW commit is added after baseline merge.
#[test(tokio::test)]
async fn test_new_commit_after_baseline_merge() {
  let scenario = TestScenario::new();
  scenario.setup_development_branch();

  // Create commits on the feature branch
  let commits = scenario.create_commits(
    "development",
    &[
      ("(feature) Add feature A".to_string(), "feature_a.kt", "// Feature A implementation"),
      ("(feature) Add feature B".to_string(), "feature_b.kt", "// Feature B implementation"),
    ],
  );

  // Push feature branch to remote
  scenario.local_repo.checkout("main").unwrap();
  let main_base = scenario.local_repo.head();
  scenario.local_repo.create_branch_at("user/virtual/feature", &commits[1]).unwrap();
  scenario.local_repo.push("origin", "user/virtual/feature").unwrap();

  // Simulate that commit_a gets merged to master
  scenario.simulate_commit_merge_to_master(&commits[0]);

  // Setup remote branch with both commits based on OLD master
  scenario.rebuild_remote_branch("user/virtual/feature", &main_base, &commits);

  // Add a new commit locally (creates new unpushed commit)
  scenario.local_repo.checkout("development").unwrap();
  scenario
    .local_repo
    .create_commit("(feature) Add feature B with improvements", "feature_b.kt", "// Feature B implementation with improvements");

  // Run sync and verify
  let progress_reporter = scenario.run_sync("user").await;
  let events = progress_reporter.get_events();

  assert_remote_status(
    &events,
    "feature",
    1,
    1,
    0,
    "commit_a is in baseline, commit_b is patch-equivalent, new improved commit should be counted",
  );
}

/// Test the exact grpc-1.7.5 scenario: rebased commits with different SHAs but same content
#[test(tokio::test)]
async fn test_rebased_branch_shows_zero_unpushed() {
  let scenario = TestScenario::new().with_author("user@example.com", "Test User");
  scenario.setup_development_branch();

  // Create and push the grpc commit
  let grpc_commit = scenario
    .local_repo
    .create_commit("(grpc) update grpc from 1.73.0 to 1.75.0", "grpc_update.txt", "grpc 1.75.0");

  scenario.local_repo.checkout("main").unwrap();
  scenario.local_repo.create_branch_at("user/virtual/grpc", &grpc_commit).unwrap();
  scenario.local_repo.push("origin", "user/virtual/grpc").unwrap();

  // Simulate master getting updated by another user
  configure_test_author(&scenario.local_repo, "other@example.com", "Other User");
  scenario.local_repo.create_commit("Some other change", "other.txt", "other content");
  scenario.local_repo.push("origin", "main").unwrap();

  // Rebase the virtual branch onto new master (changes SHAs but keeps content)
  scenario.configure_author(); // Restore original user
  scenario.local_repo.checkout("user/virtual/grpc").unwrap();
  scenario.local_repo.rebase("origin/main").unwrap();

  // Test direct function call to verify content equivalence detection
  let result = compute_remote_status_for_branch(
    &scenario.git_executor,
    scenario.local_repo.path().to_str().unwrap(),
    "origin",
    "user/virtual/grpc",
    "grpc",
    Some(&scenario.user_email),
    "origin/main",
    None,
  )
  .unwrap();

  // After rebase, content should be recognized as equivalent despite different SHAs
  assert_eq!(result.my_unpushed_count, 0, "After rebase, should show 0 unpushed commits since content is equivalent");
  // the master update is on the remote already, the rebased grpc commit is on it by content: nothing to push
  assert_eq!(result.unpushed_commits, Vec::<String>::new(), "The remote has every commit by content");
  assert_eq!(result.commits_behind, 0, "Should be 0 behind - remote grpc commit is patch-equivalent after rebase");
  assert!(!result.fast_forward, "The rebased branch replaces the remote commits");
}

/// Test unrelated commits from same author are not counted as "my commits"
#[test(tokio::test)]
async fn test_unrelated_commits_from_same_author_not_counted() {
  let scenario = TestScenario::new().with_author("developer@example.com", "Developer");

  // Create BAZEL commits on one branch
  scenario.local_repo.checkout_new_branch("bazel-work").unwrap();
  scenario.configure_author();
  let bazel_commits = scenario.create_commits(
    "bazel-work",
    &[
      ("(BAZEL-9002) introduce LaunchProfileSuppressor".to_string(), "suppressor.rs", "// suppressor"),
      ("(BAZEL-9002) convert LaunchProfilesDisabler to kotlin".to_string(), "disabler.kt", "// kotlin"),
      ("(BAZEL-9002) Rename .java to .kt".to_string(), "rename.kt", "// renamed"),
      ("(BAZEL-9002) mark LaunchProfilesDisabler as internal API".to_string(), "internal.kt", "// internal"),
    ],
  );

  // Create parallel-load-state commit on another branch
  scenario.local_repo.checkout("main").unwrap();
  scenario.local_repo.checkout_new_branch("parallel-work").unwrap();
  let _parallel_commit = scenario
    .local_repo
    .create_commit("(parallel-load-state) IJPL-900002 part 8 - introduce GuardedInvoker", "invocator.rs", "// invocator");

  // Merge BAZEL commits to master
  scenario.local_repo.checkout("main").unwrap();
  for commit in &bazel_commits {
    scenario.local_repo.cherry_pick(commit).unwrap();
  }
  scenario.local_repo.push("origin", "main").unwrap();

  // Setup remote virtual branch for parallel-load-state (before BAZEL merge)
  scenario.upstream_repo.checkout("main").unwrap();
  scenario.upstream_repo.reset_hard("HEAD~4").unwrap(); // Before BAZEL commits
  let old_master = scenario.upstream_repo.head();
  scenario.upstream_repo.create_branch_at("developer/virtual/parallel-load-state", &old_master).unwrap();
  scenario.upstream_repo.checkout("developer/virtual/parallel-load-state").unwrap();
  scenario
    .upstream_repo
    .create_commit("(parallel-load-state) IJPL-900002 part 8 - introduce GuardedInvoker", "invocator.rs", "// invocator");

  // Update upstream main with BAZEL commits
  scenario.upstream_repo.checkout("main").unwrap();
  let upstream_commits = [
    ("(BAZEL-9002) introduce LaunchProfileSuppressor", "suppressor.rs", "// suppressor"),
    ("(BAZEL-9002) convert LaunchProfilesDisabler to kotlin", "disabler.kt", "// kotlin"),
    ("(BAZEL-9002) Rename .java to .kt", "rename.kt", "// renamed"),
    ("(BAZEL-9002) mark LaunchProfilesDisabler as internal API", "internal.kt", "// internal"),
  ]
  .map(|(subject, file, content)| HistoryCommit::new(subject, &[(file, content)]));
  scenario.upstream_repo.commit_history("refs/heads/main", &upstream_commits);

  // Prepare local branch with all commits for sync
  scenario.local_repo.fetch_prune("origin").unwrap();
  scenario.local_repo.checkout("parallel-work").unwrap();
  for commit in &bazel_commits {
    scenario.local_repo.cherry_pick(commit).unwrap();
  }

  // Run sync and verify BAZEL commits are NOT counted for parallel-load-state
  let progress_reporter = scenario.run_sync("developer").await;
  let events = progress_reporter.get_events();

  assert_remote_status(
    &events,
    "parallel-load-state",
    0,
    0,
    0,
    "BAZEL commits are in baseline, parallel commit is patch-equivalent - should count 0",
  );
}

/// The remote status of `user/virtual/{name}` against `origin/main`, for the user of the scenario
fn branch_status(git_executor: &GitCommandExecutor, scenario: &TestScenario, name: &str) -> domain_types::RemoteStatusUpdate {
  compute_remote_status_for_branch(
    git_executor,
    scenario.local_repo.path().to_str().unwrap(),
    "origin",
    &format!("user/virtual/{name}"),
    name,
    Some(&scenario.user_email),
    "origin/main",
    None,
  )
  .unwrap()
}

/// The remote status of `user/virtual/feature`
fn feature_status(scenario: &TestScenario) -> domain_types::RemoteStatusUpdate {
  branch_status(&scenario.git_executor, scenario, "feature")
}

/// The author time of `First` of `pushed_feature`, which a landed copy keeps
const FIRST_TIME: i64 = 1_700_000_000;

/// The pushed `user/virtual/feature` of one commit of the user, `First` (at `FIRST_TIME`), on `main`; HEAD is
/// `development`
fn pushed_feature() -> (TestScenario, String) {
  let scenario = TestScenario::new();
  scenario.setup_development_branch();
  let first = scenario.local_repo.create_commit_with_timestamp("(feature) First", "first.txt", "first", Some(FIRST_TIME));
  scenario.local_repo.create_branch_at("user/virtual/feature", &first).unwrap();
  scenario.local_repo.push("origin", "user/virtual/feature").unwrap();
  (scenario, first)
}

/// Pushes a commit of another author to `origin/main`, from the checked-out `main`
fn push_baseline_change(scenario: &TestScenario) {
  scenario.local_repo.checkout("main").unwrap();
  configure_test_author(&scenario.local_repo, "other@example.com", "Other User");
  scenario.local_repo.create_commit("Baseline change", "baseline.txt", "baseline");
  scenario.local_repo.push("origin", "main").unwrap();
  scenario.configure_author();
}

/// A branch not on the remote sends its commits, the baseline excluded; mine counts only the user's commits
#[test(tokio::test)]
async fn test_new_branch_counts_commits_by_author() {
  let scenario = TestScenario::new().with_author("user@example.com", "Test User");
  scenario.setup_development_branch();

  scenario.local_repo.create_commit("(feature) Mine", "mine.txt", "mine");
  configure_test_author(&scenario.local_repo, "other@example.com", "Other User");
  let tip = scenario.local_repo.create_commit("(feature) Theirs", "theirs.txt", "theirs");
  scenario.local_repo.create_branch_at("user/virtual/feature", &tip).unwrap();

  let result = feature_status(&scenario);

  assert!(!result.remote_exists);
  assert_eq!(result.remote_tip, None);
  assert_eq!(result.unpushed_commits.len(), 2);
  assert_eq!(result.unpushed_commits.last(), Some(&tip), "oldest first");
  assert_eq!(result.my_unpushed_count, 1, "the other author's commit is not mine");
}

/// A pushed branch rebased onto a newer baseline with a new commit: the push sends only that commit and replaces the
/// remote commits with their rebased copies
#[test(tokio::test)]
async fn test_rebased_branch_with_new_commit_is_not_fast_forward() {
  let (scenario, first) = pushed_feature();
  push_baseline_change(&scenario);
  scenario.local_repo.checkout("user/virtual/feature").unwrap();
  scenario.local_repo.rebase("origin/main").unwrap();
  let second = scenario.local_repo.create_commit("(feature) Second", "second.txt", "second");

  let result = feature_status(&scenario);

  assert_eq!(result.unpushed_commits, vec![second]);
  assert_eq!(result.my_unpushed_count, 1);
  assert_eq!(result.commits_behind, 0);
  assert_eq!(result.commits_reworded, 0, "a rebased copy keeps its message and author");
  assert!(!result.fast_forward);
  assert_eq!(result.remote_tip.as_deref(), Some(first.as_str()), "the remote still has the commit before the rebase");
}

/// The pushed feature branch with `count` commits someone else added to its remote, oldest first, fetched
fn feature_with_their_fixes(count: i64) -> (TestScenario, Vec<String>) {
  let (scenario, _) = pushed_feature();
  scenario.upstream_repo.checkout("user/virtual/feature").unwrap();
  configure_test_author(&scenario.upstream_repo, "other@example.com", "Other User");
  let theirs: Vec<String> = (0..count)
    .map(|index| {
      scenario
        .upstream_repo
        .create_commit_with_timestamp(&format!("Their fix {index}"), &format!("fix{index}.txt"), "fix", Some(1_700_000_000 + index * 60))
    })
    .collect();
  scenario.local_repo.fetch_prune("origin").unwrap();
  (scenario, theirs)
}

/// A commit the remote has from the user, pushed from another clone, is dropped like any other, but it is the user's
/// own: only the commits of another author count as someone else's work
#[test(tokio::test)]
async fn the_commits_of_others_behind_leave_out_the_users_own() {
  let (scenario, _) = feature_with_their_fixes(2);
  configure_test_author(&scenario.upstream_repo, &scenario.user_email, "Test User");
  scenario
    .upstream_repo
    .create_commit_with_timestamp("My fix from the laptop", "mine.txt", "mine", Some(1_700_001_000));
  scenario.local_repo.fetch_prune("origin").unwrap();

  let result = feature_status(&scenario);

  assert_eq!(result.commits_behind, 3);
  assert_eq!(result.others_behind, 2);
  let emails: Vec<&str> = result.dropped_commits.iter().map(|commit| commit.author_email.as_str()).collect();
  assert_eq!(emails, [scenario.user_email.as_str(), "other@example.com", "other@example.com"]);
}

/// Someone else added commits to the pushed branch: a push drops them. They are listed newest first, with their author
/// and time, up to the limit; the count covers them all, and the status names the remote head it compared with
#[test(tokio::test)]
async fn test_dropped_commits_are_listed_newest_first_up_to_the_limit() {
  let (scenario, theirs) = feature_with_their_fixes(12);

  let result = feature_status(&scenario);

  assert_eq!(result.remote_tip.as_ref(), theirs.last());
  assert_eq!(result.commits_behind, 12);
  assert_eq!(result.others_behind, 12, "all of them are someone else's");
  let listed: Vec<&str> = result.dropped_commits.iter().map(|commit| commit.id.as_str()).collect();
  let newest: Vec<&str> = theirs.iter().rev().take(DROPPED_COMMITS_LIMIT).map(String::as_str).collect();
  assert_eq!(listed, newest);
  assert_eq!(
    result.dropped_commits[0],
    DroppedCommit {
      id: theirs[11].clone(),
      subject: "Their fix 11".to_string(),
      author: "Other User".to_string(),
      author_email: "other@example.com".to_string(),
      author_time: 1_700_000_660,
    }
  );
  assert!(!result.fast_forward);
}

/// One dropped commit more than the limit is listed too: the push never says "and 1 more" (`list_cut::kept`)
#[test(tokio::test)]
async fn test_dropped_commits_one_more_than_the_limit_are_listed_whole() {
  let count = i64::try_from(DROPPED_COMMITS_LIMIT).unwrap() + 1;
  let (scenario, theirs) = feature_with_their_fixes(count);

  let result = feature_status(&scenario);

  assert_eq!(result.commits_behind, u32::try_from(count).unwrap());
  let listed: Vec<&str> = result.dropped_commits.iter().map(|commit| commit.id.as_str()).collect();
  let newest: Vec<&str> = theirs.iter().rev().map(String::as_str).collect();
  assert_eq!(listed, newest);
}

/// The remote status of `user/virtual/{branch}` in the events of a sync
fn synced_status(events: &[SyncEvent], branch: &str) -> domain_types::RemoteStatusUpdate {
  events
    .iter()
    .find_map(|event| match event {
      SyncEvent::RemoteStatusUpdate(update) if update.branch_name == branch => Some(update.clone()),
      _ => None,
    })
    .unwrap_or_else(|| panic!("{branch} has a remote status"))
}

/// The subjects of the dropped commits of a status, newest first
fn dropped_subjects(status: &domain_types::RemoteStatusUpdate) -> Vec<&str> {
  status.dropped_commits.iter().map(|commit| commit.subject.as_str()).collect()
}

/// The user amended a pushed commit: the remote has its older version, with the same author, author time and subject.
/// The push replaces it; nothing of anyone's work is dropped
#[test(tokio::test)]
async fn an_amended_commit_is_amended_not_dropped() {
  let scenario = TestScenario::new();
  scenario.setup_development_branch();
  scenario.commit_on(
    "development",
    [
      HistoryCommit::new("(feature) First", &[("first.txt", "first")]).at(1_700_000_000),
      HistoryCommit::new("(feature) Second", &[("second.txt", "second")]).at(1_700_000_100),
    ],
  );
  scenario.run_sync("user").await;
  scenario.local_repo.push("origin", "user/virtual/feature").unwrap();

  // the second commit amended: new content, the same author, author time and subject
  scenario.local_repo.reset_hard("HEAD~1").unwrap();
  scenario
    .local_repo
    .create_commit_with_timestamp("(feature) Second", "second.txt", "second, amended", Some(1_700_000_100));
  let events = scenario.run_sync("user").await.get_events();

  let status = synced_status(&events, "feature");
  assert_eq!(status.unpushed_commits.len(), 1, "the amended commit is unpushed");
  assert_eq!((status.commits_amended, status.commits_restacked, status.commits_behind), (1, 0, 0));
  assert_eq!(status.dropped_commits, []);
  assert!(!status.fast_forward, "the push replaces the older version");
}

/// The stack `login` on `auth`, synced and pushed with `auth_subject` (`// auth` its change), then made again with
/// the auth commit as `auth_again` (subject, change) at the same author time and login's commit as it was, and synced:
/// the events of that sync
async fn rebuilt_parent(scenario: &TestScenario, auth_subject: &str, auth_again: (&str, &str)) -> Vec<SyncEvent> {
  scenario.setup_development_branch();
  let base = scenario.local_repo.head();
  let commit_both = |auth: (&str, &str)| {
    scenario.commit_on(
      "development",
      [
        HistoryCommit::new(auth.0, &[("auth.rs", auth.1)]).at(1_700_000_000),
        HistoryCommit::new("(auth/login) Add form", &[("login.rs", "// login")]).at(1_700_000_100),
      ],
    );
  };
  commit_both((auth_subject, "// auth"));
  scenario.run_sync("user").await;
  scenario.local_repo.push("origin", "user/virtual/auth").unwrap();
  scenario.local_repo.push("origin", "user/virtual/login").unwrap();

  scenario.local_repo.reset_hard(&base).unwrap();
  commit_both(auth_again);
  scenario.run_sync("user").await.get_events()
}

/// The status of `login` as a push computes it, without the sync's commits: the parent's virtual branch is read
fn login_status_outside_the_sync(scenario: &TestScenario) -> domain_types::RemoteStatusUpdate {
  compute_remote_status_for_branch(
    &scenario.git_executor,
    scenario.local_repo.path().to_str().unwrap(),
    "origin",
    "user/virtual/login",
    "login",
    Some(&scenario.user_email),
    "origin/main",
    Some(StackParent {
      base: "user/virtual/auth",
      ancestors: AncestorCommits::ReadWhenNeeded,
    }),
  )
  .unwrap()
}

/// A stack whose parent commit was amended: the child's remote branch has the parent's commit as it was. Restacked,
/// in the sync (the ancestors' commits known) and outside it (read from the parent's virtual branch), never dropped
#[test(tokio::test)]
async fn a_child_of_an_amended_parent_is_restacked() {
  let scenario = TestScenario::new();
  // the auth commit amended; login's own commit stays as it is
  let events = rebuilt_parent(&scenario, "(auth) Add auth", ("(auth) Add auth", "// auth, amended")).await;

  let auth = synced_status(&events, "auth");
  assert_eq!((auth.commits_amended, auth.commits_restacked, auth.commits_behind), (1, 0, 0));
  let login = synced_status(&events, "login");
  assert_eq!(login.unpushed_commits, Vec::<String>::new(), "login's own commit is on the remote by content");
  assert_eq!((login.commits_amended, login.commits_restacked, login.commits_behind), (0, 1, 0));
  assert_eq!(login.ancestor_commits_ahead, 0, "the newer version of a remote commit is restacked, not counted twice");
  assert!(!login.fast_forward);

  let pushed = login_status_outside_the_sync(&scenario);
  assert_eq!((pushed.commits_amended, pushed.commits_restacked, pushed.commits_behind), (0, 1, 0));
  assert_eq!(pushed.ancestor_commits_ahead, 0);
}

/// The stack `login` on `auth`, one commit each, synced and both pushed; HEAD is `development`
async fn pushed_stack() -> TestScenario {
  let scenario = TestScenario::new();
  scenario.setup_development_branch();
  scenario.commit_on(
    "development",
    [
      HistoryCommit::new("(auth) Add auth", &[("auth.rs", "// auth")]).at(1_700_000_000),
      HistoryCommit::new("(auth/login) Add form", &[("login.rs", "// login")]).at(1_700_000_100),
    ],
  );
  scenario.run_sync("user").await;
  scenario.local_repo.push("origin", "user/virtual/auth").unwrap();
  scenario.local_repo.push("origin", "user/virtual/login").unwrap();
  scenario
}

/// A stack whose parent got a new commit after the child was pushed: the child's remote branch lacks it, so a Safe
/// Push of that remote branch would land an older piece. The commit is the parent's, not unpushed work of the child,
/// in the sync and outside it; once the child is pushed, nothing is ahead
#[test(tokio::test)]
async fn a_child_whose_parent_got_a_new_commit_lacks_it_on_its_remote() {
  let scenario = pushed_stack().await;

  scenario
    .local_repo
    .create_commit_with_timestamp("(auth) Fix auth", "auth.rs", "// auth, fixed", Some(1_700_000_200));
  let events = scenario.run_sync("user").await.get_events();

  let auth = synced_status(&events, "auth");
  assert_eq!((auth.unpushed_commits.len(), auth.ancestor_commits_ahead), (1, 0));
  let login = synced_status(&events, "login");
  assert_eq!(login.unpushed_commits, Vec::<String>::new(), "the new commit is auth's");
  assert_eq!((login.commits_restacked, login.commits_behind, login.ancestor_commits_ahead), (0, 0, 1));

  let pushed = login_status_outside_the_sync(&scenario);
  assert_eq!((pushed.unpushed_commits.len(), pushed.commits_restacked, pushed.ancestor_commits_ahead), (0, 0, 1));

  scenario.local_repo.push("origin", "+user/virtual/login").unwrap();
  scenario.local_repo.fetch_prune("origin").unwrap();
  assert_eq!(login_status_outside_the_sync(&scenario).ancestor_commits_ahead, 0);
}

/// A stack whose parent commit was reworded (`brd reword`: the same changes, another subject): the child's remote branch
/// has the parent's commit with its old message, which a push replaces. Restacked, in the sync and outside it; a parent
/// only rebuilt (the same message) gives the child nothing to push
#[test(tokio::test)]
async fn a_child_of_a_reworded_parent_is_restacked() {
  let scenario = TestScenario::new();
  // the auth commit reworded: the same changes, the same author and author time, a shorter subject
  let events = rebuilt_parent(&scenario, "(auth) Add auth with a subject that is far too long", ("(auth) Add auth", "// auth")).await;

  let auth = synced_status(&events, "auth");
  assert_eq!((auth.commits_reworded, auth.commits_restacked, auth.commits_behind), (1, 0, 0));
  let login = synced_status(&events, "login");
  assert_eq!(login.unpushed_commits, Vec::<String>::new(), "login's own commit is on the remote as it is");
  assert_eq!(
    (login.commits_reworded, login.commits_amended, login.commits_restacked, login.commits_behind),
    (0, 0, 1, 0),
    "the remote has auth's commit with the old subject"
  );

  assert_eq!(login.ancestor_commits_ahead, 0, "the remote has auth's commit by content");

  let pushed = login_status_outside_the_sync(&scenario);
  assert_eq!((pushed.commits_reworded, pushed.commits_restacked, pushed.commits_behind), (0, 1, 0));

  // pushed again, then both rebuilt on a newer baseline: the same messages, nothing for login to push
  scenario.local_repo.push("origin", "+user/virtual/auth").unwrap();
  scenario.local_repo.push("origin", "+user/virtual/login").unwrap();
  scenario.local_repo.checkout("main").unwrap();
  scenario.local_repo.create_commit("Upstream change", "upstream.txt", "upstream");
  scenario.local_repo.push("origin", "main").unwrap();
  scenario.local_repo.checkout("development").unwrap();
  scenario.local_repo.rebase("origin/main").unwrap();
  let events = scenario.run_sync("user").await.get_events();
  let login = synced_status(&events, "login");
  assert_eq!(
    (
      login.commits_reworded,
      login.commits_restacked,
      login.commits_landed,
      login.commits_behind,
      login.ancestor_commits_ahead
    ),
    (0, 0, 0, 0, 0)
  );
  // the remote's copies of the parent's commits have their content in the parent, above the baseline: none landed
  let pushed = login_status_outside_the_sync(&scenario);
  assert_eq!((pushed.commits_restacked, pushed.commits_landed, pushed.action), (0, 0, PushAction::UpToDate));
}

/// Someone else's commit with the subject and the author time of a commit of the branch is someone else's work: the
/// author email is part of the identity, a push drops it
#[test(tokio::test)]
async fn another_authors_commit_stays_dropped() {
  let scenario = TestScenario::new();
  scenario.setup_development_branch();
  let first = scenario.local_repo.create_commit_with_timestamp("(feature) Fix", "fix.txt", "mine", Some(1_700_000_000));
  scenario.local_repo.create_branch_at("user/virtual/feature", &first).unwrap();
  scenario.local_repo.push("origin", "user/virtual/feature").unwrap();

  scenario.upstream_repo.checkout("user/virtual/feature").unwrap();
  scenario.upstream_repo.reset_hard("main").unwrap();
  configure_test_author(&scenario.upstream_repo, "other@example.com", "Other User");
  scenario.upstream_repo.create_commit_with_timestamp("Fix", "fix.txt", "theirs", Some(1_700_000_000));
  scenario.local_repo.fetch_prune("origin").unwrap();

  let result = feature_status(&scenario);

  assert_eq!((result.commits_amended, result.commits_restacked, result.commits_behind), (0, 0, 1));
  assert_eq!(dropped_subjects(&result), ["Fix"]);
  assert_eq!(result.dropped_commits[0].author, "Other User");
}

/// The remote has the older version of a commit amended here and someone else's commit: the push replaces the one
/// and drops the other, which alone counts as behind and is listed
#[test(tokio::test)]
async fn an_amended_commit_and_a_dropped_one_are_told_apart() {
  let scenario = TestScenario::new();
  scenario.setup_development_branch();
  let base = scenario.local_repo.head();
  let first = HistoryCommit::new("(feature) First", &[("first.txt", "first")]).at(1_700_000_000);
  let [_, second] = scenario.commit_on(
    "development",
    [first.clone(), HistoryCommit::new("(feature) Second", &[("second.txt", "second")]).at(1_700_000_100)],
  );
  scenario.local_repo.create_branch_at("user/virtual/feature", &second).unwrap();
  scenario.local_repo.push("origin", "user/virtual/feature").unwrap();

  scenario.upstream_repo.checkout("user/virtual/feature").unwrap();
  configure_test_author(&scenario.upstream_repo, "other@example.com", "Other User");
  scenario
    .upstream_repo
    .create_commit_with_timestamp("Their fix", "theirs.txt", "theirs", Some(1_700_000_200));
  scenario.local_repo.fetch_prune("origin").unwrap();

  // the second commit amended
  scenario.local_repo.reset_hard(&base).unwrap();
  let [_, amended] = scenario.commit_on(
    "development",
    [first, HistoryCommit::new("(feature) Second", &[("second.txt", "second, amended")]).at(1_700_000_100)],
  );
  scenario
    .local_repo
    .git_executor()
    .execute_command(&["branch", "-f", "user/virtual/feature", &amended], scenario.local_repo.path().to_str().unwrap())
    .unwrap();

  let result = feature_status(&scenario);

  assert_eq!(result.unpushed_commits, [amended]);
  assert_eq!((result.commits_amended, result.commits_restacked, result.commits_behind), (1, 0, 1));
  assert_eq!(dropped_subjects(&result), ["Their fix"]);
  assert!(!result.fast_forward);
}

/// A pushed commit rebuilt on a baseline that changed the lines around its change: its patch differs, so
/// `--cherry-pick` can't match the remote copy, but it makes the same changes. A rebased copy, neither amended nor
/// dropped: the push replaces it as any rebased commit
#[test(tokio::test)]
async fn a_rebased_copy_whose_context_moved_is_not_amended() {
  let scenario = TestScenario::new();
  let lines = |changed: &[(usize, &str)]| {
    (1..=10)
      .map(|line| {
        changed
          .iter()
          .find(|(at, _)| *at == line)
          .map_or_else(|| format!("line {line}\n"), |(_, text)| format!("{text}\n"))
      })
      .collect::<String>()
  };
  scenario.local_repo.checkout("main").unwrap();
  scenario.configure_author();
  scenario.local_repo.create_commit("Add lines", "lines.txt", &lines(&[]));
  scenario.local_repo.push("origin", "main").unwrap();
  scenario.local_repo.checkout_new_branch("development").unwrap();
  let pushed = scenario
    .local_repo
    .create_commit_with_timestamp("(feature) Change line 5", "lines.txt", &lines(&[(5, "five")]), Some(1_700_000_000));
  scenario.local_repo.create_branch_at("user/virtual/feature", &pushed).unwrap();
  scenario.local_repo.push("origin", "user/virtual/feature").unwrap();

  // the baseline changes line 2, in the context of the change; the branch is rebuilt on it
  scenario.local_repo.checkout("main").unwrap();
  scenario.local_repo.create_commit("Change line 2", "lines.txt", &lines(&[(2, "two")]));
  scenario.local_repo.push("origin", "main").unwrap();
  scenario.local_repo.checkout("user/virtual/feature").unwrap();
  scenario.local_repo.rebase("origin/main").unwrap();
  let rebased = scenario.local_repo.head();

  let result = feature_status(&scenario);

  assert_eq!(result.unpushed_commits, [rebased], "its patch differs from the pushed one");
  assert_eq!((result.commits_amended, result.commits_restacked, result.commits_behind), (0, 0, 0));
  assert!(!result.fast_forward, "the push replaces the remote copy");
}

/// The status of `user/virtual/feature` rebuilt on `origin/main` with one new commit, its only unpushed one
fn rebuilt_with_a_new_commit(scenario: &TestScenario) -> domain_types::RemoteStatusUpdate {
  scenario.local_repo.git(&["branch", "-f", "user/virtual/feature", "origin/main"]);
  scenario.local_repo.checkout("user/virtual/feature").unwrap();
  let second = scenario.local_repo.create_commit("(feature) Second", "second.txt", "second");
  let result = feature_status(scenario);
  assert_eq!(result.unpushed_commits, [second]);
  result
}

/// A Safe Push landed a pushed commit rebuilt on a newer target, where a change below it changed its lines: the baseline
/// has a commit with its author, author time and subject but another patch, so `--cherry-mark` misses it. The remote's
/// copy is an older version of a landed commit, which a push replaces without --force; someone else's commit on the
/// remote branch stays dropped
#[test(tokio::test)]
async fn a_remote_commit_that_landed_in_the_baseline_with_other_changes_is_landed_not_dropped() {
  let (scenario, theirs) = feature_with_their_fixes(1);
  let first = scenario.local_repo.git(&["rev-parse", &format!("{}~1", theirs[0])]);

  // the landed copy: the subject without the prefix, the author and the author time kept, the content changed
  scenario.local_repo.checkout("main").unwrap();
  scenario.configure_author();
  let landed = scenario
    .local_repo
    .create_commit_with_timestamp("First", "first.txt", "first, rebuilt on a changed target", Some(FIRST_TIME));
  scenario.local_repo.push("origin", "main").unwrap();
  let result = rebuilt_with_a_new_commit(&scenario);
  assert_eq!(
    (result.commits_amended, result.commits_restacked, result.commits_landed, result.commits_behind),
    (0, 0, 1, 1)
  );
  assert_eq!(
    result.landed_commits,
    [LandedRemoteCommit {
      id: first,
      subject: "(feature) First".to_string(),
      baseline_commit: landed,
    }]
  );
  assert_eq!(dropped_subjects(&result), ["Their fix 0"], "only someone else's commit is dropped");
}

/// A pushed commit that landed as a squash merge by someone else, between other baseline commits: the baseline has its
/// patch under another identity. The copy is found by its paths and its patch id whoever wrote it, though no patch id
/// of the other baseline commits above the remote branch is read: landed, counted and not listed (its baseline commit
/// has another identity), nothing dropped
#[test(tokio::test)]
async fn a_remote_commit_squash_merged_by_someone_else_far_above_the_remote_base_is_landed() {
  let (scenario, _) = pushed_feature();
  push_baseline_change(&scenario);
  scenario.local_repo.checkout("main").unwrap();
  configure_test_author(&scenario.local_repo, "merger@example.com", "Merger");
  scenario.local_repo.create_commit("Squashed feature (#12)", "first.txt", "first");
  scenario.local_repo.create_commit("Later change", "later.txt", "later");
  scenario.local_repo.push("origin", "main").unwrap();
  scenario.configure_author();
  let result = rebuilt_with_a_new_commit(&scenario);
  assert_eq!(
    (result.commits_landed, result.commits_behind, result.commits_amended, result.commits_restacked),
    (1, 0, 0, 0)
  );
  assert!(result.landed_commits.is_empty(), "the squash merge has another identity: counted, not listed");
}

/// The stack `login` on `auth`, both pushed; then `auth` landed in `origin/main` as another commit with its patch (a
/// rebase merge), after a change of someone else when `baseline_moved`, and `login` rebuilt on `origin/main` alone, its
/// commit as it was: the remote commit of `auth` and the baseline commit that has it
async fn child_of_a_parent_that_landed(baseline_moved: bool) -> (TestScenario, String, String) {
  let scenario = pushed_stack().await;
  let pushed_auth = scenario.local_repo.git(&["rev-parse", "user/virtual/auth"]);
  let pushed_login = scenario.local_repo.git(&["rev-parse", "user/virtual/login"]);

  if baseline_moved {
    push_baseline_change(&scenario);
  }
  scenario.local_repo.checkout("main").unwrap();
  scenario.local_repo.cherry_pick(&pushed_auth).unwrap();
  scenario.local_repo.push("origin", "main").unwrap();
  let landed = scenario.local_repo.head();

  scenario.local_repo.git(&["branch", "-f", "user/virtual/login", "origin/main"]);
  scenario.local_repo.checkout("user/virtual/login").unwrap();
  scenario.local_repo.cherry_pick(&pushed_login).unwrap();
  (scenario, pushed_auth, landed)
}

/// The parent of a stack landed as other commits with its patches (a rebase merge on GitHub), and the child was rebuilt
/// on the baseline: its own commit is on the remote by content, and the remote's copy of the parent's commit has its
/// content only in the baseline. The remote branch is still built on the old baseline with the parent's old commits, so
/// a pull request from it shows the landed changes again: it is landed, the push replaces it without --force, whether
/// the trees of the two differ (the baseline moved since) or not
#[test(tokio::test)]
async fn a_child_rebuilt_on_the_baseline_after_its_parent_landed_replaces_the_parents_old_copies() {
  for baseline_moved in [false, true] {
    let (scenario, pushed_auth, landed) = child_of_a_parent_that_landed(baseline_moved).await;

    let result = branch_status(&scenario.git_executor, &scenario, "login");

    assert_eq!(result.unpushed_commits, Vec::<String>::new(), "login's own commit is on the remote by content");
    assert_eq!(
      (
        result.commits_amended,
        result.commits_restacked,
        result.commits_landed,
        result.commits_reworded,
        result.commits_behind
      ),
      (0, 0, 1, 0, 0),
      "baseline moved: {baseline_moved}"
    );
    assert_eq!(
      result.landed_commits,
      [LandedRemoteCommit {
        id: pushed_auth,
        subject: scenario.local_repo.git(&["log", "-1", "--format=%s", &landed]),
        baseline_commit: landed,
      }]
    );
    assert_eq!(result.action, PushAction::Force { drops: false, replaces: true }, "no --force: nothing is dropped");
  }
}

/// A reword keeps the changes, so the remote has the commit by content, yet in another version: its message. The
/// remote branch is not up to date, a robot would land the old message; a new author is another version too, and a copy
/// with the message and the author as pushed only rebuilt
#[test(tokio::test)]
async fn a_reworded_commit_is_not_on_the_remote_as_it_is() {
  let (scenario, _) = pushed_feature();
  let amend = |args: &[&str]| {
    scenario.local_repo.git(&[&["commit", "--amend", "--no-verify"], args].concat());
    scenario.local_repo.git(&["branch", "-f", "user/virtual/feature", "HEAD"]);
    let status = feature_status(&scenario);
    assert_eq!(status.unpushed_commits, Vec::<String>::new(), "the remote has the changes");
    assert_eq!((status.commits_amended, status.commits_landed, status.commits_behind), (0, 0, 0));
    assert!(!status.fast_forward);
    status.commits_reworded
  };

  assert_eq!(amend(&["-m", "(feature) First, reworded"]), 1, "reworded");
  assert_eq!(amend(&["-m", "(feature) First", "--author", "Other User <other@example.com>"]), 1, "another author");
  assert_eq!(amend(&["-m", "(feature) First", "--author", "Test User <user@example.com>"]), 0, "as pushed, only rebuilt");
}

/// What a status says of the remote side, and the git processes it ran by subcommand
#[derive(Debug, PartialEq, Eq)]
struct RemoteSide {
  unpushed: Vec<String>,
  behind: u32,
  fast_forward: bool,
  processes: BTreeMap<String, u32>,
}

/// The `RemoteSide` of `user/virtual/feature`, computed by an executor that counts its processes
fn counted_remote_side(scenario: &TestScenario) -> RemoteSide {
  let git_executor = GitCommandExecutor::new().with_process_stats("test");
  let status = branch_status(&git_executor, scenario, "feature");
  let processes = git_executor.process_stats().unwrap().by_command();
  RemoteSide {
    unpushed: status.unpushed_commits,
    behind: status.commits_behind,
    fast_forward: status.fast_forward,
    processes: processes.into_iter().map(|(command, stats)| (command, stats.count)).collect(),
  }
}

/// The `RemoteSide` of a status that walks: its processes read the tips of both branches, walk the unpushed commits
/// and the remote ones (behind and the fast-forward), and read the push time
fn walked(unpushed: Vec<String>, behind: u32, fast_forward: bool) -> RemoteSide {
  RemoteSide {
    unpushed,
    behind,
    fast_forward,
    processes: BTreeMap::from([("for-each-ref".to_string(), 1), ("reflog".to_string(), 1), ("rev-list".to_string(), 2)]),
  }
}

/// The walk of the remote commits tells what is behind and whether the push is a fast-forward: a patch-equivalent copy
/// of a local commit, also one in the baseline, is not behind, yet the remote tip is no ancestor of the branch. A
/// remote branch at the branch's tip walks nothing
#[test]
fn one_walk_tells_what_is_behind_and_the_fast_forward() {
  let (equal, _) = pushed_feature();
  let only_push_time = RemoteSide {
    processes: BTreeMap::from([("for-each-ref".to_string(), 1), ("reflog".to_string(), 1)]),
    ..walked(Vec::new(), 0, true)
  };
  assert_eq!(counted_remote_side(&equal), only_push_time, "the remote branch is the branch");

  let (ancestor, _) = pushed_feature();
  let second = ancestor.local_repo.create_commit("(feature) Second", "second.txt", "second");
  ancestor.local_repo.git(&["branch", "-f", "user/virtual/feature", &second]);
  assert_eq!(
    counted_remote_side(&ancestor),
    walked(vec![second], 0, true),
    "the remote branch is an ancestor of the branch"
  );

  let (rebased, _) = pushed_feature();
  push_baseline_change(&rebased);
  rebased.local_repo.checkout("user/virtual/feature").unwrap();
  rebased.local_repo.rebase("origin/main").unwrap();
  assert_eq!(
    counted_remote_side(&rebased),
    walked(Vec::new(), 0, false),
    "the remote has the branch's commits as they were before a rebase"
  );

  let (theirs, _) = pushed_feature();
  theirs.upstream_repo.checkout("user/virtual/feature").unwrap();
  configure_test_author(&theirs.upstream_repo, "other@example.com", "Other User");
  theirs.upstream_repo.create_commit("Their fix", "theirs.txt", "theirs");
  theirs.local_repo.fetch_prune("origin").unwrap();
  // a commit without a copy in the branch is looked for in the local history by its paths (`patch_equivalents`: its
  // paths, one `log` of the commits that change its file, none of the same paths, so no patch id), then in the
  // baseline by its identity (landed): one more `rev-list`
  let dropped = RemoteSide {
    processes: BTreeMap::from([
      ("diff-tree".to_string(), 1),
      ("for-each-ref".to_string(), 1),
      ("log".to_string(), 1),
      ("reflog".to_string(), 1),
      ("rev-list".to_string(), 3),
    ]),
    ..walked(Vec::new(), 1, false)
  };
  assert_eq!(counted_remote_side(&theirs), dropped, "the remote has a commit of another author");

  // First reached the baseline as a copy, and the branch is rebuilt on it with a new commit
  let (landed, first) = pushed_feature();
  push_baseline_change(&landed);
  landed.local_repo.checkout("main").unwrap();
  landed.local_repo.cherry_pick(&first).unwrap();
  landed.local_repo.push("origin", "main").unwrap();
  landed.local_repo.checkout("user/virtual/feature").unwrap();
  landed.local_repo.reset_hard("origin/main").unwrap();
  let second = landed.local_repo.create_commit("(feature) Second", "second.txt", "second");
  // the copy in the baseline is found by the paths of the remote commit and its patch id (`patch_equivalents`: two
  // `diff-tree`, one `log`, one `patch-id`), then looked for in the baseline by its identity, for the commit that has
  // it: one more `rev-list`
  let landed_copy = RemoteSide {
    processes: BTreeMap::from([
      ("diff-tree".to_string(), 2),
      ("for-each-ref".to_string(), 1),
      ("log".to_string(), 1),
      ("patch-id".to_string(), 1),
      ("reflog".to_string(), 1),
      ("rev-list".to_string(), 3),
    ]),
    ..walked(vec![second], 0, false)
  };
  assert_eq!(counted_remote_side(&landed), landed_copy, "the remote commit is in the baseline as a copy");
}

/// Pushes `user/virtual/{name}` with the reflog entry at `time`, in a translated locale: git writes the reflog message
/// of a push untranslated
fn push_at(scenario: &TestScenario, name: &str, time: u32) {
  let date = format!("@{time} +0000");
  scenario
    .local_repo
    .git_executor()
    .cmd(&["push", "origin", &format!("user/virtual/{name}")], scenario.local_repo.path_str())
    .env(&[("GIT_COMMITTER_DATE", &date), ("LC_ALL", "de_DE.UTF-8"), ("LANGUAGE", "de")])
    .text()
    .unwrap();
}

/// The push time is the time of the newest push of the remote branch from this clone, not of a fetch that moved it
/// later, also for a branch whose name holds a `{`, as the reflog selector does
#[test]
fn the_push_time_is_the_newest_push_not_a_later_fetch() {
  let scenario = TestScenario::new();
  scenario.setup_development_branch();
  let name = "fix{1}";
  let first = scenario.local_repo.create_commit("(fix) First", "first.txt", "first");
  scenario.local_repo.create_branch_at(&format!("user/virtual/{name}"), &first).unwrap();
  push_at(&scenario, name, 1_700_000_000);
  let second = scenario.local_repo.create_commit("(fix) Second", "second.txt", "second");
  scenario.local_repo.git(&["branch", "-f", &format!("user/virtual/{name}"), &second]);
  push_at(&scenario, name, 1_700_000_100);

  scenario.upstream_repo.checkout(&format!("user/virtual/{name}")).unwrap();
  scenario.upstream_repo.create_commit("Their fix", "theirs.txt", "theirs");
  scenario.local_repo.fetch_prune("origin").unwrap();

  let status = branch_status(&scenario.git_executor, &scenario, name);
  assert_eq!(status.commits_behind, 1, "the fetch moved the remote branch");
  assert_eq!(status.last_push_time, 1_700_000_100);
}

/// A virtual branch of one commit, `({name}) First`
fn one_commit_branch(scenario: &TestScenario, name: &str) {
  let commit = scenario.local_repo.create_commit(&format!("({name}) First"), &format!("{name}.txt"), name);
  scenario.local_repo.create_branch_at(&format!("user/virtual/{name}"), &commit).unwrap();
}

/// Virtual branches of one commit each, pushed at their times
fn pushed_branches(scenario: &TestScenario, pushes: &[(&str, u32)]) {
  for (name, time) in pushes {
    one_commit_branch(scenario, name);
    push_at(scenario, name, *time);
  }
}

/// The push times of the branches of an operation, read by an executor that counts its processes: `(times, processes)`
fn counted_push_times(scenario: &TestScenario, names: &[&str]) -> (Vec<u32>, BTreeMap<String, u32>) {
  let git_executor = GitCommandExecutor::new().with_process_stats("test");
  let refs: Vec<String> = names.iter().map(|name| format!("refs/remotes/origin/user/virtual/{name}")).collect();
  let push_times = PushTimes::new(refs.clone());
  let times = refs
    .iter()
    .map(|remote_ref| push_times.of(&git_executor, scenario.local_repo.path_str(), remote_ref))
    .collect();
  let processes = git_executor.process_stats().unwrap().by_command();
  (times, processes.into_iter().map(|(command, stats)| (command, stats.count)).collect())
}

/// The push times of all branches of an operation are one `reflog`, the newest push of each, a fetch not counted. A
/// remote branch deleted since its tip was read fails that read: then each branch reads its own, and the deleted one
/// has none
#[test]
fn the_push_times_of_several_branches_are_one_read() {
  let scenario = TestScenario::new();
  scenario.setup_development_branch();
  pushed_branches(&scenario, &[("pushed", 1_700_000_000), ("fetched", 1_700_000_100), ("deleted", 1_700_000_200)]);
  // `fetched` was pushed by someone else, the clone only fetched it
  let fetched = scenario.local_repo.rev_parse("user/virtual/fetched").unwrap();
  scenario.local_repo.git(&["update-ref", "-d", "refs/remotes/origin/user/virtual/fetched"]);
  scenario
    .local_repo
    .git(&["update-ref", "-m", "fetch", "refs/remotes/origin/user/virtual/fetched", &fetched]);

  let (times, processes) = counted_push_times(&scenario, &["pushed", "fetched", "deleted"]);
  assert_eq!(times, [1_700_000_000, 0, 1_700_000_200]);
  assert_eq!(processes, BTreeMap::from([("reflog".to_string(), 1)]));

  scenario.local_repo.git(&["update-ref", "-d", "refs/remotes/origin/user/virtual/deleted"]);
  let (times, processes) = counted_push_times(&scenario, &["pushed", "fetched", "deleted"]);
  assert_eq!(times, [1_700_000_000, 0, 0]);
  assert_eq!(processes, BTreeMap::from([("reflog".to_string(), 4)]), "the failed read, then one per branch");
}

/// The statuses of an operation read the push times of the remote branches that exist in one `reflog`: a branch the
/// remote never took (a first push it refused) has none, and its missing remote branch fails no read
#[test]
fn the_statuses_of_an_operation_read_the_push_times_of_existing_remote_branches_once() {
  let scenario = TestScenario::new();
  scenario.setup_development_branch();
  pushed_branches(&scenario, &[("first", 1_700_000_000), ("second", 1_700_000_100)]);
  one_commit_branch(&scenario, "refused");

  let git_executor = GitCommandExecutor::new().with_process_stats("test");
  let names = ["first", "refused", "second"];
  let local_refs: Vec<String> = names.iter().map(|name| format!("user/virtual/{name}")).collect();
  let branches: Vec<StatusBranch<'_>> = names
    .iter()
    .zip(&local_refs)
    .map(|(name, local_ref)| StatusBranch {
      local_ref,
      branch_name: name,
      parent: None,
      my_email: Some(&scenario.user_email),
    })
    .collect();
  let statuses = compute_remote_statuses(&git_executor, scenario.local_repo.path_str(), "origin", &branches, "origin/main").unwrap();

  let times: Vec<u32> = statuses.iter().map(|status| status.last_push_time).collect();
  assert_eq!(times, [1_700_000_000, 0, 1_700_000_100]);
  let reflogs = git_executor.process_stats().unwrap().by_command().get("reflog").map(|stats| stats.count);
  assert_eq!(reflogs, Some(1), "one read of both, not a failed one and one per branch");
}

/// The branch `feature` of one commit of the user, synced and pushed; HEAD is `development`
async fn synced_and_pushed_feature() -> TestScenario {
  let scenario = TestScenario::new();
  scenario.setup_development_branch();
  scenario.commit_on("development", [HistoryCommit::new("(feature) First", &[("first.txt", "first")]).at(1_700_000_000)]);
  scenario.run_sync("user").await;
  scenario.local_repo.push("origin", "user/virtual/feature").unwrap();
  scenario
}

/// Someone's commit on `master` of the remote, the baseline of the sync (`origin/master`), fetched; HEAD is `development`
fn push_baseline_commit(scenario: &TestScenario) {
  configure_test_author(&scenario.upstream_repo, "other@example.com", "Other User");
  scenario
    .upstream_repo
    .create_commit_with_timestamp("Baseline change", "baseline.txt", "baseline", Some(1_700_000_300));
  scenario.local_repo.checkout("development").unwrap();
  scenario.local_repo.fetch_prune("origin").unwrap();
}

/// Update Project: `development` rebased onto the newer `origin/master`
fn update_development(scenario: &TestScenario) {
  scenario.local_repo.checkout("development").unwrap();
  scenario.local_repo.rebase("origin/master").unwrap();
}

/// Replaces the remote `user/virtual/feature` with a copy of its tip commit on `base`, committed at another time, so a
/// copy on the same base has another id (same-second copies are the same commit), and fetches it; HEAD is `development`
fn push_feature_copy_on(scenario: &TestScenario, base: &str) -> String {
  let repo = &scenario.local_repo;
  let tip = repo.rev_parse("user/virtual/feature").unwrap();
  repo.git(&["checkout", "--detach", base]);
  repo.git(&["cherry-pick", "--no-commit", &tip]);
  let copy = repo.commit_with(&["-C", &tip], &[("GIT_COMMITTER_DATE", "1700000500 +0000")]);
  repo.git(&["push", "origin", &format!("+{copy}:refs/heads/user/virtual/feature")]);
  repo.checkout("development").unwrap();
  repo.fetch_prune("origin").unwrap();
  copy
}

/// `synced_and_pushed_feature`, then a commit on the baseline, Update Project and a sync: the events of that sync
async fn rebuilt_on_a_newer_baseline() -> (TestScenario, Vec<SyncEvent>) {
  let scenario = synced_and_pushed_feature().await;
  push_baseline_commit(&scenario);
  update_development(&scenario);
  let events = scenario.run_sync("user").await.get_events();
  (scenario, events)
}

/// The user pushed a branch, then Update Project rebuilt it on the newer baseline: the remote has its commits by content,
/// on the older baseline. Up to date, the row stays quiet, but on an older base, which an asked push moves onto the
/// current one. Pushed, it is on the current base: neither up to date by content alone nor on an older base
#[test(tokio::test)]
async fn a_branch_rebuilt_on_a_newer_baseline_after_its_push_is_up_to_date_on_an_older_base() {
  let (scenario, events) = rebuilt_on_a_newer_baseline().await;

  let status = synced_status(&events, "feature");
  assert_eq!(status.action, PushAction::UpToDate, "the remote has the commits by content");
  assert!(!status.fast_forward);
  assert!(status.older_base, "the remote has them on the older baseline");

  scenario.local_repo.push("origin", "+user/virtual/feature").unwrap();
  scenario.local_repo.fetch_prune("origin").unwrap();
  let events = scenario.run_sync("user").await.get_events();
  let status = synced_status(&events, "feature");
  assert_eq!((status.action, status.older_base), (PushAction::UpToDate, false), "pushed: the remote is at the tip");
}

/// The remote has the branch's commits under other hashes on the same baseline, as after an unapply and a reapply or a
/// new signature: not on an older base, the push would only replace the copies
#[test(tokio::test)]
async fn a_branch_rebuilt_under_other_hashes_on_the_same_baseline_is_not_on_an_older_base() {
  let scenario = synced_and_pushed_feature().await;
  let base = scenario.local_repo.rev_parse("origin/master").unwrap();
  let copy = push_feature_copy_on(&scenario, &base);
  let events = scenario.run_sync("user").await.get_events();

  let status = synced_status(&events, "feature");
  assert_eq!(status.remote_tip.as_deref(), Some(copy.as_str()));
  assert_ne!(scenario.local_repo.rev_parse("user/virtual/feature").unwrap(), copy, "another copy of the commit");
  assert_eq!(status.action, PushAction::UpToDate);
  assert!(!status.fast_forward);
  assert!(!status.older_base, "the same base");
}

/// A stack rebuilt with its parent on the newer baseline: both remote branches have their commits on the older one
#[test(tokio::test)]
async fn a_stacked_branch_rebuilt_with_its_parent_on_a_newer_baseline_is_on_an_older_base() {
  let scenario = pushed_stack().await;
  push_baseline_commit(&scenario);
  update_development(&scenario);
  let events = scenario.run_sync("user").await.get_events();

  for branch in ["auth", "login"] {
    let status = synced_status(&events, branch);
    assert_eq!((branch, status.action, status.older_base), (branch, PushAction::UpToDate, true));
  }
}

/// The branch is still on the older baseline (fetched, not updated), its remote branch was pushed from another clone on
/// the newer one: a push would move the remote back, so it is not on an older base
#[test(tokio::test)]
async fn a_remote_branch_on_a_newer_baseline_than_the_branch_is_not_on_an_older_base() {
  let scenario = synced_and_pushed_feature().await;
  push_baseline_commit(&scenario);
  let newer = scenario.local_repo.rev_parse("origin/master").unwrap();
  push_feature_copy_on(&scenario, &newer);
  let events = scenario.run_sync("user").await.get_events();

  let status = synced_status(&events, "feature");
  assert!(status.needs_push(), "the remote has baseline commits the branch lacks");
  assert!(!status.older_base, "the branch is on the older baseline");
}

/// The branch was rebuilt on a newer baseline than its remote branch, then a newer one still was fetched without an
/// update: the branch is not on the baseline tip, so it is not told on an older base, whatever its remote has
#[test(tokio::test)]
async fn a_branch_behind_the_fetched_baseline_is_not_on_an_older_base() {
  let (scenario, events) = rebuilt_on_a_newer_baseline().await;
  assert!(synced_status(&events, "feature").older_base, "on the baseline tip");

  scenario
    .upstream_repo
    .create_commit_with_timestamp("Newer baseline change", "newer.txt", "newer", Some(1_700_000_400));
  scenario.local_repo.fetch_prune("origin").unwrap();
  let events = scenario.run_sync("user").await.get_events();

  let status = synced_status(&events, "feature");
  assert_eq!(status.action, PushAction::UpToDate, "the remote has the commits by content");
  assert!(!status.older_base, "the branch is behind the fetched baseline");
}

/// A branch the sync built without a remote branch takes no walk: its unpushed commits are the commits the sync built,
/// and the user's are counted by author as a walk counts them. The status is the one the walk of a push outside the
/// sync tells, a stacked branch without its parent's commits
#[test(tokio::test)]
async fn a_branch_the_sync_built_without_a_remote_branch_has_the_status_of_its_walk() {
  let scenario = TestScenario::new();
  scenario.setup_development_branch();
  let mine = scenario.identity();
  let theirs = "Other Author <other@example.com>";
  scenario.local_repo.commits_on(
    "refs/heads/development",
    &[
      HistoryCommit::new("(auth) Add the token", &[("auth.rs", "// token")]).by(&mine),
      HistoryCommit::new("(auth) Check the token", &[("check.rs", "// check")]).by(theirs),
      HistoryCommit::new("(auth/login) Add the form", &[("login.rs", "// form")]).by(&mine),
    ],
  );
  let git = GitCommandExecutor::new().with_process_stats("sync");

  let progress = TestReporter::new();
  sync_branches(
    &git,
    scenario.local_repo.path().to_str().unwrap(),
    "user",
    progress.clone(),
    options_with_strategy(DetectionStrategy::Rebase),
  )
  .await
  .unwrap();
  let events = progress.get_events();

  assert_eq!(
    git.process_stats().unwrap().by_command().get("rev-list"),
    None,
    "no walk of a branch without a remote branch"
  );
  let path = scenario.local_repo.path().to_str().unwrap();
  let walked = |name: &str, parent: Option<StackParent<'_>>| {
    compute_remote_status_for_branch(
      &scenario.git_executor,
      path,
      "origin",
      &format!("user/virtual/{name}"),
      name,
      Some(&scenario.user_email),
      "origin/main",
      parent,
    )
    .unwrap()
  };
  let auth = synced_status(&events, "auth");
  assert_eq!((auth.unpushed_commits.len(), auth.my_unpushed_count, auth.remote_exists), (2, 1, false));
  assert_eq!(auth, walked("auth", None));
  let parent = StackParent {
    base: "user/virtual/auth",
    ancestors: AncestorCommits::ReadWhenNeeded,
  };
  let login = synced_status(&events, "login");
  assert_eq!((login.unpushed_commits.len(), login.my_unpushed_count), (1, 1), "the parent's commits are not the child's");
  assert_eq!(login, walked("login", Some(parent)));
}
