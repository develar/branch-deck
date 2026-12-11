//! The fixtures of the tests of `brd agents`: an agents directory and a checkout in a temporary directory, the
//! supervisors as threads of the test (`Launch::InProcess`), and a fake `claude`, a shell script that records its
//! arguments and its directory, prints the records of stream-json, and does what the files of its control directory ask
//! of its n-th run: `fail.<n>` exits with the code in it, `signal.<n>` ends it by SIGTERM, `context.<n>` is the context
//! of its turn; a prompt with `HANDOFF-REQUEST write <file>` writes that file; `hold.<n>` and `release.<n>`, two FIFOs, hold it until the test lets it
//! go, so a test sees a run that goes on without a sleep

use crate::agents_command::{AgentsAnswer, AgentsArgs, AgentsContext, SpawnOutput, agents};
use crate::agents_dir::AgentsDir;
use crate::records::{Prompt, enqueue};
use crate::supervisor::{InProcess, Launch, start_supervisor};
use bd_core::error::CliError;
use clap::Parser;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

/// The fake `claude`, which the tests of the real binary in bd-cli run too
const FAKE_CLAUDE: &str = include_str!("../testdata/fake-claude.sh");

/// The command line of the tests: `brd agents …`
#[derive(Debug, Parser)]
#[command(name = "brd")]
struct TestCli {
  #[command(subcommand)]
  command: TestCommand,
}

#[derive(Debug, clap::Subcommand)]
enum TestCommand {
  Agents(AgentsArgs),
}

/// An agents directory, a checkout and a fake claude in a temporary directory
pub(crate) struct Fixture {
  _temp: tempfile::TempDir,
  pub(crate) agents: AgentsDir,
  pub(crate) checkout: PathBuf,
  pub(crate) threads: InProcess,
  pub(crate) context: AgentsContext,
}

impl Fixture {
  pub(crate) fn new() -> Self {
    let temp = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(temp.path()).unwrap();
    let bin = root.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    write_executable(&bin.join("claude"), FAKE_CLAUDE);
    let checkout = root.join("checkout");
    std::fs::create_dir_all(&checkout).unwrap();
    let threads = InProcess::default();
    let context = AgentsContext {
      cwd: root.clone(),
      home: None,
      path: Some(format!("{}:/usr/bin:/bin", bin.display()).into()),
      agents_dir_variable: None,
      program: root.join("no-brd"),
      program_subcommand: None,
      launch: Launch::InProcess(threads.clone()),
    };
    Self {
      agents: AgentsDir::at(&root.join("agents")),
      _temp: temp,
      checkout,
      threads,
      context,
    }
  }

  pub(crate) fn root(&self) -> &Path {
    &self.context.cwd
  }

  /// `brd agents <args> --agents-dir <agents>`
  pub(crate) fn run(&self, args: &[&str]) -> Result<AgentsAnswer, CliError> {
    self.run_in(&self.context, args)
  }

  /// `run` in `context`
  pub(crate) fn run_in(&self, context: &AgentsContext, args: &[&str]) -> Result<AgentsAnswer, CliError> {
    let root = self.agents.root().display().to_string();
    let cli = TestCli::try_parse_from(["brd", "agents"].iter().copied().chain(args.iter().copied()).chain(["--agents-dir", &root]))
      .map_err(|error| CliError::new(domain_types::error::ErrorCode::InvalidArguments, error.to_string()))?;
    let TestCommand::Agents(args) = cli.command;
    agents(context, &args)
  }

  /// The control directory of the fake claude of agent `name`
  pub(crate) fn fake(&self, name: &str) -> FakeClaude {
    let ctl = self.root().join(format!("fake-{name}"));
    std::fs::create_dir_all(&ctl).unwrap();
    FakeClaude { ctl }
  }

  /// Write `text` to `file` of the root, its path
  pub(crate) fn file(&self, file: &str, text: &str) -> PathBuf {
    let path = self.root().join(file);
    std::fs::write(&path, text).unwrap();
    path
  }

  /// `brd agents spawn <name> --brief <brief> --dir <checkout> --env FAKE_CLAUDE=<its fake> <extra>`, the supervisors not
  /// joined
  pub(crate) fn spawn_with(&self, name: &str, brief: &str, extra: &[&str]) -> SpawnOutput {
    let brief = self.file(&format!("{name}.brief.md"), brief);
    let fake = format!("FAKE_CLAUDE={}", self.fake(name).ctl.display());
    let checkout = self.checkout.display().to_string();
    let brief = brief.display().to_string();
    let mut args = vec!["spawn", name, "--brief", &brief, "--dir", &checkout, "--env", &fake];
    args.extend_from_slice(extra);
    match self.run(&args).unwrap() {
      AgentsAnswer::Spawn(output) => output,
      answer => panic!("{answer:?}"),
    }
  }

  /// `spawn_with` without extra flags, the supervisors joined
  pub(crate) fn spawn(&self, name: &str, brief: &str) -> SpawnOutput {
    let output = self.spawn_with(name, brief, &[]);
    self.threads.join();
    output
  }
}

/// A prompt of `text` without a file, effort or model of its own
pub(crate) fn prompt(text: &str) -> Prompt {
  Prompt {
    text: text.to_string(),
    prompt_file: None,
    effort: None,
    model: None,
  }
}

