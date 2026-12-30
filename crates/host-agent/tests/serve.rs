//! The process tests of the agent (openspec/specs/cli/host/spec.md, "serve"): a real `serve` of `host-agent-test` on a loopback
//! port with a temporary home, a `TestRepo` whose host slots the keeper fills in the pool of that home, and commands of
//! `/bin/sh`. The client is the `Channel` of host-link, which `TestChannel` drives on a runtime of its own, as the agent runs
//! in another process and the test in real time. No fake `brd` exists: the lend table, the refs and the git of the
//! host run in process
#![cfg(unix)]
#![expect(clippy::tests_outside_test_module, reason = "a Cargo integration test has no #[cfg(test)] module")]

// The modules of `serve/` are part of this test binary, so they share its fixture and its build
#[path = "serve/signals.rs"]
mod signals;

#[path = "serve/pack.rs"]
mod pack;

#[path = "serve/system.rs"]
mod system;

#[path = "serve/link.rs"]
mod link;

#[path = "serve/lend.rs"]
mod lend;

#[path = "serve/upgrade.rs"]
mod upgrade;

#[path = "serve/follow.rs"]
mod follow;

#[path = "serve/heavy.rs"]
mod heavy;

#[path = "serve/admit.rs"]
mod admit;

#[path = "serve/artifacts.rs"]
mod artifacts;

#[path = "serve/no_repo.rs"]
mod no_repo;

#[path = "serve/detached.rs"]
mod detached;

#[path = "serve/background.rs"]
mod background;

use host_agent::serve::spawn_on_loopback;
use host_agent::teardown::settle_runs;
use host_link::allow::AllowList;
use host_link::channel::{Channel, ClientTls, LinkError};
use host_link::identity::{Fingerprint, Identity};
use host_link::proto::{FileKind, PackTarget, Phase, Reply, Request, RunSlot, RunSpec, Stream};
use pretty_assertions::assert_eq;
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::fs;
use std::io::{Read, Write};
use std::net::SocketAddr;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};
use sync_utils::process_scan::{self, process_started};
use test_utils::git_test_utils::{TestRepo, append_config, git_command};

/// The agent binary of the process tests: nextest's of the run, which it remaps for a build run elsewhere, else cargo's of
/// the build
static AGENT_BINARY: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
  std::env::var("NEXTEST_BIN_EXE_host-agent-test")
    .or_else(|_| std::env::var("NEXTEST_BIN_EXE_host_agent_test"))
    .unwrap_or_else(|_| env!("CARGO_BIN_EXE_host-agent-test").to_owned())
});

/// The deadline of each connect and read of the test client
const DEADLINE: Duration = Duration::from_secs(60);

const AFFINITY: &str = "checkout-0123456789ab";

/// The phases of a run that ran its command, in their order; a run of an artifact set has `artifacts` before them
const ALL_PHASES: [&str; 7] = ["slot", "pack_wait", "checkout", "prepare", "command", "measure", "stage"];

/// The start of the line that the agent writes right before the command
const START_LINE: &str = "brd-host: running in ";

/// A temporary home, a repository of the host with `slots` host slots, and the identity of a client in the allow list
struct World {
  home: tempfile::TempDir,
  repo: TestRepo,
  client: Identity,
}

impl World {
  fn new(slots: u32, files: &[(&str, &str)]) -> Self {
    let home = tempfile::tempdir().expect("a temporary home");
    let repo = TestRepo::new();
    let mut all = vec![(".gitignore", "out/\n")];
    all.extend_from_slice(files);
    repo.create_commit_with_files("first", &all);
    append_config(repo.path(), &[("branchdeck.hostSlots", &slots.to_string())]);
    let client = Identity::generate().expect("the client identity");
    let mut allow = AllowList::default();
    allow.add(client.fingerprint(), "test").expect("a name");
    allow.write(&home.path().join(".config/brd-host/agent/clients")).expect("the allow list");
    Self { home, repo, client }
  }

  fn spec(&self, run: &str, script: &str) -> RunSpec {
    RunSpec {
      run: run.to_owned(),
      repo: self.repo.path_str().to_owned(),
      affinity: AFFINITY.to_owned(),
      commit: self.repo.head(),
      command: vec!["/bin/sh".to_owned(), "-c".to_owned(), script.to_owned()],
      fetch: vec!["out/bt-runs".to_owned()],
      ..RunSpec::default()
    }
  }

  fn run_dir(&self, run: &str) -> PathBuf {
    self.home.path().join(".cache/brd-host/runs").join(run)
  }

