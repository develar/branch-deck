//! `brd-host serve`: the listener of the agent (openspec/specs/cli/host/spec.md, "serve"), on a multi-thread tokio runtime
//! of its own. A task per connection. Each connection: the TLS handshake within a total deadline, then
//! `Request::Hello`, then one request. The work that blocks, git and the walks of the disk, runs on the blocking pool of
//! the runtime, and the task sends the heartbeats meanwhile. At most
//! [`MAX_HANDSHAKES`] handshakes go on at a time, and at most [`MAX_HANDSHAKES_PER_PEER`] of one address, so one host of
//! the network cannot hold all of them; an address whose client passed a handshake in the last hour, a machine of the
//! user whose agents all share it, gets [`MAX_HANDSHAKES_PER_TRUSTED_PEER`]. A socket over a cap is closed at once. The sockets over a cap and the failed
//! handshakes write one log line per minute with their count (`tally`). A request that waits for git sends a heartbeat
//! while it waits: `Have` and the end of `Pack`.
//!
//! The requests of a repository and of the object store of the artifact sets (`HaveObjects`, `PutObject`, `PutObjects`, `objects`) are
//! here; the requests of a run are in `run_requests`. A thread runs the cleanup of
//! `cleanup` every hour. At its start `serve` raises its open-files limit, which each run inherits, and a thread
//! captures the login environment of the user (`login_env`). The keeper of the host slots keeps the git of the host at
//! its floor and the slots filled (`keeper`). A client after its hello keeps the host awake until its request ends
//! (`awake`). Once it listens, it writes the listening file with the SHA-256 of its binary, for the watchdog of an
//! upgrade (`upgrade`). After an upgrade it waits for its other requests and exits, so that launchd or systemd starts the
//! new binary

use crate::awake::{self, Awake};
use crate::files::private_dir;
use crate::home::Home;
use crate::log::log;
use crate::objects::{Batch, Decoding, Limits, Store};
use crate::repo::Repository;
use crate::run::{RunDir, Runs};
use crate::service::{Manager, Programs};
use crate::tally::{self, Tally};
use crate::upgrade::{Install, Staged, Staging};
use crate::{cleanup, keeper, login_env, tuning, upgrade};
use git_ops::revs::is_object_id;
use host_link::channel::{Channel, Frame, LinkError, ServerTls};
use host_link::digest::{is_sha256, sha256_file};
use host_link::heavy::{is_group_name, is_measure_class};
use host_link::identity::{Fingerprint, Identity};
use host_link::proto::{ArtifactObject, MAX_BINARY, PackTarget, Reply, RepositorySlots, Request, SCHEMA_VERSION, is_run_id};
use host_link::refusal::{Code, Refusal};
use lease_pool::host_slots::read_host_slots;
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::io::{self, Write};
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant, SystemTime};
use sync_utils::span::in_current_span;
use tokio::net::{TcpListener, TcpStream};
use tracing::Instrument as _;

/// The deadline of each read and write of a request after the handshake, at most the deadline of the handshake
const READ_DEADLINE: Duration = Duration::from_secs(10);

/// The most handshakes that go on at a time
pub(crate) const MAX_HANDSHAKES: usize = 128;

/// The most handshakes of one peer address that go on at a time. A run opens a few connections at once
pub(crate) const MAX_HANDSHAKES_PER_PEER: usize = 8;

/// The most handshakes that go on at a time of an address whose client passed a handshake within [`TRUSTED_FOR`]: one
/// machine of the user runs some 20 agents, each with its runs, waits and follows, from one address. On 2026-12-01 the
/// cap of 8 closed 13 of their connections in one minute
pub(crate) const MAX_HANDSHAKES_PER_TRUSTED_PEER: usize = 64;

/// How long an address keeps the cap of a trusted peer after its last handshake that passed
pub(crate) const TRUSTED_FOR: Duration = Duration::from_hours(1);

/// The deadline of each chunk of a pack. The client builds the pack into a file before it sends it, and sends an empty
/// chunk every `HEARTBEAT_SECONDS` while it builds
const PACK_READ_DEADLINE: Duration = Duration::from_secs(60);

/// The most commits of one `Request::Have`
const MAX_HAVE: usize = 1024;

/// How often the agent runs the cleanup
const CLEANUP_EVERY: Duration = Duration::from_hours(1);

/// How often an upgraded agent looks at its other requests before it exits
const DRAIN_EVERY: Duration = Duration::from_millis(100);

/// How many chunks of a pack wait for the write into the pipe of the ingest
const PACK_CHUNKS: usize = 16;

/// What `serve` takes
#[derive(Clone, Debug)]
pub struct ServeOptions {
  pub home: Home,
  /// The address to listen on; a test listens on the loopback address
  pub bind: IpAddr,
  pub port: u16,
  /// The service manager that starts the binary of an upgrade ([`Manager::of_this_host`]): `None` refuses an upgrade
  pub manager: Option<Manager>,
  /// The programs of the managers, for the watchdog of an upgrade; a test gives fake ones
  pub programs: Programs,
  /// The brd-host of the package of the host for `Request::UpgradeFromPackage` (`PACKAGE_BINARY`); a test gives
  /// another file
  pub package: PathBuf,
  /// The version of Branch Deck of this binary, for the hello and the listening file
  pub version: String,
}

/// The agent of one host
#[derive(Debug)]
pub(crate) struct Agent {
  pub(crate) home: Home,
  /// The TLS configuration of the identity and the allow list, built once. The allow list is read at each handshake
  tls: ServerTls,
  /// The binary of the agent, which `supervise` runs
  pub(crate) exe: PathBuf,
  /// The version of Branch Deck of the binary
  pub(crate) version: String,
  /// The repositories that a request opened, so each later request skips the `git rev-parse`
  repos: Mutex<HashMap<PathBuf, Arc<Repository>>>,
  /// The SHA-256 of [`Agent::exe`] at the start, for the hello and the listening file
  pub(crate) sha256: Option<String>,
  /// The service manager, the programs and the package binary of an upgrade, as [`ServeOptions`] names them
  pub(crate) upgrades: Upgrades,
  /// The requests that go on, less the follows and the upgrades. An upgraded agent waits for them before it exits
  busy: AtomicUsize,
  /// Set while an upgrade goes on, so a second one refuses
  upgrading: AtomicBool,
  /// Keeps the host awake while a client has a connection after its hello (`awake`)
  awake: Awake,
  /// Wakes the keeper of the host slots for the repository of a run that starts (`keeper`)
  keeper: Mutex<Option<mpsc::Sender<PathBuf>>>,
  /// The sockets that a cap of handshakes closed
  over_cap: Tally,
  /// The handshakes that failed
  failed_handshakes: Tally,
}

/// What an upgrade of the agent needs of its host
#[derive(Clone, Debug)]
pub(crate) struct Upgrades {
  pub(crate) manager: Option<Manager>,
  pub(crate) programs: Programs,
  pub(crate) package: PathBuf,
}

/// The first line of `serve` on its stdout: `{"listening": "<address>", "fingerprint": "<64 hex>"}`
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ListeningLine {
  pub listening: SocketAddr,
  pub fingerprint: Fingerprint,
}

