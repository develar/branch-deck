//! `brd lease get`, `return`, `status` and `adopt`: the worktrees of the lease pool, one agent session per slot
//! (openspec/specs/cli/lease/spec.md). The core (`lease_pool::lease`) keeps the state in `$GIT_COMMON_DIR/branch-deck/leases.json`
//! under a pool lock of its own; a lease needs no branch prefix, so these commands resolve only git and the repository

use bd_core::bd_command::{CLI_NAME, GlobalFlags, app_binary, cli_subcommand, in_worktree, shell_word};
use bd_core::context::{Environment, RepoContext, counted_git};
use bd_core::error::{CliError, ErrorExtra, NextStep, ProcessKind, ProcessOutput};
use bd_core::output::SchemaVersion;
use bd_core::text_input::{message_reason_text, reason_text};
use domain_types::error::ErrorCode;
use git_executor::git_command_executor::GitCommandExecutor;
use git_ops::deferred_maintenance::{MaintenanceLock, MaintenanceLockState};
use git_ops::lease_slot::{AgentLanding, lease_config};
use git_ops::revs::{RepositoryDirs, is_ancestor, ref_exists, repository_dirs, resolve_commit};
use git_ops::update_resolve::session_ref;
use history_rewrite::repository_lock::RepositoryLocked;
use lease_pool::free_space::available_bytes;
use lease_pool::get_queue::QueueTiming;
use lease_pool::host_cancel::{HostCancel, HostRuns};
use lease_pool::host_slots::{HOST_HOLDER_PREFIX, HostSlotRefusal, HostSlotsParams, clean_host_slots};
use lease_pool::idle_changes::Preserved;
use lease_pool::landed_work::{LandedCheck, LandedCommit, Proof};
use lease_pool::lease::{
  Adopted, BusyProcess, CreatedBy, GetStep, IdleCheck, IdleLease, IdleSkip, IdleStatus, Lease, LeaseAdoptParams, LeaseCleanParams, LeaseGetParams, LeaseGot, LeaseHome,
  LeaseReclaimParams, LeaseRefusal, LeaseReturnParams, PATH_LIMIT, Pool, Reclaimed, ReclaimedLease, SkipReason, SlotRule, SlotState, SlotStatus, StatusScan, StoppedServer,
  canonical_path, lease_adopt_core, lease_clean_core, lease_get_core, lease_reclaim_core, lease_return_core, lease_status_core, pool_dir, ready_slot_at, rebind_before_write,
  reclaimed_refusal,
};
use lease_pool::lease_clean::{CleanOverrides, Cleaned, RETURN_CARGO_LOCK_WAIT, parse_age};
use lease_pool::trash_sweep::TrashSweeper;
use schemars::JsonSchema;
use serde::Serialize;
use std::cell::RefCell;
use std::fmt::Write;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use sync_utils::list_cut::kept;
use sync_utils::size::parse_size;

#[derive(Debug, clap::Args)]
pub struct LeaseArgs {
  #[command(subcommand)]
  pub command: LeaseCommand,
}

#[derive(Debug, clap::Subcommand)]
pub enum LeaseCommand {
  /// Lease a worktree of the pool at the HEAD of this checkout: a free slot moved there, else a new one
  Get(LeaseGetArgs),
  /// Land the commits of this lease on the branch of the checkout it was leased from, the lease following onto the new
  /// tip: `brd pick --from <lease> --follow` run in that checkout. Nothing to land: the lease only follows. With
  /// --return the lease does not follow and is returned once its commits landed: the end of a session. To bring
  /// unlanded commits onto the tip without landing them: `brd lease follow`
  Pick(LeasePickArgs),
  /// Park the commits of this lease into an isolated series (`refs/branch-deck/series/<name>`) without touching the
  /// shared checkout; with --return, also return the lease in the same call
  Park(crate::series_command::LeaseParkArgs),
  /// Move this lease onto the tip of the branch it was leased from without landing anything: its commits that the branch
  /// lacks are replayed onto the tip, as `brd update` replays them onto the baseline, without a fetch. A conflict opens
  /// a resolve session in the lease (`brd update --continue`, `--abort`), as the conflict of `brd lease pick` does
  Follow(LeaseFollowArgs),
  /// Give the lease of a worktree back; refused while it has unlanded commits, local changes or a process in it
  Return(LeaseReturnArgs),
  /// Every slot of the pool and its lease, from the state alone. Read only
  #[command(alias = "list")]
  Status(LeaseStatusArgs),
  /// Add existing linked worktrees of this repository to the pool as free slots, where they are
  Adopt(LeaseAdoptArgs),
  /// Apply the clean rules of `.branchdeck.toml` now: to the free slots, to the idle host slots, to worktrees, or to
  /// this checkout
  ///
  /// It deletes what the rules name; --dry-run only reports. A slot with a lease or with a process in it is skipped, and
  /// a host slot that a run has
  Clean(LeaseCleanArgs),
  /// Return the idle leases of the pool whose work landed: the holder process gone for an hour, every commit in the home
  /// branch, a clean tree. One with work is kept and named; --dry-run only reports
  Reclaim(LeaseReclaimArgs),
  /// Delete the free slots past `branchdeck.leaseMaxSlots` (default 10) of every pool of this machine, the ones returned
  /// longest ago first, with their Bazel output bases, and the output bases of gone workspaces of a pool
  ///
  /// A get does it itself once the free space is below `branchdeck.leaseMinFree`. A slot with a process in it stays;
  /// --plan only says what would go
  Trim(crate::trim_command::LeaseTrimArgs),
  /// What the pool of the repository holds on disk: per slot the bytes its builds wrote (the directories of its clean
  /// rules, its Bazel output bases), the output bases of the main worktree and of gone slots, the free space; --all
  /// reports every pool of this machine
  ///
  /// The bytes of a free slot are kept in `disk.json` until it is leased again, so a repeat takes a moment; --fresh
  /// walks every slot again
  Disk(crate::disk_command::LeaseDiskArgs),
  /// Where the notes of a lease are, held or returned: `notes.local` of a leased worktree links to them, and they stay
  /// after the return until `branchdeck.leaseNotesKeep` (14 days) passed. Read only
  ///
  /// Without --lease-id or --holder: the notes of the lease of this worktree, else of every lease of the pool
  Notes(crate::notes_command::LeaseNotesArgs),
}

#[derive(Debug, Default, clap::Args)]
pub struct LeaseReclaimArgs {
  /// Every idle lease of the pool: its holder process gone, quiet for an hour
  #[arg(long, required = true)]
  pub idle: bool,
  /// Only check and report; nothing is written
  #[arg(long)]
  pub dry_run: bool,
  #[command(flatten)]
  pub overrides: CleanOverrideArgs,
}

#[derive(Debug, Default, clap::Args)]
pub struct LeaseGetArgs {
  /// Who holds the lease, e.g. the agent's name; default `agent-<uuid>`
  #[arg(long, value_name = "LABEL")]
  pub holder: Option<String>,
  /// Create this branch at the source HEAD (at `--at`, if given) and check it out in the slot; an existing branch refuses
  #[arg(short = 'b', long, value_name = "NAME")]
  pub branch: Option<String>,
  /// Place the slot at this revision instead of the HEAD of the checkout; a remote-tracking ref (`origin/main`) is
  /// fetched first, and `source_head` of the output is the commit placed; `HEAD` is the old way; default
  /// `branchdeck.leaseAt`, else the HEAD of the checkout
  #[arg(long, value_name = "REV")]
  pub at: Option<String>,
  /// The free space the volume of the pool must have (`200G`, binary units; `0` checks nothing); default
  /// `branchdeck.leaseMinFree`, else no check
  #[arg(long, value_name = "SIZE")]
  pub min_free: Option<String>,
}

#[derive(Debug, Default, clap::Args)]
pub struct LeaseFollowArgs {
  /// How long the update waits in all for the repository lock while another process holds it (540 by default, below
  /// the 600 s of a Bash call): stderr names the holder at once and every 10 s; past it the answer is `locked`
  #[arg(long, value_name = "SECS")]
  pub lock_wait: Option<u64>,
}

#[derive(Debug, Default, clap::Args)]
pub struct LeasePickArgs {
  /// Print what the pick would do, and whether a green build or test recorded the tree (`check`); nothing is written
  /// but git objects
  #[arg(long)]
  pub dry_run: bool,
  /// Land a tree that no green build or test recorded, where `.branchdeck.toml` sets `pick_requires_check`: say why,
  /// the output repeats it (`unchecked`). Only once the user agreed or the change cannot break a build (docs only)
  #[arg(long, value_name = "REASON", alias = "unchecked", value_parser = reason_text)]
  pub allow_unchecked: Option<String>,
  /// Land commits whose message the commit rules of `[commit] check` of `.branchdeck.toml` reject as STRICT: say why,
  /// the output repeats it (`message_format_allowed`). Only once the user agreed, or when brd and the rules disagree
  #[arg(long, value_name = "REASON", value_parser = message_reason_text)]
  pub allow_message_format: Option<String>,
  /// How long the pick (and the update of the lease after its conflict) waits in all for the repository lock while
  /// another process holds it (540 by default, below the 600 s of a Bash call): stderr names the holder at once and
  /// every 10 s; past it the answer is `locked`
  #[arg(long, value_name = "SECS")]
  pub lock_wait: Option<u64>,
  /// Return the lease once its commits landed, in the same call: the end of a session. The lease does not follow onto
  /// the new tip, and the pick is the proof that its commits landed (`returned`); a conflict or a refusal of the pick
  /// keeps the lease, and a refusal of the return after the pick landed keeps it too (`return_refused`)
  #[arg(long = "return", conflicts_with = "dry_run")]
  pub return_lease: bool,
  /// With --return: `brd lease return --stop-own`, which ends the commands of your own session in the lease
  #[arg(long, requires = "return_lease")]
  pub stop_own: bool,
}

#[derive(Debug, Default, clap::Args)]
pub struct LeaseReturnArgs {
  /// The leased worktree; default: the one of -C or of the current directory
  #[arg(long, value_name = "DIR")]
  pub workspace: Option<PathBuf>,
  /// Return only if the worktree holds this lease; without --workspace, the worktree that holds it, from any checkout of
  /// the repository
  #[arg(long, value_name = "ID")]
  pub lease_id: Option<String>,
  /// The lease of this holder (`--holder` of its get), from any checkout of the repository; several are refused and
  /// named, to return one by --lease-id
  #[arg(long, value_name = "LABEL", conflicts_with_all = ["workspace", "lease_id"])]
  pub holder: Option<String>,
  /// Give up the unlanded commits and discard the local changes (`reset --hard`, `clean -fd`; ignored files stay)
  #[arg(long)]
  pub confirm_preserved: bool,
  /// End the commands of your own session in the worktree (`kind: holder` of `slot_busy`: a background command of the
  /// agent) once nothing else refuses the return, when you no longer need their output; never a process of another
  /// session
  #[arg(long)]
  pub stop_own: bool,
  /// Apply none of the clean rules of `.branchdeck.toml`
  #[arg(long, conflicts_with_all = ["keep", "age"])]
  pub no_clean: bool,
  #[command(flatten)]
  pub overrides: CleanOverrideArgs,
}

#[derive(Debug, Default, clap::Args)]
pub struct LeaseStatusArgs {
  /// Also list the processes in each slot
  #[arg(long, conflicts_with = "brief")]
  pub processes: bool,
  /// A compact view: per slot only `slot`, `state`, `path` and of its lease `holder`, `branch`, `lease_id` and
  /// `holder_alive`, small enough to read whole
  #[arg(long)]
  pub brief: bool,
  /// Only the slots leased to this holder (`--holder` of its get)
  #[arg(long, value_name = "LABEL")]
  pub holder: Option<String>,
}

/// The parameters of one call that change the clean rules of `.branchdeck.toml` without an edit of the file
#[derive(Debug, Default, clap::Args)]
pub struct CleanOverrideArgs {
  /// `keep` of every cargo rule: how many units of each group stay, whatever their age
  #[arg(long, value_name = "N")]
  pub keep: Option<usize>,
  /// `age` of every cargo rule: the units built within it stay (`30m`, `1h`, `2d`)
  #[arg(long, value_name = "DURATION")]
  pub age: Option<String>,
}

