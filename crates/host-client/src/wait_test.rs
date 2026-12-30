use super::{WaitRequest, Waited};
use crate::record::{RunEnd, RunFiles, RunRecord};
use crate::testkit::{ALIAS, Answer, FakeProcesses, Hello, Said, Setup, calm, leak};
use git_ops::lease_slot::STATE_DIR;
use host_link::channel::Channel;
use host_link::proto::{FileKind, Phase, Piece, Reply, Request, RunInfo, RunRefusal, Stream};
use host_link::refusal::{Code, Refusal};
use pretty_assertions::assert_eq;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

const RUN: &str = "1-2";

/// The state of the run on the agent for each `Runs` in their order, the last one for good, with the heavy turn of the
/// host
type States = Vec<(RunInfo, Option<Value>)>;

fn info(phases: &[&str], exit: Option<i32>) -> RunInfo {
  RunInfo {
    run: RUN.to_owned(),
    affinity: "checkout-0123456789ab".to_owned(),
    commit: "c".repeat(40),
    command: vec!["cargo".to_owned(), "test".to_owned()],
    started_ms: 0,
    ended_ms: exit.map(|_| 1),
    exit,
    phases: phases.iter().map(|name| Phase { name: (*name).to_owned(), ms: 1 }).collect(),
    fetch: vec!["out/bt-runs".to_owned()],
    forgotten: false,
    refused: None,
    cores: None,
    repo: None,
    slot: None,
    artifacts: false,
    background: None,
  }
}

fn step(name: &str, ms: u64) -> Phase {
  Phase { name: name.to_owned(), ms }
}

/// What the agent of a test counts, and what it holds back
#[derive(Default)]
struct Agent {
  /// The `Runs` that came so far
  polls: AtomicUsize,
  /// The watches that came so far
  watches: AtomicUsize,
  /// The first watch breaks its link after this many states; `usize::MAX`: none breaks
  watch_breaks_after: AtomicUsize,
  /// The `Fetch` that came so far
  fetches: AtomicUsize,
  /// `Runs` answers the first state, as for a run that goes on
  held: AtomicBool,
  /// A fetch refuses
  fetch_fails: AtomicBool,
  /// The kinds of the requests in their order
  kinds: Mutex<Vec<&'static str>>,
}

impl Agent {
  fn kinds(&self) -> Vec<&'static str> {
    self.kinds.lock().unwrap_or_else(PoisonError::into_inner).clone()
  }
}

