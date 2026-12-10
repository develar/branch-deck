//! The agent commands of brd-host that have no client part, as one clap subcommand that `brd-host` flattens into its own
//! (openspec/specs/cli/host/spec.md, "serve", "upgrade"): `serve`, and the hidden `supervise`, `check`, `watchdog` and `dump-env`
//! that the agent starts itself. `setup --agent` shares the `setup` command of the client, so brd-host parses it and
//! calls `setup` of this crate

use crate::home::Home;
use crate::log::log;
use crate::serve::ServeOptions;
use crate::service::{Manager, Programs};
use crate::upgrade::{self, Watched};
use host_link::digest::sha256_file;
use host_link::proto::{DEFAULT_PORT, PACKAGE_BINARY, VersionLine};
use host_link::refusal::{Code, Refusal};
use std::io::Write;
use std::net::{IpAddr, Ipv4Addr};
use std::path::PathBuf;
use std::time::Duration;

#[derive(Debug, clap::Subcommand)]
pub enum AgentCommand {
  /// Answer the requests of the clients on this host; launchd or systemd runs it
  Serve {
    /// The TCP port
    #[arg(long, default_value_t = DEFAULT_PORT)]
    port: u16,
    /// The address to listen on: every address by default; the service of `setup --local` names the loopback address,
    /// which no other machine reaches
    #[arg(long, default_value_t = IpAddr::V4(Ipv4Addr::UNSPECIFIED))]
    bind: IpAddr,
    /// The launchctl program of the watchdog of an upgrade; a test gives a fake one
    #[arg(long, default_value = "launchctl", hide = true)]
    launchctl: PathBuf,
    /// The systemctl program of the watchdog of an upgrade; a test gives a fake one
    #[arg(long, default_value = "systemctl", hide = true)]
    systemctl: PathBuf,
    /// The brd-host of the package of the host, which an upgrade from the package copies; a test gives another file
    #[arg(long, default_value = PACKAGE_BINARY, hide = true)]
    package: PathBuf,
  },
  /// Run one run to its end; `serve` starts it for each start request
  #[command(hide = true)]
  Supervise {
    /// The run directory
    run_dir: PathBuf,
    /// The descriptor of the flock of the run, which `serve` took and hands over
    #[arg(long)]
    lock_fd: Option<i32>,
  },
  /// Print the line of `version` with the state of the definition of the service `--plist` for this build: `same`,
  /// `changed` or `unknown`; an upgrade runs it on the new binary before the swap. The flag keeps its name for the
  /// binaries of earlier builds, and takes a systemd unit (`.service`) too
  #[command(hide = true)]
  Check {
    #[arg(long)]
    plist: PathBuf,
  },
  /// Wait for a `serve` of the new binary to listen, else restore the previous binary and restart the agent; an upgrade
  /// starts it
  #[command(hide = true)]
  Watchdog {
    /// The binary of the service
    binary: PathBuf,
    /// The SHA-256 of the new binary
    #[arg(long)]
    sha256: String,
    /// How long to wait, in milliseconds
    #[arg(long)]
    wait_ms: u64,
    /// The launchctl program that restarts the `LaunchAgent`
    #[arg(long, default_value = "launchctl")]
    launchctl: PathBuf,
    /// The systemctl program that restarts the systemd unit: with it the watchdog restarts the unit, without it the
    /// `LaunchAgent`
    #[arg(long)]
    systemctl: Option<PathBuf>,
  },
  /// Write the environment of this process into a file as JSON; the login shell of the user runs it
  #[command(hide = true)]
  DumpEnv {
    /// The file to write
    file: PathBuf,
  },
}

/// Runs `command` of a brd-host of the Branch Deck version `version`. A refusal is the caller's to print and to exit with
pub fn execute(command: AgentCommand, version: &str, stdout: &mut dyn Write) -> Result<(), Refusal> {
  match command {
    AgentCommand::Serve {
      port,
      bind,
      launchctl,
      systemctl,
      package,
    } => crate::serve::serve(
      ServeOptions {
        home: Home::from_env()?,
        bind,
        port,
        manager: Manager::of_this_host(),
        programs: Programs {
          launchctl,
          systemctl,
          ..Programs::default()
        },
        package,
        version: version.to_owned(),
      },
      stdout,
    ),
    AgentCommand::Supervise { run_dir, lock_fd } => {
      match Home::from_env() {
        Ok(home) => crate::supervise::supervise(&home, &run_dir, lock_fd),
        Err(refusal) => crate::supervise::refuse_run(&run_dir, &refusal),
      }
      Ok(())
    }
    AgentCommand::Check { plist } => {
      let mut line = version_line(version);
      line.plist = Some(upgrade::service_state(&plist).to_owned());
      print_line(stdout, &line)
    }
    AgentCommand::Watchdog {
      binary,
      sha256,
      wait_ms,
      launchctl,
      systemctl,
    } => {
      let manager = if systemctl.is_some() { Manager::Systemd } else { Manager::Launchd };
      let programs = Programs {
        launchctl,
        systemctl: systemctl.unwrap_or_else(|| Programs::default().systemctl),
        ..Programs::default()
      };
      let wait = Duration::from_millis(wait_ms);
      match upgrade::watchdog(&Home::from_env()?, &binary, &sha256, wait, manager, &programs, &mut |line| log(line))? {
        Watched::Listened(_) => Ok(()),
        Watched::RolledBack { .. } => Err(Refusal::new(Code::UpgradeFailed, format!("no serve of the binary {sha256} listened"))),
      }
    }
    AgentCommand::DumpEnv { file } => crate::login_env::dump_env(&file).map_err(|error| Refusal::new(Code::AgentError, format!("cannot write {}: {error}", file.display()))),
  }
}

/// The line of `brd-host version`: the version, the schema, the features, and the SHA-256 of this binary as its build id
pub fn version_line(version: &str) -> VersionLine {
  VersionLine::of_this_build(version, std::env::current_exe().ok().and_then(|exe| sha256_file(&exe).ok()))
}

fn print_line(stdout: &mut dyn Write, line: &VersionLine) -> Result<(), Refusal> {
  let json = serde_json::to_string(line).map_err(|error| Refusal::new(Code::AgentError, error.to_string()))?;
  writeln!(stdout, "{json}").map_err(|error| Refusal::new(Code::AgentError, format!("cannot write stdout: {error}")))
}
