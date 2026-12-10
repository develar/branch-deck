//! Makes a host ready for runs over ssh, while the person is at the terminal (openspec/specs/cli/host/spec.md, "setup"):
//!
//! 1. Copies the binary, `--binary` or this executable, to `~/.local/bin/brd-host` on the host when the host has no file
//!    of that build there (the SHA-256 differs, or a link is there). For a host of another platform than this
//!    executable, without `--binary`, the copy is of the brd-host of the package of the host, `PACKAGE_BINARY`.
//! 2. Runs `brd-host setup --agent` there: the agent identity, this client in the allow list, and the service of the
//!    agent: the `LaunchAgent` of launchd on macOS, the user unit of systemd on Linux.
//! 3. Reads the host name of the alias from `ssh -G`, and resolves it.
//! 4. Writes the host file with the fingerprint of the agent and the way to it (`--via`, else the one of the host file
//!    there is), then checks the hello over the link, which goes that way.
//!
//! ssh runs in batch mode with a connect timeout, and each call has a deadline, so a host that does not answer fails in
//! bounded time. An ssh call holds the task of the setup, which runs nothing beside it. After `setup`, no run needs ssh,
//! but a run to a host of `"via": "ssh"`.
//!
//! `setup --local [<alias>]` makes this machine its own host without ssh ([`Client::setup_local`]): brd-host runs the
//! agent setup in process, with the loopback address as the bind of the agent, and steps 4 and the hello are the same

use crate::config::{HostFile, Via, check_alias};
use crate::host::{AgentInfo, resolve};
use crate::process::{Call, Ran};
use crate::upgrade::is_foreign;
use crate::{Client, shell_quote};
use host_link::digest::Sha256;
use host_link::identity::Fingerprint;
use host_link::proto::PACKAGE_BINARY;
use host_link::refusal::{Code, Refusal};
use serde::Deserialize;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::time::Duration;
use sync_utils::size::format_size;
use tokio::time::{Instant, sleep};

/// The ssh options of every call: no prompt, a bounded connect, a dead link noticed in 20 s, and a connection of its
/// own, because a multiplexed client ignores its own keepalive options and waits for its master
pub const SSH_OPTIONS: [&str; 14] = [
  "-o",
  "BatchMode=yes",
  "-o",
  "ConnectTimeout=10",
  "-o",
  "ServerAliveInterval=10",
  "-o",
  "ServerAliveCountMax=2",
  "-o",
  "ControlMaster=no",
  "-o",
  "ControlPath=none",
  "-o",
  "LogLevel=ERROR",
];

/// The deadline of a short ssh call, the key agent included
const SSH_DEADLINE: Duration = Duration::from_secs(30);

/// The deadline of the copy of the binary, some MiB
const COPY_DEADLINE: Duration = Duration::from_secs(120);

/// The binary on the host, relative to the home directory, where ssh starts
pub const AGENT_PATH: &str = ".local/bin/brd-host";

/// How often `setup` asks for the hello of an agent that starts
const HELLO_RETRY: Duration = Duration::from_millis(500);

/// The alias of this machine when `setup --local` names none
pub const LOCAL_ALIAS: &str = "local";

/// The address of the agent of a local host: the loopback address, which no other machine reaches and which macOS
/// Local Network privacy never refuses
pub const LOCAL_BIND: Ipv4Addr = Ipv4Addr::LOCALHOST;

/// What `setup <alias>` does
#[derive(Clone, Copy, Debug)]
pub struct SetupRequest<'a> {
  /// The ssh alias of the host, and the name of its host file
  pub alias: &'a str,
  /// The local binary for the host: `--binary`, or this executable
  pub binary: &'a Path,
  /// `--binary` named the binary: it goes to the host whatever its platform, and the package of the host never takes
  /// its place
  pub named: bool,
  pub port: u16,
  /// The main repository on the host, for the host file
  pub repo: &'a str,
  /// The name of this client in the allow list of the agent, for a person
  pub name: &'a str,
  /// How a connection reaches the agent (`--via`); `None` keeps the way of the host file there is, else `tcp`
  pub via: Option<Via>,
}