impl ListeningLine {
  /// The first line of a `serve` child from its stdout, which a test or a caller reads before it connects
  pub fn read(stdout: impl io::Read) -> io::Result<Self> {
    let mut line = String::new();
    io::BufRead::read_line(&mut io::BufReader::new(stdout), &mut line)?;
    serde_json::from_str(&line).map_err(|error| io::Error::new(io::ErrorKind::InvalidData, format!("{error}: {line:?}")))
  }
}

/// Starts `command`, a binary with the agent commands, as `serve` on `port` of the loopback address (0: a free one),
/// with the `serve` options `args` and its stderr into `log`. Each variable of `PROCESS_TEST_ENV` that `command` does not
/// set gets its value there, so a test can name its own fake, such as a login shell. Answers the child and its first
/// line. The process tests of the agent and of brd-host start their agent with it
pub fn spawn_on_loopback(mut command: std::process::Command, port: u16, args: &[&str], log: std::fs::File) -> io::Result<(std::process::Child, ListeningLine)> {
  for (name, value) in PROCESS_TEST_ENV {
    if !command.get_envs().any(|(set, _)| set == std::ffi::OsStr::new(name)) {
      command.env(name, value);
    }
  }
  // the runs of the tests have the same short ids at the same time: the home tells the processes of this agent apart
  let world = command
    .get_envs()
    .find(|(name, _)| *name == "HOME")
    .and_then(|(_, home)| home.map(std::ffi::OsStr::to_owned));
  if let Some(world) = world {
    command.env(lease_pool::host_marks::TEST_WORLD_VARIABLE, world);
  }
  let mut child = command
    .args(["serve", "--bind", "127.0.0.1", "--port", &port.to_string()])
    .args(args)
    .stdin(std::process::Stdio::null())
    .stdout(std::process::Stdio::piped())
    .stderr(log)
    .spawn()?;
  let stdout = child.stdout.take().ok_or_else(|| io::Error::other("serve has no stdout"))?;
  match ListeningLine::read(stdout) {
    Ok(line) => Ok((child, line)),
    Err(error) => {
      let _ = child.kill();
      let _ = child.wait();
      Err(error)
    }
  }
}

/// The environment of a process test of `serve`: no login shell and no power assertions of the developer, a keeper
/// that wakes every 500 ms, the git of the developer as the git of the host, so no Homebrew runs, and deadlines of a
/// handshake and of the check of a staged binary that no loaded run reaches: the 3 s of a host cut the handshakes of a
/// client process that a loaded test run held back, the 10 s the check of a debug build, and the test of the
/// handshake deadline sets its own. The grace of a cancel is 20 s, not 120 s: the teardown of a test cancels each run
/// that goes on and waits up to its `SETTLE` (60 s), so a command that a SIGINT does not end still gets its SIGKILL
/// within it (`teardown_test`). No sample of the host: the suite keeps the host busy, so a heavy run of a test would wait
/// for a quiet host, but in the test of the sample
pub const PROCESS_TEST_ENV: [(&str, &str); 9] = [
  ("GIT_CONFIG_NOSYSTEM", "1"),
  ("BD_HOST_TEST_SHELL", "none"),
  ("BD_HOST_TEST_CAFFEINATE", "none"),
  ("BD_HOST_TEST_KEEPER_MS", "500"),
  ("BD_TEST_HOST_MIN_VERSION", "2.0.0"),
  ("BD_HOST_TEST_HANDSHAKE_MS", "60000"),
  ("BD_HOST_TEST_SELF_CHECK_MS", "60000"),
  ("BD_HOST_TEST_GRACE_MS", "20000"),
  ("BD_HOST_TEST_HOST_SAMPLE_MS", "0"),
];

/// Listens on `bind:port` and serves each connection. Prints one JSON line with the address and the fingerprint on `out`
/// once it listens. It answers only when it cannot listen
pub fn serve(options: ServeOptions, out: &mut dyn Write) -> Result<(), Refusal> {
  let ServeOptions {
    home,
    bind,
    port,
    manager,
    programs,
    package,
    version,
  } = options;
  let identity = Identity::load_or_create(&home.identity_dir())
    .map_err(|error| Refusal::new(Code::AgentError, format!("cannot load the identity in {}: {error}", home.identity_dir().display())))?;
  for dir in [home.identity_dir(), home.cache_dir()] {
    private_dir(&dir).map_err(|error| Refusal::new(Code::AgentError, format!("cannot make {}: {error}", dir.display())))?;
  }
  let exe = std::env::current_exe().map_err(|error| Refusal::new(Code::AgentError, format!("cannot find the agent binary: {error}")))?;
  let mut builder = tokio::runtime::Builder::new_multi_thread();
  if let Some(workers) = tuning::workers() {
    builder.worker_threads(workers);
  }
  let runtime = builder
    .enable_all()
    .thread_name("brd-host-serve")
    .build()
    .map_err(|error| Refusal::new(Code::AgentError, format!("cannot start the runtime of serve: {error}")))?;
  let listener = std::net::TcpListener::bind(SocketAddr::new(bind, port))
    .and_then(|listener| listener.set_nonblocking(true).map(|()| listener))
    .map_err(|error| Refusal::new(Code::AgentError, format!("cannot listen on {bind}:{port}: {error}")))?;
  let address = listener.local_addr().map_err(|error| Refusal::new(Code::AgentError, error.to_string()))?;
  let line = ListeningLine {
    listening: address,
    fingerprint: identity.fingerprint(),
  };
  let _ = writeln!(out, "{}", serde_json::to_string(&line).unwrap_or_default()).and_then(|()| out.flush());
  match sync_utils::open_files::raise_open_files() {
    Ok(limit) => log(&format!("the open-files limit is {limit}")),
    Err(error) => log(&format!("cannot raise the open-files limit: {error}")),
  }
  let tls = ServerTls::new(&identity, home.allow_file()).map_err(|error| Refusal::new(Code::AgentError, format!("cannot set up TLS: {error}")))?;
  let agent = Arc::new(Agent::new(home, tls, exe, Upgrades { manager, programs, package }, version));
  *agent.keeper.lock().unwrap_or_else(PoisonError::into_inner) = Some(keeper::start(agent.home.clone()));
  // the jobserver of the machine lives as long as this serve: its FIFO stays open, and its tokens with it
  if let Some(jobserver) = start_jobserver(&agent.home) {
    let heavy = agent.home.heavy_dir();
    thread::spawn(in_current_span(move || watch_jobserver(jobserver, &heavy)));
  }

  // the login environment of the user, for the runs; a shell profile can take seconds, so it does not hold the listener
  let (home, exe) = (agent.home.clone(), agent.exe.clone());
  thread::spawn(in_current_span(move || {
    if let Err(error) = login_env::refresh(&home, &exe) {
      log(&format!("cannot read the login environment: {error}"));
    }
  }));

  let flushed = Arc::clone(&agent);
  thread::spawn(in_current_span(move || {
    loop {
      thread::sleep(tally::EVERY);
      flushed.flush_tallies();
    }
  }));

  let groups = Arc::clone(&agent);
  thread::spawn(in_current_span(move || crate::background::prepare(&groups.runs(), &mut |line| log(line))));

  // the busy cores of the whole host for the admissions of the heavy turn
  if let Some(every) = tuning::host_sample_every() {
    let sampled = agent.home.clone();
    thread::spawn(in_current_span(move || crate::turn::sample_host(&sampled, every)));
  }

  let home = agent.home.clone();
  thread::spawn(in_current_span(move || {
    loop {
      for line in cleanup::clean(&home, SystemTime::now()) {
        log(&line);
      }
      thread::sleep(CLEANUP_EVERY);
    }
  }));

  if let Some(sha256) = &agent.sha256
    && let Err(error) = upgrade::write_listening(&agent.home, sha256, &agent.version)
  {
    log(&format!("cannot write {}: {error}", agent.home.listening_file().display()));
  }
  runtime.block_on(accept_all(listener, agent))
}

