//! `brd agents <command>`: the arguments, the answers and their words (openspec/specs/cli/agents/spec.md). Every answer
//! is lines for a person by default and one JSON object with `--json`; an error is the JSON error of `brd`

use crate::agents_dir::{AgentDir, AgentsDir, is_valid_name};
use crate::facts::{HeldLease, UnfinishedRun, client_dirs, host_load, leases_of, unfinished_runs};
use crate::records::{
  AgentFile, AgentLock, DEFAULT_EFFORT, DEFAULT_ROTATE_AT, EndLine, EnvVar, Generation, Prompt, RECORD_SCHEMA, Rotation, RunKind, RunRecord, enqueue, last_run, now, queue,
  read_agent, runs, write_json,
};
use crate::supervisor::{Launch, is_alive, revive, start_supervisor, supervise};
use crate::wait::{DEFAULT_CURSOR, Waited, is_valid_cursor, parse_duration, wait_for_ends, wait_until};
use bd_core::error::CliError;
use bd_core::output::SchemaVersion;
use domain_types::error::ErrorCode;
use schemars::JsonSchema;
use serde::Serialize;
use serde_json::Map;
use std::ffi::OsString;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The outputs and refusals of `brd agents --help`
pub const AGENTS_HELP: &str = "\
Commands (the agents directory: the option of each below, else BRD_AGENTS_DIR, else ~/.branch-deck/agents):
  `brd agents spawn <name> --brief <file>` [--effort <e>] [--model <m>] [--dir <checkout>] [--env KEY=VALUE]...
      [--rotate-at <tokens>] [--handoff-request <file>] [--continuation <file>] [--agents-dir <dir>] [--json]: makes
      the agent and runs the brief in a session of a fixed id in the checkout (default: the current directory). Past
      --rotate-at (450000) tokens of context the next run first asks the session for a handoff (@HANDOFF@ of the
      request), then starts a fresh session after the continuation that names it; no handoff keeps the old session
  `brd agents resume <name> --prompt <file>` [--effort <e>] [--model <m>] [--rotate-at <tokens>]
      [--handoff-request <file>] [--continuation <file>] [--agents-dir <dir>] [--json]: queues the text of the file
      (as it is now) and runs it at once on an idle agent, else after the runs before it, each started by the
      supervisor as it ends the run before; --effort and --model for this run only, the rotation from now on
  `brd agents wait [<name>...]` [--timeout <duration>] [--cursor <c>] [--lines <n>] [--agents-dir <dir>] [--json]:
      blocks until a run of them (of every agent without names) ended that the cursor (`default`) was not told of,
      then prints each such end and exits; at once when none of them runs or has a prompt queued. A watch of the
      agents directory wakes it, and a look every 2 s; --timeout (30s, 10m, 4h) exits 124
  `brd agents result <name>` [--run <n>] [--agents-dir <dir>] [--json]: the result of the last ended run, or of run n
  `brd agents list` [--agents-dir <dir>] [--json]: the agents and their state
  `brd agents status [<name>...]` [--agents-dir <dir>] [--json]: a line per agent: running, queued N or idle, the
      start of its run, the context of its last turn, the cost of its sessions, its generation, the leases its name
      holds in the pool of its checkout's repository, its runs of brd-host without their end, the first line of its
      last result; then the load of the host
  `brd agents stop <name>` [--grace <duration>] [--force] [--agents-dir <dir>] [--json]: drops the queued prompts,
      then SIGTERM to the claude of the run, SIGKILL after --grace (30s), and answers once its end is recorded
  `brd agents import --from <dir>` [<name>...] [--env KEY=VALUE]... [--rotate-at <tokens>] [--handoff-request <file>]
      [--continuation <file>] [--agents-dir <dir>] [--json]: adopts the agents of a directory of the scripts without a
      restart: NAME.session, NAME.jsonl (kept where it is), NAME.gen<N>.session and .jsonl, the checkout of the last
      init record of the transcript, the effort and model of the last start line of NAME.log; a run in flight ends
      when the log gets its end line, and the prompts queued meanwhile run after it. Nothing of the directory changes
  `brd agents supervise <name>` [--agents-dir <dir>]: the supervisor that spawn starts in a session of its own; no
      agent's

Outputs: lines; with --json one object (`brd schema agents`):
  spawn   the agent, its session id, its checkout and its directory
  resume  `started`, or `queued` with the runs ahead of it
  wait    each end: the agent, the run, its exit and duration, the first lines of its result; or the idle agents, or
          `timed_out` (exit 124)
  result  the run (number, generation, exit, duration) and the text of its result whole
  list    each agent with running, queued N or idle, and its checkout
  status  each agent with its facts, and the load of the host
  stop    the run it ended and the signal, the prompts it dropped
  import  each agent imported (its generation, session, checkout, whether a run is in flight) or skipped and why

An agent is <agents dir>/<name>/ with agent.json, queue/, runs/<n>.json, gen<g>.jsonl (the stream-json transcript) and
supervisor.log.

Refusals:
  `unknown_agent` (exit 2)     no agent of that name: `brd agents list` names them
  `agent_exists` (exit 4)      spawn: the name is taken; `brd agents resume` gives the agent a prompt
  `host_runs_held` (exit 4)    stop: a checkout of the agent has runs of brd-host without their end; the end of its
                               claude would leave them without a client: wait for them, or `brd agents stop --force` once the
                               user agrees
  `newer_state` (exit 4)       a file of the agents directory was written by a newer brd (a higher `schema`): run the brd
                               that wrote it; nothing was read or written
  `invalid_arguments` (exit 2) a bad name or cursor, a brief or a prompt that is missing or empty, no claude on PATH, a run that
                               has not ended or does not exist
";

/// `brd agents`
#[derive(Debug, clap::Args)]
pub struct AgentsArgs {
  #[command(subcommand)]
  pub command: AgentsCommand,
}

impl AgentsArgs {
  /// The options of its command
  pub const fn options(&self) -> &AgentsOptions {
    match &self.command {
      AgentsCommand::Spawn(args) => &args.options,
      AgentsCommand::Resume(args) => &args.options,
      AgentsCommand::Result(args) => &args.options,
      AgentsCommand::Wait(args) => &args.options,
      AgentsCommand::List(args) => &args.options,
      AgentsCommand::Status(args) => &args.options,
      AgentsCommand::Stop(args) => &args.options,
      AgentsCommand::Import(args) => &args.options,
      AgentsCommand::Supervise(args) => &args.options,
    }
  }
}

/// The options of every command of `brd agents`
#[derive(Debug, Clone, Default, clap::Args)]
pub struct AgentsOptions {
  /// The agents directory; default `BRD_AGENTS_DIR`, else `~/.branch-deck/agents`
  #[arg(long, value_name = "DIR")]
  pub agents_dir: Option<PathBuf>,
  /// Print the answer as one JSON object instead of lines
  #[arg(long)]
  pub json: bool,
}

#[derive(Debug, clap::Subcommand)]
pub enum AgentsCommand {
  /// Make an agent and run its brief: a `claude -p` of a fixed session in the checkout, under a supervisor of its own
  Spawn(SpawnArgs),
  /// Give an agent a prompt: at once when it is idle, else after the prompts queued before it
  Resume(ResumeArgs),
  /// Block until a run ended that the cursor was not told of, print each such end and exit
  Wait(WaitArgs),
  /// The result of a run of an agent, its last ended run by default
  Result(ResultArgs),
  /// The agents of the agents directory with their state
  List(ListArgs),
  /// Every agent with its state, its run, its context, cost, generation, lease and runs of brd-host; then the load
  Status(StatusArgs),
  /// Drop the queue of an agent and end its run: SIGTERM, then SIGKILL after the grace
  Stop(StopArgs),
  /// Adopt the agents of a directory of the scripts with their sessions, without a restart
  Import(ImportArgs),
  /// Run the queue of an agent: the process that a spawn and a resume start, no agent's
  #[command(hide = true)]
  Supervise(SuperviseArgs),
}

