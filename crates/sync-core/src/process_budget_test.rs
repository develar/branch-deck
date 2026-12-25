//! The git processes of each operation the app runs, by subcommand: the numbers behind the batching rule
//! (docs/design/git-operations.md, "Batch"). A change that runs fewer processes lowers the numbers here, so the diff of an
//! assert shows which process went away; one that runs more has to say why. One test per operation, on a small fixed
//! repository, so the counts are the same on every run.

use crate::amend_to_branch::{AmendUncommittedToBranchParams, amend_uncommitted_to_branch_core};
use crate::baseline::check_baseline_update;
use crate::baseline_push::{BaselinePush, push_baseline};
use crate::branch_processor::branch_processor_test::fold_fixups;
use crate::companion_write::write_companion;
use crate::moved_remote::{MovedBranch, fetch_moved_remotes};
use crate::push_fixture::{PushBranchesOutcome, PushBranchesParams, StackPushBranch, push_branches};
use crate::reapply_branch::{ReapplyBranchParams, ReapplyUndoToken, reapply_branch_core, undo_reapply_core};
use crate::remote_status::{AncestorCommits, StackParent, compute_remote_status_for_branch, forget_statuses};
use crate::review_fetch::review_fetch_test::stack_fixture;
use crate::review_fetch::{fetch_review_pairs, fetch_review_stack, local_review_pairs};
use crate::review_target::ReviewMemo;
use crate::robot_landing::{robot_landings, robot_spans};
use crate::stack_branch::forget_builds;
use crate::sync::{ArchiveChecks, SyncDeferred, SyncOptions, sync_branches};
use crate::target_conflict::{TargetConflictParams, TargetOutcome, check_branch_target};
use crate::unapply_branch::{UnapplyBranchParams, UnapplyUndoToken, unapply_branch_core, undo_unapply_core};
use domain_types::review::{GetReviewParams, ReviewTarget};
use domain_types::rewrite::{AmendCommandResult, AutosquashScope, CommitReword, ReapplyBranchResult, RewordText, UnapplyBranchResult};
use domain_types::robot_landing::RobotLandingRequest;
use domain_types::{BranchError, RemoteStatusUpdate, SyncEvent};
use git_executor::git_command_executor::GitCommandExecutor;
use git_ops::commit_signing::SigningFailed;
use history_rewrite::autosquash::{SquashFixupsParams, squash_fixup_commits_core};
use history_rewrite::drop_commits::{DropCommitsParams, drop_commits_core};
use history_rewrite::needs::{need_core, unneed_core};
use history_rewrite::parked::{ParkLine, park_core, unpark_core};
use history_rewrite::regroup::RegroupOptions;
use history_rewrite::repository_lock::{LockWait, RewriteOptions};
use history_rewrite::reword::{RewordRequest, reword_request_core};
use history_rewrite::squash::{SquashCommitsParams, squash_commits_core};
use object_cache::cache::ObjectCache;
use pretty_assertions::assert_eq;
use std::collections::BTreeMap;
use test_utils::fake_executable::{executor_of_fake_git, fake_executable};
use test_utils::git_test_utils::{TestRepo, append_config, stack_ahead_of_bare_origin};
use test_utils::hermetic_git::HermeticGit;
use test_utils::history::{HistoryCommit, HistoryStream};
use test_utils::process_budget::{
  FIRST_SYNC, alpha_and_beta_on_origin, assert_processes, assert_signed_commits, counting, empty_cache, processes, repo_on_origin, with_added_processes,
};
use test_utils::sync_fixtures::{TestReporter, WORD_CONFLICT_TIME, commit_files, repo_with_a_word_conflict, repo_with_word_changes, with_resolve_version};

const PREFIX: &str = "test";

fn path(repo: &TestRepo) -> String {
  repo.path().to_str().unwrap().to_string()
}

async fn sync(git: &GitCommandExecutor, repo: &TestRepo) {
  sync_branches(git, &path(repo), PREFIX, TestReporter::new(), SyncOptions::default()).await.unwrap();
}

#[tokio::test]
async fn a_first_sync() {
  let (repo, _) = alpha_and_beta_on_origin();
  let git = counting();
  sync(&git, &repo).await;
  assert_processes(&git, FIRST_SYNC);
}

/// A sync whose baseline is a history unrelated to HEAD (a server served another repository) reads what the walk needs
/// and refuses at the first root it streams: no check of the update (its `merge-base` would walk the whole history
/// again), no tree, no commit, no ref
#[tokio::test]
async fn a_sync_of_a_head_unrelated_to_the_baseline_builds_nothing() {
  let (repo, _) = alpha_and_beta_on_origin();
  let mut unrelated = HistoryStream::new("refs/heads/unrelated");
  unrelated.commit(&HistoryCommit::new("Other root", &[("other.txt", "other")]));
  let unrelated = unrelated.write(repo.path()).unwrap();
  repo.git(&["update-ref", "refs/remotes/origin/master", unrelated[0].as_deref().unwrap()]);
  let git = counting();

  let error = sync_branches(&git, &path(&repo), PREFIX, TestReporter::new(), SyncOptions::default()).await.unwrap_err();

  assert!(matches!(error.downcast_ref::<SyncDeferred>(), Some(SyncDeferred::UnrelatedHistory { .. })), "{error:#}");
  assert_processes(
    &git,
    &[
      ("cat-file", 1),
      ("config", 1),
      ("for-each-ref", 1),
      ("log", 1),
      ("remote", 1),
      ("rev-parse", 1),
      ("symbolic-ref", 1),
    ],
  );
}

#[tokio::test]
async fn a_primary_sync_checks_each_companion_repository() {
  let (repo, _) = alpha_and_beta_on_origin();
  let (companion, _) = alpha_and_beta_on_origin();
  let repository_path = path(&repo);
  let companion_path = path(&companion);
  write_companion(repo.git_executor(), &repository_path, "ci", Some(&companion_path)).unwrap();
  let git = counting();

  sync(&git, &repo).await;

  let mut expected = FIRST_SYNC.to_vec();
  let (_, config_count) = expected.iter_mut().find(|(command, _)| *command == "config").unwrap();
  *config_count += 1;
  assert_processes(&git, &expected);
}

#[tokio::test]
async fn a_companion_sync_reads_its_primary_and_checks_the_primary_repository() {
  let (primary, _) = alpha_and_beta_on_origin();
  let (companion, _) = alpha_and_beta_on_origin();
  let primary_path = path(&primary);
  let companion_path = path(&companion);
  write_companion(primary.git_executor(), &primary_path, "ci", Some(&companion_path)).unwrap();
  let git = counting();

  sync(&git, &companion).await;

  let mut expected = FIRST_SYNC.to_vec();
  let (_, config_count) = expected.iter_mut().find(|(command, _)| *command == "config").unwrap();
  *config_count += 2;
  assert_processes(&git, &expected);
}

fn assert_signed_virtual_branches(repo: &TestRepo, base: &str) -> String {
  let refs = repo.git(&["for-each-ref", "--format=%(refname) %(objectname)", "refs/heads/test/virtual/"]);
  assert_eq!(refs.lines().count(), 2);
  for line in refs.lines() {
    let (_, tip) = line.split_once(' ').unwrap();
    assert_signed_commits(repo, base, tip);
  }
  refs
}

#[tokio::test]
async fn signing_a_first_sync_adds_no_writer_processes() {
  let (repo, _) = alpha_and_beta_on_origin();
  repo.enable_ssh_signing();
  let git = counting();

  sync(&git, &repo).await;

  assert_processes(&git, FIRST_SYNC);
  let base = repo.git(&["rev-parse", "refs/remotes/origin/master"]);
  assert_signed_virtual_branches(&repo, &base);
}

#[tokio::test]
async fn a_signed_sync_marks_and_reuses_its_virtual_copies() {
  let (repo, _) = alpha_and_beta_on_origin();
  let unsigned_git = counting();
  sync(&unsigned_git, &repo).await;
  assert_processes(&unsigned_git, FIRST_SYNC);
  let unsigned = repo.git(&["for-each-ref", "--format=%(refname) %(objectname)", "refs/heads/test/virtual/"]);
  repo.enable_ssh_signing();
  let signed_git = counting();
  sync(&signed_git, &repo).await;
  let mut signed_recopy = FIRST_SYNC.to_vec();
  let (_, logs) = signed_recopy.iter_mut().find(|(command, _)| *command == "log").unwrap();
  *logs += 2;
  assert_processes(&signed_git, &signed_recopy);
  let base = repo.git(&["rev-parse", "refs/remotes/origin/master"]);
  let signed = repo.git(&["for-each-ref", "--format=%(refname) %(objectname)", "refs/heads/test/virtual/"]);
  assert_ne!(signed, unsigned);
  assert_eq!(assert_signed_virtual_branches(&repo, &base), signed);

  let second_git = counting();
  sync(&second_git, &repo).await;
  assert_processes(&second_git, &UNCHANGED_SYNC);
  assert_eq!(repo.git(&["for-each-ref", "--format=%(refname) %(objectname)", "refs/heads/test/virtual/"]), signed);
  repo.git(&["config", "--local", "--replace-all", "commit.gpgsign", "false"]);
  let unsigned_setting_git = counting();
  sync(&unsigned_setting_git, &repo).await;
  assert_processes(&unsigned_setting_git, &UNCHANGED_SYNC);
  assert_eq!(repo.git(&["for-each-ref", "--format=%(refname) %(objectname)", "refs/heads/test/virtual/"]), signed);
}

#[cfg(any(unix, windows))]
#[tokio::test]
async fn a_signed_sync_builds_a_signed_stack_branch() {
  #[cfg(windows)]
  if sync_utils::child_process::windowless_command("ssh-keygen").arg("-?").output().is_err() {
    return;
  }

  let repo = stack_ahead_of_bare_origin();
  repo.create_commit("(alpha/gamma) Gamma", "gamma.txt", "gamma\n");
  repo.enable_ssh_signing();
  sync(&GitCommandExecutor::new(), &repo).await;

  let base = repo.git(&["rev-parse", "refs/remotes/origin/master"]);
  let tip = repo.git(&["rev-parse", "refs/heads/test/stack/alpha"]);
  assert_signed_commits(&repo, &base, &tip);
}

#[cfg(any(unix, windows))]
#[tokio::test]
async fn a_signed_sync_with_a_missing_key_moves_no_virtual_branch_ref() {
  #[cfg(windows)]
  if sync_utils::child_process::windowless_command("ssh-keygen").arg("-?").output().is_err() {
    return;
  }

  let (repo, _) = alpha_and_beta_on_origin();
  repo.enable_ssh_signing();
  let missing_key = repo.path().join("missing-signing-key");
  repo.git(&["config", "--local", "--replace-all", "user.signingkey", missing_key.to_str().unwrap()]);

  let error = sync_branches(&GitCommandExecutor::new(), &path(&repo), PREFIX, TestReporter::new(), SyncOptions::default())
    .await
    .unwrap_err();

  assert!(error.downcast_ref::<SigningFailed>().is_some(), "{error:#}");
  assert_eq!(repo.git(&["for-each-ref", "--format=%(refname)", "refs/heads/test/virtual/"]), "");
}

