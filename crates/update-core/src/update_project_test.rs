#[cfg(unix)]
use crate::resolve_session::{SessionOutcome, SessionView};
#[cfg(unix)]
use crate::update_project::{BdUpdate, update_and_resolve};
use crate::update_project::{
  FetchFailed, UndoneUpdate, UpdateOptions, UpdatePhase, UpdateProgress, UpdateProjectParams, UpdateUndoToken, preview_update, undo_update_core, update_project_core,
  update_project_with,
};
use domain_types::SyncEvent;
use domain_types::error::ErrorCode;
use domain_types::landing::BindingKind;
use domain_types::pull_request::{KnownMergedPullRequests, MergedPullRequest};
use domain_types::update_project::{FirstConflict, KeptLostBinding, UpdateCommit, UpdateKind, UpdateLostBinding, UpdateProjectResult, UpdateState};
use git_executor::git_command_executor::GitCommandExecutor;
use git_ops::lease_slot::STATE_DIR;
use git_ops::rewrite_guard::HeadMoved;
use git_ops::update_branch::{
  BranchSwitched, CheckPurpose, HeadAttached, LandedLookup, NotAnUpdate, PENDING_UPDATE_PREFIX, UndoCheck, UpdatePlan, UpstreamRef, apply_update, apply_update_undo, blocked_state,
  check_update, check_update_undo,
};
use git_ops::update_branch::{GuardRefusal, UndoBlocked};
use git_ops::word_resolve::ResolveMode;
use history_rewrite::commit_grouper::GroupingInputs;
#[cfg(unix)]
use history_rewrite::regroup::{RegroupOptions, rename_branch_core};
use history_rewrite::repository_lock::{LockWait, RepositoryLocked, lock_repository_as_another_process};
use object_cache::cache::ObjectCache;
use pretty_assertions::assert_eq;
use std::cell::RefCell;
use std::fmt::Write;
use std::fs;
use std::time::Duration;
use sync_core::baseline::{CheckInputs, check_baseline_update, check_baseline_update_with, previous_tip_of_forced_update};
use sync_core::lease_state::LeaseGuard;
use sync_core::sync::{SyncOptions, sync_branches};
use test_log::test;
use test_utils::git_test_utils::{LAUNCH_KT, LAUNCH_START, TestRepo, append_config, launch_without_old_path};
use test_utils::history::{HistoryCommit, one_file_each};
use test_utils::repo_template::templates;
use test_utils::sync_fixtures::TestReporter;
use trial_check::lost_bindings::find_lost_bindings;

/// An upstream repository with `shared.txt` and `other.txt`, and a clone of it whose `master` tracks `origin/master`
pub(crate) struct Setup {
  pub(crate) upstream: TestRepo,
  pub(crate) clone: TestRepo,
}

const SHARED: &str = "one\ntwo\nthree\n";

pub(crate) fn setup() -> Setup {
  let (upstream, clone) = TestRepo::upstream_and_clone(&[("shared.txt", SHARED), ("other.txt", "other\n")]);
  Setup { upstream, clone }
}

pub(crate) fn path(repo: &TestRepo) -> &str {
  repo.path().to_str().unwrap()
}

pub(crate) fn git(repo: &TestRepo, args: &[&str]) -> String {
  repo.git_executor().execute_command(args, path(repo)).unwrap()
}

/// The params of an update of `repo` with its fetch, as the app's without the merged pull requests of a session
fn update_params(repo: &TestRepo) -> UpdateProjectParams {
  UpdateProjectParams {
    repository_path: path(repo).to_string(),
    fetch: true,
    lease: LeaseGuard::any(),
    keep: Vec::new(),
    pull_requests: None,
  }
}

pub(crate) fn update(repo: &TestRepo) -> anyhow::Result<UpdateProjectResult> {
  update_project_core(repo.git_executor(), &update_params(repo), &|_| {}, LockWait::default())
}

/// `update`, with everything it reported while it ran
fn update_reporting_progress(repo: &TestRepo) -> (anyhow::Result<UpdateProjectResult>, Vec<UpdateProgress>) {
  let progress = RefCell::new(Vec::new());
  let result = update_project_core(repo.git_executor(), &update_params(repo), &|it| progress.borrow_mut().push(it), LockWait::default());
  (result, progress.into_inner())
}

fn read(repo: &TestRepo, file: &str) -> String {
  fs::read_to_string(repo.path().join(file)).unwrap()
}

fn write(repo: &TestRepo, file: &str, content: &str) {
  fs::write(repo.path().join(file), content).unwrap();
}

/// `git status --porcelain` with untracked files
fn status(repo: &TestRepo) -> String {
  let output = repo.git_executor().cmd(&["status", "--porcelain", "--untracked-files=all"], path(repo)).bytes().unwrap();
  String::from_utf8_lossy(&output).trim_end().to_string()
}

pub(crate) const ORIGIN_MASTER: UpstreamRef<'static> = UpstreamRef {
  tracking_ref: "refs/remotes/origin/master",
  name: "origin/master",
  previous: None,
  local: false,
};

/// A local commit and a fetched upstream commit on another file: a clean rebase
fn fetched_rebase() -> Setup {
  let setup = setup();
  setup.clone.create_commit("(auth) Add login", "login.txt", "login\n");
  setup.upstream.create_commit("Upstream change", "shared.txt", "one\nTWO\nthree\n");
  git(&setup.clone, &["fetch", "origin"]);
  setup
}

/// `fetched_rebase`, its HEAD, and the check of its clean rebase, ready to apply
fn checked_rebase() -> (Setup, String, UpdatePlan) {
  let setup = fetched_rebase();
  let head = setup.clone.head();
  let plan = check_update(
    setup.clone.git_executor(),
    path(&setup.clone),
    ORIGIN_MASTER,
    CheckPurpose::Apply,
    LandedLookup::Off,
    ResolveMode::Off,
  )
  .unwrap();
  assert_eq!(plan.check.state, UpdateState::Clean { kind: UpdateKind::Rebase });
  (setup, head, plan)
}

fn reflog(repo: &TestRepo) -> String {
  git(repo, &["reflog", "--format=%gs", "refs/heads/master"])
}

#[test]
fn fast_forward_updates_the_working_tree() {
  let Setup { upstream, clone } = setup();
  let [upstream_head, _] = upstream.commits_on(
    "refs/heads/master",
    &one_file_each([("Upstream change", "shared.txt", "one\nTWO\nthree\n"), ("Add new", "new.txt", "new\n")]),
  );

  let (result, progress) = update_reporting_progress(&clone);
  let mut phases: Vec<UpdatePhase> = progress.iter().map(|it| it.phase).collect();
  phases.dedup();
  assert_eq!(phases, vec![UpdatePhase::Fetching, UpdatePhase::Checking, UpdatePhase::Updating]);
  let result = result.unwrap();
  assert_eq!(result.check.state, UpdateState::Clean { kind: UpdateKind::FastForward });
  let applied = result.applied.unwrap();
  assert_eq!(applied.kind, UpdateKind::FastForward);
  assert_eq!(clone.head(), upstream.head());
  assert_eq!(applied.new_head, upstream.head());
  assert_eq!(git(&clone, &["rev-parse", "HEAD~1"]), upstream_head);
  assert_eq!(read(&clone, "shared.txt"), "one\nTWO\nthree\n");
  assert_eq!(read(&clone, "new.txt"), "new\n");
  assert_eq!(status(&clone), "");
  assert!(result.check.fetched_at.is_some());
  assert!(reflog(&clone).starts_with("branch-deck: update project\n"), "{}", reflog(&clone));
}

#[test]
fn rebase_keeps_the_author_and_makes_the_current_user_the_committer() {
  let Setup { upstream, clone } = setup();
  // the local commits of the user as `Local Author`, who then names themselves `Updater`
  let author = "Local Author <test@example.com>";
  clone.commits_on(
    "refs/heads/master",
    &[
      HistoryCommit::new("(auth) Add login", &[("login.txt", "login\n")]).by(author),
      HistoryCommit::new("(auth) Add logout", &[("logout.txt", "logout\n")]).by(author),
    ],
  );
  let upstream_head = upstream.create_commit("Upstream change", "shared.txt", "one\nTWO\nthree\n");
  append_config(clone.path(), &[("user.name", "Updater")]);

  let result = update(&clone).unwrap();
  assert_eq!(result.check.state, UpdateState::Clean { kind: UpdateKind::Rebase });
  let applied = result.applied.unwrap();
  assert_eq!((applied.replayed, applied.dropped_already_upstream), (2, 0));
  assert_eq!(git(&clone, &["rev-parse", "HEAD~2"]), upstream_head);
  assert_eq!(
    git(&clone, &["log", "--format=%s|%an|%cn", "-2"]),
    "(auth) Add logout|Local Author|Updater\n(auth) Add login|Local Author|Updater"
  );
  assert_eq!(read(&clone, "shared.txt"), "one\nTWO\nthree\n");
  assert_eq!(read(&clone, "login.txt"), "login\n");
  assert_eq!(status(&clone), "");
}

#[test]
fn dirty_and_staged_files_on_untouched_paths_survive_byte_identical() {
  let Setup { upstream, clone } = setup();
  clone.create_commit("(auth) Add login", "login.txt", "login\n");
  upstream.create_commit("Upstream change", "shared.txt", "one\nTWO\nthree\n");
  write(&clone, "other.txt", "dirty other\r\nno newline");
  write(&clone, "login.txt", "staged login\n");
  git(&clone, &["add", "login.txt"]);
  write(&clone, "login.txt", "staged login\nand unstaged on top\n");
  write(&clone, "untracked.txt", "untracked\n");
  let staged_blob = git(&clone, &["rev-parse", ":login.txt"]);

  let result = update(&clone).unwrap();
  assert_eq!(result.check.state, UpdateState::Clean { kind: UpdateKind::Rebase });
  assert_eq!(read(&clone, "shared.txt"), "one\nTWO\nthree\n");
  assert_eq!(read(&clone, "other.txt"), "dirty other\r\nno newline");
  assert_eq!(read(&clone, "login.txt"), "staged login\nand unstaged on top\n");
  assert_eq!(read(&clone, "untracked.txt"), "untracked\n");
  assert_eq!(git(&clone, &["rev-parse", ":login.txt"]), staged_blob, "the staged version is kept");
  assert_eq!(status(&clone), "MM login.txt\n M other.txt\n?? untracked.txt");
}

#[test]
fn dirty_touched_path_blocks_and_changes_nothing() {
  let Setup { upstream, clone } = setup();
  clone.create_commit("(auth) Add login", "login.txt", "login\n");
  upstream.create_commit("Upstream change", "shared.txt", "one\nTWO\nthree\n");
  write(&clone, "shared.txt", "one\ntwo\nthree\nlocal\n");
  let head = clone.head();
  let reflog_before = reflog(&clone);

  let result = update(&clone).unwrap();
  assert_eq!(result.check.state, blocked_state(vec!["shared.txt".to_string()]));
  assert!(result.applied.is_none());
  assert_eq!(clone.head(), head);
  assert_eq!(read(&clone, "shared.txt"), "one\ntwo\nthree\nlocal\n");
  assert_eq!(reflog(&clone), reflog_before);
  // the fetch did happen: the tracking ref is at the upstream
  assert_eq!(git(&clone, &["rev-parse", "origin/master"]), upstream.head());
}

#[test]
fn staged_touched_path_blocks() {
  let Setup { upstream, clone } = setup();
  upstream.create_commit("Upstream change", "shared.txt", "one\nTWO\nthree\n");
  write(&clone, "shared.txt", "staged\n");
  git(&clone, &["add", "shared.txt"]);
  write(&clone, "shared.txt", SHARED);
  let head = clone.head();

  let result = update(&clone).unwrap();
  assert_eq!(result.check.state, blocked_state(vec!["shared.txt".to_string()]));
  assert_eq!(clone.head(), head);
  assert_eq!(git(&clone, &["show", ":shared.txt"]), "staged");
}

#[test]
fn untracked_file_that_upstream_adds_blocks() {
  let Setup { upstream, clone } = setup();
  upstream.create_commit("Add config", "dir/config.txt", "upstream\n");
  fs::create_dir_all(clone.path().join("dir")).unwrap();
  write(&clone, "dir/config.txt", "mine\n");
  let head = clone.head();

  let result = update(&clone).unwrap();
  assert_eq!(result.check.state, blocked_state(vec!["dir/config.txt".to_string()]));
  assert_eq!(clone.head(), head);
  assert_eq!(read(&clone, "dir/config.txt"), "mine\n");
}

#[test]
fn ignored_file_that_upstream_adds_blocks() {
  let Setup { upstream, clone } = setup();
  upstream.create_commit("Add build output", "build.out", "upstream\n");
  write(&clone, ".git/info/exclude", "build.out\n");
  write(&clone, "build.out", "mine\n");
  let head = clone.head();

  let result = update(&clone).unwrap();
  // git would overwrite an ignored file silently
  assert_eq!(result.check.state, blocked_state(vec!["build.out".to_string()]));
  assert_eq!(clone.head(), head);
  assert_eq!(read(&clone, "build.out"), "mine\n");
}

