//! `brd-host supervise <run dir> --lock-fd <descriptor>`: one run, from the lend of its host slot to `exit.json`
//! (openspec/specs/cli/host/spec.md, "serve"). `serve` starts it in a session of its own, so a restart or an upgrade of `serve`
//! does not end the run. It keeps the host awake for its whole life (`awake`), also when its client is gone. `serve`
//! takes the flock of the run before the run is visible and hands its descriptor over. The supervisor holds it for its
//! whole life, so a run is alive exactly while its supervisor is.
//!
//! The steps:
//!
//! 0. A run of an artifact set (`RunSpec::artifacts`) first waits for the objects of the set in the store of the host,
//!    up to `OBJECTS_WAIT_SECONDS` of the protocol and up to `OBJECTS_STALL_SECONDS` without a new object or a chunk of
//!    one, and copies them into `artifacts/` of its run directory (`objects::lay_out`), in the phase `artifacts`: before
//!    its heavy turn and its lend, so their upload holds no cores and no slot. A wait that runs out ends the run with
//!    `artifacts_missing`. The end of the run removes the tree.
//!    A heavy run (`RunSpec::heavy`) takes the heavy turn of the host first (`turn::take`, with the pid of this
//!    process), in the phase `heavy`: at once when no other heavy run of the host holds it or waits before it, else
//!    after a wait whose line goes to the log at once and once a minute, which lasts while a client was in contact with
//!    the run in the last 2 h. A wait that ends in the queue ends the run with `abandoned`; a later run of the same checkout and command that took its place in the queue ends
//!    it with `superseded`. After its wait, whatever its end, it writes `queue.json`: its place in the queue as it joined,
//!    what it needed, and its wait behind the others and for the load of the host (`history::QueueWatch`). A run that
//!    is not heavy takes no turn.
//! 1. Lend a host slot of the repository (`slots::lend`, with the pid of this process): the slot that the affinity used
//!    last, else the one used longest ago, else a place in the queue. While Homebrew upgrades the git of the host, the
//!    run waits in the phase `git`. While every slot is lent, the run waits up to an hour, and the queue line goes to
//!    the log once a minute. A git below its floor ends the run with `old_git`. The slot and how the lend chose it go to
//!    `slot.json` (`lease_pool::host_history::SlotRecord`).
//! 2. Wait for the pack, up to `PACK_WAIT_SECONDS` of the protocol, and up to `PACK_STALL_SECONDS` without a chunk of
//!    it. A start can come before the pack of its commit, so the lend goes on while the pack travels. A commit that the
//!    repository has already needs no pack. Else the run waits for the file `packed`, which the pack writes after its
//!    ref. A watch of the run directory ends the wait at once.
//! 3. Check out the commit in the slot by the diff (`slots::checkout`). The give-back of the last run discarded its
//!    changes; the ignored files stay as the warm cache.
//! 4. Prepare: read `[host]` of the commit, build the environment (`run_env`, with the login environment of `login_env`,
//!    the directory of the git of the host before `/usr/bin`, `run_git::for_run`, and the `TMPDIR` of the run on the RAM
//!    disk of the host, `ram_tmp`), and run each prepare step whose
//!    inputs changed since its last success in this slot (`prepare`). For a client that asks for them, remove the
//!    outputs of the config, and take the tree of the slot before the command (`repo::Repository::snapshot`).
//! 5. Run the command in the slot root, in its own process group, with stdin `/dev/null`, the environment of step 4 and
//!    the niceness of the spec, or the agent's own when that is higher: a process may not lower its niceness. The
//!    bytes of its stdout and its stderr go to `events.log` as they are, in pieces of at most a line (`read_pieces`).
//!    When the command exits, the other processes of its group get SIGTERM, and SIGKILL 5 s later. When the supervisor
//!    sent the group the SIGINT of a cancel or a stop signal, `exit.json` says `cancelled`, whatever code the command
//!    then exited with; a cancel after the command exited interrupts nothing. The command of a run that is not heavy,
//!    which holds its slot without the heavy turn, has 2 h (`tuning::light_max`): then its group gets the signals of a
//!    cancel, and after the stage the run ends with `light_timeout`, so a forgotten diagnostic gives its slot back.
//!    A process that the command detached, which its environment names as the run's (`lease_pool::host_marks`), is in no
//!    group: the samples count it, and at the end of the command it goes on (`end_or_name_detached`).
//! 6. Stage: the patch of the changes of the command, the outputs, and the new entries of each `fetch` directory, into
//!    the run directory: nothing reads the slot after the run.
//!
//! Each step is a phase: `artifacts` (only of a run of an artifact set), `heavy` (only of a heavy run), `git` (only after
//! a wait), `slot`, `pack_wait`, `checkout`,
//! `prepare`, `command` and `stage`.
//! At the end of each step, whatever its outcome, the supervisor rewrites `phases.json` with the steps that have ended.
//!
//! On every way out it keeps the fingerprints of the slot, and writes `exit.json` last. Then it drops the flock of the
//! run and gives the slot back (`slots::give_back`): the processes that the run left in the slot stop, its changes go,
//! the ref of its pack goes, and a run that got no slot leaves the queue. Its `TMPDIR` on the RAM disk goes then. A heavy run then leaves the heavy turn: it
//! gives the turn back, or its ticket leaves the queue; a killed supervisor holds no turn, since the next heavy run
//! takes the turn of a gone holder. No signal cuts the give-back. Its lines, as every line after `exit.json`, go to
//! `supervisor.log` and with the id of the run to the log of the agent, the stdout that `serve` gives the supervisor
//! (`log::supervisor_after_end`), and so does a panic (`log::panics_reach_the_agent_log`): a client forgets the run once
//! it ended and never reads `supervisor.log`.
//!
//! The `cancel` file of the run, or SIGINT, SIGTERM or SIGHUP, interrupts the run. Before the command starts, the run ends with the exit code 130 after the current step; a checkout and a scan of the slot run to
//! their end, since the pool runs their git in process. After the command started, the command group gets SIGINT, 1 s
//! later each process of the group that started as it came gets SIGINT again, and so does, at that look and at each
//! look a second apart, a process of the group that started a program after a SIGINT reached it (`interrupt_again`); the
//! group gets SIGKILL after the grace time. Once the command ended, the processes that it detached and whose environment
//! names the run get SIGTERM, and SIGKILL 5 s later (`end_or_name_detached`), also after the limit of a run that is not
//! heavy. The progress lines go to `events.log` as stderr events with the prefix `brd-host: `,
//! each on a line of its own (`EventLog::write`). A prepare step writes both of its streams as stderr events, so the
//! stdout of a run holds only the bytes of the stdout of its command

use crate::cores::Sampler;
use crate::files::{FILE_MODE, open_private, private_dir, remove_entry, try_flock};
use crate::home::Home;
use crate::log::{panics_reach_the_agent_log, supervisor, supervisor_after_end};
use crate::login_env::LoginEnv;
use crate::prepare::Prepared;
use crate::repo::Repository;
use crate::run::{EventLog, ExitRecord, MAX_EVENT_BYTES, RunDir, char_cut, epoch_ms};
use crate::{admit, awake, background, login_env, objects, prepare, ram_tmp, run_env, run_git, slots, sys, tuning, turn};
use git_ops::deferred_maintenance::MaintenanceLockState;
use git_ops::lease_slot::LeaseConfig;
use host_link::config::{ReadError, RepoConfig, read_commit_config};
use host_link::heavy::is_lane_class;
use host_link::proto::{Phase, RunSpec, Stream};
use host_link::refusal::{Code, Refusal};
use lease_pool::host_git::with_first;
use lease_pool::host_history::SlotRecord;
use lease_pool::host_marks;
use lease_pool::host_runs::span;
use lease_pool::host_slots::{Lend, LendAnswer, PinnedWait, Queued, SlotCheckout};
use lease_pool::host_turn::TurnAnswer;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ffi::OsString;
use std::fs::{self, File, Permissions};
use std::io::{self, BufRead, BufReader, Read};
use std::os::fd::RawFd;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::process::{Child, ExitStatus, Stdio};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, Instant, SystemTime};
use sync_utils::child_process::{child_niceness, own_niceness, set_niceness, windowless_command};
use sync_utils::cores::Cores;
use sync_utils::fs_retry;
use sync_utils::process_scan::{ProcessInfo, ProcessScan, StartClock, interrupt, start_clock};
use sync_utils::span::in_current_span;

/// How long a run waits for a host slot
const SLOT_WAIT: Duration = Duration::from_hours(1);

/// How long a run waits while Homebrew upgrades the git of the host: the pool waits up to 60 min for the lends to end,
/// and Homebrew takes up to 30 min
const GIT_WAIT: Duration = Duration::from_mins(100);

/// The wait of one lend while Homebrew upgrades the git of the host, so the run sees the end of the upgrade
const GIT_POLL: Duration = Duration::from_secs(5);

/// How often the supervisor looks at the command and at the cancel request
const POLL: Duration = Duration::from_millis(100);

/// The longest wait of the pack wait for a change of the run directory. It bounds the time until the wait sees a stall
/// or a stop
const PACK_RECHECK: Duration = Duration::from_secs(1);

/// How long the supervisor reads the pipes of a command group that has ended. A daemon can keep them open
pub(crate) const DRAIN: Duration = Duration::from_secs(5);

