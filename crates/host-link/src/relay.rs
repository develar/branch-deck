//! The relay of a connection through `/usr/bin/nc` on macOS (openspec/specs/cli/host/spec.md, "The link").
//!
//! macOS refuses a connection to the local network with `EHOSTUNREACH` when the responsible process of the client has
//! no Local Network permission. An app without a team ID, such as a local build of the IDE, gets no permission even
//! when its switch is on. A process that is responsible for itself, such as a `launchd` job, gets none either, unless it
//! is a binary of the system. So the client starts the system `nc` responsible for itself (see the `disclaim` module),
//! connects it to the agent, and talks TLS over its stdin and stdout, which the client reads and writes as one tokio
//! stream. TLS and the pinned certificates stay end to end: `nc` carries only the encrypted bytes.
//!
//! The process remembers each address whose direct connect got the refusal, so each later connect to it goes through
//! the relay at once. A run opens several connections, and each of them would fail a direct connect first.
//!
//! The same stream carries the link to a host whose host file says `"via": "ssh"` ([`ssh`]): `ssh -W` forwards its
//! stdin and stdout to the port of the agent on the host, so a network that resets TLS on that port sees only ssh.

use crate::channel::LinkError;
use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::io;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::Path;
use std::pin::Pin;
use std::process::Stdio;
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{Context, Poll};
use std::time::Duration;
use sync_utils::child_process::{find_executable, windowless_command};
use tokio::io::{AsyncBufReadExt as _, AsyncRead, AsyncWrite, BufReader, Lines, ReadBuf};
use tokio::process::{Child, ChildStderr, ChildStdin, ChildStdout};
use tokio::task::JoinHandle;
use tokio::time::timeout;
use tracing::Instrument as _;

/// The system `nc`.
pub(crate) const NC: &str = "/usr/bin/nc";

/// The addresses of this process whose direct connect got the refusal of the Local Network permission.
static RELAYED: Mutex<BTreeSet<IpAddr>> = Mutex::new(BTreeSet::new());

/// Remembers that a direct connect to `ip` got the refusal of the Local Network permission.
pub(crate) fn remember(ip: IpAddr) {
  RELAYED.lock().unwrap_or_else(PoisonError::into_inner).insert(ip);
}

/// Whether a direct connect to `ip` got the refusal of the Local Network permission in this process.
pub(crate) fn is_remembered(ip: IpAddr) -> bool {
  RELAYED.lock().unwrap_or_else(PoisonError::into_inner).contains(&ip)
}

/// Whether a failed connect is the refusal of the Local Network permission, which the relay can pass.
pub(crate) fn is_local_network_refusal(error: &io::Error) -> bool {
  cfg!(target_os = "macos") && error.kind() == io::ErrorKind::HostUnreachable && Path::new(NC).exists()
}

/// Why macOS Local Network privacy can be the cause of `error` on a connect to `address`, or `None`. It can be when the
/// connect failed with `EHOSTUNREACH` on an address of the local network, and the relay cannot pass the refusal.
pub fn local_network_cause(error: &LinkError, address: SocketAddr) -> Option<String> {
  match error {
    LinkError::Unreachable(error) if cfg!(target_os = "macos") => cause(error.kind(), address.ip(), unavailable()),
    _ => None,
  }
}

fn cause(kind: io::ErrorKind, ip: IpAddr, unavailable: Option<String>) -> Option<String> {
  if kind != io::ErrorKind::HostUnreachable || !is_local(ip) {
    return None;
  }
  unavailable.map(|reason| {
        format!(
            "macOS Local Network privacy can refuse {ip}, because {reason}. Then the app that started this process needs the Local Network permission (System Settings, Privacy & Security, Local Network)"
        )
    })
}

/// Why the relay cannot pass a refusal of the Local Network permission, or `None` when it can.
fn unavailable() -> Option<String> {
  if !Path::new(NC).exists() {
    return Some(format!("there is no {NC}"));
  }
  #[cfg(target_os = "macos")]
  let disclaim = crate::disclaim::unavailable();
  #[cfg(not(target_os = "macos"))]
  let disclaim = None::<String>;
  disclaim.map(|reason| format!("{NC} cannot be responsible for itself: {reason}"))
}

/// Whether `ip` is an address of the local network: a private or a link-local one.
const fn is_local(ip: IpAddr) -> bool {
  match ip {
    IpAddr::V4(v4) => v4.is_private() || v4.is_link_local(),
    IpAddr::V6(v6) => v6.is_unique_local() || v6.is_unicast_link_local(),
  }
}

/// The pipes of `nc` connected to `address`, as one stream: its stdout is what the agent sends, its stdin what it gets.
/// Answers when `nc` has connected, or the error that `nc` gave. `deadline` bounds the connect of `nc`. The drop of the
/// stream ends `nc`
pub(crate) async fn connect(address: SocketAddr, deadline: Duration) -> io::Result<Relay> {
  connect_with(NC, address, deadline).await
}

pub(crate) async fn connect_with(nc: &str, address: SocketAddr, deadline: Duration) -> io::Result<Relay> {
  let host = match address {
    SocketAddr::V6(v6) if v6.scope_id() != 0 => format!("{}%{}", v6.ip(), v6.scope_id()),
    _ => address.ip().to_string(),
  };
  let seconds = deadline.as_secs().max(1).to_string();
  let mut command = windowless_command(nc).into_command();
  command.args(["-v", "-G", &seconds, &host, &address.port().to_string()]);
  // Without the disclaim, `nc` keeps the responsible process of the client, and `local_network_cause` names why.
  let (relay, stderr) = Relay::start(command)?;
  // `nc -G` ends its own connect at the deadline; one more second lets it say so.
  let mut lines = BufReader::new(stderr).lines();
  let said = timeout(deadline + Duration::from_secs(1), connect_line(&mut lines))
    .await
    .unwrap_or_else(|_| Err(io::Error::new(io::ErrorKind::TimedOut, "nc did not connect in time")));
  said?;
  // the rest of the stderr is read and dropped, so `nc` never blocks on a full pipe
  tokio::spawn(async move { while let Ok(Some(_)) = lines.next_line().await {} }.in_current_span());
  Ok(relay)
}