#[test]
fn touched_only_file_passes_thanks_to_the_refresh() {
  let Setup { upstream, clone } = setup();
  upstream.create_commit("Upstream change", "shared.txt", "one\nTWO\nthree\n");
  // same content, new stat data: the index entry is stale until refreshed
  let file = fs::File::options().write(true).open(clone.path().join("shared.txt")).unwrap();
  file.set_modified(std::time::SystemTime::now() + Duration::from_secs(5)).unwrap();
  drop(file);

  let result = update(&clone).unwrap();
  assert_eq!(result.check.state, UpdateState::Clean { kind: UpdateKind::FastForward });
  // no refresh follows `read-tree -m -u`: it records the stat data of the files it writes (before `status`, which
  // refreshes them itself)
  assert_eq!(git(&clone, &["diff-files", "--name-only"]), "");
  assert_eq!(read(&clone, "shared.txt"), "one\nTWO\nthree\n");
  assert_eq!(status(&clone), "");
}

/// The incident of robot 1137287182: the clean replay of a local commit that drops a private property and an import with
/// their last use, onto an upstream that uses both again in another hunk, would not compile. The update answers a
/// conflict that names the commit, its file with the upstream commit that changes it, and each lost binding with its use
/// after the replay; nothing moves and no ref is written
#[test]
fn a_clean_replay_that_loses_bindings_is_a_conflict_that_moves_nothing() {
  let (_upstream, clone) = TestRepo::upstream_and_clone_losing_bindings(false);
  let head = clone.head();
  let result = update(&clone).unwrap();
  let UpdateState::Conflict { first_conflict } = &result.check.state else {
    panic!("not a conflict: {result:?}");
  };
  assert_eq!(
    (first_conflict.commit.id.as_str(), first_conflict.commit.subject.as_str(), first_conflict.files.as_slice()),
    (head.as_str(), "(launch) Drop the old path", ["src/Launch.kt".to_string()].as_slice())
  );
  assert_eq!(
    first_conflict.upstream_commits.iter().map(|commit| commit.subject.as_str()).collect::<Vec<_>>(),
    ["Start with the backend"]
  );
  assert_eq!(
    first_conflict.lost_bindings,
    vec![
      UpdateLostBinding {
        file: "src/Launch.kt".to_string(),
        name: "backend".to_string(),
        binding: BindingKind::Declaration,
        use_line: 11,
        binding_line: 8,
      },
      UpdateLostBinding {
        file: "src/Launch.kt".to_string(),
        name: "rethrow".to_string(),
        binding: BindingKind::Import,
        use_line: 12,
        binding_line: 4,
      },
    ]
  );
  assert!(result.applied.is_none());
  assert_eq!(clone.head(), head);
  assert_eq!(read(&clone, "src/Launch.kt"), launch_without_old_path());
  assert_eq!(status(&clone), "");
  assert_eq!(git(&clone, &["for-each-ref", "refs/branch-deck/"]), "", "the check writes no ref");
}

/// Update Project of `repo` keeping the names `keep` unbound (Update Anyway), with its fetch
fn update_keeping(repo: &TestRepo, keep: &[(&str, &str)]) -> UpdateProjectResult {
  update_project_core(
    repo.git_executor(),
    &UpdateProjectParams {
      repository_path: path(repo).to_string(),
      fetch: true,
      lease: LeaseGuard::any(),
      keep: keep
        .iter()
        .map(|(file, name)| KeptLostBinding {
          file: (*file).to_string(),
          name: (*name).to_string(),
        })
        .collect(),
      pull_requests: None,
    },
    &|_| {},
    LockWait::default(),
  )
  .unwrap()
}

/// Update Anyway keeps the lost bindings of the dialog unbound on the user's word: the update applies and names them; a
/// lost binding of another name still refuses it, and nothing moves
#[test]
fn update_anyway_applies_and_names_the_bindings_it_kept() {
  let (_upstream, clone) = TestRepo::upstream_and_clone_losing_bindings(false);
  let head = clone.head();
  let refused = update_keeping(&clone, &[("src/Launch.kt", "backend")]);
  let UpdateState::Conflict { first_conflict } = &refused.check.state else {
    panic!("not a conflict: {refused:?}");
  };
  assert_eq!(first_conflict.lost_bindings.iter().map(|lost| lost.name.as_str()).collect::<Vec<_>>(), ["rethrow"]);
  assert_eq!(clone.head(), head);

  let result = update_keeping(&clone, &[("src/Launch.kt", "backend"), ("src/Launch.kt", "rethrow")]);
  assert_eq!(result.check.state, UpdateState::Clean { kind: UpdateKind::Rebase }, "{result:?}");
  assert_eq!(result.applied.as_ref().map(|applied| applied.replayed), Some(1));
  assert_eq!(
    result.kept_lost_bindings.iter().map(|lost| (lost.name.as_str(), lost.use_line)).collect::<Vec<_>>(),
    [("backend", 11), ("rethrow", 12)]
  );
  assert_ne!(clone.head(), head);
  assert_eq!(
    read(&clone, "src/Launch.kt"),
    LAUNCH_KT
      .replace("  fun more() = name\n", &format!("{LAUNCH_START}  fun more() = name\n"))
      .replace("import b.rethrow\n", "")
      .replace("  private val backend: () -> Int,\n", "")
      .replace("  fun old() {\n    backend()\n    rethrow()\n  }\n\n", "")
  );
}

/// The check inside every sync and of `brd update --dry-run` reads the lost bindings too: the header says the conflict
/// the update would answer, never "Rebases cleanly"
#[test]
fn the_check_of_a_sync_finds_the_lost_bindings_of_the_replay() {
  let (_upstream, clone) = TestRepo::upstream_and_clone_losing_bindings(false);
  git(&clone, &["fetch", "origin"]);
  // without the rule (a test of sync-core): the replay is clean
  assert_eq!(preview(&clone), UpdateState::Clean { kind: UpdateKind::Rebase });
  let check = preview_update(clone.git_executor(), path(&clone), "origin/master", None).unwrap().unwrap().check;
  let UpdateState::Conflict { first_conflict } = &check.state else {
    panic!("not a conflict: {check:?}");
  };
  assert_eq!(
    first_conflict.lost_bindings.iter().map(|lost| lost.name.as_str()).collect::<Vec<_>>(),
    ["backend", "rethrow"]
  );
}

/// An upstream of `LAUNCH_KT` with the commit `upstream`, and its clone with the commits `local` (each the whole file)
fn launch_clone(upstream: &str, local: &[&str]) -> Setup {
  let (origin, clone) = TestRepo::upstream_and_clone(&[("src/Launch.kt", LAUNCH_KT)]);
  origin.create_commit("Upstream change", "src/Launch.kt", upstream);
  for (index, content) in local.iter().enumerate() {
    clone.create_commit(&format!("(launch) Change {index}"), "src/Launch.kt", content);
  }
  Setup { upstream: origin, clone }
}

/// A replay that brings no lost binding applies: the upstream changes the file without a use of what the commit
/// removes
#[test]
fn an_upstream_change_without_a_use_of_what_the_commit_removes_applies() {
  let Setup { upstream: _upstream, clone } = launch_clone(&LAUNCH_KT.replace("fun more() = name", "fun more() = name + \"?\""), &[&launch_without_old_path()]);
  let result = update(&clone).unwrap();
  assert_eq!(result.check.state, UpdateState::Clean { kind: UpdateKind::Rebase }, "{result:?}");
  assert!(result.applied.is_some());
}

/// A lost binding the local commit had where it was authored resolves another way there (an extension, a default
/// import): the replay brought nothing, and the update applies
#[test]
fn a_lost_binding_the_commit_had_where_it_was_authored_is_no_finding() {
  let Setup { upstream: _upstream, clone } = launch_clone(
    &LAUNCH_KT.replace("fun more() = name", "fun more() = name + \"?\""),
    &[&LAUNCH_KT.replace("import b.keep\n", "")],
  );
  // the commit loses `keep` where it was authored
  assert_eq!(lost_names(&clone, &clone.head()), ["keep"]);
  let result = update(&clone).unwrap();
  assert_eq!(result.check.state, UpdateState::Clean { kind: UpdateKind::Rebase }, "{result:?}");
}

/// The names the commit `id` of `repo` loses by the rule of one file (`find_lost_bindings`)
fn lost_names(repo: &TestRepo, id: &str) -> Vec<String> {
  find_lost_bindings(repo.git_executor(), path(repo), &ObjectCache::disabled(), &[id.to_string()])
    .unwrap()
    .into_iter()
    .map(|lost| lost.name)
    .collect()
}

/// A later local commit that binds the names again leaves the tip whole: only what the tip lacks fails the build
#[test]
fn a_later_commit_that_binds_the_name_again_leaves_nothing_lost() {
  let upstream = LAUNCH_KT.replace("  fun more() = name\n", &format!("{LAUNCH_START}  fun more() = name\n"));
  let restored = launch_without_old_path()
    .replace("import b.keep\n", "import b.keep\nimport b.rethrow\n")
    .replace("  private val name: String,\n", "  private val name: String,\n  private val backend: () -> Int,\n");
  let Setup { upstream: _upstream, clone } = launch_clone(&upstream, &[&launch_without_old_path(), &restored]);
  let result = update(&clone).unwrap();
  assert_eq!(result.check.state, UpdateState::Clean { kind: UpdateKind::Rebase }, "{result:?}");
  // the copy of the first commit loses both; the second binds them again
  assert_eq!(lost_names(&clone, &git(&clone, &["rev-parse", "HEAD~1"])), ["backend", "rethrow"]);
}

/// The first local commit that conflicts, with the files of its merge onto the commits before it and the upstream
/// commits that change those files; the commit before it replays and is not named
#[test]
fn same_line_conflict_reports_the_first_conflict_and_changes_nothing() {
  let Setup { upstream, clone } = setup();
  let [_, second] = clone.commits_on(
    "refs/heads/master",
    &[
      HistoryCommit::new("(auth) Add login", &[("login.txt", "login\n")]).at(1_700_000_100),
      HistoryCommit::new("(auth) Change two", &[("shared.txt", "one\nlocal two\nthree\n")]).at(1_700_000_200),
    ],
  );
  upstream.create_commit("Upstream other", "other.txt", "upstream other\n");
  // written by Dana Lee, landed a day later by a robot: the committer is another person at another time
  write(&upstream, "shared.txt", "one\nupstream two\nthree\n");
  git(&upstream, &["add", "shared.txt"]);
  upstream
    .git_executor()
    .cmd(&["commit", "-q", "-m", "Upstream change"], path(&upstream))
    .env(&[
      ("GIT_AUTHOR_NAME", "Dana Lee"),
      ("GIT_AUTHOR_DATE", "1700000300 +0000"),
      ("GIT_COMMITTER_NAME", "Patronus"),
      ("GIT_COMMITTER_DATE", "1700090000 +0000"),
    ])
    .text()
    .unwrap();
  let upstream_change = upstream.head();
  let head = clone.head();
  let reflog_before = reflog(&clone);

  let result = update(&clone).unwrap();
  let check = result.check;
  let commit = |id: String, subject: &str, (author, time): (&str, u32), (committer, committer_time): (&str, u32), files: &[&str]| UpdateCommit {
    id,
    subject: subject.to_string(),
    author: author.to_string(),
    time,
    committer: committer.to_string(),
    committer_time,
    files: files.iter().map(ToString::to_string).collect(),
  };
  // the upstream lists only the commits that change the conflicting file
  assert_eq!(
    check.state,
    UpdateState::Conflict {
      first_conflict: FirstConflict {
        commit: commit(second, "(auth) Change two", ("Test User", 1_700_000_200), ("Test User", 1_700_000_200), &["shared.txt"]),
        files: vec!["shared.txt".to_string()],
        file_count: 1,
        upstream_commits: vec![commit(
          upstream_change,
          "Upstream change",
          ("Dana Lee", 1_700_000_300),
          ("Patronus", 1_700_090_000),
          &["shared.txt"]
        )],
        lost_bindings: Vec::new(),
      },
    }
  );
  assert_eq!((check.branch.as_str(), check.upstream.as_str()), ("master", "origin/master"));
  assert_eq!(check.head, head);
  assert_eq!(check.upstream_head, upstream.head());
  assert_eq!(check.base, git(&clone, &["rev-parse", "HEAD~2"]));
  assert!(result.applied.is_none());
  assert_eq!(clone.head(), head);
  assert_eq!(read(&clone, "shared.txt"), "one\nlocal two\nthree\n");
  assert_eq!(reflog(&clone), reflog_before);
  assert_eq!(git(&clone, &["for-each-ref", "refs/branch-deck/"]), "", "the replay writes no ref");
}

