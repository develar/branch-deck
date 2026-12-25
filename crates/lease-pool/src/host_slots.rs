//! The host slots (openspec/specs/cli/lease/spec.md, "Host slots"; "Host slots" in docs/design/git-operations.md): the slots of
//! the pool that the agent of `brd-host` on a host keeps for the runs of other machines, in process,
//! each a plain `ready` lease of the holder `brd-host/<n>`
//! in `leases.json`, and the lend table in `$GIT_COMMON_DIR/branch-deck/host-slots.json`, which lends a slot to one run
//! for the duration of that run. A remote slot holds no state of its own: the commit comes from the client, and the
//! outputs go back to it, so a slot is free once its run ended and its processes are gone.
//!
//! The lock of the table (`host-slots.lock`) is a leaf: it is held only while the table changes, never across git, a
//! clone, a process scan or another lock of the pool. So the order of the locks, host slots before the clones lock, the
//! pool lock and the lock of the `worktree` commands, holds by itself. Every state but `idle` and `quarantined` names
//! the process that acts on the slot; once that process is gone, the state is abandoned and `reclaim` finishes the work
//! (a give-back, a clean, a shrink). Nothing here starts a git of its own: the git of a slot is
//! `git_ops::lease_slot`, the gets and the returns are those of `lease`.
//!
//! The table is also the lock of an upgrade of git (`ensure_host_git`): every git user of the host takes its turn
//! behind a recorded upgrade. A state of a slot names its process, and a host-object call that no state names is a
//! `HostUser` in `users` while it runs. A fill, a clean, a shrink and the steps of `reclaim` skip while a live process
//! upgrades, and a host-object call waits.
//!
//! A host slot is a lease, so the trim, the shrink and the eviction of a get below the minimum free space never take
//! one: below `branchdeck.leaseMinFree` the keeper relieves the idle host slots itself (`relieve_host_slots`), their
//! clean rules with keep 0, then their Bazel output bases, used longest ago first.
//!
//! A slot can be pinned to the checkout of a lease of a client (`Pin`, `LendRequest::pin`, `[host] pin = true` of the
//! repository): the first run of the checkout that asks for a pin takes an idle slot and pins it, and each later one
//! waits for that slot alone, so one series keeps one warm tree. A pin is a preference, not a reserve: a run of another
//! checkout that finds no idle unpinned slot takes the idle pinned slot whose pin was used longest ago, unless a queued
//! run of the pin waits for it, and the pin goes (`SlotChoice::Yielded`). A pin lives while its slot is lent and for
//! [`PIN_TTL`] (6 hours) after its last run gave it back, or until its client unpins it at the end of its lease
//! (`unpin`). A slot of a live pin is hot: the idle clean never touches it, and a
//! relief takes it only below half of `branchdeck.leaseMinFree`. A fill keeps one unpinned slot beside the pins, up to
//! `branchdeck.hostSlotsMax`, while the volume keeps room for it (`fill`).

use crate::free_space::{SpaceOf, available_bytes};
use crate::get_queue::QueueTiming;
use crate::host_cancel::HostCancel;
use crate::host_git::{FoundGit, GitPlan, min_version, plan_of, run_brew};
use crate::host_marks;
use crate::host_refs::delete_run_ref;
use crate::lease::{
  BusyProcess, CleanTarget, GetStep, LeaseGetParams, LeaseRefusal, LeaseReturnParams, LeaseReturned, LeaseState, PROOF_DEADLINE, Pool, ReliefRound, Relieved, ServerStop,
  canonical_path, get_host_slot, move_reused_slot, relieve_core, return_host_slot, slot_servers, stop_servers,
};
use crate::lease_clean::{
  CleanMode, CleanOverrides, Cleaned, ParsedRule, RETURN_CARGO_LOCK_WAIT, TrackedPaths, Trash, apply_clean_rules, apply_tracked_rules, parse_age, read_clean_rules,
  tracked_by_rules,
};
use crate::output_bases::OutputBase;
use crate::shrink::{CachedBuild, DEEP};
use crate::slot_config::SlotConfig;
use crate::state_file::StateFile;
use crate::trash_sweep::TrashSweeper;
use crate::trim::{Machine, RemovedBase, TrimParams, Trimmed, remove_all, trash_bases, trim_core};
use anyhow::{Result, bail};
use git_executor::git_command_executor::GitCommandExecutor;
use git_ops::deferred_maintenance::{MaintenanceStart, start_deferred_maintenance};
use git_ops::lease_slot::{LeaseConfig, LfsFiles, SlotDaemon, SlotMove, checkout_slot, discard_slot_changes, lease_config, linked_worktree, move_clean_slot, slot_changes};
use git_ops::revs::RepositoryDirs;
use git_ops::worktree_snapshot::{CommitText, read_head_commit, worktree_commit, write_tree_patch};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use sync_utils::fs_retry;
use sync_utils::paths::display_path;
use sync_utils::process_scan::{ProcessInfo, ProcessScan, is_running, kill, process_started, terminate};
use sync_utils::size::parse_size;
use sync_utils::span::in_current_span;
use tracing::{debug, warn};

/// The prefix of the holders of the host slots: `brd-host/1`, `brd-host/2`, …
pub const HOST_HOLDER_PREFIX: &str = "brd-host/";
const STATE_FILE: &str = "host-slots.json";
const LOCK_FILE: &str = "host-slots.lock";
/// The host slots of a repository without `branchdeck.hostSlots`
pub const DEFAULT_HOST_SLOTS: u32 = 4;
/// How long a pin lives after its last run gave its slot back (`Pin::is_live`): the idle clean of a slot comes after the
/// same 6 hours, so a pin of a lease that its client never unpinned holds no slot past a night
pub const PIN_TTL: Duration = Duration::from_hours(6);
/// The bytes that a fill keeps free beside `branchdeck.leaseMinFree` for each slot it adds past `branchdeck.hostSlots`,
/// without `branchdeck.hostSlotReserve`: about one slot of a large repository, so a new slot never eats the minimum
const SLOT_RESERVE: u64 = 60 << 30;
/// Without `branchdeck.hostSlotMaxSize`, an idle slot is cleaned after this many runs …
const CLEAN_AFTER_RUNS: u32 = 50;
/// … or this long after its last clean
const CLEAN_AFTER: Duration = Duration::from_hours(7 * 24);
/// Without `branchdeck.hostSlotIdleClean`, how long a host slot waits idle after its last run before the keeper applies
/// its clean rules (`clean_idle_slots`): the runs of one session in a row find their caches warm, a night does not
const IDLE_CLEAN_AFTER: Duration = Duration::from_hours(6);
/// How long a give-back waits for the processes of the run to exit on SIGTERM, before SIGKILL
const STOP_WAIT: Duration = Duration::from_secs(10);
/// How long it waits for them after SIGKILL
const KILL_WAIT: Duration = Duration::from_secs(2);
/// How exactly the system tells the start of a process (`ProcessInfo::started_at`): to the microsecond on macOS, to the
/// second on Linux. A process counts as the run's only when it started that much after the millisecond of the lend
/// (`since_ms`, which a process that started later in it may still be older than), so a process older than the lend is
/// never killed; a process of the run that started within it quarantines the slot until it is gone
#[cfg(target_os = "linux")]
const START_PRECISION: Duration = Duration::from_secs(1);
#[cfg(not(target_os = "linux"))]
const START_PRECISION: Duration = Duration::ZERO;

/// The lend table of one repository
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostSlots {
  #[serde(default)]
  pub slots: Vec<HostSlot>,
  /// The runs that wait for a slot, first come first
  #[serde(default)]
  pub queue: Vec<Ticket>,
  /// The count the last shrink kept: a fill adds no slot past it, so a shrink beside a running agent of the host stays;
  /// a later shrink to a larger count raises it (`set_limit` lifts it)
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub limit: Option<u32>,
  /// When the shrink set `limit`, in ms since the epoch; `None` for a limit of a build before
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub limit_at_ms: Option<u64>,
  /// The git of the host (`ensure_host_git`): an upgrade that runs, or the refusal of the last check
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub git: Option<HostGitState>,
  /// The processes of the git users that no state of a slot names (`HostUser`), once per call: Homebrew waits for each
  /// live one, and a gone one does not count
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub users: Vec<Owner>,
  /// The runs of the queue that wait for the slot of their pin, by the run: they wait for that slot alone, and the
  /// runs behind them do not wait for them
  #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
  pub pin_waits: std::collections::BTreeMap<String, u32>,
}

/// The pin of a slot to the checkout of a lease (`LendRequest::pin`)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pin {
  /// The affinity of the checkout (`checkout-<12 hex>`)
  pub affinity: String,
  /// Who asked for it, as the client names its lease: `the lease <holder>`
  pub by: String,
  /// When the first run pinned it, in Unix milliseconds
  pub since_ms: u64,
  /// When a run of the pin last took or gave back the slot, in Unix milliseconds
  pub last_ms: u64,
}

impl Pin {
  /// Whether the pin holds its slot at `now_ms`: while the slot is lent to a run (`lent`), and for [`PIN_TTL`] after
  /// the last run of the pin
  pub fn is_live(&self, lent: bool, now_ms: u64) -> bool {
    lent || now_ms.saturating_sub(self.last_ms) < u64::try_from(PIN_TTL.as_millis()).unwrap_or(u64::MAX)
  }
}

/// What `ensure_host_git` left in the table
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum HostGitState {
  /// Homebrew installs or upgrades git (`command`): while its process lives, no lend
  Upgrading { owner: Owner, command: String, since_ms: u64 },
  /// The git of the host stays below the floor: every lend refuses with this message
  Refused { message: String },
}

/// A host slot
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostSlot {
  /// 1, 2, …: its lease is of the holder `brd-host/<n>`
  pub n: u32,
  /// The id of its lease in `leases.json`; empty while its fill runs
  #[serde(default, skip_serializing_if = "String::is_empty")]
  pub lease_id: String,
  /// The top level, canonical, as the pool names the slot; empty while its fill runs
  #[serde(default, skip_serializing_if = "String::is_empty")]
  pub path: String,
  /// When it was last lent, in Unix milliseconds: the idle slot used longest ago is lent first
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub used: Option<u64>,
  /// The runs it served since its last clean
  #[serde(default)]
  pub runs_since_clean: u32,
  /// When it was last cleaned (or filled), in Unix seconds
  #[serde(default)]
  pub cleaned_at: u64,
  /// When its last run gave it back, in Unix milliseconds, until a clean (`clean_core`): a slot that waited idle
  /// `branchdeck.hostSlotIdleClean` since is cleaned by the keeper (`clean_idle_slots`), and a clean after the run leaves
  /// none to wait for
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub returned: Option<u64>,
  /// One more each time something removes files of the slot: a give-back that discards changes, a clean. What an agent
  /// made in the slot (the outputs of its prepare steps) holds only within one generation, and the table moves it before
  /// the removal, so no next run and no retry after a crash sees a stale one
  #[serde(default)]
  pub generation: u64,
  /// The affinity of the run it served last (`checkout-<12 hex>` of the client's checkout): a run of the same checkout
  /// gets it first, with the outputs of its last run
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub affinity: Option<String>,
  /// The pin of the slot to the checkout of a lease ([`Pin`]); a pin past its life counts as none, and the next lend
  /// takes it away
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub pin: Option<Pin>,
  pub state: HostState,
}

impl HostSlot {
  /// The pin of the slot that lives at `now_ms`
  pub fn live_pin(&self, now_ms: u64) -> Option<&Pin> {
    self.pin.as_ref().filter(|pin| pin.is_live(matches!(self.state, HostState::Lent(_)), now_ms))
  }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum HostState {
  /// Ready for a run
  Idle,
  /// A run has it
  Lent(Lent),
  /// Its get runs (`fill`)
  Filling(Owner),
  /// Its give-back runs: the processes of the run are stopped, then the changes discarded; `since_ms` and `run` are of
  /// the lend (no run in a record of a build before it)
  GivingBack {
    owner: Owner,
    since_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    run: Option<String>,
  },
  /// The clean rules run in it (`clean_slot`)
  Cleaning(Owner),
  /// It goes back to the pool (`shrink`)
  Shrinking(Owner),
  /// A process older than its last lend, or one that outlived SIGKILL, works in it: no run gets it until the process is
  /// gone (`reclaim`)
  Quarantined { processes: Vec<HostProcess> },
}

/// The process that acts on a slot; pid 0 is none, a state no process acts on, which `reclaim` takes up
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Owner {
  pub pid: u32,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub process_started: Option<u64>,
}

impl Owner {
  fn this() -> Self {
    let pid = std::process::id();
    Self {
      pid,
      process_started: process_started(pid),
    }
  }

  const fn nobody() -> Self {
    Self { pid: 0, process_started: None }
  }

  fn is_alive(&self) -> bool {
    self.pid != 0 && is_running(self.pid, self.process_started)
  }
}

/// The lend of a slot to a run
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lent {
  /// The id of the run
  pub run: String,
  /// The process that runs it (the supervisor of the run) and its start: the lend of a gone process is abandoned
  pub pid: u32,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub process_started: Option<u64>,
  /// When it was lent, in Unix milliseconds: a process in the slot that started later is the run's
  pub since_ms: u64,
}

/// A run that waits for a slot; the ticket of a gone process leaves the queue
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ticket {
  pub run: String,
  pub pid: u32,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub process_started: Option<u64>,
}

/// A process that keeps a slot in quarantine
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostProcess {
  pub pid: u32,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub started: Option<u64>,
  /// The command name, as `ps -o comm` shows it
  pub name: String,
  /// The arguments as one line, at most 200 characters
  pub command: String,
}

impl HostProcess {
  /// The process as a record or a line names it
  pub fn of(process: &ProcessInfo) -> Self {
    let busy = BusyProcess::of(process);
    Self {
      pid: process.pid,
      started: process.started,
      name: busy.name,
      command: busy.command,
    }
  }

  fn is_running(&self) -> bool {
    is_running(self.pid, self.started)
  }
}

/// What the table refuses
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum HostSlotRefusal {
  #[error("There is no host slot {0}")]
  UnknownSlot(u32),
  #[error("Host slot {n} is not lent to the run {run}")]
  NotLent { n: u32, run: String },
  #[error("The run {0} has no host slot")]
  NoSlot(String),
  #[error("Host slot {n} is {state}")]
  Busy { n: u32, state: String },
  #[error("{key} {value:?}: {reason}")]
  InvalidConfig { key: String, value: String, reason: String },
  /// The process of a waiting lend ended: its ticket left the queue
  #[error("The process {0} of the run ended while it waited for a host slot")]
  ProcessGone(u32),
  /// The git of the host stays below its floor (`host_git`), with the hint
  #[error("{0}")]
  OldGit(String),
  /// A live process upgrades the git of the host by this command: a fill, a clean, a shrink and the steps of `reclaim`
  /// skip until it ends
  #[error("The git of the host is upgrading (`{0}`)")]
  GitUpgrading(String),
}

/// The repository of the host slots
pub struct HostSlotsParams<'a> {
  /// The checkout of the host whose HEAD a fill leases slots at; its common dir holds the table and the pool
  pub repository: &'a RepositoryDirs,
  /// The home directory of the default pool directory
  pub home: Option<&'a Path>,
  /// The wait for the lock of the table and of the pool
  pub lock_timeout: Duration,
  /// How long a get or a return waits for the Bazel servers it asked to exit
  pub server_timeout: Duration,
}

impl HostSlotsParams<'_> {
  fn table(&self) -> StateFile {
    table_file(Path::new(&canonical_path(Path::new(&self.repository.git_common_dir))))
  }

  fn pool(&self) -> Pool {
    Pool::new(Path::new(&canonical_path(Path::new(&self.repository.git_common_dir))))
  }

  fn update<R>(&self, change: impl FnOnce(&mut HostSlots) -> Result<R>) -> Result<R> {
    self.table().update(self.lock_timeout, change)
  }
}

fn table_file(git_common_dir: &Path) -> StateFile {
  StateFile::new(git_common_dir, STATE_FILE, LOCK_FILE, "the host slots")
}