/// The most lines of the stderr of ssh that [`Stderr`] keeps
const SAID_LINES: usize = 8;

/// The link through ssh to the agent on `port` of the host of the ssh alias `alias`: `<program> <options> -W
/// 127.0.0.1:<port> <alias>`, whose stdin and stdout ssh forwards to that port on the host. A `program` without a path
/// is the first one of that name on `PATH`. The stream is ready at once: ssh says nothing when it has connected, so the
/// handshake over the stream is what shows that it did, and a failed handshake reads what ssh said ([`Stderr`]). The drop
/// of the stream ends ssh
pub fn ssh(program: &OsStr, options: &[&str], alias: &str, port: u16) -> io::Result<(Relay, Stderr)> {
  let found = program
    .to_str()
    .filter(|name| !name.contains('/'))
    .and_then(|name| find_executable(name, &std::env::var_os("PATH").unwrap_or_default()));
  let mut command = windowless_command(found.as_deref().map_or(program, Path::as_os_str)).into_command();
  let target = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
  command.args(options).args(["-W", &target.to_string(), alias]);
  let (relay, stderr) = Relay::start(command)?;
  let lines = Arc::new(Mutex::new(Vec::new()));
  let kept = Arc::clone(&lines);
  // the stderr is read to its end, so ssh never blocks on a full pipe
  let ended = tokio::spawn(
    async move {
      let mut stderr = BufReader::new(stderr).lines();
      while let Ok(Some(line)) = stderr.next_line().await {
        let mut kept = kept.lock().unwrap_or_else(PoisonError::into_inner);
        if kept.len() < SAID_LINES && !line.trim().is_empty() {
          kept.push(line.trim().to_owned());
        }
      }
    }
    .in_current_span(),
  );
  Ok((relay, Stderr { lines, ended }))
}

/// The stderr of ssh of a [`ssh`] link: its first lines, read while ssh runs
#[derive(Debug)]
pub struct Stderr {
  lines: Arc<Mutex<Vec<String>>>,
  /// The read of the stderr, which ends with ssh
  ended: JoinHandle<()>,
}

impl Stderr {
  /// The lines of ssh, joined by `; `, once its stderr ended or `wait` passed. The drop of the stream ends ssh, so after
  /// a failed handshake the stderr ends at once
  pub async fn text(mut self, wait: Duration) -> String {
    let _ = timeout(wait, &mut self.ended).await;
    self.lines.lock().unwrap_or_else(PoisonError::into_inner).join("; ")
  }
}

/// Reads the stderr of `nc -v` up to its connect line
async fn connect_line(lines: &mut Lines<BufReader<ChildStderr>>) -> io::Result<()> {
  let mut first = String::new();
  loop {
    match lines.next_line().await? {
      Some(line) if line.contains("succeeded") => return Ok(()),
      Some(line) => {
        if first.is_empty() {
          first = line;
        }
      }
      None => {
        return Err(io::Error::new(io::ErrorKind::HostUnreachable, format!("nc: {}", first.trim().trim_start_matches("nc: "))));
      }
    }
  }
}

/// The connection through a child, `nc` or `ssh -W`: the bytes from the agent come on its stdout, the bytes to it go on
/// its stdin. The drop kills the child, which ends its connection
#[derive(Debug)]
pub struct Relay {
  stdin: ChildStdin,
  stdout: ChildStdout,
  _child: Child,
}

impl Relay {
  /// Starts `command` with its three pipes, and answers its stdin and stdout as the stream and its stderr, which the
  /// caller reads to its end. On macOS a binary of the system, `/usr/bin/nc` or `/usr/bin/ssh`, is responsible for
  /// itself
  fn start(mut command: std::process::Command) -> io::Result<(Self, ChildStderr)> {
    let program = command.get_program().to_string_lossy().into_owned();
    command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    // A binary of the system that is responsible for itself gets the Local Network permission. Another one, such as
    // the ssh of Homebrew, gets none then, so it keeps the responsible process of the client, as it does without the
    // disclaim.
    #[cfg(target_os = "macos")]
    if Path::new(&program).starts_with("/usr/bin") {
      let _ = crate::disclaim::disclaim(&mut command);
    }
    let mut command = tokio::process::Command::from(command);
    command.kill_on_drop(true);
    let mut child = command.spawn().map_err(|error| io::Error::new(error.kind(), format!("cannot start {program}: {error}")))?;
    let (Some(stdin), Some(stdout), Some(stderr)) = (child.stdin.take(), child.stdout.take(), child.stderr.take()) else {
      return Err(io::Error::other(format!("{program} has no pipes")));
    };
    Ok((Self { stdin, stdout, _child: child }, stderr))
  }
}

impl AsyncRead for Relay {
  fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
    Pin::new(&mut self.stdout).poll_read(cx, buf)
  }
}

impl AsyncWrite for Relay {
  fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<io::Result<usize>> {
    Pin::new(&mut self.stdin).poll_write(cx, buf)
  }

  fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
    Pin::new(&mut self.stdin).poll_flush(cx)
  }

  /// Closes the stdin of `nc`, which ends the half of the connection to the agent
  fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
    Pin::new(&mut self.stdin).poll_shutdown(cx)
  }
}

#[cfg(test)]
#[path = "relay_test.rs"]
mod relay_test;
