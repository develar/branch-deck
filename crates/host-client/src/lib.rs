//! The client of the remote runs (openspec/specs/cli/host/spec.md, "run" to "upgrade"; docs/design/host-runs.md): a run of a
//! checkout on a host, its commit of the working tree, its thin pack, its follow, its fetch and the sync of its base,
//! the host files, `setup <alias>` over ssh and the upgrade over the link. Its git runs in process through
//! `git_ops::host_client`, `git_ops::host_objects` and `git_ops::worktree_snapshot`: no `brd` child.
//!
//! - `config`: the identity of the client, one host file per alias, the sets of hosts, and the last base of each
//!   affinity, under `~/.config/brd-host/`
//! - `host`: the address choice and the hello of each connection to an agent
//! - `git`: the git of the checkout of a run: the snapshot, the thin pack, `[host]` of the commit and the apply
//! - `run`: a run, its follow, the requests of one reply, and the end of a run as `RunOutcome` or `RunFailure`
//! - `choose`: a run to a set of hosts: the estimates of its members, their rank, and the next member after `busy`
//! - `pack`, `base`: the thin pack of a run, and the base of the later packs
//! - `artifacts`: the prebuilt files of a run, their hash, and the upload of the objects that the host lacks
//! - `fetch`, `record`: the files that come back, and the record of a run that says which ones may come, its log and
//!   its end
//! - `wait`: the wait of a run in calls of at most `--max`, the state of the run as it changes, and its end
//! - `unfinished`: the cancel of the runs of a checkout whose end it has not finished, which the end of a lease asks for
//! - `phases`: the steps of a run for a person
//! - `report`: the report of a run and the hello as JSON, for `--report-fd` and `hello --json`
//! - `setup`: makes a host ready over ssh; `process` is the seam of its children
//! - `upgrade`: sends this binary to the agent of a host over the link
//! - `interrupt`: Ctrl+C of a run, counted
//!
//! Each failure is a `host_link::refusal::Refusal` with a code of the table of the spec. The exit of a run follows how
//! far it came (`RunFailure`); the exit of another request is `request_exit`.
//!
//! The client runs on tokio, as its channel does (`host_link::channel`): each request of the client is an `async fn`, the
//! caller owns the runtime (`brd-host` a current-thread one per command), the steps that go on beside each other, such as
//! the follow and the pack of a run, are futures of one task, and the git of a step runs on the blocking pool. A step
//! stops another one by a `CancellationToken` or by the drop of its future, which ends its connection. Every wait is a
//! wait of tokio time, so a test runs on paused time.
//!
//! Only on Unix, as the agent: the app carries brd-host on macOS and Linux only (openspec/specs/cli/host/spec.md, "Non-goals")
#![cfg(unix)]

pub mod artifacts;
mod base;
pub mod choose;
pub mod config;
mod fetch;
mod git;
pub mod host;
pub mod hosts;
pub mod interrupt;
mod pack;
pub mod phases;
pub mod process;
mod record;
pub mod report;
pub mod run;
pub mod setup;
mod state;
pub mod unfinished;
pub mod upgrade;
pub mod wait;

#[cfg(test)]
mod testkit;

#[cfg(test)]
mod lib_test;

use config::Config;
use git_executor::git_command_executor::GitCommandExecutor;
use host::Host;
use host_link::channel::{Channel, ClientTls, Link, LinkError, link_to};
use host_link::proto::{HEARTBEAT_SECONDS, Stream, UPGRADE_DRAIN_SECONDS, UPGRADE_WATCHDOG_SECONDS};
use host_link::refusal::{Code, Exit, Refusal};
use host_link::relay;
use process::Processes;
use std::ffi::OsString;
use std::io;
use std::net::SocketAddr;
use std::path::Path;
use std::time::Duration;
use tokio::time::Instant;

/// The exit of `brd-host` for a refusal of a request that is no run: `follow`, `cancel`, `fetch`, `forget`, `runs`,
/// `hello`, `slots`, `setup` and `upgrade` exit 2 for `usage`, 130 for `interrupted`, 124 for `still_running` of a
/// `wait`, else 255
pub const fn request_exit(refusal: &Refusal) -> Exit {
  match refusal.code {
    Code::Usage => Exit::Usage,
    Code::Interrupted => Exit::Interrupted,
    Code::StillRunning => Exit::StillRunning,
    _ => Exit::Refused,
  }
}

