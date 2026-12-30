//! The durations that a process test shortens through the environment, and the hold of a follow. Each duration
//! variable holds milliseconds. Without a variable, the agent uses the value of the protocol

use host_link::proto::{
  HEARTBEAT_SECONDS, OBJECTS_STALL_SECONDS, OBJECTS_WAIT_SECONDS, PACK_STALL_SECONDS, PACK_WAIT_SECONDS, UPGRADE_DRAIN_SECONDS, UPGRADE_WATCHDOG_SECONDS, WATCH_SECONDS,
};
use std::path::PathBuf;
use std::time::Duration;

/// How long after the SIGINT of a cancel the processes of the command group that started as it came get it again, and
/// the time between the looks after it for a process that started a program since a SIGINT reached it
/// (`supervise::interrupt_again`): `BD_HOST_TEST_INTERRUPT_REPEAT_MS`, else 1 s
pub(crate) fn interrupt_repeat() -> Duration {
  from_env("BD_HOST_TEST_INTERRUPT_REPEAT_MS", Duration::from_secs(1))
}

/// How long an interrupted command group has before SIGKILL: `BD_HOST_TEST_GRACE_MS`, else 120 s
pub(crate) fn grace() -> Duration {
  from_env("BD_HOST_TEST_GRACE_MS", Duration::from_secs(120))
}

/// The total deadline of a TLS handshake: `BD_HOST_TEST_HANDSHAKE_MS`, else 3 s
pub(crate) fn handshake() -> Duration {
  from_env("BD_HOST_TEST_HANDSHAKE_MS", Duration::from_secs(3))
}

/// How often a waiting request or a quiet follow sends a heartbeat: `BD_HOST_TEST_HEARTBEAT_MS`, else
/// [`HEARTBEAT_SECONDS`]
pub(crate) fn heartbeat() -> Duration {
  from_env("BD_HOST_TEST_HEARTBEAT_MS", Duration::from_secs(HEARTBEAT_SECONDS))
}

/// The longest time between two replies of a watch of a run (`Request::Watch`): `BD_HOST_TEST_WATCH_EVERY_MS`, else
/// [`WATCH_SECONDS`]
pub(crate) fn watch_every() -> Duration {
  from_env("BD_HOST_TEST_WATCH_EVERY_MS", Duration::from_secs(WATCH_SECONDS))
}

/// How old the last contact of a client with a run may be before a new one writes it again (`RunDir::note_contact`): a
/// watch notes one every 5 s, a follow every second, so the file changes at most twice a minute:
/// `BD_HOST_TEST_CONTACT_EVERY_MS`, else 30 s
pub(crate) fn contact_every() -> Duration {
  from_env("BD_HOST_TEST_CONTACT_EVERY_MS", Duration::from_secs(30))
}

/// How late a heartbeat may go out before the agent logs it (`serve::note_heartbeat`): `BD_HOST_TEST_LATE_HEARTBEAT_MS`,
/// else 30 s
pub(crate) fn late_heartbeat() -> Duration {
  from_env("BD_HOST_TEST_LATE_HEARTBEAT_MS", Duration::from_secs(30))
}

/// How often a run that waits for a host slot or for the heavy turn says its line: `BD_HOST_TEST_WAIT_PROGRESS_MS`, else
/// once a minute (`lease_pool::host_slots::WAIT_PROGRESS`)
pub(crate) fn wait_progress() -> Duration {
  from_env("BD_HOST_TEST_WAIT_PROGRESS_MS", lease_pool::host_slots::WAIT_PROGRESS)
}

/// How often the supervisor samples the cores of the command of a run (`cores::Sampler`): `BD_HOST_TEST_SAMPLE_MS`, else
/// 10 s
pub(crate) fn sample_every() -> Duration {
  from_env("BD_HOST_TEST_SAMPLE_MS", Duration::from_secs(10))
}

/// The shortest command whose cores count for its measures: `BD_HOST_TEST_MIN_WALL_MS`, else
/// `lease_pool::host_cores::MIN_WALL` (10 s)
pub(crate) fn min_wall() -> Duration {
  from_env("BD_HOST_TEST_MIN_WALL_MS", lease_pool::host_cores::MIN_WALL)
}

/// The cores of the host that a process test gives the heavy turn in place of the setting and of the system:
/// `BD_HOST_TEST_CORES`
pub(crate) fn cores() -> Option<u32> {
  std::env::var("BD_HOST_TEST_CORES").ok()?.parse().ok().filter(|cores| *cores > 0)
}

