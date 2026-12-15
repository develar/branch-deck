//! The command line of `brd-host` (openspec/specs/cli/host/spec.md). A run leaves by the exit code of its command. A refusal says
//! `brd-host: <code>: <message>` on the stderr and leaves by its exit: 75 when the host did not run the command, so the
//! caller can run it locally, 130 after Ctrl+C before the command, 124 for a wait past its `--max`, 2 for a usage
//! error, and 255 for any other refusal.
//! A command line that clap refuses leaves by 2. stdout carries only the stdout of a command and the answers of the
//! other commands; every line of brd-host goes to the stderr

use crate::{VERSION, report_fd, schema, skill};
use clap::error::ErrorKind;
use clap::{Args, Parser, Subcommand};
use git_executor::git_command_executor::GitCommandExecutor;
use git_executor::git_info::GitInfo;
use host_client::artifacts::Artifacts;
use host_client::config::Via;
use host_client::host::AgentInfo;
use host_client::interrupt;
use host_client::phases::{phases_line, run_lines};
use host_client::process::{Call, OsProcesses, Processes};
use host_client::report::{HelloRefusal, HelloReport, REPORT_SCHEMA, RunReport, command_exit_code};
use host_client::run::{RunOptions, RunRequest};
use host_client::setup::{LOCAL_ALIAS, LOCAL_BIND, LocalAgent, LocalSetupRequest, Prepared, SetupRequest};
use host_client::unfinished::Unfinished;
use host_client::upgrade::{UpgradeRequest, UpgradeWay, Upgraded};
use host_client::wait::{DEFAULT_MAX, WaitRequest};
use host_client::{Build, Client, OutputSink, affinity, request_exit};
use host_link::digest::sha256_file;
use host_link::identity::Fingerprint;
use host_link::proto::{DEFAULT_PORT, Priority, RepositorySlots, RunInfo, Stream};
use host_link::refusal::{Code, Exit, Reached, Refusal};
use serde::Serialize;
use std::ffi::OsString;
use std::fmt::Write as _;
use std::future::Future;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;
use sync_utils::span::in_current_span;

/// The main repository on a host when `setup --repo` names none
const DEFAULT_REPO: &str = "~/projects/idea-1";

/// The days of `brd-host stats` when `--days` names none
const DEFAULT_STATS_DAYS: u32 = 7;

/// The deadline of the `hostname` call for the name of this client
const HOSTNAME_DEADLINE: Duration = Duration::from_secs(30);

#[derive(Debug, Parser)]
#[command(
  name = "brd-host",
  version = VERSION,
  about = "Runs a command of a checkout on another machine of the user, in a warm host slot there, and is the agent on that machine"
)]
struct Cli {
  #[command(subcommand)]
  command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
  /// Runs a command of the working tree of this checkout on the host: HEAD plus the tracked and untracked changes that
  /// git does not ignore. The output streams line by line, and the exit code is the one of the command, or 75 when the
  /// host did not run it. Ctrl+C cancels the run on the host
  Run(RunArgs),
  /// Runs a heavy command of this checkout here, in the checkout itself, once it takes the heavy turn of the host of this
  /// machine (`brd-host setup --local`): the builds and the tests of a lease wait for the heavy runs of the machine as
  /// those wait for each other, instead of running beside them. The exit code is the one of the command, 130 for Ctrl+C
  /// while it waits, 75 when it never ran
  Here(HereArgs),
  /// Prints the commit that `run` of the working tree of this checkout would ship now: HEAD, else a commit of the
  /// working tree on it, the same for the same tree on the same HEAD. A build of artifacts takes it first and passes it
  /// to `run --expect-commit`, so a run of another tree refuses with `tree_changed`
  Snapshot,
  /// Follows the output of a run from its first line. Ctrl+C leaves, and the run goes on
  #[command(allow_missing_positional = true)]
  Follow {
    /// The alias of the host or the name of a set; without it the host that the checkout of the run, or this client,
    /// noted for the run, or the one host of the client
    alias: Option<String>,
    run: String,
  },
  /// Waits for the end of a run for at most `--max`, saying only each change of its state, then finishes it as `run`
  /// does and says its summary. Exits with the exit code of the command, or 124 when the run goes on past `--max`: the
  /// next `wait` waits again. Ctrl+C leaves, and the run goes on. It finishes the run in the checkout that started it,
  /// whatever the working directory
  #[command(allow_missing_positional = true)]
  Wait {
    /// The alias of the host or the name of a set; without it the host that the checkout of the run, or this client,
    /// noted for the run, or the one host of the client
    alias: Option<String>,
    run: String,
    /// How long to wait for the end of the run, such as `90s`, `9m` or `4h` (default 9m): under the limit of a call of
    /// the tool of an agent, or a long one for a wait in the background, which says the same lines and ends with the exit
    /// of the command. The fetch after the end is not part of it
    #[arg(long, value_name = "DURATION", value_parser = parse_max)]
    max: Option<Duration>,
  },
  /// Asks the host to interrupt a run, and returns when the host has the request. `follow` shows its end
  #[command(allow_missing_positional = true)]
  Cancel {
    /// The alias of the host or the name of a set; without it the host that the checkout of the run, or this client,
    /// noted for the run, or the one host of the client
    alias: Option<String>,
    run: String,
  },
  /// Gives a heavy run that waits in the queue of the host a priority inside its group: it moves ahead of or behind the
  /// runs of its group, never ahead of a turn of another group; with low, the runs of other groups that join go ahead of
  /// it, at most 8 times
  Prioritize {
    alias: String,
    run: String,
    #[arg(value_enum)]
    priority: PriorityArg,
  },
  /// Takes a heavy run of this checkout that waits in the queue of the host out of it, before it takes the turn: it ends
  /// with `withdrawn`, the reason in its message, and nothing of it runs. Withdraw a gate the moment its head turns
  /// stale. A run that holds the turn or ran, or of another checkout, refuses with `not_withdrawable` and goes on
  #[command(allow_missing_positional = true)]
  Withdraw {
    /// The alias of the host or the name of a set; without it the host that the checkout of the run, or this client,
    /// noted for the run, or the one host of the client
    alias: Option<String>,
    run: String,
    /// Why, one line that the end of the run names, such as `its head is stale: a fix follows`
    #[arg(long, value_name = "TEXT")]
    reason: Option<String>,
    /// The affinity of the checkout that started the run, when it named one with `run --affinity` (default:
    /// `checkout-<12 hex>` of this checkout)
    #[arg(long)]
    affinity: Option<String>,
  },
  /// Cancels each run of this checkout whose end it has not finished, on the host that its record names: the end of a
  /// lease of Branch Deck runs it for the runs that the lease leaves. The hosts go in parallel, each for at most
  /// `--max`. The record of a cancelled run goes. Exits 0 when no such run stays, else 255
  CancelUnfinished {
    /// How long to wait for each host, such as `5s` (default 5s)
    #[arg(long, value_name = "DURATION", value_parser = parse_max)]
    max: Option<Duration>,
    /// One JSON object on stdout
    #[arg(long)]
    json: bool,
  },
  /// Copies the files of a run whose fetch failed into the checkout of the run, by its run record
  #[command(allow_missing_positional = true)]
  Fetch {
    /// The alias of the host or the name of a set; without it the host that the checkout of the run, or this client,
    /// noted for the run, or the one host of the client
    alias: Option<String>,
    run: String,
    /// A directory relative to the slot root whose staged files come. Repeatable; it replaces the directories of the
    /// run record
    #[arg(long = "fetch", value_name = "DIR")]
    fetch: Vec<String>,
  },
  /// Removes the files of an ended run on the host, which keeps its end and the tail of its log
  #[command(allow_missing_positional = true)]
  Forget {
    /// The alias of the host or the name of a set; without it the host that the checkout of the run, or this client,
    /// noted for the run, or the one host of the client
    alias: Option<String>,
    run: String,
  },
  /// Lists the runs that the agent keeps, the finished ones too, each with the steps of the host that took 0.1 s or more,
  /// then the heavy turn of the host
  #[command(visible_alias = "status")]
  Runs {
    /// The alias of the host file; without it every host of the client
    alias: Option<String>,
    #[arg(long)]
    json: bool,
  },
  /// Connects to the agent and prints its hello: its version, its build, its platform and its features
  Hello {
    alias: String,
    /// One JSON object on stdout
    #[arg(long)]
    json: bool,
  },
  /// The lend table of the host slots: of each repository that the agent served, or with `--local` of a repository
  /// of this machine
  Slots(SlotsArgs),
  /// What the lease pools of a host hold on disk, of every host without an alias: per slot the bytes its builds wrote,
  /// as `brd lease disk --all` reports them there
  Disk {
    /// The alias of the host file; without it every host of the client
    alias: Option<String>,
    /// Walk every slot again, whatever the host keeps
    #[arg(long)]
    fresh: bool,
    /// One JSON object on stdout
    #[arg(long)]
    json: bool,
  },
  /// Deletes the free slots past `branchdeck.leaseMaxSlots` of every lease pool of a host, of every host without an
  /// alias, with their Bazel output bases, as `brd lease trim` does there; a host needs no `brd` for it. The keeper of
  /// the agent does the same by itself below `branchdeck.leaseMinFree`
  Trim {
    /// The alias of the host file; without it every host of the client
    alias: Option<String>,
    /// Keep this many slots in every pool, over `branchdeck.leaseMaxSlots` of each repository there (default 10)
    #[arg(long, value_name = "N")]
    max: Option<usize>,
    /// Only say what would be deleted; nothing is written
    #[arg(long)]
    plan: bool,
    /// One JSON object on stdout
    #[arg(long)]
    json: bool,
  },
  /// The summary of the runs that ended on a host in the last days, of every host without an alias: the waits against
  /// the work, the heavy queue, the outcomes, the cores, the commands that waited longest and the bytes
  Stats {
    /// The alias of the host file; without it every host of the client
    alias: Option<String>,
    /// The days of the summary, 1 to 90
    #[arg(long, value_name = "N", default_value_t = DEFAULT_STATS_DAYS, value_parser = clap::value_parser!(u32).range(1..=90))]
    days: u32,
    /// One JSON object on stdout
    #[arg(long)]
    json: bool,
  },
  /// Makes a host ready: over ssh from this machine (`setup <alias>`), this machine its own host (`setup --local`), or
  /// on the host itself
  Setup(SetupArgs),
  /// Sends this binary to the agent of a macOS host over the link, without ssh. The agent swaps its binary and
  /// restarts, and a watchdog brings back the previous binary when the new one does not listen
  Upgrade {
    alias: String,
    /// Another binary for the host
    #[arg(long)]
    binary: Option<PathBuf>,
    /// Send the build that the agent runs already too, and let the agent take a binary of a lower version
    #[arg(long)]
    force: bool,
  },
  /// The version of Branch Deck, the schema of the protocol, the features and the SHA-256 of this binary, as one JSON
  /// line
  Version {
    /// The line is JSON with or without it; an upgrade of the agent passes it
    #[arg(long)]
    json: bool,
  },
  /// The machine contract as one JSON object: the protocol, the exit codes, every refusal code, and the JSON schemas
  /// of the report of a run and of the hello
  Schema,
  /// Writes a set of hosts, `~/.config/brd-host/sets/<name>.json`: a run to its name goes to the member that the
  /// estimates of the members rank first, and a wait, cancel, follow, fetch or forget of that run to the member that
  /// took it. The first member takes any run; a heavy run goes to another one only with its measure of the command.
  /// Without aliases it prints the set
  Set {
    /// The name of the set, which no host file may have
    name: String,
    /// The aliases of the members in the order of the fallback: a tie of the rank goes to the earlier one
    aliases: Vec<String>,
    /// A member that takes a run only at once, or refuses it with `busy` and the run goes to the next member: a machine
    /// that a person works on, which keeps no queue. Repeatable
    #[arg(long = "idle-only", value_name = "ALIAS")]
    idle_only: Vec<String>,
    /// One JSON object on stdout: the set as its file holds it
    #[arg(long)]
    json: bool,
  },
  /// The agent skill of brd-host of this build, for an agent harness such as Claude Code
  Skill {
    #[command(subcommand)]
    command: SkillCommand,
  },
  #[command(flatten)]
  Agent(host_agent::command::AgentCommand),
}

