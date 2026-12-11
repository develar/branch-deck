use crate::agents_command::{AgentState, AgentsAnswer, AgentsContext, StatusOutput, StopOutput};
use crate::records::{Rotation, RunKind, read_agent, runs};
use crate::supervisor::Launch;
use crate::test_support::Fixture;
use domain_types::error::ErrorCode;
use pretty_assertions::assert_eq;
use std::path::{Path, PathBuf};

fn status(fixture: &Fixture, args: &[&str]) -> StatusOutput {
  let args: Vec<&str> = std::iter::once("status").chain(args.iter().copied()).collect();
  match fixture.run(&args).unwrap() {
    AgentsAnswer::Status(output) => output,
    answer => panic!("{answer:?}"),
  }
}

fn stop(fixture: &Fixture, args: &[&str]) -> StopOutput {
  let args: Vec<&str> = std::iter::once("stop").chain(args.iter().copied()).collect();
  match fixture.run(&args).unwrap() {
    AgentsAnswer::Stop(output) => output,
    answer => panic!("{answer:?}"),
  }
}

/// The checkout of `fixture` as the main worktree of a repository whose pool has the lease of `holder` on a slot with
/// the run `run` of brd-host without its end: the files that `brd lease` and `brd-host` write
fn lease_with_host_run(fixture: &Fixture, holder: &str, run: &str) -> PathBuf {
  lease_of_process(fixture, holder, None, run)
}

/// `lease_with_host_run`, the lease taken for the process `holder_process` (its pid and start time)
fn lease_of_process(fixture: &Fixture, holder: &str, holder_process: Option<(u32, u64)>, run: &str) -> PathBuf {
  let slot = fixture.root().join("slot");
  let runs = slot.join(".git/branch-deck/host/runs");
  std::fs::create_dir_all(&runs).unwrap();
  std::fs::write(runs.join(format!("{run}.host")), "studio").unwrap();
  std::fs::write(runs.join("1792-1.host"), "studio").unwrap();
  std::fs::write(runs.join("1792-1.end.json"), "{}").unwrap();
  let state = fixture.checkout.join(".git/branch-deck");
  std::fs::create_dir_all(&state).unwrap();
  let mut leases =
    serde_json::json!({"slots": [{"name": "s1", "path": slot, "lease": {"id": "L1", "holder": holder, "leased_at": 7, "state": "ready", "pid": 1, "source_head": "abc"}}]});
  if let Some((pid, started)) = holder_process {
    leases["slots"][0]["lease"]["holder_pid"] = pid.into();
    leases["slots"][0]["lease"]["holder_started"] = started.into();
  }
  std::fs::write(state.join("leases.json"), leases.to_string()).unwrap();
  slot
}

/// A repository `repo2` whose pool has a lease of `holder` on a slot under `~/.branch-deck/pool` (`home` the root of
/// `fixture`), a linked worktree with the run `run` of brd-host without its end: a pool of this machine other than the
/// one of the checkout
fn lease_in_another_pool(fixture: &Fixture, holder: &str, run: &str) -> PathBuf {
  let repo = fixture.root().join("repo2");
  let slot = fixture.root().join(".branch-deck/pool/repo2-1/1/repo2");
  let admin = repo.join(".git/worktrees/s2");
  std::fs::create_dir_all(&admin).unwrap();
  std::fs::create_dir_all(&slot).unwrap();
  std::fs::write(admin.join("commondir"), "../..").unwrap();
  std::fs::write(admin.join("gitdir"), format!("{}\n", slot.join(".git").display())).unwrap();
  std::fs::write(slot.join(".git"), format!("gitdir: {}\n", admin.display())).unwrap();
  let runs = admin.join("branch-deck/host/runs");
  std::fs::create_dir_all(&runs).unwrap();
  std::fs::write(runs.join(format!("{run}.host")), "studio").unwrap();
  let leases =
    serde_json::json!({"slots": [{"name": "s2", "path": slot, "lease": {"id": "L2", "holder": holder, "leased_at": 8, "state": "ready", "pid": 1, "source_head": "abc"}}]});
  std::fs::create_dir_all(repo.join(".git/branch-deck")).unwrap();
  std::fs::write(repo.join(".git/branch-deck/leases.json"), leases.to_string()).unwrap();
  slot
}

fn paths(output: &StatusOutput, name: &str) -> Vec<String> {
  output
    .agents
    .iter()
    .find(|agent| agent.name == name)
    .unwrap()
    .leases
    .iter()
    .map(|lease| lease.path.clone())
    .collect()
}

