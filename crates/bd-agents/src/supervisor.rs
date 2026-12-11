//! The supervisor of an agent (openspec/specs/cli/agents/spec.md, "Supervisor"; docs/design/agent-runs.md, "The
//! supervisor"): `brd agents supervise NAME`, which a spawn or a resume starts in a session of its own and does not wait
//! for. It holds the flock of `supervisor.lock` for its life, so one runs per agent; it takes the queue in order, runs
//! each prompt as a `claude -p` child, writes the record of the run as it starts and replaces it at its end, then
//! appends the end to `ends.jsonl`, which the waiters watch. After a run with more queued it starts a fresh supervisor
//! from the program of the agent and exits, so the binary installed now supervises the next run. With nothing queued it
//! releases the lock and looks at the queue once more: a resume that queued after its look started a supervisor that
//! found the lock held, and this look takes its prompt.

use crate::agents_dir::{AgentDir, AgentsDir};
use crate::import::wait_for_end_line;
use crate::records::{
  AgentFile, AgentLock, EndLine, QueueEntry, RECORD_SCHEMA, Rotation, RunEnd, RunKind, RunRecord, append_end, last_run, log_line, now, queue, queue_file, read_agent, runs,
  update_agent, write_json,
};
use crate::rotation::{continuation, pending_rotation, rotate_if_due};
use crate::transcript::{length, run_facts};
use serde_json::Map;
use std::fs::{File, OpenOptions, TryLockError};
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;
use sync_utils::child_process::windowless_command;
use sync_utils::process_scan::process_started;
use sync_utils::span::in_current_span;
use tracing::{debug, warn};

/// The subcommand of `brd agents` that supervises an agent
pub const SUPERVISE: &str = "supervise";

/// How often the supervisor of a run whose claude it did not start looks whether that claude lives: it is no child of
/// this process, so no wait tells its exit
const ADOPTED_LOOK: Duration = Duration::from_secs(2);

/// The variables of a Claude Code session that a claude started inside it would read as its own: a nested session
/// refuses to start
const SESSION_VARIABLES: &[&str] = &["CLAUDECODE", "CLAUDE_CODE_ENTRYPOINT", "CLAUDE_CODE_SSE_PORT"];

/// How a supervisor starts
#[derive(Debug, Clone)]
pub enum Launch {
  /// A process of `program` (`brd`, or the app binary with `cli` before the command) in a session of its own
  Detached,
  /// A thread of this process, which `InProcess::join` waits for: the tests
  InProcess(InProcess),
}

/// The supervisors that run as threads of this process
#[derive(Debug, Clone, Default)]
pub struct InProcess(Arc<Mutex<Vec<JoinHandle<()>>>>);

impl InProcess {
  /// Wait for every supervisor started so far, and those they started
  ///
  /// # Panics
  /// A supervisor panicked
  pub fn join(&self) {
    loop {
      let handles: Vec<JoinHandle<()>> = std::mem::take(&mut *self.0.lock().expect("the supervisors"));
      if handles.is_empty() {
        return;
      }
      for handle in handles {
        handle.join().expect("a supervisor panicked");
      }
    }
  }
}

/// Start the supervisor of `name` as `launch` says, without waiting for it
///
/// # Errors
/// The process cannot start
pub fn start_supervisor(agents: &AgentsDir, name: &str, launch: &Launch) -> std::io::Result<()> {
  match launch {
    Launch::Detached => {
      let dir = agents.agent(name);
      let agent = read_agent(&dir)?.ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, format!("no agent {name}")))?;
      start_detached(agents, &dir, &agent)
    }
    Launch::InProcess(threads) => {
      let agents = agents.clone();
      let name = name.to_string();
      let launch = launch.clone();
      let handle = std::thread::spawn(in_current_span(move || {
        if let Err(error) = supervise(&agents, &name, &launch) {
          warn!(%error, name, "the supervisor failed");
        }
      }));
      threads.0.lock().map_err(|_poisoned| std::io::Error::other("a supervisor panicked"))?.push(handle);
      Ok(())
    }
  }
}

