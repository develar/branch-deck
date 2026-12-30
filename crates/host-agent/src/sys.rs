//! The calls of the system that std has no safe form of, each in a safe function: flock, the process groups and the
//! sessions of the children, a FIFO, the signals of the supervisor, the load, the user database, and the
//! kqueue of a watch on macOS (the niceness of a child is `sync_utils::child_process::set_niceness`). No other module
//! has an unsafe block.

use std::ffi::{CStr, OsStr};
use std::fs::File;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, RawFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};

/// Takes a flock of `file` when no other open file holds one that conflicts: an exclusive one, or a shared one with
/// `shared`. Answers whether it took the lock. Two shared takers never refuse each other
pub(crate) fn try_flock(file: &File, shared: bool) -> io::Result<bool> {
  let kind = if shared { libc::LOCK_SH } else { libc::LOCK_EX };
  // SAFETY: the descriptor belongs to `file`, which lives for the call.
  if unsafe { libc::flock(file.as_raw_fd(), kind | libc::LOCK_NB) } == 0 {
    return Ok(true);
  }
  let error = io::Error::last_os_error();
  if error.kind() == io::ErrorKind::WouldBlock { Ok(false) } else { Err(error) }
}

/// Hands the content of `file` to its disk with fsync(2). On macOS that is no flush of the cache of the disk, which
/// `File::sync_all` adds and which takes milliseconds: one `sync_all` after the last of many files covers them all
pub(crate) fn hand_to_disk(file: &File) -> io::Result<()> {
  // SAFETY: the descriptor belongs to `file`, which lives for the call.
  if unsafe { libc::fsync(file.as_raw_fd()) } == 0 {
    Ok(())
  } else {
    Err(io::Error::last_os_error())
  }
}

/// The file of an inherited descriptor, which a child of this process must not inherit in turn
pub(crate) fn adopt_descriptor(descriptor: RawFd) -> io::Result<File> {
  // SAFETY: fcntl takes plain integers; a bad descriptor answers an error.
  if unsafe { libc::fcntl(descriptor, libc::F_SETFD, libc::FD_CLOEXEC) } == -1 {
    return Err(io::Error::last_os_error());
  }
  // SAFETY: the parent passes an open descriptor of the lock file, and nothing else in this process owns it.
  Ok(unsafe { File::from_raw_fd(descriptor) })
}

/// Makes the child of `command` start in a session of its own, so it outlives this process and each signal to its
/// process group. The child keeps the descriptor `keep` across the exec
pub(crate) fn detach(command: &mut Command, keep: Option<RawFd>) {
  let prepare = move || {
    // SAFETY: setsid takes no arguments and is async-signal-safe.
    if unsafe { libc::setsid() } == -1 {
      return Err(io::Error::last_os_error());
    }
    if let Some(descriptor) = keep {
      // SAFETY: fcntl takes plain integers and is async-signal-safe; the cleared flag keeps the descriptor open across
      // the exec.
      if unsafe { libc::fcntl(descriptor, libc::F_SETFD, 0) } == -1 {
        return Err(io::Error::last_os_error());
      }
    }
    Ok(())
  };
  // SAFETY: the closure runs in the child between fork and exec, and calls only setsid and fcntl.
  unsafe {
    command.pre_exec(prepare);
  }
}

/// Sends `signal` to each process of the group `group`
pub(crate) fn signal_group(group: u32, signal: libc::c_int) {
  let Ok(group) = libc::pid_t::try_from(group) else {
    return;
  };
  // SAFETY: killpg takes plain integers and touches no memory of this process.
  unsafe {
    libc::killpg(group, signal);
  }
}