/// How long the supervisor waits for the command after SIGKILL
pub(crate) const KILL_WAIT: Duration = Duration::from_secs(10);

/// The exit code of a run that a cancel ended before its command started: 128 plus SIGINT
const INTERRUPTED: i32 = 128 + libc::SIGINT;

/// The prefix of the lines of the agent in the log of a run
const SAY: &str = "brd-host: ";

/// Runs the run of `run_dir` to its end, and writes `exit.json`. `lock` is the descriptor of the flock of the run that
/// `serve` took. Without it, the supervisor takes the flock itself
pub fn supervise(home: &Home, run_dir: &Path, lock: Option<RawFd>) {
  sys::catch_stop_signals();
  awake::hold_for_life();
  if let Err(error) = sync_utils::open_files::raise_open_files() {
    supervisor(&format!("cannot raise the open-files limit: {error}"));
  }
  let run = RunDir::new(run_dir.to_path_buf());
  let lock = match adopt_lock(&run, lock) {
    Ok(lock) => lock,
    Err(error) => {
      supervisor(&format!("cannot hold the lock of {}: {error}", run_dir.display()));
      return;
    }
  };
  // read before `exit.json`: once it exists, a client can forget the run, and the run can go past the kept ones
  let spec = run.spec().ok();
  let mut repo = None;
  let mut held = Held::default();
  let outcome = run_to_end(home, &run, &mut repo, &mut held);
  let exit = match outcome {
    Ok(code) => ExitRecord::Code { code },
    Err(refusal) => ExitRecord::refused(&refusal),
  };
  let id = run_dir.file_name().map_or_else(String::new, |name| name.to_string_lossy().into_owned());
  let written = if held.command_cancelled {
    run.write_exit_of_cancelled_command(&exit)
  } else {
    run.write_exit(&exit)
  };
  if let Err(error) = written {
    supervisor_after_end(&id, &format!("cannot write the end of {}: {error}", run_dir.display()));
  }
  panics_reach_the_agent_log(&id);
  drop(lock);
  if let Some(spec) = spec {
    if !spec.no_repo {
      give_back(home, repo, &spec);
    }
    if let Err(error) = ram_tmp::remove_run(home, &spec.run) {
      supervisor_after_end(&spec.run, &format!("cannot remove the TMPDIR of the run on the RAM disk: {error}"));
    }
    if let Err(error) = objects::remove_tree(&run) {
      supervisor_after_end(&spec.run, &format!("cannot remove the files of the artifact set of the run: {error}"));
    }
    // a heavy run gives its cores back, a run that is not heavy takes its live cores out
    leave_turn(home, &spec.run);
  }
}

/// The heavy run `run` leaves the heavy turn of the host after its give-back: it gives the turn back, or its ticket
/// leaves the queue. A signal does not cut it
fn leave_turn(home: &Home, run: &str) {
  match turn::leave(home, run) {
    Ok(true) => supervisor_after_end(run, "gave the heavy turn of the host back"),
    Ok(false) => {}
    Err(refusal) => supervisor_after_end(
      run,
      &format!("cannot leave the heavy turn of the host: {refusal}; the next heavy run takes it once this process is gone"),
    ),
  }
}

/// Writes the end of a run whose supervisor cannot find its home: the run then ends at once
pub fn refuse_run(run_dir: &Path, refusal: &Refusal) {
  let _ = RunDir::new(run_dir.to_path_buf()).write_exit(&ExitRecord::refused(refusal));
}

/// Gives back the host slot of the run, or takes the run out of the queue when it got none. A signal does not cut it
fn give_back(home: &Home, repo: Option<Repository>, spec: &RunSpec) {
  let say = |message: &str| supervisor_after_end(&spec.run, message);
  let repo = match repo.map_or_else(|| Repository::open(home, home.expand(&spec.repo)), Ok) {
    Ok(repo) => repo,
    Err(refusal) => {
      say(&format!("cannot give the slot of the run back: {refusal}"));
      return;
    }
  };
  match slots::give_back(&repo, &spec.run) {
    Ok(gave_back) => {
      if let Some(n) = gave_back.n {
        say(&format!("gave back the slot {n}, {} process(es) of the run stopped", gave_back.stopped));
        if !gave_back.quarantined.is_empty() {
          say(&format!("the slot {n} stays in quarantine while these work in it: {}", gave_back.quarantined.join(", ")));
        }
      }
      if let Some(deleted) = &gave_back.deleted_ref {
        say(&format!("deleted {deleted}"));
      }
      if let Some(lock) = &gave_back.maintenance_start.lock {
        let hours = lock.age.as_secs() / 3600;
        say(&match lock.state {
          MaintenanceLockState::Removed => format!("removed {}: no process owned it for {hours} h", lock.path),
          MaintenanceLockState::Kept => format!("no git maintenance started: a process may own {}, {hours} h old", lock.path),
          MaintenanceLockState::Unchecked => format!("no git maintenance started: cannot tell who owns {}, {hours} h old", lock.path),
        });
      }
      if gave_back.maintenance_start.started {
        say("started the git maintenance of the repository");
      }
    }
    Err(refusal) => say(&format!("cannot give the slot of the run back: {refusal}")),
  }
}

/// The flock of the run: the inherited descriptor, which the command must not inherit in turn, or a new one
fn adopt_lock(run: &RunDir, descriptor: Option<RawFd>) -> io::Result<File> {
  let Some(descriptor) = descriptor else {
    let file = open_private(&run.lock_path())?;
    return if try_flock(&file)? {
      Ok(file)
    } else {
      Err(io::Error::other("another supervisor holds the run"))
    };
  };
  sys::adopt_descriptor(descriptor)
}

/// What the cleanup and the end of a run need from its steps: the fingerprints of the prepare steps of its slot, and
/// whether the supervisor sent its command group the SIGINT of a cancel or a stop signal, for `exit.json`
#[derive(Default)]
struct Held {
  prepared: Option<Prepared>,
  command_cancelled: bool,
}

fn run_to_end(home: &Home, run: &RunDir, repo: &mut Option<Repository>, held: &mut Held) -> Result<i32, Refusal> {
  let spec = run
    .spec()
    .map_err(|error| Refusal::new(Code::AgentError, format!("cannot read the spec of the run: {error}")))?;
  let log = match EventLog::open(&run.events_path()) {
    Ok(log) => Arc::new(log),
    Err(error) => return Err(Refusal::new(Code::AgentError, format!("cannot open the log of the run: {error}"))),
  };
  let opened = if spec.no_repo {
    Ok(None)
  } else {
    Repository::open(home, home.expand(&spec.repo)).map(|opened| Some(&*repo.insert(opened)))
  };
  let outcome = match opened {
    Ok(opened) => {
      let stop = || sys::stop_signalled() || run.cancel_requested();
      // without its own binary the agent cannot ask the login shell, and a run gets the environment of the agent
      let exe = std::env::current_exe().ok();
      let context = Context {
        home,
        exe: exe.as_deref(),
        spec: &spec,
        run,
        repo: opened,
        log: &log,
      };
      let outcome = panic::catch_unwind(AssertUnwindSafe(|| steps(&context, &stop, held)))
        .unwrap_or_else(|payload| Err(Refusal::new(Code::AgentError, format!("the supervisor failed: {}", panic_text(&*payload)))));
      if let Some(prepared) = &held.prepared
        && let Err(error) = prepared.save()
      {
        context.say(&format!("cannot keep the fingerprints of the prepare steps of the slot: {error}"));
      }
      let limited = matches!(&outcome, Err(refusal) if refusal.code == Code::LightTimeout);
      if spec.background.is_some() {
        background::end_run(&spec.run, &mut |line| context.say(line));
      } else {
        end_or_name_detached(&context, limited || stop());
      }
      outcome
    }
    Err(refusal) => Err(refusal),
  };
  log.close();
  outcome
}

/// The processes that the command detached and that still live, by the run that their environment names
/// (`lease_pool::host_marks`), before `exit.json`. With `end`, for a run that a cancel, a stop signal or its limit ended,
/// they end too. Else they go on: the run ends with the exit of its command and never waits for them, its log names
/// them, and a cancel of the ended run ends them (`run_requests`); the give-back ends the ones that work in the slot
fn end_or_name_detached(context: &Context<'_>, end: bool) {
  let run = &context.spec.run;
  if end {
    if let Some(line) = marked_line(&host_marks::end(run, tuning::group_term_wait())) {
      context.say(&line);
    }
    return;
  }
  let living: Vec<_> = host_marks::living(run, &mut host_marks::Marks::default())
    .iter()
    .map(lease_pool::host_slots::HostProcess::of)
    .collect();
  if !living.is_empty() {
    let slot = if context.repo.is_some() {
      "the give-back ends the ones that work in the slot, and "
    } else {
      ""
    };
    context.say(&format!(
      "{} detached process(es) of the run go on after its command: {}; {slot}`brd-host cancel` of the run ends them",
      living.len(),
      host_marks::describe(&living)
    ));
  }
}