/// The words that name how a host gets its agent and its host file
pub(crate) fn setup_hint(alias: &str) -> String {
  format!("`brd-host setup {alias}` installs the agent and writes the host file")
}

/// The build of this client: what its hello sends, and what `hello --json` and `upgrade` compare
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Build {
  /// The version of Branch Deck
  pub version: String,
  /// The SHA-256 of the binary, its build id; `None` when the binary cannot be read
  pub sha256: Option<String>,
}

/// The deadlines of the client
#[derive(Clone, Copy, Debug)]
pub(crate) struct Timing {
  /// The TCP connect and the handshake of one address
  pub(crate) connect: Duration,
  /// The start of ssh, its login and the handshake through it, of a host of `"via": "ssh"`: ssh has 10 s for its own
  /// connect (`ConnectTimeout` of `setup::SSH_OPTIONS`), then the key exchange and the login
  pub(crate) ssh_connect: Duration,
  /// The lookup of the host name
  pub(crate) resolve: Duration,
  /// The wait for each frame of a reply, and the deadline of each write. A request that waits gets a heartbeat every
  /// 15 s. A host that clones a new slot can hold back its heartbeats for a minute, so only two quiet minutes are a
  /// lost link
  pub(crate) read: Duration,
  /// How long `Follow` connects again after the last reply of the agent
  pub(crate) reconnect_for: Duration,
  /// The first wait before a new connection of `Follow`. It doubles up to `max_backoff`
  pub(crate) first_backoff: Duration,
  pub(crate) max_backoff: Duration,
  /// How long `setup` waits for the agent that `brd-host setup --agent` started
  pub(crate) agent_start: Duration,
  /// How often the connection of a pack gets an empty chunk while git builds the pack
  pub(crate) keepalive: Duration,
  /// How long `upgrade` waits for the hello of the new agent: the drain of the old agent, the wait of the watchdog,
  /// and 30 s for launchd
  pub(crate) upgrade: Duration,
  /// How often the watch of a run asks whether the person pressed Ctrl+C, and how soon a wait of `Follow` sees a second
  /// Ctrl+C
  pub(crate) interrupt_poll: Duration,
  /// How long the cancel of a run connects again after a failed try
  pub(crate) cancel_for: Duration,
  /// How long the end of a run waits for the last lines of its cancel
  pub(crate) cancel_grace: Duration,
  /// How often a wait asks the agent for the state of its run (`Request::Runs`)
  pub(crate) state_poll: Duration,
}

impl Timing {
  pub(crate) const DEFAULT: Self = Self {
    connect: Duration::from_secs(5),
    ssh_connect: Duration::from_secs(20),
    resolve: Duration::from_secs(5),
    read: Duration::from_secs(120),
    reconnect_for: Duration::from_secs(600),
    first_backoff: Duration::from_secs(1),
    max_backoff: Duration::from_secs(30),
    agent_start: Duration::from_secs(60),
    keepalive: Duration::from_secs(HEARTBEAT_SECONDS),
    upgrade: Duration::from_secs(UPGRADE_DRAIN_SECONDS + UPGRADE_WATCHDOG_SECONDS + 30),
    interrupt_poll: Duration::from_millis(100),
    cancel_for: Duration::from_secs(120),
    cancel_grace: Duration::from_millis(500),
    state_poll: Duration::from_secs(5),
  };
}

/// The sink of the bytes of the output of a run: each piece of a stream, with its line end when it has one
pub type OutputSink<'a> = &'a (dyn Fn(Stream, &[u8]) + Sync);

/// How the client reaches the agent of a host: over TCP to an address, or the relay where Local Network privacy refuses
/// TCP (`host_link::channel::link_to`), and through `ssh -W` of the program `ssh` to a host of `"via": "ssh"`
/// (`host_link::relay::ssh`); a test names a fake ssh, or reaches its agent over pipes in memory (`testkit::MemoryNet`),
/// which a paused clock never runs past
#[derive(Clone, Debug)]
pub(crate) enum Net {
  System {
    /// The ssh program: `ssh` on `PATH`
    ssh: OsString,
  },
  #[cfg(test)]
  Memory(std::sync::Arc<testkit::MemoryNet>),
}