#[test]
fn commit_already_upstream_is_dropped_and_reported() {
  let Setup { upstream, clone } = setup();
  clone.commits_on(
    "refs/heads/master",
    &one_file_each([("(auth) Add login", "login.txt", "login\n"), ("(fix) Fix two", "shared.txt", "one\nfixed two\nthree\n")]),
  );
  // the fix was applied upstream, e.g. merged from a pull request
  upstream.create_commit("Fix two (#12)", "shared.txt", "one\nfixed two\nthree\n");

  let applied = update(&clone).unwrap().applied.unwrap();
  assert_eq!((applied.replayed, applied.dropped_already_upstream), (1, 1));
  assert_eq!(git(&clone, &["log", "--format=%s", "-2"]), "(auth) Add login\nFix two (#12)");
  assert_eq!(status(&clone), "");
}

/// The clone takes an upstream commit and adds a local one; then the upstream drops its commit and changes the same line
/// differently, without the clone fetching it
fn force_push_after_a_local_commit(upstream: &TestRepo, clone: &TestRepo) {
  upstream.create_commit("Upstream change", "shared.txt", "one\nTWO\nthree\n");
  git(clone, &["fetch", "origin"]);
  git(clone, &["merge", "--ff-only", "origin/master"]);
  clone.create_commit("(auth) Add login", "login.txt", "login\n");
  upstream.reset_hard("HEAD~1").unwrap();
  upstream.create_commit("Rewritten change", "shared.txt", "one\nRewritten\nthree\n");
}

#[test]
fn upstream_force_push_does_not_replay_the_removed_commits() {
  let Setup { upstream, clone } = setup();
  force_push_after_a_local_commit(&upstream, &clone);

  let result = update(&clone).unwrap();
  assert_eq!(result.check.state, UpdateState::Clean { kind: UpdateKind::Rebase });
  assert_eq!(git(&clone, &["log", "--format=%s", "-3"]), "(auth) Add login\nRewritten change\nInitial");
  assert_eq!(read(&clone, "shared.txt"), "one\nRewritten\nthree\n");
}

#[test]
fn check_after_a_forced_fetch_elsewhere_uses_the_fork_point() {
  let Setup { upstream, clone } = setup();
  force_push_after_a_local_commit(&upstream, &clone);
  // a fetch in a terminal: the previous tip is only in the reflog of the tracking ref
  git(&clone, &["fetch", "origin"]);

  let check = check_baseline_update(clone.git_executor(), path(&clone), "origin/master").unwrap().unwrap().check;
  assert_eq!(check.state, UpdateState::Clean { kind: UpdateKind::Rebase });
  assert!(check.fetched_at.is_some(), "the terminal fetch wrote FETCH_HEAD");
}

#[test]
fn merges_in_the_local_commits_are_refused() {
  let Setup { upstream, clone } = setup();
  clone.checkout_new_branch("side").unwrap();
  clone.create_commit("Side", "side.txt", "side\n");
  clone.checkout("master").unwrap();
  clone.create_commit("Main", "main.txt", "main\n");
  clone.merge_no_ff("side", "Merge side").unwrap();
  upstream.create_commit("Upstream change", "shared.txt", "one\nTWO\nthree\n");
  let head = clone.head();

  let error = update(&clone).unwrap_err();
  assert!(format!("{error:#}").contains("merge commit"), "{error:#}");
  assert_eq!(clone.head(), head);
}

#[test]
fn up_to_date_writes_no_reflog_entry() {
  let Setup { upstream: _upstream, clone } = setup();
  clone.create_commit("(auth) Add login", "login.txt", "login\n");
  let reflog_before = reflog(&clone);

  let result = update(&clone).unwrap();
  assert_eq!(result.check.state, UpdateState::UpToDate);
  assert!(result.applied.is_none());
  assert_eq!(reflog(&clone), reflog_before);
}

#[test]
fn rolls_back_when_a_file_changes_between_the_check_and_the_update() {
  let (Setup { upstream: _upstream, clone }, head, plan) = checked_rebase();
  write(&clone, "shared.txt", "edited meanwhile\n");

  let error = apply_update(clone.git_executor(), path(&clone), &plan).unwrap_err();
  assert!(format!("{error:#}").starts_with("Files changed during the update; nothing was changed"), "{error:#}");
  assert_eq!(clone.head(), head);
  assert_eq!(read(&clone, "shared.txt"), "edited meanwhile\n");
  assert_eq!(read(&clone, "login.txt"), "login\n");
  let reflog = reflog(&clone);
  assert!(reflog.starts_with("branch-deck: update project rolled back\nbranch-deck: update project\n"), "{reflog}");
}

#[test]
fn preview_check_cannot_be_applied() {
  let Setup { upstream: _upstream, clone } = fetched_rebase();
  let upstream_ref = ORIGIN_MASTER;

  let plan = check_update(clone.git_executor(), path(&clone), upstream_ref, CheckPurpose::Preview, LandedLookup::Off, ResolveMode::Off).unwrap();
  assert_eq!(plan.check.state, UpdateState::Clean { kind: UpdateKind::Rebase });
  apply_update(clone.git_executor(), path(&clone), &plan).unwrap_err();
  // the same state writes the same commits: no new objects on every sync
  let objects = git(&clone, &["count-objects"]);
  check_update(clone.git_executor(), path(&clone), upstream_ref, CheckPurpose::Preview, LandedLookup::Off, ResolveMode::Off).unwrap();
  assert_eq!(git(&clone, &["count-objects"]), objects);
}

#[test]
fn local_baseline_has_nothing_to_update() {
  let repo = TestRepo::new();
  repo.create_commit("Initial", "README.md", "readme");
  assert!(check_baseline_update(repo.git_executor(), path(&repo), "master").unwrap().is_none());
  let error = update(&repo).unwrap_err();
  assert!(format!("{error:#}").contains("local branch"), "{error:#}");
}

#[test]
fn check_refuses_while_a_rebase_is_in_progress() {
  let Setup { upstream: _upstream, clone } = setup();
  fs::create_dir_all(clone.path().join(".git/rebase-merge")).unwrap();
  let error = check_baseline_update(clone.git_executor(), path(&clone), "origin/master").unwrap_err();
  assert!(format!("{error:#}").contains("rebase"), "{error:#}");
}

#[test]
fn parses_the_forced_update_line_of_fetch() {
  let tracking = "refs/remotes/origin/master";
  let old = "20fc9136fedad65e0043914e762d3c5d42c22a4f";
  let new = "7a6f8932dbf91ca1470d2610fecd8de9794ac1de";
  assert_eq!(previous_tip_of_forced_update(&format!("+ {old} {new} {tracking}"), tracking), Some(old.to_string()));
  // a fast-forward needs no exclusion, a new ref has no previous tip, an up-to-date ref prints nothing
  assert_eq!(previous_tip_of_forced_update(&format!("  {old} {new} {tracking}"), tracking), None);
  assert_eq!(previous_tip_of_forced_update(&format!("* {} {new} {tracking}", "0".repeat(40)), tracking), None);
  assert_eq!(previous_tip_of_forced_update("", tracking), None);
  assert_eq!(previous_tip_of_forced_update(&format!("+ {old} {new} refs/remotes/origin/other"), tracking), None);
}

#[tokio::test(flavor = "multi_thread")]
async fn sync_reports_the_baseline_status() -> anyhow::Result<()> {
  let Setup { upstream, clone } = setup();
  clone.create_commit("(auth) Add login", "login.txt", "login\n");
  upstream.create_commit("Upstream change", "shared.txt", "one\nupstream two\nthree\n");
  git(&clone, &["fetch", "origin"]);
  clone.create_commit("(auth) Change two", "shared.txt", "one\nlocal two\nthree\n");

  let progress = TestReporter::new();
  sync_branches(clone.git_executor(), path(&clone), "test", progress.clone(), SyncOptions::default()).await?;
  let events = progress.get_events();
  // the check runs beside the sync: one event, at any point of the stream
  let statuses: Vec<&SyncEvent> = events.iter().filter(|e| matches!(e, SyncEvent::BaselineStatus { .. })).collect();
  assert_eq!(statuses.len(), 1);
  let SyncEvent::BaselineStatus {
    baseline_branch,
    update,
    check_error,
    ..
  } = statuses[0]
  else {
    unreachable!()
  };
  assert_eq!(baseline_branch, "origin/master");
  assert_eq!(check_error, &None);
  let state = &update.as_ref().unwrap().state;
  assert!(
    matches!(state, UpdateState::Conflict { first_conflict } if first_conflict.files == ["shared.txt"]),
    "{state:?}"
  );
  Ok(())
}

/// A virtual branch checked out by hand (`git switch test/virtual/auth`): Update Project refuses it before the fetch,
/// typed, and moves nothing, neither the branch nor the tracking ref of the baseline
#[test]
fn an_update_of_a_branch_under_the_prefix_is_refused_before_the_fetch() {
  let Setup { upstream, clone } = setup();
  append_config(clone.path(), &[("branchdeck.branchPrefix", "test")]);
  let tip = clone.create_commit("(auth) Add login", "login.txt", "login\n");
  git(&clone, &["branch", "test/virtual/auth", &tip]);
  git(&clone, &["symbolic-ref", "HEAD", "refs/heads/test/virtual/auth"]);
  let tracking = git(&clone, &["rev-parse", "refs/remotes/origin/master"]);
  upstream.create_commit("Upstream change", "shared.txt", "one\nTWO\nthree\n");

  let error = update(&clone).unwrap_err();
  assert_eq!(
    error.downcast_ref::<GuardRefusal>(),
    Some(&GuardRefusal::ManagedBranch("test/virtual/auth".to_string())),
    "{error:#}"
  );
  assert_eq!(error.downcast_ref::<GuardRefusal>().map(GuardRefusal::code), Some(ErrorCode::ManagedBranch));
  assert_eq!(git(&clone, &["rev-parse", "refs/heads/test/virtual/auth"]).trim(), tip);
  assert_eq!(git(&clone, &["symbolic-ref", "HEAD"]).trim(), "refs/heads/test/virtual/auth");
  assert_eq!(git(&clone, &["rev-parse", "refs/remotes/origin/master"]), tracking, "nothing fetched");
}

#[tokio::test(flavor = "multi_thread")]
async fn sync_on_a_detached_head_is_deferred_before_the_update_check() -> anyhow::Result<()> {
  let Setup { upstream: _upstream, clone } = setup();
  clone.create_commit("(auth) Add login", "login.txt", "login\n");
  git(&clone, &["checkout", "--detach", "HEAD"]);

  // the check of an update would fail on it ("detached"); the sync doesn't get that far, and reports nothing
  let progress = TestReporter::new();
  let error = sync_branches(clone.git_executor(), path(&clone), "test", progress.clone(), SyncOptions::default())
    .await
    .unwrap_err();
  assert_eq!(error.downcast_ref::<sync_core::sync::SyncDeferred>(), Some(&sync_core::sync::SyncDeferred::DetachedHead));
  assert!(progress.get_events().is_empty());
  Ok(())
}

/// An E2E template of an update, built in a directory of its own, and the state its check of the baseline answers:
/// the directory, the path of the repository and the state. Each template is a test of its own, as they share nothing
fn e2e_template(name: &str, template: templates::UpdateTemplate) -> (tempfile::TempDir, String, UpdateState) {
  let dir = tempfile::tempdir().unwrap();
  let repo = dir.path().join(name);
  template.build(&repo).unwrap();
  let repo = repo.to_str().unwrap().to_string();
  let state = check_baseline_update(&GitCommandExecutor::new(), &repo, "origin/master").unwrap().unwrap().check.state;
  (dir, repo, state)
}

/// The update of an E2E template with a fetch, as the dialog applies it
fn update_e2e_template(repo: String) -> UpdateProjectResult {
  update_project_core(
    &GitCommandExecutor::new(),
    &UpdateProjectParams {
      repository_path: repo,
      fetch: true,
      lease: LeaseGuard::any(),
      keep: Vec::new(),
      pull_requests: None,
    },
    &|_| {},
    LockWait::default(),
  )
  .unwrap()
}

#[test]
fn the_e2e_template_behind_upstream_updates_clean_and_keeps_its_dirty_file() {
  let (_dir, repo, state) = e2e_template("behind_upstream", templates::behind_upstream());
  assert_eq!(state, UpdateState::Clean { kind: UpdateKind::Rebase });
  let result = update_e2e_template(repo.clone());
  assert_eq!(result.applied.unwrap().replayed, 1);
  assert_eq!(fs::read_to_string(format!("{repo}/src/config.txt")).unwrap(), "debug=true\n", "the dirty file is kept");
}

#[test]
fn the_e2e_template_update_conflict_names_its_file_and_when_its_upstream_commit_was_written_and_landed() {
  let (_dir, _, state) = e2e_template("update_conflict", templates::update_conflict());
  // the dialog shows when the upstream commit was written and, more than an hour later, when it landed
  assert!(
    matches!(&state, UpdateState::Conflict { first_conflict: FirstConflict { files, file_count: 1, upstream_commits, .. } }
      if files == &["src/app.txt"] && upstream_commits.len() == 1
        && upstream_commits[0].committer_time > upstream_commits[0].time + 3600),
    "{state:?}"
  );
}

