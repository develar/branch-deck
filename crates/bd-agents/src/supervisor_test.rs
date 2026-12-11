use crate::agents_command::AgentsAnswer;
use crate::records::{AgentFile, RECORD_SCHEMA, RunKind, RunRecord, enqueue, queue, read_agent, read_json, runs, write_json};
use crate::supervisor::supervise;
use crate::test_support::{Fixture, prompt};
use crate::transcript::length;
use domain_types::error::ErrorCode;
use pretty_assertions::assert_eq;
use serde_json::{Map, json};
use std::process::Stdio;
use sync_utils::span::in_current_span;

#[test_log::test]
fn a_second_supervisor_exits_at_once() {
  let fixture = Fixture::new();
  let held = fixture.fake("w1").hold(1);
  fixture.spawn_with("w1", "brief", &[]);
  held.reached();
  let dir = fixture.agents.agent("w1");
  enqueue(&dir, prompt("queued"), |_| {}).unwrap();

  supervise(&fixture.agents, "w1", &fixture.context.launch).unwrap();
  assert_eq!(fixture.fake("w1").count(), 1, "the second supervisor ran nothing");
  assert_eq!(queue(&dir).unwrap().len(), 1, "and took nothing of the queue");

  held.release();
  fixture.threads.join();
  assert_eq!(fixture.fake("w1").count(), 2, "the first supervisor ran the queue");
}

/// The record of a run that the supervisor of `dir` started and lost, its claude `pid`
fn unended_record(fixture: &Fixture, name: &str, pid: Option<u32>) -> RunRecord {
  let agent: AgentFile = read_agent(&fixture.agents.agent(name)).unwrap().unwrap();
  RunRecord {
    schema: RECORD_SCHEMA,
    run: 2,
    generation: 1,
    session_id: agent.current().session_id.clone(),
    kind: RunKind::Prompt,
    prompt_file: None,
    effort: Some("high".to_string()),
    model: None,
    started_at: 1,
    pid,
    pid_started: pid.and_then(sync_utils::process_scan::process_started),
    supervisor_pid: None,
    supervisor_started: None,
    transcript_from: length(&agent.current().transcript),
    adopted_log: None,
    rotation: None,
    end: None,
    other: Map::new(),
  }
}

#[test_log::test]
fn the_claude_of_a_dead_supervisor_is_waited_for_and_its_end_recorded() {
  let fixture = Fixture::new();
  fixture.spawn("w1", "brief");
  let dir = fixture.agents.agent("w1");
  let agent = read_agent(&dir).unwrap().unwrap();
  // the claude that a supervisor started before it died: run 2 of the fake, held, its output the transcript
  let fake = fixture.fake("w1");
  let held = fake.hold(2);
  let transcript = std::fs::OpenOptions::new().append(true).open(&agent.current().transcript).unwrap();
  let mut command = sync_utils::child_process::windowless_command(&agent.claude);
  command
    .args(["-p", "--resume", &agent.current().session_id, "orphaned run"])
    .env("FAKE_CLAUDE", &fake.ctl)
    .current_dir(&fixture.checkout)
    .stdin(Stdio::null())
    .stdout(transcript);
  let mut child = command.spawn().unwrap();
  held.reached();
  write_json(&dir.run_file(2), &unended_record(&fixture, "w1", Some(child.id()))).unwrap();
  enqueue(&dir, prompt("after it"), |_| {}).unwrap();

  let supervisor = {
    let agents = fixture.agents.clone();
    let launch = fixture.context.launch;
    std::thread::spawn(in_current_span(move || supervise(&agents, "w1", &launch).unwrap()))
  };
  held.release();
  child.wait().unwrap();
  supervisor.join().unwrap();

  let records = runs(&dir).unwrap();
  let adopted = records[1].end.as_ref().unwrap();
  assert_eq!((adopted.lost, adopted.exit_code), (false, None));
  assert_eq!(adopted.result.as_deref(), Some("done 2: orphaned run\nsecond line"));
  assert_eq!(
    records[2].end.as_ref().unwrap().result.as_deref(),
    Some("done 3: after it\nsecond line"),
    "the queue went on"
  );
}

