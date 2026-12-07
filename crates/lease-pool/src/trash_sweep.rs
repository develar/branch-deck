//! The sweeper of the trash of a pool (openspec/specs/cli/lease/spec.md, "Clean rules: A return leaves its trash to a
//! sweeper"). A return frees the slot, moves what its rules remove into the trash, and then leaves the delete to a
//! process of its own, so the caller of the return waits for no delete of a build output: it names its trash a left
//! one (`Trash::abandon`) and starts `brd sweep-trash <root>` (`TrashSweeper::start`), detached from the session of the
//! caller, at the lowest priority, its input and output null, in the temporary directory, so no process scan of a slot
//! sees it. On macOS the sweeper throttles its own disk I/O (`set_io_throttle`), so the delete takes only the I/O that
//! nothing else asks for. The return gives it `branchdeck.leaseMinFree`: below one and a half of it, where the keeper
//! prunes ahead and a get relieves the volume, the sweeper takes its full I/O again, once a `STOP_EVERY` of entries.
//! A get below the minimum that finds a sweeper on its volume waits for it (`wait_for_sweepers`) before it reclaims,
//! trims, shrinks or evicts: the space of the trash comes back without a cold slot.
//!
//! One sweeper sweeps a root at a time, by a lock beside it (`<root>.lock`): a second one finds it held and exits. A
//! sweeper sweeps until it finds no directory of a gone run that it can delete, releases the lock, and looks once more:
//! a return that left its trash after the last pass and found the lock held is swept then. Each directory goes by a
//! claim (`lease_clean::claim`), so the sweep of a get below the minimum free space or of the keeper never deletes one
//! beside it.

use crate::free_space::volume_space;
use crate::lease::ahead_threshold;
use crate::lease_clean::{gone_runs, sweep_all};
use history_rewrite::repository_lock::POLL_INTERVAL;
use std::cell::Cell;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};
use sync_utils::child_process::{ChildPriority, windowless_command_at};

/// The flag of `brd sweep-trash` that names the minimum free space of the volume (`branchdeck.leaseMinFree`, in bytes)
const MIN_FREE_FLAG: &str = "--min-free";

/// How long a get below the minimum waits for a sweeper on its volume (`wait_for_sweepers`) before its next step: the
/// eviction of a free slot costs a clone of about 40 s later, and the sweeper of a slot of idea-1 deletes for minutes
pub(crate) const SWEEPER_WAIT: Duration = Duration::from_mins(2);

/// The hidden command of `brd` that sweeps a trash: `brd sweep-trash <root>`
pub const SWEEP_TRASH: &str = "sweep-trash";

/// How a return starts the sweeper of its trash
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrashSweeper {
  /// The binary of `brd`, and the subcommand it needs before `sweep-trash` (`cli` of the app binary); `None`: the return
  /// deletes its trash itself
  program: Option<(PathBuf, Option<&'static str>)>,
}

impl TrashSweeper {
  /// No sweeper: a return deletes its trash itself before it answers
  pub const NONE: Self = Self { program: None };

  /// The sweeper that `program` runs, with `subcommand` before `sweep-trash`
  #[must_use]
  pub const fn of(program: PathBuf, subcommand: Option<&'static str>) -> Self {
    Self {
      program: Some((program, subcommand)),
    }
  }

  /// Whether a return leaves its trash to a sweeper
  pub(crate) const fn is_set(&self) -> bool {
    self.program.is_some()
  }

  /// Start the sweeper of the trash under `root` on a volume whose minimum free space is `min_free` (0: none), and do not
  /// wait for it. Its pid
  ///
  /// # Errors
  /// No sweeper is set, or the process cannot start
  pub(crate) fn start(&self, root: &Path, min_free: u64) -> std::io::Result<u32> {
    let Some((program, subcommand)) = &self.program else {
      return Err(std::io::Error::other("no sweeper of the trash"));
    };
    let mut command = windowless_command_at(program, ChildPriority::Background);
    command
      .args(subcommand.map(OsStr::new))
      .arg(SWEEP_TRASH)
      .arg(root)
      .args((min_free > 0).then(|| [MIN_FREE_FLAG.to_string(), min_free.to_string()]).into_iter().flatten())
      .current_dir(std::env::temp_dir())
      .stdin(Stdio::null())
      .stdout(Stdio::null())
      .stderr(Stdio::null());
    // a group of its own: the Ctrl+C of a terminal and the stop of the command of an agent end the group of the
    // return, never the delete
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut *command, 0);
    command.spawn().map(|child| child.id())
  }
}

/// What `sweep_trash` did
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Swept {
  /// It swept the root until no directory of a gone run that it can delete was left
  Done,
  /// Another sweeper holds the root: it deleted nothing
  Busy,
}