  /// Starts `serve` on a loopback port
  fn serve(&self) -> Agent<'_> {
    self.serve_with(&[])
  }

  /// Starts `serve` on a loopback port with more environment, such as a duration of `tuning.rs` or a fake of
  /// `PROCESS_TEST_ENV`
  fn serve_with(&self, env: &[(&str, &str)]) -> Agent<'_> {
    self.serve_program(Path::new(&*AGENT_BINARY), 0, &[], env)
  }

  /// Starts `serve` of `program` on the loopback `port` (0: a free one) with the `serve` options `args` and more
  /// environment. The stderr of each `serve` of this world goes to one log. `serve` prints its line before it hashes
  /// its binary and accepts, so this answers after one reply, and the deadline of a test starts after it
  fn serve_program(&self, program: &Path, port: u16, args: &[&str], env: &[(&str, &str)]) -> Agent<'_> {
    self.serve_command(Command::new(program), port, args, env)
  }

  /// `serve_program` of a command made beforehand, such as one at a niceness of its own
  fn serve_command(&self, mut command: Command, port: u16, args: &[&str], env: &[(&str, &str)]) -> Agent<'_> {
    let log = fs::OpenOptions::new()
      .create(true)
      .append(true)
      .open(self.home.path().join("serve.log"))
      .expect("the serve log");
    command.env("HOME", self.home.path());
    // a run without a measure takes the whole host, unless a test names the cores the host assumes of one
    command.env("BD_HOST_TEST_UNMEASURED_CORES", "0");
    command.envs(env.iter().copied());
    let (child, listening) = spawn_on_loopback(command, port, args, log).unwrap_or_else(|error| panic!("serve listens: {error}; {}", self.serve_log()));
    let agent = Agent {
      child,
      address: listening.listening,
      fingerprint: listening.fingerprint,
      world: self,
    };
    assert!(matches!(agent.reply(&Request::Runs { run: None }), Reply::Runs { .. }), "{}", self.serve_log());
    agent
  }

  /// The stderr of each `serve` of this world
  fn serve_log(&self) -> String {
    fs::read_to_string(self.home.path().join("serve.log")).unwrap_or_default()
  }
}

impl Drop for World {
  /// Before the home and the repository go: the supervisor of a run gives its slot back after `exit.json`, in a session
  /// of its own that the kill of `serve` does not end
  fn drop(&mut self) {
    settle_runs(self.home.path(), &[self.repo.path()]);
  }
}

/// The async channel of host-link for the sync bodies of the tests: each call runs to its end on the runtime of the
/// connection
struct TestChannel {
  channel: Channel,
  runtime: tokio::runtime::Runtime,
}

impl TestChannel {
  /// A connection to the agent at `address` that pins its certificate by `tls`
  fn connect(address: SocketAddr, tls: &ClientTls, deadline: Duration) -> Result<Self, LinkError> {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(LinkError::Io)?;
    let channel = runtime.block_on(Channel::connect(address, tls, deadline))?;
    Ok(Self { channel, runtime })
  }

  fn send<T: Serialize + Sync>(&mut self, message: &T) -> Result<(), LinkError> {
    self.runtime.block_on(self.channel.send(message))
  }

  fn recv<T: DeserializeOwned>(&mut self) -> Result<T, LinkError> {
    self.runtime.block_on(self.channel.recv())
  }

  fn recv_stream(&mut self, writer: &mut (dyn Write + Send)) -> Result<u64, LinkError> {
    self.runtime.block_on(self.channel.recv_stream(writer))
  }

  fn send_stream(&mut self, reader: &mut (dyn Read + Send), progress: &mut (dyn FnMut(u64) + Send)) -> Result<u64, LinkError> {
    self.runtime.block_on(self.channel.send_stream(reader, progress))
  }

  fn send_keepalive(&mut self) -> Result<(), LinkError> {
    self.runtime.block_on(self.channel.send_keepalive())
  }

  const fn set_read_deadline(&mut self, deadline: Duration) {
    self.channel.set_read_deadline(deadline);
  }
}

/// A running `serve` of a world
struct Agent<'w> {
  child: Child,
  address: SocketAddr,
  fingerprint: Fingerprint,
  world: &'w World,
}

impl Drop for Agent<'_> {
  fn drop(&mut self) {
    let _ = self.child.kill();
    let _ = self.child.wait();
  }
}

/// The replies of one follow
#[derive(Debug)]
struct Followed {
  lines: Vec<(Stream, String)>,
  phases: Vec<Phase>,
  end: Reply,
}

impl Followed {
  fn phase_names(&self) -> Vec<&str> {
    self.phases.iter().map(|phase| phase.name.as_str()).collect()
  }

  /// The time of the phase `name` in ms
  fn phase_ms(&self, name: &str) -> u64 {
    self
      .phases
      .iter()
      .find(|phase| phase.name == name)
      .unwrap_or_else(|| panic!("no phase {name}: {self:?}"))
      .ms
  }

  /// The lines of one stream, less the lines of the agent
  fn of(&self, stream: Stream) -> Vec<&str> {
    self
      .lines
      .iter()
      .filter(|(of, text)| *of == stream && !text.starts_with("brd-host: "))
      .map(|(_, text)| text.as_str())
      .collect()
  }