impl Default for Net {
  fn default() -> Self {
    Self::System { ssh: OsString::from("ssh") }
  }
}

impl Net {
  /// The connection to `address` within `deadline`, before its handshake
  pub(crate) async fn dial(&self, address: SocketAddr, deadline: Duration) -> Result<Link, LinkError> {
    match self {
      Self::System { .. } => link_to(address, deadline).await,
      #[cfg(test)]
      Self::Memory(net) => net.dial(address),
    }
  }

  /// The channel to the agent on `port` of the host of the ssh alias `alias`, through `ssh -W`, after its handshake
  /// within `deadline`. A failure that is not `untrusted` is `unreachable` and names what ssh said. The net in memory
  /// connects to the loopback address of `port` on its own net
  pub(crate) async fn ssh_channel(&self, alias: &str, port: u16, tls: &ClientTls, deadline: Duration) -> Result<Channel, LinkError> {
    let ssh = match self {
      Self::System { ssh } => ssh,
      #[cfg(test)]
      Self::Memory(net) => {
        let link = net.dial(SocketAddr::from((std::net::Ipv4Addr::LOCALHOST, port)))?;
        return Channel::connect_over(link, tls, deadline).await;
      }
    };
    let (link, stderr) = relay::ssh(ssh, &setup::SSH_OPTIONS, alias, port).map_err(LinkError::Unreachable)?;
    match Channel::connect_over(Box::new(link), tls, deadline).await {
      Ok(channel) => Ok(channel),
      Err(LinkError::Untrusted(said)) => Err(LinkError::Untrusted(said)),
      Err(error) => {
        let what = match error {
          LinkError::Unreachable(inner) => inner.to_string(),
          other => other.to_string(),
        };
        let said = stderr.text(SSH_STDERR_WAIT).await;
        let said = if said.is_empty() { "ssh said nothing".to_owned() } else { format!("ssh said: {said}") };
        Err(LinkError::Unreachable(io::Error::new(io::ErrorKind::ConnectionAborted, format!("{what}; {said}"))))
      }
    }
  }
}

/// How long a failed handshake through ssh waits for the end of the stderr of ssh, which the end of ssh closes
const SSH_STDERR_WAIT: Duration = Duration::from_secs(1);

/// The client of one process: its configuration, its build, its git, its seam for ssh, the sink of its lines, the sink
/// of the output of a run, and the count of the Ctrl+C presses
pub struct Client<'a> {
  config: Config,
  build: Build,
  git: GitCommandExecutor,
  processes: &'a dyn Processes,
  say: &'a (dyn Fn(&str) + Sync),
  /// The sink of the bytes of the output of a run, or `None` to collect the stdout into `RunOutcome::stdout` and to
  /// give each stderr line to `say`
  output: Option<OutputSink<'a>>,
  presses: &'a (dyn Fn() -> u32 + Sync),
  timing: Timing,
  /// How the client reaches the addresses of a host
  net: Net,
  /// How long the build of a pack waits before git starts, so a test can press Ctrl+C or count keepalives meanwhile;
  /// zero outside the tests
  hold_pack: Duration,
  /// Whether the `--max` of a wait has passed, for a test that names the moment instead of a clock; `None` outside the
  /// tests, where the clock decides
  past_max: Option<&'a (dyn Fn() -> bool + Sync)>,
  /// How long each step that the client measures took (`pack`, `upload`, `fetch`, `total`), for a test that names the
  /// time instead of a clock, so its words do not change with the load of the machine; `None` outside the tests, where
  /// the clock measures them
  step_time: Option<Duration>,
}

