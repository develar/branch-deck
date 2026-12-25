//! The processes of a run of a host by their environment (openspec/specs/cli/host/spec.md, "serve: A process belongs to
//! the run that its environment names"; docs/design/host-runs.md, "The processes of a run"). The agent gives each
//! command `BD_HOST_RUN`, the id of its run, and every process that the command starts inherits it, also one that
//! detaches: in a group and a session of its own, reparented to the init of the system, working in `/`. Neither the
//! process group nor the parents lead to such a process, so the samples of the cores, the outsiders of the series, a
//! cancel and the give-back of a slot read the mark too.
//!
//! - **The run of a process is the one its own environment names**: a run started inside another run has its own id, so
//!   its processes are of the inner run, and no process of another run is taken for one of this one. The id of a run is
//!   used once, so a pid that the system gave to another process names no run of before.
//! - **No mark, no end**: only a process whose environment names the run is ended here, read again right before each
//!   signal, which goes only to the pid with the start time of the scan. What a run leaves for the later ones on purpose
//!   stays, whoever started it: a Bazel server and the background work of git (`ProcessScan::endable`).
//! - **Where the mark is not seen**: a program of macOS itself (`/bin/sh`, `/usr/bin/yes`), whose environment the system
//!   hides, a process of another user (`sudo`), one started with another environment (`env -i`, a container, a service
//!   that a service manager starts), and every process on Windows, where no agent runs.

use crate::host_slots::HostProcess;
use std::collections::HashMap;
use std::time::{Duration, Instant};
use sync_utils::process_scan::{Environment, ProcessInfo, ProcessScan, StartClock, environment, is_running, kill, process_list, start_clock, terminate};

/// The variable of the id of the run in the environment of its commands
pub const RUN_VARIABLE: &str = "BD_HOST_RUN";

/// The variable that tells the process tests of the agent apart: each agent of a test sets its home there, and its
/// commands inherit it. The tests give their runs the same short ids at the same time, which the agents of real hosts
/// never do, so a process with this variable is of the agent that has the same value
pub const TEST_WORLD_VARIABLE: &str = "BD_HOST_TEST_WORLD";

/// How often the end of the processes of a run looks at them again
const LOOK_EVERY: Duration = Duration::from_millis(50);

/// How long the processes of a run may take to go after SIGKILL
const KILL_WAIT: Duration = Duration::from_secs(5);

/// The age in seconds from which a process keeps the program it runs: a fork has the environment of its parent until its
/// `exec`, which a loaded host delays by seconds, so what a younger process told is read again
const SETTLED_SECONDS: u64 = 10;

/// The run that `environment` names; `None` without the variable, and in a process test for a process of another agent
fn named_run(environment: &Environment, world: Option<&str>) -> Option<String> {
  environment
    .get(RUN_VARIABLE)
    .filter(|run| !run.is_empty() && world.is_none_or(|world| environment.get(TEST_WORLD_VARIABLE).as_deref() == Some(world)))
}

/// The environment of a process could not be read: it is gone, or the system hides it
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Unread;

/// The run that the environment of the process `pid` names, `None` for none
fn run_of(pid: u32) -> Result<Option<String>, Unread> {
  let world = std::env::var(TEST_WORLD_VARIABLE).ok();
  let environment = environment(pid).ok_or(Unread)?;
  Ok(named_run(&environment, world.as_deref()))
}

/// Whether the environment of the process `pid` names the run `run`, read now
pub fn is_of_run(pid: u32, run: &str) -> bool {
  run_of(pid).is_ok_and(|named| named.as_deref() == Some(run))
}

/// What the environment of a process told
#[derive(Debug, Clone)]
struct Read {
  /// The name of its program then: another one is another program, whose environment is read again
  name: String,
  run: Option<String>,
  /// It was read past [`SETTLED_SECONDS`], so it is kept
  settled: bool,
}

/// The runs that the environments of the processes name, each environment read once: by the pid and the start of its
/// process, so a sample of a host with thousands of processes reads only the new ones
#[derive(Debug, Default)]
pub struct Marks {
  read: HashMap<(u32, u64), Read>,
}

