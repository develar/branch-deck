use crate::resolve_session::SessionOutcome;
use crate::update_project::update_project_test::{ORIGIN_MASTER, Setup, git, path, setup, update};
use crate::update_project::{BdUpdate, UpdateOptions, UpdateProjectParams, UpdateUndoToken, undo_update_core, update_and_resolve, update_project_core, update_project_with};
use domain_types::SyncEvent;
use domain_types::landed::LandedBranch;
use domain_types::pull_request::{KnownMergedPullRequests, MergedPullRequest, MergedPullRequests};
use domain_types::update_project::{UpdateKind, UpdateProjectResult, UpdateState};
use git_executor::git_command_executor::GitCommandExecutor;
use git_ops::landed_pairing::{CandidateBy, LandedDrop, LandedProof, PathLines};
use git_ops::lease_slot::STATE_DIR;
use git_ops::update_branch::{CheckPurpose, LandedLookup, check_update};
use git_ops::word_resolve::ResolveMode;
use history_rewrite::commit_grouper::GroupingInputs;
use history_rewrite::repository_lock::{LockWait, try_lock_repository};
use pretty_assertions::assert_eq;
use std::fs;
use std::time::Duration;
use sync_core::baseline::{BaselineCheck, CheckInputs, check_baseline_update, check_baseline_update_with};
use sync_core::landed::{LandedQuery, dismiss_landed, find_landed, read_report, record_sync, record_update, remaining_revs};
use sync_core::lease_state::{LeaseGuard, LeasePaths};
use sync_core::sync::{SyncOptions, sync_branches};
use test_log::test;
use test_utils::git_test_utils::TestRepo;
use test_utils::sync_fixtures::TestReporter;

/// Commit `files` upstream as a robot would push the local commit `local` of `clone`: its author and author time, the
/// committer `Patronus`
fn land_as(upstream: &TestRepo, clone: &TestRepo, local: &str, message: &str, files: &[(&str, &str)]) -> String {
  let author = git(clone, &["log", "-1", "--format=%an%x00%ae%x00%ad", "--date=raw", local]);
  let mut fields = author.split('\0');
  let (name, email, date) = (fields.next().unwrap(), fields.next().unwrap(), fields.next().unwrap());
  let env = [
    ("GIT_AUTHOR_NAME", name),
    ("GIT_AUTHOR_EMAIL", email),
    ("GIT_AUTHOR_DATE", date),
    ("GIT_COMMITTER_NAME", "Patronus"),
    ("GIT_COMMITTER_EMAIL", "patronus@example.com"),
  ];
  commit_upstream(upstream, message, files, &env)
}

/// Commit `files` upstream with the identities of `env`; the commit
fn commit_upstream(upstream: &TestRepo, message: &str, files: &[(&str, &str)], env: &[(&str, &str)]) -> String {
  for (file, content) in files {
    fs::write(upstream.path().join(file), content).unwrap();
    git(upstream, &["add", file]);
  }
  upstream.git_executor().cmd(&["commit", "-m", message], path(upstream)).env(env).text().unwrap();
  upstream.head()
}

/// The commits of each landed branch, as `name: subject -> upstream id` lines, then the count that stays
fn describe(branches: &[LandedBranch]) -> Vec<String> {
  branches
    .iter()
    .map(|branch| {
      let commits: Vec<String> = branch
        .commits
        .iter()
        .map(|c| format!("{} -> {}", c.subject, c.upstream.as_ref().map_or("squashed", |u| u.id.as_str())))
        .collect();
      format!("{}: {} | {} stay", branch.name.as_deref().unwrap_or("unassigned"), commits.join(", "), branch.remaining)
    })
    .collect()
}

fn landing(repo: &TestRepo) -> Vec<String> {
  describe(&check_baseline_update(repo.git_executor(), path(repo), "origin/master").unwrap().unwrap().landing)
}

/// The files of the lease of the worktree of `repo`, where git names `branch-deck`
fn lease_of(repo: &TestRepo) -> LeasePaths {
  LeasePaths::in_dir(repo.git(&["rev-parse", "--path-format=absolute", "--git-path", STATE_DIR]).into())
}

/// What the check inside a sync records: the undismissed report
fn record(repo: &TestRepo) -> Vec<String> {
  let check = check_baseline_update(repo.git_executor(), path(repo), "origin/master").unwrap().unwrap().check;
  describe(&record_sync(repo.git_executor(), path(repo), &lease_of(repo), &check, &GroupingInputs::default(), &LeaseGuard::any()).unwrap())
}

/// `setup` with the local branches `auth` (login, logout) and `ui` (button); the ids of login and logout
fn auth_and_ui() -> (Setup, String, String) {
  let setup = setup();
  let login = setup.clone.create_commit("(auth) Add login", "login.txt", "login\n");
  let logout = setup.clone.create_commit("(auth) Add logout", "logout.txt", "logout\n");
  setup.clone.create_commit("(ui) Add button", "button.txt", "button\n");
  (setup, login, logout)
}

