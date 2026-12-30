//! The heavy turn of the host for the heavy runs (`lease_pool::host_turn`; openspec/specs/cli/host/spec.md, "serve: Heavy
//! runs share the cores of the host by their measure"; docs/design/host-runs.md, "Heavy runs"). The table is
//! `~/.cache/brd-host/heavy/turn.json`, one for every repository of the host, in a directory of its own, so the watch
//! of a wait sees no event of the logs of the runs; `cores.json` beside it holds the measures of the commands
//! (`lease_pool::host_cores`).
//!
//! - A supervisor of a heavy run takes its cores of the turn before its lend ([`take`], with its own pid: they last as
//!   long as the supervisor), expecting what the last runs of its command used, read again at each look (the key
//!   `host_link::heavy::measure_key`, without the paths of the directories that the run fetches). Its wait is the wait
//!   for a host slot ([`slots::wait_in_looks`]): looks of 2 s, so a cancel ends it, one watch of the table for the whole
//!   wait, and the line of the wait once a minute (`lease_pool::host_runs::turn_line`). A look that finds the lock of
//!   the table held for 2 s by another process costs the look, not the run: the run keeps its place and says so.
//! - A run new to the queue supersedes the runs that wait there with its checkout and its command
//!   (`lease_pool::host_turn::join`, the key `host_link::heavy::run_key`) and says so, and names the other runs of its
//!   checkout that wait ([`joined_lines`]); a superseded run learns the later one at its next look, and its supervisor
//!   ends it with `superseded` ([`superseded_message`]). A short run, by the walls of the last passed runs of its
//!   command (`lease_pool::host_cores::passed_wall`, read once before its first ask), joins ahead of the runs it may
//!   pass (`lease_pool::host_turn::place`) and names them.
//! - `brd-host withdraw` takes a run of the queue out of it for its checkout ([`withdraw`],
//!   `lease_pool::host_turn::withdraw`), so a gate whose head turned stale stops waiting before the new head is gated;
//!   its supervisor ends it with `withdrawn` at its next look ([`withdrawn_message`]). A run that took the turn stays.
//! - Each sample of the command of a run, heavy or not, notes its live cores in the table ([`note_use`]), and the end
//!   of its command adds its measure to the measures of the command, and its wall to the walls of the passed runs when
//!   its exit was 0 ([`record`]).
//! - On every way out, after the give-back of its slot, the supervisor of every run leaves the turn ([`leave`]): it
//!   gives its cores back, or its entry leaves the queue or the runs that are not heavy.
//! - `Reply::Runs` carries the table without the gone runs ([`live`]), and `brd-host runs` says it ([`lines`])

use crate::files::{open_private, private_dir};
use crate::home::Home;
use crate::run::epoch_ms;
use crate::slots::{self, Look};
use crate::tuning;
use history_rewrite::repository_lock::RepositoryLocked;
use host_link::heavy::{measure_key, program_key, run_key};
use host_link::proto::{Reply, RunSpec};
use host_link::refusal::{Code, Refusal};
use lease_pool::host_cores::{Expected, Measure, MeasureKeys, MeasureOf};
use lease_pool::host_runs::{NEVER_MEASURED, holds_text, passed_text, passes_text, run_of_repo, span, span_since, turn_line};
use lease_pool::host_turn::{
  Bar, Expectation, GroupMark, HeadDrain, Joined, LOAD_BOUND, LightEntry, Need, PASS_BUDGET, Prioritized, Priority, RECHECK, RunMark, TURN_PASS_BUDGET, TurnAnswer, TurnEntry,
  TurnParams, TurnQueue, TurnRequest, UseNote, WithdrawAsk, Withdrawal, Withdrew, join, read_live, take_waiting, watch,
};
use serde::Deserialize;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::path::Path;
use std::time::{Duration, Instant, SystemTime};
use sync_utils::cores::Cores;
use sync_utils::process_scan::process_started;

/// The wait for the lock of the table of the heavy turn
const LOCK_TIMEOUT: Duration = Duration::from_secs(60);

/// The wait for the lock of the table at one look of a wait for the turn: a lock that another process holds longer
/// costs the look, not the run, which keeps its place and looks again ([`take`])
const LOOK_LOCK_TIMEOUT: Duration = Duration::from_secs(2);

fn params(dir: &Path, cores: u32) -> TurnParams<'_> {
  TurnParams {
    dir,
    lock_timeout: LOCK_TIMEOUT,
    recheck: RECHECK,
    cores,
    load_bound: LOAD_BOUND,
    drain_bar: tuning::drain_bar(),
  }
}

fn now_ms() -> u64 {
  epoch_ms(SystemTime::now())
}

/// The directory of the heavy turn and of the measures, private as every file of the agent, with the locks of both
/// tables made private before the pool opens them. A directory that cannot be made says so in the log, and the change
/// of a table then names its error
fn heavy_dir(home: &Home) -> std::path::PathBuf {
  let dir = home.heavy_dir();
  let made = private_dir(&dir).and_then(|()| {
    for lock in [lease_pool::host_turn::LOCK_FILE, lease_pool::host_cores::LOCK_FILE, lease_pool::host_cores::WALLS_LOCK_FILE] {
      open_private(&dir.join(lock))?;
    }
    Ok(())
  });
  if let Err(error) = made {
    crate::log::log(&format!("cannot make {} private: {error}", dir.display()));
  }
  dir
}