impl Fixture {
  /// The text of the prompt of each run of `name`
  pub(crate) fn prompts(&self, name: &str) -> Vec<String> {
    let dir = self.agents.agent(name);
    crate::records::runs(&dir)
      .unwrap()
      .iter()
      .map(|run| std::fs::read_to_string(dir.run_prompt(run.run)).unwrap())
      .collect()
  }

  /// Queue `text` for `name` as a resume does, start its supervisor and wait for it
  pub(crate) fn queue_and_run(&self, name: &str, text: &str) {
    enqueue(&self.agents.agent(name), prompt(text), |_| {}).unwrap();
    start_supervisor(&self.agents, name, &self.context.launch).unwrap();
    self.threads.join();
  }
}

fn write_executable(path: &Path, text: &str) {
  std::fs::write(path, text).unwrap();
  #[cfg(unix)]
  {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
  }
}

/// The control directory of a fake claude
pub(crate) struct FakeClaude {
  pub(crate) ctl: PathBuf,
}

impl FakeClaude {
  /// The arguments of its run `n`
  pub(crate) fn args(&self, n: u32) -> Vec<String> {
    let bytes = std::fs::read(self.ctl.join(format!("args.{n}"))).unwrap();
    bytes
      .split(|byte| *byte == 0)
      .filter(|arg| !arg.is_empty())
      .map(|arg| String::from_utf8_lossy(arg).into_owned())
      .collect()
  }

  /// The directory of its run `n`
  pub(crate) fn cwd(&self, n: u32) -> PathBuf {
    PathBuf::from(std::fs::read_to_string(self.ctl.join(format!("cwd.{n}"))).unwrap().trim_end())
  }

  /// How many runs it had
  pub(crate) fn count(&self) -> u32 {
    std::fs::read_to_string(self.ctl.join("count")).map_or(0, |text| text.trim().parse().unwrap())
  }

  /// Its run `n` exits with `code` before any record
  pub(crate) fn fail(&self, n: u32, code: i32) {
    std::fs::write(self.ctl.join(format!("fail.{n}")), code.to_string()).unwrap();
  }

  /// Its run `n` ends by SIGTERM before any record
  pub(crate) fn signal(&self, n: u32) {
    std::fs::write(self.ctl.join(format!("signal.{n}")), "").unwrap();
  }

  /// The context of the turn of its run `n`
  pub(crate) fn context(&self, n: u32, tokens: u64) {
    std::fs::write(self.ctl.join(format!("context.{n}")), tokens.to_string()).unwrap();
  }

  /// Hold its run `n` once it started, until `Held::release`
  pub(crate) fn hold(&self, n: u32) -> Held {
    let hold = self.ctl.join(format!("hold.{n}"));
    let release = self.ctl.join(format!("release.{n}"));
    for fifo in [&hold, &release] {
      let status = sync_utils::child_process::windowless_command("mkfifo").arg(fifo).status().unwrap();
      assert!(status.success(), "mkfifo {}", fifo.display());
    }
    Held { hold, release }
  }
}

/// A child of the test that is killed and reaped when it is dropped: a held fake claude of a failed test waits for its
/// release forever, and the import and the supervisors of later tests see it among the processes of the machine
pub(crate) struct Reaped(pub(crate) std::process::Child);

impl std::ops::Deref for Reaped {
  type Target = std::process::Child;

  fn deref(&self) -> &Self::Target {
    &self.0
  }
}

impl std::ops::DerefMut for Reaped {
  fn deref_mut(&mut self) -> &mut Self::Target {
    &mut self.0
  }
}

impl Drop for Reaped {
  fn drop(&mut self) {
    // a child that the test waited for already: the kill does nothing, the wait gives its status again
    let _ = self.0.kill();
    let _ = self.0.wait();
  }
}

/// A run of the fake claude that waits for the test
pub(crate) struct Held {
  hold: PathBuf,
  release: PathBuf,
}

impl Held {
  /// Wait until the run reached its hold
  pub(crate) fn reached(&self) {
    let mut text = String::new();
    std::fs::File::open(&self.hold).unwrap().read_to_string(&mut text).unwrap();
  }

  /// Let the run go on
  pub(crate) fn release(&self) {
    writeln!(std::fs::OpenOptions::new().write(true).open(&self.release).unwrap(), "go").unwrap();
  }
}

impl Fixture {
  /// The claude that a supervisor of `name` started before it died: run `n` of the fake with `text`, held once it
  /// started, its output the transcript. The test reaps it (`Child::wait`): a zombie lives for the scan of a supervisor.
  /// A drop kills it
  pub(crate) fn orphaned_claude(&self, name: &str, n: u32, text: &str) -> (Reaped, Held) {
    let agent = crate::records::read_agent(&self.agents.agent(name)).unwrap().unwrap();
    let fake = self.fake(name);
    let held = fake.hold(n);
    let transcript = std::fs::OpenOptions::new().append(true).open(&agent.current().transcript).unwrap();
    let mut command = sync_utils::child_process::windowless_command(&agent.claude);
    command
      .args(["-p", "--resume", &agent.current().session_id, text])
      .env("FAKE_CLAUDE", &fake.ctl)
      .current_dir(&self.checkout)
      .stdin(std::process::Stdio::null())
      .stdout(transcript);
    let child = Reaped(command.spawn().unwrap());
    held.reached();
    (child, held)
  }
}