/// The plan of the fixups comes of what the walk of the sync read: a range with fixups, before and after the prefix and
/// unassigned, runs the processes of the same range without markers, and none of them clones the range
#[tokio::test]
async fn a_sync_of_fixups_plans_them_without_a_process() {
  let mut counts = Vec::new();
  for subjects in [
    ["(alpha) Alpha 4", "(beta) Beta 4", "Gamma"],
    ["fixup! (alpha) Alpha 1", "(beta) fixup! Beta 2", "squash! Alpha 3"],
  ] {
    let (repo, _) = alpha_and_beta_on_origin();
    for (index, subject) in subjects.iter().enumerate() {
      repo.create_commit(subject, &format!("more-{index}.txt"), "more\n");
    }
    let git = counting();
    let progress = TestReporter::new();
    sync_branches(&git, &path(&repo), PREFIX, progress.clone(), SyncOptions::default()).await.unwrap();
    let planned: Vec<usize> = progress
      .get_events()
      .iter()
      .filter_map(|event| match event {
        SyncEvent::Fixups { plan } => Some(plan.groups.iter().map(|group| group.folded.len()).sum()),
        _ => None,
      })
      .collect();
    counts.push((processes(&git), planned));
  }
  let [(plain, none), (with_fixups, planned)] = <[_; 2]>::try_from(counts).unwrap();
  assert_eq!((none, planned), (vec![0], vec![3]));
  assert_eq!(with_fixups, plain);
}

#[tokio::test]
async fn an_unchanged_sync() {
  let (repo, _) = alpha_and_beta_on_origin();
  sync(&GitCommandExecutor::new(), &repo).await;
  let git = counting();
  sync(&git, &repo).await;
  assert_processes(&git, &UNCHANGED_SYNC);
}

/// An `origin` on Space without the GitHub repository configured: its committed Space settings, which may name the
/// mirror the slots of the pull request are offered by from the first view (`LandingRemote::github`), are one
/// `cat-file` more of each sync; `origin` elsewhere and a configured repository read none
#[tokio::test]
async fn an_unchanged_sync_of_a_space_origin_reads_its_github_mirror() {
  let (repo, _) = alpha_and_beta_on_origin();
  repo.git(&["remote", "set-url", "--push", "origin", "ssh://git@git.jetbrains.team/team/monorepo.git"]);
  sync(&GitCommandExecutor::new(), &repo).await;
  let git = counting();
  sync(&git, &repo).await;
  assert_processes(&git, &with_added_processes(&UNCHANGED_SYNC, &[("cat-file", 1)]));
  repo.git(&["config", "branchdeck.githubRepository", "acme/monorepo"]);
  let git = counting();
  sync(&git, &repo).await;
  assert_processes(&git, &UNCHANGED_SYNC);
}

/// The processes of a sync of `repo` that changes nothing; a conflicting branch whose view the object cache remembers
/// adds none
const UNCHANGED_SYNC: [(&str, u32); 8] = [
  ("cat-file", 1),
  ("config", 1),
  ("for-each-ref", 1),
  ("log", 4),
  ("merge-base", 1),
  ("remote", 1),
  ("rev-parse", 1),
  ("symbolic-ref", 1),
];

/// A fold of a fixup of `Alpha 1` replays the commits of beta above it with new trees and no notes: the sync merges them
/// in beta's chain (one `merge-tree`) to see that its copies keep their trees and takes them, so it writes and moves
/// alpha only (one `fast-import`, one `update-ref`), and the notes of both in one `fast-import`. Writing beta again
/// would cost one `fast-import` and one `update-ref` more, and give its copies new ids
#[tokio::test]
async fn a_sync_after_a_fold_below_a_branch_writes_only_the_folded_branch() {
  let (repo, _) = alpha_and_beta_on_origin();
  repo.create_commit("fixup! (alpha) Alpha 1", "alpha-1.txt", "alpha fixed\n");
  sync(&GitCommandExecutor::new(), &repo).await;
  fold_fixups(&GitCommandExecutor::new(), &path(&repo));
  let git = counting();
  sync(&git, &repo).await;
  assert_processes(
    &git,
    &with_added_processes(
      &UNCHANGED_SYNC,
      &[("fast-import", 2), ("merge-tree", 2), ("notes", 1), ("show-ref", 1), ("update-ref", 1), ("var", 1)],
    ),
  );
}

/// The commits a fold rewrote are new versions of those the last sync saw (`commit_changes`): their changed lines and
/// those of their previous versions are one `diff-tree --stdin` and one `patch-id` for the sync, beside what the same
/// sync costs when the cache knows no previous version. A sync that sees no new version runs none
#[tokio::test]
async fn a_sync_after_a_fold_reads_the_changed_lines_of_the_new_versions_once() {
  let fold_and_count = |forget: bool| async move {
    let (repo, _) = alpha_and_beta_on_origin();
    repo.create_commit("fixup! (alpha) Alpha 1", "alpha-1.txt", "alpha fixed\n");
    let (_dir, cache) = empty_cache();
    sync_with_cache(&GitCommandExecutor::new(), &repo, &cache).await;
    fold_fixups(&GitCommandExecutor::new(), &path(&repo));
    if forget {
      let git = git_ops::revs::with_dirs_of(repo.git_executor(), &path(&repo)).unwrap();
      let branch = repo.git(&["symbolic-ref", "--short", "HEAD"]).trim().to_string();
      let key = crate::commit_changes::records_key(&git, &path(&repo), &branch);
      cache.put_commit_changes(crate::commit_changes::RECORDS_VERSION, &key, &[]);
    }
    let git = counting();
    sync_with_cache(&git, &repo, &cache).await;
    let counted = processes(&git);
    let git = counting();
    sync_with_cache(&git, &repo, &cache).await;
    assert_processes(&git, &UNCHANGED_SYNC);
    counted
  };
  let mut expected: BTreeMap<String, u32> = fold_and_count(true).await.into_iter().collect();
  for command in ["diff-tree", "patch-id"] {
    *expected.entry(command.to_string()).or_default() += 1;
  }
  assert_eq!(fold_and_count(false).await.into_iter().collect::<BTreeMap<_, _>>(), expected);
}

/// A copy that an older resolve by words wrote is checked once by its tree: its merge (the chain's `merge-tree` and the
/// merge with the messages of its conflict), the resolve (`check-attr`, `cat-file`) and its note, which takes this
/// resolve (`show-ref`, `var`, `fast-import`, `notes`), as a commit that conflicts and resolves costs. Once its note
/// names this resolve, a sync runs the processes of an unchanged one
#[tokio::test]
async fn a_copy_of_an_older_resolve_is_checked_once() {
  let repo = repo_with_a_word_conflict();
  sync(&GitCommandExecutor::new(), &repo).await;
  with_resolve_version(&repo, &repo.head(), 1, None);
  let git = counting();
  sync(&git, &repo).await;
  assert_processes(
    &git,
    &with_added_processes(
      &UNCHANGED_SYNC,
      &[
        ("cat-file", 1),
        ("check-attr", 1),
        ("fast-import", 1),
        ("merge-tree", 2),
        ("notes", 1),
        ("show-ref", 1),
        ("var", 1),
      ],
    ),
  );
  let git = counting();
  sync(&git, &repo).await;
  assert_processes(&git, &UNCHANGED_SYNC);
}

/// beta's copy merges a lock file by words, as `repo_with_a_word_conflict` merges a file a person writes
fn repo_with_a_lock_file_merged_by_words() -> TestRepo {
  repo_with_word_changes(
    &[("Cargo.lock", "call(a, b, c)\nx\ny\nend\n")],
    &[("Cargo.lock", "call(A, b, c)\nx\ny\nend\n")],
    &[("Cargo.lock", "call(A, b, C)\nx\ny\nend\n")],
  )
}

/// A generated file the words merged in the copy at the tip of its branch is held without a read; the commit its copy
/// lacks is one `log` for the sync. A file a person writes costs nothing (`a_copy_of_an_older_resolve_is_checked_once`)
#[tokio::test]
async fn a_generated_file_merged_by_words_at_the_tip_costs_one_log() {
  let repo = repo_with_a_lock_file_merged_by_words();
  sync(&GitCommandExecutor::new(), &repo).await;
  let git = counting();
  sync(&git, &repo).await;
  assert_processes(&git, &with_added_processes(&UNCHANGED_SYNC, &[("log", 1)]));
}

/// Below the tip, the merges of every branch are one `cat-file --batch-check` for the sync, and the commits the copies
/// lack one `log`
#[tokio::test]
async fn a_generated_file_merged_by_words_below_the_tip_costs_one_batch_check_and_one_log() {
  let repo = repo_with_a_lock_file_merged_by_words();
  std::fs::write(repo.path().join("beta.txt"), "beta\n").unwrap();
  repo.git(&["add", "beta.txt"]);
  commit_files(&repo, "(beta) Add a file", &[], WORD_CONFLICT_TIME + 300);
  sync(&GitCommandExecutor::new(), &repo).await;
  let git = counting();
  sync(&git, &repo).await;
  assert_processes(&git, &with_added_processes(&UNCHANGED_SYNC, &[("cat-file", 1), ("log", 1)]));
}

/// `repo` with a branch whose commit changes a file another branch adds: `delta` conflicts at every sync
fn repo_with_a_conflict() -> TestRepo {
  let (repo, _) = alpha_and_beta_on_origin();
  repo.create_commit("(gamma) Add file", "file.txt", "1\n");
  repo.create_commit("(delta) Change file", "file.txt", "2\n");
  repo
}

/// The events of a sync of `repo` with `cache` (disabled: without the object cache) on `git`
pub(crate) async fn sync_events(git: &GitCommandExecutor, repo: &TestRepo, cache: &ObjectCache) -> Vec<SyncEvent> {
  let progress = TestReporter::new();
  let options = SyncOptions {
    object_cache: cache.clone(),
    ..SyncOptions::default()
  };
  sync_branches(git, &path(repo), PREFIX, progress.clone(), options).await.unwrap();
  progress.get_events()
}

/// A sync with the object cache, whose conflict views it remembers, on `git`
async fn sync_with_cache(git: &GitCommandExecutor, repo: &TestRepo, cache: &ObjectCache) {
  sync_events(git, repo, cache).await;
}

/// The commit the first conflict of a sync is applied onto, from its `events`: a view merges onto it
fn conflict_target(events: Vec<SyncEvent>) -> String {
  let conflict = events
    .into_iter()
    .find_map(|event| match event {
      SyncEvent::CommitError {
        error: BranchError::MergeConflict(info),
        ..
      } => Some(info),
      _ => None,
    })
    .expect("a branch conflicts");
  conflict.target_branch.hash.clone()
}