/// What a run is to the heavy turn: its id, its main repository on the host, the checkout of its client
/// (`RunSpec::affinity`), its command, and the cores of the host that the heavy runs share
#[cfg_attr(test, derive(Default))]
pub(crate) struct TurnRun<'a> {
  pub(crate) run: &'a str,
  pub(crate) repo: &'a str,
  pub(crate) affinity: &'a str,
  pub(crate) command: &'a [String],
  pub(crate) cores: u32,
  /// A measurement that needs a quiet host (`RunSpec::exclusive`)
  pub(crate) exclusive: bool,
  /// The directories that the run fetches (`RunSpec::fetch`): their paths in the command are no part of the key of its
  /// measures (`host_link::heavy::measure_key`)
  pub(crate) fetch: &'a [String],
  /// The class of its measures (`RunSpec::measure_as`): with one, the key of its measures is of the class, not of the
  /// command
  pub(crate) measure_as: Option<&'a str>,
  /// Its group in the heavy queue (`RunSpec::group`); `None`: its affinity
  pub(crate) group: Option<&'a str>,
  /// Its priority inside its group, a low one yielding to the runs of other groups (`RunSpec::priority`); `None`: the
  /// priority of the run it supersedes, else normal
  pub(crate) priority: Option<Priority>,
  /// The commit that it runs (`RunSpec::commit`): a later run of its checkout with another commit and the same key of
  /// its measures supersedes it
  pub(crate) commit: &'a str,
  /// The cores the heavy turn assumes of a run without a measure of its command or its program
  /// (`supervise::host_shares`); none (0): such a run takes the whole host
  pub(crate) assumed: Cores,
  /// The cores past the host that the run may take as a run of the lane of the host (`supervise::HostShares::lane_of`);
  /// `None`: a run of no lane
  pub(crate) lane: Option<Cores>,
  /// A command of `brd-host here`, which runs in the environment of its caller rather than in a host slot under the
  /// login environment: its measures are apart from those of a run of the same command ([`Self::measure_key`])
  pub(crate) here: bool,
  /// A background run (`RunSpec::background`): no admission counts its cores, and it leaves no measure
  pub(crate) background: bool,
}

/// What a run is expected to use of the host ([`TurnRun::expectation`]); the default takes the whole host
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Expects {
  /// The cores of its entry (`TurnEntry::expected`); `None`: the whole host
  pub(crate) cores: Option<Cores>,
  /// The mean of its measure (`TurnEntry::mean`), which only a measure gives
  pub(crate) mean: Option<Cores>,
  /// Where they come from when its command has no measure of its own
  pub(crate) from: Option<Expectation>,
}

impl Expects {
  /// The measure `measured` of its command or its program, else the cores `assumed` of a run without one; none assumed
  /// (0, a test of the whole host) is the whole host
  pub(crate) fn of(measured: Option<Expected>, assumed: Cores) -> Self {
    match measured {
      Some(Expected { cores, mean, of }) => Self {
        cores: Some(cores),
        mean: Some(mean),
        from: (of == MeasureOf::Program).then_some(Expectation::Program),
      },
      None if assumed.0 > 0 => Self {
        cores: Some(assumed),
        mean: None,
        from: Some(Expectation::Assumed),
      },
      None => Self::default(),
    }
  }
}

/// The mark of the keys of the measures of a command of `brd-host here` ([`TurnRun::here`])
const HERE_KEY: &str = "here ";

impl TurnRun<'_> {
  /// The key of the measures of the run (`host_link::heavy::measure_key`), marked for a command of `brd-host here`
  pub(crate) fn measure_key(&self) -> String {
    let key = measure_key(self.command, self.fetch, self.measure_as);
    if self.here { format!("{HERE_KEY}{key}") } else { key }
  }

  /// The key of the measures of the program of the run (`host_link::heavy::program_key`), `None` with a class; marked
  /// for a command of `brd-host here`
  pub(crate) fn program_key(&self) -> Option<String> {
    program_key(self.command, self.measure_as).map(|key| if self.here { format!("{HERE_KEY}{key}") } else { key })
  }

  /// The cores that the run is expected to use, their mean, and where they come from: the measure of its command, else of its
  /// program (`Expectation::Program`), else the cores the host assumes of a run without one (`Expectation::Assumed`); an
  /// exclusive run none, as it takes the whole host. `measure_key` is its key of [`Self::measure_key`]. Measures that
  /// cannot be read are none, and the run takes the cores of one without a measure
  pub(crate) fn expectation(&self, dir: &Path, measure_key: &str) -> Result<Expects, anyhow::Error> {
    if self.exclusive {
      return Ok(Expects::default());
    }
    let program = self.program_key();
    let keys = MeasureKeys {
      command: measure_key,
      program: program.as_deref(),
    };
    Ok(Expects::of(lease_pool::host_cores::expected_of(dir, self.repo, keys)?, self.assumed))
  }
}

/// What an agent tells a run that waits, after the line of its wait: the wait goes on by itself, and a cancel or a run
/// on the client only loses the place
const NOT_A_HANG: &str = "a wait, not a hang: do not cancel it and do not run it on the client; `brd-host runs <host>` shows the heavy turn";

/// Takes the heavy turn of the host for the heavy run `of`, which this process runs, waiting up to `wait` while other
/// heavy runs hold it or wait before it. The first look says what it did to the queue ([`joined_lines`]) through `say`,
/// and a queued first look the line of the wait at once, which each minute of the wait says again. Each look reads the
/// measures of the command again, so a measure that came while the run waited counts. Answers
/// `Some(TurnAnswer::Taken)`, `Some(TurnAnswer::Passed)` for a turn taken past an exclusive run at the head of the queue
/// whose drain ended, `Some(TurnAnswer::Superseded)` once a later run of the checkout and command took its
/// place, the place in the queue once the time is up, or `None` when `stop` ended the wait: the end of the run takes
/// the ticket out of the queue ([`leave`]). A lock of the table that another process holds for more than 2 s costs the
/// look, not the run: the run keeps its place, says so at once and once a minute while it lasts, and looks again
/// ([`LockLine`]). A table that cannot be read or written otherwise refuses with `agent_error`, and so does a lock that
/// kept the run out of the queue for its whole wait
pub(crate) fn take(home: &Home, of: &TurnRun<'_>, until: &dyn Fn() -> Instant, stop: &dyn Fn() -> bool, say: &mut dyn FnMut(&str)) -> Result<Option<TurnAnswer>, Refusal> {
  take_with(home, of, until, LOOK_LOCK_TIMEOUT, stop, say)
}