impl Marks {
  /// The run of each process of `processes` that names one, by its pid. With `from` only of the processes that started
  /// at it or later (`process_scan::process_started`): no process older than a run is of it
  pub fn look(&mut self, processes: &[ProcessInfo], from: Option<u64>) -> HashMap<u32, String> {
    self.look_by(processes, from, start_clock(), &mut run_of)
  }

  fn look_by(
    &mut self,
    processes: &[ProcessInfo],
    from: Option<u64>,
    clock: Option<StartClock>,
    run_of: &mut dyn FnMut(u32) -> Result<Option<String>, Unread>,
  ) -> HashMap<u32, String> {
    let mut read = HashMap::with_capacity(self.read.len());
    let mut runs = HashMap::new();
    for process in processes {
      let Some(started) = process.started.filter(|started| from.is_none_or(|from| *started >= from)) else {
        continue;
      };
      let key = (process.pid, started);
      let kept = self.read.remove(&key).filter(|kept| kept.settled && kept.name == process.name);
      let Some(told) = kept.or_else(|| {
        Some(Read {
          run: run_of(process.pid).ok()?,
          name: process.name.clone(),
          settled: clock.is_some_and(|clock| clock.now.saturating_sub(started) >= clock.per_second * SETTLED_SECONDS),
        })
      }) else {
        continue;
      };
      if let Some(run) = &told.run {
        runs.insert(process.pid, run.clone());
      }
      read.insert(key, told);
    }
    // what is gone from the list goes from here too
    self.read = read;
    runs
  }
}

/// The processes of the run `run` that live and that its end may end (`ProcessScan::endable`). A run without a marked
/// process costs the list of the processes and their environments, one with some a full scan
pub fn living(run: &str, marks: &mut Marks) -> Vec<ProcessInfo> {
  let marked = marks.look(&process_list().unwrap_or_default(), None);
  if !marked.values().any(|named| named == run) {
    return Vec::new();
  }
  let scan = ProcessScan::scan();
  scan
    .endable()
    .into_iter()
    .filter(|process| marked.get(&process.pid).is_some_and(|named| named == run) && is_of_run(process.pid, run))
    .cloned()
    .collect()
}

/// What [`end`] did
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ended {
  /// The processes that it signalled and that are gone
  pub ended: Vec<HostProcess>,
  /// The ones that outlived SIGKILL
  pub left: Vec<HostProcess>,
}

/// Ends the processes of the run `run` wherever they detached to: SIGTERM to each, also to one that another one of them
/// starts meanwhile, and SIGKILL to what still runs after `term_wait`. It returns once two looks in a row found none
pub fn end(run: &str, term_wait: Duration) -> Ended {
  let mut marks = Marks::default();
  let mut asked: Vec<(u64, HostProcess)> = Vec::new();
  let started = Instant::now();
  let mut quiet = false;
  let left = loop {
    let living = living(run, &mut marks);
    if living.is_empty() {
      // a process in its `exec` at the look tells no environment: the second look sees what it became
      if quiet || asked.is_empty() {
        break Vec::new();
      }
      quiet = true;
      std::thread::sleep(LOOK_EVERY);
      continue;
    }
    quiet = false;
    if started.elapsed() >= term_wait + KILL_WAIT {
      break living;
    }
    let killing = started.elapsed() >= term_wait;
    for process in &living {
      let Some(at) = process.started else { continue };
      let new = !asked.iter().any(|(started, known)| known.pid == process.pid && *started == at);
      if new {
        asked.push((at, HostProcess::of(process)));
      }
      if killing {
        kill(process.pid, at);
      } else if new && is_running(process.pid, Some(at)) {
        terminate(process.pid);
      }
    }
    std::thread::sleep(LOOK_EVERY);
  };
  let left: Vec<HostProcess> = left.iter().map(HostProcess::of).collect();
  let ended = asked.into_iter().map(|(_, process)| process).filter(|process| !left.contains(process)).collect();
  Ended { ended, left }
}

/// `processes` in a line: `4242 (indexer --project /work), …`
pub fn describe(processes: &[HostProcess]) -> String {
  let named: Vec<String> = processes.iter().map(|process| format!("{} ({})", process.pid, process.command)).collect();
  named.join(", ")
}

#[cfg(test)]
#[path = "host_marks_test.rs"]
mod host_marks_test;