/// Whether a process of the group `group` lives
pub(crate) fn group_alive(group: u32) -> bool {
  let Ok(group) = libc::pid_t::try_from(group) else {
    return false;
  };
  // SAFETY: the signal 0 only checks that the group exists.
  let result = unsafe { libc::killpg(group, 0) };
  result == 0 || io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

/// Whether a process of `pid` lives
pub(crate) fn process_alive(pid: u32) -> bool {
  let Ok(pid) = libc::pid_t::try_from(pid) else {
    return false;
  };
  // SAFETY: kill with the signal 0 sends nothing, takes plain integers, and touches no memory of this process.
  unsafe { libc::kill(pid, 0) == 0 }
}

/// Set by SIGINT, SIGTERM and SIGHUP once [`catch_stop_signals`] ran
static SIGNALLED: AtomicBool = AtomicBool::new(false);

extern "C" fn on_signal(_signal: libc::c_int) {
  SIGNALLED.store(true, Ordering::SeqCst);
}

/// Turns SIGINT, SIGTERM and SIGHUP into [`stop_signalled`]: the supervisor ends its run on them
pub(crate) fn catch_stop_signals() {
  for signal in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP] {
    // SAFETY: the handler only stores to an atomic, which is async-signal-safe.
    unsafe {
      libc::signal(signal, on_signal as *const () as libc::sighandler_t);
    }
  }
}

/// Whether a stop signal came since [`catch_stop_signals`]
pub(crate) fn stop_signalled() -> bool {
  SIGNALLED.load(Ordering::SeqCst)
}

/// The load average of the last minute, or `None` when the system does not tell
pub(crate) fn load() -> Option<f64> {
  let mut loads = [0f64; 3];
  // SAFETY: getloadavg writes at most the given count into the array, which lives for the call.
  let count = unsafe { libc::getloadavg(loads.as_mut_ptr(), 3) };
  (count >= 1).then_some(loads[0])
}

/// Lets the child of `command` enter the group of processes (cgroup v2) of the file `procs` before its program starts, so
/// nothing of the child ever runs outside it
pub(crate) fn enter_group(command: &mut Command, procs: &Path) -> io::Result<()> {
  let procs = std::ffi::CString::new(procs.as_os_str().as_bytes()).map_err(io::Error::other)?;
  let enter = move || {
    // SAFETY: open, write and close are async-signal-safe, and the path and the byte live for the calls.
    unsafe {
      let file = libc::open(procs.as_ptr(), libc::O_WRONLY | libc::O_CLOEXEC);
      if file == -1 {
        return Err(io::Error::last_os_error());
      }
      let written = libc::write(file, c"0".as_ptr().cast(), 1);
      let result = if written == 1 { Ok(()) } else { Err(io::Error::last_os_error()) };
      libc::close(file);
      result
    }
  };
  // SAFETY: `enter` only calls async-signal-safe functions between the fork and the exec.
  unsafe {
    command.pre_exec(enter);
  }
  Ok(())
}

/// The memory of this host in MiB: what a new process can get, and all of it. `None` where the system does not tell the
/// first (macOS)
pub(crate) fn memory_mib() -> Option<(u64, u64)> {
  let text = std::fs::read_to_string("/proc/meminfo").ok()?;
  Some((parse_proc_meminfo_mib(&text, "MemAvailable:")?, parse_proc_meminfo_mib(&text, "MemTotal:")?))
}

/// Total physical memory of this host in MiB, or `None` when the platform does not report it
#[cfg(target_os = "macos")]
pub(crate) fn total_memory_mib() -> Option<u64> {
  let mut bytes: u64 = 0;
  let mut size = size_of::<u64>();
  // SAFETY: `hw.memsize` is a static NUL-terminated C string; `bytes` is a valid u64 buffer and `size` holds its byte length.
  let result = unsafe { libc::sysctlbyname(c"hw.memsize".as_ptr(), (&raw mut bytes).cast::<libc::c_void>(), &raw mut size, std::ptr::null_mut(), 0) };
  (result == 0 && size == size_of::<u64>() && bytes > 0).then_some(bytes / (1024 * 1024))
}