/// [`take`] with the wait `lock_timeout` for the lock of the table at each look
fn take_with(
  home: &Home,
  of: &TurnRun<'_>,
  until: &dyn Fn() -> Instant,
  lock_timeout: Duration,
  stop: &dyn Fn() -> bool,
  say: &mut dyn FnMut(&str),
) -> Result<Option<TurnAnswer>, Refusal> {
  let pid = std::process::id();
  let command_key = run_key(of.command);
  let cores_key = of.measure_key();
  let dir = heavy_dir(home);
  let unread = Cell::new(false);
  // a measure that cannot be read is none: the run takes the cores of a run without one
  let expected = || {
    of.expectation(&dir, &cores_key).unwrap_or_else(|error| {
      if !unread.replace(true) {
        crate::log::supervisor(&format!("cannot read the cores of the commands: {error:#}"));
      }
      if of.exclusive { Expects::default() } else { Expects::of(None, of.assumed) }
    })
  };
  // whether the run is short is decided once, as it joins the queue: a wall that cannot be read is none, and the run
  // goes first come first
  let passed_wall = lease_pool::host_cores::passed_wall(&dir, of.repo, &cores_key).unwrap_or_else(|error| {
    crate::log::supervisor(&format!("cannot read the walls of the passed runs of the commands: {error:#}"));
    None
  });
  let process_started = process_started(pid);
  let request = |expects: Expects| TurnRequest {
    expectation: expects.from,
    run: of.run,
    pid,
    process_started,
    repo: of.repo,
    command: of.command,
    affinity: of.affinity,
    command_key: &command_key,
    expected: expects.cores,
    mean: expects.mean,
    exclusive: of.exclusive,
    passed_wall,
    measure_as: of.measure_as,
    group: of.group,
    priority: of.priority,
    commit: of.commit,
    measure_key: &cores_key,
    lane: of.lane,
  };
  let params = TurnParams {
    lock_timeout,
    ..params(&dir, of.cores)
  };
  // the watch starts before the first look, so no change between a look and the wait after it is lost
  let watched = watch(&params);
  let refused = |error: anyhow::Error| Refusal::new(Code::AgentError, format!("cannot take the heavy turn of the host: {error:#}"));
  let started = Instant::now();
  let run = of.run;
  let line = |queue: &TurnQueue, waited: Duration| {
    // to the nearest second: a deadline taken a moment before the first line still says its whole wait
    let left = Duration::from_secs(until().saturating_duration_since(Instant::now()).as_millis().div_ceil(1000).try_into().unwrap_or(u64::MAX));
    format!("{}; {NOT_A_HANG}", turn_line(run, queue, of.measure_as, waited, left, now_ms()))
  };
  let mut lock_line = LockLine::default();
  // the first ask, until the run has its place in the queue
  let joined = loop {
    match join(&params, &request(expected())) {
      Ok(joined) => break joined,
      Err(error) => {
        let error = lock_line.held(error, false, say).map_err(refused)?;
        if stop() {
          return Ok(None);
        }
        if Instant::now() >= until() {
          return Err(refused(error));
        }
      }
    }
  };
  lock_line.ended();
  log_notes(of.run, &joined, &mut crate::log::supervisor_after_end);
  for said in joined_lines(&joined, now_ms()) {
    say(&said);
  }
  let mut last = match joined.answer {
    TurnAnswer::Queued(queue) => {
      say(&line(&queue, Duration::ZERO));
      queue
    }
    answer => return Ok(Some(answer)),
  };
  // the look and the line of the wait both say, one at a time
  let say = RefCell::new(say);
  let mut look = |chunk: Duration| match take_waiting(&params, &request(expected()), chunk, &watched) {
    Ok(TurnAnswer::Queued(queue)) => {
      lock_line.ended();
      last.clone_from(&queue);
      Ok(Look::Queued(queue))
    }
    Ok(answer) => Ok(Look::Got(answer)),
    Err(error) => {
      lock_line.held(error, true, &mut |text| (say.borrow_mut())(text)).map_err(refused)?;
      Ok(Look::Queued(last.clone()))
    }
  };
  let waited = slots::wait_in_looks(until, stop, &mut look, &|queue: &TurnQueue, _| line(queue, started.elapsed()), &mut |text| {
    (say.borrow_mut())(text);
  })?;
  Ok(waited.map(|look| match look {
    Look::Got(answer) => answer,
    Look::Queued(queue) => TurnAnswer::Queued(queue),
  }))
}

/// The line of a wait for the turn whose look found the lock of the table held by another process: at once, then once
/// a minute while the lock stays held (`tuning::wait_progress`)
#[derive(Default)]
struct LockLine {
  /// When the looks began to find the lock held, and when the line was said last
  held: Option<(Instant, Option<Instant>)>,
}

impl LockLine {
  /// Says the line for `error` when it is a lock that another process held past the wait of the look, and answers the
  /// error back to retry; answers any other error as the refusal of the run. `placed`: the run has its place in the
  /// queue, else it asks for one again
  fn held(&mut self, error: anyhow::Error, placed: bool, say: &mut dyn FnMut(&str)) -> Result<anyhow::Error, anyhow::Error> {
    let Some(locked) = error.downcast_ref::<RepositoryLocked>() else {
      return Err(error);
    };
    let (since, said) = self.held.get_or_insert_with(|| (Instant::now(), None));
    if said.is_none_or(|at| at.elapsed() >= tuning::wait_progress()) {
      let holder = locked.holder.as_ref().map_or_else(|| "another process of the host".to_owned(), ToString::to_string);
      let next = if placed {
        "this run keeps its place in the queue and looks again"
      } else {
        "this run asks again for its place in the queue"
      };
      say(&format!(
        "the heavy turn of the host is locked by {holder} for {} s ({}); {next}",
        since.elapsed().as_secs(),
        locked.path.display()
      ));
      *said = Some(Instant::now());
    }
    Ok(error)
  }