#[derive(Debug, Args)]
#[expect(clippy::struct_excessive_bools, reason = "each bool is one flag of the command line, as each one of `RunOptions` is")]
struct RunArgs {
  /// The alias of the host file, which `brd-host setup` writes, or the name of a set of hosts (`brd-host set`)
  alias: String,
  /// Run the committed HEAD only, and refuse a checkout with local changes
  #[arg(long)]
  head: bool,
  /// Apply the changes that the command made to the files, such as a formatter or new snapshots, to this working tree
  #[arg(long)]
  apply: bool,
  /// A directory relative to the slot root whose new entries come back to this checkout. Repeatable
  #[arg(long = "fetch", value_name = "DIR")]
  fetch: Vec<String>,
  /// Leave the outputs of `[host]` alone
  #[arg(long)]
  no_outputs: bool,
  /// A heavy run, whatever `heavy` of `[host]` says: it waits until no other heavy run of the host goes
  #[arg(long)]
  heavy: bool,
  /// A measurement that needs a quiet host, such as an A/B or a benchmark, never an ordinary check: a heavy run that waits
  /// for a quiet host without another heavy run, and while it runs no heavy run starts and each new run waits for its end
  #[arg(long)]
  exclusive: bool,
  /// A heavy run whose measures are those of this class, not of its command: for a command whose text changes every
  /// run, such as a script with the commits of the run in it, which would never get a measure and take the whole host
  /// every time. One class per kind of work, of letters, digits, `.`, `_` and `-`
  #[arg(long, value_name = "CLASS")]
  measure_as: Option<String>,
  /// The group of the run in the heavy queue, which takes turns between groups: the runs of all the agents of one
  /// session wait as one, and the runs of others go between them. Default: the session that holds the lease of Branch
  /// Deck of this checkout while it lives, else the checkout (its affinity). Never one per agent or per run: each group
  /// takes its own turns. Of letters, digits, `.`, `_` and `-`
  #[arg(long, value_name = "GROUP", env = "BRD_HOST_GROUP")]
  group: Option<String>,
  /// The priority of the run inside its group (default: the priority of the waiting run of this checkout that it
  /// supersedes, else normal): it orders the runs of its group, never ahead of a turn of another group; a low run yields
  /// to the runs of other groups, which go ahead of it at most 8 times
  #[arg(long, value_enum)]
  priority: Option<PriorityArg>,
  /// Run in another slot of the host, cold, rather than wait for the slot that this lease pinned: in a repository of
  /// `pin = true` in `[host]` every run of a lease takes the one slot of its series, and waits while another run of the
  /// lease, such as its gate, has it
  #[arg(long)]
  no_pin: bool,
  /// The niceness of the prepare steps and the command on the host, 0 to 19, or the agent's when that is higher
  /// (default: 0 for a heavy run, whose turn reserved its cores, else 10, which yields the CPU to the runs of `bt --host`)
  #[arg(long, value_parser = clap::value_parser!(u8).range(0..=19))]
  nice: Option<u8>,
  /// The main repository on the host (default: the one of the same name as this one beside the repository of the
  /// host file, else the one of the host file)
  #[arg(long)]
  repo: Option<String>,
  /// The affinity of the lend (default: `checkout-<12 hex>` of the checkout path): the host lends the slot that this
  /// affinity used last first
  #[arg(long)]
  affinity: Option<String>,
  /// Write one JSON report of the run to this open descriptor on every way out
  #[arg(long, value_name = "N")]
  report_fd: Option<i32>,
  /// Wait for the end of the run at most this long, such as `9m`, as `brd-host wait` does: the output goes to the log of
  /// the run, and past it the call exits 124 and the run goes on
  #[arg(long, value_name = "DURATION", value_parser = parse_max)]
  max: Option<Duration>,
  /// Refuse the run at once with `long_queue` (75), nothing started, when the estimate of the host, of each member of a
  /// set, says that it would start later than this, such as `30m`: rather than a wait of hours in the heavy queue. A host
  /// that gives no estimate takes the run into its queue as without it
  #[arg(long, value_name = "DURATION", value_parser = parse_max)]
  max_queue: Option<Duration>,
  /// Prebuilt files of this machine for the command, such as test binaries: a JSON array of `{"path": "<path in the
  /// set>", "file": "<file, relative to the manifest>"}`. The host gets the ones it lacks, zstd on the link, and the
  /// command finds them under `$BD_HOST_ARTIFACTS`. A host without the feature refuses with `predates`, one of another
  /// system or processor with `platform` (75), before anything goes
  #[arg(long, value_name = "MANIFEST")]
  artifacts: Option<PathBuf>,
  /// The commit that `brd-host snapshot` printed before the build of the artifacts: a snapshot of another tree refuses
  /// with `tree_changed` (75) before anything goes
  #[arg(long, value_name = "COMMIT")]
  expect_commit: Option<String>,
  /// The command and its arguments, after `--`
  #[arg(last = true, required = true)]
  command: Vec<String>,
}

impl RunArgs {
  /// The group of the run in the heavy queue by `--group`, else by `BRD_HOST_GROUP`; an empty one names none, so the
  /// group is the default of the checkout ([`run_group`])
  fn group(&self) -> Option<&str> {
    self.group.as_deref().filter(|group| !group.is_empty())
  }
}

