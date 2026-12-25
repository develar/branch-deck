//! The series of the heavy turn of a host by the minute (openspec/specs/cli/host/spec.md, "stats: serve keeps a series
//! of the heavy turn by the minute"; docs/design/host-runs.md, "The series of the heavy turn"). `serve` writes one
//! [`TurnMinute`] a minute while a heavy run holds cores or waits, into `~/.cache/brd-host/history/turn-<YYYY-MM-DD>.jsonl`
//! of the UTC day, for [`KEEP_DAYS`] days and at most [`DAY_BYTES`] a day. A minute names the holders with what each
//! counts and uses, the head of the queue and whether it fits, the busy cores outside the heavy runs, and why no run
//! started ([`IdleCause`]). The turn decides as before (`host_turn::join`); the series only reads it, without the lock,
//! as `brd-host runs` does, so a supervisor of an older build never meets it. Each enum of a minute reads a value of a
//! later build as its `Other`, so a line of a later agent still counts, and a minute ignores a field it does not know:
//! the minutes of the builds that kept a dry backfill (`backfills`, `dry_holders`) still read.
//!
//! [`aggregate`] is the part of the summary of `brd-host stats` that the series gives: the idle cores while heavy runs
//! waited, by cause

use crate::host_history::is_false;
use crate::host_turn::{HeadDrain, LOAD_BOUND, Load, TurnEntry, admits, head_drain, held, host_now, outside, passer, read_live};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::Duration;
use sync_utils::cores::Cores;

/// The schema of a minute
pub const SCHEMA: u32 = 1;
/// How long the agent keeps the minutes, by the UTC day of their file
pub const KEEP_DAYS: u32 = 30;
/// The most bytes of the minutes of one day: about 3 times a full day of a busy host, so a fault that writes too much
/// stops there
pub const DAY_BYTES: u64 = 4 * 1024 * 1024;
/// How often `serve` writes a minute
pub const EVERY: Duration = Duration::from_mins(1);
/// The longest command of an entry of a minute, in characters: the series holds a run of each minute
const COMMAND_CHARS: usize = 80;

/// The busy cores of the samples of the host over one minute, as `serve` took them every 2 s
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MinuteBusy {
  /// Their mean
  pub mean: Cores,
  /// Their most
  pub most: Cores,
}

/// One minute of the heavy turn of a host
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TurnMinute {
  #[serde(default)]
  pub schema: u32,
  pub at_ms: u64,
  /// The cores of the host that the heavy runs share
  pub cores: u32,
  /// The mean busy cores of the samples of the host over the minute; `None` without a sample
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub busy: Option<Cores>,
  /// The most busy cores of those samples
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub busy_most: Option<Cores>,
  /// The live cores of the runs that are not heavy
  #[serde(default)]
  pub light: Cores,
  /// The busy cores outside the heavy runs, as an admission counts them (`host_turn::outside`): the larger of `light`
  /// and the busy cores of the last sample less the live cores of the holders; `None` without a fresh sample
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub outside: Option<Cores>,
  #[serde(default)]
  pub holders: Vec<MinuteHolder>,
  /// What the holders count together (`host_turn::held`), at most the sum of `counted`; `None` without a holder, and
  /// from a build that added the needs up
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub held: Option<Cores>,
  /// The runs that wait for the turn
  #[serde(default)]
  pub queue: u32,
  /// The head of the queue; `None` with no run in the queue
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub head: Option<MinuteHead>,
  /// Why no run of the queue started: `None` with no run in the queue, or when the run that can start fits and starts
  /// at its next look
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub cause: Option<IdleCause>,
  /// The processes outside every run that used the most cores over the minute, at most [`OUTSIDERS`], in a minute whose
  /// load outside the heavy runs reached [`OUTSIDE_NOTE`]: what took the cores that no run counts
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub outsiders: Vec<Outsider>,
}

/// The load outside the heavy runs from which a minute names its outsiders ([`TurnMinute::outsiders`])
pub const OUTSIDE_NOTE: Cores = Cores(40);

/// How many outsiders a minute names at most
pub const OUTSIDERS: usize = 5;

