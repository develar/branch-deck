//! The requests of a run: Start, Follow, Cancel, Fetch, Forget and Runs, which carries the heavy turn of the host too, or
//! answers one run. A start of `RunSpec::admit_now` answers once its supervisor decided (`admit`). The run itself belongs to its supervisor; these
//! requests only start it, write its cancel request and read its directory. The one request that signals a process is the
//! cancel of a run that has ended, or lost its supervisor: it ends the processes whose environment names the run
//! (`lease_pool::host_marks`), as no supervisor is there to do it.
//!
//! A follow reads the run files on a blocking task, which hands each batch of replies to the task of the connection
//! through a channel. That task sends each batch in one write, and a heartbeat when nothing went out for a while, so a
//! slow read of the disk holds no heartbeat back, and a heartbeat never comes between the frames of one batch. Between
//! two reads the reader waits for a change of the run files through [`Watch`], and it ends at its next look once the
//! connection is gone

use crate::files::append_private;
use crate::log::log;
use crate::run::{ExitRecord, KEPT_FORGOTTEN, KeptLog, LogCut, RunDir, SUPERVISOR_LOG, epoch_ms, is_line_start, read_events_in};
use crate::serve::{Agent, blocking, check_affinity, check_group, check_measure_class, note_heartbeat};
use crate::supervise::marked_line;
use crate::watch::Watch;
use crate::{admit, background, cleanup, sys, tuning};
use git_ops::revs::is_object_id;
use host_link::channel::{Channel, LinkError, MAX_MESSAGE};
use host_link::config::is_inner_path;
use host_link::proto::{FileKind, Reply, RunInfo, RunSpec, is_run_id};
use host_link::refusal::{Code, Refusal};
use lease_pool::host_marks;
use std::collections::BTreeSet;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read};
use std::os::fd::{AsFd, AsRawFd, RawFd};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, SystemTime};
use sync_utils::child_process::windowless_command;
use sync_utils::fs_retry;
use sync_utils::span::in_current_span;
use tokio::sync::mpsc;
use tokio::time::Instant;

/// How often a held follow looks at its hold file, see [`tuning::follow_hold`]
const HOLD_POLL: Duration = Duration::from_millis(10);

/// The most bytes of the log that one read of a follow takes
const FOLLOW_READ: usize = 1024 * 1024;

/// The deadline of each write to a client that follows or fetches
const WRITE_DEADLINE: Duration = Duration::from_secs(60);

/// How many batches of a follow wait for their send
const FOLLOW_BATCHES: usize = 4;

/// The bytes of `Reply::Runs` around its runs and its heavy turn, with room to spare
const AROUND_RUNS: usize = 1024;

fn json_len(value: &impl serde::Serialize) -> usize {
  serde_json::to_vec(value).map_or(0, |json| json.len())
}

/// Leaves the ended runs that ended first out of `runs` until its JSON has at most `room` bytes, and answers how many. A
/// list over the limit of a message would be no answer at all, and a caller asks first of all what goes on, so a run
/// without an end stays
fn keep_within(runs: &mut Vec<RunInfo>, room: usize) -> usize {
  let mut size: usize = runs.iter().map(|run| json_len(run) + 1).sum();
  let mut ended: Vec<(u64, usize)> = runs.iter().enumerate().filter_map(|(n, run)| Some((run.ended_ms?, n))).collect();
  ended.sort_unstable();
  let mut out = BTreeSet::new();
  for (_, n) in ended {
    if size <= room {
      break;
    }
    size -= json_len(&runs[n]) + 1;
    out.insert(n);
  }
  let mut n = 0..;
  runs.retain(|_| n.next().is_none_or(|n| !out.contains(&n)));
  out.len()
}

/// Ends the processes that the run `run_id` left (`lease_pool::host_marks::end`), and answers what it did, after a
/// semicolon; `None` when it left none
fn end_left(run_id: &str) -> Option<String> {
  let ended = host_marks::end(run_id, tuning::group_term_wait());
  let line = marked_line(&ended)?;
  log(&format!("the cancel of the run {run_id}, which has no supervisor, {line}"));
  Some(format!("; the cancel {line}"))
}