#[test]
fn whole_branch_landed_by_a_rebase_upstream() {
  let (Setup { upstream, clone }, login, logout) = auth_and_ui();
  upstream.create_commit("Someone else", "shared.txt", "one\nTWO\nthree\n");
  let landed_login = land_as(&upstream, &clone, &login, "Add login", &[("login.txt", "login\n")]);
  let landed_logout = land_as(&upstream, &clone, &logout, "Add logout", &[("logout.txt", "logout\n")]);
  git(&clone, &["fetch", "origin"]);

  let expected = vec![format!("auth: Add login -> {landed_login}, Add logout -> {landed_logout} | 0 stay")];
  assert_eq!(landing(&clone), expected);

  let result = update(&clone).unwrap();
  assert_eq!(describe(&result.landed), expected);
  let upstream_commit = result.landed[0].commits[0].upstream.as_ref().unwrap();
  assert_eq!(upstream_commit.committer, "Patronus");
  assert_eq!(git(&clone, &["log", "--format=%s", "-1"]), "(ui) Add button");
  assert_eq!(landing(&clone), Vec::<String>::new(), "nothing is incoming any more");
  assert_eq!(describe(&read_report(clone.git_executor(), path(&clone)).unwrap()), expected);
  assert_eq!(record(&clone), expected, "the sync after the update doesn't report it again");
}

#[test]
fn undo_of_an_update_restores_the_report_from_before_it() {
  let Setup { upstream, clone } = setup();
  let login = clone.create_commit("(auth) Add login", "login.txt", "login\n");
  clone.create_commit("(ui) Add button", "button.txt", "button\n");
  assert_eq!(record(&clone), Vec::<String>::new());
  let landed = land_as(&upstream, &clone, &login, "Add login", &[("login.txt", "login\n")]);

  let result = update(&clone).unwrap();
  let expected = vec![format!("auth: Add login -> {landed} | 0 stay")];
  assert_eq!(describe(&result.landed), expected);
  assert_eq!(record(&clone), expected, "a sync on the updated branch keeps the record of the update");
  let token = UpdateUndoToken {
    previous_head: result.check.head.clone(),
    new_head: result.applied.unwrap().new_head,
  };

  let undone = undo_update_core(clone.git_executor(), path(&clone), &token, Duration::from_millis(200), &LeaseGuard::any()).unwrap();
  assert!(undone.landed_restored);
  assert_eq!(clone.head(), token.previous_head);
  assert_eq!(describe(&read_report(clone.git_executor(), path(&clone)).unwrap()), Vec::<String>::new());
  // the commits are local again, and they are incoming as before the update
  assert_eq!(landing(&clone), expected);
  assert_eq!(record(&clone), Vec::<String>::new(), "the next sync reports nothing that landed");
}

/// Two updates of a worktree record after the repository lock, and the first one's record can come last: it adds what
/// it landed, and the state stays at the second one, so the undo of the second one still restores the report before it
#[test]
fn a_late_record_of_an_update_keeps_the_record_of_the_update_after_it() {
  let (Setup { upstream, clone }, login, logout) = auth_and_ui();
  let state = lease_of(&clone).landed();
  let landed_login = land_as(&upstream, &clone, &login, "Add login", &[("login.txt", "login\n")]);
  // update A, its record not written yet: the state is the one from before it
  let first = update(&clone).unwrap();
  fs::remove_file(&state).unwrap();
  let landed_logout = land_as(&upstream, &clone, &logout, "Add logout", &[("logout.txt", "logout\n")]);
  // update B moves the branch further and records first
  let second = update(&clone).unwrap();
  assert_eq!(describe(&second.landed), vec![format!("auth: Add logout -> {landed_logout} | 0 stay")]);
  let second_head = second.applied.as_ref().unwrap().new_head.clone();

  let first_head = &first.applied.as_ref().unwrap().new_head;
  record_update(
    clone.git_executor(),
    path(&clone),
    &first.check,
    first_head,
    first.landed.clone(),
    &GroupingInputs::default(),
    &LeaseGuard::any(),
  )
  .unwrap();
  assert_eq!(
    describe(&read_report(clone.git_executor(), path(&clone)).unwrap()),
    vec![format!("auth: Add logout -> {landed_logout}, Add login -> {landed_login} | 0 stay")]
  );
  assert_eq!(record(&clone).len(), 1, "the sync on B's head reports nothing more");
  let token = UpdateUndoToken {
    previous_head: second.check.head,
    new_head: second_head,
  };
  let undone = undo_update_core(clone.git_executor(), path(&clone), &token, Duration::from_millis(200), &LeaseGuard::any()).unwrap();
  assert!(undone.landed_restored, "the state still names B's head");
}

#[test]
fn part_of_a_branch_landed() {
  let Setup { upstream, clone } = setup();
  let login = clone.create_commit("(auth) Add login", "login.txt", "login\n");
  clone.create_commit("(auth) Add logout", "logout.txt", "logout\n");
  let landed = land_as(&upstream, &clone, &login, "Add login", &[("login.txt", "login\n")]);
  git(&clone, &["fetch", "origin"]);

  assert_eq!(landing(&clone), vec![format!("auth: Add login -> {landed} | 1 stay")]);
}

/// Commit with an author and committer time; commits made within one second share a key otherwise
fn commit_at(repo: &TestRepo, message: &str, file: &str, content: &str, time: i64) -> String {
  repo.create_commit_with_timestamp(message, file, content, Some(time))
}

/// `IJPL-1 Add login` and its fixup locally; upstream the robot's commit with the fixup folded in, returned
fn push_with_a_fixup(upstream: &TestRepo, clone: &TestRepo) -> String {
  let login = commit_at(clone, "IJPL-1 Add login", "login.txt", "login\n", 1_700_000_100);
  commit_at(clone, "fixup! IJPL-1 Add login", "login.txt", "login fixed\n", 1_700_000_200);
  land_as(upstream, clone, &login, "IJPL-1 Add login", &[("login.txt", "login fixed\n")])
}