/// The jobserver of the machine of `home` by `branchdeck.hostJobserver` of the global git config (`crate::jobserver`),
/// its line in the log; `None` without the key, or when it cannot be made, which the log says
fn start_jobserver(home: &Home) -> Option<crate::jobserver::Jobserver> {
  let setting = crate::repo::git()
    .ok()
    .and_then(|git| git_ops::lease_slot::lease_config(&git, &home.cache_dir().to_string_lossy()).ok())
    .and_then(|config| config.host_jobserver);
  match crate::jobserver::start(&home.cache_dir(), std::process::id(), crate::jobserver::tokens_of(setting.as_deref())) {
    Ok(Some(jobserver)) => {
      log(&format!(
        "the jobserver of the machine holds {} tokens: CARGO_MAKEFLAGS={} names it",
        jobserver.tokens,
        crate::jobserver::makeflags(&jobserver.link)
      ));
      Some(jobserver)
    }
    Ok(None) => None,
    Err(error) => {
      log(&format!("cannot make the jobserver of the machine: {error}"));
      None
    }
  }
}

/// Keeps the jobserver of the machine for the life of `serve`, and checks it every [`JOBSERVER_EVERY`] against the busy
/// cores of the host of the heavy turn's samples in `heavy` (`Jobserver::watch`): a generation that lost its tokens to
/// killed builds is made again
fn watch_jobserver(mut jobserver: crate::jobserver::Jobserver, heavy: &Path) {
  loop {
    thread::sleep(JOBSERVER_EVERY);
    match jobserver.watch(lease_pool::host_turn::host_window_now(heavy)) {
      Ok(Some(line)) => log(&line),
      Ok(None) => {}
      Err(error) => log(&format!("cannot check the jobserver of the machine: {error}")),
    }
  }
}

/// How often `serve` checks the tokens of the jobserver of the machine (`watch_jobserver`)
const JOBSERVER_EVERY: Duration = Duration::from_mins(1);

/// Accepts each connection, and serves it on a task of its own. It answers only when it cannot listen
async fn accept_all(listener: std::net::TcpListener, agent: Arc<Agent>) -> Result<(), Refusal> {
  let listener = TcpListener::from_std(listener).map_err(|error| Refusal::new(Code::AgentError, format!("cannot listen: {error}")))?;
  let handshakes = Arc::new(Handshakes::default());
  loop {
    match listener.accept().await {
      Ok((socket, peer)) => {
        let Some(admitted) = Handshakes::admit(&handshakes, peer.ip()) else {
          if let Some(line) = agent.over_cap.note(Instant::now(), format!("from {}", peer.ip())) {
            log(&line);
          }
          drop(socket);
          continue;
        };
        let agent = Arc::clone(&agent);
        tokio::spawn(async move { agent.connection(socket, peer, admitted).await }.in_current_span());
      }
      Err(error) => {
        log(&format!("cannot accept a connection: {error}"));
        tokio::time::sleep(Duration::from_millis(100)).await;
      }
    }
  }
}

/// The handshakes that go on, in all and per peer address
#[derive(Debug, Default)]
pub(crate) struct Handshakes {
  counts: Mutex<HandshakeCounts>,
}

#[derive(Debug, Default)]
struct HandshakeCounts {
  total: usize,
  per_peer: HashMap<IpAddr, usize>,
  /// The addresses whose client passed a handshake, with the time of the last one
  trusted: HashMap<IpAddr, Instant>,
}

impl Handshakes {
  /// Counts a handshake of `peer` when both caps have room: [`MAX_HANDSHAKES_PER_TRUSTED_PEER`] for an address whose
  /// client passed a handshake within [`TRUSTED_FOR`] ([`Admitted::passed`]), else [`MAX_HANDSHAKES_PER_PEER`]. The
  /// answer drops the count when it drops
  pub(crate) fn admit(handshakes: &Arc<Self>, peer: IpAddr) -> Option<Admitted> {
    Self::admit_at(handshakes, peer, Instant::now())
  }

  fn admit_at(handshakes: &Arc<Self>, peer: IpAddr, now: Instant) -> Option<Admitted> {
    let mut counts = handshakes.counts.lock().unwrap_or_else(PoisonError::into_inner);
    counts.trusted.retain(|_, passed| now.saturating_duration_since(*passed) < TRUSTED_FOR);
    let of_peer = counts.per_peer.get(&peer).copied().unwrap_or(0);
    let cap = if counts.trusted.contains_key(&peer) {
      MAX_HANDSHAKES_PER_TRUSTED_PEER
    } else {
      MAX_HANDSHAKES_PER_PEER
    };
    if counts.total >= MAX_HANDSHAKES || of_peer >= cap {
      return None;
    }
    counts.total += 1;
    counts.per_peer.insert(peer, of_peer + 1);
    Some(Admitted {
      handshakes: Arc::clone(handshakes),
      peer,
    })
  }
}

/// One counted handshake, see [`Handshakes::admit`]
#[derive(Debug)]
pub(crate) struct Admitted {
  handshakes: Arc<Handshakes>,
  peer: IpAddr,
}

impl Admitted {
  /// The handshake passed: a client of the allow list, so its address gets the cap of a trusted peer for
  /// [`TRUSTED_FOR`]
  pub(crate) fn passed(&self) {
    self.passed_at(Instant::now());
  }

  fn passed_at(&self, now: Instant) {
    let mut counts = self.handshakes.counts.lock().unwrap_or_else(PoisonError::into_inner);
    counts.trusted.insert(self.peer, now);
  }
}

impl Drop for Admitted {
  fn drop(&mut self) {
    let mut counts = self.handshakes.counts.lock().unwrap_or_else(PoisonError::into_inner);
    counts.total -= 1;
    if let Some(of_peer) = counts.per_peer.get_mut(&self.peer) {
      *of_peer -= 1;
      if *of_peer == 0 {
        counts.per_peer.remove(&self.peer);
      }
    }
  }
}

impl Agent {
  /// The agent of `home` that runs the binary `exe`, with the SHA-256 of that binary
  fn new(home: Home, tls: ServerTls, exe: PathBuf, upgrades: Upgrades, version: String) -> Self {
    let sha256 = sha256_file(&exe)
      .inspect_err(|error| log(&format!("cannot read the SHA-256 of {}: {error}", exe.display())))
      .ok();
    Self {
      home,
      tls,
      exe,
      version,
      repos: Mutex::default(),
      sha256,
      upgrades,
      busy: AtomicUsize::new(0),
      upgrading: AtomicBool::new(false),
      awake: Awake::new(awake::program()),
      keeper: Mutex::new(None),
      over_cap: Tally::new("closed connections over a cap of handshakes"),
      failed_handshakes: Tally::new("refused connections"),
    }
  }