  /// Whether a line of the run is `text`, a line of the agent too
  fn has_line(&self, text: &str) -> bool {
    self.lines.iter().any(|(_, line)| line == text)
  }

  /// The line that the agent writes right before the command
  fn start_line(&self) -> &str {
    self
      .lines
      .iter()
      .map(|(_, text)| text.as_str())
      .find(|text| text.starts_with(START_LINE))
      .unwrap_or_else(|| panic!("no start line: {self:?}"))
  }
}

impl Agent<'_> {
  /// A connection after its hello, with `request` sent
  fn ask(&self, request: &Request) -> TestChannel {
    let tls = ClientTls::new(self.fingerprint, &self.world.client).expect("the TLS setup");
    let mut channel = TestChannel::connect(self.address, &tls, DEADLINE).expect("connected");
    channel.send(&Request::hello("test")).expect("the hello");
    let hello: Reply = channel.recv().expect("the hello reply");
    assert!(matches!(hello, Reply::Hello { .. }), "{hello:?}");
    channel.send(request).expect("the request");
    channel
  }

  /// The last reply of `request`; the heartbeats before it are skipped
  fn reply(&self, request: &Request) -> Reply {
    self.reply_beating(request, &mut |_| {}).1
  }

  /// The last reply of `request`, and the count of the heartbeats before it. `beat` gets the count at each heartbeat
  fn reply_beating(&self, request: &Request, beat: &mut dyn FnMut(u32)) -> (u32, Reply) {
    let mut channel = self.ask(request);
    let mut heartbeats = 0;
    loop {
      match channel.recv().expect("the reply") {
        Reply::Heartbeat { .. } => {
          heartbeats += 1;
          beat(heartbeats);
        }
        reply => return (heartbeats, reply),
      }
    }
  }

  fn start(&self, spec: RunSpec) {
    let run = spec.run.clone();
    assert_eq!(self.reply(&Request::Start(spec)), Reply::Started { run });
  }

  /// Follows a run from its start to its end
  fn follow(&self, run: &str) -> Followed {
    self.follow_from(run, 0)
  }

  /// Follows a run from `offset` to its end
  fn follow_from(&self, run: &str, offset: u64) -> Followed {
    let mut channel = self.ask(&Request::Follow { run: run.to_owned(), offset });
    let mut lines = Vec::new();
    let mut phases = Vec::new();
    loop {
      match channel.recv::<Reply>().unwrap_or_else(|error| panic!("{error}; {}", self.dump(run))) {
        Reply::Output { stream, piece, .. } => lines.push((stream, piece.text)),
        Reply::Heartbeat { .. } => {}
        Reply::Phases { phases: got } => phases = got,
        end => return Followed { lines, phases, end },
      }
    }
  }

  /// Follows a run from its start until a line of its command is `text`, then drops the connection
  fn follow_until(&self, run: &str, text: &str) {
    let mut channel = self.ask(&Request::Follow { run: run.to_owned(), offset: 0 });
    loop {
      match channel.recv::<Reply>().unwrap_or_else(|error| panic!("{error}; {}", self.dump(run))) {
        Reply::Output { piece, .. } if piece.text == text => return,
        Reply::Output { .. } | Reply::Heartbeat { .. } | Reply::Phases { .. } => {}
        end => panic!("the run ended before {text:?}: {end:?}; {}", self.dump(run)),
      }
    }
  }

  /// The pid of the supervisor of a run, as its `pid` file has it
  fn supervisor_pid(&self, run: &str) -> String {
    let path = self.world.run_dir(run).join("pid");
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display())).trim().to_owned()
  }

  /// The files of a fetch: the path, the kind and the text of each
  fn fetch(&self, run: &str) -> Vec<(String, FileKind, String)> {
    let mut channel = self.ask(&Request::Fetch { run: run.to_owned() });
    let mut files = Vec::new();
    loop {
      match channel.recv::<Reply>().expect("a reply") {
        Reply::File { path, kind, .. } => {
          let mut bytes = Vec::new();
          channel.recv_stream(&mut bytes).expect("the bytes");
          files.push((path, kind, String::from_utf8(bytes).expect("UTF-8")));
        }
        Reply::Fetched { files: count, .. } => {
          assert_eq!(usize::try_from(count).ok(), Some(files.len()));
          return files;
        }
        other => panic!("{other:?}"),
      }
    }
  }

  /// The files of a run and the log of `serve`, for a failure message
  fn dump(&self, run: &str) -> String {
    let read = |path: PathBuf| fs::read_to_string(&path).unwrap_or_else(|error| format!("<{}: {error}>", path.display()));
    let dir = self.world.run_dir(run);
    format!(
      "events: {}\nsupervisor: {}\nserve: {}",
      read(dir.join("events.log")),
      read(dir.join("supervisor.log")),
      self.world.serve_log()
    )
  }

  /// The lend table of the repository, as `Request::Slots` answers it
  fn slots(&self) -> serde_json::Value {
    match self.reply(&Request::Slots) {
      Reply::Slots { repositories } => {
        assert_eq!(repositories.len(), 1, "{repositories:?}");
        repositories.into_iter().next().map_or_else(serde_json::Value::default, |repository| repository.table)
      }
      other => panic!("{other:?}"),
    }
  }
}