impl Agent {
  /// Makes the run directory, starts `brd-host supervise` in a session of its own, and answers at once. The ref that the
  /// pack of a refused start made stays until the keeper, which deletes a run ref without a lend after an hour
  pub(crate) fn start(&self, spec: &RunSpec) -> Result<Reply, Refusal> {
    if !is_run_id(&spec.run) {
      return Err(Refusal::new(Code::BadRunId, format!("{:?} cannot name a run directory", spec.run)));
    }
    check_affinity(&spec.affinity)?;
    if spec.command.is_empty() {
      return Err(Refusal::new(Code::BadRequest, "the run has no command"));
    }
    if let Some(bad) = spec.fetch.iter().find(|dir| !is_inner_path(dir)) {
      return Err(Refusal::new(Code::BadRequest, format!("the fetch directory {bad:?} is not a path inside the slot")));
    }
    check_measure_class(spec.measure_as.as_deref())?;
    check_group(spec.group.as_deref())?;
    background::check(spec)?;
    if let Some(problem) = spec.artifacts.as_ref().and_then(host_link::proto::ArtifactSet::problem) {
      return Err(Refusal::new(Code::BadRequest, format!("the artifact set of the run: {problem}")));
    }
    let repo = if spec.no_repo {
      validate_no_repo_spec(&self.home, spec)?;
      None
    } else {
      if spec.cwd.is_some() {
        return Err(Refusal::new(Code::BadRequest, "cwd is only allowed when no_repo is set"));
      }
      if !is_object_id(&spec.commit) {
        return Err(Refusal::new(Code::BadRequest, format!("{:?} is not a full commit id", spec.commit)));
      }
      let repo = self.repo(&spec.repo)?;
      // before the run exists: a run that no slot will ever take takes no heavy turn and waits for nothing
      crate::slots::refuse_without_slots(&repo)?;
      Some(repo)
    };
    if spec.background.is_some() {
      let cwd = resolve_no_repo_cwd(&self.home, spec.cwd.as_deref())?;
      background::admit(&self.home, &self.runs(), &cwd, &mut |line| log(line))?;
    }
    // the start of a kept run again answers `run_exists`, not that the key is busy with the run itself
    let _key = match spec.background.as_ref().and_then(|run| run.key.as_deref()).filter(|_| self.runs().get(&spec.run).is_err()) {
      Some(key) => Some(self.runs().hold_key(key)?),
      None => None,
    };
    let (run, lock) = self.runs().create(spec)?;
    if let Err(refusal) = self.spawn_supervisor(&run, &lock) {
      let _ = fs_retry::remove_dir_all(run.path());
      return Err(refusal);
    }
    log(&format!("started the run {} of {}", spec.run, spec.affinity));
    if let Some(repo) = repo {
      if let Err(error) = cleanup::remember_repo(&self.home, &repo.path) {
        log(&format!("cannot add {} to the repository list: {error}", repo.path.display()));
      }
      self.wake_keeper(repo.path.clone());
    }
    Ok(Reply::Started { run: spec.run.clone() })
  }

  /// Answers `Request::Start`: the start, and for a run of `RunSpec::admit_now` the decision of its supervisor, with
  /// heartbeats while it comes (`admit::wait_for_decision`)
  pub(crate) async fn start_request(self: &Arc<Self>, channel: &mut Channel, spec: &RunSpec) -> Result<(), LinkError> {
    let spec = spec.clone();
    let started = self
      .off_worker(channel, move |agent| {
        let reply = agent.start(&spec)?;
        if spec.admit_now {
          admit::wait_for_decision(&agent.runs().get(&spec.run)?, admit::DECIDE_WAIT)?;
        }
        Ok(reply)
      })
      .await?;
    match started {
      Ok(reply) => channel.send(&reply).await,
      Err(refusal) => channel.send(&Reply::of_refusal(&refusal)).await,
    }
  }

