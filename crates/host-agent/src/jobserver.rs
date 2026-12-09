//! The jobserver of the machine (openspec/specs/cli/host/spec.md, "serve: The jobserver of the machine"; docs/design/
//! host-runs.md, "The jobserver of the machine"): one pool of job tokens that every cargo and every make of the machine
//! whose environment names it draws from, in place of a cap of jobs per checkout, which multiplies with the count of
//! leases. `serve` owns it while `branchdeck.hostJobserver` of the global git config names a count of tokens (at most
//! [`MAX_TOKENS`]):
//!
//! - a generation is a FIFO of its own, `~/.cache/brd-host/jobserver.<pid>.<n>`, which `serve` opens for reading and
//!   writing and keeps open while it is the current one, so the tokens in its buffer stay while no client has it open;
//!   `serve` writes its tokens into it once, one byte each, as GNU make's FIFO jobserver does;
//! - `~/.cache/brd-host/jobserver` is a link to the current generation, renamed into place once its tokens are in, so a
//!   client never opens a generation without them. A client names the link in
//!   `CARGO_MAKEFLAGS=--jobserver-auth=fifo:<path>` (`MAKEFLAGS` for make, [`makeflags`]). A cargo keeps the generation
//!   it opened for its whole build; a rustc or a nested cargo opens the path again and gets the current one;
//! - a client killed by a signal (Ctrl+C, a cancel) never gives back the tokens it held, and the pool would stay short
//!   while `serve` lives. So `serve` asks its generation once a minute ([`Jobserver::watch`]): while fewer tokens are in
//!   it than it gave out, and the whole host was busy with fewer cores over the last 30 s than the tokens out
//!   (`host_window`), the tokens out cannot all be held by jobs that run. After [`REFILL_CHECKS`] such checks in a row it
//!   makes a new generation with all its tokens and points the link at it. A build that holds the old one gives its
//!   tokens back there: each generation that a build still holds keeps up to N tokens, so the live total is N times
//!   those generations, and a new one is made only while the host is idle below the tokens out (a holder that waits
//!   without CPU, a download of a build script, a full pipe, a stopped process, makes one too). No count drifts, as no
//!   generation ever gets a token that it did not give out. The path of an old FIFO goes at once; its pipe lives while a
//!   build holds it;
//! - a restart of `serve` (an upgrade) makes a new generation the same way. A cargo that opens the link between the exit
//!   of the old `serve` and the rename of the new link gets a generation nobody keeps, and builds on its implicit token;
//! - without `serve` (a crash) the link names a FIFO that no process keeps open: a client that opens it finds no token
//!   and builds with its one implicit token, one job at a time, and never waits for a token that never comes. The next
//!   `serve` makes a new generation. A client whose link is gone builds with its own jobs, after one warning of cargo;
//! - without the key, or when the start fails, the link goes with the FIFO it named, so no client names a dead pool.
//!
//! The tokens bound the jobs of cargo, rustc and make, not the threads of a test runner: nextest has no jobserver
//! (`brd-host here` takes the heavy turn for one). A login profile that exports `CARGO_MAKEFLAGS` puts the supervised
//! heavy runs in the same pool as the agents' shells, so the cores their turn reserved are capped by it.