/// The landing of a check that must be a clean rebase
fn clean_landing(repo: &TestRepo) -> Vec<String> {
  let check = check_baseline_update(repo.git_executor(), path(repo), "origin/master").unwrap().unwrap();
  assert_eq!(check.check.state, UpdateState::Clean { kind: UpdateKind::Rebase });
  describe(&check.landing)
}

// An issue branch keeps the subjects as they are, so its fixups are pushed with the marker and a robot that
// autosquashes folds them into the target: the target alone adds other content than the upstream has, and a plain
// replay conflicts, as `git rebase` does
#[test]
fn fixups_folded_upstream_landed_with_their_target() {
  let Setup { upstream, clone } = setup();
  let landed = push_with_a_fixup(&upstream, &clone);
  commit_at(&clone, "(ui) Add button", "button.txt", "button\n", 1_700_000_300);
  git(&clone, &["fetch", "origin"]);

  let expected = vec![format!("IJPL-1: IJPL-1 Add login -> {landed}, fixup! IJPL-1 Add login -> {landed} | 0 stay")];
  assert_eq!(clean_landing(&clone), expected);

  let result = update(&clone).unwrap();
  assert_eq!(describe(&result.landed), expected);
  assert_eq!(git(&clone, &["log", "--format=%s", "-3"]), "(ui) Add button\nIJPL-1 Add login\nInitial");
  assert_eq!(fs::read_to_string(clone.path().join("login.txt")).unwrap(), "login fixed\n");
}

#[test]
fn fixup_made_after_the_push_stays_local() {
  let Setup { upstream, clone } = setup();
  let landed = push_with_a_fixup(&upstream, &clone);
  // after the Safe Push started
  commit_at(&clone, "fixup! IJPL-1 Add login", "login.txt", "login fixed\nmore\n", 1_700_000_300);
  git(&clone, &["fetch", "origin"]);

  assert_eq!(
    clean_landing(&clone),
    vec![format!("IJPL-1: IJPL-1 Add login -> {landed}, fixup! IJPL-1 Add login -> {landed} | 1 stay")]
  );

  update(&clone).unwrap();
  assert_eq!(git(&clone, &["log", "--format=%s", "-2"]), "fixup! IJPL-1 Add login\nIJPL-1 Add login");
  assert_eq!(fs::read_to_string(clone.path().join("login.txt")).unwrap(), "login fixed\nmore\n");
}

#[test]
fn commit_amended_after_the_push_is_never_left_out() {
  let Setup { upstream, clone } = setup();
  let login = clone.create_commit("(auth) Add login", "login.txt", "login\n");
  land_as(&upstream, &clone, &login, "Add login", &[("login.txt", "login\n")]);
  // an amend keeps the author time and the subject
  fs::write(clone.path().join("login.txt"), "login\nextra\n").unwrap();
  git(&clone, &["commit", "-q", "-a", "--amend", "--no-edit"]);
  let head = clone.head();
  git(&clone, &["fetch", "origin"]);

  let check = check_baseline_update(clone.git_executor(), path(&clone), "origin/master").unwrap().unwrap().check;
  assert!(matches!(check.state, UpdateState::Conflict { .. }), "{:?}", check.state);
  assert!(update(&clone).unwrap().applied.is_none());
  assert_eq!(clone.head(), head, "nothing changed, the amend is kept");
}

/// `setup` with the local `(auth) Add login` and `(auth) Add logout`, which the upstream squashed into `Auth (#12)` under
/// another key, fetched: the ids of the two and of the squash
fn auth_squashed_upstream() -> (Setup, String, String, String) {
  let setup = setup();
  let login = setup.clone.create_commit("(auth) Add login", "login.txt", "login\n");
  let logout = setup.clone.create_commit("(auth) Add logout", "logout.txt", "logout\n");
  let squash = setup
    .upstream
    .create_commit_with_files("Auth (#12)", &[("login.txt", "login\n"), ("logout.txt", "logout\n")]);
  git(&setup.clone, &["fetch", "origin"]);
  (setup, login, logout, squash)
}

/// The replay onto a squash of the commits of a branch leaves them empty: their changed lines sum to the squash, so the
/// preview and the update name it for both
#[test]
fn a_branch_squashed_upstream_landed_as_the_squash_after_a_clean_replay() {
  let (Setup { upstream: _upstream, clone }, _, _, squash) = auth_squashed_upstream();
  assert_landed(&clone, &[format!("auth: Add login -> {squash}, Add logout -> {squash} | 0 stay")]);
  assert_eq!(clone.head(), git(&clone, &["rev-parse", "origin/master"]));
}

/// The preview of `clone`, a clean rebase, and its update both land `expected`
fn assert_landed(clone: &TestRepo, expected: &[String]) {
  assert_eq!(clean_landing(clone), expected);
  assert_eq!(describe(&update(clone).unwrap().landed), expected);
}

/// The upstream made the change of a local commit in two commits of other changes (it added more and dropped it again):
/// the replay leaves the commit empty, and no one baseline commit has its lines, so it landed without one
#[test]
fn a_change_split_over_two_upstream_commits_lands_without_an_upstream_commit() {
  let Setup { upstream, clone } = setup();
  clone.create_commit("(auth) Add a", "a.txt", "a\n");
  upstream.create_commit("Add a and more", "a.txt", "a\nmore\n");
  upstream.create_commit("Drop more", "a.txt", "a\n");
  git(&clone, &["fetch", "origin"]);
  assert_landed(&clone, &["auth: Add a -> squashed | 0 stay".to_string()]);
}