/// Waits up to 60 s until `done` answers `true`
fn eventually(what: &str, done: impl Fn() -> bool) {
  let started = Instant::now();
  while !done() {
    assert!(started.elapsed() < Duration::from_mins(1), "{what} did not happen in 60 s");
    thread::sleep(Duration::from_millis(50));
  }
}

/// A shell loop that waits until the file `gate` exists, up to 60 s, so a failed test leaves no command behind, and a
/// test that waits for a state up to its own 60 s (`eventually`) finds the holder of a slot or of the heavy turn still
/// holding. The trap ends it at a SIGINT of a cancel, so the cancel of the teardown takes it at once: without one,
/// `/bin/sh` (bash) drops a SIGINT that comes as its `sleep` ends by itself, as a SIGINT to the group often does at 20
/// sleeps a second, and the loop goes on to its end; the grace of `PROCESS_TEST_ENV` bounds even that
fn wait_for(gate: &Path) -> String {
  format!(
    "trap 'exit 130' INT; i=0; while [ ! -e '{}' ] && [ $i -lt 1200 ]; do sleep 0.05; i=$((i + 1)); done",
    gate.display()
  )
}

/// The text of `events.log` of a run, or nothing
fn events(world: &World, run: &str) -> String {
  fs::read_to_string(world.run_dir(run).join("events.log")).unwrap_or_default()
}

/// Whether the process `pid` exists, as `kill -0` answers
fn process_alive(pid: &str) -> bool {
  Command::new("kill").args(["-0", pid]).stderr(Stdio::null()).status().is_ok_and(|status| status.success())
}

/// Writes an executable script
fn write_script(path: &Path, text: &str) {
  fs::write(path, text).expect("a script");
  fs::set_permissions(path, fs::Permissions::from_mode(0o755)).expect("executable");
}

/// A clone of the repository of the host with one more commit, and the thin pack of that commit against the head of
/// the host
fn client_commit(world: &World, file: &str, text: &str) -> (tempfile::TempDir, String, Vec<u8>) {
  let dir = tempfile::tempdir().expect("a temporary directory");
  let client = dir.path().join("client");
  let cloned = git_command().args(["clone", "-q", world.repo.path_str()]).arg(&client).status().expect("git clone");
  assert!(cloned.success());
  fs::write(client.join(file), text).expect("a file");
  let git = |args: &[&str]| {
    let output = git_command()
      .current_dir(&client)
      .args(["-c", "user.name=t", "-c", "user.email=t@t"])
      .args(args)
      .output()
      .expect("git");
    assert!(output.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&output.stderr));
    output.stdout
  };
  git(&["add", file]);
  git(&["commit", "-q", "-m", "second"]);
  let commit = String::from_utf8(git(&["rev-parse", "HEAD"])).expect("UTF-8").trim().to_owned();
  let mut pack = git_command()
    .current_dir(&client)
    .args(["pack-objects", "--stdout", "--thin", "--revs", "-q"])
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .spawn()
    .expect("git pack-objects");
  pack
    .stdin
    .take()
    .expect("the stdin")
    .write_all(format!("{commit}\n^{}\n", world.repo.head()).as_bytes())
    .expect("the revisions");
  let output = pack.wait_with_output().expect("the pack");
  assert!(output.status.success());
  (dir, commit, output.stdout)
}

/// Sends `bytes` as the pack of `target` at `commit`, and answers the reply
fn send_pack(agent: &Agent<'_>, commit: &str, target: PackTarget, bytes: &[u8]) -> Reply {
  let mut channel = agent.ask(&Request::Pack {
    repo: agent.world.repo.path_str().to_owned(),
    commit: commit.to_owned(),
    target,
  });
  channel.send_stream(&mut &bytes[..], &mut |_| {}).expect("the pack");
  loop {
    match channel.recv().expect("the reply") {
      Reply::Heartbeat { .. } => {}
      reply => return reply,
    }
  }
}