#[test]
fn the_e2e_template_update_conflict_wide_lists_50_of_its_60_files_and_its_7_upstream_commits() {
  let (_dir, _, state) = e2e_template("update_conflict_wide", templates::update_conflict_wide());
  // the dialog lists the first 50 files and the newest 5 of the 7 upstream commits of each
  assert!(
    matches!(&state, UpdateState::Conflict { first_conflict: FirstConflict { files, file_count: 60, upstream_commits, .. } }
      if files.len() == 50 && files[0] == "src/wide/file00.txt" && upstream_commits.len() == 7),
    "{state:?}"
  );
}

#[test]
fn the_e2e_template_landed_upstream_updates_clean_and_names_the_branches_that_landed() {
  let (_dir, repo, state) = e2e_template("landed_upstream", templates::landed_upstream());
  assert_eq!(state, UpdateState::Clean { kind: UpdateKind::Rebase });
  let landing = check_baseline_update(&GitCommandExecutor::new(), &repo, "origin/master").unwrap().unwrap().landing;
  let landing: Vec<(Option<&str>, usize, u32)> = landing.iter().map(|b| (b.name.as_deref(), b.commits.len(), b.remaining)).collect();
  assert_eq!(landing, vec![(Some("feature-auth"), 1, 0), (Some("search"), 1, 1)]);
}

/// The squash of a pull request under a noreply address conflicts without the merged pull request, and lands as its
/// merge commit with it: the two commits of `debug` the virtual branch pushed, not `feature-auth`
#[test]
fn the_e2e_template_squashed_on_github_conflicts_without_its_merged_pull_request_and_lands_with_it() {
  let (_dir, repo, state) = e2e_template("squashed_on_github", templates::squashed_on_github());
  assert!(matches!(&state, UpdateState::Conflict { .. }), "{state:?}");
  let git_executor = GitCommandExecutor::new();
  let revision = |rev: &str| git_executor.execute_command(&["rev-parse", rev], &repo).unwrap();
  let merged = KnownMergedPullRequests::new(vec![MergedPullRequest {
    number: 7,
    head_ref_name: "user-name/virtual/debug".to_string(),
    head_ref_oid: revision("origin/user-name/virtual/debug"),
    merge_commit: revision("origin/master"),
    merge_author_email: Some(templates::SQUASHED_ON_GITHUB_AUTHOR.to_string()),
    merged_at: 1704175900,
  }]);
  let grouping = GroupingInputs::default();
  let inputs = CheckInputs {
    grouping: &grouping,
    resolve: ResolveMode::Off,
    lost_bindings: None,
    merged: Some(&merged),
  };
  let preview = check_baseline_update_with(&git_executor, &repo, "origin/master", inputs).unwrap().unwrap();
  assert_eq!(preview.check.state, UpdateState::Clean { kind: UpdateKind::Rebase });
  let landing: Vec<(Option<&str>, usize, u32)> = preview.landing.iter().map(|b| (b.name.as_deref(), b.commits.len(), b.remaining)).collect();
  assert_eq!(landing, vec![(Some("debug"), 2, 0)]);
}

#[test]
fn the_e2e_template_update_blocked_is_blocked_by_its_changed_file() {
  let (_dir, _, state) = e2e_template("update_blocked", templates::update_blocked());
  assert_eq!(state, blocked_state(vec!["src/app.txt".to_string()]));
}

/// The check of a sync with the rule finds the lost bindings, and so does the update, used by the upstream's one commit
/// of the file
#[test]
fn the_e2e_template_update_lost_bindings_finds_them_in_the_check_and_in_the_update() {
  let (_dir, repo, _) = e2e_template("update_lost_bindings", templates::update_lost_bindings());
  let state = preview_update(&GitCommandExecutor::new(), &repo, "origin/master", None).unwrap().unwrap().check.state;
  assert!(
    matches!(&state, UpdateState::Conflict { first_conflict } if first_conflict.lost_bindings.len() == 2),
    "{state:?}"
  );
  let result = update_e2e_template(repo);
  assert!(
    matches!(&result.check.state, UpdateState::Conflict { first_conflict: FirstConflict { files, lost_bindings, upstream_commits, .. } }
      if files == &["src/Launch.kt"] && lost_bindings.len() == 2 && upstream_commits.len() == 1),
    "{result:?}"
  );
}

/// The state of the check inside a sync: the preview, without the network
fn preview(repo: &TestRepo) -> UpdateState {
  check_baseline_update(repo.git_executor(), path(repo), "origin/master").unwrap().unwrap().check.state
}

fn blocked(paths: &[&str]) -> UpdateState {
  blocked_state(paths.iter().map(|path| (*path).to_string()).collect())
}

#[test]
fn preview_blocks_dirty_and_staged_touched_paths_without_touching_the_index() {
  let Setup { upstream: _upstream, clone } = fetched_rebase();
  let index = fs::read(clone.path().join(".git/index")).unwrap();
  assert_eq!(preview(&clone), UpdateState::Clean { kind: UpdateKind::Rebase });

  write(&clone, "shared.txt", "one\ntwo\nthree\nlocal\n");
  assert_eq!(preview(&clone), blocked(&["shared.txt"]));
  write(&clone, "shared.txt", SHARED);
  assert_eq!(preview(&clone), UpdateState::Clean { kind: UpdateKind::Rebase }, "the same content again is clean");
  assert_eq!(fs::read(clone.path().join(".git/index")).unwrap(), index, "the preview never writes the index");

  // staged, with the file as in HEAD
  write(&clone, "shared.txt", "staged\n");
  git(&clone, &["add", "shared.txt"]);
  write(&clone, "shared.txt", SHARED);
  assert_eq!(preview(&clone), blocked(&["shared.txt"]));
  git(&clone, &["reset", "-q", "shared.txt"]);
  assert_eq!(preview(&clone), UpdateState::Clean { kind: UpdateKind::Rebase });
}

#[test]
fn preview_does_not_block_a_touched_only_file() {
  let Setup { upstream: _upstream, clone } = fetched_rebase();
  let file = fs::File::options().write(true).open(clone.path().join("shared.txt")).unwrap();
  file.set_modified(std::time::SystemTime::now() + Duration::from_secs(5)).unwrap();
  drop(file);
  let index = fs::read(clone.path().join(".git/index")).unwrap();
  assert_eq!(git(&clone, &["diff-files", "--name-only"]), "shared.txt", "the index entry is stale");

  assert_eq!(preview(&clone), UpdateState::Clean { kind: UpdateKind::Rebase });
  assert_eq!(fs::read(clone.path().join(".git/index")).unwrap(), index);
}

/// Point `link` of `repo` at `target`, replacing what is there
#[cfg(unix)]
fn symlink(repo: &TestRepo, target: &str) {
  let link = repo.path().join("link");
  let _ = fs::remove_file(&link);
  std::os::unix::fs::symlink(target, link).unwrap();
}

/// A symlink that the update changes blocks only when it points elsewhere locally: its target is compared with the blob
/// of HEAD without a process
#[cfg(unix)]
#[test]
fn preview_compares_a_symlink_by_its_target() {
  let Setup { upstream, clone } = setup();
  symlink(&upstream, "shared.txt");
  upstream.git(&["add", "link"]);
  upstream.git(&["commit", "-q", "-m", "Add link"]);
  git(&clone, &["pull", "-q", "--ff-only"]);
  symlink(&upstream, "other.txt");
  upstream.git(&["commit", "-q", "-am", "Retarget link"]);
  git(&clone, &["fetch", "origin"]);

  let counting = GitCommandExecutor::new().with_process_stats("test");
  let check = check_baseline_update(&counting, path(&clone), "origin/master").unwrap().unwrap();
  assert_eq!(check.check.state, UpdateState::Clean { kind: UpdateKind::FastForward });
  let processes = counting.process_stats().unwrap().by_command();
  assert!(!processes.contains_key("hash-object"), "{processes:?}");

  symlink(&clone, "elsewhere");
  assert_eq!(preview(&clone), blocked(&["link"]));
  symlink(&clone, "shared.txt");
  assert_eq!(preview(&clone), UpdateState::Clean { kind: UpdateKind::FastForward });
}

/// A clone that holds `win.txt` as it was committed, with CRLF, and `lf.txt` with LF, the `attributes` that came after
/// them (none for an empty line), and the fetched upstream commit that changes both
fn crlf_clone(attributes: &str) -> Setup {
  crlf_clone_at("win.txt", attributes)
}

/// `crlf_clone` with the CRLF file at `win`
fn crlf_clone_at(win: &str, attributes: &str) -> Setup {
  let (upstream, clone) = TestRepo::upstream_and_clone(&[(win, "one\r\ntwo\r\n"), ("lf.txt", "one\ntwo\n")]);
  if !attributes.is_empty() {
    upstream.create_commit("Set the line ends of the texts", ".gitattributes", &format!("{attributes}\n"));
    git(&clone, &["pull", "-q", "--ff-only"]);
  }
  upstream.create_commit_with_files("Change the texts upstream", &[(win, "one\r\ntwo\r\nthree\r\n"), ("lf.txt", "one\ntwo\nthree\n")]);
  git(&clone, &["fetch", "-q", "origin"]);
  Setup { upstream, clone }
}

/// `file` of `clone` written as `content`, its modification time older than the racy margin, so the probe of the next
/// preview answers for it
fn write_trusted(clone: &TestRepo, file: &str, content: &str) {
  write(clone, file, content);
  age(&clone.path().join(file));
}

/// The modification time of `file` older than the racy margin
fn age(file: &std::path::Path) {
  let opened = fs::File::options().write(true).open(file).unwrap();
  opened.set_modified(std::time::SystemTime::now() - Duration::from_secs(5)).unwrap();
}

/// The preview of `clone` with `win.txt` written as `content` (`write_trusted`), and a second one, which takes the probe
/// of the first: the state of both, which must agree
fn trusted_previews(clone: &TestRepo, content: &str) -> UpdateState {
  trusted_previews_of(clone, "win.txt", content)
}

/// `trusted_previews` of `file`
fn trusted_previews_of(clone: &TestRepo, file: &str, content: &str) -> UpdateState {
  write_trusted(clone, file, content);
  let first = preview(clone);
  assert_eq!(preview(clone), first, "the probe of a trusted file says what its hash said: {file} {content:?}");
  first
}

/// A file that only the clean filter tells from its blob, a blob committed with CRLF under `text=auto eol=lf`, which git
/// keeps as it is (the safer autocrlf), is no local change: the preview compares its bytes as they are too, and the
/// update applies. A real edit of it still blocks, of another length or of the same one
#[test]
fn preview_does_not_block_a_file_that_differs_from_its_blob_only_by_the_clean_filter() {
  let Setup { upstream: _upstream, clone } = crlf_clone("*.txt text=auto eol=lf");
  assert_eq!(status(&clone), "", "git sees no local change");
  assert_ne!(
    git(&clone, &["hash-object", "win.txt"]),
    git(&clone, &["rev-parse", "HEAD:win.txt"]),
    "the clean filter normalizes the file"
  );
  assert_eq!(preview(&clone), UpdateState::Clean { kind: UpdateKind::FastForward });

  write(&clone, "win.txt", "one\r\ntwo, local\r\n");
  assert_eq!(preview(&clone), blocked(&["win.txt"]));
  write(&clone, "win.txt", "one\r\nTWO\r\n");
  assert_eq!(preview(&clone), blocked(&["win.txt"]), "an edit of the same length");
  write(&clone, "win.txt", "one\r\ntwo\r\n");
  assert_eq!(preview(&clone), UpdateState::Clean { kind: UpdateKind::FastForward }, "the same bytes again");

  // the probe of a file hashed before the racy margin says the same
  assert_eq!(trusted_previews(&clone, "one\r\ntwo\r\n"), UpdateState::Clean { kind: UpdateKind::FastForward });
  assert_eq!(trusted_previews(&clone, "one\r\nTWO\r\n"), blocked(&["win.txt"]));
  assert_eq!(trusted_previews(&clone, "one\r\ntwo\r\n"), UpdateState::Clean { kind: UpdateKind::FastForward });

  let result = update(&clone).unwrap();
  assert_eq!(result.check.state, UpdateState::Clean { kind: UpdateKind::FastForward });
  assert!(result.applied.is_some(), "{result:?}");
  assert_eq!(read(&clone, "win.txt"), "one\r\ntwo\r\nthree\r\n");
  assert_eq!(status(&clone), "");
}

/// Without attributes the bytes are kept too, also when `core.autocrlf` makes the conversion `auto`
#[test]
fn preview_does_not_block_a_crlf_blob_under_core_autocrlf() {
  let Setup { upstream: _upstream, clone } = crlf_clone("");
  git(&clone, &["config", "core.autocrlf", "true"]);
  assert_ne!(git(&clone, &["hash-object", "win.txt"]), git(&clone, &["rev-parse", "HEAD:win.txt"]));
  assert_eq!(preview(&clone), UpdateState::Clean { kind: UpdateKind::FastForward });
}