/// A process outside every run in a minute of the series ([`TurnMinute::outsiders`])
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Outsider {
  pub pid: u32,
  /// Its command as one line of at most 80 characters: its arguments, else its name
  pub command: String,
  /// The cores it used over the minute
  pub cores: Cores,
  /// Its working directory, when the system tells it
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub cwd: Option<String>,
  /// The run whose command left it, by its environment (`host_marks`): a run that ended, as a process of a run whose
  /// command runs is no outsider
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub run: Option<String>,
}

/// A holder of a minute
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MinuteHolder {
  pub run: String,
  /// The file name of its main repository
  pub repo: String,
  /// Its command as one line of at most 80 characters
  pub command: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub measure_as: Option<String>,
  #[serde(default, skip_serializing_if = "is_false")]
  pub exclusive: bool,
  /// What it counts of the host alone (`TurnEntry::need`)
  pub counted: Cores,
  /// The mean of the last runs of its command (`TurnEntry::mean`)
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub mean: Option<Cores>,
  /// It counts the whole host: no measure, a measure of the whole host, or a measurement
  #[serde(default, skip_serializing_if = "is_false")]
  pub whole: bool,
  /// Its last sample; `None` before its command, or in the first 10 s of it
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub live: Option<Cores>,
  pub since_ms: u64,
}

/// The head of the queue of a minute
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MinuteHead {
  pub run: String,
  pub repo: String,
  pub command: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub measure_as: Option<String>,
  #[serde(default, skip_serializing_if = "is_false")]
  pub exclusive: bool,
  /// What it needs of the host
  pub need: Cores,
  #[serde(default, skip_serializing_if = "is_false")]
  pub whole: bool,
  /// It is admitted at its next look (`host_turn::admits`)
  #[serde(default, skip_serializing_if = "is_false")]
  pub fits: bool,
  /// When it joined the queue
  pub since_ms: u64,
  /// The drain of an exclusive head
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub drain: Option<MinuteDrain>,
  /// The run that may pass an exclusive head whose drain ended (`host_turn::passer`)
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub passer: Option<String>,
}

/// The drain of an exclusive head of a minute (`host_turn::HeadDrain`)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum MinuteDrain {
  Pending,
  Draining {
    until_ms: u64,
  },
  Ended {
    ended_ms: u64,
  },
  /// A state of a later build
  #[serde(other)]
  Other,
}

impl From<HeadDrain> for MinuteDrain {
  fn from(drain: HeadDrain) -> Self {
    match drain {
      HeadDrain::Pending => Self::Pending,
      HeadDrain::Draining { until_ms } => Self::Draining { until_ms },
      HeadDrain::Ended { ended_ms } => Self::Ended { ended_ms },
    }
  }
}

/// Why no run of the queue started at a minute: of the run that can start, the head of the queue or the run that may
/// pass an exclusive head whose drain ended
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IdleCause {
  /// An exclusive run holds the host: no heavy run is admitted beside it
  Exclusive,
  /// The head is an exclusive run that drains the host: no run passes it
  Drain,
  /// The head is an exclusive run that waits for the holders to end before its drain: no run passes it
  Pending,
  /// The head is an exclusive run whose drain ended, it waits for a quiet host, and no run behind it may pass it
  Quiet,
  /// The run takes the whole host, by no measure or a measure of the whole host, beside holders or a busy host
  WholeHost,
  /// A holder whose command runs counts the whole host: no measure in its grace, or a measure of the whole host
  WholeHolder,
  /// The run would fit but for the holders whose command has not run yet: they count their cores in their lend of a
  /// slot, their checkout or their prepare
  Slots,
  /// The run of a measure does not fit beside the holders and the busy cores outside them
  Cores,
  /// A cause of a later build
  #[serde(other)]
  Other,
}

impl IdleCause {
  /// The word of the cause in the lines of a summary
  pub const fn word(self) -> &'static str {
    match self {
      Self::Exclusive => "an exclusive run holds",
      Self::Drain => "an exclusive head drains",
      Self::Pending => "an exclusive head waits for the holders",
      Self::Quiet => "an exclusive head waits for a quiet host",
      Self::WholeHost => "the head needs the whole host",
      Self::WholeHolder => "a holder counts the whole host",
      Self::Slots => "holders before their command",
      Self::Cores => "the cores",
      Self::Other => "a cause of a later build",
    }
  }
}