/// The conflict of an unchanged branch costs its merge (in its own `merge-tree`) and the analysis (`rev-list`, two
/// `log`, `cat-file`) at every sync without the object cache, and none of them with it
#[tokio::test]
async fn an_unchanged_sync_of_a_conflicting_branch() {
  let repo = repo_with_a_conflict();
  sync(&GitCommandExecutor::new(), &repo).await;
  let git = counting();
  sync(&git, &repo).await;
  let mut analysed = vec![("cat-file", 2), ("log", 6), ("merge-tree", 2), ("rev-list", 1)];
  analysed.extend(UNCHANGED_SYNC.iter().filter(|(command, _)| !["cat-file", "log"].contains(command)));
  analysed.sort_unstable();
  assert_processes(&git, &analysed);

  let (_dir, cache) = empty_cache();
  assert_unchanged_with_cache(&repo, &cache).await;
}

/// A sync of `repo` with `cache`, then another one that changes nothing: it runs the processes of `UNCHANGED_SYNC`
async fn assert_unchanged_with_cache(repo: &TestRepo, cache: &ObjectCache) {
  sync_with_cache(&GitCommandExecutor::new(), repo, cache).await;
  let git = counting();
  sync_with_cache(&git, repo, cache).await;
  assert_processes(&git, &UNCHANGED_SYNC);
}

/// `origin/master` at the initial commit and `alpha` with two children, `beta` and `gamma`: a stack that forks, whose
/// stack branch `test/stack/alpha` the sync builds too
fn forking_stack_repo() -> TestRepo {
  let repo = repo_on_origin();
  for (index, prefix) in ["alpha", "alpha/beta", "alpha/gamma", "beta", "gamma", "alpha"].into_iter().enumerate() {
    repo.create_commit(&format!("({prefix}) Change {index}"), &format!("file-{index}.txt"), "text\n");
  }
  repo
}

/// The first sync of a stack that forks: its stack branch is one more build beside the three branches, one `fast-import`
/// (its commits are every commit ahead of the baseline here, so each copy keeps its tree and merges nothing; a
/// `merge-tree` otherwise), its ref one more `update-ref` and its remote status one more walk (`rev-list`)
#[tokio::test]
async fn a_first_sync_of_a_forking_stack() {
  let repo = forking_stack_repo();
  let git = counting();
  sync(&git, &repo).await;
  assert!(repo.branch_exists("test/stack/alpha"));
  assert_processes(
    &git,
    &[
      ("cat-file", 1),
      ("config", 1),
      ("fast-import", 5),
      ("for-each-ref", 1),
      ("log", 2),
      ("merge-base", 1),
      ("merge-tree", 3),
      ("notes", 1),
      ("remote", 1),
      ("rev-list", 1),
      ("rev-parse", 1),
      ("show-ref", 2),
      ("symbolic-ref", 1),
      ("update-ref", 4),
      ("var", 1),
    ],
  );
}

/// An unchanged sync of a stack that forks runs no git for its stack branch: the build of the same commits is
/// remembered by the process, and in a new process by the object cache, and so is its remote status
#[tokio::test]
async fn an_unchanged_sync_of_a_forking_stack() {
  let repo = forking_stack_repo();
  let (_dir, cache) = empty_cache();
  assert_unchanged_with_cache(&repo, &cache).await;

  forget_statuses();
  forget_builds();
  let git = counting();
  sync_with_cache(&git, &repo, &cache).await;
  assert_processes(&git, &UNCHANGED_SYNC);
}

/// The remote statuses of the stack branches are computed side by side once every ref moved: the updates still come in
/// the order of the stacks, each with its own status, for as many walks as one after the other (2 `rev-list` for each
/// whose remote branch is behind) and one `reflog`. A status that fails leaves its own stack branch without one
#[tokio::test]
async fn the_remote_statuses_of_the_stack_branches_side_by_side() {
  let repo = repo_on_origin();
  let mut prefixes: Vec<String> = Vec::new();
  for root in ["one", "two", "three"] {
    prefixes.extend([root.to_string(), format!("{root}/{root}-left"), format!("{root}/{root}-right")]);
  }
  for (index, prefix) in prefixes.iter().enumerate() {
    repo.create_commit(&format!("({prefix}) Change {index}"), &format!("file-{index}.txt"), "text\n");
  }
  let (_dir, cache) = empty_cache();
  let updates = |events: Vec<SyncEvent>| -> Vec<(String, Option<RemoteStatusUpdate>)> {
    let stack = |event| match event {
      SyncEvent::StackBranchUpdate(update) => Some((update.root.clone(), update.remote)),
      _ => None,
    };
    events.into_iter().filter_map(stack).collect()
  };
  let order: Vec<String> = updates(sync_events(&GitCommandExecutor::new(), &repo, &cache).await)
    .into_iter()
    .map(|(root, _)| root)
    .collect();
  assert_eq!(order.len(), 3);
  // the remote branch of each stack is behind by another number of commits
  for (behind, root) in ["one", "two", "three"].into_iter().enumerate() {
    let remote = repo.rev_parse(&format!("test/stack/{root}~{behind}")).unwrap();
    repo.git(&["update-ref", &format!("refs/remotes/origin/test/stack/{root}"), &remote]);
  }
  forget_statuses();
  let git = counting();
  let statuses = updates(sync_events(&git, &repo, &cache).await);
  let mut expected: Vec<(&str, u32)> = UNCHANGED_SYNC.iter().copied().chain([("reflog", 1), ("rev-list", 4)]).collect();
  expected.sort_unstable();
  assert_processes(&git, &expected);
  assert_eq!(statuses.iter().map(|(root, _)| root.clone()).collect::<Vec<_>>(), order);
  let unpushed: BTreeMap<&str, usize> = statuses
    .iter()
    .map(|(root, remote)| (root.as_str(), remote.as_ref().unwrap().unpushed_commits.len()))
    .collect();
  assert_eq!(unpushed, BTreeMap::from([("one", 0), ("two", 1), ("three", 2)]));

  // no walk goes to a remote branch that is no commit
  let blob = repo.rev_parse("HEAD:file-0.txt").unwrap();
  repo.git(&["update-ref", "refs/remotes/origin/test/stack/two", &blob]);
  let statuses = updates(sync_events(&GitCommandExecutor::new(), &repo, &cache).await);
  let with_status: BTreeMap<&str, bool> = statuses.iter().map(|(root, remote)| (root.as_str(), remote.is_some())).collect();
  assert_eq!(with_status, BTreeMap::from([("one", true), ("two", false), ("three", true)]));
}

/// The time of the push of `alpha` in `pushed_repo`
const PUSH_TIME: u32 = 1_700_000_000;

/// `repo` synced, `alpha` pushed at `PUSH_TIME` (its remote branch at its tip) and `beta` fetched one commit behind
/// its tip; the statuses of that sync are forgotten, as by a new process
async fn pushed_repo(cache: &ObjectCache) -> TestRepo {
  let (repo, _) = alpha_and_beta_on_origin();
  sync_with_cache(&GitCommandExecutor::new(), &repo, cache).await;
  let alpha = repo.rev_parse("test/virtual/alpha").unwrap();
  GitCommandExecutor::new()
    .cmd(&["update-ref", "-m", "update by push", "refs/remotes/origin/test/virtual/alpha", &alpha], &path(&repo))
    .env(&[("GIT_COMMITTER_DATE", &format!("@{PUSH_TIME} +0000"))])
    .text()
    .unwrap();
  let behind = repo.rev_parse("test/virtual/beta~1").unwrap();
  repo.git(&["update-ref", "refs/remotes/origin/test/virtual/beta", &behind]);
  forget_statuses();
  repo
}

/// The remote statuses a sync of `repo` with `cache` sends, by branch, on `git`
async fn remote_statuses(git: &GitCommandExecutor, repo: &TestRepo, cache: &ObjectCache) -> BTreeMap<String, RemoteStatusUpdate> {
  sync_events(git, repo, cache)
    .await
    .into_iter()
    .filter_map(|event| match event {
      SyncEvent::RemoteStatusUpdate(status) => Some((status.branch_name.clone(), status)),
      _ => None,
    })
    .collect()
}