#[derive(Debug, clap::Args)]
pub struct SpawnArgs {
  /// The name of the agent: 1 to 64 of `A-Z a-z 0-9 . _ -`
  pub name: String,
  /// The file of the first prompt
  #[arg(long, value_name = "FILE")]
  pub brief: PathBuf,
  /// The effort of its runs
  #[arg(long, default_value = DEFAULT_EFFORT)]
  pub effort: String,
  /// The model of its runs; default the one of claude
  #[arg(long)]
  pub model: Option<String>,
  /// The checkout its runs run in; default the current directory
  #[arg(long, value_name = "CHECKOUT")]
  pub dir: Option<PathBuf>,
  /// A variable of the environment of its runs, `KEY=VALUE`; repeatable. `PATH` is the one of the spawn unless given
  #[arg(long = "env", value_name = "KEY=VALUE")]
  pub env: Vec<String>,
  #[command(flatten)]
  pub rotation: RotationArgs,
  #[command(flatten)]
  pub options: AgentsOptions,
}

/// How an agent rotates its session
#[derive(Debug, Clone, Default, clap::Args)]
pub struct RotationArgs {
  /// The context of the last turn, in tokens, past which the next run first asks for a handoff and starts a fresh
  /// session; default 450000
  #[arg(long, value_name = "TOKENS")]
  pub rotate_at: Option<u64>,
  /// The text of the handoff request, `@HANDOFF@` the file to write; default the built-in one
  #[arg(long, value_name = "FILE")]
  pub handoff_request: Option<PathBuf>,
  /// The text before the prompt of a rotated session, `@NAME@`, `@HANDOFF@` and `@TRANSCRIPT@` in it; default the
  /// built-in one
  #[arg(long, value_name = "FILE")]
  pub continuation: Option<PathBuf>,
}

impl RotationArgs {
  /// Write what it names into `agent`; a file is checked and kept by its absolute path
  ///
  /// # Errors
  /// A file that cannot be read or is empty
  pub fn apply(&self, cwd: &Path, agent: &mut AgentFile) -> Result<(), CliError> {
    if let Some(rotate_at) = self.rotate_at {
      agent.rotate_at = rotate_at;
    }
    let checked = |file: &Path, what: &str| -> Result<PathBuf, CliError> {
      prompt_text(&cwd.join(file), what)?;
      Ok(cwd.join(file))
    };
    if let Some(file) = &self.handoff_request {
      agent.handoff_request = Some(checked(file, "handoff request")?);
    }
    if let Some(file) = &self.continuation {
      agent.continuation = Some(checked(file, "continuation")?);
    }
    Ok(())
  }
}

#[derive(Debug, clap::Args)]
pub struct ResultArgs {
  pub name: String,
  /// The number of the run
  #[arg(long, value_name = "N")]
  pub run: Option<u32>,
  #[command(flatten)]
  pub options: AgentsOptions,
}

#[derive(Debug, clap::Args)]
pub struct ResumeArgs {
  pub name: String,
  /// The file of the prompt; its text is queued as it is now
  #[arg(long, value_name = "FILE")]
  pub prompt: PathBuf,
  /// The effort of this run instead of the agent's
  #[arg(long)]
  pub effort: Option<String>,
  /// The model of this run instead of the agent's
  #[arg(long)]
  pub model: Option<String>,
  #[command(flatten)]
  pub rotation: RotationArgs,
  #[command(flatten)]
  pub options: AgentsOptions,
}

#[derive(Debug, clap::Args)]
pub struct WaitArgs {
  /// The agents to wait for; default every agent
  pub names: Vec<String>,
  /// How long to wait at most: `30s`, `10m`, `4h`; exit 124 when no run ended
  #[arg(long, value_name = "DURATION", value_parser = parse_duration)]
  pub timeout: Option<Duration>,
  /// What this waiter was told: each cursor is told of each end once
  #[arg(long, default_value = DEFAULT_CURSOR)]
  pub cursor: String,
  /// How many lines of each result to print
  #[arg(long, value_name = "N", default_value_t = 5)]
  pub lines: usize,
  #[command(flatten)]
  pub options: AgentsOptions,
}

#[derive(Debug, clap::Args)]
pub struct StatusArgs {
  /// The agents; default every agent
  pub names: Vec<String>,
  #[command(flatten)]
  pub options: AgentsOptions,
}

#[derive(Debug, clap::Args)]
pub struct StopArgs {
  pub name: String,
  /// How long claude has after SIGTERM before SIGKILL
  #[arg(long, value_name = "DURATION", value_parser = parse_duration, default_value = "30s")]
  pub grace: Duration,
  /// Stop it even while a checkout of it has runs of brd-host without their end: its own, its leases (by its name or
  /// its claudes, in every pool of this machine) and the directories of the brd-host clients under its claude. A run
  /// that it started elsewhere and whose client is gone is not seen
  #[arg(long)]
  pub force: bool,
  #[command(flatten)]
  pub options: AgentsOptions,
}

#[derive(Debug, clap::Args)]
pub struct ImportArgs {
  /// The directory of the scripts: NAME.session, NAME.jsonl, NAME.log, NAME.gen<N>.session and .jsonl
  #[arg(long, value_name = "DIR")]
  pub from: PathBuf,
  /// The agents to import; default each NAME.session with its NAME.jsonl
  pub names: Vec<String>,
  /// A variable of the environment of their runs, `KEY=VALUE`; repeatable. `PATH` is the one of the import unless given
  #[arg(long = "env", value_name = "KEY=VALUE")]
  pub env: Vec<String>,
  #[command(flatten)]
  pub rotation: RotationArgs,
  #[command(flatten)]
  pub options: AgentsOptions,
}

#[derive(Debug, clap::Args)]
pub struct ListArgs {
  #[command(flatten)]
  pub options: AgentsOptions,
}

#[derive(Debug, clap::Args)]
pub struct SuperviseArgs {
  pub name: String,
  #[command(flatten)]
  pub options: AgentsOptions,
}

/// What `brd agents` runs with: the process, the binary a supervisor starts from, and how it starts
#[derive(Debug, Clone)]
pub struct AgentsContext {
  pub cwd: PathBuf,
  pub home: Option<PathBuf>,
  /// `PATH`, where `claude` is found and which the runs get
  pub path: Option<OsString>,
  /// `BRD_AGENTS_DIR`
  pub agents_dir_variable: Option<OsString>,
  /// The binary of `brd agents supervise`, and the subcommand before `agents` (`cli` of the app binary)
  pub program: PathBuf,
  pub program_subcommand: Option<String>,
  pub launch: Launch,
}

/// The answer of a command of `brd agents`
#[derive(Debug, Serialize)]
#[serde(untagged)]
pub enum AgentsAnswer {
  Spawn(SpawnOutput),
  Resume(ResumeOutput),
  Wait(WaitOutput),
  Result(Box<ResultOutput>),
  List(ListOutput),
  Status(StatusOutput),
  Stop(StopOutput),
  Import(ImportOutput),
  /// `supervise` prints nothing
  Supervised,
}

impl AgentsAnswer {
  /// The lines of the answer for a person
  pub fn text(&self) -> String {
    match self {
      Self::Spawn(output) => format!(
        "{}: spawned, session {}, in {}; its directory {}\n",
        output.name, output.session_id, output.checkout, output.directory
      ),
      Self::Resume(output) => match output.state {
        ResumeState::Started => format!("{}: started\n", output.name),
        ResumeState::Queued => format!("{}: queued, {} run{} ahead\n", output.name, output.ahead, if output.ahead == 1 { "" } else { "s" }),
      },
      Self::Wait(output) => wait_text(output),
      Self::Result(output) => result_text(output),
      Self::List(output) => output.agents.iter().fold(String::new(), |mut text, agent| {
        let _ = writeln!(text, "{:<24} {:<10} {}", agent.name, agent.state.word(agent.queued), agent.checkout);
        text
      }),
      Self::Status(output) => status_text(output),
      Self::Stop(output) => stop_text(output),
      Self::Import(output) => import_text(output),
      Self::Supervised => String::new(),
    }
  }

