use crate::agents_command::{AgentsAnswer, WaitOutput};
use crate::records::{Generation, Rotation, RunKind, read_agent, runs, update_agent};
use crate::test_support::Fixture;
use crate::wait::ends;
use pretty_assertions::assert_eq;

/// The answer of `brd agents wait w1` of the cursor `fresh` started before the resume
fn waited(fixture: &Fixture) -> WaitOutput {
  match fixture.run(&["wait", "w1", "--cursor", "fresh"]).unwrap() {
    AgentsAnswer::Wait(output) => output,
    answer => panic!("{answer:?}"),
  }
}

#[test_log::test]
fn a_context_past_the_threshold_asks_for_a_handoff_then_starts_a_fresh_session_that_reads_it() {
  let fixture = Fixture::new();
  fixture.fake("w1").context(1, 500_000);
  let request = fixture.file("request.md", "HANDOFF-REQUEST write @HANDOFF@ and stop").display().to_string();
  let spawned = fixture.spawn_with("w1", "brief", &["--handoff-request", &request]);
  fixture.threads.join();
  waited(&fixture);
  fixture.queue_and_run("w1", "the next task");

  let dir = fixture.agents.agent("w1");
  let records = runs(&dir).unwrap();
  assert_eq!(records.iter().map(|run| run.kind).collect::<Vec<_>>(), [RunKind::Prompt, RunKind::Handoff, RunKind::Prompt]);
  let handoff = dir.handoff(1);
  assert_eq!(fixture.prompts("w1")[1], format!("HANDOFF-REQUEST write {} and stop", handoff.display()));
  let fake = fixture.fake("w1");
  let asked = fake.args(2);
  assert_eq!(asked[..3], ["-p", "--resume", spawned.session_id.as_str()].map(str::to_string));
  assert!(asked.windows(2).any(|pair| pair == ["--effort", "medium"]), "{asked:?}");
  assert_eq!(std::fs::read_to_string(&handoff).unwrap(), "the handoff of run 2\n");

  let agent = read_agent(&dir).unwrap().unwrap();
  assert_eq!(agent.generations.len(), 2);
  assert_eq!(
    (agent.generations[0].session_id.as_str(), agent.generations[0].handoff.as_deref()),
    (spawned.session_id.as_str(), Some(handoff.as_path()))
  );
  let fresh = agent.current();
  assert_eq!(fake.args(3)[..5], ["-p", "--session-id", fresh.session_id.as_str(), "--name", "w1"].map(str::to_string));
  let continued = &fixture.prompts("w1")[2];
  assert!(
    continued.contains(&handoff.display().to_string()) && continued.contains(&dir.transcript(1).display().to_string()),
    "{continued}"
  );
  assert!(continued.ends_with("Then the message:\n\nthe next task"), "{continued}");
  assert_eq!((records[2].generation, records[2].session_id.as_str()), (2, fresh.session_id.as_str()));
  assert_eq!(records[2].rotation, Some(Rotation::Rotated { from: 1, to: 2, handoff }));
  assert!(
    std::fs::read_to_string(dir.transcript(2)).unwrap().contains("done 3"),
    "the fresh session has a transcript of its own"
  );

  let output = waited(&fixture);
  assert_eq!(output.ended.iter().map(|end| end.run.run).collect::<Vec<_>>(), [3], "a handoff run is no end of a wait");
  assert!(AgentsAnswer::Wait(output).text().contains("\n  (rotated the session: generation 1 to 2)\n"));
  assert!(!ends(&fixture.agents).unwrap().iter().any(|end| end.run == 2));
}

#[test_log::test]
fn a_context_under_the_threshold_runs_in_the_session() {
  let fixture = Fixture::new();
  fixture.fake("w1").context(1, 100_000);
  fixture.spawn("w1", "brief");
  fixture.queue_and_run("w1", "next");
  let records = runs(&fixture.agents.agent("w1")).unwrap();
  assert_eq!(
    records.iter().map(|run| (run.kind, run.generation, run.rotation.clone())).collect::<Vec<_>>(),
    [(RunKind::Prompt, 1, None), (RunKind::Prompt, 1, None)]
  );
}

