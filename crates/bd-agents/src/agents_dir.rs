//! The agents directory and the files of an agent in it (openspec/specs/cli/agents/spec.md, "spawn"; the layout:
//! docs/design/agent-runs.md, "The files"): `--agents-dir`, else `BRD_AGENTS_DIR`, else `~/.branch-deck/agents`, one
//! directory per agent, named by the agent

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// The variable that names the agents directory when `--agents-dir` does not
pub const AGENTS_DIR_ENV: &str = "BRD_AGENTS_DIR";

/// The longest name of an agent
const MAX_NAME: usize = 64;

/// The agents directory, absolute
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentsDir {
  root: PathBuf,
}

impl AgentsDir {
  /// The agents directory of `flag` (`--agents-dir`), else of `variable` (`BRD_AGENTS_DIR`), else `.branch-deck/agents`
  /// of `home`; a relative path is of `cwd`. `None` without any of them
  pub fn resolve(flag: Option<&Path>, variable: Option<OsString>, home: Option<&Path>, cwd: &Path) -> Option<Self> {
    let root = flag
      .map(Path::to_path_buf)
      .or_else(|| variable.filter(|value| !value.is_empty()).map(PathBuf::from))
      .or_else(|| home.map(|home| home.join(".branch-deck").join("agents")))?;
    Some(Self { root: cwd.join(root) })
  }

  /// The agents directory at `root`, as given
  pub fn at(root: &Path) -> Self {
    Self { root: root.to_path_buf() }
  }

  pub fn root(&self) -> &Path {
    &self.root
  }

  /// The directory of the agent `name`
  pub fn agent(&self, name: &str) -> AgentDir {
    AgentDir {
      name: name.to_string(),
      dir: self.root.join(name),
    }
  }

  /// The names of the agents, sorted: the directories with an `agent.json`
  pub fn names(&self) -> std::io::Result<Vec<String>> {
    let mut names: Vec<String> = entries_of(&self.root)?
      .into_iter()
      .filter_map(|entry| entry.file_name().into_string().ok())
      .filter(|name| is_valid_name(name) && self.agent(name).agent_file().is_file())
      .collect();
    names.sort();
    Ok(names)
  }

  /// `ends.jsonl`: one line per ended run, which the waiters watch
  pub fn ends_file(&self) -> PathBuf {
    self.root.join(ENDS_FILE)
  }

  /// `cursors/`: what each waiter was told
  pub fn cursors_dir(&self) -> PathBuf {
    self.root.join("cursors")
  }
}

/// The name of the file of the ends in the agents directory
pub const ENDS_FILE: &str = "ends.jsonl";

/// The directory of one agent
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentDir {
  name: String,
  dir: PathBuf,
}

impl AgentDir {
  pub fn name(&self) -> &str {
    &self.name
  }

  pub fn path(&self) -> &Path {
    &self.dir
  }

  /// `agent.json`
  pub fn agent_file(&self) -> PathBuf {
    self.dir.join("agent.json")
  }

  /// `agent.lock`: the lock of a change of `agent.json` and of the queue
  pub fn agent_lock(&self) -> PathBuf {
    self.dir.join("agent.lock")
  }

  /// `supervisor.lock`: the flock its live supervisor holds
  pub fn supervisor_lock(&self) -> PathBuf {
    self.dir.join("supervisor.lock")
  }

  /// `supervisor.log`: the lines of the supervisor and the stderr of claude
  pub fn log(&self) -> PathBuf {
    self.dir.join("supervisor.log")
  }

  /// `queue/`
  pub fn queue_dir(&self) -> PathBuf {
    self.dir.join("queue")
  }

  /// `runs/`
  pub fn runs_dir(&self) -> PathBuf {
    self.dir.join("runs")
  }

  /// `runs/<n>.json`
  pub fn run_file(&self, run: u32) -> PathBuf {
    self.runs_dir().join(format!("{run}.json"))
  }

  /// `runs/<n>.prompt.md`: the text the run gave claude
  pub fn run_prompt(&self, run: u32) -> PathBuf {
    self.runs_dir().join(format!("{run}.prompt.md"))
  }

  /// `runs/<n>.stop`: the signal a stop sent the claude of the run, written before it sent it
  pub fn run_stop(&self, run: u32) -> PathBuf {
    self.runs_dir().join(format!("{run}.stop"))
  }

  /// `gen<g>.jsonl`: the transcript of a generation the agent made
  pub fn transcript(&self, generation: u32) -> PathBuf {
    self.dir.join(format!("gen{generation}.jsonl"))
  }

  /// `gen<g>.handoff.md`: the handoff of generation g for the next one
  pub fn handoff(&self, generation: u32) -> PathBuf {
    self.dir.join(format!("gen{generation}.handoff.md"))
  }
}

/// The entries of the directory `dir`; none when it is not there
///
/// # Errors
/// It cannot be read
pub fn entries_of(dir: &Path) -> std::io::Result<Vec<std::fs::DirEntry>> {
  let missing = |error: std::io::Error| if error.kind() == std::io::ErrorKind::NotFound { Ok(Vec::new()) } else { Err(error) };
  std::fs::read_dir(dir).map(|entries| entries.filter_map(Result::ok).collect()).or_else(missing)
}

/// Whether `name` names an agent: 1 to 64 of `A-Z a-z 0-9 . _ -`, not starting with a dot
pub fn is_valid_name(name: &str) -> bool {
  !name.is_empty() && name.len() <= MAX_NAME && !name.starts_with('.') && name.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
}