  /// The exit code of the answer: 124 for a wait that timed out
  pub const fn exit_code(&self) -> i32 {
    match self {
      Self::Wait(WaitOutput { timed_out: true, .. }) => TIMED_OUT_EXIT,
      _ => 0,
    }
  }
}

/// `brd agents spawn`
#[derive(Debug, Serialize, JsonSchema)]
pub struct SpawnOutput {
  pub schema: SchemaVersion,
  pub name: String,
  /// The directory of the agent
  pub directory: String,
  pub checkout: String,
  pub session_id: String,
  pub effort: String,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub model: Option<String>,
}

/// `brd agents resume`
#[derive(Debug, Serialize, JsonSchema)]
pub struct ResumeOutput {
  pub schema: SchemaVersion,
  pub name: String,
  pub state: ResumeState,
  /// The runs before it: the one that goes on and the prompts queued before it
  pub ahead: usize,
  /// The number of the prompt in the queue of the agent
  pub seq: u64,
}

/// What a resume did with its prompt
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ResumeState {
  /// The agent was idle: its supervisor runs the prompt now
  Started,
  /// The prompt runs after the runs ahead of it
  Queued,
}

/// The exit code of a wait that timed out, as of `timeout(1)`
pub const TIMED_OUT_EXIT: i32 = 124;

/// `brd agents wait`
#[derive(Debug, Serialize, JsonSchema)]
pub struct WaitOutput {
  pub schema: SchemaVersion,
  pub cursor: String,
  /// The ends the cursor was not told of, oldest first; now told
  pub ended: Vec<EndedRun>,
  /// No end came, and none of these agents runs or has a prompt queued: no end can come
  #[serde(skip_serializing_if = "Vec::is_empty")]
  pub idle: Vec<String>,
  /// No end came before `--timeout` (exit 124)
  #[serde(skip_serializing_if = "std::ops::Not::not")]
  pub timed_out: bool,
}

/// An end that a wait tells of
#[derive(Debug, Serialize, JsonSchema)]
pub struct EndedRun {
  pub name: String,
  #[serde(flatten)]
  pub run: RunOutput,
  /// The first `--lines` lines of the result
  pub result_head: Vec<String>,
}

/// `brd agents result`
#[derive(Debug, Serialize, JsonSchema)]
pub struct ResultOutput {
  pub schema: SchemaVersion,
  pub name: String,
  #[serde(flatten)]
  pub run: RunOutput,
}

/// A run as an answer names it
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct RunOutput {
  pub run: u32,
  pub generation: u32,
  pub session_id: String,
  pub kind: RunKind,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub prompt_file: Option<String>,
  /// Unix seconds
  pub started_at: u64,
  /// Unix seconds; omitted while it runs
  #[serde(skip_serializing_if = "Option::is_none")]
  pub ended_at: Option<u64>,
  /// Seconds from its start to its end, or to now while it runs
  pub duration_seconds: u64,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub exit_code: Option<i32>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub signal: Option<i32>,
  /// Nobody saw how it ended: its supervisor and its claude were gone
  #[serde(skip_serializing_if = "std::ops::Not::not")]
  pub lost: bool,
  /// Why claude did not start
  #[serde(skip_serializing_if = "Option::is_none")]
  pub error: Option<String>,
  /// The text of its last result record
  #[serde(skip_serializing_if = "Option::is_none")]
  pub result: Option<String>,
  #[serde(skip_serializing_if = "std::ops::Not::not")]
  pub is_error: bool,
  /// The cost of the session at its end, in US dollars
  #[serde(skip_serializing_if = "Option::is_none")]
  pub cost_usd: Option<f64>,
  /// The context of the last turn of the session at its end, in tokens
  #[serde(skip_serializing_if = "Option::is_none")]
  pub context_tokens: Option<u64>,
  /// What the rotation before it did: a fresh session after a handoff, or the old one kept
  #[serde(skip_serializing_if = "Option::is_none")]
  pub rotation: Option<Rotation>,
}

impl RunOutput {
  pub fn of(record: &RunRecord) -> Self {
    let end = record.end.as_ref();
    Self {
      run: record.run,
      generation: record.generation,
      session_id: record.session_id.clone(),
      kind: record.kind,
      prompt_file: record.prompt_file.as_ref().map(|file| file.display().to_string()),
      started_at: record.started_at,
      ended_at: end.map(|end| end.ended_at),
      duration_seconds: end.map_or_else(now, |end| end.ended_at).saturating_sub(record.started_at),
      exit_code: end.and_then(|end| end.exit_code),
      signal: end.and_then(|end| end.signal),
      lost: end.is_some_and(|end| end.lost),
      error: end.and_then(|end| end.error.clone()),
      result: end.and_then(|end| end.result.clone()),
      is_error: end.is_some_and(|end| end.is_error),
      cost_usd: end.and_then(|end| end.cost_usd),
      context_tokens: end.and_then(|end| end.context_tokens),
      rotation: record.rotation.clone(),
    }
  }

  /// `rotated the session: generation 1 to 2`, `rotation kept the session: no handoff written`
  pub fn rotation_word(&self) -> Option<String> {
    self.rotation.as_ref().map(|rotation| match rotation {
      Rotation::Rotated { from, to, .. } => format!("rotated the session: generation {from} to {to}"),
      Rotation::Kept { reason } => format!("rotation kept the session: {reason}"),
    })
  }

  /// `exit 0`, `signal 15`, `lost`, `not started: …`
  pub fn exit_word(&self) -> String {
    if let Some(code) = self.exit_code {
      return format!("exit {code}");
    }
    if let Some(signal) = self.signal {
      return format!("signal {signal}");
    }
    if self.lost {
      return "lost".to_string();
    }
    self.error.as_ref().map_or_else(|| "exit unknown".to_string(), |error| format!("not started: {error}"))
  }
}

