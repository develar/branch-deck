//! The processes outside every run of the host (openspec/specs/cli/host/spec.md, "stats: serve keeps a series of the
//! heavy turn by the minute"; docs/design/host-runs.md, "The series of the heavy turn"): what took the cores of a
//! minute that no run counts, which the admission counts as the load outside the heavy runs (`host_turn::outside`).
//!
//! The writer of the series takes a snapshot of the CPU time of every process each minute ([`Outsiders::look`]). In a
//! minute whose load outside the heavy runs reached `host_series::OUTSIDE_NOTE` it names the processes that used the
//! most since the snapshot before, at most `host_series::OUTSIDERS`, leaving out every process of a run: the
//! supervisors of the runs whose commands run (the holders and the runs that are not heavy of the heavy turn), the
//! Bazel servers of the slots lent to runs, and every descendant of either, as a run counts them (`cores`). A process
//! counts its own CPU time and the time of its reaped children, less the time of its children that the snapshot before
//! saw and that are gone, so a reaped child counts once

use lease_pool::host_series::{OUTSIDERS, Outsider};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};
use sync_utils::cores::Cores;
use sync_utils::process_scan::{ProcessInfo, cpu_time, cpu_times};

/// What a snapshot keeps of a process
#[derive(Clone, Copy, Debug)]
struct Seen {
  total: Duration,
  parent: u32,
}

/// The CPU time of each process of a snapshot, by its pid and start
type Snapshot = HashMap<(u32, Option<u64>), Seen>;

/// The snapshots of the CPU time of the processes of the host, one a minute
#[derive(Debug, Default)]
pub(crate) struct Outsiders {
  last: Option<(Instant, Snapshot)>,
}

impl Outsiders {
  /// A new snapshot of `processes`, and, with `name` set, the processes that used the most cores since the snapshot
  /// before, at most `OUTSIDERS`, each from a tenth of a core up, outside the processes of `runs` (each a process of a
  /// run, its pid and start: a supervisor, a Bazel server of a lent slot) and their descendants. The first snapshot
  /// names none
  pub(crate) fn look(&mut self, processes: &[ProcessInfo], runs: &[(u32, Option<u64>)], name: bool) -> Vec<Outsider> {
    let now = Instant::now();
    let snapshot: Snapshot = processes
      .iter()
      .filter_map(|process| {
        let total = cpu_times(process.pid).map(sync_utils::process_scan::CpuTimes::total).or_else(|| cpu_time(process.pid))?;
        Some(((process.pid, process.started), Seen { total, parent: process.parent }))
      })
      .collect();
    let named = match (&self.last, name) {
      (Some((before, last)), true) => top(processes, runs, last, &snapshot, now.duration_since(*before)),
      _ => Vec::new(),
    };
    self.last = Some((now, snapshot));
    named
  }
}

/// The outsiders of `processes` over `interval` from `last` to `now`: see [`Outsiders::look`]
fn top(processes: &[ProcessInfo], runs: &[(u32, Option<u64>)], last: &Snapshot, now: &Snapshot, interval: Duration) -> Vec<Outsider> {
  let of_runs = descendants(processes, runs);
  // the time of the gone children of each parent, which its reaped time counts again
  let mut reaped: HashMap<u32, Duration> = HashMap::new();
  for seen in last.iter().filter(|(key, _)| !now.contains_key(*key)).map(|(_, seen)| seen) {
    *reaped.entry(seen.parent).or_default() += seen.total;
  }
  let mut used: Vec<(Duration, &ProcessInfo)> = processes
    .iter()
    .filter(|process| !of_runs.contains(&process.pid))
    .filter_map(|process| {
      let key = (process.pid, process.started);
      let total = now.get(&key)?.total;
      // a process new to the snapshots counts what it used in the interval at most
      let before = last.get(&key).map_or_else(|| total.saturating_sub(interval), |seen| seen.total);
      let used = total.saturating_sub(before).saturating_sub(reaped.get(&process.pid).copied().unwrap_or_default());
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
