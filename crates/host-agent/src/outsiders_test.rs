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
/// the load of the machine that runs it names nobody else. The test gives each look its time: the third comes 10 ms
/// after the second, so a loop that got a millisecond of a core in the 1.5 s between them counts a tenth of a core and
/// more. On the clock of the machine a loop under a load of 150 got less than a tenth over the 1.5 s, and none was named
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
  let first = Instant::now();
  assert_eq!(
    outsiders.look(first, &ours(&process_list().unwrap()), &Running::default(), true),
    [],
    "the first snapshot names none"
  );
  std::thread::sleep(Duration::from_millis(1500));
  let second = first + Duration::from_millis(1500);
  assert_eq!(
    outsiders.look(second, &ours(&process_list().unwrap()), &Running::default(), false),
    [],
    "a minute that does not ask names none"
  );
  std::thread::sleep(Duration::from_millis(1500));
  let scan = ProcessScan::scan();
  let runs = Running {
    roots: vec![(of_run.id(), process_started(of_run.id()))],
    ..Running::default()
  };
  let named = outsiders.look(second + Duration::from_millis(10), &ours(scan.processes()), &runs, true);
  let _ = (outside.kill(), of_run.kill(), outside.wait(), of_run.wait());
  let mine = named.iter().find(|outsider| outsider.pid == outside.id()).unwrap_or_else(|| panic!("{named:?}"));
  assert!(mine.cores > Cores(0), "a busy loop uses a core: {mine:?}");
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

/// A detached process whose environment names a run whose command runs is the run's and no outsider; one that a run left
/// that ended is one, with that run
#[test]
fn a_detached_process_is_of_the_run_that_its_environment_names() {
  let (mut of_run, mut left) = (busy(), busy());
  let ours = |processes: Vec<ProcessInfo>| -> Vec<ProcessInfo> { processes.into_iter().filter(|process| process.pid == of_run.id() || process.pid == left.id()).collect() };
  let named = HashMap::from([(of_run.id(), "1-1".to_owned()), (left.id(), "2-2".to_owned())]);
  let runs = Running {
    ids: HashSet::from(["1-1".to_owned()]),
    ..Running::default()
  };
  let mut outsiders = Outsiders::default();
  let first = Instant::now();
  outsiders.look_named(first, &ours(process_list().unwrap()), &runs, &named, true);
  std::thread::sleep(Duration::from_millis(500));
  // 10 ms of the test's clock, so a loop that got a millisecond of a core counts
  let found = outsiders.look_named(first + Duration::from_millis(10), &ours(process_list().unwrap()), &runs, &named, true);
  let left_pid = left.id();
  let _ = (of_run.kill(), left.kill(), of_run.wait(), left.wait());
  let found: Vec<(u32, Option<&str>)> = found.iter().map(|outsider| (outsider.pid, outsider.run.as_deref())).collect();
  assert_eq!(found, [(left_pid, Some("2-2"))]);
}

/// A process of `pid` under `parent`, started at `pid`
fn process(pid: u32, parent: u32) -> ProcessInfo {
  ProcessInfo {
    pid,
    parent,
    group: 0,
    name: format!("p{pid}"),
    cwd: None,
    argv: Vec::new(),
    started: Some(u64::from(pid)),
    terminal: false,
    session_leader: false,
  }
}

/// What a snapshot saw of `pid` under `parent`: its total and its own CPU time in seconds
fn seen(pid: u32, parent: u32, (total, own): (u64, u64), of_run: bool) -> ((u32, Option<u64>), Seen) {
  let seen = Seen {
    total: Duration::from_secs(total),
    own: Duration::from_secs(own),
    parent,
    of_run,
  };
  ((pid, Some(u64::from(pid))), seen)
}

/// A parent that reaped a root of a run since the snapshot before, with the busy grandchild that the root reaped, is
/// no outsider by their CPU time: it counts its own time alone over that interval, as `serve` reaps the supervisor of
/// each run and the whole command comes in with it. A parent that reaped a child outside every run counts what the
/// child used since the snapshot before
#[test]
fn a_parent_is_no_outsider_by_the_cpu_time_of_a_run_that_it_reaped() {
  let interval = Duration::from_mins(1);
  // `serve` (100) reaped the supervisor (101) of a run, which reaped its command (102) that used 50 s of the minute;
  // a shell (200) reaped a compiler (201) outside every run that used 30 s of it
  let last: Snapshot = [
    seen(100, 1, (10, 10), false),
    seen(101, 100, (1, 1), true),
    seen(102, 101, (5, 5), true),
    seen(200, 1, (2, 2), false),
    seen(201, 200, (4, 4), false),
  ]
  .into();
  let now: Snapshot = [seen(100, 1, (10 + 12 + 1 + 55, 22), false), seen(200, 1, (2 + 6 + 34, 8), false)].into();
  let processes = [process(100, 1), process(200, 1)];
  let named: Vec<(u32, Cores)> = top(&processes, &HashSet::new(), &last, &now, interval)
    .into_iter()
    .map(|outsider| (outsider.pid, outsider.cores))
    .collect();
  assert_eq!(named, [(200, Cores(6)), (100, Cores(2))], "36 s of the shell and its compiler, 12 s of serve itself");
}

/// The descendants of a process of a run are the run's, and a root whose start is another process's is none
#[test]
fn the_descendants_of_a_process_of_a_run_are_the_runs() {
  let processes = [process(10, 1), process(11, 10), process(12, 11), process(20, 1)];
  let mut of_run: Vec<u32> = descendants(&processes, &[(10, Some(10))]).into_iter().collect();
  of_run.sort_unstable();
  assert_eq!(of_run, [10, 11, 12]);
  assert!(descendants(&processes, &[(10, Some(99))]).is_empty(), "a pid of another start");
}
