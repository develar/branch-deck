use crate::agents_command::{AgentsAnswer, TIMED_OUT_EXIT, WaitOutput};
use crate::test_support::Fixture;
use crate::wait::parse_duration;
use domain_types::error::ErrorCode;
use pretty_assertions::assert_eq;
use std::time::Duration;
use sync_utils::span::in_current_span;

/// `brd agents wait <args>` of `fixture`
fn wait(fixture: &Fixture, args: &[&str]) -> WaitOutput {
  let args: Vec<&str> = std::iter::once("wait").chain(args.iter().copied()).collect();
  match fixture.run(&args).unwrap() {
    AgentsAnswer::Wait(output) => output,
    answer => panic!("{answer:?}"),
  }
}

/// The agent and the run of each end of `output`
fn ends(output: &WaitOutput) -> Vec<(&str, u32)> {
  output.ended.iter().map(|end| (end.name.as_str(), end.run.run)).collect()
}

#[test_log::test]
fn the_end_of_a_run_wakes_the_waiter_and_a_second_wait_is_not_told_again() {
  let fixture = Fixture::new();
  let held = fixture.fake("w1").hold(1);
  fixture.spawn_with("w1", "the brief", &[]);
  held.reached();
  // the cursor starts while the run goes on
  assert!(wait(&fixture, &["--timeout", "0s"]).timed_out);

  let output = std::thread::scope(|scope| {
    let waiter = scope.spawn(in_current_span(|| wait(&fixture, &["w1", "--timeout", "120s"])));
    held.release();
    waiter.join().unwrap()
  });
  fixture.threads.join();
  assert_eq!(ends(&output), [("w1", 1)]);
  assert_eq!(output.ended[0].result_head, ["done 1: the brief", "second line"]);
  let text = AgentsAnswer::Wait(output).text();
  assert!(text.starts_with("w1 run 1: exit 0 after "), "{text}");
  assert!(text.ends_with("\n  done 1: the brief\n  second line\n"), "{text}");

  let again = wait(&fixture, &["w1", "--timeout", "120s"]);
  assert_eq!(
    (ends(&again), again.idle.as_slice()),
    (vec![], ["w1".to_string()].as_slice()),
    "told once, and nothing more can come"
  );
}

#[test_log::test]
fn ends_that_came_before_the_wait_are_printed_at_once() {
  let fixture = Fixture::new();
  assert_eq!(wait(&fixture, &["--cursor", "lead"]).idle, Vec::<String>::new(), "no agent: nothing to wait for");
  fixture.spawn("w1", "brief");
  fixture.queue_and_run("w1", "second");
  let output = wait(&fixture, &["--cursor", "lead", "--lines", "1"]);
  assert_eq!(ends(&output), [("w1", 1), ("w1", 2)]);
  assert_eq!(output.ended[1].result_head, ["done 2: second"]);
}

#[test_log::test]
fn a_wait_that_times_out_exits_124() {
  let fixture = Fixture::new();
  let held = fixture.fake("w1").hold(1);
  fixture.spawn_with("w1", "brief", &[]);
  held.reached();
  let output = wait(&fixture, &["w1", "--timeout", "1s"]);
  assert!(output.timed_out && output.ended.is_empty(), "{output:?}");
  let answer = AgentsAnswer::Wait(output);
  assert_eq!(answer.exit_code(), TIMED_OUT_EXIT);
  assert_eq!(answer.text(), "timed out: no run ended\n");
  held.release();
  fixture.threads.join();
}

#[test_log::test]
fn two_waiters_of_two_cursors_each_see_every_end() {
  let fixture = Fixture::new();
  let held = fixture.fake("w1").hold(1);
  fixture.spawn_with("w1", "brief", &[]);
  held.reached();
  for cursor in ["a", "b"] {
    assert!(wait(&fixture, &["--cursor", cursor, "--timeout", "0s"]).timed_out);
  }
  let (a, b) = std::thread::scope(|scope| {
    let a = scope.spawn(in_current_span(|| wait(&fixture, &["--cursor", "a", "--timeout", "120s"])));
    let b = scope.spawn(in_current_span(|| wait(&fixture, &["--cursor", "b", "--timeout", "120s"])));
    held.release();
    (a.join().unwrap(), b.join().unwrap())
  });
  fixture.threads.join();
  assert_eq!((ends(&a), ends(&b)), (vec![("w1", 1)], vec![("w1", 1)]));
}

#[test_log::test]
fn a_new_cursor_starts_at_the_ends_there_are_and_tells_of_an_agent_made_later() {
  let fixture = Fixture::new();
  fixture.spawn("w1", "brief");
  let first = wait(&fixture, &["--cursor", "fresh"]);
  assert_eq!(
    (ends(&first), first.idle.as_slice()),
    (vec![], ["w1".to_string()].as_slice()),
    "the end before the cursor is not told"
  );
  fixture.spawn("w2", "brief");
  assert_eq!(ends(&wait(&fixture, &["--cursor", "fresh"])), [("w2", 1)]);
}

#[test_log::test]
fn every_agent_idle_answers_at_once_and_an_unknown_name_is_refused() {
  let fixture = Fixture::new();
  fixture.spawn("w1", "brief");
  wait(&fixture, &["w1"]);
  let output = wait(&fixture, &["w1"]);
  assert_eq!((ends(&output), output.idle.clone()), (vec![], vec!["w1".to_string()]));
  assert_eq!(AgentsAnswer::Wait(output).text(), "nothing to wait for: w1 idle\n");
  let unknown = fixture.run(&["wait", "w9"]).unwrap_err();
  assert_eq!(unknown.code, ErrorCode::UnknownAgent, "{}", unknown.message);
}

#[test]
fn a_duration_is_a_number_and_a_unit() {
  assert_eq!(
    ["30s", "10m", "4h", "1d", "90"].map(|text| parse_duration(text).unwrap()),
    [30, 600, 14_400, 86_400, 90].map(Duration::from_secs)
  );
  assert!(parse_duration("ten").is_err() && parse_duration("5w").is_err());
}
