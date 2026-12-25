//! `brd`, the agent command line of Branch Deck (docs/contributing/agent-cli.md): `branch-deck cli <command>`.
//! JSON on stdout, every object with `"schema": 2`; logs on stderr; the exit code of an error is fixed by its code.

pub mod agent_help;
pub mod flag_names;
pub mod install;
pub mod lease_pick;
pub mod schema;
pub mod unattended;

use crate::agent_help::{
  AGENT_HELP, CHECK_HELP, CLOSE_REVIEW_HELP, COMPANION_HELP, DROP_HELP, FIXUP_HELP, FOLD_HELP, GROUP_HELP, LAND_HELP, MOVE_HUNK_HELP, NEED_HELP, PICK_HELP, PLAN_HELP, PUSH_HELP,
  READ_ONLY, REQUEST_REVIEW_HELP, REWORD_HELP, ROBOT_HELP, ROBOT_STATS_HELP, SAFE_PUSH_HELP, SQUASH_HELP, STATUS_HELP, SUGGEST_HELP, UNATTENDED_HELP, UPDATE_HELP, WORKTREES_HELP,
  skill_text,
};
use crate::flag_names::{command_path, renamed_in, unknown_argument};
use crate::install::{InstallArgs, install};
use crate::lease_pick::{LeasePickOutput, returned_after};
use crate::schema::{SchemaArgs, schema};
use crate::unattended::{HookArgs, HookCommand, UnattendedArgs, run_permission_request, unattended};
use bd_agents::agents_command::{AGENTS_HELP, AgentsArgs, AgentsContext, agents};
use bd_agents::agents_dir::AGENTS_DIR_ENV;
use bd_agents::supervisor::Launch;
use bd_core::advice::arguments_advice;
use bd_core::bd_command::{GlobalFlags, app_binary, cli_subcommand, skill_command};
use bd_core::context::{Environment, RepoContext, RepoOptions};
use bd_core::error::{CONFLICT_EXIT, CliError};
use bd_core::output::{WithOperation, write_json};
use bd_core::progress::{CommandSteps, lock_wait_of};
use bd_core::sync_command::sync_in_full;
use bd_core::version::{VERSION, version};
use bd_lease::lease_command::{
  LeaseAdoptOutput, LeaseArgs, LeaseCommand, LeaseContext, LeaseFollowArgs, LeasePickArgs, lease_adopt, lease_clean, lease_get, lease_home, lease_home_ref, lease_reclaim,
  lease_return, lease_status, lease_status_brief, rebind_holder_of_command, refuse_drop_of_home_commits, refuse_reclaimed, refuse_update_in_lease,
};
use bd_lease::series_command::{
  LeaseParkOutput, SERIES_HELP, SeriesArgs, SeriesCommand, SeriesMaterializeCommandOutput, lease_park, series_archive, series_drop, series_import, series_list, series_materialize,
};
use bd_lease::workspace_command::workspace;
use bd_remote::land_command::{LandArgs, land};
use bd_remote::operation_command::{OperationArgs, OperationCommand, forget};
use bd_remote::plan::plan;
use bd_remote::push_command::{PushArgs, push};
use bd_remote::request_review_command::{RequestReviewArgs, request_review};
use bd_remote::robot_command::{RobotArgs, robot};
use bd_remote::robot_stats_command::{RobotStatsArgs, robot_stats};
use bd_remote::safe_push_command::{SafePushArgs, safe_push};
use bd_remote::shown_command::{CloseReviewArgs, close_review};
use bd_remote::status::{StatusArgs, status, status_brief};
use bd_rewrite::check_command::{CheckArgs, check};
use bd_rewrite::commits::{CommitsArgs, commits, commits_brief};
use bd_rewrite::companion_command::{CompanionArgs, CompanionCommand, companion};
use bd_rewrite::describe::{DescribeArgs, describe};
use bd_rewrite::fixup_command::{FixupArgs, FixupOutput, fixup};
use bd_rewrite::fold_command::{FoldArgs, fold};
use bd_rewrite::mark_reviewed_command::{MarkReviewedArgs, mark_reviewed};
use bd_rewrite::mark_stats::mark_stats;
use bd_rewrite::move_hunk_command::{MoveHunkArgs, MoveHunkOutput, move_hunk};
use bd_rewrite::need_command::{NeedArgs, need};
use bd_rewrite::park_command::{ParkArgs, UnparkArgs, park, unpark};
use bd_rewrite::review_plan_command::{ReviewPlanArgs, review_plan};
use bd_rewrite::reword_command::{RewordArgs, reword};
use bd_rewrite::rewrite::{
  GroupArgs, RenameArgs, RestackArgs, RewriteOutput, StackTogetherArgs, TakeOutArgs, UnstackArgs, group, rename, restack, stack_together, take_out, unstack,
};
use bd_rewrite::squash_command::{SquashArgs, SquashOutput, squash};
use bd_rewrite::suggest::{SuggestArgs, suggest, suggest_input_dump};
use bd_rewrite::symbol_stats::symbol_stats;
use bd_update::drop_command::{DropArgs, drop_commits};
use bd_update::pick_command::{HomePick, PickArgs, PickOutcome, PickOutput, branch_ref, pick, pick_check, pick_into, tree_check, tree_check_output};
use bd_update::unapply_command::{ReapplyArgs, UnapplyArgs, reapply, unapply};
use bd_update::undo_command::{UndoArgs, undo};
use bd_update::update_command::{UpdateArgs, UpdateCommandOutput, UpdateOutcome, UpdateOutput, update, update_lease_onto};
use clap::error::ErrorKind;
use clap::{ArgAction, ArgMatches, Args, CommandFactory, FromArgMatches, Parser, Subcommand};
use domain_types::error::ErrorCode;
use git_ops::revs::RepositoryDirs;
use lease_pool::check_record::TreeCheck;
use lease_pool::trash_sweep::{SWEEP_TRASH, sweep_trash};
use operations::registry_watch::touch_stamp;
use serde::Serialize;
use std::cell::RefCell;
use std::ffi::OsString;
use std::io::{IsTerminal, Write};
use std::path::PathBuf;
use sync_utils::operation_id::OperationId;