  /// Starts the supervisor with the descriptor of the flock of the run. The supervisor keeps the flock after this process
  /// closes its own descriptor
  fn spawn_supervisor(&self, run: &RunDir, lock: &File) -> Result<(), Refusal> {
    let spawn_failed = |error: io::Error| Refusal::new(Code::SpawnFailed, format!("cannot start the supervisor of the run: {error}"));
    let stderr = append_private(&run.path().join(SUPERVISOR_LOG)).map_err(spawn_failed)?;
    // the lines of the supervisor after the end of the run go to the log of the agent too (`log::supervisor_after_end`)
    let agent_log = io::stderr().as_fd().try_clone_to_owned().map_or_else(|_| Stdio::null(), Stdio::from);
    let descriptor: RawFd = lock.as_raw_fd();
    let mut command = windowless_command(&self.exe);
    command
      .arg("supervise")
      .arg(run.path())
      .arg("--lock-fd")
      .arg(descriptor.to_string())
      .stdin(Stdio::null())
      .stdout(agent_log)
      .stderr(stderr);
    sys::detach(&mut command, Some(descriptor));
    let mut child = command.spawn().map_err(spawn_failed)?;
    if let Err(error) = run.write_pid(child.id()) {
      log(&format!("cannot write the pid of the supervisor of {}: {error}", run.path().display()));
    }
    // the thread reaps the supervisor at its end; it lives as long as the run, and a run ends by itself
    thread::spawn(in_current_span(move || child.wait()));
    Ok(())
  }

  /// Sends the events of the run from `offset`, a heartbeat while the run is quiet, and its end: the phases, then the
  /// exit code or the refusal. The follow reads the log that it opened: a forget that cuts the log meanwhile renames
  /// another file over it. Offsets are those of the log before a cut, so a client that follows again goes on where it
  /// was: a follow of the cut log maps `offset` into it and each end out of it (`LogCut`)
  pub(crate) async fn follow(self: &Arc<Self>, channel: &mut Channel, run: &str, offset: u64) -> Result<(), LinkError> {
    let (run_id, followed) = (run.to_owned(), run.to_owned());
    let opened = self.off_worker(channel, move |agent| open_log(agent, &run_id, offset)).await?;
    let (run, log, cut, offset) = match opened {
      Ok(opened) => opened,
      Err(refusal) => return channel.send(&Reply::of_refusal(&refusal)).await,
    };
    channel.set_write_deadline(WRITE_DEADLINE);
    let started_ms = run.started_ms();
    let (batches, mut received) = mpsc::channel::<Vec<Reply>>(FOLLOW_BATCHES);
    let reader = tokio::task::spawn_blocking(in_current_span(move || {
      // the watch comes before the first read, so no change between a read and a wait is lost
      let events_path = run.events_path();
      let mut watch = Watch::new(&[&events_path, run.path()]);
      follow_to_end(&run, LogReader { file: log, cut }, offset, &batches, &mut watch);
    }));
    let heartbeat = tuning::heartbeat();
    let mut sent = Instant::now();
    // a failed send drops `received`, and the reader ends at its next look
    loop {
      tokio::select! {
        batch = received.recv() => match batch {
          Some(replies) => {
            channel.send_all(&replies).await?;
            sent = Instant::now();
          }
          None => break,
        },
        () = tokio::time::sleep_until(sent + heartbeat) => {
          let reply = Reply::Heartbeat {
            elapsed_ms: epoch_ms(SystemTime::now()).saturating_sub(started_ms),
          };
          channel.send(&reply).await?;
          let due = sent + heartbeat;
          note_heartbeat(due.into_std(), &|| format!("the heartbeat of the follow of the run {followed} by {}", channel.peer().short()));
          sent = Instant::now();
        }
      }
    }
    let _ = reader.await;
    Ok(())
  }