/// The cores the heavy turn assumes of a run without a measure that a process test gives in place of the setting:
/// `BD_HOST_TEST_UNMEASURED_CORES`, 0 for none, so such a run takes the whole host as before
pub(crate) fn unmeasured_cores() -> Option<f64> {
  std::env::var("BD_HOST_TEST_UNMEASURED_CORES").ok()?.parse().ok()
}

/// How often `serve` samples the busy cores of the host for the heavy turn: `BD_HOST_TEST_HOST_SAMPLE_MS`, else 2 s;
/// `None` for 0, as the process tests of `serve` run on a host that their own suite keeps busy
pub(crate) fn host_sample_every() -> Option<Duration> {
  Some(from_env("BD_HOST_TEST_HOST_SAMPLE_MS", Duration::from_secs(2))).filter(|every| !every.is_zero())
}

/// How long the new runs that are not heavy wait for an exclusive run that drains the host, from the start of the drain:
/// `BD_HOST_TEST_DRAIN_BAR_MS`, else [`lease_pool::host_turn::DRAIN_BAR`] (5 min)
pub(crate) fn drain_bar() -> Duration {
  from_env("BD_HOST_TEST_DRAIN_BAR_MS", lease_pool::host_turn::DRAIN_BAR)
}

/// How often the sampler of the host writes a minute of the series of the heavy turn
/// (`lease_pool::host_series::EVERY`)
pub(crate) fn series_every() -> Duration {
  from_env("BD_HOST_TEST_SERIES_MS", lease_pool::host_series::EVERY)
}

/// How long a heavy run waits for the heavy turn of the host: `BD_HOST_TEST_HEAVY_WAIT_MS`, else 2 h
pub(crate) fn heavy_wait() -> Duration {
  from_env("BD_HOST_TEST_HEAVY_WAIT_MS", Duration::from_hours(2))
}

/// The directory that a process test gives the background runs in place of the group of the unit (`background::Groups`):
/// `BD_HOST_TEST_GROUPS`
pub(crate) fn groups() -> Option<PathBuf> {
  std::env::var_os("BD_HOST_TEST_GROUPS").map(PathBuf::from)
}

/// How long the command of a run that is not heavy may run before the supervisor interrupts it and the run ends with
/// `light_timeout`, so a run that holds a slot of the host without the heavy turn gives it back:
/// `BD_HOST_TEST_LIGHT_MAX_MS`, else [`LIGHT_MAX`]
pub(crate) fn light_max() -> Duration {
  from_env("BD_HOST_TEST_LIGHT_MAX_MS", LIGHT_MAX)
}

/// The longest command of a run that is not heavy: 2 h. Of the 2 001 runs that are not heavy in the history of the Studio up to
/// 2026-12-02 the longest command ran 80 min, and none ran 2 h, while two diagnostic `find` runs of 2026-12-01 held two of
/// the four slots of accio for more than 5 h at 0 cores
pub(crate) const LIGHT_MAX: Duration = Duration::from_hours(2);

/// How long a run waits for the pack of its commit: `BD_HOST_TEST_PACK_WAIT_MS`, else [`PACK_WAIT_SECONDS`]
pub(crate) fn pack_wait() -> Duration {
  from_env("BD_HOST_TEST_PACK_WAIT_MS", Duration::from_secs(PACK_WAIT_SECONDS))
}

/// How long a run waits for the next chunk of its pack: `BD_HOST_TEST_PACK_STALL_MS`, else [`PACK_STALL_SECONDS`]
pub(crate) fn pack_stall() -> Duration {
  from_env("BD_HOST_TEST_PACK_STALL_MS", Duration::from_secs(PACK_STALL_SECONDS))
}

/// How long a run waits for the objects of its artifact set in all: `BD_HOST_TEST_OBJECTS_WAIT_MS`, else
/// [`OBJECTS_WAIT_SECONDS`]
pub(crate) fn objects_wait() -> Duration {
  from_env("BD_HOST_TEST_OBJECTS_WAIT_MS", Duration::from_secs(OBJECTS_WAIT_SECONDS))
}

/// How long a run waits without a new object of its set or a chunk of one: `BD_HOST_TEST_OBJECTS_STALL_MS`, else
/// [`OBJECTS_STALL_SECONDS`]
pub(crate) fn objects_stall() -> Duration {
  from_env("BD_HOST_TEST_OBJECTS_STALL_MS", Duration::from_secs(OBJECTS_STALL_SECONDS))
}

/// The shortest time between two notes of the chunks of a pack, which keep the wait of its run alive:
/// `BD_HOST_TEST_PACK_PROGRESS_MS`, else 1 s
pub(crate) fn pack_progress_every() -> Duration {
  from_env("BD_HOST_TEST_PACK_PROGRESS_MS", Duration::from_secs(1))
}