  /// A look took the lock again
  const fn ended(&mut self) {
    self.held = None;
  }
}

/// Waits up to `wait` while an exclusive run holds the turn of the host, or drains it for at most
/// `tuning::drain_bar` (5 min), for the run `run` that is not heavy, before its lend: its line at once, at once again
/// when the drain becomes a hold, and once a minute (`lease_pool::host_runs::measurement_line`, `drain_line`). Answers
/// `Some(true)` once nothing bars it, `Some(false)` when the time is up, and `None` when `stop` ended the wait
pub(crate) fn wait_for_measurement(home: &Home, run: &str, wait: Duration, stop: &dyn Fn() -> bool, say: &mut dyn FnMut(&str)) -> Option<bool> {
  let dir = heavy_dir(home);
  let started = Instant::now();
  let mut said: Option<(Instant, bool)> = None;
  loop {
    let now = now_ms();
    let Some(bar) = lease_pool::host_turn::bar(&dir, now, tuning::drain_bar()) else {
      return Some(true);
    };
    if stop() {
      return None;
    }
    let waited = started.elapsed();
    if waited >= wait {
      return Some(false);
    }
    let holds = matches!(bar, Bar::Holds(_));
    if said.is_none_or(|(at, held)| held != holds || at.elapsed() >= tuning::wait_progress()) {
      say(&match &bar {
        Bar::Holds(holder) => lease_pool::host_runs::measurement_line(run, holder, waited, now),
        Bar::Drains { entry, until_ms, .. } => lease_pool::host_runs::drain_line(run, entry, waited, *until_ms, now),
      });
      said = Some((Instant::now(), holds));
    }
    std::thread::sleep(MEASUREMENT_LOOK.min(wait.saturating_sub(waited)));
  }
}

/// How often a run that waits for a measurement looks at the turn: the end of the holder makes no event it would see
const MEASUREMENT_LOOK: Duration = Duration::from_millis(500);

/// Writes each note of the files of the queue that the first ask of the run `run` read (`Joined::notes`) through `log`:
/// the log of the agent, `~/Library/Logs/brd-host.log`, which outlives the run (`log::supervisor_after_end`)
pub(crate) fn log_notes(run: &str, joined: &Joined, log: &mut dyn FnMut(&str, &str)) {
  for note in &joined.notes {
    log(run, note);
  }
}

/// The lines of what the first ask of a run did to the queue at `now_ms`: each run of its checkout that it superseded
/// (of the same command, or of another commit with the same measures), each other run of the checkout that waits, the
/// runs that a short run went ahead of, the runs of its group that it went ahead of by its priority, that a low run
/// yields to the runs of other groups, and what a person should know of the files of the queue (`Joined::notes`: a
/// `groups.json` of a later build or one that does not parse), which [`take`] writes into the log of the agent too
pub(crate) fn joined_lines(joined: &Joined, now_ms: u64) -> Vec<String> {
  let replaced = joined.replaced.iter().map(|entry| {
    format!(
      "replaces run {}, which waited {} for the heavy turn with the same checkout and command, or of another commit with the same measures: it ends with `superseded` and runs nothing, and this run takes its place in the queue",
      entry.ticket.run,
      span_since(entry.since_ms, now_ms)
    )
  });
  let beside = joined.beside.iter().map(|entry| {
    format!(
      "run {} of this checkout also waits for the heavy turn, {}: {}. Both run, one after the other; if this run replaces it, withdraw it: `brd-host withdraw <host> {} --reason <why>`",
      entry.ticket.run,
      span_since(entry.since_ms, now_ms),
      entry.command,
      entry.ticket.run
    )
  });
  let ahead = joined.short.filter(|_| !joined.passed.is_empty()).map(|wall| {
    let passed: Vec<String> = joined
      .passed
      .iter()
      .map(|(entry, passes)| format!("run {} ({})", run_of_repo(entry), passes_text(*passes)))
      .collect();
    format!(
      "a short run, ~{} by its last passed runs: goes ahead of {} run(s) that wait for the heavy turn, each passed at most {PASS_BUDGET} times: {}",
      span(wall),
      passed.len(),
      passed.join(", ")
    )
  });
  let prioritized = (!joined.prioritized.is_empty()).then(|| {
    let passed: Vec<String> = joined.prioritized.iter().map(run_of_repo).collect();
    format!("by its priority, goes ahead of {} run(s) of its group: {}", passed.len(), passed.join(", "))
  });
  let yields = joined
    .low
    .then(|| format!("priority low: the runs of other groups that join go ahead of it, at most {TURN_PASS_BUDGET} times"));
  let lane = joined.lane.as_ref().map(|(past, passed)| {
    let passed: Vec<String> = passed.iter().map(run_of_repo).collect();
    let ahead = if passed.is_empty() {
      String::new()
    } else {
      format!(", goes ahead of {} run(s) that wait for the heavy turn: {}", passed.len(), passed.join(", "))
    };
    format!(
      "a run of the lane of the host (branchdeck.hostLaneClasses names its class){ahead}; it starts once its cores fit beside the holders, {past} past the cores of the host (branchdeck.hostLaneCores)"
    )
  });
  let notes = joined.notes.iter().cloned();
  replaced.chain(beside).chain(ahead).chain(lane).chain(prioritized).chain(yields).chain(notes).collect()
}

/// The priority of the heavy turn of a priority of the protocol
pub(crate) const fn priority_of(priority: host_link::proto::Priority) -> Priority {
  match priority {
    host_link::proto::Priority::High => Priority::High,
    host_link::proto::Priority::Normal => Priority::Normal,
    host_link::proto::Priority::Low => Priority::Low,
  }
}