  /// Writes the cancel request of the run, which its supervisor polls, and answers at once. A run without a supervisor
  /// ends here. The processes that a run without one left, one that ended and one that the agent keeps no more, end
  /// before the answer ([`end_left`])
  pub(crate) fn cancel(&self, run_id: &str) -> Result<Reply, Refusal> {
    let run = match self.runs().get(run_id) {
      Err(refusal) if refusal.code == Code::UnknownRun => {
        let left = end_left(run_id).ok_or(refusal)?;
        return Ok(Reply::Done {
          message: format!("the agent keeps no run {run_id}{left}"),
        });
      }
      run => run?,
    };
    let ended = run
      .exit()
      .map_err(|error| Refusal::new(Code::AgentError, format!("cannot read the end of the run: {error}")))?;
    if ended.is_some() {
      return Ok(Reply::Done {
        message: format!("the run {run_id} has ended already{}", end_left(run_id).unwrap_or_default()),
      });
    }
    if run.end_if_lost() {
      return Ok(Reply::Done {
        message: format!("the run {run_id} had lost its supervisor; it has ended{}", end_left(run_id).unwrap_or_default()),
      });
    }
    run
      .request_cancel()
      .map_err(|error| Refusal::new(Code::AgentError, format!("cannot write the cancel request of {run_id}: {error}")))?;
    log(&format!("asked the supervisor of the run {run_id} to interrupt it"));
    Ok(Reply::Done {
      message: format!("the supervisor of the run {run_id} has the cancel request"),
    })
  }

  /// Sends each staged file of an ended run, then the counts. The files go into the buffer of the channel, and only the
  /// counts flush it, so many small files share a few TLS records
  pub(crate) async fn fetch(self: &Arc<Self>, channel: &mut Channel, run_id: &str) -> Result<(), LinkError> {
    let id = run_id.to_owned();
    let staged = self.off_worker(channel, move |agent| staged_of(agent, &id)).await?;
    let (run, files) = match staged {
      Ok(staged) => staged,
      Err(refusal) => return channel.send(&Reply::of_refusal(&refusal)).await,
    };
    channel.set_write_deadline(WRITE_DEADLINE);
    let (mut count, mut bytes) = (0u64, 0u64);
    for staged in files {
      let path = staged.path.clone();
      let (chunks, size) = match blocking(move || read_in_chunks(&path)).await? {
        Ok(opened) => opened,
        Err(error) => {
          return channel
            .send(&Reply::refused(Code::AgentError, format!("cannot read {}: {error}", staged.path.display())))
            .await;
        }
      };
      channel
        .queue(&Reply::File {
          path: staged.relative,
          size,
          executable: staged.executable,
          kind: staged.kind,
        })
        .await?;
      let sent = match queue_chunks(channel, chunks, size).await? {
        Ok(sent) => sent,
        Err(error) => return Err(LinkError::Io(error)),
      };
      if sent != size {
        return channel
          .send(&Reply::refused(
            Code::AgentError,
            format!("{} shrank from {size} to {sent} bytes while it was sent", staged.path.display()),
          ))
          .await;
      }
      bytes += sent;
      count += 1;
    }
    // the bytes of each fetch of the run, for its line in the history
    let counted = blocking(move || run.add_fetched_bytes(bytes).map_err(|error| (run.path().display().to_string(), error))).await?;
    if let Err((path, error)) = counted {
      log(&format!("cannot count the fetch of {path}: {error}"));
    }
    channel.send(&Reply::Fetched { files: count, bytes }).await
  }