/// `brd sync` is a new process at every call: the statuses of commits that did not move come from the object cache, and
/// the push times of all branches from one `reflog`. The first such sync walks `beta`, whose remote branch is not at
/// its tip (2 `rev-list`); `alpha`'s remote branch is at its tip and needs no walk
#[tokio::test]
async fn an_unchanged_sync_of_pushed_branches_in_a_new_process() {
  let (_dir, cache) = empty_cache();
  let repo = pushed_repo(&cache).await;
  let with = |extra: &[(&'static str, u32)]| {
    let mut expected: Vec<(&str, u32)> = UNCHANGED_SYNC.iter().copied().chain(extra.iter().copied()).collect();
    expected.sort_unstable();
    expected
  };

  let git = counting();
  let first = remote_statuses(&git, &repo, &cache).await;
  assert_processes(&git, &with(&[("reflog", 1), ("rev-list", 2)]));
  assert_eq!(first["alpha"].last_push_time, PUSH_TIME);
  assert_eq!(first["beta"].last_push_time, 0, "only a fetch moved it");
  assert_eq!(first["beta"].unpushed_commits.len(), 1);

  forget_statuses();
  let git = counting();
  let second = remote_statuses(&git, &repo, &cache).await;
  assert_processes(&git, &with(&[("reflog", 1)]));
  assert_eq!(second, first);
}

/// A stacked branch whose parent got a new commit after both were pushed, its status as a push outside the sync computes
/// it: one `for-each-ref` of the tips, the walk of the branch with its ancestors' commits, one `rev-list` of the
/// ancestors' identities that tells them apart, the walk of the remote side and the push time
#[tokio::test]
async fn the_status_of_a_child_whose_parent_got_a_new_commit_outside_the_sync() {
  let repo = repo_on_origin();
  repo.create_commit("(alpha) Alpha 1", "alpha-1.txt", "alpha\n");
  repo.create_commit("(alpha/beta) Beta 1", "beta-1.txt", "beta\n");
  sync(&GitCommandExecutor::new(), &repo).await;
  for name in ["alpha", "beta"] {
    let tip = repo.rev_parse(&format!("test/virtual/{name}")).unwrap();
    repo.git(&["update-ref", &format!("refs/remotes/origin/test/virtual/{name}"), &tip]);
  }
  repo.create_commit("(alpha) Alpha 2", "alpha-2.txt", "alpha\n");
  sync(&GitCommandExecutor::new(), &repo).await;
  forget_statuses();

  let git = counting();
  let status = compute_remote_status_for_branch(
    &git,
    &path(&repo),
    "origin",
    "test/virtual/beta",
    "beta",
    None,
    "origin/master",
    Some(StackParent {
      base: "test/virtual/alpha",
      ancestors: AncestorCommits::ReadWhenNeeded,
    }),
  )
  .unwrap();
  assert_eq!((status.unpushed_commits.len(), status.ancestor_commits_ahead), (0, 1));
  assert_processes(&git, &[("for-each-ref", 1), ("reflog", 1), ("rev-list", 3)]);
}

/// Commits of the user on the remote branch that moved to an unapplied branch: whether another branch has them costs one
/// `log` of the unapplied branches in a sync, one `for-each-ref` more outside it, for all the commits together; a remote
/// that has nothing beyond the branch costs none
#[tokio::test]
async fn the_home_of_the_commits_a_push_would_drop_costs_one_walk() {
  let repo = repo_on_origin();
  repo.create_commit("(alpha) Alpha 1", "alpha-1.txt", "alpha\n");
  let kept = repo.head();
  repo.create_commit("(alpha) Alpha 2", "alpha-2.txt", "alpha\n");
  repo.create_commit("(alpha) Alpha 3", "alpha-3.txt", "alpha\n");
  let (_dir, cache) = empty_cache();
  sync_with_cache(&GitCommandExecutor::new(), &repo, &cache).await;
  for name in ["remotes/origin/test/virtual/alpha", "heads/test/unapplied/moved"] {
    repo.git(&["update-ref", &format!("refs/{name}"), "refs/heads/test/virtual/alpha"]);
  }
  repo.reset_hard(&kept).unwrap();
  sync_with_cache(&GitCommandExecutor::new(), &repo, &cache).await;

  let logs = async || {
    let git = counting();
    let status = remote_statuses(&git, &repo, &cache).await.remove("alpha").unwrap();
    let logs = processes(&git).iter().find(|(command, _)| command == "log").unwrap().1;
    (status.moved_commits.len(), status.commits_behind, logs)
  };
  let (moved, behind, with_home) = logs().await;
  assert_eq!((moved, behind), (2, 0));

  let git = counting();
  let email = repo.git(&["log", "-1", "--format=%ae"]);
  compute_remote_status_for_branch(&git, &path(&repo), "origin", "test/virtual/alpha", "alpha", Some(&email), "origin/master", None).unwrap();
  assert_processes(&git, &[("diff-tree", 1), ("for-each-ref", 2), ("log", 2), ("reflog", 1), ("rev-list", 3)]);

  repo.git(&["update-ref", "refs/remotes/origin/test/virtual/alpha", "refs/heads/test/virtual/alpha"]);
  logs().await;
  assert_eq!(logs().await, (0, 0, with_home - 1));
}

/// `repo` with a branch whose clean first commit is copied with a merge (its parent tree is not the base's) before its
/// second commit conflicts: `delta` conflicts at every sync onto the copy of its first commit
pub(crate) fn repo_with_a_conflict_after_a_clean_commit() -> TestRepo {
  let (repo, _) = alpha_and_beta_on_origin();
  repo.create_commit("(gamma) Add file", "file.txt", "1\n");
  repo.create_commit("(delta) Add notes", "notes.txt", "notes\n");
  repo.create_commit("(delta) Change file", "file.txt", "2\n");
  repo
}

/// The events of a sync of `repo` with `cache` on `git` that say what became of each commit and branch, sorted: the
/// branches finish in parallel
async fn commit_events(git: &GitCommandExecutor, repo: &TestRepo, cache: &ObjectCache) -> Vec<String> {
  let mut events: Vec<String> = sync_events(git, repo, cache)
    .await
    .into_iter()
    .filter(|event| {
      matches!(
        event,
        SyncEvent::CommitSynced { .. } | SyncEvent::CommitError { .. } | SyncEvent::CommitsBlocked { .. } | SyncEvent::BranchStatusUpdate { .. }
      )
    })
    .map(|event| format!("{event:?}"))
    .collect();
  events.sort_unstable();
  events
}

/// The copies of a conflicting branch before its conflict are remembered with the object cache and kept by
/// `refs/branch-deck/conflict/`, so an unchanged sync neither merges nor writes them again (its first sync writes that
/// ref, one `update-ref` more), and says the same about every commit
#[tokio::test]
async fn an_unchanged_sync_of_a_conflict_after_a_clean_commit() {
  let repo = repo_with_a_conflict_after_a_clean_commit();
  let (_dir, cache) = empty_cache();
  let git = counting();
  commit_events(&git, &repo, &cache).await;
  // the conflict analysed, and one `update-ref` for the conflict ref beside one per built branch
  assert_processes(
    &git,
    &[
      ("cat-file", 2),
      ("config", 1),
      ("fast-import", 5),
      ("for-each-ref", 1),
      ("log", 4),
      ("merge-base", 1),
      ("merge-tree", 5),
      ("notes", 1),
      ("remote", 1),
      ("rev-list", 1),
      ("rev-parse", 1),
      ("show-ref", 1),
      ("symbolic-ref", 1),
      ("update-ref", 4),
      ("var", 1),
    ],
  );

  let git = counting();
  let second = commit_events(&git, &repo, &cache).await;
  assert_processes(&git, &UNCHANGED_SYNC);
  let git = counting();
  assert_eq!(commit_events(&git, &repo, &cache).await, second);
  assert_processes(&git, &UNCHANGED_SYNC);
  assert!(second.iter().any(|event| event.starts_with("CommitSynced") && event.contains("delta")), "{second:#?}");

  // a commit added after the conflict is blocked by it, and the copies before it are still taken
  repo.create_commit("(delta) Add more", "more.txt", "more\n");
  let git = counting();
  commit_events(&git, &repo, &cache).await;
  assert_processes(&git, &UNCHANGED_SYNC);
}

/// The commit a conflict is applied onto, the copy of an earlier commit of the branch, survives `git gc`, also after a
/// sync without the object cache: `refs/branch-deck/conflict/` keeps that copy while the branch conflicts, so the view
/// can still merge onto it (`get_file_merges`)
#[tokio::test]
async fn the_target_of_a_conflict_survives_gc() {
  let repo = repo_with_a_conflict_after_a_clean_commit();
  let target = conflict_target(sync_events(&GitCommandExecutor::new(), &repo, &ObjectCache::disabled()).await);
  // the target is the copy of delta's first commit, on no branch
  assert_ne!(target, repo.rev_parse("test/virtual/delta").unwrap_or_default());
  repo.git(&["gc", "--prune=now", "--quiet"]);
  repo.git(&["cat-file", "-e", &format!("{target}^{{commit}}")]);
}

/// A change of the working tree amended into the oldest commit of alpha
#[test]
fn an_amend() {
  let (repo, commits) = alpha_and_beta_on_origin();
  std::fs::write(repo.path().join("alpha-1.txt"), "amended\n").unwrap();
  let git = counting();
  let result = amend_uncommitted_to_branch_core(
    &git,
    AmendUncommittedToBranchParams {
      repository_path: path(&repo),
      branch_name: "alpha".to_string(),
      original_commit_id: commits[0].clone(),
      files: vec!["alpha-1.txt".to_string()],
    },
    &RewriteOptions::default(),
  )
  .unwrap();
  assert!(matches!(result, AmendCommandResult::Ok(_)), "{result:?}");
  assert_processes(
    &git,
    &[
      ("cat-file", 1),
      ("config", 1),
      ("fast-import", 1),
      ("for-each-ref", 1), // the witness of HEAD under the lock
      ("log", 1),
      ("merge-tree", 1),
      ("read-tree", 1),
      ("replay", 1),
      ("rev-parse", 3),    // the directories, read once for the lock and the guards: 1; HEAD and its branch: 1
      ("update-index", 2), // the files into the temporary index, then into the user's: they need no refresh
      ("update-ref", 1),
      ("var", 1),
      ("write-tree", 1),
    ],
  );
}

/// The unapply of beta, whose commits are the second, fourth and sixth of `commits`
fn unapply_beta(git: &GitCommandExecutor, repo: &TestRepo, commits: &[String]) -> UnapplyBranchResult {
  unapply_branch_core(
    git,
    UnapplyBranchParams {
      repository_path: path(repo),
      branch_name: "beta".to_string(),
      original_commit_ids: Some(vec![commits[1].clone(), commits[3].clone(), commits[5].clone()]),
      dry_run: false,
    },
    PREFIX,
    &RewriteOptions::default(),
  )
  .unwrap()
}

/// The commits of beta dropped from the checked out branch with their files, its virtual branch kept as an unapplied one:
/// before the lock the grouping inputs and the commits ahead, the build of the virtual branch (its tip, its stack note,
/// its own commits), the drop (`git replay` per kept run, one `log` of the new history: its count, no commit lost, and
/// its trees, the mapping notes the replayed commits keep), the dry run of the files and the free name; under it the
/// witness (`for-each-ref` of HEAD, the issue groups, both branches and the mark of pending files) and the move with its
/// mark (`update-ref`, `read-tree`)
#[tokio::test]
async fn a_drop() {
  let (repo, commits) = alpha_and_beta_on_origin();
  sync(&GitCommandExecutor::new(), &repo).await;
  let git = counting();
  unapply_beta(&git, &repo, &commits);
  assert_processes(
    &git,
    &[
      ("cat-file", 1),
      ("config", 1),
      ("diff-tree", 1),
      ("for-each-ref", 4),
      ("log", 4),
      ("merge-base", 1),
      ("read-tree", 2),
      ("remote", 1),
      ("replay", 2),
      ("rev-list", 1),
      ("rev-parse", 3), // the directories, read once for the lock, the guards, the mark and the index: 1
      ("symbolic-ref", 2),
      ("update-index", 2),
      ("update-ref", 2),
    ],
  );
}

/// `brd unapply --dry-run` of beta: what `a_drop` reads and computes before the lock, then the temporary refs of the drop
/// deleted; no lock, no witness, no mapping note and no move
#[tokio::test]
async fn a_dry_run_of_a_drop() {
  let (repo, commits) = alpha_and_beta_on_origin();
  sync(&GitCommandExecutor::new(), &repo).await;
  let git = counting();
  let result = unapply_branch_core(
    &git,
    UnapplyBranchParams {
      repository_path: path(&repo),
      branch_name: "beta".to_string(),
      original_commit_ids: Some(vec![commits[1].clone(), commits[3].clone(), commits[5].clone()]),
      dry_run: true,
    },
    PREFIX,
    &RewriteOptions::default(),
  )
  .unwrap();
  assert_eq!((result.commits_removed.len(), result.undo_token.as_str()), (3, ""));
  assert_processes(
    &git,
    &[
      ("cat-file", 1),
      ("diff-tree", 1),
      ("for-each-ref", 3), // `a_drop` without the witness under the lock
      ("log", 4),
      ("merge-base", 1),
      ("read-tree", 1), // the dry run of the files; no move
      ("remote", 1),
      ("replay", 2),
      ("rev-list", 1),
      ("rev-parse", 3),
      ("symbolic-ref", 1),
      ("update-index", 1), // the files into the temporary index only
    ],
  );
}

/// The drop of the commits of beta for good (`drop_commits_core`): before the lock the commits ahead (`log`), the grouping
/// inputs (`cat-file`), the drop (`git replay` per kept run, one `log` of the new history, the reflog read of the guards)
/// and the dry run of the files (`diff-tree`, `read-tree`); under it the witness (`for-each-ref`) and the move with its
/// mark (`update-ref`, `read-tree`), no virtual branch and no free name, which an unapply reads
#[tokio::test]
async fn a_drop_of_commits() {
  let (repo, commits) = alpha_and_beta_on_origin();
  sync(&GitCommandExecutor::new(), &repo).await;
  let git = counting();
  let params = DropCommitsParams {
    repository_path: path(&repo),
    commit_ids: vec![commits[1].clone(), commits[3].clone(), commits[5].clone()],
    dry_run: false,
  };
  drop_commits_core(&git, &params, &RewriteOptions::default()).unwrap();
  assert_processes(
    &git,
    &[
      ("cat-file", 1),
      ("config", 1),
      ("diff-tree", 1),
      ("for-each-ref", 2),
      ("log", 3),
      ("read-tree", 2),
      ("remote", 1),
      ("replay", 2),
      ("rev-parse", 3),
      ("symbolic-ref", 2),
      ("update-index", 2),
      ("update-ref", 2),
    ],
  );
}

/// The pointer file of Git LFS of the object `n`, and the object id in it
fn lfs_pointer(n: u8) -> (String, String) {
  let oid = format!("{n:02x}").repeat(32);
  (format!("version https://git-lfs.github.com/spec/v1\noid sha256:{oid}\nsize 12\n"), oid)
}

/// The processes of a drop of the commit of beta that changes `model.bin`, a file of Git LFS (its filter passes the
/// pointers through), from the pointer of the object `1` to that of `2`: `store` says what `.git/lfs/objects` has
/// (`None`: no store, a repository without LFS). Its git answers `git lfs fetch` without a remote
fn processes_of_a_drop_of_a_file_of_git_lfs(store: Option<&[u8]>) -> Vec<(String, u32)> {
  // the filter of a `git lfs install` stays out: Git for Windows configures `git-lfs filter-process` in its system config
  let _hermetic = HermeticGit::new();
  let repo = repo_on_origin();
  repo.create_commit_with_files("Add the model", &[(".gitattributes", "*.bin filter=lfs\n"), ("model.bin", &lfs_pointer(1).0)]);
  let beta = repo.create_commit("(beta) Change the model", "model.bin", &lfs_pointer(2).0);
  append_config(repo.path(), &[("filter.lfs.smudge", "cat"), ("filter.lfs.clean", "cat")]);
  if let Some(objects) = store {
    let dir = repo.path().join(".git").join("lfs").join("objects");
    std::fs::create_dir_all(&dir).unwrap();
    for n in objects {
      let oid = lfs_pointer(*n).1;
      std::fs::create_dir_all(dir.join(&oid[..2]).join(&oid[2..4])).unwrap();
      std::fs::write(dir.join(&oid[..2]).join(&oid[2..4]).join(&oid), "").unwrap();
    }
  }
  let fake = tempfile::tempdir().unwrap();
  let fake_git = fake_executable(fake.path(), "git", "case \" $* \" in *\" lfs fetch \"*) exit 0;; esac\nexec git \"$@\"");
  let git = executor_of_fake_git(&fake_git).with_process_stats("test");
  let params = DropCommitsParams {
    repository_path: path(&repo),
    commit_ids: vec![beta],
    dry_run: false,
  };
  drop_commits_core(&git, &params, &RewriteOptions::default()).unwrap();
  processes(&git)
}

/// The fetch of the objects of Git LFS of a drop before its lock (`git_ops::lfs::prefetch_lfs_objects`): nothing in a
/// repository without the store of LFS; where the store has the object of the file the drop brings back, the paths the
/// move changes (`diff-tree`), their filter at the target (`check-attr`) and the pointer (`cat-file`); where it lacks it,
/// also the config (whether the smudge downloads, the remote) and `git lfs fetch`
#[test]
fn a_drop_of_a_file_of_git_lfs_fetches_what_the_store_lacks_before_the_lock() {
  let without_lfs = processes_of_a_drop_of_a_file_of_git_lfs(None);
  let plus = |additions: &[(&str, u32)]| {
    let mut counts: BTreeMap<String, u32> = without_lfs.iter().cloned().collect();
    for (name, count) in additions {
      *counts.entry((*name).to_string()).or_default() += count;
    }
    counts.into_iter().collect::<Vec<_>>()
  };
  assert_eq!(
    processes_of_a_drop_of_a_file_of_git_lfs(Some(&[1, 2])),
    plus(&[("cat-file", 1), ("check-attr", 1), ("diff-tree", 1)])
  );
  assert_eq!(
    processes_of_a_drop_of_a_file_of_git_lfs(Some(&[2])),
    plus(&[("cat-file", 1), ("check-attr", 1), ("config", 1), ("diff-tree", 1), ("lfs", 1)])
  );
}

/// The undo of an unapply or of a reapply: the directories, read once for the guards, the lock, the mark and the move
/// (`rev-parse`: 1), the guards and the last two moves of the branch in its reflog and the dry run of the files before
/// the lock, under it the witness (`for-each-ref` of HEAD and the mark of pending files) and the move back with its mark
const UNDO_OF_A_MOVE: &[(&str, u32)] = &[
  ("diff-tree", 1),
  ("for-each-ref", 1),
  ("log", 1),
  ("read-tree", 2),
  ("rev-parse", 3),
  ("symbolic-ref", 2),
  ("update-index", 2),
  ("update-ref", 2),
];

/// The undo of an unapply: the lock and the mark of pending files, the guards and the last two moves of the branch in
/// its reflog, the dry run of the files, and the move back with its mark, the virtual branch created again in it
#[tokio::test]
async fn an_undo_of_an_unapply() {
  let (repo, commits) = alpha_and_beta_on_origin();
  sync(&GitCommandExecutor::new(), &repo).await;
  let unapplied = unapply_beta(&GitCommandExecutor::new(), &repo, &commits);
  let git = counting();
  let token = UnapplyUndoToken::parse(&unapplied.undo_token).unwrap();
  undo_unapply_core(&git, &path(&repo), &token, LockWait::default()).unwrap();
  assert_processes(&git, UNDO_OF_A_MOVE);
}

/// The reapply of beta after its unapply: before the lock the unapplied branch with its worktree, the baseline, the
/// start of its own commits, the grouping inputs, the restored messages (one `fast-import`) and the pick (the range with
/// the patch id marks, one `replay`, the copies, the check of the paths of the move: one `config`, one `ls-files -u`, no
/// dry run on a copy of the index); under it the witness (`for-each-ref` of
/// HEAD, the upstream, the issue groups, the unapplied branch and the mark of pending files) and the move with its mark
#[tokio::test]
async fn a_reapply() {
  let (repo, commits) = alpha_and_beta_on_origin();
  sync(&GitCommandExecutor::new(), &repo).await;
  unapply_beta(&GitCommandExecutor::new(), &repo, &commits);
  let git = counting();
  reapply_beta(&git, &repo);
  assert_processes(
    &git,
    &[
      ("cat-file", 2),
      ("config", 2),
      ("diff-tree", 1),
      ("fast-import", 1),
      ("for-each-ref", 3),
      ("log", 4),
      ("ls-files", 1),
      ("merge-base", 1),
      ("read-tree", 1),
      ("remote", 1),
      ("replay", 1),
      ("rev-list", 2),
      ("rev-parse", 4), // the directories, read once for the lock, the guards, the mark and the index: 1
      ("symbolic-ref", 3),
      ("update-index", 1),
      ("update-ref", 2),
    ],
  );
}

/// The undo of a reapply: as the undo of an unapply, the unapplied branch created again in the move back
#[tokio::test]
async fn an_undo_of_a_reapply() {
  let (repo, commits) = alpha_and_beta_on_origin();
  sync(&GitCommandExecutor::new(), &repo).await;
  unapply_beta(&GitCommandExecutor::new(), &repo, &commits);
  let reapplied = reapply_beta(&GitCommandExecutor::new(), &repo);
  let git = counting();
  let token = ReapplyUndoToken::parse(reapplied.undo_token.as_deref().unwrap()).unwrap();
  undo_reapply_core(&git, &path(&repo), &token, LockWait::default()).unwrap();
  assert_processes(&git, UNDO_OF_A_MOVE);
}

fn reapply_beta(git: &GitCommandExecutor, repo: &TestRepo) -> ReapplyBranchResult {
  let params = ReapplyBranchParams {
    repository_path: path(repo),
    branch_name: "beta".to_string(),
    dry_run: false,
  };
  reapply_branch_core(git, &params, PREFIX, &RewriteOptions::default()).unwrap()
}

/// Two commits of alpha squashed into the older one: the history, the merges, the replays and the new commit before the
/// repository lock, under it the witness of HEAD (`for-each-ref`) and the move of the branch
#[test]
fn a_squash() {
  let (repo, commits) = alpha_and_beta_on_origin();
  let git = counting();
  squash_commits_core(
    &git,
    &SquashCommitsParams {
      repository_path: path(&repo),
      commit_ids: vec![commits[0].clone(), commits[2].clone()],
      message: "(alpha) Alpha 1 and 2".to_string(),
    },
    &RewriteOptions::default(),
  )
  .unwrap();
  assert_processes(
    &git,
    &[
      ("cat-file", 1),
      ("config", 1),
      ("fast-import", 1),
      ("for-each-ref", 1),
      ("log", 2), // the history; the new one with its trees, which counts it and gives the tree of the new HEAD
      ("merge-tree", 1),
      ("replay", 2),
      ("rev-parse", 2), // the directories, read once for the lock and the guards: 1; HEAD and its branch: 1
      ("update-ref", 1),
      ("var", 1),
    ],
  );
}

/// The app's edit of the message of the oldest commit (its rewrite `Reword`, `reword_request_core`): the regroup's
/// snapshot and one `fast-import` of the recreated commits before the repository lock, under it the witness of the
/// snapshot's refs (`for-each-ref`) and one ref transaction
#[test]
fn the_app_reword() {
  let (repo, commits) = alpha_and_beta_on_origin();
  let git = counting();
  let request = RewordRequest {
    repository_path: path(&repo),
    rewords: vec![CommitReword {
      commit: commits[0].clone(),
      text: RewordText::Message("(alpha) Alpha 1\n\nWith a body".to_string()),
    }],
  };
  let result = reword_request_core(&git, &request, &RegroupOptions::default()).unwrap();
  assert!(result.undo_token.is_some());
  assert_processes(
    &git,
    &[
      ("cat-file", 2),
      ("config", 1),
      ("fast-import", 1),
      ("for-each-ref", 2),
      ("log", 2),
      ("remote", 1),
      ("rev-parse", 4),
      ("update-ref", 1),
    ],
  );
}

/// A park of alpha and beta, then their unpark: no rewrite, one store write each, whatever the number of branches; the
/// store commit before the repository lock, under it only its move, whose compare-and-swap is the witness
#[test]
fn a_park_and_an_unpark() {
  let (repo, _) = alpha_and_beta_on_origin();
  let git = counting();
  park_core(
    &git,
    &path(&repo),
    &[ParkLine { branch: "alpha", note: "later" }, ParkLine { branch: "beta", note: "" }],
    &RewriteOptions::default(),
  )
  .unwrap();
  assert_processes(&git, GROUPED_STORE_WRITE);
  let git = counting();
  unpark_core(&git, &path(&repo), &["alpha", "beta"], &RewriteOptions::default()).unwrap();
  assert_processes(&git, STORE_WRITE);
}

/// The processes of a write of a store of a branch that must group commits (a park, a need): the grouping of the commits
/// ahead (`remote`, `for-each-ref`, `log`, one `cat-file` for the stores), then the store write
const GROUPED_STORE_WRITE: &[(&str, u32)] = &[
  ("cat-file", 1),
  ("fast-import", 1),
  ("for-each-ref", 1),
  ("log", 1),
  ("remote", 1),
  ("rev-parse", 2), // the directories, read once for the lock: 1
  ("update-ref", 1),
  ("var", 1),
];

/// The processes of a write of a store that reads the store alone (an unpark, the removal of a need)
const STORE_WRITE: &[(&str, u32)] = &[("cat-file", 1), ("fast-import", 1), ("rev-parse", 1), ("update-ref", 1), ("var", 1)];

/// alpha declares that beta lands before it, then takes it back: the store only, as a park
#[test]
fn a_need_and_its_removal() {
  let (repo, _) = alpha_and_beta_on_origin();
  let git = counting();
  need_core(&git, &path(&repo), "alpha", &["beta"], &RewriteOptions::default()).unwrap();
  assert_processes(&git, GROUPED_STORE_WRITE);
  let git = counting();
  unneed_core(&git, &path(&repo), "alpha", &["beta"], &RewriteOptions::default()).unwrap();
  assert_processes(&git, STORE_WRITE);
}

/// A `fixup!` of alpha and a `squash!` of beta folded into their targets
#[test]
fn a_squash_of_fixups() {
  let (repo, _) = alpha_and_beta_on_origin();
  repo.create_commit("fixup! (alpha) Alpha 1", "alpha-1.txt", "alpha fixed\n");
  repo.create_commit("squash! (beta) Beta 2\n\nAlso this", "beta-2.txt", "beta squashed\n");
  let git = counting();
  squash_fixup_commits_core(
    &git,
    &SquashFixupsParams {
      repository_path: path(&repo),
      scope: AutosquashScope::All,
    },
    &RewriteOptions::default(),
  )
  .unwrap();
  assert_processes(
    &git,
    &[
      ("cat-file", 3),
      ("config", 1),
      ("fast-import", 2),
      ("for-each-ref", 2), // the baseline, the witness of HEAD under the lock
      ("log", 3),
      ("merge-tree", 1),
      ("remote", 1),
      ("replay", 2),
      ("rev-parse", 5), // the directories, read once for the lock and the guards: 1
      ("update-ref", 1),
      ("var", 1),
    ],
  );
}

/// A clone with a local commit whose upstream got another one on another file: a clean rebase
fn fetched_update() -> (TestRepo, TestRepo) {
  let (upstream, clone) = TestRepo::upstream_and_clone(&[("shared.txt", "one\ntwo\nthree\n"), ("other.txt", "other\n")]);
  clone.create_commit("(auth) Add login", "login.txt", "login\n");
  upstream.create_commit("Upstream change", "shared.txt", "one\nTWO\nthree\n");
  (upstream, clone)
}

/// The check of Update Project against the fetched upstream, as the app shows it before an update. Before its replay it
/// pairs the local commit with the upstream commits by its author: no twin, and the sets of paths of both sides
/// (`diff-tree --name-only`) differ, so no patch id
#[test]
fn an_update_check() {
  let (_upstream, clone) = fetched_update();
  clone.git(&["fetch", "-q", "origin"]);
  let git = counting();
  check_baseline_update(&git, &path(&clone), "origin/master").unwrap().unwrap();
  assert_processes(
    &git,
    &[
      ("cat-file", 2),
      ("config", 1),
      ("diff-tree", 2),
      ("for-each-ref", 1),
      ("hash-object", 1),
      ("log", 3),
      ("merge-base", 2),
      ("remote", 1),
      ("replay", 1),
      ("rev-list", 1),
      ("rev-parse", 4),
      ("symbolic-ref", 2),
    ],
  );
}

/// The update check inside a sync keeps its probe for the next sync, under the files of attributes the sync read
/// (`git_ops::update_branch::with_attribute_files`): the file the update changes, older than the racy margin, is hashed
/// by the first sync and by no later one
#[tokio::test]
async fn the_update_check_of_an_unchanged_sync_hashes_no_file_again() {
  let (_upstream, clone) = fetched_update();
  clone.git(&["fetch", "-q", "origin"]);
  let shared = std::fs::File::options().write(true).open(clone.path().join("shared.txt")).unwrap();
  shared.set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(5)).unwrap();
  let hashes = |git: &GitCommandExecutor| processes(git).into_iter().find(|(command, _)| command == "hash-object").map_or(0, |(_, count)| count);
  let first = counting();
  sync(&first, &clone).await;
  assert_eq!(hashes(&first), 1);
  let second = counting();
  sync(&second, &clone).await;
  assert_eq!(hashes(&second), 0, "{:?}", processes(&second));
}

