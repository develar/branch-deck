//! The background runs of the host (`RunSpec::background`; openspec/specs/cli/host/spec.md, "serve: A background run
//! holds its processes and yields its cores"; docs/design/host-runs.md, "Background runs"): a long command, such as the
//! worker of an orchestrator, that waits for no turn, holds back no other run, and leaves nothing behind.
//!
//! - **The processes of a run are a group of the kernel** (cgroup v2) where systemd delegates the group of its unit to
//!   `serve` (`Delegate=yes`, `DelegateSubgroup=agent`): `<unit>/agent` has `serve`, its supervisors and every other run,
//!   `<unit>/run-<run>` the processes of one background run. A process leaves it neither by `setsid` nor by the
//!   death of its parent, and `cgroup.kill` ends all of them at once. The kernel removes only an empty group, so the
//!   removal is the proof that nothing of the run lives.
//! - **The cores**: a run has the weight of its spec against the [`AGENT_WEIGHT`] of all other runs together, so the
//!   background runs get the cores that no other run asks for.
//! - **The groups are one level deep**: at a restart of the unit systemd takes the controllers of its group back, which the
//!   kernel refuses while a group below hands them on, and `serve` then never starts again.
//! - **Elsewhere**, on macOS and where `serve` was started by hand, a run has its process group and the processes whose
//!   environment names it (`lease_pool::host_marks`), as every run does; its end ends them too.

use crate::home::Home;
use crate::run::{Runs, run_id};
use crate::{sys, tuning};
use git_ops::lease_slot::LeaseConfig;
use host_link::heavy::is_group_name;
use host_link::proto::{BackgroundRun, RunSpec, is_background_weight};
use host_link::refusal::{Code, Refusal};
use lease_pool::free_space::available_bytes;
use lease_pool::host_marks;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};
use sync_utils::fs_retry;
use sync_utils::size::parse_size;

const CGROUPS: &str = "/sys/fs/cgroup";
/// The group of `serve`, its supervisors and the runs that are not background ones: `DelegateSubgroup` of the unit
pub(crate) const AGENT_GROUP: &str = "agent";
/// The start of the name of the group of a background run, before its id
const RUN_GROUP: &str = "run-";
/// The weight of the group `agent`, the most that the kernel has
const AGENT_WEIGHT: u16 = 10_000;
/// How often the end of a group looks whether it is empty
const GONE_POLL: Duration = Duration::from_millis(20);
/// How often the supervisor says that processes of its run outlive SIGKILL
const STILL_THERE: Duration = Duration::from_mins(1);
/// How long the end of a run without a supervisor waits for its processes to go: past it the run still goes on
const LOST_GONE_WITHIN: Duration = Duration::from_secs(10);
/// How many times `serve` moves the processes that are left in the group of the unit: one that forks meanwhile leaves a child
const MOVES: usize = 10;

/// The groups of the unit of `serve`
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Groups {
  unit: PathBuf,
}

impl Groups {
  /// The groups of the unit that this process, `serve` or a supervisor of it, runs in; `None` where no systemd delegated
  /// them
  pub(crate) fn of_this_process() -> Option<Self> {
    if let Some(unit) = tuning::groups() {
      return Some(Self { unit });
    }
    Self::of_membership(&fs::read_to_string("/proc/self/cgroup").ok()?)
  }

  /// The groups of the unit of a process whose `/proc/<pid>/cgroup` is `text`: only a process of the group `agent` is in a
  /// unit that was delegated, and no other group is ever changed
  fn of_membership(text: &str) -> Option<Self> {
    let own = Path::new(text.lines().find_map(|line| line.strip_prefix("0::/"))?);
    let unit = own.parent().filter(|_| own.file_name().is_some_and(|name| name == AGENT_GROUP))?;
    Some(Self {
      unit: Path::new(CGROUPS).join(unit),
    })
  }

  fn dir_of(&self, run: &str) -> PathBuf {
    self.unit.join(format!("{RUN_GROUP}{run}"))
  }