/// The lend table of the repository whose `$GIT_COMMON_DIR` is `git_common_dir`, read without the lock
pub fn read_host_slots(git_common_dir: &Path) -> Result<HostSlots> {
  table_file(Path::new(&canonical_path(git_common_dir))).read()
}

/// The host slot that `lease` is, by its holder `brd-host/<n>` or by the table, which names the lease by its id (not by
/// the path: the record of a shrink that died after the return would name a path that another session leased since).
/// The table is read without its lock, which is a leaf and never taken under the pool lock
pub(crate) fn host_slot_number(git_common_dir: &Path, lease: &crate::lease::Lease) -> Result<Option<u32>> {
  if let Some(n) = lease.holder.strip_prefix(HOST_HOLDER_PREFIX) {
    return Ok(Some(n.parse().unwrap_or(0)));
  }
  let table = read_host_slots(git_common_dir)?;
  Ok(table.slots.iter().find(|slot| !slot.lease_id.is_empty() && slot.lease_id == lease.id).map(|slot| slot.n))
}

/// Now, in Unix milliseconds
pub fn now_ms() -> u64 {
  SystemTime::now()
    .duration_since(UNIX_EPOCH)
    .map_or(0, |since| u64::try_from(since.as_millis()).unwrap_or(u64::MAX))
}

fn now_secs() -> u64 {
  SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs())
}

/// `branchdeck.hostSlots`, else `DEFAULT_HOST_SLOTS`
fn slot_count(config: &LeaseConfig) -> Result<u32> {
  config.host_slots.as_ref().map_or(Ok(DEFAULT_HOST_SLOTS), |value| {
    value.parse().map_err(|error: std::num::ParseIntError| {
      HostSlotRefusal::InvalidConfig {
        key: "branchdeck.hostSlots".to_string(),
        value: value.clone(),
        reason: error.to_string(),
      }
      .into()
    })
  })
}

/// The limit of the host slots of a repository for its runs: `branchdeck.hostSlots` (4 by default) and the limit of
/// the last shrink (`brd-host slots --local --shrink N`), of which a fill keeps at least the smaller, and more for the
/// pins up to `branchdeck.hostSlotsMax`, never past the shrink ([`fill`])
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SlotLimit {
  pub host_slots: u32,
  pub shrink: Option<u32>,
}

impl SlotLimit {
  /// The slots that a fill keeps: the smaller of the two
  pub fn effective(self) -> u32 {
    self.shrink.map_or(self.host_slots, |shrink| shrink.min(self.host_slots))
  }

  /// Why no run of the repository `repo` gets a slot, with each limit that is 0 and the command that raises it; `None`
  /// while the host keeps a slot
  pub fn no_slots(self, repo: &str) -> Option<String> {
    if self.effective() > 0 {
      return None;
    }
    let mut zero = Vec::new();
    if self.host_slots == 0 {
      zero.push(format!(
        "`branchdeck.hostSlots` is 0 (`git -C {repo} config branchdeck.hostSlots {DEFAULT_HOST_SLOTS}` on the host raises it)"
      ));
    }
    if self.shrink == Some(0) {
      zero.push(format!(
        "the last shrink kept 0 slots (`brd-host slots --local -C {repo} --shrink {DEFAULT_HOST_SLOTS}` on the host raises it)"
      ));
    }
    Some(format!(
      "the host keeps no slot for the runs of {repo}: {}; a run there would wait for a slot forever, so nothing ran",
      zero.join(", and ")
    ))
  }
}

/// The limit of the host slots of the repository of `params` for its runs, by its git config and its lend table
pub fn slot_limit(git_executor: &GitCommandExecutor, params: &HostSlotsParams<'_>) -> Result<SlotLimit> {
  let host_slots = slot_count(&lease_config(git_executor, &params.repository.top_level)?)?;
  let shrink = params.table().read::<HostSlots>()?.limit;
  Ok(SlotLimit { host_slots, shrink })
}

/// A size of the config, `None` when unset
fn config_size(key: &str, value: Option<&String>) -> Result<Option<u64>> {
  value
    .map(|value| {
      parse_size(value).map_err(|reason| {
        HostSlotRefusal::InvalidConfig {
          key: key.to_string(),
          value: value.clone(),
          reason,
        }
        .into()
      })
    })
    .transpose()
}

/// A run that asks for a slot
pub struct LendRequest<'a> {
  /// The id of the run
  pub run: &'a str,
  /// The process that runs it and waits for the slot, its own for each run (the supervisor): its ticket and its lend
  /// last as long as it
  pub pid: u32,
  pub process_started: Option<u64>,
  /// `checkout-<12 hex>` of the client's checkout
  pub affinity: Option<&'a str>,
  /// The pin that the run asks for, as its client names its lease (`the lease <holder>`): its checkout keeps one slot,
  /// and the run waits for it rather than take another ([`lend`]); `None`, or a run without an affinity, pins nothing
  pub pin: Option<&'a str>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LendAnswer {
  Lent(Lend),
  Queued(Queued),
}

/// The slot lent to a run
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lend {
  pub n: u32,
  pub path: String,
  pub lease_id: String,
  /// When it was last cleaned or filled, in Unix seconds
  pub cleaned_at: u64,
  /// The generation of the files of the slot (`HostSlot::generation`): the agent keys what its prepare steps made in
  /// the slot by it, since a give-back or a clean can delete that
  pub generation: u64,
  /// When the same affinity used it last, in Unix milliseconds: the wait line says "last used by this checkout 12 min
  /// ago"
  pub last_used_by_affinity: Option<u64>,
  /// How the lend chose the slot among the idle ones; `None` for a repeat of a lend that the run holds already, which
  /// does not know how its first lend chose. A supervisor never repeats: it takes the first `Lent` of its run
  pub choice: Option<SlotChoice>,
  /// The ticket of the run was in the queue before this call: the lend came after a wait of any cause, every slot lent
  /// or in quarantine, runs before it, no slot ready yet (a fill), or an upgrade of git
  pub waited: bool,
  /// The files of the slot were cleaned since its last run gave it back (`clean_core`: the clean after a run, the idle
  /// clean, a relief, which may also drop its output bases and stop its Bazel servers): its ignored files are of no run
  pub cleaned: bool,
  /// Why a lend of `SlotChoice::Idle` or `SlotChoice::Yielded` found no idle slot of the affinity, as the table shows
  /// it at the lend; `None` for a hit and a repeat
  pub missed: Option<SlotMiss>,
  /// The slot is pinned to the checkout of the run: by this lend, or by an earlier run of its pin
  pub pinned: bool,
  /// The pin of another lease that this lend took (`SlotChoice::Yielded`); `None` for every other choice
  pub yielded: Option<YieldedPin>,
}

/// The pin of another lease that a lend took, as no idle unpinned slot was left (`Lend::yielded`)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YieldedPin {
  /// Who asked for it, as the client names its lease
  pub by: String,
  /// The affinity of its checkout
  pub affinity: String,
  /// How long its slot was idle: from the last run of the pin to the lend
  pub idle_ms: u64,
}

/// Why a lend found no idle slot whose last lend had the affinity of the run. The table keeps only the last affinity of
/// each slot, so whether the affinity ever had a slot that another checkout took since is not known at the lend: the
/// summary tells it by the earlier lines of the affinity (`host_history::MissTotals`)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SlotMiss {
  /// No slot of the table had the affinity last: it never had one, another checkout took it since, or a fill or a
  /// shrink made the slot anew; a run without an affinity too
  NoSlot,
  /// A slot of the affinity was lent to another run of the same checkout
  Lent,
  /// A slot of the affinity was not ready for a run: in its give-back, its clean, its shrink or its fill, in
  /// quarantine, or its lease not `ready`
  Unavailable,
  /// A cause of a later build, so its line still counts
  #[serde(other)]
  Other,
}

/// How a lend chose its slot among the idle ones: the slot whose last lend had the affinity of the run, else the one
/// used longest ago. A lend after a wait in the queue chooses by the same rule (`Lend::waited`). The choice says
/// nothing of the files of the slot: a clean since keeps its affinity (`Lend::cleaned`), and so does a last run of the
/// affinity that ended before its checkout (a refusal while it waited for its pack, a cancel), whose slot keeps the
/// files of the checkout before it
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SlotChoice {
  /// The idle slot whose last lend had the affinity of this one: unless a clean came since, or that lend ended before
  /// its checkout, its ignored files are of the same checkout
  Affinity,
  /// Another idle slot, the one used longest ago: another affinity used it last, or no run did
  Idle,
  /// No idle slot without a pin was left: the idle slot whose pin of another lease was used longest ago, which no queued
  /// run of the pin waited for; the lend took the pin away
  Yielded,
  /// A choice of a later build, so its line still counts
  #[serde(other)]
  Other,
}

impl SlotMiss {
  /// Its name, as `slot.json` and the history line write it
  pub const fn name(self) -> &'static str {
    match self {
      Self::NoSlot => "no_slot",
      Self::Lent => "lent",
      Self::Unavailable => "unavailable",
      Self::Other => "other",
    }
  }
}

impl SlotChoice {
  /// Its name, as `slot.json` and the history line write it
  pub const fn name(self) -> &'static str {
    match self {
      Self::Affinity => "affinity",
      Self::Idle => "idle",
      Self::Yielded => "yielded",
      Self::Other => "other",
    }
  }
}

/// No slot for the run yet: its place, and what the slots are doing, for the line of the wait
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Queued {
  /// The runs before it in the queue
  pub ahead: usize,
  /// Every slot of the table
  pub slots: usize,
  /// The runs that have a slot: the number of the slot and the run
  pub lent: Vec<(u32, String)>,
  /// The slots in quarantine with the processes that keep them
  pub quarantined: Vec<(u32, Vec<HostProcess>)>,
  /// Homebrew installs or upgrades git, by this command: no run gets a slot meanwhile
  pub git_upgrading: Option<String>,
  /// The slot of the pin of the run that it waits for, and the run that has it; `None` for a run without a pin
  pub pinned: Option<PinnedWait>,
  /// The idle pinned slots that a run without a pin of its own could not take, and why
  pub held: Vec<HeldPin>,
}

/// An idle pinned slot that a queued run could not take (`Queued::held`)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldPin {
  pub n: u32,
  /// Who asked for the pin, as the client names its lease
  pub by: String,
  pub why: PinHold,
}

/// Why a run could not take an idle pinned slot
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PinHold {
  /// A queued run of the pin waits for it
  Awaited { run: String },
  /// It is the pin of the lease of this run, which asked for no pin (`--no-pin`): it runs in another slot
  OwnLease,
}

/// The slot of its pin that a queued run waits for (`Queued::pinned`)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinnedWait {
  pub n: u32,
  /// The run that holds the slot and the start of its lend in Unix milliseconds; `None` when it is not lent (its
  /// give-back, a clean, a quarantine)
  pub holder: Option<(String, u64)>,
}

/// Lend a slot to the run of `request`, or put it in the queue. Under the lock of the table, without git: the tickets of
/// gone processes leave the queue; a run that has a slot gets it again (a repeat is safe); the run's ticket joins the
/// queue; a run gets an idle slot whose lease `leases.json` still holds as `ready` when fewer runs wait before it than
/// there are such slots: the slot its affinity used last first, else the one used longest ago; a run without a pin of
/// its own that finds no such slot takes the idle pinned slot whose pin was used longest ago, unless a queued run of the
/// pin waits for it or it is the pin of its own checkout, and the pin goes. The lend says which (`Lend::choice`), whether its ticket waited in the queue before this call (`Lend::waited`) and whether a clean came
/// since the last run of the slot (`Lend::cleaned`). An abandoned lend is not
/// lent again: `reclaim` or a waiting lend (`lend_waiting`) gives it back first, since its run may have left processes
/// and changes in it. While a live
/// process upgrades git (`ensure_host_git`) the run only queues, and while the git of the host stays below its floor a
/// lend refuses (`OldGit`)
pub fn lend(params: &HostSlotsParams<'_>, request: &LendRequest<'_>) -> Result<LendAnswer> {
  let store = params.pool().read()?;
  let ready: HashSet<String> = store
    .slots
    .iter()
    .filter_map(|slot| slot.lease.as_ref())
    .filter(|lease| lease.state == LeaseState::Ready)
    .map(|lease| lease.id.clone())
    .collect();
  params.update(|table| {
    table.queue.retain(|ticket| is_running(ticket.pid, ticket.process_started));
    if let Some(HostGitState::Refused { message }) = &table.git {
      table.queue.retain(|ticket| ticket.run != request.run);
      bail!(HostSlotRefusal::OldGit(message.clone()));
    }
    let git_upgrading = match &table.git {
      Some(HostGitState::Upgrading { owner, command, .. }) if owner.is_alive() => Some(command.clone()),
      _ => None,
    };
    if let Some(slot) = table.slots.iter().find(|slot| matches!(&slot.state, HostState::Lent(lent) if lent.run == request.run)) {
      return Ok(LendAnswer::Lent(Lend {
        n: slot.n,
        path: slot.path.clone(),
        lease_id: slot.lease_id.clone(),
        cleaned_at: slot.cleaned_at,
        generation: slot.generation,
        last_used_by_affinity: None,
        choice: None,
        waited: false,
        cleaned: false,
        missed: None,
        pinned: slot.pin.is_some(),
        yielded: None,
      }));
    }
    let now = now_ms();
    // a pin past its life is no pin, and the waits of gone tickets go with them
    for slot in &mut table.slots {
      if slot.pin.is_some() && slot.live_pin(now).is_none() {
        slot.pin = None;
      }
    }
    let live: HashSet<String> = table.queue.iter().map(|ticket| ticket.run.clone()).collect();
    table.pin_waits.retain(|run, _| live.contains(run));
    let queued_before = table.queue.iter().position(|ticket| ticket.run == request.run);
    let waited = queued_before.is_some();
    let at = queued_before.unwrap_or_else(|| {
      table.queue.push(Ticket {
        run: request.run.to_string(),
        pid: request.pid,
        process_started: request.process_started,
      });
      table.queue.len() - 1
    });
    // the runs ahead that wait for a slot of the pool: a run that waits for the slot of its pin waits for nobody's
    let position = table.queue[..at].iter().filter(|ticket| !table.pin_waits.contains_key(&ticket.run)).count();
    let pinning = request.pin.zip(request.affinity);
    let own_pin = pinning.and_then(|(_, affinity)| table.slots.iter().position(|slot| slot.pin.as_ref().is_some_and(|pin| pin.affinity == affinity)));
    let is_ready = |slot: &HostSlot| slot.state == HostState::Idle && ready.contains(&slot.lease_id);
    let mut held = Vec::new();
    let chosen = if let Some(index) = own_pin {
      // the slot of the pin, whatever waits before it, and no other
      table.pin_waits.insert(request.run.to_string(), table.slots[index].n);
      (git_upgrading.is_none() && is_ready(&table.slots[index])).then_some((index, SlotChoice::Affinity, None))
    } else {
      // an idle slot that no live pin holds, in the order of the queue; else an idle pinned slot that no queued run of its
      // pin waits for, of another checkout, the pin used longest ago first. A wait of the run for a pin that went is over
      table.pin_waits.remove(request.run);
      let idle: Vec<usize> = (0..table.slots.len())
        .filter(|&index| is_ready(&table.slots[index]) && table.slots[index].pin.is_none())
        .collect();
      let mut yielding = Vec::new();
      for (index, slot) in table.slots.iter().enumerate().filter(|(_, slot)| is_ready(slot)) {
        let Some(pin) = &slot.pin else { continue };
        let why = if let Some((run, _)) = table.pin_waits.iter().find(|(_, n)| **n == slot.n) {
          PinHold::Awaited { run: run.clone() }
        } else if request.affinity == Some(pin.affinity.as_str()) {
          PinHold::OwnLease
        } else {
          yielding.push(index);
          continue;
        };
        held.push(HeldPin {
          n: slot.n,
          by: pin.by.clone(),
          why,
        });
      }
      (git_upgrading.is_none() && idle.len() + yielding.len() > position).then(|| {
        let affine = |index: &&usize| request.affinity.is_some() && table.slots[**index].affinity.as_deref() == request.affinity;
        let missed = Some(miss_of(&table.slots, request.affinity));
        if idle.len() > position {
          match idle.iter().find(affine) {
            Some(&index) => (index, SlotChoice::Affinity, None),
            None => (
              idle.iter().min_by_key(|&&index| table.slots[index].used).copied().unwrap_or(idle[0]),
              SlotChoice::Idle,
              missed,
            ),
          }
        } else {
          let last = |index: &usize| table.slots[*index].pin.as_ref().map_or(0, |pin| pin.last_ms);
          (yielding.iter().copied().min_by_key(last).unwrap_or(yielding[0]), SlotChoice::Yielded, missed)
        }
      })
    };
    if let Some((index, choice, missed)) = chosen {
      let slot = &mut table.slots[index];
      // the pin of another lease goes before this run pins its own: else a pinning run would refresh it, and the give-back
      // of a run that pins nothing would too
      let yielded = if choice == SlotChoice::Yielded {
        slot.pin.take().map(|pin| YieldedPin {
          idle_ms: now.saturating_sub(pin.last_ms),
          by: pin.by,
          affinity: pin.affinity,
        })
      } else {
        None
      };
      let last_used_by_affinity = slot.used.filter(|_| request.affinity.is_some() && slot.affinity.as_deref() == request.affinity);
      // a give-back sets `returned`, a clean takes it away; a give-back of a build before `returned` left none, and then
      // only a clean after the last lend counts (`cleaned_at` is in seconds, so one in the second of the lend counts)
      let cleaned = slot.used.is_some_and(|used| slot.returned.is_none() && slot.cleaned_at >= used / 1000);
      let since_ms = now_ms();
      slot.state = HostState::Lent(Lent {
        run: request.run.to_string(),
        pid: request.pid,
        process_started: request.process_started,
        since_ms,
      });
      slot.used = Some(since_ms);
      slot.affinity = request.affinity.map(str::to_string);
      if let Some((by, affinity)) = pinning {
        let pin = slot.pin.get_or_insert_with(|| Pin {
          affinity: affinity.to_string(),
          by: by.to_string(),
          since_ms,
          last_ms: since_ms,
        });
        pin.last_ms = since_ms;
      }
      let pinned = slot.pin.is_some();
      let lend = Lend {
        n: slot.n,
        path: slot.path.clone(),
        lease_id: slot.lease_id.clone(),
        cleaned_at: slot.cleaned_at,
        generation: slot.generation,
        last_used_by_affinity,
        choice: Some(choice),
        waited,
        cleaned,
        missed,
        pinned,
        yielded,
      };
      table.queue.remove(at);
      table.pin_waits.remove(request.run);
      return Ok(LendAnswer::Lent(lend));
    }
    let pinned = table
      .pin_waits
      .get(request.run)
      .and_then(|&n| table.slots.iter().find(|slot| slot.n == n))
      .map(|slot| PinnedWait {
        n: slot.n,
        holder: match &slot.state {
          HostState::Lent(lent) => Some((lent.run.clone(), lent.since_ms)),
          _ => None,
        },
      });
    Ok(LendAnswer::Queued(Queued {
      ahead: position,
      slots: table.slots.len(),
      lent: table
        .slots
        .iter()
        .filter_map(|slot| match &slot.state {
          HostState::Lent(lent) => Some((slot.n, lent.run.clone())),
          _ => None,
        })
        .collect(),
      quarantined: table
        .slots
        .iter()
        .filter_map(|slot| match &slot.state {
          HostState::Quarantined { processes } => Some((slot.n, processes.clone())),
          _ => None,
        })
        .collect(),
      git_upgrading,
      pinned,
      held,
    }))
  })
}