/// The push of `alpha` and `beta` built on it, of `repo`
fn alpha_and_beta_push(repo: &TestRepo) -> PushBranchesParams {
  let branch = |name: &str, parent: Option<&str>| StackPushBranch {
    branch_name: name.to_string(),
    parent_branch: parent.map(str::to_string),
    ..StackPushBranch::default()
  };
  PushBranchesParams {
    repository_path: path(repo),
    my_email: None,
    baseline_branch: "origin/master".to_string(),
    branches: vec![branch("alpha", None), branch("beta", Some("alpha"))],
  }
}

/// The app's push of a stack (Push Stack, Push with Children): `alpha` and `beta` built on it, to a bare `origin` that
/// has neither, in one atomic push. The tips are one `for-each-ref`, the push size limit one `config`, the files the
/// push adds one `log` and one `cat-file` (the size check), the push one `push` and the check of the remote-tracking
/// refs it should have moved one `for-each-ref` (no `update-ref`: they are at the pushed heads), the remote statuses after it one
/// `for-each-ref` of the local and the remote tips of both and one `reflog` of their push times: no walk, each remote
/// branch is at its tip
#[test]
fn an_atomic_push_of_a_stack() {
  let repo = stack_ahead_of_bare_origin();
  let params = alpha_and_beta_push(&repo);

  let git = counting();
  let outcome = push_branches(&git, PREFIX, &params, &mut |_| {}).unwrap();
  assert!(
    matches!(outcome, PushBranchesOutcome::Pushed { ref remote_statuses, .. } if remote_statuses.len() == 2),
    "{outcome:?}"
  );
  assert_processes(&git, &[("cat-file", 1), ("config", 1), ("for-each-ref", 3), ("log", 1), ("push", 1), ("reflog", 1)]);
}