/// The minute of the heavy turn of the host in `dir` at `now_ms`, with `busy` the samples of the host over it, the
/// cores of the table, else `cores`, and a drain of `drain_bar`; `None` while no heavy run holds cores or waits
pub fn minute(dir: &Path, cores: u32, now_ms: u64, drain_bar: Duration, busy: Option<MinuteBusy>) -> Result<Option<TurnMinute>> {
  let turn = read_live(dir)?;
  if turn.holders.is_empty() && turn.queue.is_empty() {
    return Ok(None);
  }
  let cores = if turn.cores > 0 { turn.cores } else { cores };
  let light = turn.light_cores();
  let (busy_now, window) = host_now(dir, now_ms);
  let outside_now = outside(&turn.holders, light, busy_now);
  let load = Load {
    outside: outside_now.unwrap_or(light),
    window,
    sampled: busy_now.is_some(),
    light: &turn.light,
    now_ms,
  };
  let drain = head_drain(dir, &turn.queue, now_ms, drain_bar);
  let judged = judge(&turn.queue, &turn.holders, drain, &load, cores);
  let head = turn.queue.first().map(|first| {
    let need = first.need(cores, now_ms);
    MinuteHead {
      run: first.ticket.run.clone(),
      repo: repo_name(&first.repo),
      command: short(&first.command),
      measure_as: first.measure_as.clone(),
      exclusive: first.exclusive,
      need: need.cores(cores),
      whole: need.is_whole_host(),
      fits: judged.head_fits,
      since_ms: first.since_ms,
      drain: drain.map(MinuteDrain::from),
      passer: judged.passer.map(|position| turn.queue[position].ticket.run.clone()),
    }
  });
  let holders = turn
    .holders
    .iter()
    .map(|holder| {
      let need = holder.need(cores, now_ms);
      MinuteHolder {
        run: holder.ticket.run.clone(),
        repo: repo_name(&holder.repo),
        command: short(&holder.command),
        measure_as: holder.measure_as.clone(),
        exclusive: holder.exclusive,
        counted: need.cores(cores),
        mean: holder.mean,
        whole: need.is_whole_host(),
        live: holder.live,
        since_ms: holder.since_ms,
      }
    })
    .collect();
  Ok(Some(TurnMinute {
    schema: SCHEMA,
    at_ms: now_ms,
    cores,
    busy: busy.map(|busy| busy.mean),
    busy_most: busy.map(|busy| busy.most),
    light,
    outside: outside_now,
    held: (!turn.holders.is_empty()).then(|| held(&turn.holders, cores, now_ms)),
    holders,
    queue: u32::try_from(turn.queue.len()).unwrap_or(u32::MAX),
    head,
    cause: judged.cause,
    outsiders: Vec::new(),
  }))
}

/// What a minute judges of the queue
struct Judged {
  head_fits: bool,
  /// The run that may pass an exclusive head whose drain ended
  passer: Option<usize>,
  cause: Option<IdleCause>,
}

/// Why no run of `queue` starts beside `holders` and `load` on a host of `cores`, with `drain` the drain of an
/// exclusive head: by the rule of the turn (`host_turn::admits`, `host_turn::passes`), the head counting its own wait for
/// the load bound, an exclusive one none
fn judge(queue: &[TurnEntry], holders: &[TurnEntry], drain: Option<HeadDrain>, load: &Load<'_>, cores: u32) -> Judged {
  let Some(first) = queue.first() else {
    return Judged {
      head_fits: false,
      passer: None,
      cause: None,
    };
  };
  let waited_out = |entry: &TurnEntry| !entry.exclusive && load.now_ms.saturating_sub(entry.since_ms) >= millis(LOAD_BOUND);
  let head_fits = admits(first, holders, load, cores, waited_out(first));
  let passer = passer(queue).filter(|_| matches!(drain, Some(HeadDrain::Ended { .. })));
  // the cause of the run that can start
  let of = |position: usize| -> Option<IdleCause> {
    let entry = &queue[position];
    if admits(entry, holders, load, cores, waited_out(entry)) {
      return None;
    }
    let started: Vec<TurnEntry> = holders.iter().filter(|holder| holder.live.is_some()).cloned().collect();
    let cause = if entry.need(cores, load.now_ms).is_whole_host() {
      IdleCause::WholeHost
    } else if started.iter().any(|holder| holder.need(cores, load.now_ms).is_whole_host()) {
      IdleCause::WholeHolder
    } else if started.len() < holders.len() && admits(entry, &started, load, cores, waited_out(entry)) {
      IdleCause::Slots
    } else {
      IdleCause::Cores
    };
    Some(cause)
  };
  let cause = if head_fits {
    None
  } else if holders.iter().any(|holder| holder.exclusive) {
    Some(IdleCause::Exclusive)
  } else if first.exclusive {
    match drain {
      Some(HeadDrain::Draining { .. }) => Some(IdleCause::Drain),
      Some(HeadDrain::Ended { .. }) => passer.map_or(Some(IdleCause::Quiet), of),
      Some(HeadDrain::Pending) | None => Some(IdleCause::Pending),
    }
  } else {
    of(0)
  };
  Judged { head_fits, passer, cause }
}