/// Total physical memory of this host in MiB from `/proc/meminfo`, or `None` when unreadable
#[cfg(target_os = "linux")]
pub(crate) fn total_memory_mib() -> Option<u64> {
  let text = std::fs::read_to_string("/proc/meminfo").ok()?;
  parse_proc_meminfo_mib(&text, "MemTotal:")
}

/// Total physical memory of this host in MiB: unsupported on this platform
#[cfg(not(any(target_os = "macos", target_os = "linux")))]
pub(crate) const fn total_memory_mib() -> Option<u64> {
  None
}

/// Parses the line `key` of Linux `/proc/meminfo`, such as `MemTotal: <N> kB`, into MiB
pub(crate) fn parse_proc_meminfo_mib(text: &str, key: &str) -> Option<u64> {
  let line = text.lines().find(|line| line.starts_with(key))?;
  let kib: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
  (kib > 0).then_some(kib / 1024)
}

/// Makes a FIFO at `path` that only its user reads and writes
pub(crate) fn make_fifo(path: &Path) -> io::Result<()> {
  let path = std::ffi::CString::new(path.as_os_str().as_encoded_bytes()).map_err(io::Error::other)?;
  // SAFETY: a NUL-terminated path that lives for the call.
  if unsafe { libc::mkfifo(path.as_ptr(), 0o600) } == 0 {
    Ok(())
  } else {
    Err(io::Error::last_os_error())
  }
}

/// The user id of this process
pub(crate) fn uid() -> u32 {
  // SAFETY: getuid has no preconditions and cannot fail.
  unsafe { libc::getuid() }
}

/// The shell of the user of this process in the user database
pub(crate) fn database_shell() -> Option<PathBuf> {
  let mut buffer = vec![0u8; 16 * 1024];
  // SAFETY: an all-zero passwd is a valid value of a plain C struct; getpwuid_r fills it.
  let mut entry: libc::passwd = unsafe { std::mem::zeroed() };
  let mut found: *mut libc::passwd = std::ptr::null_mut();
  // SAFETY: the entry and the buffer outlive the call, and the length of the buffer is passed.
  let result = unsafe { libc::getpwuid_r(uid(), &raw mut entry, buffer.as_mut_ptr().cast(), buffer.len(), &raw mut found) };
  if result != 0 || found.is_null() || entry.pw_shell.is_null() {
    return None;
  }
  // SAFETY: getpwuid_r points pw_shell at a NUL-terminated string in `buffer`, which lives here.
  let shell = unsafe { CStr::from_ptr(entry.pw_shell) };
  let shell = OsStr::from_bytes(shell.to_bytes());
  (!shell.is_empty()).then(|| PathBuf::from(shell))
}

/// No kqueue outside macOS: each open fails, so each watch polls
#[cfg(not(target_os = "macos"))]
pub(crate) mod kqueue {
  use std::io;
  use std::path::Path;
  use std::time::Duration;

  /// Never made: `open` always fails
  #[derive(Debug)]
  pub(crate) struct Queue(std::convert::Infallible);

  impl Queue {
    pub(crate) fn open(_paths: &[&Path]) -> io::Result<Self> {
      Err(io::Error::from(io::ErrorKind::Unsupported))
    }

    pub(crate) const fn wait(&self, _timeout: Duration) -> io::Result<()> {
      match self.0 {}
    }
  }
}

/// A kqueue with a vnode filter on each watched file
#[cfg(target_os = "macos")]
pub(crate) mod kqueue {
  use std::ffi::CString;
  use std::io;
  use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
  use std::os::unix::ffi::OsStrExt;
  use std::path::Path;
  use std::time::Duration;

  /// The changes of a file that end a wait: a write, a growth, and a change of its metadata
  const CHANGES: u32 = libc::NOTE_WRITE | libc::NOTE_EXTEND | libc::NOTE_ATTRIB;

  #[derive(Debug)]
  pub(crate) struct Queue {
    queue: OwnedFd,
    /// The watched files. The filter of each one lives while its descriptor is open
    _files: Vec<OwnedFd>,
  }

