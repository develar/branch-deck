//! The records of an agent (docs/design/agent-runs.md, "The files"): `agent.json`, the queue, the runs and the line of
//! each end. Every file carries its schema and keeps the fields it does not know (`other`), so a `brd` of another
//! version reads what this one wrote and a rewrite keeps what a newer one added; a file of a higher schema (a change an
//! older `brd` would misread, such as a new kind of run) is refused by name (`newer_schema`). A file is written whole by a rename
//! (`write_atomically`); `agent.json` and the queue change under `agent.lock`

use crate::agents_dir::{AgentDir, AgentsDir, entries_of};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use sync_utils::atomic_file::{AtomicWrite, write_atomically};

/// The schema of the files of this `brd`
pub const RECORD_SCHEMA: u32 = 1;

/// The default effort of a run
pub const DEFAULT_EFFORT: &str = "high";

/// The default context of the last turn past which the next run rotates the session
pub const DEFAULT_ROTATE_AT: u64 = 450_000;

/// `agent.json`
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentFile {
  #[serde(default = "record_schema")]
  pub schema: u32,
  pub name: String,
  /// The checkout the runs run in
  pub checkout: PathBuf,
  #[serde(default = "default_effort")]
  pub effort: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub model: Option<String>,
  /// The `claude` the runs start, found on the `PATH` of the spawn
  pub claude: PathBuf,
  /// The environment of every run on top of the supervisor's: `PATH` of the spawn and each `--env`
  #[serde(default)]
  pub env: Vec<EnvVar>,
  /// The context of the last turn past which the next run rotates the session
  #[serde(default = "default_rotate_at")]
  pub rotate_at: u64,
  /// The text of the handoff request, instead of the built-in one
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub handoff_request: Option<PathBuf>,
  /// The text before the prompt of the first run of a rotated session, instead of the built-in one
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub continuation: Option<PathBuf>,
  /// The binary a supervisor hands over to, and the subcommand before `agents` (`cli` of the app binary); each spawn
  /// and resume writes its own, so the binary installed last supervises the next run
  pub program: PathBuf,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub program_subcommand: Option<String>,
  /// Unix seconds
  #[serde(default)]
  pub created_at: u64,
  /// The directory of the scripts it was imported from
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub imported_from: Option<PathBuf>,
  /// The number of the next queued prompt
  #[serde(default = "first_seq")]
  pub next_seq: u64,
  /// Every generation, the current one last
  pub generations: Vec<Generation>,
  #[serde(flatten)]
  pub other: Map<String, Value>,
}

impl AgentFile {
  /// The generation the runs run in now
  ///
  /// # Panics
  /// An agent without a generation, which no spawn or import writes
  pub fn current(&self) -> &Generation {
    self.generations.last().expect("an agent has a generation")
  }

  /// `current`, to change
  ///
  /// # Panics
  /// An agent without a generation
  pub fn current_mut(&mut self) -> &mut Generation {
    self.generations.last_mut().expect("an agent has a generation")
  }
}

const fn record_schema() -> u32 {
  RECORD_SCHEMA
}

fn default_effort() -> String {
  DEFAULT_EFFORT.to_string()
}

const fn default_rotate_at() -> u64 {
  DEFAULT_ROTATE_AT
}

const fn first_seq() -> u64 {
  1
}

/// A variable of the environment of the runs
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnvVar {
  pub key: String,
  pub value: String,
}

/// A session of the agent and its transcript
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Generation {
  /// 1 for the first
  pub n: u32,
  pub session_id: String,
  /// The stream-json transcript, `gen<n>.jsonl` of the agent or the file of an import
  pub transcript: PathBuf,
  /// Whether claude made the session: its transcript holds the init record of `session_id`, so a run resumes it
  #[serde(default)]
  pub session_started: bool,
  /// The handoff it wrote for the next generation, once rotated
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub handoff: Option<PathBuf>,
  /// Unix seconds of its rotation
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub rotated_at: Option<u64>,
  #[serde(flatten)]
  pub other: Map<String, Value>,
}