/// Takes the pin of the checkout `affinity` from its slot, at the end of its lease: the slot is one of the pool again,
/// for any run, once its run gave it back. Answers the number of the slot it was pinned to
pub fn unpin(params: &HostSlotsParams<'_>, affinity: &str) -> Result<Option<u32>> {
  params.update(|table| {
    let pinned = table.slots.iter_mut().find(|slot| slot.pin.as_ref().is_some_and(|pin| pin.affinity == affinity));
    Ok(pinned.map(|slot| {
      slot.pin = None;
      slot.n
    }))
  })
}

/// Why no idle slot of `slots` had the affinity `affinity` last: a slot of it lent to another run first, else one not
/// ready, else none
fn miss_of(slots: &[HostSlot], affinity: Option<&str>) -> SlotMiss {
  let of_affinity: Vec<&HostSlot> = slots.iter().filter(|slot| affinity.is_some() && slot.affinity.as_deref() == affinity).collect();
  if of_affinity.iter().any(|slot| matches!(slot.state, HostState::Lent(_))) {
    SlotMiss::Lent
  } else if of_affinity.is_empty() {
    SlotMiss::NoSlot
  } else {
    SlotMiss::Unavailable
  }
}

/// How often an upgrade of git looks whether the slots are free, and whether another upgrade ended
const UPGRADE_POLL: Duration = Duration::from_secs(1);

/// The command of the upgrade of git that a live process records (`ensure_host_git`), also a process of this one
fn live_upgrade(table: &HostSlots) -> Option<&str> {
  match &table.git {
    Some(HostGitState::Upgrading { owner, command, .. }) if owner.is_alive() => Some(command),
    _ => None,
  }
}

/// The record of an upgrade of git that this call made: on a way out before the end of Homebrew (an error, a panic)
/// it goes, so the lends do not queue behind it while this process lives on (an agent that runs `ensure_host_git` in
/// its own process)
struct UpgradeRecord<'a> {
  params: &'a HostSlotsParams<'a>,
  owner: Owner,
  settled: bool,
}

impl UpgradeRecord<'_> {
  fn is_mine(&self, table: &HostSlots) -> bool {
    matches!(&table.git, Some(HostGitState::Upgrading { owner, .. }) if *owner == self.owner)
  }

  /// Replace the record with `state`, while it is still this call's
  fn settle(mut self, state: Option<HostGitState>) -> Result<()> {
    self.settled = true;
    self.params.update(|table| {
      if self.is_mine(table) {
        table.git = state;
      }
      Ok(())
    })
  }
}

impl Drop for UpgradeRecord<'_> {
  fn drop(&mut self) {
    if self.settled {
      return;
    }
    let cleared = self.params.update(|table| {
      if self.is_mine(table) {
        table.git = None;
      }
      Ok(())
    });
    if let Err(error) = cleared {
      warn!(error = %format!("{error:#}"), "cannot remove the record of an upgrade of git that did not run");
    }
  }
}

/// What `ensure_host_git` did
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnsuredGit {
  /// The git the `PATH` of the runs finds now
  pub found: FoundGit,
  /// Homebrew installed or upgraded it
  pub upgraded: bool,
}

/// Bring the git of the `PATH` of the runs (`path` with the `bin` of Homebrew before `/usr/bin`) to the floor of a
/// host (`host_git::plan`): at the floor nothing runs, and a refusal of an earlier check goes. Below it, `brew install
/// git` or `brew upgrade git` runs, with the table as the lock. The upgrade is recorded first, under the lock and only
/// while no other live process (or another call of this one) records one, so two calls never both run Homebrew; new
/// lends queue behind it. Then it waits, without a limit, until no slot is lent, filled, cleaned, shrunk or given back
/// by a live process, then Homebrew runs. A host that can't reach the floor (no Homebrew, a failed upgrade) refuses
/// with `OldGit`, and so does every lend until a later check finds the floor. The upgrade of another live process is
/// waited for, then the git is planned again. `progress` hears the waits, once a minute, and Homebrew
pub fn ensure_host_git(params: &HostSlotsParams<'_>, path: &OsStr, progress: &dyn Fn(&str)) -> Result<EnsuredGit> {
  let floor = min_version();
  let me = Owner::this();
  let mut said = None::<Instant>;
  let (plan, found, run_path, brew) = loop {
    let (plan, found, run_path, brew) = plan_of(path, floor);
    let next = match (&plan, &brew) {
      (GitPlan::Ready, _) => None,
      (GitPlan::Refuse(message), _) => Some(HostGitState::Refused { message: message.clone() }),
      (plan, Some(_)) => Some(HostGitState::Upgrading {
        owner: me.clone(),
        command: brew_command(plan),
        since_ms: now_ms(),
      }),
      (_, None) => bail!("No Homebrew to install git with"),
    };
    let other = params.update(|table| {
      let other = live_upgrade(table).map(str::to_string);
      if other.is_none() {
        table.git = next;
      }
      Ok(other)
    })?;
    let Some(command) = other else {
      break (plan, found, run_path, brew);
    };
    if said.is_none_or(|at| at.elapsed() >= WAIT_PROGRESS) {
      progress(&format!("another upgrade runs `{command}`"));
      said = Some(Instant::now());
    }
    std::thread::sleep(UPGRADE_POLL);
  };
  let (args, command, brew) = match (plan, brew) {
    (GitPlan::Ready, _) => {
      let found = found.ok_or_else(|| anyhow::anyhow!("The PATH of the host finds no git"))?;
      return Ok(EnsuredGit { found, upgraded: false });
    }
    (GitPlan::Refuse(message), _) => bail!(HostSlotRefusal::OldGit(message)),
    (plan, Some(brew)) => (plan.brew_args().unwrap_or(["upgrade", "git"]), brew_command(&plan), brew),
    (_, None) => bail!("No Homebrew to install git with"),
  };
  let record = UpgradeRecord {
    params,
    owner: me,
    settled: false,
  };
  let waiting = Instant::now();
  let mut said = None::<Instant>;
  loop {
    let users = git_users(&params.table().read::<HostSlots>()?);
    if users.is_empty() {
      break;
    }
    if said.is_none_or(|at| at.elapsed() >= WAIT_PROGRESS) {
      progress(&format!(
        "`{command}` waits for the users of git ({} s so far): {}",
        waiting.elapsed().as_secs(),
        users.join(", ")
      ));
      said = Some(Instant::now());
    }
    std::thread::sleep(UPGRADE_POLL);
  }
  let upgraded = run_brew(&brew, args, &run_path, floor, progress);
  record.settle(match &upgraded {
    Ok(_) => None,
    Err(error) => Some(HostGitState::Refused { message: format!("{error:#}") }),
  })?;
  match upgraded {
    Ok(found) => Ok(EnsuredGit { found, upgraded: true }),
    Err(error) => bail!(HostSlotRefusal::OldGit(format!("{error:#}"))),
  }
}

/// `brew install git` or `brew upgrade git`
fn brew_command(plan: &GitPlan) -> String {
  format!("brew {}", plan.brew_args().unwrap_or(["upgrade", "git"]).join(" "))
}

/// `GitUpgrading` while a live process upgrades git: a step that would take a slot skips
fn refuse_while_upgrading(table: &HostSlots) -> Result<()> {
  match live_upgrade(table) {
    Some(command) => bail!(HostSlotRefusal::GitUpgrading(command.to_string())),
    None => Ok(()),
  }
}

/// Whether a live process acts on a slot in `state`: it is lent, filled, cleaned, shrunk or given back. Homebrew waits
/// for each such slot
fn is_busy(state: &HostState) -> bool {
  !matches!(state, HostState::Idle | HostState::Quarantined { .. }) && !is_abandoned(state)
}

/// What Homebrew waits for, in words: each busy slot ("1 is lent to the run …"), and the live host-object calls with
/// their processes
fn git_users(table: &HostSlots) -> Vec<String> {
  let mut users: Vec<String> = table
    .slots
    .iter()
    .filter(|slot| is_busy(&slot.state))
    .map(|slot| format!("{} is {}", slot.n, describe_state(&slot.state)))
    .collect();
  let mut pids: Vec<u32> = table.users.iter().filter(|user| user.is_alive()).map(|user| user.pid).collect();
  if !pids.is_empty() {
    let calls = pids.len();
    pids.sort_unstable();
    pids.dedup();
    let pids: Vec<String> = pids.iter().map(u32::to_string).collect();
    users.push(format!("{calls} host-object calls of the processes {}", pids.join(", ")));
  }
  users
}

/// The upgrade that a new host-object call waits for: one that a live process records, once no slot is busy. While a
/// slot is busy, Homebrew can't start, so a call goes on: the scans and the `show` of a run come while its slot is
/// lent, and the run and the upgrade would else wait for each other
fn upgrade_holding_calls(table: &HostSlots) -> Option<&str> {
  live_upgrade(table).filter(|_| !table.slots.iter().any(|slot| is_busy(&slot.state)))
}

/// How a git user takes its turn behind a recorded upgrade of git
#[derive(Clone, Copy, PartialEq, Eq)]
enum Turn {
  /// A host-object call: it waits while `upgrade_holding_calls` names an upgrade
  Wait,
  /// A step of the keeper: it skips while a live process upgrades (`GitUpgrading`)
  Skip,
}

/// A git user of the host that no state of a slot names: it is in `users` of the table from its start to its drop, also
/// on an error or a panic. Homebrew waits for it (`ensure_host_git`)
pub(crate) struct HostUser {
  table: StateFile,
  lock_timeout: Duration,
  owner: Owner,
}

impl HostUser {
  /// Wait while a recorded upgrade holds the host-object calls back (`upgrade_holding_calls`), then enter. The wait has
  /// no limit, as the upgrade has its own: a change of the table wakes it, and it looks again every 5 s, as the end of a
  /// process makes no file event
  pub(crate) fn wait(git_common_dir: &Path, lock_timeout: Duration) -> Result<Self> {
    let table = table_file(Path::new(&canonical_path(git_common_dir)));
    let owner = Owner::this();
    let mut wake = None::<TableWake>;
    loop {
      let Some(command) = Self::enter(&table, lock_timeout, &owner, Turn::Wait)? else {
        return Ok(Self { table, lock_timeout, owner });
      };
      if let Some(wake) = &wake {
        wake.wait(WAIT_RECHECK);
      } else {
        // the watch starts before the next look, so no change between the two is lost
        debug!(%command, "a host-object call waits for the upgrade of git");
        wake = Some(TableWake::start(table.dir(), &WAKE_FILES, &WAKE_LOCKS));
      }
    }
  }

  /// Enter, or `GitUpgrading` while a live process upgrades git
  pub(crate) fn unless_upgrading(git_common_dir: &Path, lock_timeout: Duration) -> Result<Self> {
    let table = table_file(Path::new(&canonical_path(git_common_dir)));
    let owner = Owner::this();
    match Self::enter(&table, lock_timeout, &owner, Turn::Skip)? {
      None => Ok(Self { table, lock_timeout, owner }),
      Some(command) => bail!(HostSlotRefusal::GitUpgrading(command)),
    }
  }

  /// Under the lock: the gone users leave, then `owner` joins unless an upgrade holds it back; the command of that
  /// upgrade else
  fn enter(table: &StateFile, lock_timeout: Duration, owner: &Owner, turn: Turn) -> Result<Option<String>> {
    table.update(lock_timeout, |slots: &mut HostSlots| {
      slots.users.retain(Owner::is_alive);
      let held = match turn {
        Turn::Wait => upgrade_holding_calls(slots),
        Turn::Skip => live_upgrade(slots),
      }
      .map(str::to_string);
      if held.is_none() {
        slots.users.push(owner.clone());
      }
      Ok(held)
    })
  }
}

impl Drop for HostUser {
  fn drop(&mut self) {
    let left = self.table.update(self.lock_timeout, |slots: &mut HostSlots| {
      if let Some(index) = slots.users.iter().position(|user| *user == self.owner) {
        slots.users.remove(index);
      }
      Ok(())
    });
    if let Err(error) = left {
      warn!(error = %format!("{error:#}"), "cannot remove a git user from the host slots: an upgrade of git waits until its process ends");
    }
  }
}

/// How often a lend that waits (`lend_waiting`) asks the table without a file event: the end of a process, which frees
/// a slot of an abandoned lend or a ticket ahead, makes none. The wait for the heavy turn (`host_turn`) looks as often
pub(crate) const WAIT_RECHECK: Duration = Duration::from_secs(5);
/// How often a lend that waits tells its caller where it stands
pub const WAIT_PROGRESS: Duration = Duration::from_mins(1);
/// The files of `branch-deck/` whose change can lend a slot: the table and the pool, whose `ready` leases a lend takes
const WAKE_FILES: [&str; 2] = [STATE_FILE, crate::lease::POOL_FILE];
/// The locks of those files, which each lend takes, the look of a waiting lend too: their takes wake no wait
const WAKE_LOCKS: [&str; 2] = [LOCK_FILE, crate::lease::LOCK_FILE];