/// The end of a run that the follow sends after the steps of the host: its exit code or its refusal
#[derive(Clone, Copy)]
enum End {
  Exit(i32),
  Refused(Code, &'static str),
}

/// An agent whose run goes through `states`, and whose follow sends one line of each stream, the steps and `end`
fn agent(states: States, end: End) -> (Setup, &'static Agent) {
  let counts: &'static Agent = leak(Agent::default());
  let states: &'static States = leak(states);
  let setup = Setup::new(move |request, channel| answer(request, channel, states, end, counts));
  (setup, counts)
}

/// `agent` of the feature `watch`, whose first watch breaks its link after `breaks_after` states
fn watching_agent(states: States, end: End, breaks_after: usize) -> (Setup, &'static Agent) {
  let counts: &'static Agent = leak(Agent::default());
  counts.watch_breaks_after.store(breaks_after, Ordering::SeqCst);
  let states: &'static States = leak(states);
  let hello = Hello {
    features: vec!["heavy".to_owned(), "watch".to_owned()],
    ..Hello::default()
  };
  let setup = Setup::with_hello(hello, move |request, channel| answer(request, channel, states, end, counts));
  (setup, counts)
}

fn answer<'c>(request: &'c Request, channel: &'c mut Channel, states: &'static States, end: End, counts: &'static Agent) -> Answer<'c> {
  Box::pin(answer_async(request, channel, states, end, counts))
}

async fn answer_async(request: &Request, channel: &mut Channel, states: &States, end: End, counts: &Agent) {
  let kind = match request {
    Request::Runs { .. } => "runs",
    Request::Watch { .. } => "watch",
    Request::Follow { .. } => "follow",
    Request::Fetch { .. } => "fetch",
    Request::Forget { .. } => "forget",
    Request::Cancel { .. } => "cancel",
    _ => "other",
  };
  counts.kinds.lock().unwrap_or_else(PoisonError::into_inner).push(kind);
  let _ = match request {
    Request::Runs { .. } => {
      let poll = counts.polls.fetch_add(1, Ordering::SeqCst);
      let index = if counts.held.load(Ordering::SeqCst) { 0 } else { poll.min(states.len() - 1) };
      let (info, heavy) = states[index].clone();
      channel
        .send(&Reply::Runs {
          runs: vec![info],
          heavy,
          left_out: None,
        })
        .await
    }
    // each state once, a second apart, from the first one that no watch said yet; the first watch can break early
    Request::Watch { .. } => {
      let watch = counts.watches.fetch_add(1, Ordering::SeqCst);
      let breaks = if watch == 0 { counts.watch_breaks_after.load(Ordering::SeqCst) } else { usize::MAX };
      let mut sent = Ok(());
      for _ in 0..breaks {
        let index = counts.polls.fetch_add(1, Ordering::SeqCst).min(states.len() - 1);
        let (info, heavy) = states[index].clone();
        let ended = info.exit.is_some();
        sent = channel
          .send(&Reply::Runs {
            runs: vec![info],
            heavy,
            left_out: None,
          })
          .await;
        if ended || sent.is_err() {
          break;
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
      }
      sent
    }
    Request::Follow { .. } => {
      let replies = [
        Reply::Output {
          stream: Stream::Stdout,
          piece: Piece::of(b"test a ... ok", false),
          end: 10,
        },
        Reply::Output {
          stream: Stream::Stderr,
          piece: Piece::of(b"test result: FAILED", false),
          end: 20,
        },
        Reply::Phases {
          phases: vec![step("heavy", 1000), step("slot", 100), step("command", 2000)],
        },
        match end {
          End::Exit(code) => Reply::Exit { code },
          End::Refused(code, message) => Reply::refused(code, message),
        },
      ];
      channel.send_all(&replies).await
    }
    Request::Fetch { .. } if counts.fetch_fails.load(Ordering::SeqCst) => {
      counts.fetches.fetch_add(1, Ordering::SeqCst);
      channel.send(&Reply::refused(Code::AgentError, "the stage is gone")).await
    }
    Request::Fetch { .. } => {
      counts.fetches.fetch_add(1, Ordering::SeqCst);
      let bytes = b"hello";
      let _ = channel
        .send(&Reply::File {
          path: "out/bt-runs/1/test.log".to_owned(),
          size: bytes.len() as u64,
          executable: false,
          kind: FileKind::Staged,
        })
        .await;
      let _ = channel.send_bytes(bytes).await;
      let _ = channel.send_end().await;
      channel.send(&Reply::Fetched { files: 1, bytes: 5 }).await
    }
    Request::Forget { .. } => channel.send(&Reply::Done { message: "forgot".to_owned() }).await,
    _ => channel.send(&Reply::refused(Code::BadRequest, "not in this script")).await,
  };
}

/// The run files of the checkout of `setup`
fn files(setup: &Setup) -> RunFiles {
  RunFiles::new(&setup.repo.path().join(".git").join(STATE_DIR).join("host/runs")).unwrap()
}

/// Writes the record of the run: its files of `out/bt-runs` come back
fn record(setup: &Setup) {
  let record = RunRecord {
    commit: "c".repeat(40),
    fetch: vec!["out/bt-runs".to_owned()],
    ..RunRecord::default()
  };
  files(setup).write(RUN, &record).unwrap();
}

/// A wait of the run in the checkout of `setup`, whose `--max` passes when `past_max` says so
async fn wait(setup: &Setup, say: &(dyn Fn(&str) + Sync), presses: &(dyn Fn() -> u32 + Sync), past_max: &(dyn Fn() -> bool + Sync)) -> Waited {
  let processes = FakeProcesses::default();
  setup
    .client(&processes, say, presses)
    .with_past_max(past_max)
    .wait(&WaitRequest {
      checkout: setup.repo.path(),
      alias: ALIAS,
      run: RUN,
      max: Duration::from_mins(1),
    })
    .await
}

const fn never() -> bool {
  false
}

/// The words of each state line after its time: `run 1-2 runs its command on studio`
fn states_said(lines: &[String]) -> Vec<String> {
  lines
    .iter()
    .filter_map(|line| line.strip_prefix("brd-host: "))
    .filter(|line| line.as_bytes().get(2) == Some(&b':') && line.as_bytes().get(5) == Some(&b':'))
    .map(|line| line[9..].to_owned())
    .collect()
}

fn log_of(setup: &Setup) -> PathBuf {
  files(setup).log(RUN)
}

/// A wait says each state of the run once with its time, the first one at once; at the end of the run it takes the
/// output into the log of the run, copies the files that the record asks for, forgets the run, writes its end and says
/// the summary with the last lines of the output; it exits with the exit code of the command
#[tokio::test(start_paused = true)]
async fn a_wait_says_each_state_of_the_run_then_takes_its_log_fetches_and_forgets_it_by_its_record() {
  let (setup, agent) = agent(five_states(), End::Exit(3));
  record(&setup);
  let said = Said::default();
  let say = |line: &str| said.push(line);
  let waited = wait(&setup, &say, &calm, &never).await;
  assert_eq!((waited.exit, waited.refusal), (3, None));
  let lines = said.lines();
  assert_eq!(states_said(&lines), FIVE_STATES_SAID, "{lines:#?}");
  let kinds = agent.kinds();
  assert_eq!(kinds[kinds.len() - 3..], ["follow", "fetch", "forget"]);
  assert_eq!(std::fs::read_to_string(log_of(&setup)).unwrap(), "test a ... ok\ntest result: FAILED\n");
  assert_eq!(std::fs::read_to_string(setup.repo.path().join("out/bt-runs/1/test.log")).unwrap(), "hello");
  let end = files(&setup).read_end(RUN).unwrap().expect("the end of the run");
  assert_eq!((end.exit, end.command_exit, end.forgotten), (3, Some(3), true));
  assert_eq!(end.fetched, ["out/bt-runs/1/test.log"]);
  let summary: Vec<&str> = lines.iter().skip_while(|line| !line.contains("exited with")).map(String::as_str).collect();
  let root = setup.repo.path().canonicalize().unwrap();
  let output_line = format!("brd-host: the output of the run: {} (2 lines)", root.join(".git/branch-deck/host/runs/1-2.log").display());
  let copied_line = format!("brd-host: copied 1 files of the run 1-2 into {}", root.display());
  assert_eq!(
    summary,
    [
      "brd-host: run 1-2 on studio exited with 3 after 3.5s on the host",
      "brd-host: phases: heavy 1.0s, slot 0.1s, command 2.0s, fetch 0.4s",
      copied_line.as_str(),
      output_line.as_str(),
      "brd-host: its last 2 lines:",
      "test a ... ok",
      "test result: FAILED",
    ]
  );
}

/// What a wait says of [`five_states`]: each state once
const FIVE_STATES_SAID: [&str; 4] = [
  "run 1-2 waits for the heavy turn of studio, 1 run ahead: `brd-host runs studio` names the runs that hold it",
  "run 1-2 checks out its commit and prepares on studio",
  "run 1-2 runs its command on studio",
  "run 1-2 ended on studio",
];

/// The states of a run from start to end, through the heavy queue
fn five_states() -> States {
  let queued = json!({"holders": [{"run": "0-1", "pid": 1}], "queue": [{"run": "0-2", "pid": 2}, {"run": RUN, "pid": 3}]});
  vec![
    (info(&[], None), Some(queued.clone())),
    (info(&[], None), Some(queued)),
    (info(&["heavy", "slot"], None), None),
    (info(&["heavy", "slot", "pack_wait", "checkout", "prepare"], None), None),
    (info(&["heavy", "slot", "pack_wait", "checkout", "prepare", "command", "measure", "stage"], Some(3)), None),
  ]
}

/// A wait of [`five_states`] to its end on an agent of the feature `watch` whose first watch breaks after
/// `breaks_after` states: the states it said, and the kinds of the requests that the agent got
async fn watched_to_the_end(breaks_after: usize) -> (Vec<String>, Vec<&'static str>) {
  let (setup, agent) = watching_agent(five_states(), End::Exit(3), breaks_after);
  record(&setup);
  let said = Said::default();
  let say = |line: &str| said.push(line);
  let waited = wait(&setup, &say, &calm, &never).await;
  assert_eq!((waited.exit, waited.refusal), (3, None));
  (states_said(&said.lines()), agent.kinds())
}

/// An agent of the feature `watch` says the states of the run on one connection: the wait opens one watch, asks no
/// `Runs`, says each state once and finishes the run at its end, as a wait of polls does
#[tokio::test(start_paused = true)]
async fn a_wait_watches_the_run_on_one_connection_when_the_agent_can() {
  let (said, kinds) = watched_to_the_end(usize::MAX).await;
  assert_eq!(said, FIVE_STATES_SAID);
  assert_eq!(kinds, ["watch", "follow", "fetch", "forget"], "one connection says every state");
}

/// A watch whose link breaks connects again and goes on from the state the agent has: the wait says each state once and
/// ends the run as before
#[tokio::test(start_paused = true)]
async fn a_watch_whose_link_breaks_watches_again_and_says_each_state_once() {
  let (said, kinds) = watched_to_the_end(2).await;
  assert_eq!(said, FIVE_STATES_SAID);
  assert_eq!(kinds, ["watch", "watch", "follow", "fetch", "forget"]);
}

/// A watch past the `--max` of the wait leaves the run going with `still_running` (124) and the state it said, on one
/// connection that it drops
#[tokio::test(start_paused = true)]
async fn a_watch_past_the_max_leaves_the_run_going_with_still_running() {
  let states = vec![(info(&["heavy", "slot", "pack_wait", "checkout", "prepare"], None), None)];
  let (setup, agent) = watching_agent(states, End::Exit(0), usize::MAX);
  record(&setup);
  let seen = AtomicUsize::new(0);
  // the max passes after the first state came
  let past_max = || seen.fetch_add(1, Ordering::SeqCst) > 20;
  let waited = wait(&setup, &|_| {}, &calm, &past_max).await;
  let refusal = waited.refusal.expect("a refusal");
  assert_eq!((waited.exit, refusal.code), (124, Code::StillRunning), "{}", refusal.message);
  assert!(refusal.message.contains("it runs its command"), "{}", refusal.message);
  assert_eq!(agent.kinds(), ["watch"]);
}

/// In a lease of the pool, whose `notes.local` links to the notes of the lease, the log of the run goes into
/// `notes.local/brd-host/`, by that path in the summary: in the pool directory, not in `.git`, which a lead reads without
/// a prompt. The record and the end stay in the git directory
#[cfg(unix)]
#[tokio::test(start_paused = true)]
async fn a_wait_in_a_lease_puts_the_log_into_the_notes_of_the_lease() {
  let states = vec![(info(&["slot", "command", "stage"], Some(0)), None)];
  let (setup, _agent) = agent(states, End::Exit(0));
  let notes = git_ops::lease_slot::legacy_notes_root(&setup.repo.path().join(".git")).join("lease-1");
  std::fs::create_dir_all(&notes).unwrap();
  // the record of the notes names the checkout as the slot of the lease (`links_to_lease_notes`)
  let notes_record = json!({ "lease_id": "lease-1", "holder": "agent", "slot": setup.repo.path(), "leased_at": 1, "linked": true });
  std::fs::write(notes.with_extension("json"), serde_json::to_vec(&notes_record).unwrap()).unwrap();
  std::os::unix::fs::symlink(&notes, setup.repo.path().join("notes.local")).unwrap();
  record(&setup);
  let said = Said::default();
  let say = |line: &str| said.push(line);
  let waited = wait(&setup, &say, &calm, &never).await;
  assert_eq!((waited.exit, waited.refusal), (0, None));
  assert_eq!(std::fs::read_to_string(notes.join("brd-host/1-2.log")).unwrap(), "test a ... ok\ntest result: FAILED\n");
  let root = setup.repo.path().canonicalize().unwrap();
  let output_line = format!("brd-host: the output of the run: {} (2 lines)", root.join("notes.local/brd-host/1-2.log").display());
  assert!(said.lines().contains(&output_line), "{:#?}", said.lines());
  assert!(!root.join(".git/branch-deck/host/runs/1-2.log").exists());
  assert!(files(&setup).read_end(RUN).unwrap().is_some(), "the end stays in the git directory");
}

/// Past its `--max` a wait leaves the run going with `still_running` (124) and the state it saw; it sends no cancel and
/// finishes nothing. The next wait says the state at once and ends the run
#[tokio::test(start_paused = true)]
async fn a_wait_past_its_max_leaves_the_run_going_and_exits_124_and_the_next_one_ends_it() {
  let states = vec![(info(&["slot", "prepare"], None), None), (info(&["slot", "prepare", "command"], Some(0)), None)];
  let (setup, agent) = agent(states, End::Exit(0));
  record(&setup);
  agent.held.store(true, Ordering::SeqCst);
  let said = Said::default();
  let say = |line: &str| said.push(line);
  let past = || agent.polls.load(Ordering::SeqCst) >= 2;
  let waited = wait(&setup, &say, &calm, &past).await;
  let refusal = waited.refusal.expect("the run goes on");
  assert_eq!((waited.exit, refusal.code), (124, Code::StillRunning), "{}", refusal.message);
  assert!(
    refusal
      .message
      .contains("and it runs its command; nothing was cancelled: `brd-host wait studio 1-2` waits again"),
    "{}",
    refusal.message
  );
  assert_eq!(
    states_said(&said.lines()),
    ["run 1-2 runs its command on studio"],
    "one line for the state, whatever the polls"
  );
  assert!(agent.kinds().iter().all(|kind| *kind == "runs"), "no follow, fetch, forget or cancel: {:?}", agent.kinds());
  assert!(files(&setup).read_end(RUN).unwrap().is_none(), "nothing was finished");

  agent.held.store(false, Ordering::SeqCst);
  let said = Said::default();
  let say = |line: &str| said.push(line);
  let waited = wait(&setup, &say, &calm, &never).await;
  assert_eq!((waited.exit, waited.refusal), (0, None));
  assert_eq!(states_said(&said.lines()), ["run 1-2 ended on studio"]);
  assert_eq!(agent.kinds().last(), Some(&"forget"));
}

/// A host that never answers in the whole `--max` of a wait is `timed_out` (255), never `still_running`: a host that is
/// down must not keep an agent waiting call after call
#[tokio::test(start_paused = true)]
async fn a_wait_whose_host_never_answers_exits_255_with_timed_out() {
  let (setup, _) = agent(vec![(info(&[], None), None)], End::Exit(0));
  setup.agent.stopper().stop();
  let processes = FakeProcesses::default();
  let waited = setup
    .client(&processes, &|_| {}, &calm)
    .wait(&WaitRequest {
      checkout: setup.repo.path(),
      alias: ALIAS,
      run: RUN,
      max: Duration::from_millis(50),
    })
    .await;
  let refusal = waited.refusal.expect("no answer");
  assert_eq!((waited.exit, refusal.code), (255, Code::TimedOut), "{}", refusal.message);
  assert!(refusal.message.contains("`brd-host wait studio 1-2` asks again"), "{}", refusal.message);
}

/// A wait after the end of the run answers from its end file and asks the host only to forget a run that an earlier call
/// could not forget; once forgotten, a wait asks the host nothing
#[tokio::test(start_paused = true)]
async fn a_second_wait_after_the_end_answers_from_the_end_file_and_only_forgets() {
  let (setup, agent) = agent(vec![(info(&[], None), None)], End::Exit(0));
  let end = RunEnd {
    exit: 1,
    command_exit: Some(1),
    phases: vec![step("command", 1500)],
    fetched: vec!["out/bt-runs/1/test.log".to_owned()],
    ..RunEnd::default()
  };
  files(&setup).write_end(RUN, &end).unwrap();
  std::fs::write(log_of(&setup), "one\ntwo\n").unwrap();
  let said = Said::default();
  let say = |line: &str| said.push(line);
  let waited = wait(&setup, &say, &calm, &never).await;
  assert_eq!((waited.exit, waited.refusal), (1, None));
  assert_eq!(agent.kinds(), ["forget"]);
  assert!(files(&setup).read_end(RUN).unwrap().unwrap().forgotten);
  let lines = said.lines();
  assert!(lines.contains(&"brd-host: run 1-2 on studio exited with 1 after 1.5s on the host".to_owned()), "{lines:#?}");
  assert!(
    lines.ends_with(&["brd-host: its last 2 lines:".to_owned(), "one".to_owned(), "two".to_owned()]),
    "{lines:#?}"
  );

  let waited = wait(&setup, &|_| {}, &calm, &never).await;
  assert_eq!((waited.exit, waited.refusal), (1, None));
  assert_eq!(agent.kinds(), ["forget"], "the third call asks the host nothing");
}

/// While another process of the checkout holds the lock of the end of the run, such as the `brd-host run` of the run, a
/// wait finishes nothing and leaves with `still_running` at its `--max`
#[tokio::test(start_paused = true)]
async fn a_wait_while_another_process_finishes_the_run_exits_124_and_asks_nothing() {
  let (setup, agent) = agent(vec![(info(&[], Some(0)), None)], End::Exit(0));
  record(&setup);
  let files = files(&setup);
  let _held = files.lock(RUN, None, Duration::from_millis(1), &|| false).await.unwrap().unwrap();
  let waited = wait(&setup, &|_| {}, &calm, &|| true).await;
  let refusal = waited.refusal.expect("held");
  assert_eq!((waited.exit, refusal.code), (124, Code::StillRunning));
  assert!(
    refusal.message.starts_with("another brd-host process of this checkout finishes the run 1-2"),
    "{}",
    refusal.message
  );
  assert!(agent.kinds().is_empty(), "{:?}", agent.kinds());
}

/// A fetch that fails leaves no end file and keeps the run on the host, so the next wait copies its files again and then
/// forgets it
#[tokio::test(start_paused = true)]
async fn a_wait_whose_fetch_failed_copies_the_files_again_on_the_next_wait() {
  let (setup, agent) = agent(vec![(info(&["command"], Some(0)), None)], End::Exit(0));
  record(&setup);
  agent.fetch_fails.store(true, Ordering::SeqCst);
  let waited = wait(&setup, &|_| {}, &calm, &never).await;
  let refusal = waited.refusal.expect("the fetch failed");
  assert_eq!((waited.exit, refusal.code), (255, Code::AgentError), "{}", refusal.message);
  assert!(refusal.message.contains("`brd-host wait studio 1-2` copies them again"), "{}", refusal.message);
  assert!(files(&setup).read_end(RUN).unwrap().is_none());
  assert!(!agent.kinds().contains(&"forget"));

  agent.fetch_fails.store(false, Ordering::SeqCst);
  let waited = wait(&setup, &|_| {}, &calm, &never).await;
  assert_eq!((waited.exit, waited.refusal), (0, None));
  assert_eq!(agent.fetches.load(Ordering::SeqCst), 2);
  assert_eq!(agent.kinds().last(), Some(&"forget"));
  assert!(setup.repo.path().join("out/bt-runs/1/test.log").is_file());
}

/// A checkout without the record of the run says so, takes its output into the log but none of its files, and leaves
/// the run to its own checkout
#[tokio::test(start_paused = true)]
async fn a_wait_in_another_checkout_says_so_and_fetches_nothing() {
  let (setup, agent) = agent(vec![(info(&["command"], Some(2)), None)], End::Exit(2));
  let said = Said::default();
  let say = |line: &str| said.push(line);
  let waited = wait(&setup, &say, &calm, &never).await;
  assert_eq!((waited.exit, waited.refusal), (2, None));
  assert!(said.lines().iter().any(|line| line.contains("has no record of the run 1-2")), "{:#?}", said.lines());
  assert_eq!(agent.kinds(), ["runs", "follow"]);
  assert!(log_of(&setup).is_file());
}

/// A run that a later run superseded exits 75 with the refusal of the agent, as its `brd-host run` would, brings no
/// files and is forgotten
#[tokio::test(start_paused = true)]
async fn a_superseded_run_exits_75_with_the_refusal_of_the_agent() {
  let mut superseded = info(&["heavy"], Some(75));
  superseded.refused = Some(RunRefusal {
    code: "superseded".to_owned(),
    message: "run 1-2 was superseded by run 3-3".to_owned(),
  });
  let (setup, agent) = agent(vec![(superseded, None)], End::Refused(Code::Superseded, "run 1-2 was superseded by run 3-3"));
  record(&setup);
  let waited = wait(&setup, &|_| {}, &calm, &never).await;
  assert_eq!(waited.exit, 75);
  assert_eq!(waited.refusal.map(|refusal: Refusal| refusal.code), Some(Code::Superseded));
  assert_eq!(agent.kinds(), ["runs", "follow", "forget"]);
}

/// Ctrl+C, SIGTERM or SIGHUP leaves a wait with 130; it sends no cancel, and the run goes on
#[tokio::test(start_paused = true)]
async fn ctrl_c_leaves_a_wait_and_the_run_goes_on() {
  let (setup, agent) = agent(vec![(info(&["slot", "prepare"], None), None)], End::Exit(0));
  record(&setup);
  let presses = || u32::from(agent.polls.load(Ordering::SeqCst) >= 1);
  let waited = wait(&setup, &|_| {}, &presses, &never).await;
  let refusal = waited.refusal.expect("left");
  assert_eq!((waited.exit, refusal.code), (130, Code::Interrupted));
  assert_eq!(
    refusal.message,
    "Ctrl+C, SIGTERM or SIGHUP left the wait of the run 1-2, which goes on on studio: `brd-host wait studio 1-2` waits again"
  );
  assert!(!agent.kinds().contains(&"cancel"));
}

/// `Client::wait` returns a complete `RunReport` (`schema: 1`) on every exit path: live completion (0 and non-zero),
/// cached `RunEnd` (including legacy `RunRecord` without optional fields), `still_running` (124), `Interrupted` (130),
/// `unknown_run` (255), failed fetch preserving `command_exit`, missing `RunRecord`, and invalid run id (2)
#[tokio::test(start_paused = true)]
async fn wait_report_covers_every_exit_path_and_record_shape() {
  use crate::report::REPORT_SCHEMA;

  // 1. Live wait with full RunRecord and non-zero command_exit
  let (setup, _) = agent(five_states(), End::Exit(3));
  let full_record = RunRecord {
    commit: "c".repeat(40),
    fetch: vec!["out/bt-runs".to_owned()],
    outputs: Vec::new(),
    changes: false,
    head: Some("h".repeat(40)),
    working_tree: true,
    repository: Some("~/projects/repo".to_owned()),
    alias: Some(ALIAS.to_owned()),
  };
  files(&setup).write(RUN, &full_record).unwrap();
  let waited = wait(&setup, &|_| {}, &calm, &never).await;
  assert_eq!(waited.exit, 3);
  assert_eq!(waited.report.schema, REPORT_SCHEMA);
  assert_eq!(waited.report.alias, ALIAS);
  assert_eq!(waited.report.run.as_deref(), Some(RUN));
  assert_eq!(waited.report.commit.as_deref(), Some("c".repeat(40).as_str()));
  assert_eq!(waited.report.head.as_deref(), Some("h".repeat(40).as_str()));
  assert!(waited.report.working_tree);
  assert_eq!(waited.report.repository.as_deref(), Some("~/projects/repo"));
  assert_eq!(waited.report.exit, 3);
  assert_eq!(waited.report.command_exit, Some(3));
  assert_eq!(waited.report.refusal, None);
  assert_eq!(waited.report.fetched, ["out/bt-runs/1/test.log"]);
  assert_ne!(waited.report.phases, []);

  // 2. Cached RunEnd with legacy RunRecord JSON (missing head/working_tree/repository/alias)
  std::fs::write(
    files(&setup).dir().join(format!("{RUN}.json")),
    format!(r#"{{"commit":"{}","fetch":["out/bt-runs"],"outputs":[],"changes":false}}"#, "c".repeat(40)),
  )
  .unwrap();
  let cached = wait(&setup, &|_| {}, &calm, &never).await;
  assert_eq!(cached.exit, 3);
  assert_eq!(cached.report.schema, REPORT_SCHEMA);
  assert_eq!(cached.report.alias, ALIAS);
  assert_eq!(cached.report.run.as_deref(), Some(RUN));
  assert_eq!(cached.report.commit.as_deref(), Some("c".repeat(40).as_str()));
  assert_eq!(cached.report.head, None);
  assert!(!cached.report.working_tree);
  assert_eq!(cached.report.repository, None);
  assert_eq!(cached.report.command_exit, Some(3));
  assert_eq!(cached.report.fetched, ["out/bt-runs/1/test.log"]);

  // 3. still_running (124)
  let (setup, agent_sr) = agent(vec![(info(&["slot", "prepare"], None), None)], End::Exit(0));
  files(&setup).write(RUN, &full_record).unwrap();
  agent_sr.held.store(true, Ordering::SeqCst);
  let past = || agent_sr.polls.load(Ordering::SeqCst) >= 1;
  let sr = wait(&setup, &|_| {}, &calm, &past).await;
  assert_eq!(sr.exit, 124);
  assert_eq!(sr.report.exit, 124);
  assert_eq!(sr.report.command_exit, None);
  assert_eq!(sr.report.run.as_deref(), Some(RUN));
  assert_eq!(sr.report.head.as_deref(), Some("h".repeat(40).as_str()));
  assert_eq!(sr.report.refusal.as_ref().map(|r| r.code), Some(Code::StillRunning));

  // 4. Interrupted (130)
  let (setup, agent_int) = agent(vec![(info(&["slot", "prepare"], None), None)], End::Exit(0));
  files(&setup).write(RUN, &full_record).unwrap();
  let presses = || u32::from(agent_int.polls.load(Ordering::SeqCst) >= 1);
  let interrupted = wait(&setup, &|_| {}, &presses, &never).await;
  assert_eq!(interrupted.exit, 130);
  assert_eq!(interrupted.report.exit, 130);
  assert_eq!(interrupted.report.command_exit, None);
  assert_eq!(interrupted.report.run.as_deref(), Some(RUN));
  assert_eq!(interrupted.report.refusal.as_ref().map(|r| r.code), Some(Code::Interrupted));

  // 5. unknown_run (255)
  let mut other = info(&["command"], Some(0));
  other.run = "9-9".to_owned();
  let (setup, _) = agent(vec![(other, None)], End::Exit(0));
  let unknown = wait(&setup, &|_| {}, &calm, &never).await;
  assert_eq!(unknown.exit, 255);
  assert_eq!(unknown.report.exit, 255);
  assert_eq!(unknown.report.command_exit, None);
  assert_eq!(unknown.report.run.as_deref(), Some(RUN));
  assert_eq!(unknown.report.refusal.as_ref().map(|r| r.code), Some(Code::UnknownRun));

  // 6. Failed fetch after command ran: exit 255, refusal present, command_exit and host phases preserved
  let (setup, agent_ff) = agent(vec![(info(&["command"], Some(0)), None)], End::Exit(0));
  files(&setup).write(RUN, &full_record).unwrap();
  agent_ff.fetch_fails.store(true, Ordering::SeqCst);
  let ff = wait(&setup, &|_| {}, &calm, &never).await;
  assert_eq!(ff.exit, 255);
  assert_eq!(ff.report.exit, 255);
  assert_eq!(ff.report.command_exit, Some(0));
  assert_eq!(ff.report.refusal.as_ref().map(|r| r.code), Some(Code::AgentError));
  assert_ne!(ff.report.phases, []);

  // 7. Missing RunRecord: report enriches commit and repository from RunInfo
  let mut with_repo = info(&["command"], Some(0));
  with_repo.repo = Some("~/remote/repo".to_owned());
  let (setup, _) = agent(vec![(with_repo, None)], End::Exit(0));
  let no_rec = wait(&setup, &|_| {}, &calm, &never).await;
  assert_eq!(no_rec.exit, 0);
  assert_eq!(no_rec.report.exit, 0);
  assert_eq!(no_rec.report.command_exit, Some(0));
  assert_eq!(no_rec.report.run.as_deref(), Some(RUN));
  assert_eq!(no_rec.report.commit.as_deref(), Some("c".repeat(40).as_str()));
  assert_eq!(no_rec.report.repository.as_deref(), Some("~/remote/repo"));
  assert_eq!(no_rec.report.head, None);
  assert!(!no_rec.report.working_tree);

  // 8. Invalid run id: exit 2 (Usage), run is None
  let processes = FakeProcesses::default();
  let bad = setup
    .client(&processes, &|_| {}, &calm)
    .wait(&WaitRequest {
      checkout: setup.repo.path(),
      alias: ALIAS,
      run: "bad..id",
      max: Duration::from_secs(10),
    })
    .await;
  assert_eq!(bad.exit, 2);
  assert_eq!(bad.report.exit, 2);
  assert_eq!(bad.report.run, None);
  assert_eq!(bad.report.command_exit, None);
  assert_eq!(bad.report.refusal.as_ref().map(|r| r.code), Some(Code::Usage));
}