/// The group of a run of `checkout` in the heavy queue: `named` (`--group`, `BRD_HOST_GROUP`), else the session that
/// holds the lease of the checkout while it lives (`host_client::session_group`), so all the agents of one session
/// share one group whatever their leases; `None`: the affinity of the checkout. A state of the pool that cannot be read
/// says so through `say` and counts as none
fn run_group(named: Option<&str>, checkout: &Path, say: &dyn Fn(&str)) -> Option<String> {
  if let Some(group) = named {
    return Some(group.to_owned());
  }
  match lease_pool::lease::live_holder_of(checkout) {
    Ok(holder) => holder.map(|(pid, started)| host_client::session_group(pid, started)),
    Err(error) => {
      say(&format!(
        "brd-host: cannot read the lease of {} for the group of the run, so its group is the checkout: {error:#}",
        checkout.display()
      ));
      None
    }
  }
}

/// The lease of `checkout` as a pin of a host slot names it (`RunSpec::pin`): `the lease <holder>` of its ready lease,
/// `None` for a checkout that is no slot of a lease. The run pins a slot only in a repository of `pin = true` in
/// `[host]`. A pool whose state cannot be read says so in one line, and the run pins nothing
fn run_pin(checkout: &Path, say: &dyn Fn(&str)) -> Option<String> {
  match lease_pool::lease::ready_lease_of(checkout) {
    Ok(lease) => lease.map(|lease| format!("the lease {}", lease.holder)),
    Err(error) => {
      say(&format!(
        "brd-host: cannot read the lease of {} for the pin of its slot, so the run pins none: {error:#}",
        checkout.display()
      ));
      None
    }
  }
}

#[derive(Debug, Args)]
struct HereArgs {
  /// The class of its measures, as `run --measure-as`: of the lane of the host when `branchdeck.hostLaneClasses` names it
  #[arg(long, value_name = "CLASS")]
  measure_as: Option<String>,
  /// The group of the run in the heavy queue, as `run --group`
  #[arg(long, value_name = "GROUP", env = "BRD_HOST_GROUP")]
  group: Option<String>,
  /// The priority of the run inside its group, as `run --priority`
  #[arg(long, value_enum)]
  priority: Option<PriorityArg>,
  /// How long to wait for the heavy turn at most, such as `30m` or `4h` (default 2h)
  #[arg(long, value_name = "DURATION", value_parser = parse_max)]
  max_wait: Option<Duration>,
  /// The niceness of the command, 0 to 19, when it is above the caller's (default: the caller's, as a heavy run's 0)
  #[arg(long, value_parser = clap::value_parser!(u8).range(0..=19))]
  nice: Option<u8>,
  /// The command and its arguments
  #[arg(last = true, required = true)]
  command: Vec<String>,
}

/// How long `brd-host here` waits for the heavy turn when `--max-wait` names no time, as long as a heavy run waits
const HERE_MAX_WAIT: Duration = Duration::from_hours(2);

/// `brd-host here`: the command of `args` in the working directory, once it takes the heavy turn of the host of this
/// machine for the checkout of that directory
fn here_command(args: &HereArgs) -> Result<u8, Refusal> {
  let dir = std::env::current_dir().map_err(|error| Refusal::new(Code::Usage, format!("cannot read the working directory: {error}")))?;
  let checkout = checkout_root(&dir)?;
  if let Some(class) = args.measure_as.as_deref().filter(|class| !host_link::heavy::is_measure_class(class)) {
    return Err(Refusal::new(
      Code::Usage,
      format!("--measure-as {class:?} cannot name a class of measures: 1 to 128 letters, digits, `.`, `_` and `-`, the first a letter or a digit"),
    ));
  }
  let named = args.group.as_deref().filter(|group| !group.is_empty());
  let group = run_group(named, &checkout, &say);
  let affinity = affinity(&checkout);
  let home = host_agent::home::Home::from_env()?;
  let here = host_agent::here::Here {
    checkout: &checkout,
    dir: &dir,
    nice: args.nice,
    affinity: &affinity,
    group: group.as_deref(),
    priority: args.priority.map(PriorityArg::priority),
    measure_as: args.measure_as.as_deref(),
    max_wait: args.max_wait.unwrap_or(HERE_MAX_WAIT),
    command: &args.command,
  };
  let code = host_agent::here::run(&home, &here, &mut |line| say(&format!("brd-host: {line}")))?;
  Ok(u8::try_from(code).unwrap_or(1))
}

/// A priority of the command line (`--priority`, `brd-host prioritize`)
#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
enum PriorityArg {
  High,
  Normal,
  Low,
}

impl PriorityArg {
  const fn priority(self) -> Priority {
    match self {
      Self::High => Priority::High,
      Self::Normal => Priority::Normal,
      Self::Low => Priority::Low,
    }
  }
}

/// How a connection reaches the agent of a host (`setup --via`)
#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
enum ViaArg {
  Tcp,
  Ssh,
}

impl ViaArg {
  const fn via(self) -> Via {
    match self {
      Self::Tcp => Via::Tcp,
      Self::Ssh => Via::Ssh,
    }
  }
}

#[derive(Debug, Args)]
struct SlotsArgs {
  /// The alias of the host file
  #[arg(required_unless_present = "local", conflicts_with = "local")]
  alias: Option<String>,
  /// Read the table of a repository of this machine, without the agent
  #[arg(long)]
  local: bool,
  /// The repository of `--local` (default: the working directory)
  #[arg(short = 'C', requires = "local", value_name = "REPO")]
  dir: Option<PathBuf>,
  /// Give the host slots past this count back to the pool, and keep it as the limit of later fills
  #[arg(long, requires = "local", value_name = "N")]
  shrink: Option<u32>,
  /// Measure the directories that the clean rules of each slot name
  #[arg(long, requires = "local")]
  sizes: bool,
  #[arg(long)]
  json: bool,
}

#[derive(Debug, Args)]
#[command(group = clap::ArgGroup::new("mode").required(true).multiple(true).args(["alias", "agent", "local"]))]
struct SetupArgs {
  /// The ssh alias of the host: copy this binary there, run `brd-host setup --agent` there, and write the host file.
  /// With `--local`, the alias of this machine (default `local`)
  alias: Option<String>,
  /// Make this machine its own host, without ssh: put this binary in place, run the agent setup here with an agent
  /// that listens on the loopback address only, and write the host file
  #[arg(long)]
  local: bool,
  /// On the host: make the identity of the agent, allow the client, and write and start the service of the agent: the
  /// `LaunchAgent` on macOS, the user unit of systemd on Linux
  #[arg(long, requires_all = ["client", "name"], conflicts_with_all = ["alias", "local"])]
  agent: bool,
  /// The fingerprint of the client that `--agent` allows
  #[arg(long, requires = "agent")]
  client: Option<Fingerprint>,
  /// The name of the client in the allow list (default for `setup <alias>`: `brd-host on <host name>`)
  #[arg(long)]
  name: Option<String>,
  #[arg(long, default_value_t = DEFAULT_PORT)]
  port: u16,
  /// The main repository on the host, for the host file
  #[arg(long, default_value = DEFAULT_REPO)]
  repo: String,
  /// The binary for the host (default: this executable)
  #[arg(long)]
  binary: Option<PathBuf>,
  /// How a connection reaches the agent: `tcp` to its port, or `ssh` through `ssh -W` of the alias, for a network that
  /// resets TLS on that port (default: the way of the host file there is, else `tcp`)
  #[arg(long, value_enum, conflicts_with_all = ["agent", "local"])]
  via: Option<ViaArg>,
  /// The launchctl program; a test gives a fake one
  #[arg(long, default_value = "launchctl", hide = true)]
  launchctl: PathBuf,
  /// The systemctl program; a test gives a fake one
  #[arg(long, default_value = "systemctl", hide = true)]
  systemctl: PathBuf,
  /// The loginctl program; a test gives a fake one
  #[arg(long, default_value = "loginctl", hide = true)]
  loginctl: PathBuf,
}

impl SetupArgs {
  /// The programs of the service managers of `--launchctl`, `--systemctl` and `--loginctl`
  fn programs(&self) -> host_agent::service::Programs {
    host_agent::service::Programs {
      launchctl: self.launchctl.clone(),
      systemctl: self.systemctl.clone(),
      loginctl: self.loginctl.clone(),
    }
  }
}