/// The watch of the table and the pool of a repository for one whole wait of a lend (`lend_watching`): a wait in short
/// looks, so a cancel ends it, keeps one watch for all of them rather than one per look
pub struct LendWatch(TableWake);

/// The watch of the table and the pool of `params`, started before the first look of a wait
pub fn watch_lends(params: &HostSlotsParams<'_>) -> LendWatch {
  LendWatch(TableWake::start(params.table().dir(), &WAKE_FILES, &WAKE_LOCKS))
}

/// `lend_watching` with a watch of its own, for a wait of one call
pub fn lend_waiting(
  git_executor: &GitCommandExecutor,
  params: &HostSlotsParams<'_>,
  request: &LendRequest<'_>,
  timeout: Duration,
  progress: &dyn Fn(&Queued, Duration),
) -> Result<LendAnswer> {
  lend_watching(git_executor, params, request, timeout, progress, &watch_lends(params))
}

/// Lend a slot to the run of `request` (`lend`), waiting up to `timeout` while it is queued, as long as its process
/// lives. `watch` watches the directory of the table (`notify`), started before the first look of the whole wait, so no
/// change between a look and the wait after it is lost; the table is replaced by a rename, so the watch is on the
/// directory, and only a change of the table or of the pool wakes it. Without a file event it looks again every 5 s: the end of a process makes none. A queued run
/// gives back a slot that no process acts on itself (`abandoned_give_back`: an abandoned lend or give-back, a
/// quarantine whose processes are gone), under the same CAS as `reclaim`, and looks again at once, rather than waiting
/// for the next tick of the keeper; a give-back that fails is left to `reclaim`. `progress` hears the queue and the time
/// waited once a minute. The answer is the lend, or the place in the queue once the time is up: the ticket stays while
/// the process lives. A process that ended is `ProcessGone`, and its ticket leaves the queue
pub fn lend_watching(
  git_executor: &GitCommandExecutor,
  params: &HostSlotsParams<'_>,
  request: &LendRequest<'_>,
  timeout: Duration,
  progress: &dyn Fn(&Queued, Duration),
  watch: &LendWatch,
) -> Result<LendAnswer> {
  let started = Instant::now();
  let mut said = started;
  // the slots whose give-back by this wait failed: `reclaim` takes them up
  let mut failed = HashSet::new();
  loop {
    if !is_running(request.pid, request.process_started) {
      leave_queue(params, request.run)?;
      bail!(HostSlotRefusal::ProcessGone(request.pid));
    }
    let queued = match lend(params, request)? {
      LendAnswer::Lent(lent) => return Ok(LendAnswer::Lent(lent)),
      LendAnswer::Queued(queued) => queued,
    };
    let table: HostSlots = params.table().read()?;
    if live_upgrade(&table).is_none()
      && let Some((n, take, _)) = table.slots.iter().filter(|slot| !failed.contains(&slot.n)).find_map(|slot| abandoned_give_back(slot))
    {
      match give_back_core(git_executor, params, n, take) {
        Ok(_) => continue,
        Err(error) => {
          debug!(n, error = %format!("{error:#}"), "a waiting lend could not give back an abandoned host slot: reclaim takes it up");
          failed.insert(n);
        }
      }
    }
    let waited = started.elapsed();
    if waited >= timeout {
      return Ok(LendAnswer::Queued(queued));
    }
    if said.elapsed() >= WAIT_PROGRESS {
      progress(&queued, waited);
      said = Instant::now();
    }
    let next_progress = WAIT_PROGRESS.saturating_sub(said.elapsed());
    watch.0.wait(timeout.checked_sub(waited).unwrap().min(WAIT_RECHECK).min(next_progress));
  }
}

/// The watches of a table that this process started (`TableWake::start`), each a stream of file events of the system
static WATCHES_STARTED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// How many watches of a table this process started: a wait in many looks starts one (`LendWatch`, the watch of the
/// heavy turn), which its tests check
pub fn watches_started() -> u64 {
  WATCHES_STARTED.load(std::sync::atomic::Ordering::Relaxed)
}

/// The file events of the table and the pool, for a lend that waits, or of the heavy turn (`host_turn`) for a run that
/// waits for it, from a watcher that starts and stops on a thread of its own (`sync_utils::dir_watch::Watch`); a watch
/// the system refused ends the events (the thread drops their sender). An event is a hint (`sync_utils::dir_watch`): a
/// change of one of the files wakes a wait, and so does anything that may be one, which the next look of the caller reads
pub(crate) struct TableWake {
  events: std::sync::mpsc::Receiver<notify::Result<notify::Event>>,
  _watch: Option<sync_utils::dir_watch::Watch>,
  dir: sync_utils::dir_watch::WatchedDir,
  /// The names of the files of `dir` whose change wakes a wait
  files: &'static [&'static str],
  /// The locks of `dir` and the holder record of each (`repository_lock::holder_name`): a take of a lock changes none
  /// of `files`
  locks: Vec<String>,
}

impl TableWake {
  /// The watch of `dir`, which a change of one of `files` there wakes, and a take of one of `locks` does not
  pub(crate) fn start(dir: &Path, files: &'static [&'static str], locks: &[&str]) -> Self {
    WATCHES_STARTED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let (sender, events) = std::sync::mpsc::channel();
    Self {
      events,
      _watch: Some(sync_utils::dir_watch::watch(dir, sender)),
      dir: sync_utils::dir_watch::WatchedDir::new(dir),
      files,
      locks: lock_names(locks),
    }
  }

  /// A wake of `dir` whose events come from `events` alone, as a test gives them
  #[cfg(test)]
  pub(crate) fn of_events(dir: &Path, files: &'static [&'static str], locks: &[&str], events: std::sync::mpsc::Receiver<notify::Result<notify::Event>>) -> Self {
    Self {
      events,
      _watch: None,
      dir: sync_utils::dir_watch::WatchedDir::new(dir),
      files,
      locks: lock_names(locks),
    }
  }

  /// Whether `name` is a lock of the directory, the holder record of one, or the temporary file of a holder record:
  /// what each take of a lock writes and deletes, the look of a waiter itself too
  fn is_of_a_lock(&self, name: &OsStr) -> bool {
    let of = |name: &str| self.locks.iter().any(|lock| lock == name);
    name.to_str().is_some_and(of) || sync_utils::atomic_file::temporary_of(name).is_some_and(of)
  }

  /// Until a change of one of the files, or `timeout`; the events that came meanwhile are one wake. Anything that may be
  /// a change of them wakes too (`WatchedDir::wake_of`): an event of another name of the directory (the temporary file
  /// of `write_atomically`, whose rename over the table may come as its only event), of the directory itself, a lost
  /// event (`need_rescan`: `FSEvents` tells `MUST_SCAN_SUBDIRS` under load) and an error of the watcher. An event of
  /// the locks alone does not ([`Self::is_of_a_lock`]): the head of the heavy queue took the lock of the table at each
  /// look, and the events of the holder record of its own take woke it again, about 60 looks a second for hours, each
  /// of them a wake of every other run that waited too (2026-12-01). Whether an event ended it
  pub(crate) fn wait(&self, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    loop {
      let left = deadline.saturating_duration_since(Instant::now());
      match self.events.recv_timeout(left) {
        Ok(event) if self.dir.wake_of_except(&event, self.files, &|name| self.is_of_a_lock(name)).wakes() => break,
        Ok(_) => {}
        // the time is up, or no watch: the sender went with it
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => return false,
        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
          std::thread::sleep(left);
          return false;
        }
      }
    }
    while self.events.try_recv().is_ok() {}
    true
  }
}

/// The locks `locks` and the holder record of each
fn lock_names(locks: &[&str]) -> Vec<String> {
  locks
    .iter()
    .flat_map(|lock| [(*lock).to_owned(), history_rewrite::repository_lock::holder_name(lock)])
    .collect()
}

/// Take the run's ticket out of the queue: it stopped waiting
pub fn leave_queue(params: &HostSlotsParams<'_>, run: &str) -> Result<()> {
  params.update(|table| {
    table.queue.retain(|ticket| ticket.run != run);
    Ok(())
  })
}

/// What a give-back did
#[derive(Debug, Clone)]
pub struct GaveBack {
  pub n: u32,
  /// The processes of the run it stopped
  pub stopped: Vec<HostProcess>,
  /// The processes that keep the slot in quarantine; empty when the slot is idle again
  pub quarantined: Vec<HostProcess>,
  /// The local changes it discarded
  pub discarded: Vec<String>,
  /// The clean that followed, when one was due (`clean_due`)
  pub cleaned: Option<CleanTarget>,
  /// Whether the processes were checked (`ProcessScan::Unavailable` on Windows)
  pub processes_checked: bool,
  /// `branchdeck.leaseMaintenance` is true: git's maintenance was started once the slot was idle
  /// (`start_deferred_maintenance`), as a return of the pool starts it, or why not
  pub maintenance_start: MaintenanceStart,
}

/// Which slot a give-back or a clean takes, by its state
#[derive(Clone, Copy)]
enum Take<'a> {
  /// The lend of this run
  Run(&'a str),
  /// An idle slot
  Idle,
  /// A state whose process is gone
  Abandoned,
  /// A slot in quarantine
  Quarantined,
}

/// Give back the slot `n` that the run `run` had: off the path of the client, once the run's command group was killed.
/// The processes in the slot that started after the lend are the run's, and so is one whose environment names the run
/// (`host_marks`), which works in the slot also when it detached to another directory and names a path of the slot in
/// an argument: SIGTERM, up to 10 s, then SIGKILL (each only while its pid still has the start time of the scan). The Bazel servers of the slot stay, as its warm build state, and
/// so does git's fsmonitor daemon (`ProcessScan::inside` leaves it out): with the repository's `core.fsmonitor`, its
/// event log makes the `status` below cost what the run changed, not a walk of every file. A process older than the
/// lend is never signalled. Any process left after that quarantines the slot, which keeps its changes. Else the
/// changes are discarded (`reset --hard`, `clean -fd`; the ignored files stay as the warm cache, and a clean slot runs
/// neither) and the slot is idle again; then the clean rules run, when they are due
pub fn give_back(git_executor: &GitCommandExecutor, params: &HostSlotsParams<'_>, n: u32, run: &str) -> Result<GaveBack> {
  give_back_core(git_executor, params, n, Take::Run(run))
}

/// What `give_back_run` did
#[derive(Debug, Clone)]
pub struct RunGaveBack {
  /// The give-back of the slot of the run; `None` when it had none, and its ticket left the queue
  pub slot: Option<GaveBack>,
  /// git's maintenance was started, or why not: by the give-back of the slot, or for a run without one
  pub maintenance_start: MaintenanceStart,
  /// The run ref of the pack of the run (`host_refs`), deleted
  pub deleted_ref: Option<String>,
}

/// Give back the slot that the run `run` has (`give_back`), found by the run; when it has none, its ticket leaves the
/// queue: the one call of an agent on every way out of a run, also when the run never got a slot, or when a kill cut
/// its lend after the table recorded it. Either way the run ref of its pack goes (`host_refs::delete_run_ref`; a
/// failure only warns, `reclaim` deletes it later), and git's maintenance starts with `branchdeck.leaseMaintenance`
pub fn give_back_run(git_executor: &GitCommandExecutor, params: &HostSlotsParams<'_>, run: &str) -> Result<RunGaveBack> {
  let table: HostSlots = params.table().read()?;
  let lent = table
    .slots
    .iter()
    .find(|slot| matches!(&slot.state, HostState::Lent(lent) if lent.run == run))
    .map(|slot| slot.n);
  let slot = if let Some(n) = lent {
    Some(give_back(git_executor, params, n, run)?)
  } else {
    leave_queue(params, run)?;
    None
  };
  let deleted_ref = delete_run_ref(git_executor, params.repository, run, params.lock_timeout)
    .inspect_err(|error| warn!(run, error = %format!("{error:#}"), "cannot delete the run ref after the give-back"))
    .ok()
    .flatten();
  let maintenance_start = match &slot {
    Some(gave_back) => gave_back.maintenance_start.clone(),
    None => start_maintenance(git_executor, params, &lease_config(git_executor, &params.repository.top_level)?),
  };
  Ok(RunGaveBack {
    slot,
    maintenance_start,
    deleted_ref,
  })
}

/// The runs that a live process waits for or runs: the lends and the tickets whose process lives. Their run refs stay
/// (`host_refs::reclaim_refs`)
pub fn live_runs(params: &HostSlotsParams<'_>) -> Result<HashSet<String>> {
  let table: HostSlots = params.table().read()?;
  let lent = table.slots.iter().filter_map(|slot| match &slot.state {
    HostState::Lent(lent) if is_running(lent.pid, lent.process_started) => Some(lent.run.clone()),
    _ => None,
  });
  let queued = table
    .queue
    .iter()
    .filter(|ticket| is_running(ticket.pid, ticket.process_started))
    .map(|ticket| ticket.run.clone());
  Ok(lent.chain(queued).collect())
}

/// How `checkout` brought the slot of a run to its commit
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SlotCheckout {
  /// The slot was at the commit already: nothing written
  Kept,
  /// Only the paths of the diff between the two commits were written
  Switched,
  /// git refused the move by the diff, for the reason in its words (the first line), and every file was checked out
  Forced(String),
}

/// The slot of a run at the commit of the run (`checkout`)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckedOut {
  pub n: u32,
  pub path: String,
  pub moved: SlotCheckout,
}

/// The slot that the run `run` has, moved to the commit `commit` (a full id) of the run, detached: by the diff of the
/// two commits (`move_clean_slot`), since the give-back of its last run, the fill, or the clean left it clean (index ==
/// HEAD == worktree), so without a `status`. Every file is checked out (`checkout_slot`, which discards local changes)
/// only after git refused the diff, and only while the table still lends the slot to the same run with the same lend:
/// the brd of a supervisor that died is still running, and the slot may be another run's by then. `NotLent` when the
/// run has no slot, or it has gone meanwhile. The git runs outside the lock of the table, which is a leaf
pub fn checkout(git_executor: &GitCommandExecutor, params: &HostSlotsParams<'_>, run: &str, commit: &str) -> Result<CheckedOut> {
  let lend_of = |table: &HostSlots| {
    table.slots.iter().find_map(|slot| match &slot.state {
      HostState::Lent(lent) if lent.run == run && is_running(lent.pid, lent.process_started) => Some((slot.n, slot.path.clone(), lent.since_ms)),
      _ => None,
    })
  };
  let Some((n, path, since_ms)) = lend_of(&params.table().read()?) else {
    bail!(HostSlotRefusal::NoSlot(run.to_string()));
  };
  let config = lease_config(git_executor, &path)?;
  let moved = match move_clean_slot(git_executor, &path, commit, (config.workers, SlotDaemon::Repository))? {
    SlotMove::Kept => SlotCheckout::Kept,
    SlotMove::Switched => SlotCheckout::Switched,
    SlotMove::Refused(reason) => {
      let reason = reason.lines().next().unwrap_or_default().to_string();
      params.update(|table| match lend_of(table) {
        Some(lend) if lend == (n, path.clone(), since_ms) => Ok(()),
        _ => bail!(HostSlotRefusal::NotLent { n, run: run.to_string() }),
      })?;
      debug!(slot = %path, %reason, "git refused the move by the diff: checking out every file");
      checkout_slot(git_executor, &path, commit, (config.workers, SlotDaemon::Repository), LfsFiles::Content)?;
      SlotCheckout::Forced(reason)
    }
  };
  Ok(CheckedOut { n, path, moved })
}

/// The tree of the slot that the run `run` has (`snapshot_run`)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlotSnapshot {
  pub n: u32,
  pub path: String,
  pub head: String,
  pub tree: String,
  /// The entries of its status: what differs from HEAD
  pub changed: usize,
}