impl CleanOverrideArgs {
  fn overrides(&self) -> Result<CleanOverrides, CliError> {
    let age = match &self.age {
      Some(age) => Some(parse_age(age).map_err(|error| CliError::new(ErrorCode::InvalidArguments, format!("--age: {error:#}")))?),
      None => None,
    };
    Ok(CleanOverrides { keep: self.keep, age })
  }
}

#[derive(Debug, Default, clap::Args)]
#[expect(clippy::struct_excessive_bools, reason = "independent command line flags")]
pub struct LeaseCleanArgs {
  /// Every free slot of the pool
  #[arg(long)]
  pub free: bool,
  /// Every slot with a `ready` lease of an agent: only the cargo rules of its lease, with their own `keep` and `age`,
  /// under the locks of cargo; the lease stays
  #[arg(long, conflicts_with_all = ["host", "keep", "age"])]
  pub leased: bool,
  /// Every idle host slot (`bd-host`), each with the rules of its own `.branchdeck.toml`
  #[arg(long, conflicts_with_all = ["free", "dirs"])]
  pub host: bool,
  /// Only say what the rules would free; nothing is deleted
  #[arg(long)]
  pub dry_run: bool,
  #[command(flatten)]
  pub overrides: CleanOverrideArgs,
  /// Worktrees to clean; without them and without --free, the checkout of -C
  #[arg(value_name = "DIR")]
  pub dirs: Vec<PathBuf>,
}

#[derive(Debug, Default, clap::Args)]
pub struct LeaseAdoptArgs {
  /// Move each worktree into the pool directory, `<pool>/<n>/<repository name>`, with `git worktree move`; only on the
  /// same volume
  #[arg(long = "move")]
  pub move_into_pool: bool,
  /// The top levels of the linked worktrees
  #[arg(required = true, value_name = "DIR")]
  pub dirs: Vec<PathBuf>,
}

/// The repository of a lease command: git and the dirs of one directory, no branch prefix
pub struct LeaseContext {
  pub git: GitCommandExecutor,
  pub dirs: RepositoryDirs,
  pub lock_timeout: Duration,
  pub server_stop_timeout: Duration,
  /// The heartbeat of a get that waits in the queue of the pool, and the age of a stale one
  pub queue: QueueTiming,
  /// How long a get replays the file events of a free slot since its return before it runs the `status` instead
  /// (`LeaseGetParams::proof_deadline`)
  pub proof_deadline: Duration,
  /// The `brd-host` beside the running binary, which an end of a lease runs for the runs of brd-host that the lease
  /// leaves (`lease_pool::host_cancel`)
  pub host_cancel: HostCancel,
  /// The global options of the command line that the commands it names carry (`bd_core::bd_command::GlobalFlags`);
  /// none until `with_flags`
  pub flags: GlobalFlags,
  /// The `brd` of the running binary, which a return starts to delete its trash after it answers
  /// (`lease_pool::trash_sweep`); none where the binary is unknown (a test), and the return deletes the trash itself
  pub trash_sweeper: TrashSweeper,
}

impl LeaseContext {
  /// git (as `RepoContext::resolve` finds it, counting its processes for `bd -v`) and the worktree of `directory`,
  /// relative to the current directory
  pub fn resolve(environment: &Environment, directory: Option<&Path>) -> Result<Self, CliError> {
    let git = counted_git(environment)?;
    let directory = directory.map_or_else(|| environment.cwd.clone(), |directory| environment.cwd.join(directory));
    if !directory.is_dir() {
      return Err(CliError::new(ErrorCode::NotARepository, format!("No such directory: {}", directory.display())));
    }
    let directory = directory.to_string_lossy();
    let dirs = repository_dirs(&git, &directory)?.ok_or_else(|| CliError::new(ErrorCode::NotARepository, format!("Not inside a git working tree: {directory}")))?;
    Ok(Self {
      git,
      dirs,
      lock_timeout: environment.lock_timeout,
      server_stop_timeout: environment.server_stop_timeout,
      queue: QueueTiming::default(),
      proof_deadline: environment.proof_deadline,
      host_cancel: HostCancel::of_binary(environment.executable.as_deref()),
      flags: GlobalFlags::default(),
      trash_sweeper: trash_sweeper(environment),
    })
  }

  /// The context whose named commands carry `flags`, the global options of the command line
  #[must_use]
  pub fn with_flags(mut self, flags: GlobalFlags) -> Self {
    self.flags = flags;
    self
  }
}

/// The sweeper of the trash that the binary of `environment` runs: `brd sweep-trash`, the app binary with `cli` on macOS
/// and Linux; none where the binary is unknown
fn trash_sweeper(environment: &Environment) -> TrashSweeper {
  app_binary(environment).map_or(TrashSweeper::NONE, |program| {
    let subcommand = cli_subcommand(&program);
    TrashSweeper::of(program, subcommand)
  })
}

/// `brd lease get`
#[derive(Debug, Serialize, JsonSchema)]
pub struct LeaseGetOutput {
  pub schema: SchemaVersion,
  /// The source checkout, its top level
  pub repository: String,
  /// The directory new slots are added in
  pub pool: String,
  /// The leased worktree: work there
  pub path: String,
  /// The lease, for `brd lease return --lease-id`
  pub lease_id: String,
  pub holder: String,
  /// The slot: its worktree id
  pub slot: String,
  /// The commit the slot is at, a full id: the HEAD of the source, or the commit `--at` (`branchdeck.leaseAt`) named
  pub source_head: String,
  /// The branch created at `source_head` and checked out; without it HEAD is detached
  #[serde(skip_serializing_if = "Option::is_none")]
  pub branch: Option<String>,
  /// Where the commits of the lease land (`brd lease pick`)
  pub home: LeaseHomeOutput,
  /// What to run, in order: `brd lease pick` in the lease after each commit that builds and passes its tests, `brd lease
  /// return` once the task is done, and `brd lease notes`, which finds the notes of the lease after its return
  pub next: Vec<String>,
  /// The notes of the lease: `notes.local` of `path` links to this directory, ignored by git; logs, probes and patches
  /// go there and stay after the return (`brd lease notes`). Omitted where they could not be made
  #[serde(skip_serializing_if = "Option::is_none")]
  pub notes: Option<String>,
  /// Unix seconds
  pub leased_at: u64,
  /// A free slot was moved (only the diff written); false: a new slot was added
  pub reused: bool,
  /// How the new slot was added: `clone` (an APFS clone of a free slot or of the source, then the diff checked out) or
  /// `checkout` (a full checkout); omitted for a reused slot
  #[serde(skip_serializing_if = "Option::is_none")]
  pub created_by: Option<CreatedByOutput>,
  /// The free slot or the source checkout that the new slot was cloned from
  #[serde(skip_serializing_if = "Option::is_none")]
  pub cloned_from: Option<String>,
  /// The ignored files and directories copied from the source by `.worktreeinclude`; the return removes them
  pub seeded: Vec<String>,
  /// The free slots passed over
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub skipped: Vec<SkippedOutput>,
  /// The Bazel servers of the free slot that exited when the get asked them (SIGTERM; `bazel shutdown` on Windows);
  /// their output bases stay on disk
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub stopped_servers: Vec<StoppedServerOutput>,
  /// The free bytes of the volume of the pool before the get, for a new slot measured again once no other get added
  /// one; omitted where brd can't tell (Windows)
  #[serde(skip_serializing_if = "Option::is_none")]
  pub free_bytes: Option<u64>,
  /// The idle lease the get took over: its holder process was gone, its work had landed on its home branch, its tree
  /// was clean or its quiet local changes are patches in its notes (`preserved`). A resumed session of that holder is
  /// refused in the slot (`lease_reclaimed`)
  #[serde(skip_serializing_if = "Option::is_none")]
  pub took_over: Option<TookOverOutput>,
  /// With a new slot: the leases whose holder process is gone, which keep their slots from the pool: with work their
  /// home branch lacks (`idle_with_work`) they are the user's to decide; tell the user
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub idle_leases: Vec<IdleLeaseOutput>,
  /// Whether the processes were checked; false where brd can't see them (Windows)
  pub processes_checked: bool,
  /// How long the get waited for other gets that added slots (the pool adds one at a time); omitted when it waited for
  /// none
  #[serde(skip_serializing_if = "Option::is_none")]
  pub waited_for_clone_ms: Option<u64>,
  /// The slots whose add never finished (a get that failed or was killed after it registered one), which the get
  /// removed before it added a slot: no lease had them, so they held no work; their trees wait in the trash
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub removed_unfinished: Vec<RemovedUnfinishedOutput>,
  /// The free space was below the minimum: the idle leases of the pools of this machine whose work landed, which the
  /// get returned before the trim, as `brd lease reclaim --idle` prints them; their slots are free
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub reclaimed: Vec<ReclaimedLeaseOutput>,
  /// The free space was below the minimum: the Bazel output bases of gone workspaces of every pool of this machine that
  /// the get deleted first, as `brd lease trim` prints them; a get deletes no slot past `branchdeck.leaseMaxSlots`
  #[serde(skip_serializing_if = "Option::is_none")]
  pub trimmed: Option<crate::trim_command::TrimmedOutput>,
  /// The free space was still below the minimum after the trim: the free slots of the pools of this machine whose build
  /// output the get deleted by their clean rules with keep 0, the ones returned longest ago first
  #[serde(skip_serializing_if = "Option::is_none")]
  pub shrunk: Option<crate::trim_command::ShrunkOutput>,
  /// The free space was still below the minimum after the shrink: the free slots that the get deleted with their Bazel
  /// output bases, the ones returned longest ago first, one at a time until the volume had the minimum (as `brd lease
  /// trim` prints them)
  #[serde(skip_serializing_if = "Option::is_none")]
  pub evicted: Option<crate::trim_command::TrimmedOutput>,
  /// Each step as stderr printed it, with when it started: the time a step took is the start of the next one less its
  /// own, the last one ending with the get
  pub steps: Vec<GetStepOutput>,
}

/// A slot whose add never finished, which a get removed
#[derive(Debug, Serialize, JsonSchema)]
pub struct RemovedUnfinishedOutput {
  pub path: String,
  /// The directory moved into the trash with it: the number directory of the pool, else the slot
  pub dir: String,
  /// What failed after the slot left the state: the drop of its admin directory
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub errors: Vec<String>,
}

/// A step of `brd lease get`
#[derive(Debug, Serialize, JsonSchema)]
pub struct GetStepOutput {
  /// The step, as stderr printed it after `brd lease get: [<at>] `
  pub step: String,
  /// When it started, in milliseconds since the get began
  pub at_ms: u64,
}

/// Where the commits of a lease land
#[derive(Debug, Serialize, JsonSchema)]
pub struct LeaseHomeOutput {
  /// The checkout they land on, its top level: the source of the get
  pub checkout: String,
  /// The branch they land on, checked out there at the get; `null`: the source had a detached HEAD, and `brd lease pick`
  /// refuses (`no_home_branch`)
  pub branch: Option<String>,
  /// `brd workspace`: the branch the checkout has checked out now (`null`: a detached HEAD), when it is not `branch`:
  /// `brd lease pick` refuses (`home_branch_switched`) until it is back; ask the user
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub switched_to: Option<Option<String>>,
  /// `brd workspace`: the build config files that `branch` changed since this lease forked from it, and that the lease
  /// has in another form, so its builds still use the old config: every `.cargo/config.toml`, `.cargo/config`,
  /// `rust-toolchain.toml` and `rust-toolchain`, a `Cargo.toml` whose `profile` table changed, the `[host]` table of
  /// `.branchdeck.toml`. `brd lease pick` (the first command of `next`) moves the lease onto the tip of `branch` after it
  /// lands the commits of the lease; run it before the next build, once those commits build and pass their tests, or at
  /// once when the lease has none: a pick that lands nothing needs no green check (`pick_requires_check`)
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub build_config_changed: Vec<String>,
}

impl LeaseHomeOutput {
  pub fn new(home: &LeaseHome, switched_to: Option<Option<String>>, build_config_changed: Vec<String>) -> Self {
    Self {
      checkout: home.checkout.clone(),
      branch: home.branch.clone(),
      switched_to,
      build_config_changed,
    }
  }
}

