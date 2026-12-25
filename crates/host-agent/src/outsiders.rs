//! The processes outside every run of the host (openspec/specs/cli/host/spec.md, "stats: serve keeps a series of the
//! heavy turn by the minute"; docs/design/host-runs.md, "The series of the heavy turn"): what took the cores of a
//! minute that no run counts, which the admission counts as the load outside the heavy runs (`host_turn::outside`).
//!
//! The writer of the series takes a snapshot of the CPU time of every process each minute ([`Outsiders::look`]). In a
//! minute whose load outside the heavy runs reached `host_series::OUTSIDE_NOTE` it names the processes that used the
//! most since the snapshot before, at most `host_series::OUTSIDERS`, leaving out every process of a run: the
//! supervisors of the runs whose commands run (the holders and the runs that are not heavy of the heavy turn), the
//! Bazel servers of the slots lent to runs, the processes whose environment names one of those runs
//! (`lease_pool::host_marks`), and every descendant of any, as a run counts them (`cores`). A process whose environment
//! names another run, one that ended and left it, is an outsider with that run (`Outsider::run`): its cores are no
//! run's any more, and an admission counts them as load, but the minute says whose they are. A process
//! counts its own CPU time and the time of its reaped children, less the time of its children that the snapshot before
//! saw and that are gone, so a reaped child counts once.
//!
//! The time of a reaped child is known only at its end, so a child of a run would count its whole command for its
//! parent: `serve` reaps the supervisor of each run, whose command's CPU time comes in with it, and `brd-host stats`
//! named `brd-host serve` an outsider of 8.8 cores in 344 minutes of a week. So a process that reaped a process of a
//! run since the snapshot before (a root of a run or its descendant in that snapshot, gone in this one) counts only
//! its own CPU time over that interval: the time of every child it reaped then is left out, also of a child outside
//! the runs, an undercount of one interval rather than a run counted twice. Each snapshot so marks the processes of
//! the runs; the series passes the supervisors every minute, and a Bazel server, a child of the init of the system,
//! only in the minutes that name

use lease_pool::host_marks::Marks;
use lease_pool::host_series::{OUTSIDERS, Outsider};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};
use sync_utils::cores::Cores;
use sync_utils::process_scan::{ProcessInfo, cpu_time, cpu_times};

/// What a snapshot keeps of a process
#[derive(Clone, Copy, Debug)]
struct Seen {
  /// Its own CPU time and the time of its reaped children
  total: Duration,
  /// Its own CPU time; its total where the system tells no split
  own: Duration,
  parent: u32,
  /// A process of a run at the snapshot: a root of a run or a descendant of one
  of_run: bool,
}

/// The CPU time of each process of a snapshot, by its pid and start
type Snapshot = HashMap<(u32, Option<u64>), Seen>;

/// The runs of the host whose command runs, as [`Outsiders::look`] leaves their processes out
#[derive(Debug, Default)]
pub(crate) struct Running {
  /// The processes of the runs, each with its start, whose descendants are theirs: the supervisors, the Bazel servers of
  /// the lent slots
  pub(crate) roots: Vec<(u32, Option<u64>)>,
  /// The ids of the runs, which the environment of a detached process names
  pub(crate) ids: HashSet<String>,
}

/// The snapshots of the CPU time of the processes of the host, one a minute
#[derive(Debug, Default)]
pub(crate) struct Outsiders {
  last: Option<(Instant, Snapshot)>,
  marks: Marks,
}

impl Outsiders {
  /// A new snapshot of `processes` at `now`, and, with `name` set, the processes that used the most cores since the
  /// snapshot before, at most `OUTSIDERS`, each from a tenth of a core up, outside the processes of `runs` (their
  /// roots and the processes whose environment names one of them) and their descendants. The first
  /// snapshot names none. The series passes the time of the scan; a test passes its own, so the cores of a process do
  /// not depend on the share of a core that the load of the machine leaves it
  pub(crate) fn look(&mut self, now: Instant, processes: &[ProcessInfo], runs: &Running, name: bool) -> Vec<Outsider> {
    let named_runs = self.marks.look(processes, None);
    self.look_named(now, processes, runs, &named_runs, name)
  }