#[test]
fn serve_answers_a_run_on_the_loopback_with_a_real_pool() {
  let world = World::new(1, &[]);
  let agent = world.serve();
  let head = world.repo.head();
  assert_eq!(
    agent.reply(&Request::Have {
      repo: world.repo.path_str().to_owned(),
      commits: vec![head.clone(), "0".repeat(40)],
    }),
    Reply::Have { commits: vec![head] }
  );
  assert!(
    matches!(agent.reply(&Request::Have { repo: "~/missing".to_owned(), commits: Vec::new() }), Reply::Refused { code, .. } if code == "repo_missing"),
    "a path that is no repository"
  );

  agent.start(world.spec("1-1", "echo out; echo err >&2; mkdir -p out/bt-runs/a && echo r > out/bt-runs/a/report.txt; exit 3"));
  let followed = agent.follow("1-1");
  assert_eq!(followed.end, Reply::Exit { code: 3 }, "{}", agent.dump("1-1"));
  assert_eq!(followed.of(Stream::Stdout), ["out"]);
  assert_eq!(followed.of(Stream::Stderr), ["err"]);
  assert!(followed.lines.iter().any(|(_, text)| text.starts_with(START_LINE)), "{followed:?}");
  assert_eq!(followed.phase_names(), ALL_PHASES);
  let exit = fs::read_to_string(world.run_dir("1-1").join("exit.json")).expect("exit.json");
  assert!(!exit.contains("cancelled"), "no cancel came: {exit}");
  assert_eq!(agent.fetch("1-1"), [("out/bt-runs/a/report.txt".to_owned(), FileKind::Staged, "r\n".to_owned())]);

  let table = agent.slots();
  assert_eq!(table["slots"].as_array().map(Vec::len), Some(1), "{table}");
  // the give-back follows `exit.json` in the supervisor
  eventually("the slot is idle again", || agent.slots()["slots"][0]["state"]["kind"] == "idle");
  match agent.reply(&Request::Runs { run: None }) {
    Reply::Runs { runs, .. } => {
      assert_eq!(runs.len(), 1);
      assert_eq!((runs[0].run.as_str(), runs[0].affinity.as_str(), runs[0].exit), ("1-1", AFFINITY, Some(3)));
      assert_eq!(runs[0].repo.as_deref(), Some(world.repo.path_str()));
      // the run may wait for the keeper to fill the slot
      let slot = runs[0].slot.as_ref().map(|slot| (slot.n, slot.choice.as_str(), slot.missed.as_deref()));
      assert_eq!(slot, Some((1, "idle", Some("no_slot"))), "no run used the slot before");
    }
    other => panic!("{other:?}"),
  }
  assert!(matches!(agent.reply(&Request::Forget { run: "1-1".to_owned() }), Reply::Done { .. }));
  assert!(!world.run_dir("1-1").join("stage").exists(), "the files of the forgotten run are gone");
  forgotten_run_answers_its_end(&agent, "1-1", 3, &["out"]);

  agent.start(world.spec("1-2", "exit 0"));
  assert_eq!(agent.follow("1-2").end, Reply::Exit { code: 0 }, "{}", agent.dump("1-2"));
  let Reply::Runs { runs, .. } = agent.reply(&Request::Runs { run: Some("1-2".to_owned()) }) else {
    panic!("no runs");
  };
  let at_once = RunSlot {
    n: 1,
    choice: "affinity".to_owned(),
    waited: false,
    cleaned: false,
    missed: None,
    yielded_idle_ms: None,
  };
  assert_eq!(runs[0].slot, Some(at_once), "the slot of the last run of the checkout, idle again");
}

/// A forgotten run stays in the runs, finished with its end, a follow answers its output and its exit, a fetch refuses
/// (its files are gone), and a second forget answers that it was forgotten already
fn forgotten_run_answers_its_end(agent: &Agent<'_>, run: &str, code: i32, stdout: &[&str]) {
  match agent.reply(&Request::Runs { run: None }) {
    Reply::Runs { runs, .. } => {
      let kept = runs
        .iter()
        .find(|kept| kept.run == run)
        .unwrap_or_else(|| panic!("the forgotten run {run} is listed: {runs:?}"));
      assert_eq!((kept.exit, kept.forgotten), (Some(code), true), "{kept:?}");
      assert!(kept.ended_ms.is_some_and(|ended| ended >= kept.started_ms), "{kept:?}");
    }
    other => panic!("{other:?}"),
  }
  let followed = agent.follow(run);
  assert_eq!(followed.end, Reply::Exit { code }, "{}", agent.dump(run));
  assert_eq!(followed.of(Stream::Stdout), stdout);
  assert!(
    matches!(agent.reply(&Request::Fetch { run: run.to_owned() }), Reply::Refused { code, message } if code == "bad_request" && message.contains("was forgotten")),
    "a fetch of a forgotten run"
  );
  assert_eq!(
    agent.reply(&Request::Forget { run: run.to_owned() }),
    Reply::Done {
      message: format!("the run {run} was forgotten already"),
    }
  );
}