/// What `setup --local [<alias>]` does
#[derive(Clone, Copy, Debug)]
pub struct LocalSetupRequest<'a> {
  /// The name of the host file of this machine
  pub alias: &'a str,
  /// The main repository of this machine, for the host file
  pub repo: &'a str,
}

/// What the agent setup of a local host answers: whether it put the binary in place, and the line that
/// `brd-host setup --agent` prints
#[derive(Clone, Debug)]
pub struct LocalAgent {
  pub copied: bool,
  pub line: String,
}

/// What `setup <alias>` and `setup --local` did
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Prepared {
  /// Whether the binary went to the host
  pub copied: bool,
  /// Whether the binary of the host is a copy of the brd-host of its package
  pub from_package: bool,
  /// What `brd-host setup --agent` did with the service manager: `bootstrapped`, `restarted`, or `none` on a host
  /// without one
  pub launchd: String,
  /// The service manager of the host: `launchd`, `systemd`, or `none`
  pub service: String,
  /// The warning of the agent setup for the person, such as a linger of systemd that it could not turn on
  pub warning: Option<String>,
  pub agent: AgentInfo,
  pub host_file: PathBuf,
}

/// The line that `brd-host setup --agent` prints. An agent of an earlier build names no service and no warning
#[derive(Deserialize)]
struct AgentSetup {
  fingerprint: Fingerprint,
  port: u16,
  launchd: String,
  #[serde(default)]
  service: Option<String>,
  #[serde(default)]
  warning: Option<String>,
}

/// What the probe of `setup` read on the host: its platform, in the names of `std::env::consts`, and the SHA-256 of
/// `~/.local/bin/brd-host`, a file and not a link, and of the brd-host of its package; an empty one for a missing file
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Probe {
  pub(crate) os: Option<&'static str>,
  pub(crate) arch: Option<&'static str>,
  pub(crate) agent: String,
  pub(crate) package: String,
}

impl Probe {
  /// The command of the probe, for `sh` on the host
  fn command() -> String {
    let sha256 = |path: &str| format!("$( (shasum -a 256 {path} || sha256sum {path}) 2>/dev/null)");
    let script = format!(
      "echo uname $(uname -sm); [ -L {AGENT_PATH} ] || echo agent {}; echo package {}",
      sha256(AGENT_PATH),
      sha256(PACKAGE_BINARY)
    );
    format!("sh -c {}", shell_quote(&script))
  }

  /// The probe of the lines `uname <system> <machine>`, `agent <sha256> <path>` and `package <sha256> <path>`
  pub(crate) fn parse(text: &str) -> Self {
    let mut probe = Self::default();
    for line in text.lines() {
      let mut words = line.split_whitespace();
      match (words.next(), words.next(), words.next()) {
        (Some("uname"), system, machine) => {
          probe.os = system.and_then(|system| match system {
            "Darwin" => Some("macos"),
            "Linux" => Some("linux"),
            _ => None,
          });
          probe.arch = machine.and_then(|machine| match machine {
            "arm64" | "aarch64" => Some("aarch64"),
            "x86_64" | "amd64" => Some("x86_64"),
            _ => None,
          });
        }
        (Some("agent"), Some(sha256), _) => sha256.clone_into(&mut probe.agent),
        (Some("package"), Some(sha256), _) => sha256.clone_into(&mut probe.package),
        _ => {}
      }
    }
    probe
  }
}

