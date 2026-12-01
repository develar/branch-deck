//! The soft open-files limit of this process, which every child inherits. launchd starts an app or a job with 256, and
//! git keeps open as many pack files as its limit lets it: in a repository of a thousand packs a `push` then has no
//! descriptor left for the pipe of its `pack-objects` ("Too many open files"). [`raise_open_files`] lifts the limit to
//! [`OPEN_FILES`], or to the hard limit (and `kern.maxfilesperproc` of macOS) when that is lower. The app, `brd` and
//! the agent of brd-host raise it before they start a thread. Windows has no such limit.

use std::io;

/// The soft open-files limit a process of Branch Deck raises itself to, or the hard limit when it is lower
pub const OPEN_FILES: u64 = 65_536;

/// Raises the soft open-files limit of this process to [`OPEN_FILES`], or to the hard limit when it is lower; a higher
/// one stays. Answers the soft limit after the call
///
/// # Errors
/// The limit can't be read or set
#[cfg(unix)]
pub fn raise_open_files() -> io::Result<u64> {
  platform::raise()
}

/// Windows has no open-files limit: `u64::MAX`
///
/// # Errors
/// None; the Unix side can fail
#[cfg(windows)]
pub const fn raise_open_files() -> io::Result<u64> {
  Ok(u64::MAX)
}

/// The soft limit [`raise_open_files`] sets under the hard limit `hard` and the most a process may open `per_process`
#[cfg_attr(all(windows, not(test)), expect(dead_code, reason = "Windows has no open-files limit to raise"))]
fn target(hard: u64, per_process: u64) -> u64 {
  OPEN_FILES.min(hard).min(per_process)
}

#[cfg(unix)]
#[expect(unsafe_code, reason = "getrlimit(2), setrlimit(2) and sysctlbyname(3), which std does not offer")]
mod platform {
  use std::io;

  pub(super) fn raise() -> io::Result<u64> {
    let (soft, hard) = limits()?;
    let target = super::target(hard, max_files_per_process());
    if soft >= target {
      return Ok(soft);
    }
    let limit = libc::rlimit { rlim_cur: target, rlim_max: hard };
    // SAFETY: setrlimit reads the struct that it gets, which lives for the call.
    if unsafe { libc::setrlimit(libc::RLIMIT_NOFILE, &raw const limit) } != 0 {
      return Err(io::Error::last_os_error());
    }
    Ok(target)
  }

  /// The soft and the hard open-files limit of this process
  pub(super) fn limits() -> io::Result<(u64, u64)> {
    let mut limit = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
    // SAFETY: getrlimit writes the struct that it gets, which lives for the call.
    if unsafe { libc::getrlimit(libc::RLIMIT_NOFILE, &raw mut limit) } != 0 {
      return Err(io::Error::last_os_error());
    }
    Ok((limit.rlim_cur, limit.rlim_max))
  }

  /// `kern.maxfilesperproc` of macOS, above which `setrlimit` refuses a soft limit
  #[cfg(target_os = "macos")]
  pub(super) fn max_files_per_process() -> u64 {
    let mut value: libc::c_int = 0;
    let mut size = size_of::<libc::c_int>();
    // SAFETY: the name is NUL-terminated, and the value and its size live for the call.
    let result = unsafe { libc::sysctlbyname(c"kern.maxfilesperproc".as_ptr(), (&raw mut value).cast(), &raw mut size, std::ptr::null_mut(), 0) };
    if result == 0 && value > 0 { u64::try_from(value).unwrap_or(u64::MAX) } else { u64::MAX }
  }

  /// Linux has no limit beside the hard one
  #[cfg(not(target_os = "macos"))]
  pub(super) const fn max_files_per_process() -> u64 {
    u64::MAX
  }
}

#[cfg(test)]
#[path = "open_files_test.rs"]
mod open_files_test;