#[test_log::test]
fn the_run_of_a_dead_supervisor_whose_claude_is_gone_ends_as_lost() {
  let fixture = Fixture::new();
  fixture.spawn("w1", "brief");
  let dir = fixture.agents.agent("w1");
  write_json(&dir.run_file(2), &unended_record(&fixture, "w1", None)).unwrap();
  enqueue(&dir, prompt("after it"), |_| {}).unwrap();
  supervise(&fixture.agents, "w1", &fixture.context.launch).unwrap();

  let records = runs(&dir).unwrap();
  let lost = records[1].end.as_ref().unwrap();
  assert_eq!((lost.lost, lost.exit_code, lost.result.as_deref()), (true, None, None));
  assert_eq!(records[2].end.as_ref().unwrap().exit_code, Some(0), "the queue went on");
  let log = std::fs::read_to_string(dir.log()).unwrap();
  assert!(
    log.contains("close w1 run=2: its supervisor and its claude are gone") && log.contains("end w1 run=2 exit=lost"),
    "{log}"
  );
}

#[test_log::test]
fn a_lost_run_ends_at_the_last_write_of_its_transcript_and_one_with_a_result_is_not_lost() {
  let fixture = Fixture::new();
  fixture.spawn("w1", "brief");
  let dir = fixture.agents.agent("w1");
  let agent = read_agent(&dir).unwrap().unwrap();
  let written = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000);
  std::fs::File::options()
    .append(true)
    .open(&agent.current().transcript)
    .unwrap()
    .set_modified(written)
    .unwrap();
  write_json(&dir.run_file(2), &unended_record(&fixture, "w1", None)).unwrap();
  supervise(&fixture.agents, "w1", &fixture.context.launch).unwrap();
  let lost = runs(&dir).unwrap()[1].end.clone().unwrap();
  assert_eq!((lost.lost, lost.ended_at), (true, 1_000_000), "not the time it was found");

  // a run whose claude printed its result before it went with its supervisor
  let mut record = unended_record(&fixture, "w1", None);
  record.run = 3;
  record.transcript_from = 0;
  write_json(&dir.run_file(3), &record).unwrap();
  supervise(&fixture.agents, "w1", &fixture.context.launch).unwrap();
  let ended = runs(&dir).unwrap()[2].end.clone().unwrap();
  assert_eq!((ended.lost, ended.exit_code), (false, None));
  let log = std::fs::read_to_string(dir.log()).unwrap();
  assert!(
    log.contains("end w1 run=3 exit=unknown") && !log.contains("run=3 exit=lost"),
    "the log says what the record says: {log}"
  );
  assert_eq!(ended.result.as_deref(), Some("done 1: brief\nsecond line"));
}

#[test_log::test]
fn a_reader_starts_a_supervisor_for_a_run_or_a_queue_that_none_supervises() {
  let fixture = Fixture::new();
  fixture.spawn("w1", "brief");
  let dir = fixture.agents.agent("w1");
  // the supervisor died between two runs: a prompt queued, no supervisor (the one of run 1, a thread of this test, as
  // a process that is gone)
  let mut first: RunRecord = read_json(&dir.run_file(1)).unwrap().unwrap();
  first.supervisor_started = Some(1);
  write_json(&dir.run_file(1), &first).unwrap();
  fixture.run(&["list"]).unwrap();
  fixture.threads.join();
  assert_eq!(fixture.fake("w1").count(), 1, "nothing to do");
  enqueue(&dir, prompt("stalled"), |_| {}).unwrap();
  fixture.run(&["list"]).unwrap();
  fixture.threads.join();
  assert_eq!(
    runs(&dir).unwrap()[1].end.as_ref().unwrap().result.as_deref(),
    Some("done 2: stalled\nsecond line"),
    "the list started a supervisor, which ran the queue"
  );

  // the supervisor of run 3 was killed and its claude is gone
  let mut record = unended_record(&fixture, "w1", None);
  record.run = 3;
  record.supervisor_pid = Some(std::process::id());
  record.supervisor_started = Some(1);
  write_json(&dir.run_file(3), &record).unwrap();
  fixture.run(&["result", "w1"]).unwrap();
  fixture.threads.join();
  assert!(runs(&dir).unwrap()[2].end.as_ref().unwrap().lost, "the result started a supervisor, which closed the run");

  // and a wait, which then reports the end and not that w1 is idle
  record.run = 4;
  write_json(&dir.run_file(4), &record).unwrap();
  let AgentsAnswer::Wait(waited) = fixture.run(&["wait", "w1", "--timeout", "60s"]).unwrap() else {
    panic!()
  };
  fixture.threads.join();
  assert_eq!((waited.ended.len(), waited.idle.len()), (1, 0), "{waited:?}");
  assert_eq!((waited.ended[0].run.run, waited.ended[0].run.lost), (4, true));

  // a live supervisor is left alone
  fixture.run(&["list"]).unwrap();
  fixture.run(&["result", "w1"]).unwrap();
  fixture.threads.join();
  assert_eq!(fixture.fake("w1").count(), 2);
}