/// What the series gives the summary of `brd-host stats`
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeriesTotals {
  /// The minutes of the window
  pub minutes: u32,
  /// The minutes in which heavy runs waited
  pub waiting: u32,
  /// The mean idle cores of the host over the minutes in which heavy runs waited, by the mean busy cores of each minute;
  /// `None` without a sample
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub idle: Option<Cores>,
  /// The minutes in which heavy runs waited, by why none started, the most idle core minutes first
  #[serde(default)]
  pub causes: Vec<CauseTotal>,
  /// The processes outside the runs that the minutes named, by their command, the most core minutes first, at most
  /// [`OUTSIDER_TOTALS`]
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub outsiders: Vec<OutsiderTotal>,
}

/// How many commands of outsiders the summary names at most
pub const OUTSIDER_TOTALS: usize = 8;

/// The minutes in which the series named a command outside the runs, and the mean cores it used in them
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutsiderTotal {
  pub command: String,
  pub minutes: u32,
  pub cores: Cores,
}

/// The waiting minutes of one cause
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CauseTotal {
  /// `None`: the run that could start fitted, and started at its next look
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub cause: Option<IdleCause>,
  pub minutes: u32,
  /// The mean idle cores of its minutes with a sample
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub idle: Option<Cores>,
}

/// The idle cores of a minute: its cores less its mean busy cores; `None` without a sample
fn idle(minute: &TurnMinute) -> Option<Cores> {
  minute.busy.map(|busy| Cores(Cores::whole(minute.cores).0.saturating_sub(busy.0)))
}

/// The mean of `values`; `None` for none
fn mean(values: &[Cores]) -> Option<Cores> {
  let count = u64::try_from(values.len()).ok().filter(|&count| count > 0)?;
  let sum: u64 = values.iter().map(|cores| u64::from(cores.0)).sum();
  Some(Cores(u32::try_from((sum + count / 2) / count).unwrap_or(u32::MAX)))
}

/// The summary of `minutes`
pub fn aggregate(minutes: &[TurnMinute]) -> SeriesTotals {
  let waiting: Vec<&TurnMinute> = minutes.iter().filter(|minute| minute.queue > 0).collect();
  let mut by: BTreeMap<Option<IdleCause>, (u32, Vec<Cores>)> = BTreeMap::new();
  for minute in &waiting {
    let (count, idles) = by.entry(minute.cause).or_default();
    *count += 1;
    idles.extend(idle(minute));
  }
  let mut causes: Vec<(u64, CauseTotal)> = by
    .into_iter()
    .map(|(cause, (minutes, idles))| {
      let core_minutes: u64 = idles.iter().map(|cores| u64::from(cores.0)).sum();
      (
        core_minutes,
        CauseTotal {
          cause,
          minutes,
          idle: mean(&idles),
        },
      )
    })
    .collect();
  causes.sort_by_key(|(core_minutes, _)| std::cmp::Reverse(*core_minutes));
  let idles: Vec<Cores> = waiting.iter().filter_map(|minute| idle(minute)).collect();
  SeriesTotals {
    minutes: count(minutes.len()),
    waiting: count(waiting.len()),
    idle: mean(&idles),
    causes: causes.into_iter().map(|(_, total)| total).collect(),
    outsiders: outsider_totals(minutes),
  }
}