impl Generation {
  /// Generation `n` of a new session in `transcript`
  pub fn new(n: u32, transcript: PathBuf) -> Self {
    Self {
      n,
      session_id: uuid::Uuid::new_v4().to_string(),
      transcript,
      session_started: false,
      handoff: None,
      rotated_at: None,
      other: Map::new(),
    }
  }
}

/// A queued prompt, `queue/<seq>.json`
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueueEntry {
  #[serde(default = "record_schema")]
  pub schema: u32,
  pub seq: u64,
  /// The text of the prompt, as the file had it at the resume
  pub text: String,
  /// The file the text came from
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub prompt_file: Option<PathBuf>,
  /// The effort of its run instead of the agent's
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub effort: Option<String>,
  /// The model of its run instead of the agent's
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub model: Option<String>,
  #[serde(default)]
  pub queued_at: u64,
  #[serde(flatten)]
  pub other: Map<String, Value>,
}

/// What a run is for
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RunKind {
  /// A prompt of the queue: a brief or a resume
  Prompt,
  /// The request of a handoff before a rotation
  Handoff,
  /// A run that a script started, which an import adopted
  Adopted,
}

/// `runs/<n>.json`: written as the run starts, replaced at its end
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunRecord {
  #[serde(default = "record_schema")]
  pub schema: u32,
  pub run: u32,
  pub generation: u32,
  pub session_id: String,
  pub kind: RunKind,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub prompt_file: Option<PathBuf>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub effort: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub model: Option<String>,
  /// Unix seconds
  pub started_at: u64,
  /// The claude of the run and its start time (`process_scan::process_started`), once it started
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub pid: Option<u32>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub pid_started: Option<u64>,
  /// The process of the supervisor that started the run, and its start time
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub supervisor_pid: Option<u32>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub supervisor_started: Option<u64>,
  /// The length of the transcript as the run started: its records come after it
  #[serde(default)]
  pub transcript_from: u64,
  /// The log of the script of an adopted run, and its length at the import: the end line of the run comes after it
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub adopted_log: Option<PathBuf>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub adopted_log_from: Option<u64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub rotation: Option<Rotation>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub end: Option<RunEnd>,
  #[serde(flatten)]
  pub other: Map<String, Value>,
}

/// How a run ended
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunEnd {
  /// Unix seconds
  pub ended_at: u64,
  /// The exit code of claude; `None` when a signal ended it or nobody saw its exit
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub exit_code: Option<i32>,
  /// The signal that ended claude, or the one a stop sent a claude whose exit nobody saw (`runs/<n>.stop`)
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub signal: Option<i32>,
  /// The claude of a dead supervisor was gone, no stop signalled it, and the transcript holds no result of the run:
  /// nobody saw how it ended
  #[serde(default, skip_serializing_if = "std::ops::Not::not")]
  pub lost: bool,
  /// Why claude did not start
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub error: Option<String>,
  /// The text of the last result record of the run
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub result: Option<String>,
  #[serde(default)]
  pub is_error: bool,
  /// `total_cost_usd` of that result: the cost of the session so far
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub cost_usd: Option<f64>,
  /// The context of the last turn of the session: input, cache read and cache creation tokens
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub context_tokens: Option<u64>,
  #[serde(flatten)]
  pub other: Map<String, Value>,
}

impl RunEnd {
  /// The end at `ended_at` with nothing known of it yet
  pub fn at(ended_at: u64) -> Self {
    Self {
      ended_at,
      exit_code: None,
      signal: None,
      lost: false,
      error: None,
      result: None,
      is_error: false,
      cost_usd: None,
      context_tokens: None,
      other: Map::new(),
    }
  }
}

/// What the rotation before a run did
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Rotation {
  /// A fresh session runs the prompt after the handoff
  Rotated { from: u32, to: u32, handoff: PathBuf },
  /// The old session runs the prompt: why
  Kept { reason: String },
}

/// The line of `ends.jsonl` for an ended run
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EndLine {
  pub name: String,
  pub run: u32,
  pub ended_at: u64,
}

/// Unix seconds now
pub fn now() -> u64 {
  SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs())
}

