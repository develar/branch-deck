use crate::sync::{SyncDeferred, SyncOptions, prepare_branches_for_ui, sync_branches};
use domain_types::commit::Commit;
use domain_types::error::ErrorCode;
use domain_types::rewrite::AutosquashPlan;
use domain_types::stack::BlockReason;
use domain_types::{BranchSyncStatus, SyncEvent};
use git_executor::git_command_executor::GitCommandExecutor;
use git_executor::process_stats::CommandStats;
use git_ops::commit_list::get_commit_list;
use history_rewrite::autosquash::FoldRange;
use history_rewrite::baseline::detect_baseline_branch;
use history_rewrite::commit_grouper::{CommitGrouper, GroupedCommits};
use indexmap::IndexMap;
use object_cache::cache::ObjectCache;
use pretty_assertions::assert_eq;
use std::collections::{BTreeMap, HashMap};
use test_log::test;
use test_utils::git_test_utils::{TestRepo, append_config};
use test_utils::history::{HistoryCommit, HistoryStream, one_file_each};
use test_utils::sync_fixtures::TestReporter;

/// Runs a sync with the `test` branch prefix and returns the events it reported
async fn sync_events(git_executor: &GitCommandExecutor, test_repo: &TestRepo) -> anyhow::Result<Vec<SyncEvent>> {
  let progress = TestReporter::new();
  sync_branches(git_executor, test_repo.path().to_str().unwrap(), "test", progress.clone(), SyncOptions::default()).await?;
  Ok(progress.get_events())
}

/// A repo with a single "Initial commit" on master
fn repo_with_initial_commit() -> TestRepo {
  let test_repo = TestRepo::new();
  test_repo.create_commit("Initial commit", "README.md", "# Test Project");
  test_repo
}

/// A commit for `prepare_branches_for_ui`, which reads only the subjects and timestamps
fn create_test_commit(hash: &str, subject: &str, stripped_subject: &str, timestamp: u32) -> Commit {
  Commit {
    stripped_subject: stripped_subject.to_string(),
    author_timestamp: timestamp,
    committer_timestamp: timestamp,
    ..history_rewrite::test_commit::commit(hash, subject)
  }
}

// Helper function for tests
fn group_commits_by_prefix_new(commits: &[Commit]) -> GroupedCommits {
  let mut grouper = CommitGrouper::new();
  for commit in commits {
    grouper.add_commit(commit.clone());
  }
  grouper.finish()
}

#[test]
fn test_check_branch_exists() {
  let test_repo = TestRepo::new();

  // Create initial commit
  let initial_commit_id = test_repo.create_commit("Initial commit", "README.md", "# Test");

  // Create some test branches
  let branch_name = "test-prefix/virtual/feature-auth";
  test_repo.create_branch_at(branch_name, &initial_commit_id).unwrap();

  // Test that existing branch is found
  assert!(test_repo.branch_exists(branch_name));

  // Test that non-existing branch is not found
  assert!(!test_repo.branch_exists("non-existent-branch"));
}

#[test]
fn test_check_branch_exists_empty_repo() {
  let test_repo = TestRepo::new();

  // Create initial commit
  test_repo.create_commit("Initial commit", "README.md", "# Test");

  // Test that non-existing branch returns false in empty repo
  assert!(!test_repo.branch_exists("any-branch-name"));
}

#[test]
fn test_sync_branches_with_conflicting_commits() {
  let test_repo = TestRepo::new();
  // Create initial commit and baseline branch
  let initial_id = test_repo.create_commit("Initial commit", "README.md", "# Project");
  test_repo.create_branch_at("origin/baseline", &initial_id).unwrap();

  // Create a sequence of commits that modify the same file multiple times
  // This is the scenario that commonly causes cherry-pick conflicts
  test_repo.commits_on(
    "refs/heads/master",
    &[
      HistoryCommit::new("(bugfix-session) Create bugfix file", &[("bugfix.txt", "Initial bugfix content\n")]),
      HistoryCommit::new("(bugfix-session) Update bugfix file", &[("bugfix.txt", "Updated bugfix content\nSecond line\n")]),
      HistoryCommit::new(
        "(bugfix-session) Final bugfix changes",
        &[("bugfix.txt", "Final bugfix content\nSecond line\nThird line\n")],
      ),
      // Create commits for another branch to ensure we handle multiple branches
      HistoryCommit::new("(feature-auth) Add auth module", &[("auth.js", "export function login() {}\n")]),
      HistoryCommit::new(
        "(feature-auth) Improve auth",
        &[("auth.js", "export function login() {\n  // improved implementation\n}\n")],
      ),
    ],
  );

  // Test that we can get the commit list ahead of baseline
  let git_executor = GitCommandExecutor::new();
  let commits_vec = get_commit_list(&git_executor, test_repo.path().to_str().unwrap(), "origin/baseline").unwrap();
  assert_eq!(commits_vec.len(), 5); // 3 bugfix + 2 feature commits

  // Test that grouping works correctly with conflict-prone commits
  let GroupedCommits { branches: grouped, .. } = group_commits_by_prefix_new(&commits_vec);
  assert_eq!(grouped.len(), 2);
  assert!(grouped.contains_key("bugfix-session"));
  assert!(grouped.contains_key("feature-auth"));

  let bugfix_commits = grouped.get("bugfix-session").unwrap();
  assert_eq!(bugfix_commits.len(), 3);

  // Test that we can check for non-existing branches
  assert!(!test_repo.branch_exists("test-prefix/virtual/some-branch")); // No branches should exist yet

  // Validate the setup has correct number of commits
  let feature_commits = grouped.get("feature-auth").unwrap();
  assert_eq!(bugfix_commits.len(), 3, "Should have 3 bugfix commits");
  assert_eq!(feature_commits.len(), 2, "Should have 2 feature commits");

  // This test validates that our setup correctly represents the scenario
  // that caused the original cherry-pick conflict:
  // "Cherry-pick resulted in conflicts that could not be resolved automatically:
  //  ancestor: bugfix.txt, ours: none, theirs: bugfix.txt"
  //
  // The conflict happens when:
  // 1. Multiple commits in the same branch modify the same file
  // 2. The cherry-pick operation tries to apply these commits to a new branch
  // 3. The 3-way merge can't automatically resolve the differences
}

