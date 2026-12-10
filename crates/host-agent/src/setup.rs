//! `brd-host setup --agent` (openspec/specs/cli/host/spec.md, "setup"): the client runs it over ssh while the user is at the host.
//! It creates the identity of the agent, adds the client to the allow list, writes the definition of the service, and
//! starts or restarts `serve` under the service manager of the host (`service`): the `LaunchAgent` of launchd on macOS,
//! the user unit of systemd on Linux. On a host without a manager it does not start the agent. `brd-host setup --local`
//! calls it in process, with the loopback address as the bind of `serve` ([`Setup::bind`]) and the binary of
//! [`put_binary`] ([`Setup::binary`]).

use crate::files::private_dir;
use crate::home::Home;
use crate::service::{self, Manager, Programs, ServiceValues};
use host_link::allow::{self, AllowList};
use host_link::digest::sha256_file;
use host_link::identity::{Fingerprint, Identity};
use host_link::refusal::{Code, Refusal};
use serde::Serialize;
use std::fs;
use std::io::Write;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use sync_utils::fs_retry;

/// How long the agent of a fresh service has to listen
pub const LISTEN_WAIT: Duration = Duration::from_mins(1);

/// What `setup --agent` takes
#[derive(Clone, Debug)]
pub struct Setup<'a> {
  pub client: Fingerprint,
  pub name: &'a str,
  pub port: u16,
  /// The address that `serve` listens on, as `--bind` of the service: every address without it, the loopback address
  /// for a local host, which no other machine reaches
  pub bind: Option<IpAddr>,
  /// The executable of the setup. The service runs `~/.local/bin/brd-host`, and a copy of this file goes there when
  /// no file is there
  pub exe: &'a Path,
  /// The binary that the service runs instead of `~/.local/bin/brd-host`: the one of [`put_binary`] for a local host
  pub binary: Option<&'a Path>,
  /// The service manager of the host ([`Manager::of_this_host`]): `None` starts no agent. A test names either one
  pub manager: Option<Manager>,
  /// The programs of the managers; a test gives fake ones
  pub programs: &'a Programs,
  /// The `PATH` of the setup process. The agent gets it after the usual tool directories
  pub path: &'a str,
  /// How long `setup` waits for the started agent to listen on its port. Zero does not wait, for a test with a fake
  /// manager
  pub listen_wait: Duration,
}

/// The line that `setup --agent` prints on stdout
#[derive(Debug, PartialEq, Eq, Serialize)]
pub(crate) struct SetupLine {
  pub(crate) fingerprint: String,
  pub(crate) port: u16,
  /// What the manager did: `bootstrapped`, `restarted`, or `none` on a host without a manager. The key stays
  /// `launchd`, because a client of an earlier build reads it
  pub(crate) launchd: &'static str,
  /// The manager: `launchd`, `systemd`, or `none`
  pub(crate) service: &'static str,
  /// A warning for the person, such as a linger of systemd that the setup could not turn on
  #[serde(skip_serializing_if = "Option::is_none")]
  pub(crate) warning: Option<String>,
}

/// `brd-host setup --agent`
pub fn setup_agent(home: &Home, setup: &Setup<'_>, out: &mut dyn Write) -> Result<(), Refusal> {
  allow::check_name(setup.name).map_err(|error| Refusal::new(Code::BadRequest, error.to_string()))?;
  let identity = agent_identity(home)?;
  let allow_file = home.allow_file();
  let mut allow = AllowList::read(&allow_file).map_err(|error| Refusal::new(Code::AgentError, error.to_string()))?;
  let changed = allow.add(setup.client, setup.name).map_err(|error| Refusal::new(Code::BadRequest, error.to_string()))?;
  if changed {
    allow
      .write(&allow_file)
      .map_err(|error| Refusal::new(Code::AgentError, format!("cannot write {}: {error}", allow_file.display())))?;
  }
  let started = start_agent(home, setup)?;
  let line = SetupLine {
    fingerprint: identity.fingerprint().to_string(),
    port: setup.port,
    launchd: started.step,
    service: setup.manager.map_or("none", Manager::name),
    warning: started.warning,
  };
  write_line(out, &line)
}

/// The identity of the agent, made at the first call, and its directories
fn agent_identity(home: &Home) -> Result<Identity, Refusal> {
  let identity_dir = home.identity_dir();
  let identity =
    Identity::load_or_create(&identity_dir).map_err(|error| Refusal::new(Code::AgentError, format!("cannot load the identity in {}: {error}", identity_dir.display())))?;
  for dir in [identity_dir, home.cache_dir()] {
    private_dir(&dir).map_err(|error| Refusal::new(Code::AgentError, format!("cannot make {}: {error}", dir.display())))?;
  }
  Ok(identity)
}