  /// Makes the group of the unit ready: the processes that a build before the groups left in it go to `agent`, because a
  /// group with processes of its own gives its children no weight; then the weights, of the live runs too. systemd takes
  /// them back at each restart of the unit, so every background start does it again. A step that the kernel refuses costs
  /// its weight, not the run: the line says so
  fn tend(&self, runs: &Runs) -> Result<(), String> {
    let said = |what: &str, error: &io::Error| format!("cannot {what} of {}: {error}", self.unit.display());
    let agent = self.unit.join(AGENT_GROUP);
    fs::create_dir_all(&agent).map_err(|error| said("make the groups", &error))?;
    for _ in 0..MOVES {
      let left = fs::read_to_string(self.unit.join("cgroup.procs")).unwrap_or_default();
      if left.is_empty() {
        break;
      }
      for pid in left.lines() {
        // a process that ended meanwhile refuses
        let _ = fs::write(agent.join("cgroup.procs"), pid);
      }
    }
    fs::write(self.unit.join("cgroup.subtree_control"), "+cpu").map_err(|error| said("give weights to the groups", &error))?;
    fs::write(agent.join("cpu.weight"), AGENT_WEIGHT.to_string()).map_err(|error| said("set the weight of the agent", &error))?;
    for entry in fs::read_dir(&self.unit).into_iter().flatten().filter_map(Result::ok) {
      let name = entry.file_name().to_string_lossy().into_owned();
      let spec = name.strip_prefix(RUN_GROUP).and_then(|run| runs.get(run).ok()?.spec().ok());
      if let Some(background) = spec.and_then(|spec| spec.background) {
        // a run that ended meanwhile took its group with it
        let _ = fs::write(entry.path().join("cpu.weight"), background.weight.to_string());
      }
    }
    Ok(())
  }

  /// The group of the run `run` of `weight`, new and empty, and why it has another weight
  fn create(&self, run: &str, weight: u16) -> io::Result<(RunGroup, Option<String>)> {
    let group = RunGroup { dir: self.dir_of(run) };
    fs::create_dir_all(&group.dir)?;
    let weighed = fs::write(group.dir.join("cpu.weight"), weight.to_string());
    Ok((group, weighed.err().map(|error| format!("the run has the weight of any group of processes: {error}"))))
  }

  /// The group of the run `run`, when one is there
  fn of_run(&self, run: &str) -> Option<RunGroup> {
    let dir = self.dir_of(run);
    dir.is_dir().then_some(RunGroup { dir })
  }
}

/// The processes of one background run
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct RunGroup {
  dir: PathBuf,
}

impl RunGroup {
  /// Lets the child of `command` enter the group before its program starts
  pub(crate) fn enter(&self, command: &mut Command) -> io::Result<()> {
    sys::enter_group(command, &self.dir.join("cgroup.procs"))
  }

  /// Ends every process of the group, and answers whether the group is gone `within` this time
  fn end(&self, within: Duration) -> bool {
    let started = Instant::now();
    let _ = fs::write(self.dir.join("cgroup.kill"), "1");
    loop {
      if remove_group(&self.dir) {
        return true;
      }
      if started.elapsed() >= within {
        return false;
      }
      thread::sleep(GONE_POLL);
    }
  }

  /// Ends every process of the group and returns once none is left, however long the kernel needs, with a line through
  /// `say` once a minute: the run holds its key until then
  pub(crate) fn end_all(&self, say: &mut dyn FnMut(&str)) {
    while !self.end(STILL_THERE) {
      say("processes of the run outlive SIGKILL; the run goes on until they are gone");
    }
  }
}

/// Removes the group at `dir` with the groups that its processes made in it. Answers whether it is gone: the kernel
/// keeps a group with a process
fn remove_group(dir: &Path) -> bool {
  match fs_retry::remove_dir(dir) {
    Ok(()) => return true,
    Err(error) if error.kind() == io::ErrorKind::NotFound => return true,
    Err(_) => {}
  }
  for entry in fs::read_dir(dir).into_iter().flatten().filter_map(Result::ok) {
    if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
      remove_group(&entry.path());
    }
  }
  fs_retry::remove_dir(dir).is_ok()
}

/// The group of the background run `spec` for its command, and a line about its weight; `None` for another run and where
/// no systemd delegated the groups. A group that cannot be made refuses the run, whose processes nothing would hold
pub(crate) fn group_for(spec: &RunSpec) -> Result<(Option<RunGroup>, Option<String>), Refusal> {
  let Some((groups, background)) = Groups::of_this_process().zip(spec.background.as_ref()) else {
    return Ok((None, None));
  };
  groups
    .create(&spec.run, background.weight)
    .map(|(group, line)| (Some(group), line))
    .map_err(|error| Refusal::new(Code::AgentError, format!("cannot make the group of the processes of the run: {error}")))
}