/// Start a supervisor of the agent of `dir` when it has work that no supervisor will do: its last run without an end
/// while the supervisor of that run is gone (killed, crashed, the host rebooted), or queued prompts while it is gone (it
/// died between two runs, or the new binary of a hand-over failed before it took the lock). The readers of the agent call
/// it, so a dead supervisor never leaves a run unended or a queue stalled; a start beside a live supervisor that the
/// record does not name yet (one that just took over) changes nothing, by the flock of `supervisor.lock`. Whether it
/// started one
///
/// # Errors
/// The records of the agent cannot be read, or the supervisor cannot start
pub fn revive(agents: &AgentsDir, dir: &AgentDir, launch: &Launch) -> std::io::Result<bool> {
  let last = last_run(dir)?;
  let supervised = last.as_ref().is_some_and(|record| is_alive(record.supervisor_pid, record.supervisor_started));
  let orphaned = !supervised && (last.as_ref().is_some_and(|record| record.end.is_none()) || !queue(dir)?.is_empty());
  if orphaned {
    debug!(name = dir.name(), "work without a live supervisor: starting one");
    start_supervisor(agents, dir.name(), launch)?;
  }
  Ok(orphaned)
}

/// `<program> [subcommand] agents supervise <name> --agents-dir <root>`, in a session of its own, its input and output
/// null and its stderr the log of the agent
fn start_detached(agents: &AgentsDir, dir: &AgentDir, agent: &AgentFile) -> std::io::Result<()> {
  if cfg!(not(unix)) {
    return Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "brd agents supervises on Linux and macOS"));
  }
  let log = OpenOptions::new().create(true).append(true).open(dir.log())?;
  let mut command = windowless_command(&agent.program);
  command
    .args(agent.program_subcommand.as_deref())
    .arg("agents")
    .arg(SUPERVISE)
    .arg(dir.name())
    .arg("--agents-dir")
    .arg(agents.root())
    .current_dir(agents.root())
    .stdin(Stdio::null())
    .stdout(Stdio::null())
    .stderr(log);
  #[cfg(unix)]
  new_session(&mut command);
  let child = command.spawn()?;
  debug!(pid = child.id(), name = dir.name(), "started the supervisor");
  // its exit is no answer of this process: init reaps it once this process is gone, and the next supervisor is started
  // by the one before it, which exits after the start
  drop(child);
  Ok(())
}

/// The child of `command` starts a session of its own, so no hangup of the terminal or of the ssh link of the caller
/// reaches it or its claude
#[cfg(unix)]
#[expect(unsafe_code, reason = "setsid(2) between fork and exec, which std has no safe form of")]
fn new_session(command: &mut std::process::Command) {
  use std::os::unix::process::CommandExt;
  // SAFETY: the closure runs in the child between fork and exec and calls only setsid, which is async-signal-safe
  unsafe {
    command.pre_exec(|| if libc::setsid() == -1 { Err(std::io::Error::last_os_error()) } else { Ok(()) });
  }
}

/// The flock of `supervisor.lock`, held while it lives
struct SupervisorLock {
  _file: File,
}

impl SupervisorLock {
  /// The lock of `dir` when no other supervisor holds it
  fn try_take(dir: &AgentDir) -> std::io::Result<Option<Self>> {
    let file = OpenOptions::new().create(true).truncate(false).write(true).open(dir.supervisor_lock())?;
    match file.try_lock() {
      Ok(()) => Ok(Some(Self { _file: file })),
      Err(TryLockError::WouldBlock) => Ok(None),
      Err(TryLockError::Error(error)) => Err(error),
    }
  }
}

/// `brd agents supervise NAME`: run the queue of the agent while this process holds its lock; at once when another
/// supervisor holds it
///
/// # Errors
/// The files of the agent cannot be read or written
pub fn supervise(agents: &AgentsDir, name: &str, launch: &Launch) -> std::io::Result<()> {
  supervise_with(agents, name, launch, &|| {})
}