/// The outsiders of `minutes` by their command, the ones that a run left apart (`<command> (left by an ended run)`): the
/// minutes that named each and its mean cores in them, the most core minutes first, at most [`OUTSIDER_TOTALS`]
fn outsider_totals(minutes: &[TurnMinute]) -> Vec<OutsiderTotal> {
  let mut by: BTreeMap<String, (BTreeSet<u64>, Vec<Cores>)> = BTreeMap::new();
  for minute in minutes {
    for outsider in &minute.outsiders {
      let (named, cores) = by.entry(outsider.total_name()).or_default();
      named.insert(minute.at_ms);
      cores.push(outsider.cores);
    }
  }
  let mut totals: Vec<(u64, OutsiderTotal)> = by
    .into_iter()
    .map(|(command, (named, cores))| {
      let core_minutes: u64 = cores.iter().map(|cores| u64::from(cores.0)).sum();
      let minutes = count(named.len());
      let mean = Cores(u32::try_from(core_minutes / u64::from(minutes.max(1))).unwrap_or(u32::MAX));
      (core_minutes, OutsiderTotal { command, minutes, cores: mean })
    })
    .collect();
  totals.sort_by(|(a, x), (b, y)| b.cmp(a).then_with(|| x.command.cmp(&y.command)));
  totals.into_iter().take(OUTSIDER_TOTALS).map(|(_, total)| total).collect()
}

impl SeriesTotals {
  /// The line of the summary over the last `days` days, at most [`KEEP_DAYS`] as the series keeps them: the idle cores
  /// while heavy runs waited, by cause, and the processes outside the runs that took cores then
  pub fn line(&self, days: u32) -> String {
    let causes: Vec<String> = self
      .causes
      .iter()
      .map(|total| {
        let word = total.cause.map_or("the run that can start fitted", IdleCause::word);
        match total.idle {
          Some(idle) => format!("{word} {} min at {idle}", total.minutes),
          None => format!("{word} {} min", total.minutes),
        }
      })
      .collect();
    let idle = self.idle.map_or_else(String::new, |idle| format!(", {idle} cores idle on average"));
    let outsiders: Vec<String> = self
      .outsiders
      .iter()
      .map(|total| format!("{} {} min at {}", total.command, total.minutes, total.cores))
      .collect();
    let outside = if outsiders.is_empty() {
      String::new()
    } else {
      format!("; outside the runs, in the minutes of a load of {OUTSIDE_NOTE} or more: {}", outsiders.join(", "))
    };
    format!(
      "  heavy turn by the minute in the last {} day(s): {} min recorded, heavy runs waited in {}{idle}: {}{outside}",
      days.min(KEEP_DAYS),
      self.minutes,
      self.waiting,
      if causes.is_empty() { "no cause".to_owned() } else { causes.join(", ") }
    )
  }
}

fn count(n: usize) -> u32 {
  u32::try_from(n).unwrap_or(u32::MAX)
}

fn millis(duration: Duration) -> u64 {
  u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

/// The file name of the repository at `path`
fn repo_name(path: &str) -> String {
  Path::new(path).file_name().map_or_else(|| path.to_owned(), |name| name.to_string_lossy().into_owned())
}

impl Outsider {
  /// Its name in the totals: its command, one that a run left apart
  fn total_name(&self) -> String {
    if self.run.is_some() {
      format!("{} (left by an ended run)", self.command)
    } else {
      self.command.clone()
    }
  }

  /// The outsider `pid` that used `cores`, its command the words `argv` as one line, else its `name`, cut to 80
  /// characters
  pub fn of(pid: u32, (argv, name): (&[String], &str), cores: Cores, cwd: Option<String>) -> Self {
    let line = if argv.is_empty() {
      name.to_owned()
    } else {
      argv.join(" ").replace(['\n', '\r', '\t'], " ")
    };
    Self {
      pid,
      command: short(&line),
      cores,
      cwd,
      run: None,
    }
  }
}

/// A command of an entry of the turn, cut to 80 characters
fn short(command: &str) -> String {
  match command.char_indices().nth(COMMAND_CHARS) {
    Some((cut, _)) => format!("{}…", &command[..cut]),
    None => command.to_owned(),
  }
}

#[cfg(test)]
#[path = "host_series_test.rs"]
mod host_series_test;