/// What the end of the detached processes of a run did: "ended 1 detached process(es) of the run: 4242 (indexer)";
/// `None` when it had none
pub(crate) fn marked_line(ended: &host_marks::Ended) -> Option<String> {
  let of = |what: &str, processes: &[lease_pool::host_slots::HostProcess]| (!processes.is_empty()).then(|| format!("{what}: {}", host_marks::describe(processes)));
  let lines: Vec<String> = [
    of(&format!("ended {} detached process(es) of the run", ended.ended.len()), &ended.ended),
    of(&format!("could not end {} detached process(es) of the run", ended.left.len()), &ended.left),
  ]
  .into_iter()
  .flatten()
  .collect();
  (!lines.is_empty()).then(|| lines.join("; "))
}

/// What the steps of a run share
struct Context<'a> {
  home: &'a Home,
  /// The binary of the agent, which the login shell runs for `dump-env`
  exe: Option<&'a Path>,
  spec: &'a RunSpec,
  run: &'a RunDir,
  repo: Option<&'a Repository>,
  log: &'a Arc<EventLog>,
}

impl Context<'_> {
  fn say(&self, message: &str) {
    self.log.line(Stream::Stderr, &format!("{SAY}{message}"));
  }
}

/// How the command of a run starts, from the prepare step
struct Launch {
  env: BTreeMap<OsString, OsString>,
  /// The niceness of the spec; the commands get the agent's own when that is higher (`child_niceness`)
  nice: Option<u8>,
  /// The outputs of `[host]`, when the client asked for them
  outputs: Vec<String>,
  /// The tree of the slot before the command, when the client asked for the changes
  before: Option<String>,
  /// The login environment of the run, for its first line
  login: Option<LoginEnv>,
  /// The git of the command, for its first line: `git 2.56.0`
  git: String,
}

/// What either preparation path (`prepare_repo_run` or `prepare_no_repo_run`) produces for the shared execution pipeline
struct PreparedWork {
  dir: PathBuf,
  launch: Launch,
  /// The slot number for repo runs; `None` for `--no-repo` runs
  slot_number: Option<u16>,
}

fn steps(context: &Context<'_>, stop: &dyn Fn() -> bool, held: &mut Held) -> Result<i32, Refusal> {
  let (spec, run) = (context.spec, context.run);
  let stage = run.stage_path();
  private_dir(&stage).map_err(|error| Refusal::new(Code::AgentError, format!("cannot make {}: {error}", stage.display())))?;
  let mut phases = Phases { run, ended: Vec::new() };

  // a limit of 0 since the start: the run holds no cores for a slot that never comes
  if let Some(repo) = context.repo {
    slots::refuse_without_slots(repo)?;
  }
  // the files of the client before the heavy turn and the slot: their upload holds no cores and no slot
  if let Some(set) = &spec.artifacts {
    if !take_files(context, &mut phases, stop)? {
      return Ok(INTERRUPTED);
    }
    let limits = objects::WaitLimits {
      deadline: tuning::objects_wait(),
      stall: tuning::objects_stall(),
    };
    let mut say = |message: &str| context.say(message);
    if !phases.time("artifacts", || objects::lay_out(context.home, run, set, limits, stop, &mut say, tuning::pack_wait_say()))? {
      return Ok(INTERRUPTED);
    }
    leave_turn(context.home, &spec.run);
  }
  if spec.heavy && !take_turn(context, &mut phases, stop)? {
    return Ok(INTERRUPTED);
  }
  if !spec.heavy && !wait_for_measurement(context, &mut phases, stop)? {
    return Ok(INTERRUPTED);
  }
  // the start of a run of a member that takes runs only at once answers once it reads this
  if spec.admit_now
    && let Err(error) = admit::mark_admitted(run)
  {
    supervisor(&format!("cannot mark the run {} admitted: {error}", spec.run));
  }
  let work = match context.repo {
    Some(repo) => prepare_repo_run(context, repo, &mut phases, stop, held)?,
    None => prepare_no_repo_run(context, &mut phases, stop)?,
  };
  let Some(PreparedWork { dir, launch, slot_number }) = work else {
    return Ok(INTERRUPTED);
  };
  if stop() {
    return Ok(INTERRUPTED);
  }
  let before: Vec<BTreeSet<OsString>> = spec.fetch.iter().map(|entry| entries(&dir.join(entry))).collect();
  context.say(&start_line(&dir, slot_number, &launch));
  if let Some(warning) = run_git::login_shell_warning(&spec.command, &launch.git, cfg!(target_os = "macos")) {
    context.say(&warning);
  }
  let repo = context.repo.map_or_else(String::new, |repo| repo.path.display().to_string());
  // the phase `measure`: the cores of the host and the first look at the Bazel servers of the slot before the command,
  // the last sample and the record of the measure after it, so a volume that hangs them shows in the phases
  let measure_started = Instant::now();
  let of = turn_run(context, &repo);
  let mut sampler = Sampler::start(&dir, tuning::sample_every()).of_run(&spec.run);
  let measured_before = measure_started.elapsed();
  let mut sampled_group = 0;
  let mut on_poll = |group: u32| {
    sampled_group = group;
    if sampler.is_due() {
      let live = sampler.sample(group);
      sampler.note_host(lease_pool::host_turn::host_busy_now(&context.home.heavy_dir()));
      if let Err(error) = run.write_cores(sampler.file()) {
        supervisor(&format!("cannot write the cores of the run {}: {error}", spec.run));
      }
      if let Err(refusal) = turn::note_use(context.home, &of, live) {
        supervisor(&format!("run {}: {refusal}", spec.run));
      }
    }
  };
  // a run that is not heavy is in `light` of the turn for the time of its command, from its start, not its first sample:
  // an exclusive run waits until no run is in its command
  if !spec.heavy
    && let Err(refusal) = turn::note_use(context.home, &of, Cores(0))
  {
    supervisor(&format!("run {}: {refusal}", spec.run));
  }
  // a run that is not heavy holds its slot without the heavy turn, so its command has a limit
  let limit = (!spec.heavy && spec.background.is_none()).then(tuning::light_max);
  let (group, line) = background::group_for(spec)?;
  if let Some(line) = line {
    context.say(&line);
  }
  let ran = phases.time("command", || {
    run_group(&spec.command, &dir, &launch, context.log, (stop, limit), (Stream::Stdout, group.as_ref()), &mut on_poll)
  });
  // the command may exit with any code after the SIGINT of a cancel (Bazel 8, 137 after the SIGKILL): the end says it,
  // and a cancel that came after the command exited, while its group ended, interrupted nothing
  let interrupted = ran.as_ref().ok().and_then(|end| end.interrupted);
  held.command_cancelled = interrupted == Some(Interrupt::Stop);
  let over = match interrupted {
    Some(Interrupt::Limit(limit)) => Some(limit),
    _ => None,
  };
  let measure_ended = Instant::now();
  // a run passed only by an exit 0 of its command that no cancel ended: the walls of the passed runs tell a short command
  measure_end(
    context,
    &of,
    &mut sampler,
    sampled_group,
    matches!(ran, Ok(GroupEnd { code: 0, interrupted: None })) && !stop(),
  );
  if !spec.heavy
    && let Err(refusal) = turn::leave(context.home, &spec.run)
  {
    supervisor(&format!("run {}: {refusal}", spec.run));
  }
  phases.record("measure", measured_before + measure_ended.elapsed());
  let code = ran?.code;
  for error in phases.time("stage", || stage_run(context, &dir, &launch, &before)) {
    context.say(&error);
  }
  match over {
    Some(limit) => Err(Refusal::new(Code::LightTimeout, light_timeout_message(&spec.run, limit, code))),
    None => Ok(code),
  }
}

/// Repository run preparation: lend slot, wait for pack, checkout commit, and run `[host]` prepare steps
fn prepare_repo_run(context: &Context<'_>, repo: &Repository, phases: &mut Phases<'_>, stop: &dyn Fn() -> bool, held: &mut Held) -> Result<Option<PreparedWork>, Refusal> {
  let (spec, run) = (context.spec, context.run);
  let Some(lent) = take_slot(context, repo, phases, stop)? else {
    return Ok(None);
  };
  if let Some(choice) = lent.choice {
    let record = SlotRecord {
      n: lent.n,
      choice,
      waited: lent.waited,
      cleaned: lent.cleaned,
      missed: lent.missed,
      pinned: lent.pinned,
      yielded_idle_ms: lent.yielded.as_ref().map(|pin| pin.idle_ms),
    };
    if let Err(error) = run.write_slot(record) {
      supervisor(&format!("cannot write the slot of the run {}: {error}", spec.run));
    }
  }
  let slot = PathBuf::from(&lent.path);
  held.prepared = Some(Prepared::load(&context.home.slots_dir(), &lent.lease_id, lent.generation));
  if stop() {
    return Ok(None);
  }
  let limits = PackLimits {
    deadline: tuning::pack_wait(),
    stall: tuning::pack_stall(),
  };
  let has = |commit: &str| repo.has_commit(commit);
  let mut say = |message: &str| context.say(message);
  if !phases.time("pack_wait", || wait_for_pack(run, &repo.path, spec, limits, stop, &mut say, &has))? {
    return Ok(None);
  }
  match phases.time("checkout", || slots::checkout(repo, &spec.run, &spec.commit)) {
    Ok(checked_out) => {
      if let SlotCheckout::Forced(why) = checked_out.moved {
        context.say(&format!("checked out with a scan of every file, because git refused the diff: {why}"));
      }
    }
    Err(_) if stop() => return Ok(None),
    Err(refusal) => {
      return Err(Refusal::new(
        refusal.code,
        format!("cannot check out {} in {}: {}", spec.commit, slot.display(), refusal.message),
      ));
    }
  }
  if stop() {
    return Ok(None);
  }
  let launch = match phases.time("prepare", || prepare_slot(context, repo, &slot, stop, held)) {
    Ok(Some(launch)) => launch,
    Ok(None) => return Ok(None),
    Err(_) if stop() => return Ok(None),
    Err(refusal) => return Err(refusal),
  };
  let slot_number = Some(run_env::slot_number(&slot));
  Ok(Some(PreparedWork { dir: slot, launch, slot_number }))
}

