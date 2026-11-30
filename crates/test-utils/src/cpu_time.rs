//! The CPU time of the calling thread: what a budget test measures, as the other threads and processes of a loaded
//! machine add to the wall time of a run with every preemption, never to the CPU time of its thread

use std::time::Duration;

/// The CPU time, user and system, that the calling thread has used: `CLOCK_THREAD_CPUTIME_ID` on Unix (nanoseconds),
/// `GetThreadTimes` on Windows, which counts whole clock ticks of about 15.6 ms
///
/// # Panics
///
/// When the system cannot read the clock of this thread
#[must_use]
#[cfg(unix)]
#[expect(unsafe_code, reason = "clock_gettime(2) of the CPU clock of this thread, which std does not offer")]
pub fn thread_cpu_time() -> Duration {
  let mut time = libc::timespec { tv_sec: 0, tv_nsec: 0 };
  // SAFETY: clock_gettime writes one timespec through a pointer to a local of that type
  let done = unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &raw mut time) };
  assert_eq!(done, 0, "the CPU clock of this thread: {}", std::io::Error::last_os_error());
  Duration::new(u64::try_from(time.tv_sec).unwrap_or_default(), u32::try_from(time.tv_nsec).unwrap_or_default())
}

/// The CPU time, user and system, that the calling thread has used: `CLOCK_THREAD_CPUTIME_ID` on Unix (nanoseconds),
/// `GetThreadTimes` on Windows, which counts whole clock ticks of about 15.6 ms
///
/// # Panics
///
/// When the system cannot read the clock of this thread
#[must_use]
#[cfg(windows)]
#[expect(unsafe_code, reason = "GetThreadTimes of this thread, which std does not offer")]
pub fn thread_cpu_time() -> Duration {
  use windows_sys::Win32::Foundation::FILETIME;
  use windows_sys::Win32::System::Threading::{GetCurrentThread, GetThreadTimes};
  let zero = FILETIME {
    dwLowDateTime: 0,
    dwHighDateTime: 0,
  };
  let (mut created, mut exited, mut kernel, mut user) = (zero, zero, zero, zero);
  // SAFETY: GetCurrentThread answers a pseudo handle that needs no close, and GetThreadTimes writes four FILETIMEs
  // through pointers to locals of that type
  let done = unsafe { GetThreadTimes(GetCurrentThread(), &raw mut created, &raw mut exited, &raw mut kernel, &raw mut user) };
  assert_ne!(done, 0, "the times of this thread: {}", std::io::Error::last_os_error());
  // a FILETIME counts 100 ns
  let hundreds = |time: FILETIME| (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime);
  Duration::from_nanos((hundreds(kernel) + hundreds(user)).saturating_mul(100))
}

/// What `thread_work` counts on this system, the same for every call in a process
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkUnit {
  /// The instructions the process retired: macOS with its counters
  Instructions,
  /// The nanoseconds of the CPU time of the thread: Linux, and a macOS without instruction counters (a virtual machine,
  /// as the runners of CI, reads 0 instructions)
  Nanoseconds,
  /// The CPU cycles of the thread: Windows
  Cycles,
}

impl WorkUnit {
  /// The name of the unit, for the line of a test
  #[must_use]
  pub const fn name(self) -> &'static str {
    match self {
      Self::Instructions => "instructions",
      Self::Nanoseconds => "ns",
      Self::Cycles => "cycles",
    }
  }
}

/// What `thread_work` counts: the instructions on a macOS that counts them, else the CPU time
#[cfg(target_os = "macos")]
#[must_use]
pub fn work_unit() -> WorkUnit {
  if counts_instructions() { WorkUnit::Instructions } else { WorkUnit::Nanoseconds }
}

/// What `thread_work` counts: the CPU time of the thread
#[cfg(all(unix, not(target_os = "macos")))]
#[must_use]
pub const fn work_unit() -> WorkUnit {
  WorkUnit::Nanoseconds
}

/// What `thread_work` counts: the cycles of the thread
#[cfg(windows)]
#[must_use]
pub const fn work_unit() -> WorkUnit {
  WorkUnit::Cycles
}