#[derive(Debug, Parser)]
#[command(
  name = "brd",
  version = VERSION,
  about = "Branch Deck for agents: JSON on stdout. Start with `brd help agent`",
  after_help = READ_ONLY,
  disable_help_subcommand = true
)]
struct Cli {
  /// Run in this repository instead of the current directory
  #[arg(short = 'C', value_name = "REPO", global = true, help_heading = "Global options")]
  repo: Option<PathBuf>,
  /// The branch prefix; default: `branchdeck.branchPrefix` of this repository's git config, else the app setting, else
  /// the global `branchdeck.branchPrefix`
  #[arg(long, global = true, help_heading = "Global options")]
  prefix: Option<String>,
  /// Print full commit ids instead of abbreviated ones
  #[arg(long, global = true, help_heading = "Global options")]
  full_ids: bool,
  /// Neither read nor write the object cache in `$GIT_COMMON_DIR/branch-deck/cache`
  #[arg(long, global = true, help_heading = "Global options")]
  no_cache: bool,
  /// Log to stderr: -v debug, -vv trace
  #[arg(short, long, action = ArgAction::Count, global = true, help_heading = "Global options")]
  verbose: u8,
  #[command(subcommand)]
  command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
  /// The branches and the unassigned commits ahead of the baseline
  #[command(after_help = "Outputs and refusals: `brd status --help`", after_long_help = STATUS_HELP)]
  Status(StatusArgs),
  /// The landing plan: the units, the needs between them, the waves and the offers to land two in one robot
  #[command(after_help = "Outputs and refusals: `brd plan --help`", after_long_help = PLAN_HELP)]
  Plan,
  /// Every commit ahead of the baseline, with dependency edges and file overlap between branches
  Commits(CommitsArgs),
  /// Move commits between branches by a plan: one rewrite of their subjects
  ///
  /// The plan comes from --plan (`-` for stdin); one validated rewrite, then the descriptions it names, under one
  /// repository lock, and, with --sync, a sync after it
  #[command(after_help = "Outputs and refusals: `brd group --help`", after_long_help = GROUP_HELP)]
  Group(GroupArgs),
  /// Rename a branch in every commit prefix, its children included
  #[command(after_help = "Outputs and refusals: `brd group --help`")]
  Rename(RenameArgs),
  /// Stack a branch on a parent branch
  ///
  /// Writes the stack parents, and rewrites a subject only where its prefix declares another parent
  #[command(after_help = "Outputs and refusals: `brd group --help`")]
  Restack(RestackArgs),
  /// Make a stacked branch a root again
  #[command(after_help = "Outputs and refusals: `brd group --help`")]
  Unstack(UnstackArgs),
  /// Take a branch out of its stack: it becomes a root, the branches stacked on it go onto its parent
  ///
  /// The rest of the stack stays whole; the branches stacked on a root become roots. One rewrite, one undo token
  #[command(after_help = "Outputs and refusals: `brd group --help`")]
  TakeOut(TakeOutArgs),
  /// Stack two or more branches together, with the oldest commit at the bottom
  #[command(after_help = "Outputs and refusals: `brd group --help`")]
  StackTogether(StackTogetherArgs),
  /// Change the message of a commit ahead of the baseline, keeping every tree
  ///
  /// --message, --message-file (`-` for stdin) or --subject (the body stays), or several commits in one rewrite by
  /// --plan; the commits after it are recreated, the index and the files stay. A new `(prefix)` moves the commit to
  /// that branch as `brd group` does
  #[command(after_help = "Outputs and refusals: `brd reword --help`", after_long_help = REWORD_HELP)]
  Reword(RewordArgs),
  /// Undo a rewrite, an update, a pick, an unapply or a reapply with the `undo_token` it printed
  Undo(UndoArgs),
  /// Bring the checked out branch onto its baseline (`brd help update`)
  ///
  /// As the app's Update Project: fetch, then a fast-forward or a replay of the local commits, and the files follow.
  /// `uncommitted_overlap` (exit 4) when local changes sit on files it writes. A conflict starts a resolve session
  /// (exit 1): --continue, --abort, --status
  Update(UpdateArgs),
  /// Land the commits of another worktree on the branch checked out here (`brd help worktrees`)
  ///
  /// From --from <dir>, or <rev>, <a>..<b>; without a cherry-pick: replayed in memory, a commit the branch has already
  /// left out, the files following; --follow moves that worktree onto the new tip too. A conflict changes nothing
  /// (exit 1); `uncommitted_overlap` (exit 4) when local changes sit on files it writes; --remote <branch> takes in the
  /// commits someone else pushed to a virtual branch
  #[command(after_help = "Outputs and refusals: `brd pick --help`", after_long_help = PICK_HELP)]
  Pick(PickArgs),
  /// The worktrees of the lease pool, one per agent session: get, pick, return, status, adopt, clean, reclaim (`brd help
  /// worktrees`)
  ///
  /// `get` leases a free slot moved to the HEAD of -C (only the diff written), else takes over an idle lease whose work
  /// landed, else adds one; `return` frees it, refused while it has unlanded commits, local changes or a process in it.
  /// The state is in
  /// `$GIT_COMMON_DIR/branch-deck/leases.json`
  Lease(LeaseArgs),
  /// Where a coding agent works and how it writes a commit subject: run it before the first edit. Read only
  ///
  /// `branchdeck.agentLease` (on by default): work in a lease of your own and land each commit with `brd pick`;
  /// `branchdeck.agentSubjectBranch` (on by default): start each subject with `(branch)`; `branchdeck.agentPullRequest`
  /// (off by default): push the branch after the pick and open its pull request without asking. `next` names what to run
  Workspace,
  /// Where the notes, logs, patches and briefs of this session go: `path`, outside every checkout, ignored by git
  ///
  /// In a lease: its notes, which `notes.local` links to and which outlive the return. Without a lease (a lead in the
  /// shared checkout, an investigation): `--holder <your name>` makes the notes of that holder once in the pool
  /// directory and finds them again from the shared checkout or any lease, so its lanes may write there too; they stay
  /// `branchdeck.leaseNotesKeep` (14 days) after the last `brd notes` or write in them, and `brd lease notes --holder`
  /// lists them. Never a directory of notes in the shared checkout, never /tmp
  Notes(bd_lease::notes_command::NotesArgs),
  /// Fold the `fixup!`, `squash!` and `amend!` commits into their targets, keeping HEAD's tree
  #[command(after_help = "Outputs and refusals: `brd fold --help`", after_long_help = FOLD_HELP)]
  Fold(FoldArgs),
  /// Commit what the index stages as the fixup of an older commit, `(prefix) fixup! <subject>`; --fold folds it at once
  #[command(after_help = "Outputs and refusals: `brd fixup --help`", after_long_help = FIXUP_HELP)]
  Fixup(FixupArgs),
  /// Squash the commits the user asked to squash into the oldest of them, keeping HEAD's tree
  #[command(after_help = "Outputs and refusals: `brd squash --help`", after_long_help = SQUASH_HELP)]
  Squash(SquashArgs),
  /// Move the changes of one file from one commit into another, keeping HEAD's tree
  ///
  /// All of its changes, or the blocks --block names; both commits ahead of the baseline. `hunk_conflict` (exit 4) when a
  /// commit between changes the same lines
  #[command(after_help = "Outputs and refusals: `brd move-hunk --help`", after_long_help = MOVE_HUNK_HELP)]
  MoveHunk(MoveHunkArgs),
  /// Would the branches build with this plan? A trial sync
  ///
  /// The plan comes from --plan (`-` for stdin), else the current grouping; exit code 1 when a branch is not `ok`
  #[command(after_help = "Outputs and refusals: `brd check --help`", after_long_help = CHECK_HELP)]
  Check(CheckArgs),
  /// Suggest a grouping of the commits into branches, checked by a trial sync
  ///
  /// A plan for `brd group`; exit code 1 when a branch of it is not `ok`
  #[command(after_help = "Outputs and refusals: `brd suggest --help`", after_long_help = SUGGEST_HELP)]
  Suggest(SuggestArgs),
  /// Rebuild the virtual branches, as the app's sync does; exit code 1 when a branch is not built
  Sync,
  /// Sync, then push virtual branches to their remote branches (never into master: `brd land`) with a lease per ref,
  /// parents first, and print a `gh pr create` for each
  #[command(after_help = "Outputs and refusals: `brd push --help`", after_long_help = PUSH_HELP)]
  Push(PushArgs),
  /// Start a Patronus Safe Push (or --patronus-dry-run) of a branch; --dry-run starts nothing
  ///
  /// As the app's Safe Push, with a merge profile: the code-owner review checked first (`approvals_missing`, exit 4,
  /// when approvals are missing), the branch pushed first when the remote lacks its commits by content
  #[command(after_help = "Outputs and refusals: `brd safe-push --help`", after_long_help = SAFE_PUSH_HELP)]
  SafePush(SafePushArgs),
  /// Land a branch into master by the route of the repository (`branchdeck.landing`); --dry-run pushes nothing
  ///
  /// A Safe Push of Patronus, or a push of the copy into the target as a fast-forward, which lands without CI: only
  /// after the user approved. It never updates: `next` names `brd update`
  #[command(after_help = "Outputs and refusals: `brd land --help`", after_long_help = LAND_HELP)]
  Land(LandArgs),
  /// Ask GitHub users to review the open pull request of a branch; --dry-run asks nobody
  ///
  /// The code owners Patronus suggests for the groups whose approval is missing, or --reviewer <login>
  #[command(after_help = "Outputs and refusals: `brd request-review --help`", after_long_help = REQUEST_REVIEW_HELP)]
  RequestReview(RequestReviewArgs),
  /// Close the shown review of a branch (a review after landing) and delete its branches; --dry-run closes nothing
  ///
  /// Refused unless every reviewer it asked approved (`review_not_approved`); --allow-unapproved only on the user's word
  #[command(after_help = "Outputs and refusals: `brd close-review --help`", after_long_help = CLOSE_REVIEW_HELP)]
  CloseReview(CloseReviewArgs),
  /// The Patronus robot of a branch and why it failed. Read only
  ///
  /// The newest one or --robot <id>; when it failed or fails, why (--full: the failed builds, tests and log tails) and
  /// which commits of the checked-out branch it tested
  #[command(after_help = "Outputs and refusals: `brd robot --help`", after_long_help = ROBOT_HELP)]
  Robot(RobotArgs),
  /// The operations of the repository in its operations registry: `brd operation forget <op>` lets go a start whose answer
  /// was lost, which `busy` names
  Operation(OperationArgs),
  /// The Safe Push statistics of the repository: the user's robots of a period against everyone else's. Read only
  ///
  /// Robots per merge, the time to merge, the time lost in failures, the failure causes and flaky checks of the last 14
  /// days, the hours robots ran fastest; kept in the object cache, so a second run asks Patronus for little
  #[command(after_help = "Outputs and refusals: `brd robot-stats --help`", after_long_help = ROBOT_STATS_HELP)]
  RobotStats(RobotStatsArgs),
  /// Print or set the pull request title and body of a branch (`branch.<name>.description`)
  Describe(DescribeArgs),
  /// Keep a branch local: `brd push` and `brd safe-push` refuse it and the branches built on it, until `brd unpark`
  ///
  /// Only when the user asks; --note says why (one line). No rewrite: the store `refs/branch-deck/parked`, shared by
  /// every worktree
  Park(ParkArgs),
  /// Let a parked branch be pushed again; only when the user asks
  Unpark(UnparkArgs),
  /// Declare what lands before a branch: no Safe Push, dry run or land of it starts until those branches are in master
  ///
  /// Each need is a branch of this repository, or `<companion>:<branch>` of a companion repository. No rewrite:
  /// the store `refs/branch-deck/needs`, shared by every worktree; a sync drops a need that landed
  #[command(after_help = "Outputs and refusals: `brd need --help`", after_long_help = NEED_HELP)]
  Need(NeedArgs),
  /// The companion repositories of this one: a need names their branches as `<companion>:<branch>`
  ///
  /// `add <path>` and `remove <name>` write `branchdeck.companion.<name>.path` here and `branchdeck.primary` in the
  /// companion, as Settings → Landing; `unlink`, in a companion, takes back its side of a broken link; `list` reads them
  #[command(after_help = "Outputs and refusals: `brd companion --help`", after_long_help = COMPANION_HELP)]
  Companion(CompanionArgs),
  /// Remember the base and the tip a branch has now as reviewed (experimental), the start of its next review
  ///
  /// No rewrite: the refs `refs/branch-deck/reviewed/<sha256 of the branch>/{base,tip}`, with compare-and-swap; the
  /// pairs of branches that are gone are deleted in the same write
  MarkReviewed(MarkReviewedArgs),
  /// The plan of a review of a branch or of `<base>..<head>` (experimental): what changed since the branch was marked
  /// reviewed
  ///
  /// Reads only: each commit of the branch paired with the reviewed one (`unchanged`, `rewritten` with its lines,
  /// `added`, `dropped`) and the plain range of the commits added on top; `--since-reviewed` lists only the added and
  /// the rewritten ones
  ReviewPlan(ReviewPlanArgs),
  /// Take the commits of a branch and their files out of the checked out branch; only when the user asks
  ///
  /// The branch is kept as `{prefix}/unapplied/<name>`, which no sync archives; `uncommitted_overlap` (exit 4) when local
  /// changes sit on files it writes. `brd undo` of its `undo_token` brings it back
  Unapply(UnapplyArgs),
  /// Put the commits of an unapplied branch back on top of the checked out branch, their files following; only when the
  /// user asks
  ///
  /// A commit whose subject groups elsewhere gets its `(name)` prefix back; one HEAD has is left out. `reapply_conflict`
  /// and `uncommitted_overlap` (exit 4) change nothing; `brd undo` of its `undo_token` takes it out again
  Reapply(ReapplyArgs),
  /// Drop commits ahead of the baseline and their files from the checked out branch, for good: your own commits that
  /// must not land, never `git revert` for them
  ///
  /// The commits after them are replayed; `drop_conflict` when a later commit depends on a dropped one,
  /// `uncommitted_overlap` (exit 4) when local changes sit on files it writes, `drop_in_home` in a lease for a commit
  /// already picked. `brd undo` of its `undo_token` brings them back with their files
  #[command(after_help = "Outputs and refusals: `brd drop --help`", after_long_help = DROP_HELP)]
  Drop(DropArgs),
  /// Isolated commit series (`refs/branch-deck/series/<name>`): list, drop, archive, import, materialize
  #[command(after_help = "Outputs and refusals: `brd series --help`", after_long_help = SERIES_HELP)]
  Series(SeriesArgs),
  /// The JSON Schema of the output of a command: `brd schema status`; without a name, the index of the commands
  ///
  /// `brd schema <command>...` prints the schema of every output of those commands (`brd schema group`: `rewrite`, the
  /// output of every rewrite), `brd schema error` that of the error any command prints, --all every schema
  Schema(SchemaArgs),
  /// The version of Branch Deck and of the git it runs, as JSON; also `brd --version`
  Version,
  /// Let coding agents find brd: the `brd` command and the skill of `brd help skill`
  ///
  /// A `brd` symlink in ~/.local/bin (macOS, Linux; on Windows `brd.exe` is next to the app), the skill in
  /// ~/.claude/skills and ~/.agents/skills, and ~/.junie/skills when ~/.junie exists as a directory
  Install(InstallArgs),
  /// Unattended Mode of Branch Deck, while the user is away: on, off, or its status. The user's switch: an agent never
  /// turns it off
  ///
  /// `brd unattended on` adds a `PermissionRequest` hook to ~/.claude/settings.json, then turns the mode on; while it is
  /// on, the hook denies every permission request of an agent, which reads that nobody can approve it and goes on
  /// without it. `brd unattended off` turns it off, then removes the hook. `brd unattended status` lists the requests
  /// denied since the mode was last turned on, `on` starts that list anew, `off` keeps it
  #[command(after_help = "Outputs: `brd unattended --help`", after_long_help = UNATTENDED_HELP)]
  Unattended(UnattendedArgs),
  /// The headless Claude Code agents of a lead: spawn, result, list (Linux and macOS)
  ///
  /// Each agent is a directory of the agents directory (`--agents-dir`, `BRD_AGENTS_DIR`, else ~/.branch-deck/agents),
  /// its runs `claude -p` of a fixed session in its checkout, run by a supervisor of brd in a session of its own that no
  /// end of a terminal or an ssh link stops. Lines by default, `--json` one object
  #[command(after_help = "Outputs and refusals: `brd agents --help`", after_long_help = AGENTS_HELP)]
  Agents(AgentsArgs),
  /// The hooks of Claude Code that `brd install` adds, which Claude Code runs, no agent: `brd hook permission-request`
  #[command(hide = true)]
  Hook(HookArgs),
  /// Serve an IDE with Air: the bridge `branch-deck ide`, MCP with x-air-app on the stdin and the stdout, for the app file
  /// of Branch Deck (`~/.air/apps/branch-deck.yaml`), with the backend of the desktop app, which it starts without a
  /// window, or one of its own; the stdout carries only the protocol, the end of the stdin ends it
  #[command(hide = true)]
  Mcp,
  /// Delete the trash of gone runs under a trash directory of the lease pool, at the lowest priority: the process that a
  /// return starts and does not wait for (`lease_pool::trash_sweep`), no agent's. It prints nothing
  #[command(hide = true, name = SWEEP_TRASH)]
  SweepTrash(SweepTrashArgs),
  /// `brd help agent`, `brd help update`, `brd help worktrees`, `brd help skill`, `brd help <command>`, or the usage
  ///
  /// `agent`: the agent workflow; `update`: the update and its resolve session; `worktrees`: sessions in worktrees of
  /// their own on one branch; `skill`: the skill `brd install` writes; a command: its `--help`, with its outputs and
  /// refusals
  Help { topic: Option<String> },
}

