use super::*;
use pretty_assertions::assert_eq;
use std::process::{Child, Command, Stdio};
use sync_utils::process_scan::{ProcessScan, process_list, process_started};

/// A process that keeps a core busy until it is killed, outside every run
fn busy() -> Child {
  Command::new("/bin/sh")
    .args(["-c", "while :; do :; done"])
    .stdin(Stdio::null())
    .spawn()
    .expect("a busy process")
}

/// A busy process outside every run is named with the cores it used since the snapshot before, its command and its
/// working directory; a busy process of a run, as the supervisor of a run or its descendant, is not; the first snapshot
/// names none, and a minute that does not ask names none either. The processes of the test are the two loops alone, so
/// the load of the machine that runs it names nobody else
#[test]
fn a_busy_process_outside_every_run_is_named_and_one_of_a_run_is_not() {
  let mut outside = busy();
  let mut of_run = busy();
  let ours = |processes: &[ProcessInfo]| -> Vec<ProcessInfo> {
    processes
      .iter()
      .filter(|process| process.pid == outside.id() || process.pid == of_run.id())
      .cloned()
      .collect()
  };
  let mut outsiders = Outsiders::default();
  assert_eq!(outsiders.look(&ours(&process_list().unwrap()), &[], true), [], "the first snapshot names none");
  std::thread::sleep(Duration::from_millis(1500));
  assert_eq!(outsiders.look(&ours(&process_list().unwrap()), &[], false), [], "a minute that does not ask names none");
  std::thread::sleep(Duration::from_millis(1500));
  let scan = ProcessScan::scan();
  let runs = [(of_run.id(), process_started(of_run.id()))];
  let named = outsiders.look(&ours(scan.processes()), &runs, true);
  let _ = (outside.kill(), of_run.kill(), outside.wait(), of_run.wait());
  let mine = named.iter().find(|outsider| outsider.pid == outside.id()).unwrap_or_else(|| panic!("{named:?}"));
  assert!(mine.cores > Cores(0), "a busy loop uses a core, less of it on a loaded machine: {mine:?}");
  assert_eq!(mine.command, "/bin/sh -c while :; do :; done");
  assert_eq!(
    mine.cwd.as_deref(),
    std::env::current_dir()
      .ok()
      .and_then(|dir| dir.canonicalize().ok())
      .map(|dir| dir.display().to_string())
      .as_deref()
  );
  assert!(named.iter().all(|outsider| outsider.pid != of_run.id()), "a process of a run is no outsider: {named:?}");
  assert!(named.len() <= OUTSIDERS);
}

/// The descendants of a process of a run are the run's, and a root whose start is another process's is none
#[test]
fn the_descendants_of_a_process_of_a_run_are_the_runs() {
  let process = |pid: u32, parent: u32| ProcessInfo {
    pid,
    parent,
    group: 0,
    name: String::new(),
    cwd: None,
    argv: Vec::new(),
    started: Some(u64::from(pid)),
    terminal: false,
    session_leader: false,
  };
  let processes = [process(10, 1), process(11, 10), process(12, 11), process(20, 1)];
  let mut of_run: Vec<u32> = descendants(&processes, &[(10, Some(10))]).into_iter().collect();
  of_run.sort_unstable();
  assert_eq!(of_run, [10, 11, 12]);
  assert!(descendants(&processes, &[(10, Some(99))]).is_empty(), "a pid of another start");
}