/// The JSON file at `path`; `None` when it is not there
///
/// # Errors
/// It cannot be read or does not parse, or a newer `brd` wrote it (`newer_schema`)
pub fn read_json<T: DeserializeOwned>(path: &Path) -> std::io::Result<Option<T>> {
  let bytes = match std::fs::read(path) {
    Ok(bytes) => bytes,
    Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
    Err(error) => return Err(error),
  };
  let parse_error = |error: serde_json::Error| std::io::Error::other(format!("{}: {error}", path.display()));
  let value: Value = serde_json::from_slice(&bytes).map_err(parse_error)?;
  if let Some(schema) = value.get("schema").and_then(Value::as_u64).filter(|schema| *schema > u64::from(RECORD_SCHEMA)) {
    return Err(std::io::Error::other(NewerSchema(format!(
      "{} was written by a newer brd (schema {schema}; this brd reads schema {RECORD_SCHEMA}): run the brd that wrote it",
      path.display()
    ))));
  }
  serde_json::from_value(value).map(Some).map_err(parse_error)
}

/// The refusal of a file of a higher schema (`read_json`): an error type of its own, since the kind `Unsupported` is also
/// what std makes of `ENOSYS`, `EOPNOTSUPP` and `ENOTSUP`
#[derive(Debug)]
struct NewerSchema(String);

impl std::fmt::Display for NewerSchema {
  fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    formatter.write_str(&self.0)
  }
}

impl std::error::Error for NewerSchema {}

/// Whether `error` is the refusal of a file of a higher schema (`read_json`), which no reader leaves out
pub fn newer_schema(error: &std::io::Error) -> bool {
  error.get_ref().is_some_and(<dyn std::error::Error + Send + Sync>::is::<NewerSchema>)
}

/// The files of a directory as `read_json` reads them, a file that does not parse left out, a file of a newer `brd`
/// refused
fn read_all<T: DeserializeOwned>(paths: impl Iterator<Item = PathBuf>) -> std::io::Result<Vec<T>> {
  let mut read = Vec::new();
  for path in paths {
    match read_json::<T>(&path) {
      Ok(Some(value)) => read.push(value),
      Err(error) if newer_schema(&error) => return Err(error),
      // gone since the listing, or no JSON of this type
      Ok(None) | Err(_) => {}
    }
  }
  Ok(read)
}

/// `value` written to `path` whole by a rename
///
/// # Errors
/// It cannot be written
pub fn write_json<T: Serialize>(path: &Path, value: &T) -> std::io::Result<()> {
  let mut bytes = serde_json::to_vec_pretty(value).map_err(std::io::Error::other)?;
  bytes.push(b'\n');
  write_atomically(path, &bytes, AtomicWrite::default())
}

/// The agent of `dir`; `None` when there is none
///
/// # Errors
/// `agent.json` cannot be read
pub fn read_agent(dir: &AgentDir) -> std::io::Result<Option<AgentFile>> {
  read_json(&dir.agent_file())
}

/// The lock of a change of `agent.json` and of the queue, held while it lives
pub struct AgentLock {
  _file: File,
}

impl AgentLock {
  /// Wait for the lock of the agent of `dir`
  ///
  /// # Errors
  /// The lock file cannot be opened or locked
  pub fn take(dir: &AgentDir) -> std::io::Result<Self> {
    let file = OpenOptions::new().create(true).truncate(false).write(true).open(dir.agent_lock())?;
    file.lock()?;
    Ok(Self { _file: file })
  }
}

/// Change the agent of `dir` under its lock with `change`, whose answer it returns
///
/// # Errors
/// The agent cannot be read or written, or is gone
pub fn update_agent<T>(dir: &AgentDir, change: impl FnOnce(&mut AgentFile) -> T) -> std::io::Result<T> {
  let _lock = AgentLock::take(dir)?;
  let mut agent = read_agent(dir)?.ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, format!("no agent {}", dir.name())))?;
  let answer = change(&mut agent);
  write_json(&dir.agent_file(), &agent)?;
  Ok(answer)
}