/// The commands of a session in the lease at `path`, in order: the pick of each commit onto its home (none while the
/// home has no branch to land on), with `pull_request` (`branchdeck.agentPullRequest`) the push of its branch from the
/// home, whose `gh pr create` opens the pull request, the end of the session once the task is done (the pick of what is
/// left with the return of the lease, `lease pick --return`; the return alone without a branch to land on), and for a
/// lease with `notes` the command that finds them after it; those of a worktree carry `flags`, the global options of the
/// command line
pub fn lease_next(path: &str, home: &LeaseHome, lease_id: &str, pull_request: bool, notes: bool, flags: &GlobalFlags) -> Vec<String> {
  let mut next = Vec::new();
  if home.branch.is_some() && !home.checkout.is_empty() {
    let lease = in_worktree(CLI_NAME, path, flags);
    next.push(format!("{lease} lease pick"));
    if pull_request {
      next.push(format!("{} push <branch>", in_worktree(CLI_NAME, &home.checkout, flags)));
    }
    next.push(format!("{lease} lease pick --return"));
  } else {
    next.push(format!("brd lease return --lease-id {lease_id}"));
  }
  if notes {
    next.push(format!("brd lease notes --lease-id {lease_id}"));
  }
  next
}

/// The checkout and the branch the commits of the lease of this worktree land on (`brd lease pick`): `no_lease` outside
/// a leased slot, `no_home_branch` when its get's source had a detached HEAD, `resolve_in_progress` while the resolve
/// session of a pick is open in it (one `show-ref`): a pick that lands now would leave that session stale
pub fn lease_home(context: &LeaseContext) -> Result<(String, String), CliError> {
  let top_level = &context.dirs.top_level;
  let slot = ready_slot_at(Path::new(&context.dirs.git_common_dir), top_level).map_err(lease_error)?.ok_or_else(|| {
    CliError::new(
      ErrorCode::NoLease,
      format!("{top_level} is no leased worktree of the pool: run brd lease pick in your lease"),
    )
  })?;
  if ref_exists(&context.git, top_level, &session_ref(&slot.name)) {
    let lease = in_worktree(CLI_NAME, top_level, &context.flags);
    return Err(CliError::new(
      ErrorCode::ResolveInProgress,
      format!("A resolve session is open in {top_level}: finish it with `{lease} update --continue` and then `{lease} lease pick`, or close it with `{lease} update --abort`"),
    ));
  }
  let home = slot.lease.as_ref().map_or(
    LeaseHome {
      checkout: String::new(),
      branch: None,
    },
    Lease::home,
  );
  match home.branch {
    Some(branch) if !home.checkout.is_empty() => Ok((home.checkout, branch)),
    _ => {
      // a lease of a lease has no home only while the other one has work of its own, which must land first
      let from = ready_slot_at(Path::new(&context.dirs.git_common_dir), &home.checkout).map_err(lease_error)?;
      if let Some(LeaseHome { checkout, branch: Some(branch) }) = from.and_then(|slot| slot.lease).map(|lease| lease.home()) {
        return Err(CliError::new(
          ErrorCode::NoHomeBranch,
          format!(
            "The lease was cut from the lease {}, whose commits had not landed on {branch}. Land those with `{} lease pick`, then these with `{} pick --from {} --follow`",
            home.checkout,
            in_worktree(CLI_NAME, &home.checkout, &context.flags),
            in_worktree(CLI_NAME, &checkout, &context.flags),
            shell_word(&context.dirs.top_level)
          ),
        ));
      }
      // the pick runs in the source, which the lease may not know
      let (source, bd) = if home.checkout.is_empty() {
        ("its source", format!("{CLI_NAME}{}", context.flags))
      } else {
        (home.checkout.as_str(), in_worktree(CLI_NAME, &home.checkout, &context.flags))
      };
      Err(CliError::new(
        ErrorCode::NoHomeBranch,
        format!(
          "The lease was cut from a detached HEAD of {source}: there is no branch its commits land on. Check out the branch there and pick them with `{bd} pick --from {} --follow`",
          shell_word(&context.dirs.top_level)
        ),
      ))
    }
  }
}

/// A command of `bd` in the worktree at `top_level`: refused as `lease_reclaimed` in a slot whose lease a get or
/// `brd lease reclaim` took from its dead holder, unless of the session that holds it now
/// (`lease_pool::lease::reclaimed_refusal`): a resumed session of the old holder must not work there. `mutates`: the
/// command writes (a read passes but while a get takes the lease over); `lease_id`: the lease it names
/// (`brd lease return --lease-id`), which passes when it is the current one. No git: the state, and a process scan only
/// in such a slot
pub fn refuse_reclaimed(git_common_dir: &Path, top_level: &str, mutates: bool, lease_id: Option<&str>) -> Result<(), CliError> {
  match reclaimed_refusal(git_common_dir, top_level, mutates, lease_id).map_err(lease_error)? {
    Some(refusal) => Err(refusal_error(&refusal)),
    None => Ok(()),
  }
}

/// Before a command that writes in the worktree `top_level`: the session of this `brd` becomes the holder of the lease
/// of the slot when its holder is gone and `brd` runs in the slot (`rebind_holder`). A failure is a warning, and the
/// command goes on
pub fn rebind_holder_of_command(git_common_dir: &Path, top_level: &str, environment: &Environment) {
  rebind_before_write(git_common_dir, top_level, &environment.cwd, environment.lock_timeout);
}

/// The lease of a session at `top_level`, a worktree of the pool; none elsewhere and for a host slot of `bd-host`, which
/// is no session's lease
fn session_lease_at(git_common_dir: &Path, top_level: &str) -> Result<Option<Lease>, CliError> {
  let lease = ready_slot_at(git_common_dir, top_level).map_err(lease_error)?.and_then(|slot| slot.lease);
  Ok(lease.filter(|lease| !lease.holder.starts_with(HOST_HOLDER_PREFIX)))
}

/// `brd update` in the worktree at `top_level`: refused in a lease of the pool (`lease_follows_home`), which follows the
/// branch it was cut from, not the baseline: an update onto the baseline would move it past that branch, and its pick
/// would refuse it (`source_on_newer_baseline`). With a home branch, `next_steps` is `brd lease follow`, the update of
/// the lease onto that branch without landing. A host slot of `bd-host` is no session's lease; the commands it names
/// carry the global options of the command line (`RepoContext::bd`)
pub fn refuse_update_in_lease(context: &RepoContext) -> Result<(), CliError> {
  let top_level = context.repository.as_str();
  let Some(home) = session_lease_at(&context.git_common_dir, top_level)?.map(|lease| lease.home()) else {
    return Ok(());
  };
  let Some(branch) = home.branch.as_deref() else {
    return Err(CliError::new(
      ErrorCode::LeaseFollowsHome,
      format!(
        "{top_level} is a lease cut from a detached HEAD of {checkout}: there is no branch it follows, and the baseline is not one. Ask the user",
        checkout = home.checkout,
      ),
    ));
  };
  let follow = format!("{} lease follow", context.bd);
  Err(
    CliError::new(
      ErrorCode::LeaseFollowsHome,
      format!(
        "{top_level} is a lease: it follows {branch} of {checkout}, not the baseline. `{follow}` moves it onto the tip of {branch} without \
         landing anything (a conflict opens a resolve session here), `{lease} lease pick` lands its commits on {branch} and moves it onto the \
         tip; {branch} itself is updated in {checkout} by its owner: ask the user",
        checkout = home.checkout,
        lease = context.bd,
      ),
    )
    .with_next_step(follow, false),
  )
}

/// `brd reword`, `fold`, `squash` and `drop` in the worktree at `top_level`: in a lease of the pool, the full ref of the
/// branch its commits land on (`refs/heads/master`, `RegroupOptions::lease_home`, `CommitsAhead::read_for`). The rewrite
/// then reads only the commits that branch lacks, so a commit the pick landed there is `not_ahead_of_baseline`, and it
/// moves the detached HEAD of the lease. `None` outside a lease, for a host slot of `bd-host` and for a lease cut from a
/// detached HEAD. No git process
pub fn lease_home_ref(git_common_dir: &Path, top_level: &str) -> Result<Option<String>, CliError> {
  let lease = session_lease_at(git_common_dir, top_level)?;
  Ok(lease.and_then(|lease| lease.home().branch).map(|branch| format!("refs/heads/{branch}")))
}

/// `brd drop` in the worktree at `top_level`: in a lease of the pool, a commit that its home branch has already (a pick
/// landed it) is refused as `drop_in_home`: a drop in the lease would come back with the next pick, which moves the lease
/// onto the tip of that branch. The drop runs in the shared checkout, then `brd lease pick` moves the lease past it
/// (`next_steps`). Commits only the lease has drop there as anywhere. One `rev-parse` and one `merge-base --is-ancestor`
/// per named commit, only in a lease; a host slot of `bd-host` is no session's lease. Its next steps carry the global
/// options of the command line (`RepoContext::bd_in`)
pub fn refuse_drop_of_home_commits(context: &RepoContext, commits: &[String]) -> Result<(), CliError> {
  let (git, top_level) = (&context.git, context.repository.as_str());
  let Some(lease) = session_lease_at(&context.git_common_dir, top_level)? else {
    return Ok(());
  };
  let home = lease.home();
  let Some(branch) = home.branch.as_deref() else {
    return Ok(());
  };
  let branch_ref = format!("refs/heads/{branch}");
  let mut landed = Vec::new();
  for commit in commits {
    // an id that names no commit is the core's refusal, as everywhere
    let Some(full) = resolve_commit(git, top_level, commit)? else {
      continue;
    };
    if ref_exists(git, top_level, &branch_ref) && is_ancestor(git, top_level, &full, &branch_ref)? {
      landed.push(commit.clone());
    }
  }
  if landed.is_empty() {
    return Ok(());
  }
  let named = landed.iter().map(|commit| shell_word(commit)).collect::<Vec<_>>().join(" ");
  let checkout = context.bd_in(&home.checkout);
  Err(CliError {
    commits: landed.clone(),
    ..CliError::new(
      ErrorCode::DropInHome,
      format!(
        "{} on {branch} of {}: the pick landed it there, and a drop in the lease would come back with the next pick. Drop it in the shared checkout, then move the lease onto the new tip",
        if landed.len() == 1 { "The commit is" } else { "The commits are" },
        home.checkout,
      ),
    )
  }
  .with_next_step(format!("{checkout} drop {named}"), false)
  .with_next_step(format!("{} lease pick", context.bd), false))
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct IdleLeaseOutput {
  pub path: String,
  pub holder: String,
  pub lease_id: String,
  pub idle: IdleOutput,
}

fn idle_output(idle: &[IdleLease]) -> Vec<IdleLeaseOutput> {
  idle
    .iter()
    .map(|lease| IdleLeaseOutput {
      path: lease.path.clone(),
      holder: lease.holder.clone(),
      lease_id: lease.lease_id.clone(),
      idle: IdleOutput::of(lease.check.as_ref()),
    })
    .collect()
}

/// A lease whose holder process is gone
#[derive(Debug, Serialize, JsonSchema)]
pub struct IdleOutput {
  /// `idle`: no check found work in it yet, a get takes it over once its work landed and it was quiet for an hour;
  /// `idle_with_work`: a check found work its home branch lacks (`commits`, `paths`, `operation`), which no get touches
  /// but quiet local changes that it preserves (`quiet_at`, `not_preserved`): tell the user; `busy`: processes of another session work in the slot (`processes`), so the session of the lease
  /// lives as another process: never return the lease or take its slot, the work fields stay as a check found them
  pub state: IdleStateOutput,
  /// Unix seconds of the check that found the work
  #[serde(skip_serializing_if = "Option::is_none")]
  pub checked_at: Option<u64>,
  /// The commits no proof found on the home branch, newest first
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub commits: Vec<GivenUpOutput>,
  /// The local changes
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub paths: Vec<String>,
  /// How many local changes `paths` leaves out
  #[serde(default, skip_serializing_if = "bd_core::sync_command::is_zero")]
  pub paths_omitted: u32,
  /// A git operation in progress (`rebase`, `merge`, `cherry-pick`, `revert`, `bisect`) or an open resolve session
  #[serde(skip_serializing_if = "Option::is_none")]
  pub operation: Option<String>,
  /// The processes of a `busy` lease that work in its slot, its Bazel servers left out
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub processes: Vec<ProcessOutput>,
  /// Unix seconds when the local changes, its only work, are quiet (`branchdeck.leaseIdleChangesAfter`): a get or a
  /// reclaim after it preserves them as patches in the notes of the lease and takes the slot
  #[serde(skip_serializing_if = "Option::is_none")]
  pub quiet_at: Option<u64>,
  /// Why the quiet local changes stay in the slot as they are: an unmerged entry, a gitlink or a nested repository, a
  /// path with a filter, an entry of the index that git does not check, a lease without notes, a patch past
  /// `branchdeck.leasePreserveMax`
  #[serde(skip_serializing_if = "Option::is_none")]
  pub not_preserved: Option<String>,
  /// Why the last preserve of the quiet local changes failed (an edit meanwhile, a process in the slot): the next one
  /// waits for `quiet_at`
  #[serde(skip_serializing_if = "Option::is_none")]
  pub preserve_error: Option<String>,
}

/// The local changes of an idle lease, preserved as patches in its notes before its slot was discarded
#[derive(Debug, Serialize, JsonSchema)]
pub struct PreservedOutput {
  /// The directory of the patches: `changes.patch` (`git apply` on `base` gives the files of the slot), and
  /// `staged.patch` where the index held another version (`git apply --cached` on `base`)
  pub dir: String,
  /// The commit both patches apply to; omitted for a dry run
  #[serde(skip_serializing_if = "Option::is_none")]
  pub base: Option<String>,
  /// How many local changes
  pub paths: u32,
  /// The bytes of the patches; omitted for a dry run
  #[serde(skip_serializing_if = "Option::is_none")]
  pub bytes: Option<u64>,
  /// `staged.patch` is there
  #[serde(default, skip_serializing_if = "std::ops::Not::not")]
  pub staged: bool,
  /// Unix seconds after which a trim deletes the notes (`branchdeck.leaseNotesKeep` at the preserve); omitted: never
  #[serde(skip_serializing_if = "Option::is_none")]
  pub expires_at: Option<u64>,
}

impl PreservedOutput {
  pub fn of(preserved: &Preserved) -> Self {
    Self {
      dir: preserved.dir.clone(),
      base: (!preserved.base.is_empty()).then(|| preserved.base.clone()),
      paths: u32::try_from(preserved.paths).unwrap_or(u32::MAX),
      bytes: (preserved.bytes > 0 || !preserved.base.is_empty()).then_some(preserved.bytes),
      staged: preserved.staged,
      expires_at: preserved.expires_at,
    }
  }
}

#[derive(Debug, Clone, Copy, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum IdleStateOutput {
  Idle,
  IdleWithWork,
  Busy,
}

