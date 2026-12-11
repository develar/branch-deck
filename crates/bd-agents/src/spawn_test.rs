use crate::agents_command::{AgentState, AgentsAnswer};
use crate::records::{EndLine, RunKind, read_agent, runs};
use crate::test_support::Fixture;
use domain_types::error::ErrorCode;
use pretty_assertions::assert_eq;

#[test_log::test]
fn a_spawn_makes_the_agent_and_runs_its_brief() {
  let fixture = Fixture::new();
  let output = fixture.spawn("w1", "Do the task\nin two lines");
  let dir = fixture.agents.agent("w1");
  assert_eq!(output.directory, dir.path().display().to_string());
  assert_eq!(output.checkout, fixture.checkout.display().to_string());

  let agent = read_agent(&dir).unwrap().unwrap();
  assert_eq!(agent.checkout, fixture.checkout);
  assert_eq!(agent.effort, "high");
  assert_eq!(agent.claude, fixture.root().join("bin/claude"));
  assert_eq!(agent.current().session_id, output.session_id);
  assert!(agent.current().session_started, "the init record of the session came");

  let records = runs(&dir).unwrap();
  assert_eq!(records.len(), 1);
  let end = records[0].end.as_ref().unwrap();
  assert_eq!((records[0].run, records[0].kind, end.exit_code), (1, RunKind::Prompt, Some(0)));
  assert_eq!(end.result.as_deref(), Some("done 1: Do the task\nsecond line"));
  assert_eq!((end.cost_usd, end.context_tokens), (Some(1.5), Some(1000)));
  assert_eq!(std::fs::read_to_string(dir.run_prompt(1)).unwrap(), "Do the task\nin two lines");

  let ends: Vec<EndLine> = std::fs::read_to_string(fixture.agents.ends_file())
    .unwrap()
    .lines()
    .map(|line| serde_json::from_str(line).unwrap())
    .collect();
  assert_eq!(ends.iter().map(|end| (end.name.as_str(), end.run)).collect::<Vec<_>>(), [("w1", 1)]);
}

#[test_log::test]
fn a_taken_name_a_bad_name_and_an_empty_brief_are_refused() {
  let fixture = Fixture::new();
  fixture.spawn("w1", "brief");
  let brief = fixture.file("again.md", "again").display().to_string();
  let empty = fixture.file("empty.md", " \n").display().to_string();
  let refusal = |args: &[&str]| fixture.run(args).map(|_| ()).unwrap_err();

  let taken = refusal(&["spawn", "w1", "--brief", &brief]);
  assert_eq!((taken.code, taken.code.exit_code()), (ErrorCode::AgentExists, 4), "{}", taken.message);
  let bad = refusal(&["spawn", "../w2", "--brief", &brief]);
  assert_eq!(bad.code, ErrorCode::InvalidArguments, "{}", bad.message);
  let empty = refusal(&["spawn", "w3", "--brief", &empty]);
  assert_eq!(empty.code, ErrorCode::InvalidArguments, "{}", empty.message);
  let missing = refusal(&["spawn", "w4", "--brief", "nowhere.md"]);
  assert_eq!(missing.code, ErrorCode::InvalidArguments, "{}", missing.message);

  assert_eq!(fixture.agents.names().unwrap(), ["w1"], "nothing was written for a refusal");
  assert_eq!(runs(&fixture.agents.agent("w1")).unwrap().len(), 1);
}

#[test_log::test]
fn the_first_run_starts_the_session_and_the_second_resumes_it() {
  let fixture = Fixture::new();
  let output = fixture.spawn("w1", "brief");
  let dir = fixture.agents.agent("w1");
  fixture.queue_and_run("w1", "second");

  let fake = fixture.fake("w1");
  let first = fake.args(1);
  assert_eq!(
    first[..5],
    ["-p", "--session-id", output.session_id.as_str(), "--name", "w1"].map(str::to_string),
    "{first:?}"
  );
  assert_eq!(
    first[5..],
    ["--effort", "high", "--dangerously-skip-permissions", "--output-format", "stream-json", "--verbose", "brief"].map(str::to_string)
  );
  assert_eq!(fake.args(2)[..3], ["-p", "--resume", output.session_id.as_str()].map(str::to_string));
  assert_eq!((fake.cwd(1), fake.cwd(2)), (fixture.checkout.clone(), fixture.checkout));

  let transcript = std::fs::read_to_string(dir.transcript(1)).unwrap();
  assert_eq!(transcript.matches("\"type\":\"result\"").count(), 2, "{transcript}");
}

