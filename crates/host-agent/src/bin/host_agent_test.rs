//! The agent commands of brd-host without the client, for the process tests of `tests/serve.rs`: the commands that
//! `brd-host` flattens (`host_agent::command`), `version --json`, and `setup --agent` as brd-host parses it, and a
//! process that detaches from a run (`detach`), of this binary as macOS hides the environment of its own programs. Never
//! shipped

#[cfg(unix)]
mod agent {
  use clap::{Parser, Subcommand};
  use host_agent::command::{AgentCommand, execute, version_line};
  use host_agent::home::Home;
  use host_agent::service::{Manager, Programs};
  use host_agent::setup::{Setup, setup_agent};
  use host_link::identity::Fingerprint;
  use host_link::proto::DEFAULT_PORT;
  use host_link::refusal::{Code, Reached, Refusal};
  use std::io::Write as _;
  use std::os::unix::process::CommandExt as _;
  use std::path::{Path, PathBuf};
  use std::process::{ExitCode, Stdio};
  use std::time::{Duration, Instant};

  const VERSION: &str = env!("CARGO_PKG_VERSION");

  #[derive(Debug, Parser)]
  #[command(name = "host-agent-test")]
  struct Cli {
    #[command(subcommand)]
    command: Command,
  }

  #[derive(Debug, Subcommand)]
  enum Command {
    #[command(flatten)]
    Agent(AgentCommand),
    Version {
      #[arg(long)]
      json: bool,
    },
    Setup {
      #[arg(long)]
      agent: bool,
      #[arg(long)]
      client: Fingerprint,
      #[arg(long)]
      name: String,
      #[arg(long, default_value_t = DEFAULT_PORT)]
      port: u16,
      #[arg(long, default_value = "launchctl")]
      launchctl: PathBuf,
      #[arg(long, default_value = "systemctl")]
      systemctl: PathBuf,
      #[arg(long, default_value = "loginctl")]
      loginctl: PathBuf,
      #[arg(long, default_value_t = 0)]
      listen_wait_ms: u64,
    },
    /// Starts `hold` in a process group of its own in `/`, writes its pid to `pid_file` and exits, so the process is a
    /// child of the init of the system
    Detach {
      #[arg(long)]
      busy: bool,
      pid_file: PathBuf,
      /// The arguments of `hold`, such as a path that it names
      names: Vec<String>,
    },
    /// Runs for a minute at most, with `busy` on one core
    Hold {
      #[arg(long)]
      busy: bool,
      names: Vec<String>,
    },
  }

  fn detach(busy: bool, pid_file: &Path, names: &[String]) -> std::io::Result<()> {
    let mut hold = std::process::Command::new(std::env::current_exe()?);
    hold.arg("hold").args(busy.then_some("--busy")).args(names).current_dir("/").process_group(0);
    hold.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    let pid = hold.spawn()?.id();
    // whole at once, as a test reads it as soon as it is there
    let written = pid_file.with_extension("new");
    std::fs::write(&written, pid.to_string())?;
    std::fs::rename(&written, pid_file)
  }

  fn hold(busy: bool) {
    let started = Instant::now();
    while started.elapsed() < Duration::from_mins(1) {
      if !busy {
        std::thread::sleep(Duration::from_millis(100));
      }
    }
  }

  pub(crate) fn main() -> ExitCode {
    let cli = Cli::parse();
    let mut stdout = std::io::stdout();
    let outcome = match cli.command {
      Command::Agent(command) => execute(command, VERSION, &mut stdout),
      Command::Detach { busy, pid_file, names } => detach(busy, &pid_file, &names).map_err(|error| Refusal::new(Code::AgentError, error.to_string())),
      Command::Hold { busy, .. } => {
        hold(busy);
        Ok(())
      }
      Command::Version { .. } => serde_json::to_string(&version_line(VERSION))
        .map_err(|error| Refusal::new(Code::AgentError, error.to_string()))
        .and_then(|line| writeln!(stdout, "{line}").map_err(|error| Refusal::new(Code::AgentError, error.to_string()))),
      Command::Setup {
        agent: _,
        client,
        name,
        port,
        launchctl,
        systemctl,
        loginctl,
        listen_wait_ms,
      } => std::env::current_exe().map_err(|error| Refusal::new(Code::AgentError, error.to_string())).and_then(|exe| {
        let path = std::env::var("PATH").unwrap_or_default();
        let programs = Programs { launchctl, systemctl, loginctl };
        let setup = Setup {
          client,
          name: &name,
          port,
          bind: None,
          exe: &exe,
          binary: None,
          manager: Manager::of_this_host(),
          programs: &programs,
          path: &path,
          listen_wait: Duration::from_millis(listen_wait_ms),
        };
        setup_agent(&Home::from_env()?, &setup, &mut stdout)
      }),
    };
    match outcome {
      Ok(()) => ExitCode::SUCCESS,
      Err(refusal) => {
        let _ = writeln!(std::io::stderr(), "brd-host: {refusal}");
        ExitCode::from(refusal.code.exit(Reached::Nothing).code())
      }
    }
  }
}

#[cfg(unix)]
fn main() -> std::process::ExitCode {
  agent::main()
}

#[cfg(not(unix))]
fn main() {}