#[test]
fn a_run_waits_for_its_pack_checks_out_by_the_diff_and_gives_its_slot_back() {
  let world = World::new(1, &[]);
  let agent = world.serve();
  let (_client, commit, pack) = client_commit(&world, "b.txt", "from the client\n");
  agent.start(RunSpec {
    commit: commit.clone(),
    ..world.spec("2-1", "cat b.txt")
  });
  eventually("the run waits for its pack", || {
    fs::read_to_string(world.run_dir("2-1").join("events.log")).is_ok_and(|events| events.contains("waiting for the pack"))
  });
  assert_eq!(send_pack(&agent, &commit, PackTarget::Run("2-1".to_owned()), &pack), Reply::Packed);
  let followed = agent.follow("2-1");
  assert_eq!(followed.end, Reply::Exit { code: 0 }, "{}", agent.dump("2-1"));
  assert_eq!(followed.of(Stream::Stdout), ["from the client"]);
  assert_eq!(followed.phase_names(), ALL_PHASES);
  // the give-back follows `exit.json` in the supervisor: it deletes the ref of the run
  eventually("the give-back deletes the ref of the run", || {
    world.repo.git(&["for-each-ref", "--format=%(refname)", "refs/branch-deck/host/"]).trim().is_empty()
  });
  assert_eq!(
    send_pack(&agent, &commit, PackTarget::Base("../x".to_owned()), &pack),
    Reply::Refused {
      code: "bad_request".to_owned(),
      message: "\"../x\" cannot name a run or a base".to_owned(),
    }
  );
  assert_eq!(send_pack(&agent, &commit, PackTarget::Base(AFFINITY.to_owned()), &pack), Reply::Packed);
  assert_eq!(
    world.repo.git(&["rev-parse", &format!("refs/branch-deck/host/base/{AFFINITY}")]).trim(),
    commit,
    "a base pack keeps its ref"
  );
  // the pack of a base belongs to no run: its bytes go to the day of the host in the history, and a refused one counts none
  let bases: Vec<serde_json::Value> = fs::read_dir(world.home.path().join(".cache/brd-host/history"))
    .expect("the history")
    .filter_map(|entry| entry.ok().map(|entry| entry.path()))
    .filter(|path| path.file_name().is_some_and(|name| name.to_string_lossy().starts_with("bases-")))
    .flat_map(|path| {
      fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .map(|line| serde_json::from_str(line).expect("a line"))
        .collect::<Vec<_>>()
    })
    .collect();
  assert_eq!(
    bases.iter().map(|line| (line["base"].clone(), line["bytes"].clone())).collect::<Vec<_>>(),
    [(serde_json::json!(AFFINITY), serde_json::json!(pack.len()))],
    "{bases:?}"
  );
  assert_eq!(
    fs::read_to_string(world.run_dir("2-1").join("pack.json")).expect("pack.json of the run"),
    format!("{{\"bytes\":{},\"times\":1}}", pack.len())
  );
}

/// `brd-host run` forgets its run as soon as it ended, while the supervisor still gives the slot back: its lines reach
/// the log of the agent with the id of the run, as a client never reads `supervisor.log`
#[test]
fn the_give_back_of_a_forgotten_run_writes_its_lines_to_the_log_of_the_agent() {
  let world = World::new(1, &[]);
  let agent = world.serve();
  agent.start(world.spec("2-2", "echo done"));
  assert_eq!(agent.follow("2-2").end, Reply::Exit { code: 0 }, "{}", agent.dump("2-2"));
  assert!(matches!(agent.reply(&Request::Forget { run: "2-2".to_owned() }), Reply::Done { .. }));
  assert!(world.run_dir("2-2").join("forgotten").exists());
  eventually("the give-back line of the forgotten run in the log of the agent", || {
    world.serve_log().contains("brd-host supervise 2-2: gave back the slot ")
  });
}

#[test]
fn the_changes_of_a_command_come_back_as_a_patch_without_the_prepare_steps() {
  let config = "[host]\noutputs = [\"out/result.txt\"]\n\n[host.env]\nFROM_CONFIG = \"yes\"\n\n[[host.prepare]]\nname = \"made\"\nrun = [\"/bin/sh\", \"-c\", \"echo prepared > made.txt\"]\ncreates = [\"made.txt\"]\n";
  let world = World::new(1, &[(".branchdeck.toml", config), ("a.txt", "a\n")]);
  let agent = world.serve();
  agent.start(RunSpec {
    changes: true,
    outputs: true,
    ..world.spec("3-1", "echo \"$FROM_CONFIG $BD_HOST_RUN\"; echo changed > a.txt; mkdir -p out && echo o > out/result.txt")
  });
  let followed = agent.follow("3-1");
  assert_eq!(followed.end, Reply::Exit { code: 0 }, "{}", agent.dump("3-1"));
  assert_eq!(followed.of(Stream::Stdout), ["yes 3-1"]);
  assert!(
    followed.lines.iter().any(|(_, text)| text == "brd-host: prepare: made (made.txt is missing)"),
    "{followed:?}"
  );
  let files = agent.fetch("3-1");
  let kinds: Vec<(&str, &FileKind)> = files.iter().map(|(path, kind, _)| (path.as_str(), kind)).collect();
  assert_eq!(
    kinds,
    [
      (
        "out/result.txt",
        &FileKind::Output {
          root: "out/result.txt".to_owned()
        }
      ),
      ("changes.patch", &FileKind::Changes),
    ]
  );
  let patch = &files[1].2;
  assert!(patch.contains("+changed") && patch.contains("a.txt"), "{patch}");
  assert!(!patch.contains("made.txt"), "the file of a prepare step is no change of the command: {patch}");
}