/// The atomic push of `an_atomic_push_of_a_stack` whose remote-tracking refs git's push left behind (another git held
/// their locks as it ended: a fetch of the remote branches beside it; here the refs it created deleted after it): the
/// check of those refs finds them at what the push replaced, and one `update-ref` moves both to the pushed heads, with
/// the replaced value (none, both branches new) as its compare-and-swap; the statuses after it see them there
#[cfg(unix)]
#[test]
fn an_atomic_push_whose_tracking_refs_git_left_behind() {
  let repo = stack_ahead_of_bare_origin();
  let params = alpha_and_beta_push(&repo);
  let wrapped = test_utils::wrapped_git::WrappedGit::new(
    "*\" push --progress \"*) git \"$@\"; code=$?; git update-ref -d refs/remotes/origin/test/virtual/alpha; git update-ref -d refs/remotes/origin/test/virtual/beta; exit $code;;",
  );
  let git = wrapped.executor().clone().with_process_stats("test");
  let outcome = push_branches(&git, PREFIX, &params, &mut |_| {}).unwrap();
  let PushBranchesOutcome::Pushed { remote_statuses, .. } = outcome else {
    panic!("{outcome:?}")
  };
  for (name, status) in ["alpha", "beta"].iter().zip(&remote_statuses) {
    let tip = repo.rev_parse(&format!("refs/heads/test/virtual/{name}")).unwrap();
    assert_eq!(repo.rev_parse(&format!("refs/remotes/origin/test/virtual/{name}")).ok(), Some(tip.clone()));
    assert_eq!(status.remote_tip.as_deref(), Some(tip.as_str()), "{status:?}");
    assert_ne!(status.last_push_time, 0, "the entry of the move counts as a push of this clone: {status:?}");
  }
  assert_processes(
    &git,
    &[
      ("cat-file", 1),
      ("config", 1),
      ("for-each-ref", 3),
      ("log", 1),
      ("push", 1),
      ("reflog", 1),
      ("update-ref", 1),
    ],
  );
}

/// The fetch of a remote branch whose pull request shows a head someone else pushed (`moved_remote`): the tips one
/// `for-each-ref`, which heads are here one `cat-file`, the fetch one `fetch` into a temporary ref and the move of the
/// remote-tracking ref from the tip read first one `update-ref`, then the status against the fetched tip:
/// one `for-each-ref` of the tips, the two walks, the paths of the commit no copy in the branch has and the walk of the
/// local history limited to them that finds no copy of it (`patch_equivalents`: one `diff-tree`, one `log`) and, as it
/// is left dropped, the walk of the baseline by its author that finds the landed ones (three `rev-list`), whether another
/// local branch has it, as the commit is of the user's email (one `for-each-ref`, one `log`), and the push time (`reflog`)
#[test]
fn a_fetch_of_a_moved_remote_branch() {
  let repo = stack_ahead_of_bare_origin();
  repo.git(&["push", "-q", "origin", "test/virtual/alpha"]);
  let origin = repo.path().join(".git/origin.git");
  let other = TestRepo::new_empty();
  other.clone_from(&origin).unwrap();
  other.checkout("test/virtual/alpha").unwrap();
  let theirs = other.create_commit("Their fix", "fix.txt", "fix\n");
  other.push("origin", "test/virtual/alpha").unwrap();
  let branch = MovedBranch {
    full_name: "test/virtual/alpha",
    branch_name: "alpha",
    parent: None,
    head: &theirs,
    my_email: Some("test@example.com"),
  };

  let git = counting();
  let fetched = fetch_moved_remotes(&git, &path(&repo), "origin", "master", &[branch]).unwrap();
  assert!(fetched[0].settled);
  assert_processes(
    &git,
    &[
      ("cat-file", 1),
      ("diff-tree", 1),
      ("fetch", 1),
      ("for-each-ref", 3),
      ("log", 2),
      ("reflog", 1),
      ("rev-list", 3),
      ("update-ref", 1),
    ],
  );
}