/// No-repo run preparation: resolve `cwd` (default `~`) and build `Launch` with the host login environment
fn prepare_no_repo_run(context: &Context<'_>, phases: &mut Phases<'_>, stop: &dyn Fn() -> bool) -> Result<Option<PreparedWork>, Refusal> {
  if stop() {
    return Ok(None);
  }
  phases.time("prepare", || {
    let dir = crate::run_requests::resolve_no_repo_cwd(context.home, context.spec.cwd.as_deref())?;
    let config = RepoConfig::default();
    let login = context
      .exe
      .and_then(|exe| login_env::for_run(context.home, exe, login_env::MAX_AGE, &mut |line| context.say(line)));
    let mut base = login_env::applied(login.as_ref());
    let git = match run_git::for_run() {
      Ok(host_git) => {
        if let Some(git_dir) = &host_git.dir {
          let path = base.get(std::ffi::OsStr::new("PATH")).cloned().unwrap_or_default();
          base.insert(OsString::from("PATH"), with_first(&path, git_dir));
        }
        format!("git {}", host_git.version)
      }
      Err(_) => "no git".to_owned(),
    };
    let env = run_env::run_env(base, &config.env, context.home, context.spec, &dir, &run_env::OfHost::default())?;
    let launch = Launch {
      env,
      nice: context.spec.nice,
      outputs: Vec::new(),
      before: None,
      login,
      git,
    };
    Ok(Some(PreparedWork { dir, launch, slot_number: None }))
  })
}

/// The message of the refusal `light_timeout` of the run `run`, whose command ran for `limit` and then exited with
/// `code`: what the agent did, and what a longer command is
fn light_timeout_message(run: &str, limit: Duration, code: i32) -> String {
  format!(
    "the command of run {run} ran for {}, the most a run that is not heavy holds a slot of the host: the agent interrupted it (it exited with {code}; its output is above) and gave the slot back. A longer command is a heavy run, `brd-host run --heavy` or a pattern of `heavy` in `[host]` of `.branchdeck.toml`, which takes the heavy turn and has no such limit",
    span(limit)
  )
}

/// The measure of the command of the run `of`, which ended and `passed` or not: `cores.json` of the run, its line in the
/// log, and the measures of the command, which the admissions of the heavy turn read, with its wall among the walls of
/// the passed runs of the command when it passed, which the place of a short run in the heavy queue reads. A starved
/// command adds neither, and its log says why (`lease_pool::host_cores::starved`)
fn measure_end(context: &Context<'_>, of: &turn::TurnRun<'_>, sampler: &mut Sampler, group: u32, passed: bool) {
  let (file, kept) = turn::end_measure(context.home, of, sampler, (group, passed), &mut |line| context.say(line));
  if let Err(error) = context.run.write_cores(&file) {
    supervisor(&format!("cannot write the cores of the run {}: {error}", of.run));
  }
  if let Err(refusal) = kept {
    supervisor(&format!("run {}: {refusal}", of.run));
  }
}

/// Lets the client send the files of the artifact set once no measurement holds or drains the host: the network, the
/// SHA-256 and the disk of an upload disturb it. From then to the end of the phase `artifacts` the run is in `light` of the
/// turn, so no measurement starts beside the upload; the entry comes before the look, so one of the two sees the other.
/// Answers `false` when `stop` ended the wait
fn take_files(context: &Context<'_>, phases: &mut Phases<'_>, stop: &dyn Fn() -> bool) -> Result<bool, Refusal> {
  let repo = context.repo.map_or_else(String::new, |repo| repo.path.display().to_string());
  let mut command = vec!["takes the files of its artifact set, then".to_owned()];
  command.extend(context.spec.command.iter().cloned());
  let of = turn::TurnRun {
    command: &command,
    ..turn_run(context, &repo)
  };
  loop {
    if let Err(refusal) = turn::note_use(context.home, &of, Cores(0)) {
      supervisor(&format!("run {}: {refusal}", context.spec.run));
    }
    if lease_pool::host_turn::bar(&context.home.heavy_dir(), lease_pool::host_slots::now_ms(), tuning::drain_bar()).is_none() {
      objects::mark_takes_files(context.run)?;
      return Ok(true);
    }
    leave_turn(context.home, &context.spec.run);
    if !wait_for_measurement(context, phases, stop)? {
      return Ok(false);
    }
  }
}

/// A run that is not heavy waits before its lend while an exclusive run holds the turn of the host, or drains it for at
/// most 5 min, in the phase `exclusive`, which only such a wait has: up to the wait for a slot, with its line at once and
/// once a minute. Answers
/// `false` when a cancel ended the wait; a wait whose time is up refuses with `slot_timeout`
fn wait_for_measurement(context: &Context<'_>, phases: &mut Phases<'_>, stop: &dyn Fn() -> bool) -> Result<bool, Refusal> {
  if lease_pool::host_turn::bar(&context.home.heavy_dir(), lease_pool::host_slots::now_ms(), tuning::drain_bar()).is_none() {
    return Ok(true);
  }
  if context.spec.admit_now {
    return Err(admit::busy("a measurement holds or drains it"));
  }
  let started = Instant::now();
  let waited = phases.time("exclusive", || {
    turn::wait_for_measurement(context.home, &context.spec.run, SLOT_WAIT, stop, &mut |line| context.say(line))
  });
  match waited {
    None => Ok(false),
    Some(true) => {
      if started.elapsed() >= Duration::from_secs(1) {
        context.say(&format!("the measurement bars this run no more after {} s; it starts", started.elapsed().as_secs()));
      }
      Ok(true)
    }
    Some(false) => Err(Refusal::new(
      Code::SlotTimeout,
      format!(
        "a measurement held the host for {} min, so this run got no slot: run it again later",
        SLOT_WAIT.as_secs() / 60
      ),
    )),
  }
}

/// The run of `context` as the heavy turn knows it, of the main repository `repo`
fn turn_run<'a>(context: &'a Context<'_>, repo: &'a str) -> turn::TurnRun<'a> {
  let spec = context.spec;
  let shares = host_shares_of(context.repo);
  let (cores, assumed) = (shares.cores, shares.assumed);
  turn::TurnRun {
    run: &spec.run,
    repo,
    affinity: &spec.affinity,
    command: &spec.command,
    cores,
    assumed,
    exclusive: spec.exclusive,
    fetch: &spec.fetch,
    measure_as: spec.measure_as.as_deref(),
    group: spec.group.as_deref(),
    priority: spec.priority.map(turn::priority_of),
    commit: &spec.commit,
    lane: shares.lane_of(spec.measure_as.as_deref()),
    here: false,
    background: spec.background.is_some(),
  }
}

/// The cores of the host that the heavy runs share, `BD_HOST_TEST_CORES`, else `branchdeck.hostCores` of the config of
/// the repository (its global config, as a host is one machine), else the cores that the system counts, and the cores
/// the heavy turn assumes of a run without a measure (`lease_pool::host_turn::Expectation::Assumed`): `branchdeck.hostUnmeasuredCores` of the config of the
/// repository, a number of cores such as `8` or `7.5`, below the cores of the host, else half of them, and the lane of
/// the host ([`HostShares::lane_of`]). One read of the config for all
pub(crate) fn host_shares(repo: &Repository) -> HostShares {
  host_shares_of(Some(repo))
}

fn host_shares_of(repo: Option<&Repository>) -> HostShares {
  let config = repo.and_then(|repo| git_ops::lease_slot::lease_config(&repo.git, &repo.dirs.top_level).ok());
  let cores = tuning::cores().unwrap_or_else(|| {
    config
      .as_ref()
      .and_then(|config| config.host_cores.as_deref())
      .and_then(|cores| cores.trim().parse::<u32>().ok())
      .filter(|cores| *cores > 0)
      .unwrap_or_else(|| thread::available_parallelism().map_or(1, |cores| u32::try_from(cores.get()).unwrap_or(u32::MAX)))
  });
  let lane_classes = config.as_ref().and_then(|config| config.host_lane_classes.clone());
  let lane_cores = lane_cores_of(config.as_ref().and_then(|config| config.host_lane_cores.as_deref()), cores);
  let shares = |assumed| HostShares {
    cores,
    assumed,
    lane_classes,
    lane_cores,
  };
  if let Some(assumed) = tuning::unmeasured_cores() {
    return shares(tenths(assumed).filter(|assumed| *assumed < Cores::whole(cores)).unwrap_or_default());
  }
  let assumed = config
    .as_ref()
    .and_then(|config| config.host_unmeasured_cores.as_deref())
    .and_then(|assumed| assumed.trim().parse::<f64>().ok())
    .and_then(tenths)
    .filter(|assumed| assumed.0 > 0 && *assumed < Cores::whole(cores))
    .unwrap_or_else(|| Cores(Cores::whole(cores).0 / 2));
  shares(assumed)
}