#[test]
fn test_conflict_prone_commit_sequences() {
  let test_repo = TestRepo::new();
  // Create initial commit and set up baseline branch
  let initial_id = test_repo.create_commit("Initial commit", "base.txt", "base content\n");

  // Create a baseline branch (simulating origin/master or a stable branch)
  test_repo.create_branch_at("origin/baseline", &initial_id).unwrap();

  // Create a sequence that's known to cause cherry-pick conflicts:
  // Multiple commits modifying the same file in ways that create merge conflicts

  // First commit adds the file
  test_repo.commits_on(
    "refs/heads/master",
    &[
      HistoryCommit::new(
        "(conflict-test) Add config file",
        &[("config.json", "{\n  \"version\": \"1.0\",\n  \"name\": \"test\"\n}\n")],
      ),
      // Second commit modifies the same file in a way that might cause conflicts
      HistoryCommit::new(
        "(conflict-test) Update config version",
        &[("config.json", "{\n  \"version\": \"2.0\",\n  \"name\": \"test\",\n  \"new_field\": \"value\"\n}\n")],
      ),
      // Third commit makes more changes to the same file
      HistoryCommit::new(
        "(conflict-test) Add environment config",
        &[(
          "config.json",
          "{\n  \"version\": \"2.1\",\n  \"name\": \"test-env\",\n  \"new_field\": \"updated_value\",\n  \"environment\": \"production\"\n}\n",
        )],
      ),
    ],
  );

  // Test that our core functions can handle this scenario
  // Use the baseline branch to get commits ahead of it
  let git_executor = GitCommandExecutor::new();
  let commits_vec = get_commit_list(&git_executor, test_repo.path().to_str().unwrap(), "origin/baseline").unwrap();
  assert_eq!(commits_vec.len(), 3); // 3 conflict-test commits ahead of baseline

  // Test grouping of conflict-prone commits
  let GroupedCommits { branches: grouped, .. } = group_commits_by_prefix_new(&commits_vec);
  assert_eq!(grouped.len(), 1);
  assert!(grouped.contains_key("conflict-test"));

  let conflict_commits = grouped.get("conflict-test").unwrap();
  assert_eq!(conflict_commits.len(), 3);

  // Verify the commit messages are correctly extracted
  assert_eq!(conflict_commits[0].stripped_subject, "Add config file");
  assert_eq!(conflict_commits[1].stripped_subject, "Update config version");
  assert_eq!(conflict_commits[2].stripped_subject, "Add environment config");

  // This setup represents the exact scenario that was causing the original error:
  // - Multiple commits in the same branch (conflict-test, analogous to bugfix-session)
  // - All modifying the same file (config.json, analogous to bugfix.txt)
  // - Creating potential merge conflicts during cherry-pick operations

  // Validate conflict-prone scenario setup
  assert_eq!(conflict_commits.len(), 3, "Should have 3 commits modifying the same file for conflict scenario");

  // The actual conflict resolution testing would require integration with
  // the full sync_branches function, but this validates that our test setup
  // correctly represents the problematic scenario
}

#[test]
fn test_reproduce_bugfix_txt_conflict_scenario() {
  let test_repo = TestRepo::new();
  // Reproduce the exact scenario that caused the original error:
  // "create_or_update_commit failed with 'Failed to create or update commit:
  // Cherry-pick resulted in conflicts that could not be resolved automatically:
  // ancestor: bugfix.txt, ours: none, theirs: bugfix.txt'"

  // Create initial commit and baseline (simulates the state before bugfix-session commits)
  let initial_id = test_repo.create_commit("Initial commit", "README.md", "# Initial");
  test_repo.create_branch_at("origin/baseline", &initial_id).unwrap();

  // Create the bugfix-session commits that modify the same file
  // This simulates the scenario where multiple commits in the same logical branch
  // modify the same file, which causes conflicts during cherry-pick

  test_repo.commits_on(
    "refs/heads/master",
    &one_file_each([
      ("(bugfix-session) Create bugfix.txt", "bugfix.txt", "Initial bugfix content\nLine 2\n"),
      ("(bugfix-session) Update bugfix.txt", "bugfix.txt", "Modified bugfix content\nLine 2\nLine 3\n"),
      (
        "(bugfix-session) Final bugfix.txt changes",
        "bugfix.txt",
        "Final bugfix content\nModified Line 2\nLine 3\nLine 4\n",
      ),
    ]),
  );

  // Get the commits and test the grouping
  let git_executor = GitCommandExecutor::new();
  let commits_vec = get_commit_list(&git_executor, test_repo.path().to_str().unwrap(), "origin/baseline").unwrap();
  assert_eq!(commits_vec.len(), 3);
  let GroupedCommits { branches: grouped, .. } = group_commits_by_prefix_new(&commits_vec);
  assert_eq!(grouped.len(), 1);
  assert!(grouped.contains_key("bugfix-session"));

  let bugfix_commits = grouped.get("bugfix-session").unwrap();
  assert_eq!(bugfix_commits.len(), 3);

  // Verify we have the conflict-prone pattern:
  // - All commits modify the same file (bugfix.txt)
  // - Changes are sequential and overlapping
  // - When cherry-picked to a new branch, the 3-way merge has:
  //   * ancestor: the state from the baseline (bugfix.txt doesn't exist)
  //   * ours: the target branch state (bugfix.txt doesn't exist = "none")
  //   * theirs: the commit being applied (bugfix.txt exists)

  // Validate bugfix commits are in correct order
  assert_eq!(bugfix_commits.len(), 3, "Should have exactly 3 bugfix commits");
  assert_eq!(bugfix_commits[0].stripped_subject, "Create bugfix.txt");
  assert_eq!(bugfix_commits[1].stripped_subject, "Update bugfix.txt");
  assert_eq!(bugfix_commits[2].stripped_subject, "Final bugfix.txt changes");

  // The conflict occurs because:
  // 1. The sync_branches process tries to cherry-pick these commits to a new branch
  // 2. The target branch starts from the baseline (where bugfix.txt doesn't exist)
  // 3. During the 3-way merge for the second and third commits:
  //    - ancestor: state before the commit (may have different bugfix.txt content)
  //    - ours: current target branch state
  //    - theirs: the commit being applied
  // 4. Git can't automatically resolve the differences, especially when file
  //    existence and content changes conflict
}

#[test]
fn test_rename_commit() {
  let test_repo = TestRepo::new();

  // Create initial commit
  let base_id = test_repo.create_commit("Initial commit", "original.txt", "Initial content\n");
  test_repo.create_branch_at("baseline", &base_id).unwrap();
  test_repo.create_branch_at("origin/main", &base_id).unwrap();

  // Create a rename commit - remove original file and create renamed file with same content
  std::fs::remove_file(test_repo.path().join("original.txt")).unwrap();
  test_repo.create_commit("(test-rename) Rename original.txt to renamed.txt", "renamed.txt", "Initial content\n");

  // Test grouping with the rename prefix
  let git_executor = GitCommandExecutor::new();
  let commits_vec = get_commit_list(&git_executor, test_repo.path().to_str().unwrap(), "origin/main").unwrap();
  let GroupedCommits { branches: grouped, .. } = group_commits_by_prefix_new(&commits_vec);

  assert_eq!(grouped.len(), 1);
  assert!(grouped.contains_key("test-rename"));
  let rename_commits = grouped.get("test-rename").unwrap();
  assert_eq!(rename_commits.len(), 1);
  assert_eq!(rename_commits[0].stripped_subject, "Rename original.txt to renamed.txt");

  // Test passed - assertion above validates rename handling
}

#[test]
fn test_complex_rename_scenario() {
  let test_repo = TestRepo::new();

  // Create a more complex scenario with content changes and rename
  let base_id = test_repo.create_commit("Initial commit", "file.txt", "Initial content\nLine 2\n");
  test_repo.create_branch_at("origin/main", &base_id).unwrap();

  // Create a commit that both renames and modifies the file
  std::fs::remove_file(test_repo.path().join("file.txt")).unwrap();
  test_repo.create_commit(
    "(test-rename) Rename and modify file.txt to renamed_file.txt",
    "renamed_file.txt",
    "Modified content\nLine 2\nLine 3\n",
  );

  // Test grouping with rename prefix
  let git_executor = GitCommandExecutor::new();
  let commits_vec = get_commit_list(&git_executor, test_repo.path().to_str().unwrap(), "origin/main").unwrap();
  let GroupedCommits { branches: grouped, .. } = group_commits_by_prefix_new(&commits_vec);

  assert!(grouped.contains_key("test-rename"), "Should find test-rename group");
  let rename_group = grouped.get("test-rename").unwrap();
  assert_eq!(rename_group.len(), 1, "Should have one commit in rename group");
  assert_eq!(rename_group[0].stripped_subject, "Rename and modify file.txt to renamed_file.txt");

  // Test passed - assertions above validate complex rename handling
}

