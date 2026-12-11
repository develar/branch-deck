use crate::agents_command::{AgentsAnswer, ResumeOutput, ResumeState};
use crate::records::{enqueue, runs};
use crate::supervisor::{start_supervisor, supervise_with};
use crate::test_support::{Fixture, prompt};
use domain_types::error::ErrorCode;
use pretty_assertions::assert_eq;

/// `brd agents resume <name> --prompt <a file of text> <extra>`, the supervisors not joined
fn resume(fixture: &Fixture, name: &str, text: &str, extra: &[&str]) -> ResumeOutput {
  let file = fixture.file(&format!("{name}.prompt.{}.md", fixture.fake(name).count()), text).display().to_string();
  let mut args = vec!["resume", name, "--prompt", &file];
  args.extend_from_slice(extra);
  match fixture.run(&args).unwrap() {
    AgentsAnswer::Resume(output) => output,
    answer => panic!("{answer:?}"),
  }
}

/// The text of the prompt of each run of `name`
fn prompts(fixture: &Fixture, name: &str) -> Vec<String> {
  let dir = fixture.agents.agent(name);
  runs(&dir).unwrap().iter().map(|run| std::fs::read_to_string(dir.run_prompt(run.run)).unwrap()).collect()
}

#[test_log::test]
fn a_resume_of_an_idle_agent_runs_at_once_in_its_session() {
  let fixture = Fixture::new();
  let spawned = fixture.spawn("w1", "brief");
  let output = resume(&fixture, "w1", "the next task", &[]);
  assert_eq!((output.state, output.ahead), (ResumeState::Started, 0));
  assert_eq!(AgentsAnswer::Resume(output).text(), "w1: started\n");
  fixture.threads.join();
  assert_eq!(prompts(&fixture, "w1"), ["brief", "the next task"]);
  assert_eq!(fixture.fake("w1").args(2)[..3], ["-p", "--resume", spawned.session_id.as_str()].map(str::to_string));
}

#[test_log::test]
fn two_resumes_of_a_busy_agent_run_in_their_order_after_it() {
  let fixture = Fixture::new();
  let held = fixture.fake("w1").hold(1);
  fixture.spawn_with("w1", "brief", &[]);
  held.reached();
  let first = resume(&fixture, "w1", "first", &[]);
  let second = resume(&fixture, "w1", "second", &[]);
  assert_eq!((first.state, first.ahead, second.state, second.ahead), (ResumeState::Queued, 1, ResumeState::Queued, 2));
  assert_eq!(AgentsAnswer::Resume(second).text(), "w1: queued, 2 runs ahead\n");
  held.release();
  fixture.threads.join();
  assert_eq!(prompts(&fixture, "w1"), ["brief", "first", "second"]);
}

#[test_log::test]
fn the_text_of_a_queued_prompt_is_the_one_of_its_resume() {
  let fixture = Fixture::new();
  let held = fixture.fake("w1").hold(1);
  fixture.spawn_with("w1", "brief", &[]);
  held.reached();
  let file = fixture.file("p.md", "as it was");
  fixture.run(&["resume", "w1", "--prompt", &file.display().to_string()]).unwrap();
  std::fs::write(&file, "edited after the resume").unwrap();
  held.release();
  fixture.threads.join();
  assert_eq!(prompts(&fixture, "w1")[1], "as it was");
  assert_eq!(runs(&fixture.agents.agent("w1")).unwrap()[1].prompt_file.as_deref(), Some(file.as_path()));
}

#[test_log::test]
fn a_resume_as_the_supervisor_leaves_runs_by_its_look_after_the_release() {
  let fixture = Fixture::new();
  fixture.spawn("w1", "brief");
  let dir = fixture.agents.agent("w1");
  // the resume between the last look of the supervisor and its release: its own supervisor finds the lock held
  let resumed = std::cell::Cell::new(false);
  supervise_with(&fixture.agents, "w1", &fixture.context.launch, &|| {
    if !resumed.replace(true) {
      enqueue(&dir, prompt("late"), |_| {}).unwrap();
      start_supervisor(&fixture.agents, "w1", &fixture.context.launch).unwrap();
      fixture.threads.join();
    }
  })
  .unwrap();
  assert_eq!(prompts(&fixture, "w1"), ["brief", "late"]);
}

#[test_log::test]
fn the_effort_and_the_model_of_a_resume_apply_to_its_run_only() {
  let fixture = Fixture::new();
  fixture.spawn_with("w1", "brief", &["--model", "m1"]);
  fixture.threads.join();
  resume(&fixture, "w1", "other", &["--model", "m2", "--effort", "low"]);
  fixture.threads.join();
  resume(&fixture, "w1", "plain", &[]);
  fixture.threads.join();
  let fake = fixture.fake("w1");
  let options = |n: u32| {
    let args = fake.args(n);
    let at = |flag: &str| args.iter().position(|arg| arg == flag).map(|index| args[index + 1].clone());
    (at("--model"), at("--effort"))
  };
  assert_eq!(options(2), (Some("m2".to_string()), Some("low".to_string())));
  assert_eq!(options(3), (Some("m1".to_string()), Some("high".to_string())));
}

#[test_log::test]
fn a_resume_of_an_unknown_agent_or_of_an_empty_prompt_is_refused() {
  let fixture = Fixture::new();
  fixture.spawn("w1", "brief");
  let empty = fixture.file("empty.md", "\n").display().to_string();
  let unknown = fixture.run(&["resume", "w9", "--prompt", &empty]).unwrap_err();
  assert_eq!(unknown.code, ErrorCode::UnknownAgent, "{}", unknown.message);
  let refused = fixture.run(&["resume", "w1", "--prompt", &empty]).unwrap_err();
  assert_eq!(refused.code, ErrorCode::InvalidArguments, "{}", refused.message);
  assert_eq!(fixture.fake("w1").count(), 1);
}