/// What the heavy runs of a host share, by its config ([`host_shares`])
pub(crate) struct HostShares {
  /// The cores of the host that the heavy runs share
  pub(crate) cores: u32,
  /// The cores the heavy turn assumes of a run without a measure
  pub(crate) assumed: Cores,
  /// `branchdeck.hostLaneClasses`: the classes of measures of the runs of the lane
  lane_classes: Option<String>,
  /// `branchdeck.hostLaneCores`: the cores past the host that a run of the lane may take beside the holders, 0 when it
  /// names no number
  lane_cores: Cores,
}

impl HostShares {
  /// The cores past the host that a run of the class of measures `measure_as` may take as a run of the lane
  /// (`lease_pool::host_turn::TurnEntry::lane`), `None` for a run of no lane: one whose class no pattern of
  /// `branchdeck.hostLaneClasses` matches (`host_link::heavy::is_lane_class`)
  pub(crate) fn lane_of(&self, measure_as: Option<&str>) -> Option<Cores> {
    let classes = self.lane_classes.as_deref()?;
    is_lane_class(classes, measure_as).then_some(self.lane_cores)
  }
}

/// The tenths of cores of a number of cores, `None` for one out of range
/// `branchdeck.hostLaneCores` as written (`setting`) on a host of `cores` cores: a number of cores, at most one core
/// below the host, so a run of the lane never takes twice the host beside the holders; 0 when it names no number
fn lane_cores_of(setting: Option<&str>, cores: u32) -> Cores {
  setting
    .and_then(|lane| lane.trim().parse::<f64>().ok())
    .and_then(tenths)
    .map_or_else(Cores::default, |lane| lane.min(Cores(Cores::whole(cores).0.saturating_sub(10))))
}

fn tenths(cores: f64) -> Option<Cores> {
  let tenths = (cores * 10.0).round();
  (tenths.is_finite() && tenths >= 0.0 && tenths <= f64::from(u32::MAX)).then(|| {
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a finite number of tenths in the range of u32, as checked")]
    let tenths = tenths as u32;
    Cores(tenths)
  })
}

/// The jobs of each command of the host: `branchdeck.hostJobs` of the config of the repository (its global config, as a
/// host is one machine), `None` when it names no count above 0
pub(crate) fn host_jobs(config: Option<&LeaseConfig>) -> Option<u32> {
  config
    .and_then(|config| config.host_jobs.as_deref())
    .and_then(|jobs| jobs.trim().parse::<u32>().ok())
    .filter(|jobs| *jobs > 0)
}

/// The `TMPDIR` of the run on the RAM disk of `branchdeck.hostRamDisk` of the config of the repository (its global
/// config), after its line in the log of the run; `None` without the key, or after the line of why the run keeps its
/// `TMPDIR`
fn host_tmp(context: &Context<'_>, config: Option<&LeaseConfig>) -> Option<PathBuf> {
  let setting = config.and_then(|config| config.host_ram_disk.as_deref());
  match ram_tmp::for_run(context.home, setting, &context.spec.run)? {
    Ok((dir, line)) => {
      context.say(&line);
      Some(dir)
    }
    Err(line) => {
      context.say(&line);
      None
    }
  }
}

/// Takes the heavy turn of the host for a heavy run, in the phase `heavy`: at once when no other heavy run holds it or
/// waits before it, else after a wait whose line goes to the log at once and once a minute, with the time left. The
/// wait lasts while a client is in contact with the run: up to `tuning::heavy_wait` (2 h) from its start or from the
/// last contact of a client (`RunDir::note_contact`: a follow, a watch or a `Runs` of the run), whichever is later, so
/// a run whose client waits for it never ends by the time it waited. A wait that ends in the queue refuses with
/// `abandoned`, as no client was in contact for 2 h; one that a later run of the
/// same checkout and command superseded with `superseded`, one that its checkout withdrew with `withdrawn`. A run of
/// `RunSpec::admit_now` takes it in one look, without
/// a wait and its lines, or refuses with `busy`, its ticket out of the queue at once. Answers `false` when a cancel
/// ended the wait; the end of the run takes it out of the queue then
fn take_turn(context: &Context<'_>, phases: &mut Phases<'_>, stop: &dyn Fn() -> bool) -> Result<bool, Refusal> {
  let spec = context.spec;
  let started = Instant::now();
  let started_ms = epoch_ms(SystemTime::now());
  let patience = if spec.admit_now { Duration::ZERO } else { tuning::heavy_wait() };
  let until = || {
    let contact = context.run.last_contact_ms().unwrap_or(started_ms).max(started_ms);
    started + Duration::from_millis(contact - started_ms) + patience
  };
  let repo = context.repo.map_or_else(String::new, |repo| repo.path.display().to_string());
  let of = turn_run(context, &repo);
  // each look of the wait also looks where the run waits, for its `queue.json`
  let queue = std::cell::RefCell::new(crate::history::QueueWatch::start(context.home, &of));
  let stop_and_look = || {
    queue.borrow_mut().look();
    stop()
  };
  let taken = phases.time("heavy", || {
    turn::take(context.home, &of, &until, &stop_and_look, &mut |line| {
      if !spec.admit_now {
        context.say(line);
      }
    })
  });
  queue.into_inner().finish(context.run);
  let waited = started.elapsed();
  if spec.admit_now
    && let Some(why) = match &taken {
      Ok(Some(TurnAnswer::Queued(queue))) => Some(format!("its heavy turn has no room for it now: {}", turn::timeout_line(spec, queue, waited))),
      Err(refusal) => Some(refusal.message.clone()),
      _ => None,
    }
  {
    leave_turn(context.home, &spec.run);
    return Err(admit::busy(&why));
  }
  match taken {
    Err(_) | Ok(None) if stop() => Ok(false),
    Ok(None) => Ok(false),
    Ok(Some(answer @ (TurnAnswer::Taken | TurnAnswer::Passed { .. }))) => {
      let past = match &answer {
        TurnAnswer::Passed { exclusive } => Some(exclusive),
        _ => None,
      };
      let busy = lease_pool::host_turn::host_busy_now(&context.home.heavy_dir());
      if let Some(line) = turn::took_line(waited, busy, of.cores, past) {
        context.say(&line);
      }
      Ok(true)
    }
    Ok(Some(TurnAnswer::Queued(queue))) => Err(Refusal::new(Code::Abandoned, turn::abandoned_message(spec, &queue, patience, waited))),
    Ok(Some(TurnAnswer::Superseded { by })) => Err(Refusal::new(Code::Superseded, turn::superseded_message(&spec.run, &by))),
    Ok(Some(TurnAnswer::Withdrawn { withdrawal })) => Err(Refusal::new(Code::Withdrawn, turn::withdrawn_message(&spec.run, withdrawal.as_ref()))),
    Err(refusal) => Err(refusal),
  }
}

/// Lends a host slot for the run, in the phases `git` and `slot`. A first lend answers at once. A lend that queues
/// because Homebrew upgrades the git of the host says so, and waits in the phase `git` with lends of [`GIT_POLL`] up to
/// [`GIT_WAIT`]. Then one wait of up to an hour for the slot: the queue lines go to the log of the run once a minute,
/// and a wait that ends in the queue refuses with `slot_timeout`. A git below its floor refuses with `old_git`. Answers
/// `None` when a cancel ended the wait; the give-back at the end takes the run out of the queue then
fn take_slot(context: &Context<'_>, repo: &Repository, phases: &mut Phases<'_>, stop: &dyn Fn() -> bool) -> Result<Option<Lend>, Refusal> {
  let started = Instant::now();
  let first = lend(context, repo, None, stop);
  if !matches!(first, Ok(Some(LendAnswer::Queued(_)))) {
    phases.record("slot", started.elapsed());
  }
  let mut queued = match first? {
    None => return Ok(None),
    Some(LendAnswer::Lent(lent)) => return Ok(Some(said_lent(context, repo, lent))),
    Some(LendAnswer::Queued(queued)) => queued,
  };
  // a run of a pin waits for the slot of its lease alone, and says why at once
  if queued.pinned.is_some() {
    context.say(&slots::waiting_line(&queued, repo));
  }
  let git_waited = queued.git_upgrading.is_some();
  if let Some(command) = queued.git_upgrading.clone() {
    context.say(&format!("waiting for the upgrade of git on the host: `{command}` runs once no host slot is lent"));
    let upgrading = Instant::now();
    let waited = phases.time("git", || {
      while queued.git_upgrading.is_some() && upgrading.elapsed() < GIT_WAIT {
        match lend(context, repo, Some(GIT_POLL), stop)? {
          None => return Ok(None),
          Some(LendAnswer::Lent(lent)) => return Ok(Some(lent)),
          Some(LendAnswer::Queued(next)) => queued = next,
        }
      }
      Ok::<_, Refusal>(None)
    })?;
    if let Some(lent) = waited {
      phases.record("slot", Duration::ZERO);
      return Ok(Some(said_lent(context, repo, lent)));
    }
    if stop() {
      return Ok(None);
    }
  }
  let slot = Instant::now();
  let mut waited = lend(context, repo, Some(SLOT_WAIT), stop);
  // the slot of the pin is lent to another run of the lease, such as its gate: the run waits for it as long as it runs,
  // one series in one warm tree, rather than end with `slot_timeout` behind its own gate
  while let Ok(Some(LendAnswer::Queued(Queued {
    pinned: Some(PinnedWait { holder: Some(_), .. }),
    ..
  }))) = &waited
  {
    waited = lend(context, repo, Some(SLOT_WAIT), stop);
  }
  phases.record("slot", if git_waited { slot.elapsed() } else { started.elapsed() });
  match waited? {
    None => Ok(None),
    Some(LendAnswer::Lent(lent)) => Ok(Some(said_lent(context, repo, lent))),
    Some(LendAnswer::Queued(queued)) => Err(Refusal::new(
      Code::SlotTimeout,
      format!("no host slot for {} s; giving up: {}", SLOT_WAIT.as_secs(), slots::waiting_line(&queued, repo)),
    )),
  }
}