/// A fixup of a squashed commit whose change another author made upstream: the replay leaves it empty too, its lines are
/// none of the squash's, and it landed with its target as the squash
#[test]
fn a_fixup_of_a_named_commit_lands_as_its_squash() {
  let Setup { upstream, clone } = setup();
  clone.create_commit("(auth) Add login", "login.txt", "login\n");
  clone.create_commit("(auth) Add logout", "logout.txt", "logout\n");
  clone.create_commit("(auth) fixup! Add login", "g.txt", "g\n");
  let squash = upstream.create_commit_with_files("Auth (#12)", &[("login.txt", "login\n"), ("logout.txt", "logout\n")]);
  commit_upstream(
    &upstream,
    "Add g",
    &[("g.txt", "g\n")],
    &[("GIT_AUTHOR_NAME", "Other"), ("GIT_AUTHOR_EMAIL", "other@example.com")],
  );
  git(&clone, &["fetch", "origin"]);
  assert_landed(
    &clone,
    &[format!("auth: Add login -> {squash}, Add logout -> {squash}, fixup! Add login -> {squash} | 0 stay")],
  );
}

/// The finish of a session in which the user dropped `(auth) Add logout` (`--drop-empty`) and the replay left
/// `(auth) Add login` empty: the dropped commit did not land and takes no part in the search of a squash, so the other
/// one, alone no sum of the squash, landed without a baseline commit. Without the user's drop both name the squash
#[test]
fn a_commit_dropped_by_the_user_in_a_session_names_no_squash() {
  let (Setup { upstream: _upstream, clone }, _, logout, squash) = auth_squashed_upstream();
  let head = clone.head();
  let upstream_head = git(&clone, &["rev-parse", "origin/master"]);
  let base = git(&clone, &["merge-base", &head, &upstream_head]);
  let local = vec![head, format!("^{upstream_head}")];
  let remaining = remaining_revs(&upstream_head, &upstream_head);
  let landed = |not_landed: &[String]| {
    let query = LandedQuery {
      local: &local,
      remaining: Some(&remaining),
      base: &base,
      upstream_head: &upstream_head,
      gone_is_landed: true,
      grouping: &GroupingInputs::default(),
      proven: &[],
      candidates: &[],
      reads: None,
      paths: None,
      not_landed,
    };
    describe(&find_landed(clone.git_executor(), path(&clone), query).unwrap())
  };
  assert_eq!(landed(&[logout]), ["auth: Add login -> squashed | 0 stay"]);
  assert_eq!(landed(&[]), [format!("auth: Add login -> {squash}, Add logout -> {squash} | 0 stay")]);
}

#[test]
fn landed_commits_are_reported_while_the_update_conflicts() {
  let Setup { upstream, clone } = setup();
  let login = clone.create_commit("(auth) Add login", "login.txt", "login\n");
  clone.create_commit("(ui) Change two", "shared.txt", "one\nlocal two\nthree\n");
  let landed = land_as(&upstream, &clone, &login, "Add login", &[("login.txt", "login\n")]);
  upstream.create_commit("Upstream two", "shared.txt", "one\nupstream two\nthree\n");
  git(&clone, &["fetch", "origin"]);

  let check = check_baseline_update(clone.git_executor(), path(&clone), "origin/master").unwrap().unwrap();
  assert!(matches!(check.check.state, UpdateState::Conflict { .. }), "{:?}", check.check.state);
  assert_eq!(describe(&check.landing), vec![format!("auth: Add login -> {landed} | 0 stay")]);
}

#[test]
fn same_author_and_time_with_another_subject_is_not_landed() {
  let Setup { upstream, clone } = setup();
  let login = clone.create_commit("(auth) Add login", "login.txt", "login\n");
  land_as(&upstream, &clone, &login, "Add sign-in", &[("signin.txt", "sign-in\n")]);
  git(&clone, &["fetch", "origin"]);

  assert_eq!(landing(&clone), Vec::<String>::new());
}

#[test]
fn update_made_elsewhere_is_reported_by_the_next_sync_once() {
  let Setup { upstream, clone } = setup();
  let login = clone.create_commit("(auth) Add login", "login.txt", "login\n");
  clone.create_commit("(ui) Add button", "button.txt", "button\n");
  assert_eq!(record(&clone), Vec::<String>::new(), "the first sync only remembers where the branch is");

  let landed = land_as(&upstream, &clone, &login, "Add login", &[("login.txt", "login\n")]);
  // the IDE's Update Project
  git(&clone, &["pull", "--rebase"]);
  assert_eq!(git(&clone, &["log", "--format=%s", "-2"]), "(ui) Add button\nAdd login");

  let expected = vec![format!("auth: Add login -> {landed} | 0 stay")];
  assert_eq!(record(&clone), expected);
  assert_eq!(record(&clone), expected, "reported once, kept until dismissed");

  dismiss_landed(clone.git_executor(), path(&clone), &LeaseGuard::any()).unwrap();
  assert_eq!(record(&clone), Vec::<String>::new());
}

/// `upstream` takes a push into its checked out `master`, as a server would
fn accept_pushes(upstream: &TestRepo) {
  git(upstream, &["config", "receive.denyCurrentBranch", "updateInstead"]);
}

#[test]
fn a_push_of_the_branch_itself_is_reported_by_the_next_sync_once() {
  let Setup { upstream, clone } = setup();
  accept_pushes(&upstream);
  clone.create_commit("Tidy", "tidy.txt", "tidy\n");
  let login = clone.create_commit("(auth) Add login", "login.txt", "login\n");
  let logout = clone.create_commit("(auth) Add logout", "logout.txt", "logout\n");
  assert_eq!(record(&clone), Vec::<String>::new(), "the first sync only remembers where the branch is");

  // HEAD stays: the upstream comes onto the branch; the own commit of no branch is no news
  git(&clone, &["push", "origin", "HEAD~1:master"]);
  let expected = vec![format!("auth: Add login -> {login} | 1 stay")];
  assert_eq!(record(&clone), expected);
  assert_eq!(record(&clone), expected, "reported once, kept until dismissed");

  git(&clone, &["push", "origin", "master"]);
  assert_eq!(record(&clone), vec![format!("auth: Add login -> {login}, Add logout -> {logout} | 0 stay")]);
}