/// Run `brd` with the arguments after `cli` (without a program name) and return the exit code
pub fn run(args: impl Iterator<Item = OsString>) -> i32 {
  let args: Vec<OsString> = args.collect();
  // the hook of Claude Code before each of its permission prompts: no environment of a command, no log, no keychain
  if args.len() == 2 && args[0] == "hook" && args[1] == "permission-request" {
    return run_permission_request(bd_core::context::app_data_dir().as_deref(), &mut std::io::stdin().lock(), &mut std::io::stdout().lock());
  }
  // the sweeper of a trash that a return started: no environment of a command, no log, no keychain, no output
  if args.first().is_some_and(|arg| arg == SWEEP_TRASH)
    && let Ok(matches) = SweepTrashArgs::augment_args(clap::Command::default().name(SWEEP_TRASH)).try_get_matches_from(&args)
    && let Ok(sweep) = SweepTrashArgs::from_arg_matches(&matches)
  {
    return sweep_trash_command(&sweep);
  }
  // the tokens of the app's sign-ins, where the app keeps them (`run_with` of the tests leaves the keychain alone)
  sync_utils::secret_store::enable_keychain();
  let stdout = std::io::stdout();
  let mut stdout = stdout.lock();
  let out = &mut Out::of(&mut stdout);
  let environment = Environment::from_process();
  let invocation = match parse(args, &environment, out) {
    Ok(invocation) => invocation,
    Err(exit_code) => return exit_code,
  };
  // the process of an IDE: no JSON object on stdout, its log on stderr (`ide_host::process`)
  if matches!(invocation.cli.command, Command::Mcp) {
    init_logging(invocation.cli.verbose, "warn");
    // tokio writes the stdout on a thread of its blocking pool, and the lock of the stdout lets in only the thread that
    // holds it: held here, the first answer waits for it forever
    drop(stdout);
    return ide_host::process::run();
  }
  init_logging(invocation.cli.verbose, "off");
  execute_operation(&invocation, &environment, out)
}