  /// Forgets an ended run (`RunDir::forget`): its files go, and its end and the tail of its log stay, among the last
  /// `KEPT_FORGOTTEN` forgotten runs. A second forget answers that it was forgotten already
  pub(crate) fn forget(&self, run_id: &str) -> Result<Reply, Refusal> {
    let runs = self.runs();
    let run = runs.get(run_id)?;
    run.end_if_lost();
    let ended = run
      .exit()
      .map_err(|error| Refusal::new(Code::AgentError, format!("cannot read the end of the run: {error}")))?;
    if ended.is_none() {
      return Err(Refusal::new(Code::BadRequest, format!("the run {run_id} goes on; cancel it first")));
    }
    let again = run.is_forgotten();
    // a second forget finishes one that was cut short, and changes nothing after one that is done
    run
      .forget()
      .map_err(|error| Refusal::new(Code::AgentError, format!("cannot forget the run {run_id}: {error}")))?;
    if again {
      return Ok(Reply::Done {
        message: format!("the run {run_id} was forgotten already"),
      });
    }
    for removed in runs.remove_forgotten_past(KEPT_FORGOTTEN, &crate::history::History::new(&self.home)) {
      log(&format!("removed the run {removed}, past the last {KEPT_FORGOTTEN} forgotten runs"));
    }
    Ok(Reply::Done {
      message: format!(
        "forgot the run {run_id}: its files are gone, and the agent keeps its end and the tail of its log among the last {KEPT_FORGOTTEN} forgotten runs, for a day at most"
      ),
    })
  }

  /// Says the state of the run `run_id` on `channel` until its end (`Request::Watch`): its `Reply::Runs` at once, then
  /// at each change of the files of its directory and at least every [`tuning::watch_every`], the last one of its end;
  /// a run that the agent does not keep refuses with `unknown_run`. The reads and the wait for a change are on the
  /// blocking pool, so one connection of each `brd-host wait` costs the agent no worker, where a `Runs` every 5 s cost a
  /// handshake each
  pub(crate) async fn watch(self: &Arc<Self>, channel: &mut Channel, run_id: &str) -> Result<(), LinkError> {
    let dir = match self.runs().get(run_id) {
      Ok(run) => run.path().to_path_buf(),
      Err(refusal) => return channel.send(&Reply::of_refusal(&refusal)).await,
    };
    let every = tuning::watch_every();
    // the watch of the directory comes before the first read, so no change between a read and a wait is lost
    let watched = dir.clone();
    let mut watch = self.off_worker(channel, move |_| Watch::new(&[&watched])).await?;
    loop {
      let id = run_id.to_owned();
      let reply = self.off_worker(channel, move |agent| agent.list_runs(Some(&id))).await?;
      let ended = match &reply {
        Reply::Runs { runs, .. } => runs.first().is_none_or(|info| info.exit.is_some()),
        _ => true,
      };
      channel.send(&reply).await?;
      if ended {
        return Ok(());
      }
      watch = self
        .off_worker(channel, move |_| {
          watch.wait(every);
          watch
        })
        .await?;
    }
  }

  /// The kept runs, or only the run `only` (none when the agent keeps no such run), and the heavy turn of the host
  /// without the gone runs. A heavy turn that cannot be read is left out, and the log says why. A run that lost its
  /// supervisor ends first, as for a follow: it never reads as going on
  pub(crate) fn list_runs(&self, only: Option<&str>) -> Reply {
    if let Some(hold) = tuning::runs_hold() {
      while hold.exists() {
        thread::sleep(HOLD_POLL);
      }
    }
    let runs: Vec<RunDir> = match only {
      Some(run) => self.runs().get(run).into_iter().collect(),
      None => self.runs().list(),
    };
    // a client that asks for one run, as a wait or its watch does, is in contact with it
    if only.is_some() {
      runs.iter().for_each(RunDir::note_contact);
    }
    for run in runs.iter().filter(|run| run.end_if_lost()) {
      log(&format!("ended the run {}, which lost its supervisor", run.path().display()));
    }
    let heavy = crate::turn::live(&self.home)
      .inspect_err(|refusal| log(&format!("cannot answer the heavy turn: {refusal}")))
      .ok();
    let mut runs: Vec<RunInfo> = runs.iter().filter_map(|run| run.info(&self.home).ok()).collect();
    let left_out = keep_within(&mut runs, MAX_MESSAGE.saturating_sub(json_len(&heavy) + AROUND_RUNS));
    Reply::Runs {
      runs,
      heavy,
      left_out: (left_out > 0).then_some(left_out),
    }
  }
}