#[test]
fn a_push_then_an_update_before_a_sync_reports_the_push() {
  let Setup { upstream, clone } = setup();
  accept_pushes(&upstream);
  let login = clone.create_commit("(auth) Add login", "login.txt", "login\n");
  assert_eq!(record(&clone), Vec::<String>::new());

  git(&clone, &["push", "origin", "master"]);
  upstream.create_commit("Someone else", "shared.txt", "one\nTWO\nthree\n");
  let result = update(&clone).unwrap();
  assert!(result.applied.is_some(), "a fast-forward onto the commit of someone else");

  let expected = vec![format!("auth: Add login -> {login} | 0 stay")];
  assert_eq!(describe(&read_report(clone.git_executor(), path(&clone)).unwrap()), expected);
  assert_eq!(record(&clone), expected, "the sync after the update adds nothing");
}

#[test]
fn reword_squash_or_amend_between_syncs_is_not_landed() {
  let Setup { upstream: _upstream, clone } = setup();
  clone.create_commit("(auth) Add login", "login.txt", "login\n");
  clone.create_commit("(auth) Add logout", "logout.txt", "logout\n");
  assert_eq!(record(&clone), Vec::<String>::new());

  git(&clone, &["reset", "--soft", "HEAD~2"]);
  git(&clone, &["commit", "-m", "(auth) Add login and logout"]);
  assert_eq!(record(&clone), Vec::<String>::new());
}

#[tokio::test(flavor = "multi_thread")]
async fn sync_sends_the_landing_and_the_report() -> anyhow::Result<()> {
  let Setup { upstream, clone } = setup();
  let login = clone.create_commit("(auth) Add login", "login.txt", "login\n");
  clone.create_commit("(ui) Add button", "button.txt", "button\n");
  let landed = land_as(&upstream, &clone, &login, "Add login", &[("login.txt", "login\n")]);
  git(&clone, &["fetch", "origin"]);

  let baseline_status = || async {
    let progress = TestReporter::new();
    sync_branches(clone.git_executor(), path(&clone), "test", progress.clone(), SyncOptions::default()).await?;
    let event = progress.get_events().into_iter().find(|e| matches!(e, SyncEvent::BaselineStatus { .. })).unwrap();
    let SyncEvent::BaselineStatus { landing, landed, .. } = event else { unreachable!() };
    anyhow::Ok((describe(&landing), describe(&landed)))
  };
  let expected = vec![format!("auth: Add login -> {landed} | 0 stay")];
  assert_eq!(baseline_status().await?, (expected.clone(), Vec::new()));

  update(&clone)?;
  assert_eq!(baseline_status().await?, (Vec::new(), expected));
  Ok(())
}

/// How the baseline got the local `(auth) Add note`
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NoteLanding {
  /// A robot landed it as its twin (`land_as`): the same identity and the same patch
  Twin,
  /// As its twin onto a changed last line, so the patch ids differ
  TwinOnOtherContext,
  /// A squash of its pull request: the same patch by the same author under another author time and subject, so no twin
  Squash,
}

/// The local `(auth) Add note`, which repeats the block of `f.txt`, landed as `how` says; then the upstream changes
/// the older copy of the block. The diff of the upstream pairs the block of the merge base with the newer copy, so the
/// merge of the local commit onto the upstream is clean and adds its lines a second time (branch-deck#153). The local
/// commit, the baseline commit that has it and the file the upstream has
fn note_whose_merge_adds_its_lines_again(how: NoteLanding) -> (Setup, String, String, String) {
  let block = "for a {\n  x\n}\n";
  let last = if how == NoteLanding::TwinOnOtherContext { "LAST" } else { "last" };
  let (upstream, clone) = TestRepo::upstream_and_clone(&[("f.txt", &format!("start\n{block}end\npad\nlast\n"))]);
  let local = clone.create_commit("(auth) Add note", "f.txt", &format!("start\n{block}note\n{block}end\npad\nlast\n"));
  if how == NoteLanding::TwinOnOtherContext {
    upstream.create_commit("Change the last line", "f.txt", &format!("start\n{block}end\npad\n{last}\n"));
  }
  let landed_file = format!("start\n{block}note\n{block}end\npad\n{last}\n");
  let landed = if how == NoteLanding::Squash {
    fs::write(upstream.path().join("f.txt"), &landed_file).unwrap();
    git(&upstream, &["add", "f.txt"]);
    // the author of the local commit, at the time of the merge
    let env = [("GIT_AUTHOR_DATE", "1700000000 +0000")];
    upstream.git_executor().cmd(&["commit", "-m", "Add note (#30)"], path(&upstream)).env(&env).text().unwrap();
    upstream.head()
  } else {
    land_as(&upstream, &clone, &local, "Add note", &[("f.txt", &landed_file)])
  };
  let upstream_file = format!("start\nfor a {{\n  y\n}}\nnote\n{block}end\npad\n{last}\n");
  upstream.create_commit("Change the older block", "f.txt", &upstream_file);
  git(&clone, &["fetch", "origin"]);
  (Setup { upstream, clone }, local, landed, upstream_file)
}