/// `brd sweep-trash`
#[derive(Debug, clap::Args)]
struct SweepTrashArgs {
  /// The trash directory, `$GIT_COMMON_DIR/branch-deck/trash`
  root: PathBuf,
  /// `branchdeck.leaseMinFree` of the repository, in bytes: below one and a half of it on the volume the sweeper no
  /// longer throttles its disk I/O; 0 for none
  #[arg(long = "min-free", default_value_t = 0)]
  min_free: u64,
}

/// `brd sweep-trash <root> [--min-free <bytes>]` (`lease_pool::trash_sweep::sweep_trash`): 0 once the trash is swept or
/// another sweeper holds it, 1 when its lock cannot be taken. Nobody reads its output
fn sweep_trash_command(args: &SweepTrashArgs) -> i32 {
  i32::from(sweep_trash(&args.root, args.min_free).is_err())
}

/// `run` with an injected environment and output, for tests
pub fn run_with(args: impl IntoIterator<Item = OsString>, environment: &Environment, out: &mut dyn Write) -> i32 {
  let out = &mut Out::of(out);
  match parse(args, environment, out) {
    Ok(invocation) => execute_operation(&invocation, environment, out),
    Err(exit_code) => exit_code,
  }
}

/// Where a run prints its one JSON object, and the operation of the run: a new id as the run starts, the `operation_id`
/// of the object (`print`), of the root span of its log lines (`execute_operation`) and of the operation of the remote
/// its command runs (`RepoContext::operation_id`)
struct Out<'a> {
  writer: &'a mut dyn Write,
  operation_id: OperationId,
  /// The command that runs, `lease get`, once the arguments name one
  op: String,
}

impl<'a> Out<'a> {
  fn of(writer: &'a mut dyn Write) -> Self {
    Self {
      writer,
      operation_id: OperationId::new(),
      op: String::new(),
    }
  }
}

/// The help texts go out as they are
impl Write for Out<'_> {
  fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
    self.writer.write(bytes)
  }

  fn flush(&mut self) -> std::io::Result<()> {
    self.writer.flush()
  }
}

/// The parsed command line and the name of its command, `status` or `lease get`
struct Invocation {
  cli: Cli,
  op: String,
}

/// The command line parsed; a renamed flag used prints its name now on stderr (`flag_names::renamed_in`), and a flag the
/// command lacks names the commands that have it (`flag_names::unknown_argument`)
fn parse(args: impl IntoIterator<Item = OsString>, environment: &Environment, out: &mut Out<'_>) -> Result<Invocation, i32> {
  let args: Vec<OsString> = args.into_iter().collect();
  Cli::command()
    .try_get_matches_from(std::iter::once(OsString::from(bd_core::bd_command::CLI_NAME)).chain(args.iter().cloned()))
    .and_then(|matches| {
      Cli::from_arg_matches(&matches).map(|cli| Invocation {
        cli,
        op: operation_name(&matches),
      })
    })
    .inspect(|invocation| {
      for line in renamed_in(&invocation.op, &args) {
        let _ = writeln!(std::io::stderr().lock(), "{line}");
      }
    })
    .map_err(|e| match e.kind() {
      ErrorKind::DisplayHelp => {
        let _ = write!(out, "{}", e.render());
        0
      }
      // JSON as everything else on stdout, the same as `brd version`
      ErrorKind::DisplayVersion => match print(out, &version(environment)) {
        Ok(()) => 0,
        Err(error) => print_error(out, &error),
      },
      kind => {
        let root = built_command();
        out.op = command_path(&root, &args).join(" ");
        let message = if kind == ErrorKind::UnknownArgument {
          unknown_argument(&root, &e, &args)
        } else {
          e.render().to_string().trim().to_string()
        };
        print_error(out, &CliError::new(ErrorCode::InvalidArguments, message))
      }
    })
}

/// The command line with the names propagated, so that the usage of a subcommand reads `brd push`
fn built_command() -> clap::Command {
  let mut command = Cli::command();
  command.build();
  command
}

/// The subcommands of `matches` joined by spaces: `lease get`
fn operation_name(matches: &ArgMatches) -> String {
  let mut names = Vec::new();
  let mut current = matches;
  while let Some((name, subcommand)) = current.subcommand() {
    names.push(name);
    current = subcommand;
  }
  names.join(" ")
}

/// `brd lease pick`: `brd pick --from <this lease> --follow` in the checkout the lease was cut from, onto the branch it
/// had checked out then. A conflict lands nothing and comes back to the lease: the lease is updated onto the tip of
/// that branch, a resolve session opened in it. An update that applies after its words resolved a conflict of git lands
/// nothing either (`words_next`): a merge of words is a guess that no build saw, so the lease is built and tested and
/// picked again; only an update that resolved no content (its commits dropped as present, or no conflict left) is picked
/// again at once. The gate of `pick_requires_check` is the pick's (`bd_update::pick_command`): a tree of the lease's
/// HEAD that no green build or test recorded lands nothing (`unchecked_tree`) unless `--allow-unchecked` says why, and a
/// lease with nothing to land follows without a record; the tree of an update that applies is new, so it is picked
/// again only when a record names it too or carries over onto it (a clean merge of the checked tree onto the new base),
/// else the conflict says to build first. Each step goes to stderr as it starts,
/// the update's too, and the answer lists them (`steps`); the waits for the repository lock of the picks and the update
/// go on while the holder lives, up to `--lock-wait` in all. With `--return` the lease does
/// not follow, and once the commits landed it is returned in the same process (`lease_pick::returned_after`)
fn lease_pick(lease: &LeaseContext, environment: &Environment, options: &RepoOptions<'_>, args: &LeasePickArgs) -> Result<LeasePickOutput, CliError> {
  let steps = CommandSteps::new("brd lease pick", lock_wait_of(args.lock_wait), lease.lock_timeout);
  let mut output = lease_pick_reporting(lease, environment, options, args, &steps)?;
  output.pick.steps = steps.take();
  Ok(output)
}