impl IdleOutput {
  pub fn of(check: Option<&IdleCheck>) -> Self {
    match check {
      None => Self {
        state: IdleStateOutput::Idle,
        checked_at: None,
        commits: Vec::new(),
        paths: Vec::new(),
        paths_omitted: 0,
        operation: None,
        processes: Vec::new(),
        quiet_at: None,
        not_preserved: None,
        preserve_error: None,
      },
      Some(check) => Self {
        state: IdleStateOutput::IdleWithWork,
        checked_at: Some(check.at),
        commits: check
          .commits
          .iter()
          .map(|commit| GivenUpOutput {
            commit: commit.id.clone(),
            subject: commit.subject.clone(),
          })
          .collect(),
        paths: cut(&check.paths),
        paths_omitted: omitted_with(&check.paths, check.paths_omitted),
        operation: check.operation.clone(),
        processes: Vec::new(),
        quiet_at: check.quiet_at,
        not_preserved: check.not_preserved.clone(),
        preserve_error: check.preserve_error.clone(),
      },
    }
  }

  /// The idle lease as the status found it: `busy` with its processes and the work a check found
  pub fn of_status(status: &IdleStatus) -> Self {
    match status {
      IdleStatus::Idle => Self::of(None),
      IdleStatus::WithWork(check) => Self::of(Some(check)),
      IdleStatus::Busy { processes, check } => Self {
        state: IdleStateOutput::Busy,
        processes: processes_output(processes),
        ..Self::of(check.as_ref())
      },
    }
  }
}

/// The idle lease a get took over
#[derive(Debug, Serialize, JsonSchema)]
pub struct TookOverOutput {
  pub lease_id: String,
  pub holder: String,
  /// Unix seconds of its get
  pub leased_at: u64,
  /// The branch its get created: it stays, with its commits
  #[serde(skip_serializing_if = "Option::is_none")]
  pub branch: Option<String>,
  /// Its commits beyond the commit it was leased at, each with the proof that its home branch has it, newest first
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub landed: Vec<LandedCommitOutput>,
  /// Its quiet local changes, its only work, preserved in its notes before the get discarded them
  #[serde(skip_serializing_if = "Option::is_none")]
  pub preserved: Option<PreservedOutput>,
  /// The runs of brd-host that it left without their end, which the takeover cancelled on their hosts
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub cancelled_runs: Vec<CancelledRunOutput>,
  /// The runs of brd-host that it left without their end, which the takeover could not cancel
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub uncancelled_runs: Vec<UncancelledRunOutput>,
}

/// A run of `brd-host` that a lease left without its end, which the end of the lease cancelled on its host
#[derive(Debug, Serialize, JsonSchema)]
pub struct CancelledRunOutput {
  pub run: String,
  /// The alias of its host
  pub host: String,
  /// What the agent of the host said: it has the cancel request, the run ended already, or it knows no such run
  pub answer: String,
}

/// A run of `brd-host` that a lease left without its end, which the end of the lease could not cancel: its record stays,
/// and the next end of a lease of the slot tries again
#[derive(Debug, Serialize, JsonSchema)]
pub struct UncancelledRunOutput {
  pub run: String,
  /// The alias of its host
  pub host: String,
  /// A refusal code of brd-host, such as `timed_out` or `unreachable`; `no_brd_host` when brd found no `brd-host`
  /// beside itself, `brd_host_failed` when `brd-host` gave no answer, `records_unreadable` when a run record of the
  /// worktree cannot be read (its `host` empty, and its `run` too when the whole directory cannot be read)
  pub code: String,
  /// What went wrong, and the command that cancels the run
  pub message: String,
}

pub(crate) fn cancelled_runs_output(runs: &HostRuns) -> Vec<CancelledRunOutput> {
  runs
    .cancelled
    .iter()
    .map(|run| CancelledRunOutput {
      run: run.run.clone(),
      host: run.host.clone(),
      answer: run.answer.clone(),
    })
    .collect()
}

pub(crate) fn uncancelled_runs_output(runs: &HostRuns) -> Vec<UncancelledRunOutput> {
  runs
    .not_cancelled
    .iter()
    .map(|run| UncancelledRunOutput {
      run: run.run.clone(),
      host: run.host.clone(),
      code: run.code.clone(),
      message: run.message.clone(),
    })
    .collect()
}

/// The record of a slot whose lease was taken from its dead holder
#[derive(Debug, Serialize, JsonSchema)]
pub struct ReclaimedOutput {
  pub lease_id: String,
  pub holder: String,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub branch: Option<String>,
  /// Unix seconds
  pub at: u64,
  /// The lease of the get that took it over; omitted for `brd lease reclaim`
  #[serde(skip_serializing_if = "Option::is_none")]
  pub by_lease_id: Option<String>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub by_holder: Option<String>,
  /// The local changes of the lease, preserved in its notes before its slot was discarded
  #[serde(skip_serializing_if = "Option::is_none")]
  pub preserved: Option<PreservedOutput>,
}

impl ReclaimedOutput {
  fn of(reclaimed: &Reclaimed) -> Self {
    Self {
      lease_id: reclaimed.lease_id.clone(),
      holder: reclaimed.holder.clone(),
      branch: reclaimed.branch.clone(),
      at: reclaimed.at,
      by_lease_id: reclaimed.by_lease_id.clone(),
      by_holder: reclaimed.by_holder.clone(),
      preserved: reclaimed.preserved.as_ref().map(PreservedOutput::of),
    }
  }
}

#[derive(Debug, Clone, Copy, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CreatedByOutput {
  Clone,
  Checkout,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct SkippedOutput {
  pub slot: String,
  pub path: String,
  /// `dirty`: local changes, the slot stays free and later gets try it last; `busy`: processes work in it;
  /// `idle_with_work`: an idle lease (its holder gone) with work its home branch lacks, left to the user
  pub reason: SkippedReason,
  /// The idle lease of an `idle_with_work` slot and its work
  #[serde(skip_serializing_if = "Option::is_none")]
  pub idle: Option<IdleLeaseOutput>,
  /// The local changes of a `dirty` slot
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub paths: Vec<String>,
  /// How many local changes `paths` leaves out
  #[serde(default, skip_serializing_if = "bd_core::sync_command::is_zero")]
  pub paths_omitted: u32,
  /// The processes of a `busy` slot
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub processes: Vec<ProcessOutput>,
}

#[derive(Debug, Clone, Copy, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SkippedReason {
  Dirty,
  Busy,
  IdleWithWork,
}

pub(crate) fn processes_output(processes: &[BusyProcess]) -> Vec<ProcessOutput> {
  processes
    .iter()
    .map(|process| ProcessOutput {
      pid: process.pid,
      command: process.name.clone(),
      argv: process.command.clone(),
      kind: match (&process.bazel_workspace, &process.slot_rule) {
        (Some(_), _) => ProcessKind::BazelServer,
        (None, Some(SlotRule::Server(_))) => ProcessKind::SlotServer,
        (None, Some(SlotRule::Ignored(_))) => ProcessKind::Ignored,
        (None, None) if process.holder => ProcessKind::Holder,
        (None, None) => ProcessKind::Other,
      },
      workspace: process.bazel_workspace.clone(),
      rule: process.slot_rule.as_ref().map(|(SlotRule::Server(rule) | SlotRule::Ignored(rule))| rule.clone()),
      stop_error: process.stop_error.clone(),
    })
    .collect()
}

fn stopped_output(servers: &[StoppedServer]) -> Vec<StoppedServerOutput> {
  servers
    .iter()
    .map(|server| StoppedServerOutput {
      pid: server.pid,
      workspace: server.workspace.clone(),
      output_base: server.output_base.clone(),
      rule: server.rule.clone(),
      argv: server.command.clone(),
    })
    .collect()
}

/// `brd lease get`, each step on stderr as it starts, with the time since the get began: the JSON goes to stdout at the
/// end, and whoever waits for a get of minutes (a clone, the wait for another get that adds a slot) sees where it is and
/// what took the time
pub fn lease_get(context: &LeaseContext, environment: &Environment, args: &LeaseGetArgs) -> Result<LeaseGetOutput, CliError> {
  let started = Instant::now();
  lease_get_reporting(context, environment, args, &|step| {
    let _ = writeln!(std::io::stderr().lock(), "{}", progress_line(started.elapsed(), &step));
  })
}

/// The stderr line of a step that started `at` after the get began: `brd lease get: [1 min 5 s] cloning …`
pub fn progress_line(at: Duration, step: &GetStep) -> String {
  format!("brd lease get: [{}] {step}", elapsed_text(at))
}

/// `42 s`, `3 min 12 s`: whole seconds, as the wait for a lock names its holder's time
fn elapsed_text(elapsed: Duration) -> String {
  let seconds = elapsed.as_secs();
  if seconds >= 60 {
    format!("{} min {} s", seconds / 60, seconds % 60)
  } else {
    format!("{seconds} s")
  }
}