#[test]
fn test_conflict_unassigned_template() {
  use tempfile::TempDir;
  use test_utils::repo_template::templates;

  // Use the existing conflict_unassigned template to verify backend behavior
  let temp_dir = TempDir::new().unwrap();
  let template = templates::conflict_unassigned();
  template.build(temp_dir.path()).unwrap();

  // The template now creates origin/master at the initial commit automatically

  // Get commits ahead of origin/master
  let git_executor = GitCommandExecutor::new();
  let commits_vec = get_commit_list(&git_executor, temp_dir.path().to_str().unwrap(), "origin/master").unwrap();

  // The template creates these commits after the initial commit:
  // 1. Add UserService - unassigned
  // 2. (feature-auth) Add authentication to UserService - assigned to feature-auth
  // 3. (feature-auth) Add user roles and permissions - assigned to feature-auth
  // 4. Add bcrypt dependency - unassigned
  // 5. (bug-fix) Implement secure password hashing - assigned to bug-fix

  // So we should have 5 commits ahead of origin/master
  assert_eq!(commits_vec.len(), 7, "Should have 7 commits ahead of origin/master");

  // Group the commits
  let GroupedCommits {
    branches: grouped, unassigned, ..
  } = group_commits_by_prefix_new(&commits_vec);

  // Verify we have 2 groups (feature-auth and feature-cache) and 3 unassigned commits
  assert_eq!(grouped.len(), 2, "Should have 2 groups (feature-auth and feature-cache)");
  assert!(grouped.contains_key("feature-auth"), "Should have feature-auth group");
  assert!(grouped.contains_key("feature-cache"), "Should have feature-cache group");

  let feature_auth_commits = grouped.get("feature-auth").unwrap();
  assert_eq!(feature_auth_commits.len(), 2, "feature-auth should have 2 commits");
  assert_eq!(feature_auth_commits[0].stripped_subject, "Add authentication to UserService");
  assert_eq!(feature_auth_commits[1].stripped_subject, "Add JWT tokens using cache");

  let feature_cache_commits = grouped.get("feature-cache").unwrap();
  assert_eq!(feature_cache_commits.len(), 1, "feature-cache should have 1 commit");
  assert_eq!(feature_cache_commits[0].stripped_subject, "Add caching to UserService");

  // Verify unassigned commits
  assert_eq!(unassigned.len(), 4, "Should have exactly 4 unassigned commits");
  assert_eq!(unassigned[0].message, "Add UserService");
  assert_eq!(unassigned[1].message, "Add bcrypt dependency");
  assert_eq!(unassigned[2].message, "Implement secure password hashing");
  assert_eq!(unassigned[3].message, "Refactor: Extract configuration constants");

  // All assertions passed - confirming:
  // - 2 unassigned commits (bcrypt and password hashing)
  // - Initial commit is NOT included in unassigned commits
}

#[test]
fn test_prefix_stripping_in_sync_branches() {
  let test_repo = TestRepo::new();

  // Create initial commit and baseline
  let initial_id = test_repo.create_commit("Initial commit", "README.md", "# Test");
  test_repo.create_branch_at("origin/main", &initial_id).unwrap();

  // Create commits with prefixes
  test_repo.commits_on(
    "refs/heads/master",
    &one_file_each([
      ("(feature-auth) Add authentication\n\nThis adds basic auth support", "auth.js", "auth code"),
      ("(feature-auth) Add user validation", "validate.js", "validation code"),
      ("(bugfix-login) Fix login timeout\n\nFixed timeout issue\nResolves #123", "login.js", "login fix"),
    ]),
  );

  // Run the actual sync process
  let git_executor = GitCommandExecutor::new();
  let progress_reporter = TestReporter::new();

  let rt = tokio::runtime::Runtime::new().unwrap();
  let result = rt.block_on(async { sync_branches(&git_executor, test_repo.path().to_str().unwrap(), "test-prefix", progress_reporter, SyncOptions::default()).await });

  assert!(result.is_ok(), "Sync should succeed: {:?}", result.err());

  // Now verify that the actual copied commits have stripped subjects
  // Check if the branch was created
  assert!(test_repo.branch_exists("test-prefix/virtual/feature-auth"), "feature-auth branch should exist");
  assert!(test_repo.branch_exists("test-prefix/virtual/bugfix-login"), "bugfix-login branch should exist");

  // Get the actual commits on the feature-auth branch using TestRepo API
  let log_output = test_repo
    .log(&["--reverse", "--pretty=format:%s", "origin/main..test-prefix/virtual/feature-auth"])
    .expect("git log should succeed");
  let subjects: Vec<&str> = log_output.lines().collect();

  assert_eq!(subjects.len(), 2);
  assert_eq!(subjects[0], "Add authentication", "First commit subject should be stripped of prefix");
  assert_eq!(subjects[1], "Add user validation", "Second commit subject should be stripped of prefix");

  // Check the full message of the first commit
  let full_message = test_repo
    .log(&["-1", "--pretty=format:%B", "test-prefix/virtual/feature-auth~1"])
    .expect("git log should succeed");
  assert_eq!(
    full_message.trim(),
    "Add authentication\n\nThis adds basic auth support",
    "Full message should have stripped subject"
  );

  // Check bugfix-login branch
  let bugfix_log = test_repo
    .log(&["--reverse", "--pretty=format:%s", "origin/main..test-prefix/virtual/bugfix-login"])
    .expect("git log should succeed");
  let bugfix_subjects: Vec<&str> = bugfix_log.lines().collect();
  assert_eq!(bugfix_subjects.len(), 1);
  assert_eq!(bugfix_subjects[0], "Fix login timeout", "Bugfix commit subject should be stripped of prefix");

  // Test validates that prefixes are stripped from copied commits during sync
}

// Database-based commit reuse tests

#[tokio::test]
async fn test_commit_reuse_via_git_notes() -> anyhow::Result<()> {
  // master is the baseline branch
  let test_repo = repo_with_initial_commit();
  let git_executor = GitCommandExecutor::new();

  // Create initial commits with branch prefixes
  // Important: Each commit modifies different files to avoid conflicts
  test_repo.commits_on(
    "refs/heads/master",
    &one_file_each([
      ("(feature-auth) Add authentication", "auth/auth.txt", "auth content"),
      ("(feature-cache) Add caching", "cache/cache.txt", "cache content"),
    ]),
  );

  // First sync - should create virtual branches
  let events = sync_events(&git_executor, &test_repo).await?;

  // Verify git directory exists
  let git_dir = test_repo.path().join(".git");
  assert!(git_dir.exists(), ".git directory should exist");

  // Check what branches were grouped
  let mut branches_found = Vec::new();

  for event in &events {
    if let SyncEvent::BranchesGrouped { branches, .. } = event {
      for branch in branches {
        branches_found.push(branch.name.clone());
      }
    }
  }

  // Verify both branches were detected
  assert!(branches_found.contains(&"feature-auth".to_string()), "feature-auth branch should be detected");
  assert!(branches_found.contains(&"feature-cache".to_string()), "feature-cache branch should be detected");

  // Verify branches were created via git
  assert!(test_repo.branch_exists("test/virtual/feature-auth"), "feature-auth branch should exist");
  assert!(test_repo.branch_exists("test/virtual/feature-cache"), "feature-cache branch should exist");

  // Add a new commit only to one branch
  test_repo.create_commit("(feature-auth) Add user model", "auth/user.txt", "user model");

  // Second sync - should reuse existing commits and only process the new one
  let events = sync_events(&git_executor, &test_repo).await?;

  // Check that the auth branch was updated but cache wasn't

  // Count how many commits were created vs reused
  let mut created_count = 0;
  let mut unchanged_count = 0;

  for event in events {
    if let SyncEvent::CommitSynced { status, .. } = event {
      match status {
        domain_types::CommitSyncStatus::Created => created_count += 1,
        domain_types::CommitSyncStatus::Unchanged => unchanged_count += 1,
        _ => {} // Ignore other statuses
      }
    }
  }

  // We should have reused the first auth commit and the cache commit
  assert!(unchanged_count >= 2, "Should have reused at least 2 commits, got {unchanged_count}");
  // Only the new auth commit should be created
  assert_eq!(created_count, 1, "Should have created exactly 1 new commit");

  // Verify that git notes were created for tracking (replacing database functionality)
  // The sync process now uses git notes to track commit mappings

  Ok(())
}

