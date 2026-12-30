//! The processes that a run detached, which only their environment names as the run's (`BD_HOST_RUN`,
//! `lease_pool::host_marks`): the samples of the run count them, a cancel ends them, the end of the run leaves them but
//! the ones that work in its slot, and a process of another run or without the variable is left alone

use super::{AGENT_BINARY, Agent, World, eventually, process_alive, wait_for};
use host_link::proto::{Reply, Request, RunSpec};
use pretty_assertions::assert_eq;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use sync_utils::process_scan::{ProcessInfo, cpu_times, process_list};

/// A process that a run detached, killed at the end of a test, a failed one too
pub(super) struct Detached {
  pid_file: PathBuf,
}

impl Detached {
  pub(super) fn new(world: &World, name: &str) -> Self {
    Self {
      pid_file: world.home.path().join(format!("{name}.pid")),
    }
  }

  /// The shell command that detaches the process, with `options` of `host-agent-test detach` and `names` its arguments
  pub(super) fn command(&self, options: &str, names: &str) -> String {
    format!("'{}' detach {options} '{}' {names}", AGENT_BINARY.as_str(), self.pid_file.display())
  }

  /// Its pid, once it was started
  fn pid(&self) -> String {
    eventually("the start of a detached process", || self.pid_file.exists());
    fs::read_to_string(&self.pid_file).expect("the pid")
  }

  pub(super) fn alive(&self) -> bool {
    process_alive(&self.pid())
  }

  /// The process as the system lists it
  fn info(&self) -> ProcessInfo {
    let pid: u32 = self.pid().parse().expect("a pid");
    process_list().expect("the processes").into_iter().find(|process| process.pid == pid).expect("the process")
  }
}

impl Drop for Detached {
  fn drop(&mut self) {
    if let Ok(pid) = fs::read_to_string(&self.pid_file) {
      let _ = Command::new("kill").args(["-9", &pid]).stderr(std::process::Stdio::null()).status();
    }
  }
}

pub(super) fn no_repo(world: &World, run: &str, script: &str) -> RunSpec {
  RunSpec {
    repo: String::new(),
    commit: String::new(),
    fetch: Vec::new(),
    no_repo: true,
    ..world.spec(run, script)
  }
}

fn cancel(agent: &Agent<'_>, run: &str) -> String {
  match agent.reply(&Request::Cancel { run: run.to_owned() }) {
    Reply::Done { message } => message,
    reply => panic!("{reply:?}; {}", agent.dump(run)),
  }
}

/// A process that the command of a run detached, in a group of its own under the init of the system, counts in the
/// cores of the run and in its live use of the heavy turn while the run goes on. The run ends with the exit of its
/// command and does not wait for it: the process goes on, the log names it, and
/// a cancel of the ended run ends it
#[test]
fn a_detached_process_counts_in_its_run_and_outlives_it_until_a_cancel() {
  let world = World::new(1, &[]);
  let agent = world.serve_with(&[("BD_HOST_TEST_SAMPLE_MS", "200")]);
  let indexer = Detached::new(&world, "indexer");
  let gate = world.home.path().join("gate");
  agent.start(no_repo(&world, "51-1", &format!("{}; {}", indexer.command("--busy", "indexer"), wait_for(&gate))));
  let process = indexer.info();
  let supervisor: u32 = agent.supervisor_pid("51-1").parse().expect("a pid");
  let command = process_list()
    .expect("the processes")
    .into_iter()
    .find(|process| process.parent == supervisor && process.group == process.pid)
    .expect("the command of the run");
  assert_eq!(process.group, process.pid, "a group of its own");
  eventually("the reparenting of the process", || {
    indexer.info().parent != command.pid && !is_below(indexer.info().parent, command.pid)
  });

  let counted = || -> u64 {
    let cores = fs::read(world.run_dir("51-1").join("cores.json")).unwrap_or_default();
    serde_json::from_slice::<serde_json::Value>(&cores).unwrap_or_default()["cpu_ms"]
      .as_u64()
      .unwrap_or_default()
  };
  // the command waits for the gate by a loop with a CPU time of its own
  eventually("a second of the detached process in the cores of the run", || {
    let own = cpu_times(command.pid).expect("the times of the command").total();
    u128::from(counted()) >= own.as_millis() + 1000
  });
  eventually("the live cores of the run in the heavy turn", || {
    let Reply::Runs { heavy: Some(turn), .. } = agent.reply(&Request::Runs { run: None }) else {
      return false;
    };
    turn["light"]
      .as_array()
      .is_some_and(|light| light.iter().any(|run| run["run"] == "51-1" && run["live"].as_f64().is_some_and(|live| live >= 0.2)))
  });

  fs::write(&gate, "").expect("the gate opens");
  let ended = agent.follow("51-1");
  assert_eq!(ended.end, Reply::Exit { code: 0 }, "{}", agent.dump("51-1"));
  assert!(indexer.alive(), "the end of the run leaves it");
  let line = format!("brd-host: 1 detached process(es) of the run go on after its command: {} (", process.pid);
  assert!(
    ended
      .lines
      .iter()
      .any(|(_, text)| text.starts_with(&line) && text.ends_with("; `brd-host cancel` of the run ends them")),
    "{ended:?}"
  );
  let message = cancel(&agent, "51-1");
  assert!(
    message.starts_with(&format!(
      "the run 51-1 has ended already; the cancel ended 1 detached process(es) of the run: {} (",
      process.pid
    )),
    "{message}"
  );
  eventually("the end of the process", || !indexer.alive());
  assert_eq!(cancel(&agent, "51-1"), "the run 51-1 has ended already", "nothing is left");
}