/// `brd lease get`, each step told to `progress` as it starts; the output names each step with when it started
pub fn lease_get_reporting(context: &LeaseContext, environment: &Environment, args: &LeaseGetArgs, progress: &dyn Fn(GetStep)) -> Result<LeaseGetOutput, CliError> {
  let started = Instant::now();
  let steps = RefCell::new(Vec::new());
  let timed = |step: GetStep| {
    steps.borrow_mut().push(GetStepOutput {
      step: step.to_string(),
      at_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
    });
    progress(step);
  };
  let min_free = match &args.min_free {
    Some(size) => Some(parse_size(size).map_err(|error| CliError::new(ErrorCode::InvalidArguments, format!("--min-free: {error}")))?),
    None => None,
  };
  let params = LeaseGetParams {
    source: &context.dirs,
    home: environment.home.as_deref(),
    holder: args.holder.clone(),
    branch: args.branch.clone(),
    at: args.at.as_deref(),
    min_free,
    server_timeout: context.server_stop_timeout,
    bazel: None,
    host_cancel: &context.host_cancel,
    lock_timeout: context.lock_timeout,
    progress: Some(&timed),
    space: None,
    cached_build: Some(&pool_disk::cached_build_bytes),
    queue: context.queue,
    proof_deadline: context.proof_deadline,
  };
  let got = lease_get_core(&context.git, &params).map_err(lease_error)?;
  let mut output = lease_get_output(context, &got)?;
  output.steps = steps.take();
  Ok(output)
}

/// The output of the get `got` in the repository of `context`
pub(crate) fn lease_get_output(context: &LeaseContext, got: &LeaseGot) -> Result<LeaseGetOutput, CliError> {
  let lease = got
    .slot
    .lease
    .as_ref()
    .ok_or_else(|| CliError::new(ErrorCode::GitError, "The get returned a slot without its lease"))?;
  Ok(LeaseGetOutput {
    schema: SchemaVersion,
    repository: context.dirs.top_level.clone(),
    pool: got.pool_dir.to_string_lossy().into_owned(),
    path: got.slot.path.clone(),
    lease_id: lease.id.clone(),
    holder: lease.holder.clone(),
    slot: got.slot.name.clone(),
    source_head: lease.source_head.clone(),
    branch: lease.branch.clone(),
    home: LeaseHomeOutput::new(&lease.home(), None, Vec::new()),
    next: lease_next(
      &got.slot.path,
      &lease.home(),
      &lease.id,
      got.agent_landing == AgentLanding::PullRequest,
      got.notes.is_some(),
      &context.flags,
    ),
    notes: got.notes.as_ref().map(|notes| notes.dir.to_string_lossy().into_owned()),
    leased_at: lease.leased_at,
    reused: lease.reused,
    created_by: got.created_by.as_ref().map(|created_by| match created_by {
      CreatedBy::Clone => CreatedByOutput::Clone,
      CreatedBy::Checkout => CreatedByOutput::Checkout,
    }),
    cloned_from: got.cloned_from.clone(),
    seeded: lease.seeded.clone(),
    skipped: got
      .skipped
      .iter()
      .map(|skipped| {
        let (reason, (paths, paths_omitted), processes) = match &skipped.reason {
          SkipReason::Dirty { paths, omitted } => (SkippedReason::Dirty, (paths.as_slice(), *omitted), Vec::new()),
          SkipReason::Busy { processes } => (SkippedReason::Busy, (&[][..], 0), processes_output(processes)),
          SkipReason::IdleWithWork { .. } => (SkippedReason::IdleWithWork, (&[][..], 0), Vec::new()),
        };
        SkippedOutput {
          slot: skipped.name.clone(),
          path: skipped.path.clone(),
          reason,
          idle: match &skipped.reason {
            SkipReason::IdleWithWork { holder, lease_id, check } => Some(IdleLeaseOutput {
              path: skipped.path.clone(),
              holder: holder.clone(),
              lease_id: lease_id.clone(),
              idle: IdleOutput::of(Some(&**check)),
            }),
            SkipReason::Dirty { .. } | SkipReason::Busy { .. } => None,
          },
          paths: cut(paths),
          paths_omitted: omitted_with(paths, paths_omitted),
          processes,
        }
      })
      .collect(),
    stopped_servers: stopped_output(&got.stopped_servers),
    free_bytes: got.free_bytes,
    took_over: got.took_over.as_ref().map(|took_over| TookOverOutput {
      lease_id: took_over.lease.id.clone(),
      holder: took_over.lease.holder.clone(),
      leased_at: took_over.lease.leased_at,
      branch: took_over.lease.branch.clone(),
      landed: landed_output(&took_over.landed),
      preserved: took_over.preserved.as_ref().map(PreservedOutput::of),
      cancelled_runs: cancelled_runs_output(&took_over.host_runs),
      uncancelled_runs: uncancelled_runs_output(&took_over.host_runs),
    }),
    idle_leases: idle_output(&got.idle),
    processes_checked: got.process_scan,
    waited_for_clone_ms: got.waited_for_clone.map(|waited| u64::try_from(waited.as_millis()).unwrap_or(u64::MAX)),
    removed_unfinished: got
      .removed_unfinished
      .iter()
      .map(|removed| RemovedUnfinishedOutput {
        path: removed.path.clone(),
        dir: removed.dir.clone(),
        errors: removed.errors.clone(),
      })
      .collect(),
    reclaimed: reclaimed_output(&got.reclaimed),
    trimmed: got.trimmed.as_ref().map(crate::trim_command::TrimmedOutput::of),
    shrunk: got.shrunk.as_ref().map(crate::trim_command::ShrunkOutput::of),
    evicted: got.evicted.as_ref().map(crate::trim_command::TrimmedOutput::of),
    steps: Vec::new(),
  })
}

/// `brd lease return`
#[derive(Debug, Serialize, JsonSchema)]
pub struct LeaseReturnOutput {
  pub schema: SchemaVersion,
  /// The returned worktree, its top level: free now, at the commit it was at
  pub repository: String,
  pub slot: String,
  pub lease_id: String,
  pub holder: String,
  /// The local changes --confirm-preserved discarded
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub discarded: Vec<String>,
  /// How many discarded changes `discarded` leaves out
  #[serde(default, skip_serializing_if = "bd_core::sync_command::is_zero")]
  pub discarded_omitted: u32,
  /// The unlanded commits --confirm-preserved gave up, newest first (at most 20); the reflog of the slot's HEAD keeps
  /// them until git expires it
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub given_up: Vec<GivenUpOutput>,
  /// The commits that no branch, tag or remote branch holds and that `landed_branch` was proven to have, newest first:
  /// each with its proof
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub landed: Vec<LandedCommitOutput>,
  /// Which check found the work landed: `reachability` (a branch, tag or remote branch holds every commit) or
  /// `content` (`landed_branch` has every other commit by a proof, `landed`); omitted for a return that joined another
  /// before it checked anything
  #[serde(skip_serializing_if = "Option::is_none")]
  pub landed_check: Option<LandedCheckOutput>,
  /// Another return of the same lease (a retry after a timeout) returned it: this one waited for it, or was overtaken
  /// by it, and changed nothing
  #[serde(default, skip_serializing_if = "std::ops::Not::not")]
  pub joined: bool,
  /// The Bazel servers of the worktree that exited when the return asked them (SIGTERM; `bazel shutdown` on Windows);
  /// their output bases stay on disk
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub stopped_servers: Vec<StoppedServerOutput>,
  /// The commands of your own session that `--stop-own` ended (`kind: holder` of `slot_busy`): each process of their
  /// trees that was in the worktree
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub stopped_processes: Vec<StoppedProcessOutput>,
  /// The pids of git's background maintenance in the worktree (a repack after a commit), which keeps no worktree busy
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub maintenance: Vec<u32>,
  /// `branchdeck.leaseMaintenance` is true (for a repository whose `maintenance.auto` is false, so no commit or fetch
  /// starts git's maintenance): the return started `git maintenance run --auto --detach` in the common dir once the
  /// worktree was free
  #[serde(default, skip_serializing_if = "std::ops::Not::not")]
  pub maintenance_started: bool,
  /// A lock of git's maintenance older than a day that the return found (`objects/maintenance.lock`, left by a run that
  /// was killed): it keeps every later run from doing anything. None while a younger run goes on, which starts no other
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub maintenance_lock: Option<MaintenanceLockOutput>,
  /// What the trash kept: paths a clean rule moved there that could not be deleted once the worktree was free
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub trash_left: Vec<String>,
  /// The pid of the process that deletes the trash after the return, at the lowest priority (`brd sweep-trash`): the
  /// `freed_bytes` of `cleaned` then count only what the return deleted in the worktree itself; omitted when the
  /// return deleted the trash before it answered
  #[serde(skip_serializing_if = "Option::is_none")]
  pub trash_sweeper: Option<u32>,
  /// The branch of the source that `content` checked
  #[serde(skip_serializing_if = "Option::is_none")]
  pub landed_branch: Option<String>,
  /// The seeded paths removed
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub removed: Vec<String>,
  /// What each clean rule of `.branchdeck.toml` did: a `delete` moves its paths into the trash before the slot is freed,
  /// and they are deleted, and counted, after
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub cleaned: Vec<CleanedOutput>,
  /// Why the rules could not be read; the return succeeded anyway
  #[serde(skip_serializing_if = "Option::is_none")]
  pub clean_error: Option<String>,
  /// Why `[slot]` of `.branchdeck.toml` in the main worktree declared no server and no ignored process: it does not
  /// parse; the return went on as without the table
  #[serde(skip_serializing_if = "Option::is_none")]
  pub config_warning: Option<String>,
  /// The branch HEAD was on; HEAD is detached now, the branch stays
  #[serde(skip_serializing_if = "Option::is_none")]
  pub detached_branch: Option<String>,
  /// The notes of the lease, which stay (`brd lease notes`): the link `notes.local` left the worktree, whose next lease
  /// starts with notes of its own
  #[serde(skip_serializing_if = "Option::is_none")]
  pub notes: Option<String>,
  /// The runs of brd-host of the worktree without their end, which the return cancelled on their hosts before it
  /// changed the worktree: no client follows them after the return
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub cancelled_runs: Vec<CancelledRunOutput>,
  /// The runs of brd-host of the worktree without their end, which the return could not cancel, each with the command
  /// that cancels it; the return went on
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub uncancelled_runs: Vec<UncancelledRunOutput>,
  /// Whether the processes were checked; false where brd can't see them (Windows) and for a `joined` return that
  /// checked nothing
  pub processes_checked: bool,
}

#[derive(Debug, Clone, Copy, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LandedCheckOutput {
  Reachability,
  Content,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct CleanedOutput {
  /// `cargo <dir>` or `delete <path>`
  pub rule: String,
  /// The bytes on disk it freed (`brd lease clean --dry-run`: would free); blocks an APFS clone shares with another
  /// checkout count too, though they are freed only with the last file that holds them
  pub freed_bytes: u64,
  pub ms: u64,
  /// Why the rule was skipped (a path out of the checkout, `.git`, a tracked file, a symlink) or failed partway
  #[serde(skip_serializing_if = "Option::is_none")]
  pub error: Option<String>,
}

