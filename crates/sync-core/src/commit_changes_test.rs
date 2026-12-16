use super::record_commit_changes;
use git_executor::git_command_executor::GitCommandExecutor;
use git_ops::commit_list::get_commit_list;
use git_ops::revs::with_dirs_of;
use object_cache::cache::ObjectCache;
use pretty_assertions::assert_eq;
use test_utils::git_test_utils::TestRepo;
use test_utils::process_budget::{cache_in, repo_on_origin};

const AUTHORED: i64 = 1_700_000_000;
const AMENDED: u32 = 1_700_000_500;

/// The subjects of the commits ahead of `origin/master` of `worktree`, oldest first, with the time a sync says their
/// content changed
fn sync(repo: &TestRepo, worktree: &str, cache: &ObjectCache) -> Vec<(String, Option<u32>)> {
  let git = with_dirs_of(repo.git_executor(), worktree).unwrap();
  let mut commits = get_commit_list(&git, worktree, "origin/master").unwrap();
  record_commit_changes(&git, worktree, cache, "master", &mut commits);
  commits.into_iter().map(|commit| (commit.subject, commit.changed_time)).collect()
}

fn marks(entries: &[(&str, Option<u32>)]) -> Vec<(String, Option<u32>)> {
  entries.iter().map(|(subject, time)| ((*subject).to_string(), *time)).collect()
}

/// Amend HEAD of `worktree` with `args` (a changed file staged before, or `-m`) at the committer time `time`
fn amend(git: &GitCommandExecutor, worktree: &str, args: &[&str], time: u32) {
  let date = format!("{time} +0000");
  let mut command = vec!["commit", "--amend", "--no-edit"];
  command.extend(args);
  git
    .cmd(&command, worktree)
    .env(&[("GIT_COMMITTER_DATE", &date)])
    .text()
    .unwrap_or_else(|e| panic!("amend failed: {e}"));
}

/// A cache with the records of a first sync of `repo`, and the path of `repo`
fn synced(repo: &TestRepo) -> (tempfile::TempDir, ObjectCache, String) {
  let dir = tempfile::tempdir().unwrap();
  let cache = cache_in(dir.path());
  let path = repo.path_str().to_string();
  sync(repo, &path, &cache);
  (dir, cache, path)
}

fn two_commits() -> TestRepo {
  let repo = repo_on_origin();
  repo.create_commit_with_timestamp("(alpha) Add login", "login.txt", "login\n", Some(AUTHORED));
  repo.create_commit_with_timestamp("(alpha) Fix logout", "logout.txt", "logout\n", Some(AUTHORED + 60));
  repo
}

#[test_log::test]
fn a_fixup_folded_in_marks_the_commit_and_a_rebase_keeps_the_time() {
  let repo = two_commits();
  let dir = tempfile::tempdir().unwrap();
  let cache = cache_in(dir.path());
  let path = repo.path_str().to_string();
  assert_eq!(
    sync(&repo, &path, &cache),
    marks(&[("(alpha) Add login", None), ("(alpha) Fix logout", None)]),
    "the first sync knows no previous version: nothing is marked"
  );

  repo.write_file("logout.txt", "logout fixed\n");
  repo.git(&["add", "logout.txt"]);
  amend(repo.git_executor(), &path, &[], AMENDED);
  assert_eq!(
    sync(&repo, &path, &cache),
    marks(&[("(alpha) Add login", None), ("(alpha) Fix logout", Some(AMENDED))]),
    "the changed lines differ: the time of the amend"
  );

  // the baseline moves, the commits are replayed onto it with a new committer time
  let branch = repo.git(&["symbolic-ref", "--short", "HEAD"]).trim().to_string();
  repo.git(&["checkout", "-q", "-b", "upstream", "origin/master"]);
  let base = repo.create_commit_with_timestamp("Upstream", "upstream.txt", "upstream\n", Some(AUTHORED + 1000));
  repo.git(&["checkout", "-q", &branch]);
  repo.git(&["update-ref", "refs/remotes/origin/master", &base]);
  repo.rebase("origin/master").unwrap();
  assert_eq!(
    sync(&repo, &path, &cache),
    marks(&[("(alpha) Add login", None), ("(alpha) Fix logout", Some(AMENDED))]),
    "a rebase changes neither the lines nor the message: the time stays"
  );
}