/// The tree of the files of the slot that the run `run` has, as `git add --all` stages them (`worktree_commit`): the
/// slot index stays as it is, and its `core.fsmonitor`, `core.untrackedCache` and untracked mode apply. The scan before the command of a run: an ignored file of the last run can be untracked under the `.gitignore`
/// of the new commit, and the removal of the outputs changes the tree. `NoSlot` when the run has none. A git user
/// (`HostUser::wait`) while it runs
pub fn snapshot_run(git_executor: &GitCommandExecutor, params: &HostSlotsParams<'_>, run: &str) -> Result<SlotSnapshot> {
  let _user = HostUser::wait(Path::new(&params.repository.git_common_dir), params.lock_timeout)?;
  snapshot_core(git_executor, params, run)
}

fn snapshot_core(git_executor: &GitCommandExecutor, params: &HostSlotsParams<'_>, run: &str) -> Result<SlotSnapshot> {
  let (n, path) = live_lend(params, run)?;
  let worktree = linked_worktree(Path::new(&path)).ok_or_else(|| anyhow::anyhow!("The host slot {path} is no linked worktree"))?;
  let config = lease_config(git_executor, &path)?;
  let head = read_head_commit(git_executor, &path)?;
  let text = CommitText {
    name: "branch-deck",
    email: "branch-deck@branch-deck.invalid",
    message: "branch-deck: the files of a host slot",
  };
  let scanned = worktree_commit(git_executor, &path, &worktree.git_dir, &head, &config, None, text)?;
  Ok(SlotSnapshot {
    n,
    path,
    head: head.commit,
    tree: scanned.tree,
    changed: scanned.entries.len(),
  })
}

/// What the command of a run changed in its slot (`changes_run`)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlotChanges {
  pub n: u32,
  pub path: String,
  pub tree: String,
  /// The size of the patch written; `None` when the tree is `base`, and then no file is written
  pub patch_bytes: Option<u64>,
}

/// The tree of the slot of the run `run` after its command (`snapshot_run`), and the patch from `base` (the tree of the
/// scan before) to it streamed into `patch` when the two differ (`write_tree_patch`). A git user (`HostUser::wait`)
/// while it runs
pub fn changes_run(git_executor: &GitCommandExecutor, params: &HostSlotsParams<'_>, run: &str, base: &str, patch: &Path) -> Result<SlotChanges> {
  let _user = HostUser::wait(Path::new(&params.repository.git_common_dir), params.lock_timeout)?;
  let snapshot = snapshot_core(git_executor, params, run)?;
  let patch_bytes = if snapshot.tree == base {
    None
  } else {
    Some(write_tree_patch(git_executor, &snapshot.path, base, &snapshot.tree, patch)?.bytes)
  };
  Ok(SlotChanges {
    n: snapshot.n,
    path: snapshot.path,
    tree: snapshot.tree,
    patch_bytes,
  })
}

/// The number and the path of the slot lent to `run` by a live process; `NoSlot` else
fn live_lend(params: &HostSlotsParams<'_>, run: &str) -> Result<(u32, String)> {
  let table: HostSlots = params.table().read()?;
  table
    .slots
    .iter()
    .find_map(|slot| match &slot.state {
      HostState::Lent(lent) if lent.run == run && is_running(lent.pid, lent.process_started) => Some((slot.n, slot.path.clone())),
      _ => None,
    })
    .ok_or_else(|| HostSlotRefusal::NoSlot(run.to_string()).into())
}

fn give_back_core(git_executor: &GitCommandExecutor, params: &HostSlotsParams<'_>, n: u32, take: Take<'_>) -> Result<GaveBack> {
  let me = Owner::this();
  let (path, since_ms, run) = params.update(|table| {
    if !matches!(take, Take::Run(_)) {
      refuse_while_upgrading(table)?;
    }
    let slot = slot_mut(table, n)?;
    let (since_ms, run) = match (&slot.state, take) {
      (HostState::Lent(lent), Take::Run(run)) if lent.run == run => (lent.since_ms, Some(lent.run.clone())),
      (HostState::Lent(lent), Take::Abandoned) if !is_running(lent.pid, lent.process_started) => (lent.since_ms, Some(lent.run.clone())),
      (HostState::GivingBack { owner, since_ms, run }, Take::Abandoned) if !owner.is_alive() => (*since_ms, run.clone()),
      // the run that put it there is gone: every process in it now is older than any lend
      (HostState::Quarantined { .. }, Take::Quarantined) => (u64::MAX, None),
      (_, Take::Run(run)) => bail!(HostSlotRefusal::NotLent { n, run: run.to_string() }),
      (state, _) => bail!(busy(n, state)),
    };
    slot.state = HostState::GivingBack {
      owner: me.clone(),
      since_ms,
      run: run.clone(),
    };
    Ok((slot.path.clone(), since_ms, run))
  })?;
  let mine = |state: &HostState| matches!(state, HostState::GivingBack { owner, .. } if *owner == me);
  let stopped = stop_processes(&path, since_ms, run.as_deref());
  if !stopped.left.is_empty() {
    debug!(slot = %path, processes = stopped.left.len(), "a process stays in the host slot: quarantined");
    let left = stopped.left.clone();
    set_state(params, n, mine, |slot| slot.state = HostState::Quarantined { processes: left })?;
    return Ok(GaveBack {
      n,
      stopped: stopped.stopped,
      quarantined: stopped.left,
      discarded: Vec::new(),
      cleaned: None,
      processes_checked: stopped.checked,
      maintenance_start: MaintenanceStart::default(),
    });
  }
  let reset = (|| {
    let config = lease_config(git_executor, &path)?;
    let changes = slot_changes(git_executor, &path, config.untracked, SlotDaemon::Repository)?;
    if !changes.is_empty() {
      // the new generation is written before the discard: a give-back that dies after the discard leaves a clean slot,
      // whose retry by `reclaim` discards nothing and would move no generation
      set_state(params, n, mine, |slot| slot.generation = slot.generation.saturating_add(1))?;
      discard_slot_changes(git_executor, &path, config.untracked)?;
    }
    Ok::<_, anyhow::Error>((config, changes))
  })();
  let (config, discarded) = match reset {
    Ok(reset) => reset,
    Err(error) => {
      // no process acts on it now: `reclaim` tries again
      set_state(params, n, mine, |slot| {
        slot.state = HostState::GivingBack {
          owner: Owner::nobody(),
          since_ms,
          run: run.clone(),
        };
      })?;
      return Err(error);
    }
  };
  // the git of the measure while the slot is still given back, so Homebrew waits for it; its walk once it is idle
  let due = params.table().read::<HostSlots>().and_then(|table| {
    let mut slot = table.slots.into_iter().find(|slot| slot.n == n).ok_or(HostSlotRefusal::UnknownSlot(n))?;
    slot.runs_since_clean = slot.runs_since_clean.saturating_add(1);
    clean_due(git_executor, &slot, &config)
  });
  set_state(params, n, mine, |slot| {
    slot.state = HostState::Idle;
    slot.runs_since_clean = slot.runs_since_clean.saturating_add(1);
    slot.returned = Some(now_ms());
    if let Some(pin) = &mut slot.pin {
      pin.last_ms = now_ms();
    }
  })?;
  debug!(slot = %path, "a give-back left the host slot idle");
  let cleaned = match due.as_ref().map(CleanDue::is_due) {
    Ok(true) => clean_core(git_executor, params, n, CleanOverrides::default(), Take::Idle)
      .inspect_err(|error| warn!(slot = %path, error = %format!("{error:#}"), "cannot clean the host slot after its run"))
      .ok(),
    Ok(false) => None,
    Err(error) => {
      warn!(slot = %path, error = %format!("{error:#}"), "cannot tell whether the host slot is due a clean");
      None
    }
  };
  Ok(GaveBack {
    n,
    stopped: stopped.stopped,
    quarantined: Vec::new(),
    discarded,
    cleaned,
    processes_checked: stopped.checked,
    maintenance_start: start_maintenance(git_executor, params, &config),
  })
}

/// With `branchdeck.leaseMaintenance` true, start git's maintenance in the common dir, as a return of the pool does: in
/// a repository whose `maintenance.auto` is false no commit, fetch or pack of a run starts it. A failed start fails
/// nothing
fn start_maintenance(git_executor: &GitCommandExecutor, params: &HostSlotsParams<'_>, config: &LeaseConfig) -> MaintenanceStart {
  if !config.return_maintenance {
    return MaintenanceStart::default();
  }
  start_deferred_maintenance(git_executor, &params.repository.git_common_dir)
    .inspect_err(|error| warn!(error = %format!("{error:#}"), "cannot start git's maintenance after a give-back"))
    .unwrap_or_default()
}

/// The refusal of a slot in `state`
fn busy(n: u32, state: &HostState) -> HostSlotRefusal {
  HostSlotRefusal::Busy { n, state: describe_state(state) }
}

/// "lent to the run 1792-81", "being cleaned by the process 4242", …
pub fn describe_state(state: &HostState) -> String {
  match state {
    HostState::Idle => "idle".to_string(),
    HostState::Lent(lent) => format!("lent to the run {} (pid {})", lent.run, lent.pid),
    HostState::Filling(owner) => format!("being prepared by the process {}", owner.pid),
    HostState::GivingBack { owner, .. } => format!("being given back by the process {}", owner.pid),
    HostState::Cleaning(owner) => format!("being cleaned by the process {}", owner.pid),
    HostState::Shrinking(owner) => format!("being returned to the pool by the process {}", owner.pid),
    HostState::Quarantined { processes } => {
      let names: Vec<String> = processes.iter().map(|process| format!("{} ({}: {})", process.name, process.pid, process.command)).collect();
      format!("in quarantine while processes work in it: {}", names.join(", "))
    }
  }
}

fn slot_mut(table: &mut HostSlots, n: u32) -> Result<&mut HostSlot> {
  table.slots.iter_mut().find(|slot| slot.n == n).ok_or_else(|| HostSlotRefusal::UnknownSlot(n).into())
}

/// Under the lock, with CAS on the state: `change` the slot `n` while `expected` holds of its state; the slot as it left
/// it
fn set_state(params: &HostSlotsParams<'_>, n: u32, expected: impl Fn(&HostState) -> bool, change: impl FnOnce(&mut HostSlot)) -> Result<HostSlot> {
  params.update(|table| {
    let slot = slot_mut(table, n)?;
    if !expected(&slot.state) {
      bail!(busy(n, &slot.state));
    }
    change(slot);
    Ok(slot.clone())
  })
}

/// What `stop_processes` did
struct ProcessStop {
  stopped: Vec<HostProcess>,
  /// What works in the slot after it: older processes, survivors of SIGKILL, ones started meanwhile
  left: Vec<HostProcess>,
  checked: bool,
}

/// Stop the processes in `path` that started after `since_ms` and the ones of the run `run` that work there
/// (`workers_of`), leaving its Bazel servers alone, then scan again
fn stop_processes(path: &str, since_ms: u64, run: Option<&str>) -> ProcessStop {
  let scan = ProcessScan::scan();
  if !scan.is_available() {
    return ProcessStop {
      stopped: Vec::new(),
      left: Vec::new(),
      checked: false,
    };
  }
  let after_ms = u64::try_from(START_PRECISION.as_millis()).unwrap_or(0).saturating_add(1);
  let after = UNIX_EPOCH + Duration::from_millis(since_ms.saturating_add(after_ms));
  let runs: Vec<&ProcessInfo> = workers_of(&scan, path, run)
    .into_iter()
    .filter(|process| process.started.is_some())
    .filter(|process| process.started_at().is_some_and(|started| started > after) || run.is_some_and(|run| host_marks::is_of_run(process.pid, run)))
    .collect();
  let running = |process: &ProcessInfo| process.started.is_some_and(|started| is_running(process.pid, Some(started)));
  for process in &runs {
    if running(process) {
      debug!(pid = process.pid, argv = ?process.argv, "stopping a process of the run in its host slot");
      terminate(process.pid);
    }
  }
  wait_while(STOP_WAIT, || runs.iter().any(|process| running(process)));
  for process in runs.iter().filter(|process| running(process)) {
    if let Some(started) = process.started {
      debug!(pid = process.pid, "killing a process of the run that outlived SIGTERM");
      kill(process.pid, started);
    }
  }
  wait_while(KILL_WAIT, || runs.iter().any(|process| running(process)));
  let stopped = runs.iter().filter(|process| !running(process)).map(|process| HostProcess::of(process)).collect();
  let rescan = ProcessScan::scan();
  let left = workers_of(&rescan, path, run).into_iter().map(HostProcess::of).collect();
  ProcessStop { stopped, left, checked: true }
}

/// The processes in `path` but its Bazel servers, which serve only the slot and may stay
fn workers_inside<'a>(scan: &'a ProcessScan, path: &str) -> Vec<&'a ProcessInfo> {
  scan.inside(Path::new(path)).into_iter().filter(|process| process.bazel_workspace().is_none()).collect()
}

/// The processes in `path` (`workers_inside`), and the ones that work in it from another directory: a process whose
/// environment names the run `run` (`host_marks`) and that names a path of the slot in an argument, such as an indexer
/// that detached to `/`. A process without the mark that names the slot (a `du` of a person) is none
fn workers_of<'a>(scan: &'a ProcessScan, path: &str, run: Option<&str>) -> Vec<&'a ProcessInfo> {
  let mut workers = workers_inside(scan, path);
  let Some(run) = run else { return workers };
  let given = Path::new(path);
  let canonical = std::fs::canonicalize(given).unwrap_or_else(|_| given.to_path_buf());
  let inside: HashSet<u32> = workers.iter().map(|process| process.pid).collect();
  workers.extend(
    scan
      .endable()
      .into_iter()
      .filter(|process| !inside.contains(&process.pid) && (process.names(given) || process.names(&canonical)))
      .filter(|process| host_marks::is_of_run(process.pid, run)),
  );
  workers
}

fn wait_while(timeout: Duration, condition: impl Fn() -> bool) {
  let deadline = Instant::now() + timeout;
  while condition() && Instant::now() < deadline {
    std::thread::sleep(Duration::from_millis(50));
  }
}

/// Whether the idle `slot` is due a clean. With `branchdeck.hostSlotMaxSize`: when what the clean rules would free
/// (`CleanMode::Measure`: the stale cargo units and the `delete` paths, not what a clean keeps) passes it, or when the
/// volume has less free space than `branchdeck.leaseMinFree` plus it. Without it: after 50 runs or 7 days, or when the
/// volume has less than `branchdeck.leaseMinFree` and the rules would free something. Only the git of the measure runs
/// here (`tracked_by_rules`); the walk of the sizes is `CleanDue::is_due`, which runs no git
fn clean_due(git_executor: &GitCommandExecutor, slot: &HostSlot, config: &LeaseConfig) -> Result<CleanDue> {
  let max_size = config_size("branchdeck.hostSlotMaxSize", config.host_slot_max_size.as_ref())?;
  let min_free = config_size("branchdeck.leaseMinFree", config.min_free.as_ref())?.unwrap_or(0);
  let available = available_bytes(Path::new(&slot.path));
  let measure = |more_than: u64| -> Result<CleanDue> {
    let rules = read_clean_rules(Path::new(&slot.path))?;
    let tracked = tracked_by_rules(git_executor, &slot.path, &rules);
    Ok(CleanDue::IfFreeing {
      path: slot.path.clone(),
      rules,
      tracked,
      more_than,
    })
  };
  match max_size {
    // with little room, anything the rules free is due: what passes the size frees more than nothing
    Some(max_size) => measure(if available.is_some_and(|available| available < min_free.saturating_add(max_size)) {
      0
    } else {
      max_size
    }),
    None if slot.runs_since_clean >= CLEAN_AFTER_RUNS || now_secs().saturating_sub(slot.cleaned_at) >= CLEAN_AFTER.as_secs() => Ok(CleanDue::Decided(true)),
    None if available.is_some_and(|available| available < min_free) => measure(0),
    None => Ok(CleanDue::Decided(false)),
  }
}

/// What `clean_due` found: due or not, or due when the rules free more than `more_than`, which only their walk tells
enum CleanDue {
  Decided(bool),
  IfFreeing {
    path: String,
    rules: Vec<ParsedRule>,
    tracked: TrackedPaths,
    more_than: u64,
  },
}