/// `brd agents list`
#[derive(Debug, Serialize, JsonSchema)]
pub struct ListOutput {
  pub schema: SchemaVersion,
  pub agents: Vec<ListedAgent>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct ListedAgent {
  pub name: String,
  pub state: AgentState,
  /// The prompts queued
  pub queued: usize,
  pub checkout: String,
}

/// What an agent does now
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AgentState {
  /// A run goes on
  Running,
  /// No run goes on, and prompts are queued
  Queued,
  /// No run goes on, and nothing is queued
  Idle,
}

impl AgentState {
  /// `running`, `queued 2`, `idle`
  pub fn word(self, queued: usize) -> String {
    match self {
      Self::Running if queued > 0 => format!("running, {queued} queued"),
      Self::Running => "running".to_string(),
      Self::Queued => format!("queued {queued}"),
      Self::Idle => "idle".to_string(),
    }
  }
}

/// The state of the agent of `dir` and its run that goes on
///
/// # Errors
/// Its records cannot be read
pub fn state_of(dir: &AgentDir) -> std::io::Result<(AgentState, Option<RunRecord>, usize)> {
  let queued = queue(dir)?.len();
  // a run without its end goes on while its claude or its supervisor lives: the supervisor records the end after the
  // exit of claude
  let current = last_run(dir)?.filter(|record| record.end.is_none() && (is_alive(record.pid, record.pid_started) || is_alive(record.supervisor_pid, record.supervisor_started)));
  let state = match (&current, queued) {
    (Some(_), _) => AgentState::Running,
    (None, 0) => AgentState::Idle,
    (None, _) => AgentState::Queued,
  };
  Ok((state, current, queued))
}

/// Run `args`
///
/// # Errors
/// The refusal or the failure of the command
pub fn agents(context: &AgentsContext, args: &AgentsArgs) -> Result<AgentsAnswer, CliError> {
  if cfg!(not(unix)) {
    return Err(CliError::new(ErrorCode::InvalidArguments, "brd agents runs on Linux and macOS"));
  }
  let agents = AgentsDir::resolve(
    args.options().agents_dir.as_deref(),
    context.agents_dir_variable.clone(),
    context.home.as_deref(),
    &context.cwd,
  )
  .ok_or_else(|| CliError::new(ErrorCode::InvalidArguments, "No agents directory: pass --agents-dir or set BRD_AGENTS_DIR"))?;
  match &args.command {
    AgentsCommand::Spawn(spawn_args) => spawn_agent(context, &agents, spawn_args).map(AgentsAnswer::Spawn),
    AgentsCommand::Resume(resume_args) => resume(context, &agents, resume_args).map(AgentsAnswer::Resume),
    AgentsCommand::Wait(wait_args) => wait(&agents, wait_args, &context.launch).map(AgentsAnswer::Wait),
    AgentsCommand::Result(result_args) => result(&agents, result_args, &context.launch).map(|output| AgentsAnswer::Result(Box::new(output))),
    AgentsCommand::List(_) => list(&agents, &context.launch).map(AgentsAnswer::List),
    AgentsCommand::Status(status_args) => status(context, &agents, status_args).map(AgentsAnswer::Status),
    AgentsCommand::Stop(stop_args) => stop(context, &agents, stop_args).map(AgentsAnswer::Stop),
    AgentsCommand::Import(import_args) => import(context, &agents, import_args).map(AgentsAnswer::Import),
    AgentsCommand::Supervise(supervise_args) => supervise(&agents, &supervise_args.name, &context.launch)
      .map(|()| AgentsAnswer::Supervised)
      .map_err(|error| io_error(&error)),
  }
}

/// `revive` for a command that reads: a supervisor that cannot start is in the log, not a failure of the read
fn revive_or_warn(agents: &AgentsDir, dir: &AgentDir, launch: &Launch) {
  if let Err(error) = revive(agents, dir, launch) {
    tracing::warn!(%error, name = dir.name(), "cannot start the supervisor of work without one");
  }
}

/// A failure to read or write the files of the agents; `newer_state` for a file that a newer brd wrote
pub fn io_error(error: &std::io::Error) -> CliError {
  if crate::records::newer_schema(error) {
    return CliError::new(ErrorCode::NewerState, error.to_string());
  }
  CliError::new(ErrorCode::Internal, format!("The files of the agents: {error}"))
}

/// The agent `name` of `agents` and its record
///
/// # Errors
/// `unknown_agent`, or its record cannot be read
pub fn known_agent(agents: &AgentsDir, name: &str) -> Result<(AgentDir, AgentFile), CliError> {
  let dir = agents.agent(name);
  let agent = if is_valid_name(name) {
    read_agent(&dir).map_err(|error| io_error(&error))?
  } else {
    None
  };
  agent.map(|agent| (dir, agent)).ok_or_else(|| {
    CliError::new(
      ErrorCode::UnknownAgent,
      format!("No agent {name} in {}: `brd agents list` names them", agents.root().display()),
    )
  })
}

/// The text of a prompt file: `invalid_arguments` when it is missing or empty
///
/// # Errors
/// The file is missing, unreadable or empty
pub fn prompt_text(file: &Path, what: &str) -> Result<String, CliError> {
  let text = std::fs::read_to_string(file).map_err(|error| CliError::new(ErrorCode::InvalidArguments, format!("Cannot read the {what} {}: {error}", file.display())))?;
  if text.trim().is_empty() {
    return Err(CliError::new(ErrorCode::InvalidArguments, format!("The {what} {} is empty", file.display())));
  }
  Ok(text)
}

/// `brd agents spawn`
fn spawn_agent(context: &AgentsContext, agents: &AgentsDir, args: &SpawnArgs) -> Result<SpawnOutput, CliError> {
  if !is_valid_name(&args.name) {
    return Err(CliError::new(
      ErrorCode::InvalidArguments,
      format!("`{}` is no name of an agent: 1 to 64 of A-Z a-z 0-9 . _ -, not starting with a dot", args.name),
    ));
  }
  let text = prompt_text(&args.brief, "brief")?;
  let checkout = context.cwd.join(args.dir.as_deref().unwrap_or_else(|| Path::new(".")));
  let checkout = std::fs::canonicalize(&checkout)
    .ok()
    .filter(|checkout| checkout.is_dir())
    .ok_or_else(|| CliError::new(ErrorCode::InvalidArguments, format!("The checkout {} is no directory", checkout.display())))?;
  let (claude, env) = claude_and_env(context, &args.env)?;
  let dir = agents.agent(&args.name);
  std::fs::create_dir_all(dir.path()).map_err(|error| io_error(&error))?;
  let generation = Generation::new(1, dir.transcript(1));
  let agent = AgentFile {
    schema: RECORD_SCHEMA,
    name: args.name.clone(),
    checkout: checkout.clone(),
    effort: args.effort.clone(),
    model: args.model.clone(),
    claude,
    env,
    rotate_at: DEFAULT_ROTATE_AT,
    handoff_request: None,
    continuation: None,
    program: context.program.clone(),
    program_subcommand: context.program_subcommand.clone(),
    created_at: now(),
    imported_from: None,
    next_seq: 1,
    generations: vec![generation.clone()],
    other: Map::new(),
  };
  let mut agent = agent;
  args.rotation.apply(&context.cwd, &mut agent)?;
  {
    let _lock = AgentLock::take(&dir).map_err(|error| io_error(&error))?;
    if dir.agent_file().exists() {
      return Err(CliError::new(
        ErrorCode::AgentExists,
        format!("The agent {} exists: `brd agents resume {} --prompt <file>` gives it a prompt", args.name, args.name),
      ));
    }
    write_json(&dir.agent_file(), &agent).map_err(|error| io_error(&error))?;
  }
  let prompt = Prompt {
    text,
    prompt_file: Some(context.cwd.join(&args.brief)),
    effort: None,
    model: None,
  };
  enqueue(&dir, prompt, |_| {}).map_err(|error| io_error(&error))?;
  start_supervisor(agents, &args.name, &context.launch).map_err(|error| io_error(&error))?;
  Ok(SpawnOutput {
    schema: SchemaVersion,
    name: args.name.clone(),
    directory: dir.path().display().to_string(),
    checkout: checkout.display().to_string(),
    session_id: generation.session_id,
    effort: args.effort.clone(),
    model: args.model.clone(),
  })
}

/// The `claude` of the `PATH` and the environment of the runs of `pairs`
///
/// # Errors
/// No `claude` on the `PATH`, or a pair that is no `KEY=VALUE`
fn claude_and_env(context: &AgentsContext, pairs: &[String]) -> Result<(PathBuf, Vec<EnvVar>), CliError> {
  let claude = context
    .path
    .as_deref()
    .and_then(|path| sync_utils::child_process::find_executable("claude", path))
    .ok_or_else(|| CliError::new(ErrorCode::InvalidArguments, "No `claude` on PATH"))?;
  Ok((claude, run_env(context, pairs)?))
}

/// The environment of the runs: each `KEY=VALUE` of `pairs`, and `PATH` of the spawn unless one of them names it
///
/// # Errors
/// A pair without `=` or with an empty key
pub fn run_env(context: &AgentsContext, pairs: &[String]) -> Result<Vec<EnvVar>, CliError> {
  let mut env = Vec::new();
  for pair in pairs {
    let (key, value) = pair
      .split_once('=')
      .filter(|(key, _)| !key.is_empty())
      .ok_or_else(|| CliError::new(ErrorCode::InvalidArguments, format!("`--env {pair}` is no KEY=VALUE")))?;
    env.push(EnvVar {
      key: key.to_string(),
      value: value.to_string(),
    });
  }
  if !env.iter().any(|variable| variable.key == "PATH")
    && let Some(path) = context.path.as_deref().and_then(|path| path.to_str())
  {
    env.insert(
      0,
      EnvVar {
        key: "PATH".to_string(),
        value: path.to_string(),
      },
    );
  }
  Ok(env)
}

/// `brd agents result`
fn result(agents: &AgentsDir, args: &ResultArgs, launch: &Launch) -> Result<ResultOutput, CliError> {
  let (dir, _) = known_agent(agents, &args.name)?;
  revive_or_warn(agents, &dir, launch);
  let records = runs(&dir).map_err(|error| io_error(&error))?;
  let record = match args.run {
    Some(run) => records
      .into_iter()
      .find(|record| record.run == run)
      .ok_or_else(|| CliError::new(ErrorCode::InvalidArguments, format!("The agent {} has no run {run}", args.name)))?,
    None => records
      .into_iter()
      .rev()
      .find(|record| record.end.is_some() && record.kind != RunKind::Handoff)
      .ok_or_else(|| CliError::new(ErrorCode::InvalidArguments, format!("No run of the agent {} has ended", args.name)))?,
  };
  if record.end.is_none() {
    return Err(CliError::new(
      ErrorCode::InvalidArguments,
      format!("Run {} of the agent {} has not ended: `brd agents wait {}` waits for it", record.run, args.name, args.name),
    ));
  }
  Ok(ResultOutput {
    schema: SchemaVersion,
    name: args.name.clone(),
    run: RunOutput::of(&record),
  })
}

/// `brd agents resume`: the prompt queued with the program of this brd as the one the supervisor hands over to, then
/// a supervisor started, which exits at once when one runs
fn resume(context: &AgentsContext, agents: &AgentsDir, args: &ResumeArgs) -> Result<ResumeOutput, CliError> {
  let (dir, _) = known_agent(agents, &args.name)?;
  let text = prompt_text(&args.prompt, "prompt")?;
  let (state, _, _) = state_of(&dir).map_err(|error| io_error(&error))?;
  // the files of the rotation are checked before anything is queued, then written with the entry
  let mut rotation = read_agent(&dir)
    .map_err(|error| io_error(&error))?
    .ok_or_else(|| io_error(&std::io::Error::other("the agent went")))?;
  args.rotation.apply(&context.cwd, &mut rotation)?;
  let prompt = Prompt {
    text,
    prompt_file: Some(context.cwd.join(&args.prompt)),
    effort: args.effort.clone(),
    model: args.model.clone(),
  };
  let (entry, queued_before) = enqueue(&dir, prompt, |agent| {
    agent.program.clone_from(&context.program);
    agent.program_subcommand.clone_from(&context.program_subcommand);
    agent.rotate_at = rotation.rotate_at;
    agent.handoff_request = rotation.handoff_request;
    agent.continuation = rotation.continuation;
  })
  .map_err(|error| io_error(&error))?;
  start_supervisor(agents, &args.name, &context.launch).map_err(|error| io_error(&error))?;
  let ahead = queued_before + usize::from(state == AgentState::Running);
  Ok(ResumeOutput {
    schema: SchemaVersion,
    name: args.name.clone(),
    state: if ahead == 0 { ResumeState::Started } else { ResumeState::Queued },
    ahead,
    seq: entry.seq,
  })
}

/// `brd agents wait`
fn wait(agents: &AgentsDir, args: &WaitArgs, launch: &Launch) -> Result<WaitOutput, CliError> {
  if !is_valid_cursor(&args.cursor) {
    return Err(CliError::new(ErrorCode::InvalidArguments, format!("`{}` is no name of a cursor", args.cursor)));
  }
  for name in &args.names {
    known_agent(agents, name)?;
  }
  let idle = |ends: &[EndLine]| -> std::io::Result<Option<Vec<String>>> {
    let names = if args.names.is_empty() { agents.names()? } else { args.names.clone() };
    for name in &names {
      let dir = agents.agent(name);
      // work whose supervisor died gets one, whose end the wait then waits for
      if revive(agents, &dir, launch)? || state_of(&dir)?.0 != AgentState::Idle || !line_written(&dir, ends)? {
        return Ok(None);
      }
    }
    Ok(Some(names))
  };
  let waited = wait_for_ends(agents, &args.names, &args.cursor, args.timeout, &idle).map_err(|error| io_error(&error))?;
  let mut output = WaitOutput {
    schema: SchemaVersion,
    cursor: args.cursor.clone(),
    ended: Vec::new(),
    idle: Vec::new(),
    timed_out: false,
  };
  match waited {
    Waited::Ended(untold) => {
      for end in untold {
        let dir = agents.agent(&end.name);
        let Some(record) = crate::records::read_json::<RunRecord>(&dir.run_file(end.run)).map_err(|error| io_error(&error))? else {
          continue;
        };
        let run = RunOutput::of(&record);
        let result_head = run.result.as_deref().unwrap_or_default().lines().take(args.lines).map(str::to_string).collect();
        output.ended.push(EndedRun { name: end.name, run, result_head });
      }
    }
    Waited::Idle(names) => output.idle = names,
    Waited::TimedOut => output.timed_out = true,
  }
  Ok(output)
}

/// How long after the end of a run its line may be missing from `ends.jsonl`: the supervisor appends it after the record,
/// and one that died between the two never does
const LINE_GRACE: u64 = 10;

/// Whether the end of the last run of `dir` is among `ends`, the supervisor having appended its line after the record;
/// a run without an end, of a handoff, or whose record was written `LINE_GRACE` ago counts as written (not its
/// `ended_at`, which is earlier for a run whose claude nobody saw end)
fn line_written(dir: &AgentDir, ends: &[EndLine]) -> std::io::Result<bool> {
  let Some(last) = last_run(dir)? else { return Ok(true) };
  if last.end.is_none() || last.kind == RunKind::Handoff || ends.iter().any(|line| line.name == dir.name() && line.run >= last.run) {
    return Ok(true);
  }
  let written = std::fs::metadata(dir.run_file(last.run))?.modified()?;
  Ok(written.elapsed().is_ok_and(|elapsed| elapsed.as_secs() >= LINE_GRACE))
}

/// The lines of `brd agents wait`: each end, its result's first lines under it
fn wait_text(output: &WaitOutput) -> String {
  let mut text = String::new();
  for end in &output.ended {
    let _ = writeln!(
      text,
      "{} run {}: {} after {}",
      end.name,
      end.run.run,
      end.run.exit_word(),
      duration_text(end.run.duration_seconds)
    );
    if let Some(rotation) = end.run.rotation_word() {
      let _ = writeln!(text, "  ({rotation})");
    }
    for line in &end.result_head {
      let _ = writeln!(text, "  {line}");
    }
  }
  if !output.idle.is_empty() {
    let _ = writeln!(text, "nothing to wait for: {} idle", output.idle.join(", "));
  } else if output.ended.is_empty() && !output.timed_out {
    text.push_str("nothing to wait for: no agent\n");
  }
  if output.timed_out {
    text.push_str("timed out: no run ended\n");
  }
  text
}

/// The lines of `brd agents result`: the run, then its result whole
fn result_text(output: &ResultOutput) -> String {
  let run = &output.run;
  let mut text = format!(
    "{} run {} (generation {}): {}, {}\n",
    output.name,
    run.run,
    run.generation,
    run.exit_word(),
    duration_text(run.duration_seconds)
  );
  if let Some(result) = &run.result {
    text.push('\n');
    text.push_str(result);
    if !result.ends_with('\n') {
      text.push('\n');
    }
  }
  text
}

/// `brd agents list`
fn list(agents: &AgentsDir, launch: &Launch) -> Result<ListOutput, CliError> {
  let mut listed = Vec::new();
  for name in agents.names().map_err(|error| io_error(&error))? {
    let dir = agents.agent(&name);
    let Some(agent) = read_agent(&dir).map_err(|error| io_error(&error))? else { continue };
    revive_or_warn(agents, &dir, launch);
    let (state, _, queued) = state_of(&dir).map_err(|error| io_error(&error))?;
    listed.push(ListedAgent {
      name,
      state,
      queued,
      checkout: agent.checkout.display().to_string(),
    });
  }
  Ok(ListOutput {
    schema: SchemaVersion,
    agents: listed,
  })
}

/// `45s`, `12m 3s`, `2h 5m`
pub fn duration_text(seconds: u64) -> String {
  match seconds {
    0..60 => format!("{seconds}s"),
    60..3600 => format!("{}m {}s", seconds / 60, seconds % 60),
    _ => format!("{}h {}m", seconds / 3600, seconds % 3600 / 60),
  }
}

/// `brd agents status`
#[derive(Debug, Serialize, JsonSchema)]
pub struct StatusOutput {
  pub schema: SchemaVersion,
  pub agents: Vec<AgentStatus>,
  pub host: HostOutput,
}

/// The facts of an agent
#[derive(Debug, Serialize, JsonSchema)]
pub struct AgentStatus {
  pub name: String,
  pub state: AgentState,
  pub queued: usize,
  pub checkout: String,
  pub generation: u32,
  pub session_id: String,
  /// The run that goes on
  #[serde(skip_serializing_if = "Option::is_none")]
  pub run: Option<RunOutput>,
  /// The context of the last turn of the session now, in tokens
  #[serde(skip_serializing_if = "Option::is_none")]
  pub context_tokens: Option<u64>,
  /// The cost of its sessions, every generation, in US dollars
  #[serde(skip_serializing_if = "Option::is_none")]
  pub cost_usd: Option<f64>,
  /// Its last ended run but a handoff
  #[serde(skip_serializing_if = "Option::is_none")]
  pub last: Option<RunOutput>,
  /// The first line of its last result: of `last`, else of the last result of its transcript (an imported agent)
  #[serde(skip_serializing_if = "Option::is_none")]
  pub last_line: Option<String>,
  /// The leases its name holds in the pool of the repository of its checkout
  pub leases: Vec<LeaseOutput>,
  /// The runs of brd-host without their end in its checkout and its leases
  pub host_runs: Vec<HostRunOutput>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct LeaseOutput {
  pub lease_id: String,
  pub path: String,
  /// Unix seconds
  pub leased_at: u64,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct HostRunOutput {
  pub run: String,
  pub checkout: String,
  /// Why the run records of the checkout could not be read: a run may go on there
  #[serde(skip_serializing_if = "Option::is_none")]
  pub unreadable: Option<String>,
}

/// The load of the host
#[derive(Debug, Serialize, JsonSchema)]
pub struct HostOutput {
  /// Over 1, 5 and 15 minutes; omitted where the system does not tell
  #[serde(skip_serializing_if = "Option::is_none")]
  pub load: Option<Vec<f64>>,
  pub cores: usize,
}

/// `brd agents status`
fn status(context: &AgentsContext, agents: &AgentsDir, args: &StatusArgs) -> Result<StatusOutput, CliError> {
  let names = if args.names.is_empty() {
    agents.names().map_err(|error| io_error(&error))?
  } else {
    args.names.clone()
  };
  let mut statuses = Vec::new();
  for name in &names {
    let (dir, agent) = known_agent(agents, name)?;
    revive_or_warn(agents, &dir, &context.launch);
    let (state, current, queued) = state_of(&dir).map_err(|error| io_error(&error))?;
    let last = runs(&dir)
      .map_err(|error| io_error(&error))?
      .into_iter()
      .rev()
      .find(|record| record.end.is_some() && record.kind != RunKind::Handoff);
    let generation = agent.current();
    let costs: Vec<f64> = agent
      .generations
      .iter()
      .filter_map(|generation| crate::transcript::last_result(&generation.transcript).and_then(|result| result.cost_usd))
      .collect();
    let (leases, held) = held_runs(context, &dir, &agent).map_err(|error| io_error(&error))?;
    let host_runs = held
      .into_iter()
      .map(|run| HostRunOutput {
        run: run.run,
        checkout: run.checkout.display().to_string(),
        unreadable: run.unreadable,
      })
      .collect();
    statuses.push(AgentStatus {
      name: name.clone(),
      state,
      queued,
      checkout: agent.checkout.display().to_string(),
      generation: generation.n,
      session_id: generation.session_id.clone(),
      run: current.as_ref().map(RunOutput::of),
      context_tokens: crate::transcript::last_context(&generation.transcript),
      cost_usd: (!costs.is_empty()).then(|| costs.iter().sum()),
      last_line: last
        .as_ref()
        .and_then(|last| last.end.as_ref())
        .and_then(|end| end.result.clone())
        .or_else(|| crate::transcript::last_result(&generation.transcript).and_then(|result| result.text))
        .and_then(|result| result.lines().next().map(str::to_string)),
      last: last.as_ref().map(RunOutput::of),
      leases: leases.iter().map(lease_output).collect(),
      host_runs,
    });
  }
  let load = host_load();
  Ok(StatusOutput {
    schema: SchemaVersion,
    agents: statuses,
    host: HostOutput {
      load: load.load.map(|load| load.to_vec()),
      cores: load.cores,
    },
  })
}

fn lease_output(lease: &HeldLease) -> LeaseOutput {
  LeaseOutput {
    lease_id: lease.id.clone(),
    path: lease.path.display().to_string(),
    leased_at: lease.leased_at,
  }
}

/// `312k`, `950`
fn tokens_text(tokens: u64) -> String {
  if tokens >= 1000 { format!("{}k", tokens / 1000) } else { tokens.to_string() }
}

/// The UTC time of unix `seconds`
fn time_text(seconds: u64) -> String {
  u32::try_from(seconds).map_or_else(|_| seconds.to_string(), sync_utils::timestamp::format_utc_timestamp)
}

/// The leases of the agent of `dir` and the runs of brd-host without their end in its checkouts: its own, each lease
/// that its name or one of its claudes took in a pool of this machine, and the directory of each brd-host client that
/// runs under one of its claudes. A run that it started elsewhere and whose client is gone is not among them
fn held_runs(context: &AgentsContext, dir: &AgentDir, agent: &AgentFile) -> std::io::Result<(Vec<HeldLease>, Vec<UnfinishedRun>)> {
  let claudes: Vec<(u32, u64)> = runs(dir)?.iter().filter_map(|record| record.pid.zip(record.pid_started)).collect();
  let leases = leases_of(&agent.checkout, dir.name(), &claudes, context.home.as_deref());
  let mut checkouts: Vec<PathBuf> = std::iter::once(agent.checkout.clone()).chain(leases.iter().map(|lease| lease.path.clone())).collect();
  for client in client_dirs(&claudes) {
    if !checkouts.iter().any(|checkout| client.starts_with(checkout)) {
      checkouts.push(client);
    }
  }
  let mut held: Vec<UnfinishedRun> = checkouts.iter().flat_map(|checkout| unfinished_runs(checkout)).collect();
  held.dedup();
  Ok((leases, held))
}

/// The lines of `brd agents status`: one per agent, then the load
fn status_text(output: &StatusOutput) -> String {
  let mut text = String::new();
  for agent in &output.agents {
    let mut line = format!("{:<20} {}", agent.name, agent.state.word(agent.queued));
    if let Some(run) = &agent.run {
      let kind = if run.kind == RunKind::Handoff { " (handoff)" } else { "" };
      let _ = write!(
        line,
        ": run {}{kind} since {} ({})",
        run.run,
        time_text(run.started_at),
        duration_text(run.duration_seconds)
      );
    }
    let _ = write!(
      line,
      "  ctx {}  ${:.2}  gen {}",
      agent.context_tokens.map_or_else(|| "-".to_string(), tokens_text),
      agent.cost_usd.unwrap_or_default(),
      agent.generation
    );
    for lease in &agent.leases {
      let _ = write!(line, "  lease {}", lease.path);
    }
    if !agent.host_runs.is_empty() {
      let runs: Vec<String> = agent
        .host_runs
        .iter()
        .map(|run| {
          if run.unreadable.is_some() {
            format!("unreadable in {}", run.checkout)
          } else {
            run.run.clone()
          }
        })
        .collect();
      let _ = write!(line, "  host runs {}", runs.join(" "));
    }
    let first = agent.last_line.as_deref().unwrap_or_default();
    if let Some(last) = &agent.last {
      let _ = write!(line, "  last run {} {}: {first}", last.run, last.exit_word());
      if let Some(Rotation::Kept { .. }) = &last.rotation {
        let _ = write!(line, " ({})", last.rotation_word().unwrap_or_default());
      }
    } else if !first.is_empty() {
      let _ = write!(line, "  last: {first}");
    }
    text.push_str(&line);
    text.push('\n');
  }
  match output.host.load.as_deref() {
    Some([one, five, fifteen]) => {
      let _ = writeln!(text, "load {one:.2} {five:.2} {fifteen:.2} on {} cores", output.host.cores);
    }
    _ => {
      let _ = writeln!(text, "load unknown on {} cores", output.host.cores);
    }
  }
  text
}

/// `brd agents stop`
#[derive(Debug, Serialize, JsonSchema)]
pub struct StopOutput {
  pub schema: SchemaVersion,
  pub name: String,
  /// The run it ended; omitted when none went on
  #[serde(skip_serializing_if = "Option::is_none")]
  pub stopped_run: Option<u32>,
  /// The last signal claude got: `term`, or `kill` after the grace
  #[serde(skip_serializing_if = "Option::is_none")]
  pub signal: Option<String>,
  /// The run went on without a claude it could signal (started by a script): its end is the script's
  #[serde(skip_serializing_if = "std::ops::Not::not")]
  pub not_signalled: bool,
  /// The queued prompts it dropped, by their files
  pub dropped: Vec<DroppedPrompt>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct DroppedPrompt {
  pub seq: u64,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub prompt_file: Option<String>,
}

/// How long a stop waits for the end of a run after its SIGKILL: the supervisor records it after the exit of claude
const END_AFTER_KILL: Duration = Duration::from_secs(10);

/// `brd agents stop`: refused while a checkout of the agent has runs of brd-host without their end, then the queue
/// dropped under the lock of the agent, then SIGTERM to the claude of the run, SIGKILL after the grace
fn stop(context: &AgentsContext, agents: &AgentsDir, args: &StopArgs) -> Result<StopOutput, CliError> {
  let (dir, agent) = known_agent(agents, &args.name)?;
  let (_, held) = held_runs(context, &dir, &agent).map_err(|error| io_error(&error))?;
  if !held.is_empty() && !args.force {
    let runs: Vec<String> = held
      .iter()
      .map(|run| match &run.unreadable {
        Some(why) => format!("unknown runs in {} ({why})", run.checkout.display()),
        None => format!("{} in {}", run.run, run.checkout.display()),
      })
      .collect();
    return Err(CliError::new(
      ErrorCode::HostRunsHeld,
      format!(
        "The agent {} has runs of brd-host without their end: {}. The end of its claude leaves them without a client: wait for them (`brd-host wait <run>` in the checkout), or pass --force once the user agrees. Seen: its checkout, its leases by its name or its claudes in every pool of this machine, the directories of the brd-host clients under its claude",
        args.name,
        runs.join(", ")
      ),
    ));
  }
  // the queue dropped and the run read under the lock of the agent, under which a supervisor takes a prompt out of the
  // queue and writes the record of its run: the stop either drops the prompt before its run or sees that run
  let (dropped, current) = {
    let _lock = AgentLock::take(&dir).map_err(|error| io_error(&error))?;
    let queued = queue(&dir).map_err(|error| io_error(&error))?;
    for entry in &queued {
      match sync_utils::fs_retry::remove_file(crate::records::queue_file(&dir, entry.seq)) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => return Err(io_error(&error)),
        _ => {}
      }
    }
    let dropped = queued
      .into_iter()
      .map(|entry| DroppedPrompt {
        seq: entry.seq,
        prompt_file: entry.prompt_file.map(|file| file.display().to_string()),
      })
      .collect();
    (dropped, state_of(&dir).map_err(|error| io_error(&error))?.1)
  };
  // a run whose supervisor died gets one, which records its end after the signal: the queue is empty by now
  revive_or_warn(agents, &dir, &context.launch);
  let mut output = StopOutput {
    schema: SchemaVersion,
    name: args.name.clone(),
    stopped_run: None,
    signal: None,
    not_signalled: false,
    dropped,
  };
  let Some(current) = current else { return Ok(output) };
  output.stopped_run = Some(current.run);
  let ended = || -> std::io::Result<bool> { Ok(crate::records::read_json::<RunRecord>(&dir.run_file(current.run))?.is_none_or(|record| record.end.is_some())) };
  // the claude of the run, once its supervisor started it
  let claude = || -> std::io::Result<Option<(u32, u64)>> {
    let record = crate::records::read_json::<RunRecord>(&dir.run_file(current.run))?;
    Ok(
      record
        .and_then(|record| record.pid.zip(record.pid_started))
        .filter(|(pid, started)| is_alive(Some(*pid), Some(*started))),
    )
  };
  let deadline = std::time::Instant::now() + args.grace;
  let signalled = wait_until(agents, deadline, &|| Ok(ended()? || claude()?.is_some())).map_err(|error| io_error(&error))?;
  if !signalled {
    output.not_signalled = true;
    return Ok(output);
  }
  // the signal written before it is sent: a supervisor that never saw the exit of the claude records it stopped, not lost
  let sent = |signal: i32| std::fs::write(dir.run_stop(current.run), signal.to_string()).map_err(|error| io_error(&error));
  if let Some((pid, _)) = claude().map_err(|error| io_error(&error))? {
    sent(15)?;
    sync_utils::process_scan::terminate(pid);
    output.signal = Some("term".to_string());
    if !wait_until(agents, deadline, &ended).map_err(|error| io_error(&error))?
      && let Some((pid, started)) = claude().map_err(|error| io_error(&error))?
    {
      sent(9)?;
      sync_utils::process_scan::kill(pid, started);
      output.signal = Some("kill".to_string());
      wait_until(agents, std::time::Instant::now() + END_AFTER_KILL, &ended).map_err(|error| io_error(&error))?;
    }
  }
  Ok(output)
}

/// The lines of `brd agents stop`
fn stop_text(output: &StopOutput) -> String {
  let mut text = match (output.stopped_run, output.signal.as_deref()) {
    (Some(run), Some(signal)) => format!("{}: stopped run {run} (SIG{})\n", output.name, signal.to_uppercase()),
    (Some(run), None) if output.not_signalled => format!("{}: run {run} has no claude to signal; it ends as its script ends it\n", output.name),
    (Some(run), None) => format!("{}: run {run} ended\n", output.name),
    (None, _) => format!("{}: no run went on\n", output.name),
  };
  if !output.dropped.is_empty() {
    let files: Vec<&str> = output.dropped.iter().map(|prompt| prompt.prompt_file.as_deref().unwrap_or("-")).collect();
    let _ = writeln!(text, "dropped {} queued prompt(s): {}", output.dropped.len(), files.join(", "));
  }
  text
}

/// `brd agents import`
#[derive(Debug, Serialize, JsonSchema)]
pub struct ImportOutput {
  pub schema: SchemaVersion,
  /// The directory of the scripts
  pub from: String,
  pub imported: Vec<ImportedAgent>,
  pub skipped: Vec<SkippedAgent>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct ImportedAgent {
  pub name: String,
  /// Its current generation: one past its `NAME.gen<N>` files
  pub generation: u32,
  pub session_id: String,
  pub checkout: String,
  pub transcript: String,
  /// A run of the script goes on: adopted as run 1, its supervisor records its end when the log gets its end line
  pub running: bool,
  /// The log has a run without its end and no claude of the session lives (its script died): run 1, closed as lost
  #[serde(skip_serializing_if = "std::ops::Not::not")]
  pub lost: bool,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct SkippedAgent {
  pub name: String,
  pub reason: String,
}

/// `brd agents import`
fn import(context: &AgentsContext, agents: &AgentsDir, args: &ImportArgs) -> Result<ImportOutput, CliError> {
  let from = std::fs::canonicalize(context.cwd.join(&args.from))
    .ok()
    .filter(|from| from.is_dir())
    .ok_or_else(|| CliError::new(ErrorCode::InvalidArguments, format!("{} is no directory", args.from.display())))?;
  let names = if args.names.is_empty() {
    crate::import::script_agents(&from).map_err(|error| io_error(&error))?
  } else {
    args.names.clone()
  };
  let (claude, env) = claude_and_env(context, &args.env)?;
  let scan = sync_utils::process_scan::ProcessScan::scan();
  let mut output = ImportOutput {
    schema: SchemaVersion,
    from: from.display().to_string(),
    imported: Vec::new(),
    skipped: Vec::new(),
  };
  for name in names {
    let skip = |reason: &str| SkippedAgent {
      name: name.clone(),
      reason: reason.to_string(),
    };
    if !is_valid_name(&name) {
      output.skipped.push(skip("no name of an agent"));
      continue;
    }
    if crate::import::is_generation(&name) {
      output.skipped.push(skip("an earlier generation of an agent, imported with it"));
      continue;
    }
    let dir = agents.agent(&name);
    if dir.agent_file().exists() {
      output.skipped.push(skip("imported before"));
      continue;
    }
    let Some(script) = crate::import::read_script_agent(&from, &name).map_err(|error| io_error(&error))? else {
      output.skipped.push(skip("no NAME.session with its NAME.jsonl"));
      continue;
    };
    if script.rotating {
      output.skipped.push(skip(
        "rotating: its script asks the session for a handoff, then moves NAME.session and NAME.jsonl aside; import it once its next run started",
      ));
      continue;
    }
    if let Some(waiter) = crate::import::waiting_script(&scan, &name) {
      output.skipped.push(skip(&format!(
        "a run-after.sh of it waits (pid {waiter}) and would start a run of the script beside the supervisor: close it first"
      )));
      continue;
    }
    // the claude of the run in flight; a run without one is lost, unless its script is starting it
    let script_claude = script.running.as_ref().and_then(|_| crate::import::claude_of_session(&scan, &script.session_id));
    if script
      .running
      .as_ref()
      .is_some_and(|run| script_claude.is_none() && now().saturating_sub(run.started_at) < crate::import::START_GRACE.as_secs())
    {
      output.skipped.push(skip("its run is starting: import it again in a moment"));
      continue;
    }
    let Some(checkout) = script.checkout.clone() else {
      output.skipped.push(skip("no init record with a cwd in its transcript"));
      continue;
    };
    let mut generations: Vec<Generation> = script
      .generations
      .iter()
      .map(|(n, session_id, transcript)| Generation {
        session_id: session_id.clone(),
        session_started: true,
        ..Generation::new(*n, transcript.clone())
      })
      .collect();
    if let Some(last) = generations.last_mut() {
      last.handoff.clone_from(&script.handoff);
    }
    let current = Generation {
      session_id: script.session_id.clone(),
      session_started: script.session_started,
      ..Generation::new(u32::try_from(generations.len()).unwrap_or(u32::MAX).saturating_add(1), script.transcript.clone())
    };
    generations.push(current.clone());
    let mut agent = AgentFile {
      schema: RECORD_SCHEMA,
      name: name.clone(),
      checkout: checkout.clone(),
      effort: script.effort.clone().unwrap_or_else(|| DEFAULT_EFFORT.to_string()),
      model: script.model.clone(),
      claude: claude.clone(),
      env: env.clone(),
      rotate_at: DEFAULT_ROTATE_AT,
      handoff_request: None,
      continuation: None,
      program: context.program.clone(),
      program_subcommand: context.program_subcommand.clone(),
      created_at: now(),
      imported_from: Some(from.clone()),
      next_seq: 1,
      generations,
      other: Map::new(),
    };
    args.rotation.apply(&context.cwd, &mut agent)?;
    std::fs::create_dir_all(dir.path()).map_err(|error| io_error(&error))?;
    {
      let _lock = AgentLock::take(&dir).map_err(|error| io_error(&error))?;
      if dir.agent_file().exists() {
        output.skipped.push(skip("imported before"));
        continue;
      }
      write_json(&dir.agent_file(), &agent).map_err(|error| io_error(&error))?;
    }
    if let Some(run) = &script.running {
      let record = RunRecord {
        schema: RECORD_SCHEMA,
        run: 1,
        generation: current.n,
        session_id: current.session_id.clone(),
        kind: RunKind::Adopted,
        prompt_file: run.prompt_file.clone(),
        effort: Some(agent.effort.clone()),
        model: agent.model.clone(),
        started_at: run.started_at,
        pid: script_claude.map(|(pid, _)| pid),
        pid_started: script_claude.map(|(_, started)| started),
        supervisor_pid: None,
        supervisor_started: None,
        transcript_from: crate::transcript::length(&script.transcript),
        adopted_log: Some(script.log.clone()),
        adopted_log_from: Some(run.log_from),
        rotation: None,
        end: None,
        other: Map::new(),
      };
      std::fs::create_dir_all(dir.runs_dir()).map_err(|error| io_error(&error))?;
      write_json(&dir.run_file(1), &record).map_err(|error| io_error(&error))?;
      if script_claude.is_some() {
        start_supervisor(agents, &name, &context.launch).map_err(|error| io_error(&error))?;
      } else {
        crate::records::log_line(&dir, &format!("close {name} run=1: its script wrote no end, and no claude of its session lives"));
        crate::supervisor::close_lost(agents, &dir, record).map_err(|error| io_error(&error))?;
      }
    }
    output.imported.push(ImportedAgent {
      name: name.clone(),
      generation: current.n,
      session_id: current.session_id,
      checkout: checkout.display().to_string(),
      transcript: script.transcript.display().to_string(),
      running: script.running.is_some() && script_claude.is_some(),
      lost: script.running.is_some() && script_claude.is_none(),
    });
  }
  Ok(output)
}

/// The lines of `brd agents import`
fn import_text(output: &ImportOutput) -> String {
  let mut text = String::new();
  for agent in &output.imported {
    let _ = writeln!(
      text,
      "imported {}: generation {}, session {}, in {}{}",
      agent.name,
      agent.generation,
      agent.session_id,
      agent.checkout,
      if agent.running {
        ", its run goes on"
      } else if agent.lost {
        ", its run had no end and no claude: closed as lost"
      } else {
        ""
      }
    );
  }
  for agent in &output.skipped {
    let _ = writeln!(text, "skipped {}: {}", agent.name, agent.reason);
  }
  text
}