  /// Wakes the keeper of the host slots for `repo`
  pub(crate) fn wake_keeper(&self, repo: PathBuf) {
    if let Some(keeper) = self.keeper.lock().unwrap_or_else(PoisonError::into_inner).as_ref() {
      let _ = keeper.send(repo);
    }
  }

  /// Writes the lines of the tallies that counted events since their last line
  fn flush_tallies(&self) {
    let now = Instant::now();
    for tally in [&self.over_cap, &self.failed_handshakes] {
      if let Some(line) = tally.flush(now) {
        log(&line);
      }
    }
  }

  pub(crate) fn runs(&self) -> Runs {
    Runs::new(self.home.runs_dir())
  }

  /// Serves one connection from `address`. `admitted` counts this one until its handshake ends
  async fn connection(self: Arc<Self>, socket: TcpStream, address: SocketAddr, admitted: Admitted) {
    let accepted = handshake(socket, &self.tls).await;
    if accepted.is_ok() {
      admitted.passed();
    }
    drop(admitted);
    let mut channel = match accepted {
      Ok(channel) => channel,
      Err(error) => {
        if let Some(line) = self.failed_handshakes.note(Instant::now(), format!("from {address}: {error}")) {
          log(&line);
        }
        return;
      }
    };
    let upgraded = self.converse(&mut channel).await.unwrap_or_else(|error| {
      log(&format!("the connection of {} from {address} failed: {error}", channel.peer().short()));
      false
    });
    channel.close().await;
    if upgraded {
      self.exit_after_upgrade().await;
    }
  }

  /// Serves the hello and the request of one connection. Answers whether the request upgraded the binary
  async fn converse(self: &Arc<Self>, channel: &mut Channel) -> Result<bool, LinkError> {
    match channel.recv::<Request>().await? {
      Request::Hello { schema_version, .. } if schema_version == SCHEMA_VERSION => {
        let home = self.home.clone();
        let profile = blocking(move || crate::profile::load(&home)).await.ok();
        channel.send(&Reply::hello_with_profile(&self.version, self.sha256.clone(), profile)).await?;
      }
      Request::Hello { schema_version, .. } => {
        return channel
          .send(&Reply::refused(Code::Schema, format!("the agent speaks the schema {SCHEMA_VERSION}, not {schema_version}")))
          .await
          .map(|()| false);
      }
      _ => {
        return channel
          .send(&Reply::refused(Code::BadRequest, "the first request of a connection is a hello"))
          .await
          .map(|()| false);
      }
    }
    // a client after its hello: the host stays awake until its request ends, the follow of a long run included
    let _awake = self.awake.hold();
    let request = channel.recv::<Request>().await?;
    if let Request::Upgrade { size, sha256, force } = &request {
      return self.upgrade(channel, *size, sha256, *force).await;
    }
    if let Request::UpgradeFromPackage { force } = request {
      return self.upgrade_from_package(channel, force).await;
    }
    let _busy = (!matches!(request, Request::Follow { .. })).then(|| Busy::new(&self.busy));
    self.answer_request(channel, request).await.map(|()| false)
  }

