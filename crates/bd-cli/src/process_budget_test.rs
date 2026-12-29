//! The git processes of the `bd` commands that add work around their core, by subcommand, as
//! `sync_core::process_budget_test` counts the cores: a change that runs fewer processes lowers the numbers here.
//! A command runs on the counting executor of its `RepoContext`, so its own reads count with those of the core.

use crate::fixture_test::{
  EMPTY_GLOBAL_CONFIG, PREFIX, canonical, commit_all, commit_subjects, context_with_the_config_prefix, environment, git, make_lease_idle, repo_with_baseline, repo_with_subjects,
  run_in, write,
};
use crate::remote_fixture_test::{
  AUTH, STACK, Space, auth_remote_moved_back, forking_stack, needs_code_owner, repo_with_remote, robot as robot_json, stack_remote_moved_back, their_fix_on_auth,
};
use crate::{Cli, Command};
use bd_core::context::{RepoContext, RepoOptions, counted_git};
use bd_core::progress::{CommandSteps, DEFAULT_LOCK_WAIT};
use bd_core::sync_command::sync;
use bd_lease::lease_command::{
  LeaseCleanArgs, LeaseContext, LeaseGetArgs, LeaseReclaimArgs, LeaseReturnArgs, lease_clean, lease_get, lease_get_reporting, lease_reclaim, lease_return,
};
use bd_lease::series_command::{
  SeriesArchiveArgs, SeriesDropArgs, SeriesImportArgs, SeriesListArgs, SeriesMaterializeArgs, SeriesMaterializeCommandOutput, SeriesMaterializeStatus, series_archive, series_drop,
  series_import, series_list, series_materialize,
};
use bd_lease::trim_command::{LeaseTrimArgs, lease_trim};
use bd_lease::workspace_command::workspace_with;
use bd_remote::land_command::{LandArgs, LandOutput, land};
use bd_remote::push_command::{PushArgs, push};
use bd_remote::request_review_command::{RequestReviewArgs, request_review};
use bd_remote::robot_command::{RobotArgs, robot};
use bd_remote::robot_stats_command::{RobotStatsArgs, robot_stats};
use bd_remote::safe_push_command::{SafePushArgs, safe_push};
use bd_remote::status::{StatusArgs, status};
use bd_rewrite::check_command::{CheckArgs, check};
use bd_rewrite::commits::commits;
use bd_rewrite::fixup_command::{FixupArgs, fixup};
use bd_rewrite::fold_command::{FoldArgs, fold};
use bd_rewrite::mark_reviewed_command::{MarkReviewedArgs, mark_reviewed};
use bd_rewrite::mark_stats::mark_stats;
use bd_rewrite::move_hunk_command::{MoveHunkArgs, move_hunk};
use bd_rewrite::review_plan_command::{ReviewPlanArgs, ReviewPlanOutput, review_plan};
use bd_rewrite::reword_command::{RewordArgs, reword};
use bd_rewrite::rewrite::{GroupArgs, RestackArgs, RewriteArgs, StackTogetherArgs, TakeOutArgs, UnstackArgs, group, restack, stack_together, take_out, unstack};
use bd_rewrite::squash_command::{SquashArgs, squash};
use bd_update::drop_command::{DropArgs, drop_commits};
use bd_update::pick_command::{PickArgs, PickOutput, pick};
use clap::Parser;
use domain_types::{ProgressReporter, SyncEvent};
use git_executor::git_command_executor::GitCommandExecutor;
use git_ops::lease_slot::STATE_DIR;
#[cfg(unix)]
use lease_pool::host_slots::{HostSlotsParams, LendAnswer, LendRequest, ShrinkOutcome, SlotCheckout, checkout, fill, give_back, give_back_run, lend, shrink, snapshot_run};
use lease_pool::lease::{GetStep, Pool, canonical_path};
use pretty_assertions::assert_eq;
use std::collections::BTreeMap;
use sync_core::sync::{SyncOptions, sync_branches};
use test_utils::fake_executable::fake_executable;
#[cfg(unix)]
use test_utils::git_test_utils::wait_for_maintenance;
use test_utils::git_test_utils::{TestRepo, TestWorktree, append_config};
use test_utils::hermetic_git::HermeticGit;
use test_utils::process_budget::{FIRST_SYNC, NOREPLY_SQUASH_UPDATE, assert_signed_commits, with_added_processes, with_process_deltas};

/// The context `brd --prefix test-user` resolves in `repo`; its executor counts every process of the command
fn context(repo: &TestRepo) -> RepoContext {
  let options = RepoOptions {
    repo: None,
    prefix: Some(PREFIX),
    full_ids: false,
    no_cache: false,
  };
  RepoContext::resolve(&environment(repo.path()), &options).unwrap()
}

/// The command of `context` counted exactly `expected`: `(subcommand, processes)`, sorted by subcommand
#[track_caller]
fn assert_processes(context: &RepoContext, expected: &[(&str, u32)]) {
  assert_git_processes(&context.git, expected);
}

/// `assert_processes` of the counting executor `git`
#[track_caller]
fn assert_git_processes(git: &GitCommandExecutor, expected: &[(&str, u32)]) {
  let counted: Vec<(String, u32)> = git
    .process_stats()
    .expect("a counting executor")
    .by_command()
    .into_iter()
    .map(|(subcommand, stats)| (subcommand, stats.count))
    .collect();
  let expected: Vec<(String, u32)> = expected.iter().map(|(subcommand, count)| ((*subcommand).to_string(), *count)).collect();
  assert_eq!(counted, expected);
}