/// Writes the definition of the service for the executable, the port and the bind of `setup`, and starts it under the
/// manager of `setup`. Answers what the manager did. The manager starts the agent later than its program returns, so
/// the answer comes only when the agent takes connections
fn start_agent(home: &Home, setup: &Setup<'_>) -> Result<service::Started, Refusal> {
  let Some(manager) = setup.manager else {
    return Ok(service::Started { step: "none", warning: None });
  };
  let values = ServiceValues {
    exe: match setup.binary {
      Some(binary) => binary.to_path_buf(),
      None => agent_binary(home, setup.exe)?,
    },
    port: setup.port,
    bind: setup.bind,
    log: manager.log_file(home),
    path: agent_path(home.dir(), setup.path),
  };
  let started = service::start(home, manager, &values, setup.programs)?;
  if !setup.listen_wait.is_zero() {
    wait_for_listen(setup.port, setup.listen_wait).map_err(|message| {
      Refusal::new(
        Code::LaunchdFailed,
        format!("{} started the agent, but {message}; read {}", manager.name(), values.log.display()),
      )
    })?;
  }
  Ok(started)
}

/// The binary that the service runs: `~/.local/bin/brd-host`. When no file is there, or only a link, such as the link
/// of `brd install` to the app or to the package, a copy of `exe` goes there by a rename. So the service never runs a
/// file that cargo writes again in place, that the shrink of a slot deletes, or that is in the bundle of the app or in
/// a package. A file that is there stays: `setup <alias>` and an upgrade write it
pub(crate) fn agent_binary(home: &Home, exe: &Path) -> Result<PathBuf, Refusal> {
  let binary = home.binary_file();
  if !fs::symlink_metadata(&binary).is_ok_and(|metadata| !metadata.file_type().is_symlink()) {
    copy_binary(exe, &binary)?;
  }
  Ok(binary)
}

/// The binary of a local host (`setup --local`), whose machine is the client too: a copy of `exe` at
/// [`Home::local_binary_file`] by a rename, unless a file of the same SHA-256 is there, as `setup <alias>` copies the
/// binary to a host of another build. `~/.local/bin/brd-host` stays as it is: there `brd install` links the client of
/// this machine to the `brd-host` of the bundle of the app, and the service never runs a file of the bundle. Answers the
/// binary and whether it copied
pub fn put_binary(home: &Home, exe: &Path) -> Result<(PathBuf, bool), Refusal> {
  let binary = home.local_binary_file();
  let own_file = fs::symlink_metadata(&binary).is_ok_and(|metadata| !metadata.file_type().is_symlink());
  let sha256 = |path: &Path| sha256_file(path).map_err(|error| Refusal::new(Code::AgentError, format!("cannot read {}: {error}", path.display())));
  if own_file && sha256(&binary)? == sha256(exe)? {
    return Ok((binary, false));
  }
  copy_binary(exe, &binary)?;
  Ok((binary, true))
}

/// Copies `exe` to `binary` through a staged file beside it and a rename, so a running agent keeps its file whole
fn copy_binary(exe: &Path, binary: &Path) -> Result<(), Refusal> {
  let failed = |error: std::io::Error| Refusal::new(Code::AgentError, format!("cannot copy {} to {}: {error}", exe.display(), binary.display()));
  if let Some(dir) = binary.parent() {
    fs::create_dir_all(dir).map_err(failed)?;
  }
  let staged = binary.with_extension("brd-host-new");
  let copied = fs::copy(exe, &staged).and_then(|_| fs_retry::rename(&staged, binary));
  if let Err(error) = copied {
    let _ = fs_retry::remove_file(&staged);
    return Err(failed(error));
  }
  Ok(())
}

fn write_line(out: &mut dyn Write, line: &impl Serialize) -> Result<(), Refusal> {
  let json = serde_json::to_string(line).map_err(|error| Refusal::new(Code::AgentError, error.to_string()))?;
  writeln!(out, "{json}").map_err(|error| Refusal::new(Code::AgentError, format!("cannot write stdout: {error}")))
}

/// Waits until a TCP connect to the port on the loopback address succeeds
pub(crate) fn wait_for_listen(port: u16, wait: Duration) -> Result<(), String> {
  let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
  let started = Instant::now();
  loop {
    if TcpStream::connect_timeout(&address, Duration::from_secs(1)).is_ok() {
      return Ok(());
    }
    if started.elapsed() >= wait {
      return Err(format!("nothing listens on {address} after {} s", wait.as_secs()));
    }
    std::thread::sleep(Duration::from_millis(200));
  }
}

/// The `PATH` of the agent: the tool directories of the user and of Homebrew first, then `current`, then the system
/// directories, each once. launchd and systemd start a service with only the system directories, and git lives elsewhere
pub(crate) fn agent_path(home: &Path, current: &str) -> String {
  let local_bin = home.join(".local/bin").to_string_lossy().into_owned();
  let mut entries: Vec<&str> = Vec::new();
  let first = [local_bin.as_str(), "/opt/homebrew/bin", "/usr/local/bin"];
  let last = ["/usr/bin", "/bin", "/usr/sbin", "/sbin"];
  for entry in first.into_iter().chain(current.split(':')).chain(last) {
    if !entry.is_empty() && !entries.contains(&entry) {
      entries.push(entry);
    }
  }
  entries.join(":")
}

#[cfg(test)]
#[path = "setup_test.rs"]
mod setup_test;