/// How long a run waits for its pack before it says so: `BD_HOST_TEST_PACK_SAY_MS`, else 1 s
pub(crate) fn pack_wait_say() -> Duration {
  from_env("BD_HOST_TEST_PACK_SAY_MS", Duration::from_secs(1))
}

/// How long the processes that a command left in its group have after SIGTERM, before SIGKILL:
/// `BD_HOST_TEST_GROUP_TERM_MS`, else 5 s
pub(crate) fn group_term_wait() -> Duration {
  from_env("BD_HOST_TEST_GROUP_TERM_MS", Duration::from_secs(5))
}

/// How long a group whose command ended can take to empty and still count as empty: `BD_HOST_TEST_GROUP_SETTLE_MS`,
/// else 500 ms
pub(crate) fn group_settle() -> Duration {
  from_env("BD_HOST_TEST_GROUP_SETTLE_MS", Duration::from_millis(500))
}

/// The pause of a wait for a change of the run files without a kqueue: `BD_HOST_TEST_WATCH_POLL_MS`, else 200 ms
pub(crate) fn watch_poll() -> Duration {
  from_env("BD_HOST_TEST_WATCH_POLL_MS", Duration::from_millis(200))
}

/// The longest wait of a follow for a change of the run files. A run that lost its supervisor changes no file, so this
/// bounds the time until the follow ends it: `BD_HOST_TEST_FOLLOW_RECHECK_MS`, else 1 s
pub(crate) fn follow_recheck() -> Duration {
  from_env("BD_HOST_TEST_FOLLOW_RECHECK_MS", Duration::from_secs(1))
}

/// How long an upgraded `serve` waits for its other requests before it exits: `BD_HOST_TEST_UPGRADE_DRAIN_MS`, else
/// [`UPGRADE_DRAIN_SECONDS`]
pub(crate) fn upgrade_drain() -> Duration {
  from_env("BD_HOST_TEST_UPGRADE_DRAIN_MS", Duration::from_secs(UPGRADE_DRAIN_SECONDS))
}

/// How long the watchdog of an upgrade waits for the new binary to listen, after the drain:
/// `BD_HOST_TEST_UPGRADE_WAIT_MS`, else [`UPGRADE_WATCHDOG_SECONDS`]
pub(crate) fn upgrade_wait() -> Duration {
  from_env("BD_HOST_TEST_UPGRADE_WAIT_MS", Duration::from_secs(UPGRADE_WATCHDOG_SECONDS))
}

/// A file that holds each answer of `Request::Runs` while it exists, as a read of a slow disk under load would:
/// `BD_HOST_TEST_RUNS_HOLD`. A test holds it to check that the heartbeats of a follow beside it go on
pub(crate) fn runs_hold() -> Option<PathBuf> {
  std::env::var_os("BD_HOST_TEST_RUNS_HOLD").map(PathBuf::from)
}

/// The worker threads of the runtime of `serve`: `BD_HOST_TEST_WORKERS`, else one per core. A test of a stalled request
/// takes one, so a request that held a worker would hold every other connection too
pub(crate) fn workers() -> Option<usize> {
  std::env::var("BD_HOST_TEST_WORKERS")
    .ok()
    .and_then(|workers| workers.parse().ok())
    .filter(|&workers| workers > 0)
}

/// A file that holds a follow before each read of the run files while it exists: `BD_HOST_TEST_FOLLOW_HOLD`. A test
/// holds the follow thread with it to check that the heartbeats go on
pub(crate) fn follow_hold() -> Option<PathBuf> {
  std::env::var_os("BD_HOST_TEST_FOLLOW_HOLD").map(PathBuf::from)
}

/// The deadline of the `version` call of a staged binary: `BD_HOST_TEST_SELF_CHECK_MS`, else 10 s
pub(crate) fn self_check() -> Duration {
  from_env("BD_HOST_TEST_SELF_CHECK_MS", Duration::from_secs(10))
}

/// How often the keeper of the host slots wakes without a start: `BD_HOST_TEST_KEEPER_MS`, else 60 s
pub(crate) fn keeper_tick() -> Duration {
  from_env("BD_HOST_TEST_KEEPER_MS", Duration::from_secs(60))
}

/// Whether the keeper logs a line per round with what it did about each fill and the relief: `BD_HOST_TEST_KEEPER_ROUNDS`.
/// A test of a backoff waits for the round that held a fill or the relief back
pub(crate) fn keeper_rounds() -> bool {
  std::env::var_os("BD_HOST_TEST_KEEPER_ROUNDS").is_some()
}

fn from_env(name: &str, default: Duration) -> Duration {
  std::env::var(name).ok().and_then(|value| value.parse().ok()).map_or(default, Duration::from_millis)
}