  /// `work` of this agent on the blocking pool, with a heartbeat to `channel` each `HEARTBEAT_SECONDS` meanwhile: every
  /// request that reads or writes the disk answers here, so no read of a slow disk under load holds a worker of the
  /// runtime, and the heartbeats of the follows on that worker never wait for it
  pub(crate) async fn off_worker<T: Send + 'static>(self: &Arc<Self>, channel: &mut Channel, work: impl FnOnce(&Self) -> T + Send + 'static) -> Result<T, LinkError> {
    let agent = Arc::clone(self);
    with_heartbeats(channel, &mut || {}, blocking(move || work(&agent))).await
  }

  async fn answer_request(self: &Arc<Self>, channel: &mut Channel, request: Request) -> Result<(), LinkError> {
    match request {
      Request::Hello { .. } => answer(channel, Err(Refusal::new(Code::BadRequest, "a connection carries one hello"))).await,
      Request::Have { repo, commits } => match self.repo(&repo) {
        Ok(repo) => {
          let result = with_heartbeats(channel, &mut || {}, blocking(move || have(&repo, &commits))).await?;
          answer(channel, result).await
        }
        Err(refusal) => answer(channel, Err(refusal)).await,
      },
      Request::Pack { repo, commit, target } => self.pack(channel, &repo, &commit, target).await,
      Request::Start(spec) => self.start_request(channel, &spec).await,
      Request::Follow { run, offset } => self.follow(channel, &run, offset).await,
      Request::Cancel { run } => {
        let result = self.off_worker(channel, move |agent| agent.cancel(&run)).await?;
        answer(channel, result).await
      }
      Request::Fetch { run } => self.fetch(channel, &run).await,
      Request::Forget { run } => {
        // who removed a run, for a client that finds it gone (`unknown_run`)
        log(&format!("{} forgets the run {run}", channel.peer().short()));
        let result = self.off_worker(channel, move |agent| agent.forget(&run)).await?;
        answer(channel, result).await
      }
      Request::Watch { run } => self.watch(channel, &run).await,
      Request::TakesFiles { run } => {
        let taken = match self.runs().get(&run) {
          Ok(kept) => with_heartbeats(channel, &mut || {}, async { Ok(crate::objects::until_files_are_taken(&kept).await) }).await?,
          Err(refusal) => Err(refusal),
        };
        let reply = taken.map(|()| Reply::Done {
          message: format!("the run {run} takes the files of its artifact set"),
        });
        answer(channel, reply).await
      }
      Request::HaveObjects { sha256s } => {
        let result = self
          .off_worker(channel, move |agent| Store::of(&agent.home).missing(&sha256s).map(|missing| Reply::Objects { missing }))
          .await?;
        answer(channel, result).await
      }
      Request::PutObject { sha256, size } => self.put_objects(channel, vec![ArtifactObject { sha256, size }]).await,
      Request::PutObjects { objects } => self.put_objects(channel, objects).await,
      Request::Unpin { affinity } => {
        if let Err(refusal) = check_affinity(&affinity) {
          return answer(channel, Err(refusal)).await;
        }
        // who ended a pin, for a run that finds its slot free for others
        log(&format!("{} unpins the slots of the checkout {affinity}", channel.peer().short()));
        let reply = self.off_worker(channel, move |agent| agent.unpin(&affinity)).await?;
        answer(channel, Ok(reply)).await
      }
      Request::Runs { run } => {
        let reply = self.off_worker(channel, move |agent| agent.list_runs(run.as_deref())).await?;
        answer(channel, Ok(reply)).await
      }
      Request::Slots => {
        let reply = self.off_worker(channel, Self::slots).await?;
        answer(channel, Ok(reply)).await
      }
      Request::Disk { fresh } => {
        let home = self.home.clone();
        let result = with_heartbeats(channel, &mut || {}, blocking(move || disk(&home, fresh))).await?;
        answer(channel, result).await
      }
      Request::Trim { max, plan } => {
        let home = self.home.clone();
        let peer = channel.peer().short();
        let result = with_heartbeats(channel, &mut || {}, blocking(move || trim(&home, max, plan, &peer))).await?;
        answer(channel, result).await
      }
      Request::Stats { days } => {
        let home = self.home.clone();
        let result = with_heartbeats(channel, &mut || {}, blocking(move || crate::history::stats(&home, days, crate::history::now_ms()))).await?;
        answer(channel, result).await
      }
      Request::Upgrade { .. } | Request::UpgradeFromPackage { .. } => {
        answer(channel, Err(Refusal::new(Code::BadRequest, "an upgrade comes as the request of its connection"))).await
      }
      Request::Estimate(ask) => match check_measure_class(ask.measure_as.as_deref())
        .and_then(|()| check_group(ask.group.as_deref()))
        .and_then(|()| self.repo(&ask.repo))
      {
        Ok(repo) => {
          let home = self.home.clone();
          let reply = with_heartbeats(channel, &mut || {}, blocking(move || crate::estimate::of_run(&home, &repo, &ask))).await?;
          answer(channel, Ok(reply)).await
        }
        Err(refusal) => answer(channel, Err(refusal)).await,
      },
      Request::Prioritize { run, priority } => {
        // who changed the order of the queue, for a run that finds its place moved
        log(&format!(
          "{} gives the run {run} the priority {}",
          channel.peer().short(),
          crate::turn::priority_of(priority)
        ));
        let home = self.home.clone();
        let result = with_heartbeats(channel, &mut || {}, blocking(move || crate::turn::prioritize(&home, &run, priority))).await?;
        answer(channel, result).await
      }
      Request::Withdraw { run, affinity, reason } => {
        if let Err(refusal) = check_affinity(&affinity) {
          return answer(channel, Err(refusal)).await;
        }
        let client = channel.peer().short();
        // who took a run out of the queue, for a run that finds itself withdrawn
        log(&format!("{client} of the checkout {affinity} withdraws the run {run} from the heavy queue"));
        let result = self
          .off_worker(channel, move |agent| {
            // what a run that the turn does not name is: none kept, ended, or kept and going on
            let kept = agent.runs().get(&run).ok().map(|kept| kept.exit().ok().flatten().is_some());
            crate::turn::withdraw(
              &agent.home,
              &crate::turn::WithdrawOf {
                run: &run,
                affinity: &affinity,
                client: &client,
                reason: reason.as_deref(),
                kept,
              },
            )
          })
          .await?;
        answer(channel, result).await
      }
    }
  }

  /// Takes the objects of the byte stream that follows into the store (`objects`): a stream whose objects the store has
  /// already is read to its end and dropped; else the agent makes room with heartbeats, decompresses the zstd stream into
  /// a staged file per object, checks the size and the SHA-256 of each, and renames them into the store. The stream of a
  /// refused request is read to its end too, so the client gets the refusal and not a broken connection
  async fn put_objects(self: &Arc<Self>, channel: &mut Channel, objects: Vec<ArtifactObject>) -> Result<(), LinkError> {
    channel.set_read_deadline(PACK_READ_DEADLINE);
    if let Some(bad) = objects.iter().find(|object| !is_sha256(&object.sha256)) {
      drain(channel).await?;
      let refusal = Refusal::new(Code::BadRequest, format!("an object names a SHA-256 of 64 lower-case hex digits, not {:?}", bad.sha256));
      return channel.send(&Reply::of_refusal(&refusal)).await;
    }
    let what = match objects.as_slice() {
      [object] => format!("the object {} of {} bytes", object.sha256, object.size),
      objects => format!(
        "{} objects of {} bytes",
        objects.len(),
        objects.iter().map(|object| object.size).fold(0, u64::saturating_add)
      ),
    };
    let peer = channel.peer().short();
    let batch = self
      .off_worker(channel, move |agent| {
        let store = Store::of(&agent.home);
        let named: Vec<String> = objects.iter().map(|object| object.sha256.clone()).collect();
        let missing: HashSet<String> = store.missing(&named)?.into_iter().collect();
        if missing.is_empty() {
          return Ok(None);
        }
        let size = objects
          .iter()
          .filter(|object| missing.contains(&object.sha256))
          .map(|object| object.size)
          .fold(0, u64::saturating_add);
        let mut said = Vec::new();
        let limits = Limits::of_host(&agent.home, &mut said);
        // the objects of the request that the store has stay, as the run of the client waits for them too
        let mut keep = crate::objects::in_use(&agent.home);
        keep.extend(named);
        let (reserve, evicted) = store.make_room(size, limits, &keep)?;
        if !evicted.is_empty() {
          let bytes: u64 = evicted.iter().map(|entry| entry.bytes).sum();
          said.push(format!(
            "evicted {} object(s) of the store, {}, used longest ago, for {} object(s) of {} of {peer}",
            evicted.len(),
            sync_utils::size::format_size(bytes),
            missing.len(),
            sync_utils::size::format_size(size)
          ));
        }
        for line in &said {
          log(line);
        }
        store.batch(objects, reserve).map(Some)
      })
      .await?;
    let decoding = match batch {
      Ok(Some(batch)) => Decoding::new(batch),
      Ok(None) => {
        drain(channel).await?;
        return channel
          .send(&Reply::Done {
            message: format!("the store has {what} already"),
          })
          .await;
      }
      Err(refusal) => Err(refusal),
    };
    let mut decoding = match decoding {
      Ok(decoding) => decoding,
      Err(refusal) => {
        drain(channel).await?;
        return channel.send(&Reply::of_refusal(&refusal)).await;
      }
    };
    channel.recv_stream(&mut decoding).await?;
    // the sync of the staged files and the renames, on the blocking pool
    let finished = with_heartbeats(channel, &mut || {}, blocking(move || decoding.finish().and_then(Batch::finish))).await?;
    match finished {
      Ok(()) => {
        channel
          .send(&Reply::Done {
            message: format!("stored {what}"),
          })
          .await
      }
      Err(refusal) => channel.send(&Reply::of_refusal(&refusal)).await,
    }
  }

  /// Takes the pin of the checkout `affinity` from its slot in each repository of the repository list
  /// (`lease_pool::host_slots::unpin`): `Reply::Done` names each slot that it freed, or that none was pinned. A
  /// repository that is gone or whose table cannot be changed is left out, and the log says why
  fn unpin(&self, affinity: &str) -> Reply {
    let mut freed = Vec::new();
    for path in cleanup::repos(&self.home) {
      match Repository::open(&self.home, path.clone())
        .and_then(|repo| lease_pool::host_slots::unpin(&repo.params(), affinity).map_err(|error| Refusal::new(Code::AgentError, format!("{error:#}"))))
      {
        Ok(Some(n)) => freed.push(format!("slot {n} of {}", path.display())),
        Ok(None) => {}
        Err(refusal) => log(&format!("cannot unpin the slots of {affinity} in {}: {refusal}", path.display())),
      }
    }
    let message = if freed.is_empty() {
      format!("no slot of the host was pinned to {affinity}")
    } else {
      format!("unpinned {} of the checkout {affinity}: any run takes it once it is idle", freed.join(", "))
    };
    Reply::Done { message }
  }

  /// The lend table of each repository of the repository list, as `host-slots.json` holds it, with the slots whose run
  /// or step is gone by the processes of this host (`table::abandoned`), which a client cannot look up. A repository
  /// that is gone or whose table cannot be read is left out, and the log says why
  fn slots(&self) -> Reply {
    let repositories = cleanup::repos(&self.home)
      .into_iter()
      .filter_map(|path| {
        let read = Repository::open(&self.home, path.clone())
          .and_then(|repo| read_host_slots(repo.common_dir()).map_err(|error| Refusal::new(Code::AgentError, format!("{error:#}"))))
          .and_then(|table| {
            let abandoned = crate::table::abandoned(&table);
            serde_json::to_value(table)
              .map(|table| (table, abandoned))
              .map_err(|error| Refusal::new(Code::AgentError, error.to_string()))
          });
        match read {
          Ok((table, abandoned)) => Some(RepositorySlots {
            repo: path.display().to_string(),
            table,
            abandoned,
          }),
          Err(refusal) => {
            log(&format!("cannot read the host slots of {}: {refusal}", path.display()));
            None
          }
        }
      })
      .collect();
    Reply::Slots { repositories }
  }

  /// The manager and the binary of the service for an upgrade, once no other upgrade goes on. The caller clears
  /// [`Agent::upgrading`] when the upgrade does not install
  fn begin_upgrade(&self) -> Result<(Manager, PathBuf), Refusal> {
    let manager = upgrade::check_manager(self.upgrades.manager)?;
    let target = upgrade::service_values(&self.home, manager)?.exe;
    if self.upgrading.swap(true, Ordering::SeqCst) {
      return Err(Refusal::new(Code::UpgradeFailed, "another upgrade of the agent goes on"));
    }
    Ok((manager, target))
  }

  /// The install of a staged binary of `manager` over `target`, with the watchdog of the upgrade
  fn install(&self, manager: Manager, target: PathBuf, force: bool) -> impl FnOnce(Staged) -> Result<upgrade::Upgraded, Refusal> + Send + 'static {
    let (home, programs) = (self.home.clone(), self.upgrades.programs.clone());
    let wait = tuning::upgrade_drain() + tuning::upgrade_wait();
    move |staged| {
      Install {
        home: &home,
        target: &target,
        manager,
        programs: &programs,
        wait,
        force,
      }
      .run(staged)
    }
  }

  /// Stages the binary of the byte stream beside the binary of the service, checks it, installs it, and starts the
  /// watchdog. Heartbeats go out while the binary runs its check. Answers whether the binary changed: the connection
  /// then exits the agent
  async fn upgrade(&self, channel: &mut Channel, size: u64, sha256: &str, force: bool) -> Result<bool, LinkError> {
    channel.set_read_deadline(PACK_READ_DEADLINE);
    let checked = if size > MAX_BINARY || !is_sha256(sha256) {
      Err(Refusal::new(
        Code::BadRequest,
        format!("an upgrade names at most {MAX_BINARY} bytes and a SHA-256 of 64 lower-case hex digits, not {size} and {sha256:?}"),
      ))
    } else {
      self.begin_upgrade()
    };
    let (manager, target) = match checked {
      Ok(begun) => begun,
      Err(refusal) => {
        drain(channel).await?;
        return channel.send(&Reply::of_refusal(&refusal)).await.map(|()| false);
      }
    };
    let installed = self.receive_and_install(channel, manager, target, size, sha256, force).await;
    self.answer_upgrade(channel, installed.map(|installed| installed.map(Some))).await
  }

  /// Stages a copy of the binary of the package of the host beside the binary of the service, and installs it as
  /// [`Agent::upgrade`] does. The build that the agent runs already stays without `force`: the answer then names it
  /// twice, and the agent goes on
  async fn upgrade_from_package(&self, channel: &mut Channel, force: bool) -> Result<bool, LinkError> {
    let (manager, target) = match self.begin_upgrade() {
      Ok(begun) => begun,
      Err(refusal) => return channel.send(&Reply::of_refusal(&refusal)).await.map(|()| false),
    };
    let package = self.upgrades.package.clone();
    let running = self.sha256.clone();
    let install = self.install(manager, target.clone(), force);
    let work = blocking(move || {
      let staged = Staging::of_file(&package, &target)?;
      if !force && running.as_deref() == Some(staged.sha256()) {
        return Ok(None);
      }
      install(staged).map(Some)
    });
    let installed = with_heartbeats(channel, &mut || {}, work).await;
    self.answer_upgrade(channel, installed).await
  }

  /// Sends the answer of an upgrade: `Reply::Upgraded`, the same build twice for an install that did not run, or the
  /// refusal. Answers whether the binary changed
  async fn answer_upgrade(&self, channel: &mut Channel, installed: Result<Result<Option<upgrade::Upgraded>, Refusal>, LinkError>) -> Result<bool, LinkError> {
    let upgraded = match installed {
      Ok(Ok(Some(upgraded))) => upgraded,
      Ok(Ok(None)) => {
        self.upgrading.store(false, Ordering::SeqCst);
        let running = self.sha256.clone().unwrap_or_default();
        let current = Reply::Upgraded {
          previous_sha256: running.clone(),
          sha256: running,
          version: self.version.clone(),
        };
        return channel.send(&current).await.map(|()| false);
      }
      Ok(Err(refusal)) => {
        self.upgrading.store(false, Ordering::SeqCst);
        return channel.send(&Reply::of_refusal(&refusal)).await.map(|()| false);
      }
      Err(error) => {
        self.upgrading.store(false, Ordering::SeqCst);
        return Err(error);
      }
    };
    log(&format!(
      "installed the binary {} of the version {}; the watchdog brings back {} when it does not listen",
      upgraded.sha256, upgraded.version, upgraded.previous_sha256
    ));
    // the new binary is in place, so the agent exits even when the client is gone
    let answered = channel
      .send(&Reply::Upgraded {
        previous_sha256: upgraded.previous_sha256,
        sha256: upgraded.sha256,
        version: upgraded.version,
      })
      .await;
    if let Err(error) = answered {
      log(&format!("cannot answer the upgrade: {error}"));
    }
    Ok(true)
  }

  /// Reads the byte stream into a staged file of `target`, and installs it. A refused binary is read to its end too, so
  /// the client gets the refusal and not a broken connection
  async fn receive_and_install(
    &self,
    channel: &mut Channel,
    manager: Manager,
    target: PathBuf,
    size: u64,
    sha256: &str,
    force: bool,
  ) -> Result<Result<upgrade::Upgraded, Refusal>, LinkError> {
    let mut staging = match Staging::create(&target, size) {
      Ok(staging) => staging,
      Err(refusal) => {
        drain(channel).await?;
        return Ok(Err(refusal));
      }
    };
    channel.recv_stream(&mut staging).await?;
    let staged = match staging.finish().and_then(|staged| staged.check(size, sha256).map(|()| staged)) {
      Ok(staged) => staged,
      Err(refusal) => return Ok(Err(refusal)),
    };
    let install = self.install(manager, target, force);
    with_heartbeats(channel, &mut || {}, blocking(move || install(staged))).await
  }

  /// Waits up to the drain time for the other requests, then exits, so that launchd or systemd starts the new binary. A
  /// run goes on: its supervisor has a session of its own
  async fn exit_after_upgrade(&self) -> ! {
    let drain = tuning::upgrade_drain();
    let started = Instant::now();
    while self.busy.load(Ordering::SeqCst) > 0 && started.elapsed() < drain {
      tokio::time::sleep(DRAIN_EVERY).await;
    }
    log(&format!(
      "exits after the upgrade, with {} requests still open, so that the service manager starts the new binary",
      self.busy.load(Ordering::SeqCst)
    ));
    std::process::exit(0)
  }

  /// The repository `repo`, with `~/` expanded, when it is a git repository. A repository that a request opened stays
  /// open while its directory exists
  pub(crate) fn repo(&self, repo: &str) -> Result<Arc<Repository>, Refusal> {
    let path = self.home.expand(repo);
    if let Some(known) = self.repos.lock().unwrap_or_else(PoisonError::into_inner).get(&path)
      && path.is_dir()
    {
      return Ok(Arc::clone(known));
    }
    let opened = Arc::new(Repository::open(&self.home, path.clone())?);
    self.repos.lock().unwrap_or_else(PoisonError::into_inner).insert(path, Arc::clone(&opened));
    Ok(opened)
  }

  /// Reads the pack that follows into the repository, which lands its objects and points the ref of `target` at
  /// `commit`, in process (`lease_pool::host_refs::ingest`): a blocking task ingests from a pipe, and another one writes
  /// the chunks of the pack into the pipe as they come, so a slow ingest never holds the task of the connection. A pack
  /// that git refuses early is read to its end too, and the client gets the refusal and not a broken connection.
  /// Heartbeats go out while the ingest finishes.
  ///
  /// The pack of a kept run tells its supervisor how far it is: each chunk and each heartbeat writes `packing`, at most
  /// once a second, and the landed pack writes `packed`, unless the run has ended. The give-back of the run deletes its
  /// ref, and the keeper deletes the ref of a pack that no run lends a slot for
  async fn pack(&self, channel: &mut Channel, repo: &str, commit: &str, target: PackTarget) -> Result<(), LinkError> {
    channel.set_read_deadline(PACK_READ_DEADLINE);
    let checked = self.repo(repo).and_then(|repo| {
      if !is_object_id(commit) {
        return Err(Refusal::new(Code::BadRequest, format!("{commit:?} is not a full commit id")));
      }
      if !target.is_valid() {
        return Err(Refusal::new(Code::BadRequest, format!("{:?} cannot name a run or a base", target.name())));
      }
      Ok(repo)
    });
    let repo = match checked {
      Ok(repo) => repo,
      Err(refusal) => {
        drain(channel).await?;
        return channel.send(&Reply::of_refusal(&refusal)).await;
      }
    };
    let run = match &target {
      PackTarget::Run(run) => self.runs().get(run).ok(),
      PackTarget::Base(_) => None,
    };
    let base = match &target {
      PackTarget::Base(name) => Some(name.clone()),
      PackTarget::Run(_) => None,
    };
    let progress = Arc::new(PackProgress::new(run.clone()));
    let (reader, writer) = match io::pipe() {
      Ok(pipe) => pipe,
      Err(error) => {
        drain(channel).await?;
        return channel.send(&Reply::refused(Code::PackFailed, format!("cannot make the pipe of the pack: {error}"))).await;
      }
    };
    let (ingest_repo, ingest_commit) = (Arc::clone(&repo), commit.to_owned());
    let ingesting = tokio::task::spawn_blocking(in_current_span(move || {
      let mut reader = reader;
      ingest_repo.ingest(&target, &ingest_commit, &mut reader)
    }));
    let (chunks, mut taken) = tokio::sync::mpsc::channel::<Vec<u8>>(PACK_CHUNKS);
    // the ingest can end early on a bad pack: the writer stops then, and the rest of the stream is read and dropped
    let writing = tokio::task::spawn_blocking(in_current_span(move || {
      let mut writer = writer;
      while let Some(chunk) = taken.blocking_recv() {
        if writer.write_all(&chunk).is_err() {
          return;
        }
      }
    }));
    let mut chunks = Some(chunks);
    let mut bytes = 0u64;
    let received = loop {
      match channel.recv_frame().await {
        Ok(Frame::Bytes(chunk)) => {
          progress.note();
          bytes += chunk.len() as u64;
          if let Some(sender) = &chunks
            && sender.send(chunk).await.is_err()
          {
            chunks = None;
          }
        }
        Ok(Frame::End) => break Ok(()),
        Ok(Frame::Message(_)) => break Err(LinkError::Protocol("a message came inside a pack".to_owned())),
        Err(error) => break Err(error),
      }
    };
    // the end of the chunks ends the writer, whose pipe then ends the ingest
    drop(chunks);
    let home = self.home.clone();
    let beat = Arc::clone(&progress);
    let ingested = async move {
      let _ = writing.await;
      let ingested = ingesting
        .await
        .unwrap_or_else(|_| Err(Refusal::new(Code::PackFailed, "the ingest of the pack failed inside the agent")));
      // the bytes that came, whatever the ingest made of them: for the line of the run, or the day of the host
      match (&run, &base) {
        (Some(run), _) => {
          if let Err(error) = run.add_pack_bytes(bytes) {
            log(&format!("cannot count the pack of {}: {error}", run.path().display()));
          }
        }
        (None, Some(base)) => crate::history::History::new(&home).note_base_pack(base, bytes, crate::history::now_ms()),
        (None, None) => {}
      }
      received?;
      if ingested.is_ok() {
        if let Err(error) = cleanup::remember_repo(&home, &repo.path) {
          log(&format!("cannot add {} to the repository list: {error}", repo.path.display()));
        }
        if let Some(run) = run.as_ref().filter(|run| !matches!(run.exit(), Ok(Some(_))))
          && let Err(error) = run.mark_packed()
        {
          log(&format!("cannot mark the pack of {} as landed: {error}", run.path().display()));
        }
      }
      Ok(ingested)
    };
    match with_heartbeats(channel, &mut || beat.note(), ingested).await? {
      Ok(_) => channel.send(&Reply::Packed).await,
      Err(refusal) => channel.send(&Reply::of_refusal(&refusal)).await,
    }
  }
}