  /// [`look`](Self::look) with `named_runs`, the run that the environment of each process names, by its pid
  fn look_named(&mut self, now: Instant, processes: &[ProcessInfo], runs: &Running, named_runs: &HashMap<u32, String>, name: bool) -> Vec<Outsider> {
    let detached = processes.iter().filter(|process| named_runs.get(&process.pid).is_some_and(|run| runs.ids.contains(run)));
    let roots: Vec<(u32, Option<u64>)> = detached.map(|process| (process.pid, process.started)).chain(runs.roots.iter().copied()).collect();
    let of_runs = descendants(processes, &roots);
    let snapshot: Snapshot = processes
      .iter()
      .filter_map(|process| {
        let (total, own) = match cpu_times(process.pid) {
          Some(times) => (times.total(), times.own),
          None => cpu_time(process.pid).map(|total| (total, total))?,
        };
        let seen = Seen {
          total,
          own,
          parent: process.parent,
          of_run: of_runs.contains(&process.pid),
        };
        Some(((process.pid, process.started), seen))
      })
      .collect();
    let mut named = match (&self.last, name) {
      (Some((before, last)), true) => top(processes, &of_runs, last, &snapshot, now.duration_since(*before)),
      _ => Vec::new(),
    };
    for outsider in &mut named {
      outsider.run = named_runs.get(&outsider.pid).cloned();
    }
    self.last = Some((now, snapshot));
    named
  }
}

/// The outsiders of `processes` over `interval` from `last` to `now`, with `of_runs` the processes of the runs now: see
/// [`Outsiders::look`]
fn top(processes: &[ProcessInfo], of_runs: &HashSet<u32>, last: &Snapshot, now: &Snapshot, interval: Duration) -> Vec<Outsider> {
  // the time of the gone children of each parent, which its reaped time counts again, and the parents of a gone
  // process of a run, which count their own time alone
  let mut reaped: HashMap<u32, Duration> = HashMap::new();
  let mut reaped_runs: HashSet<u32> = HashSet::new();
  for seen in last.iter().filter(|(key, _)| !now.contains_key(*key)).map(|(_, seen)| seen) {
    if seen.of_run {
      reaped_runs.insert(seen.parent);
    } else {
      *reaped.entry(seen.parent).or_default() += seen.total;
    }
  }
  // a process new to the snapshots counts what it used in the interval at most
  let since = |time: Duration, before: Option<Duration>| time.saturating_sub(before.unwrap_or_else(|| time.saturating_sub(interval)));
  let mut used: Vec<(Duration, &ProcessInfo)> = processes
    .iter()
    .filter(|process| !of_runs.contains(&process.pid))
    .filter_map(|process| {
      let key = (process.pid, process.started);
      let seen = now.get(&key)?;
      let before = last.get(&key);
      let used = if reaped_runs.contains(&process.pid) {
        since(seen.own, before.map(|before| before.own))
      } else {
        since(seen.total, before.map(|before| before.total)).saturating_sub(reaped.get(&process.pid).copied().unwrap_or_default())
      };
      Some((used, process))
    })
    .collect();
  used.sort_by(|(a, x), (b, y)| b.cmp(a).then_with(|| x.pid.cmp(&y.pid)));
  used
    .into_iter()
    .map(|(used, process)| (Cores::of(used, interval), process))
    .filter(|(cores, _)| cores.0 >= 1)
    .take(OUTSIDERS)
    .map(|(cores, process)| {
      let cwd = process.cwd.as_ref().map(|cwd| cwd.display().to_string());
      Outsider::of(process.pid, (&process.argv, &process.name), cores, cwd)
    })
    .collect()
}

/// The pids of `roots` and of every descendant of one of them in `processes`
fn descendants(processes: &[ProcessInfo], roots: &[(u32, Option<u64>)]) -> HashSet<u32> {
  let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
  for process in processes {
    children.entry(process.parent).or_default().push(process.pid);
  }
  let live: HashSet<(u32, Option<u64>)> = processes.iter().map(|process| (process.pid, process.started)).collect();
  let mut queue: Vec<u32> = roots
    .iter()
    .filter(|(pid, started)| started.is_none() || live.contains(&(*pid, *started)))
    .map(|(pid, _)| *pid)
    .collect();
  let mut seen: HashSet<u32> = queue.iter().copied().collect();
  while let Some(pid) = queue.pop() {
    for &child in children.get(&pid).into_iter().flatten() {
      if seen.insert(child) {
        queue.push(child);
      }
    }
  }
  seen
}

#[cfg(test)]
#[path = "outsiders_test.rs"]
mod outsiders_test;