/// `lease_pick` whose steps go to `steps`
fn lease_pick_reporting(
  lease: &LeaseContext,
  environment: &Environment,
  options: &RepoOptions<'_>,
  args: &LeasePickArgs,
  steps: &CommandSteps<'_>,
) -> Result<LeasePickOutput, CliError> {
  let (checkout, branch) = lease_home(lease)?;
  let in_dir = |dir: &str| context_in(environment, options, dir);
  let home = in_dir(&checkout)?;
  let pick = lease_pick_in(&home, &lease.dirs, branch.clone(), None, environment, args, steps)?;
  if pick.state != PickOutcome::Conflict || args.dry_run {
    return Ok(returned_after(lease, pick, None, args, steps));
  }
  steps.tell(&format_args!("updating the lease onto {branch} ({})", pick.previous_head));
  let update = update_lease_onto(&in_dir(&lease.dirs.top_level)?, &branch, steps)?;
  if !matches!(update.state, UpdateOutcome::Rebase | UpdateOutcome::FastForward) {
    return Ok(LeasePickOutput::of(pick, Some(update)));
  }
  if !update.resolved.is_empty() {
    let mut pick = pick;
    if let Some(conflict) = pick.conflict.as_mut() {
      conflict.next = words_next(&update, &branch, &home.bd_in(&lease.dirs.top_level));
    }
    return Ok(LeasePickOutput::of(pick, Some(update)));
  }
  let settings = pick_check(&home.repository)?;
  let gated = args.allow_unchecked.is_none() && settings.required;
  let check = if gated {
    Some(tree_check(&lease.git, &lease.dirs.top_level, || Ok(settings.carries_over.then(|| branch_ref(&branch))))?)
  } else {
    None
  };
  if let Some(check) = check.as_ref().filter(|check| !check.state.passes()) {
    let mut pick = pick;
    if let Some(conflict) = pick.conflict.as_mut() {
      conflict.next = format!(
        "Nothing landed. The update moved the lease onto the tip of {branch} (`update`), a tree that no build or test ran on: run the build and the \
         tests in the lease, then `{lease} lease pick` again",
        lease = home.bd_in(&lease.dirs.top_level),
      );
    }
    pick.check = Some(tree_check_output(check));
    return Ok(LeasePickOutput::of(pick, Some(update)));
  }
  let pick = lease_pick_in(&home, &lease.dirs, branch, check, environment, args, steps)?;
  Ok(returned_after(lease, pick, Some(update), args, steps))
}

/// The context of `brd` in the checkout `dir`, with the options of the command line but its `-C`
fn context_in(environment: &Environment, options: &RepoOptions<'_>, dir: &str) -> Result<RepoContext, CliError> {
  RepoContext::resolve(
    environment,
    &RepoOptions {
      repo: Some(std::path::Path::new(dir)),
      prefix: options.prefix,
      full_ids: options.full_ids,
      no_cache: options.no_cache,
    },
  )
}

/// `brd lease follow`: the update of the lease onto the tip of the branch it was cut from, without a fetch and without
/// landing anything, what `brd lease pick` runs after its pick conflicted (`update_lease_onto`): its commits that the
/// branch lacks replayed onto the tip, the ones it has dropped as present. A conflict opens a resolve session in the
/// lease, which `brd update --continue` finishes and `--abort` closes. Nothing is written to the home checkout, whose
/// branch is only read; the lease comes from the state of the pool (`lease_home`: `no_lease`, `no_home_branch`,
/// `resolve_in_progress`). The update reads and replays before the repository lock and holds it only for its witness
/// and the move, waiting for it while its holder lives, up to `--lock-wait`; each step goes to stderr as it starts
fn lease_follow(lease: &LeaseContext, environment: &Environment, options: &RepoOptions<'_>, args: &LeaseFollowArgs) -> Result<UpdateOutput, CliError> {
  let (_, branch) = lease_home(lease)?;
  let steps = CommandSteps::new("brd lease follow", lock_wait_of(args.lock_wait), lease.lock_timeout);
  steps.tell(&format_args!("updating the lease onto {branch}"));
  update_lease_onto(&context_in(environment, options, &lease.dirs.top_level)?, &branch, &steps)
}

/// How many resolved files `next` names; `update.verify.paths` lists them all
const WORDS_NEXT_FILES: usize = 5;

/// `conflict.next` of a lease pick whose update applied after its words resolved a conflict of git (`update.resolved`):
/// nothing landed, the files the words merged go to a build and the tests first; `lease` is brd in the lease
fn words_next(update: &UpdateOutput, branch: &str, lease: &str) -> String {
  let paths = update.verify.as_ref().map_or(&[][..], |verify| verify.paths.as_slice());
  let more = paths.len().saturating_sub(WORDS_NEXT_FILES) + update.verify.as_ref().map_or(0, |verify| verify.paths_omitted as usize);
  let named = paths.iter().take(WORDS_NEXT_FILES).map(String::as_str).collect::<Vec<_>>().join(", ");
  let files = match (named.is_empty(), more) {
    (true, _) => "the files of `update.resolved`".to_string(),
    (false, 0) => named,
    (false, more) => format!("{named} and {more} more"),
  };
  format!(
    "Nothing landed. The update moved the lease onto the tip of {branch} (`update`) and resolved the conflict by words in {files} \
     (`update.verify.paths`): a merge that no build or test saw. Read the resolved hunks, build and run the tests in the lease, then \
     `{lease} lease pick` again",
  )
}

/// `brd lease pick` of the lease at `lease_dir` in `context`, the checkout it was cut from, onto `branch`; with `check`
/// the check of the lease's tree that the gate reads instead of asking git again; its steps go to `steps`. The lease
/// follows but with `--return`, whose lease is returned instead: no check of its paths, refresh or move of its index
fn lease_pick_in(
  context: &RepoContext,
  lease_dirs: &RepositoryDirs,
  branch: String,
  check: Option<TreeCheck>,
  environment: &Environment,
  args: &LeasePickArgs,
  steps: &CommandSteps<'_>,
) -> Result<PickOutput, CliError> {
  let lease_dir = lease_dirs.top_level.as_str();
  let pick_args = PickArgs {
    from: Some(PathBuf::from(lease_dir)),
    follow: !args.return_lease,
    dry_run: args.dry_run,
    allow_unchecked: args.allow_unchecked.clone(),
    allow_message_format: args.allow_message_format.clone(),
    ..PickArgs::default()
  };
  let home = HomePick {
    branch,
    lease_bd: context.bd_in(lease_dir),
    check,
    dirs: Some(lease_dirs.clone()),
  };
  pick_into(context, &pick_args, environment, Some(&home), steps)
}

/// What `brd agents` runs with: the process, and the binary its supervisors start from, by the path it was started by,
/// with `cli` before the command for the app binary
fn agents_context(environment: &Environment) -> Result<AgentsContext, CliError> {
  let program = app_binary(environment)?;
  Ok(AgentsContext {
    cwd: environment.cwd.clone(),
    home: environment.home.clone(),
    path: environment.path.clone(),
    agents_dir_variable: std::env::var_os(AGENTS_DIR_ENV),
    program_subcommand: cli_subcommand(&program).map(str::to_string),
    program,
    launch: Launch::Detached,
  })
}

/// Runs the command inside its root span `operation{op, operation_id}` (`OperationId::span`), so every log line of it
/// names the operation (docs/design/async-patterns.md#operation-spans), the id its JSON carries too (`print`)
fn execute_operation(invocation: &Invocation, environment: &Environment, out: &mut Out<'_>) -> i32 {
  let _operation = out.operation_id.span(Some(&invocation.op)).entered();
  out.op.clone_from(&invocation.op);
  execute(&invocation.cli, environment, out)
}

/// The log on stderr: `quiet` without -v (`brd mcp` logs its warnings, the IDE keeps the last lines of its stderr)
fn init_logging(verbose: u8, quiet: &str) {
  let level = match verbose {
    0 => quiet,
    1 => "debug",
    _ => "trace",
  };
  let _ = tracing_subscriber::fmt()
    .with_writer(std::io::stderr)
    .with_ansi(std::io::stderr().is_terminal())
    .with_env_filter(tracing_subscriber::EnvFilter::new(level))
    .try_init();
}