#[derive(Debug, Subcommand)]
enum SkillCommand {
  /// Writes the skill into each installed agent's skill directory. A copy with local edits stays, unless `--force`
  Install {
    /// The skill directory (default: `~/.claude/skills/brd-host`, `~/.agents/skills/brd-host`, and `~/.junie/skills/brd-host` when `~/.junie` exists)
    #[arg(long)]
    dir: Option<PathBuf>,
    /// Replace a copy with local edits too
    #[arg(long)]
    force: bool,
  },
  /// Prints `SKILL.md` of this build
  Print,
}

/// The sinks of one process: stdout for the answers and the stdout of a command, the stderr for every line of
/// brd-host and the stderr of a command. Each write goes out with a flush, as it comes
struct Out {
  stdout: Mutex<std::io::Stdout>,
}

impl Out {
  fn line(&self, text: &str) {
    let mut stdout = self.stdout.lock().unwrap_or_else(PoisonError::into_inner);
    let _ = writeln!(stdout, "{text}").and_then(|()| stdout.flush());
  }

  fn json<T: Serialize>(&self, value: &T) {
    self.line(&serde_json::to_string(value).unwrap_or_default());
  }

  /// The bytes of the output of a run, as they come: the stdout of the command to stdout, its stderr to the stderr
  fn output(&self, stream: Stream, bytes: &[u8]) {
    match stream {
      Stream::Stdout => {
        let mut stdout = self.stdout.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = stdout.write_all(bytes).and_then(|()| stdout.flush());
      }
      Stream::Stderr => {
        let mut stderr = std::io::stderr().lock();
        if let Some(&last) = bytes.last() {
          STDERR_OPEN.store(last != b'\n', Ordering::Relaxed);
        }
        let _ = stderr.write_all(bytes);
      }
    }
  }
}

/// The stderr of the command stopped inside a line: the next line of brd-host ends that line first. It changes only
/// under the lock of the stderr
static STDERR_OPEN: AtomicBool = AtomicBool::new(false);

/// A line of brd-host on the stderr, on a line of its own
fn say(line: &str) {
  let mut stderr = std::io::stderr().lock();
  let end = if STDERR_OPEN.swap(false, Ordering::Relaxed) { "\n" } else { "" };
  let _ = writeln!(stderr, "{end}{line}");
}

fn refuse(refusal: &Refusal) {
  say(&format!("brd-host: {refusal}"));
}

/// One invocation, with the program name first. Answers the exit code
pub(crate) fn run<I, T>(argv: I) -> u8
where
  I: IntoIterator<Item = T>,
  T: Into<OsString> + Clone,
{
  let cli = match Cli::try_parse_from(argv) {
    Ok(cli) => cli,
    Err(error) => {
      let text = error.render().to_string();
      if matches!(error.kind(), ErrorKind::DisplayHelp | ErrorKind::DisplayVersion) {
        let _ = write!(std::io::stdout(), "{text}");
        return 0;
      }
      say(text.trim_end());
      return Exit::Usage.code();
    }
  };
  let out = Out {
    stdout: Mutex::new(std::io::stdout()),
  };
  match cli.command {
    Command::Run(args) => run_command(&args, &out),
    Command::Here(args) => here_command(&args).unwrap_or_else(|refusal| {
      refuse(&refusal);
      refusal.code.exit(Reached::Nothing).code()
    }),
    Command::Wait { alias, run, max } => wait_command(alias.as_deref(), &run, max.unwrap_or(DEFAULT_MAX), &out),
    Command::Agent(command) => match host_agent::command::execute(command, VERSION, &mut std::io::stdout()) {
      Ok(()) => 0,
      Err(refusal) => {
        refuse(&refusal);
        refusal.code.exit(Reached::Nothing).code()
      }
    },
    command => match execute(command, &out) {
      Ok(code) => code,
      Err(refusal) => {
        refuse(&refusal);
        request_exit(&refusal).code()
      }
    },
  }
}

/// The build of this binary: the version of Branch Deck and the SHA-256 of the executable. Only a run (whose start
/// names another build of the host) and a hello (`same_build`) read the SHA-256, so only they hash the executable
fn this_build() -> Build {
  Build {
    version: VERSION.to_owned(),
    sha256: this_exe().ok().and_then(|exe| sha256_file(&exe).ok()),
  }
}

/// The build of this binary without the SHA-256 of the executable, for the requests that never read it: the hash reads
/// the whole binary, 40 MB of a debug build, and took most of each command of a loaded test run
fn unhashed_build() -> Build {
  Build {
    version: VERSION.to_owned(),
    sha256: None,
  }
}

fn this_exe() -> Result<PathBuf, Refusal> {
  std::env::current_exe().map_err(|error| Refusal::new(Code::Config, format!("cannot find this executable: {error}")))
}

/// The client of this process with the git of `GitInfo::discover_for_cli`, for the commands that run git
fn client_with_git<'a>(out: OutputSink<'a>, say: &'a (dyn Fn(&str) + Sync), build: Build) -> Result<Client<'a>, Refusal> {
  let git = GitInfo::discover_for_cli(None).map_err(|hint| Refusal::new(Code::GitFailed, hint))?;
  Ok(client_of(out, say, build)?.with_git(GitCommandExecutor::with_info(git)))
}

/// The client of a request that never reads the SHA-256 of this binary
fn client<'a>(out: OutputSink<'a>, say: &'a (dyn Fn(&str) + Sync)) -> Result<Client<'a>, Refusal> {
  client_of(out, say, unhashed_build())
}

fn client_of<'a>(out: OutputSink<'a>, say: &'a (dyn Fn(&str) + Sync), build: Build) -> Result<Client<'a>, Refusal> {
  let config = host_client::config::Config::of_user()?;
  Ok(Client::new(config, build, &OsProcesses, say, &interrupt::presses).with_output(out))
}

/// Runs a request of the client to its end on this thread: the client runs on tokio, as its link, on a current-thread
/// runtime of the request whose blocking pool takes the git of the client
fn block_on<F: Future>(request: F) -> Result<F::Output, Refusal> {
  let runtime = tokio::runtime::Builder::new_current_thread()
    .enable_all()
    .build()
    .map_err(|error| Refusal::new(Code::Config, format!("cannot start the runtime of the client: {error}")))?;
  Ok(runtime.block_on(request))
}

/// The options of a run from its command line
const fn run_options(args: &RunArgs) -> RunOptions {
  RunOptions {
    working_tree: !args.head,
    nice: args.nice,
    outputs: !args.no_outputs,
    apply: args.apply,
    repo_by_name: args.repo.is_none(),
    heavy: args.heavy,
    exclusive: args.exclusive,
    max: args.max,
    admit_now: false,
    max_queue: args.max_queue,
  }
}

/// `brd-host run`: the report goes to `--report-fd` on every way out after the parse
fn run_command(args: &RunArgs, out: &Out) -> u8 {
  let mut report_file = match args.report_fd.map(report_fd::open).transpose() {
    Ok(file) => file,
    Err(refusal) => {
      refuse(&refusal);
      return refusal.code.exit(Reached::Nothing).code();
    }
  };
  let working_tree = !args.head;
  let mut write_report = |report: &RunReport| {
    if let Some(mut file) = report_file.take()
      && let Err(error) = file.write_all(report.line().as_bytes())
    {
      say(&format!("brd-host: cannot write the report to --report-fd: {error}"));
    }
    report.exit
  };
  let refused = |refusal: &Refusal| {
    refuse(refusal);
    RunReport::of_refusal(&args.alias, working_tree, refusal, refusal.code.exit(Reached::Nothing))
  };

  let dir = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
  let checkout = match checkout_root(&dir) {
    Ok(checkout) => checkout,
    Err(refusal) => return write_report(&refused(&refusal)),
  };
  let output = |stream: Stream, bytes: &[u8]| out.output(stream, bytes);
  let client = match client_with_git(&output, &say, this_build()) {
    Ok(client) => client,
    Err(refusal) => return write_report(&refused(&refusal)),
  };
  install_interrupt("Ctrl+C ends this process, and the run goes on on the host");
  let artifacts = match args.artifacts.as_deref().map(Artifacts::read).transpose() {
    Ok(artifacts) => artifacts,
    Err(refusal) => return write_report(&refused(&refusal)),
  };
  let affinity = args.affinity.clone().unwrap_or_else(|| affinity(&checkout));
  let group = run_group(args.group(), &checkout, &say);
  let pin = if args.no_pin { None } else { run_pin(&checkout, &say) };
  let request = RunRequest {
    checkout: &checkout,
    repo: args.repo.as_deref(),
    affinity: &affinity,
    command: &args.command,
    fetch: &args.fetch,
    measure_as: args.measure_as.as_deref(),
    group: group.as_deref(),
    priority: args.priority.map(PriorityArg::priority),
    pin: pin.as_deref(),
    artifacts: artifacts.as_ref(),
    expect_commit: args.expect_commit.as_deref(),
  };
  // a name of a set goes to the member that its estimates rank first, and the report names that member
  let ran = match client.config().set_of(&args.alias) {
    Ok(Some(set)) => block_on(client.run_on_set(&set, &request, run_options(args))),
    Ok(None) => block_on(client.run(&args.alias, &request, run_options(args))).map(|ran| (args.alias.clone(), ran)),
    Err(refusal) => Err(refusal),
  };
  let report = match ran {
    Err(refusal) => refused(&refusal),
    Ok((alias, outcome)) => match outcome {
      // a bounded run said its summary
      Ok(outcome) if args.max.is_some() => RunReport::of_outcome(&alias, &outcome),
      Ok(outcome) => {
        let facts = &outcome.facts;
        if !facts.fetched.is_empty() {
          say(&format!(
            "brd-host: copied {} files of the run {} into {}",
            facts.fetched.len(),
            facts.run.as_deref().unwrap_or_default(),
            checkout.display()
          ));
        }
        say(&phases_line(&facts.phases));
        RunReport::of_outcome(&alias, &outcome)
      }
      Err(failure) => {
        refuse(&failure.refusal);
        if !failure.facts.phases.is_empty() && args.max.is_none() {
          say(&phases_line(&failure.facts.phases));
        }
        RunReport::of_failure(&alias, &failure)
      }
    },
  };
  write_report(&report)
}

