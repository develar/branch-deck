//! `brd-host here`: a heavy command of a checkout of this machine that waits for the heavy turn of the host of this
//! machine and then runs in the checkout itself (openspec/specs/cli/host/spec.md, "here: A command of a checkout takes
//! the heavy turn of this machine"; docs/design/host-runs.md, "A local host"). The builds and the tests that agent
//! sessions start in their own leases ran beside the heavy runs of the host without a turn: the reservation of a heavy
//! run was exact against the other heavy runs and void against them, and a landing of accio waited 1387 s for record
//! suites that a quiet host runs in 207 s (2026-12-09). A run of `brd-host run local` takes a host slot, which builds the
//! commit again; a command of a lease whose build is there has nothing to ship, so it waits for the turn as a heavy run
//! of the host does and runs where it is.
//!
//! The process of `here` is the run to the heavy turn, as a supervisor is: its pid names the ticket and the holder, so its
//! end, a kill too, takes it out of the table without a keeper. Its command runs in the working directory of the caller,
//! in a process group of its own, so the samples of that group are the cores of the command alone, which go to the turn
//! while it holds (`turn::note_use`) and to the measures of the command at its end (`turn::record`), under the main
//! repository of the checkout and apart from the measures of a run of the same command (`TurnRun::here`): it runs in
//! the environment of its caller, not in a slot under the login environment. Its environment is the caller's with the
//! jobs of `branchdeck.hostJobs` and the `TMPDIR` of `branchdeck.hostRamDisk`, as a run gets them (`run_env`), and
//! `--nice` raises its niceness (a heavy run's default, 0, leaves the caller's). A starved command keeps its measure
//! out, as a run does. A stop signal (SIGINT, SIGTERM, SIGHUP: a Ctrl+C of the terminal reaches `here`, which leads the
//! group of the terminal) while it waits leaves the queue and exits 130; one while its command runs goes to the group of
//! the command as SIGINT, and a SIGKILL follows after the grace of a run (`tuning::grace`). The processes that the
//! command leaves in its group get SIGTERM, then SIGKILL (`supervise::end_group`), and `here` gives the turn back.

use crate::cores::Sampler;
use crate::home::Home;
use crate::ram_tmp;
use crate::repo::Repository;
use crate::run::epoch_ms;
use crate::run_env::{JOBS_VARIABLES, OfHost};
use crate::supervise::{end_group, exit_code, host_jobs, host_shares};
use crate::sys::{catch_stop_signals, signal_group, stop_signalled};
use crate::tuning;
use crate::turn::{self, TurnRun};
use host_link::refusal::{Code, Refusal};
use lease_pool::host_turn::TurnAnswer;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant, SystemTime};
use sync_utils::child_process::set_niceness;

/// How often `here` looks whether its command ended
const POLL: Duration = Duration::from_millis(200);

/// The exit of `here` that a stop signal ended while it waited
pub const STOPPED: i32 = 130;

/// What `brd-host here` runs
pub struct Here<'a> {
  /// The root of the checkout, whose repository the measures go under
  pub checkout: &'a Path,
  /// The working directory of the caller, where the command runs
  pub dir: &'a Path,
  /// The niceness of the command, when it is above the caller's (`sync_utils::child_process::set_niceness`)
  pub nice: Option<u8>,
  /// The checkout as the heavy turn knows it (`host_client::affinity`): a later run of it with the same command
  /// supersedes a waiting one
  pub affinity: &'a str,
  /// The group of the run in the heavy queue; `None`: its affinity
  pub group: Option<&'a str>,
  /// Its priority inside its group; `None`: the one of the run it supersedes, else normal
  pub priority: Option<host_link::proto::Priority>,
  /// The class of its measures (`--measure-as`), of the lane of the host when `branchdeck.hostLaneClasses` names it
  pub measure_as: Option<&'a str>,
  /// How long it waits for the turn at most
  pub max_wait: Duration,
  pub command: &'a [String],
}