/// Runs the command and prints its output; after a mutation that succeeded, the stamp of its repository moves
/// (`operations::registry_watch::touch_stamp`), so the app's windows of the repository sync without a focus
fn execute(cli: &Cli, environment: &Environment, out: &mut Out<'_>) -> i32 {
  // the repository the command resolved, whose stamp moves after its mutation
  let common_dir = RefCell::new(None);
  let result = dispatch(cli, environment, out, &common_dir);
  if result.is_ok()
    && !reads_only(&cli.command)
    && let Some(common_dir) = common_dir.borrow().as_deref()
  {
    touch_stamp(common_dir);
  }
  result.unwrap_or_else(|error| print_error(out, &error))
}

/// Runs the command of `cli` and prints its output, answering its exit code: 0, or the one its output says (a conflict);
/// the error of a command that failed is the caller's to print. `common_dir` gets the `$GIT_COMMON_DIR` of the
/// repository it resolved
fn dispatch(cli: &Cli, environment: &Environment, out: &mut Out<'_>, common_dir: &RefCell<Option<PathBuf>>) -> Result<i32, CliError> {
  let options = RepoOptions {
    repo: cli.repo.as_deref(),
    prefix: cli.prefix.as_deref(),
    full_ids: cli.full_ids,
    no_cache: cli.no_cache,
  };
  let operation_id = out.operation_id;
  let guard = reclaim_guard(&cli.command);
  let rebinds = rebinds_holder(&cli.command);
  // in a slot taken over from a dead holder only the session that holds it now works (`lease_reclaimed`); a resumed
  // session that writes in its slot holds its lease again
  let check_reclaimed = |git_common_dir: &std::path::Path, top_level: &str| {
    guard.map_or(Ok(()), |(mutates, lease_id)| {
      refuse_reclaimed(git_common_dir, top_level, mutates, lease_id)?;
      if mutates && rebinds {
        rebind_holder_of_command(git_common_dir, top_level, environment);
      }
      Ok(())
    })
  };
  let context = || {
    RepoContext::resolve(environment, &options)
      .map(|context| context.with_operation_id(operation_id))
      .inspect(|context| *common_dir.borrow_mut() = Some(context.git_common_dir.clone()))
      .and_then(|context| check_reclaimed(&context.git_common_dir, &context.repository).map(|()| context))
  };
  // a lease needs no branch prefix: git and the worktree of `directory`, else of -C, else of the current directory
  let lease_context = |directory: Option<&std::path::Path>| {
    LeaseContext::resolve(environment, directory.or(options.repo))
      .map(|context| context.with_flags(GlobalFlags::of(options.prefix)))
      .inspect(|context| *common_dir.borrow_mut() = Some(PathBuf::from(&context.dirs.git_common_dir)))
      .and_then(|context| check_reclaimed(std::path::Path::new(&context.dirs.git_common_dir), &context.dirs.top_level).map(|()| context))
  };
  match &cli.command {
    Command::Status(args) if args.brief => context()
      .and_then(|context| status_brief(&context, args, environment))
      .and_then(|output| printed(out, &output)),
    Command::Status(args) => context().and_then(|context| status(&context, args, environment)).and_then(|output| printed(out, &output)),
    Command::Plan => context().and_then(|context| plan(&context, environment)).and_then(|output| printed(out, &output)),
    Command::Commits(args) if args.symbol_stats => context().and_then(|context| symbol_stats(&context, args.sample)).and_then(|output| printed(out, &output)),
    Command::Commits(args) if args.marks.mark_stats => context().and_then(|context| mark_stats(&context, &args.marks)).and_then(|output| printed(out, &output)),
    Command::Commits(args) if args.brief => context().and_then(|context| commits_brief(&context, args)).and_then(|output| printed(out, &output)),
    Command::Commits(args) => context().and_then(|context| commits(&context, args)).and_then(|output| printed(out, &output)),
    // with --sync, a conflict changes only the exit code, as for `brd sync`
    Command::Group(args) => print_summary(out, context().and_then(|context| group(&context, args)), RewriteOutput::exit_code),
    Command::Rename(args) => print_summary(out, context().and_then(|context| rename(&context, args)), RewriteOutput::exit_code),
    Command::Restack(args) => print_summary(out, context().and_then(|context| restack(&context, args)), RewriteOutput::exit_code),
    Command::Unstack(args) => print_summary(out, context().and_then(|context| unstack(&context, args)), RewriteOutput::exit_code),
    Command::TakeOut(args) => print_summary(out, context().and_then(|context| take_out(&context, args)), RewriteOutput::exit_code),
    Command::StackTogether(args) => print_summary(out, context().and_then(|context| stack_together(&context, args)), RewriteOutput::exit_code),
    Command::Reword(args) => {
      let run = |context: RepoContext| {
        let lease_home = lease_home_ref(&context.git_common_dir, &context.repository)?;
        reword(&context, args, lease_home)
      };
      print_summary(out, context().and_then(run), RewriteOutput::exit_code)
    }
    Command::Undo(args) => context().and_then(|context| undo(&context, args)).and_then(|output| printed(out, &output)),
    Command::Update(args) => {
      let run = |context: RepoContext| {
        // the steps of a resolve session and a dry run go on in a lease; an update onto the baseline does not
        if !(args.status || args.abort || args.resume || args.dry_run) {
          refuse_update_in_lease(&context)?;
        }
        update(&context, environment, args)
      };
      print_summary(out, context().and_then(run), UpdateCommandOutput::exit_code)
    }
    Command::Fold(args) => {
      let run = |context: RepoContext| {
        let lease_home = lease_home_ref(&context.git_common_dir, &context.repository)?;
        fold(&context, args, lease_home.as_deref())
      };
      context().and_then(run).and_then(|output| printed(out, &output))
    }
    // a fold after the commit that fails changes only the exit code, as the sync after a squash
    Command::Fixup(args) => {
      let run = |context: RepoContext| {
        let lease_home = lease_home_ref(&context.git_common_dir, &context.repository)?;
        fixup(&context, args, lease_home.as_deref())
      };
      print_summary(out, context().and_then(run), FixupOutput::exit_code)
    }
    Command::Squash(args) => {
      let run = |context: RepoContext| {
        let lease_home = lease_home_ref(&context.git_common_dir, &context.repository)?;
        squash(&context, args, lease_home.as_deref())
      };
      print_summary(out, context().and_then(run), SquashOutput::exit_code)
    }
    Command::Lease(LeaseArgs { command: LeaseCommand::Get(args) }) => lease_context(None)
      .and_then(|context| lease_get(&context, environment, args))
      .and_then(|output| printed(out, &output)),
    Command::Lease(LeaseArgs {
      command: LeaseCommand::Pick(args),
    }) => print_summary(
      out,
      lease_context(None).and_then(|lease| lease_pick(&lease, environment, &options, args)),
      LeasePickOutput::exit_code,
    ),
    Command::Lease(LeaseArgs {
      command: LeaseCommand::Follow(args),
    }) => print_summary(
      out,
      lease_context(None).and_then(|lease| lease_follow(&lease, environment, &options, args)),
      UpdateOutput::exit_code,
    ),
    Command::Lease(LeaseArgs {
      command: LeaseCommand::Park(args),
    }) => print_summary(out, lease_context(None).and_then(|context| lease_park(&context, args)), LeaseParkOutput::exit_code),
    Command::Lease(LeaseArgs {
      command: LeaseCommand::Return(args),
    }) => lease_context(args.workspace.as_deref())
      .and_then(|context| lease_return(&context, args))
      .and_then(|output| printed(out, &output)),
    Command::Lease(LeaseArgs {
      command: LeaseCommand::Status(args),
    }) if args.brief => lease_context(None)
      .and_then(|context| lease_status_brief(&context, environment, args))
      .and_then(|output| printed(out, &output)),
    Command::Lease(LeaseArgs {
      command: LeaseCommand::Status(args),
    }) => lease_context(None)
      .and_then(|context| lease_status(&context, environment, args))
      .and_then(|output| printed(out, &output)),
    Command::Lease(LeaseArgs {
      command: LeaseCommand::Clean(args),
    }) => lease_context(None)
      .and_then(|context| lease_clean(&context, environment, args))
      .and_then(|output| printed(out, &output)),
    Command::Lease(LeaseArgs {
      command: LeaseCommand::Reclaim(args),
    }) => lease_context(None)
      .and_then(|context| lease_reclaim(&context, args))
      .and_then(|output| printed(out, &output)),
    Command::Lease(LeaseArgs {
      command: LeaseCommand::Disk(args),
    }) => lease_context(None)
      .and_then(|context| bd_lease::disk_command::lease_disk(&context, environment, args))
      .and_then(|output| printed(out, &output)),
    Command::Lease(LeaseArgs {
      command: LeaseCommand::Trim(args),
    }) => lease_context(None)
      .and_then(|context| bd_lease::trim_command::lease_trim(&context, environment, args))
      .and_then(|output| printed(out, &output)),
    Command::Lease(LeaseArgs {
      command: LeaseCommand::Notes(args),
    }) => lease_context(None)
      .and_then(|context| bd_lease::notes_command::lease_notes(&context, environment, args))
      .and_then(|output| printed(out, &output)),
    Command::Lease(LeaseArgs {
      command: LeaseCommand::Adopt(args),
    }) => print_summary(
      out,
      lease_context(None).and_then(|context| lease_adopt(&context, environment, args)),
      LeaseAdoptOutput::exit_code,
    ),
    Command::Pick(args) => print_summary(out, context().and_then(|context| pick(&context, args, environment)), PickOutput::exit_code),
    Command::MoveHunk(args) => print_summary(out, context().and_then(|context| move_hunk(&context, args)), MoveHunkOutput::exit_code),
    // the summary is the output either way; a branch that was not built only changes the exit code
    Command::Sync => print_summary(out, context().and_then(|context| sync_in_full(&context)), |output| conflict_if(output.has_unbuilt())),
    Command::Suggest(args) if args.dump_input => context().and_then(|context| suggest_input_dump(&context)).and_then(|output| printed(out, &output)),
    Command::Suggest(args) => print_summary(out, context().and_then(|context| suggest(&context, args)), |output| conflict_if(!output.check.ok)),
    Command::Check(args) => print_summary(out, context().and_then(|context| check(&context, args)), |output| conflict_if(!output.ok)),
    Command::Push(args) => context().and_then(|context| push(&context, args, environment)).and_then(|output| printed(out, &output)),
    Command::SafePush(args) => context()
      .and_then(|context| safe_push(&context, args, environment))
      .and_then(|output| printed(out, &output)),
    Command::Land(args) => context().and_then(|context| land(&context, args, environment)).and_then(|output| printed(out, &output)),
    Command::RequestReview(args) => context()
      .and_then(|context| request_review(&context, args, environment))
      .and_then(|output| printed(out, &output)),
    Command::CloseReview(args) => context()
      .and_then(|context| close_review(&context, args, environment))
      .and_then(|output| printed(out, &output)),
    Command::Robot(args) => context().and_then(|context| robot(&context, args, environment)).and_then(|output| printed(out, &output)),
    Command::Operation(OperationArgs {
      command: OperationCommand::Forget(args),
    }) => context().and_then(|context| forget(&context, args)).and_then(|output| printed(out, &output)),
    Command::RobotStats(args) => context()
      .and_then(|context| robot_stats(&context, args, environment))
      .and_then(|output| printed(out, &output)),
    Command::Describe(args) => context().and_then(|context| describe(&context, args)).and_then(|output| printed(out, &output)),
    Command::Park(args) => context().and_then(|context| park(&context, args)).and_then(|output| printed(out, &output)),
    Command::Unpark(args) => context().and_then(|context| unpark(&context, args)).and_then(|output| printed(out, &output)),
    Command::Need(args) => context().and_then(|context| need(&context, args)).and_then(|output| printed(out, &output)),
    Command::Companion(args) => context().and_then(|context| companion(&context, args)).and_then(|output| printed(out, &output)),
    Command::MarkReviewed(args) => context().and_then(|context| mark_reviewed(&context, args)).and_then(|output| printed(out, &output)),
    Command::ReviewPlan(args) => context().and_then(|context| review_plan(&context, args)).and_then(|output| printed(out, &output)),
    Command::Unapply(args) => context().and_then(|context| unapply(&context, args)).and_then(|output| printed(out, &output)),
    Command::Reapply(args) => context().and_then(|context| reapply(&context, args)).and_then(|output| printed(out, &output)),
    Command::Drop(args) => {
      let run = |context: RepoContext| {
        refuse_drop_of_home_commits(&context, &args.commits)?;
        let lease_home = lease_home_ref(&context.git_common_dir, &context.repository)?;
        drop_commits(&context, args, lease_home.as_deref())
      };
      context().and_then(run).and_then(|output| printed(out, &output))
    }
    Command::Workspace => workspace(environment, options.repo, &GlobalFlags::of(options.prefix)).and_then(|output| printed(out, &output)),
    Command::Notes(args) => lease_context(None)
      .and_then(|context| bd_lease::notes_command::notes(&context, environment, args))
      .and_then(|output| printed(out, &output)),
    Command::Series(SeriesArgs {
      command: SeriesCommand::List(args),
    }) => lease_context(None).and_then(|context| series_list(&context, args)).and_then(|output| printed(out, &output)),
    Command::Series(SeriesArgs {
      command: SeriesCommand::Drop(args),
    }) => lease_context(None).and_then(|context| series_drop(&context, args)).and_then(|output| printed(out, &output)),
    Command::Series(SeriesArgs {
      command: SeriesCommand::Archive(args),
    }) => lease_context(None)
      .and_then(|context| series_archive(&context, args))
      .and_then(|output| printed(out, &output)),
    Command::Series(SeriesArgs {
      command: SeriesCommand::Import(args),
    }) => lease_context(None)
      .and_then(|context| series_import(&context, args))
      .and_then(|output| printed(out, &output)),
    Command::Series(SeriesArgs {
      command: SeriesCommand::Materialize(args),
    }) => print_summary(
      out,
      lease_context(None).and_then(|context| series_materialize(&context, args)),
      SeriesMaterializeCommandOutput::exit_code,
    ),
    Command::Schema(args) => schema(args).and_then(|output| printed(out, &output)),
    Command::Version => printed(out, &version(environment)),
    Command::Install(args) => install(environment, args).and_then(|output| printed(out, &output)),
    Command::Unattended(args) => unattended(environment, args).and_then(|output| printed(out, &output)),
    Command::Agents(args) => agents_context(environment).and_then(|context| agents(&context, args)).and_then(|answer| {
      if args.options().json {
        print(out, &answer)?;
      } else {
        out.write_all(answer.text().as_bytes()).map_err(io_error)?;
      }
      Ok(answer.exit_code())
    }),
    // `run` serves it before any environment with these arguments alone; a flag before them comes here
    Command::Hook(HookArgs {
      command: HookCommand::PermissionRequest,
    }) => Ok(run_permission_request(environment.app_data.as_deref(), &mut std::io::stdin().lock(), out)),
    Command::SweepTrash(args) => Ok(sweep_trash_command(args)),
    // `run` serves it before any output: a run of a test has no stdin of an IDE
    Command::Mcp => Err(CliError::new(
      ErrorCode::InvalidArguments,
      "`brd mcp` is the process of an IDE: run it as `branch-deck ide` with its stdin",
    )),
    Command::Help { topic: None } => write!(out, "{}", Cli::command().render_long_help()).map(|()| 0).map_err(io_error),
    Command::Help { topic: Some(topic) } if topic == "agent" => out.write_all(AGENT_HELP.as_bytes()).map(|()| 0).map_err(io_error),
    Command::Help { topic: Some(topic) } if topic == "update" => out.write_all(UPDATE_HELP.as_bytes()).map(|()| 0).map_err(io_error),
    Command::Help { topic: Some(topic) } if topic == "worktrees" => out.write_all(WORKTREES_HELP.as_bytes()).map(|()| 0).map_err(io_error),
    Command::Help { topic: Some(topic) } if topic == "skill" => out.write_all(skill_text(&skill_command(environment)).as_bytes()).map(|()| 0).map_err(io_error),
    // `brd help push` as `brd push --help`, which agents try first
    Command::Help { topic: Some(topic) } => match built_command().find_subcommand_mut(topic) {
      Some(command) => write!(out, "{}", command.render_long_help()).map(|()| 0).map_err(io_error),
      None => Err(CliError::new(
        ErrorCode::InvalidArguments,
        format!("No help topic {topic:?}; try `brd help agent`, `brd help update`, `brd help worktrees`, `brd help skill` or `brd help <command>`"),
      )),
    },
  }
}