impl CleanDue {
  /// Whether the clean is due: the walk of what the rules would free, no git
  fn is_due(&self) -> bool {
    match self {
      Self::Decided(due) => *due,
      Self::IfFreeing { path, rules, tracked, more_than } => {
        debug!(slot = %path, "measuring what the clean rules of the idle host slot would free");
        let freeable: u64 = apply_tracked_rules(path, rules, tracked, CleanMode::Measure)
          .iter()
          .map(|cleaned| cleaned.freed_bytes)
          .sum();
        freeable > *more_than
      }
    }
  }
}

/// Apply the clean rules of the slot's own `.branchdeck.toml`, with `overrides`, to the idle slot `n`: `cleaning`
/// meanwhile, so no run gets it, then idle with its counts reset, and only then is what the rules moved into the trash
/// deleted. `GitUpgrading` while a live process upgrades git
pub fn clean_slot(git_executor: &GitCommandExecutor, params: &HostSlotsParams<'_>, n: u32, overrides: CleanOverrides) -> Result<CleanTarget> {
  clean_core(git_executor, params, n, overrides, Take::Idle)
}

fn clean_core(git_executor: &GitCommandExecutor, params: &HostSlotsParams<'_>, n: u32, overrides: CleanOverrides, take: Take<'_>) -> Result<CleanTarget> {
  let me = Owner::this();
  let slot = params.update(|table| {
    refuse_while_upgrading(table)?;
    let slot = slot_mut(table, n)?;
    let takes = match (&slot.state, take) {
      (HostState::Idle, Take::Idle) => true,
      (HostState::Cleaning(owner), Take::Abandoned) => !owner.is_alive(),
      _ => false,
    };
    if !takes {
      bail!(busy(n, &slot.state));
    }
    slot.state = HostState::Cleaning(me.clone());
    // before the delete, as a give-back moves it before its discard
    slot.generation = slot.generation.saturating_add(1);
    Ok(slot.clone())
  })?;
  let trash = Trash::new(&params.pool().trash_dir());
  let cleaned = read_clean_rules(Path::new(&slot.path)).map(|rules| apply_clean_rules(git_executor, &slot.path, &overrides.apply(rules), CleanMode::Trash(&trash)));
  let mine = |state: &HostState| matches!(state, HostState::Cleaning(owner) if *owner == me);
  let succeeded = cleaned.is_ok();
  let idle = set_state(params, n, mine, |slot| {
    slot.state = HostState::Idle;
    if succeeded {
      slot.runs_since_clean = 0;
      slot.cleaned_at = now_secs();
      slot.returned = None;
    }
  });
  // nothing went into the trash when the rules could not be read
  let mut cleaned = match cleaned {
    Ok(cleaned) => cleaned,
    Err(error) => return idle.and(Err(error)),
  };
  // the slot is idle: a run may have it while the trash is deleted, as a return of the pool deletes it once the slot is
  // free. The trash goes also when the table refused, as the trash of a live agent outlives every sweep
  debug!(slot = %slot.path, "a clean left the host slot idle: deleting its trash");
  let trash_left = trash.empty(&mut cleaned);
  idle?;
  Ok(CleanTarget {
    path: slot.path,
    skipped: None,
    leased_by: None,
    cleaned,
    trash_left,
  })
}

/// `brd lease clean --host`: the clean rules of each idle host slot's own `.branchdeck.toml` with `overrides`, or with
/// `apply` false only measured. A slot that is not idle, or that has a process in it, is skipped with the reason, and
/// every slot while a live process upgrades git, before any git or process scan
pub fn clean_host_slots(git_executor: &GitCommandExecutor, params: &HostSlotsParams<'_>, apply: bool, overrides: CleanOverrides) -> Result<(Vec<CleanTarget>, bool)> {
  let table = params.table().read::<HostSlots>()?;
  let skipped = |path: &str, reason: String| CleanTarget {
    path: path.to_string(),
    skipped: Some(reason),
    leased_by: None,
    cleaned: Vec::new(),
    trash_left: Vec::new(),
  };
  if let Some(command) = live_upgrade(&table) {
    let reason = HostSlotRefusal::GitUpgrading(command.to_string()).to_string();
    let targets = table
      .slots
      .iter()
      .filter(|slot| !slot.path.is_empty())
      .map(|slot| skipped(&slot.path, reason.clone()))
      .collect();
    return Ok((targets, false));
  }
  let scan = ProcessScan::scan();
  let targets = table
    .slots
    .iter()
    .filter(|slot| !slot.path.is_empty())
    .map(|slot| {
      if slot.state != HostState::Idle {
        return skipped(&slot.path, format!("host slot {} is {}", slot.n, describe_state(&slot.state)));
      }
      let processes: Vec<String> = workers_inside(&scan, &slot.path)
        .iter()
        .map(|process| format!("{} ({})", process.name, process.pid))
        .collect();
      if !processes.is_empty() {
        return skipped(&slot.path, format!("processes work in it: {}", processes.join(", ")));
      }
      let cleaned = if apply {
        clean_slot(git_executor, params, slot.n, overrides)
      } else {
        read_clean_rules(Path::new(&slot.path)).map(|rules| CleanTarget {
          path: slot.path.clone(),
          skipped: None,
          leased_by: None,
          cleaned: apply_clean_rules(git_executor, &slot.path, &overrides.apply(rules), CleanMode::Measure),
          trash_left: Vec::new(),
        })
      };
      cleaned.unwrap_or_else(|error| skipped(&slot.path, format!("{error:#}")))
    })
    .collect();
  Ok((targets, scan.is_available()))
}

/// A slot a fill added
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Filled {
  pub n: u32,
  pub path: String,
  /// The get moved a free slot of the pool rather than adding a new one
  pub reused: bool,
}

/// The slots that a fill keeps of `table` at `now_ms`, `(base, max)` its `branchdeck.hostSlots` and
/// `branchdeck.hostSlotsMax`: the live pins and one unpinned slot beside them, at least `base`, at most `max`; a slot
/// past those the table has only while `room` says that the volume has room for that many new ones (`room_for`)
fn sized_count(table: &HostSlots, (base, max): (u32, u32), now_ms: u64, room: impl Fn(u32) -> bool) -> u32 {
  let pins = u32::try_from(table.slots.iter().filter(|slot| slot.live_pin(now_ms).is_some()).count()).unwrap_or(u32::MAX);
  let wanted = pins.saturating_add(1).clamp(base, max);
  // the slots past `base` that the table has already took their room
  let have = u32::try_from(table.slots.len()).unwrap_or(u32::MAX).max(base);
  let mut count = base;
  while count < wanted && (count < have || room(count + 1 - have)) {
    count += 1;
  }
  count
}

/// Whether a volume with `available` free bytes has room for `extra` new slots: each of `reserve` bytes beside the
/// minimum `min_free` and one more reserve, so a new slot never brings the volume to its minimum; a volume whose space
/// is unknown has none
fn room_for(available: Option<u64>, min_free: u64, reserve: u64, extra: u32) -> bool {
  available.is_some_and(|free| free >= min_free.saturating_add(reserve.saturating_mul(u64::from(extra) + 1)))
}

/// A count of the config, `None` when unset
fn config_count(key: &str, value: Option<&String>) -> Result<Option<u32>> {
  value
    .map(|value| {
      value.parse().map_err(|error: std::num::ParseIntError| {
        HostSlotRefusal::InvalidConfig {
          key: key.to_string(),
          value: value.clone(),
          reason: error.to_string(),
        }
        .into()
      })
    })
    .transpose()
}

/// Lease the missing host slots, up to the count of [`sized_count`] (the pins and one beside them, at least
/// `branchdeck.hostSlots`, 4 by default) and never past the limit of the last shrink: each
/// number reserved as `filling` under the lock of the table, then, without it, the gets of the pool with the holders
/// `brd-host/<n>` at the HEAD of the host checkout, detached, side by side: a free slot reused at once, the clones one
/// at a time behind the clones lock; then each idle. A get that fails frees its number, and the first failure is the
/// error; the slots got stay. `progress` hears each step of each get with the number of its slot, from the thread of
/// that get. While a live process upgrades git, it adds none and runs no git: `GitUpgrading`
pub fn fill(git_executor: &GitCommandExecutor, params: &HostSlotsParams<'_>, progress: Option<&(dyn Fn(u32, GetStep) + Sync)>) -> Result<Vec<Filled>> {
  refuse_while_upgrading(&params.table().read()?)?;
  let config = lease_config(git_executor, &params.repository.top_level)?;
  let base = slot_count(&config)?;
  let max = config_count("branchdeck.hostSlotsMax", config.host_slots_max.as_ref())?.unwrap_or(base).max(base);
  let reserve = config_size("branchdeck.hostSlotReserve", config.host_slot_reserve.as_ref())?.unwrap_or(SLOT_RESERVE);
  let min_free = config_size("branchdeck.leaseMinFree", config.min_free.as_ref())?.unwrap_or(0);
  let me = Owner::this();
  let missing: Vec<u32> = params.update(|table| {
    refuse_while_upgrading(table)?;
    let room = table
      .slots
      .iter()
      .find(|slot| !slot.path.is_empty())
      .and_then(|slot| available_bytes(Path::new(&slot.path)))
      .or_else(|| available_bytes(Path::new(&params.repository.git_common_dir)));
    // the pins and one slot beside them, while the volume has room, and never past the limit of a shrink
    let sized = sized_count(table, (base, max), now_ms(), |extra| room_for(room, min_free, reserve, extra));
    let count = table.limit.map_or(sized, |limit| sized.min(limit));
    let have: HashSet<u32> = table.slots.iter().map(|slot| slot.n).collect();
    let missing: Vec<u32> = (1..=count).filter(|n| !have.contains(n)).collect();
    for &n in &missing {
      table.slots.push(HostSlot {
        n,
        lease_id: String::new(),
        path: String::new(),
        used: None,
        runs_since_clean: 0,
        cleaned_at: 0,
        returned: None,
        generation: 0,
        affinity: None,
        pin: None,
        state: HostState::Filling(me.clone()),
      });
    }
    table.slots.sort_by_key(|slot| slot.n);
    Ok(missing)
  })?;
  let mine = |state: &HostState| matches!(state, HostState::Filling(owner) if *owner == me);
  // side by side: a reuse waits for no clone, and the clones lock still makes the clones one at a time
  let gets: Vec<Result<Filled>> = std::thread::scope(|scope| {
    #[expect(clippy::needless_collect, reason = "every get starts before the first one is joined")]
    let gets: Vec<_> = missing
      .iter()
      .map(|&n| scope.spawn(in_current_span(move || fill_one(git_executor, params, n, progress, mine))))
      .collect();
    gets.into_iter().map(|get| get.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic))).collect()
  });
  let mut filled = Vec::new();
  let mut failed = None;
  for get in gets {
    match get {
      Ok(got) => filled.push(got),
      Err(error) => {
        failed.get_or_insert(error);
      }
    }
  }
  failed.map_or(Ok(filled), Err)
}

/// The minimum free space of the volume of the pool, kept by the keeper of the host slots: below
/// `branchdeck.leaseMinFree` it takes the steps a get takes there (`lease::relieve_core`: the trash, the reclaim of the
/// idle leases whose work landed, the trim of every pool of the machine, the shrink, the eviction), so a host that only
/// runs keeps its minimum without a get and without `brd`; a host slot is no idle lease, and the other steps take free
/// slots only. Below it still, the idle host slots of this
/// repository go next (`relieve_host_slots`). `None` when the volume has it, and when `round` took its volume already
/// and no host slot of this repository was relieved: the repositories of a host share one volume, and one relief of the
/// pools serves them all, while each repository relieves its own host slots. Below it after every step,
/// `Relieved::after` is below `Relieved::required`. Above it but below one and a half of it, the relief prunes ahead
/// of it (`Relieved::ahead`): the left trash and the shrink alone, and no host slot, also when the prune ends below the
/// minimum, as the volume of the round had it (`ReliefRound::had_minimum`): the next round runs the whole relief. While a
/// live process upgrades git it runs no git: `GitUpgrading`
pub fn keep_free(git_executor: &GitCommandExecutor, params: &HostSlotsParams<'_>, round: &mut ReliefRound, options: &KeepFreeOptions<'_>) -> Result<Option<Relieved>> {
  refuse_while_upgrading(&params.table().read()?)?;
  let relieved = relieve_core(
    git_executor,
    &LeaseGetParams {
      source: params.repository,
      home: params.home,
      holder: None,
      branch: None,
      at: None,
      min_free: None,
      server_timeout: params.server_timeout,
      bazel: None,
      host_cancel: &HostCancel::of_this_binary(),
      lock_timeout: params.lock_timeout,
      progress: None,
      space: options.space,
      cached_build: options.cached_build,
      queue: QueueTiming::default(),
      proof_deadline: PROOF_DEADLINE,
    },
    round,
    !options.skip_ahead,
  )?;
  if options.skip_host_slots {
    return Ok(relieved);
  }
  let config = lease_config(git_executor, &params.repository.top_level)?;
  let min_free = config_size("branchdeck.leaseMinFree", config.min_free.as_ref())?.unwrap_or(0);
  let available = |path: &Path| options.space.map_or_else(|| available_bytes(path), |space| space(path).map(|space| space.available));
  relieve_host_slots(git_executor, params, (relieved, round), min_free, &available)
}

/// The host slots of one repository for a relief of every pool of a volume (`relieve_across`)
pub struct HostPool<'a> {
  pub git: &'a GitCommandExecutor,
  pub params: HostSlotsParams<'a>,
}

/// What `relieve_across` freed: the slots of each pool by its index in `pools`, and the free bytes of the volume before
/// and after, with the minimum it kept
#[derive(Debug, Default)]
pub struct ReliefAcross {
  pub slots: Vec<(usize, RelievedHostSlot)>,
  pub required: u64,
  pub before: Option<u64>,
  pub after: Option<u64>,
}

/// The idle host slots of every pool of `pools` on one volume relieved while it has less than the largest
/// `branchdeck.leaseMinFree` of them: one by one, the slot used longest ago first whatever its repository, so a burst of
/// one pool empties the coldest slot of the host, never the warm slots of its own pool before the cold ones of another;
/// the slots of live pins after every other, and only below half of that minimum, as a build that fills the volume
/// fails every run of the host. Each relief is `relieve_host_slot`'s, as `relieve_host_slots` takes one pool. The keeper
/// runs it after the steps of the pools (`keep_free` with `skip_host_slots`), with `available` the free bytes of a path
pub fn relieve_across(pools: &[HostPool<'_>], available: &dyn Fn(&Path) -> Option<u64>) -> Result<ReliefAcross> {
  let now = now_ms();
  let mut idle: Vec<(bool, Option<u64>, usize, HostSlot)> = Vec::new();
  let mut required = 0;
  let mut volume = None;
  for (index, pool) in pools.iter().enumerate() {
    let config = lease_config(pool.git, &pool.params.repository.top_level)?;
    required = required.max(config_size("branchdeck.leaseMinFree", config.min_free.as_ref())?.unwrap_or(0));
    let table = pool.params.table().read::<HostSlots>()?;
    if live_upgrade(&table).is_some() {
      continue;
    }
    for slot in table.slots.into_iter().filter(|slot| slot.state == HostState::Idle && !slot.path.is_empty()) {
      volume.get_or_insert_with(|| PathBuf::from(&slot.path));
      idle.push((slot.live_pin(now).is_some(), slot.used, index, slot));
    }
  }
  let Some(volume) = volume.filter(|_| required > 0) else {
    return Ok(ReliefAcross::default());
  };
  let low = || available(&volume).is_some_and(|free| free < required);
  let hard_low = || available(&volume).is_some_and(|free| free < required / 2);
  let mut relief = ReliefAcross {
    required,
    before: available(&volume),
    ..ReliefAcross::default()
  };
  if !low() {
    return Ok(relief);
  }
  idle.sort_by_key(|(pinned, used, index, slot)| (*pinned, *used, *index, slot.n));
  let scan = ProcessScan::scan();
  let mut bases: std::collections::HashMap<usize, Vec<OutputBase>> = std::collections::HashMap::new();
  for (pinned, _, index, slot) in &idle {
    if !low() || (*pinned && !hard_low()) {
      break;
    }
    let pool = &pools[*index];
    // the output bases before any clean: a rule may delete the `bazel-out` links that lead to their root
    let of_pool = bases.entry(*index).or_insert_with(|| Machine::read(pool.params.repository, pool.params.home).bases);
    relief
      .slots
      .push((*index, relieve_host_slot(pool.git, &pool.params, (slot, ReliefRule::of(slot, now)), of_pool, &scan, &low)));
  }
  relief.after = available(&volume);
  Ok(relief)
}

/// How the relief of the keeper runs (`keep_free`)
#[derive(Default)]
pub struct KeepFreeOptions<'a> {
  /// No prune ahead of the minimum: the keeper waits after one that freed nothing, as each free slot was cleaned and
  /// each leased slot pruned, so it does not mark every free slot `cleaning` again once a minute
  pub skip_ahead: bool,
  /// The bytes of the build dirs of the slots of a pool as `disk.json` last measured them, for the order of the leased
  /// slots in a shrink (`pool_disk::cached_build_bytes`); `None`: by `leased_at` alone
  pub cached_build: Option<&'a CachedBuild<'a>>,
  /// The space of the volume of a path; `None`: `free_space::volume_space`. A test tells a volume of its own
  pub space: Option<&'a SpaceOf<'a>>,
  /// No relief of the idle host slots of this repository: the keeper relieves the host slots of every pool of the
  /// volume after the steps of the pools, the coldest first whatever its repository (`relieve_across`)
  pub skip_host_slots: bool,
}