/// The commits of `commits` that the repository has. A lookup can take long on a busy disk, so the caller runs it with
/// heartbeats
fn have(repo: &Repository, commits: &[String]) -> Result<Reply, Refusal> {
  if commits.len() > MAX_HAVE {
    return Err(Refusal::new(Code::BadRequest, format!("a have names {} commits, more than {MAX_HAVE}", commits.len())));
  }
  repo.have(commits).map(|commits| Reply::Have { commits })
}

/// The TLS handshake of `socket` within the total deadline of [`tuning::handshake`], so a client that sends a byte at a
/// time cannot hold the handshake longer. Each later read and write has [`READ_DEADLINE`], at most that deadline
async fn handshake(socket: TcpStream, tls: &ServerTls) -> Result<Channel, LinkError> {
  let deadline = tuning::handshake();
  let mut channel = Channel::accept(socket, tls, deadline).await?;
  channel.set_read_deadline(READ_DEADLINE.min(deadline));
  channel.set_write_deadline(READ_DEADLINE.min(deadline));
  Ok(channel)
}

/// The progress notes of the pack of a run, at most one per [`tuning::pack_progress_every`]
struct PackProgress {
  run: Option<RunDir>,
  noted: Mutex<Option<Instant>>,
}

impl PackProgress {
  const fn new(run: Option<RunDir>) -> Self {
    Self { run, noted: Mutex::new(None) }
  }