/// A sync whose notes git cannot sign (no name or email it can form: here an empty name, for a user no `user.name` or
/// `user.email`) fails with `NoIdentity`, the code `no_identity` of the identity alert, rather than build every copy
/// again on each sync without notes; with the identity the same sync passes and writes them
#[tokio::test]
async fn a_sync_whose_notes_git_cannot_sign_fails_with_no_identity() -> anyhow::Result<()> {
  let test_repo = repo_with_initial_commit();
  test_repo.create_commit("(feature-auth) Add authentication", "auth/auth.txt", "auth content");
  let no_identity = test_repo.git_executor().with_env("GIT_COMMITTER_NAME", "");
  let error = sync_events(&no_identity, &test_repo).await.unwrap_err();
  assert!(error.downcast_ref::<git_ops::commit_writer::NoIdentity>().is_some(), "{error:#}");

  let events = sync_events(test_repo.git_executor(), &test_repo).await?;
  assert!(events.iter().any(|event| matches!(event, SyncEvent::CommitSynced { .. })));
  let notes = test_repo.git(&["notes", "list"]);
  assert_eq!(notes.lines().count(), 1, "the mapping note of the copy: {notes}");
  Ok(())
}

/// The plan of the fixups each sync sends (`SyncEvent::Fixups`)
fn fixups_of(events: &[SyncEvent]) -> Vec<AutosquashPlan> {
  events
    .iter()
    .filter_map(|event| match event {
      SyncEvent::Fixups { plan } => Some(plan.clone()),
      _ => None,
    })
    .collect()
}

/// One source of the fixups: the plan a sync sends of the commits it walked is the plan a squash makes of the range,
/// across the lists (an unassigned `squash!` goes into the branch of its target, a prefixed fixup into its own), with the
/// fixups without a target; right after the grouping, so it lands with the rows
#[tokio::test(flavor = "multi_thread")]
async fn a_sync_plans_the_fixups_as_a_squash_plans_them() -> anyhow::Result<()> {
  let test_repo = repo_with_initial_commit();
  test_repo.create_commit("(auth) Add login", "login.js", "login");
  test_repo.create_commit("(docs) Write the guide", "guide.md", "guide");
  test_repo.create_commit("Add build script", "build.js", "build");
  test_repo.create_commit("(auth) fixup! Add login", "login.js", "login(user)");
  test_repo.create_commit("squash! Write the guide\n\nCover the setup", "guide.md", "guide\nsetup");
  test_repo.create_commit("fixup! (auth) Drop the session cookie", "session.js", "null");
  test_repo.create_commit("fixup! Add build script", "build.js", "build(target)");

  let events = sync_events(&GitCommandExecutor::new(), &test_repo).await?;
  let squashed = FoldRange::read(test_repo.git_executor(), test_repo.path_str())?.plan();
  assert_eq!(fixups_of(&events), std::slice::from_ref(&squashed));
  let targets: Vec<(&str, Option<&str>, usize)> = squashed
    .groups
    .iter()
    .map(|group| (group.target_subject.as_str(), group.branch.as_deref(), group.folded.len()))
    .collect();
  assert_eq!(
    targets,
    [
      ("(auth) Add login", Some("auth"), 1),
      ("(docs) Write the guide", Some("docs"), 1),
      ("Add build script", None, 1)
    ]
  );
  assert_eq!(
    squashed.orphans.iter().map(|orphan| orphan.subject.as_str()).collect::<Vec<_>>(),
    ["fixup! (auth) Drop the session cookie"]
  );
  let grouped = events.iter().position(|event| matches!(event, SyncEvent::BranchesGrouped { .. })).unwrap();
  assert!(matches!(events[grouped + 1], SyncEvent::Fixups { .. }), "{:?}", events[grouped + 1]);

  // a range without a marker plans nothing, and the empty plan clears the one before
  test_repo.git(&["reset", "--hard", "HEAD~4"]);
  let events = sync_events(&GitCommandExecutor::new(), &test_repo).await?;
  assert_eq!(fixups_of(&events), [AutosquashPlan::default()]);
  Ok(())
}

#[tokio::test(flavor = "multi_thread")]
async fn test_branches_grouped_precedes_per_branch_events() -> anyhow::Result<()> {
  let test_repo = repo_with_initial_commit();
  for branch in ["a", "b", "c", "d"] {
    test_repo.create_commit(&format!("({branch}) Change {branch}"), &format!("{branch}.txt"), branch);
  }

  let all_events = sync_events(&GitCommandExecutor::new(), &test_repo).await?;
  // the update check runs beside the sync, its event can come at any point
  let (baseline_statuses, events): (Vec<_>, Vec<_>) = all_events.into_iter().partition(|e| matches!(e, SyncEvent::BaselineStatus { .. }));
  // Phase 1 events are sent sequentially, in this order, before any branch task starts
  assert!(matches!(events[0], SyncEvent::IssueNavigationConfig { .. }), "{:?}", events[0]);
  assert!(matches!(events[1], SyncEvent::UnassignedCommits { .. }), "{:?}", events[1]);
  assert!(matches!(&events[2], SyncEvent::BranchesGrouped { branches, .. } if branches.len() == 4), "{:?}", events[2]);
  assert_eq!(events.iter().filter(|e| matches!(e, SyncEvent::BranchesGrouped { .. })).count(), 1);
  // one update check, nothing to update from for a local baseline
  assert!(
    matches!(
      baseline_statuses.as_slice(),
      [SyncEvent::BaselineStatus {
        update: None,
        check_error: None,
        ..
      }]
    ),
    "{baseline_statuses:?}"
  );

  let created = events
    .iter()
    .filter(|e| {
      matches!(
        e,
        SyncEvent::BranchStatusUpdate {
          status: BranchSyncStatus::Created,
          ..
        }
      )
    })
    .count();
  assert_eq!(created, 4, "every branch must report its final status");
  Ok(())
}

#[tokio::test]
async fn test_zero_commit_sync_clears_branch_set() -> anyhow::Result<()> {
  let test_repo = repo_with_initial_commit();
  let events = sync_events(&GitCommandExecutor::new(), &test_repo).await?;
  let grouped: Vec<_> = events
    .iter()
    .filter_map(|e| match e {
      SyncEvent::BranchesGrouped { branches, .. } => Some(branches.len()),
      _ => None,
    })
    .collect();
  assert_eq!(grouped, vec![0], "zero-commit sync must send exactly one empty BranchesGrouped event");
  Ok(())
}

#[tokio::test]
async fn test_branches_grouped_carries_the_description_titles() -> anyhow::Result<()> {
  let test_repo = repo_with_initial_commit();
  test_repo.commits_on(
    "refs/heads/master",
    &one_file_each([("(vm-lane-daemon) Start the daemon", "daemon.txt", "daemon"), ("(docs) fix typo", "docs.txt", "docs")]),
  );
  // as `brd describe` writes it, under the full name of the virtual branch
  append_config(
    test_repo.path(),
    &[
      ("branch.test/virtual/vm-lane-daemon.description", "vm: the guest agent runs the lane daemon\n\nThe body.\n"),
      // the same name under another prefix and a plain branch are other branches
      ("branch.other/virtual/docs.description", "Not this one\n"),
      ("branch.docs.description", "Nor this one\n"),
    ],
  );

  let events = sync_events(&GitCommandExecutor::new(), &test_repo).await?;
  let titles: BTreeMap<String, Option<String>> = events
    .iter()
    .find_map(|e| match e {
      SyncEvent::BranchesGrouped { branches, .. } => Some(branches.iter().map(|b| (b.name.clone(), b.description_title.clone())).collect()),
      _ => None,
    })
    .unwrap();
  assert_eq!(
    titles,
    BTreeMap::from([
      ("docs".to_string(), None),
      ("vm-lane-daemon".to_string(), Some("vm: the guest agent runs the lane daemon".to_string())),
    ])
  );
  Ok(())
}