/// `brd sweep-trash <root> [--min-free <bytes>]`: throttle the disk I/O of this process (`set_io_throttle`), then, under
/// the lock of the root, delete every directory of a gone run under it (`lease_clean::sweep_all`). Once the volume has
/// less free space than one and a half of `min_free` (`ahead_threshold`), the I/O is no longer throttled: a get or the
/// keeper needs the space now. Once the lock is released, a directory of a gone run that came after the last pass takes
/// the lock again; one that could not be deleted does not
///
/// # Errors
/// The lock file cannot be opened or locked
pub fn sweep_trash(root: &Path, min_free: u64) -> std::io::Result<Swept> {
  let throttled = Cell::new(set_io_throttle(true));
  // asked once a `STOP_EVERY` of entries; it never stops the delete
  let tick = || {
    if throttled.get() && min_free > 0 && volume_space(root).is_some_and(|space| space.available < ahead_threshold(min_free)) {
      set_io_throttle(false);
      throttled.set(false);
    }
  };
  let mut swept = Swept::Busy;
  loop {
    let Some(lock) = lock(root)? else { return Ok(swept) };
    let stuck = sweep_all(root, &tick);
    drop(lock);
    swept = Swept::Done;
    if gone_runs(root).is_subset(&stuck) {
      return Ok(swept);
    }
  }
}

/// The lock of the sweeper of `root`, `<root>.lock` beside it; `None` while another sweeper holds it
fn lock(root: &Path) -> std::io::Result<Option<std::fs::File>> {
  let file = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(lock_path(root))?;
  match file.try_lock() {
    Ok(()) => Ok(Some(file)),
    Err(std::fs::TryLockError::WouldBlock) => Ok(None),
    Err(std::fs::TryLockError::Error(error)) => Err(error),
  }
}

/// Whether a sweeper holds the lock of the trash `root` now: one look at the lock, which it takes and releases at once
/// when no sweeper holds it
pub(crate) fn sweeping(root: &Path) -> bool {
  std::fs::File::open(lock_path(root)).is_ok_and(|file| matches!(file.try_lock(), Err(std::fs::TryLockError::WouldBlock)))
}

/// Wait until no sweeper holds the lock of a trash of `roots` (`sweeping`), `enough` holds, or `bound` passed: a get below
/// the minimum free space whose volume a sweeper frees, before it reclaims, trims, shrinks or evicts. One look at the
/// locks and one `enough` each `POLL_INTERVAL`
pub(crate) fn wait_for_sweepers(roots: &[PathBuf], enough: &dyn Fn() -> bool, bound: Duration) {
  let deadline = Instant::now() + bound;
  while !enough() && roots.iter().any(|root| sweeping(root)) {
    let left = deadline.saturating_duration_since(Instant::now());
    if left.is_zero() {
      return;
    }
    std::thread::sleep(POLL_INTERVAL.min(left));
  }
}

/// `<root>.lock`, the lock of the sweeper of `root`, beside it: no sweep reads it as a trash directory
pub fn lock_path(root: &Path) -> PathBuf {
  let mut name = root.file_name().unwrap_or_default().to_os_string();
  name.push(".lock");
  root.with_file_name(name)
}

/// Throttle the disk I/O of this process, or end the throttle (`setiopolicy_np` with `IOPOL_THROTTLE`, else
/// `IOPOL_DEFAULT`): throttled, its reads and writes wait while another process does I/O, so a delete of many files does
/// not take the disk from the builds and the tests. Whether it is throttled now
#[cfg(target_os = "macos")]
#[expect(unsafe_code, reason = "setiopolicy_np(3), which neither std nor libc wraps")]
pub(crate) fn set_io_throttle(throttle: bool) -> bool {
  /// The policy of the disk I/O (`IOPOL_TYPE_DISK` of `sys/resource.h`)
  const IOPOL_TYPE_DISK: libc::c_int = 0;
  /// The policy of the whole process (`IOPOL_SCOPE_PROCESS`)
  const IOPOL_SCOPE_PROCESS: libc::c_int = 0;
  /// The policy of the system (`IOPOL_DEFAULT`)
  const IOPOL_DEFAULT: libc::c_int = 0;
  /// The I/O waits while another process does I/O (`IOPOL_THROTTLE`)
  const IOPOL_THROTTLE: libc::c_int = 3;
  unsafe extern "C" {
    fn setiopolicy_np(iotype: libc::c_int, scope: libc::c_int, policy: libc::c_int) -> libc::c_int;
  }
  let policy = if throttle { IOPOL_THROTTLE } else { IOPOL_DEFAULT };
  // SAFETY: setiopolicy_np takes plain integers and touches no memory of this process.
  let set = unsafe { setiopolicy_np(IOPOL_TYPE_DISK, IOPOL_SCOPE_PROCESS, policy) } == 0;
  throttle && set
}

/// Elsewhere the sweeper runs at the lowest priority (`ChildPriority::Background`), which on Linux also lowers the
/// priority of its I/O, as the I/O priority follows the niceness: no call of its own
#[cfg(not(target_os = "macos"))]
pub(crate) const fn set_io_throttle(_throttle: bool) -> bool {
  false
}

#[cfg(test)]
#[path = "trash_sweep_test.rs"]
mod trash_sweep_test;