#[test_log::test]
fn a_first_run_that_made_no_session_starts_it_again() {
  let fixture = Fixture::new();
  let fake = fixture.fake("w1");
  fake.fail(1, 3);
  let output = fixture.spawn("w1", "brief");
  let dir = fixture.agents.agent("w1");
  let first = runs(&dir).unwrap().remove(0);
  let end = first.end.unwrap();
  assert_eq!((end.exit_code, end.result), (Some(3), None));
  assert!(!read_agent(&dir).unwrap().unwrap().current().session_started);

  fixture.queue_and_run("w1", "again");
  assert_eq!(fake.args(2)[..3], ["-p", "--session-id", output.session_id.as_str()].map(str::to_string));
}

#[test_log::test]
fn a_claude_that_fails_or_is_killed_ends_without_a_result() {
  let fixture = Fixture::new();
  fixture.fake("w1").fail(1, 1);
  fixture.fake("w2").signal(1);
  fixture.spawn("w1", "brief");
  fixture.spawn("w2", "brief");
  let end = |name: &str| runs(&fixture.agents.agent(name)).unwrap().remove(0).end.unwrap();
  let failed = end("w1");
  assert_eq!((failed.exit_code, failed.signal, failed.result), (Some(1), None, None));
  let killed = end("w2");
  assert_eq!((killed.exit_code, killed.signal, killed.result), (None, Some(15), None));
  let log = std::fs::read_to_string(fixture.agents.agent("w1").log()).unwrap();
  assert!(log.contains("failing as asked"), "the stderr of claude goes to the log: {log}");
  assert!(log.contains("end w1 run=1 exit=1"), "{log}");
}

#[test_log::test]
fn the_result_of_the_last_run_and_of_a_run_by_number() {
  let fixture = Fixture::new();
  fixture.spawn("w1", "first brief");
  fixture.queue_and_run("w1", "second prompt");

  let result = |args: &[&str]| match fixture.run(args).unwrap() {
    AgentsAnswer::Result(output) => output,
    answer => panic!("{answer:?}"),
  };
  let last = result(&["result", "w1"]);
  assert_eq!((last.run.run, last.run.result.as_deref()), (2, Some("done 2: second prompt\nsecond line")));
  let first = result(&["result", "w1", "--run", "1"]);
  assert_eq!(first.run.result.as_deref(), Some("done 1: first brief\nsecond line"));
  let text = AgentsAnswer::Result(first).text();
  assert!(text.starts_with("w1 run 1 (generation 1): exit 0, "), "{text}");
  assert!(text.ends_with("\n\ndone 1: first brief\nsecond line\n"), "{text}");
}

#[test_log::test]
fn an_unknown_agent_and_a_run_that_is_not_there_are_refused() {
  let fixture = Fixture::new();
  fixture.spawn("w1", "brief");
  let unknown = fixture.run(&["result", "w9"]).unwrap_err();
  assert_eq!((unknown.code, unknown.code.exit_code()), (ErrorCode::UnknownAgent, 2), "{}", unknown.message);
  let missing = fixture.run(&["result", "w1", "--run", "7"]).unwrap_err();
  assert_eq!(missing.code, ErrorCode::InvalidArguments, "{}", missing.message);
}

#[test_log::test]
fn the_list_names_each_agent_with_its_state() {
  let fixture = Fixture::new();
  fixture.spawn("w2", "brief");
  let held = fixture.fake("w1").hold(1);
  fixture.spawn_with("w1", "brief", &[]);
  held.reached();
  let AgentsAnswer::List(list) = fixture.run(&["list"]).unwrap() else { panic!() };
  assert_eq!(
    list.agents.iter().map(|agent| (agent.name.as_str(), agent.state)).collect::<Vec<_>>(),
    [("w1", AgentState::Running), ("w2", AgentState::Idle)]
  );
  let text = AgentsAnswer::List(list).text();
  assert!(text.lines().next().unwrap().starts_with("w1 "), "{text}");
  held.release();
  fixture.threads.join();
}