/// A local commit the baseline has is left out before the replay by its proof, not replayed onto the upstream: the
/// update moves to the upstream, the file holds the lines once, and the commit landed as the baseline commit that has
/// it. Without the pairing the replay is clean and holds the lines twice
fn assert_note_left_out(how: NoteLanding, proof: LandedProof) {
  let (Setup { clone, upstream: _upstream }, local, landed, upstream_file) = note_whose_merge_adds_its_lines_again(how);
  // an apply check, which caches no clean replay: the preview below replays again
  let plain = check_update(clone.git_executor(), path(&clone), ORIGIN_MASTER, CheckPurpose::Apply, LandedLookup::Off, ResolveMode::Off).unwrap();
  assert_eq!(plain.check.state, UpdateState::Clean { kind: UpdateKind::Rebase });
  let replayed = git(&clone, &["show", &format!("{}:f.txt", plain.replayed_head().unwrap())]);
  assert_eq!(replayed.matches("note").count(), 2, "{replayed}");

  let check = check_update(
    clone.git_executor(),
    path(&clone),
    ORIGIN_MASTER,
    CheckPurpose::Preview,
    LandedLookup::ByKey,
    ResolveMode::Off,
  )
  .unwrap();
  assert_eq!(check.check.state, UpdateState::Clean { kind: UpdateKind::Rebase });
  assert_eq!(
    check.landed_drops(),
    [LandedDrop {
      commit: local,
      upstream: landed.clone(),
      proof,
    }]
  );
  let expected = vec![format!("auth: Add note -> {landed} | 0 stay")];
  assert_eq!(landing(&clone), expected);

  let result = update(&clone).unwrap();
  assert_eq!(describe(&result.landed), expected);
  assert_eq!(git(&clone, &["rev-parse", "HEAD"]), git(&clone, &["rev-parse", "origin/master"]));
  assert_eq!(fs::read_to_string(clone.path().join("f.txt")).unwrap(), upstream_file);
}

#[test]
fn a_twin_of_the_same_patch_is_left_out_of_a_clean_replay_that_would_add_its_lines_again() {
  assert_note_left_out(NoteLanding::Twin, LandedProof::PatchId);
}

#[test]
fn a_twin_on_other_context_is_left_out_of_a_clean_replay_by_its_replay() {
  assert_note_left_out(NoteLanding::TwinOnOtherContext, LandedProof::Replayed);
}

#[test]
fn the_same_patch_under_another_key_is_left_out_of_a_clean_replay_that_would_add_its_lines_again() {
  assert_note_left_out(NoteLanding::Squash, LandedProof::PatchId);
}

/// `setup` with `f.txt` of `a b c d` on both sides
fn with_lines() -> Setup {
  let setup = setup();
  setup.upstream.create_commit("Add f", "f.txt", "a\nb\nc\nd\n");
  git(&setup.clone, &["pull", "-q", "--ff-only"]);
  setup
}

/// The squash of a pull request upstream as GitHub writes it, authored at the merge with ` (#1)` after the title, then
/// one more upstream commit; the squash
fn squash_upstream(upstream: &TestRepo, message: &str, files: &[(&str, &str)]) -> String {
  let squash = upstream.create_commit_with_files(message, files);
  upstream.create_commit("Other work", "other.txt", "other work\n");
  squash
}

/// `(feature) feat: change b` to `B1` in `f.txt` and its fixup to `B2`
fn change_b_and_fixup(clone: &TestRepo) {
  commit_at(clone, "(feature) feat: change b", "f.txt", "a\nB1\nc\nd\n", 1_700_000_100);
  commit_at(clone, "(feature) fixup! feat: change b", "f.txt", "a\nB2\nc\nd\n", 1_700_000_200);
}

/// The landing of `change_b_and_fixup` as `squash`, with `stay` commits that stay
fn landed_as_squash(squash: &str, stay: usize) -> Vec<String> {
  vec![format!("feature: feat: change b -> {squash}, fixup! feat: change b -> {squash} | {stay} stay")]
}

/// Squash `change_b_and_fixup` upstream, fetch, and assert that the preview (a clean rebase) and the update both land the
/// two as the squash, with `stay` commits that stay; the squash
fn land_squashed_change_b(upstream: &TestRepo, clone: &TestRepo, stay: usize) -> String {
  let squash = squash_upstream(upstream, "feat: change b (#1)", &[("f.txt", "a\nB2\nc\nd\n")]);
  git(clone, &["fetch", "origin"]);
  assert_landed(clone, &landed_as_squash(&squash, stay));
  squash
}

/// branch-deck#265: a commit and the fixup that rewrote its line, squashed by GitHub. The replay of the commit onto the
/// squash conflicts; the two are a candidate of the squash by their changed lines, and leaving them out keeps their
/// change: the preview and the update both drop them as landed in the squash
#[test]
fn a_commit_and_its_fixup_squashed_upstream_landed_as_the_squash() {
  let Setup { upstream, clone } = with_lines();
  change_b_and_fixup(&clone);
  land_squashed_change_b(&upstream, &clone, 0);
  assert_eq!(clone.head(), git(&clone, &["rev-parse", "origin/master"]));
}