/// Where git converts the bytes (`text`, `text=input`, an `eol` without `text=auto`, the old `crlf` and `crlf=input`),
/// the same file is a change of git, and the preview blocks as the exact check does; beside `ident`, which the preview
/// does not model, it leans to blocked. The attributes of the working tree, which `hash-object` and `check-attr` read,
/// change from case to case, the file written again each time
#[test]
fn preview_blocks_a_crlf_blob_where_git_converts_it() {
  let Setup { upstream: _upstream, clone } = crlf_clone("");
  for attributes in [
    "*.txt text eol=lf",
    "*.txt text eol=crlf",
    "*.txt text=input",
    "*.txt eol=lf",
    "*.txt crlf",
    "*.txt crlf=input",
    "*.txt text=auto eol=lf ident",
  ] {
    write(&clone, ".gitattributes", &format!("{attributes}\n"));
    assert_eq!(trusted_previews(&clone, "one\r\ntwo\r\n"), blocked(&["win.txt"]), "{attributes}");
  }
  for attributes in ["*.txt text=auto eol=lf", "*.txt -crlf", "*.txt crlf=auto"] {
    write(&clone, ".gitattributes", &format!("{attributes}\n"));
    assert_eq!(
      trusted_previews(&clone, "one\r\ntwo\r\n"),
      UpdateState::Clean { kind: UpdateKind::FastForward },
      "{attributes}"
    );
  }
}

/// A file whose filtered id is its blob, an LF file without attributes or under `-text` and a CRLF one under `-text`, is
/// answered by the probe of a trusted hash as no change
#[test]
fn the_probe_of_a_file_its_filters_keep_answers_no_change() {
  let Setup { upstream: _upstream, clone } = crlf_clone("");
  let clean = UpdateState::Clean { kind: UpdateKind::FastForward };
  assert_eq!(trusted_previews_of(&clone, "lf.txt", "one\ntwo\n"), clean, "no attributes");
  write(&clone, ".gitattributes", "*.txt -text\n");
  assert_eq!(trusted_previews_of(&clone, "lf.txt", "one\ntwo\n"), clean, "-text");
  assert_eq!(trusted_previews(&clone, "one\r\ntwo\r\n"), clean, "-text");
}

/// `-text` written into `file` of `clone`: its CRLF file is no change, in two trusted previews; then `text eol=lf` written
/// there, the CRLF file untouched: the change git sees
fn assert_a_change_of_the_attributes_in(clone: &TestRepo, file: &str) {
  write_trusted(clone, file, "*.txt -text\n");
  assert_eq!(trusted_previews(clone, "one\r\ntwo\r\n"), UpdateState::Clean { kind: UpdateKind::FastForward }, "{file}");
  write_trusted(clone, file, "*.txt text eol=lf\n");
  assert_eq!(preview(clone), blocked(&["win.txt"]), "{file}");
}

/// The probe answers only under the attribute sources it hashed under: a file the filters of `-text` keep, then
/// `text eol=lf` written beside it, without a touch of the file, is the change git sees
#[test]
fn a_change_of_the_attributes_is_seen_without_a_touch_of_the_file() {
  let Setup { upstream: _upstream, clone } = crlf_clone("");
  assert_a_change_of_the_attributes_in(&clone, ".gitattributes");
  fs::create_dir_all(clone.path().join(".git/info")).unwrap();
  write_trusted(&clone, ".gitattributes", "*.txt -text\n");
  assert_eq!(preview(&clone), UpdateState::Clean { kind: UpdateKind::FastForward });
  write_trusted(&clone, ".git/info/attributes", "*.txt text eol=lf\n");
  assert_eq!(preview(&clone), blocked(&["win.txt"]), "info/attributes outranks .gitattributes");
}

/// The `.gitattributes` of the directory of a file is a source of its probe: `text eol=lf` there makes the file a change
/// git sees, in both trusted previews; once deleted, the file is no change again
#[test]
fn the_attributes_of_the_directory_of_a_file_are_a_source_of_its_probe() {
  let Setup { upstream: _upstream, clone } = crlf_clone_at("sub/win.txt", "");
  write_trusted(&clone, "sub/.gitattributes", "*.txt text eol=lf\n");
  assert_eq!(trusted_previews_of(&clone, "sub/win.txt", "one\r\ntwo\r\n"), blocked(&["sub/win.txt"]));
  fs::remove_file(clone.path().join("sub/.gitattributes")).unwrap();
  assert_eq!(preview(&clone), UpdateState::Clean { kind: UpdateKind::FastForward });
}

/// Like git's racy check, attributes rewritten within the racy margin of the hash keep their stamp (the same length,
/// inode and time): the probe does not answer for the file under them, and the next preview sees `text` as git does.
/// Their time is ahead of the clock, so the hash is within its racy margin however long the preview takes
#[test]
fn attributes_changed_within_the_racy_margin_of_the_hash_are_read_again() {
  let Setup { upstream: _upstream, clone } = crlf_clone("");
  write_trusted(&clone, "win.txt", "one\r\ntwo\r\n");
  write(&clone, ".gitattributes", "*.txt -text\n");
  let attributes = clone.path().join(".gitattributes");
  let written = std::time::SystemTime::now() + Duration::from_secs(60);
  fs::File::options().write(true).open(&attributes).unwrap().set_modified(written).unwrap();
  assert_eq!(preview(&clone), UpdateState::Clean { kind: UpdateKind::FastForward });
  write(&clone, ".gitattributes", "*.txt  text\n");
  fs::File::options().write(true).open(&attributes).unwrap().set_modified(written).unwrap();
  assert_eq!(preview(&clone), blocked(&["win.txt"]));
}

/// The global file of attributes, `core.attributesFile` of the config the preview read (here a path from the root of the
/// worktree), is a source of its probe: `text eol=lf` written there, the file untouched, is the change git sees
#[test]
fn a_change_of_the_global_attributes_file_is_seen_without_a_touch_of_the_file() {
  let Setup { upstream: _upstream, clone } = crlf_clone("");
  git(&clone, &["config", "core.attributesFile", ".git/global-attributes"]);
  assert_a_change_of_the_attributes_in(&clone, ".git/global-attributes");
}

/// A global file the preview can't place (`%(prefix)/`, the install of git) leaves the probe nothing to watch: it answers
/// for no file in a later check, so a change of the root `.gitattributes`, the file untouched, is the change git sees
#[test]
fn a_global_attributes_file_the_preview_cannot_place_keeps_no_answer_of_the_probe() {
  let Setup { upstream: _upstream, clone } = crlf_clone("");
  git(&clone, &["config", "core.attributesFile", "%(prefix)/etc/branch-deck-test-attributes"]);
  assert_a_change_of_the_attributes_in(&clone, ".gitattributes");
}

/// The system file of attributes of the git binary (`git var GIT_ATTR_SYSTEM`, here a file of the wrapper, which the
/// real git does not read) is a source of the probe too: the preview under the same sources hashes nothing, and after a
/// change of that file it hashes the file again
#[test]
fn a_change_of_the_system_attributes_file_hashes_the_file_again() {
  let Setup { upstream: _upstream, clone } = crlf_clone("");
  let wrapped = test_utils::wrapped_git::WrappedGit::new("*\" var GIT_ATTR_SYSTEM \"*) echo '{dir}/gitattributes'; exit 0;;");
  let system = wrapped.directory().join("gitattributes");
  fs::write(&system, "# none\n").unwrap();
  age(&system);
  write_trusted(&clone, "win.txt", "one\r\ntwo\r\n");
  write_trusted(&clone, "lf.txt", "one\ntwo\n");
  let hashes = || {
    let git = wrapped.executor().with_process_stats("test");
    let state = check_baseline_update(&git, path(&clone), "origin/master").unwrap().unwrap().check.state;
    let hashes = test_utils::process_budget::processes(&git).into_iter().find(|(command, _)| command == "hash-object");
    (state, hashes.map_or(0, |(_, count)| count))
  };
  let clean = UpdateState::Clean { kind: UpdateKind::FastForward };
  assert_eq!(hashes(), (clean.clone(), 1));
  assert_eq!(hashes(), (clean.clone(), 0), "the probe answers under the same sources");
  fs::write(&system, "# none, changed\n").unwrap();
  age(&system);
  assert_eq!(hashes(), (clean, 1), "a change of the system file");
}

/// A tracked `.gitattributes` deleted only in the working tree: git reads its index blob (`text eol=lf`) and shows the
/// rewritten CRLF file as a change, `hash-object`, which reads no index, none. The preview blocks every file under it,
/// leaning to blocked for `lf.txt`, which git keeps, where the exact check blocks `win.txt`; with the file back, only
/// what git sees
#[test]
fn a_tracked_gitattributes_the_worktree_lacks_blocks_the_files_under_it() {
  let Setup { upstream: _upstream, clone } = crlf_clone("*.txt text eol=lf");
  fs::remove_file(clone.path().join(".gitattributes")).unwrap();
  write_trusted(&clone, "win.txt", "one\r\ntwo\r\n");
  assert_eq!(status(&clone), " D .gitattributes\n M win.txt");
  assert_eq!(
    git(&clone, &["hash-object", "win.txt"]),
    git(&clone, &["rev-parse", "HEAD:win.txt"]),
    "hash-object reads no attributes"
  );
  assert_eq!(preview(&clone), blocked(&["lf.txt", "win.txt"]));
  assert_eq!(update(&clone).unwrap().check.state, blocked(&["win.txt"]));

  git(&clone, &["checkout", "--", ".gitattributes"]);
  assert_eq!(preview(&clone), blocked(&["win.txt"]));
}

#[test]
fn preview_blocks_untracked_and_ignored_files_that_upstream_adds() {
  let Setup { upstream, clone } = setup();
  upstream.create_commit_with_files("Add files", &[("dir/config.txt", "upstream\n"), ("build.out", "upstream\n")]);
  git(&clone, &["fetch", "origin"]);
  fs::create_dir_all(clone.path().join("dir")).unwrap();
  write(&clone, "dir/config.txt", "mine\n");
  write(&clone, ".git/info/exclude", "build.out\n");
  write(&clone, "build.out", "mine\n");
  assert_eq!(preview(&clone), blocked(&["build.out", "dir/config.txt"]));
}

/// The clone fetches the upstream, whose commits are a fast-forward that nothing local is in the way of, and applies it
fn fetch_and_fast_forward(clone: &TestRepo) {
  git(clone, &["fetch", "origin"]);
  assert_eq!(preview(clone), UpdateState::Clean { kind: UpdateKind::FastForward });
  update(clone).unwrap().applied.unwrap();
}

#[test]
fn file_replaced_by_a_directory_upstream_is_not_in_the_way() {
  let Setup { upstream, clone } = setup();
  git(&upstream, &["rm", "-q", "other.txt"]);
  upstream.create_commit("Turn other.txt into a directory", "other.txt/inner.txt", "inner\n");
  fetch_and_fast_forward(&clone);
  assert_eq!(read(&clone, "other.txt/inner.txt"), "inner\n");
}

/// Whether the file system of `dir` ignores the case of a name, as APFS and NTFS do by default
fn ignores_case(dir: &std::path::Path) -> bool {
  let probe = dir.join("case-probe");
  fs::write(&probe, "").unwrap();
  let ignores = dir.join("CASE-PROBE").exists();
  fs::remove_file(probe).unwrap();
  ignores
}

/// One commit of `upstream` that renames `from` to `to`, the blob as it is, through its index alone: its working tree
/// keeps the old name
fn rename_upstream(upstream: &TestRepo, from: &str, to: &str) {
  let blob = git(upstream, &["rev-parse", &format!("HEAD:{from}")]);
  git(upstream, &["rm", "-q", "--cached", from]);
  git(upstream, &["update-index", "--add", "--cacheinfo", &format!("100644,{blob},{to}")]);
  git(upstream, &["commit", "-q", "-m", &format!("Rename {from} to {to}")]);
}

/// The names in the directory `dir` of `repo`, sorted, as the file system keeps them
fn names_in(repo: &TestRepo, dir: &str) -> Vec<String> {
  let mut names: Vec<String> = fs::read_dir(repo.path().join(dir))
    .unwrap()
    .map(|entry| entry.unwrap().file_name().into_string().unwrap())
    .collect();
  names.sort();
  names
}

/// A rename upstream that changes only the case of a name, of a file or of its directory, is not in the way: a file
/// system that ignores the case finds the tracked file at the new name, and the update itself deletes it. The update
/// writes the new names
#[test]
fn a_rename_that_changes_only_the_case_of_a_name_is_not_in_the_way() {
  let (upstream, clone) = TestRepo::upstream_and_clone(&[("dir/Foo.kt", "foo\n"), ("Module/Bar.kt", "bar\n")]);
  rename_upstream(&upstream, "dir/Foo.kt", "dir/foo.kt");
  rename_upstream(&upstream, "Module/Bar.kt", "module/Bar.kt");
  fetch_and_fast_forward(&clone);
  assert_eq!(names_in(&clone, "dir"), ["foo.kt"]);
  let modules: Vec<String> = names_in(&clone, ".").into_iter().filter(|name| name.eq_ignore_ascii_case("module")).collect();
  assert_eq!(modules, ["module"]);
  assert_eq!(read(&clone, "module/Bar.kt"), "bar\n");
  assert_eq!(status(&clone), "");
}