#[test_log::test]
fn a_reword_marks_the_commit_and_a_move_to_another_group_does_not() {
  let repo = two_commits();
  let (_dir, cache, path) = synced(&repo);

  amend(repo.git_executor(), &path, &["-m", "(beta) Fix logout"], AMENDED);
  assert_eq!(
    sync(&repo, &path, &cache),
    marks(&[("(alpha) Add login", None), ("(beta) Fix logout", None)]),
    "only the prefix changed: the commit moved to another branch, its content is the same"
  );

  amend(repo.git_executor(), &path, &["-m", "(beta) Fix the logout button"], AMENDED + 10);
  assert_eq!(
    sync(&repo, &path, &cache),
    marks(&[("(alpha) Add login", None), ("(beta) Fix the logout button", Some(AMENDED + 10))]),
    "a reword: matched by the author and the time, the message differs"
  );
}

#[test_log::test]
fn a_reword_of_two_commits_of_one_second_marks_neither() {
  let repo = repo_on_origin();
  repo.create_commit_with_timestamp("(alpha) One", "one.txt", "one\n", Some(AUTHORED));
  repo.create_commit_with_timestamp("(alpha) Two", "two.txt", "two\n", Some(AUTHORED));
  let (_dir, cache, path) = synced(&repo);

  // both reworded, so neither subject matches and two commits share the author and the time
  repo.git(&["reset", "--hard", "HEAD~1"]);
  amend(repo.git_executor(), &path, &["-m", "(alpha) One reworded"], AMENDED);
  repo.create_commit_with_timestamp("(alpha) Two reworded", "two.txt", "two\n", Some(AUTHORED));
  assert_eq!(
    sync(&repo, &path, &cache),
    marks(&[("(alpha) One reworded", None), ("(alpha) Two reworded", None)]),
    "an ambiguous match records nothing"
  );
}

#[test_log::test]
fn a_new_commit_and_a_disabled_cache_mark_nothing() {
  let repo = two_commits();
  let (_dir, cache, path) = synced(&repo);
  repo.create_commit_with_timestamp("(alpha) Add help", "help.txt", "help\n", Some(AUTHORED + 120));
  assert_eq!(
    sync(&repo, &path, &cache).last(),
    Some(&("(alpha) Add help".to_string(), None)),
    "a new commit never changed"
  );

  repo.write_file("help.txt", "help changed\n");
  repo.git(&["add", "help.txt"]);
  amend(repo.git_executor(), &path, &[], AMENDED);
  assert_eq!(
    sync(&repo, &path, &ObjectCache::disabled()).last(),
    Some(&("(alpha) Add help".to_string(), None)),
    "a disabled cache knows no previous version"
  );
}

/// A lease starts at the HEAD of the main checkout, with the same commits; an amend in one worktree is no change of the
/// other, whose syncs go on beside it
#[test_log::test]
fn two_worktrees_with_different_versions_of_a_commit_keep_their_own_marks() {
  let repo = two_commits();
  let dir = tempfile::tempdir().unwrap();
  let cache = cache_in(dir.path());
  let main = repo.path_str().to_string();
  let lease_dir = tempfile::tempdir().unwrap();
  let lease = lease_dir.path().join("lease").to_str().unwrap().to_string();
  repo.git(&["worktree", "add", "-b", "lease", &lease]);
  sync(&repo, &main, &cache);
  sync(&repo, &lease, &cache);

  std::fs::write(std::path::Path::new(&lease).join("logout.txt"), "logout in the lease\n").unwrap();
  repo.git_executor().cmd(&["add", "logout.txt"], &lease).text().unwrap();
  amend(repo.git_executor(), &lease, &[], AMENDED);
  for _ in 0..2 {
    assert_eq!(sync(&repo, &main, &cache), marks(&[("(alpha) Add login", None), ("(alpha) Fix logout", None)]));
    assert_eq!(sync(&repo, &lease, &cache), marks(&[("(alpha) Add login", None), ("(alpha) Fix logout", Some(AMENDED))]));
  }
}