/// The clean rules of each idle host slot of `params` that waited `branchdeck.hostSlotIdleClean` (6 hours without it,
/// `0` never) since its last run gave it back at `now_ms`, with no clean after that run: the keeper's, once a tick. The
/// runs of one session in a row find the slot's caches warm (an A/B's base index, a suite's homes), and a slot that
/// no run took since does not keep them for days. A slot never lent, one with a process of a run in it, and one that is
/// not idle stay as they are; the clean of a slot is `clean_core`'s, as `brd lease clean --host` cleans it. While a
/// live process upgrades git it runs no git and cleans nothing: the tick after the upgrade does
pub fn clean_idle_slots(git_executor: &GitCommandExecutor, params: &HostSlotsParams<'_>, now_ms: u64) -> Result<Vec<CleanTarget>> {
  let table = params.table().read::<HostSlots>()?;
  if refuse_while_upgrading(&table).is_err() {
    return Ok(Vec::new());
  }
  // `returned` is set by a give-back and taken by a clean: a slot with one ran since its last clean. A table of an
  // agent before `returned` has none: there the start of the last lend stands for it, where no clean came after it
  // (`cleaned_at` is in seconds, so a clean in the second of the lend counts as after)
  let since = |slot: &HostSlot| slot.returned.or_else(|| slot.used.filter(|&used| slot.cleaned_at < used / 1000));
  let idle_for = |slot: &HostSlot| since(slot).map(|returned| Duration::from_millis(now_ms.saturating_sub(returned)));
  // a slot of a live pin is hot: its series comes back to it, and only the end of the pin lets it cool
  let candidates: Vec<&HostSlot> = table
    .slots
    .iter()
    .filter(|slot| slot.state == HostState::Idle && !slot.path.is_empty() && since(slot).is_some() && slot.live_pin(now_ms).is_none())
    .collect();
  if candidates.is_empty() {
    return Ok(Vec::new());
  }
  let config = lease_config(git_executor, &params.repository.top_level)?;
  let after = match config.host_slot_idle_clean.as_deref() {
    Some("0") => Duration::ZERO,
    Some(text) => parse_age(text).map_err(|error| anyhow::anyhow!("branchdeck.hostSlotIdleClean: {error:#}"))?,
    None => IDLE_CLEAN_AFTER,
  };
  if after.is_zero() {
    return Ok(Vec::new());
  }
  let scan = ProcessScan::scan();
  let mut cleaned = Vec::new();
  for slot in candidates.into_iter().filter(|slot| idle_for(slot).is_some_and(|idle| idle >= after)) {
    if !workers_inside(&scan, &slot.path).is_empty() {
      continue;
    }
    match clean_core(git_executor, params, slot.n, CleanOverrides::default(), Take::Idle) {
      Ok(target) => cleaned.push(target),
      // a run that took it meanwhile, or rules that cannot be read: the next tick asks again
      Err(error) => debug!(slot = %slot.path, error = %format!("{error:#}"), "cannot clean the idle host slot"),
    }
  }
  Ok(cleaned)
}

/// What the keeper freed in one idle host slot below the minimum free space (`relieve_host_slots`)
#[derive(Debug, Clone)]
pub struct RelievedHostSlot {
  pub n: u32,
  pub path: String,
  /// What its clean rules freed with keep 0 and age 0, as the shrink of a free slot (`shrink::DEEP`)
  pub cleaned: Vec<Cleaned>,
  /// Its Bazel output bases, deleted when the volume was below the minimum after the clean; empty otherwise
  pub output_bases: Vec<RemovedBase>,
  /// Why a step did not run or failed: a process in it, a Bazel server that did not exit, a run that took it meanwhile
  pub error: Option<String>,
  /// The rule that took the slot
  pub rule: ReliefRule,
}

/// The rule of a relief that took an idle host slot (`relieve_host_slots`, `relieve_across`), which the line of the
/// keeper names
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReliefRule {
  /// The idle slot used longest ago that no live pin holds, whatever its repository
  Coldest,
  /// The slot of a live pin, after every other one, as the volume was below half of the minimum
  PinnedBelowHalf,
}

impl ReliefRule {
  /// The rule in words, for the line of the keeper
  pub const fn words(self) -> &'static str {
    match self {
      Self::Coldest => "the coldest idle slot",
      Self::PinnedBelowHalf => "pinned, below half of the minimum",
    }
  }

  fn of(slot: &HostSlot, now_ms: u64) -> Self {
    if slot.live_pin(now_ms).is_some() { Self::PinnedBelowHalf } else { Self::Coldest }
  }
}

impl RelievedHostSlot {
  /// The bytes its clean and the delete of its output bases freed
  pub fn freed_bytes(&self) -> u64 {
    self.cleaned.iter().map(|rule| rule.freed_bytes).sum::<u64>() + self.output_bases.iter().map(|base| base.freed_bytes).sum::<u64>()
  }
}

/// The idle host slots of `params` relieved while the volume of the slots has less than `min_free` after `relieved`
/// (the steps of the pools, `relieve_core`): one by one, the slot used longest ago first (a never lent one before
/// them), as `lend` gives the idle slot used longest ago, so the warm slots of the runs of late go last. In each its
/// clean rules with keep 0 and age 0 (`shrink::DEEP`: the build output of `.branchdeck.toml`, and so every cache the
/// repository puts under a rule), then, below the minimum still, its Bazel output bases with its Bazel servers stopped
/// first (`trim::trash_bases`, as the trim removes a free slot). A slot that is not idle is never touched, nor one with
/// a process of a run in it; a slot stays in the pool: a run gets it again with a cold build. `available` tells the
/// free bytes of a path (`free_space::available_bytes`); without a minimum, or without host slots, `relieved` as it
/// is, and so on a volume that `round` measured above the minimum (`ReliefRound::had_minimum`): a prune ahead that
/// ended below it leaves the host slots to the whole relief of the next round. The answer is `relieved` with
/// `host_slots` and the free space after them, or a relief of its own when the steps of the pools did not run (a round
/// that took the volume already)
pub fn relieve_host_slots(
  git_executor: &GitCommandExecutor,
  params: &HostSlotsParams<'_>,
  (relieved, round): (Option<Relieved>, &ReliefRound),
  min_free: u64,
  available: &dyn Fn(&Path) -> Option<u64>,
) -> Result<Option<Relieved>> {
  if min_free == 0 {
    return Ok(relieved);
  }
  let table = params.table().read::<HostSlots>()?;
  let Some(volume) = table.slots.iter().find(|slot| !slot.path.is_empty()).map(|slot| PathBuf::from(&slot.path)) else {
    return Ok(relieved);
  };
  if round.had_minimum(&volume) {
    return Ok(relieved);
  }
  let low = || available(&volume).is_some_and(|free| free < min_free);
  let before = available(&volume);
  if !low() {
    return Ok(relieved);
  }
  // the idle slots used longest ago first; the slots of live pins after every other, and only below half of the
  // minimum, as a build that fills the volume fails every run of the host
  let now = now_ms();
  let mut idle: Vec<&HostSlot> = table.slots.iter().filter(|slot| slot.state == HostState::Idle && !slot.path.is_empty()).collect();
  idle.sort_by_key(|slot| (slot.live_pin(now).is_some(), slot.used, slot.n));
  let hard_low = || available(&volume).is_some_and(|free| free < min_free / 2);
  // the output bases before any clean: a rule may delete the `bazel-out` links that lead to their root
  let bases = Machine::read(params.repository, params.home).bases;
  let scan = ProcessScan::scan();
  let mut slots = Vec::new();
  for slot in idle {
    if !low() || (slot.live_pin(now).is_some() && !hard_low()) {
      break;
    }
    slots.push(relieve_host_slot(git_executor, params, (slot, ReliefRule::of(slot, now)), &bases, &scan, &low));
  }
  if slots.is_empty() {
    return Ok(relieved);
  }
  let mut relieved = relieved.unwrap_or_else(|| Relieved {
    required: min_free,
    before: before.unwrap_or_default(),
    after: None,
    swept: false,
    reclaimed: Vec::new(),
    trimmed: None,
    shrunk: None,
    evicted: None,
    host_slots: Vec::new(),
    ahead: None,
  });
  relieved.after = available(&volume);
  relieved.host_slots = slots;
  Ok(Some(relieved))
}

/// The relief of the idle host slot `slot` (`relieve_host_slots`): its clean rules with keep 0 and age 0, then, while
/// `low` still, its output bases of `bases`
fn relieve_host_slot(
  git_executor: &GitCommandExecutor,
  params: &HostSlotsParams<'_>,
  (slot, rule): (&HostSlot, ReliefRule),
  bases: &[OutputBase],
  scan: &ProcessScan,
  low: &dyn Fn() -> bool,
) -> RelievedHostSlot {
  let mut relieved = RelievedHostSlot {
    n: slot.n,
    path: slot.path.clone(),
    cleaned: Vec::new(),
    output_bases: Vec::new(),
    error: None,
    rule,
  };
  let workers: Vec<String> = workers_inside(scan, &slot.path)
    .iter()
    .map(|process| format!("{} ({})", process.name, process.pid))
    .collect();
  if !workers.is_empty() {
    relieved.error = Some(format!("processes work in it: {}", workers.join(", ")));
    return relieved;
  }
  match clean_core(git_executor, params, slot.n, DEEP, Take::Idle) {
    Ok(target) => relieved.cleaned = target.cleaned,
    Err(error) => {
      relieved.error = Some(format!("{error:#}"));
      return relieved;
    }
  }
  let slot_bases: Vec<&OutputBase> = bases.iter().filter(|base| base.is_in(Path::new(&slot.path))).collect();
  if slot_bases.is_empty() || !low() {
    return relieved;
  }
  match drop_output_bases(params, slot, &slot_bases, scan) {
    Ok(reports) => relieved.output_bases = reports,
    Err(error) => relieved.error = Some(format!("{error:#}")),
  }
  relieved
}

/// The output bases `bases` of the idle host slot `slot` deleted, `cleaning` meanwhile so no run gets it, its
/// `generation` moved first as a clean moves it: its Bazel servers stopped (`stop_servers`), the bases moved into the
/// trash of the pool (`trim::trash_bases`), the slot idle again, then the trash deleted. A server that does not exit
/// keeps every base, and the slot idle
fn drop_output_bases(params: &HostSlotsParams<'_>, slot: &HostSlot, bases: &[&OutputBase], scan: &ProcessScan) -> Result<Vec<RemovedBase>> {
  let (n, me) = (slot.n, Owner::this());
  params.update(|table| {
    refuse_while_upgrading(table)?;
    let slot = slot_mut(table, n)?;
    if slot.state != HostState::Idle {
      bail!(busy(n, &slot.state));
    }
    slot.state = HostState::Cleaning(me.clone());
    slot.generation = slot.generation.saturating_add(1);
    Ok(())
  })?;
  let mine = |state: &HostState| matches!(state, HostState::Cleaning(owner) if *owner == me);
  // the Bazel servers only, which hold the output bases: with no `[slot]` table the slot has no other server
  let undeclared = SlotConfig::default();
  let (servers, _) = slot_servers(scan, Path::new(&slot.path), &undeclared);
  let ServerStop { running, .. } = stop_servers(&servers.iter().collect::<Vec<_>>(), &undeclared, None, params.server_timeout);
  if !running.is_empty() {
    set_state(params, n, mine, |slot| slot.state = HostState::Idle)?;
    let pids: Vec<String> = running.iter().map(|process| process.pid.to_string()).collect();
    bail!("the Bazel servers {} of {} did not exit: its output bases stay", pids.join(", "), slot.path);
  }
  let trash = Trash::new(&params.pool().trash_dir());
  let mut reports: Vec<RemovedBase> = bases.iter().map(|base| RemovedBase::of(base)).collect();
  let moved = trash_bases(&trash, bases, &mut reports);
  let idle = set_state(params, n, mine, |slot| slot.state = HostState::Idle);
  let paths: Vec<&Path> = moved.iter().map(|(_, path)| path.as_path()).collect();
  for ((index, path), result) in moved.iter().zip(remove_all(&paths)) {
    reports[*index].record(path, result);
  }
  let _ = fs_retry::remove_dir(trash.dir());
  idle?;
  Ok(reports)
}

/// The trim of every pool of the host that `brd-host trim` asks for (`trim::trim_core`, as `brd lease trim` runs it):
/// the free slots past `max_slots`, else `branchdeck.leaseMaxSlots` of each repository, with their Bazel output bases,
/// and the output bases of gone workspaces; `apply` false only says what would go. A host slot is a lease and stays.
/// While a live process upgrades git it runs no git: `GitUpgrading`
pub fn trim(git_executor: &GitCommandExecutor, params: &HostSlotsParams<'_>, max_slots: Option<usize>, apply: bool) -> Result<Trimmed> {
  refuse_while_upgrading(&params.table().read()?)?;
  trim_core(
    git_executor,
    &TrimParams {
      repository: params.repository,
      home: params.home,
      max_slots,
      slots: true,
      apply,
      server_timeout: params.server_timeout,
      bazel: None,
      lock_timeout: params.lock_timeout,
    },
  )
}

/// The get of the host slot `n`, which this fill reserved as `filling` (`mine`), then idle; a get that fails frees the
/// number
fn fill_one(
  git_executor: &GitCommandExecutor,
  params: &HostSlotsParams<'_>,
  n: u32,
  progress: Option<&(dyn Fn(u32, GetStep) + Sync)>,
  mine: impl Fn(&HostState) -> bool,
) -> Result<Filled> {
  let report = |step: GetStep| {
    if let Some(progress) = progress {
      progress(n, step);
    }
  };
  let got = get_host_slot(
    git_executor,
    &LeaseGetParams {
      source: params.repository,
      home: params.home,
      holder: Some(format!("{HOST_HOLDER_PREFIX}{n}")),
      branch: None,
      at: None,
      min_free: None,
      server_timeout: params.server_timeout,
      bazel: None,
      host_cancel: &HostCancel::of_this_binary(),
      lock_timeout: params.lock_timeout,
      progress: Some(&report),
      space: None,
      cached_build: None,
      queue: QueueTiming::default(),
      proof_deadline: PROOF_DEADLINE,
    },
  );
  let got = match got {
    Ok(got) => got,
    Err(error) => {
      params.update(|table| {
        table.slots.retain(|slot| !(slot.n == n && mine(&slot.state)));
        Ok(())
      })?;
      return Err(error);
    }
  };
  let lease_id = got.slot.lease.as_ref().map_or_default(|lease| lease.id.clone());
  let path = got.slot.path.clone();
  set_state(params, n, mine, |slot| {
    slot.lease_id = lease_id;
    slot.path.clone_from(&path);
    slot.cleaned_at = now_secs();
    slot.state = HostState::Idle;
  })?;
  Ok(Filled {
    n,
    path,
    reused: got.created_by.is_none(),
  })
}

/// What a shrink did to a slot
#[derive(Debug, Clone)]
pub struct Shrunk {
  pub n: u32,
  pub path: String,
  pub outcome: ShrinkOutcome,
}

