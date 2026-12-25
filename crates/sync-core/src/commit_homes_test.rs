use crate::process_budget_test::sync_events;
use crate::remote_status::{StatusBranch, compute_remote_status_for_branch, dropped_commits, forget_statuses};
use domain_types::{CommitHome, PushAction, RemoteStatusUpdate, SyncEvent};
use git_executor::git_command_executor::GitCommandExecutor;
use object_cache::cache::ObjectCache;
use pretty_assertions::assert_eq;
use test_utils::git_test_utils::TestRepo;
use test_utils::history::HistoryCommit;
use test_utils::process_budget::empty_cache;

const SIGN_TIME: i64 = 1_700_000_000;
const PUBLISH_TIME: i64 = 1_700_000_100;

fn sign(prefix: &str) -> HistoryCommit {
  HistoryCommit::new(format!("({prefix}) Sign the files"), &[("sign.txt", "sign")]).at(SIGN_TIME)
}

fn publish(prefix: &str) -> HistoryCommit {
  HistoryCommit::new(format!("({prefix}) Publish the client"), &[("publish.txt", "publish")]).at(PUBLISH_TIME)
}

/// The commits ahead of the baseline `origin/master`, in place of the ones there were
fn regroup<const N: usize>(repo: &TestRepo, commits: &[HistoryCommit; N]) {
  repo.reset_hard("origin/master").unwrap();
  repo.commits_on("refs/heads/master", commits);
  repo.reset_hard("master").unwrap();
}

/// `master` at its baseline `origin/master`
fn repo() -> TestRepo {
  let repo = TestRepo::new();
  repo.create_commit("Initial commit", "README.md", "# Test");
  repo.git(&["update-ref", "refs/remotes/origin/master", "HEAD"]);
  repo.git(&["remote", "add", "origin", "https://example.com/repo.git"]);
  repo.git(&["config", "branch.master.remote", "origin"]);
  repo.git(&["config", "branch.master.merge", "refs/heads/master"]);
  repo
}

fn path(repo: &TestRepo) -> &str {
  repo.path().to_str().unwrap()
}

/// The remote has the managed branch `full_name` as it is now
fn push(repo: &TestRepo, full_name: &str) {
  repo.git(&["update-ref", &format!("refs/remotes/origin/{full_name}"), full_name]);
}

async fn sync(repo: &TestRepo, cache: &ObjectCache) -> Vec<SyncEvent> {
  sync_events(&GitCommandExecutor::new(), repo, cache).await
}

fn synced(events: &[SyncEvent], branch: &str) -> RemoteStatusUpdate {
  events
    .iter()
    .find_map(|event| match event {
      SyncEvent::RemoteStatusUpdate(status) if status.branch_name == branch => Some(status.clone()),
      _ => None,
    })
    .unwrap()
}

fn my_email(repo: &TestRepo) -> String {
  repo.git(&["log", "-1", "--format=%ae", "master"]).trim().to_string()
}

fn outside_the_sync(repo: &TestRepo, branch: &str) -> RemoteStatusUpdate {
  let full_name = format!("test/virtual/{branch}");
  let email = my_email(repo);
  compute_remote_status_for_branch(&GitCommandExecutor::new(), path(repo), "origin", &full_name, branch, Some(&email), "origin/master", None).unwrap()
}

/// The subject and the home of each moved commit
fn moved(status: &RemoteStatusUpdate) -> Vec<(&str, &str, bool)> {
  status
    .moved_commits
    .iter()
    .map(|moved| (moved.commit.subject.as_str(), moved.home.branch.as_str(), moved.home.unapplied))
    .collect()
}

fn dropped(status: &RemoteStatusUpdate) -> Vec<&str> {
  status.dropped_commits.iter().map(|commit| commit.subject.as_str()).collect()
}

/// `feature` of three commits, pushed
async fn pushed_feature(cache: &ObjectCache) -> TestRepo {
  let repo = repo();
  regroup(
    &repo,
    &[
      HistoryCommit::new("(feature) Feature", &[("feature.txt", "feature")]).at(1_600_000_000),
      sign("feature"),
      publish("feature"),
    ],
  );
  sync(&repo, cache).await;
  push(&repo, "test/virtual/feature");
  repo
}

/// Commits of the user moved to another branch of theirs: a push of the branch they left replaces them, it loses
/// nothing. The sync and a status outside it (a push, a fetch) say the same
#[tokio::test]
async fn my_commits_another_branch_has_moved_there() {
  let (_dir, cache) = empty_cache();
  let repo = pushed_feature(&cache).await;
  let feature = HistoryCommit::new("(feature) Feature", &[("feature.txt", "feature")]).at(1_600_000_000);
  regroup(&repo, &[feature, sign("signing"), publish("signing")]);
  let status = synced(&sync(&repo, &cache).await, "feature");

  assert_eq!(moved(&status), [("Publish the client", "signing", false), ("Sign the files", "signing", false)]);
  assert_eq!((status.commits_behind, status.others_behind, dropped(&status)), (0, 0, vec![]));
  assert_eq!(status.action, PushAction::Force { drops: false, replaces: true });
  assert_eq!(outside_the_sync(&repo, "feature"), status);

  let branch = StatusBranch {
    local_ref: "test/virtual/feature",
    branch_name: "feature",
    parent: None,
    my_email: Some(&my_email(&repo)),
  };
  let taken = dropped_commits(&GitCommandExecutor::new(), path(&repo), "origin", branch, "origin/master").unwrap();
  assert_eq!(taken.commits, [], "a pick of the remote commits takes no copy of a commit another branch has");
}