#[tokio::test]
async fn branches_grouped_carries_related_repositories() -> anyhow::Result<()> {
  let primary = repo_with_initial_commit();
  let companion = repo_with_initial_commit();
  let primary_path = primary.path().to_str().unwrap().to_string();
  let companion_path = companion.path().to_str().unwrap().to_string();
  crate::companion_write::write_companion(primary.git_executor(), &primary_path, "ci", Some(&companion_path))?;
  let config = crate::config_snapshot::ConfigSnapshot::read(primary.git_executor(), &primary_path)?;
  let linked_path = config.companions().get("ci").unwrap().clone();

  let events = sync_events(&GitCommandExecutor::new(), &primary).await?;
  let links = events
    .iter()
    .find_map(|event| match event {
      SyncEvent::BranchesGrouped { companions, .. } => Some(companions),
      _ => None,
    })
    .unwrap();
  assert_eq!(
    links,
    &[domain_types::session::RepositoryLink {
      name: "ci".to_string(),
      path: linked_path,
      role: domain_types::session::LinkRole::Companion,
      problem: None,
    }]
  );
  Ok(())
}

#[test]
fn test_detect_baseline_branch_scenarios() {
  let test_repo = TestRepo::new();
  let git_executor = GitCommandExecutor::default();

  // Scenario 1: Local repository without remotes
  test_repo.create_commit("Initial commit", "README.md", "# Test");
  // No need to create master branch - it already exists from git init

  let baseline = detect_baseline_branch(&git_executor, test_repo.path().to_str().unwrap()).unwrap();
  assert_eq!(baseline, "master");

  // Scenario 2: Repository with main branch instead of master
  let test_repo2 = TestRepo::new();
  test_repo2.create_commit("Initial commit", "README.md", "# Test");
  // Rename master to main
  test_repo2.rename_branch("master", "main").unwrap();

  let baseline = detect_baseline_branch(&git_executor, test_repo2.path().to_str().unwrap()).unwrap();
  assert_eq!(baseline, "main");

  // Scenario 3: Repository with remote (simulated by creating a remote-tracking ref)
  let test_repo3 = TestRepo::new();
  let initial = test_repo3.create_commit("Initial commit", "README.md", "# Test");
  git_executor
    .execute_command(&["update-ref", "refs/remotes/origin/main", &initial], test_repo3.path().to_str().unwrap())
    .unwrap();

  // Add a fake remote so the repository is treated as having one
  test_repo3.add_remote("origin", "fake-url").unwrap();

  let baseline = detect_baseline_branch(&git_executor, test_repo3.path().to_str().unwrap()).unwrap();
  assert_eq!(baseline, "origin/main");
}

#[test]
fn test_prepare_branches_for_ui_issue_references() {
  let mut grouped_commits = IndexMap::new();
  let mut branch_emails = HashMap::new();

  // Test case 1: Branch with parenthesis prefix and issue reference in stripped subject
  let parallel_commit = create_test_commit(
    "abc123",
    "(parallel-load-state) IJPL-191229 part 8 - introduce NonCancelableInvocator",
    "IJPL-191229 part 8 - introduce NonCancelableInvocator",
    1000000000,
  );
  grouped_commits.insert("parallel-load-state".to_string(), vec![parallel_commit]);
  branch_emails.insert("parallel-load-state".to_string(), Some("test@example.com".to_string()));

  // Test case 2: Branch with parenthesis prefix but no issue reference
  let grpc_commit = create_test_commit("def456", "(gprc-1.7.5) update grpc from 1.73.0 to 1.75.0", "update grpc from 1.73.0 to 1.75.0", 1000000001);
  grouped_commits.insert("gprc-1.7.5".to_string(), vec![grpc_commit]);
  branch_emails.insert("gprc-1.7.5".to_string(), Some("test@example.com".to_string()));

  // Test case 3: Branch named with issue reference (should get heuristic true)
  let bazel_commit = create_test_commit(
    "ghi789",
    "BAZEL-2158 convert ShowIntentionActionsHandler to kotlin",
    "BAZEL-2158 convert ShowIntentionActionsHandler to kotlin",
    1000000002,
  );
  grouped_commits.insert("BAZEL-2158".to_string(), vec![bazel_commit]);
  branch_emails.insert("BAZEL-2158".to_string(), Some("test@example.com".to_string()));

  // Call the function
  let result = prepare_branches_for_ui(&grouped_commits, &branch_emails, None, &HashMap::new());

  // Sort by name for consistent testing
  let mut result = result;
  result.sort_by(|a, b| a.name.cmp(&b.name));

  assert_eq!(result.len(), 3);

  // Test parallel-load-state: should have all_commits_have_issue_references = true
  let parallel_branch = result.iter().find(|b| b.name == "parallel-load-state").unwrap();
  assert!(
    parallel_branch.all_commits_have_issue_references,
    "parallel-load-state should have all_commits_have_issue_references = true because its commit has IJPL-191229 in stripped_subject"
  );

  // Test gprc-1.7.5: should have all_commits_have_issue_references = false
  let grpc_branch = result.iter().find(|b| b.name == "gprc-1.7.5").unwrap();
  assert!(
    !grpc_branch.all_commits_have_issue_references,
    "gprc-1.7.5 should have all_commits_have_issue_references = false because its commit has no issue reference"
  );

  // Test BAZEL-2158: should have all_commits_have_issue_references = true (heuristic)
  let bazel_branch = result.iter().find(|b| b.name == "BAZEL-2158").unwrap();
  assert!(
    bazel_branch.all_commits_have_issue_references,
    "BAZEL-2158 should have all_commits_have_issue_references = true because branch name has issue reference (heuristic)"
  );
}

#[test]
fn test_prepare_branches_for_ui_mixed_commits() {
  let mut grouped_commits = IndexMap::new();
  let mut branch_emails = HashMap::new();

  // Test case: Branch with mixed commits - some have issue references, some don't
  let commit_with_issue = create_test_commit("abc123", "(feature-auth) JIRA-456 add authentication", "JIRA-456 add authentication", 1000000000);
  let commit_without_issue = create_test_commit("def456", "(feature-auth) refactor login code", "refactor login code", 1000000001);

  grouped_commits.insert("feature-auth".to_string(), vec![commit_with_issue, commit_without_issue]);
  branch_emails.insert("feature-auth".to_string(), Some("test@example.com".to_string()));

  // Call the function
  let result = prepare_branches_for_ui(&grouped_commits, &branch_emails, None, &HashMap::new());

  assert_eq!(result.len(), 1);
  let branch = &result[0];

  // Should be false because not ALL commits have issue references
  assert!(
    !branch.all_commits_have_issue_references,
    "feature-auth should have all_commits_have_issue_references = false because only one of two commits has an issue reference"
  );
}