/// Gives the run `run`, which waits in the heavy queue of the host, the priority `priority` inside its group
/// (`lease_pool::host_turn::prioritize`): `Reply::Done` says where it moved, and for a low run that it yields to the runs
/// of other groups that join from then on; a holder answers that its priority orders nothing, and a run that the turn
/// does not name refuses with `unknown_run`
pub(crate) fn prioritize(home: &Home, run: &str, priority: host_link::proto::Priority) -> Result<Reply, Refusal> {
  let priority = priority_of(priority);
  let prioritized = lease_pool::host_turn::prioritize(&params(&heavy_dir(home), 0), run, priority)
    .map_err(|error| Refusal::new(Code::AgentError, format!("cannot change the priority in the heavy turn of the host: {error:#}")))?;
  let message = match prioritized {
    Prioritized::Queued { from, to, ahead_of } => {
      let ahead = if ahead_of.is_empty() {
        String::new()
      } else {
        let runs: Vec<String> = ahead_of.iter().map(run_of_repo).collect();
        format!(", ahead of {}", runs.join(", "))
      };
      let others = if priority == Priority::Low {
        format!("it yields to the runs of other groups that join, at most {TURN_PASS_BUDGET} times")
      } else {
        "the runs of other groups keep their turns".to_owned()
      };
      format!(
        "run {run} waits with the priority {priority} in its group: place {} of the queue, was {}{ahead}; {others}",
        to + 1,
        from + 1
      )
    }
    Prioritized::Holds => format!("run {run} holds the heavy turn already: its priority orders nothing"),
    Prioritized::Unknown => {
      return Err(Refusal::new(
        Code::UnknownRun,
        format!("run {run} does not wait in the heavy queue of the host: `brd-host runs <host>` shows the queue"),
      ));
    }
  };
  Ok(Reply::Done { message })
}

/// A withdraw of a run of the heavy queue as a client asks it (`Request::Withdraw`)
pub(crate) struct WithdrawOf<'a> {
  pub run: &'a str,
  /// The checkout of the client (`RunSpec::affinity`)
  pub affinity: &'a str,
  /// The client, as the agent names its certificate
  pub client: &'a str,
  pub reason: Option<&'a str>,
  /// Whether the agent keeps the run, and whether it ended: what a run that the turn does not name is
  pub kept: Option<bool>,
}

/// The reason of a withdraw as one line of at most `WITHDRAW_REASON_CHARS` characters; none or a blank one says so
pub(crate) fn withdraw_reason(reason: Option<&str>) -> String {
  let words: Vec<&str> = reason.unwrap_or_default().split_whitespace().collect();
  if words.is_empty() {
    return "no reason given".to_owned();
  }
  let line = words.join(" ");
  match line.char_indices().nth(host_link::proto::WITHDRAW_REASON_CHARS) {
    Some((cut, _)) => format!("{}…", &line[..cut]),
    None => line,
  }
}

/// Withdraws the run of `of` from the heavy queue of the host for the checkout of the client
/// (`lease_pool::host_turn::withdraw`): `Reply::Done` says that it left the queue, or that it had left it already; a
/// holder, a run of another checkout and a kept run that does not wait refuse with `not_withdrawable`, and a run that
/// the agent does not keep with `unknown_run`
pub(crate) fn withdraw(home: &Home, of: &WithdrawOf<'_>) -> Result<Reply, Refusal> {
  let run = of.run;
  let by = format!("the checkout {} of the client {}", of.affinity, of.client);
  let reason = withdraw_reason(of.reason);
  let ask = WithdrawAsk {
    run,
    affinity: of.affinity,
    by: &by,
    reason: &reason,
  };
  let withdrew = lease_pool::host_turn::withdraw(&params(&heavy_dir(home), 0), &ask)
    .map_err(|error| Refusal::new(Code::AgentError, format!("cannot withdraw the run from the heavy turn of the host: {error:#}")))?;
  let refused = |message: String| Err(Refusal::new(Code::NotWithdrawable, message));
  let message = match withdrew {
    Withdrew::Left { entry, from } => format!(
      "withdrew run {run} from the heavy queue, where it waited {} at place {}: it ends with `withdrawn` at its next look and runs nothing, and the runs behind it move up",
      span_since(entry.since_ms, now_ms()),
      from + 1
    ),
    Withdrew::Gone { entry } if entry.is_withdrawn() => format!("run {run} was withdrawn already: it ends with `withdrawn` at its next look"),
    Withdrew::Gone { entry } => format!(
      "run {run} left the heavy queue already, superseded by run {}: it ends with `superseded` at its next look",
      entry.by
    ),
    Withdrew::Holds => {
      return refused(format!(
        "run {run} holds the heavy turn: its command runs or is about to, and a run that took the turn is never withdrawn; it runs to its end"
      ));
    }
    Withdrew::OtherCheckout { affinity: Some(affinity) } => {
      return refused(format!(
        "run {run} waits in the heavy queue for the checkout {affinity}, not {}: only the checkout that started a run withdraws it; nothing changed",
        of.affinity
      ));
    }
    Withdrew::OtherCheckout { affinity: None } => {
      return refused(format!(
        "run {run} waits in the heavy queue from a client before the withdraw, which names no checkout: it cannot be withdrawn; nothing changed"
      ));
    }
    Withdrew::Unknown => {
      return match of.kept {
        Some(true) => refused(format!("run {run} has ended: nothing to withdraw")),
        Some(false) => refused(format!(
          "run {run} does not wait in the heavy queue: its command started, it is not heavy, or it has yet to ask for the turn; nothing changed"
        )),
        None => Err(Refusal::new(
          Code::UnknownRun,
          format!("the agent keeps no run {run}: `brd-host runs <host>` lists the runs and the heavy queue"),
        )),
      };
    }
  };
  Ok(Reply::Done { message })
}

/// The message of the refusal `withdrawn` of the run `run`, which its checkout withdrew from the heavy queue: who and
/// why, or that an older build dropped them, and that nothing ran
pub(crate) fn withdrawn_message(run: &str, withdrawal: Option<&Withdrawal>) -> String {
  let who = withdrawal.map_or_else(
    || " (who and why are lost: a supervisor of an older build rewrote the heavy turn)".to_owned(),
    |withdrawal| format!(" by {}: {}", withdrawal.by, withdrawal.reason),
  );
  format!("run {run} was withdrawn from the heavy queue before it started{who}; nothing ran; do not run it again, here or on the client")
}