#[test_log::test]
fn the_status_names_a_running_agent_and_an_idle_one_with_their_facts_and_the_load() {
  let fixture = Fixture::new();
  fixture.spawn("w2", "idle brief");
  let held = fixture.fake("w1").hold(2);
  fixture.spawn("w1", "brief");
  let prompt = fixture.file("p.md", "second task").display().to_string();
  fixture.run(&["resume", "w1", "--prompt", &prompt]).unwrap();
  held.reached();

  let output = status(&fixture, &[]);
  let [w1, w2] = output.agents.as_slice() else { panic!("{output:?}") };
  assert_eq!((w1.name.as_str(), w1.state, w1.run.as_ref().map(|run| run.run)), ("w1", AgentState::Running, Some(2)));
  assert_eq!((w2.name.as_str(), w2.state, w2.run.is_none()), ("w2", AgentState::Idle, true));
  assert_eq!(w2.last.as_ref().and_then(|last| last.result.as_deref()), Some("done 1: idle brief\nsecond line"));
  assert_eq!((w2.context_tokens, w2.cost_usd, w2.generation), (Some(1000), Some(1.5), 1));
  assert!(output.host.cores > 0);
  let text = AgentsAnswer::Status(output).text();
  let lines: Vec<&str> = text.lines().collect();
  assert!(lines[0].starts_with("w1") && lines[0].contains(" running: run 2 since "), "{text}");
  assert!(
    lines[1].contains(" idle  ctx 1k  $1.50  gen 1") && lines[1].ends_with("last run 1 exit 0: done 1: idle brief"),
    "{text}"
  );
  assert!(lines[2].starts_with("load "), "{text}");
  held.release();
  fixture.threads.join();
}

#[test_log::test]
fn the_status_names_the_lease_that_the_name_of_the_agent_holds() {
  let fixture = Fixture::new();
  fixture.spawn("w1", "brief");
  let slot = lease_with_host_run(&fixture, "w1", "1792-7");
  let output = status(&fixture, &["w1"]);
  assert_eq!(paths(&output, "w1"), [slot.display().to_string()]);
  let runs: Vec<&str> = output.agents[0].host_runs.iter().map(|run| run.run.as_str()).collect();
  assert_eq!(runs, ["1792-7"], "the run with its end is no run held");
  let text = AgentsAnswer::Status(output).text();
  assert!(text.contains(&format!("  lease {}  host runs 1792-7", slot.display())), "{text}");
}

#[test_log::test]
fn a_stop_drops_the_queue_and_ends_the_run_with_sigterm() {
  let fixture = Fixture::new();
  let held = fixture.fake("w1").hold(1);
  fixture.spawn_with("w1", "brief", &[]);
  held.reached();
  let prompt = fixture.file("later.md", "later").display().to_string();
  fixture.run(&["resume", "w1", "--prompt", &prompt]).unwrap();

  let output = stop(&fixture, &["w1"]);
  assert_eq!((output.stopped_run, output.signal.as_deref()), (Some(1), Some("term")));
  assert_eq!(
    output.dropped.iter().map(|prompt| prompt.prompt_file.as_deref()).collect::<Vec<_>>(),
    [Some(prompt.as_str())]
  );
  fixture.threads.join();
  let records = runs(&fixture.agents.agent("w1")).unwrap();
  assert_eq!((records.len(), records[0].end.as_ref().unwrap().signal), (1, Some(15)), "the dropped prompt never ran");
  let text = AgentsAnswer::Stop(output).text();
  assert!(text.starts_with("w1: stopped run 1 (SIGTERM)\ndropped 1 queued prompt(s): "), "{text}");

  let idle = stop(&fixture, &["w1"]);
  assert_eq!(AgentsAnswer::Stop(idle).text(), "w1: no run went on\n");
}

#[test_log::test]
fn a_stop_refuses_while_the_agent_holds_runs_of_brd_host_and_force_stops_it() {
  let fixture = Fixture::new();
  let held = fixture.fake("w1").hold(1);
  fixture.spawn_with("w1", "brief", &[]);
  held.reached();
  lease_with_host_run(&fixture, "w1", "1792-7");
  let refused = fixture.run(&["stop", "w1"]).unwrap_err();
  assert_eq!((refused.code, refused.code.exit_code()), (ErrorCode::HostRunsHeld, 4));
  assert!(refused.message.contains("1792-7 in "), "{}", refused.message);
  assert!(runs(&fixture.agents.agent("w1")).unwrap()[0].end.is_none(), "nothing was stopped");

  let forced = stop(&fixture, &["w1", "--force"]);
  assert_eq!((forced.stopped_run, forced.signal.as_deref()), (Some(1), Some("term")));
  fixture.threads.join();
}