pub(crate) fn cleaned_output(cleaned: &[Cleaned]) -> Vec<CleanedOutput> {
  cleaned
    .iter()
    .map(|cleaned| CleanedOutput {
      rule: cleaned.rule.clone(),
      freed_bytes: cleaned.freed_bytes,
      ms: u64::try_from(cleaned.elapsed.as_millis()).unwrap_or(u64::MAX),
      error: cleaned.error.clone(),
    })
    .collect()
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct MaintenanceLockOutput {
  pub path: String,
  pub age_s: u64,
  /// `removed`: no process owned it, and the maintenance started. `kept`: a process may own it, or it could not be
  /// removed. `unchecked`: the processes can't be told here, so remove it once no git maintenance runs
  pub state: &'static str,
}

impl MaintenanceLockOutput {
  fn of(lock: &MaintenanceLock) -> Self {
    Self {
      path: lock.path.clone(),
      age_s: lock.age.as_secs(),
      state: match lock.state {
        MaintenanceLockState::Removed => "removed",
        MaintenanceLockState::Kept => "kept",
        MaintenanceLockState::Unchecked => "unchecked",
      },
    }
  }
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct StoppedServerOutput {
  pub pid: u32,
  /// Its `--workspace_directory`: the worktree or a directory in it; of a server that `[slot] servers` declares, its
  /// working directory
  pub workspace: String,
  /// Its `--output_base`
  #[serde(skip_serializing_if = "Option::is_none")]
  pub output_base: Option<String>,
  /// The rule of `[slot] servers` of `.branchdeck.toml` that declares it: its program and first arguments; none for a
  /// Bazel server
  #[serde(skip_serializing_if = "Option::is_none")]
  pub rule: Option<String>,
  /// The arguments of a declared server as one line, at most 200 characters
  #[serde(skip_serializing_if = "Option::is_none")]
  pub argv: Option<String>,
}

/// A command of your own session that `brd lease return --stop-own` ended
#[derive(Debug, Serialize, JsonSchema)]
pub struct StoppedProcessOutput {
  pub pid: u32,
  /// The command name, as `ps -o comm` shows it
  pub command: String,
  /// The arguments as one line, at most 200 characters
  pub argv: String,
}

/// A commit of a lease that the home branch has
#[derive(Debug, Serialize, JsonSchema)]
pub struct LandedCommitOutput {
  pub commit: String,
  pub subject: String,
  pub proof: LandedProofOutput,
  /// With `note`: the virtual copy of the commit that landed (its mapping note of a sync, `v-commit-v1`)
  #[serde(skip_serializing_if = "Option::is_none")]
  pub virtual_commit: Option<String>,
}

/// How the home branch proves that it has a commit of the lease
#[derive(Debug, Clone, Copy, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LandedProofOutput {
  /// A pick onto it would not pick the commit: its dry run, or the pick of `brd lease pick --return` that landed it
  Picked,
  /// A commit of the branch has its patch id
  PatchId,
  /// A commit of the branch of its identity (author, author time, subject without the prefix) is its cherry-pick
  Replayed,
  /// A commit of the branch of its identity changes the same lines
  ChangedLines,
  /// A commit of the branch of its identity has every line it changes with its fixups: the twin of `brd update`, a
  /// conflict resolution or an autosquash
  Twin,
  /// A commit of the branch of its identity has every line it adds with its fixups, and the lines it removes and the
  /// twin does not were gone from the twin's parent already: the resolution of a removal of lines that another commit had
  /// rewritten
  TwinRemovedBefore,
  /// A commit of the branch of the same author and subject at another author time (made anew, a rebase that reset the
  /// author) passes the twin check
  SubjectTwin,
  /// A `fixup!` commit whose newest target subject on the branch after the lease source head holds its changed lines
  FoldedFixup,
  /// Its virtual copy landed on the branch
  Note,
}

pub(crate) fn landed_output(landed: &[LandedCommit]) -> Vec<LandedCommitOutput> {
  landed
    .iter()
    .map(|commit| LandedCommitOutput {
      commit: commit.id.clone(),
      subject: commit.subject.clone(),
      proof: match commit.proof {
        Proof::Picked => LandedProofOutput::Picked,
        Proof::PatchId => LandedProofOutput::PatchId,
        Proof::Replayed => LandedProofOutput::Replayed,
        Proof::ChangedLines => LandedProofOutput::ChangedLines,
        Proof::Twin => LandedProofOutput::Twin,
        Proof::TwinRemovedBefore => LandedProofOutput::TwinRemovedBefore,
        Proof::SubjectTwin => LandedProofOutput::SubjectTwin,
        Proof::FoldedFixup { .. } => LandedProofOutput::FoldedFixup,
        Proof::Note { .. } => LandedProofOutput::Note,
      },
      virtual_commit: match &commit.proof {
        Proof::Note { virtual_commit } => Some(virtual_commit.clone()),
        _ => None,
      },
    })
    .collect()
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct GivenUpOutput {
  pub commit: String,
  pub subject: String,
}

/// `context` is of the worktree to return: --workspace, else -C, else the current directory
pub fn lease_return(context: &LeaseContext, args: &LeaseReturnArgs) -> Result<LeaseReturnOutput, CliError> {
  lease_return_after_pick(context, args, &[])
}

/// `lease_return` of the lease of `brd lease pick --return`, right after its pick: `picked` are the commits of the
/// pick's range, which it landed on the home branch or found there, so the return proves them landed by it
/// (`landed_work`) and checks only the commits outside it
pub fn lease_return_after_pick(context: &LeaseContext, args: &LeaseReturnArgs, picked: &[String]) -> Result<LeaseReturnOutput, CliError> {
  let of_holder = match &args.holder {
    Some(holder) => Some(lease_of_holder(context, holder)?),
    None => None,
  };
  let params = LeaseReturnParams {
    workspace: &context.dirs,
    lease_id: of_holder.as_deref().or(args.lease_id.as_deref()),
    find_by_lease_id: args.workspace.is_none(),
    confirm_preserved: args.confirm_preserved,
    stop_own: args.stop_own,
    clean: if args.no_clean { None } else { Some(args.overrides.overrides()?) },
    server_timeout: context.server_stop_timeout,
    bazel: None,
    host_cancel: &context.host_cancel,
    lock_timeout: context.lock_timeout,
    cargo_lock_wait: RETURN_CARGO_LOCK_WAIT,
    picked,
    trash_sweeper: &context.trash_sweeper,
  };
  let returned = lease_return_core(&context.git, &params).map_err(lease_error)?;
  let lease = returned
    .slot
    .lease
    .as_ref()
    .ok_or_else(|| CliError::new(ErrorCode::GitError, "The return named a slot without its lease"))?;
  Ok(LeaseReturnOutput {
    schema: SchemaVersion,
    repository: returned.slot.path.clone(),
    slot: returned.slot.name.clone(),
    lease_id: lease.id.clone(),
    holder: lease.holder.clone(),
    discarded: cut(&returned.discarded),
    discarded_omitted: omitted(&returned.discarded),
    given_up: returned
      .given_up
      .iter()
      .map(|commit| GivenUpOutput {
        commit: commit.id.clone(),
        subject: commit.subject.clone(),
      })
      .collect(),
    landed: landed_output(&returned.landed),
    landed_check: returned.landed_check.as_ref().map(|check| match check {
      LandedCheck::Reachability { .. } => LandedCheckOutput::Reachability,
      LandedCheck::Content { .. } => LandedCheckOutput::Content,
    }),
    joined: returned.joined,
    stopped_servers: stopped_output(&returned.stopped_servers),
    stopped_processes: returned
      .stopped_processes
      .iter()
      .map(|process| StoppedProcessOutput {
        pid: process.pid,
        command: process.name.clone(),
        argv: process.command.clone(),
      })
      .collect(),
    maintenance: returned.maintenance.clone(),
    maintenance_started: returned.maintenance_start.started,
    maintenance_lock: returned.maintenance_start.lock.as_ref().map(MaintenanceLockOutput::of),
    trash_left: returned.trash_left.clone(),
    trash_sweeper: returned.trash_sweeper,
    landed_branch: match &returned.landed_check {
      Some(LandedCheck::Content { branch }) => Some(branch.clone()),
      Some(LandedCheck::Reachability { .. }) | None => None,
    },
    removed: returned.removed.clone(),
    cleaned: cleaned_output(&returned.cleaned),
    clean_error: returned.clean_error.clone(),
    config_warning: returned.config_warning.clone(),
    detached_branch: returned.detached_branch.clone(),
    notes: returned.notes.as_ref().map(|notes| notes.dir.to_string_lossy().into_owned()),
    cancelled_runs: cancelled_runs_output(&returned.host_runs),
    uncancelled_runs: uncancelled_runs_output(&returned.host_runs),
    processes_checked: returned.process_scan,
  })
}

/// The id of the one lease of `holder` in the pool, from the state alone: none is `no_lease`, several are
/// `invalid_arguments` with the return of each by its id in `next_steps`, as `brd lease notes --holder` names them all
fn lease_of_holder(context: &LeaseContext, holder: &str) -> Result<String, CliError> {
  let (slots, _) = lease_status_core(Path::new(&context.dirs.git_common_dir), StatusScan::None).map_err(lease_error)?;
  let leases: Vec<(&str, &str)> = slots
    .iter()
    .filter_map(|status| status.slot.lease.as_ref().map(|lease| (lease, status.slot.path.as_str())))
    .filter(|(lease, _)| lease.holder == holder)
    .map(|(lease, path)| (lease.id.as_str(), path))
    .collect();
  match leases.as_slice() {
    [] => Err(CliError::new(
      ErrorCode::NoLease,
      format!("No lease of the pool is held by {holder}: `brd lease status` lists them"),
    )),
    [(id, _)] => Ok((*id).to_string()),
    several => {
      let named = several.iter().map(|(id, path)| format!("{id} ({path})")).collect::<Vec<_>>().join(", ");
      let mut error = CliError::new(
        ErrorCode::InvalidArguments,
        format!(
          "{holder} holds {} leases: {named}. Return each that is done by its id: `brd lease return --lease-id <id>`",
          several.len()
        ),
      );
      for (id, _) in several {
        error.push_next_step(NextStep::new(format!("brd lease return --lease-id {id}"), false));
      }
      Err(error)
    }
  }
}

/// `brd lease status`
#[derive(Debug, Serialize, JsonSchema)]
pub struct LeaseStatusOutput {
  pub schema: SchemaVersion,
  pub repository: String,
  /// The directory new slots are added in; omitted without a home directory and `branchdeck.leasePool`
  #[serde(skip_serializing_if = "Option::is_none")]
  pub pool: Option<String>,
  /// In the order they joined the pool
  pub slots: Vec<SlotOutput>,
  /// The free bytes of the volume of the pool; omitted where brd can't tell it (Windows, no pool directory)
  #[serde(skip_serializing_if = "Option::is_none")]
  pub free_bytes: Option<u64>,
  /// What the trash of the returns and the cleans holds, in bytes: what a run killed before its delete left behind; the
  /// next return or clean deletes it
  #[serde(default, skip_serializing_if = "is_zero_bytes")]
  pub trash_bytes: u64,
  /// With --processes: whether the processes were checked; false where brd can't see them (Windows)
  #[serde(skip_serializing_if = "Option::is_none")]
  pub processes_checked: Option<bool>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct SlotOutput {
  /// The worktree id; empty while a new slot is being added
  pub slot: String,
  pub path: String,
  /// `free`, `preparing` (a get moves it), `ready` (leased), `templating` (a get clones it into a new slot),
  /// `returning` (its return runs), `cleaning` (`brd lease clean` cleans it), `abandoned` (the get, the return or the
  /// clean died while it ran: the next get takes it as free), or `unfinished` (its add never finished: no get takes it,
  /// the next get that adds a slot removes it)
  pub state: SlotState,
  /// A get found local changes in the free slot: later gets try it last
  #[serde(default, skip_serializing_if = "std::ops::Not::not")]
  pub dirty: bool,
  /// The directory is gone: the next get drops a free one from the pool
  #[serde(default, skip_serializing_if = "std::ops::Not::not")]
  pub missing: bool,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub lease: Option<LeaseOutput>,
  /// The lease a get or `brd lease reclaim` took from its dead holder, its work landed: a command of another session in
  /// the slot is refused (`lease_reclaimed`) until the next get of the free slot
  #[serde(skip_serializing_if = "Option::is_none")]
  pub reclaimed: Option<ReclaimedOutput>,
  /// With --processes: the processes in the slot, without the session of bd, git's maintenance and `caffeinate`
  #[serde(skip_serializing_if = "Option::is_none")]
  pub processes: Option<Vec<ProcessOutput>>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct LeaseOutput {
  pub lease_id: String,
  pub holder: String,
  /// Unix seconds
  pub leased_at: u64,
  pub source_head: String,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub branch: Option<String>,
  /// The process of the get
  pub pid: u32,
  pub reused: bool,
  /// The process the lease was got for: the nearest ancestor of the get that is no shell (the coding agent, the
  /// terminal); omitted for a lease of an older bd
  #[serde(skip_serializing_if = "Option::is_none")]
  pub holder_pid: Option<u32>,
  /// Whether `holder_pid` still runs, with the start time the get recorded. A gone holder alone does not free the
  /// lease: a get takes it over only once its work landed (`idle`)
  #[serde(skip_serializing_if = "Option::is_none")]
  pub holder_alive: Option<bool>,
  /// A `ready` lease whose holder process is gone, no host slot: `idle`, `idle_with_work` with what a check found, or
  /// `busy` with the processes of another session in its slot
  #[serde(skip_serializing_if = "Option::is_none")]
  pub idle: Option<IdleOutput>,
  /// The idle lease a `preparing` get takes over, while it checks its work
  #[serde(skip_serializing_if = "Option::is_none")]
  pub taking_over: Option<TakingOverOutput>,
  /// The directory of the notes of the lease, which `notes.local` of the slot links to (`brd lease notes`); omitted for a
  /// lease without them (a host slot, a lease of an older brd)
  #[serde(skip_serializing_if = "Option::is_none")]
  pub notes: Option<String>,
  /// When a clean last pruned the stale build output of the slot by the cargo rules of the lease, unix seconds: the
  /// shrink of a get passes over the slot within the smallest `age` of those rules
  #[serde(skip_serializing_if = "Option::is_none")]
  pub pruned_at: Option<u64>,
}

/// `brd lease status --brief`: a slot of `brd lease status` cut down to what names it and its lease
#[derive(Debug, Serialize, JsonSchema)]
pub struct LeaseStatusBrief {
  pub schema: SchemaVersion,
  pub repository: String,
  /// In the order they joined the pool; with --holder only the slots of its leases
  pub slots: Vec<BriefSlot>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct BriefSlot {
  /// As in `brd lease status`
  pub slot: String,
  /// As in `brd lease status`
  pub state: SlotState,
  pub path: String,
  /// The holder of the lease; omitted for a slot without one
  #[serde(skip_serializing_if = "Option::is_none")]
  pub holder: Option<String>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub branch: Option<String>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub lease_id: Option<String>,
  /// As in `brd lease status`
  #[serde(skip_serializing_if = "Option::is_none")]
  pub holder_alive: Option<bool>,
}

/// `brd lease status --brief`: `brd lease status` with one flat object per slot. It measures nothing: a script asks it
/// every few seconds, and the walk of a trash of 430 000 files took 2.5 s of the processor each time
pub fn lease_status_brief(context: &LeaseContext, args: &LeaseStatusArgs) -> Result<LeaseStatusBrief, CliError> {
  let (slots, _) = slots_of(context, args)?;
  Ok(LeaseStatusBrief {
    schema: SchemaVersion,
    repository: context.dirs.top_level.clone(),
    slots: slots
      .into_iter()
      .map(|status| {
        let lease = status.slot.lease;
        BriefSlot {
          slot: status.slot.name,
          state: status.state,
          path: status.slot.path,
          holder_alive: lease.as_ref().and_then(Lease::holder_alive),
          holder: lease.as_ref().map(|lease| lease.holder.clone()),
          branch: lease.as_ref().and_then(|lease| lease.branch.clone()),
          lease_id: lease.map(|lease| lease.id),
        }
      })
      .collect(),
  })
}

/// The slots that a status names, by the state alone, and whether their processes were checked
fn slots_of(context: &LeaseContext, args: &LeaseStatusArgs) -> Result<(Vec<SlotStatus>, bool), CliError> {
  let scan = if args.processes { StatusScan::All } else { StatusScan::Idle };
  let (mut slots, process_scan) = lease_status_core(Path::new(&context.dirs.git_common_dir), scan).map_err(lease_error)?;
  if let Some(holder) = &args.holder {
    slots.retain(|status| status.slot.lease.as_ref().is_some_and(|lease| &lease.holder == holder));
  }
  Ok((slots, process_scan))
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct TakingOverOutput {
  pub lease_id: String,
  pub holder: String,
}

pub fn lease_status(context: &LeaseContext, environment: &Environment, args: &LeaseStatusArgs) -> Result<LeaseStatusOutput, CliError> {
  let git_common_dir = Path::new(&context.dirs.git_common_dir);
  // the status reads the state only: a pool directory that can't be told is left out, never an error
  let pool = lease_config(&context.git, &context.dirs.top_level)
    .ok()
    .and_then(|config| pool_dir(&config, &context.dirs.top_level, Path::new(&canonical_path(git_common_dir)), environment.home.as_deref()).ok());
  let (slots, process_scan) = slots_of(context, args)?;
  let trash_bytes = Pool::new(Path::new(&canonical_path(git_common_dir))).trash_bytes();
  let notes_roots = Pool::new(Path::new(&canonical_path(git_common_dir))).notes_roots(pool.as_deref(), environment.home.as_deref());
  Ok(LeaseStatusOutput {
    schema: SchemaVersion,
    repository: context.dirs.top_level.clone(),
    free_bytes: pool.as_deref().and_then(available_bytes),
    trash_bytes,
    pool: pool.map(|pool| pool.to_string_lossy().into_owned()),
    slots: slots
      .iter()
      .map(|status| SlotOutput {
        slot: status.slot.name.clone(),
        path: status.slot.path.clone(),
        state: status.state,
        dirty: status.slot.dirty,
        missing: status.missing,
        lease: status.slot.lease.as_ref().map(|lease| LeaseOutput {
          lease_id: lease.id.clone(),
          holder: lease.holder.clone(),
          leased_at: lease.leased_at,
          source_head: lease.source_head.clone(),
          branch: lease.branch.clone(),
          pid: lease.pid,
          reused: lease.reused,
          holder_pid: lease.holder_pid,
          holder_alive: lease.holder_alive(),
          idle: status.idle.as_ref().map(IdleOutput::of_status),
          taking_over: lease.taking_over.as_ref().map(|old| TakingOverOutput {
            lease_id: old.id.clone(),
            holder: old.holder.clone(),
          }),
          notes: notes_roots.find(&lease.id).map(|notes| notes.dir.to_string_lossy().into_owned()),
          pruned_at: lease.pruned_at,
        }),
        reclaimed: status.slot.reclaimed.as_ref().map(ReclaimedOutput::of),
        processes: status.processes.as_deref().map(processes_output),
      })
      .collect(),
    processes_checked: args.processes.then_some(process_scan),
  })
}

/// `brd lease adopt`
#[derive(Debug, Serialize, JsonSchema)]
pub struct LeaseAdoptOutput {
  pub schema: SchemaVersion,
  pub repository: String,
  /// The worktrees added as free slots
  pub adopted: Vec<AdoptedOutput>,
  /// The worktrees refused, each with the code of its refusal; any refused one makes the exit code 4
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub refused: Vec<RefusedOutput>,
  /// Whether the processes were checked; false where brd can't see them (Windows)
  pub processes_checked: bool,
}

impl LeaseAdoptOutput {
  /// 4 when a directory was refused, else 0
  pub const fn exit_code(&self) -> i32 {
    if self.refused.is_empty() { 0 } else { ErrorCode::DirtyWorktree.exit_code() }
  }
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct AdoptedOutput {
  pub slot: String,
  pub path: String,
  /// With --move: where the worktree was
  #[serde(skip_serializing_if = "Option::is_none")]
  pub moved_from: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct RefusedOutput {
  pub path: String,
  /// `not_a_slot`, `slot_in_pool`, `slot_busy`, `dirty_worktree`; with --move `other_volume` or `git_error` (the move
  /// failed)
  pub code: ErrorCode,
  pub message: String,
  /// The local changes of `dirty_worktree`
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub paths: Vec<String>,
}

pub fn lease_adopt(context: &LeaseContext, environment: &Environment, args: &LeaseAdoptArgs) -> Result<LeaseAdoptOutput, CliError> {
  let dirs: Vec<PathBuf> = args.dirs.iter().map(|dir| environment.cwd.join(dir)).collect();
  let git_common_dir = Path::new(&context.dirs.git_common_dir);
  let pool = if args.move_into_pool {
    let config = lease_config(&context.git, &context.dirs.top_level)?;
    Some(pool_dir(&config, &context.dirs.top_level, Path::new(&canonical_path(git_common_dir)), environment.home.as_deref()).map_err(lease_error)?)
  } else {
    None
  };
  let params = LeaseAdoptParams {
    repository: &context.dirs.top_level,
    git_common_dir,
    dirs: &dirs,
    move_into: pool.as_deref(),
    lock_timeout: context.lock_timeout,
  };
  let (outcomes, process_scan) = lease_adopt_core(&context.git, &params).map_err(lease_error)?;
  let mut output = LeaseAdoptOutput {
    schema: SchemaVersion,
    repository: context.dirs.top_level.clone(),
    adopted: Vec::new(),
    refused: Vec::new(),
    processes_checked: process_scan,
  };
  for outcome in outcomes {
    match outcome {
      Adopted::Added { slot, moved_from } => output.adopted.push(AdoptedOutput {
        slot: slot.name,
        path: slot.path,
        moved_from,
      }),
      Adopted::Refused { path, refusal } => {
        let error = refusal_error(&refusal);
        output.refused.push(RefusedOutput {
          path,
          code: error.code,
          message: error.message,
          paths: error.paths,
        });
      }
    }
  }
  Ok(output)
}

/// `brd lease reclaim --idle`
#[derive(Debug, Serialize, JsonSchema)]
pub struct LeaseReclaimOutput {
  pub schema: SchemaVersion,
  pub repository: String,
  /// With --dry-run: nothing was written, `reclaimed` is what a reclaim would return
  pub dry_run: bool,
  /// The idle leases returned, their work landed on their home branch and their quiet local changes preserved in their
  /// notes (`preserved`): their slots are free
  pub reclaimed: Vec<ReclaimedLeaseOutput>,
  /// The idle leases left alone, with the work their home branch lacks (`idle_with_work`): the user decides; their
  /// holder may resume, or `brd lease return --lease-id <id> --confirm-preserved` gives the work up once the user said
  /// it is kept elsewhere
  pub kept: Vec<IdleLeaseOutput>,
  /// The leases not checked or not returned now: `not_quiet` (its get or the last move of its HEAD is younger than an
  /// hour), `busy` (`processes`), `changed` (a get or a session acted on it meanwhile), `failed` (`error`),
  /// `holder_unknown` (no holder process recorded, so whether its session runs can't be told: the user returns it)
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub skipped: Vec<SkippedIdleOutput>,
  /// Whether the processes were checked; false where brd can't see them (Windows)
  pub processes_checked: bool,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct ReclaimedLeaseOutput {
  pub path: String,
  pub holder: String,
  pub lease_id: String,
  /// The branch its get created: it stays
  #[serde(skip_serializing_if = "Option::is_none")]
  pub branch: Option<String>,
  /// Its commits beyond the commit it was leased at, each with its proof, newest first
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub landed: Vec<LandedCommitOutput>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub stopped_servers: Vec<StoppedServerOutput>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub cleaned: Vec<CleanedOutput>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub trash_left: Vec<String>,
  /// Its quiet local changes, its only work, preserved in its notes before the reclaim discarded them; with --dry-run
  /// where they would be, without `base` and `bytes`
  #[serde(skip_serializing_if = "Option::is_none")]
  pub preserved: Option<PreservedOutput>,
  /// The runs of brd-host that it left without their end, which the reclaim cancelled on their hosts
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub cancelled_runs: Vec<CancelledRunOutput>,
  /// The runs of brd-host that it left without their end, which the reclaim could not cancel
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub uncancelled_runs: Vec<UncancelledRunOutput>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct SkippedIdleOutput {
  pub path: String,
  pub holder: String,
  pub lease_id: String,
  pub reason: SkippedIdleReason,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub processes: Vec<ProcessOutput>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub error: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SkippedIdleReason {
  NotQuiet,
  Busy,
  Changed,
  HolderUnknown,
  Failed,
}

/// The idle leases a reclaim returned, as `brd lease reclaim` and a get below the minimum free space print them
fn reclaimed_output(reclaimed: &[ReclaimedLease]) -> Vec<ReclaimedLeaseOutput> {
  reclaimed
    .iter()
    .map(|reclaimed| ReclaimedLeaseOutput {
      path: reclaimed.path.clone(),
      holder: reclaimed.lease.holder.clone(),
      lease_id: reclaimed.lease.id.clone(),
      branch: reclaimed.lease.branch.clone(),
      landed: landed_output(&reclaimed.landed),
      stopped_servers: stopped_output(&reclaimed.stopped_servers),
      cleaned: cleaned_output(&reclaimed.cleaned),
      trash_left: reclaimed.trash_left.clone(),
      preserved: reclaimed.preserved.as_ref().map(PreservedOutput::of),
      cancelled_runs: cancelled_runs_output(&reclaimed.host_runs),
      uncancelled_runs: uncancelled_runs_output(&reclaimed.host_runs),
    })
    .collect()
}

/// `context` is of a checkout of the repository: its config and its clean rules
pub fn lease_reclaim(context: &LeaseContext, args: &LeaseReclaimArgs) -> Result<LeaseReclaimOutput, CliError> {
  let params = LeaseReclaimParams {
    git_common_dir: Path::new(&context.dirs.git_common_dir),
    apply: !args.dry_run,
    clean: args.overrides.overrides()?,
    reuse_checks: false,
    volume: None,
    full_checks: None,
    server_timeout: context.server_stop_timeout,
    bazel: None,
    host_cancel: &context.host_cancel,
    lock_timeout: context.lock_timeout,
  };
  let reclaimed = lease_reclaim_core(&context.git, &params).map_err(lease_error)?;
  Ok(LeaseReclaimOutput {
    schema: SchemaVersion,
    repository: context.dirs.top_level.clone(),
    dry_run: args.dry_run,
    reclaimed: reclaimed_output(&reclaimed.reclaimed),
    kept: reclaimed
      .kept
      .iter()
      .map(|kept| IdleLeaseOutput {
        path: kept.path.clone(),
        holder: kept.lease.holder.clone(),
        lease_id: kept.lease.id.clone(),
        idle: IdleOutput::of(Some(&kept.check)),
      })
      .collect(),
    skipped: reclaimed
      .skipped
      .iter()
      .map(|skipped| {
        let (reason, processes, error) = match &skipped.reason {
          IdleSkip::NotQuiet => (SkippedIdleReason::NotQuiet, Vec::new(), None),
          IdleSkip::Busy { processes } => (SkippedIdleReason::Busy, processes_output(processes), None),
          IdleSkip::Changed => (SkippedIdleReason::Changed, Vec::new(), None),
          IdleSkip::HolderUnknown => (SkippedIdleReason::HolderUnknown, Vec::new(), None),
          IdleSkip::Failed { error } => (SkippedIdleReason::Failed, Vec::new(), Some(error.clone())),
        };
        SkippedIdleOutput {
          path: skipped.path.clone(),
          holder: skipped.lease.holder.clone(),
          lease_id: skipped.lease.id.clone(),
          reason,
          processes,
          error,
        }
      })
      .collect(),
    processes_checked: reclaimed.process_scan,
  })
}

/// `brd lease clean`
#[derive(Debug, Serialize, JsonSchema)]
pub struct LeaseCleanOutput {
  pub schema: SchemaVersion,
  /// The checkout whose `.branchdeck.toml` holds the rules
  pub repository: String,
  /// With --dry-run: nothing was deleted, `freed_bytes` is what the rules would free
  pub dry_run: bool,
  pub targets: Vec<CleanTargetOutput>,
  /// The sum of `freed_bytes` of every rule of every target
  pub freed_bytes: u64,
  /// How much more the volume of the checkout has free after the clean (`statfs` before and after): what the deletes
  /// freed in truth, without the blocks APFS clones still share; omitted for a dry run and where brd can't tell
  #[serde(skip_serializing_if = "Option::is_none")]
  pub volume_freed_bytes: Option<u64>,
  /// Whether the processes were checked; false where brd can't see them (Windows)
  pub processes_checked: bool,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct CleanTargetOutput {
  pub path: String,
  /// Why it was not cleaned: a lease, a process in it
  #[serde(skip_serializing_if = "Option::is_none")]
  pub skipped: Option<String>,
  /// The holder of the lease of a leased slot: only the cargo rules of its lease ran, and the lease stays
  #[serde(skip_serializing_if = "Option::is_none")]
  pub leased_by: Option<String>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub cleaned: Vec<CleanedOutput>,
  /// What the trash kept: paths a rule moved there that could not be deleted
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub trash_left: Vec<String>,
}

/// `context` is of the checkout whose rules apply; a file that does not parse is `invalid_arguments`
pub fn lease_clean(context: &LeaseContext, environment: &Environment, args: &LeaseCleanArgs) -> Result<LeaseCleanOutput, CliError> {
  let dirs: Vec<PathBuf> = args.dirs.iter().map(|dir| environment.cwd.join(dir)).collect();
  let overrides = args.overrides.overrides()?;
  let volume = Path::new(&context.dirs.top_level);
  let before = available_bytes(volume);
  let cleaned = if args.host {
    let params = HostSlotsParams {
      repository: &context.dirs,
      home: environment.home.as_deref(),
      lock_timeout: context.lock_timeout,
      server_timeout: context.server_stop_timeout,
    };
    clean_host_slots(&context.git, &params, !args.dry_run, overrides)
  } else {
    let params = LeaseCleanParams {
      repository: &context.dirs,
      free: args.free,
      leased: args.leased,
      dirs: &dirs,
      apply: !args.dry_run,
      overrides,
      lock_timeout: context.lock_timeout,
    };
    lease_clean_core(&context.git, &params)
  };
  let (targets, process_scan) = cleaned.map_err(|error| CliError::new(ErrorCode::InvalidArguments, format!("{error:#}")))?;
  let volume_freed_bytes = match (before, available_bytes(volume)) {
    (Some(before), Some(after)) if !args.dry_run => Some(after.saturating_sub(before)),
    _ => None,
  };
  let targets: Vec<CleanTargetOutput> = targets
    .iter()
    .map(|target| CleanTargetOutput {
      path: target.path.clone(),
      skipped: target.skipped.clone(),
      leased_by: target.leased_by.clone(),
      cleaned: cleaned_output(&target.cleaned),
      trash_left: target.trash_left.clone(),
    })
    .collect();
  Ok(LeaseCleanOutput {
    schema: SchemaVersion,
    repository: context.dirs.top_level.clone(),
    dry_run: args.dry_run,
    freed_bytes: targets.iter().flat_map(|target| &target.cleaned).map(|cleaned| cleaned.freed_bytes).sum(),
    volume_freed_bytes,
    targets,
    processes_checked: process_scan,
  })
}

/// The error of a failed lease command: a refusal of the pool by its code, a held pool lock as `locked`, else
/// `git_error`
#[expect(clippy::needless_pass_by_value, reason = "used as `map_err(lease_error)`")]
pub(crate) fn lease_error(error: anyhow::Error) -> CliError {
  if let Some(refusal) = error.downcast_ref::<LeaseRefusal>() {
    let mut cli_error = refusal_error(refusal);
    cli_error.message = format!("{error:#}");
    return cli_error;
  }
  if let Some(refusal) = error.downcast_ref::<HostSlotRefusal>() {
    let code = match refusal {
      HostSlotRefusal::UnknownSlot(_) | HostSlotRefusal::NotLent { .. } | HostSlotRefusal::NoSlot(_) => ErrorCode::NoLease,
      HostSlotRefusal::Busy { .. } | HostSlotRefusal::GitUpgrading(_) => ErrorCode::SlotBusy,
      HostSlotRefusal::InvalidConfig { .. } | HostSlotRefusal::ProcessGone(_) => ErrorCode::InvalidArguments,
      HostSlotRefusal::OldGit(_) => ErrorCode::GitNotFound,
    };
    return CliError::new(code, format!("{error:#}"));
  }
  if error.downcast_ref::<RepositoryLocked>().is_some() {
    return CliError::new(ErrorCode::Locked, format!("{error:#}"));
  }
  CliError::new(ErrorCode::GitError, format!("{error:#}"))
}

pub(crate) fn refusal_error(refusal: &LeaseRefusal) -> CliError {
  let code = match refusal {
    LeaseRefusal::NoLease(_) | LeaseRefusal::NoLeaseOfId(_) | LeaseRefusal::Preparing { .. } => ErrorCode::NoLease,
    LeaseRefusal::LeaseMismatch { .. } => ErrorCode::LeaseMismatch,
    LeaseRefusal::SlotBusy { .. } | LeaseRefusal::ServersRunning { .. } | LeaseRefusal::Returning { .. } => ErrorCode::SlotBusy,
    LeaseRefusal::UnlandedCommits { .. } => ErrorCode::UnlandedCommits,
    LeaseRefusal::DirtyWorktree { .. } | LeaseRefusal::DirtyCandidate { .. } => ErrorCode::DirtyWorktree,
    LeaseRefusal::ResolveInProgress { .. } => ErrorCode::ResolveInProgress,
    LeaseRefusal::BranchExists(_) => ErrorCode::BranchExists,
    LeaseRefusal::InvalidBranch(_)
    | LeaseRefusal::UnknownAt(_)
    | LeaseRefusal::InvalidSize { .. }
    | LeaseRefusal::ReservedHolder(_)
    | LeaseRefusal::InvalidNotesHolder(_)
    | LeaseRefusal::NotesOfAnother { .. } => ErrorCode::InvalidArguments,
    LeaseRefusal::LowDiskSpace { .. } => ErrorCode::LowDiskSpace,
    LeaseRefusal::NotASlot { .. } => ErrorCode::NotASlot,
    LeaseRefusal::InPool(_) => ErrorCode::SlotInPool,
    LeaseRefusal::NoCommits(_) => ErrorCode::NoBaseline,
    LeaseRefusal::OtherVolume { .. } => ErrorCode::OtherVolume,
    LeaseRefusal::CannotMove { .. } | LeaseRefusal::FetchFailed { .. } => ErrorCode::GitError,
    LeaseRefusal::HostSlot { .. } => ErrorCode::HostSlot,
    LeaseRefusal::LeaseReclaimed { .. } => ErrorCode::LeaseReclaimed,
  };
  let mut error = CliError::new(code, refusal.to_string());
  match refusal {
    LeaseRefusal::UnlandedCommits { commits, .. } => error.commits = commits.iter().map(|commit| commit.id.clone()).collect(),
    LeaseRefusal::DirtyWorktree { paths, .. } | LeaseRefusal::DirtyCandidate { paths, .. } => {
      error.paths = cut(paths);
      if paths.len() > error.paths.len() {
        let _ = write!(error.message, "; `paths` lists the first {} of {}: `git status` lists all", error.paths.len(), paths.len());
      }
    }
    LeaseRefusal::HostSlot { path, .. } => error.paths = vec![path.clone()],
    LeaseRefusal::LeaseReclaimed { reclaimed, .. } if !reclaimed.source.is_empty() => {
      error = error.with_next_step(
        format!("brd lease get --holder {} -C {}", shell_word(&reclaimed.holder), shell_word(&reclaimed.source)),
        false,
      );
    }
    LeaseRefusal::SlotBusy { processes, .. } | LeaseRefusal::ServersRunning { processes, .. } => {
      error.extra = Some(Box::new(ErrorExtra {
        processes: processes_output(processes),
        ..ErrorExtra::default()
      }));
      // only commands of the session that returns, beside the servers the return stops and the processes `[slot]`
      // ignores: the return that ends them is the next step
      if let LeaseRefusal::SlotBusy { path, .. } = refusal
        && processes.iter().any(|process| process.holder)
        && processes.iter().all(|process| process.holder || process.is_server() || process.is_ignored())
      {
        error.push_next_step(NextStep::new(format!("brd lease return --workspace {} --stop-own", shell_word(path)), false));
      }
    }
    _ => {}
  }
  error
}

#[expect(clippy::trivially_copy_pass_by_ref, reason = "the signature of `skip_serializing_if`")]
const fn is_zero_bytes(bytes: &u64) -> bool {
  *bytes == 0
}

/// The first `PATH_LIMIT` paths, all of them when only one would be left out (`kept`)
fn cut(paths: &[String]) -> Vec<String> {
  paths[..kept(paths.len(), PATH_LIMIT)].to_vec()
}

/// How many paths `cut` leaves out
fn omitted(paths: &[String]) -> u32 {
  omitted_with(paths, 0)
}

/// How many paths `cut` leaves out of `paths`, which the state cut already, leaving out `before`
fn omitted_with(paths: &[String], before: usize) -> u32 {
  u32::try_from((paths.len() - kept(paths.len(), PATH_LIMIT)).saturating_add(before)).unwrap_or(u32::MAX)
}