/// `brd-host wait`: the summary and the refusal on the stderr, and the exit of the run or of the wait. The run finishes
/// in its checkout (`Client::place_of_run`), which a line names when it is not the one of the working directory
fn wait_command(alias: Option<&str>, run: &str, max: Duration, out: &Out) -> u8 {
  let output = |stream: Stream, bytes: &[u8]| out.output(stream, bytes);
  let here = working_checkout();
  let placed = client_with_git(&output, &say, unhashed_build()).and_then(|client| {
    let place = client.place_of_run(alias, run, here.as_deref(), "wait", true)?;
    let checkout = place.checkout.clone().ok_or_else(|| {
      Refusal::new(
        Code::Usage,
        format!("the run {run} is of no checkout that this working directory or this client knows: run `brd-host wait` in the checkout that started it"),
      )
    })?;
    Ok((client, place.alias, checkout))
  });
  let (client, alias, checkout) = match placed {
    Ok(placed) => placed,
    Err(refusal) => {
      refuse(&refusal);
      return request_exit(&refusal).code();
    }
  };
  if here.as_deref() != Some(checkout.as_path()) {
    say(&format!(
      "brd-host: the run {run} is of the checkout {}, so this wait finishes it there",
      checkout.display()
    ));
  }
  install_interrupt("Ctrl+C ends this process, and the run goes on on the host");
  let waited = match block_on(client.wait(&WaitRequest {
    checkout: &checkout,
    alias: &alias,
    run,
    max,
  })) {
    Ok(waited) => waited,
    Err(refusal) => {
      refuse(&refusal);
      return request_exit(&refusal).code();
    }
  };
  if let Some(refusal) = &waited.refusal {
    refuse(refusal);
  }
  waited.exit
}

/// The longest `--max`: an ended run stays on the agent for a day
const LONGEST_MAX: Duration = Duration::from_hours(24);

/// A duration of `--max`: seconds (`90`), or numbers with `h`, `m` and `s` in this order (`90s`, `9m`, `1h30m`), from
/// 1 s to 24 h
fn parse_max(text: &str) -> Result<Duration, String> {
  let refused = || format!("{text:?} is no duration: a duration such as 90s, 9m or 1h30m, from 1s to 24h");
  let seconds = if !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit()) {
    text.parse::<u64>().ok().ok_or_else(refused)?
  } else {
    let mut seconds = 0u64;
    let mut number = String::new();
    // the units left in their order: a unit comes once, after the larger ones
    let mut units = [('h', 3600u64), ('m', 60), ('s', 1)].as_slice();
    for character in text.chars() {
      if character.is_ascii_digit() {
        number.push(character);
        continue;
      }
      let at = units.iter().position(|(unit, _)| *unit == character).ok_or_else(refused)?;
      let value: u64 = number.parse().ok().ok_or_else(refused)?;
      seconds = value.checked_mul(units[at].1).and_then(|part| seconds.checked_add(part)).ok_or_else(refused)?;
      units = &units[at + 1..];
      number.clear();
    }
    if !number.is_empty() || text.is_empty() {
      return Err(refused());
    }
    seconds
  };
  let max = Duration::from_secs(seconds);
  if max < Duration::from_secs(1) || max > LONGEST_MAX {
    return Err(refused());
  }
  Ok(max)
}

fn execute(command: Command, out: &Out) -> Result<u8, Refusal> {
  let output = |stream: Stream, bytes: &[u8]| out.output(stream, bytes);
  match command {
    Command::Run(_) => unreachable!("run_command takes a run"),
    Command::Here(_) => unreachable!("here_command takes a command of this checkout"),
    Command::Wait { .. } => unreachable!("wait_command takes a wait"),
    Command::Agent(_) => unreachable!("host_agent::command takes an agent command"),
    Command::Follow { alias, run } => {
      install_interrupt("Ctrl+C ends this process, and the run goes on on the host");
      let client = client(&output, &say)?;
      let alias = client.place_of_run(alias.as_deref(), &run, working_checkout().as_deref(), "follow", false)?.alias;
      let followed = block_on(client.follow_run(&alias, &run))??;
      if !followed.phases.is_empty() {
        say(&phases_line(&followed.phases));
      }
      Ok(command_exit_code(followed.code))
    }
    Command::Snapshot => {
      let dir = std::env::current_dir().map_err(|error| Refusal::new(Code::Usage, format!("cannot read the working directory: {error}")))?;
      out.line(&client_with_git(&output, &say, unhashed_build())?.snapshot(&dir)?);
      Ok(0)
    }
    Command::Cancel { alias, run } => {
      let client = client(&output, &say)?;
      let alias = client.place_of_run(alias.as_deref(), &run, working_checkout().as_deref(), "cancel", false)?.alias;
      out.line(&block_on(client.cancel(&alias, &run))??);
      Ok(0)
    }
    Command::Prioritize { alias, run, priority } => {
      let client = client(&output, &say)?;
      let alias = client.host_of_run(&alias, &run, working_checkout().as_deref())?;
      out.line(&block_on(client.prioritize(&alias, &run, priority.priority()))??);
      Ok(0)
    }
    Command::Withdraw {
      alias,
      run,
      reason,
      affinity: named,
    } => {
      let client = client(&output, &say)?;
      let (alias, checkout) = run_and_checkout(&client, alias.as_deref(), &run, "withdraw")?;
      let affinity = named.unwrap_or_else(|| affinity(&checkout));
      out.line(&block_on(client.withdraw(&alias, &run, &affinity, reason.as_deref()))??);
      Ok(0)
    }
    Command::CancelUnfinished { max, json } => {
      let checkout = checkout_root(&std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))?;
      let client = client_with_git(&output, &say, unhashed_build())?;
      let answer = block_on(client.cancel_unfinished(&checkout, max.unwrap_or(host_client::unfinished::DEFAULT_MAX)))??;
      if json {
        out.json(&UnfinishedOutput {
          schema: REPORT_SCHEMA,
          answer: &answer,
        });
      } else {
        for line in unfinished_lines(&answer) {
          out.line(&line);
        }
      }
      Ok(if answer.not_cancelled.is_empty() { 0 } else { Exit::Refused.code() })
    }
    Command::Fetch { alias, run, fetch } => {
      let client = client_with_git(&output, &say, unhashed_build())?;
      let (alias, checkout) = run_and_checkout(&client, alias.as_deref(), &run, "fetch")?;
      let fetched = block_on(client.fetch(&alias, &run, &checkout, &fetch))??;
      out.line(&format!("copied {} files of the run {run} into {}", fetched.len(), checkout.display()));
      Ok(0)
    }
    Command::Forget { alias, run } => {
      let client = client(&output, &say)?;
      let alias = client.place_of_run(alias.as_deref(), &run, working_checkout().as_deref(), "forget", false)?.alias;
      out.line(&block_on(client.forget(&alias, &run))??);
      Ok(0)
    }
    Command::Runs { alias: Some(alias), json } => {
      let host = block_on(client(&output, &say)?.runs(&alias))??;
      if json {
        out.json(&RunsOutput {
          schema: REPORT_SCHEMA,
          alias: &alias,
          runs: &host.runs,
          heavy: host.heavy.as_ref(),
        });
      } else {
        runs_lines(&host.runs, host.heavy.as_ref(), &alias)?.iter().for_each(|line| out.line(line));
      }
      Ok(0)
    }
    // every host one after the other, each named before its runs
    Command::Runs { alias: None, json } => each_host(
      None,
      json,
      out,
      &async |client: &Client<'_>, alias: &str| {
        let host = client.runs(alias).await?;
        Ok(serde_json::json!({ "runs": host.runs, "heavy": host.heavy }))
      },
      |report, alias| {
        let runs: Vec<RunInfo> = serde_json::from_value(report["runs"].clone())?;
        let heavy = Some(&report["heavy"]).filter(|heavy| !heavy.is_null());
        let lines = runs_lines(&runs, heavy, alias).map_err(serde::de::Error::custom)?;
        Ok(std::iter::once(format!("{alias}:")).chain(lines).collect())
      },
    ),
    Command::Hello { alias, json } => hello(&alias, json, out),
    Command::Set { name, aliases, idle_only, json } => set(&name, &aliases, &idle_only, json, out),
    Command::Slots(args) => slots(&args, out),
    Command::Disk { alias, fresh, json } => disk(alias.as_deref(), fresh, json, out),
    Command::Trim { alias, max, plan, json } => trim(alias.as_deref(), max, plan, json, out),
    Command::Stats { alias, days, json } => each_host(
      alias.as_deref(),
      json,
      out,
      &async |client: &Client<'_>, alias: &str| client.stats(alias, days).await,
      host_agent::history::report_lines,
    ),
    Command::Setup(args) => setup(&args, out),
    Command::Upgrade { alias, binary, force } => {
      end_on_interrupt("Ctrl+C, SIGTERM or SIGHUP ends this process; the host goes on with an upgrade whose binary came whole");
      // the skill is local, so its refresh comes first and does not wait for the host
      for said in skill::refresh_all(&skill::user_dirs().unwrap_or_default()) {
        say(&said);
      }
      let named = binary.is_some();
      let binary = binary.map_or_else(this_exe, Ok)?;
      let client = client(&output, &say)?;
      let upgraded = block_on(client.upgrade(&UpgradeRequest {
        alias: &alias,
        binary: &binary,
        named,
        force,
      }))??;
      out.line(&upgraded_text(&alias, &upgraded));
      warn_of_slots_off_the_home_volume(&client, &alias, &format!("~/{}", host_client::setup::AGENT_PATH), &upgraded.agent.os);
      Ok(0)
    }
    Command::Version { json: _ } => {
      let build = this_build();
      out.json(&host_link::proto::VersionLine::of_this_build(VERSION, build.sha256));
      Ok(0)
    }
    Command::Schema => {
      out.line(&serde_json::to_string_pretty(&schema::schema()).unwrap_or_default());
      Ok(0)
    }
    Command::Skill {
      command: SkillCommand::Install { dir, force },
    } => {
      let dirs = match dir {
        Some(dir) => vec![dir],
        None => skill::user_dirs().ok_or_else(|| Refusal::new(Code::Config, "this process has no home directory for agent skill directories"))?,
      };
      let mut refusal = None;
      for (dir, installed) in skill::install_all(&dirs, force) {
        match installed {
          Ok(installed) => out.line(&skill::installed_text(&dir, &installed)),
          Err(error) if refusal.is_none() => refusal = Some(error),
          Err(_) => {}
        }
      }
      refusal.map_or(Ok(0), Err)
    }
    Command::Skill { command: SkillCommand::Print } => {
      out.line(skill::SKILL.trim_end());
      Ok(0)
    }
  }
}