/// The run `run_id` and its log, opened for a follow from `offset`, on the blocking pool ([`Agent::off_worker`]): the
/// run, the log, its cut, and the offset in it; else the refusal
fn open_log(agent: &Agent, run_id: &str, offset: u64) -> Result<(RunDir, File, Option<LogCut>, u64), Refusal> {
  let run = agent.runs().get(run_id)?;
  let unreadable = |error: io::Error| Refusal::new(Code::AgentError, format!("cannot read the log: {error}"));
  let file = File::open(run.events_path()).map_err(unreadable)?;
  let ino = file.metadata().map_err(unreadable)?.ino();
  // read after the open: a forget records its cut before the rename, so a cut log has its record
  let cut = match run.kept_log().map_err(unreadable)? {
    Some(KeptLog::Cut(cut)) if cut.ino == ino => Some(cut),
    _ => None,
  };
  let offset = cut.map_or(offset, |cut| cut.into_cut(offset));
  let mut file = file;
  if !is_line_start(&mut file, offset).map_err(unreadable)? {
    return Err(Refusal::new(Code::BadRequest, format!("the offset {offset} is not the start of a line of the log")));
  }
  Ok((run, file, cut, offset))
}

/// The ended run `run_id` and the files of its stage, on the blocking pool ([`Agent::off_worker`]); else the refusal: a run that goes on, one that was forgotten, a stage that cannot be read
fn staged_of(agent: &Agent, run_id: &str) -> Result<(RunDir, Vec<StagedFile>), Refusal> {
  let run = agent.runs().get(run_id)?;
  match run.exit() {
    Ok(Some(_)) => {}
    Ok(None) => return Err(Refusal::new(Code::BadRequest, format!("the run {run_id} goes on; fetch its files after its end"))),
    Err(error) => return Err(Refusal::new(Code::AgentError, format!("cannot read the end of the run: {error}"))),
  }
  if run.is_forgotten() {
    return Err(Refusal::new(Code::BadRequest, format!("the run {run_id} was forgotten: its files are gone")));
  }
  let files = run_files(&run).map_err(|error| Refusal::new(Code::AgentError, format!("cannot read the stage: {error}")))?;
  Ok((run, files))
}

/// How many chunks of a staged file wait for their send
const FILE_CHUNKS: usize = 4;

/// The bytes of a chunk of a staged file that one read takes
const FILE_CHUNK: usize = 256 * 1024;

/// Opens the regular file `path` ([`open_regular`]) and reads it on a thread of the blocking pool into chunks of at most
/// [`FILE_CHUNK`] bytes, up to the size of the open: the chunks, and that size. A read that fails ends the chunks with
/// its error
fn read_in_chunks(path: &Path) -> io::Result<(mpsc::Receiver<io::Result<Vec<u8>>>, u64)> {
  let (file, size) = open_regular(path)?;
  let (chunks, received) = mpsc::channel(FILE_CHUNKS);
  tokio::task::spawn_blocking(in_current_span(move || {
    let mut file = file.take(size);
    loop {
      let mut chunk = vec![0u8; FILE_CHUNK];
      let read = match file.read(&mut chunk) {
        Ok(0) => return,
        Ok(read) => read,
        Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
        Err(error) => {
          let _ = chunks.blocking_send(Err(error));
          return;
        }
      };
      chunk.truncate(read);
      // the send fails once the connection is gone: the read ends
      if chunks.blocking_send(Ok(chunk)).is_err() {
        return;
      }
    }
  }));
  Ok((received, size))
}

/// Queues the chunks of a staged file as one byte stream of `channel`, as they come: the reads stay on the blocking
/// pool. Answers the count of bytes, or the error of a read
async fn queue_chunks(channel: &mut Channel, mut chunks: mpsc::Receiver<io::Result<Vec<u8>>>, size: u64) -> Result<io::Result<u64>, LinkError> {
  let mut sent = 0u64;
  while let Some(chunk) = chunks.recv().await {
    match chunk {
      Ok(chunk) => {
        channel.send_bytes(&chunk).await?;
        sent += chunk.len() as u64;
      }
      Err(error) => return Ok(Err(error)),
    }
  }
  debug_assert!(sent <= size, "a read past the size of the open");
  channel.queue_end().await?;
  Ok(Ok(sent))
}