/// Waits for the heavy turn of the host of `home` for the command of `here`, then runs it in its checkout, and answers
/// its exit code (128 and the signal for one a signal ended), or [`STOPPED`] for a stop signal in the wait. A wait whose
/// time is up refuses with `heavy_timeout`, a later run of the same checkout and command that took its place with
/// `superseded`, a withdraw with `withdrawn`
pub fn run(home: &Home, here: &Here<'_>, say: &mut dyn FnMut(&str)) -> Result<i32, Refusal> {
  if here.command.is_empty() {
    return Err(Refusal::new(Code::Usage, "brd-host here needs a command after --"));
  }
  let repo = Repository::open(home, here.checkout.to_path_buf())?;
  let main = main_repository(&repo.dirs.git_common_dir);
  let shares = host_shares(&repo);
  let run = format!("{}-{}", epoch_ms(SystemTime::now()), std::process::id());
  let of = TurnRun {
    run: &run,
    repo: &main,
    affinity: here.affinity,
    command: here.command,
    cores: shares.cores,
    assumed: shares.assumed,
    exclusive: false,
    fetch: &[],
    measure_as: here.measure_as,
    group: here.group,
    priority: here.priority.map(turn::priority_of),
    commit: "",
    lane: shares.lane_of(here.measure_as),
    here: true,
    background: false,
  };
  catch_stop_signals();
  let started = Instant::now();
  let until = || started + here.max_wait;
  let taken = turn::take(home, &of, &until, &stop_signalled, say);
  let refused = |refusal: Refusal| {
    let _ = turn::leave(home, &run);
    Err(refusal)
  };
  match taken {
    Ok(Some(TurnAnswer::Taken | TurnAnswer::Passed { .. })) => {}
    Ok(None) => {
      let _ = turn::leave(home, &run);
      return Ok(STOPPED);
    }
    Ok(Some(TurnAnswer::Queued(queue))) => {
      return refused(Refusal::new(
        Code::HeavyTimeout,
        format!(
          "the heavy turn of this machine had no room for the command in {} s: {}",
          started.elapsed().as_secs(),
          lease_pool::host_runs::turn_line(&run, &queue, here.measure_as, started.elapsed(), Duration::ZERO, epoch_ms(SystemTime::now()))
        ),
      ));
    }
    Ok(Some(TurnAnswer::Superseded { by })) => return refused(Refusal::new(Code::Superseded, turn::superseded_message(&run, &by))),
    Ok(Some(TurnAnswer::Withdrawn { withdrawal })) => {
      return refused(Refusal::new(Code::Withdrawn, turn::withdrawn_message(&run, withdrawal.as_ref())));
    }
    Err(refusal) => return refused(refusal),
  }
  let busy = lease_pool::host_turn::host_busy_now(&home.heavy_dir());
  if let Some(line) = turn::took_line(started.elapsed(), busy, shares.cores, None) {
    say(&line);
  }
  let config = git_ops::lease_slot::lease_config(&repo.git, &repo.dirs.top_level).ok();
  let tmp = match ram_tmp::for_run(home, config.as_ref().and_then(|config| config.host_ram_disk.as_deref()), &run) {
    Some(Ok((dir, line))) => {
      say(&line);
      Some(dir)
    }
    Some(Err(line)) => {
      say(&line);
      None
    }
    None => None,
  };
  let host = OfHost {
    jobs: host_jobs(config.as_ref()),
    tmp: tmp.as_deref(),
  };
  let ran = command(home, &of, here, &host, say);
  if tmp.is_some()
    && let Err(error) = ram_tmp::remove_run(home, &run)
  {
    say(&format!("cannot remove the TMPDIR of the command: {error}"));
  }
  if let Err(refusal) = turn::leave(home, &run) {
    say(&refusal.message);
  }
  ran
}

/// Runs the command of `here` in the working directory of the caller, in a process group of its own, with the jobs and
/// the `TMPDIR` of the host (`host`) on top of the environment of the caller, with the samples of that group noted in
/// the turn as `of` and its measure kept at its end. A stop signal sends the group SIGINT, and SIGKILL after the grace;
/// the processes left in the group end before the answer
fn command(home: &Home, of: &TurnRun<'_>, here: &Here<'_>, host: &OfHost<'_>, say: &mut dyn FnMut(&str)) -> Result<i32, Refusal> {
  let (program, args) = here
    .command
    .split_first()
    .ok_or_else(|| Refusal::new(Code::Usage, "brd-host here needs a command after --"))?;
  let mut command = sync_utils::child_process::windowless_command(program);
  command.args(args).current_dir(here.dir).stdin(Stdio::null()).process_group(0);
  if let Some(jobs) = host.jobs {
    command.envs(JOBS_VARIABLES.map(|name| (name, jobs.to_string())));
  }
  if let Some(tmp) = host.tmp {
    command.env("TMPDIR", tmp);
  }
  if let Some(nice) = here.nice {
    set_niceness(&mut command, nice);
  }
  let mut sampler = Sampler::start(here.checkout, tuning::sample_every());
  let mut child = command
    .spawn()
    .map_err(|error| Refusal::new(Code::SpawnFailed, format!("cannot start {program}: {error}")))?;
  let group = child.id();
  let mut stopped: Option<Instant> = None;
  let status = loop {
    match child.try_wait() {
      Ok(Some(status)) => break Some(status),
      Ok(None) => {}
      Err(error) => {
        signal_group(group, libc::SIGKILL);
        let _ = child.kill();
        let _ = child.wait();
        return Err(Refusal::new(Code::AgentError, format!("cannot wait for {program}: {error}")));
      }
    }
    if stopped.is_none() && stop_signalled() {
      say("a stop signal: SIGINT to the group of the command");
      signal_group(group, libc::SIGINT);
      stopped = Some(Instant::now());
    }
    if stopped.is_some_and(|at| at.elapsed() >= tuning::grace()) {
      say(&format!("the command did not end {} ms after SIGINT; SIGKILL", tuning::grace().as_millis()));
      signal_group(group, libc::SIGKILL);
      let _ = child.kill();
      break child.wait().ok();
    }
    if sampler.is_due() {
      let live = sampler.sample(group);
      sampler.note_host(lease_pool::host_turn::host_busy_now(&home.heavy_dir()));
      if let Err(refusal) = turn::note_use(home, of, live) {
        say(&refusal.message);
      }
    }
    std::thread::sleep(POLL);
  };
  end_group(group, say);
  let code = status.map_or(128 + libc::SIGKILL, exit_code);
  if let (_, Err(refusal)) = turn::end_measure(home, of, &mut sampler, (group, code == 0 && !stop_signalled()), say) {
    say(&refusal.message);
  }
  Ok(code)
}

/// The main repository of the common git directory `common`, under which the measures of a checkout go: its parent for a
/// `.git` directory, so every lease of one repository and a run of `brd-host run local` of it share them; a bare
/// repository is its own
pub(crate) fn main_repository(common: &str) -> String {
  let common = PathBuf::from(common);
  let main = match (common.file_name(), common.parent()) {
    (Some(name), Some(parent)) if name == ".git" => parent.to_path_buf(),
    _ => common,
  };
  main.display().to_string()
}

#[cfg(test)]
#[path = "here_test.rs"]
mod here_test;