/// `brd-host cancel-unfinished --json`
#[derive(Serialize)]
struct UnfinishedOutput<'a> {
  schema: u32,
  #[serde(flatten)]
  answer: &'a Unfinished,
}

/// The lines of `brd-host cancel-unfinished`: one per run
fn unfinished_lines(answer: &Unfinished) -> Vec<String> {
  if answer.cancelled.is_empty() && answer.not_cancelled.is_empty() {
    return vec!["no run of this checkout waits for its end here".to_owned()];
  }
  let cancelled = answer.cancelled.iter().map(|run| format!("cancelled the run {} on {}: {}", run.run, run.host, run.answer));
  let kept = answer
    .not_cancelled
    .iter()
    .map(|run| format!("cannot cancel the run {} on {}: {}: {}", run.run, run.host, run.code, run.message));
  cancelled.chain(kept).collect()
}

/// `brd-host runs --json`
#[derive(Serialize)]
struct RunsOutput<'a> {
  schema: u32,
  alias: &'a str,
  runs: &'a [RunInfo],
  /// The heavy turn of the host as `heavy.json` holds it, without the runs whose process is gone; none from an agent
  /// without the feature `heavy`
  #[serde(skip_serializing_if = "Option::is_none")]
  heavy: Option<&'a serde_json::Value>,
}

/// `brd-host set`: writes the set of `aliases`, or prints the set without them
fn set(name: &str, aliases: &[String], idle_only: &[String], json: bool, out: &Out) -> Result<u8, Refusal> {
  use host_client::config::{Config, HostSet, SetMember};
  let config = Config::of_user()?;
  let set = if aliases.is_empty() {
    if !idle_only.is_empty() {
      return Err(Refusal::new(Code::Usage, "--idle-only names a member of the aliases that the set gets"));
    }
    config.read_set(name)?.ok_or_else(|| {
      Refusal::new(
        Code::NoHost,
        format!("no set of hosts {}: `brd-host set {name} <alias>…` writes it", config.set_path(name).display()),
      )
    })?
  } else {
    if let Some(stray) = idle_only.iter().find(|alias| !aliases.contains(alias)) {
      return Err(Refusal::new(Code::Usage, format!("--idle-only {stray} names no member of the set {name}")));
    }
    let set = HostSet {
      name: name.to_owned(),
      members: aliases
        .iter()
        .map(|alias| SetMember {
          alias: alias.clone(),
          idle_only: idle_only.contains(alias),
        })
        .collect(),
    };
    config.write_set(&set)?;
    set
  };
  if json {
    out.json(&set);
  } else {
    let members: Vec<String> = set
      .members
      .iter()
      .map(|member| {
        if member.idle_only {
          format!("{} (only at once)", member.alias)
        } else {
          member.alias.clone()
        }
      })
      .collect();
    out.line(&format!("set {}: {}; {}", set.name, members.join(", "), config.set_path(&set.name).display()));
  }
  Ok(0)
}

/// The checkout of the working directory, for the `<run>.host` of a request to the name of a set; `None` outside one
fn working_checkout() -> Option<PathBuf> {
  checkout_root(&std::env::current_dir().ok()?).ok()
}

/// The host and the checkout of a run for a command that acts in its checkout (`withdraw`, `fetch`): the checkout that
/// started it, else the one of the working directory (`Client::place_of_run`); neither refuses with `usage`
fn run_and_checkout(client: &Client<'_>, alias: Option<&str>, run: &str, command: &str) -> Result<(String, PathBuf), Refusal> {
  let place = client.place_of_run(alias, run, working_checkout().as_deref(), command, true)?;
  let checkout = place.checkout.ok_or_else(|| {
    Refusal::new(
      Code::Usage,
      format!("the run {run} is of no checkout that this working directory or this client knows: run `brd-host {command}` in the checkout that started it"),
    )
  })?;
  Ok((place.alias, checkout))
}

/// The lines of `brd-host runs` of one host: its runs, then its heavy turn
fn runs_lines(runs: &[RunInfo], heavy: Option<&serde_json::Value>, alias: &str) -> Result<Vec<String>, Refusal> {
  let mut lines = run_lines(runs, alias);
  if runs.is_empty() {
    lines.insert(0, format!("no runs on {alias}"));
  }
  match heavy {
    Some(heavy) => lines.extend(host_agent::turn::lines(heavy)?),
    None => lines.push(format!(
      "the agent on {alias} names no heavy turn: it predates heavy runs (`brd-host upgrade {alias}` sends this build), or its log says why it cannot read it"
    )),
  }
  Ok(lines)
}

/// `brd-host hello`
fn hello(alias: &str, json: bool, out: &Out) -> Result<u8, Refusal> {
  let output = |stream: Stream, bytes: &[u8]| out.output(stream, bytes);
  // the SHA-256 once the agent answered: a refused hello compares no build
  let answer: Result<(AgentInfo, Build), Refusal> = client(&output, &say).and_then(|client| Ok((block_on(client.hello(alias))??, this_build())));
  match answer {
    Ok((info, build)) => {
      let report = HelloReport::new(alias, &info, &build);
      if json {
        out.line(report.line().trim_end());
      } else {
        out.line(&hello_text(&report));
      }
      Ok(0)
    }
    Err(refusal) if json => {
      out.line(HelloRefusal::new(alias, &refusal).line().trim_end());
      refuse(&refusal);
      Ok(request_exit(&refusal).code())
    }
    Err(refusal) => Err(refusal),
  }
}