/// A local file at the new name of a rename that changes only the case blocks it: on a file system that ignores the
/// case it is a change of the tracked file, elsewhere an untracked file of its own
#[test]
fn a_local_file_of_the_new_name_is_in_the_way_of_a_case_rename() {
  let (upstream, clone) = TestRepo::upstream_and_clone(&[("dir/Foo.kt", "foo\n")]);
  rename_upstream(&upstream, "dir/Foo.kt", "dir/foo.kt");
  git(&clone, &["fetch", "origin"]);
  write(&clone, "dir/foo.kt", "mine\n");
  let head = clone.head();
  let in_the_way = if ignores_case(clone.path()) { "dir/Foo.kt" } else { "dir/foo.kt" };
  assert_eq!(preview(&clone), blocked(&[in_the_way]));

  let result = update(&clone).unwrap();
  assert_eq!(result.check.state, blocked(&[in_the_way]));
  assert_eq!(clone.head(), head);
  assert_eq!(read(&clone, "dir/foo.kt"), "mine\n");
}

#[test]
fn preview_reuses_the_replay_of_an_unchanged_state() {
  let Setup { upstream, clone } = fetched_rebase();
  let trace_dir = tempfile::tempdir().unwrap();
  let trace = trace_dir.path().join("trace.json");
  let replays = || {
    let replays = fs::read_to_string(&trace)
      .unwrap_or_default()
      .lines()
      .filter(|line| line.contains("\"event\":\"start\"") && line.contains("\"replay\""))
      .count();
    let _ = fs::remove_file(&trace);
    replays
  };
  // the trace of this test's git only: the process environment is shared with the tests that run beside it
  let traced = clone.git_executor().with_env("GIT_TRACE2_EVENT", trace.to_str().unwrap());
  let preview = |repo: &TestRepo| check_baseline_update(&traced, path(repo), "origin/master").unwrap().unwrap().check.state;
  assert_eq!(preview(&clone), UpdateState::Clean { kind: UpdateKind::Rebase });
  assert_eq!(replays(), 1);
  assert_eq!(preview(&clone), UpdateState::Clean { kind: UpdateKind::Rebase });
  assert_eq!(replays(), 0, "the same HEAD and upstream reuse the replay");

  // the local changes are checked every time
  write(&clone, "shared.txt", "local\n");
  assert_eq!(preview(&clone), blocked(&["shared.txt"]));
  assert_eq!(replays(), 0);

  // a fetch replays again
  upstream.create_commit("More upstream", "more.txt", "more\n");
  git(&clone, &["fetch", "origin"]);
  assert_eq!(preview(&clone), blocked(&["shared.txt"]));
  assert_eq!(replays(), 1);
}

#[test]
fn fetch_reports_progress_until_the_last_stage_ends() {
  let Setup { upstream, clone } = setup();
  // more objects than `fetch.unpackLimit`, so the fetch indexes a pack (`Receiving objects`), of noise that doesn't compress
  let mut state = 0x9e37_79b9_7f4a_7c15_u64;
  let mut noise = || {
    let mut content = String::new();
    for _ in 0..4096 {
      state ^= state << 13;
      state ^= state >> 7;
      state ^= state << 17;
      write!(content, "{state:016x}").unwrap();
    }
    content
  };
  let files: Vec<(String, String)> = (0..150).map(|i| (format!("data/{i}.txt"), noise())).collect();
  let files: Vec<(&str, &str)> = files.iter().map(|(name, content)| (name.as_str(), content.as_str())).collect();
  upstream.create_commit_with_files("Add data", &files);

  let (result, progress) = update_reporting_progress(&clone);
  assert_eq!(result.unwrap().check.state, UpdateState::Clean { kind: UpdateKind::FastForward });
  let fetch: Vec<_> = progress.iter().filter_map(|it| it.fetch.as_ref()).collect();
  assert!(progress.iter().all(|it| it.fetch.is_none() || it.phase == UpdatePhase::Fetching));
  assert!(fetch.windows(2).all(|pair| pair[0].percent <= pair[1].percent), "{fetch:?}");
  // without deltas there is no `Resolving deltas` stage: receiving ends the fetch at 95 %
  let last = fetch.last().expect("no fetch progress");
  let last_stage_ended = last.line.starts_with("Receiving objects: 100% ") || last.line.starts_with("Resolving deltas: 100% ");
  assert!(last_stage_ended, "{fetch:?}");
  assert!(last.percent >= 95, "{fetch:?}");
  assert!(last.transferred.as_deref().is_some_and(|it| it.ends_with("MiB")), "{fetch:?}");
}

/// An update of `clone` from a local commit onto an upstream that changes `shared.txt`, adds `new.txt` and deletes
/// `other.txt`; returns its undo token
fn applied_update(setup: &Setup) -> UpdateUndoToken {
  let Setup { upstream, clone } = setup;
  clone.create_commit("(auth) Add login", "login.txt", "login\n");
  upstream.commits_on(
    "refs/heads/master",
    &[
      HistoryCommit::new("Upstream change", &[("shared.txt", "one\nTWO\nthree\n")]),
      HistoryCommit::new("Add new", &[("new.txt", "new\n")]),
      HistoryCommit::new("Remove other", &[]).deleting(&["other.txt"]),
    ],
  );
  let result = update(clone).unwrap();
  UpdateUndoToken {
    previous_head: result.check.head,
    new_head: result.applied.unwrap().new_head,
  }
}

fn undo(repo: &TestRepo, token: &UpdateUndoToken) -> anyhow::Result<UndoneUpdate> {
  undo_update_core(repo.git_executor(), path(repo), token, Duration::from_millis(200), &LeaseGuard::any())
}

#[test]
fn undo_moves_the_branch_and_the_files_back() {
  let setup = setup();
  let token = applied_update(&setup);
  let clone = &setup.clone;
  write(clone, "login.txt", "dirty login\n");
  write(clone, "untracked.txt", "untracked\n");

  let undone = undo(clone, &token).unwrap();
  assert_eq!(undone.branch, "master");
  assert_eq!(clone.head(), token.previous_head);
  assert_eq!(read(clone, "shared.txt"), SHARED);
  assert_eq!(read(clone, "other.txt"), "other\n");
  assert!(!clone.path().join("new.txt").exists());
  // local changes on paths the undo doesn't write stay
  assert_eq!(read(clone, "login.txt"), "dirty login\n");
  assert_eq!(status(clone), " M login.txt\n?? untracked.txt");
  assert!(reflog(clone).starts_with("branch-deck: undo update\nbranch-deck: update project\n"), "{}", reflog(clone));

  // a second undo of the same update changes nothing and is no error
  let again = undo(clone, &token).unwrap();
  assert!(again.already_undone && !again.landed_restored, "{again:?}");
  assert_eq!(clone.head(), token.previous_head);
}

#[test]
fn the_undo_works_without_reflogs_because_the_update_writes_one() {
  let setup = setup();
  let clone = &setup.clone;
  clone.set_config("core.logAllRefUpdates", "false").unwrap();
  fs::remove_dir_all(clone.path().join(".git/logs")).unwrap();
  let token = applied_update(&setup);

  undo(clone, &token).unwrap();
  assert_eq!(clone.head(), token.previous_head);
  assert!(undo(clone, &token).unwrap().already_undone);
}

#[test]
fn undo_is_refused_when_local_changes_overlap() {
  let setup = setup();
  let token = applied_update(&setup);
  let clone = &setup.clone;
  write(clone, "shared.txt", "edited after the update\n");
  // an ignored file where the undo brings back a file the update deleted: `read-tree -u` would overwrite it silently
  fs::write(clone.path().join(".git/info/exclude"), "other.txt\n").unwrap();
  write(clone, "other.txt", "ignored\n");
  let reflog_before = reflog(clone);

  let error = undo(clone, &token).unwrap_err();
  let blocked = error.downcast_ref::<UndoBlocked>().unwrap_or_else(|| panic!("not UndoBlocked: {error:#}"));
  assert_eq!(blocked.paths, vec!["shared.txt".to_string()]);
  assert_eq!(clone.head(), token.new_head);
  assert_eq!(reflog(clone), reflog_before);

  // the dry run passes once the edit is gone; the ignored file still blocks
  write(clone, "shared.txt", "one\nTWO\nthree\n");
  let error = undo(clone, &token).unwrap_err();
  assert_eq!(
    error.downcast_ref::<UndoBlocked>().map(|it| it.paths.clone()),
    Some(vec!["other.txt".to_string()]),
    "{error:#}"
  );
  assert_eq!(read(clone, "other.txt"), "ignored\n");
  assert_eq!(clone.head(), token.new_head);
}

#[test]
fn undo_is_refused_after_the_branch_moved() {
  let setup = setup();
  let token = applied_update(&setup);
  let clone = &setup.clone;
  let later = clone.create_commit("(auth) Add logout", "logout.txt", "logout\n");

  let error = undo(clone, &token).unwrap_err();
  let moved = error.downcast_ref::<HeadMoved>().unwrap_or_else(|| panic!("not HeadMoved: {error:#}"));
  assert_eq!((moved.expected.as_str(), moved.actual.as_str()), (token.new_head.as_str(), later.as_str()));
  assert_eq!(clone.head(), later);
}

#[test]
fn undo_needs_the_token_of_the_last_update() {
  let setup = setup();
  let token = applied_update(&setup);
  let clone = &setup.clone;
  // any other commit: the reflog says the branch came from `previous_head`
  let other = UpdateUndoToken {
    previous_head: setup.upstream.head(),
    new_head: token.new_head.clone(),
  };
  let error = undo(clone, &other).unwrap_err();
  assert!(error.downcast_ref::<NotAnUpdate>().is_some(), "{error:#}");
  assert_eq!(clone.head(), token.new_head);
}

#[test]
fn undo_tokens_are_strict() {
  let a = "a".repeat(40);
  let b = "b".repeat(40);
  let token = UpdateUndoToken::parse(&format!("update:{a}..{b}")).unwrap();
  assert_eq!((token.previous_head.as_str(), token.new_head.as_str()), (a.as_str(), b.as_str()));
  assert_eq!(token.to_string(), format!("update:{a}..{b}"));
  for text in [
    format!("{a}..{b}"),
    format!("update:{}..{b}", &a[..12]),
    format!("update:{a}..{a}"),
    format!("update:{a}..{}", "b".repeat(64)),
    format!("update:{}..{b}", "A".repeat(40)),
    format!("update:{a}...{b}"),
  ] {
    assert_eq!(UpdateUndoToken::parse(&text), None, "{text}");
  }
  assert!(UpdateUndoToken::is_update_token(&format!("update:{a}")));
}

/// A fetch, and a wait for the repository lock that ends soon
const FETCH_AND_A_SHORT_WAIT: UpdateOptions = UpdateOptions {
  fetch: true,
  lock_wait: LockWait::Bounded(Duration::from_millis(200)),
  onto: None,
  lease: &LeaseGuard::any(),
  keep: &[],
  merged: None,
};

/// `update_project_with` in `repo`, with the phases it told, each once
fn update_with_phases(repo: &TestRepo, options: UpdateOptions) -> (anyhow::Result<UpdateProjectResult>, Vec<UpdatePhase>) {
  let progress = RefCell::new(Vec::new());
  let result = update_project_with(repo.git_executor(), path(repo), options, &|it| progress.borrow_mut().push(it.phase));
  let mut phases = progress.into_inner();
  phases.dedup();
  (result, phases)
}

#[test]
fn update_takes_the_repository_lock_after_the_fetch_and_says_it_waits() {
  let Setup { upstream, clone } = setup();
  upstream.create_commit("Upstream change", "shared.txt", "one\nTWO\nthree\n");
  let head = clone.head();
  // another Branch Deck process (bd) holds the lock for the whole wait
  let held = lock_repository_as_another_process(&clone.path().join(".git"), "brd pick --follow").unwrap();

  let (result, phases) = update_with_phases(&clone, FETCH_AND_A_SHORT_WAIT);
  let error = result.unwrap_err();
  // the holder of its record (here the test itself), which the app names (`app_api::api_error`, `describeError` of errors.ts)
  let holder = error.downcast_ref::<RepositoryLocked>().and_then(|locked| locked.holder.clone());
  assert_eq!(holder.map(|holder| holder.pid), Some(std::process::id()), "{error:#}");
  // the check runs before the lock; the wait is a step of its own, told once
  assert_eq!(phases, vec![UpdatePhase::Fetching, UpdatePhase::Checking, UpdatePhase::Waiting]);
  // the fetch ran before the lock; nothing else changed
  assert_eq!(git(&clone, &["rev-parse", "origin/master"]), upstream.head());
  assert_eq!(clone.head(), head);

  drop(held);
  let (result, phases) = update_with_phases(&clone, FETCH_AND_A_SHORT_WAIT);
  assert_eq!(result.unwrap().check.state, UpdateState::Clean { kind: UpdateKind::FastForward });
  // a free lock is no step
  assert!(!phases.contains(&UpdatePhase::Waiting));
  assert_eq!(clone.head(), upstream.head());
}