  impl Queue {
    pub(crate) fn open(paths: &[&Path]) -> io::Result<Self> {
      // SAFETY: kqueue takes no arguments.
      let queue = unsafe { libc::kqueue() };
      if queue == -1 {
        return Err(io::Error::last_os_error());
      }
      // SAFETY: kqueue answered a new descriptor that nothing else owns.
      let queue = unsafe { OwnedFd::from_raw_fd(queue) };
      let mut files = Vec::new();
      let mut changes = Vec::new();
      for path in paths {
        let path = CString::new(path.as_os_str().as_bytes()).map_err(io::Error::other)?;
        // SAFETY: `path` is a NUL-terminated string that lives for the call. O_EVTONLY opens for events only.
        let file = unsafe { libc::open(path.as_ptr(), libc::O_EVTONLY | libc::O_CLOEXEC) };
        if file == -1 {
          return Err(io::Error::last_os_error());
        }
        // SAFETY: open answered a new descriptor that nothing else owns.
        let file = unsafe { OwnedFd::from_raw_fd(file) };
        changes.push(libc::kevent {
          ident: usize::try_from(file.as_raw_fd()).map_err(io::Error::other)?,
          filter: libc::EVFILT_VNODE,
          flags: libc::EV_ADD | libc::EV_CLEAR,
          fflags: CHANGES,
          data: 0,
          udata: std::ptr::null_mut(),
        });
        files.push(file);
      }
      let count = libc::c_int::try_from(changes.len()).map_err(io::Error::other)?;
      // SAFETY: `changes` holds `count` events and lives for the call; the call reads no events back.
      let added = unsafe { libc::kevent(queue.as_raw_fd(), changes.as_ptr(), count, std::ptr::null_mut(), 0, std::ptr::null()) };
      if added == -1 {
        return Err(io::Error::last_os_error());
      }
      Ok(Self { queue, _files: files })
    }

    /// Waits for a change of a watched file, up to `timeout`. An interrupt by a signal counts as a change
    pub(crate) fn wait(&self, timeout: Duration) -> io::Result<()> {
      let timeout = libc::timespec {
        tv_sec: libc::time_t::try_from(timeout.as_secs()).unwrap_or(libc::time_t::MAX),
        tv_nsec: libc::c_long::from(timeout.subsec_nanos()),
      };
      // SAFETY: an all-zero kevent is a valid value of the plain C struct.
      let mut events: [libc::kevent; 4] = unsafe { std::mem::zeroed() };
      let capacity = libc::c_int::try_from(events.len()).map_err(io::Error::other)?;
      // SAFETY: `events` has room for `capacity` events and `timeout` lives for the call.
      let ready = unsafe { libc::kevent(self.queue.as_raw_fd(), std::ptr::null(), 0, events.as_mut_ptr(), capacity, &raw const timeout) };
      if ready == -1 {
        let error = io::Error::last_os_error();
        if error.kind() != io::ErrorKind::Interrupted {
          return Err(error);
        }
      }
      Ok(())
    }
  }
}

/// The user and system CPU time of the children of this process that it reaped (`getrusage(RUSAGE_CHILDREN)`)
pub(crate) fn children_cpu() -> std::time::Duration {
  let mut usage = std::mem::MaybeUninit::<libc::rusage>::zeroed();
  // SAFETY: the call writes one `rusage` into the buffer, which lives across it
  if unsafe { libc::getrusage(libc::RUSAGE_CHILDREN, usage.as_mut_ptr()) } != 0 {
    return std::time::Duration::ZERO;
  }
  // SAFETY: the call succeeded and filled it; every bit pattern is valid for the plain C struct
  let usage = unsafe { usage.assume_init() };
  let time =
    |value: libc::timeval| std::time::Duration::from_secs(u64::try_from(value.tv_sec).unwrap_or(0)) + std::time::Duration::from_micros(u64::try_from(value.tv_usec).unwrap_or(0));
  time(usage.ru_utime) + time(usage.ru_stime)
}