#[test]
fn a_checkout_below_its_top_level_finds_its_repository() {
  let temp = tempfile::tempdir().unwrap();
  std::fs::create_dir_all(temp.path().join("repo/.git")).unwrap();
  std::fs::create_dir_all(temp.path().join("repo/sub/dir")).unwrap();
  assert_eq!(
    crate::facts::git_common_dir_of(&temp.path().join("repo/sub/dir")).as_deref(),
    Some(temp.path().join("repo/.git").as_path())
  );
  assert_eq!(crate::facts::git_common_dir_of(Path::new("/")), None);
}

#[test_log::test]
fn the_leases_of_an_agent_are_those_of_its_claudes_under_another_name_and_in_every_pool_of_the_machine() {
  let mut fixture = Fixture::new();
  fixture.context.home = Some(fixture.root().to_path_buf());
  fixture.spawn("w1", "brief");
  let first = runs(&fixture.agents.agent("w1")).unwrap()[0].clone();
  let claude = first.pid.zip(first.pid_started).unwrap();
  let slot = lease_of_process(&fixture, "another-name", Some(claude), "1792-7");
  let other = lease_in_another_pool(&fixture, "w1", "1792-9");

  let output = status(&fixture, &["w1"]);
  let mut leased = paths(&output, "w1");
  leased.sort();
  let mut expected = vec![slot.display().to_string(), other.display().to_string()];
  expected.sort();
  assert_eq!(leased, expected);
  let mut held: Vec<&str> = output.agents[0].host_runs.iter().map(|run| run.run.as_str()).collect();
  held.sort_unstable();
  assert_eq!(held, ["1792-7", "1792-9"]);

  let refused = fixture.run(&["stop", "w1"]).unwrap_err();
  assert_eq!(refused.code, ErrorCode::HostRunsHeld);
  assert!(refused.message.contains("1792-7 in ") && refused.message.contains("1792-9 in "), "{}", refused.message);
}

#[cfg(unix)]
#[test_log::test]
fn a_stop_refuses_when_the_run_records_of_a_checkout_cannot_be_read() {
  use std::os::unix::fs::PermissionsExt;
  let fixture = Fixture::new();
  fixture.spawn("w1", "brief");
  let runs_dir = fixture.checkout.join(".git/branch-deck/host/runs");
  std::fs::create_dir_all(&runs_dir).unwrap();
  std::fs::set_permissions(&runs_dir, std::fs::Permissions::from_mode(0o000)).unwrap();
  let readable = std::fs::read_dir(&runs_dir).is_ok();
  let answer = fixture.run(&["stop", "w1"]);
  let output = status(&fixture, &["w1"]);
  std::fs::set_permissions(&runs_dir, std::fs::Permissions::from_mode(0o755)).unwrap();
  if readable {
    // root reads the directory anyway: nothing to refuse
    return;
  }
  let refused = answer.unwrap_err();
  assert_eq!(refused.code, ErrorCode::HostRunsHeld);
  assert!(refused.message.contains("unknown runs in "), "{}", refused.message);
  assert!(output.agents[0].host_runs[0].unreadable.is_some(), "{output:?}");
}

/// Run 2 of w1, whose supervisor is gone (the pid of this test with another start time) while its claude, held, lives
fn orphaned_run(fixture: &Fixture) -> (crate::test_support::Reaped, crate::test_support::Held) {
  fixture.spawn("w1", "brief");
  let dir = fixture.agents.agent("w1");
  let (child, held) = fixture.orphaned_claude("w1", 2, "orphaned run");
  let mut record = runs(&dir).unwrap().remove(0);
  record.run = 2;
  record.pid = Some(child.id());
  record.pid_started = sync_utils::process_scan::process_started(child.id());
  record.supervisor_started = Some(1);
  record.transcript_from = crate::transcript::length(&read_agent(&dir).unwrap().unwrap().current().transcript);
  record.end = None;
  crate::records::write_json(&dir.run_file(2), &record).unwrap();
  (child, held)
}