/// Whether `pid` is `ancestor` or runs below it
fn is_below(pid: u32, ancestor: u32) -> bool {
  let processes = process_list().expect("the processes");
  let mut current = pid;
  for _ in 0..processes.len() {
    if current == ancestor {
      return true;
    }
    match processes.iter().find(|process| process.pid == current) {
      Some(process) if process.parent > 1 => current = process.parent,
      _ => return false,
    }
  }
  false
}

/// A cancel ends the processes that the run detached before the end of the run, one that ignores SIGTERM with SIGKILL,
/// and leaves alone a process of another run and one whose environment names no run
#[test]
fn a_cancel_ends_the_detached_processes_of_its_run_alone() {
  let world = World::new(1, &[]);
  let agent = world.serve_with(&[("BD_HOST_TEST_GROUP_TERM_MS", "500")]);
  let [mine, stubborn, unmarked, other] = ["mine", "stubborn", "unmarked", "other"].map(|name| Detached::new(&world, name));
  let gate = world.home.path().join("gate");
  agent.start(no_repo(&world, "52-2", &format!("{}; {}", other.command("", "other"), wait_for(&gate))));
  agent.start(no_repo(
    &world,
    "52-1",
    &format!(
      "{}; (trap '' TERM; {}); env -u BD_HOST_RUN {}; {}",
      mine.command("", "mine"),
      stubborn.command("", "stubborn"),
      unmarked.command("", "unmarked"),
      wait_for(&gate)
    ),
  ));
  for process in [&mine, &stubborn, &unmarked, &other] {
    assert!(process.alive());
  }
  assert_eq!(cancel(&agent, "52-1"), "the supervisor of the run 52-1 has the cancel request");
  let ended = agent.follow("52-1");
  assert!(matches!(ended.end, Reply::Exit { .. }), "{}", agent.dump("52-1"));
  assert!(!mine.alive() && !stubborn.alive(), "gone before the end of the run: {}", agent.dump("52-1"));
  assert!(
    ended.lines.iter().any(|(_, line)| line.starts_with("brd-host: ended 2 detached process(es) of the run: ")),
    "{ended:?}"
  );
  assert!(unmarked.alive(), "a process whose environment names no run");
  assert!(other.alive(), "a process of another run");
  cancel(&agent, "52-2");
  agent.follow("52-2");
  assert!(!other.alive() && unmarked.alive());
}

/// The give-back of a slot ends a detached process of the run that names a path of the slot, before the slot is idle
/// again, and leaves one that works elsewhere, as a daemon that later runs share
#[test]
fn the_give_back_ends_a_detached_process_that_works_in_the_slot() {
  let world = World::new(1, &[]);
  let agent = world.serve();
  let (indexer, daemon) = (Detached::new(&world, "indexer"), Detached::new(&world, "daemon"));
  agent.start(world.spec("53-1", &format!("{}; {}", indexer.command("", "\"$PWD\""), daemon.command("", "daemon"))));
  let ended = agent.follow("53-1");
  assert_eq!(ended.end, Reply::Exit { code: 0 }, "{}", agent.dump("53-1"));
  eventually("the give-back of the slot", || {
    let idle = agent.slots()["slots"][0]["state"]["kind"] == "idle";
    assert!(!idle || !indexer.alive(), "the slot is idle while a process of its last run works in it");
    idle
  });
  assert!(daemon.alive(), "a process that works elsewhere");
  assert!(cancel(&agent, "53-1").contains("ended 1 detached process(es) of the run"));
  assert!(!daemon.alive());
}