fn hello_text(report: &HelloReport) -> String {
  let agent = &report.agent;
  let build = agent.build.as_deref().map_or("an unknown build", short);
  let features = if agent.features.is_empty() { "none".to_owned() } else { agent.features.join(", ") };
  let mut text = format!(
    "brd-host {} (build {build}) answers on {} ({} {}), schema {}, features: {features}",
    agent.version, report.address, agent.os, agent.arch, agent.schema
  );
  if !report.same_build {
    let _ = write!(
      text,
      "\nthis client is brd-host {} (build {}): `brd-host upgrade {}` sends this build",
      report.client.version,
      report.client.build.as_deref().map_or("unknown", short),
      report.alias
    );
  }
  text
}

/// `brd-host slots`
fn slots(args: &SlotsArgs, out: &Out) -> Result<u8, Refusal> {
  if args.local {
    return local_slots(args, out);
  }
  let alias = args.alias.as_deref().unwrap_or_default();
  let output = |stream: Stream, bytes: &[u8]| out.output(stream, bytes);
  let repositories = block_on(client(&output, &say)?.slots(alias))??;
  if args.json {
    out.json(&SlotsOutput {
      schema: REPORT_SCHEMA,
      alias: Some(alias),
      repositories: &repositories,
    });
  } else if repositories.is_empty() {
    out.line(&format!("the agent on {alias} served no repository yet"));
  } else {
    for repository in &repositories {
      slot_lines(repository, out)?;
    }
  }
  Ok(0)
}

/// `brd-host disk`: the report of each host (`each_host`)
fn disk(alias: Option<&str>, fresh: bool, json: bool, out: &Out) -> Result<u8, Refusal> {
  each_host(
    alias,
    json,
    out,
    &async |client: &Client<'_>, alias: &str| client.disk(alias, fresh).await,
    |report, alias| serde_json::from_value::<pool_disk::report::DiskReport>(report.clone()).map(|report| report.lines(alias)),
  )
}

/// `brd-host trim`: the trim of each host (`each_host`)
fn trim(alias: Option<&str>, max: Option<usize>, plan: bool, json: bool, out: &Out) -> Result<u8, Refusal> {
  if !plan {
    end_on_interrupt("Ctrl+C, SIGTERM or SIGHUP ends this process; the trim goes on on the host");
  }
  each_host(
    alias,
    json,
    out,
    &async |client: &Client<'_>, alias: &str| client.trim(alias, max, plan).await,
    |report, alias| serde_json::from_value::<pool_disk::trim_report::TrimReport>(report.clone()).map(|report| report.lines(alias)),
  )
}

/// One request to `alias`, else to every host of the client one after the other, its JSON answer printed as `lines`
/// of its report read it; a host that does not answer, or whose agent lacks the feature, names its refusal and the
/// others go on. Exit 0 when one answered, else the exit of the refusal
fn each_host(
  alias: Option<&str>,
  json: bool,
  out: &Out,
  ask: &impl AsyncFn(&Client<'_>, &str) -> Result<serde_json::Value, Refusal>,
  lines: impl Fn(&serde_json::Value, &str) -> serde_json::Result<Vec<String>>,
) -> Result<u8, Refusal> {
  let output = |stream: Stream, bytes: &[u8]| out.output(stream, bytes);
  let client = client(&output, &say)?;
  let aliases = match alias {
    Some(alias) => vec![alias.to_owned()],
    None => host_client::config::Config::of_user()?.aliases(),
  };
  let hosts: Vec<HostAnswer> = aliases
    .into_iter()
    .map(|alias| match block_on(ask(&client, &alias)).and_then(|answer| answer) {
      Ok(report) => HostAnswer {
        alias,
        report: Some(report),
        refusal: None,
      },
      Err(refusal) => HostAnswer {
        alias,
        report: None,
        refusal: Some(refusal),
      },
    })
    .collect();
  if json {
    out.json(&HostsOutput {
      schema: REPORT_SCHEMA,
      hosts: &hosts,
    });
  } else if hosts.is_empty() {
    out.line("no host: `brd-host setup <alias>` makes one ready");
  } else {
    for host in &hosts {
      match (&host.report, &host.refusal) {
        (Some(report), _) => match lines(report, &host.alias) {
          Ok(lines) => lines.iter().for_each(|line| out.line(line)),
          Err(error) => out.line(&format!("{}: a report this build cannot read: {error}", host.alias)),
        },
        // a host that answers nothing is the error of the command when no other answered, said once
        (None, Some(refusal)) if hosts.iter().any(|host| host.report.is_some()) => out.line(&format!("{}: {}", host.alias, refusal.message)),
        (None, _) => {}
      }
    }
  }
  match hosts.iter().find_map(|host| host.refusal.as_ref()) {
    Some(refusal) if hosts.iter().all(|host| host.report.is_none()) => Err(refusal.clone()),
    _ => Ok(0),
  }
}

/// The answer of one host to `brd-host disk`, `brd-host trim` or `brd-host stats`, or why it has none
#[derive(Serialize)]
struct HostAnswer {
  alias: String,
  /// As `pool_disk::report::DiskReport`, `pool_disk::trim_report::TrimReport` or `lease_pool::host_history::StatsReport`
  /// writes it
  #[serde(skip_serializing_if = "Option::is_none")]
  report: Option<serde_json::Value>,
  #[serde(skip_serializing_if = "Option::is_none")]
  refusal: Option<Refusal>,
}

/// `brd-host disk --json`, `brd-host trim --json` and `brd-host stats --json`
#[derive(Serialize)]
struct HostsOutput<'a> {
  schema: u32,
  hosts: &'a [HostAnswer],
}

/// `brd-host slots --json`
#[derive(Serialize)]
struct SlotsOutput<'a> {
  schema: u32,
  #[serde(skip_serializing_if = "Option::is_none")]
  alias: Option<&'a str>,
  repositories: &'a [RepositorySlots],
}

fn slot_lines(repository: &RepositorySlots, out: &Out) -> Result<(), Refusal> {
  let table = host_agent::table::parse(&repository.table)?;
  for line in host_agent::table::lines(&repository.repo, &table, &repository.abandoned) {
    out.line(&line);
  }
  Ok(())
}

/// `brd-host slots --local`: the table of a repository of this machine, its shrink and its sizes, in this process
fn local_slots(args: &SlotsArgs, out: &Out) -> Result<u8, Refusal> {
  use host_agent::table::{Local, abandoned, lines, sizes};
  let dir = args.dir.clone().unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
  let local = Local::open(&dir)?;
  let shrunk = args.shrink.map(|keep| local.shrink(keep)).transpose()?;
  let table = local.table()?;
  let sizes = args.sizes.then(|| sizes(&table));
  // the pids of the table are processes of this machine
  let abandoned = abandoned(&table);
  let repo = local.path().to_string_lossy().into_owned();
  if args.json {
    #[derive(Serialize)]
    struct LocalOutput<'a, T> {
      schema: u32,
      repo: &'a str,
      table: &'a T,
      #[serde(skip_serializing_if = "<[u32]>::is_empty")]
      abandoned: &'a [u32],
      #[serde(skip_serializing_if = "Option::is_none")]
      shrunk: Option<&'a [host_agent::table::ShrunkSlot]>,
      #[serde(skip_serializing_if = "Option::is_none")]
      sizes: Option<&'a [host_agent::table::RuleSize]>,
    }
    out.json(&LocalOutput {
      schema: REPORT_SCHEMA,
      repo: &repo,
      table: &table,
      abandoned: &abandoned,
      shrunk: shrunk.as_deref(),
      sizes: sizes.as_deref(),
    });
    return Ok(0);
  }
  shrunk.iter().flatten().for_each(|slot| out.line(&slot.line()));
  for line in lines(&repo, &table, &abandoned) {
    out.line(&line);
  }
  sizes.iter().flatten().for_each(|size| out.line(&size.line()));
  Ok(0)
}

/// `brd-host setup`
fn setup(args: &SetupArgs, out: &Out) -> Result<u8, Refusal> {
  if args.local {
    return local_setup(args, out);
  }
  if let Some(alias) = &args.alias {
    install_interrupt("Ctrl+C ends this process, and an ssh call goes on");
    let output = |stream: Stream, bytes: &[u8]| out.output(stream, bytes);
    let binary = args.binary.clone().map_or_else(this_exe, Ok)?;
    let name = args.name.clone().unwrap_or_else(|| format!("brd-host on {}", local_name(&OsProcesses)));
    let client = client(&output, &say)?;
    let prepared = block_on(client.setup(&SetupRequest {
      alias,
      binary: &binary,
      named: args.binary.is_some(),
      port: args.port,
      repo: &args.repo,
      name: &name,
      via: args.via.map(ViaArg::via),
    }))??;
    let agent_path = format!("~/{}", host_client::setup::AGENT_PATH);
    let source = if prepared.from_package {
      format!("{alias}:{}", host_link::proto::PACKAGE_BINARY)
    } else {
      binary.display().to_string()
    };
    out.line(&prepared_text(&prepared, &source, &format!("{alias}:{agent_path}")));
    warn_of_the_setup(&prepared);
    warn_of_slots_off_the_home_volume(&client, alias, &agent_path, &prepared.agent.os);
    return Ok(0);
  }
  agent_setup(args, out)
}