/// `stop` of `args` in `context` while the claude `child` ends at its SIGTERM, reaped here, so that no zombie keeps it
/// alive for the supervisor
fn stop_orphaned(fixture: &Fixture, context: &AgentsContext, child: &mut std::process::Child, args: &[&str]) -> StopOutput {
  std::thread::scope(|scope| {
    let stopping = scope.spawn(|| match fixture.run_in(context, &[&["stop"], args].concat()).unwrap() {
      AgentsAnswer::Stop(output) => output,
      answer => panic!("{answer:?}"),
    });
    child.wait().unwrap();
    stopping.join().unwrap()
  })
}

#[test_log::test]
fn a_stop_of_an_agent_whose_supervisor_died_starts_one_that_records_the_end() {
  let fixture = Fixture::new();
  let (mut child, _held) = orphaned_run(&fixture);
  let stopping = stop_orphaned(&fixture, &fixture.context, &mut child, &["w1", "--grace", "120s"]);
  fixture.threads.join();
  assert_eq!((stopping.stopped_run, stopping.signal.as_deref()), (Some(2), Some("term")), "not SIGKILL after the grace");
  let end = runs(&fixture.agents.agent("w1")).unwrap()[1]
    .end
    .clone()
    .expect("the end, recorded by the supervisor the stop started");
  assert_eq!(
    (end.signal, end.lost),
    (Some(15), false),
    "a claude that was no child of the supervisor: the signal of the stop"
  );
}

#[test_log::test]
fn a_run_that_a_stop_ended_while_no_supervisor_could_start_is_recorded_stopped_not_lost() {
  let fixture = Fixture::new();
  let (mut child, _held) = orphaned_run(&fixture);
  let dir = fixture.agents.agent("w1");
  // the program of the agent is gone: the stop cannot start a supervisor and waits out its grace
  let detached = AgentsContext {
    launch: Launch::Detached,
    ..fixture.context.clone()
  };
  let stopping = stop_orphaned(&fixture, &detached, &mut child, &["w1", "--grace", "1s"]);
  assert_eq!((stopping.stopped_run, stopping.signal.as_deref()), (Some(2), Some("term")));
  assert!(runs(&dir).unwrap()[1].end.is_none(), "nobody recorded the end yet");

  // the next reader starts a supervisor, which finds the claude gone
  status(&fixture, &[]);
  fixture.threads.join();
  let end = runs(&dir).unwrap()[1].end.clone().expect("the end, recorded by the supervisor the status started");
  assert_eq!((end.signal, end.lost), (Some(15), false), "stopped, not lost");
  let log = std::fs::read_to_string(dir.log()).unwrap();
  assert!(log.contains("close w1 run=2: its supervisor is gone, its claude ended at the signal of a stop"), "{log}");
  assert!(log.contains("end w1 run=2 exit=signal 15"), "{log}");
}

#[test_log::test]
fn a_stop_during_a_handoff_run_leaves_its_continuation_to_the_next_prompt() {
  let fixture = Fixture::new();
  // run 2, the handoff run, held
  let held = fixture.fake("w1").hold(2);
  fixture.fake("w1").context(1, 500_000);
  fixture.spawn("w1", "brief");
  let dir = fixture.agents.agent("w1");
  let prompt = fixture.file("p2.md", "p2").display().to_string();
  fixture.run(&["resume", "w1", "--prompt", &prompt]).unwrap();
  held.reached();
  // the session wrote its handoff near the end of its handoff run, then the stop came
  let handoff = dir.handoff(1);
  std::fs::write(&handoff, "the handoff\n").unwrap();
  assert_eq!(stop(&fixture, &["w1"]).stopped_run, Some(2));
  fixture.threads.join();
  assert_eq!(read_agent(&dir).unwrap().unwrap().generations.len(), 2, "the handoff written made generation 2");

  fixture.queue_and_run("w1", "p3");
  let records = runs(&dir).unwrap();
  assert_eq!(
    records.iter().map(|run| run.kind).collect::<Vec<_>>(),
    [RunKind::Prompt, RunKind::Handoff, RunKind::Prompt],
    "p2 never ran"
  );
  assert_eq!(
    records[2].rotation,
    Some(Rotation::Rotated {
      from: 1,
      to: 2,
      handoff: handoff.clone()
    })
  );
  let continued = &fixture.prompts("w1")[2];
  assert!(continued.contains(&handoff.display().to_string()) && continued.ends_with("\n\np3"), "{continued}");
}