  fn note(&self) {
    let Some(run) = &self.run else {
      return;
    };
    let mut noted = self.noted.lock().unwrap_or_else(PoisonError::into_inner);
    if noted.is_some_and(|at| at.elapsed() < tuning::pack_progress_every()) {
      return;
    }
    *noted = Some(Instant::now());
    if let Err(error) = run.note_pack_progress() {
      log(&format!("cannot note the pack progress of {}: {error}", run.path().display()));
    }
  }
}

/// Waits for `work`, and sends a heartbeat every [`tuning::heartbeat`] until it answers. `beat` runs at each heartbeat
pub(crate) async fn with_heartbeats<T>(channel: &mut Channel, beat: &mut (dyn FnMut() + Send), work: impl Future<Output = Result<T, LinkError>>) -> Result<T, LinkError> {
  let mut work = std::pin::pin!(work);
  let started = Instant::now();
  let heartbeat = tuning::heartbeat();
  let mut due = started + heartbeat;
  loop {
    tokio::select! {
      done = &mut work => return done,
      () = tokio::time::sleep_until(due.into()) => {
        beat();
        channel
          .send(&Reply::Heartbeat {
            elapsed_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
          })
          .await?;
        note_heartbeat(due, &|| format!("the heartbeat of a request of {}", channel.peer().short()));
        due = Instant::now() + heartbeat;
      }
    }
  }
}