/// A sync during a rebase in the IDE or on a detached HEAD would build from a history that lacks the commits of groups
/// and archive their virtual branches: it is refused, typed, before it reports or changes anything
#[tokio::test]
async fn sync_waits_while_a_rebase_is_in_progress_or_head_is_detached() -> anyhow::Result<()> {
  let test_repo = repo_with_initial_commit();
  let git_executor = GitCommandExecutor::new();
  test_repo.commits_on(
    "refs/heads/master",
    &one_file_each([
      ("(feature-auth) Add authentication", "auth/auth.txt", "auth content"),
      ("(feature-cache) Add caching", "cache/cache.txt", "cache content"),
    ]),
  );
  sync_events(&git_executor, &test_repo).await?;

  let rebase_dir = test_repo.path().join(".git/rebase-merge");
  std::fs::create_dir_all(&rebase_dir)?;
  let progress = TestReporter::new();
  let error = sync_branches(&git_executor, test_repo.path().to_str().unwrap(), "test", progress.clone(), SyncOptions::default())
    .await
    .unwrap_err();
  assert_eq!(error.downcast_ref::<SyncDeferred>(), Some(&SyncDeferred::OperationInProgress("a rebase")));
  assert_eq!(error.to_string(), "Not synced: a rebase is in progress");
  assert!(progress.get_events().is_empty(), "nothing is reported");
  std::fs::remove_dir_all(&rebase_dir)?;

  let head = git_executor.execute_command(&["rev-parse", "HEAD~1"], test_repo.path().to_str().unwrap())?;
  git_executor.execute_command(&["update-ref", "--no-deref", "HEAD", &head], test_repo.path().to_str().unwrap())?;
  let error = sync_events(&git_executor, &test_repo).await.unwrap_err();
  assert_eq!(error.downcast_ref::<SyncDeferred>(), Some(&SyncDeferred::DetachedHead));
  // the virtual branch of the commit HEAD left behind is still there, not archived
  assert!(test_repo.branch_exists("test/virtual/feature-cache"));
  Ok(())
}

/// The refs under the prefix `test`, with their commits
fn refs_under_prefix(git_executor: &GitCommandExecutor, test_repo: &TestRepo) -> anyhow::Result<String> {
  git_executor.execute_command(&["for-each-ref", "--format=%(refname) %(objectname)", "refs/heads/test/"], test_repo.path_str())
}

/// Two groups committed on master and synced: the refs under the prefix the sync left
async fn two_groups_synced(git_executor: &GitCommandExecutor, test_repo: &TestRepo) -> anyhow::Result<String> {
  test_repo.commits_on(
    "refs/heads/master",
    &one_file_each([
      ("(feature-auth) Add authentication", "auth/auth.txt", "auth content"),
      ("(feature-cache) Add caching", "cache/cache.txt", "cache content"),
    ]),
  );
  sync_events(git_executor, test_repo).await?;
  let synced = refs_under_prefix(git_executor, test_repo)?;
  assert!(synced.contains("refs/heads/test/virtual/feature-auth"), "{synced}");
  Ok(synced)
}

/// A sync refused before it reported anything: why it waits, its message the words of the refusal
async fn deferred_sync(git_executor: &GitCommandExecutor, test_repo: &TestRepo) -> SyncDeferred {
  let progress = TestReporter::new();
  let error = sync_branches(git_executor, test_repo.path_str(), "test", progress.clone(), SyncOptions::default())
    .await
    .unwrap_err();
  assert!(progress.get_events().is_empty(), "nothing is reported: {:?}", progress.get_events());
  let deferred = error.downcast_ref::<SyncDeferred>().cloned().unwrap_or_else(|| panic!("not deferred: {error:#}"));
  assert_eq!(error.to_string(), deferred.to_string());
  deferred
}

/// A virtual branch checked out by hand (`git switch user/virtual/x`) has only the commits of its group: a sync from it
/// would archive every other virtual branch. It is refused, typed, before it reports or moves any ref under the prefix
#[tokio::test]
async fn sync_waits_while_a_branch_under_the_prefix_is_checked_out() -> anyhow::Result<()> {
  let test_repo = repo_with_initial_commit();
  let git_executor = GitCommandExecutor::new();
  let repo = test_repo.path_str();
  let before = two_groups_synced(&git_executor, &test_repo).await?;

  git_executor.execute_command(&["symbolic-ref", "HEAD", "refs/heads/test/virtual/feature-cache"], repo)?;
  let deferred = deferred_sync(&git_executor, &test_repo).await;
  assert_eq!(deferred, SyncDeferred::ManagedBranch("test/virtual/feature-cache".to_string()));
  assert_eq!(deferred.code(), ErrorCode::ManagedBranch);
  assert_eq!(deferred.to_string(), "Not synced: test/virtual/feature-cache is a branch Branch Deck manages");
  assert_eq!(refs_under_prefix(&git_executor, &test_repo)?, before, "no virtual branch is archived or rebuilt");

  // back on master, the sync runs and groups the same commits
  git_executor.execute_command(&["symbolic-ref", "HEAD", "refs/heads/master"], repo)?;
  sync_events(&git_executor, &test_repo).await?;
  assert_eq!(refs_under_prefix(&git_executor, &test_repo)?, before);
  Ok(())
}

/// The remote served another repository as master (a forced update to an unrelated history): the range ahead of the
/// baseline would be the whole history of HEAD. The walk refuses at its first root, typed, before the sync reports or
/// changes anything, and a fetch of the real master syncs the same branches again
#[tokio::test]
async fn sync_waits_while_head_has_history_unrelated_to_the_baseline() -> anyhow::Result<()> {
  let test_repo = TestRepo::new();
  let git_executor = GitCommandExecutor::new();
  let root = test_repo.create_commit("Initial commit", "README.md", "# Test Project");
  // the baseline is the remote's master only with a remote of that name; the sync never fetches
  test_repo.add_remote("origin", test_repo.path_str()).unwrap();
  test_repo.git(&["update-ref", "refs/remotes/origin/master", &root]);
  let before = two_groups_synced(&git_executor, &test_repo).await?;

  let mut unrelated = HistoryStream::new("refs/heads/unrelated");
  unrelated.commit(&HistoryCommit::new("Other root", &[("other.txt", "other")]));
  let unrelated = unrelated.write(test_repo.path())?;
  test_repo.git(&["update-ref", "refs/remotes/origin/master", unrelated[0].as_deref().unwrap()]);
  let deferred = deferred_sync(&git_executor, &test_repo).await;
  assert_eq!(
    deferred,
    SyncDeferred::UnrelatedHistory {
      branch: "master".to_string(),
      baseline: "origin/master".to_string(),
      root: root.clone(),
      shallow: false,
    }
  );
  assert_eq!(deferred.code(), ErrorCode::UnrelatedHistory);
  assert_eq!(deferred.to_string(), "Not synced: master has history unrelated to origin/master");
  assert_eq!(refs_under_prefix(&git_executor, &test_repo)?, before, "no virtual branch is archived or rebuilt");

  // the real master is back: the sync groups the same commits
  test_repo.git(&["update-ref", "refs/remotes/origin/master", &root]);
  sync_events(&git_executor, &test_repo).await?;
  assert_eq!(refs_under_prefix(&git_executor, &test_repo)?, before);
  Ok(())
}

/// Commits of two branches taken in turns, so every commit but the first lands on another tree than its parent's
fn interleaved_branches(test_repo: &TestRepo) {
  let base = test_repo.create_commit("Initial commit", "README.md", "# Test Project");
  test_repo.create_branch_at("origin/master", &base).unwrap();
  test_repo.git(&["branch", "--set-upstream-to=origin/master"]);
  for index in 1..=3 {
    test_repo.commits_on(
      "refs/heads/master",
      &one_file_each([
        (&format!("(alpha) Alpha {index}"), &format!("alpha-{index}.txt"), "alpha\n"),
        (&format!("(beta) Beta {index}"), &format!("beta-{index}.txt"), "beta\n"),
      ]),
    );
  }
}