/// `supervise`, which calls `before_release` after its last look at the queue and before it releases its lock: the
/// moment a resume finds the lock held, which the look after the release covers
///
/// # Errors
/// The files of the agent cannot be read or written
pub fn supervise_with(agents: &AgentsDir, name: &str, launch: &Launch, before_release: &dyn Fn()) -> std::io::Result<()> {
  let dir = agents.agent(name);
  loop {
    let Some(lock) = SupervisorLock::try_take(&dir)? else {
      debug!(name, "another supervisor holds the agent");
      return Ok(());
    };
    finish_unended(agents, &dir)?;
    if let Some(entry) = queue(&dir)?.into_iter().next() {
      run_entry(agents, &dir, &entry)?;
      if matches!(launch, Launch::Detached) && !queue(&dir)?.is_empty() {
        drop(lock);
        match start_supervisor(agents, name, launch) {
          Ok(()) => return Ok(()),
          // the binary of the agent is gone: this one goes on
          Err(error) => warn!(%error, name, "cannot hand over to a new supervisor"),
        }
        continue;
      }
    }
    before_release();
    drop(lock);
    // a prompt queued since the last look, whose resume found the lock held
    if queue(&dir)?.is_empty() {
      return Ok(());
    }
  }
}

/// Run the queued prompt `entry`: its record, the run of claude, its end; the entry leaves the queue as its record is
/// written
fn run_entry(agents: &AgentsDir, dir: &AgentDir, entry: &QueueEntry) -> std::io::Result<()> {
  let rotation = rotate_if_due(agents, dir, entry)?;
  let agent = read_agent(dir)?.ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, format!("no agent {}", dir.name())))?;
  // a rotation whose prompt never ran: its continuation goes to this one
  let rotation = rotation.or_else(|| {
    let pending = pending_rotation(&agent);
    if let Some(Rotation::Rotated { from, to, .. }) = &pending {
      log_line(
        dir,
        &format!("rotate {}: generation {to} starts after the handoff of {from}, which no run gave yet", dir.name()),
      );
    }
    pending
  });
  let text = match &rotation {
    Some(Rotation::Rotated { from, handoff, .. }) => continuation(dir, &agent, *from, handoff, &entry.text)?,
    _ => entry.text.clone(),
  };
  let mut record = new_record(dir, &agent, RunKind::Prompt, entry)?;
  record.rotation = rotation;
  run_recorded(agents, dir, &agent, &mut record, &text, ForEntry::Taken(entry.seq)).map(|_ran| ())
}

/// The queued prompt a run is for, which must still be queued as its record is written: a stop may have dropped it
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ForEntry {
  /// The run of the prompt `seq`, which takes it out of the queue
  Taken(u64),
  /// The handoff run before the prompt `seq`, which leaves it queued
  Kept(u64),
}

/// Write the prompt and the record of `record`, take the entry out of the queue when `entry` is `Taken`, then run
/// claude; whether it ran. Under the lock of the agent, under which a stop drops the queue and reads the run: a prompt
/// that a stop dropped (since the queue was read, or during a handoff run) runs neither itself nor the handoff before
/// it, and a stop after the record sees the run and ends it
pub(crate) fn run_recorded(agents: &AgentsDir, dir: &AgentDir, agent: &AgentFile, record: &mut RunRecord, text: &str, entry: ForEntry) -> std::io::Result<bool> {
  std::fs::create_dir_all(dir.runs_dir())?;
  {
    let _lock = AgentLock::take(dir)?;
    let (ForEntry::Taken(seq) | ForEntry::Kept(seq)) = entry;
    if !queue_file(dir, seq).exists() {
      // the run of the prompt that follows a skipped handoff says it once
      if matches!(entry, ForEntry::Taken(_)) {
        log_line(dir, &format!("stopped {}: the prompt left the queue before its run", dir.name()));
      }
      return Ok(false);
    }
    std::fs::write(dir.run_prompt(record.run), text)?;
    write_json(&dir.run_file(record.run), record)?;
    if let ForEntry::Taken(seq) = entry {
      sync_utils::fs_retry::remove_file(queue_file(dir, seq))?;
    }
  }
  run_claude(agents, dir, agent, record, text)?;
  Ok(true)
}