#[test_log::test]
fn a_prompt_that_a_stop_dropped_before_its_record_does_not_run() {
  let fixture = Fixture::new();
  fixture.spawn("w1", "brief");
  let dir = fixture.agents.agent("w1");
  let entry = enqueue(&dir, prompt("dropped"), |_| {}).unwrap().0;
  // the supervisor read the queue, then a stop dropped the entry under the lock of the agent
  std::fs::remove_file(crate::records::queue_file(&dir, entry.seq)).unwrap();
  let agent = read_agent(&dir).unwrap().unwrap();
  let mut record = crate::supervisor::new_record(&dir, &agent, RunKind::Prompt, &entry).unwrap();
  let ran = crate::supervisor::run_recorded(&fixture.agents, &dir, &agent, &mut record, "dropped", crate::supervisor::ForEntry::Taken(entry.seq)).unwrap();
  assert!(!ran);
  assert_eq!((runs(&dir).unwrap().len(), fixture.fake("w1").count()), (1, 1), "no record and no claude");
  let log = std::fs::read_to_string(dir.log()).unwrap();
  assert!(log.contains("stopped w1: the prompt left the queue before its run"), "{log}");
}

#[test_log::test]
fn a_record_with_fields_of_a_newer_brd_is_read_and_a_rewrite_keeps_them() {
  let fixture = Fixture::new();
  fixture.spawn("w1", "brief");
  let dir = fixture.agents.agent("w1");
  let mut agent: serde_json::Value = read_json(&dir.agent_file()).unwrap().unwrap();
  agent["future"] = json!({"kept": true});
  agent["generations"][0]["future_too"] = json!(7);
  write_json(&dir.agent_file(), &agent).unwrap();

  enqueue(&dir, prompt("second"), |_| {}).unwrap();
  supervise(&fixture.agents, "w1", &fixture.context.launch).unwrap();

  let after: serde_json::Value = read_json(&dir.agent_file()).unwrap().unwrap();
  assert_eq!((&after["future"], &after["generations"][0]["future_too"]), (&json!({"kept": true}), &json!(7)));
  assert_eq!(runs(&dir).unwrap()[1].end.as_ref().unwrap().exit_code, Some(0));
}

#[test_log::test]
fn a_file_of_a_higher_schema_is_refused_by_name() {
  let fixture = Fixture::new();
  fixture.spawn("w1", "brief");
  let dir = fixture.agents.agent("w1");
  let mut record: serde_json::Value = read_json(&dir.run_file(1)).unwrap().unwrap();
  record["schema"] = json!(RECORD_SCHEMA + 1);
  write_json(&dir.run_file(1), &record).unwrap();
  let error = runs(&dir).unwrap_err();
  assert!(crate::records::newer_schema(&error), "{error}");
  assert!(error.to_string().contains("was written by a newer brd (schema 2"), "{error}");
  let refused = fixture.run(&["list"]).unwrap_err();
  assert!(refused.message.contains("was written by a newer brd"), "{}", refused.message);
  assert_eq!((refused.code, refused.code.exit_code()), (ErrorCode::NewerState, 4), "not `internal`, an IO failure");

  let mut agent: serde_json::Value = read_json(&dir.agent_file()).unwrap().unwrap();
  agent["schema"] = json!(RECORD_SCHEMA + 1);
  write_json(&dir.agent_file(), &agent).unwrap();
  assert!(crate::records::newer_schema(&read_agent(&dir).unwrap_err()));
  assert_eq!(fixture.run(&["result", "w1"]).unwrap_err().code, ErrorCode::NewerState);
  enqueue(&dir, prompt("never"), |_| {}).unwrap_err();
}

#[test_log::test]
fn an_error_of_an_operation_the_system_does_not_support_stays_internal() {
  // std maps ENOSYS, EOPNOTSUPP and ENOTSUP to the kind `Unsupported`, which is no refusal of a newer brd
  let mut errors = vec![
    std::io::Error::from(std::io::ErrorKind::Unsupported),
    std::io::Error::new(std::io::ErrorKind::Unsupported, "no"),
  ];
  #[cfg(unix)]
  errors.extend([libc::ENOSYS, libc::EOPNOTSUPP, libc::ENOTSUP].map(std::io::Error::from_raw_os_error));
  for error in &errors {
    assert_eq!(error.kind(), std::io::ErrorKind::Unsupported, "{error}");
    assert!(!crate::records::newer_schema(error), "{error}");
    assert_eq!(crate::agents_command::io_error(error).code, ErrorCode::Internal, "{error}");
  }
}