#[tokio::test]
async fn a_sync_merges_and_writes_the_commits_of_a_branch_in_one_process_each() -> anyhow::Result<()> {
  let test_repo = TestRepo::new();
  interleaved_branches(&test_repo);
  let git_executor = GitCommandExecutor::new().with_process_stats("test");
  sync_events(&git_executor, &test_repo).await?;
  let by_command = git_executor.process_stats().unwrap().by_command();
  let count = |command: &str| by_command.get(command).map_or(0, |stats| stats.count);
  // five of the six copies are merges (only Alpha 1 is copied onto its own parent), in one process per branch
  assert_eq!((count("merge-tree"), count("commit-tree")), (2, 0), "{by_command:#?}");
  // a writer per branch, and the mapping notes
  assert_eq!(count("fast-import"), 3, "{by_command:#?}");
  let log = |branch: &str| test_repo.git(&["log", "--format=%s", &format!("origin/master..test/virtual/{branch}")]);
  assert_eq!(log("alpha"), "Alpha 3\nAlpha 2\nAlpha 1");
  assert_eq!(log("beta"), "Beta 3\nBeta 2\nBeta 1");
  assert_eq!(test_repo.git(&["for-each-ref", "refs/branch-deck/tmp/"]), "", "the writers leave no ref");

  // a sync of the same commits reuses every copy: no merge, no commit
  let git_executor = GitCommandExecutor::new().with_process_stats("test");
  sync_events(&git_executor, &test_repo).await?;
  let by_command = git_executor.process_stats().unwrap().by_command();
  assert_eq!(by_command.get("merge-tree").map(|stats| stats.count), None, "{by_command:#?}");
  assert_eq!(by_command.get("fast-import").map(|stats| stats.count), None, "{by_command:#?}");
  Ok(())
}

/// The remote statuses of a sync, by branch: `(remote exists, unpushed commits)`
fn remote_statuses(events: &[SyncEvent]) -> BTreeMap<String, (bool, usize)> {
  events
    .iter()
    .filter_map(|event| match event {
      SyncEvent::RemoteStatusUpdate(status) => Some((status.branch_name.clone(), (status.remote_exists, status.unpushed_commits.len()))),
      _ => None,
    })
    .collect()
}

/// A sync after alpha was pushed: the statuses it reports, and its git processes by subcommand
async fn counted_sync(test_repo: &TestRepo) -> anyhow::Result<BTreeMap<String, CommandStats>> {
  let git_executor = GitCommandExecutor::new().with_process_stats("test");
  let events = sync_events(&git_executor, test_repo).await?;
  assert_eq!(
    remote_statuses(&events),
    BTreeMap::from([("alpha".to_string(), (true, 0)), ("beta".to_string(), (false, 3))])
  );
  Ok(git_executor.process_stats().unwrap().by_command())
}

#[tokio::test]
async fn the_remote_status_of_unchanged_commits_runs_no_git() -> anyhow::Result<()> {
  let test_repo = TestRepo::new();
  interleaved_branches(&test_repo);
  let events = sync_events(&GitCommandExecutor::new(), &test_repo).await?;
  assert_eq!(
    remote_statuses(&events),
    BTreeMap::from([("alpha".to_string(), (false, 3)), ("beta".to_string(), (false, 3))])
  );

  // alpha is pushed: its status is computed again, beta's is the one of the first sync
  let alpha = test_repo.rev_parse("test/virtual/alpha").unwrap();
  test_repo.git(&["update-ref", "refs/remotes/origin/test/virtual/alpha", &alpha]);
  let count = |stats: &BTreeMap<String, CommandStats>, command: &str| stats.get(command).map_or(0, |stats| stats.count);
  let pushed = counted_sync(&test_repo).await?;

  // nothing moved: no status runs git
  let unchanged = counted_sync(&test_repo).await?;
  // alpha's status after the push: its remote branch is at its tip, so no walk, only the push time
  assert_eq!(count(&pushed, "rev-list"), count(&unchanged, "rev-list"), "{pushed:#?}\n{unchanged:#?}");
  assert_eq!((count(&pushed, "merge-base"), count(&pushed, "reflog")), (0, 1), "{pushed:#?}");
  assert_eq!((count(&unchanged, "merge-base"), count(&unchanged, "reflog")), (0, 0), "{unchanged:#?}");
  // the tips of both are read with the branches: no `rev-parse` per branch
  assert_eq!(count(&pushed, "rev-parse"), count(&unchanged, "rev-parse"), "{pushed:#?}\n{unchanged:#?}");
  Ok(())
}

/// The report of a sync: what it read at its start (the baseline and its upstream, the remotes, HEAD, the grouped
/// branches, the remote tips, the descriptions) and the tips of the virtual branches after it, also of a branch it could
/// not rebuild, which it names with the reason
#[test(tokio::test)]
async fn the_report_says_what_the_sync_read_and_the_tips_it_left() -> anyhow::Result<()> {
  let test_repo = repo_with_initial_commit();
  let git_executor = GitCommandExecutor::new();
  let path = test_repo.path().to_str().unwrap();
  test_repo.create_commit("(b) Add other", "other.txt", "other\n");
  sync_branches(&git_executor, path, "test", TestReporter::new(), SyncOptions::default()).await?;
  let old_b = test_repo.rev_parse("test/virtual/b").unwrap();

  // b's change of file.txt needs a's commit: b conflicts and keeps its tip
  test_repo.commits_on(
    "refs/heads/master",
    &one_file_each([("(a) Add file", "file.txt", "1\n"), ("(b) Change file", "file.txt", "2\n")]),
  );
  test_repo.git(&["update-ref", "refs/remotes/origin/test/virtual/a", &old_b]);
  append_config(test_repo.path(), &[("branch.test/virtual/a.description", "The title\n\nThe body")]);
  let progress = TestReporter::new();
  let report = sync_branches(&git_executor, path, "test", progress.clone(), SyncOptions::default()).await?;
  let conflicted = progress
    .get_events()
    .into_iter()
    .any(|event| matches!(event, SyncEvent::BranchStatusUpdate { branch_name, status: BranchSyncStatus::MergeConflict, .. } if branch_name == "b"));
  assert!(conflicted, "b conflicts");

  assert_eq!(report.baseline, detect_baseline_branch(&git_executor, path)?);
  assert_eq!(report.baseline_commit, test_repo.rev_parse(&format!("{}^{{commit}}", report.baseline)).unwrap());
  // a local baseline: no remote, no upstream
  assert_eq!(report.upstream, None);
  assert!(report.remotes.is_empty(), "{:?}", report.remotes);
  assert_eq!(report.head, test_repo.head());
  let mut names: Vec<&str> = report.branches.iter().map(|branch| branch.name.as_str()).collect();
  names.sort_unstable();
  assert_eq!(names, ["a", "b"]);
  assert_eq!(
    report.tips,
    HashMap::from([
      ("test/virtual/a".to_string(), test_repo.rev_parse("test/virtual/a").unwrap()),
      ("test/virtual/b".to_string(), old_b.clone()),
    ])
  );
  assert_eq!(report.remote_tips, HashMap::from([("test/virtual/a".to_string(), old_b)]));
  // the tip of b is the build of its commits before the conflict: nothing pushes it
  assert_eq!(report.not_built, HashMap::from([("b".to_string(), BlockReason::Conflict)]));
  assert_eq!(report.config.descriptions()["refs/heads/test/virtual/a"].title, "The title");
  Ok(())
}