/// The lent slot, after its line in the log of the run
fn said_lent(context: &Context<'_>, repo: &Repository, lent: Lend) -> Lend {
  context.say(&slots::lent_line(&lent, repo, epoch_ms(SystemTime::now())));
  lent
}

/// One lend of the run, with a wait of `wait`. Answers `None` when a cancel ended it
fn lend(context: &Context<'_>, repo: &Repository, wait: Option<Duration>, stop: &dyn Fn() -> bool) -> Result<Option<LendAnswer>, Refusal> {
  let spec = context.spec;
  match slots::lend(repo, (&spec.run, &spec.affinity, spec.pin.as_deref()), wait, stop, &mut |line| context.say(line)) {
    Err(_) if stop() => Ok(None),
    other => other,
  }
}

/// `[host]` of `.branchdeck.toml` of `commit`, else the default. A file that does not parse
/// refuses with `bad_config`
fn read_config(repo: &Repository, commit: &str) -> Result<RepoConfig, Refusal> {
  read_commit_config(|file| {
    repo
      .show(commit, Some(file), &[])
      .map(|shown| shown.blob.map(|blob| blob.text))
      .map_err(|refusal| Refusal::new(Code::BadConfig, format!("cannot read {file} of {commit}: {}", refusal.message)))
  })
  .map_err(|error| match error {
    ReadError::Read(refusal) => refusal,
    ReadError::Config(error) => Refusal::new(Code::BadConfig, error.to_string()),
  })
}

/// The prepare step of a run: the config of the commit, the environment, the prepare steps, and for a client that asks
/// for them the removal of the outputs and the tree before the command. Answers `None` when a cancel ended it
fn prepare_slot(context: &Context<'_>, repo: &Repository, slot: &Path, stop: &dyn Fn() -> bool, held: &mut Held) -> Result<Option<Launch>, Refusal> {
  let spec = context.spec;
  let config = read_config(repo, &spec.commit)?;
  let login = context
    .exe
    .and_then(|exe| login_env::for_run(context.home, exe, login_env::MAX_AGE, &mut |line| context.say(line)));
  let mut base = login_env::applied(login.as_ref());
  let host_git = run_git::for_run()?;
  if let Some(dir) = &host_git.dir {
    let path = base.get(std::ffi::OsStr::new("PATH")).cloned().unwrap_or_default();
    base.insert(OsString::from("PATH"), with_first(&path, dir));
  }
  let host_config = git_ops::lease_slot::lease_config(&repo.git, &repo.dirs.top_level).ok();
  let tmp = host_tmp(context, host_config.as_ref());
  let host = run_env::OfHost {
    jobs: host_jobs(host_config.as_ref()),
    tmp: tmp.as_deref(),
  };
  let env = run_env::run_env(base, &config.env, context.home, spec, slot, &host)?;
  let launch = Launch {
    env,
    nice: spec.nice,
    outputs: if spec.outputs { config.outputs.clone() } else { Vec::new() },
    before: None,
    login,
    git: format!("git {}", host_git.version),
  };
  let Some(prepared) = held.prepared.as_mut() else {
    return Err(Refusal::new(Code::AgentError, "the prepare step has no slot"));
  };
  for step in &config.prepare {
    if stop() {
      return Ok(None);
    }
    let ids = if step.inputs.is_empty() {
      Vec::new()
    } else {
      repo
        .show(&spec.commit, None, &step.inputs)
        .map_err(|refusal| Refusal::new(Code::AgentError, format!("cannot read the inputs of the prepare step {:?}: {}", step.name, refusal.message)))?
        .ids
    };
    let fingerprint = prepare::fingerprint(step, &ids);
    let Some(why) = prepare::reason(step, &fingerprint, &prepared.steps, slot) else {
      continue;
    };
    context.say(&format!("prepare: {} ({why})", step.name));
    let code = run_group(&step.run, slot, &launch, context.log, (stop, None), (Stream::Stderr, None), &mut |_| {})?.code;
    if stop() {
      return Ok(None);
    }
    if code != 0 {
      return Err(Refusal::new(
        Code::PrepareFailed,
        format!("the prepare step {:?} exited with {code}; its output is above", step.name),
      ));
    }
    prepared.steps.insert(prepare::key(step), fingerprint);
  }
  for output in &launch.outputs {
    if let Err(error) = remove_entry(&slot.join(output)) {
      context.say(&format!("cannot remove the output {output} of the last run: {error}"));
    }
  }
  let before = if spec.changes {
    let before = repo
      .snapshot(&spec.run)
      .map_err(|refusal| Refusal::new(Code::AgentError, format!("cannot scan the files of {}: {}", slot.display(), refusal.message)))?;
    Some(before)
  } else {
    None
  };
  Ok(Some(Launch { before, ..launch }))
}

/// The first line of the command: where and how it runs, with the niceness it gets, and the load of the host
fn start_line(dir: &Path, slot_number: Option<u16>, launch: &Launch) -> String {
  let load = run_env::load().map_or_else(|| "?".to_owned(), |load| format!("{load:.1}"));
  let cores = thread::available_parallelism().map_or(0, std::num::NonZero::get);
  let files = sync_utils::open_files::raise_open_files().map_or_else(|error| format!("? ({error})"), |limit| limit.to_string());
  let login = launch.login.as_ref().map_or_else(
    || "the environment of the agent".to_owned(),
    |login| format!("the login environment of {} from {} ago", login.shell, login.age_text(SystemTime::now())),
  );
  let place = slot_number.map_or_else(|| "no-repo".to_owned(), |n| format!("slot {n}"));
  format!(
    "running in {} ({place}): load {load} on {cores} cores, nice {}, {files} open files, {}, {login}",
    dir.display(),
    launch.nice.map_or_else(own_niceness, child_niceness),
    launch.git
  )
}

/// The stage step: the changes of the command, the outputs, and the new entries of the fetch directories. Answers a
/// message for each failure
fn stage_run(context: &Context<'_>, dir: &Path, launch: &Launch, before: &[BTreeSet<OsString>]) -> Vec<String> {
  let run = context.run;
  let mut errors = Vec::new();
  if let (Some(before), Some(repo)) = (&launch.before, context.repo)
    && let Err(refusal) = repo.changes(&context.spec.run, before, &run.changes_path())
  {
    errors.push(format!("cannot stage the changes of the command: {}", refusal.message));
  }
  if !launch.outputs.is_empty() {
    errors.extend(stage_outputs(dir, &launch.outputs, run));
  }
  errors.extend(stage_new_entries(dir, &context.spec.fetch, before, &run.stage_path()));
  errors
}

/// Moves each output that the command made to the outputs of the run, and records the moved ones. Answers a message for
/// each failure
fn stage_outputs(slot: &Path, outputs: &[String], run: &RunDir) -> Vec<String> {
  let mut errors = Vec::new();
  let mut staged = Vec::new();
  for output in outputs {
    let source = slot.join(output);
    if fs::symlink_metadata(&source).is_err() {
      continue;
    }
    let target = run.outputs_path().join(output);
    let moved = target.parent().map_or(Ok(()), private_dir).and_then(|()| move_entry(&source, &target));
    match moved {
      Ok(()) => staged.push(output.clone()),
      Err(error) => errors.push(format!("cannot stage the output {output}: {error}")),
    }
  }
  if let Err(error) = run.write_output_roots(&staged) {
    errors.push(format!("cannot record the outputs of the run: {error}"));
  }
  errors
}

/// The steps of a run that have ended, each with its duration
struct Phases<'a> {
  run: &'a RunDir,
  ended: Vec<Phase>,
}

impl Phases<'_> {
  /// Runs `step`, adds its duration as the phase `name` whatever its outcome, and rewrites `phases.json`
  fn time<T>(&mut self, name: &str, step: impl FnOnce() -> T) -> T {
    let started = Instant::now();
    let outcome = step();
    self.record(name, started.elapsed());
    outcome
  }

  /// Adds the phase `name` of `took`, and rewrites `phases.json`
  fn record(&mut self, name: &str, took: Duration) {
    self.ended.push(Phase {
      name: name.to_owned(),
      ms: u64::try_from(took.as_millis()).unwrap_or(u64::MAX),
    });
    if let Err(error) = self.run.write_phases(&self.ended) {
      supervisor(&format!("cannot write the phases of {}: {error}", self.run.path().display()));
    }
  }
}

/// The limits of the wait for a pack
#[derive(Clone, Copy, Debug)]
pub(crate) struct PackLimits {
  /// The whole wait
  pub(crate) deadline: Duration,
  /// The wait for the first chunk, and from each chunk to the next
  pub(crate) stall: Duration,
}

