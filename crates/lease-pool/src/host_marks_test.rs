use super::*;
use pretty_assertions::assert_eq;

/// A process `pid` of the program `name` that started at `started`
fn process(pid: u32, started: u64, name: &str) -> ProcessInfo {
  ProcessInfo {
    pid,
    parent: 1,
    group: pid,
    name: name.to_owned(),
    cwd: None,
    argv: Vec::new(),
    started: Some(started),
    terminal: false,
    session_leader: true,
  }
}

/// A look at `processes` at the second `now` whose environments name the run of `runs` by the pid; answers the runs and
/// the pids it read
fn look(marks: &mut Marks, processes: &[ProcessInfo], from: Option<u64>, now: u64, runs: &[(u32, &str)]) -> (Vec<(u32, String)>, Vec<u32>) {
  let mut read = Vec::new();
  let clock = Some(StartClock { now, per_second: 1 });
  let found = marks.look_by(processes, from, clock, &mut |pid| {
    read.push(pid);
    Ok(runs.iter().find(|(of, _)| *of == pid).map(|(_, run)| (*run).to_owned()))
  });
  let mut found: Vec<(u32, String)> = found.into_iter().collect();
  found.sort_unstable();
  (found, read)
}

/// The environment of a process is read once, when it is old enough to run its program: a later look answers from the
/// first one, of a process of a run and of any other
#[test]
fn the_environment_of_a_settled_process_is_read_once() {
  let mut marks = Marks::default();
  let processes = [process(10, 100, "indexer"), process(11, 100, "editor")];
  let runs = [(10, "1-1")];
  let of_run = vec![(10, "1-1".to_owned())];
  assert_eq!(look(&mut marks, &processes, None, 105, &runs), (of_run.clone(), vec![10, 11]), "5 s old: read");
  assert_eq!(look(&mut marks, &processes, None, 115, &runs), (of_run.clone(), vec![10, 11]), "read again, and kept");
  assert_eq!(look(&mut marks, &processes, None, 125, &[]), (of_run, vec![]), "kept");
}

/// A fork has the environment of its parent until its `exec`, so what a young process told is read again, and so is
/// one whose program changed
#[test]
fn a_process_that_ran_another_program_since_is_read_again() {
  let mut marks = Marks::default();
  assert_eq!(look(&mut marks, &[process(10, 100, "supervisor")], None, 100, &[]).0, vec![], "a fork before its exec");
  let young = look(&mut marks, &[process(10, 100, "supervisor")], None, 110, &[(10, "1-1")]);
  assert_eq!(young, (vec![(10, "1-1".to_owned())], vec![10]));
  let other = look(&mut marks, &[process(10, 100, "cleaned")], None, 120, &[]);
  assert_eq!(other, (vec![], vec![10]), "another program, without the variable");
}

/// The pid of a gone process that the system gave to another one names no run of before
#[test]
fn a_reused_pid_is_another_process() {
  let mut marks = Marks::default();
  assert_eq!(look(&mut marks, &[process(10, 100, "indexer")], None, 200, &[(10, "1-1")]).0, vec![(10, "1-1".to_owned())]);
  assert_eq!(look(&mut marks, &[process(10, 190, "indexer")], None, 200, &[]), (vec![], vec![10]));
}

/// No process older than the run is read, and one whose environment did not read is read at the next look
#[test]
fn a_look_reads_no_process_from_before_and_an_unread_one_again() {
  let mut marks = Marks::default();
  let processes = [process(10, 100, "old"), process(11, 150, "new")];
  assert_eq!(
    look(&mut marks, &processes, Some(150), 200, &[(10, "1-1"), (11, "1-1")]),
    (vec![(11, "1-1".to_owned())], vec![11])
  );
  let mut marks = Marks::default();
  let clock = Some(StartClock { now: 200, per_second: 1 });
  assert!(marks.look_by(&processes, None, clock, &mut |_| Err(Unread)).is_empty());
  assert_eq!(look(&mut marks, &processes, None, 200, &[(11, "1-1")]), (vec![(11, "1-1".to_owned())], vec![10, 11]));
}

/// The mark is the variable of the run; with the variable of the process tests a process of another agent is none
#[test]
fn a_process_is_of_the_run_its_environment_names() {
  let named = |strings: &str, world: Option<&str>| named_run(&Environment::of(strings.replace(' ', "\0").into_bytes()), world);
  assert_eq!(named("HOME=/a BD_HOST_RUN=1-1 ", None).as_deref(), Some("1-1"));
  assert_eq!(named("HOME=/a BD_HOST_AFFINITY=1-1 ", None), None);
  assert_eq!(named("BD_HOST_RUN= ", None), None, "an empty variable names none");
  assert_eq!(named("BD_HOST_RUN=1-1 BD_HOST_TEST_WORLD=/a ", Some("/a")).as_deref(), Some("1-1"));
  assert_eq!(named("BD_HOST_RUN=1-1 BD_HOST_TEST_WORLD=/b ", Some("/a")), None);
  assert_eq!(named("BD_HOST_RUN=1-1 ", Some("/a")), None);
}