/// The record of the next run of `dir` in the current generation of `agent`, for `entry`
pub(crate) fn new_record(dir: &AgentDir, agent: &AgentFile, kind: RunKind, entry: &QueueEntry) -> std::io::Result<RunRecord> {
  let generation = agent.current();
  let run = last_run(dir)?.map_or(1, |last| last.run + 1);
  Ok(RunRecord {
    schema: RECORD_SCHEMA,
    run,
    generation: generation.n,
    session_id: generation.session_id.clone(),
    kind,
    prompt_file: entry.prompt_file.clone(),
    effort: Some(entry.effort.clone().unwrap_or_else(|| agent.effort.clone())),
    model: entry.model.clone().or_else(|| agent.model.clone()),
    started_at: now(),
    pid: None,
    pid_started: None,
    supervisor_pid: Some(std::process::id()),
    supervisor_started: process_started(std::process::id()),
    transcript_from: length(&generation.transcript),
    adopted_log: None,
    adopted_log_from: None,
    rotation: None,
    end: None,
    other: Map::new(),
  })
}

/// Run claude for `record` with `text`, then record its end and append it to the ends
fn run_claude(agents: &AgentsDir, dir: &AgentDir, agent: &AgentFile, record: &mut RunRecord, text: &str) -> std::io::Result<()> {
  let generation = agent.current();
  log_line(
    dir,
    &format!(
      "start {} run={} gen={} effort={} model={} prompt={}",
      dir.name(),
      record.run,
      record.generation,
      record.effort.as_deref().unwrap_or_default(),
      record.model.as_deref().unwrap_or("default"),
      record.prompt_file.as_deref().map_or_else(|| "-".to_string(), |file| file.display().to_string()),
    ),
  );
  let started = std::time::Instant::now();
  let mut end = RunEnd::at(0);
  // two claudes of one session would write one transcript and one session at once: a script run started by hand, one
  // that started its claude after an import, the claude of a supervisor that died before it recorded the pid
  let spawned = match crate::import::claude_of_session(&sync_utils::process_scan::ProcessScan::scan(), &record.session_id) {
    Some((pid, _)) => Err(std::io::Error::other(format!("another claude of the session {} runs, pid {pid}", record.session_id))),
    None => spawn_claude(dir, agent, generation.session_started, record, text),
  };
  match spawned {
    Ok(mut child) => {
      record.pid = Some(child.id());
      record.pid_started = process_started(child.id());
      write_json(&dir.run_file(record.run), record)?;
      let status = child.wait()?;
      end.exit_code = status.code();
      end.signal = signal_of(status);
    }
    Err(error) => {
      log_line(dir, &format!("cannot start {}: {error}", agent.claude.display()));
      end.error = Some(format!("cannot start {}: {error}", agent.claude.display()));
    }
  }
  debug!(name = dir.name(), run = record.run, elapsed = ?started.elapsed(), "claude ended");
  finish(agents, dir, record, end)
}

/// The signal that ended claude
#[cfg(unix)]
fn signal_of(status: std::process::ExitStatus) -> Option<i32> {
  std::os::unix::process::ExitStatusExt::signal(&status)
}

#[cfg(not(unix))]
const fn signal_of(_status: std::process::ExitStatus) -> Option<i32> {
  None
}

/// The arguments of the run of claude: the first run of a session names it, a later one resumes it
pub fn claude_args(name: &str, session_id: &str, session_started: bool, effort: &str, model: Option<&str>, text: &str) -> Vec<String> {
  let mut args = vec!["-p".to_string()];
  if session_started {
    args.extend(["--resume".to_string(), session_id.to_string()]);
  } else {
    args.extend(["--session-id".to_string(), session_id.to_string(), "--name".to_string(), name.to_string()]);
  }
  if let Some(model) = model {
    args.extend(["--model".to_string(), model.to_string()]);
  }
  args.extend(
    ["--effort", effort, "--dangerously-skip-permissions", "--output-format", "stream-json", "--verbose", text]
      .iter()
      .map(ToString::to_string),
  );
  args
}