/// A pull request whose later commit, no fixup, rewrote the line of an earlier one, squashed by GitHub: its three
/// commits landed as the squash
#[test]
fn a_pull_request_squashed_upstream_landed_as_the_squash_when_a_later_commit_rewrote_an_earlier_one() {
  let Setup { upstream, clone } = with_lines();
  commit_at(&clone, "(feature) Change b", "f.txt", "a\nB1\nc\nd\n", 1_700_000_100);
  commit_at(&clone, "(feature) Rework b", "f.txt", "a\nB2\nc\nd\n", 1_700_000_200);
  commit_at(&clone, "(feature) Add g", "g.txt", "g\n", 1_700_000_300);
  let squash = squash_upstream(&upstream, "Feature (#1)", &[("f.txt", "a\nB2\nc\nd\n"), ("g.txt", "g\n")]);
  git(&clone, &["fetch", "origin"]);

  assert_landed(&clone, &[format!("feature: Change b -> {squash}, Rework b -> {squash}, Add g -> {squash} | 0 stay")]);
  assert_eq!(clone.head(), git(&clone, &["rev-parse", "origin/master"]));
}

/// `change_b_and_fixup` and a later local commit `subject` of `f.txt` with `content`, the two squashed upstream: the two
/// drop as the squash, the later commit stays on top of the upstream
fn assert_later_commit_stays(subject: &str, content: &str) {
  let Setup { upstream, clone } = with_lines();
  change_b_and_fixup(&clone);
  commit_at(&clone, subject, "f.txt", content, 1_700_000_300);
  land_squashed_change_b(&upstream, &clone, 1);
  assert_eq!(git(&clone, &["log", "--format=%s", "-2"]), format!("{subject}\nOther work"));
  assert_eq!(fs::read_to_string(clone.path().join("f.txt")).unwrap(), content);
}

/// A later local commit of another line of the squashed file shares no line with the squash: it stays local, replayed
/// onto it
#[test]
fn a_later_commit_of_the_squashed_file_stays_local() {
  assert_later_commit_stays("(feature) Change d", "a\nB2\nc\nD\n");
}

/// A local commit made after the merge rewrote the squashed line once more: the result lacks the squashed version, but
/// the upstream has it and the replay leaves out the whole set, so the set drops and the later commit stays on top
#[test]
fn a_local_commit_that_rewrote_the_squashed_lines_further_stays_while_the_squashed_ones_drop() {
  assert_later_commit_stays("(feature) Change b again", "a\nB3\nc\nd\n");
}

/// Two landed pull requests: a twin amended after its push, whose leaving out would lose the amend, and a squash. The
/// replay without both loses the amend, so it is tried once more without the amended one: the squashed commits drop,
/// the amended one stays
#[test]
fn a_candidate_amended_after_the_push_keeps_only_itself_local_while_the_other_squashes_drop() {
  let Setup { upstream, clone } = with_lines();
  let login = clone.create_commit("(auth) Add login", "login.txt", "login\n");
  land_as(&upstream, &clone, &login, "Add login", &[("login.txt", "login\n")]);
  // an amend keeps the author time and the subject
  fs::write(clone.path().join("extra.txt"), "extra\n").unwrap();
  git(&clone, &["add", "extra.txt"]);
  git(&clone, &["commit", "-q", "--amend", "--no-edit"]);
  change_b_and_fixup(&clone);
  // not the twin of the robot: the amend stays
  land_squashed_change_b(&upstream, &clone, 0);
  assert_eq!(git(&clone, &["log", "--format=%s", "-2"]), "(auth) Add login\nOther work");
  assert_eq!(fs::read_to_string(clone.path().join("extra.txt")).unwrap(), "extra\n");
  assert_eq!(fs::read_to_string(clone.path().join("f.txt")).unwrap(), "a\nB2\nc\nd\n");
}

/// The address GitHub gives a user who keeps theirs private: the squash of their pull request is of it
const NOREPLY: &str = "1+test@users.noreply.github.com";

/// The squash of `change_b_and_fixup` that GitHub wrote as `f.txt` of `content` under the noreply address of the user,
/// then one more upstream commit, fetched; the squash, and the merged pull request #1 whose head was the local branch
fn squash_under_noreply(upstream: &TestRepo, clone: &TestRepo, content: &str) -> (String, KnownMergedPullRequests) {
  let env = [("GIT_AUTHOR_NAME", "Test User"), ("GIT_AUTHOR_EMAIL", NOREPLY)];
  let squash = commit_upstream(upstream, "feat: change b (#1)", &[("f.txt", content)], &env);
  upstream.create_commit("Other work", "other.txt", "other work\n");
  git(clone, &["fetch", "origin"]);
  let merged = MergedPullRequest {
    number: 1,
    head_ref_name: "user/virtual/feature".to_string(),
    head_ref_oid: clone.head(),
    merge_commit: squash.clone(),
    merge_author_email: Some(NOREPLY.to_string()),
    merged_at: 1_700_000_900,
  };
  (squash, KnownMergedPullRequests::new(vec![merged]))
}

/// The check inside a sync of `repo` with the merged pull requests `merged`
fn preview_with(repo: &TestRepo, merged: &dyn MergedPullRequests) -> BaselineCheck {
  let grouping = GroupingInputs::default();
  let inputs = CheckInputs {
    grouping: &grouping,
    resolve: ResolveMode::Off,
    lost_bindings: None,
    merged: Some(merged),
  };
  check_baseline_update_with(repo.git_executor(), path(repo), "origin/master", inputs).unwrap().unwrap()
}

/// Update Project of `repo` with the merged pull requests `merged` of the session
fn update_with(repo: &TestRepo, merged: KnownMergedPullRequests) -> UpdateProjectResult {
  update_project_core(
    repo.git_executor(),
    &UpdateProjectParams {
      repository_path: path(repo).to_string(),
      fetch: false,
      lease: LeaseGuard::any(),
      keep: Vec::new(),
      pull_requests: Some(merged),
    },
    &|_| {},
    LockWait::default(),
  )
  .unwrap()
}

