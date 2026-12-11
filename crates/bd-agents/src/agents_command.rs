//! `brd agents <command>`: the arguments, the answers and their words (openspec/specs/cli/agents/spec.md). Every answer
//! is lines for a person by default and one JSON object with `--json`; an error is the JSON error of `brd`

use crate::agents_dir::{AgentDir, AgentsDir, is_valid_name};
use crate::records::{
  AgentFile, AgentLock, DEFAULT_EFFORT, DEFAULT_ROTATE_AT, EndLine, EnvVar, Generation, Prompt, RECORD_SCHEMA, Rotation, RunKind, RunRecord, enqueue, last_run, now, queue,
  read_agent, runs, write_json,
};
use crate::supervisor::{Launch, is_alive, revive, start_supervisor, supervise};
use crate::wait::{DEFAULT_CURSOR, Waited, is_valid_cursor, parse_duration, wait_for_ends};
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
  `brd agents supervise <name>` [--agents-dir <dir>]: the supervisor that spawn starts in a session of its own; no
      agent's

Outputs: lines; with --json one object (`brd schema agents`):
  spawn   the agent, its session id, its checkout and its directory
  resume  `started`, or `queued` with the runs ahead of it
  wait    each end: the agent, the run, its exit and duration, the first lines of its result; or the idle agents, or
          `timed_out` (exit 124)
  result  the run (number, generation, exit, duration) and the text of its result whole
  list    each agent with running, queued N or idle, and its checkout

An agent is <agents dir>/<name>/ with agent.json, queue/, runs/<n>.json, gen<g>.jsonl (the stream-json transcript) and
supervisor.log.

Refusals:
  `unknown_agent` (exit 2)     no agent of that name: `brd agents list` names them
  `agent_exists` (exit 4)      spawn: the name is taken; `brd agents resume` gives the agent a prompt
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
  let claude = context
    .path
    .as_deref()
    .and_then(|path| sync_utils::child_process::find_executable("claude", path))
    .ok_or_else(|| CliError::new(ErrorCode::InvalidArguments, "No `claude` on PATH"))?;
  let env = run_env(context, &args.env)?;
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