/// One commit moved, one is nowhere: a push drops the second only
#[tokio::test]
async fn a_commit_no_branch_has_is_still_dropped() {
  let (_dir, cache) = empty_cache();
  let repo = pushed_feature(&cache).await;
  let feature = HistoryCommit::new("(feature) Feature", &[("feature.txt", "feature")]).at(1_600_000_000);
  regroup(&repo, &[feature, sign("signing")]);
  let status = synced(&sync(&repo, &cache).await, "feature");

  assert_eq!(moved(&status), [("Sign the files", "signing", false)]);
  assert_eq!((status.commits_behind, dropped(&status)), (1, vec!["Publish the client"]));
  assert_eq!(status.action, PushAction::Force { drops: true, replaces: true });
}

/// The home goes, the branch and its remote stay as they are: the remembered status of the same commits, of the process
/// and of the object cache, answers no moved commit any more
#[tokio::test]
async fn a_home_that_is_gone_drops_its_commits_again() {
  let (_dir, cache) = empty_cache();
  let repo = pushed_feature(&cache).await;
  let feature = HistoryCommit::new("(feature) Feature", &[("feature.txt", "feature")]).at(1_600_000_000);
  regroup(&repo, &[feature.clone(), sign("signing"), publish("signing")]);
  assert_eq!(synced(&sync(&repo, &cache).await, "feature").moved_commits.len(), 2);

  regroup(&repo, &[feature]);
  for new_process in [false, true] {
    if new_process {
      forget_statuses();
    }
    let status = synced(&sync(&repo, &cache).await, "feature");
    assert_eq!((moved(&status), status.commits_behind), (vec![], 2), "new process: {new_process}");
  }
}

/// A commit of someone else on the remote branch stays one a push drops, though a copy of it is here
#[tokio::test]
async fn a_commit_of_someone_else_never_moves() {
  let commits = |theirs: &str| {
    [
      HistoryCommit::new("(feature) Feature", &[("feature.txt", "feature")]).at(1_600_000_000),
      HistoryCommit::new("(feature) Test", &[("test.txt", "test")]).at(1_600_000_100),
      HistoryCommit::new(format!("({theirs}) Their fix"), &[("theirs.txt", "theirs")])
        .at(SIGN_TIME)
        .by("Ann <ann@example.com>"),
    ]
  };
  let (_dir, cache) = empty_cache();
  let repo = repo();
  regroup(&repo, &commits("feature"));
  sync(&repo, &cache).await;
  push(&repo, "test/virtual/feature");
  regroup(&repo, &commits("copy"));
  let status = synced(&sync(&repo, &cache).await, "feature");

  assert_eq!((moved(&status), status.commits_behind, status.others_behind), (vec![], 1, 1));
}

/// An unapplied branch keeps its commits: they moved there. A sync reads the unapplied branches with one walk, and only
/// for a commit none of its branches has
#[tokio::test]
async fn an_unapplied_branch_is_a_home() {
  let (_dir, cache) = empty_cache();
  let repo = pushed_feature(&cache).await;
  let feature = HistoryCommit::new("(feature) Feature", &[("feature.txt", "feature")]).at(1_600_000_000);
  regroup(&repo, &[feature.clone(), sign("signing"), publish("signing")]);
  sync(&repo, &cache).await;
  repo.git(&["update-ref", "refs/heads/test/unapplied/signing", "test/virtual/signing"]);
  regroup(&repo, &[feature]);
  sync(&repo, &cache).await;

  let git = GitCommandExecutor::new().with_process_stats("test");
  let status = synced(&sync_events(&git, &repo, &cache).await, "feature");
  assert_eq!(moved(&status), [("Publish the client", "signing", true), ("Sign the files", "signing", true)]);
  assert_eq!(outside_the_sync(&repo, "feature").moved_commits, status.moved_commits);

  // the delete of the home without a sync after it
  let mut status = status;
  let home = CommitHome {
    branch: "signing".to_string(),
    unapplied: true,
  };
  assert!(status.lose_home(&home));
  assert_eq!((status.commits_behind, dropped(&status)), (2, vec!["Publish the client", "Sign the files"]));
  assert_eq!(status.action, PushAction::Force { drops: true, replaces: false });
}

/// The stack branch of a whole stack, pushed with commits that are now a branch of their own beside the stack: the
/// push of the stack loses nothing (the branch of the stack has no row to push it from)
#[tokio::test]
async fn commits_that_left_a_stack_moved_to_their_branch() {
  let stack = |leaving: &str| {
    [
      HistoryCommit::new("(auth) Add auth", &[("auth.rs", "auth")]).at(1_600_000_000),
      HistoryCommit::new("(auth/login) Add form", &[("login.rs", "login")]).at(1_600_000_100),
      HistoryCommit::new("(auth/session) Add session", &[("session.rs", "session")]).at(1_600_000_200),
      sign(leaving),
      publish(leaving),
    ]
  };
  let (_dir, cache) = empty_cache();
  let repo = repo();
  regroup(&repo, &stack("auth/session"));
  sync(&repo, &cache).await;
  push(&repo, "test/stack/auth");
  regroup(&repo, &stack("signing"));
  let events = sync(&repo, &cache).await;

  let remote = events
    .iter()
    .find_map(|event| match event {
      SyncEvent::StackBranchUpdate(stack) if stack.root == "auth" => stack.remote.clone(),
      _ => None,
    })
    .unwrap();
  assert_eq!(moved(&remote), [("Publish the client", "signing", false), ("Sign the files", "signing", false)]);
  assert_eq!((remote.commits_behind, remote.action), (0, PushAction::Force { drops: false, replaces: true }));
}