impl Client<'_> {
  pub async fn setup(&self, request: &SetupRequest<'_>) -> Result<Prepared, Refusal> {
    let alias = request.alias;
    check_alias(alias)?;
    let identity = self.config.identity()?;
    let binary = std::fs::read(request.binary).map_err(|error| Refusal::new(Code::AgentFailed, format!("cannot read the binary {}: {error}", request.binary.display())))?;

    let probed = self.ssh(alias, &Probe::command(), Vec::new(), SSH_DEADLINE);
    if !probed.ok() {
      return Err(ssh_refusal(alias, "cannot read the SHA-256 of the binary", &probed));
    }
    let probe = Probe::parse(&probed.stdout_text());
    let staged = format!("{AGENT_PATH}.new");
    let from_package = match (probe.os, probe.arch) {
      (Some(os), Some(arch)) if !request.named && is_foreign(&binary, os, arch) => {
        if probe.package.is_empty() {
          return Err(Refusal::new(
            Code::AgentFailed,
            format!(
              "{alias} runs {os} {arch}, and {} is a binary of another platform; install Branch Deck on {alias} with its install.sh, whose package puts brd-host at {PACKAGE_BINARY}, or name a binary of {os} {arch} with --binary",
              request.binary.display()
            ),
          ));
        }
        true
      }
      _ => false,
    };
    let copied = if from_package {
      probe.agent != probe.package
    } else {
      probe.agent != sha256_hex(&binary)
    };
    if copied && from_package {
      (self.say)(&format!("brd-host: copying {alias}:{PACKAGE_BINARY} of its package to ~/{AGENT_PATH}"));
      let copy = self.ssh(
        alias,
        &format!("mkdir -p .local/bin && cp {PACKAGE_BINARY} {staged} && chmod 755 {staged} && mv -f {staged} {AGENT_PATH}"),
        Vec::new(),
        SSH_DEADLINE,
      );
      if !copy.ok() {
        return Err(ssh_refusal(alias, "cannot copy the binary of the package", &copy));
      }
    } else if copied {
      (self.say)(&format!("brd-host: copying brd-host ({}) to {alias}:~/{AGENT_PATH}", format_size(binary.len() as u64)));
      let copy = self.ssh(
        alias,
        &format!("mkdir -p .local/bin && cat > {staged} && chmod 755 {staged} && mv -f {staged} {AGENT_PATH}"),
        binary,
        COPY_DEADLINE,
      );
      if !copy.ok() {
        return Err(ssh_refusal(alias, "cannot copy the binary", &copy));
      }
    }

    let setup = self.ssh(
      alias,
      &format!(
        "{AGENT_PATH} setup --agent --client {} --name {} --port {}",
        identity.fingerprint(),
        shell_quote(request.name),
        request.port
      ),
      Vec::new(),
      SSH_DEADLINE,
    );
    if !setup.ok() {
      return Err(Refusal::new(
        Code::AgentFailed,
        format!(
          "`brd-host setup --agent` failed on {alias}: {}. A binary of another platform does not run there",
          setup.said()
        ),
      ));
    }
    let answered = setup_line(&setup.stdout_text(), &format!("on {alias}"))?;

    let hostname = self.ssh_hostname(alias);
    let addresses: Vec<SocketAddr> = resolve(&hostname, answered.port, self.timing.resolve).await.unwrap_or_default();
    let serve = format!("run `~/{AGENT_PATH} serve` on {alias}");
    let via = request.via.unwrap_or_else(|| self.config.read_host(alias).map_or_default(|file| file.via));
    let mut prepared = self.pin_agent(alias, request.repo, (hostname, addresses, via), answered, copied, &serve).await?;
    prepared.from_package = from_package;
    Ok(prepared)
  }

  /// Makes this machine its own host, without ssh: `agent` runs the agent setup in process for the fingerprint of this
  /// client, with the loopback address as the bind of the agent. The host file names that address only. So a run
  /// connects over the loopback, and its pack is empty: the repository of the host is a repository of this machine
  pub async fn setup_local(&self, request: &LocalSetupRequest<'_>, agent: &(dyn Fn(Fingerprint) -> Result<LocalAgent, Refusal> + Sync)) -> Result<Prepared, Refusal> {
    let alias = request.alias;
    check_alias(alias)?;
    let identity = self.config.identity()?;
    let local = agent(identity.fingerprint())?;
    let answered = setup_line(&local.line, "here")?;
    let address = SocketAddr::from((LOCAL_BIND, answered.port));
    let serve = format!("run `~/{AGENT_PATH} serve --bind {LOCAL_BIND} --port {}` here", answered.port);
    self
      .pin_agent(alias, request.repo, (LOCAL_BIND.to_string(), vec![address], Via::Tcp), answered, local.copied, &serve)
      .await
  }

  /// Step 4 of both setups: writes the host file of `alias` with the fingerprint of the agent and the way to it,
  /// `(hostname, addresses, via)`, then waits for the hello, which goes the way of `via`. `serve` says how to start an
  /// agent that no service manager starts
  async fn pin_agent(
    &self,
    alias: &str,
    repo: &str,
    (hostname, addresses, via): (String, Vec<SocketAddr>, Via),
    answered: AgentSetup,
    copied: bool,
    serve: &str,
  ) -> Result<Prepared, Refusal> {
    let file = HostFile {
      alias: alias.to_owned(),
      fingerprint: answered.fingerprint,
      port: answered.port,
      hostname,
      addresses,
      repo: repo.to_owned(),
      via,
    };
    self.config.write_host(&file)?;

    let agent = self.wait_for_hello(alias, &answered.launchd, serve).await?;
    let service = answered.service.unwrap_or_else(|| if answered.launchd == "none" { "none" } else { "launchd" }.to_owned());
    Ok(Prepared {
      copied,
      from_package: false,
      launchd: answered.launchd,
      service,
      warning: answered.warning,
      agent,
      host_file: self.config.host_path(alias),
    })
  }

  /// The hello of the agent that `brd-host setup --agent` started, which needs a moment to listen
  async fn wait_for_hello(&self, alias: &str, launchd: &str, serve: &str) -> Result<AgentInfo, Refusal> {
    let started = Instant::now();
    loop {
      let mut host = self.host(alias)?;
      match host.connect().await {
        Ok((channel, info)) => {
          channel.close().await;
          return Ok(info);
        }
        Err(refusal) if refusal.code == Code::Unreachable && started.elapsed() < self.timing.agent_start => sleep(HELLO_RETRY).await,
        Err(refusal) if launchd == "none" => {
          return Err(Refusal::new(
            refusal.code,
            format!("{}. `brd-host setup --agent` starts no agent on this platform: {serve}", refusal.message),
          ));
        }
        Err(refusal) => return Err(refusal),
      }
    }
  }

  /// The host name of an alias from `ssh -G`, which reads only the local configuration. Without it, the alias
  fn ssh_hostname(&self, alias: &str) -> String {
    let config = self.child(&Call::new("ssh", &["-G", alias], SSH_DEADLINE));
    config
      .stdout_text()
      .lines()
      .find_map(|line| line.strip_prefix("hostname ").map(|name| name.trim().to_owned()))
      .filter(|name| !name.is_empty() && config.ok())
      .unwrap_or_else(|| alias.to_owned())
  }

  fn ssh(&self, alias: &str, command: &str, input: Vec<u8>, deadline: Duration) -> Ran {
    let args: Vec<&str> = SSH_OPTIONS.iter().copied().chain([alias, command]).collect();
    self.child(&Call::new("ssh", &args, deadline).with_input(input))
  }

  /// Runs a local child, which Ctrl+C stops
  fn child(&self, call: &Call) -> Ran {
    self.processes.run(call, &|| self.interrupted())
  }
}

/// The last JSON line of the output of `brd-host setup --agent` that ran `place`
fn setup_line(text: &str, place: &str) -> Result<AgentSetup, Refusal> {
  text
    .lines()
    .rev()
    .find(|line| line.trim_start().starts_with('{'))
    .and_then(|line| serde_json::from_str(line).ok())
    .ok_or_else(|| Refusal::new(Code::AgentFailed, format!("`brd-host setup --agent` {place} printed no setup line: {}", text.trim())))
}

fn ssh_refusal(alias: &str, what: &str, ran: &Ran) -> Refusal {
  Refusal::new(
    Code::SshFailed,
    format!("{what} on {alias} over ssh: {}. Check that `ssh {alias} true` answers in batch mode", ran.said()),
  )
}

/// The SHA-256 of `bytes` as 64 lower-case hex digits
pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
  let mut digest = Sha256::default();
  digest.update(bytes);
  digest.hex()
}

#[cfg(test)]
#[path = "setup_test.rs"]
mod setup_test;