/// The gate file that the commands of a test wait for (`wait_for`), and the directory where each marks its start
fn gate_and_marks(world: &World) -> (PathBuf, PathBuf) {
  let marks = world.home.path().join("marks");
  fs::create_dir_all(&marks).expect("the marks");
  (world.home.path().join("gate"), marks)
}

#[test]
fn two_runs_of_one_affinity_run_in_parallel_and_a_third_waits_for_a_slot() {
  let world = World::new(2, &[]);
  let agent = world.serve();
  let (gate, marks) = gate_and_marks(&world);
  for run in ["4-1", "4-2", "4-3"] {
    let mark = marks.join(run);
    agent.start(world.spec(run, &format!(": > '{}'; {}", mark.display(), wait_for(&gate))));
  }
  // the supervisors lend in the order that they start, which is not the order of the starts
  let running = || fs::read_dir(&marks).map_or(0, Iterator::count);
  eventually("two runs run at once", || running() == 2);
  eventually("the third run waits in the queue of the host slots", || {
    let table = agent.slots();
    let lent = table["slots"]
      .as_array()
      .is_some_and(|slots| slots.len() == 2 && slots.iter().all(|slot| slot["state"]["kind"] == "lent"));
    lent && table["queue"].as_array().map(Vec::len) == Some(1)
  });
  assert_eq!(running(), 2, "the third run waits for a slot");
  match agent.reply(&Request::Slots) {
    Reply::Slots { repositories } => assert_eq!(repositories[0].abandoned, Vec::<u32>::new(), "the supervisors of the lends live on the host"),
    other => panic!("{other:?}"),
  }
  fs::write(&gate, "").expect("the gate opens");
  for run in ["4-1", "4-2", "4-3"] {
    assert_eq!(agent.follow(run).end, Reply::Exit { code: 0 }, "{}", agent.dump(run));
  }
}

/// The runs of a pin share one slot one after the other: while the gate of the lease holds its pinned slot, the next
/// run of the lease waits for that slot and says so at once, with the run that holds it, though another slot is idle,
/// which a run of another checkout takes; at the end of the gate the waiting run runs in the same slot, the pinned one
#[test]
fn the_runs_of_a_pin_wait_for_its_one_slot_and_another_checkout_takes_the_other() {
  let world = World::new(2, &[]);
  let agent = world.serve();
  let (gate, marks) = gate_and_marks(&world);
  let pinned = |run: &str, script: String| RunSpec {
    pin: Some("the lease agent-a".to_owned()),
    ..world.spec(run, &script)
  };
  agent.start(pinned("6-1", format!(": > '{}'; {}", marks.join("6-1").display(), wait_for(&gate))));
  eventually("the gate of the lease runs", || marks.join("6-1").exists());
  agent.start(pinned("6-2", format!(": > '{}'", marks.join("6-2").display())));
  eventually("the next run of the lease says why it waits", || events(&world, "6-2").contains("pinned to this lease"));
  let said = events(&world, "6-2");
  assert!(said.contains(", pinned to this lease, which its run 6-1 holds for "), "{said}");
  agent.start(RunSpec {
    affinity: "checkout-ba9876543210".to_owned(),
    ..world.spec("6-3", &format!(": > '{}'", marks.join("6-3").display()))
  });
  assert_eq!(agent.follow("6-3").end, Reply::Exit { code: 0 }, "another checkout takes the other slot");
  assert!(!marks.join("6-2").exists(), "the run of the lease waits for its pinned slot");
  fs::write(&gate, "").expect("the gate opens");
  assert_eq!(agent.follow("6-1").end, Reply::Exit { code: 0 });
  assert_eq!(agent.follow("6-2").end, Reply::Exit { code: 0 }, "{}", agent.dump("6-2"));
  let slot_of = |run: &str| {
    events(&world, run)
      .lines()
      .find(|line| line.contains("brd-host: slot "))
      .and_then(|line| line.split(": ").nth(1).map(str::to_owned))
  };
  assert_eq!(slot_of("6-2"), slot_of("6-1"), "the runs of the pin ran in one slot");
  assert_ne!(slot_of("6-3"), slot_of("6-1"));
}