/// Print the output of a command that fails softly, with the exit code `exit_code` gives it, e.g. 1 for a conflict
fn print_summary<T: Serialize>(out: &mut Out<'_>, result: Result<T, CliError>, exit_code: impl Fn(&T) -> i32) -> Result<i32, CliError> {
  result.and_then(|output| print(out, &output).map(|()| exit_code(&output)))
}

/// Print the output of a command that succeeded: exit code 0
fn printed<T: Serialize>(out: &mut Out<'_>, value: &T) -> Result<i32, CliError> {
  print(out, value).map(|()| 0)
}

/// Whether the command reads only (`READ_ONLY`, the line of `brd --help`): it writes no ref, config, index or working
/// tree, so its run moves no stamp; every other command that succeeds does (`execute`), a sync first included
const fn reads_only(command: &Command) -> bool {
  match command {
    Command::Status(_)
    | Command::Plan
    | Command::Commits(_)
    | Command::ReviewPlan(_)
    | Command::Suggest(_)
    | Command::Check(_)
    | Command::Robot(_)
    | Command::RobotStats(_)
    | Command::Schema(_)
    | Command::Version
    | Command::Workspace
    // it writes only the notes of the holder, outside every checkout: no ref, config, index or working tree
    | Command::Notes(_)
    | Command::Install(_)
    | Command::Unattended(_)
    // it writes only the agents directory, outside every checkout
    | Command::Agents(_)
    | Command::Hook(_)
    | Command::Mcp
    // it deletes only the trash of the pool, outside every checkout
    | Command::SweepTrash(_)
    | Command::Help { .. }
    | Command::Lease(LeaseArgs {
      command: LeaseCommand::Status(_) | LeaseCommand::Disk(_) | LeaseCommand::Notes(_),
    })
    | Command::Series(SeriesArgs {
      command: SeriesCommand::List(_),
    }) => true,
    Command::Describe(args) => args.title.is_none() && args.body.is_none() && args.body_file.is_none() && !args.clear,
    Command::Companion(args) => matches!(args.command, CompanionCommand::List),
    Command::Update(args) => args.dry_run || (args.status && !args.materialize),
    Command::Group(GroupArgs { rewrite, .. })
    | Command::Rename(RenameArgs { rewrite, .. })
    | Command::Restack(RestackArgs { rewrite, .. })
    | Command::Unstack(UnstackArgs { rewrite, .. })
    | Command::TakeOut(TakeOutArgs { rewrite, .. })
    | Command::StackTogether(StackTogetherArgs { rewrite, .. })
    | Command::Reword(RewordArgs { rewrite, .. }) => rewrite.dry_run,
    Command::Fold(args) => args.dry_run,
    Command::Fixup(args) => args.dry_run,
    Command::Squash(args) => args.dry_run,
    Command::Drop(args) => args.dry_run,
    Command::MoveHunk(args) => args.dry_run,
    Command::Pick(args) => args.dry_run,
    Command::Lease(LeaseArgs {
      command: LeaseCommand::Pick(args),
    }) => args.dry_run,
    Command::Lease(LeaseArgs {
      command: LeaseCommand::Park(args),
    }) => args.dry_run,
    Command::Lease(LeaseArgs {
      command: LeaseCommand::Clean(args),
    }) => args.dry_run,
    Command::Lease(LeaseArgs {
      command: LeaseCommand::Reclaim(args),
    }) => args.dry_run,
    Command::Lease(LeaseArgs {
      command: LeaseCommand::Trim(args),
    }) => args.plan,
    _ => false,
  }
}