/// The log that a follow opened, and its cut when it is the cut log of a forgotten run
struct LogReader {
  file: File,
  cut: Option<LogCut>,
}

/// The loop of a follow: it reads the run files and hands what is new to `batches`, until the end of the run or until
/// the connection is gone (`batches` closed). `offset` is one of `log`, each end that it sends one of the log before a
/// cut
fn follow_to_end(run: &RunDir, mut log: LogReader, offset: u64, batches: &mpsc::Sender<Vec<Reply>>, watch: &mut Watch) {
  let hold = tuning::follow_hold();
  let send = |replies: Vec<Reply>| batches.blocking_send(replies).is_ok();
  let mut offset = offset;
  loop {
    // the client of a follow is in contact with its run while it follows
    run.note_contact();
    if let Some(hold) = &hold {
      while hold.exists() && !batches.is_closed() {
        thread::sleep(HOLD_POLL);
      }
    }
    if batches.is_closed() {
      return;
    }
    // the end is read before the log: the supervisor writes the last event before `exit.json`
    let ended = match run.exit_with_phases() {
      Ok(ended) => ended,
      Err(error) => {
        send(vec![Reply::refused(Code::AgentError, format!("cannot read the end of the run: {error}"))]);
        return;
      }
    };
    let events = match read_events_in(&mut log.file, &run.events_path(), offset, FOLLOW_READ) {
      Ok(events) => events,
      Err(error) => {
        send(vec![Reply::refused(Code::AgentError, format!("cannot read the log: {error}"))]);
        return;
      }
    };
    if let Some((_, end)) = events.last() {
      offset = *end;
      let replies: Vec<Reply> = events
        .into_iter()
        .map(|(event, end)| Reply::Output {
          stream: event.stream,
          piece: event.piece,
          end: log.cut.map_or(end, |cut| cut.out_of_cut(end)),
        })
        .collect();
      if !send(replies) {
        return;
      }
      continue;
    }
    if let Some((ended, phases)) = ended {
      let last = match ended {
        ExitRecord::Code { code } => Reply::Exit { code },
        // the code of the record is a name, which a client of a later build reads as it is
        ExitRecord::Refused { refused } => Reply::Refused {
          code: refused.code,
          message: refused.message,
        },
      };
      send(vec![Reply::Phases { phases }, last]);
      return;
    }
    if run.end_if_lost() {
      continue;
    }
    watch.wait(tuning::follow_recheck());
  }
}

/// Opens a staged file without following a link and without a wait on a FIFO, and answers it with the size of the opened
/// file. Anything but a regular file is refused
fn open_regular(path: &Path) -> io::Result<(File, u64)> {
  let file = OpenOptions::new().read(true).custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW).open(path)?;
  let metadata = file.metadata()?;
  if !metadata.is_file() {
    return Err(io::Error::new(io::ErrorKind::InvalidInput, "it is not a regular file"));
  }
  Ok((file, metadata.len()))
}

/// A file of the stage
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct StagedFile {
  /// The path relative to the slot root, with `/` separators
  pub(crate) relative: String,
  pub(crate) path: PathBuf,
  pub(crate) executable: bool,
  pub(crate) kind: FileKind,
}

/// The files that a fetch sends, in this order: the staged entries of the fetch directories, the files of each output,
/// and the patch of the changes
pub(crate) fn run_files(run: &RunDir) -> io::Result<Vec<StagedFile>> {
  let mut files = Vec::new();
  staged_files(&run.stage_path(), "", &FileKind::Staged, &mut files)?;
  for root in run.output_roots()? {
    let path = run.outputs_path().join(&root);
    let kind = FileKind::Output { root: root.clone() };
    let metadata = fs::symlink_metadata(&path)?;
    if metadata.is_dir() {
      staged_files(&path, &root, &kind, &mut files)?;
    } else if metadata.is_file() {
      files.push(StagedFile {
        relative: root,
        path,
        executable: metadata.permissions().mode() & 0o111 != 0,
        kind,
      });
    }
  }
  let changes = run.changes_path();
  if changes.is_file() {
    files.push(StagedFile {
      relative: "changes.patch".to_owned(),
      path: changes,
      executable: false,
      kind: FileKind::Changes,
    });
  }
  Ok(files)
}