use crate::sys::make_fifo;
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::unix::fs::{FileTypeExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use sync_utils::cores::Cores;
use sync_utils::fs_retry;

/// The name of the link to the generation of the running `serve` in the cache of the agent
pub(crate) const LINK: &str = "jobserver";

/// The byte of one token, as GNU make writes them
const TOKEN: u8 = b'+';

/// The most tokens that `branchdeck.hostJobserver` names: a larger count is this many
pub(crate) const MAX_TOKENS: u32 = 4096;

/// The checks in a row that find tokens lost before `serve` makes a new generation ([`Jobserver::watch`])
pub(crate) const REFILL_CHECKS: u32 = 3;

/// The jobserver of one `serve`: the generation that it keeps open
#[derive(Debug)]
pub(crate) struct Jobserver {
  /// The FIFO, open for reading and writing: while it stays open the tokens in its buffer stay
  fifo: File,
  dir: PathBuf,
  pid: u32,
  /// The number of the current generation of this `serve`
  generation: u32,
  /// The checks in a row that found tokens lost ([`Jobserver::watch`])
  short: u32,
  /// The link that the clients name
  pub(crate) link: PathBuf,
  pub(crate) tokens: u32,
}

/// The count of tokens of `branchdeck.hostJobserver` as written: a number above 0, at most [`MAX_TOKENS`], else none
pub(crate) fn tokens_of(setting: Option<&str>) -> Option<u32> {
  setting
    .and_then(|tokens| tokens.trim().parse::<u32>().ok())
    .filter(|tokens| *tokens > 0)
    .map(|tokens| tokens.min(MAX_TOKENS))
}

/// Makes the first generation of the `serve` of the process `pid` in the cache directory `dir` with `tokens` tokens,
/// points the link ([`LINK`]) at it, and removes the FIFO of the generation that the link named before. `None` tokens:
/// no jobserver. A count past what the buffer of the FIFO takes without a reader (16 KiB on macOS, 64 KiB on Linux)
/// refuses rather than block `serve`. Without a jobserver, and on every failure, the link and the FIFO it named go, so
/// no client names a pool that nobody keeps
pub(crate) fn start(dir: &Path, pid: u32, tokens: Option<u32>) -> io::Result<Option<Jobserver>> {
  let link = dir.join(LINK);
  let before = std::fs::read_link(&link).ok().map(|target| dir.join(target));
  let Some(tokens) = tokens else {
    unlink(&link, before.as_deref());
    return Ok(None);
  };
  match generation(dir, pid, 0, tokens) {
    Ok(fifo) => {
      let path = dir.join(generation_name(pid, 0));
      if before.as_deref() != Some(path.as_path()) {
        remove_generation(before.as_deref());
      }
      Ok(Some(Jobserver {
        fifo,
        dir: dir.to_path_buf(),
        pid,
        generation: 0,
        short: 0,
        link,
        tokens,
      }))
    }
    Err(error) => {
      unlink(&link, before.as_deref());
      Err(error)
    }
  }
}

/// Removes the link `link` and the FIFO `before` that it named
fn unlink(link: &Path, before: Option<&Path>) {
  if std::fs::symlink_metadata(link).is_ok() {
    let _ = fs_retry::remove_file(link);
  }
  remove_generation(before);
}

/// The name of the generation `n` of the `serve` of the process `pid`
fn generation_name(pid: u32, n: u32) -> String {
  format!("{LINK}.{pid}.{n}")
}

/// Makes the generation `n` of the `serve` of `pid` in `dir` with `tokens` tokens and renames the link onto it once
/// they are in: its FIFO, open for reading and writing. A failure leaves no FIFO of it and the link as it was
fn generation(dir: &Path, pid: u32, n: u32, tokens: u32) -> io::Result<File> {
  let name = generation_name(pid, n);
  let path = dir.join(&name);
  remove_generation(Some(&path));
  make_fifo(&path)?;
  let made = fill(&path, tokens).and_then(|fifo| {
    let staged = dir.join(format!("{name}.link"));
    if std::fs::symlink_metadata(&staged).is_ok() {
      fs_retry::remove_file(&staged)?;
    }
    std::os::unix::fs::symlink(&name, &staged)?;
    fs_retry::rename(&staged, dir.join(LINK))?;
    Ok(fifo)
  });
  if made.is_err() {
    remove_generation(Some(&path));
  }
  made
}

/// The FIFO at `path` opened for reading and writing, with `tokens` tokens written into it
fn fill(path: &Path, tokens: u32) -> io::Result<File> {
  // read and write: an open for writing alone waits for a reader; nonblocking, so a full buffer refuses
  let mut fifo = std::fs::OpenOptions::new().read(true).write(true).custom_flags(libc::O_NONBLOCK).open(path)?;
  let bytes = vec![TOKEN; usize::try_from(tokens).unwrap_or(usize::MAX)];
  let written = match fifo.write(&bytes) {
    Ok(written) => written,
    Err(error) if error.kind() == io::ErrorKind::WouldBlock => 0,
    Err(error) => return Err(error),
  };
  if written < bytes.len() {
    return Err(io::Error::other(format!(
      "the FIFO of the jobserver took {written} of {tokens} tokens: name fewer in branchdeck.hostJobserver"
    )));
  }
  Ok(fifo)
}

impl Jobserver {
  /// The tokens in the current generation now: read without blocking and written back at once
  fn level(&mut self) -> io::Result<u32> {
    let mut buffer = vec![0u8; usize::try_from(self.tokens).unwrap_or(usize::MAX)];
    let mut taken = 0;
    while taken < buffer.len() {
      match self.fifo.read(&mut buffer[taken..]) {
        Ok(0) => break,
        Ok(read) => taken += read,
        Err(error) if error.kind() == io::ErrorKind::WouldBlock => break,
        Err(error) => return Err(error),
      }
    }
    self.fifo.write_all(&buffer[..taken])?;
    Ok(u32::try_from(taken).unwrap_or(u32::MAX))
  }

  /// One check of the minute: with fewer tokens in the generation than it gave out while the whole host was busy with
  /// fewer cores than the tokens out over its last 30 s (`busy`, `host_window`), the tokens out cannot all be held by
  /// jobs that run. After [`REFILL_CHECKS`] such checks in a row, a new generation with all the tokens takes the link,
  /// and the line of the log says so. A check without a sample of the host, or with every token in, starts the count
  /// again; a new generation that cannot be made keeps the current one
  pub(crate) fn watch(&mut self, busy: Option<Cores>) -> io::Result<Option<String>> {
    let level = self.level()?;
    let out = self.tokens.saturating_sub(level);
    if out == 0 || busy.is_none_or(|busy| busy >= Cores::whole(out)) {
      self.short = 0;
      return Ok(None);
    }
    self.short += 1;
    if self.short < REFILL_CHECKS {
      return Ok(None);
    }
    self.short = 0;
    let n = self.generation + 1;
    let fifo = generation(&self.dir, self.pid, n, self.tokens)?;
    remove_generation(Some(&self.dir.join(generation_name(self.pid, self.generation))));
    (self.fifo, self.generation) = (fifo, n);
    Ok(Some(format!(
      "the jobserver of the machine had {out} of its {} tokens out over {REFILL_CHECKS} minutes while the host was busy with fewer cores: a new generation holds them all",
      self.tokens
    )))
  }
}

/// Removes the FIFO of a generation: its pipe lives while a build holds it open, so only its path goes. Anything but a
/// FIFO stays
fn remove_generation(path: Option<&Path>) {
  if let Some(path) = path
    && std::fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_fifo())
  {
    let _ = fs_retry::remove_file(path);
  }
}

/// The value of `CARGO_MAKEFLAGS` and `MAKEFLAGS` that names the jobserver of the link `link`
pub(crate) fn makeflags(link: &Path) -> String {
  format!("--jobserver-auth=fifo:{}", link.display())
}

#[cfg(test)]
#[path = "jobserver_test.rs"]
mod jobserver_test;