/// Waits for the pack of the run. A commit that the repository has already, as `has` answers, needs no pack, because
/// the client sends none then. Else the wait ends when the pack wrote `packed` in the run directory, after the ref of
/// the run: so the delete of the ref at the end of the run comes after it. The wait fails at the deadline of `limits`, or
/// after its stall time without a chunk, which a client that is gone sends no more. Answers `false` when `stop` ended
/// the wait. A wait longer than [`tuning::pack_wait_say`] says so once
pub(crate) fn wait_for_pack(
  run: &RunDir,
  repo: &Path,
  spec: &RunSpec,
  limits: PackLimits,
  stop: &dyn Fn() -> bool,
  say: &mut dyn FnMut(&str),
  has: &dyn Fn(&str) -> Result<bool, Refusal>,
) -> Result<bool, Refusal> {
  let look = |commit: &str| has(commit).map_err(|refusal| Refusal::new(Code::AgentError, format!("cannot look for {commit} in {}: {}", repo.display(), refusal.message)));
  if look(&spec.commit)? {
    return Ok(true);
  }
  // the watch comes before the first look, so no change between a look and a wait is lost
  let mut watch = crate::watch::Watch::new(&[run.path()]);
  let started = Instant::now();
  let started_at = SystemTime::now();
  let say_after = tuning::pack_wait_say();
  let mut said = false;
  loop {
    if run.packed() {
      return Ok(true);
    }
    if stop() {
      return Ok(false);
    }
    let quiet = run.pack_progress().map_or(started_at, |noted| noted.max(started_at)).elapsed().unwrap_or_default();
    let failure = if started.elapsed() >= limits.deadline {
      Some(format!("did not come in {} s", limits.deadline.as_secs_f64()))
    } else if quiet >= limits.stall {
      Some(format!("sent no chunk for {} s, so its client is gone", limits.stall.as_secs_f64()))
    } else {
      None
    };
    if let Some(failure) = failure {
      // a pack whose mark could not be written leaves its commit and no mark
      if look(&spec.commit)? {
        return Ok(true);
      }
      return Err(Refusal::new(
        Code::PackMissing,
        format!("the pack of the run {} {failure}, and {} is missing in {}", spec.run, spec.commit, repo.display()),
      ));
    }
    if !said && started.elapsed() > say_after {
      say(&format!("waiting for the pack of {}", spec.commit));
      said = true;
    }
    watch.wait(PACK_RECHECK.min(limits.stall).min(limits.deadline));
  }
}

/// Runs `argv` in the slot root, in its own process group, with the environment and the niceness of `launch`, and
/// answers its exit code and what interrupted it: a stop, or `limit` past its start, which gets the SIGINT, the SIGINT
/// again and the SIGKILL of a stop. The bytes of its stdout go to `events.log` as events of `stdout`, and of its stderr
/// as stderr events, each pipe a source of its own. The other processes of the group end before the answer, and every
/// process of the group `held` of a background run
fn run_group(
  argv: &[String],
  slot: &Path,
  launch: &Launch,
  log: &Arc<EventLog>,
  (stop, limit): (&dyn Fn() -> bool, Option<Duration>),
  (stdout, held): (Stream, Option<&background::RunGroup>),
  on_poll: &mut dyn FnMut(u32),
) -> Result<GroupEnd, Refusal> {
  let Some((program, arguments)) = argv.split_first() else {
    return Err(Refusal::new(Code::SpawnFailed, "the run has no command"));
  };
  let mut command = windowless_command(program);
  command
    .args(arguments)
    .current_dir(slot)
    .env_clear()
    .envs(&launch.env)
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped())
    .process_group(0);
  if let Some(nice) = launch.nice {
    set_niceness(&mut command, nice);
  }
  if let Some(held) = held {
    held
      .enter(&mut command)
      .map_err(|error| Refusal::new(Code::SpawnFailed, format!("cannot hold the processes of the run: {error}")))?;
  }
  let mut child = command
    .spawn()
    .map_err(|error| Refusal::new(Code::SpawnFailed, format!("cannot start `{program}` in {}: {error}", slot.display())))?;
  let group = child.id();
  let started = Instant::now();
  let (done, readers) = mpsc::channel();
  for (stream, pipe) in [
    (stdout, child.stdout.take().map(|pipe| Box::new(pipe) as Box<dyn Read + Send>)),
    (Stream::Stderr, child.stderr.take().map(|pipe| Box::new(pipe) as Box<dyn Read + Send>)),
  ] {
    let (log, done) = (Arc::clone(log), done.clone());
    if let Some(pipe) = pipe {
      let source = log.source();
      thread::spawn(in_current_span(move || {
        read_pieces(pipe, &mut |piece, partial| log.write(source, stream, piece, partial));
        let _ = done.send(());
      }));
    }
  }
  drop(done);

  let (grace, repeat) = (tuning::grace(), tuning::interrupt_repeat());
  let mut interrupted: Option<Interrupted> = None;
  let status = loop {
    match child.try_wait() {
      Ok(Some(status)) => break Some(status),
      Ok(None) => on_poll(group),
      Err(error) => {
        // the slot goes back with the give-back, so the command must not outlive it
        sys::signal_group(group, libc::SIGKILL);
        let _ = child.kill();
        let _ = wait_up_to(&mut child, KILL_WAIT);
        return Err(Refusal::new(Code::AgentError, format!("cannot wait for `{program}`: {error}")));
      }
    }
    let by = if interrupted.is_some() {
      None
    } else if stop() {
      Some(Interrupt::Stop)
    } else {
      limit.filter(|limit| started.elapsed() >= *limit).map(Interrupt::Limit)
    };
    if let Some(by) = by {
      if let Interrupt::Limit(limit) = by {
        log.line(
          Stream::Stderr,
          &format!("{SAY}the command ran for {}, the most of a run that is not heavy; SIGINT", span(limit)),
        );
      }
      // the programs before the SIGINT: each of them got it, so a later program of the same process did not
      let clock = start_clock();
      let reached = if clock.is_some() { programs_of_group(group) } else { HashMap::new() };
      sys::signal_group(group, libc::SIGINT);
      interrupted = Some(Interrupted {
        at: Instant::now(),
        clock,
        reached,
        looks: 0,
        by,
      });
    }
    if let Some(interrupt) = interrupted.as_mut()
      && let Some(clock) = interrupt.clock
      && interrupt.at.elapsed() >= repeat * (interrupt.looks + 1)
    {
      interrupt.looks += 1;
      interrupt_again(group, clock, interrupt.looks == 1, &mut interrupt.reached, log);
    }
    if interrupted.as_ref().is_some_and(|interrupt| interrupt.at.elapsed() >= grace) {
      log.line(Stream::Stderr, &format!("{SAY}the command did not end {} ms after SIGINT; SIGKILL", grace.as_millis()));
      sys::signal_group(group, libc::SIGKILL);
      // a command that left its group still gets the signal through its pid, which std has not reaped yet
      let _ = child.kill();
      break wait_up_to(&mut child, KILL_WAIT);
    }
    thread::sleep(POLL);
  };
  let mut say = |line: &str| log.line(Stream::Stderr, &format!("{SAY}{line}"));
  end_group(group, &mut say);
  if let Some(held) = held {
    held.end_all(&mut say);
  }
  let drained = Instant::now() + DRAIN;
  for _ in 0..2 {
    if readers.recv_timeout(drained.saturating_duration_since(Instant::now())).is_err() {
      break;
    }
  }
  Ok(GroupEnd {
    code: status.map_or(128 + libc::SIGKILL, exit_code),
    interrupted: interrupted.map(|interrupted| interrupted.by),
  })
}

/// How a command of [`run_group`] ended: its exit code, and why the supervisor sent its group a SIGINT while it ran
struct GroupEnd {
  code: i32,
  interrupted: Option<Interrupt>,
}

/// Why the supervisor interrupted a command group
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Interrupt {
  /// A cancel, or a stop signal of the supervisor
  Stop,
  /// The command ran for its limit, the one of a run that is not heavy (`tuning::light_max`)
  Limit(Duration),
}

/// The status of `child` within `deadline`, or `None`
fn wait_up_to(child: &mut Child, deadline: Duration) -> Option<ExitStatus> {
  let started = Instant::now();
  while started.elapsed() < deadline {
    if let Ok(Some(status)) = child.try_wait() {
      return Some(status);
    }
    thread::sleep(POLL);
  }
  None
}

/// The SIGINT of a cancel to the command group
struct Interrupted {
  at: Instant,
  /// When it was sent, in the unit of the start of a process (`StartClock`), so the start of a process compares with it
  /// without the rounding of the wall clock of a start on Linux; `None` where the system won't tell it: then no process
  /// gets the SIGINT again
  clock: Option<StartClock>,
  /// The program that each process of the group but the command ran when a SIGINT reached it, by its pid and start:
  /// every process of the group just before the SIGINT, then each that got it again (`interrupt_again`)
  reached: HashMap<(u32, u64), Vec<String>>,
  /// The looks at the group since the SIGINT, one each `tuning::interrupt_repeat`
  looks: u32,
  by: Interrupt,
}