/// The question about the robot of `beta`, which ran on `source` and may land `alpha` and `beta`
fn beta_robot(source: String) -> RobotLandingRequest {
  RobotLandingRequest {
    robot_id: "beta-robot".to_string(),
    branch_name: Some("beta".to_string()),
    stack_root: None,
    source_revision: source,
    branches: vec!["alpha".to_string(), "beta".to_string()],
    tip: None,
  }
}

/// What a merged robot of `beta` (built on `alpha`) landed after a new commit of `alpha` rebuilt `beta`: the commits of
/// both branches from HEAD as the sync groups them (one `cat-file --batch` of the stores, one `log`), one
/// `cat-file --batch-check` of the robot's commit and the ref, the two walks against the robot's commit, and one
/// `diff-tree` with one `patch-id` of the copy whose identity the robot had
#[tokio::test]
async fn the_landing_of_a_merged_robot_after_a_change_below_its_commit() {
  let repo = repo_on_origin();
  let lines = |changed: &[(usize, &str)]| -> String {
    (1..=10)
      .map(|number| {
        changed
          .iter()
          .find(|(line, _)| *line == number)
          .map_or_else(|| format!("line {number}\n"), |(_, text)| format!("{text}\n"))
      })
      .collect()
  };
  repo.create_commit("(alpha) Alpha", "shared.txt", &lines(&[]));
  repo.create_commit("(alpha/beta) Beta", "shared.txt", &lines(&[(5, "beta")]));
  sync(&GitCommandExecutor::new(), &repo).await;
  let source = repo.git(&["rev-parse", "refs/heads/test/virtual/beta"]);
  // a change next to beta's moves the context of its copy: only the changes without context tell it is the same
  repo.create_commit("(alpha) Alpha again", "shared.txt", &lines(&[(3, "alpha"), (5, "beta")]));
  sync(&GitCommandExecutor::new(), &repo).await;

  let git = counting();
  let request = beta_robot(source);
  let landings = robot_landings(&git, &path(&repo), PREFIX, "origin/master", &[request]).unwrap();
  let after: Vec<usize> = landings[0].branches.iter().map(|branch| branch.after.len()).collect();
  assert_eq!(after, [1, 0]);
  assert_processes(&git, &[("cat-file", 2), ("diff-tree", 1), ("log", 1), ("patch-id", 1), ("rev-list", 2)]);
}

/// What a running robot of `beta` lands after a restack placed a new root `alpha` below it: as the landing of a merged
/// robot, the commits of both branches from HEAD (one `cat-file --batch` of the stores, one `log`), one
/// `cat-file --batch-check` of the robot's commit and the ref and the two walks against it; the copy of beta on alpha is
/// patch-equivalent (`--cherry-mark`), so no `same_changes` runs
#[tokio::test]
async fn the_span_of_a_running_robot_after_a_restack() {
  let repo = repo_on_origin();
  repo.create_commit_with_timestamp("(beta) Beta", "beta.txt", "beta", Some(1_700_000_100));
  sync(&GitCommandExecutor::new(), &repo).await;
  let source = repo.git(&["rev-parse", "refs/heads/test/virtual/beta"]);
  repo.git(&["reset", "--hard", "origin/master"]);
  repo.create_commit_with_timestamp("(alpha) Alpha", "alpha.txt", "alpha", Some(1_700_000_200));
  repo.create_commit_with_timestamp("(alpha/beta) Beta", "beta.txt", "beta", Some(1_700_000_100));
  sync(&GitCommandExecutor::new(), &repo).await;

  let git = counting();
  let request = beta_robot(source);
  let spans = robot_spans(&git, &path(&repo), PREFIX, "origin/master", &[request]).unwrap();
  let branches: Vec<&str> = spans[0].branches.iter().flatten().map(|branch| branch.branch.as_str()).collect();
  assert_eq!(branches, ["beta"]);
  assert_processes(&git, &[("cat-file", 2), ("log", 1), ("rev-list", 2)]);
}

/// The target conflict check of a Safe Push start without its fetch: the tips of the baseline and the branch
/// (`rev-parse`) and one `replay` when the branch applies. On a conflict, the commits of the range (`log`), the binary
/// search over them (no more `replay` for one commit), the files of its merge (`merge-tree`), the base of the branch
/// (`merge-base`) and the commits of the target that change the files (`log`)
#[tokio::test]
async fn a_target_conflict_check() {
  let repo = repo_on_origin();
  let initial = repo.head();
  repo.create_commit("(alpha) Alpha", "README.md", "# Alpha\n");
  sync(&GitCommandExecutor::new(), &repo).await;
  let params = TargetConflictParams {
    repository_path: path(&repo),
    baseline_branch: "origin/master".to_string(),
    branch_name: "alpha".to_string(),
    stack: false,
  };
  let move_target = |file: &str| {
    repo.git(&["checkout", "--quiet", "--detach", &initial]);
    let target = repo.create_commit("Target change", file, "# Target\n");
    repo.git(&["update-ref", "refs/remotes/origin/master", &target]);
    repo.git(&["checkout", "--quiet", "master"]);
  };

  move_target("other.md");
  let git = counting();
  assert_eq!(check_branch_target(&git, PREFIX, &params, None).outcome, TargetOutcome::Clean);
  assert_processes(&git, &[("replay", 1), ("rev-parse", 1)]);

  move_target("README.md");
  let git = counting();
  assert!(matches!(check_branch_target(&git, PREFIX, &params, None).outcome, TargetOutcome::Conflict(_)));
  assert_processes(&git, &[("log", 2), ("merge-base", 1), ("merge-tree", 1), ("replay", 1), ("rev-parse", 1)]);
}

/// The push of a copy into the branch of the baseline on its remote (`baseline_push`): the upstream of the baseline
/// (`remote`, the checked out branch by `symbolic-ref`, its upstream by `for-each-ref`), the size check of what it adds
/// (one `log`, one `cat-file`), the push URL of the remote (`remote get-url`), one `push`, then the fetch lock and one
/// CAS update of the local tracking ref (`rev-parse`, `update-ref`); no network fetch follows the push
#[test]
fn a_push_into_the_baseline() {
  let repo = stack_ahead_of_bare_origin();
  let tip = repo.rev_parse("test/virtual/alpha").unwrap();
  let expected_tracking_tip = repo.rev_parse("refs/remotes/origin/master").unwrap();
  let git = counting();
  let push = BaselinePush {
    repository_path: repo.path_str(),
    baseline: "origin/master",
    remote: "origin",
    target: "master",
    tip: &tip,
    expected_tracking_tip: Some(&expected_tracking_tip),
    size_limit: Some(50 << 20),
  };
  push_baseline(&git, &push, &mut |_| {}).unwrap();
  assert_processes(
    &git,
    &[
      ("cat-file", 1),
      ("for-each-ref", 1),
      ("log", 1),
      ("push", 1),
      ("remote", 2),
      ("rev-parse", 2),
      ("symbolic-ref", 1),
      ("update-ref", 1),
    ],
  );
}

/// The review of a target (`review_target`): a branch is one `for-each-ref` of the tips and the baseline and one `log`;
/// a kept branch adds where its own commits start (the stack notes by `log --no-walk`, the merge base with the
/// baseline); a list of commits is one `log --no-walk`. Read again from the memo: the `for-each-ref` alone, a list nothing
#[test]
fn a_review_of_a_branch_a_kept_branch_and_a_list_of_commits() {
  let repo = TestRepo::new();
  let base = repo.create_commit("Base", "base.txt", "base\n");
  repo.create_branch_at("baseline", &base).unwrap();
  let c1 = repo.create_commit("(docs) intro", "docs.txt", "intro\n");
  let c2 = repo.create_commit("(docs) usage", "docs.txt", "intro\nusage\n");
  repo.create_branch_at("test/virtual/docs", &c2).unwrap();
  repo.create_branch_at("test/unapplied/docs", &c2).unwrap();
  let params = |target: ReviewTarget| GetReviewParams {
    repository_path: path(&repo),
    baseline_branch: "baseline".to_string(),
    target,
  };
  let branch = params(ReviewTarget::Branch { chain: vec!["docs".to_string()] });
  let kept = params(ReviewTarget::Kept {
    name: "test/unapplied/docs".to_string(),
  });
  let list = params(ReviewTarget::Commits { ids: vec![c1, c2] });
  let memo = ReviewMemo::new();

  let git = counting();
  memo.get(&git, PREFIX, &branch).unwrap();
  assert_processes(&git, &[("for-each-ref", 1), ("log", 1)]);
  let git = counting();
  memo.get(&git, PREFIX, &kept).unwrap();
  assert_processes(&git, &[("for-each-ref", 1), ("log", 2), ("merge-base", 1)]);
  let git = counting();
  memo.get(&git, PREFIX, &list).unwrap();
  assert_processes(&git, &[("log", 1)]);

  let git = counting();
  memo.get(&git, PREFIX, &branch).unwrap();
  memo.get(&git, PREFIX, &kept).unwrap();
  memo.get(&git, PREFIX, &list).unwrap();
  assert_processes(&git, &[("for-each-ref", 2)]);
}

/// The review fetch of a stack of three pull requests (`review_fetch::fetch_review_stack`): what one of a pull request
/// runs, once, for the top with the base of the bottom (the presence of both, the GitHub repository and the remotes,
/// the fetch, the merge base and the log), and nothing per layer: the commits of the range are cut at their heads. A
/// stack whose commits are local runs no fetch
#[test]
fn a_review_fetch_of_a_stack_is_one_fetch() {
  let fixture = stack_fixture();
  let git = counting();
  let stack = fetch_review_stack(&git, &fixture.params(), &mut |_| {}, &|| false).unwrap();
  assert_eq!(stack.layers.iter().filter(|layer| layer.restacked).count(), 0);
  assert_processes(&git, &[("cat-file", 1), ("config", 2), ("fetch", 1), ("log", 1), ("merge-base", 1)]);
  let git = counting();
  fetch_review_stack(&git, &fixture.params(), &mut |_| {}, &|| false).unwrap();
  assert_processes(&git, &[("cat-file", 1), ("log", 1), ("merge-base", 1)]);
}