/// The claude of `record` in the checkout of `agent`: its stdin null, its stdout the transcript of the generation, its
/// stderr the log
fn spawn_claude(dir: &AgentDir, agent: &AgentFile, session_started: bool, record: &RunRecord, text: &str) -> std::io::Result<std::process::Child> {
  let transcript = OpenOptions::new().create(true).append(true).open(&agent.current().transcript)?;
  let log = OpenOptions::new().create(true).append(true).open(dir.log())?;
  let mut command = windowless_command(&agent.claude);
  command
    .args(claude_args(
      dir.name(),
      &record.session_id,
      session_started,
      record.effort.as_deref().unwrap_or(&agent.effort),
      record.model.as_deref(),
      text,
    ))
    .current_dir(&agent.checkout)
    .stdin(Stdio::null())
    .stdout(transcript)
    .stderr(log);
  for variable in SESSION_VARIABLES {
    command.env_remove(variable);
  }
  for variable in &agent.env {
    command.env(&variable.key, &variable.value);
  }
  command.spawn()
}

/// Record the end of `record` with the facts of its records in the transcript, mark the session made when claude made
/// it, and append the end to `ends.jsonl`
fn finish(agents: &AgentsDir, dir: &AgentDir, record: &mut RunRecord, mut end: RunEnd) -> std::io::Result<()> {
  let agent = read_agent(dir)?.ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, format!("no agent {}", dir.name())))?;
  let transcript = transcript_of(&agent, record.generation);
  let facts = transcript.as_deref().map(|path| run_facts(path, record.transcript_from)).transpose()?.unwrap_or_default();
  if let Some(result) = facts.result {
    end.result = result.text;
    end.is_error = result.is_error;
    end.cost_usd = result.cost_usd;
  }
  end.context_tokens = facts.context_tokens.or_else(|| transcript.as_deref().and_then(crate::transcript::last_context));
  // a claude that a stop signalled and whose exit nobody saw: stopped by that signal, when the stop sent it
  let stopped = (end.exit_code.is_none() && end.signal.is_none() && end.error.is_none() && end.result.is_none())
    .then(|| stop_signal(dir, record.run))
    .flatten();
  if let Some((signal, sent_at)) = stopped {
    end.signal = Some(signal);
    end.lost = false;
    end.ended_at = sent_at;
  } else if end.lost {
    // a run whose claude nobody saw end ended no later than the last write of its transcript
    end.lost = end.result.is_none();
    end.ended_at = transcript
      .as_deref()
      .and_then(modified_at)
      .filter(|written| *written >= record.started_at)
      .unwrap_or_else(now);
  } else {
    end.ended_at = now();
  }
  if facts.sessions.contains(&record.session_id) {
    update_agent(dir, |agent| {
      if let Some(generation) = agent.generations.iter_mut().find(|generation| generation.n == record.generation) {
        generation.session_started = true;
      }
    })?;
  }
  log_line(
    dir,
    &format!(
      "end {} run={} exit={}",
      dir.name(),
      record.run,
      end.exit_code.map_or_else(
        || {
          end.signal.map_or_else(
            // nobody saw claude exit: `lost` unless the transcript held its result
            || if end.lost { "lost".to_string() } else { "unknown".to_string() },
            |signal| format!("signal {signal}"),
          )
        },
        |code| code.to_string()
      )
    ),
  );
  record.end = Some(end);
  write_json(&dir.run_file(record.run), record)?;
  if record.kind != RunKind::Handoff {
    append_end(
      agents,
      &EndLine {
        name: dir.name().to_string(),
        run: record.run,
        ended_at: record.end.as_ref().map_or(0, |end| end.ended_at),
      },
    )?;
  }
  Ok(())
}