#[derive(Debug, Clone)]
pub enum ShrinkOutcome {
  /// Its lease went back to the pool
  Returned(Box<LeaseReturned>),
  /// It had no lease (a fill that died before its get, a lease that is gone): only its record went
  Dropped,
  /// It stays, and why: a live run has it, a process works in it, the return refused
  Refused(String),
}

/// Give the host slots past `keep` back to the pool, and keep the table at most at `keep` (`limit`), so a running fill
/// adds none of them again. A slot is taken when it is idle, in quarantine, or abandoned by its process, also without a
/// running agent; a slot that a live run has, or that a live process prepares, cleans or gives back, is
/// refused. Each taken slot: a process in it refuses it (none is signalled: it is older than any lend), its changes are
/// discarded, it is checked out at the commit it was leased at, which `unlanded_commits` counts as landed, so the
/// snapshot commits of the runs never refuse it, and its lease goes back through the return of the pool, with its clean
/// rules. A slot the return refuses stays idle. What the returns moved into the trash is deleted once, after the last
/// slot. While a live process upgrades git, the limit is set and each slot past it is refused with `GitUpgrading`
pub fn shrink(git_executor: &GitCommandExecutor, params: &HostSlotsParams<'_>, keep: u32) -> Result<Vec<Shrunk>> {
  let me = Owner::this();
  let taken: Vec<Result<HostSlot, Shrunk>> = params.update(|table| {
    table.limit = Some(keep);
    table.limit_at_ms = Some(now_ms());
    let upgrading = live_upgrade(table).map(|command| HostSlotRefusal::GitUpgrading(command.to_string()).to_string());
    Ok(
      table
        .slots
        .iter_mut()
        .filter(|slot| slot.n > keep)
        .map(|slot| {
          if let Some(reason) = &upgrading {
            return Err(Shrunk {
              n: slot.n,
              path: slot.path.clone(),
              outcome: ShrinkOutcome::Refused(reason.clone()),
            });
          }
          let free = matches!(slot.state, HostState::Idle | HostState::Quarantined { .. }) || is_abandoned(&slot.state);
          if !free {
            return Err(Shrunk {
              n: slot.n,
              path: slot.path.clone(),
              outcome: ShrinkOutcome::Refused(busy(slot.n, &slot.state).to_string()),
            });
          }
          let before = slot.clone();
          slot.state = HostState::Shrinking(me.clone());
          Ok(before)
        })
        .collect(),
    )
  })?;
  let mine = |state: &HostState| matches!(state, HostState::Shrinking(owner) if *owner == me);
  let trash = Trash::new(&params.pool().trash_dir());
  let mut shrunk = Vec::new();
  for slot in taken {
    let slot = match slot {
      Ok(slot) => slot,
      Err(refused) => {
        shrunk.push(refused);
        continue;
      }
    };
    let outcome = match return_slot(git_executor, params, &slot.path, &slot.lease_id, &trash) {
      Ok(Some(returned)) => ShrinkOutcome::Returned(Box::new(returned)),
      Ok(None) => ShrinkOutcome::Dropped,
      Err(error) => ShrinkOutcome::Refused(format!("{error:#}")),
    };
    let recorded = params.update(|table| {
      match outcome {
        ShrinkOutcome::Refused(_) => {
          if let Some(record) = table.slots.iter_mut().find(|record| record.n == slot.n && mine(&record.state)) {
            record.state = HostState::Idle;
          }
        }
        _ => table.slots.retain(|record| !(record.n == slot.n && mine(&record.state))),
      }
      Ok(())
    });
    shrunk.push(Shrunk {
      n: slot.n,
      path: slot.path,
      outcome,
    });
    if let Err(error) = recorded {
      empty_trash(&trash, shrunk.iter_mut().map(|slot| &mut slot.outcome));
      return Err(error);
    }
    debug!(n = slot.n, "a shrink is done with the host slot");
  }
  // every returned slot is free: the delete of their build output keeps no slot waiting
  debug!(slots = shrunk.len(), "deleting the trash of the shrink");
  empty_trash(&trash, shrunk.iter_mut().map(|slot| &mut slot.outcome));
  Ok(shrunk)
}

/// Delete what the returns of `outcomes` moved into `trash`, each counted in its rules (`trash_left` of its return)
fn empty_trash<'a>(trash: &Trash, outcomes: impl Iterator<Item = &'a mut ShrinkOutcome>) {
  let mut emptied = false;
  for outcome in outcomes {
    if let ShrinkOutcome::Returned(returned) = outcome {
      returned.trash_left = trash.empty(&mut returned.cleaned);
      emptied = true;
    }
  }
  if !emptied {
    // what a return moved in before it failed (its seeded paths)
    trash.empty(&mut []);
  }
}

/// Lift the limit of the last shrink (`None`), or set one
pub fn set_limit(params: &HostSlotsParams<'_>, limit: Option<u32>) -> Result<()> {
  params.update(|table| {
    table.limit = limit;
    table.limit_at_ms = limit.map(|_| now_ms());
    Ok(())
  })
}

/// Whether no process acts on a slot in `state` any more: a lend, a fill, a give-back, a clean or a shrink of a gone
/// process
pub fn is_abandoned(state: &HostState) -> bool {
  match state {
    HostState::Idle | HostState::Quarantined { .. } => false,
    HostState::Lent(lent) => !is_running(lent.pid, lent.process_started),
    HostState::Filling(owner) | HostState::Cleaning(owner) | HostState::Shrinking(owner) | HostState::GivingBack { owner, .. } => !owner.is_alive(),
  }
}

/// The return of the host slot at `path` with the lease `lease_id` to the pool: `None` when the pool has no such lease
/// (only the record is left). Its one `status` is this one: the return of the pool runs none after it. What the return
/// removes goes into `trash`, which the caller deletes once the slot is free (`empty_trash`)
fn return_slot(git_executor: &GitCommandExecutor, params: &HostSlotsParams<'_>, path: &str, lease_id: &str, trash: &Trash) -> Result<Option<LeaseReturned>> {
  if lease_id.is_empty() {
    return Ok(None);
  }
  let store = params.pool().read()?;
  let Some(lease) = store
    .slots
    .iter()
    .filter(|slot| slot.path == path)
    .find_map(|slot| slot.lease.clone().filter(|lease| lease.id == lease_id))
  else {
    return Ok(None);
  };
  let scan = ProcessScan::scan();
  let workers = workers_inside(&scan, path);
  if !workers.is_empty() {
    bail!(LeaseRefusal::SlotBusy {
      path: path.to_string(),
      processes: workers.iter().map(|process| BusyProcess::of(process)).collect(),
    });
  }
  let config = lease_config(git_executor, path)?;
  if !slot_changes(git_executor, path, config.untracked, SlotDaemon::Repository)?.is_empty() {
    discard_slot_changes(git_executor, path, config.untracked)?;
  }
  move_reused_slot(
    git_executor,
    path,
    &lease.source_head,
    (config.workers, SlotDaemon::Repository),
    &|step| debug!(slot = %path, %step, "a shrink"),
  )?;
  let workspace = RepositoryDirs {
    top_level: path.to_string(),
    git_dir: linked_worktree(Path::new(path)).map_or_default(|worktree| display_path(&worktree.git_dir)),
    git_common_dir: params.repository.git_common_dir.clone(),
  };
  let returned = return_host_slot(
    git_executor,
    &LeaseReturnParams {
      workspace: &workspace,
      lease_id: Some(lease_id),
      find_by_lease_id: false,
      confirm_preserved: false,
      stop_own: false,
      server_timeout: params.server_timeout,
      bazel: None,
      host_cancel: &HostCancel::of_this_binary(),
      clean: Some(CleanOverrides::default()),
      lock_timeout: params.lock_timeout,
      cargo_lock_wait: RETURN_CARGO_LOCK_WAIT,
      picked: &[],
      // a host slot deletes the trash of the shrink itself, once its last slot is back
      trash_sweeper: &TrashSweeper::NONE,
    },
    &config,
    trash,
  )?;
  Ok(Some(returned))
}

/// What `reclaim` did to a slot
#[derive(Debug, Clone)]
pub struct Reclaimed {
  pub n: u32,
  pub action: ReclaimAction,
  /// Why the action failed; the slot is taken up again by the next `reclaim`
  pub error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReclaimAction {
  /// The record of a fill that died before its get went
  DroppedFill,
  /// An abandoned lend or give-back was given back
  GaveBack,
  /// The quarantine ended: its processes were gone, and the slot was given back (or stays in quarantine with the
  /// processes it has now)
  Requarantined,
  /// An abandoned clean ran again
  Cleaned,
  /// An abandoned shrink, or a lease `brd-host/<n>` the table does not name (a fill that died after its get), went back
  /// to the pool
  Returned,
}

/// Take up what no process acts on, a tick of the keeper of the host agent (every 60 s), and in its absence of any
/// command of the host slots: the tickets of gone processes leave the queue; the record of a fill that died before its
/// get goes; an abandoned lend or give-back is given back; a slot in quarantine whose processes are gone is given back;
/// an abandoned clean runs again; an abandoned shrink returns its slot; a `ready` lease of the holder `brd-host/<n>`
/// that the table does not name, and whose number no live fill holds, goes back to the pool. The steps on the slots run
/// side by side, each on a slot of its own. While a live process upgrades git, each step but the first two is skipped:
/// its `error` is `GitUpgrading`, and a later `reclaim` takes it up again
pub fn reclaim(git_executor: &GitCommandExecutor, params: &HostSlotsParams<'_>) -> Result<Vec<Reclaimed>> {
  let table = params.update(|table| {
    table.queue.retain(|ticket| is_running(ticket.pid, ticket.process_started));
    let dead_fills: HashSet<u32> = table
      .slots
      .iter()
      .filter(|slot| matches!(&slot.state, HostState::Filling(owner) if !owner.is_alive()))
      .map(|slot| slot.n)
      .collect();
    table.slots.retain(|slot| !dead_fills.contains(&slot.n));
    Ok((table.clone(), dead_fills))
  });
  let (table, dead_fills) = table?;
  let mut reclaimed: Vec<Reclaimed> = dead_fills
    .into_iter()
    .map(|n| Reclaimed {
      n,
      action: ReclaimAction::DroppedFill,
      error: None,
    })
    .collect();
  let mut steps: Vec<(u32, ReclaimAction, ReclaimStep)> = Vec::new();
  for slot in &table.slots {
    if let Some((n, take, action)) = abandoned_give_back(slot) {
      steps.push((n, action, ReclaimStep::GiveBack(take)));
      continue;
    }
    match &slot.state {
      HostState::Cleaning(_) if is_abandoned(&slot.state) => steps.push((slot.n, ReclaimAction::Cleaned, ReclaimStep::Clean)),
      HostState::Shrinking(_) if is_abandoned(&slot.state) => steps.push((slot.n, ReclaimAction::Returned, ReclaimStep::Shrink)),
      _ => {}
    }
  }
  let named: HashSet<&str> = table.slots.iter().map(|slot| slot.lease_id.as_str()).collect();
  let filling: HashSet<u32> = table.slots.iter().filter(|slot| matches!(slot.state, HostState::Filling(_))).map(|slot| slot.n).collect();
  let store = params.pool().read()?;
  for slot in &store.slots {
    let Some(lease) = slot.lease.as_ref().filter(|lease| lease.state == LeaseState::Ready && !named.contains(lease.id.as_str())) else {
      continue;
    };
    let Some(n) = lease.holder.strip_prefix(HOST_HOLDER_PREFIX).and_then(|n| n.parse::<u32>().ok()) else {
      continue;
    };
    if filling.contains(&n) {
      continue;
    }
    let step = ReclaimStep::ReturnLease {
      path: slot.path.clone(),
      lease_id: lease.id.clone(),
      holder: lease.holder.clone(),
    };
    steps.push((n, ReclaimAction::Returned, step));
  }
  // side by side: each step acts on a slot of its own under the CAS of its state, and a give-back may wait 12 s for the
  // processes of its run
  std::thread::scope(|scope| {
    // every step starts before the first one is joined
    let running: Vec<_> = steps
      .into_iter()
      .map(|(n, action, step)| (n, action, scope.spawn(in_current_span(move || step.run(git_executor, params, n)))))
      .collect();
    for (n, action, step) in running {
      let result = step.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic));
      reclaimed.push(Reclaimed {
        n,
        action,
        error: result.err().map(|error| format!("{error:#}")),
      });
    }
  });
  Ok(reclaimed)
}

/// What `reclaim` does to one slot
enum ReclaimStep {
  /// An abandoned lend or give-back, or a quarantine whose processes are gone (`abandoned_give_back`)
  GiveBack(Take<'static>),
  /// An abandoned clean
  Clean,
  /// An abandoned shrink
  Shrink,
  /// The `ready` lease `lease_id` of `holder` at `path`, which the table does not name
  ReturnLease { path: String, lease_id: String, holder: String },
}

impl ReclaimStep {
  fn run(self, git_executor: &GitCommandExecutor, params: &HostSlotsParams<'_>, n: u32) -> Result<()> {
    match self {
      Self::GiveBack(take) => give_back_core(git_executor, params, n, take).map(drop),
      Self::Clean => clean_core(git_executor, params, n, CleanOverrides::default(), Take::Abandoned).map(drop),
      Self::Shrink => shrink_one(git_executor, params, n),
      Self::ReturnLease { path, lease_id, holder } => {
        let trash = Trash::new(&params.pool().trash_dir());
        let returned = HostUser::unless_upgrading(Path::new(&params.repository.git_common_dir), params.lock_timeout).and_then(|_user| {
          warn!(slot = %path, %holder, "returning a host slot lease that the table does not name");
          return_slot(git_executor, params, &path, &lease_id, &trash)
        });
        let mut outcome = returned.map(|returned| returned.map(|returned| ShrinkOutcome::Returned(Box::new(returned))));
        empty_trash(&trash, outcome.iter_mut().flatten());
        outcome.map(drop)
      }
    }
  }
}

/// The give-back that `slot` is due, as `reclaim` records it, when no process acts on it: an abandoned lend or
/// give-back, or a quarantine whose processes are gone. A waiting lend (`lend_waiting`) runs it too
fn abandoned_give_back(slot: &HostSlot) -> Option<(u32, Take<'static>, ReclaimAction)> {
  match &slot.state {
    HostState::Lent(_) | HostState::GivingBack { .. } if is_abandoned(&slot.state) => Some((slot.n, Take::Abandoned, ReclaimAction::GaveBack)),
    HostState::Quarantined { processes } if !processes.iter().any(HostProcess::is_running) => Some((slot.n, Take::Quarantined, ReclaimAction::Requarantined)),
    _ => None,
  }
}

/// The shrink of one slot that a dead shrink left
fn shrink_one(git_executor: &GitCommandExecutor, params: &HostSlotsParams<'_>, n: u32) -> Result<()> {
  let me = Owner::this();
  let slot = params.update(|table| {
    refuse_while_upgrading(table)?;
    let slot = slot_mut(table, n)?;
    if !matches!(&slot.state, HostState::Shrinking(owner) if !owner.is_alive()) {
      bail!(busy(n, &slot.state));
    }
    slot.state = HostState::Shrinking(me.clone());
    Ok(slot.clone())
  })?;
  let trash = Trash::new(&params.pool().trash_dir());
  let returned = return_slot(git_executor, params, &slot.path, &slot.lease_id, &trash);
  let mine = |state: &HostState| matches!(state, HostState::Shrinking(owner) if *owner == me);
  let recorded = params.update(|table| {
    if returned.is_ok() {
      table.slots.retain(|record| !(record.n == n && mine(&record.state)));
    } else if let Some(record) = table.slots.iter_mut().find(|record| record.n == n && mine(&record.state)) {
      record.state = HostState::Idle;
    }
    Ok(())
  });
  let mut outcome = returned.map(|returned| returned.map(|returned| ShrinkOutcome::Returned(Box::new(returned))));
  empty_trash(&trash, outcome.iter_mut().flatten());
  recorded?;
  outcome.map(drop)
}

#[cfg(test)]
#[path = "table_wake_test.rs"]
mod table_wake_test;