/// The read ahead of three waiting requests of Your Turn the clone lacks (`review_fetch::local_review_pairs`, then
/// `fetch_review_pairs` of the missing): one `cat-file` finds them missing; then the presence of their heads, bases and
/// tracking refs, the GitHub repository and the remotes, one fetch of every head, and one `cat-file` and one `rev-parse`
/// of every merge base: nothing per request. Warm, one `cat-file` and one `rev-parse`
#[test]
fn the_read_ahead_of_the_waiting_requests_is_one_fetch_and_one_rev_parse() {
  let fixture = stack_fixture();
  let path = fixture.local.path().to_str().unwrap();
  let stop = git_executor::git_command_executor::ProgressStop {
    idle_timeout: None,
    is_cancelled: &|| false,
  };
  let git = counting();
  local_review_pairs(&git, path, &fixture.params()).unwrap();
  fetch_review_pairs(&git, path, &fixture.params(), &stop).unwrap();
  assert_processes(&git, &[("cat-file", 3), ("config", 2), ("fetch", 1), ("rev-parse", 1)]);
  let git = counting();
  local_review_pairs(&git, path, &fixture.params()).unwrap();
  assert_processes(&git, &[("cat-file", 1), ("rev-parse", 1)]);
}

/// A repository on a bare `origin` whose master it fetched, with auth committed on it: the tip
fn auth_on_origin() -> (TestRepo, String) {
  let repo = TestRepo::new();
  repo.create_commit("Initial commit", "README.md", "# Test\n");
  test_utils::git_test_utils::push_to_bare_origin(&repo);
  repo.git(&["fetch", "-q", "origin"]);
  let tip = repo.create_commit("(auth) Add auth", "auth.txt", "auth\n");
  (repo, tip)
}

/// The push of the branches of a shown review: one `ls-remote` of what the remote has, one `merge-base` of the fork
/// point, one atomic push of both; the delete of them one `ls-remote` and one push
#[test]
fn a_push_and_a_delete_of_a_shown_review() {
  use crate::review_head::{delete_review, push_review};
  let (repo, tip) = auth_on_origin();
  let git = counting();
  push_review(&git, repo.path_str(), "origin", "test", "auth", &tip, "refs/remotes/origin/master").unwrap();
  assert_processes(&git, &[("ls-remote", 1), ("merge-base", 1), ("push", 1)]);
  let git = counting();
  delete_review(&git, repo.path_str(), "origin", "test", "auth").unwrap();
  assert_processes(&git, &[("ls-remote", 1), ("push", 1)]);
}

/// The delete of the branches of a shown review closed elsewhere at the tips of its pull request: one `ls-remote` and
/// one push; none when nothing is left at those tips
#[test]
fn a_delete_of_a_shown_review_closed_elsewhere() {
  use crate::review_head::{RemoteReview, delete_review_at, push_review};
  let (repo, tip) = auth_on_origin();
  let pushed = push_review(&counting(), repo.path_str(), "origin", "test", "auth", &tip, "refs/remotes/origin/master").unwrap();
  let at = RemoteReview {
    head: Some(tip),
    base: Some(pushed.fork_point),
  };
  let git = counting();
  delete_review_at(&git, repo.path_str(), "origin", "test", "auth", &at).unwrap();
  assert_processes(&git, &[("ls-remote", 1), ("push", 1)]);
  let git = counting();
  delete_review_at(&git, repo.path_str(), "origin", "test", "auth", &at).unwrap();
  assert_processes(&git, &[("ls-remote", 1)]);
}

/// The commit of auth on a bare origin, its shown review pushed and landed by a robot as a copy of its own
fn landed_shown_review() -> TestRepo {
  let (repo, tip) = auth_on_origin();
  crate::review_head::push_review(repo.git_executor(), repo.path_str(), "origin", "test", "auth", &tip, "refs/remotes/origin/master").unwrap();
  repo.land_copy_on_origin(&tip);
  repo
}

/// A fix of auth on the target as the repository fetched it, which a robot landed as a copy of its own
fn landed_fix(repo: &TestRepo, name: &str, content: &str) -> String {
  repo.git(&["checkout", "-q", "-B", name, "origin/master"]);
  let fix = repo.create_commit(&format!("(auth) {name}"), "auth.txt", content);
  repo.land_copy_on_origin(&fix);
  fix
}

/// The unsigned fixes `sources` past `origin/master`
fn unsigned_fixes(sources: &[String]) -> crate::review_head::Fixes<'_> {
  crate::review_head::Fixes {
    sources,
    target_ref: "refs/remotes/origin/master",
    signing: git_ops::commit_signing::Signing::Off,
  }
}

/// The extend of a shown review by a fix that landed: one `ls-remote` of its head and base, one `cat-file --batch-check`
/// of the head, base and the commit the robot landed, two `rev-list`s (`source ^target ^tip` and `base..onto`), one
/// `diff-tree` + one `patch-id` for pre-filtering, one `replay` of the surviving fix, one push of the head; with
/// `commit.gpgsign` off no signing process, and a repeat drops the fix by `CommitKey` before `patch-id` or `replay`
/// and pushes nothing
#[test]
fn an_extend_of_a_shown_review_by_a_fix_that_landed() {
  use crate::review_head::extend_review;
  let repo = landed_shown_review();
  let sources = [landed_fix(&repo, "fix", "auth 2\n")];
  let fixes = unsigned_fixes(&sources);
  let git = counting();
  extend_review(&git, repo.path_str(), "origin", "test", "auth", fixes).unwrap();
  assert_processes(
    &git,
    &[
      ("cat-file", 1),
      ("diff-tree", 1),
      ("ls-remote", 1),
      ("patch-id", 1),
      ("push", 1),
      ("replay", 1),
      ("rev-list", 2),
    ],
  );
  let git = counting();
  extend_review(&git, repo.path_str(), "origin", "test", "auth", fixes).unwrap();
  assert_processes(&git, &[("cat-file", 1), ("ls-remote", 1), ("rev-list", 2)]);
}

/// The extend of a shown review by a fix whose commit conflicts, then a fix that applies: past the `ls-remote`, the
/// `cat-file --batch-check` and the pre-filtering (`rev-list` of each source and once of `base..onto`, plus `diff-tree`
/// and `patch-id` per source) and the `replay` of each fix, the fix that conflicts walks the commits of the target by
/// author (one `rev-list`); its commit one `merge-tree`, one `cat-file --batch-check` of the files of what landed it,
/// one `cat-file --batch` of the commit, one `var` of the committer and one `fast-import`; one `update-ref` deletes the
/// temporary ref, one push the head. A repeat drops both fixes by `CommitKey` before `patch-id` or `replay`: nothing
/// more is written
#[test]
fn an_extend_of_a_shown_review_by_a_fix_that_conflicts() {
  use crate::review_head::extend_review;
  let repo = landed_shown_review();
  // master changed auth after the landing, the fix is of that change, the next fix applies on it
  repo.git(&["checkout", "-q", "-B", "rework", "origin/master"]);
  repo.create_commit("Rework auth", "auth.txt", "reworked\n");
  repo.git(&["push", "-q", "origin", "HEAD:master"]);
  repo.git(&["fetch", "-q", "origin"]);
  let sources = [landed_fix(&repo, "fix", "reworked 2\n"), landed_fix(&repo, "next", "reworked 3\n")];
  let fixes = unsigned_fixes(&sources);
  let git = counting();
  extend_review(&git, repo.path_str(), "origin", "test", "auth", fixes).unwrap();
  assert_processes(
    &git,
    &[
      ("cat-file", 3),
      ("diff-tree", 2),
      ("fast-import", 1),
      ("ls-remote", 1),
      ("merge-tree", 1),
      ("patch-id", 2),
      ("push", 1),
      ("replay", 2),
      ("rev-list", 4),
      ("update-ref", 1),
      ("var", 1),
    ],
  );
  let git = counting();
  extend_review(&git, repo.path_str(), "origin", "test", "auth", fixes).unwrap();
  assert_processes(&git, &[("cat-file", 1), ("ls-remote", 1), ("rev-list", 3)]);
}

/// The events of a sync limited to archives named by metadata.
async fn limited_sync_events(git: &GitCommandExecutor, repo: &TestRepo) -> Vec<SyncEvent> {
  let progress = TestReporter::new();
  let options = SyncOptions {
    archive_checks: ArchiveChecks::Needed,
    ..SyncOptions::default()
  };
  sync_branches(git, &path(repo), PREFIX, progress.clone(), options).await.unwrap();
  progress.get_events()
}

/// The sync before a command builds the branches without checking unrelated cold archives, which a full sync checks.
#[tokio::test]
async fn the_sync_before_a_command_leaves_unrelated_archives_unchecked() {
  let (repo, _) = alpha_and_beta_on_origin();
  let archived = format!("{PREFIX}/archived/{}/unrelated", sync_utils::timestamp::utc_today());
  repo.create_branch_at(&archived, &repo.head()).unwrap();
  let git = counting();
  let events = limited_sync_events(&git, &repo).await;
  assert!(!events.iter().any(|event| matches!(event, SyncEvent::BranchIntegrationDetected { .. })));
  assert_processes(&git, &with_added_processes(FIRST_SYNC, &[("log", 1)]));
  let progress = TestReporter::new();
  sync_branches(repo.git_executor(), &path(&repo), PREFIX, progress.clone(), SyncOptions::default())
    .await
    .unwrap();
  assert!(
    progress
      .get_events()
      .iter()
      .any(|event| matches!(event, SyncEvent::BranchIntegrationDetected { info } if info.name == archived))
  );
}

/// The limited check keeps required archives and their numeric name suffixes.
#[tokio::test]
async fn the_sync_before_a_command_still_checks_archives_needed_for_landing() {
  let (repo, _) = alpha_and_beta_on_origin();
  let prefix = format!("{PREFIX}/archived/{}/", sync_utils::timestamp::utc_today());
  let unrelated = format!("{prefix}unrelated");
  let required = format!("{prefix}required");
  let suffixed = format!("{prefix}required-10");
  repo.create_branch_at(&unrelated, "HEAD^").unwrap();
  repo.create_branch_at(&required, "HEAD^").unwrap();
  repo.create_branch_at(&suffixed, &repo.head()).unwrap();
  need_core(repo.git_executor(), &path(&repo), "alpha", &["required"], &RewriteOptions::default()).unwrap();
  let git = counting();
  let events = limited_sync_events(&git, &repo).await;
  let detected: Vec<String> = events
    .into_iter()
    .filter_map(|event| match event {
      SyncEvent::BranchIntegrationDetected { info } => Some(info.name),
      _ => None,
    })
    .collect();
  assert!(detected.contains(&required));
  assert!(detected.contains(&suffixed));
  assert!(!detected.contains(&unrelated));
  assert_eq!(git.process_stats().unwrap().by_command()["rev-list"].count, 2);
}