/// The message of the refusal `abandoned` of the run of `spec`, which waited `waited` in `queue` for the heavy turn and
/// that no client followed, watched or asked for in the last `patience`: what happened, that nothing ran, and that its
/// client is gone, so only a person who still wants it runs it again
pub(crate) fn abandoned_message(spec: &RunSpec, queue: &TurnQueue, patience: Duration, waited: Duration) -> String {
  format!(
    "no client was in contact with run {} for {} while it waited for the heavy turn (no `brd-host run`, `wait` or `follow` of it): it ends with `abandoned` and ran nothing. {}. Its client is gone: run it again only if it is still wanted; `brd-host runs <host>` names the heavy runs",
    spec.run,
    span(patience),
    timeout_line(spec, queue, waited)
  )
}

/// The message of the refusal `superseded` of the run `run`, which the later run `by` superseded: what happened, that
/// nothing ran, and the follow of the later run. The client puts its alias for `<host>`
pub(crate) fn superseded_message(run: &str, by: &str) -> String {
  format!(
    "run {run} was superseded by run {by} of the same checkout and command, or of another commit with the same measures, before it started: nothing ran; do not run it again, here or on the client; follow {by}: `brd-host follow <host> {by}`"
  )
}

/// Notes `live`, the cores of the last sample of the command of the run `of`, in the heavy turn: what a holder holds
/// once it is past its expectation, or the use of a run that is not heavy, which the admissions count
pub(crate) fn note_use(home: &Home, of: &TurnRun<'_>, live: Cores) -> Result<(), Refusal> {
  let pid = std::process::id();
  let note = UseNote {
    run: of.run,
    pid,
    process_started: process_started(pid),
    repo: of.repo,
    command: of.command,
    live,
    background: of.background,
  };
  lease_pool::host_turn::note_use(&params(&heavy_dir(home), of.cores), &note)
    .map_err(|error| Refusal::new(Code::AgentError, format!("cannot note the cores of the run in the heavy turn: {error:#}")))
}

/// Adds the measure of `file`, the mean, the peak and the level of work of the command of the run `of` and its wall,
/// to the measures of its command, and the wall to the walls of its passed runs when it `passed`
/// (`lease_pool::host_cores::record`): a command shorter than `tuning::min_wall` adds none
pub(crate) fn record(home: &Home, of: &TurnRun<'_>, file: &crate::cores::CoresFile, passed: bool) -> Result<(), Refusal> {
  let measure = Measure {
    run: of.run.to_owned(),
    mean: file.mean,
    peak: file.peak,
    level: file.level,
    wall_ms: file.wall_ms,
    at_ms: now_ms(),
  };
  let (command, program) = (of.measure_key(), of.program_key());
  let keys = MeasureKeys {
    command: &command,
    program: program.as_deref(),
  };
  lease_pool::host_cores::record(&heavy_dir(home), LOCK_TIMEOUT, tuning::min_wall(), of.repo, keys, measure, passed)
    .map_err(|error| Refusal::new(Code::AgentError, format!("cannot keep the cores of the command: {error:#}")))
}

/// The end of the measure of the command of the run `of`, which ended and `passed` or not: the last sample of its group
/// `group` (`Sampler::finish`), the line of its cores through `say`, and its measure among the measures of its command
/// ([`record`]), or for a starved command the line of why it adds none (`lease_pool::host_cores::starved`). Answers the
/// cores of the command and a measure that could not be kept
pub(crate) fn end_measure(
  home: &Home,
  of: &TurnRun<'_>,
  sampler: &mut crate::cores::Sampler,
  (group, passed): (u32, bool),
  say: &mut dyn FnMut(&str),
) -> (crate::cores::CoresFile, Result<(), Refusal>) {
  let file = sampler.finish(group).clone();
  sampler.note_host(lease_pool::host_turn::host_busy_now(&home.heavy_dir()));
  say(&format!(
    "the command used {} cores on average and {} at its peak, of the {} of the host",
    file.mean, file.peak, of.cores
  ));
  // no admission reads a measure of a background run
  if of.background {
    return (file, Ok(()));
  }
  if let Some(why) = lease_pool::host_cores::starved(sampler.outside(), file.mean, of.cores) {
    say(&why);
    return (file, Ok(()));
  }
  let kept = record(home, of, &file, passed);
  (file, kept)
}

/// Samples the busy cores of the whole host every `every` into `host.json` of the heavy turn, for the admissions
/// (`lease_pool::host_turn::note_host`): the runs miss what no run counts. Each sample goes to the writer of the series
/// of the heavy turn too, on a thread of its own (`crate::series::start`), without a wait. A host that tells no CPU ticks
/// notes nothing, and a note that fails says so in the log once
pub(crate) fn sample_host(home: &Home, every: Duration) {
  let cores = std::thread::available_parallelism().map_or(1, |cores| u32::try_from(cores.get()).unwrap_or(u32::MAX));
  let Some(mut before) = sync_utils::host_cpu::host_ticks() else { return };
  let mut said = false;
  // the samples of the last 30 s: an exclusive run reads the most of them
  let mut window = lease_pool::host_turn::HostWindow::default();
  let feed = crate::series::start(home, cores);
  loop {
    std::thread::sleep(every);
    let Some(after) = sync_utils::host_cpu::host_ticks() else { continue };
    let Some(busy) = sync_utils::host_cpu::busy_cores(before, after, cores) else {
      before = after;
      continue;
    };
    if let Err(error) = note_sample(&heavy_dir(home), &mut window, now_ms(), busy, &feed)
      && !said
    {
      crate::log::log(&format!("cannot note the busy cores of the host for the heavy turn: {error:#}"));
      said = true;
    }
    before = after;
  }
}

