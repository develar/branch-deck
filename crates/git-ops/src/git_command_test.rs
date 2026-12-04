use git_executor::git_command_executor::GitCommandExecutor;
use test_utils::git_test_utils::TestRepo;
use test_utils::history::HistoryCommit;

#[test]
fn test_execute_command_lines() {
  let repo = TestRepo::new();
  repo.create_commit("First commit", "file1.txt", "content1");
  repo.create_commit("Second commit", "file2.txt", "content2");
  repo.create_commit("Third commit", "file3.txt", "content3");

  let git_executor = GitCommandExecutor::new();

  // Test getting commit list
  let commits = git_executor.execute_command_lines(&["log", "--oneline", "-n", "3"], repo.path().to_str().unwrap()).unwrap();

  assert_eq!(commits.len(), 3);
  assert!(commits[0].contains("Third commit"));
  assert!(commits[1].contains("Second commit"));
  assert!(commits[2].contains("First commit"));

  // Test with empty output
  let branches = git_executor
    .execute_command_lines(&["branch", "--list", "non-existent-*"], repo.path().to_str().unwrap())
    .unwrap();

  assert_eq!(branches.len(), 0);

  // Test trimming and filtering
  repo.set_config("user.email", "  test@example.com  ").unwrap();
  let config = git_executor.execute_command_lines(&["config", "user.email"], repo.path().to_str().unwrap()).unwrap();

  assert_eq!(config.len(), 1);
  assert_eq!(config[0], "test@example.com"); // Should be trimmed
}

#[test]
fn test_execute_command_lines_performance() {
  // a repository with many commits, written in one `fast-import`
  let commits: Vec<HistoryCommit> = (0..100)
    .map(|i| HistoryCommit::new(format!("Commit {i}"), &[(&format!("file{i}.txt"), &format!("content{i}"))]))
    .collect();
  let (repo, _) = TestRepo::with_history(&commits);

  let git_executor = GitCommandExecutor::new();

  // This should be efficient even with many commits
  let commits = git_executor.execute_command_lines(&["rev-list", "HEAD"], repo.path().to_str().unwrap()).unwrap();

  assert_eq!(commits.len(), 100);

  // Verify all commits are valid SHA-1 hashes
  for commit in &commits {
    assert_eq!(commit.len(), 40); // SHA-1 hash length
    assert!(commit.chars().all(|c| c.is_ascii_hexdigit()));
  }
}

#[test]
fn test_large_stdin_and_stdout_do_not_deadlock() {
  let repo = TestRepo::new();
  let git_executor = GitCommandExecutor::new();

  // Input and output are both far larger than a pipe buffer: stdin must be written while stdout is drained. The empty
  // tree, which git knows without a look into the object store (a commit of the test was a loose object, its file
  // opened and read once per line, 50,000 times), and `--buffer`, as `cat_file_batch` asks it: git writes its output
  // in blocks, where it flushed every line. The test took 9.7 s of a run at load 190, nearly all of it in the kernel
  let input = format!("{EMPTY_TREE}\n").repeat(50_000);
  let output = git_executor
    .cmd(&["cat-file", "--batch-check", "--buffer"], repo.path().to_str().unwrap())
    .stdin(input.as_bytes())
    .text()
    .unwrap();
  assert_eq!(output.lines().count(), 50_000);
  assert_eq!(output.lines().next(), Some(format!("{EMPTY_TREE} tree 0").as_str()));
}

/// The id of the empty tree
const EMPTY_TREE: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";