/// The processes `expected` of a `brd lease return` that found its slot clean, by subcommand: on macOS one more
/// `check-ignore` of what the return changes itself, for the proof of the clean slot (`CleanProof`)
fn of_a_clean_return(expected: &[(&'static str, u32)]) -> Vec<(&'static str, u32)> {
  let mut processes = expected.to_vec();
  if cfg!(target_os = "macos") {
    processes.push(("check-ignore", 1));
    processes.sort_unstable();
  }
  processes
}

/// The processes `expected` of a get that reuses a free slot its return proved clean, by subcommand: on macOS without
/// one `status`, which the replay of the file events since the return spares (`CleanProof`)
fn of_a_proven_get(expected: &[(&'static str, u32)]) -> Vec<(&'static str, u32)> {
  let mut processes = expected.to_vec();
  if cfg!(target_os = "macos") {
    for process in &mut processes {
      if process.0 == "status" {
        process.1 -= 1;
      }
    }
    processes.retain(|process| process.1 > 0);
  }
  processes
}

/// Three commits of two branches, each adding its own file `f<n>.txt`
fn repo_with_branches() -> TestRepo {
  let (repo, _) = repo_with_subjects(&[("README.md", "readme\n")], &["(auth) Add a", "(ui) Add b", "(auth) Add c"]);
  repo
}

/// The git processes of `context` by their subcommand
fn process_counts(context: &RepoContext) -> Vec<(String, u32)> {
  context
    .git
    .process_stats()
    .expect("a counting executor")
    .by_command()
    .into_iter()
    .map(|(command, stats)| (command, stats.count))
    .collect()
}

#[test]
fn stack_together_uses_the_same_number_of_git_processes_as_restack() {
  let repo_with_two_branches = || {
    let (repo, _) = repo_with_subjects(&[("README.md", "readme\n")], &["(alpha) A", "(beta) B"]);
    repo
  };

  let restack_repo = repo_with_two_branches();
  let restack_context = context(&restack_repo);
  restack(
    &restack_context,
    &RestackArgs {
      branch: "beta".to_owned(),
      parent: "alpha".to_owned(),
      rewrite: RewriteArgs::default(),
    },
  )
  .unwrap();
  let restack_process_counts = process_counts(&restack_context);

  let together_repo = repo_with_two_branches();
  let together_context = context(&together_repo);
  stack_together(
    &together_context,
    &StackTogetherArgs {
      branches: vec!["beta".to_owned(), "alpha".to_owned()],
      rewrite: RewriteArgs::default(),
    },
  )
  .unwrap();
  assert_eq!(process_counts(&together_context), restack_process_counts);
}

#[test]
fn take_out_uses_the_same_number_of_git_processes_as_unstack() {
  let stacked = || {
    let (repo, _) = repo_with_subjects(&[("README.md", "readme\n")], &["(alpha) A", "(alpha/beta) B", "(alpha/beta/gamma) C"]);
    repo
  };

  let unstack_repo = stacked();
  let unstack_context = context(&unstack_repo);
  // the unstack of gamma rewrites a subject and writes the stack parents (beta on alpha), as the take out of beta does
  unstack(
    &unstack_context,
    &UnstackArgs {
      branch: "gamma".to_owned(),
      rewrite: RewriteArgs::default(),
    },
  )
  .unwrap();

  let take_out_repo = stacked();
  let take_out_context = context(&take_out_repo);
  take_out(
    &take_out_context,
    &TakeOutArgs {
      branch: "beta".to_owned(),
      rewrite: RewriteArgs::default(),
    },
  )
  .unwrap();
  assert_eq!(process_counts(&take_out_context), process_counts(&unstack_context));
}

/// A build that passes in the shell of `brd check --build` on every OS: `sh -c`, and `cmd` on Windows, which has no `true`
/// unless Git's `usr\bin` is on `PATH`
const PASSING_BUILD: &str = "exit 0";

/// `brd check` of the current grouping with `build` and `build_paths`
fn run_check(repo: &TestRepo, build: Option<&str>, build_paths: &[&str]) -> RepoContext {
  let context = context(repo);
  let args = CheckArgs {
    build: build.map(str::to_string),
    build_paths: build_paths.iter().map(|path| (*path).to_string()).collect(),
    ..CheckArgs::default()
  };
  let output = check(&context, &args).unwrap();
  assert!(output.ok, "{output:?}");
  context
}

/// The processes of `brd check` of the current grouping of `repo_with_branches` after a check wrote the object cache
const WARM_CHECK: [(&str, u32); 7] = [
  ("cat-file", 2),
  ("config", 1),
  ("fast-import", 2),
  ("for-each-ref", 1),
  ("log", 2),
  ("remote", 1),
  ("rev-parse", 2),
];

/// The processes of `brd check` of the current grouping of `repo_with_branches`, with an empty object cache: one
/// `cat-file` reads the blobs of the commits' blocks
const CHECK: [(&str, u32); 8] = [
  ("cat-file", 2),
  ("config", 1),
  ("fast-import", 2),
  ("for-each-ref", 1),
  ("log", 4),
  ("merge-tree", 2),
  ("remote", 1),
  ("rev-parse", 2),
];

/// `processes` with the counts of `changes` set, sorted by subcommand
fn changed<'a>(processes: &[(&'a str, u32)], changes: &[(&'a str, u32)]) -> Vec<(&'a str, u32)> {
  let mut all: BTreeMap<&str, u32> = processes.iter().copied().collect();
  all.extend(changes.iter().copied());
  all.into_iter().collect()
}

/// `brd check` of the current grouping, with an empty object cache
#[test]
fn a_check() {
  let repo = repo_with_branches();
  let context = run_check(&repo, None, &[]);
  assert_processes(&context, &CHECK);
}

/// `brd check` with the branch prefix of the repository's config (no `--prefix`): the one `git config` of the context
/// names the prefix, and the session takes the settings from it (`CheckSession::open_on`), so the check runs the
/// processes of `a_check`
#[test]
fn a_check_with_the_prefix_of_the_config() {
  let repo = repo_with_branches();
  let context = context_with_the_config_prefix(&repo);
  let output = check(&context, &CheckArgs::default()).unwrap();
  assert!(output.ok, "{output:?}");
  assert_processes(&context, &CHECK);
}

/// `brd commits` with the branch prefix of the repository's config: the one `git config` of the context names the
/// prefix and the symbol setting
#[test]
fn commits_with_the_prefix_of_the_config() {
  let repo = repo_with_branches();
  let context = context_with_the_config_prefix(&repo);
  // the arguments of `brd commits`, with the defaults of its flags
  let Command::Commits(args) = Cli::parse_from(["brd", "commits"]).command else {
    unreachable!("brd commits parses as Command::Commits")
  };
  let output = commits(&context, &args).unwrap();
  assert_eq!(output.commits.len(), 3);
  assert_processes(
    &context,
    &[
      ("cat-file", 2),
      ("check-attr", 1),
      ("config", 1),
      ("for-each-ref", 1),
      ("log", 2),
      ("remote", 1),
      ("rev-parse", 2),
    ],
  );
}

/// `brd commits` of a TypeScript change whose `tsconfig.json` extends another configuration: a `tsconfig*.json` of a
/// directory above the changed file (`../tsconfig.base`, tried as is first, then read as `../tsconfig.base.json`) is in
/// the batch of the summaries, so the chain costs no process beside a configuration that extends none; any other is
/// read in one `cat-file` more, by its blob beside the file (`./base.json`) or by its path at HEAD in another directory
#[test]
fn commits_read_the_configuration_a_tsconfig_extends_in_one_batch_more_but_a_tsconfig_above_the_files() {
  let processes = |tsconfig: &str| {
    let repo = repo_with_baseline(&[
      ("tsconfig.base.json", "{ \"compilerOptions\": { \"paths\": { \"@/*\": [\"web/src/*\"] } } }\n"),
      ("config/tsconfig.json", "{ \"compilerOptions\": { \"paths\": { \"@/*\": [\"../web/src/*\"] } } }\n"),
      ("web/base.json", "{ \"compilerOptions\": { \"paths\": { \"@/*\": [\"./src/*\"] } } }\n"),
      ("web/tsconfig.json", tsconfig),
    ]);
    commit_each(&repo, [("web/src/a.ts", "export const a = 1;\n".to_string())]);
    let context = context(&repo);
    let Command::Commits(args) = Cli::parse_from(["brd", "commits"]).command else {
      unreachable!("brd commits parses as Command::Commits")
    };
    assert_eq!(commits(&context, &args).unwrap().commits.len(), 1);
    context
      .git
      .process_stats()
      .expect("a counting executor")
      .by_command()
      .into_iter()
      .map(|(subcommand, stats)| (subcommand, stats.count))
      .collect::<BTreeMap<String, u32>>()
  };
  let alone = processes("{ \"compilerOptions\": { \"paths\": { \"@/*\": [\"./src/*\"] } } }\n");
  assert_eq!(processes("{ \"extends\": \"../tsconfig.base\" }\n"), alone);
  for tsconfig in ["{ \"extends\": \"./base.json\" }\n", "{ \"extends\": \"../config/tsconfig.json\" }\n"] {
    let mut other = processes(tsconfig);
    *other.get_mut("cat-file").unwrap() -= 1;
    assert_eq!(other, alone, "{tsconfig}");
  }
}

/// `brd commits --mark-stats`: the commits ahead of the baseline as `brd commits` lists them, then each commit as a
/// view reads it: the list of its files and one read of its blobs. Of a range, its two ends and one walk instead of
/// the grouping; the range whole is one list and one read
#[test]
fn mark_stats_read_the_files_and_the_blobs_of_each_commit_once() {
  // each form in a repository of its own: the object cache of the first would answer the lists of the next
  let stats = |args: &[&str]| {
    let repo = repo_with_branches();
    let context = context_with_the_config_prefix(&repo);
    let Command::Commits(args) = Cli::parse_from([&["brd", "commits", "--mark-stats"], args].concat()).command else {
      unreachable!("brd commits parses as Command::Commits")
    };
    let output = mark_stats(&context, &args.marks).unwrap();
    (context, output.subjects)
  };
  // the grouping of `brd commits`, and a `diff-tree` and a `cat-file` for each of the three commits
  let (context, subjects) = stats(&[]);
  assert_eq!(subjects, 3);
  assert_processes(
    &context,
    &[
      ("cat-file", 4),
      ("config", 1),
      ("diff-tree", 3),
      ("for-each-ref", 1),
      ("log", 1),
      ("remote", 1),
      ("rev-parse", 2),
    ],
  );
  // a range: its two ends and one walk, no grouping
  let (context, subjects) = stats(&["--range", "origin/master..HEAD"]);
  assert_eq!(subjects, 3);
  assert_processes(&context, &[("cat-file", 3), ("config", 1), ("diff-tree", 3), ("rev-list", 1), ("rev-parse", 3)]);
  // the range whole: one list of its files, one read of their blobs
  let (context, subjects) = stats(&["--range", "origin/master..HEAD", "--whole"]);
  assert_eq!(subjects, 1);
  assert_processes(&context, &[("cat-file", 1), ("config", 1), ("diff-tree", 1), ("rev-parse", 3)]);
}

/// `brd check --build` of two paths, which the tree of each branch is extracted with: one `archive` per branch, one
/// `cat-file` for which paths each tree has
#[test]
fn a_check_with_a_build() {
  let repo = repo_with_branches();
  let context = run_check(&repo, Some(PASSING_BUILD), &["f0.txt", "f1.txt"]);
  assert_processes(&context, &changed(&CHECK, &[("archive", 2), ("cat-file", 3)]));
}

/// `brd check --build` again on the same trees: the passes are cached, so no `archive`; the one `cat-file` that reads the
/// tree ids for the key, over what a warm check without a build runs
#[test]
fn a_warm_check_with_a_build() {
  let repo = repo_with_branches();
  run_check(&repo, Some(PASSING_BUILD), &[]);
  let warm = run_check(&repo, None, &[]);
  assert_processes(&warm, &WARM_CHECK);
  let context = run_check(&repo, Some(PASSING_BUILD), &[]);
  assert_processes(&context, &changed(&WARM_CHECK, &[("cat-file", 3)]));
}

/// A reporter that drops the events
#[derive(Clone)]
struct Discard;

impl ProgressReporter for Discard {
  fn send(&self, _event: SyncEvent) -> anyhow::Result<()> {
    Ok(())
  }
}

/// `brd sync` with the branch prefix of the repository's config (no `--prefix`): the processes of the core
/// (`sync_branches` of the same repository), nothing else: the `rev-parse` of the context's directories takes the
/// place of the core's (`with_dirs_of`), in which the guards find the markers of an operation in progress and the
/// facts `FETCH_HEAD` and the landed state. The lock is taken in the common git directory the context resolved; the one `git config`
/// of the context reads the prefix, and the sync takes the settings and the descriptions from it
#[test]
fn a_sync_with_the_prefix_of_the_config() {
  // the global config of brd in a test, so that the core reads the settings brd reads
  let core = GitCommandExecutor::new().with_env("GIT_CONFIG_GLOBAL", EMPTY_GLOBAL_CONFIG).with_process_stats("core");
  let core_repo = repo_with_branches();
  let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap();
  runtime
    .block_on(sync_branches(&core, core_repo.path().to_str().unwrap(), PREFIX, Discard, SyncOptions::default()))
    .unwrap();
  let core: Vec<(String, u32)> = core
    .process_stats()
    .unwrap()
    .by_command()
    .into_iter()
    .map(|(subcommand, stats)| (subcommand, stats.count))
    .collect();
  let core: Vec<(&str, u32)> = core.iter().map(|(subcommand, count)| (subcommand.as_str(), *count)).collect();

  let repo = repo_with_branches();
  let context = context_with_the_config_prefix(&repo);
  let output = sync(&context).unwrap();
  assert_eq!(output.branches.len(), 2);
  assert_processes(&context, &core);
}

/// `brd status` of the synced branches: HEAD, the grouping, whose one listing has the virtual tips too, the stack
/// setting and the descriptions from the one `git config` of the command, and the remotes of the command (`remote -v`),
/// which the listing and the push URL of `origin` share: whether Patronus is asked what merged Safe Pushes landed
/// (`landed_by`); off Patronus here
#[test]
fn a_status() {
  let repo = repo_with_branches();
  sync(&context(&repo)).unwrap();
  let context = context(&repo);
  let output = status(&context, &StatusArgs::default(), &environment(repo.path())).unwrap();
  assert_eq!(output.branch_count, 2);
  assert_processes(
    &context,
    &[("cat-file", 1), ("config", 1), ("for-each-ref", 1), ("log", 1), ("remote", 1), ("rev-parse", 2)],
  );
}

/// `brd status` of a stack that forks: its stack branch is read from the listing and the object cache, without a git
/// process of its own
#[test]
fn a_status_of_a_forking_stack() {
  let (repo, _) = repo_with_subjects(&[("README.md", "readme\n")], &["(auth) Add a", "(auth/login) Add b", "(auth/session) Add c"]);
  sync(&context(&repo)).unwrap();
  let context = context(&repo);
  let output = status(&context, &StatusArgs::default(), &environment(repo.path())).unwrap();
  assert_eq!(output.stacks.len(), 1);
  assert_processes(
    &context,
    &[("cat-file", 1), ("config", 1), ("for-each-ref", 1), ("log", 1), ("remote", 1), ("rev-parse", 2)],
  );
}

/// `brd push --dry-run auth` to a local bare remote: the sync, then the push it asks the remote about. The push takes the
/// stack, the tips, the remote tips, the remotes and the descriptions from the sync's report, the push URL of `origin`
/// (for the Space and the GitHub repository) from the remotes of the command, which the sync took (`remote -v`, one
/// `remote` for both), and the GitHub repository from the sync's report (`SyncReport::github`: no Space settings of a
/// remote off Patronus); besides the push only the size check of the files the push adds (`log` and `cat-file`; the limit
/// is the sync's `config`; no remote status walk: the branches have no remote branch, their commits are the ones the
/// sync built). A dry run moves nothing, so it reads no witness of its plan: the tips and the leases are the
/// ones the plan was decided on
#[test]
fn a_push() {
  let (repo, _remote) = repo_with_remote(&["(auth) Add login", "(ui) Add form"]);
  let context = context(&repo);
  let args = PushArgs {
    branches: vec!["auth".to_string()],
    all: false,
    yes: false,
    with_children: false,
    alone: false,
    force: false,
    expect_remote: None,
    remote: None,
    dry_run: true,
    restart_running: false,
    unapplied: false,
    rebased: false,
    allow_generated_merged_by_words: false,
  };
  push(&context, &args, &environment(repo.path())).unwrap();
  assert_processes(
    &context,
    &[
      ("cat-file", 2),
      ("config", 1),
      ("fast-import", 3),
      ("for-each-ref", 1),
      ("log", 3),
      ("merge-base", 1),
      ("merge-tree", 1),
      ("notes", 1),
      ("push", 1),
      ("remote", 1),
      ("rev-parse", 1),
      ("show-ref", 1),
      ("symbolic-ref", 1),
      ("update-ref", 2),
      ("var", 1),
    ],
  );
}

/// `brd push auth` over a remote branch someone moved back to an older commit of the branch since the sync: the witness of
/// its plan, the tip of the branch read before the repository lock and again under it (one `for-each-ref` each, the
/// lock held for that read and the freeze only; each push that goes checks its remote-tracking ref, one `for-each-ref`),
/// then the refused push fetches it (into a temporary ref, its
/// remote-tracking ref moved from the tip read before: one `for-each-ref` and one `update-ref`) and computes what it
/// has now, then the push again over it, once, and nothing else (D4)
#[test]
fn a_push_over_a_moved_remote() {
  let (repo, remote) = repo_with_remote(&["(auth) Add login"]);
  auth_remote_moved_back(&repo, &remote);

  let context = context(&repo);
  let args = PushArgs {
    branches: vec!["auth".to_string()],
    ..PushArgs::default()
  };
  let output = push(&context, &args, &environment(repo.path())).unwrap();
  assert!(output.branches[0].pushed_over);
  // the sync, the witness twice, the refused push, its fetch and the status of what the remote has now, then the push
  // again; each push checks the size of what it adds first (`log`, `cat-file`)
  assert_processes(
    &context,
    &[
      ("cat-file", 3),
      ("config", 1),
      ("fast-import", 2),
      ("fetch", 1),
      ("for-each-ref", 6),
      ("log", 6),
      ("merge-base", 1),
      ("notes", 1),
      ("push", 2),
      ("reflog", 2),
      ("remote", 1),
      ("rev-list", 4),
      ("rev-parse", 1),
      ("show-ref", 1),
      ("symbolic-ref", 1),
      ("update-ref", 2),
      ("var", 1),
    ],
  );
}

/// `brd push --dry-run env --alone` on Space while the Safe Push of auth runs, started before a restack placed the new
/// root env below auth: the sync of branches it built already (no build), the push and its size check (`log`,
/// `cat-file`), and what the robot's commit lands of the branches as they are now, one `cat-file --batch-check` of its
/// commit and the virtual branch and the two walks against it (`robot_spans`); a robot at the tip the sync left needs
/// none of them
#[test]
fn a_push_beside_a_robot_started_before_a_restack() {
  let space = Space::new(&["(auth) Add auth"]);
  run_in(&space.repo, &["sync"]);
  space.set_robots(vec![robot_json("auth-robot", "RUNNING", "auth", &space.local_tip(AUTH))]);
  write(&space.repo, "env.txt", "env\n");
  commit_all(&space.repo, "(env) Add env", 1_700_000_900);
  for args in [&["restack", "auth", "env"][..], &["sync"]] {
    let (exit_code, output) = run_in(&space.repo, args);
    assert_eq!(exit_code, 0, "{output}");
  }

  let environment = space.environment();
  let context = space_context(&environment);
  let args = PushArgs {
    branches: vec!["env".to_string()],
    all: false,
    yes: false,
    with_children: false,
    alone: true,
    force: false,
    expect_remote: None,
    remote: None,
    dry_run: true,
    restart_running: false,
    unapplied: false,
    rebased: false,
    allow_generated_merged_by_words: false,
  };
  push(&context, &args, &environment).unwrap();
  assert_processes(
    &context,
    &[
      ("cat-file", 4),
      ("config", 1),
      ("for-each-ref", 1),
      ("log", 5),
      ("merge-base", 1),
      ("push", 1),
      ("remote", 1),
      ("rev-list", 2),
      ("rev-parse", 1),
      ("symbolic-ref", 1),
    ],
  );
}

/// `brd fold`: the guards and the plan of the command, whose range the squash of the fixups takes (one listing of the
/// commits ahead), then the squash, which reads the witness of HEAD under the lock
#[test]
fn a_fold() {
  let (repo, _) = repo_with_subjects(&[("README.md", "readme\n")], &["(auth) Add a", "(ui) Add b", "fixup! (auth) Add a"]);
  let context = context(&repo);
  let args = FoldArgs {
    branch: None,
    expect_head: None,
    dry_run: false,
  };
  let output = fold(&context, &args, None).unwrap();
  assert_eq!(output.folded.len(), 1);
  assert_processes(
    &context,
    &[
      ("cat-file", 2),
      ("config", 1),
      ("fast-import", 1),
      ("for-each-ref", 2),
      ("log", 3),
      ("merge-tree", 1),
      ("remote", 1),
      ("replay", 1),
      ("rev-parse", 4),
      ("symbolic-ref", 1),
      ("update-ref", 1),
      ("var", 1),
    ],
  );
}

/// The processes of a squash on the detached HEAD of a lease (`a_squash_in_a_lease`), and of a fold with the
/// `rev-parse` of HEAD that its range reads: the published refs beside the home branch (`remote`, the `for-each-ref` of
/// its upstream and the one of the candidates), the commits ahead of them (one `log`), the history with its notes, the
/// merges and the replay, one `fast-import`, the witness under the lock and the move of HEAD itself
fn squash_in_a_lease(rev_parse: u32) -> [(&'static str, u32); 12] {
  [
    ("cat-file", 2),
    ("config", 1),
    ("fast-import", 1),
    ("for-each-ref", 3), // the upstream and the published refs; the witness of HEAD under the lock
    ("log", 3),
    ("merge-tree", 1),
    ("remote", 1),
    ("replay", 1),
    ("rev-parse", rev_parse),
    ("symbolic-ref", 1),
    ("update-ref", 1),
    ("var", 1),
  ]
}

/// `brd fold` in a lease of the pool, on its detached HEAD: the commits ahead of its home branch and of the published refs
/// (its upstream, `master` and `main` of every remote: `remote` and two `for-each-ref`) come from one `log`, with no
/// baseline to look for (no `@{u}`), and the move of HEAD itself is the one ref transaction
#[test]
fn a_fold_in_a_lease() {
  let (repo, ids) = repo_with_subjects(&[("README.md", "readme\n")], &["Landed", "(auth) Add a", "(ui) Add b", "fixup! (auth) Add a"]);
  repo.git(&["branch", "home", &ids[0]]);
  repo.git(&["checkout", "-q", "--detach"]);
  let context = context(&repo);
  let output = fold(&context, &FoldArgs::default(), Some("refs/heads/home")).unwrap();
  assert_eq!(output.folded.len(), 1);
  assert_processes(&context, &squash_in_a_lease(3));
}

/// `brd squash` in a lease of the pool, on its detached HEAD: the commits ahead of its home branch and of the published
/// refs (`remote`, two `for-each-ref`) from one `log`, no baseline to look for, and the move of HEAD itself
#[test]
fn a_squash_in_a_lease() {
  let (repo, ids) = repo_with_subjects(&[("README.md", "readme\n")], &["Landed", "(auth) Add a", "(ui) Add b", "(auth) Fix a"]);
  repo.git(&["branch", "home", &ids[0]]);
  repo.git(&["checkout", "-q", "--detach"]);
  let context = context(&repo);
  let args = SquashArgs {
    into: ids[1].clone(),
    commits: vec![ids[3].clone()],
    ..SquashArgs::default()
  };
  let output = squash(&context, &args, Some("refs/heads/home")).unwrap();
  assert_eq!(output.rebuilt_branches, ["auth", "ui"]);
  assert_processes(&context, &squash_in_a_lease(2));
}

/// `brd drop` in a lease of the pool, on its detached HEAD: the commits ahead of its home branch and of the published refs
/// (`remote`, two `for-each-ref`) from one `log`, no baseline to look for, then the drop, whose files follow the move of HEAD itself (the guarded move: the mark of
/// the pending files and its delete, `read-tree` and `update-index` of the dry run and of the move)
#[test]
fn a_drop_in_a_lease() {
  let (repo, ids) = repo_with_subjects(&[("README.md", "readme\n")], &["Landed", "(auth) Add a", "(ui) Add b"]);
  repo.git(&["branch", "home", &ids[0]]);
  repo.git(&["checkout", "-q", "--detach"]);
  let context = context(&repo);
  let args = DropArgs {
    commits: vec![ids[1].clone()],
    expect_head: None,
    dry_run: false,
  };
  let output = drop_commits(&context, &args, Some("refs/heads/home")).unwrap();
  assert_eq!(output.dropped.len(), 1);
  assert_processes(
    &context,
    &[
      ("cat-file", 1),
      ("config", 1),
      ("diff-tree", 1),
      ("for-each-ref", 3), // the upstream and the published refs; the witness of HEAD under the lock
      ("log", 3),
      ("read-tree", 2),
      ("remote", 1),
      ("replay", 1),
      ("rev-parse", 2),
      ("symbolic-ref", 2),
      ("update-index", 2),
      ("update-ref", 2),
    ],
  );
}

/// `brd fixup` of a staged change: the guards, the commits ahead (the baseline, one `log`), the tree of a copy of the
/// index (`write-tree`), the author and the committer (`var`), one `fast-import` of the commit, then under the lock the
/// witness of HEAD and one ref transaction
#[test]
fn a_fixup() {
  let (repo, ids) = repo_with_subjects(&[("README.md", "readme\n")], &["(auth) Add a", "(ui) Add b"]);
  write(&repo, "a.txt", "a fixed\n");
  repo.git(&["add", "a.txt"]);
  let context = context(&repo);
  let args = FixupArgs {
    target: ids[0].clone(),
    ..FixupArgs::default()
  };
  let output = fixup(&context, &args, None).unwrap();
  assert_eq!(output.subject, "(auth) fixup! Add a");
  assert_processes(
    &context,
    &[
      ("config", 1),
      ("fast-import", 1),
      ("for-each-ref", 2), // the baseline; the witness of HEAD under the lock
      ("log", 1),
      ("remote", 1),
      ("rev-parse", 3),
      ("symbolic-ref", 1),
      ("update-ref", 1),
      ("var", 2), // the author and the committer
      ("write-tree", 1),
    ],
  );
}

/// `brd squash` after a sync: the guards, the commits ahead and their grouping (the selection), then the squash, which
/// reads its history with the mapping notes and writes the notes of the commit after the squashed ones (`notes get-ref`
/// and one `fast-import`) before the move, under the lock with the witness of HEAD
#[test]
fn a_squash() {
  let (repo, ids) = repo_with_subjects(&[("README.md", "readme\n")], &["(auth) Add a", "(ui) Add b", "(auth) Fix a", "(docs) Add d"]);
  sync(&context(&repo)).unwrap();
  let context = context(&repo);
  let args = SquashArgs {
    into: ids[0].clone(),
    commits: vec![ids[2].clone()],
    ..SquashArgs::default()
  };
  let output = squash(&context, &args, None).unwrap();
  assert_eq!(output.rebuilt_branches, ["auth", "ui"]);
  assert_processes(
    &context,
    &[
      ("cat-file", 2), // the stores of the grouping; the squashed commit
      ("config", 1),
      ("fast-import", 2),  // the squashed commit; the carried notes
      ("for-each-ref", 2), // the baseline; the witness of HEAD under the lock
      ("log", 3),          // the commits ahead; the history with its notes; the new one with its trees
      ("merge-tree", 1),
      ("notes", 1),
      ("remote", 1),
      ("replay", 2),
      ("rev-parse", 3),
      ("symbolic-ref", 1),
      ("update-ref", 1),
      ("var", 1),
    ],
  );
}

/// `brd reword` of the oldest of three commits: the regroup's snapshot and one `fast-import` of the recreated commits,
/// then under the lock the witness of the snapshot's refs and one ref transaction
#[test]
fn a_reword() {
  let (repo, ids) = repo_with_subjects(
    &[("README.md", "readme\n")],
    &["(auth) Add a with a subject that is far too long", "(ui) Add b", "(auth) Add c"],
  );
  let context = context(&repo);
  let args = RewordArgs {
    commit: Some(ids[0].clone()),
    message: None,
    message_file: None,
    subject: Some("(auth) Add a".to_string()),
    plan: None,
    rewrite: RewriteArgs::default(),
  };
  let output = reword(&context, &args, None).unwrap();
  assert_eq!(output.rewritten, 1);
  assert_processes(
    &context,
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

/// `brd reword` in a lease of the pool, on its detached HEAD: the commits ahead of its home branch and of the published
/// refs (`remote`, two `for-each-ref`) come from one `log`, with no baseline to look for (no `@{u}`), and the move of
/// HEAD itself is the one ref transaction
#[test]
fn a_reword_in_a_lease() {
  let (repo, ids) = repo_with_subjects(&[("README.md", "readme\n")], &["Landed", "Add a with a subject that is far too long", "Add b"]);
  repo.git(&["branch", "home", &ids[0]]);
  repo.git(&["checkout", "-q", "--detach"]);
  let context = context(&repo);
  let args = RewordArgs {
    commit: Some(ids[1].clone()),
    message: None,
    message_file: None,
    subject: Some("Add a".to_string()),
    plan: None,
    rewrite: RewriteArgs::default(),
  };
  let output = reword(&context, &args, Some("refs/heads/home".to_string())).unwrap();
  assert_eq!(output.rewritten, 1);
  assert_processes(
    &context,
    &[
      ("cat-file", 2),
      ("config", 1),
      ("fast-import", 1),
      ("for-each-ref", 3), // the upstream and the published refs; the witness of HEAD under the lock
      ("log", 2),
      ("remote", 1),
      ("rev-parse", 3),
      ("update-ref", 1),
    ],
  );
}

/// `brd mark-reviewed auth` after a sync, whatever the number of branches and of reviewed pairs: the baseline
/// (`remote`, the `@{u}` probe, a `for-each-ref` of its candidates without an upstream), one `for-each-ref` of the
/// reviewed refs with the branches, one `merge-base` of the tip and the baseline, and one ref transaction that also
/// prunes the pair of a branch that is gone
#[test]
fn a_mark_reviewed() {
  let repo = repo_with_branches();
  sync(&context(&repo)).unwrap();
  let args = MarkReviewedArgs {
    branch: "ui".to_string(),
    base: None,
  };
  mark_reviewed(&context(&repo), &args).unwrap();
  git(&repo, &["branch", "-D", "test-user/virtual/ui"]);
  let context = context(&repo);
  let args = MarkReviewedArgs {
    branch: "auth".to_string(),
    base: None,
  };
  let output = mark_reviewed(&context, &args).unwrap();
  assert_eq!((output.changed, output.pruned), (true, 1));
  assert_processes(&context, &[("for-each-ref", 2), ("merge-base", 1), ("remote", 1), ("rev-parse", 2), ("update-ref", 1)]);
}

/// `brd mark-reviewed auth --base <commit>` (a stack parent): no baseline, so one `for-each-ref`, the `rev-parse
/// --verify` of a base that names no branch, one `merge-base` and one ref transaction; a base that names a branch costs
/// no `rev-parse` (its tip is in the listing)
#[test]
fn a_mark_reviewed_on_a_base() {
  let repo = repo_with_branches();
  sync(&context(&repo)).unwrap();
  let base = git(&repo, &["rev-parse", "origin/master"]);
  let context = context(&repo);
  let args = MarkReviewedArgs {
    branch: "auth".to_string(),
    base: Some(base),
  };
  let output = mark_reviewed(&context, &args).unwrap();
  assert!(output.changed);
  assert_processes(&context, &[("for-each-ref", 1), ("merge-base", 1), ("rev-parse", 2), ("update-ref", 1)]);
}

/// `brd review-plan auth --since-reviewed` after a mark, an amend of the reviewed `(auth) Add c` and a new commit on top:
/// a fixed number of git processes, whatever the number of commits: the baseline (`remote`, the `@{u}` probe, a `for-each-ref` of its candidates), one `for-each-ref` of the reviewed refs
/// with the branches, one `merge-base`, one `rev-list` per side, one `diff-tree` with one `patch-id` for the changed
/// lines of the commits that are not the same on both sides, and one `diff-tree` for the interdiff of the rewritten
/// ones; then for the API and the files one `diff-tree` from the reviewed change carried onto the base (the reviewed tip
/// on the same base) to the tip and one `cat-file` of their blobs (text files: no summary to read, and their modules
/// are accio's, `accio modules`, no git); and one `diff-tree` of that scope for what it leaves to read (`reading`), whose
/// blobs the `cat-file` reads
#[test]
fn a_review_plan_since_the_review() {
  let repo = amended_since_the_review();
  write(&repo, "f3.txt", "(auth) Add d");
  commit_all(&repo, "(auth) Add d", 1_700_000_400);

  let (context, states, carried) = plan_since_the_review(&repo);
  assert_eq!(states, ["Rewritten", "Added"]);
  assert!(carried);
  assert_processes(&context, SINCE_THE_REVIEW);
}

/// The processes of `brd review-plan auth --since-reviewed` after an amend on the same base: the reviewed tip is the
/// reviewed change carried onto it, and the diff from it to the tip one `diff-tree`
const SINCE_THE_REVIEW: &[(&str, u32)] = &[
  ("cat-file", 1),
  ("check-attr", 1),
  ("diff-tree", 4),
  ("for-each-ref", 2),
  ("merge-base", 1),
  ("patch-id", 1),
  ("remote", 1),
  ("rev-list", 2),
  ("rev-parse", 2),
];

/// `brd review-plan auth --since-reviewed` after an amend and a move of the baseline: the reviewed change carried onto the
/// new base adds one `merge-tree` and one `fast-import`
#[test]
fn a_review_plan_since_the_review_on_a_moved_baseline() {
  let repo = amended_since_the_review();
  let tree = git(&repo, &["rev-parse", "origin/master^{tree}"]);
  let moved = git(&repo, &["commit-tree", &tree, "-p", "origin/master", "-m", "Move the baseline"]);
  git(&repo, &["update-ref", "refs/remotes/origin/master", &moved]);
  repo.rebase("origin/master").unwrap();

  let (context, states, carried) = plan_since_the_review(&repo);
  assert_eq!(states, ["Rewritten"]);
  assert!(carried);
  assert_processes(&context, &with_more(SINCE_THE_REVIEW, &[("fast-import", 1), ("merge-tree", 1)]));
}

/// `repo_with_branches` synced, `auth` marked reviewed, then its `(auth) Add c` amended in the working branch
fn amended_since_the_review() -> TestRepo {
  let repo = repo_with_branches();
  sync(&context(&repo)).unwrap();
  let mark = MarkReviewedArgs {
    branch: "auth".to_string(),
    base: None,
  };
  mark_reviewed(&context(&repo), &mark).unwrap();
  write(&repo, "f2.txt", "(auth) Add c, amended");
  git(&repo, &["add", "-A"]);
  repo.commit_with(&["--amend", "--no-edit"], &[("GIT_COMMITTER_DATE", "1700000300 +0000")]);
  repo
}

/// A sync, then `brd review-plan auth --since-reviewed` in a new context: the context, whose processes it counted, the
/// states of the commits since the review, and whether the scope is carried
fn plan_since_the_review(repo: &TestRepo) -> (RepoContext, Vec<String>, bool) {
  sync(&context(repo)).unwrap();
  let context = context(repo);
  let args = ReviewPlanArgs {
    subject: "auth".to_string(),
    base: None,
    since_reviewed: true,
    concern_edges: None,
  };
  let interdiff = review_plan(&context, &args).unwrap().interdiff.unwrap();
  let states = interdiff.commits.iter().map(|commit| format!("{:?}", commit.state)).collect();
  (context, states, interdiff.scope.is_some_and(|scope| scope.carried))
}

/// The plan of a commit shown alone, as the app reads it, with its reviewed commit (`ReviewSubject::Commit::reviewed`):
/// one `rev-list` of both messages more than without it, and its story marks how its message changed
#[test]
fn a_review_plan_of_a_commit_with_its_reviewed_one() {
  let repo = repo_with_branches();
  let reviewed = git(&repo, &["rev-parse", "HEAD"]);
  repo.commit_with(
    &["--amend", "-m", "(auth) Add c\n\nThe body of c says more now."],
    &[("GIT_COMMITTER_DATE", "1700000300 +0000")],
  );
  let head = git(&repo, &["rev-parse", "HEAD"]);
  let plan_of = |reviewed: Option<&str>| {
    let context = context(&repo);
    let params = review_plan::ReviewPlanParams {
      repository_path: repo.path_str().to_string(),
      subject: review_plan::ReviewSubject::Commit {
        id: head.clone(),
        reviewed: reviewed.map(str::to_string),
      },
      since_reviewed: false,
      concern_edges: review_plan::concerns::ConcernEdges::default(),
    };
    let cache = object_cache::cache::ObjectCache::disabled();
    let sources = review_plan::PlanSources {
      cache: &cache,
      file_diffs: context.file_diffs(),
      index: None,
    };
    let plan = review_plan::review_plan_core(&context.git, sources, &context.prefix, &params).unwrap();
    let counted: Vec<(&'static str, u32)> = context
      .git
      .process_stats()
      .unwrap()
      .by_command()
      .into_iter()
      .map(|(subcommand, stats)| (&*subcommand.leak(), stats.count))
      .collect();
    (counted, plan.steps.commits.first().is_some_and(|commit| commit.change.is_some()))
  };
  let (alone, marked) = plan_of(None);
  assert!(!marked);
  let (with_reviewed, marked) = plan_of(Some(&reviewed));
  assert!(marked);
  assert_eq!(with_reviewed, with_more(&alone, &[("rev-list", 1)]));
}

/// The review of the commits of the branch above the baseline, `origin/master..HEAD`
fn range_to_head() -> ReviewPlanArgs {
  ReviewPlanArgs {
    subject: "origin/master..HEAD".to_string(),
    base: None,
    since_reviewed: false,
    concern_edges: None,
  }
}

/// A commit of `(auth)` per file of `files` that writes its text, 100 seconds apart
fn commit_each<'a>(repo: &TestRepo, files: impl IntoIterator<Item = (&'a str, String)>) {
  for (number, (path, text)) in files.into_iter().enumerate() {
    write(repo, path, text);
    commit_all(repo, &format!("(auth) Change {path}"), 1_700_000_100 + i64::try_from(number).unwrap() * 100);
  }
}

/// `brd review-plan` of a range of seven Kotlin commits, the same for four: one `rev-parse --verify` per rev, one
/// `rev-list` of the commits, one `log` of their changes, one `check-attr` of the files the attributes may mark
/// generated (every plan has it, whatever the number of files), one `diff-tree` of the range and one `cat-file` of its
/// blobs for what the pair leaves to read (`reading`), whose texts the summaries then find in memory, and the reads of
/// the syntax summaries (`read_symbol_input`: the trees above the files, one `rev-parse`); accio asks no git, and the
/// dependency order of the files, each using the type of the next, comes from those summaries
#[test]
fn a_review_plan_of_a_range() {
  let repo = repo_with_baseline(&[("README.md", "readme\n")]);
  for (number, name) in ["login", "logout", "session", "token", "user", "group", "role"].iter().enumerate() {
    let next = number + 1;
    write(
      &repo,
      &format!("src/a/{name}.kt"),
      format!("package a{number}\n\nimport a{next}.C{next}\n\nclass C{number}(val next: C{next}?)\n"),
    );
    commit_all(&repo, &format!("(auth) Add {name}"), 1_700_000_100 + i64::try_from(number).unwrap() * 100);
  }

  let context = context(&repo);
  let args = range_to_head();
  let output = review_plan(&context, &args).unwrap();
  assert_eq!(output.api.len(), 7);
  assert_eq!(output.order.first().map(String::as_str), Some("src/a/role.kt"));
  assert_processes(
    &context,
    &[("cat-file", 2), ("check-attr", 1), ("diff-tree", 1), ("log", 1), ("rev-list", 1), ("rev-parse", 3)],
  );
}

/// A repository whose baseline has `manifest` (when any) and four source files of `extension` from `source` (by the
/// name of the file), then a commit per file: a changed import, an indent, the code twice. A plan of it on a new
/// context (a new `FileDiffs` memory), then on another one, each with the mechanical kind of each file; the contexts,
/// which counted their processes. Each lists the range once more for its `reading` (one `diff-tree`: a range is never in
/// the object cache), whose blobs the first reads in the `cat-file` the texts of the plan then find in memory
fn modified_files_plans(extension: &str, manifest: Option<(&str, &str)>, source: impl Fn(&str) -> String, edits: [(&str, &str); 2]) -> [RepoContext; 2] {
  let names = ["login", "logout", "session", "token"];
  let files: Vec<(String, String)> = names.iter().map(|name| (format!("src/{name}.{extension}"), source(name))).collect();
  let refs: Vec<(&str, &str)> = files.iter().map(|(path, text)| (path.as_str(), text.as_str())).chain(manifest).collect();
  let repo = repo_with_baseline(&refs);
  let edited = files.iter().enumerate().map(|(number, (path, text))| {
    let (from, to) = match number {
      0 | 1 => edits[number],
      _ => ("run", "start"),
    };
    (path.as_str(), text.replace(from, to))
  });
  commit_each(&repo, edited);
  let args = range_to_head();
  let expected = [
    serde_json::json!("importsOnly"),
    serde_json::json!("whitespace"),
    serde_json::Value::Null,
    serde_json::Value::Null,
  ];
  [context(&repo), context(&repo)].map(|context| {
    let output = review_plan(&context, &args).unwrap();
    let mut kinds: Vec<(String, serde_json::Value)> = output.files.into_iter().map(|file| (file.path, serde_json::json!(file.mechanical))).collect();
    kinds.retain(|(path, _)| path.starts_with("src/"));
    kinds.sort_by(|a, b| a.0.cmp(&b.0));
    let kinds: Vec<serde_json::Value> = kinds.into_iter().map(|(_, kind)| kind).collect();
    assert_eq!(kinds, expected);
    context
  })
}

/// `brd review-plan` of a range of four commits that modify source files: the text of their hunks makes the mechanical
/// kinds. The first plan reads the diffs itself, so that text is in memory: no process more than
/// `a_review_plan_of_a_range`. A second plan, a new process, finds the diffs and the summaries in the object cache:
/// the blobs of the hunks join the batch of the summaries (`read_symbol_input_with`). In a Kotlin repository that batch
/// has nothing else to read, so it runs for those blobs alone, one `cat-file` more than the trees at HEAD; in a Rust
/// crate it reads the `Cargo.toml` anyway, so the hunks cost no process
#[test]
fn a_review_plan_of_modified_files() {
  let kotlin = modified_files_plans(
    "kt",
    None,
    |name| format!("package a\n\nimport b.Old\n\nclass {name} {{\n  fun run(): Int {{\n    return 1\n  }}\n}}\n"),
    [("import b.Old", "import b.New"), ("    return 1", "      return 1")],
  );
  assert_processes(
    &kotlin[0],
    &[("cat-file", 2), ("check-attr", 1), ("diff-tree", 1), ("log", 1), ("rev-list", 1), ("rev-parse", 3)],
  );
  assert_processes(&kotlin[1], &[("cat-file", 2), ("check-attr", 1), ("diff-tree", 1), ("rev-list", 1), ("rev-parse", 3)]);

  let rust = modified_files_plans(
    "rs",
    Some(("Cargo.toml", "[package]\nname = \"auth\"\n")),
    |name| format!("use b::Old;\n\npub fn run_{name}() -> i32 {{\n    1\n}}\n"),
    [("use b::Old;", "use b::New;"), ("    1\n", "      1\n")],
  );
  assert_processes(
    &rust[0],
    &[("cat-file", 3), ("check-attr", 1), ("diff-tree", 1), ("log", 1), ("rev-list", 1), ("rev-parse", 3)],
  );
  assert_processes(&rust[1], &[("cat-file", 2), ("check-attr", 1), ("diff-tree", 1), ("rev-list", 1), ("rev-parse", 3)]);
}

/// `brd review-plan` of a range of three commits that change the dependencies of an `*.iml`, a plugin descriptor and a
/// `package.json`, and of a fourth that adds a crate: the dependency changes come from the texts of these build files
/// before and after the commits. The first plan reads the diffs itself (one `cat-file` of their blobs) and finds those
/// texts in memory, no process more. A second plan, a new process, finds the diffs in the object cache and reads the
/// texts in the batch of the summaries (`read_symbol_input_with`), which without a source file runs for them alone; the
/// modules of the files are accio's (`accio modules`), which runs no git
#[test]
fn a_review_plan_of_build_files() {
  let iml = "<module type=\"JAVA_MODULE\" version=\"4\">\n  <component name=\"NewModuleRootManager\">\n    <orderEntry type=\"module\" module-name=\"intellij.platform.core\" />\n  </component>\n</module>";
  let plugin = "<idea-plugin>\n  <id>com.example.x</id>\n  <dependencies>\n    <plugin id=\"com.intellij.java\"/>\n  </dependencies>\n</idea-plugin>\n";
  let package = "{\n  \"name\": \"web\",\n  \"dependencies\": {\n    \"react\": \"^18.0.0\"\n  }\n}\n";
  let repo = repo_with_baseline(&[("x/intellij.x.iml", iml), ("x/resources/META-INF/plugin.xml", plugin), ("web/package.json", package)]);
  let edits = [
    ("x/intellij.x.iml", iml.replace("core", "util")),
    ("x/resources/META-INF/plugin.xml", plugin.replace("com.intellij.java", "com.intellij.gradle")),
    ("web/package.json", package.replace("^18.0.0", "^19.0.0")),
    ("crates/new/Cargo.toml", "[package]\nname = \"new\"\n".to_string()),
  ];
  commit_each(&repo, edits);
  let changes = |output: &ReviewPlanOutput| {
    let changes = output.dependencies.iter();
    changes
      .map(|change| format!("{} {:?} {:?} {}", change.manifest, change.change, change.kind, change.name))
      .collect()
  };
  plans_of_files_of_no_language(
    &repo,
    changes,
    &[
      "crates/new/Cargo.toml Added NewModule new",
      "web/package.json Changed Package react",
      "x/resources/META-INF/plugin.xml Added Plugin com.intellij.gradle",
      "x/resources/META-INF/plugin.xml Removed Plugin com.intellij.java",
      "x/intellij.x.iml Removed Module intellij.platform.core",
      "x/intellij.x.iml Added Module intellij.platform.util",
    ],
  );
}

/// Two plans of `origin/master..HEAD` of `repo`, each on a new context (a new `FileDiffs` memory): each tells
/// `expected` by `lines`; the first reads the diffs itself, the second finds them in the object cache. Each runs one
/// `cat-file`, of the blobs of the diffs (the first) or of the texts the memory of the diffs lacks (the second): the
/// modules of the files are accio's (`accio modules`), no tree of git; and one `diff-tree` of the range for its
/// `reading` (a range is never in the object cache)
#[track_caller]
fn plans_of_files_of_no_language(repo: &TestRepo, lines: impl Fn(&ReviewPlanOutput) -> Vec<String>, expected: &[&str]) {
  let args = range_to_head();
  let plans = [context(repo), context(repo)].map(|context| {
    let output = review_plan(&context, &args).unwrap();
    assert_eq!(lines(&output), expected);
    context
  });
  assert_processes(
    &plans[0],
    &[("cat-file", 1), ("check-attr", 1), ("diff-tree", 1), ("log", 1), ("rev-list", 1), ("rev-parse", 3)],
  );
  assert_processes(&plans[1], &[("cat-file", 1), ("check-attr", 1), ("diff-tree", 1), ("rev-list", 1), ("rev-parse", 3)]);
}

/// `brd review-plan` of a range of five commits that change a message bundle, change another and then delete it, add a
/// third and make a fourth binary: the texts of the UI come from the texts of these bundles before and after the
/// commits, read with the text of the hunks, so they cost no process more than `a_review_plan_of_build_files`. The first
/// plan reads the diffs itself (one `cat-file` of their blobs) and finds those texts in memory, that of the deleted
/// bundle before its first change too. A second plan, a new process, finds the diffs in the object cache and reads the
/// texts in the batch of the summaries, which without a source file runs for them alone; the binary bundle has no
/// text, so no texts in either
#[test]
fn a_review_plan_of_ui_texts() {
  let repo = repo_with_baseline(&[
    ("x/intellij.x.iml", "<module/>\n"),
    ("x/resources/messages/XBundle.properties", "x.open=Open\nx.play=Play\n"),
    ("x/resources/messages/OldBundle.properties", "old.open=Open\n"),
    ("x/resources/messages/BinaryBundle.properties", "binary.open=Open\n"),
  ]);
  let edits = [
    ("x/resources/messages/XBundle.properties", "x.open=Open\nx.play=Play the clip\n".to_string()),
    ("x/resources/messages/OldBundle.properties", "old.open=Open\\u2026\n".to_string()),
    ("y/resources/messages/YBundle.properties", "y.seek=Playback position\n".to_string()),
    ("x/resources/messages/BinaryBundle.properties", "binary.open=Open\0\n".to_string()),
  ];
  commit_each(&repo, edits);
  git(&repo, &["rm", "--quiet", "x/resources/messages/OldBundle.properties"]);
  commit_all(&repo, "(auth) Delete the old texts", 1_700_000_600);
  let texts = |output: &ReviewPlanOutput| {
    let texts = output.texts.iter();
    texts
      .map(|text| format!("{} {:?} {} {:?} {:?}", text.path, text.change, text.key, text.before, text.after))
      .collect()
  };
  plans_of_files_of_no_language(
    &repo,
    texts,
    &[
      "x/resources/messages/OldBundle.properties Removed old.open Some(\"Open\") None",
      "x/resources/messages/XBundle.properties Changed x.play Some(\"Play\") Some(\"Play the clip\")",
      "y/resources/messages/YBundle.properties Added y.seek None Some(\"Playback position\")",
    ],
  );
}

/// `brd move-hunk` of a file change from the newest commit into the oldest, over `between` commits that don't touch the
/// file: its context, which counted its processes
fn move_hunk_context(between: usize) -> RepoContext {
  let (repo, ids) = repo_with_subjects(&[("README.md", "readme\n")], &["(auth) Add a"]);
  let first = ids[0].clone();
  for index in 0..between {
    commit_subjects(&repo, &[&format!("(other) Add o{index}")]);
  }
  // the commit keeps its other file
  std::fs::write(repo.path().join("f1.txt"), "changed\n").unwrap();
  std::fs::write(repo.path().join("ui.txt"), "ui\n").unwrap();
  repo.git(&["add", "f1.txt", "ui.txt"]);
  repo.git(&["commit", "-q", "-m", "(ui) Change a"]);
  let last = repo.head();
  let context = context(&repo);
  let args = MoveHunkArgs {
    from: last,
    to: first,
    path: "f1.txt".to_string(),
    ..MoveHunkArgs::default()
  };
  move_hunk(&context, &args).unwrap();
  context
}

/// `brd move-hunk`: a fixed number of processes, whatever the number of commits between the two. The baseline with its
/// commit and HEAD come from one listing (`read_listed_baseline`: `remote`, `for-each-ref`), the commits ahead from one
/// `log` between the two ids
#[test]
fn a_move_hunk() {
  for between in [1, 6] {
    assert_processes(&move_hunk_context(between), &MOVE_HUNK);
  }
}

/// The processes of `brd move-hunk` (`a_move_hunk`)
const MOVE_HUNK: [(&str, u32); 13] = [
  ("cat-file", 2),
  ("config", 1),
  ("diff-tree", 2),
  ("fast-import", 2),
  ("for-each-ref", 2), // the baseline listing, and the witness of HEAD under the lock
  ("log", 3),
  ("merge-tree", 1),
  ("patch-id", 1),
  ("remote", 1),
  ("rev-parse", 1), // the directories; HEAD and its branch come from the listing and `symbolic-ref`
  ("symbolic-ref", 1),
  ("update-ref", 1),
  ("var", 1),
];

/// `brd pick --from <lane>` with the options `options` sets, in a counting context
fn pick_from(repo: &TestRepo, lane: TestWorktree, options: impl FnOnce(&mut PickArgs)) -> (RepoContext, PickOutput) {
  let context = context(repo);
  let mut args = PickArgs {
    from: Some(lane.path.into()),
    ..PickArgs::default()
  };
  options(&mut args);
  let output = pick(&context, &args, &environment(repo.path())).unwrap();
  (context, output)
}

/// Two commits picked onto a branch one commit ahead and the worktree followed, with the processes of `a_pick`; `lease`:
/// the pick of `brd lease pick`, its copies signed, and the directories of the lease known, so none of them is read
#[track_caller]
fn assert_followed_pick(context: &RepoContext, output: &PickOutput, lease: bool) {
  assert_followed_pick_with(context, output, 0, lease);
}

/// `assert_followed_pick` with `more_logs` more `log` processes
#[track_caller]
fn assert_followed_pick_with(context: &RepoContext, output: &PickOutput, more_logs: u32, lease: bool) {
  assert_eq!(
    (output.picked.len(), output.followed.as_ref().map(|followed| followed.state)),
    (2, Some(bd_update::pick_command::FollowedState::Moved))
  );
  let expected = vec![
    ("cat-file", 1),
    ("config", 3),
    ("diff-tree", 2),
    ("for-each-ref", 3),
    ("log", 4 + more_logs),
    ("ls-files", 2),
    ("merge-base", 3),
    ("read-tree", 2),
    ("remote", 1),
    ("replay", 1),
    ("rev-list", 1),
    ("rev-parse", 6),
    ("symbolic-ref", 4),
    ("update-index", 2),
    ("update-ref", 4),
  ];
  let expected = if lease {
    with_added_processes(&expected, &[("cat-file", 1), ("update-ref", 1), ("fast-import", 1)])
  } else {
    // the directories of the source, read once at the entry
    with_added_processes(&expected, &[("rev-parse", 1)])
  };
  assert_processes(context, &expected);
}

/// `brd pick --from <worktree> --follow`: before the lock the baseline, the marks of both worktrees and the check (HEAD
/// with its committer date, the fork point and whether the tip has it, the range with the patch id marks, one `replay`,
/// the copies, and per worktree the check of the paths its move changes: one `config` of its sparse checkout and
/// global attributes, one `ls-files -u` for an unmerged entry, no dry run on a copy of the index); under it the marks
/// again, the witness (the guards of both worktrees, HEAD with its branch of each and the upstream by one `for-each-ref`
/// per worktree; the local changes of added paths need no git) and the two moves with their marks (`update-ref`, the refresh and `read-tree`); after it the grouping of the picked commits
/// (the inputs and one `log` of the commits ahead: a new prefix needs no diffs). `the_check_of_a_pick_runs_before_the_lock`
/// pins which of them run under the lock
#[test]
fn a_pick() {
  let repo = repo_with_baseline(&[("README.md", "readme\n")]);
  let lane = TestWorktree::detached(&repo);
  lane.commit("(lane) Add a", "a.txt", "a\n");
  lane.commit("(lane) Add b", "b.txt", "b\n");
  commit_subjects(&repo, &["(own) Add c"]);
  let (context, output) = pick_from(&repo, lane, |args| args.follow = true);
  assert_followed_pick(&context, &output, false);
}

/// `brd pick --from <worktree> --follow` with `[commit] check` of `.branchdeck.toml`: the processes of `a_pick` and
/// one `log --no-walk --stdin` of the messages and the paths of the picked commits, before the lock; the file is read
/// without git
#[test]
fn a_pick_with_the_commit_rules() {
  let repo = repo_with_baseline(&[("README.md", "readme\n")]);
  let lane = TestWorktree::detached(&repo);
  lane.commit("(lane) feat: add a", "a.txt", "a\n");
  lane.commit("(lane) fix: add b", "b.txt", "b\n");
  repo.create_commit(".branchdeck.toml", ".branchdeck.toml", "[commit]\ncheck = [\"(feat|fix|docs): .+\"]\n");
  let (context, output) = pick_from(&repo, lane, |args| args.follow = true);
  assert!(output.message_warnings.is_empty());
  assert_followed_pick_with(&context, &output, 1, false);
}

/// `brd pick --remote auth` of a commit someone else pushed: the sync of `brd sync` first, then the fetch of the branch
/// before the lock (its remote-tracking ref moved from the tip read before: one `for-each-ref`, one `update-ref`), the walks of its remote status (the commits it lacks; their commit, without a copy in the branch, looked for by its paths:
/// one `diff-tree`, one `log`), the grouping inputs (whose subject groups
/// elsewhere), the check (the listed commits, one `replay`, the copies, one `cat-file` and one `fast-import` of the
/// prefixed copies, whose temporary ref goes at once; the paths of the move by the config and `ls-files -u`, no dry run on
/// a copy of the index), then the move under the lock and the grouping of the picked commit
#[test]
fn a_remote_pick() {
  let (repo, _remote, _) = their_fix_on_auth();
  let context = context(&repo);
  let args = PickArgs {
    remote: Some("auth".to_string()),
    ..PickArgs::default()
  };
  let output = pick(&context, &args, &environment(repo.path())).unwrap();
  assert_eq!(output.picked.len(), 1);
  assert_processes(
    &context,
    &[
      ("cat-file", 5),
      ("config", 3),
      ("diff-tree", 2),
      ("fast-import", 1),
      ("fetch", 1),
      ("for-each-ref", 5),
      ("log", 10),
      ("ls-files", 1),
      ("merge-base", 1),
      ("read-tree", 1),
      ("reflog", 1),
      ("remote", 2),
      ("replay", 1),
      ("rev-list", 3),
      ("rev-parse", 3),
      ("symbolic-ref", 3),
      ("update-index", 1),
      ("update-ref", 4),
    ],
  );
}

/// The environment of brd in `repo` with the lease pool in a temporary home, which lives as long as the guard
fn lease_environment(repo: &TestRepo) -> (tempfile::TempDir, bd_core::context::Environment) {
  let home = tempfile::tempdir().unwrap();
  let mut environment = environment(repo.path());
  environment.home = Some(home.path().to_path_buf());
  (home, environment)
}

/// The slot of a `brd lease get` in the repository of `environment`
fn leased_slot(environment: &bd_core::context::Environment) -> std::path::PathBuf {
  let context = LeaseContext::resolve(environment, None).unwrap();
  std::path::PathBuf::from(lease_get(&context, environment, &LeaseGetArgs::default()).unwrap().path)
}

/// `brd lease return --stop-own` that ends a background command of the holder: the checks of the return (the resolve
/// session, the unlanded commits, the untracked mode, the `status`) before the kill, then once more on the slot without
/// the command, as it may have written or committed before it ended; the detach of HEAD once
#[cfg(unix)]
#[test]
fn a_lease_return_that_stops_a_command_of_the_holder() {
  let repo = repo_with_branches();
  let (_home, environment) = lease_environment(&repo);
  let slot = leased_slot(&environment);
  let _command = test_utils::session::spawn_in_session(std::process::Command::new("sleep").arg("30").current_dir(&slot));
  let context = LeaseContext::resolve(&environment, Some(&slot)).unwrap();
  let returned = lease_return(
    &context,
    &LeaseReturnArgs {
      stop_own: true,
      ..LeaseReturnArgs::default()
    },
  )
  .unwrap();
  assert_eq!(returned.stopped_processes.len(), 1, "{returned:?}");
  assert_git_processes(
    &context.git,
    &of_a_clean_return(&[("config", 2), ("log", 2), ("rev-parse", 2), ("show-ref", 2), ("status", 2)]),
  );
}

/// `count` slots of the pool of `environment`, each leased beside the others, then returned
fn free_slots(environment: &bd_core::context::Environment, count: usize) -> Vec<String> {
  let slots: Vec<String> = (0..count).map(|_| leased_slot(environment).to_string_lossy().into_owned()).collect();
  for slot in &slots {
    let context = LeaseContext::resolve(environment, Some(std::path::Path::new(slot))).unwrap();
    lease_return(&context, &LeaseReturnArgs::default()).unwrap();
  }
  slots
}

/// `brd lease get` of a free slot and its `brd lease return`: the repository, the source HEAD and the pool config and
/// the HEAD of the slot, which is at the source HEAD already, so no move. On macOS the get runs no `status`: the file
/// events since the return prove the slot clean (`CleanProof`); elsewhere one `status`. The return reads whether a
/// resolve session of the slot is open, the unlanded commits, the untracked mode of the config, the `status` and HEAD,
/// on macOS also what git ignores of what it changes itself (one `check-ignore`). No `status` of another slot, no full
/// checkout
#[test]
fn a_lease_get_and_return() {
  let reused = get_after_a_return(|_| {});
  assert_git_processes(&reused.context.git, &of_a_proven_get(&[("config", 1), ("rev-parse", 3), ("status", 1)]));
  let context = LeaseContext::resolve(&reused.environment, Some(&reused.slot)).unwrap();
  lease_return(&context, &LeaseReturnArgs::default()).unwrap();
  assert_git_processes(
    &context.git,
    &of_a_clean_return(&[("config", 1), ("log", 1), ("rev-parse", 2), ("show-ref", 1), ("status", 1)]),
  );
}

/// `brd lease get` in a lease, whose HEAD is detached: the plain get, then whether the home branch of that lease is there
/// (`show-ref`) and whether the lease has commits of its own (`rev-list --count`)
#[test]
fn a_lease_get_in_a_lease() {
  let repo = repo_with_branches();
  let (_home, environment) = lease_environment(&repo);
  let first = leased_slot(&environment);
  let second = leased_slot(&environment);
  lease_return(&LeaseContext::resolve(&environment, Some(&second)).unwrap(), &LeaseReturnArgs::default()).unwrap();
  let context = LeaseContext::resolve(&environment, Some(&first)).unwrap();
  let got = lease_get(&context, &environment, &LeaseGetArgs::default()).unwrap();
  assert!(got.reused, "{got:?}");
  assert_git_processes(
    &context.git,
    &of_a_proven_get(&[("config", 1), ("rev-list", 1), ("rev-parse", 3), ("show-ref", 1), ("status", 1)]),
  );
}

/// `brd lease get --at origin/<branch>` that fetches the branch before it places the slot: one `fetch` of the one branch,
/// the `remote` names (the one `status` is that of every full checkout), and two `rev-parse` more than a plain get (the full name of the rev, the commit it names; the
/// `symbolic-ref` of `origin/HEAD` is no process: `--symbolic-full-name` names its target). A new slot (on macOS a clone,
/// as in `a_lease_get_of_a_new_slot_by_a_clone`), then the slot of its return, for `origin/HEAD`
#[test]
fn a_lease_get_at_a_remote_tracking_ref() {
  let repo = repo_with_branches();
  let branch = repo
    .git_executor()
    .execute_command(&["rev-parse", "--abbrev-ref", "HEAD"], repo.path_str())
    .unwrap()
    .trim()
    .to_string();
  let beside = tempfile::tempdir().unwrap();
  let bare = beside.path().join("origin.git");
  let executor = repo.git_executor();
  executor
    .execute_command(&["clone", "-q", "--bare", repo.path_str(), bare.to_str().unwrap()], repo.path_str())
    .unwrap();
  executor.execute_command(&["remote", "set-url", "origin", bare.to_str().unwrap()], repo.path_str()).unwrap();
  executor.execute_command(&["fetch", "-q", "origin"], repo.path_str()).unwrap();
  executor.execute_command(&["remote", "set-head", "origin", &branch], repo.path_str()).unwrap();
  let (_home, environment) = lease_environment(&repo);

  let context = LeaseContext::resolve(&environment, None).unwrap();
  let args = |rev: &str| LeaseGetArgs {
    at: Some(rev.to_string()),
    ..LeaseGetArgs::default()
  };
  let got = lease_get(&context, &environment, &args(&format!("origin/{branch}"))).unwrap();
  // a new slot is an APFS clone on macOS: the refresh of the copied index and the unlock of the worktree beside its add
  let new_slot: &[(&str, u32)] = if cfg!(target_os = "macos") {
    &[
      ("checkout", 1),
      ("config", 1),
      ("fetch", 1),
      ("remote", 1),
      ("rev-parse", 5),
      ("status", 1),
      ("update-index", 1),
      ("worktree", 2),
    ]
  } else {
    &[
      ("checkout", 1),
      ("config", 1),
      ("fetch", 1),
      ("remote", 1),
      ("rev-parse", 5),
      ("status", 1),
      ("worktree", 1),
    ]
  };
  assert_git_processes(&context.git, new_slot);
  lease_return(
    &LeaseContext::resolve(&environment, Some(std::path::Path::new(&got.path))).unwrap(),
    &LeaseReturnArgs::default(),
  )
  .unwrap();

  let context = LeaseContext::resolve(&environment, None).unwrap();
  let got = lease_get(&context, &environment, &args("origin/HEAD")).unwrap();
  assert!(got.reused, "{got:?}");
  assert_git_processes(
    &context.git,
    &of_a_proven_get(&[("config", 1), ("fetch", 1), ("remote", 1), ("rev-parse", 6), ("status", 1)]),
  );
}

/// `brd lease return` and `brd lease get` of a slot whose pool keeps git's fsmonitor daemon (`branchdeck.leaseFsmonitor`),
/// once the daemon the first get started watches: the processes of `a_lease_get_and_return` and one `fsmonitor--daemon
/// status` each, which finds it watching, so neither starts another. The get asks the daemon at its end whether it
/// knows the token in the index (one `ls-files`), which it does, so no second `status` runs
#[test]
fn a_lease_return_and_get_beside_the_fsmonitor_daemon_of_the_slot() {
  let repo = repo_with_branches();
  repo
    .git_executor()
    .execute_command(&["config", "branchdeck.leaseFsmonitor", "true"], repo.path().to_str().unwrap())
    .unwrap();
  let (_home, environment) = lease_environment(&repo);
  let slot = leased_slot(&environment);
  let _daemon = test_utils::fsmonitor_daemon::FsmonitorDaemon::watching(&slot);
  let context = LeaseContext::resolve(&environment, Some(&slot)).unwrap();
  lease_return(&context, &LeaseReturnArgs::default()).unwrap();
  assert_git_processes(
    &context.git,
    &of_a_clean_return(&[("config", 1), ("fsmonitor--daemon", 1), ("log", 1), ("rev-parse", 2), ("show-ref", 1), ("status", 1)]),
  );
  let context = LeaseContext::resolve(&environment, None).unwrap();
  lease_get(&context, &environment, &LeaseGetArgs::default()).unwrap();
  assert_git_processes(
    &context.git,
    &of_a_proven_get(&[("config", 1), ("fsmonitor--daemon", 1), ("ls-files", 1), ("rev-parse", 3), ("status", 1)]),
  );
}

/// `brd lease get` of a free slot whose tracked file was written since its return with the same content: the get of
/// `a_lease_get_and_return` with the one `status` that the event of the write no longer spares on macOS either; the
/// `status` finds the slot clean, and the get reuses it
#[test]
fn a_lease_get_of_a_slot_written_since_its_return() {
  let reused = get_after_a_return(|slot| std::fs::write(slot.join("README.md"), "readme\n").unwrap());
  assert_git_processes(&reused.context.git, &[("config", 1), ("rev-parse", 3), ("status", 1)]);
}

/// A get that reused a free slot (`get_after_a_return`), with what lives as long as the slot
struct ReusedSlot {
  _repo: TestRepo,
  _home: tempfile::TempDir,
  environment: bd_core::context::Environment,
  slot: std::path::PathBuf,
  /// The context of the get, whose executor counted its processes
  context: LeaseContext,
}

/// A slot of a new pool of `repo_with_branches` leased and returned, `change` of it, then a get that reuses it
fn get_after_a_return(change: impl FnOnce(&std::path::Path)) -> ReusedSlot {
  let repo = repo_with_branches();
  let (home, environment) = lease_environment(&repo);
  let slot = leased_slot(&environment);
  lease_return(&LeaseContext::resolve(&environment, Some(&slot)).unwrap(), &LeaseReturnArgs::default()).unwrap();
  change(&slot);
  let context = LeaseContext::resolve(&environment, None).unwrap();
  let got = lease_get(&context, &environment, &LeaseGetArgs::default()).unwrap();
  assert!(got.reused, "{got:?}");
  ReusedSlot {
    _repo: repo,
    _home: home,
    environment,
    slot,
    context,
  }
}

/// `brd lease return` of a commit that landed on master with a conflict resolution (the twin of `brd update`): the return
/// of a free slot, then the proofs, each for what the one before left: the dry run of the pick (its tip, the upstream,
/// the fork point, the merges, the range and the replay that conflicts), the patch id (`rev-list --cherry-mark` of
/// master's side, nothing marked), the reads of the ladder (the local and the upstream `log`), the ladder (`diff-tree`
/// and `patch-id` of the pair, `merge-tree` and the upstream tree, the changed lines) and the interdiff of the twin
#[test]
fn a_lease_return_whose_commit_landed_by_the_ladder() {
  let repo = repo_with_branches();
  repo.create_commit("Add f", "f.txt", "a\nz\n");
  let (_home, environment) = lease_environment(&repo);
  let slot = leased_slot(&environment);
  let in_slot = |args: &[&str]| GitCommandExecutor::new().execute_command(args, &slot.to_string_lossy()).unwrap();
  std::fs::write(slot.join("f.txt"), "a\nb\nz\n").unwrap();
  in_slot(&["commit", "-q", "-a", "-m", "(lane) Add b to f"]);
  let commit = in_slot(&["rev-parse", "HEAD"]);
  repo.create_commit("(peer) Add m to f", "f.txt", "a\nm\nz\n");
  std::fs::write(repo.path().join("f.txt"), "a\nb\nm\nz2\n").unwrap();
  repo.git(&["commit", "-q", "-a", "-C", &commit]);

  let context = LeaseContext::resolve(&environment, Some(&slot)).unwrap();
  let returned = lease_return(&context, &LeaseReturnArgs::default()).unwrap();
  assert_eq!(returned.landed.len(), 1, "{returned:?}");
  assert_git_processes(
    &context.git,
    &of_a_clean_return(&[
      ("config", 1),
      ("diff-tree", 4),
      ("for-each-ref", 1),
      ("log", 5),
      ("merge-base", 5),
      ("merge-tree", 1),
      ("patch-id", 2),
      ("remote", 1),
      ("replay", 1),
      ("rev-list", 2),
      ("rev-parse", 7),
      ("show-ref", 2),
      ("status", 1),
      ("symbolic-ref", 1),
    ]),
  );
}

/// `brd lease return` of a picked `(b) fixup! <subject>` commit folded into its target on master: rungs 1-5 find no
/// match, then rung 6 (`folded_fixups`) walks `HEAD ^tip` and `tip ^base` (`log` twice) and verifies the fixup against
/// the pre-fold and folded targets in one batched `diff-tree` (no `cat-file` needed)
#[test]
fn a_lease_return_whose_prefixed_fixup_was_folded() {
  let repo = repo_with_branches();
  repo.create_commit("(b) Add login", "login.rs", "fn login() {\n  old();\n}\n");
  let (_home, environment) = lease_environment(&repo);
  let slot = leased_slot(&environment);
  let slot_text = slot.to_string_lossy().into_owned();
  let in_slot = |args: &[&str]| GitCommandExecutor::new().execute_command(args, &slot_text).unwrap();
  std::fs::write(slot.join("login.rs"), "fn login() {\n  new();\n}\n").unwrap();
  in_slot(&["commit", "-q", "-a", "-m", "(b) fixup! Add login"]);
  let (pick_code, picked) = run_in(&repo, &["pick", "--from", &slot_text, "--follow"]);
  assert_eq!(pick_code, 0, "{picked}");
  let (fold_code, folded) = run_in(&repo, &["fold", "--branch", "b"]);
  assert_eq!(fold_code, 0, "{folded}");

  let context = LeaseContext::resolve(&environment, Some(&slot)).unwrap();
  let returned = lease_return(&context, &LeaseReturnArgs::default()).unwrap();
  assert_eq!(returned.landed.len(), 1, "{returned:?}");
  assert_eq!(serde_json::to_value(&returned.landed[0]).unwrap()["proof"], "folded_fixup");
  assert_git_processes(
    &context.git,
    &of_a_clean_return(&[
      ("config", 1),
      ("diff-tree", 1),
      ("for-each-ref", 1),
      ("log", 8),
      ("merge-base", 5),
      ("remote", 1),
      ("rev-list", 2),
      ("rev-parse", 6),
      ("show-ref", 2),
      ("status", 1),
      ("symbolic-ref", 1),
    ]),
  );
}

/// A repository and the pool of its lease, whose commit landed on master by a pick without a follow, onto a commit of a
/// peer, then idle (`make_lease_idle`); with the context of a lease command in the repository
fn idle_landed_lease() -> (TestRepo, tempfile::TempDir, bd_core::context::Environment, LeaseContext) {
  let repo = repo_with_branches();
  let (home, environment) = lease_environment(&repo);
  let slot = leased_slot(&environment);
  let slot_text = slot.to_string_lossy().into_owned();
  std::fs::write(slot.join("lane-c.txt"), "c\n").unwrap();
  let in_slot = |args: &[&str]| GitCommandExecutor::new().execute_command(args, &slot_text).unwrap();
  in_slot(&["add", "lane-c.txt"]);
  in_slot(&["commit", "-q", "-m", "(lane) Add c"]);
  repo.create_commit("(peer) Add p", "p.txt", "p\n");
  let (exit_code, picked) = run_in(&repo, &["pick", "--from", &slot_text]);
  assert_eq!(exit_code, 0, "{picked}");
  make_lease_idle(&repo.path().join(".git").join(STATE_DIR).join("leases.json"), &canonical_path(&slot));
  let context = LeaseContext::resolve(&environment, None).unwrap();
  (repo, home, environment, context)
}

/// The processes of the check of an idle lease whose commit landed by a pick (`check_idle`: the home tip, the
/// candidates, the dry run of the pick that proves the commit, the resolve session, one `status`) and of its return (the
/// config, HEAD), with `more` (each count replacing the one of its subcommand)
fn idle_lease_processes(more: &[(&'static str, u32)]) -> Vec<(&'static str, u32)> {
  let mut processes = BTreeMap::from([
    ("config", 1),
    ("for-each-ref", 1),
    ("log", 3),
    ("merge-base", 4),
    ("remote", 1),
    ("rev-list", 1),
    ("show-ref", 3),
    ("status", 1),
    ("symbolic-ref", 1),
  ]);
  processes.extend(more.iter().copied());
  processes.into_iter().collect()
}

/// A get that takes over an idle lease whose commit landed by a pick: the get of a free slot, then the check of the
/// idle lease (the home tip, the proofs of `landed_work`: here the dry run of the pick proves the commit, the git dir
/// and one `show-ref` of the resolve session, one `status`), its return (HEAD, the clean rules) and the move by the
/// diff
#[test]
fn a_lease_get_that_takes_over_an_idle_lease() {
  let (_repo, _home, environment, context) = idle_landed_lease();
  let got = lease_get(&context, &environment, &LeaseGetArgs::default()).unwrap();
  assert!(got.took_over.is_some(), "{got:?}");
  // the get of a free slot (its source HEAD, the pool config) and the move by the diff (`reset`, the HEAD of the slot)
  assert_git_processes(&context.git, &idle_lease_processes(&[("reset", 1), ("rev-parse", 7)]));
}

/// A get that takes over an idle lease whose commit landed and whose quiet local change it preserves in its notes: the
/// check as for a takeover, then the preserve (one `status` that lists each untracked file, the attributes, the flags of
/// the index, HEAD, the trees of the index and of `add --all`, the patch and the gitlink check of their diff, its proof
/// on a new index, the second `status`), the discard (`reset --hard`, the `status` of the untracked files) and the move
#[test]
fn a_lease_get_that_preserves_the_quiet_changes_of_an_idle_lease() {
  let (repo, _home, environment, context) = idle_landed_lease();
  repo.git(&["config", "branchdeck.leaseIdleChangesAfter", "0s"]);
  let pool = Pool::new(std::path::Path::new(&context.dirs.git_common_dir));
  let slot = pool.read().unwrap().slots[0].path.clone();
  std::fs::write(std::path::Path::new(&slot).join("left.txt"), "left\n").unwrap();
  let context = LeaseContext::resolve(&environment, None).unwrap();
  let got = lease_get(&context, &environment, &LeaseGetArgs::default()).unwrap();
  assert!(got.took_over.as_ref().is_some_and(|took_over| took_over.preserved.is_some()), "{got:?}");
  // the preserve: `status` twice, `check-attr`, `ls-files -v`, `log -1` of HEAD, `write-tree` of the index, of `add
  // --all` and of the proof, `diff-tree` of the gitlinks and of the patch, `read-tree` and `apply --cached` of the
  // proof; the discard: `reset --hard`, then `status`, `clean` and `status` of the untracked file; the move
  assert_git_processes(
    &context.git,
    &idle_lease_processes(&[
      ("add", 1),
      ("apply", 1),
      ("check-attr", 1),
      ("clean", 1),
      ("diff-tree", 2),
      ("log", 4),
      ("ls-files", 1),
      ("read-tree", 1),
      ("reset", 2),
      ("rev-parse", 7),
      ("status", 5),
      ("write-tree", 3),
    ]),
  );
}

/// A get that passes over an idle lease whose work a get before it found: one `rev-parse` of the home tip, as the slot
/// did not move, then a new slot by a clone (`a_lease_get_of_a_new_slot_by_a_clone`, macOS only)
#[cfg(target_os = "macos")]
#[test]
fn a_lease_get_that_passes_over_an_idle_lease_it_checked() {
  let repo = repo_with_branches();
  let (_home, environment) = lease_environment(&repo);
  idle_lease_with_a_change(&repo, &environment);
  let context = LeaseContext::resolve(&environment, None).unwrap();
  lease_get(&context, &environment, &LeaseGetArgs::default()).unwrap();

  let context = LeaseContext::resolve(&environment, None).unwrap();
  let got = lease_get(&context, &environment, &LeaseGetArgs::default()).unwrap();
  assert_eq!(serde_json::to_value(&got).unwrap()["skipped"][0]["reason"], "idle_with_work", "{got:?}");
  assert_git_processes(
    &context.git,
    &[("checkout", 1), ("config", 1), ("rev-parse", 3), ("status", 1), ("update-index", 1), ("worktree", 2)],
  );
}

/// The slot of a lease of the pool of `environment` with an untracked file, its holder gone
fn idle_lease_with_a_change(repo: &TestRepo, environment: &bd_core::context::Environment) -> String {
  let slot = leased_slot(environment);
  std::fs::write(slot.join("left.txt"), "left\n").unwrap();
  let slot = canonical_path(&slot);
  make_lease_idle(&repo.path().join(".git").join(STATE_DIR).join("leases.json"), &slot);
  slot
}

/// One GiB, the unit of the volumes of the gets below the minimum free space
const GIB: u64 = 1 << 30;

/// A get of `context` below the minimum free space of 100 GiB on a volume of `total` GiB that has 50 GiB free while
/// `slot` holds a lease and the minimum once it is free
fn get_below_the_minimum(context: &LeaseContext, environment: &bd_core::context::Environment, slot: &str, total: u64) -> anyhow::Result<lease_pool::lease::LeaseGot> {
  let pool = Pool::new(std::path::Path::new(&context.dirs.git_common_dir));
  let space = |_: &std::path::Path| {
    let held = pool.read().unwrap().slots.iter().any(|entry| entry.path == slot && entry.lease.is_some());
    Some(lease_pool::free_space::VolumeSpace {
      available: if held { 50 * GIB } else { 100 * GIB },
      total: total * GIB,
    })
  };
  get_on(context, environment, &space)
}

/// A get of `context` against the minimum free space of 100 GiB on the volume that `space` tells
fn get_on(context: &LeaseContext, environment: &bd_core::context::Environment, space: &lease_pool::free_space::SpaceOf<'_>) -> anyhow::Result<lease_pool::lease::LeaseGot> {
  lease_pool::lease::lease_get_core(
    &context.git,
    &lease_pool::lease::LeaseGetParams {
      source: &context.dirs,
      home: environment.home.as_deref(),
      holder: None,
      branch: None,
      at: None,
      min_free: Some(100 * GIB),
      server_timeout: context.server_stop_timeout,
      bazel: None,
      host_cancel: &lease_pool::host_cancel::HostCancel::NONE,
      lock_timeout: context.lock_timeout,
      progress: None,
      space: Some(space),
      cached_build: None,
      queue: context.queue,
      proof_deadline: context.proof_deadline,
    },
  )
}

/// A get below the minimum free space that reclaims an idle lease whose commit landed by a pick, which lifts the volume
/// to the minimum: the get of a free slot, the check and the return of the idle lease as `brd lease reclaim` runs them,
/// one `config` of the pool more for the check, and the move of the slot it freed by the diff; no trim
#[test]
fn a_lease_get_below_the_minimum_that_reclaims_an_idle_lease() {
  let (_repo, _home, environment, context) = idle_landed_lease();
  let slot = Pool::new(std::path::Path::new(&context.dirs.git_common_dir)).read().unwrap().slots[0].path.clone();
  let got = get_below_the_minimum(&context, &environment, &slot, 1024).unwrap();
  assert_eq!((got.reclaimed.len(), got.slot.path.as_str()), (1, slot.as_str()), "{got:?}");
  // the takeover of the same lease (`a_lease_get_that_takes_over_an_idle_lease`), with the `config` of the pool that
  // the reclaim reads and the `status` of the get, which reserves the slot as a free one
  assert_git_processes(&context.git, &idle_lease_processes(&[("config", 2), ("reset", 1), ("rev-parse", 7), ("status", 2)]));
}

/// A get below the minimum free space that passes over an idle lease with a local change whose check a get before
/// recorded: one `rev-parse` of the home tip for it, no `status`, no `config` of the check; the minimum is past the
/// volume, so only the trim runs after it, and the get refuses
#[test]
fn a_lease_get_below_the_minimum_passes_over_an_idle_lease_it_checked() {
  let repo = repo_with_branches();
  let (_home, environment) = lease_environment(&repo);
  let slot = idle_lease_with_a_change(&repo, &environment);
  free_slots(&environment, 1);
  let context = LeaseContext::resolve(&environment, None).unwrap();
  let refused = get_below_the_minimum(&context, &environment, &slot, 64).unwrap_err();
  assert!(refused.to_string().contains("less than the"), "{refused:#}");
  let checked = Pool::new(repo.path().join(".git").as_path()).read().unwrap();
  assert!(
    checked.slots.iter().any(|entry| entry.lease.as_ref().is_some_and(|lease| lease.idle_check.is_some())),
    "{checked:?}"
  );

  let context = LeaseContext::resolve(&environment, None).unwrap();
  get_below_the_minimum(&context, &environment, &slot, 64).unwrap_err();
  // the context, the source HEAD and the home tip of the kept lease; the `config` of the get and of the trim
  assert_git_processes(&context.git, &[("config", 2), ("rev-parse", 3)]);
}

/// `brd lease reclaim --idle` of one idle lease whose commit landed: the config, the check of `check_idle`, the return
#[test]
fn a_lease_reclaim() {
  let (_repo, _home, _environment, context) = idle_landed_lease();
  let reclaimed = lease_reclaim(
    &context,
    &LeaseReclaimArgs {
      idle: true,
      ..LeaseReclaimArgs::default()
    },
  )
  .unwrap();
  assert_eq!(reclaimed.reclaimed.len(), 1, "{reclaimed:?}");
  assert_git_processes(&context.git, &idle_lease_processes(&[("rev-parse", 5)]));
}

/// `brd lease trim --max 1` of a pool of two free slots: the `rev-parse` of its context, one `config` of the pool (how
/// long the notes of its returned leases stay, `branchdeck.leaseNotesKeep`; with `--max` not its limit) and one
/// `worktree remove` of the slot that goes once its directory is in the trash; no `status`, no `worktree list`, nothing
/// per kept slot
#[test]
fn a_lease_trim() {
  let repo = repo_with_branches();
  let (_home, environment) = lease_environment(&repo);
  free_slots(&environment, 2);
  let context = LeaseContext::resolve(&environment, None).unwrap();
  let trimmed = lease_trim(
    &context,
    &environment,
    &LeaseTrimArgs {
      max: Some(1),
      ..LeaseTrimArgs::default()
    },
  )
  .unwrap();
  assert_eq!(trimmed.trimmed.pools[0].removed.len(), 1, "{trimmed:?}");
  assert_git_processes(&context.git, &[("config", 1), ("rev-parse", 1), ("worktree", 1)]);
}

/// A get below the minimum free space that shrinks and evicts, in a pool of three free slots with the clean rule
/// `cargo target`: the processes of a get of a free slot (`config` 1, `rev-parse` 3, `status` 1 but on macOS, where the
/// proof of its return spares it), one `config` of the
/// limit of the pool for the trim, which deletes nothing, one `ls-files` of the rules of each slot the shrink cleans
/// (three: nothing lifts the volume), one `config` of the limit of the pool the eviction deletes from, for its report,
/// and one `worktree remove` of the one slot it deletes, as the volume has the minimum after it; nothing per kept slot
#[test]
fn a_lease_get_that_shrinks_and_evicts() {
  let repo = repo_with_branches();
  repo.create_commit_with_files(
    "Add the clean rules",
    &[(".gitignore", "/target/\n"), (".branchdeck.toml", "[lease]\nclean = [{ cargo = \"target\" }]\n")],
  );
  let (_home, environment) = lease_environment(&repo);
  let slots = free_slots(&environment, 3);
  let context = LeaseContext::resolve(&environment, None).unwrap();
  // 50 GiB, 110 once a slot is gone: past the minimum of 100
  let space = |_: &std::path::Path| {
    let gone = slots.iter().filter(|slot| !std::path::Path::new(slot).exists()).count() as u64;
    Some(lease_pool::free_space::VolumeSpace {
      available: (50 + 60 * gone) * GIB,
      total: 1024 * GIB,
    })
  };
  let got = get_on(&context, &environment, &space).unwrap();
  assert_eq!(got.shrunk.as_ref().map(|shrunk| shrunk.slots.len()), Some(3), "{got:?}");
  assert_eq!(got.evicted.as_ref().map(lease_pool::trim::Trimmed::removed_slots), Some(1), "{got:?}");
  assert_git_processes(
    &context.git,
    &of_a_proven_get(&[("config", 3), ("ls-files", 3), ("rev-parse", 3), ("status", 1), ("worktree", 1)]),
  );
}

/// `brd lease clean --leased` of two leased slots with the clean rule `cargo target`: the `rev-parse` of its context and
/// one `ls-files` of the rules of each slot; no `status` and no git per profile dir
#[test]
fn a_lease_clean_of_the_leased_slots() {
  let repo = repo_with_branches();
  repo.create_commit_with_files(
    "Add the clean rules",
    &[
      (".gitignore", "/target/\n"),
      (".branchdeck.toml", "[lease]\nclean = [{ cargo = \"target\" }, { delete = \"out\" }]\n"),
    ],
  );
  let (_home, environment) = lease_environment(&repo);
  let slots = [leased_slot(&environment), leased_slot(&environment)];
  for slot in &slots {
    std::fs::create_dir_all(slot.join("target/debug")).unwrap();
    std::fs::write(slot.join("target/debug/.cargo-lock"), "").unwrap();
  }
  let context = LeaseContext::resolve(&environment, None).unwrap();
  let cleaned = lease_clean(
    &context,
    &environment,
    &LeaseCleanArgs {
      leased: true,
      ..LeaseCleanArgs::default()
    },
  )
  .unwrap();
  assert_eq!(cleaned.targets.iter().filter(|target| target.leased_by.is_some()).count(), 2, "{cleaned:?}");
  assert_git_processes(&context.git, &[("ls-files", 2), ("rev-parse", 1)]);
}

/// `brd lease return` with `branchdeck.leaseMaintenance`: the processes of a return and one `maintenance run --auto
/// --detach` in the common dir, once the slot is free
#[test]
fn a_lease_return_that_starts_the_maintenance() {
  let repo = repo_with_branches();
  repo
    .git_executor()
    .execute_command(&["config", "branchdeck.leaseMaintenance", "true"], repo.path().to_str().unwrap())
    .unwrap();
  let (_home, environment) = lease_environment(&repo);
  let context = LeaseContext::resolve(&environment, None).unwrap();
  let added = lease_get(&context, &environment, &LeaseGetArgs::default()).unwrap();
  let context = LeaseContext::resolve(&environment, Some(std::path::Path::new(&added.path))).unwrap();
  let returned = lease_return(&context, &LeaseReturnArgs::default()).unwrap();
  assert!(returned.maintenance_started, "{returned:?}");
  assert_git_processes(
    &context.git,
    &of_a_clean_return(&[("config", 1), ("log", 1), ("maintenance", 1), ("rev-parse", 2), ("show-ref", 1), ("status", 1)]),
  );
}

/// The host slots of `bd-host`, each step after the `rev-parse` of its context: a fill of a free slot reads the config of
/// the host slots, then gets the slot as `brd lease get` does; a lend runs no git; the checkout of a run reads the config
/// and HEAD and moves by the diff with one `reset`, no `status`; a give-back reads the config and one `status`, and only
/// a dirty slot adds `reset` and `clean`; a shrink reads the config, one `status` and HEAD, which is at the leased commit
/// again, then returns the slot as `brd lease return` does (with its `show-ref` of the slot's resolve session), but
/// without a second config and `status`: the shrink checked the slot. The agent
/// lends on macOS and Linux only; on Windows, where git has no file mode and no symlinks, a scan stages a copy of the
/// index instead, another budget
#[cfg(unix)]
#[test]
fn the_host_slots_lend_give_back_and_shrink() {
  let repo = repo_with_branches();
  let path = repo.path().to_str().unwrap();
  repo.git_executor().execute_command(&["config", "branchdeck.hostSlots", "1"], path).unwrap();
  let (home, environment) = lease_environment(&repo);
  let context = LeaseContext::resolve(&environment, None).unwrap();
  let added = lease_get(&context, &environment, &LeaseGetArgs::default()).unwrap();
  lease_return(
    &LeaseContext::resolve(&environment, Some(std::path::Path::new(&added.path))).unwrap(),
    &LeaseReturnArgs::default(),
  )
  .unwrap();
  let host = |run: &dyn Fn(&GitCommandExecutor, &HostSlotsParams<'_>)| {
    let context = LeaseContext::resolve(&environment, None).unwrap();
    let params = HostSlotsParams {
      repository: &context.dirs,
      home: Some(home.path()),
      lock_timeout: context.lock_timeout,
      server_timeout: context.server_stop_timeout,
    };
    run(&context.git, &params);
    context.git
  };
  let pid = std::process::id();
  let request = LendRequest {
    run: "run-1",
    pid,
    process_started: sync_utils::process_scan::process_started(pid),
    affinity: None,
    pin: None,
  };

  let git = host(&|git, params| assert!(fill(git, params, None).unwrap()[0].reused));
  assert_git_processes(&git, &of_a_proven_get(&[("config", 2), ("rev-parse", 3), ("status", 1)]));
  let git = host(&|_, params| assert!(matches!(lend(params, &request).unwrap(), LendAnswer::Lent(_))));
  assert_git_processes(&git, &[("rev-parse", 1)]);
  let commit = repo.create_commit("Run commit", "run.txt", "run\n");
  let git = host(&|git, params| assert_eq!(checkout(git, params, "run-1", &commit).unwrap().moved, SlotCheckout::Switched));
  assert_git_processes(&git, &[("config", 1), ("reset", 1), ("rev-parse", 2)]);
  let git = host(&|git, params| assert_eq!(give_back(git, params, 1, "run-1").unwrap().discarded, Vec::<String>::new()));
  assert_git_processes(&git, &[("config", 1), ("rev-parse", 1), ("status", 1)]);
  host(&|_, params| assert!(matches!(lend(params, &request).unwrap(), LendAnswer::Lent(_))));
  std::fs::write(std::path::Path::new(&added.path).join("untracked.txt"), "x\n").unwrap();
  let git = host(&|git, params| assert_eq!(give_back(git, params, 1, "run-1").unwrap().discarded, ["untracked.txt"]));
  // the `status` of the give-back, the one that lists the untracked files for the `clean -fd` and the one that finds
  // nothing left
  assert_git_processes(&git, &[("clean", 1), ("config", 1), ("reset", 1), ("rev-parse", 1), ("status", 3)]);
  // an untracked `.gitignore` that hides a file: removed before the `clean -fd`, which removes that file too
  host(&|_, params| assert!(matches!(lend(params, &request).unwrap(), LendAnswer::Lent(_))));
  std::fs::write(std::path::Path::new(&added.path).join(".gitignore"), "/hidden.txt\n").unwrap();
  std::fs::write(std::path::Path::new(&added.path).join("hidden.txt"), "x\n").unwrap();
  let git = host(&|git, params| assert_eq!(give_back(git, params, 1, "run-1").unwrap().discarded, [".gitignore"]));
  assert_git_processes(&git, &[("clean", 1), ("config", 1), ("reset", 1), ("rev-parse", 1), ("status", 3)]);
  assert!(!std::path::Path::new(&added.path).join("hidden.txt").exists());
  // with `branchdeck.leaseMaintenance` the give-back starts the maintenance, and so does one of a run without a slot
  repo.git_executor().execute_command(&["config", "branchdeck.leaseMaintenance", "true"], path).unwrap();
  host(&|_, params| assert!(matches!(lend(params, &request).unwrap(), LendAnswer::Lent(_))));
  let git = host(&|git, params| assert!(give_back(git, params, 1, "run-1").unwrap().maintenance_start.started));
  wait_for_maintenance(&repo.path().join(".git"));
  assert_git_processes(&git, &[("config", 1), ("maintenance", 1), ("rev-parse", 1), ("status", 1)]);
  let git = host(&|git, params| assert!(give_back_run(git, params, "run-2").unwrap().maintenance_start.started));
  assert_git_processes(&git, &[("config", 1), ("maintenance", 1), ("rev-parse", 1)]);
  repo.git_executor().execute_command(&["config", "--unset", "branchdeck.leaseMaintenance"], path).unwrap();
  // the scans of a slot: the config, HEAD and its tree (`log`) and one status; when something changed, the blobs, the
  // commit and the delete of its temporary ref
  host(&|_, params| assert!(matches!(lend(params, &request).unwrap(), LendAnswer::Lent(_))));
  let git = host(&|git, params| assert_eq!(snapshot_run(git, params, "run-1").unwrap().changed, 0));
  assert_git_processes(&git, &[("config", 1), ("log", 1), ("rev-parse", 1), ("status", 1)]);
  std::fs::write(std::path::Path::new(&added.path).join("made.txt"), "made\n").unwrap();
  let git = host(&|git, params| assert_eq!(snapshot_run(git, params, "run-1").unwrap().changed, 1));
  assert_git_processes(
    &git,
    &[
      ("config", 1),
      ("fast-import", 1),
      ("hash-object", 1),
      ("log", 1),
      ("rev-parse", 1),
      ("status", 1),
      ("update-ref", 1),
    ],
  );
  host(&|git, params| assert_eq!(give_back(git, params, 1, "run-1").unwrap().discarded, ["made.txt"]));
  let git = host(&|git, params| assert!(matches!(shrink(git, params, 0).unwrap()[0].outcome, ShrinkOutcome::Returned(_))));
  assert_git_processes(&git, &[("config", 1), ("log", 1), ("reset", 1), ("rev-parse", 3), ("show-ref", 1), ("status", 1)]);
}

/// `brd workspace` in the shared checkout: the repository, the `branchdeck.*` config, the pool config and one `status` of
/// the checkout; in a lease the same without the pool config, the `status` of the shared checkout and one `diff-tree`
/// since the fork point, with one `cat-file` for every build config file that the home branch changed
#[test]
fn a_workspace() {
  let repo = repo_with_branches();
  repo.create_commit_with_files("Add the build config", &[(".cargo/config.toml", "[build]\n"), ("Cargo.toml", "[profile.dev]\ndebug = 1\n")]);
  let (_home, environment) = lease_environment(&repo);
  // bd's git, with the empty global config of the test
  let git = counted_git(&environment).unwrap();
  let output = workspace_with(&git, &environment, None, &bd_core::bd_command::GlobalFlags::default()).unwrap();
  assert_eq!(output.next.len(), 1, "{output:?}");
  assert_git_processes(&git, &[("config", 2), ("rev-parse", 1), ("status", 1)]);

  let context = LeaseContext::resolve(&environment, None).unwrap();
  let got = lease_get(&context, &environment, &LeaseGetArgs::default()).unwrap();
  let git = counted_git(&environment).unwrap();
  let output = workspace_with(&git, &environment, Some(std::path::Path::new(&got.path)), &bd_core::bd_command::GlobalFlags::default()).unwrap();
  assert_eq!(output.lease_id.as_deref(), Some(got.lease_id.as_str()));
  assert_git_processes(&git, &[("config", 1), ("diff-tree", 1), ("rev-parse", 2), ("status", 1)]);

  repo.create_commit_with_files(
    "Build without debug info",
    &[(".cargo/config.toml", "[build]\njobs = 1\n"), ("Cargo.toml", "[profile.dev]\ndebug = 0\n")],
  );
  let git = counted_git(&environment).unwrap();
  let output = workspace_with(&git, &environment, Some(std::path::Path::new(&got.path)), &bd_core::bd_command::GlobalFlags::default()).unwrap();
  assert_eq!(output.home.unwrap().build_config_changed, [".cargo/config.toml", "Cargo.toml"]);
  assert_git_processes(&git, &[("cat-file", 1), ("config", 1), ("diff-tree", 1), ("rev-parse", 2), ("status", 1)]);
}

/// A repository with a commit on master, the pool in a temporary home, which lives as long as its guard, and a lease of
/// it
fn leased_repo() -> (TestRepo, tempfile::TempDir, bd_core::context::Environment, bd_lease::lease_command::LeaseGetOutput) {
  let repo = repo_with_baseline(&[("README.md", "readme\n")]);
  let (home, environment) = lease_environment(&repo);
  let got = lease_get(&LeaseContext::resolve(&environment, None).unwrap(), &environment, &LeaseGetArgs::default()).unwrap();
  (repo, home, environment, got)
}

/// `brd lease pick` whose pick conflicts: the check of the pick in the home checkout (no lock, nothing moves), then the
/// update of the lease onto the home branch without a fetch: the check of the update (a binary search of `replay`) and
/// the start of a resolve session in the lease under the lock. The two commits have subjects of their own: with one
/// subject they share an identity (`CommitKey`: the author, the second and the subject without the prefix) whenever they
/// fall into the same second, and the update then proves the pair by its replay and its changed lines. Both change the
/// readme alone, so before its replay the update compares their patch ids (`diff-tree --name-only` of both sides, then
/// `diff-tree -p` with `patch-id --stable`): they differ. After the conflict it reads their changed lines
/// (`diff-tree -p -U0`), which sum to no candidate. The round reads the attributes that mark a generated file
/// (`check-attr`, for its `generated_by`). The update looks for no resolve session of the lease with a `cat-file`: the
/// `rev-parse` of the directories of the command listed the session refs, none of the lease (`SESSION_REF_GLOB`)
#[test]
fn a_lease_pick_that_conflicts() {
  let (repo, _home, environment, got) = leased_repo();
  let lane = std::path::Path::new(&got.path);
  std::fs::write(lane.join("README.md"), "lane\n").unwrap();
  test_utils::git_test_utils::git_command()
    .args(["commit", "-q", "-a", "-m", "(lane) Change readme"])
    .current_dir(lane)
    .output()
    .unwrap();
  repo.create_commit("(own) Rewrite readme", "README.md", "own\n");
  let lease = LeaseContext::resolve(&environment, Some(lane)).unwrap();
  let context = context(&repo);
  let output = crate::lease_pick_in(
    &context,
    &lease.dirs,
    "master".to_string(),
    None,
    &environment,
    &bd_lease::lease_command::LeasePickArgs::default(),
    &CommandSteps::new("brd lease pick", DEFAULT_LOCK_WAIT, context.lock_timeout),
  )
  .unwrap();
  assert_eq!(output.state, bd_update::pick_command::PickOutcome::Conflict);
  assert_processes(
    &context,
    &[
      ("config", 1),
      ("for-each-ref", 1),
      ("log", 2),
      ("merge-base", 3),
      ("merge-tree", 1),
      ("remote", 1),
      ("replay", 1),
      ("rev-list", 1),
      ("rev-parse", 4),
      ("symbolic-ref", 2),
    ],
  );
  let lease = lane_context(&environment, lane);
  let steps = CommandSteps::new("brd lease pick", DEFAULT_LOCK_WAIT, lease.lock_timeout);
  let update = bd_update::update_command::update_lease_onto(&lease, "master", &steps).unwrap();
  assert_eq!(update.state, bd_update::update_command::UpdateOutcome::Conflict);
  assert_processes(
    &lease,
    &[
      ("cat-file", 5),
      ("check-attr", 3),
      ("config", 2),
      ("diff-tree", 5),
      ("fast-import", 1),
      ("for-each-ref", 1),
      ("hash-object", 1),
      ("log", 6),
      ("merge-base", 3),
      ("merge-tree", 3),
      ("patch-id", 1),
      ("replay", 1),
      ("rev-list", 2),
      ("rev-parse", 4),
      ("show-ref", 1),
      ("symbolic-ref", 2),
      ("update-ref", 1),
      ("var", 2),
    ],
  );
}

/// The context of brd in the lease at `lane`, with the prefix of the fixtures
fn lane_context(environment: &bd_core::context::Environment, lane: &std::path::Path) -> RepoContext {
  RepoContext::resolve(
    environment,
    &RepoOptions {
      repo: Some(lane),
      prefix: Some(PREFIX),
      full_ids: false,
      no_cache: false,
    },
  )
  .unwrap()
}

/// `brd lease follow` of a lease with two commits that master lacks, onto one commit master got since the get: the lease
/// from the state of the pool and whether its resolve session is open (`lease_home`: one `rev-parse`, one `show-ref`),
/// then the update of the lease onto `refs/heads/master` that the conflict of `brd lease pick` runs
/// (`update_lease_onto`), which replays both commits cleanly and moves the detached HEAD with its files
#[test]
fn a_lease_follow() {
  let (repo, _home, environment, got) = lease_with_two_commits();
  let lane = std::path::Path::new(&got.path);
  let lease = LeaseContext::resolve(&environment, Some(lane)).unwrap();
  let (_, branch) = bd_lease::lease_command::lease_home(&lease).unwrap();
  assert_git_processes(&lease.git, &[("rev-parse", 1), ("show-ref", 1)]);
  let lease = lane_context(&environment, lane);
  let steps = CommandSteps::new("brd lease follow", DEFAULT_LOCK_WAIT, lease.lock_timeout);
  let update = bd_update::update_command::update_lease_onto(&lease, &branch, &steps).unwrap();
  assert_eq!((update.state, update.replayed), (bd_update::update_command::UpdateOutcome::Rebase, Some(2)));
  assert!(repo.head().starts_with(&update.upstream_head), "onto the tip of master, which did not move");
  assert_processes(
    &lease,
    &[
      ("cat-file", 1),
      ("config", 2),
      ("diff-tree", 4),
      ("log", 2),
      ("merge-base", 3),
      ("read-tree", 2),
      ("replay", 1),
      ("rev-list", 3),
      ("rev-parse", 4),
      ("show-ref", 1),
      ("symbolic-ref", 3),
      ("update-index", 1),
      ("update-ref", 2),
    ],
  );
}

/// The check of `brd lease pick` and `brd pick --from` with `pick_requires_check` (beside the resolve of the lease, one
/// `rev-parse`): one `rev-parse` of the git dir, HEAD and its tree, and for a tree that only an older record names one
/// `diff-tree` that counts the files changed since; a record without its HEAD carries nothing. A record of the tree
/// before a clean update onto the home branch carries over: two `merge-base`, one `merge-tree` and one
/// `rev-list --count` of the commits it did not see, and no `diff-tree`
#[test]
fn the_tree_check_of_a_lease_pick() {
  let (repo, _home, environment, got) = leased_repo();
  let lane = std::path::Path::new(&got.path);
  let lease = LeaseContext::resolve(&environment, Some(lane)).unwrap();
  let home = || Ok(Some(bd_update::pick_command::branch_ref("master")));
  // the empty tree, which git knows without an object
  std::fs::write(
    std::path::Path::new(&lease.dirs.git_dir).join(lease_pool::check_record::CHECKS_FILE),
    "{\"schema\":1,\"tree\":\"4b825dc642cb6eb9a060e54bf8d69288fbee4904\",\"exit\":0}\n",
  )
  .unwrap();
  let check = bd_update::pick_command::tree_check(&lease.git, &lease.dirs.top_level, home).unwrap();
  assert_eq!(
    (check.state, check.changed_paths),
    (lease_pool::check_record::CheckState::Stale, Some(vec!["README.md".to_string()]))
  );
  assert_git_processes(&lease.git, &[("diff-tree", 1), ("rev-parse", 2)]);

  let slot_git = |args: &[&str]| GitCommandExecutor::new().execute_command(args, &got.path).unwrap();
  std::fs::write(lane.join("lane.txt"), "lane\n").unwrap();
  slot_git(&["add", "lane.txt"]);
  slot_git(&["commit", "-q", "-m", "(lane) Add lane"]);
  let lane_commit = slot_git(&["rev-parse", "HEAD"]);
  crate::fixture_test::record_check(&got.path, &slot_git(&["rev-parse", "HEAD^{tree}"]), 0);
  repo.create_commit("Peer", "peer.txt", "peer\n");
  slot_git(&["checkout", "-q", "--detach", "master"]);
  slot_git(&["cherry-pick", &lane_commit]);
  let lease = LeaseContext::resolve(&environment, Some(lane)).unwrap();
  let check = bd_update::pick_command::tree_check(&lease.git, &lease.dirs.top_level, home).unwrap();
  assert_eq!(
    (check.state, check.untested_commits, check.changed_paths),
    (lease_pool::check_record::CheckState::CarriedOver, Some(1), None)
  );
  assert_git_processes(&lease.git, &[("merge-base", 2), ("merge-tree", 1), ("rev-list", 1), ("rev-parse", 2)]);
}

/// `leased_repo` with two commits of the lease, `(lane) Add a` and `(lane) Add b`, and one of master since the get
fn lease_with_two_commits() -> (TestRepo, tempfile::TempDir, bd_core::context::Environment, bd_lease::lease_command::LeaseGetOutput) {
  let (repo, home, environment, got) = leased_repo();
  let lane = std::path::Path::new(&got.path);
  for (subject, file) in [("(lane) Add a", "a.txt"), ("(lane) Add b", "b.txt")] {
    std::fs::write(lane.join(file), "x\n").unwrap();
    test_utils::git_test_utils::git_command().args(["add", file]).current_dir(lane).output().unwrap();
    test_utils::git_test_utils::git_command()
      .args(["commit", "-q", "-m", subject])
      .current_dir(lane)
      .output()
      .unwrap();
  }
  commit_subjects(&repo, &["(own) Add c"]);
  (repo, home, environment, got)
}

/// `brd lease pick`: the lease from the state of the pool and whether its resolve session is open (`show-ref`); then the processes of `brd pick --from <lease>
/// --follow` in the checkout it was cut from (`a_pick`)
#[test]
fn a_lease_pick() {
  #[cfg(windows)]
  if sync_utils::child_process::windowless_command("ssh-keygen").arg("-?").output().is_err() {
    return;
  }

  let (repo, _home, environment, got) = lease_with_two_commits();
  let lane = std::path::Path::new(&got.path);
  let base = repo.head();
  repo.enable_ssh_signing();
  let lease = LeaseContext::resolve(&environment, Some(lane)).unwrap();
  let (checkout, branch) = bd_lease::lease_command::lease_home(&lease).unwrap();
  assert_git_processes(&lease.git, &[("rev-parse", 1), ("show-ref", 1)]);
  let context = context(&repo);
  // the checkout as the pool keeps it, the repository as git names its top level (forward slashes on Windows)
  assert_eq!(canonical(std::path::Path::new(&checkout)), canonical(std::path::Path::new(&context.repository)));
  let steps = CommandSteps::new("brd lease pick", DEFAULT_LOCK_WAIT, context.lock_timeout);
  let output = crate::lease_pick_in(
    &context,
    &lease.dirs,
    branch,
    None,
    &environment,
    &bd_lease::lease_command::LeasePickArgs::default(),
    &steps,
  )
  .unwrap();
  assert_followed_pick(&context, &output, true);
  let tip = repo.head();
  assert_signed_commits(&repo, &base, &tip);
}

/// `brd lease pick --return`: the pick of `a_lease_pick` without the follow, so neither the check of the lease's paths
/// nor its move (one `ls-files`, one `config`, one `read-tree`, one `update-index` and a `diff-tree` fewer), nor the
/// witness, guards and marks of the lease (one `for-each-ref`, two `rev-parse` and two `symbolic-ref` fewer), nor the
/// move of the lease and its mark (two `update-ref`); then, in the lease, the return of `a_lease_get_and_return`, whose
/// commits the pick proved: no proof runs
#[test]
fn a_lease_pick_that_returns() {
  let (repo, _home, environment, got) = lease_with_two_commits();
  let lane = std::path::Path::new(&got.path);
  let context = context(&repo);
  let args = bd_lease::lease_command::LeasePickArgs {
    return_lease: true,
    ..bd_lease::lease_command::LeasePickArgs::default()
  };
  let lease = LeaseContext::resolve(&environment, Some(lane)).unwrap();
  let steps = CommandSteps::new("brd lease pick", DEFAULT_LOCK_WAIT, context.lock_timeout);
  let output = crate::lease_pick_in(&context, &lease.dirs, "master".to_string(), None, &environment, &args, &steps).unwrap();
  assert_eq!((output.picked.len(), output.followed.is_none()), (2, true));
  assert_processes(
    &context,
    &[
      ("cat-file", 1),
      ("config", 2),
      ("diff-tree", 1),
      ("for-each-ref", 2),
      ("log", 4),
      ("ls-files", 1),
      ("merge-base", 3),
      ("read-tree", 1),
      ("remote", 1),
      ("replay", 1),
      ("rev-list", 1),
      ("rev-parse", 4),
      ("symbolic-ref", 2),
      ("update-index", 1),
      ("update-ref", 2),
    ],
  );
  let output = crate::lease_pick::returned_after(&lease, output, None, &args, &steps);
  let returned = output.returned.expect("the lease returned");
  assert_eq!(returned.landed.len(), 2, "{returned:?}");
  // the directories, the resolve session, the unlanded commits and whether the home branch exists, the untracked mode
  // of the config, the `status` and HEAD
  assert_git_processes(
    &lease.git,
    &of_a_clean_return(&[("config", 1), ("log", 1), ("rev-parse", 2), ("show-ref", 2), ("status", 1)]),
  );
}

/// `brd lease get` of a new slot by an APFS clone of the source (macOS): the repository, the source HEAD and the pool
/// config, `worktree add --force --no-checkout --lock` and its `worktree unlock` once the clone is in place (no
/// `worktree prune`), the refresh of the copied index, one `checkout` of the diff, and one `status` in the untracked
/// mode of the repository: the clean finds nothing untracked, so it runs no `clean -fd`, and no change
#[cfg(target_os = "macos")]
#[test]
fn a_lease_get_of_a_new_slot_by_a_clone() {
  let repo = repo_with_branches();
  let (_home, environment) = lease_environment(&repo);
  let context = LeaseContext::resolve(&environment, None).unwrap();
  let got = lease_get(&context, &environment, &LeaseGetArgs::default()).unwrap();
  assert!(matches!(got.created_by, Some(bd_lease::lease_command::CreatedByOutput::Clone)), "{got:?}");
  assert_git_processes(
    &context.git,
    &[("checkout", 1), ("config", 1), ("rev-parse", 2), ("status", 1), ("update-index", 1), ("worktree", 2)],
  );
}

/// `brd lease get -b` of a new slot by a clone: the get of `a_lease_get_of_a_new_slot_by_a_clone`, the check of the
/// name (`check-ref-format`) and that no such branch exists (`show-ref`), the checkout detached as for any slot, and the branch last, created and attached
/// in one `update-ref`, so a get that fails before leaves none
#[cfg(target_os = "macos")]
#[test]
fn a_lease_get_of_a_new_slot_by_a_clone_on_a_new_branch() {
  let repo = repo_with_branches();
  let (_home, environment) = lease_environment(&repo);
  let context = LeaseContext::resolve(&environment, None).unwrap();
  let args = LeaseGetArgs {
    branch: Some("lane".to_string()),
    ..LeaseGetArgs::default()
  };
  let got = lease_get(&context, &environment, &args).unwrap();
  assert!(matches!(got.created_by, Some(bd_lease::lease_command::CreatedByOutput::Clone)), "{got:?}");
  assert_git_processes(
    &context.git,
    &[
      ("check-ref-format", 1),
      ("checkout", 1),
      ("config", 1),
      ("rev-parse", 2),
      ("show-ref", 1),
      ("status", 1),
      ("update-index", 1),
      ("update-ref", 1),
      ("worktree", 2),
    ],
  );
}

/// `brd lease get` of a new slot that waited for the clones lock, which the test held: the processes of a new slot (on
/// macOS a clone, elsewhere the registration, the full checkout and the `status` that writes its index) and one
/// `config` more, the minimum free space read again once its turn came
#[test]
fn a_lease_get_that_waited_for_the_clones_lock() {
  let repo = repo_with_branches();
  let (_home, environment) = lease_environment(&repo);
  let context = LeaseContext::resolve(&environment, None).unwrap();
  let pool = Pool::new(std::path::Path::new(&canonical_path(std::path::Path::new(&context.dirs.git_common_dir))));
  let waiting = std::sync::atomic::AtomicBool::new(false);
  let got = std::thread::scope(|scope| {
    let held = pool.lock_clones(std::time::Duration::from_secs(10), &mut |_| {}, &|| false).unwrap();
    let get = scope.spawn(|| {
      lease_get_reporting(&context, &environment, &LeaseGetArgs::default(), &|step| {
        if matches!(step, GetStep::WaitForClone(_)) {
          waiting.store(true, std::sync::atomic::Ordering::Relaxed);
        }
      })
    });
    while !waiting.load(std::sync::atomic::Ordering::Relaxed) && !get.is_finished() {
      std::thread::sleep(std::time::Duration::from_millis(10));
    }
    drop(held);
    get.join().unwrap().unwrap()
  });
  assert!(got.waited_for_clone_ms.is_some(), "{got:?}");
  if cfg!(target_os = "macos") {
    assert_git_processes(
      &context.git,
      &[("checkout", 1), ("config", 2), ("rev-parse", 2), ("status", 1), ("update-index", 1), ("worktree", 2)],
    );
  } else {
    assert_git_processes(&context.git, &[("checkout", 1), ("config", 2), ("rev-parse", 2), ("status", 1), ("worktree", 1)]);
  }
}

/// `brd lease get` that removes a slot whose add never finished before it adds one: the processes of a new slot (on macOS
/// a clone of the source, never of the unfinished slot; elsewhere the registration, the full checkout and the `status`
/// that writes its index) and one
/// `worktree remove` of the unfinished slot, whose tree only moves into the trash; no `status` of it
#[test]
fn a_lease_get_that_removes_an_unfinished_slot() {
  let repo = repo_with_branches();
  let (_home, environment) = lease_environment(&repo);
  let slot = free_slots(&environment, 1).remove(0);
  let context = LeaseContext::resolve(&environment, None).unwrap();
  let pool = Pool::new(std::path::Path::new(&canonical_path(std::path::Path::new(&context.dirs.git_common_dir))));
  pool
    .update(std::time::Duration::from_secs(10), |store| {
      let unfinished = store.slots.iter_mut().find(|free| free.path == slot).unwrap();
      unfinished.name = String::new();
      unfinished.returned = None;
      unfinished.returned_at = None;
      Ok(())
    })
    .unwrap();
  let got = lease_get(&context, &environment, &LeaseGetArgs::default()).unwrap();
  assert_eq!(got.removed_unfinished.len(), 1, "{got:?}");
  if cfg!(target_os = "macos") {
    assert_git_processes(
      &context.git,
      &[("checkout", 1), ("config", 1), ("rev-parse", 2), ("status", 1), ("update-index", 1), ("worktree", 3)],
    );
  } else {
    assert_git_processes(&context.git, &[("checkout", 1), ("config", 1), ("rev-parse", 2), ("status", 1), ("worktree", 2)]);
  }
}

/// `brd lease get` of a new slot in a repository that keeps objects of Git LFS, whose smudge filter downloads: the
/// processes of a new slot (on macOS a clone, elsewhere the registration and the full checkout), its checkout with the
/// pointers (`-c` options, no process), and one `git lfs pull` after the clones lock; a fake `git lfs` answers it.
/// Elsewhere than macOS the `status` that writes the index of the full checkout follows
#[test]
fn a_lease_get_of_a_new_slot_with_files_of_git_lfs() {
  let _hermetic = HermeticGit::new();
  let repo = repo_with_branches();
  append_config(repo.path(), &[("filter.lfs.smudge", "cat"), ("filter.lfs.clean", "cat")]);
  std::fs::create_dir_all(repo.path().join(".git").join("lfs").join("objects")).unwrap();
  let (_home, mut environment) = lease_environment(&repo);
  let directory = tempfile::tempdir().unwrap();
  let git = fake_executable(directory.path(), "git", "case \" $* \" in\n*\" lfs pull \"*) ;;\n*) exec git \"$@\";;\nesac");
  environment.git = Some(git.to_str().unwrap().to_string());
  let context = LeaseContext::resolve(&environment, None).unwrap();
  let got = lease_get(&context, &environment, &LeaseGetArgs::default()).unwrap();
  assert!(!got.reused, "{got:?}");
  if cfg!(target_os = "macos") {
    assert_git_processes(
      &context.git,
      &[
        ("checkout", 1),
        ("config", 1),
        ("lfs", 1),
        ("rev-parse", 2),
        ("status", 1),
        ("update-index", 1),
        ("worktree", 2),
      ],
    );
  } else {
    assert_git_processes(
      &context.git,
      &[("checkout", 1), ("config", 1), ("lfs", 1), ("rev-parse", 2), ("status", 1), ("worktree", 1)],
    );
  }
}

/// `brd pick --dry-run` of a commit whose prefix names a branch the target has, a fast-forward: the check without a
/// replay and without the follow (the paths of the move: the config, `ls-files -u`, the index entry of `f0.txt` and
/// its content, no dry run on a copy of the index), the grouping, the diffs of the dependency check (`log --raw` of the
/// commits ahead and the copy, one `cat-file` of their blobs), and the check of the worktree's tree that the dry run reports (one
/// `rev-parse` of its git dir, HEAD and tree; no record, no `diff-tree`)
#[test]
fn a_pick_into_a_branch_the_target_has() {
  let (repo, _) = repo_with_subjects(&[("README.md", "readme\n")], &["(own) Add c"]);
  let lane = TestWorktree::detached(&repo);
  lane.commit("(own) Change c", "f0.txt", "changed\n");
  let (context, output) = pick_from(&repo, lane, |args| args.dry_run = true);
  assert_eq!((output.picked.len(), output.dependencies.len()), (1, 0));
  assert_processes(
    &context,
    &[
      ("cat-file", 3),
      ("config", 1),
      ("diff-tree", 1),
      ("for-each-ref", 1),
      ("hash-object", 1),
      ("log", 4),
      ("ls-files", 1),
      ("merge-base", 4),
      ("remote", 1),
      ("rev-list", 1),
      ("rev-parse", 4),
      ("symbolic-ref", 1),
    ],
  );
}

/// The processes of the target conflict check of `brd safe-push`: before the lock, the fetch of the target takes the
/// baseline and its upstream of the command (`RepoContext::baseline`: one `for-each-ref` beside HEAD's branch and the
/// remotes, which the sync takes too), then fetches it (`fetch`); HEAD's branch does not outlive the fetch
/// (`RepoContext::over_network`), so the guards of the sync read it again under the lock (`symbolic-ref`); after the
/// sync, one `replay` of the branch onto the target tip that the sync read
const TARGET_CHECK: &[(&str, u32)] = &[("fetch", 1), ("for-each-ref", 1), ("replay", 1), ("symbolic-ref", 1)];

/// What `brd safe-push auth --dry-run` runs besides the target conflict check (`a_safe_push_check`); the lost bindings of
/// the landing gate are one `log` of the originals and the copies
fn safe_push_check() -> Vec<(&'static str, u32)> {
  with_process_deltas(FIRST_SYNC, &[("cat-file", 2), ("diff-tree", 1), ("for-each-ref", 1), ("log", 6), ("merge-tree", -1)])
}

/// `base` with the counts of `more` added, by subcommand
fn with_more(base: &[(&'static str, u32)], more: &[(&'static str, u32)]) -> Vec<(&'static str, u32)> {
  let mut all: BTreeMap<&str, u32> = base.iter().copied().collect();
  for (subcommand, count) in more {
    *all.entry(subcommand).or_default() += count;
  }
  all.into_iter().collect()
}

/// `assert_processes` of a `brd safe-push` that runs `expected` and the target conflict check (`TARGET_CHECK`)
#[track_caller]
fn assert_safe_push_processes(context: &RepoContext, expected: &[(&str, u32)]) {
  let mut all: BTreeMap<&str, u32> = expected.iter().copied().collect();
  for (subcommand, count) in TARGET_CHECK {
    *all.entry(subcommand).or_default() += count;
  }
  let all: Vec<(&str, u32)> = all.into_iter().collect();
  assert_processes(context, &all);
}

/// `brd safe-push auth --dry-run` on Space: the sync, then what the start is decided on, nothing pushed. The target, the
/// stack and the tips come from the sync's report, the Space and the GitHub repository from the push URL of `origin` in
/// the remotes of the command (`remote -v`, which the sync takes too) and the Space settings (`cat-file`); the dangling
/// references take the grouping from the report too and read the commits with their new mapping notes (`log`) and the
/// branch tips (`for-each-ref`) for the trial; the landing gate reads the names the commits use and add for the missing
/// declarations, in the same trial session: the changes of the commits (`log`) and the summaries of their source blobs
/// (`cat-file`); the session takes the commit the sync built on and the baseline commit from the report
/// (`SyncReport::base`, `baseline_commit`), not from git; the review (`log`, `diff-tree`) reads its own; and the target
/// conflict check (`TARGET_CHECK`)
#[test]
fn a_safe_push_check() {
  let space = Space::new(&["(auth) Add login", "(ui) Add form"]);
  let options = RepoOptions {
    repo: None,
    prefix: Some(PREFIX),
    full_ids: false,
    no_cache: false,
  };
  let environment = space.environment();
  let context = RepoContext::resolve(&environment, &options).unwrap();
  let args = SafePushArgs {
    branch: "auth".to_string(),
    dry_run: true,
    ..SafePushArgs::default()
  };
  let output = safe_push(&context, &args, &environment).unwrap();
  assert!(output.push_needed && output.robot.is_none(), "{output:?}");
  assert_safe_push_processes(&context, &safe_push_check());
}

/// `brd safe-push auth`, a start through the API: what `a_safe_push_check` decides on, then the run of the engine
/// (`operations::land_execute`): the cheap witness before the lock and the full one under it, each one `for-each-ref` of
/// the refs of the plan, the push of the commit they froze after the lock (`push`, with the size check of what it adds:
/// `log`, `cat-file`, and the check of its remote-tracking ref, `for-each-ref`), and the late witness of the pushed branch before the start (`for-each-ref`); the start is HTTP
#[test]
fn a_safe_push_start() {
  let space = Space::new(&["(auth) Add login", "(ui) Add form"]);
  let environment = space.environment();
  let context = space_context(&environment);
  let args = SafePushArgs {
    branch: "auth".to_string(),
    ..SafePushArgs::default()
  };
  let output = safe_push(&context, &args, &environment).unwrap();
  assert!(output.robot.is_some() && output.pushed.len() == 1, "{output:?}");
  assert_safe_push_processes(&context, &with_more(&safe_push_check(), &[("cat-file", 1), ("for-each-ref", 4), ("log", 1), ("push", 1)]));
}

/// `brd land auth` with the flags `flags` sets, in a repository whose `origin` (off GitHub and off Patronus) has its master
/// and that lands by a push into it: the context the command ran in, and what it answered
fn land_by_push(flags: impl FnOnce(&mut LandArgs)) -> (RepoContext, LandOutput) {
  let (repo, remote) = repo_with_remote(&["(auth) Add login"]);
  git(&repo, &["push", "-q", remote.path().to_str().unwrap(), "refs/remotes/origin/master:refs/heads/master"]);
  git(&repo, &["config", "branchdeck.landing", "push"]);
  let context = context(&repo);
  let mut args = LandArgs {
    branch: "auth".to_string(),
    ..LandArgs::default()
  };
  flags(&mut args);
  let output = land(&context, &args, &environment(repo.path())).unwrap();
  (context, output)
}

/// `brd land auth --dry-run` of a repository that lands by a push into a remote off GitHub and off Patronus: the sync, then
/// what the push is decided on, nothing pushed
#[test]
fn a_land_check_by_a_push() {
  let (context, output) = land_by_push(|args| args.dry_run = true);
  assert!(!output.landed, "{output:?}");
  assert_processes(&context, LAND_CHECK);
}

/// `brd land auth --allow-checks-not-passed`: what `a_land_check_by_a_push` decides on, then the run of the engine: the witness
/// before the lock and under it (`for-each-ref` each, the checked out branch `symbolic-ref`), the push of the copy into
/// master by the push URL of `origin` (the upstream of the baseline and its URL, read again after the lock, where the
/// engine refuses a baseline that tracks another branch now: `for-each-ref`, `remote` twice; `push`, with the size
/// check of what it adds: `log`, `cat-file`)
#[test]
fn a_land_by_a_push() {
  let (context, output) = land_by_push(|args| args.allow_checks_not_passed = true);
  assert!(output.landed, "{output:?}");
  // The baseline push advances its tracking ref locally by CAS after the network push; it does not fetch.
  let run = [
    ("cat-file", 1),
    ("for-each-ref", 3),
    ("log", 1),
    ("push", 1),
    ("remote", 2),
    ("rev-parse", 1),
    ("symbolic-ref", 1),
    ("update-ref", 1),
  ];
  assert_processes(&context, &with_more(LAND_CHECK, &run));
}

/// What `brd land auth --dry-run` runs by a push (`a_land_check_by_a_push`): the sync (no walk for the status of auth,
/// which has no remote branch: the commits it built are its unpushed ones), with the remotes of the command and
/// their push URLs (`remote -v`), from which the push URL of `origin` for Space comes too, and the trial of the landing
/// gate in the session of the sync's report (`log`, `cat-file`, and one `log` of the lost bindings); no Space settings of a remote off Patronus, no fetch, no
/// check against the newest target: a push is its own
const LAND_CHECK: &[(&str, u32)] = &[
  ("cat-file", 2),
  ("config", 1),
  ("fast-import", 2),
  ("for-each-ref", 2),
  ("log", 7),
  ("merge-base", 1),
  ("notes", 1),
  ("remote", 1),
  ("rev-parse", 1),
  ("show-ref", 1),
  ("symbolic-ref", 1),
  ("update-ref", 1),
  ("var", 1),
];

/// `brd safe-push form --dry-run` of a branch stacked on auth: what `a_safe_push_check` runs, and the trial build of form
/// alone (`alone`) in the same trial session as the dangling references, so no second `log` or `for-each-ref`: its
/// build (`merge-tree`, `fast-import`) and the changes of the commits for the names they use (`log`). The sync of the
/// stack builds form on auth without a merge and looks for the notes of the stack (`show-ref`). The `stack_not_landed`
/// refusal before it opened a second trial session for the same build: 40 processes
#[test]
fn a_safe_push_check_of_a_stacked_branch() {
  let space = Space::new(&["(auth) Add login", "(auth/form) Add form"]);
  let environment = space.environment();
  let context = space_context(&environment);
  let args = SafePushArgs {
    branch: "form".to_string(),
    dry_run: true,
    ..SafePushArgs::default()
  };
  let output = safe_push(&context, &args, &environment).unwrap();
  assert_eq!(output.lands, ["auth", "form"]);
  assert!(output.alone.as_ref().is_some_and(|alone| alone.result == "builds"), "{output:?}");
  // the alone trial reads the names the landing gate reads, in the same session
  assert_safe_push_processes(&context, &with_more(&safe_push_check(), &[("fast-import", 1), ("show-ref", 1)]));
}

/// `brd safe-push auth --whole-stack --dry-run` of a stack that forks into form and side: what `a_safe_push_check` runs,
/// with the sync of three stacked branches and their stack branch (one more `fast-import` and `update-ref` each for
/// the second child and the stack branch, and the notes of the stack, `show-ref`; a remote status walk, `rev-list`,
/// only for the stack branch: the branches without a remote branch take the commits the sync built), and the review of the stack branch's commits; the stack, its stack branch and its remote status come
/// from the sync's report, the text of its pull request from the descriptions the sync read: no trial build alone, no
/// process of its own; the landing gate reads the names of the commits as `a_safe_push_check` does
#[test]
fn a_safe_push_check_of_the_whole_stack() {
  let space = Space::new(&["(auth) Add login", "(auth/form) Add form", "(auth/side) Add side"]);
  let environment = space.environment();
  let context = space_context(&environment);
  let args = SafePushArgs {
    branch: "auth".to_string(),
    dry_run: true,
    whole_stack: true,
    ..SafePushArgs::default()
  };
  let output = safe_push(&context, &args, &environment).unwrap();
  assert_eq!(output.lands, ["auth", "form", "side"]);
  assert!(output.refusals.is_empty() && output.push_needed && output.alone.is_none(), "{output:?}");
  assert_safe_push_processes(
    &context,
    &[
      ("cat-file", 3),
      ("config", 1),
      ("diff-tree", 1),
      ("fast-import", 5),
      ("for-each-ref", 2),
      ("log", 8),
      ("merge-base", 1),
      ("merge-tree", 1),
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

/// `brd safe-push auth --whole-stack` over a stack branch someone moved back on the remote to an older build since the
/// sync (D4): the sync of a stack it built already (no build), what the start is decided on and the review of the stack
/// branch's commits, then the refused push of the stack branch, the fetch of what the remote has now (its
/// remote-tracking ref moved from the tip read before: one `for-each-ref`, one `update-ref`) and its remote status,
/// the push again over it, once, each push with the size check of what it adds (`log`, `cat-file`) and the one that
/// goes with the check of its remote-tracking ref (`for-each-ref`); the witness of the engine (one `for-each-ref` before the lock, one under it, one of the pushed stack branch before the start);
/// and the target conflict check (`TARGET_CHECK`)
#[test]
fn a_safe_push_of_the_whole_stack_over_a_moved_remote() {
  let space = forking_stack();
  stack_remote_moved_back(&space);
  let environment = space.environment();
  let context = space_context(&environment);
  let args = SafePushArgs {
    branch: "auth".to_string(),
    whole_stack: true,
    ..SafePushArgs::default()
  };
  let output = safe_push(&context, &args, &environment).unwrap();
  assert!(output.pushed.len() == 1 && output.pushed[0].pushed_over && output.robot.is_some(), "{output:?}");
  assert_eq!(space.remote_tip(STACK), space.local_tip(STACK));
  assert_safe_push_processes(
    &context,
    &[
      ("cat-file", 5),
      ("config", 1),
      ("diff-tree", 1),
      ("fetch", 1),
      ("for-each-ref", 8),
      ("log", 12),
      ("merge-base", 1),
      ("push", 2),
      ("reflog", 1),
      ("remote", 1),
      ("rev-list", 2),
      ("rev-parse", 1),
      ("symbolic-ref", 1),
      ("update-ref", 1),
    ],
  );
}

/// The context of the environment of a Space fixture, after its sync
fn space_context(environment: &bd_core::context::Environment) -> RepoContext {
  let options = RepoOptions {
    repo: None,
    prefix: Some(PREFIX),
    full_ids: false,
    no_cache: false,
  };
  RepoContext::resolve(environment, &options).unwrap()
}

/// `brd robot auth` of a synced branch without a robot: the grouping (HEAD, then the baseline and the branches under the
/// prefix with their local and pushed tips in one listing, `log`, the stores) and the Space repository (`cat-file`);
/// the listing and the push URL of `origin` share the remotes of the command (`remote -v`)
#[test]
fn a_robot() {
  let space = Space::new(&["(auth) Add login"]);
  let environment = space.environment();
  sync(&space_context(&environment)).unwrap();
  let context = space_context(&environment);
  let output = robot(
    &context,
    &RobotArgs {
      branch: Some("auth".to_string()),
      ..RobotArgs::default()
    },
    &environment,
  )
  .unwrap();
  assert!(output.robot.is_none(), "{output:?}");
  assert_processes(
    &context,
    &[("cat-file", 1), ("config", 1), ("for-each-ref", 1), ("log", 1), ("remote", 1), ("rev-parse", 2)],
  );
}

/// `brd robot-stats`: the Space repository from the remotes of the command (`remote -v`), the baseline and the branch of
/// origin it tracks from HEAD's branch (`symbolic-ref`) and one listing with the same remotes (`for-each-ref`); no
/// grouping, no sync
#[test]
fn a_robot_stats() {
  let space = Space::new(&["(auth) Add login"]);
  let environment = space.environment();
  let context = space_context(&environment);
  robot_stats(&context, &RobotStatsArgs::default(), &environment).unwrap();
  assert_processes(&context, &[("for-each-ref", 1), ("remote", 1), ("rev-parse", 1), ("symbolic-ref", 1)]);
}

/// `brd request-review auth --push --dry-run`: the sync, which says the remote lacks auth, the plan of its push, and the
/// review of Patronus (`log`, `diff-tree`)
#[test]
fn a_request_review_check() {
  let (_space, _github, environment) = needs_code_owner("NOT_ADDED");
  let context = space_context(&environment);
  let args = RequestReviewArgs {
    branch: "auth".to_string(),
    reviewers: Vec::new(),
    push: true,
    dry_run: true,
    after_landing: false,
  };
  let output = request_review(&context, &args, &environment).unwrap();
  assert_eq!(output.reviewers.len(), 1, "{output:?}");
  assert_processes(
    &context,
    &[
      ("cat-file", 1),
      ("config", 1),
      ("diff-tree", 1),
      ("for-each-ref", 1),
      ("log", 5),
      ("merge-base", 1),
      ("remote", 1),
      ("rev-parse", 1),
      ("symbolic-ref", 1),
    ],
  );
}

/// `brd group --dry-run` of a plan with a description, with the prefix of the config: the current descriptions come from
/// the one `git config` of the command, the regroup's snapshot reads no config
#[test]
fn a_group_dry_run_with_a_description() {
  let repo = repo_with_branches();
  let context = context_with_the_config_prefix(&repo);
  let plan = tempfile::NamedTempFile::new().unwrap();
  std::fs::write(plan.path(), r#"{"descriptions": {"auth": {"title": "Login"}}}"#).unwrap();
  let args = GroupArgs {
    plan: plan.path().to_path_buf(),
    rewrite: RewriteArgs {
      dry_run: true,
      ..RewriteArgs::default()
    },
  };
  let output = group(&context, &args).unwrap();
  assert_eq!(output.described, ["auth"]);
  assert_processes(
    &context,
    &[("cat-file", 1), ("config", 1), ("for-each-ref", 1), ("log", 1), ("remote", 1), ("rev-parse", 3)],
  );
}

/// The host objects of `bd-host`: `have` is one `cat-file`, `ingest` of a small pack the config, `unpack-objects` and one ref
/// transaction, `show` one `cat-file`, and the give-back of a run that sent a pack one more ref transaction
#[test]
fn the_host_objects_have_ingest_and_show() {
  let repo = repo_with_branches();
  let path = repo.path().to_str().unwrap();
  let base = repo.head();
  let client = TestRepo::new_empty();
  client.clone_from(repo.path()).unwrap();
  let commit = client.create_commit("Client change", "client.txt", "client\n");
  let pack = client
    .git_executor()
    .cmd(&["pack-objects", "--revs", "--thin", "--stdout", "-q"], client.path_str())
    .stdin(format!("{commit}\n^{base}\n").as_bytes())
    .bytes()
    .unwrap();
  let (_home, environment) = lease_environment(&repo);
  let context = || LeaseContext::resolve(&environment, None).unwrap();

  let have = context();
  assert_eq!(git_ops::host_objects::present_commits(&have.git, path, &[base.clone(), commit.clone()]).unwrap(), [base]);
  assert_git_processes(&have.git, &[("cat-file", 1), ("rev-parse", 1)]);
  let ingest = context();
  let target = lease_pool::host_refs::HostRef::Run("run-1".to_string());
  lease_pool::host_refs::ingest(&ingest.git, &ingest.dirs, &target, &commit, &mut std::io::Cursor::new(pack), ingest.lock_timeout).unwrap();
  assert_git_processes(&ingest.git, &[("config", 1), ("rev-parse", 1), ("unpack-objects", 1), ("update-ref", 1)]);
  let show = context();
  git_ops::host_objects::show_commit(&show.git, path, &commit, Some("client.txt"), &["README.md".to_string()]).unwrap();
  assert_git_processes(&show.git, &[("cat-file", 1), ("rev-parse", 1)]);
  let deleted = context();
  assert!(
    lease_pool::host_refs::delete_run_ref(&deleted.git, &deleted.dirs, "run-1", deleted.lock_timeout)
      .unwrap()
      .is_some()
  );
  assert_git_processes(&deleted.git, &[("rev-parse", 1), ("update-ref", 1)]);
  let none = context();
  assert_eq!(lease_pool::host_refs::delete_run_ref(&none.git, &none.dirs, "run-1", none.lock_timeout).unwrap(), None);
  assert_git_processes(&none.git, &[("rev-parse", 1)]);
}

/// The read ahead of the waiting requests of Your Turn (`app_api::reads::review_prefetch`) of three pull requests into
/// master whose heads the clone lacks: one `cat-file` finds them missing; one fetch of every head (the presence of the
/// heads, the bases and their tracking refs, the GitHub repository and the remotes, the fetch), one `cat-file` and one
/// `rev-parse` of every merge base; then one `diff-tree --stdin` of every range and one `cat-file --batch` of their
/// blobs. Nothing per request: on the IntelliJ monorepo a read per request ran 20 to 41 processes for 20 of them
#[test]
fn the_read_ahead_of_n_waiting_requests_is_one_fetch_and_one_diff_tree() {
  use domain_types::review_request::FetchReviewHeadParams;
  use file_diffs::service::FileDiffs;
  use git_executor::git_command_executor::ProgressStop;
  use object_cache::cache::ObjectCache;
  use review_plan::PlanSources;
  use review_plan::reading::ahead_readings;
  use sync_core::review_fetch::{AheadPair, fetch_review_pairs, local_review_pairs};
  const GITHUB_URL: &str = "https://github.com/acme/monorepo.git";

  // github.com/acme/monorepo: three pull requests into master, a file each, also as `refs/pull/<n>/head`; the clone was
  // made before them
  let github = TestRepo::new();
  let base = github.create_commit("Initial", "README.md", "# Test\n");
  let local = TestRepo::new_empty();
  local.clone_from(github.path()).unwrap();
  let mut params = Vec::new();
  for number in 1..=3u32 {
    github.checkout("master").unwrap();
    github.checkout_new_branch(&format!("p/{number}")).unwrap();
    let head = github.create_commit(&format!("Part {number}"), &format!("part{number}.txt"), "part\n");
    git(&github, &["update-ref", &format!("refs/pull/{number}/head"), &head]);
    params.push(FetchReviewHeadParams {
      repository_path: local.path_str().to_string(),
      number,
      head_ref_name: format!("p/{number}"),
      head_ref_oid: head,
      base_ref_name: "master".to_string(),
      base_ref_oid: base.clone(),
      is_cross_repository: false,
    });
  }
  local.set_config(&format!("url.{}.insteadOf", github.path_str()), GITHUB_URL).unwrap();
  local.set_config("branchdeck.githubRepository", "acme/monorepo").unwrap();
  git(&local, &["remote", "set-url", "origin", GITHUB_URL]);

  let git = test_utils::process_budget::counting();
  let path = local.path_str();
  assert!(local_review_pairs(&git, path, &params).unwrap().iter().all(|pair| *pair == AheadPair::Missing));
  let stop = ProgressStop {
    idle_timeout: None,
    is_cancelled: &|| false,
  };
  let ranges: Vec<(String, String)> = fetch_review_pairs(&git, path, &params, &stop)
    .unwrap()
    .into_iter()
    .map(|pair| match pair {
      AheadPair::Pair(pair) => (pair.base, pair.head),
      other => panic!("not fetched: {other:?}"),
    })
    .collect();
  let (cache, file_diffs) = (ObjectCache::disabled(), FileDiffs::default());
  let sources = PlanSources {
    cache: &cache,
    file_diffs: &file_diffs,
    index: None,
  };
  let mut to_read = vec![0; ranges.len()];
  ahead_readings(&git, sources, path, &ranges, false, |index, reading| to_read[index] = reading.to_read()).unwrap();
  assert_eq!(to_read, [1, 1, 1], "each adds a text to read");
  assert_git_processes(&git, &[("cat-file", 4), ("config", 2), ("diff-tree", 1), ("fetch", 1), ("rev-parse", 1)]);
}

/// The processes of a warm sync of the repository of `environment` (`brd sync` after one that took in what changed), the
/// first part of every command of a review after landing but its start
fn warm_sync(environment: &bd_core::context::Environment) -> Vec<(String, u32)> {
  sync(&space_context(environment)).unwrap();
  let context = space_context(environment);
  sync(&context).unwrap();
  context
    .git
    .process_stats()
    .unwrap()
    .by_command()
    .into_iter()
    .map(|(subcommand, stats)| (subcommand, stats.count))
    .collect()
}

/// `assert_processes` of a command that ran what `synced` counts (a warm sync, another command) and `more`
#[track_caller]
fn assert_after_sync(context: &RepoContext, synced: &[(String, u32)], more: &[(&'static str, u32)]) {
  let mut all: BTreeMap<&str, u32> = synced.iter().map(|(subcommand, count)| (subcommand.as_str(), *count)).collect();
  for (subcommand, count) in more {
    *all.entry(subcommand).or_default() += count;
  }
  assert_processes(context, &all.into_iter().collect::<Vec<_>>());
}

/// The mark of a review after landing ahead of the landing (`brd request-review --after-landing` before it, its reviewer
/// named), after a warm sync: the code-owner review of the branch it is refused by (its commits, `log`, and the files
/// they change, `diff-tree`, then Patronus over HTTP), the push of its head and base (one `ls-remote`, one `merge-base`
/// of the fork point, one atomic push), the draft over HTTP
#[test]
fn a_mark_of_a_review_after_landing() {
  let (space, _, environment) = crate::remote_fixture_test::shown_space();
  space.publish_target();
  let synced = warm_sync(&environment);
  let mark = space_context(&environment);
  let args = RequestReviewArgs {
    branch: "auth".to_owned(),
    after_landing: true,
    reviewers: vec!["alice".to_owned()],
    ..RequestReviewArgs::default()
  };
  let output = request_review(&mark, &args, &environment).unwrap();
  assert!(output.shown.as_ref().is_some_and(|shown| shown.marked), "{output:?}");
  assert_after_sync(&mark, &synced, &[("diff-tree", 1), ("log", 1), ("ls-remote", 1), ("merge-base", 1), ("push", 1)]);
}

/// A review after landing through `brd`, each command on a counting executor of its own (`shown_space`, its reviewer
/// named): the start is the Safe Push start of the branch that also pushes the head and the base of the review (one
/// `ls-remote`, one `merge-base` of the fork point, one atomic push) before the start through the API. After a warm
/// sync each: the open after the merge runs no git when the head of the review is what the robot landed; the extend by a fix that landed (`brd request-review` without a flag: its read of the code-owner
/// review first, `log`, finds no pull request but the shown one) reads the head and base the remote has (`ls-remote`), the
/// commits it needs (`cat-file`) and `commit.gpgsign` (`config`), pre-filters the fix against `base..head` (two
/// `rev-list`s, one `diff-tree`, one `patch-id`), replays the fix (`replay`) and pushes it; the close
/// reads the branches the remote has (`ls-remote`) and deletes them in one push. The GitHub and Patronus reads are HTTP
#[test]
fn a_review_after_landing() {
  let (space, repository, environment) = crate::remote_fixture_test::shown_space();
  space.publish_target();
  let start = space_context(&environment);
  let args = SafePushArgs {
    branch: "auth".to_string(),
    request_review: true,
    reviewers: vec!["alice".to_owned()],
    ..SafePushArgs::default()
  };
  let output = safe_push(&start, &args, &environment).unwrap();
  assert!(output.robot.is_some(), "{output:?}");
  // the same start without the review, in a repository of its own
  let (plain_space, _, plain_environment) = crate::remote_fixture_test::shown_space();
  plain_space.publish_target();
  let plain = space_context(&plain_environment);
  let plain_args = SafePushArgs {
    branch: "auth".to_string(),
    ..SafePushArgs::default()
  };
  assert!(safe_push(&plain, &plain_args, &plain_environment).unwrap().robot.is_some());
  let plain_counts: Vec<(String, u32)> = plain
    .git
    .process_stats()
    .unwrap()
    .by_command()
    .into_iter()
    .map(|(subcommand, stats)| (subcommand, stats.count))
    .collect();
  assert_after_sync(&start, &plain_counts, &[("ls-remote", 1), ("merge-base", 1), ("push", 1)]);

  let tip = space.local_tip(AUTH);
  space.set_robots(vec![robot_json("r1", "SUCCESS", "auth", &tip)]);
  let synced = warm_sync(&environment);
  let open = space_context(&environment);
  let args = RequestReviewArgs {
    branch: "auth".to_owned(),
    after_landing: true,
    ..RequestReviewArgs::default()
  };
  request_review(&open, &args, &environment).unwrap();
  assert_after_sync(&open, &synced, &[]);

  // a fix landed: what its robot took is on the target as the repository fetched it, the target has a copy of it
  space.land_on_target("auth.txt", "auth\n", "Add auth");
  git(&space.repo, &["fetch", "-q", "origin", "master"]);
  let target = git(&space.repo, &["rev-parse", "refs/remotes/origin/master"]);
  let landed_fix = space.land_on_target("auth.txt", "auth 2\n", "Fix auth");
  git(&space.repo, &["fetch", "-q", "origin", "master"]);
  let source = git(&space.repo, &["commit-tree", &format!("{landed_fix}^{{tree}}"), "-p", &target, "-m", "(auth) Fix auth"]);
  let mut fix = robot_json("r2", "SUCCESS", "auth", &source);
  fix["startDateTime"] = serde_json::json!(crate::remote_fixture_test::minutes_ago(30));
  space.set_robots(vec![robot_json("r1", "SUCCESS", "auth", &tip), fix]);
  let synced = warm_sync(&environment);
  let extend = space_context(&environment);
  let args = RequestReviewArgs {
    branch: "auth".to_owned(),
    ..RequestReviewArgs::default()
  };
  let output = request_review(&extend, &args, &environment).unwrap();
  assert!(output.shown.as_ref().is_some_and(|shown| shown.extended.is_some()), "{output:?}");
  assert_after_sync(
    &extend,
    &synced,
    &[
      ("cat-file", 1),
      ("config", 1),
      ("diff-tree", 1),
      ("log", 1),
      ("ls-remote", 1),
      ("patch-id", 1),
      ("push", 1),
      ("replay", 1),
      ("rev-list", 2),
    ],
  );

  repository.update(|state| {
    let reviewer = &mut state.pulls[0].pull_request.reviewers[0];
    reviewer.state = domain_types::pull_request::ReviewerState::Approved;
    reviewer.requested = false;
  });
  let synced = warm_sync(&environment);
  let close = space_context(&environment);
  let args = bd_remote::shown_command::CloseReviewArgs {
    branch: "auth".to_owned(),
    ..bd_remote::shown_command::CloseReviewArgs::default()
  };
  let output = bd_remote::shown_command::close_review(&close, &args, &environment).unwrap();
  assert!(output.closed, "{output:?}");
  assert_after_sync(&close, &synced, &[("ls-remote", 1), ("push", 1)]);
}

/// `brd update` of branch-deck#284 after its fetch: a commit and its fixup that GitHub squashed under the noreply address
/// of the user. The check conflicts and asks GitHub once, before the lock (one GraphQL search, no process for the fixed
/// token): the ask reads the GitHub repository of the branches from the config (`branchdeck.githubRepository`, one
/// `config` of the snapshot), then the pairing by the merged pull request reads what update-core's
/// `a_conflicting_update_of_a_pull_request_squashed_under_a_noreply_address_reads_its_merge_commit_once` pins (one `log`
/// of the merge commit's author, one `rev-list` of the head), and the update applies with both commits landed as the
/// squash. A clean update asks nothing (`a_clean_update_asks_no_merged_pull_requests` of update-core). The session refs
/// that the `rev-parse` of the directories of the command lists name none of the worktree: no `cat-file` looks for one
#[test]
fn a_conflicting_brd_update_of_a_pull_request_squashed_under_a_noreply_address_asks_github_once() {
  let (upstream, clone, squash) = crate::fixture_test::squashed_under_noreply("a\nB2\nc\n");
  let (_server, fake, environment) = crate::fixture_test::github_that_merged(&clone, &clone.head(), &squash);
  let options = RepoOptions {
    repo: Some(clone.path()),
    prefix: Some(PREFIX),
    full_ids: true,
    no_cache: false,
  };
  let context = RepoContext::resolve(&environment, &options).unwrap();
  let args = bd_update::update_command::UpdateArgs {
    no_fetch: true,
    ..bd_update::update_command::UpdateArgs::default()
  };
  let output = bd_update::update_command::update(&context, &environment, &args).unwrap();
  assert!(matches!(output, bd_update::update_command::UpdateCommandOutput::Update(_)), "{output:?}");
  assert_eq!(clone.head(), upstream.head());
  assert_eq!(fake.requests_to("POST", "/graphql").len(), 1);
  // the config of the ask
  assert_processes(&context, &with_process_deltas(NOREPLY_SQUASH_UPDATE, &[("config", 1)]));
}

/// `brd series list --base master`, `import`, `archive`, and `drop`: `list` reads only `refs/branch-deck/series/*`
/// (ignoring `refs/tags/*`) and skips merge-base/patch-equivalence when `behind == 0`; `drop` and `archive` each do
/// one `for-each-ref` and one `update-ref` transaction
#[test]
fn series_list_import_archive_and_drop() {
  let repo = repo_with_baseline(&[("a.txt", "a\n")]);
  let base = git(&repo, &["rev-parse", "HEAD"]);
  write(&repo, "b.txt", "b\n");
  commit_all(&repo, "Add b", 1_700_000_100);
  let tip = git(&repo, &["rev-parse", "HEAD"]);
  let env = environment(repo.path());

  // Empty list: 1 rev-parse (LeaseContext) + 1 rev-parse (--base) + 1 for-each-ref
  let list_empty = LeaseContext::resolve(&env, None).unwrap();
  let listed = series_list(&list_empty, &SeriesListArgs { base: Some(base.clone()) }).unwrap();
  assert_eq!(listed.series.len(), 0);
  assert_git_processes(&list_empty.git, &[("for-each-ref", 1), ("rev-parse", 2)]);

  // Import one series
  let import_ctx = LeaseContext::resolve(&env, None).unwrap();
  let imported = series_import(
    &import_ctx,
    &SeriesImportArgs {
      name: "task-1".to_string(),
      rev_spec: tip.clone(),
      rev: Some(1),
      base: Some(base.clone()),
    },
  )
  .unwrap();
  assert_eq!(imported.rev, 1);
  assert_git_processes(
    &import_ctx.git,
    &[("for-each-ref", 1), ("merge-base", 1), ("mktag", 1), ("rev-parse", 3), ("update-ref", 1), ("var", 1)],
  );

  // List 1 active unlanded series with behind == 0: no merge-base or patch_equivalents call needed
  let list_one = LeaseContext::resolve(&env, None).unwrap();
  let listed = series_list(&list_one, &SeriesListArgs { base: Some(base.clone()) }).unwrap();
  assert_eq!(listed.series.len(), 1);
  assert_git_processes(&list_one.git, &[("for-each-ref", 1), ("rev-list", 1), ("rev-parse", 2)]);

  // Archive: 1 rev-parse (LeaseContext) + 1 for-each-ref (active, history, archive target) + 1 update-ref
  let archive_ctx = LeaseContext::resolve(&env, None).unwrap();
  let archived = series_archive(&archive_ctx, &SeriesArchiveArgs { name: "task-1".to_string() }).unwrap();
  assert_eq!(archived.commit_sha, tip);
  assert_git_processes(&archive_ctx.git, &[("for-each-ref", 1), ("rev-parse", 1), ("update-ref", 1)]);

  // Re-import and Drop: 1 rev-parse (LeaseContext) + 1 for-each-ref + 1 update-ref
  let _ = series_import(
    &LeaseContext::resolve(&env, None).unwrap(),
    &SeriesImportArgs {
      name: "task-2".to_string(),
      rev_spec: tip,
      rev: Some(1),
      base: Some(base),
    },
  )
  .unwrap();
  let drop_ctx = LeaseContext::resolve(&env, None).unwrap();
  let dropped = series_drop(&drop_ctx, &SeriesDropArgs { name: "task-2".to_string() }).unwrap();
  assert_eq!(dropped.name, "task-2");
  assert_git_processes(&drop_ctx.git, &[("for-each-ref", 1), ("rev-parse", 1), ("update-ref", 1)]);
}

/// `brd series materialize` and `--drop-ref`: replays ordered series in memory via one `CommitChain` (`merge-tree` +
/// `fast-import`), one `cat-file`, one `config` (`commit.gpgsign`), and one `update-ref` CAS transaction; `--drop-ref`
/// runs one `for-each-ref` + one `update-ref` when present and skips `update-ref` when already absent
#[test]
fn series_materialize_and_drop_ref() {
  let repo = repo_with_baseline(&[("a.txt", "a\n")]);
  let base = git(&repo, &["rev-parse", "HEAD"]);
  let env = environment(repo.path());

  // Create two non-conflicting series on base
  git(&repo, &["checkout", "--detach", &base]);
  write(&repo, "s1.txt", "1\n");
  commit_all(&repo, "(s1) Add s1", 1_700_000_100);
  let tip1 = git(&repo, &["rev-parse", "HEAD"]);

  git(&repo, &["checkout", "--detach", &base]);
  write(&repo, "s2.txt", "2\n");
  commit_all(&repo, "(s2) Add s2", 1_700_000_200);
  let tip2 = git(&repo, &["rev-parse", "HEAD"]);

  git(&repo, &["checkout", "master"]);
  let _ = series_import(
    &LeaseContext::resolve(&env, None).unwrap(),
    &SeriesImportArgs {
      name: "s1".to_string(),
      rev_spec: tip1,
      rev: Some(1),
      base: Some(base.clone()),
    },
  )
  .unwrap();
  let _ = series_import(
    &LeaseContext::resolve(&env, None).unwrap(),
    &SeriesImportArgs {
      name: "s2".to_string(),
      rev_spec: tip2,
      rev: Some(1),
      base: Some(base.clone()),
    },
  )
  .unwrap();

  let cand_ref = "refs/branch-deck/queue-candidates/budget-1";
  let mat_ctx = LeaseContext::resolve(&env, None).unwrap();
  let mat = series_materialize(
    &mat_ctx,
    &SeriesMaterializeArgs {
      base: Some(base),
      target_ref: Some(cand_ref.to_string()),
      strip_branch_prefix: true,
      no_hooks: true,
      drop_ref: None,
      series: vec!["s1".to_string(), "s2".to_string()],
    },
  )
  .unwrap();
  assert!(
    matches!(mat, SeriesMaterializeCommandOutput::Materialize(ref out) if out.status == SeriesMaterializeStatus::Ok),
    "{mat:?}"
  );
  assert_git_processes(
    &mat_ctx.git,
    &[
      ("cat-file", 1),
      ("config", 1),
      ("fast-import", 1),
      ("for-each-ref", 2),
      ("merge-tree", 1),
      ("rev-list", 2),
      ("rev-parse", 2),
      ("update-ref", 1),
    ],
  );

  // Drop existing candidate ref: LeaseContext rev-parse + for-each-ref + update-ref
  let drop_ctx = LeaseContext::resolve(&env, None).unwrap();
  let dropped = series_materialize(
    &drop_ctx,
    &SeriesMaterializeArgs {
      drop_ref: Some(cand_ref.to_string()),
      ..SeriesMaterializeArgs::default()
    },
  )
  .unwrap();
  assert!(matches!(dropped, SeriesMaterializeCommandOutput::Drop(ref out) if out.deleted), "{dropped:?}");
  assert_git_processes(&drop_ctx.git, &[("for-each-ref", 1), ("rev-parse", 1), ("update-ref", 1)]);

  // Idempotent drop of absent candidate ref: skips update-ref
  let drop_again_ctx = LeaseContext::resolve(&env, None).unwrap();
  let dropped_again = series_materialize(
    &drop_again_ctx,
    &SeriesMaterializeArgs {
      drop_ref: Some(cand_ref.to_string()),
      ..SeriesMaterializeArgs::default()
    },
  )
  .unwrap();
  assert!(matches!(dropped_again, SeriesMaterializeCommandOutput::Drop(ref out) if !out.deleted), "{dropped_again:?}");
  assert_git_processes(&drop_again_ctx.git, &[("for-each-ref", 1), ("rev-parse", 1)]);
}