/// A writer that holds the lock moves HEAD while the update waits for it (the user's Move, an agent's `brd rename`): once
/// it is gone, the check runs again under the lock and the step says so, no longer the wait for another operation
#[test]
fn the_check_again_after_the_wait_for_the_lock_is_the_check_step() {
  let Setup { upstream, clone } = fetched_rebase();
  let held = lock_repository_as_another_process(&clone.path().join(".git"), "brd pick --follow").unwrap();
  let (sender, phases) = std::sync::mpsc::channel();
  let options = UpdateOptions {
    fetch: false,
    lock_wait: LockWait::Bounded(Duration::from_secs(60)),
    onto: None,
    lease: &LeaseGuard::any(),
    keep: &[],
    merged: None,
  };
  let result = std::thread::scope(|scope| {
    let update = scope.spawn(|| update_project_with(clone.git_executor(), path(&clone), options, &|it| sender.send(it.phase).unwrap()));
    while phases.recv().unwrap() != UpdatePhase::Waiting {}
    clone.create_commit("(auth) Add logout", "logout.txt", "logout\n");
    drop(held);
    update.join().unwrap()
  });
  assert_eq!(result.unwrap().check.state, UpdateState::Clean { kind: UpdateKind::Rebase });
  let mut after_wait: Vec<UpdatePhase> = phases.try_iter().collect();
  after_wait.dedup();
  assert_eq!(after_wait, vec![UpdatePhase::Checking, UpdatePhase::Updating]);
  assert_eq!(git(&clone, &["log", "-1", "--format=%s"]), "(auth) Add logout");
  assert_eq!(git(&clone, &["rev-parse", "HEAD~2"]), upstream.head());
}

/// A check that moves nothing answers while another process holds the lock: up to date, or a conflict in the app,
/// which starts no session. A mark of files that a crash left behind still waits for the lock
#[test]
fn an_update_that_moves_nothing_answers_without_waiting_for_the_lock() {
  let Setup { upstream, clone } = setup();
  // an agent's `brd push` holds the lock for the whole wait
  let held = lock_repository_as_another_process(&clone.path().join(".git"), "brd pick --follow").unwrap();

  let (result, phases) = update_with_phases(&clone, FETCH_AND_A_SHORT_WAIT);
  let result = result.unwrap();
  assert_eq!(result.check.state, UpdateState::UpToDate);
  assert!(result.check.fetched_at.is_some(), "{result:?}");
  assert_eq!(phases, vec![UpdatePhase::Fetching, UpdatePhase::Checking]);

  clone.create_commit("(auth) Change two", "shared.txt", "one\nlocal two\nthree\n");
  upstream.create_commit("Upstream change", "shared.txt", "one\nupstream two\nthree\n");
  let head = clone.head();
  let (result, phases) = update_with_phases(&clone, FETCH_AND_A_SHORT_WAIT);
  let result = result.unwrap();
  assert!(matches!(result.check.state, UpdateState::Conflict { .. }), "{result:?}");
  assert_eq!(phases, vec![UpdatePhase::Fetching, UpdatePhase::Checking]);
  assert_eq!(clone.head(), head);

  // the files of an interrupted update are finished under the lock only
  git(&clone, &["update-ref", &format!("{PENDING_UPDATE_PREFIX}main"), &head]);
  let (result, phases) = update_with_phases(&clone, FETCH_AND_A_SHORT_WAIT);
  assert!(result.unwrap_err().downcast_ref::<RepositoryLocked>().is_some());
  assert_eq!(phases, vec![UpdatePhase::Fetching, UpdatePhase::Checking, UpdatePhase::Waiting]);
  drop(held);
}

#[test]
fn update_without_a_fetch_goes_onto_the_last_fetched_state() {
  let Setup { upstream, clone } = fetched_rebase();
  let fetched = git(&clone, &["rev-parse", "origin/master"]);
  upstream.create_commit("Not fetched", "later.txt", "later\n");
  let options = UpdateOptions {
    fetch: false,
    lock_wait: LockWait::Bounded(Duration::from_millis(200)),
    onto: None,
    lease: &LeaseGuard::any(),
    keep: &[],
    merged: None,
  };

  let result = update_project_with(clone.git_executor(), path(&clone), options, &|_| {}).unwrap();
  assert_eq!(result.check.state, UpdateState::Clean { kind: UpdateKind::Rebase });
  assert_eq!(result.check.upstream_head, fetched);
  assert_eq!(git(&clone, &["rev-parse", "HEAD~1"]), fetched);
  assert_eq!(git(&clone, &["rev-parse", "origin/master"]), fetched);
}

#[test]
fn a_failed_fetch_is_fetch_failed() {
  let Setup { upstream, clone } = setup();
  git(&clone, &["remote", "set-url", "origin", &format!("{}-gone", path(&upstream))]);
  let error = update(&clone).unwrap_err();
  let failed = error.downcast_ref::<FetchFailed>().unwrap_or_else(|| panic!("not FetchFailed: {error:#}"));
  assert_eq!(failed.upstream, "origin/master");
}

/// Two branches at the same commit: a `git switch` to the other one after the check must not move it
#[test]
fn a_switch_to_another_branch_at_the_same_commit_since_the_check_is_refused() {
  let (Setup { upstream: _upstream, clone }, head, plan) = checked_rebase();
  git(&clone, &["switch", "-q", "-c", "other"]);
  assert_the_switch_to_other_is_refused(&clone, &plan, &head);
  assert_eq!(read(&clone, "shared.txt"), SHARED);

  // on the checked branch the update applies; then the same for its undo
  git(&clone, &["switch", "-q", "master"]);
  let applied = apply_update(clone.git_executor(), path(&clone), &plan)
    .unwrap()
    .report(clone.git_executor(), path(&clone))
    .unwrap();
  assert_eq!(git(&clone, &["rev-parse", "other"]), head);
  let UndoCheck::Ready(undo) = check_update_undo(clone.git_executor(), path(&clone), &head, &applied.new_head).unwrap() else {
    panic!("the update is the last move")
  };
  git(&clone, &["branch", "-q", "other2", &applied.new_head]);
  git(&clone, &["switch", "-q", "other2"]);
  let error = apply_update_undo(clone.git_executor(), path(&clone), &undo).unwrap_err();
  assert!(error.downcast_ref::<BranchSwitched>().is_some(), "{error:#}");
  assert_eq!(git(&clone, &["rev-parse", "master", "other2"]), format!("{0}\n{0}", applied.new_head));
}

/// A `git switch` after the check to a branch at another commit: the old value of HEAD fails the transaction before its
/// check of HEAD runs, and the check after the failure names the switch (`BranchSwitched`); neither branch moved
#[test]
fn a_switch_to_a_branch_at_another_commit_since_the_check_is_refused() {
  let (Setup { upstream: _upstream, clone }, head, plan) = checked_rebase();
  git(&clone, &["branch", "other", "HEAD~1"]);
  git(&clone, &["switch", "-q", "other"]);
  assert_ne!(git(&clone, &["rev-parse", "other"]), head);
  assert_the_switch_to_other_is_refused(&clone, &plan, &head);
}

/// `apply_update` of `plan`, checked on master at `head`, with HEAD switched to `other` since: `BranchSwitched`, and
/// neither branch moved, master's reflog unchanged, the files clean
fn assert_the_switch_to_other_is_refused(clone: &TestRepo, plan: &UpdatePlan, head: &str) {
  let other = git(clone, &["rev-parse", "other"]);
  let reflog_before = reflog(clone);
  let error = apply_update(clone.git_executor(), path(clone), plan).unwrap_err();
  let switched = error.downcast_ref::<BranchSwitched>().unwrap_or_else(|| panic!("not BranchSwitched: {error:#}"));
  assert_eq!((switched.expected.as_str(), switched.actual.as_deref()), ("master", Some("other")));
  assert_eq!(git(clone, &["rev-parse", "master", "other"]), format!("{head}\n{other}"));
  assert_eq!(reflog(clone), reflog_before);
  assert_eq!(status(clone), "");
}

/// A detached HEAD (an update onto a local branch, `brd lease pick`) switched after the check to a new branch at another
/// commit: the transaction fails on the old value of HEAD, and the check after it names the branch (`HeadAttached`);
/// nothing moved, the files of the lane those of `other`, clean
#[test]
fn a_detached_head_switched_to_a_branch_at_another_commit_since_the_check_is_refused() {
  let repo = TestRepo::new();
  let base = repo.create_commit("Base", "base.txt", "base\n");
  let lane = test_utils::git_test_utils::TestWorktree::detached(&repo);
  lane.commit("(lane) Add a", "a.txt", "a\n");
  let tip = repo.create_commit("(peer) Add p", "p.txt", "p\n");
  let master = UpstreamRef {
    tracking_ref: "refs/heads/master",
    name: "master",
    previous: None,
    local: true,
  };
  let plan = check_update(repo.git_executor(), &lane.path, master, CheckPurpose::Apply, LandedLookup::Off, ResolveMode::Off).unwrap();
  assert_eq!(plan.check.state, UpdateState::Clean { kind: UpdateKind::Rebase });
  let lane_git = |args: &[&str]| repo.git_executor().execute_command(args, &lane.path).unwrap();
  lane_git(&["switch", "-q", "-c", "other", &base]);

  let error = apply_update(repo.git_executor(), &lane.path, &plan).unwrap_err();
  let attached = error.downcast_ref::<HeadAttached>().unwrap_or_else(|| panic!("not HeadAttached: {error:#}"));
  assert_eq!(attached.actual, "other");
  assert_eq!(lane_git(&["rev-parse", "other", "master"]), format!("{base}\n{tip}"));
  assert_eq!(lane_git(&["status", "--porcelain"]), "");
  assert!(!std::path::Path::new(&lane.path).join("a.txt").exists());
}

/// A process killed between the move and the files leaves HEAD at the new head and the index and the files at the
/// previous one; the undo is the recovery
#[test]
fn the_undo_recovers_an_update_killed_before_the_files_followed() {
  let (Setup { upstream: _upstream, clone }, head, plan) = checked_rebase();
  let new_head = plan.replayed_head().unwrap().to_string();
  // the move of `apply_update`, without the files
  git(&clone, &["update-ref", "-m", "branch-deck: update project", "HEAD", &new_head, &head]);
  assert_eq!(read(&clone, "shared.txt"), SHARED);

  let token = UpdateUndoToken {
    previous_head: head.clone(),
    new_head,
  };
  undo(&clone, &token).unwrap();
  assert_eq!(clone.head(), head);
  assert_eq!(read(&clone, "shared.txt"), SHARED);
  assert_eq!(status(&clone), "");
}

/// A clone and an upstream that both change each of `count` files on the same line, fetched
fn wide_conflict(count: usize) -> Setup {
  let names: Vec<String> = (0..count).map(|i| format!("src/file{i:03}.txt")).collect();
  let with = |content: &'static str| names.iter().map(|name| (name.as_str(), content)).collect::<Vec<_>>();
  let (upstream, clone) = TestRepo::upstream_and_clone(&with("one\n"));
  clone.create_commit_with_files("(auth) Change all", &with("mine\n"));
  upstream.create_commit_with_files("Upstream change all", &with("theirs\n"));
  git(&clone, &["fetch", "origin"]);
  Setup { upstream, clone }
}

#[test]
fn wide_conflict_reports_the_first_files_with_their_commits_and_counts_all() {
  let Setup { upstream: _upstream, clone } = wide_conflict(60);
  let UpdateState::Conflict {
    first_conflict: FirstConflict {
      commit,
      files,
      file_count,
      upstream_commits,
      ..
    },
  } = preview(&clone)
  else {
    panic!("not a conflict");
  };
  // a monorepo update can conflict in thousands of files: the check reports the ones it attributes commits to
  assert_eq!((files.len(), file_count), (50, 60));
  assert_eq!((files[0].as_str(), files[49].as_str()), ("src/file000.txt", "src/file049.txt"));
  assert_eq!(commit.files, files);
  assert_eq!(upstream_commits[0].files, files);
}

#[test]
fn a_conflict_one_file_wider_than_the_list_reports_every_file_with_its_commits() {
  let Setup { upstream: _upstream, clone } = wide_conflict(51);
  let UpdateState::Conflict {
    first_conflict: FirstConflict { commit, files, file_count, .. },
  } = preview(&clone)
  else {
    panic!("not a conflict");
  };
  // the count of the rest is never 1: the one file costs no more
  assert_eq!((files.len(), file_count), (51, 51));
  assert_eq!(commit.files, files);
}

/// The blocked update of a clone whose untracked files sit on `count` paths the upstream adds
fn blocked_by_untracked_files(count: usize) -> (Setup, UpdateState) {
  let Setup { upstream, clone } = setup();
  let names: Vec<String> = (0..count).map(|i| format!("gen/file{i:03}.txt")).collect();
  let files: Vec<(&str, &str)> = names.iter().map(|name| (name.as_str(), "upstream\n")).collect();
  upstream.create_commit_with_files("Add generated files", &files);
  fs::create_dir_all(clone.path().join("gen")).unwrap();
  for name in &names {
    write(&clone, name, "mine\n");
  }
  clone.create_commit("(auth) Add login", "login.txt", "login\n");
  git(&clone, &["fetch", "origin"]);
  let state = preview(&clone);
  (Setup { upstream, clone }, state)
}