/// Adds each regular file under `dir` to `files` as a file of `kind`, in name order. A missing stage has no files. A link
/// and any other entry that is neither a file nor a directory is skipped
pub(crate) fn staged_files(dir: &Path, prefix: &str, kind: &FileKind, files: &mut Vec<StagedFile>) -> io::Result<()> {
  let entries = match fs::read_dir(dir) {
    Ok(entries) => entries,
    Err(error) if error.kind() == io::ErrorKind::NotFound && prefix.is_empty() => return Ok(()),
    Err(error) => return Err(error),
  };
  let mut entries = entries.collect::<io::Result<Vec<_>>>()?;
  entries.sort_by_key(fs::DirEntry::file_name);
  for entry in entries {
    let name = entry.file_name().to_string_lossy().into_owned();
    let relative = if prefix.is_empty() { name } else { format!("{prefix}/{name}") };
    let metadata = fs::symlink_metadata(entry.path())?;
    if metadata.is_dir() {
      staged_files(&entry.path(), &relative, kind, files)?;
    } else if metadata.is_file() {
      files.push(StagedFile {
        relative,
        path: entry.path(),
        executable: metadata.permissions().mode() & 0o111 != 0,
        kind: kind.clone(),
      });
    }
  }
  Ok(())
}

/// Validates a `RunSpec` with `no_repo = true` and checks that its resolved `cwd` exists and is a directory
fn validate_no_repo_spec(home: &crate::home::Home, spec: &RunSpec) -> Result<(), Refusal> {
  if spec.changes {
    return Err(Refusal::new(Code::BadRequest, "a no_repo run cannot stage changes"));
  }
  if spec.outputs {
    return Err(Refusal::new(Code::BadRequest, "a no_repo run cannot stage repository outputs"));
  }
  if spec.pin.is_some() {
    return Err(Refusal::new(Code::BadRequest, "a no_repo run cannot pin a host slot"));
  }
  if !spec.repo.is_empty() {
    return Err(Refusal::new(Code::BadRequest, "a no_repo run cannot name a repository"));
  }
  if !spec.commit.is_empty() {
    return Err(Refusal::new(Code::BadRequest, "a no_repo run cannot name a commit"));
  }
  resolve_no_repo_cwd(home, spec.cwd.as_deref())?;
  Ok(())
}

/// Resolves and validates `cwd` for a `no_repo` run: `None` runs in the home directory of the host user;
/// `Some` must be an absolute path or start with `~` / `~/`, and must exist as a directory
pub(crate) fn resolve_no_repo_cwd(home: &crate::home::Home, cwd: Option<&str>) -> Result<PathBuf, Refusal> {
  let path = match cwd {
    None => home.dir().to_path_buf(),
    Some("") => return Err(Refusal::new(Code::BadRequest, "cwd cannot be empty")),
    Some(raw) if raw == "~" || raw.starts_with("~/") => home.expand(raw),
    Some(raw) if Path::new(raw).is_absolute() => PathBuf::from(raw),
    Some(raw) => {
      return Err(Refusal::new(Code::BadRequest, format!("cwd {raw:?} must be an absolute path or start with `~`")));
    }
  };
  let metadata = fs::metadata(&path).map_err(|error| Refusal::new(Code::BadRequest, format!("cwd {} is not accessible: {error}", path.display())))?;
  if !metadata.is_dir() {
    return Err(Refusal::new(Code::BadRequest, format!("cwd {} is not a directory", path.display())));
  }
  Ok(path)
}

#[cfg(test)]
#[path = "run_requests_test.rs"]
mod run_requests_test;