/// How the refusal of a slot taken over from a dead holder applies to `command` (`refuse_reclaimed`): whether it
/// writes, and the lease it names; `None` for the status of the pool, which never refuses. `brd workspace` refuses
/// itself, as a write would: it is the first command of a session
fn reclaim_guard(command: &Command) -> Option<(bool, Option<&str>)> {
  match command {
    Command::Lease(LeaseArgs {
      command: LeaseCommand::Status(_) | LeaseCommand::Notes(_),
    })
    | Command::Series(SeriesArgs { command: SeriesCommand::List(_) })
    | Command::Notes(_)
    | Command::Agents(_) => None,
    Command::Lease(LeaseArgs {
      command: LeaseCommand::Return(args),
    }) => Some((true, args.lease_id.as_deref())),
    _ => Some((!reads_only(command), None)),
  }
}

/// Whether a command that writes makes the session of brd the holder of the lease of its slot (`rebind_holder_of_command`):
/// one that writes the worktree or the branch of that slot. Not a command of the pool (a get, a reclaim, a clean, a trim,
/// an adopt), which writes other slots, nor a return of a lease named by its id or holder, which a coordinator runs
const fn rebinds_holder(command: &Command) -> bool {
  match command {
    Command::Lease(LeaseArgs {
      command: LeaseCommand::Return(args),
    }) => args.lease_id.is_none() && args.holder.is_none(),
    Command::Lease(LeaseArgs {
      command: LeaseCommand::Pick(_) | LeaseCommand::Park(_) | LeaseCommand::Follow(_),
    }) => true,
    Command::Lease(_) | Command::Series(_) | Command::Notes(_) | Command::Agents(_) => false,
    _ => true,
  }
}

/// The exit code of a conflict when `conflict`, else 0
const fn conflict_if(conflict: bool) -> i32 {
  if conflict { CONFLICT_EXIT } else { 0 }
}

/// Prints `value`, an output object, with the `operation_id` of the run after its fields
fn print<T: Serialize>(out: &mut Out<'_>, value: &T) -> Result<(), CliError> {
  let output = WithOperation {
    output: value,
    operation_id: out.operation_id,
  };
  write_json(out.writer, &output).map_err(io_error)
}

/// Print the error object and return its exit code
fn print_error(out: &mut Out<'_>, error: &CliError) -> i32 {
  tracing::debug!(%error, "command failed");
  let mut output = error.to_output();
  if error.code == ErrorCode::InvalidArguments && !out.op.is_empty() && out.op != "help" {
    output.error.advice = arguments_advice(&out.op);
  }
  let _ = print(out, &output);
  error.code.exit_code()
}

#[expect(clippy::needless_pass_by_value, reason = "used as `map_err(io_error)`")]
fn io_error(error: std::io::Error) -> CliError {
  CliError::new(ErrorCode::GitError, format!("Cannot write the output: {error}"))
}

#[cfg(test)]
mod agent_help_test;
#[cfg(test)]
mod architecture_test;
#[cfg(test)]
mod context_test;
#[cfg(test)]
mod cross_process_test;
#[cfg(test)]
mod error_test;
#[cfg(any(test, feature = "fixtures"))]
pub mod fixture_test;
#[cfg(test)]
mod flag_names_test;
#[cfg(test)]
mod install_test;
#[cfg(test)]
mod operation_test;
#[cfg(test)]
mod process_budget_test;
#[cfg(any(test, feature = "fixtures"))]
pub mod remote_fixture_test;
#[cfg(test)]
mod schema_test;
#[cfg(test)]
mod sync_test;
#[cfg(test)]
mod unattended_test;
#[cfg(test)]
mod version_test;