/// branch-deck#284: GitHub squashed the pull request under the noreply address of the user, never read with the local
/// authors, so neither an identity nor the changed lines pair it, and the update conflicts as before. GitHub's merge
/// commit of the pull request that pushed both is their candidate: its change is already in the upstream, so the
/// preview and the update both drop them as landed in it
#[test]
fn a_pull_request_squashed_under_a_noreply_address_lands_as_its_merge_commit() {
  let Setup { upstream, clone } = with_lines();
  change_b_and_fixup(&clone);
  let (squash, merged) = squash_under_noreply(&upstream, &clone, "a\nB2\nc\nd\n");
  let without = check_baseline_update(clone.git_executor(), path(&clone), "origin/master").unwrap().unwrap();
  assert!(matches!(without.check.state, UpdateState::Conflict { .. }), "{:?}", without.check.state);

  let preview = preview_with(&clone, &merged);
  assert_eq!(preview.check.state, UpdateState::Clean { kind: UpdateKind::Rebase });
  assert_eq!(describe(&preview.landing), landed_as_squash(&squash, 0));
  let result = update_with(&clone, merged);
  assert_eq!(describe(&result.landed), landed_as_squash(&squash, 0));
  assert_eq!(clone.head(), git(&clone, &["rev-parse", "origin/master"]));
}

/// The squash carries an edit of the review of the squashed line itself: the upstream has the pull request, but not the
/// change of its commits as they are, so leaving them out would lose it unseen. The app's update still conflicts, and
/// its preview says so; `brd update` asks the user in the round of the candidate
#[test]
fn a_squash_with_a_review_edit_of_its_own_lines_still_conflicts_in_the_app() {
  let Setup { upstream, clone } = with_lines();
  change_b_and_fixup(&clone);
  let head = clone.head();
  let (_, merged) = squash_under_noreply(&upstream, &clone, "a\nB2 reviewed\nc\nd\n");
  let preview = preview_with(&clone, &merged);
  assert!(matches!(preview.check.state, UpdateState::Conflict { .. }), "{:?}", preview.check.state);
  let result = update_with(&clone, merged);
  assert!(matches!(result.check.state, UpdateState::Conflict { .. }), "{:?}", result.check.state);
  assert!(result.applied.is_none());
  assert_eq!(clone.head(), head);
}

/// The merged pull requests, which `brd update` asks of GitHub over the network, are asked by the check before the
/// repository lock, never under it (the concurrency scan cannot see a call through a trait)
#[test]
fn the_merged_pull_requests_are_asked_without_the_repository_lock() {
  struct LockProbe {
    merged: KnownMergedPullRequests,
    path: String,
    asked_unlocked: std::sync::Mutex<Vec<bool>>,
  }
  impl MergedPullRequests for LockProbe {
    fn merged_since(&self, since: u32) -> Option<KnownMergedPullRequests> {
      let free = try_lock_repository(&GitCommandExecutor::new(), &self.path).unwrap().is_some();
      self.asked_unlocked.lock().unwrap().push(free);
      self.merged.merged_since(since)
    }
  }
  let Setup { upstream, clone } = with_lines();
  change_b_and_fixup(&clone);
  let (squash, merged) = squash_under_noreply(&upstream, &clone, "a\nB2\nc\nd\n");
  let provider = LockProbe {
    merged,
    path: path(&clone).to_string(),
    asked_unlocked: std::sync::Mutex::default(),
  };
  let lease = LeaseGuard::any();
  let options = UpdateOptions {
    fetch: false,
    lock_wait: LockWait::default(),
    onto: None,
    lease: &lease,
    keep: &[],
    merged: Some(&provider),
  };
  let result = update_project_with(clone.git_executor(), path(&clone), options, &|_| {}).unwrap();
  assert_eq!(describe(&result.landed), landed_as_squash(&squash, 0));
  assert_eq!(*provider.asked_unlocked.lock().unwrap(), [true]);
}

/// The squash with an edit of the review of `a_squash_with_a_review_edit_of_its_own_lines_still_conflicts_in_the_app`,
/// updated by `brd update`: its session opens the round of the commit with the merge commit of the pull request as its
/// candidate, whose interdiff shows the edit, and which a drop needs the user's yes for (the upstream lacks the change as
/// it is)
#[test]
fn the_round_of_a_pull_request_squashed_with_a_review_edit_names_its_merge_commit_and_asks_the_user() {
  let Setup { upstream, clone } = with_lines();
  change_b_and_fixup(&clone);
  let (squash, merged) = squash_under_noreply(&upstream, &clone, "a\nB2 reviewed\nc\nd\n");
  let lease = LeaseGuard::any();
  let options = UpdateOptions {
    fetch: false,
    lock_wait: LockWait::default(),
    onto: None,
    lease: &lease,
    keep: &[],
    merged: Some(&merged),
  };
  let BdUpdate::Session(outcome) = update_and_resolve(clone.git_executor(), path(&clone), options, None).unwrap() else {
    panic!("no session");
  };
  let SessionOutcome::Round(view) = *outcome else {
    panic!("not a round");
  };
  let twin = view.round.and_then(|round| round.commit.landed_as).unwrap();
  assert_eq!((twin.upstream.as_str(), twin.by), (squash.as_str(), CandidateBy::PullRequest(1)));
  assert_eq!(
    twin.interdiff.upstream_only,
    [PathLines {
      path: "f.txt".to_string(),
      lines: vec!["+B2 reviewed".to_string()]
    }]
  );
  assert!(!twin.is_same(), "{twin:?}");
}
