//! git's fsmonitor daemon of a test worktree, which the code under test starts and the test stops

use crate::git_test_utils::git_command;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The daemon of a worktree, stopped when this drops, also at the end of a test that fails and after its worktree is
/// gone: on Linux the daemon of a linked worktree outlives a rename, a delete and a `worktree prune` of the worktree. On
/// unix the guard keeps a hard link of the daemon's socket (`fsmonitor--daemon.ipc` in the git dir), which reaches the
/// daemon after its worktree and its admin directory went
pub struct FsmonitorDaemon {
  worktree: PathBuf,
  #[cfg(unix)]
  link: Option<(tempfile::TempDir, PathBuf)>,
}

impl FsmonitorDaemon {
  /// Wait until the daemon of the worktree at `path` watches it (`fsmonitor--daemon status`): a start with
  /// `--start-timeout=0` returns before. Past a minute, which no run reaches, the test fails. Made right after the code
  /// under test started the daemon, before any assert, so a failed one stops it too
  ///
  /// # Panics
  /// When the daemon does not watch within a minute
  #[must_use]
  pub fn watching(path: &Path) -> Self {
    let deadline = Instant::now() + Duration::from_mins(1);
    while !watches_at(path) {
      assert!(Instant::now() < deadline, "the fsmonitor daemon did not watch {} for a minute", path.display());
      std::thread::sleep(Duration::from_millis(10));
    }
    Self {
      worktree: path.to_path_buf(),
      #[cfg(unix)]
      link: socket_link(path),
    }
  }

  /// Whether the daemon watches the worktree now
  pub fn watches(&self) -> bool {
    watches_at(&self.worktree)
  }

  /// Whether the daemon still takes a connection on its socket, also after its worktree is gone. Without the link of
  /// the socket (not unix) it is `watches`
  pub fn listens(&self) -> bool {
    #[cfg(unix)]
    if let Some((_, link)) = &self.link {
      return std::os::unix::net::UnixStream::connect(link).is_ok();
    }
    self.watches()
  }
}

#[cfg(unix)]
impl FsmonitorDaemon {
  /// Make the daemon drop its tokens and give a new one, as it does by itself when it lost events: it runs on, on the
  /// same socket, and answers each token of before with every file. The `flush` command of the daemon, which only the
  /// tests of git send
  ///
  /// # Panics
  /// When the daemon does not answer
  pub fn resync(&self) {
    let (_, link) = self.link.as_ref().expect("a link of the daemon's socket");
    let answer = ask(link, b"0009flush0000").expect("the daemon takes the flush");
    assert!(answer > 0, "the daemon answers the flush with its new token");
  }
}

/// Whether a daemon watches the worktree at `path` (`fsmonitor--daemon status`)
fn watches_at(path: &Path) -> bool {
  git_command()
    .args(["fsmonitor--daemon", "status"])
    .current_dir(path)
    .output()
    .is_ok_and(|output| output.status.success())
}

/// A hard link of the socket of the daemon of the worktree at `path`, in a directory of its own
#[cfg(unix)]
fn socket_link(path: &Path) -> Option<(tempfile::TempDir, PathBuf)> {
  let output = git_command().args(["rev-parse", "--absolute-git-dir"]).current_dir(path).output().ok()?;
  let git_dir = PathBuf::from(String::from_utf8(output.stdout).ok()?.trim());
  let dir = tempfile::tempdir().ok()?;
  let link = dir.path().join("fsmonitor--daemon.ipc");
  std::fs::hard_link(git_dir.join("fsmonitor--daemon.ipc"), &link).ok()?;
  Some((dir, link))
}

/// Send `command`, one pkt-line and a flush, to the daemon on the socket at `link` and wait for its answer: the bytes
/// of its first read
#[cfg(unix)]
fn ask(link: &Path, command: &[u8]) -> std::io::Result<usize> {
  use std::io::{Read, Write};
  let mut stream = std::os::unix::net::UnixStream::connect(link)?;
  stream.set_read_timeout(Some(Duration::from_secs(10)))?;
  stream.write_all(command)?;
  stream.read(&mut [0u8; 256])
}

/// Send `quit` to the daemon on the socket at `link`, as `fsmonitor--daemon stop` does, and wait for its empty answer,
/// after which it stops listening
#[cfg(unix)]
fn quit(link: &Path) {
  let _ = ask(link, b"0008quit0000");
}

impl Drop for FsmonitorDaemon {
  fn drop(&mut self) {
    if self.worktree.is_dir() {
      let _ = git_command().args(["fsmonitor--daemon", "stop"]).current_dir(&self.worktree).output();
    }
    #[cfg(unix)]
    if let Some((_, link)) = &self.link {
      quit(link);
    }
  }
}