/// A pin is a preference: on a host of one slot, a run of another checkout takes the idle slot of the pin of a lease
/// that ended its run, says whose pin it took, and its record names the choice `yielded`
#[test]
fn a_run_of_another_checkout_takes_the_idle_slot_of_a_pin_and_says_so() {
  let world = World::new(1, &[]);
  let agent = world.serve();
  agent.start(RunSpec {
    pin: Some("the lease agent-a".to_owned()),
    ..world.spec("7-1", "exit 0")
  });
  assert_eq!(agent.follow("7-1").end, Reply::Exit { code: 0 }, "{}", agent.dump("7-1"));
  eventually("the slot is idle again", || agent.slots()["slots"][0]["state"]["kind"] == "idle");
  assert!(agent.slots()["slots"][0]["pin"].is_object(), "the run of the lease pinned the slot");
  agent.start(RunSpec {
    affinity: "checkout-ba9876543210".to_owned(),
    ..world.spec("7-2", "exit 0")
  });
  assert_eq!(agent.follow("7-2").end, Reply::Exit { code: 0 }, "{}", agent.dump("7-2"));
  let said = events(&world, "7-2");
  assert!(said.contains(", the idle slot of the pin of the lease agent-a ("), "{said}");
  let Reply::Runs { runs, .. } = agent.reply(&Request::Runs { run: Some("7-2".to_owned()) }) else {
    panic!("no runs");
  };
  let slot = runs[0].slot.as_ref().map(|slot| (slot.choice.as_str(), slot.yielded_idle_ms.is_some()));
  assert_eq!(slot, Some(("yielded", true)));
  assert!(agent.slots()["slots"][0]["pin"].is_null(), "the pin went with the slot");
}

#[test]
fn a_cancel_in_the_queue_of_the_host_slots_ends_the_run_before_its_command() {
  let world = World::new(1, &[]);
  let agent = world.serve();
  let gate = world.home.path().join("gate");
  agent.start(world.spec("5-1", &wait_for(&gate)));
  eventually("the first run holds the slot", || {
    fs::read_to_string(world.run_dir("5-1").join("events.log")).is_ok_and(|events| events.contains(START_LINE))
  });
  let ran = world.home.path().join("ran");
  agent.start(world.spec("5-2", &format!(": > '{}'", ran.display())));
  assert!(matches!(agent.reply(&Request::Cancel { run: "5-2".to_owned() }), Reply::Done { .. }));
  let followed = agent.follow("5-2");
  assert_eq!(followed.end, Reply::Exit { code: 130 }, "{}", agent.dump("5-2"));
  assert!(!ran.exists(), "the command never ran");
  fs::write(&gate, "").expect("the gate opens");
  assert_eq!(agent.follow("5-1").end, Reply::Exit { code: 0 });
  // the give-back of the cancelled run takes its ticket out of the queue after its `exit.json`, in its supervisor, so
  // the end of the follow does not wait for it
  eventually("the cancel left the queue", || agent.slots()["queue"].as_array().map(Vec::len) == Some(0));
}

/// The end of a test waits for the supervisor of each run: one that ended still gives its slot back after `exit.json`,
/// and one that goes on gets a cancel, which ends it (130), not the end of its gate loop. Without the wait the command
/// of the second run looped on for its 60 s in the slot of a removed home
#[test]
fn the_end_of_a_test_leaves_no_process_of_its_runs() {
  let world = World::new(2, &[]);
  let agent = world.serve();
  // the pid and the start of a process; no start once it has exited
  let start_of = |pid: &str| -> (u32, Option<u64>) {
    let pid: u32 = pid.parse().expect("a pid");
    (pid, process_started(pid))
  };
  agent.start(world.spec("6-1", "echo ended"));
  let ended = start_of(&agent.supervisor_pid("6-1"));
  assert_eq!(agent.follow("6-1").end, Reply::Exit { code: 0 }, "{}", agent.dump("6-1"));
  // the gate never opens: only the cancel of the end of the test stops the command before its 60 s
  let gate = world.home.path().join("gate");
  let command_pid = world.home.path().join("command.pid");
  // the trap comes first, so no SIGINT meets the shell without it
  agent.start(world.spec(
    "6-2",
    &format!("trap 'exit 130' INT; echo $$ > '{}'; echo ready; {}", command_pid.display(), wait_for(&gate)),
  ));
  agent.follow_until("6-2", "ready");
  let going = start_of(&agent.supervisor_pid("6-2"));
  let command = start_of(fs::read_to_string(&command_pid).expect("the pid of the command").trim());
  assert!(going.1.is_some() && command.1.is_some(), "the second run goes on: {going:?}, {command:?}");
  drop(agent);
  // the teardown of the world, here while its home is there to read the end of the cancelled run
  settle_runs(world.home.path(), &[world.repo.path()]);
  let exit = fs::read_to_string(world.run_dir("6-2").join("exit.json")).expect("the end of the cancelled run");
  assert_eq!(serde_json::from_str::<serde_json::Value>(&exit).expect("JSON")["code"], 130, "the cancel ended it: {exit}");
  drop(world);
  for (pid, started) in [ended, going, command] {
    assert!(
      started.is_none_or(|started| process_scan::exited(pid, started)),
      "the process {pid} outlived the end of the test"
    );
  }
}