#[test_log::test]
fn a_handoff_run_that_wrote_nothing_keeps_the_old_session_and_says_so() {
  let fixture = Fixture::new();
  fixture.fake("w1").context(1, 500_000);
  // the built-in request, which the fake does not answer with a handoff
  let spawned = fixture.spawn("w1", "brief");
  waited(&fixture);
  fixture.queue_and_run("w1", "next");

  let dir = fixture.agents.agent("w1");
  assert!(fixture.prompts("w1")[1].starts_with("Your session is being rotated to a fresh one because its context is large."));
  let records = runs(&dir).unwrap();
  let reason = "no handoff written".to_string();
  assert_eq!(records[2].rotation, Some(Rotation::Kept { reason }));
  assert_eq!(fixture.fake("w1").args(3)[..3], ["-p", "--resume", spawned.session_id.as_str()].map(str::to_string));
  assert_eq!(read_agent(&dir).unwrap().unwrap().generations.len(), 1);
  assert_eq!(fixture.prompts("w1")[2], "next");
  let log = std::fs::read_to_string(dir.log()).unwrap();
  assert!(log.contains("rotate w1: no handoff written, keeping the session"), "{log}");
  assert!(
    AgentsAnswer::Wait(waited(&fixture))
      .text()
      .contains("\n  (rotation kept the session: no handoff written)\n")
  );
}

#[test_log::test]
fn a_rotation_whose_prompt_never_ran_gives_its_continuation_to_the_next_prompt() {
  let fixture = Fixture::new();
  fixture.spawn("w1", "brief");
  let dir = fixture.agents.agent("w1");
  // the handoff run wrote its handoff and the agent moved to generation 2, then a crash before the run of the prompt
  let handoff = dir.handoff(1);
  std::fs::write(&handoff, "the handoff\n").unwrap();
  update_agent(&dir, |agent| {
    agent.current_mut().handoff = Some(handoff.clone());
    agent.generations.push(Generation::new(2, dir.transcript(2)));
  })
  .unwrap();
  fixture.queue_and_run("w1", "the next task");

  let records = runs(&dir).unwrap();
  assert_eq!(
    records[1].rotation,
    Some(Rotation::Rotated {
      from: 1,
      to: 2,
      handoff: handoff.clone()
    })
  );
  let continued = &fixture.prompts("w1")[1];
  assert!(
    continued.contains(&handoff.display().to_string()) && continued.ends_with("Then the message:\n\nthe next task"),
    "{continued}"
  );
  let agent = read_agent(&dir).unwrap().unwrap();
  assert_eq!(
    fixture.fake("w1").args(2)[..3],
    ["-p", "--session-id", agent.current().session_id.as_str()].map(str::to_string)
  );
  assert!(agent.current().session_started);

  fixture.queue_and_run("w1", "after");
  assert_eq!((fixture.prompts("w1")[2].as_str(), runs(&dir).unwrap()[2].rotation.clone()), ("after", None));
}

#[test_log::test]
fn a_prompt_that_a_stop_dropped_gets_no_handoff_run() {
  let fixture = Fixture::new();
  fixture.fake("w1").context(1, 500_000);
  fixture.spawn("w1", "brief");
  let dir = fixture.agents.agent("w1");
  let (entry, _) = crate::records::enqueue(&dir, crate::test_support::prompt("dropped"), |_| {}).unwrap();
  // the supervisor read the queue, then a stop dropped the entry under the lock of the agent
  std::fs::remove_file(crate::records::queue_file(&dir, entry.seq)).unwrap();
  let rotation = crate::rotation::rotate_if_due(&fixture.agents, &dir, &entry).unwrap();
  assert_eq!(rotation, None);
  assert_eq!((runs(&dir).unwrap().len(), fixture.fake("w1").count()), (1, 1), "no handoff record and no claude");
  assert_eq!(read_agent(&dir).unwrap().unwrap().generations.len(), 1, "the session stays");
}