/// The heartbeats that went out more than [`tuning::late_heartbeat`] (30 s) after they were due, one line a minute
static LATE_HEARTBEATS: Tally = Tally::new("late heartbeats");

/// Notes a heartbeat due at `due` that has just gone out: one that went out more than [`tuning::late_heartbeat`] late,
/// as `what` names it, counts in [`LATE_HEARTBEATS`], whose line goes to the log of the agent. A client cuts its link
/// after 120 s without a reply, so such a line says that the agent, not the link or the client, held the heartbeats of a
/// connection: its workers, a write that the client did not read, or the whole process
pub(crate) fn note_heartbeat(due: Instant, what: &dyn Fn() -> String) {
  let late = due.elapsed();
  if late > tuning::late_heartbeat()
    && let Some(line) = LATE_HEARTBEATS.note(Instant::now(), format!("{} went out {} ms late", what(), late.as_millis()))
  {
    log(&line);
  }
}

/// `work` on the blocking pool of the runtime, in the span of the caller
pub(crate) async fn blocking<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Result<T, LinkError> {
  tokio::task::spawn_blocking(in_current_span(work))
    .await
    .map_err(|error| LinkError::Protocol(format!("the request failed inside the agent: {error}")))
}

/// One request that goes on, counted in [`Agent::busy`] until it drops
struct Busy<'a>(&'a AtomicUsize);

impl<'a> Busy<'a> {
  fn new(count: &'a AtomicUsize) -> Self {
    count.fetch_add(1, Ordering::SeqCst);
    Self(count)
  }
}

impl Drop for Busy<'_> {
  fn drop(&mut self) {
    self.0.fetch_sub(1, Ordering::SeqCst);
  }
}

/// Refuses an affinity that cannot name a base `refs/branch-deck/host/base/<affinity>`
pub(crate) fn check_affinity(affinity: &str) -> Result<(), Refusal> {
  if is_run_id(affinity) {
    Ok(())
  } else {
    Err(Refusal::new(Code::BadRequest, format!("{affinity:?} cannot name an affinity")))
  }
}

/// Refuses with `bad_request` a class of the measures (`RunSpec::measure_as`) that is no name of
/// `host_link::heavy::is_measure_class`
pub(crate) fn check_measure_class(class: Option<&str>) -> Result<(), Refusal> {
  match class {
    Some(class) if !is_measure_class(class) => Err(Refusal::new(Code::BadRequest, format!("{class:?} cannot name a class of measures"))),
    _ => Ok(()),
  }
}

/// Refuses with `bad_request` a group of the heavy queue (`RunSpec::group`, `EstimateAsk::group`) that is no name of
/// `host_link::heavy::is_group_name`
pub(crate) fn check_group(group: Option<&str>) -> Result<(), Refusal> {
  match group {
    Some(group) if !is_group_name(group) => Err(Refusal::new(Code::BadRequest, format!("{group:?} cannot name a group of the heavy queue"))),
    _ => Ok(()),
  }
}

/// Sends the reply, or the refusal
async fn answer(channel: &mut Channel, result: Result<Reply, Refusal>) -> Result<(), LinkError> {
  match result {
    Ok(answer) => channel.send(&answer).await,
    Err(refusal) => channel.send(&Reply::of_refusal(&refusal)).await,
  }
}

/// The disk report of the host (`Repository::disk_report`), by the first repository of the repository list that opens:
/// the report covers every pool of the home of the agent, whichever repository asks, and the object store of the
/// artifact sets with its budget
fn disk(home: &Home, fresh: bool) -> Result<Reply, Refusal> {
  let mut last = Refusal::new(Code::RepoMissing, "the agent has served no repository yet");
  for path in cleanup::repos(home) {
    match Repository::open(home, path).and_then(|repo| repo.disk_report(fresh, false)) {
      Ok(mut report) => {
        let mut said = Vec::new();
        report.objects = Some(Store::of(home).report(Limits::of_host(home, &mut said)));
        for line in &said {
          log(line);
        }
        return serde_json::to_value(report)
          .map(|report| Reply::Disk { report })
          .map_err(|error| Refusal::new(Code::AgentError, error.to_string()));
      }
      Err(refusal) => last = refusal,
    }
  }
  Err(last)
}

/// The trim of every pool of the host (`Repository::trim`), by the first repository of the repository list that opens,
/// as for the disk report, and of the objects of the store that no run that goes on names; one line of the log names
/// who asked and what went
fn trim(home: &Home, max: Option<usize>, plan: bool, peer: &str) -> Result<Reply, Refusal> {
  let mut last = Refusal::new(Code::RepoMissing, "the agent has served no repository yet");
  for path in cleanup::repos(home) {
    match Repository::open(home, path).and_then(|repo| repo.trim(max, plan)) {
      Ok(mut report) => {
        report.objects = Some(Store::of(home).trim(&crate::objects::in_use(home), plan));
        if !plan {
          let lines = report.lines("the trim");
          log(&format!("{peer} trims the pools of the host: {}", lines.join("; ")));
        }
        return serde_json::to_value(&report)
          .map(|report| Reply::Trimmed { report })
          .map_err(|error| Refusal::new(Code::AgentError, error.to_string()));
      }
      Err(refusal) => last = refusal,
    }
  }
  Err(last)
}

/// Reads a byte stream to its end and drops it
async fn drain(channel: &mut Channel) -> Result<(), LinkError> {
  channel.recv_stream(&mut io::sink()).await.map(drop)
}

#[cfg(test)]
#[path = "serve_test.rs"]
mod serve_test;