/// The instructions the process has retired (`proc_pid_rusage`, `ri_instructions`); 0 where macOS has no counters for
/// them, as in a virtual machine
///
/// # Panics
///
/// When macOS cannot read the usage of this process
#[cfg(target_os = "macos")]
#[expect(unsafe_code, reason = "proc_pid_rusage(2) of this process, which std does not offer")]
fn retired_instructions() -> u64 {
  // SAFETY: an all-zero rusage_info_v4 is a valid value of its plain integer fields
  let mut usage: libc::rusage_info_v4 = unsafe { std::mem::zeroed() };
  // SAFETY: proc_pid_rusage writes one rusage_info_v4 (RUSAGE_INFO_V4) through a pointer to a local of that type
  let done = unsafe { libc::proc_pid_rusage(libc::getpid(), libc::RUSAGE_INFO_V4, (&raw mut usage).cast()) };
  assert_eq!(done, 0, "the usage of this process: {}", std::io::Error::last_os_error());
  usage.ri_instructions
}

/// Whether this macOS counts instructions, decided once per process: by the first call the process has retired many,
/// so 0 says it has no counters (a virtual machine, as the runners of CI)
#[cfg(target_os = "macos")]
fn counts_instructions() -> bool {
  static COUNTS: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
  *COUNTS.get_or_init(|| retired_instructions() != 0)
}

/// The nanoseconds of the CPU time of the calling thread (`thread_cpu_time`)
#[cfg(unix)]
fn thread_cpu_nanos() -> u64 {
  u64::try_from(thread_cpu_time().as_nanos()).unwrap_or(u64::MAX)
}

/// A count of the CPU work of the calling thread, for the ratio of two pieces of work on it, in `work_unit`: the
/// instructions the process retired on macOS (`proc_pid_rusage`, `ri_instructions`), which a loaded machine changes not
/// (its preemptions and the caches it shares add time and cycles, never instructions; under nextest a test runs alone in
/// its process, its other threads asleep); on a macOS without instruction counters (a virtual machine) the nanoseconds of
/// the CPU time of the thread, as on Linux (`thread_cpu_time`); its CPU cycles on Windows (`QueryThreadCycleTime`), where
/// the CPU time counts whole ticks of 15.6 ms and a piece of work of a few milliseconds would read 0 or one tick
///
/// # Panics
///
/// When macOS cannot read the usage of this process
#[cfg(target_os = "macos")]
#[must_use]
pub fn thread_work() -> u64 {
  if counts_instructions() { retired_instructions() } else { thread_cpu_nanos() }
}

/// A count of the CPU work of the calling thread, for the ratio of two pieces of work on it, in `work_unit`: the
/// nanoseconds of its CPU time on Linux (`thread_cpu_time`); the instructions of the process on macOS, the cycles of the
/// thread on Windows
#[cfg(all(unix, not(target_os = "macos")))]
#[must_use]
pub fn thread_work() -> u64 {
  thread_cpu_nanos()
}

/// A count of the CPU work of the calling thread, for the ratio of two pieces of work on it, in `work_unit`: its CPU
/// cycles on Windows (`QueryThreadCycleTime`), where the CPU time counts whole ticks of 15.6 ms and a piece of work of a
/// few milliseconds would read 0 or one tick; the instructions of the process on macOS, the nanoseconds of the CPU time
/// of the thread on Linux
///
/// # Panics
///
/// When Windows cannot count the cycles of this thread
#[cfg(windows)]
#[must_use]
#[expect(unsafe_code, reason = "QueryThreadCycleTime of this thread, which std does not offer")]
pub fn thread_work() -> u64 {
  use windows_sys::Win32::System::Threading::GetCurrentThread;
  use windows_sys::Win32::System::WindowsProgramming::QueryThreadCycleTime;
  let mut cycles = 0_u64;
  // SAFETY: GetCurrentThread answers a pseudo handle that needs no close, and QueryThreadCycleTime writes one u64 through
  // a pointer to a local
  let done = unsafe { QueryThreadCycleTime(GetCurrentThread(), &raw mut cycles) };
  assert_ne!(done, 0, "the cycles of this thread: {}", std::io::Error::last_os_error());
  cycles
}

#[cfg(test)]
#[path = "cpu_time_test.rs"]
mod cpu_time_test;