/// Notes the sample `busy` at `at_ms` into `window` and `host.json` of `dir`, then hands it to the writer of the series
/// through `feed`, which never waits
pub(crate) fn note_sample(dir: &Path, window: &mut lease_pool::host_turn::HostWindow, at_ms: u64, busy: Cores, feed: &crate::series::SeriesFeed) -> anyhow::Result<()> {
  window.push(at_ms, busy);
  let noted = lease_pool::host_turn::note_host_window(dir, window);
  feed.push(busy);
  noted
}

/// The line of a run that took the heavy turn after `waited`, with `busy` of the `cores` of the host by the sample that
/// its admission read, `past` the exclusive run that it started past: "took the heavy turn of the host after 1200 s,
/// past the exclusive run 1788-12 of idea-1 at the head of the queue, whose drain ended without a quiet host, the host
/// busy with 18.0 of its 20 cores"; `None` for a turn taken at once, as nothing waited
pub(crate) fn took_line(waited: Duration, busy: Option<Cores>, cores: u32, past: Option<&TurnEntry>) -> Option<String> {
  if waited < Duration::from_secs(1) && past.is_none() {
    return None;
  }
  let past = past.map_or_else(String::new, |exclusive| {
    format!(
      ", past the exclusive run {} at the head of the queue, whose drain ended without a quiet host",
      run_of_repo(exclusive)
    )
  });
  let busy = busy.map_or_else(String::new, |busy| format!(", the host busy with {busy} of its {cores} cores"));
  Some(format!("took the heavy turn of the host after {} s{past}{busy}", waited.as_secs()))
}

/// The line of a wait for the turn of the run `spec` that ended in the queue after `waited`, for the refusal
/// `abandoned`
pub(crate) fn timeout_line(spec: &RunSpec, queue: &TurnQueue, waited: Duration) -> String {
  turn_line(&spec.run, queue, spec.measure_as.as_deref(), waited, Duration::ZERO, now_ms())
}

/// The run `run` leaves the heavy turn of the host: it gives the turn back, or its ticket leaves the queue. Answers
/// whether it held the turn
pub(crate) fn leave(home: &Home, run: &str) -> Result<bool, Refusal> {
  // a leave counts no cores
  lease_pool::host_turn::leave(&params(&heavy_dir(home), 0), run).map_err(|error| Refusal::new(Code::AgentError, format!("cannot leave the heavy turn of the host: {error:#}")))
}

/// The heavy turn of the host without the runs whose process is gone, as JSON for `Reply::Runs`, with its first holder
/// as `holder` too, which a client of the build before reads, the drain of an exclusive head of the queue as
/// `head_drain` (`lease_pool::host_turn::head_drain`), and the marks of the runs of the queue as `marks`: the short runs
/// and how often short runs passed each (`lease_pool::host_turn::read_marks`), and the runs of the queue with a priority
/// that is not normal as `groups` (`lease_pool::host_turn::read_groups`). A table that cannot be read is none, and the
/// log says why
pub(crate) fn live(home: &Home) -> Result<serde_json::Value, Refusal> {
  let dir = heavy_dir(home);
  let table = read_live(&dir).map_err(|error| Refusal::new(Code::AgentError, format!("cannot read the heavy turn of the host: {error:#}")))?;
  let holder = table.holders.first().cloned();
  let head_drain = lease_pool::host_turn::head_drain(&dir, &table.queue, now_ms(), tuning::drain_bar());
  let mut marks = lease_pool::host_turn::read_marks(&dir).runs;
  marks.retain(|run, _| table.queue.iter().any(|entry| entry.ticket.run == *run));
  let mut groups = lease_pool::host_turn::read_groups(&dir).0.runs;
  groups.retain(|run, mark| mark.priority.is_some_and(|priority| priority != Priority::Normal) && table.queue.iter().any(|entry| entry.ticket.run == *run));
  let mut value = serde_json::to_value(table).map_err(|error| Refusal::new(Code::AgentError, format!("cannot write the heavy turn of the host: {error}")))?;
  if let Some(object) = value.as_object_mut() {
    if let Some(holder) = holder {
      object.insert("holder".to_owned(), serde_json::to_value(holder).unwrap_or_default());
    }
    if let Some(head_drain) = head_drain {
      object.insert("head_drain".to_owned(), serde_json::to_value(head_drain).unwrap_or_default());
    }
    if !marks.is_empty() {
      object.insert("marks".to_owned(), serde_json::to_value(marks).unwrap_or_default());
    }
    if !groups.is_empty() {
      object.insert("groups".to_owned(), serde_json::to_value(groups).unwrap_or_default());
    }
  }
  Ok(value)
}

/// The heavy turn of a reply of an agent of this build, or of the build before (schema 1), which names one `holder`
#[derive(Deserialize)]
struct TurnView {
  #[serde(default)]
  schema: u32,
  #[serde(default)]
  cores: u32,
  #[serde(default)]
  holders: Vec<TurnEntry>,
  #[serde(default)]
  holder: Option<TurnEntry>,
  #[serde(default)]
  queue: Vec<TurnEntry>,
  #[serde(default)]
  light: Vec<LightEntry>,
  /// The background runs; none from an agent of a build before them
  #[serde(default)]
  background: Vec<LightEntry>,
  /// The drain of an exclusive head of the queue; none from an agent of a build before the pass
  #[serde(default)]
  head_drain: Option<HeadDrain>,
  /// The short runs of the queue and how often short runs passed each, by the id of the run; none from an agent of a
  /// build before the short runs
  #[serde(default)]
  marks: BTreeMap<String, RunMark>,
  /// The runs of the queue with a priority that is not normal, by the id of the run; none from an agent of a build
  /// before the priorities
  #[serde(default)]
  groups: BTreeMap<String, GroupMark>,
}

/// The lines of the heavy turn of a reply of the agent (`Reply::Runs`) now, for `brd-host runs` ([`lines_at`])
pub fn lines(table: &serde_json::Value) -> Result<Vec<String>, Refusal> {
  lines_at(table, now_ms())
}