/// `setup --local [<alias>]`: the agent setup of this machine in process, with the loopback address as the bind of the
/// agent, then the host file and the hello as `setup <alias>` writes and asks them
fn local_setup(args: &SetupArgs, out: &Out) -> Result<u8, Refusal> {
  use host_agent::home::Home;
  use host_agent::service::Manager;
  use host_agent::setup::{LISTEN_WAIT, Setup, put_binary, setup_agent};
  let alias = args.alias.as_deref().unwrap_or(LOCAL_ALIAS);
  let programs = args.programs();
  let home = Home::from_env()?;
  let path = std::env::var("PATH").unwrap_or_default();
  let binary = args.binary.clone().map_or_else(this_exe, Ok)?;
  let name = args.name.clone().unwrap_or_else(|| format!("brd-host on {}", local_name(&OsProcesses)));
  let output = |stream: Stream, bytes: &[u8]| out.output(stream, bytes);
  let client = client(&output, &say)?;
  let agent = |fingerprint| {
    let (local, copied) = put_binary(&home, &binary)?;
    let setup = Setup {
      client: fingerprint,
      name: &name,
      port: args.port,
      bind: Some(LOCAL_BIND.into()),
      exe: &binary,
      binary: Some(&local),
      manager: Manager::of_this_host(),
      programs: &programs,
      path: &path,
      listen_wait: LISTEN_WAIT,
    };
    let mut line = Vec::new();
    setup_agent(&home, &setup, &mut line)?;
    Ok(LocalAgent {
      copied,
      line: String::from_utf8_lossy(&line).into_owned(),
    })
  };
  let prepared = block_on(client.setup_local(&LocalSetupRequest { alias, repo: &args.repo }, &agent))??;
  let agent_path = home.local_binary_file().display().to_string();
  out.line(&prepared_text(&prepared, &binary.display().to_string(), &agent_path));
  warn_of_the_setup(&prepared);
  warn_of_slots_off_the_home_volume(&client, alias, &agent_path, &prepared.agent.os);
  Ok(0)
}

/// What `setup <alias>` and `setup --local` say they did; `source` is the binary that went there, `agent_binary` the
/// binary that the service runs, as `<alias>:~/.local/bin/brd-host` of a host over ssh. The line of the manager names
/// it: `launchd: restarted`, `systemd: bootstrapped`, or `launchd: none` on a host without one
fn prepared_text(prepared: &Prepared, source: &str, agent_binary: &str) -> String {
  let copied = if prepared.copied {
    format!("copied {source} to {agent_binary}")
  } else {
    format!("{agent_binary} is current")
  };
  let manager = if prepared.service == "none" { "launchd" } else { prepared.service.as_str() };
  let info = &prepared.agent;
  format!(
    "{copied}\n{manager}: {}\nbrd-host {} answers on {} ({} {})\nhost file {}",
    prepared.launchd,
    info.version,
    info.address,
    info.os,
    info.arch,
    prepared.host_file.display()
  )
}

/// `setup --agent`, on the host itself
fn agent_setup(args: &SetupArgs, out: &Out) -> Result<u8, Refusal> {
  use host_agent::home::Home;
  use host_agent::service::Manager;
  use host_agent::setup::{LISTEN_WAIT, Setup, setup_agent};
  let home = Home::from_env()?;
  let mut stdout = Vec::new();
  let path = std::env::var("PATH").unwrap_or_default();
  let programs = args.programs();
  // the service runs `~/.local/bin/brd-host`, a copy of this executable when no file is there
  let exe = this_exe()?;
  let (Some(client), Some(name)) = (args.client, args.name.as_deref()) else {
    return Err(Refusal::new(Code::Usage, "setup --agent needs --client and --name"));
  };
  let setup = Setup {
    client,
    name,
    port: args.port,
    bind: None,
    exe: &exe,
    binary: None,
    manager: Manager::of_this_host(),
    programs: &programs,
    path: &path,
    listen_wait: LISTEN_WAIT,
  };
  setup_agent(&home, &setup, &mut stdout)?;
  out.line(String::from_utf8_lossy(&stdout).trim_end());
  Ok(0)
}

/// The warning of the agent setup on stderr, such as a linger of systemd that it could not turn on
fn warn_of_the_setup(prepared: &Prepared) {
  if let Some(warning) = &prepared.warning {
    say(&format!("brd-host: warning: {warning}"));
  }
}

/// After an upgrade or a setup of a macOS agent: the warning of its slots off its home volume
/// (`host_agent::table::off_home_volume_warning`), which names `agent_binary` for Full Disk Access. A look that fails
/// says nothing, as the upgrade or the setup went through
fn warn_of_slots_off_the_home_volume(client: &Client<'_>, alias: &str, agent_binary: &str, os: &str) {
  if os != "macos" {
    return;
  }
  let Ok(Ok(repositories)) = block_on(client.slots(alias)) else { return };
  let off_home: Vec<(String, Vec<String>)> = repositories
    .iter()
    .filter_map(|repository| {
      let table = host_agent::table::parse(&repository.table).ok()?;
      let paths = host_agent::table::slots_off_the_home_volume(&table).into_iter().map(str::to_owned).collect();
      Some((repository.repo.clone(), paths))
    })
    .collect();
  if let Some(warning) = host_agent::table::off_home_volume_warning(alias, agent_binary, &off_home) {
    say(&warning);
  }
}

/// The answer of `brd-host upgrade`
fn upgraded_text(alias: &str, upgraded: &Upgraded) -> String {
  let info = &upgraded.agent;
  let answers = format!("brd-host {} answers on {} ({} {})", upgraded.version, info.address, info.os, info.arch);
  match &upgraded.way {
    UpgradeWay::Current => format!("brd-host {} on {alias} is current\n{answers}", short(&upgraded.sha256)),
    UpgradeWay::Request => {
      let previous = upgraded.previous_sha256.as_deref().map_or("an older build", short);
      format!("upgraded brd-host on {alias} from {previous} to {} over the link\n{answers}", short(&upgraded.sha256))
    }
    UpgradeWay::Package => {
      let previous = upgraded.previous_sha256.as_deref().map_or("an older build", short);
      format!(
        "upgraded brd-host on {alias} from {previous} to {} of its package, {}\n{answers}",
        short(&upgraded.sha256),
        host_link::proto::PACKAGE_BINARY
      )
    }
  }
}

fn short(id: &str) -> &str {
  id.get(..12).unwrap_or(id)
}

/// Installs the handler for a command whose request goes on on the host without this process (`upgrade`, `trim`): the
/// first Ctrl+C, SIGTERM or SIGHUP says `said` and ends the process with 130 at once, as without a handler
fn end_on_interrupt(said: &'static str) {
  install_interrupt(said);
  std::thread::spawn(in_current_span(move || {
    interrupt::wait_for_press(&interrupt::presses);
    say(&format!("brd-host: {said}"));
    std::process::exit(i32::from(Exit::Interrupted.code()));
  }));
}

/// Installs the Ctrl+C handler, and says `without` when it cannot
fn install_interrupt(without: &str) {
  if let Err(said) = interrupt::install() {
    say(&format!("brd-host: {said}; {without}"));
  }
}

/// The root of the checkout of the working directory `dir`: the nearest directory with a `.git` entry, a directory or
/// the file of a linked worktree
fn checkout_root(dir: &Path) -> Result<PathBuf, Refusal> {
  dir
    .ancestors()
    .find(|ancestor| std::fs::symlink_metadata(ancestor.join(".git")).is_ok())
    .map(Path::to_path_buf)
    .ok_or_else(|| Refusal::new(Code::Usage, format!("the working directory {} is in no git checkout", dir.display())))
}

/// The host name of this machine for the allow list of the agent, or `client`
fn local_name(processes: &dyn Processes) -> String {
  let ran = processes.run(&Call::new("hostname", &[] as &[&str], HOSTNAME_DEADLINE), &|| false);
  let name = ran.stdout_text().trim().to_owned();
  if ran.ok() && !name.is_empty() { name } else { "client".to_owned() }
}

#[cfg(test)]
#[path = "cli_test.rs"]
mod cli_test;
