//! What `brd agents status` and `brd agents stop` read beside the records of an agent (openspec/specs/cli/agents/spec.md,
//! "status", "stop"): the leases of the agent in the pools of this machine, the runs of brd-host without their end in
//! its checkouts, and the load of the host. All of it from the files and the process list, no git

use git_ops::lease_slot::{git_dir_of, linked_worktree};
use lease_pool::lease::Pool;
use std::path::{Path, PathBuf};
use sync_utils::process_scan::ProcessScan;

/// A lease of an agent
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldLease {
  pub id: String,
  pub path: PathBuf,
  /// Unix seconds
  pub leased_at: u64,
}

/// The `$GIT_COMMON_DIR` of the checkout that holds `dir`, read from the files: the nearest `.git` above it, a
/// directory (a main worktree) or the file of a linked worktree
pub fn git_common_dir_of(dir: &Path) -> Option<PathBuf> {
  dir.ancestors().find_map(|top| {
    if top.join(".git").is_dir() {
      return git_dir_of(top);
    }
    linked_worktree(top).map(|worktree| worktree.git_common_dir)
  })
}

/// The leases of the agent `holder` in the pools of this machine (`lease_pool::trim::machine_pools_of`, the pool of the
/// repository of `checkout` first): those its name holds, and those that one of `claudes` took under another name (the
/// process the get ran for, `Lease::holder_pid` with its start time)
pub fn leases_of(checkout: &Path, holder: &str, claudes: &[(u32, u64)], home: Option<&Path>) -> Vec<HeldLease> {
  let mut leases = Vec::new();
  for pool in lease_pool::trim::machine_pools_of(git_common_dir_of(checkout).as_deref(), home) {
    let Ok(store) = Pool::new(&pool.git_common_dir).read() else { continue };
    for slot in &store.slots {
      let Some(lease) = slot.lease.as_ref() else { continue };
      let by_claude = lease.holder_pid.zip(lease.holder_started).is_some_and(|process| claudes.contains(&process));
      if (lease.holder == holder || by_claude) && !leases.iter().any(|known: &HeldLease| known.id == lease.id) {
        leases.push(HeldLease {
          id: lease.id.clone(),
          path: PathBuf::from(&slot.path),
          leased_at: lease.leased_at,
        });
      }
    }
  }
  leases
}

/// The directories of the brd-host clients that run under one of `claudes` (each a pid with its start time): a run
/// that the agent started outside its checkout and its leases while its client lives
pub fn client_dirs(claudes: &[(u32, u64)]) -> Vec<PathBuf> {
  if claudes.is_empty() {
    return Vec::new();
  }
  let scan = ProcessScan::scan();
  let processes = scan.processes();
  let under_claude = |pid: u32| {
    let mut current = processes.iter().find(|process| process.pid == pid);
    // the parents up to init, each once
    for _ in 0..processes.len() {
      let Some(process) = current else { return false };
      if process.started.is_some_and(|started| claudes.contains(&(process.pid, started))) {
        return true;
      }
      current = processes.iter().find(|parent| parent.pid == process.parent && parent.pid != process.pid);
    }
    false
  };
  let mut dirs: Vec<PathBuf> = processes
    .iter()
    .filter(|process| {
      process.name == "brd-host"
        || process
          .argv
          .first()
          .is_some_and(|program| Path::new(program).file_name().is_some_and(|name| name == "brd-host"))
    })
    .filter(|process| under_claude(process.pid))
    .filter_map(|process| process.cwd.clone())
    .collect();
  dirs.sort();
  dirs.dedup();
  dirs
}

/// A run of brd-host without its end in a checkout; `unreadable` when its records could not be read, why
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnfinishedRun {
  pub run: String,
  pub checkout: PathBuf,
  pub unreadable: Option<String>,
}

/// The runs of brd-host of the checkout at `dir` (or below its top level) whose end it has not finished
/// (`lease_pool::host_cancel::unfinished_runs`), by their ids; a directory or record that cannot be read is an entry of
/// its own, so that a stop never takes it for no runs
pub fn unfinished_runs(dir: &Path) -> Vec<UnfinishedRun> {
  let Some(top) = dir.ancestors().find(|top| git_dir_of(top).is_some()) else {
    return Vec::new();
  };
  let unfinished = lease_pool::host_cancel::unfinished_runs(top);
  let mut runs: Vec<UnfinishedRun> = unfinished
    .runs
    .into_iter()
    .map(|(run, _host)| UnfinishedRun {
      run,
      checkout: top.to_path_buf(),
      unreadable: None,
    })
    .collect();
  runs.extend(unfinished.unreadable.into_iter().map(|record| UnfinishedRun {
    run: record.run,
    checkout: top.to_path_buf(),
    unreadable: Some(record.message),
  }));
  runs
}

/// The load of the host over 1, 5 and 15 minutes, and its cores
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HostLoad {
  pub load: Option<[f64; 3]>,
  pub cores: usize,
}

/// The load of this host now
pub fn host_load() -> HostLoad {
  HostLoad {
    load: load_average(),
    cores: std::thread::available_parallelism().map_or(1, std::num::NonZero::get),
  }
}

#[cfg(unix)]
#[expect(unsafe_code, reason = "getloadavg(3), which std has no form of")]
fn load_average() -> Option<[f64; 3]> {
  let mut loads = [0f64; 3];
  // SAFETY: getloadavg writes at most the given count into the array, which lives for the call
  let count = unsafe { libc::getloadavg(loads.as_mut_ptr(), 3) };
  (count == 3).then_some(loads)
}

#[cfg(not(unix))]
const fn load_average() -> Option<[f64; 3]> {
  None
}