/// Ends what the background run `run` left when its supervisor ends it, on every way out
pub(crate) fn end_run(run: &str, say: &mut dyn FnMut(&str)) {
  if let Some(groups) = Groups::of_this_process() {
    if let Some(group) = groups.of_run(run) {
      group.end_all(say);
    }
    return;
  }
  while !host_marks::end(run, tuning::group_term_wait()).left.is_empty() {
    say("processes of the run outlive SIGKILL; the run goes on until they are gone");
  }
}

/// Ends what the background run `run` left when it lost its supervisor. Answers whether nothing of it lives: until then
/// the run goes on, and its key is taken
pub(crate) fn end_lost(run: &str) -> bool {
  let gone = Groups::of_this_process()
    .and_then(|groups| groups.of_run(run))
    .is_none_or(|group| group.end(LOST_GONE_WITHIN));
  gone && host_marks::end(run, Duration::ZERO).left.is_empty()
}

/// Refuses with `bad_request` a key or a weight of `spec` that no background run has, and what a background run cannot be
pub(crate) fn check(spec: &RunSpec) -> Result<(), Refusal> {
  let bad = |message: String| Err(Refusal::new(Code::BadRequest, message));
  let Some(BackgroundRun { weight, key }) = spec.background.as_deref() else {
    return Ok(());
  };
  if !is_background_weight(*weight) {
    return bad(format!("{weight} is no weight of a background run"));
  }
  if let Some(key) = key.as_ref().filter(|key| !is_group_name(key)) {
    return bad(format!("{key:?} cannot name the key of a run"));
  }
  if !spec.no_repo {
    return bad("a background run holds no slot of a repository: it is a no_repo run".to_owned());
  }
  if spec.heavy || spec.exclusive || spec.admit_now || spec.measure_as.is_some() {
    return bad("a background run takes no heavy turn".to_owned());
  }
  Ok(())
}

/// Makes the groups ready, at the start of `serve` and before each background run, with its line through `say`
pub(crate) fn prepare(runs: &Runs, say: &mut dyn FnMut(&str)) {
  if let Some(groups) = Groups::of_this_process()
    && let Err(line) = groups.tend(runs)
  {
    say(&line);
  }
}

/// Lets a background run of `cwd` start, or refuses it with `busy`: a host short of memory or of disk starts none, as
/// each goes on for long and grows. The groups are ready for it then
pub(crate) fn admit(home: &Home, runs: &Runs, cwd: &Path, say: &mut dyn FnMut(&str)) -> Result<(), Refusal> {
  let min_free = machine_config(home).and_then(|config| parse_size(config.min_free.as_deref()?).ok());
  if let Some(lack) = lack_of(sys::memory_mib(), available_bytes(cwd).zip(min_free)) {
    return Err(Refusal::new(Code::Busy, format!("the host starts no background run now: {lack}; start it again later")));
  }
  prepare(runs, say);
  Ok(())
}

/// What a host with `memory`, the MiB available and in all, and `disk`, the bytes free and the least free ones, is short
/// of for a new background run: less than a tenth of its memory, or less disk than a lease needs
fn lack_of(memory: Option<(u64, u64)>, disk: Option<(u64, u64)>) -> Option<String> {
  if let Some((available, total)) = memory.filter(|(available, total)| available.saturating_mul(10) < *total) {
    return Some(format!("{available} MiB of its {total} MiB of memory are available"));
  }
  disk
    .filter(|(free, least)| free < least)
    .map(|(free, least)| format!("its disk has {free} bytes free, below the {least} of branchdeck.leaseMinFree"))
}

/// The git config of the machine
fn machine_config(home: &Home) -> Option<LeaseConfig> {
  let git = crate::repo::git().ok()?;
  git_ops::lease_slot::lease_config(&git, &home.cache_dir().to_string_lossy()).ok()
}

/// The refusal `key_busy` of a start whose key the run `run` holds
pub(crate) fn key_busy(key: &str, run: &crate::run::RunDir) -> Refusal {
  let run = run_id(run);
  Refusal::new(
    Code::KeyBusy,
    format!("the run {run} of the key {key} goes on: one background run of a key runs at a time, and this one did not start"),
  )
}

#[cfg(test)]
#[path = "background_test.rs"]
mod background_test;