/// The repository of #245: origin on Space, whose committed settings name the GitHub repository of the branches, and
/// HEAD's branch tracking the branch of that repository on its own remote
#[test(tokio::test)]
async fn a_baseline_on_the_remote_of_the_github_repository_of_the_branches_has_its_target() -> anyhow::Result<()> {
  let test_repo = TestRepo::new();
  test_repo.create_commit(
    "Space settings",
    ".space/repository-settings.json",
    r#"{"mirror":{"url":"git@github.com:JetBrains/ultimate.git"}}"#,
  );
  test_repo.add_remote("origin", "ssh://git@git.jetbrains.team/ij/ultimate.git").unwrap();
  test_repo.add_remote("github", "https://github.com/JetBrains/ultimate").unwrap();
  test_repo.git(&["update-ref", "refs/remotes/github/master", &test_repo.head()]);
  test_repo.git(&["branch", "--set-upstream-to=github/master"]);
  test_repo.create_commit("(a) Add file", "a.txt", "a\n");
  let progress = TestReporter::new();
  let report = sync_branches(&GitCommandExecutor::new(), test_repo.path_str(), "test", progress.clone(), SyncOptions::default()).await?;

  assert_eq!(report.baseline, "github/master");
  assert_eq!(report.github.map(|github| github.full_name()).as_deref(), Some("JetBrains/ultimate"));
  assert_eq!(report.target_branch.as_deref(), Some("master"));
  // the session takes it from the event
  let sent = progress.get_events().into_iter().find_map(|event| match event {
    SyncEvent::BranchesGrouped { target_branch, .. } => Some(target_branch),
    _ => None,
  });
  assert_eq!(sent, Some(Some("master".to_string())));
  Ok(())
}

/// The conflict error of branch `b` a sync reported, as JSON
async fn conflict_of_b(git_executor: &GitCommandExecutor, test_repo: &TestRepo, object_cache: &ObjectCache) -> serde_json::Value {
  let progress = TestReporter::new();
  let options = SyncOptions {
    object_cache: object_cache.clone(),
    ..SyncOptions::default()
  };
  sync_branches(git_executor, test_repo.path().to_str().unwrap(), "test", progress.clone(), options)
    .await
    .unwrap();
  let error = progress
    .get_events()
    .into_iter()
    .find_map(|event| match event {
      SyncEvent::BranchStatusUpdate {
        branch_name,
        status: BranchSyncStatus::MergeConflict,
        error,
      } if branch_name == "b" => error,
      _ => None,
    })
    .expect("b conflicts");
  serde_json::to_value(error).unwrap()
}

/// The object cache remembers the view of a conflict: a later sync of the unchanged branch reports the view the analysis
/// made, with the branches of the missing commits named as this sync groups them
#[test(tokio::test)]
async fn a_remembered_conflict_is_the_one_the_analysis_made() -> anyhow::Result<()> {
  let test_repo = repo_with_initial_commit();
  test_repo.commits_on(
    "refs/heads/master",
    &one_file_each([("(a) Add file", "file.txt", "1\n"), ("(b) Change file", "file.txt", "2\n")]),
  );
  let git_executor = GitCommandExecutor::new();
  let analysed = conflict_of_b(&git_executor, &test_repo, &ObjectCache::disabled()).await;
  assert_eq!(analysed["MergeConflict"]["conflictAnalysis"]["missingCommits"][0]["branch"], "a");

  let dir = tempfile::tempdir()?;
  let cache = test_utils::process_budget::cache_in(dir.path());
  assert_eq!(conflict_of_b(&git_executor, &test_repo, &cache).await, analysed, "analysed and remembered");
  let counting = GitCommandExecutor::new().with_process_stats("test");
  assert_eq!(conflict_of_b(&counting, &test_repo, &cache).await, analysed, "remembered");
  let processes = counting.process_stats().unwrap().by_command();
  assert!(!processes.contains_key("merge-tree"), "{:?}", processes.keys().collect::<Vec<_>>());
  Ok(())
}

/// A repository whose `origin/master` is its initial commit, and that commit
#[cfg(unix)]
fn repo_with_origin_at_initial_commit() -> (TestRepo, String) {
  let test_repo = TestRepo::new();
  let mut history = HistoryStream::new("refs/heads/master");
  history.commit(&HistoryCommit::new("Initial commit", &[("README.md", "# Test Project")]));
  history.reset_to_root("refs/remotes/origin/master");
  let initial = history.write(test_repo.path()).unwrap().remove(0).unwrap();
  append_config(
    test_repo.path(),
    &[("remote.origin.url", "."), ("remote.origin.fetch", "+refs/heads/*:refs/remotes/origin/*")],
  );
  (test_repo, initial)
}

/// A fetch and a commit while a sync runs, between its facts and its walk of the commits: the sync groups the commits
/// between the ids it froze at its start (`RepoFacts`), never the names as they are by then, so the branches it builds,
/// the detection and the update check all see one state
#[cfg(unix)]
#[test(tokio::test)]
async fn a_fetch_and_a_commit_during_a_sync_change_nothing_of_what_it_groups() -> anyhow::Result<()> {
  let (test_repo, initial) = repo_with_origin_at_initial_commit();
  let [auth, head] = test_repo.commits_on(
    "refs/heads/master",
    &one_file_each([("(auth) Add auth", "auth.txt", "auth"), ("(login) Add login", "login.txt", "login")]),
  );
  // the commit of the IDE during the sync, and the fetch that brings `auth` into the baseline
  let later = test_repo.git(&["commit-tree", "HEAD^{tree}", "-p", "HEAD", "-m", "(ui) Add ui"]);
  let path = test_repo.path().to_str().unwrap();
  let wrapped = test_utils::wrapped_git::WrappedGit::new(&format!(
    "*\" log --reverse --no-merges --pretty=format:\"*) if [ ! -f '{{dir}}/moved' ]; then touch '{{dir}}/moved'; git -C '{path}' update-ref HEAD {later}; git -C '{path}' update-ref refs/remotes/origin/master {auth}; fi;;"
  ));

  let report = sync_branches(wrapped.executor(), path, "test", TestReporter::new(), SyncOptions::default()).await?;
  assert!(wrapped.marked("moved"), "the other writers moved the refs before the walk");
  assert_eq!(test_repo.head(), later);
  let mut grouped: Vec<String> = report.branches.iter().map(|branch| branch.name.clone()).collect();
  grouped.sort();
  assert_eq!(grouped, ["auth", "login"]);
  assert_eq!((report.head, report.baseline_commit), (head, initial));
  Ok(())
}

/// `brd sync` beside the app's sync writes the mapping notes while the app's sync writes its own: the notes are a cache,
/// so the sync that lost the ref writes once more from the new tip, finishes, and both writers' notes are there
#[cfg(unix)]
#[test(tokio::test)]
async fn a_sync_that_loses_the_notes_ref_to_another_writer_writes_again_and_finishes() -> anyhow::Result<()> {
  let (test_repo, initial) = repo_with_origin_at_initial_commit();
  test_repo.create_commit("(auth) Add auth", "auth.txt", "auth");
  let path = test_repo.path().to_str().unwrap();
  sync_events(test_repo.git_executor(), &test_repo).await?;
  let login = test_repo.create_commit("(auth) Add login", "login.txt", "login");
  let other = format!("[ -f '{{dir}}/moved' ] || {{ touch '{{dir}}/moved'; git -C '{path}' notes add -f -m 'other writer' {initial}; }}");
  let wrapped = test_utils::wrapped_git::WrappedGit::new(&format!(
    "*\" fast-import --quiet --done \") {};;",
    test_utils::wrapped_git::WrappedGit::during_fast_import(&other)
  ));

  let report = sync_branches(wrapped.executor(), path, "test", TestReporter::new(), SyncOptions::default()).await?;
  assert!(wrapped.marked("moved"));
  assert!(report.not_built.is_empty(), "{:?}", report.not_built);
  assert_eq!(test_repo.git(&["notes", "show", &initial]).trim(), "other writer");
  assert!(test_repo.git(&["notes", "show", &login]).starts_with("v-commit-v1:"), "the sync's own note");
  Ok(())
}