/// The program of each process of the command group `group` but the command itself, by its pid and start
fn programs_of_group(group: u32) -> HashMap<(u32, u64), Vec<String>> {
  let ProcessScan::Done { processes, .. } = ProcessScan::scan() else {
    return HashMap::new();
  };
  processes
    .into_iter()
    .filter(|process| process.group == group && process.pid != group)
    .filter_map(|process| Some(((process.pid, process.started?), process.argv)))
    .collect()
}

/// Sends SIGINT again to each process of the command group `group` that never saw the SIGINT of a cancel at `since`,
/// but the command itself, and notes the program that got it in `reached`. A shell (`sh -c 'trap … INT; a; b'`) that
/// gets the SIGINT between two commands runs the next one before its trap, and a process that it forked as the signal
/// came resets the handlers that it had of the shell before its `exec`: neither process saw the SIGINT, the shell waits
/// for it, and the run would end only at the SIGKILL of the grace time. So at the `first` look, a second after the
/// SIGINT, each process that started as or after it gets one, and a process that a trap started in that second and
/// that still runs gets one too; a process that started a second or more before the SIGINT got it, and gets none
/// again. At that look and at each look after it, a second apart, a process that runs another program than the one
/// that a SIGINT reached gets one: a fork of a shell takes a SIGINT before its `exec` as the shell's own trap, which the
/// `exec` drops, and on a loaded host a fork waits more than a second for its `exec` (the fork that the first look
/// found still ran the program of the shell). The lines of the log name each
fn interrupt_again(group: u32, since: StartClock, first: bool, reached: &mut HashMap<(u32, u64), Vec<String>>, log: &EventLog) {
  let ProcessScan::Done { processes, .. } = ProcessScan::scan() else {
    return;
  };
  let (newcomers, new_programs) = to_interrupt_again(&processes, group, since, first, reached);
  for (processes, why) in [(newcomers, "started as the SIGINT came"), (new_programs, "started a program after the SIGINT reached them")] {
    let mut again = Vec::new();
    for process in processes {
      let Some(started) = process.started.filter(|started| interrupt(process.pid, *started)) else {
        continue;
      };
      reached.insert((process.pid, started), process.argv.clone());
      again.push(format!("{} ({})", process.pid, process.command_line(80)));
    }
    if !again.is_empty() {
      log.line(Stream::Stderr, &format!("{SAY}SIGINT again to the processes that {why}: {}", again.join(", ")));
    }
  }
}

/// The processes of the command group `group` that `interrupt_again` interrupts: at the `first` look the newcomers
/// (`is_newcomer`), and at each look a process whose program is another than the one that `reached` notes for it, but
/// a newcomer of the same look
fn to_interrupt_again<'a>(
  processes: &'a [ProcessInfo],
  group: u32,
  since: StartClock,
  first: bool,
  reached: &HashMap<(u32, u64), Vec<String>>,
) -> (Vec<&'a ProcessInfo>, Vec<&'a ProcessInfo>) {
  let mut newcomers = Vec::new();
  let mut new_programs = Vec::new();
  for process in processes.iter().filter(|process| process.group == group && process.pid != group) {
    if first && is_newcomer(process.pid, process.group, process.started, group, since) {
      newcomers.push(process);
    } else if let Some(started) = process.started
      && reached.get(&(process.pid, started)).is_some_and(|program| *program != process.argv)
    {
      new_programs.push(process);
    }
  }
  (newcomers, new_programs)
}

/// Whether the process `pid` of the group `of_group`, started at `started` (the unit of `since`), is a process of the
/// command group `group` that started a second before `since` or later, and not its leader. A second: a shell forks its
/// next command after a fork that it began before the signal
fn is_newcomer(pid: u32, of_group: u32, started: Option<u64>, group: u32, since: StartClock) -> bool {
  let from = since.now.saturating_sub(since.per_second);
  of_group == group && pid != group && started.is_some_and(|started| started >= from)
}

/// Ends the processes that the command left in its group: SIGTERM, then SIGKILL after [`tuning::group_term_wait`], each
/// with its line through `say`. A group that empties within [`tuning::group_settle`] counts as empty: the system can need
/// a moment to remove an ended process
pub(crate) fn end_group(group: u32, say: &mut dyn FnMut(&str)) {
  if settle(group) {
    return;
  }
  say("the command left processes in its group; SIGTERM");
  sys::signal_group(group, libc::SIGTERM);
  let (started, term_wait) = (Instant::now(), tuning::group_term_wait());
  while sys::group_alive(group) {
    if started.elapsed() >= term_wait {
      say("the processes of the group did not end after SIGTERM; SIGKILL");
      sys::signal_group(group, libc::SIGKILL);
      settle(group);
      return;
    }
    thread::sleep(POLL);
  }
}

/// Waits up to [`tuning::group_settle`] for the group to empty. Answers whether it is empty
fn settle(group: u32) -> bool {
  let (started, settle) = (Instant::now(), tuning::group_settle());
  while sys::group_alive(group) {
    if started.elapsed() >= settle {
      return false;
    }
    thread::sleep(Duration::from_millis(10));
  }
  true
}

/// The exit code of a command: its code, or 128 plus the number of the signal that ended it
pub(crate) fn exit_code(status: ExitStatus) -> i32 {
  status.code().unwrap_or_else(|| 128 + status.signal().unwrap_or(0))
}

/// Calls `piece` with the bytes of `reader` as they are, one line without its line end at a time, and `partial` when no
/// line end comes after them. A line longer than [`MAX_EVENT_BYTES`] comes in partial pieces, cut between two
/// characters (`char_cut`). A last line without its line end comes as a partial piece too. No byte goes or changes:
/// the bytes of the pieces, each followed by a line end unless it is partial, are the bytes of `reader`
pub(crate) fn read_pieces(reader: impl Read, piece: &mut dyn FnMut(&[u8], bool)) {
  let mut reader = BufReader::new(reader);
  let mut pending: Vec<u8> = Vec::new();
  loop {
    let available = match reader.fill_buf() {
      Ok([]) => break,
      Ok(available) => available,
      Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
      Err(_) => break,
    };
    // a full piece goes out before more bytes come: whole with its line end when that comes next, else cut
    if pending.len() >= MAX_EVENT_BYTES {
      if available[0] == b'\n' {
        reader.consume(1);
        piece(&pending, false);
        pending.clear();
      } else {
        let end = char_cut(&pending);
        piece(&pending[..end], true);
        pending.drain(..end);
      }
      continue;
    }
    let room = MAX_EVENT_BYTES - pending.len();
    if let Some(newline) = available.iter().take(room + 1).position(|&byte| byte == b'\n') {
      pending.extend_from_slice(&available[..newline]);
      reader.consume(newline + 1);
      piece(&pending, false);
      pending.clear();
    } else {
      let taken = available.len().min(room);
      pending.extend_from_slice(&available[..taken]);
      reader.consume(taken);
    }
  }
  if !pending.is_empty() {
    piece(&pending, true);
  }
}

/// The names in `dir`, or none when it is missing
fn entries(dir: &Path) -> BTreeSet<OsString> {
  fs::read_dir(dir).map_or_else(|_| BTreeSet::new(), |entries| entries.filter_map(Result::ok).map(|entry| entry.file_name()).collect())
}

/// Moves each entry of each `fetch` directory of the slot that `before` does not name to the same path under `stage`.
/// Answers a message for each entry that cannot move
pub(crate) fn stage_new_entries(slot: &Path, fetch: &[String], before: &[BTreeSet<OsString>], stage: &Path) -> Vec<String> {
  let mut errors = Vec::new();
  for (dir, before) in fetch.iter().zip(before) {
    let source = slot.join(dir);
    let target = stage.join(dir);
    for name in entries(&source).difference(before) {
      let moved = fs::create_dir_all(&target).and_then(|()| move_entry(&source.join(name), &target.join(name)));
      if let Err(error) = moved {
        errors.push(format!("cannot stage {}: {error}", source.join(name).display()));
      }
    }
  }
  errors
}

/// Moves a file or a directory. Across two file systems it copies, then removes the source
fn move_entry(source: &Path, target: &Path) -> io::Result<()> {
  match fs_retry::rename(source, target) {
    Err(error) if error.kind() == io::ErrorKind::CrossesDevices => {
      copy_tree(source, target)?;
      remove_entry(source)
    }
    other => other,
  }
}

/// Copies a tree into the stage: each directory with the mode 0700, each file with 0600, or 0700 when it is executable
fn copy_tree(source: &Path, target: &Path) -> io::Result<()> {
  let metadata = fs::symlink_metadata(source)?;
  if metadata.is_dir() {
    private_dir(target)?;
    for entry in fs::read_dir(source)? {
      let entry = entry?;
      copy_tree(&entry.path(), &target.join(entry.file_name()))?;
    }
    Ok(())
  } else if metadata.file_type().is_symlink() {
    std::os::unix::fs::symlink(fs::read_link(source)?, target)
  } else {
    fs::copy(source, target)?;
    let executable = metadata.permissions().mode() & 0o111 != 0;
    fs::set_permissions(target, Permissions::from_mode(if executable { 0o700 } else { FILE_MODE }))
  }
}

fn panic_text(payload: &(dyn std::any::Any + Send)) -> String {
  payload
    .downcast_ref::<&str>()
    .map(|text| (*text).to_owned())
    .or_else(|| payload.downcast_ref::<String>().cloned())
    .unwrap_or_else(|| "a panic".to_owned())
}

#[cfg(test)]
#[path = "supervise_test.rs"]
mod supervise_test;