/// The signal a stop sent the claude of run `run` (`runs/<n>.stop`) and the unix seconds it sent it
fn stop_signal(dir: &AgentDir, run: u32) -> Option<(i32, u64)> {
  let path = dir.run_stop(run);
  let signal = std::fs::read_to_string(&path).ok()?.trim().parse().ok()?;
  Some((signal, modified_at(&path)?))
}

/// The unix seconds of the last change of `path`
fn modified_at(path: &std::path::Path) -> Option<u64> {
  let modified = std::fs::metadata(path).ok()?.modified().ok()?;
  modified.duration_since(std::time::UNIX_EPOCH).ok().map(|since| since.as_secs())
}

/// The transcript of generation `n` of `agent`
fn transcript_of(agent: &AgentFile, n: u32) -> Option<PathBuf> {
  agent
    .generations
    .iter()
    .find(|generation| generation.n == n)
    .map(|generation| generation.transcript.clone())
}

/// The runs without their end, whose supervisor died: each waits for its claude while that lives (its pid with its start
/// time), then ends with the facts of the transcript; a claude that is gone ends it as lost, at the last write of its
/// transcript, unless the transcript holds its result
fn finish_unended(agents: &AgentsDir, dir: &AgentDir) -> std::io::Result<()> {
  for mut record in runs(dir)?.into_iter().filter(|record| record.end.is_none()) {
    let mut end = RunEnd::at(0);
    // this supervisor waits for it now: the run goes on while it lives
    record.supervisor_pid = Some(std::process::id());
    record.supervisor_started = process_started(std::process::id());
    write_json(&dir.run_file(record.run), &record)?;
    if let (Some(log), Some(from)) = (record.adopted_log.clone(), record.adopted_log_from) {
      // a run of a script: its end is the end line of the script's log
      let claude = record.pid.zip(record.pid_started);
      match wait_for_end_line(dir, &log, dir.name(), from, claude)? {
        Some(exit) => end.exit_code = Some(exit),
        None => end.lost = true,
      }
    } else if record.pid.is_none()
      && let Some((pid, started)) = crate::import::claude_of_session(&sync_utils::process_scan::ProcessScan::scan(), &record.session_id)
    {
      // its supervisor died between the start of claude and the record of its pid
      log_line(
        dir,
        &format!("adopt {} run={}: its supervisor is gone before it recorded its claude, pid {pid}", dir.name(), record.run),
      );
      record.pid = Some(pid);
      record.pid_started = Some(started);
      write_json(&dir.run_file(record.run), &record)?;
      while is_alive(record.pid, record.pid_started) {
        std::thread::sleep(ADOPTED_LOOK);
      }
    } else if is_alive(record.pid, record.pid_started) {
      log_line(dir, &format!("adopt {} run={}: its supervisor is gone, its claude lives", dir.name(), record.run));
      while is_alive(record.pid, record.pid_started) {
        std::thread::sleep(ADOPTED_LOOK);
      }
    } else {
      end.lost = true;
      let why = if dir.run_stop(record.run).exists() {
        "its supervisor is gone, its claude ended at the signal of a stop"
      } else {
        "its supervisor and its claude are gone"
      };
      log_line(dir, &format!("close {} run={}: {why}", dir.name(), record.run));
    }
    finish(agents, dir, &mut record, end)?;
  }
  Ok(())
}

/// Record the end of `record`, a run whose claude nobody will see end, as lost (`finish`: at the last write of its
/// transcript, not lost when the transcript holds its result)
///
/// # Errors
/// The files of the agent cannot be read or written
pub(crate) fn close_lost(agents: &AgentsDir, dir: &AgentDir, mut record: RunRecord) -> std::io::Result<()> {
  let mut end = RunEnd::at(0);
  end.lost = true;
  finish(agents, dir, &mut record, end)
}

/// Whether the process `pid` that started at `started` lives
pub fn is_alive(pid: Option<u32>, started: Option<u64>) -> bool {
  match (pid, started) {
    (Some(pid), Some(started)) => process_started(pid) == Some(started),
    _ => false,
  }
}