impl<'a> Client<'a> {
  /// `say` takes each progress line of the client, and each stderr line of a run without `with_output`. `presses`
  /// answers how many times the person pressed Ctrl+C; `interrupt::presses` is the count of the terminal. The git of the
  /// client is the one that `GitCommandExecutor::new` finds, and `with_git` names another one
  pub fn new(config: Config, build: Build, processes: &'a dyn Processes, say: &'a (dyn Fn(&str) + Sync), presses: &'a (dyn Fn() -> u32 + Sync)) -> Self {
    Self {
      config,
      build,
      git: GitCommandExecutor::new(),
      processes,
      say,
      output: None,
      presses,
      timing: Timing::DEFAULT,
      net: Net::default(),
      hold_pack: Duration::ZERO,
      past_max: None,
      step_time: None,
    }
  }

  /// Runs git through `git`, such as the one of `GitInfo::discover_for_cli`
  #[must_use]
  pub fn with_git(mut self, git: GitCommandExecutor) -> Self {
    self.git = git;
    self
  }

  /// Sends the bytes of the output of a run to `output` as they come. Each piece goes with its line end when it has one
  /// (`host_link::proto::Piece`). The stdout of the command comes byte for byte, and its stderr with the lines of the
  /// agent. Without it, the stdout collects into `RunOutcome::stdout`, and each stderr line goes to `say`
  #[must_use]
  pub const fn with_output(mut self, output: OutputSink<'a>) -> Self {
    self.output = Some(output);
    self
  }

  pub const fn config(&self) -> &Config {
    &self.config
  }

  /// How long a step of the client took since `started`: the clock's time, or the time that a test named
  fn took(&self, started: Instant) -> Duration {
    self.step_time.unwrap_or_else(|| started.elapsed())
  }

  /// Whether the person pressed Ctrl+C
  fn interrupted(&self) -> bool {
    (self.presses)() > 0
  }

  /// The host of an alias, from its host file
  pub fn host(&self, alias: &str) -> Result<Host, Refusal> {
    Host::open(&self.config, alias, &self.build.version, self.timing, self.net.clone())
  }

  #[cfg(test)]
  pub(crate) fn with_net(mut self, net: Net) -> Self {
    self.net = net;
    self
  }

  #[cfg(test)]
  pub(crate) const fn with_timing(mut self, timing: Timing) -> Self {
    self.timing = timing;
    self
  }

  #[cfg(test)]
  pub(crate) const fn with_hold_pack(mut self, hold: Duration) -> Self {
    self.hold_pack = hold;
    self
  }

  #[cfg(test)]
  pub(crate) const fn with_past_max(mut self, past_max: &'a (dyn Fn() -> bool + Sync)) -> Self {
    self.past_max = Some(past_max);
    self
  }

  #[cfg(test)]
  pub(crate) const fn with_step_time(mut self, time: Duration) -> Self {
    self.step_time = Some(time);
    self
  }
}

/// The affinity of a local checkout on a host: `checkout-<12 hex digits>`, one per checkout path, so a run prefers the
/// slot that its checkout used last. The hash is FNV-1a, stable across builds and platforms, unlike the hasher of the
/// standard library. bt and `brd-host run` name the same affinity for one checkout
pub fn affinity(checkout: &Path) -> String {
  format!("checkout-{}", fnv_hex(&checkout.to_string_lossy()))
}

/// The group of the runs of a session (`RunSpec::group`): `session-<12 hex digits>` of the process of the session and
/// its start, such as the coding agent that holds a lease of Branch Deck, so all its agents share one group of the heavy
/// queue of a host and their runs take one turn with the runs of each other group. FNV-1a, as [`affinity`]
pub fn session_group(pid: u32, started: u64) -> String {
  format!("session-{}", fnv_hex(&format!("{pid}:{started}")))
}

/// The FNV-1a hash of `text` in 12 hex digits, stable across builds and platforms
fn fnv_hex(text: &str) -> String {
  let hash = text
    .bytes()
    .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3));
  format!("{:012x}", hash & 0xffff_ffff_ffff)
}

/// A value quoted for a POSIX shell
pub(crate) fn shell_quote(value: &str) -> String {
  format!("'{}'", value.replace('\'', r"'\''"))
}

/// The first 12 digits of a commit or a digest
pub(crate) fn short(id: &str) -> &str {
  id.get(..12).unwrap_or(id)
}