/// The lines of the heavy turn of a reply of the agent at `now_ms`: the cores that the holders hold together of the cores
/// of the host, at most the sum of what each holds alone (`lease_pool::host_turn::held`), each holder
/// with what it holds, why, for how long and the exclusive run it started past, each run that waits with what it waits
/// for, a short run with its wall, a run that short runs passed with how often, a priority in its group that is not
/// normal, an exclusive head with its drain, and
/// each run that is not heavy with its live cores. A reply of the build
/// before (schema 1) has one holder and no cores, and its lines say who holds the turn and who waits. A table of another
/// shape refuses with `link`, because the agent sent it
fn lines_at(table: &serde_json::Value, now_ms: u64) -> Result<Vec<String>, Refusal> {
  let table: TurnView = serde_json::from_value(table.clone()).map_err(|error| Refusal::new(Code::Link, format!("the agent sent a heavy turn of another shape: {error}")))?;
  if table.schema < 2 {
    return Ok(lines_of_one_holder(&table, now_ms));
  }
  let cores = table.cores;
  let held = lease_pool::host_turn::held(&table.holders, cores, now_ms);
  let mut lines = vec![if table.holders.is_empty() && cores == 0 {
    "heavy turn: free".to_owned()
  } else if cores == 0 {
    // only the holder of the build before, ahead of the first run of this build, which counts the cores
    format!("heavy turn: {} run(s) hold the whole host; no run of this build counted its cores yet", table.holders.len())
  } else if table.holders.is_empty() {
    format!("heavy turn: free, {cores} cores")
  } else {
    format!("heavy turn: {held} of {cores} cores held")
  }];
  for holder in &table.holders {
    let (holds, why) = holds_text(holder.need(cores, now_ms));
    lines.push(format!(
      "  run {} {holds} for {} ({why}{}): {}",
      run_of_repo(holder),
      span_since(holder.since_ms, now_ms),
      passed_text(holder),
      holder.command
    ));
  }
  for (position, waiting) in table.queue.iter().enumerate() {
    let mark = table.marks.get(&waiting.ticket.run).copied().unwrap_or_default();
    let need = match waiting.need(cores, now_ms) {
      // an entry of the queue has no window of its use, and a measure decides
      Need::Assumed { cores } => format!("{cores} (no measure yet: the cores the host assumes of a run without one)"),
      Need::Cores { cores, .. } | Need::Recent { cores, .. } => match (mark.short_ms, waiting.expectation) {
        (Some(wall), _) => format!("{cores} (measured, short: ~{})", span(Duration::from_millis(wall))),
        (None, Some(Expectation::Program)) => format!("{cores} (measured by the runs of its program)"),
        (None, _) => format!("{cores} (measured)"),
      },
      Need::Unmeasured => match &waiting.measure_as {
        Some(class) => format!("the whole host (no measure of the class {class} yet)"),
        None => format!("the whole host (no measure; {NEVER_MEASURED})"),
      },
      Need::Measured(measured) => format!("the whole host (measured {measured})"),
      Need::Exclusive => match table.head_drain.filter(|_| position == 0) {
        None => "a quiet host (exclusive)".to_owned(),
        Some(HeadDrain::Pending) => "a quiet host (exclusive; it drains the host once no heavy run holds cores, and no run starts past it before then)".to_owned(),
        Some(HeadDrain::Draining { until_ms }) => format!(
          "a quiet host (exclusive; it drains the host for {} more, and no run starts past it before then)",
          span_since(now_ms, until_ms)
        ),
        Some(HeadDrain::Ended { ended_ms }) => format!(
          "a quiet host (exclusive; its drain ended {} ago without one, and the heavy runs behind it start past it while they fit)",
          span_since(ended_ms, now_ms)
        ),
      },
    };
    let passed = match mark.passes {
      0 => String::new(),
      1 => format!(", passed by 1 short run (at most {PASS_BUDGET})"),
      passes => format!(", passed by {passes} short runs (at most {PASS_BUDGET})"),
    };
    let priority = table
      .groups
      .get(&waiting.ticket.run)
      .and_then(|mark| mark.priority)
      .filter(|&priority| priority != Priority::Normal)
      .map_or_else(String::new, |priority| match priority {
        Priority::Low => ", priority low: yields to the runs of other groups".to_owned(),
        _ => format!(", priority {priority} in its group"),
      });
    let lane = waiting
      .lane
      .map_or_else(String::new, |past| format!(", of the lane: ahead of the other runs, up to {past} past the host"));
    lines.push(format!(
      "  run {} waits {} for {need}{passed}{lane}{priority}: {}",
      run_of_repo(waiting),
      span_since(mark.joined_ms.unwrap_or(waiting.since_ms), now_ms),
      waiting.command
    ));
  }
  for run in &table.background {
    lines.push(format!("  run {}, in the background, uses {}: {}", run.ticket.run, run.live, run.command));
  }
  for light in &table.light {
    let repo = Path::new(&light.repo)
      .file_name()
      .map_or_else(|| light.repo.clone(), |name| name.to_string_lossy().into_owned());
    lines.push(format!("  run {} of {repo}, not heavy, uses {}: {}", light.ticket.run, light.live, light.command));
  }
  Ok(lines)
}

/// The lines of a heavy turn of the build before: who holds it and for how long, then each run that waits
fn lines_of_one_holder(table: &TurnView, now_ms: u64) -> Vec<String> {
  let holder = table.holder.as_ref().or_else(|| table.holders.first());
  let mut lines = vec![holder.map_or_else(
    || "heavy turn: free".to_owned(),
    |holder| {
      format!(
        "heavy turn: run {} holds it {}: {}",
        run_of_repo(holder),
        span_since(holder.since_ms, now_ms),
        holder.command
      )
    },
  )];
  lines.extend(
    table
      .queue
      .iter()
      .map(|waiting| format!("  run {} waits {}: {}", run_of_repo(waiting), span_since(waiting.since_ms, now_ms), waiting.command)),
  );
  lines
}

#[cfg(test)]
#[path = "turn_test.rs"]
mod turn_test;