#[test]
fn many_blocking_paths_are_counted() {
  let (_setup, state) = blocked_by_untracked_files(120);
  let UpdateState::Blocked { paths, path_count } = state else {
    panic!("not blocked");
  };
  assert_eq!((paths.len(), path_count), (100, 120));
  assert_eq!(paths[0], "gen/file000.txt");
  // one more than the list: all of them, never a count of one
  let (_setup, state) = blocked_by_untracked_files(101);
  let UpdateState::Blocked { paths, path_count } = state else {
    panic!("not blocked");
  };
  assert_eq!((paths.len(), path_count), (101, 101));
}

/// Loose objects: a replay writes commits, so an unchanged count means nothing was replayed
fn loose_objects(repo: &TestRepo) -> String {
  git(repo, &["count-objects"])
}

/// A clean first commit and a second one that conflicts with the upstream, fetched: the replay writes the first
fn conflict_after_a_replayed_commit() -> Setup {
  let Setup { upstream, clone } = setup();
  clone.commits_on(
    "refs/heads/master",
    &one_file_each([("(auth) Add login", "login.txt", "login\n"), ("(auth) Change two", "shared.txt", "one\nlocal two\nthree\n")]),
  );
  upstream.create_commit("Upstream change", "shared.txt", "one\nupstream two\nthree\n");
  git(&clone, &["fetch", "origin"]);
  Setup { upstream, clone }
}

#[test]
fn update_after_the_sync_found_a_conflict_does_not_replay_again() {
  let Setup { upstream: _upstream, clone } = conflict_after_a_replayed_commit();
  let state = preview(&clone);
  assert!(matches!(state, UpdateState::Conflict { .. }), "{state:?}");
  let objects = loose_objects(&clone);

  // the replay of the update writes the commits with the current committer date, other objects than the preview's
  let plan = check_update(clone.git_executor(), path(&clone), ORIGIN_MASTER, CheckPurpose::Apply, LandedLookup::Off, ResolveMode::On).unwrap();
  assert_eq!(plan.check.state, state);
  assert_eq!(loose_objects(&clone), objects);
}

#[test]
fn sync_after_a_conflicting_update_does_not_replay_again() {
  let Setup { upstream: _upstream, clone } = conflict_after_a_replayed_commit();
  let plan = check_update(clone.git_executor(), path(&clone), ORIGIN_MASTER, CheckPurpose::Apply, LandedLookup::Off, ResolveMode::On).unwrap();
  assert!(matches!(plan.check.state, UpdateState::Conflict { .. }), "{:?}", plan.check.state);
  let objects = loose_objects(&clone);

  // the preview replays with a fixed committer date: a replay would write new commits
  assert_eq!(preview(&clone), plan.check.state);
  assert_eq!(loose_objects(&clone), objects);
}

/// An update onto a local branch (the home of a lease, `brd lease pick`): a detached worktree goes onto the tip of
/// `master` without a fetch, its HEAD moved with `option no-deref`, no landed report written; `brd undo` moves the
/// detached HEAD back by the reflog of `HEAD`
#[test]
fn an_update_onto_a_local_branch_moves_a_detached_head_and_its_undo_moves_it_back() {
  let repo = TestRepo::new();
  repo.create_commit("Base", "base.txt", "base\n");
  let lane = test_utils::git_test_utils::TestWorktree::detached(&repo);
  let own = lane.commit("(lane) Add a", "a.txt", "a\n");
  let tip = repo.create_commit("(peer) Add p", "p.txt", "p\n");
  let options = UpdateOptions {
    fetch: true,
    lock_wait: LockWait::Bounded(Duration::from_secs(10)),
    onto: Some("master"),
    lease: &LeaseGuard::any(),
    keep: &[],
    merged: None,
  };

  let result = update_project_with(repo.git_executor(), &lane.path, options, &|_| {}).unwrap();
  assert_eq!(
    (
      &result.check.state,
      result.check.branch.as_str(),
      result.check.upstream.as_str(),
      result.check.upstream_head.as_str()
    ),
    (&UpdateState::Clean { kind: UpdateKind::Rebase }, "HEAD", "master", tip.as_str())
  );
  assert!(result.landed.is_empty(), "{:?}", result.landed);
  let lane_git = |args: &[&str]| repo.git_executor().execute_command(args, &lane.path).unwrap();
  let new_head = lane_git(&["rev-parse", "HEAD"]);
  assert_eq!(lane_git(&["rev-parse", "HEAD~1"]), tip);
  assert_eq!(lane_git(&["log", "-1", "--format=%s"]), "(lane) Add a");
  assert_eq!(lane_git(&["status", "--porcelain"]), "", "the files followed");
  assert_eq!(
    repo.git_executor().execute_command_with_status(&["symbolic-ref", "-q", "HEAD"], &lane.path).unwrap().1,
    1,
    "still detached"
  );
  assert!(!repo.path().join(".git").join(STATE_DIR).join("landed.json").exists(), "nothing reached the baseline");

  let token = UpdateUndoToken {
    previous_head: own.clone(),
    new_head,
  };
  let undone = undo_update_core(repo.git_executor(), &lane.path, &token, Duration::from_secs(10), &LeaseGuard::any()).unwrap();
  assert_eq!((undone.branch.as_str(), undone.already_undone), ("HEAD", false));
  assert_eq!(lane_git(&["rev-parse", "HEAD"]), own);
}

/// The app's update after its fetch (`update_project_core` without a fetch, as the engine runs it) under a git that logs
/// each command with the state of the repository lock when it started (its holder record exists while it is held): the
/// replay and the merges of the check run before the lock, under it only the witness, the local changes and the move
/// (C11 of docs/design/rust-domain-authority.md), and the report of what the update did after it. One stat pass under
/// the lock: the refresh of the user's index, which the dry run of the local changes copies and the move takes as it is
#[cfg(unix)]
#[test]
fn the_lock_of_the_apps_update_spans_only_the_witness_the_local_changes_and_the_move() {
  let Setup { upstream, clone } = fetched_rebase();
  let span = test_utils::lock_span::LockSpan::new(&clone.path().join(".git"));
  let params = UpdateProjectParams {
    repository_path: path(&clone).to_string(),
    fetch: false,
    lease: LeaseGuard::any(),
    keep: Vec::new(),
    pull_requests: None,
  };
  let result = update_project_core(span.executor(), &params, &|_| {}, LockWait::default()).unwrap();
  assert!(result.applied.is_some(), "{result:?}");
  assert_eq!(git(&clone, &["rev-parse", "HEAD~1"]), upstream.head());

  let commands = span.commands();
  assert!(
    span.commands_before_the_lock().iter().any(|subcommand| subcommand == "replay"),
    "the check before the lock: {commands:#?}"
  );
  assert_eq!(
    span.commands_under_the_lock(),
    ["read-tree", "rev-parse", "symbolic-ref", "update-index", "update-ref"],
    "{commands:#?}"
  );
  let refreshes = commands.iter().filter(|(locked, args)| *locked && args.contains("update-index -q --refresh")).count();
  assert_eq!(refreshes, 1, "one stat pass under the lock: {commands:#?}");
  assert!(!span.commands_after_the_lock().is_empty(), "the report after the lock: {commands:#?}");
}

/// The undo of the app's update checks before the repository lock (the guards, the reflog, the dry run of the files);
/// under it only the witness (`for-each-ref` of HEAD and the mark of pending files) and the move back; the landed report
/// after it (C11 of docs/design/rust-domain-authority.md)
#[cfg(unix)]
#[test]
fn the_undo_of_an_update_locks_only_the_witness_and_the_move() {
  let setup = setup();
  let token = applied_update(&setup);
  let span = test_utils::lock_span::LockSpan::new(&setup.clone.path().join(".git"));
  let undone = undo_update_core(span.executor(), path(&setup.clone), &token, Duration::from_secs(10), &LeaseGuard::any()).unwrap();
  assert!(!undone.already_undone);
  assert_eq!(setup.clone.head(), token.previous_head);
  assert_eq!(
    span.commands_under_the_lock(),
    ["for-each-ref", "read-tree", "symbolic-ref", "update-index", "update-ref"],
    "{:#?}",
    span.commands()
  );
  span.assert_before_the_lock(&["log"]);
}

/// A clone with `(auth) Add login` and `(auth) Change two`, whose change of line two conflicts with the upstream's,
/// fetched: an update of it starts a resolve session
#[cfg(unix)]
fn fetched_conflict() -> Setup {
  let setup = setup();
  setup.clone.commits_on(
    "refs/heads/master",
    &one_file_each([("(auth) Add login", "login.txt", "login\n"), ("(auth) Change two", "shared.txt", "one\nlocal two\nthree\n")]),
  );
  setup.upstream.create_commit("Upstream change", "shared.txt", "one\nupstream two\nthree\n");
  git(&setup.clone, &["fetch", "origin"]);
  setup
}

/// `brd update` without a fetch, waiting for the lock as `bd` does: the open round of the session it starts
#[cfg(unix)]
fn start_a_session(git_executor: &GitCommandExecutor, repo: &TestRepo) -> SessionView {
  let options = UpdateOptions {
    fetch: false,
    lock_wait: LockWait::Bounded(Duration::from_secs(10)),
    onto: None,
    lease: &LeaseGuard::any(),
    keep: &[],
    merged: None,
  };
  match update_and_resolve(git_executor, path(repo), options, None).unwrap() {
    BdUpdate::Session(outcome) => match *outcome {
      SessionOutcome::Round(view) => view,
      other => panic!("not a round: {other:?}"),
    },
    BdUpdate::Update { result, .. } => panic!("no session: {result:?}"),
  }
}

/// The start of a resolve session computes before the repository lock: the check (the binary search of `replay`
/// probes) and the first round (the replays up to the conflict the check found, the merge of the round, its objects).
/// Under the lock only the mark of pending files and the witness (`recheck_update`), the state commit with the session
/// ref, and the copies of the round; the view of the round is read after it (C11 of
/// docs/design/rust-domain-authority.md)
#[cfg(unix)]
#[test]
fn the_start_of_a_resolve_session_locks_only_the_witness_and_its_write() {
  let Setup { clone, .. } = fetched_conflict();
  let span = test_utils::lock_span::LockSpan::new(&clone.path().join(".git"));
  let view = start_a_session(span.executor(), &clone);
  assert_eq!(view.round.as_ref().map(|round| round.commit.subject.as_str()), Some("(auth) Change two"));

  let commands = span.commands();
  let before = span.commands_before_the_lock();
  assert!(
    before.iter().any(|command| command == "replay") && before.iter().any(|command| command == "merge-tree"),
    "the check and the first round before the lock: {commands:#?}"
  );
  // the mark and the witness (`rev-parse`, `symbolic-ref`), the state commit and the session ref, the patch of the copies
  assert_eq!(
    span.commands_under_the_lock(),
    ["fast-import", "log", "rev-parse", "symbolic-ref", "update-ref"],
    "{commands:#?}"
  );
  assert!(!span.commands_after_the_lock().is_empty(), "the view after the lock: {commands:#?}");
}

/// A regroup of another process (a rename of auth) runs while the update of a resolve session searches for the first
/// conflict, since that search holds no lock, and is done before it ends; the witness under the lock finds HEAD moved,
/// and the session is computed once more there: it opens on the regrouped commits
#[cfg(unix)]
#[test]
fn a_regroup_during_the_first_conflict_search_of_a_resolve_session_is_done_and_the_session_opens_on_it() {
  let Setup { clone, .. } = fetched_conflict();
  // the first `replay` of the update (its check) waits until the test let it go
  let wrapped = test_utils::wrapped_git::WrappedGit::new(&format!(
    "*\" replay \"*) [ -f '{{dir}}/held' ] || {{ touch '{{dir}}/held'; {}; }};;",
    test_utils::fake_executable::wait_for_file("'{dir}/go'")
  ));
  let view = std::thread::scope(|scope| {
    let update = scope.spawn(|| start_a_session(wrapped.executor(), &clone));
    let started = std::time::Instant::now();
    while !wrapped.marked("held") {
      assert!(started.elapsed() < Duration::from_mins(1), "the update never searched");
      std::thread::sleep(Duration::from_millis(10));
    }
    let options = RegroupOptions {
      lock_wait: LockWait::Bounded(Duration::from_secs(5)),
      ..RegroupOptions::default()
    };
    let renamed = rename_branch_core(clone.git_executor(), path(&clone), "auth", "login", &options);
    fs::write(wrapped.directory().join("go"), "").unwrap();
    renamed.expect("the rename runs while the update searches: the search holds no lock");
    update.join().unwrap()
  });

  assert_eq!(view.state.started_head, clone.head(), "the session starts from the regrouped HEAD");
  assert_eq!(view.round.as_ref().map(|round| round.commit.subject.as_str()), Some("(login) Change two"));
}