/// The queued prompts of `dir` in their order; an entry that does not parse is left out, one of a newer `brd` refused
///
/// # Errors
/// The queue cannot be read
pub fn queue(dir: &AgentDir) -> std::io::Result<Vec<QueueEntry>> {
  let mut queued: Vec<QueueEntry> = read_all(
    entries_of(&dir.queue_dir())?
      .into_iter()
      .map(|entry| entry.path())
      .filter(|path| path.extension().is_some_and(|extension| extension == "json")),
  )?;
  queued.sort_by_key(|entry| entry.seq);
  Ok(queued)
}

/// The file of the queued prompt `seq`
pub fn queue_file(dir: &AgentDir, seq: u64) -> PathBuf {
  dir.queue_dir().join(format!("{seq:010}.json"))
}

/// A prompt to queue
pub struct Prompt {
  pub text: String,
  pub prompt_file: Option<PathBuf>,
  pub effort: Option<String>,
  pub model: Option<String>,
}

/// Queue `prompt` for the agent of `dir` under its lock, with `change` of the agent in the same write: the entry and
/// the number of prompts queued before it
///
/// # Errors
/// The agent cannot be read or written
pub fn enqueue(dir: &AgentDir, prompt: Prompt, change: impl FnOnce(&mut AgentFile)) -> std::io::Result<(QueueEntry, usize)> {
  let _lock = AgentLock::take(dir)?;
  let mut agent = read_agent(dir)?.ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, format!("no agent {}", dir.name())))?;
  change(&mut agent);
  let ahead = queue(dir)?.len();
  let entry = QueueEntry {
    schema: RECORD_SCHEMA,
    seq: agent.next_seq,
    text: prompt.text,
    prompt_file: prompt.prompt_file,
    effort: prompt.effort,
    model: prompt.model,
    queued_at: now(),
    other: Map::new(),
  };
  agent.next_seq += 1;
  std::fs::create_dir_all(dir.queue_dir())?;
  write_json(&queue_file(dir, entry.seq), &entry)?;
  write_json(&dir.agent_file(), &agent)?;
  Ok((entry, ahead))
}

/// Every run record of `dir` in the order of the runs; a record that does not parse is left out, one of a newer `brd`
/// refused
///
/// # Errors
/// The runs cannot be read
pub fn runs(dir: &AgentDir) -> std::io::Result<Vec<RunRecord>> {
  let mut runs: Vec<RunRecord> = read_all(
    entries_of(&dir.runs_dir())?
      .into_iter()
      .filter(|entry| {
        entry
          .file_name()
          .to_str()
          .and_then(|name| name.strip_suffix(".json"))
          .is_some_and(|number| number.parse::<u32>().is_ok())
      })
      .map(|entry| entry.path()),
  )?;
  runs.sort_by_key(|run| run.run);
  Ok(runs)
}

/// The record of the last run of `dir`: the highest number of `runs/`
///
/// # Errors
/// The runs cannot be read
pub fn last_run(dir: &AgentDir) -> std::io::Result<Option<RunRecord>> {
  let last = entries_of(&dir.runs_dir())?
    .into_iter()
    .filter_map(|entry| {
      entry
        .file_name()
        .to_str()
        .and_then(|name| name.strip_suffix(".json"))
        .and_then(|number| number.parse::<u32>().ok())
    })
    .max();
  last.map_or(Ok(None), |run| read_json(&dir.run_file(run)))
}

/// Append the end of `run` of `name` to `ends.jsonl`, in one write of a whole line
///
/// # Errors
/// The file cannot be written
pub fn append_end(agents: &AgentsDir, line: &EndLine) -> std::io::Result<()> {
  let mut text = serde_json::to_vec(line).map_err(std::io::Error::other)?;
  text.push(b'\n');
  let mut file = OpenOptions::new().create(true).append(true).open(agents.ends_file())?;
  file.write_all(&text)
}

/// Append `line` with the time before it to the log of `dir`: `=== 2026-12-11T06:46:10Z <line>`
pub fn log_line(dir: &AgentDir, line: &str) {
  let time = u32::try_from(now()).map_or_else(|_| String::new(), sync_utils::timestamp::format_utc_timestamp);
  if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(dir.log()) {
    let _ = writeln!(file, "=== {time} {line}");
  }
}
