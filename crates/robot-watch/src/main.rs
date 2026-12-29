//! `patronus-watch`: waits until something happens to a running Patronus robot that an agent has to act on, and prints
//! it as JSON (`openspec/specs/cli/robot-watch/spec.md`). The wait of `brd robot --wait` for a checkout without Branch
//! Deck: no git, no repository.

use clap::Parser;
use patronus::client::{PATRONUS_URL, PatronusClient};
use patronus::token::find_token;
use robot_watch::event::WatchEvent;
use robot_watch::source::{ReadCause, ReadError, Sources};
use robot_watch::state::{StateDir, WatchState};
use robot_watch::target::{next_command, robot_id};
use robot_watch::watch::{Progress, SystemClock, Wait};
use serde::Serialize;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use sync_utils::timestamp::unix_now;

/// The version of Branch Deck, which releases it
const VERSION: &str = env!("BD_VERSION");

/// Waits until something happens to a running Patronus robot that has to be acted on: a test the change broke, while the
/// robot still runs, or its end. Prints it as JSON; `next` is the command that waits on. Read only. It takes hours: run
/// it in the background
#[derive(Debug, Parser)]
#[command(name = "patronus-watch", version = VERSION)]
struct Args {
  /// The robot: its id, or the URL of its page
  robot: String,
  /// Go on from the state that the last wait printed as `after`
  #[arg(long, value_name = "FILE")]
  after: Option<PathBuf>,
  /// Print a JSON line on stderr for every reading and every decision
  #[arg(long)]
  progress: bool,
}

/// What a wait prints: the robot with what happened
#[derive(Serialize)]
struct Output {
  schema: u32,
  robot: RobotRef,
  #[serde(flatten)]
  event: WatchEvent,
}

#[derive(Serialize)]
struct RobotRef {
  id: String,
  url: String,
}

#[derive(Serialize)]
struct ErrorOutput<'a> {
  schema: u32,
  error: ErrorBody<'a>,
}

#[derive(Serialize)]
struct ErrorBody<'a> {
  code: &'a str,
  message: &'a str,
  retryable: bool,
}

fn main() -> ExitCode {
  let args = Args::parse();
  let (json, code) = match wait(&args) {
    Ok(output) => (serde_json::to_string(&output), ExitCode::SUCCESS),
    Err(error) => {
      let body = ErrorBody {
        code: match error.cause {
          ReadCause::SignedOut => "not_logged_in",
          ReadCause::Transient => "patronus_error",
          ReadCause::Permanent => "invalid_arguments",
        },
        message: &error.message,
        retryable: error.cause == ReadCause::Transient,
      };
      (serde_json::to_string(&ErrorOutput { schema: 1, error: body }), ExitCode::FAILURE)
    }
  };
  let written = json.map_err(std::io::Error::from).and_then(|json| writeln!(std::io::stdout(), "{json}"));
  if written.is_err() { ExitCode::FAILURE } else { code }
}

fn wait(args: &Args) -> Result<Output, ReadError> {
  let refused = |message: String| ReadError {
    message,
    cause: ReadCause::Permanent,
  };
  let id = robot_id(&args.robot).map_err(refused)?;
  let home = dirs::home_dir().ok_or_else(|| refused("No home directory".to_string()))?;
  let state = match &args.after {
    Some(path) => WatchState::load(path, &id).map_err(refused)?,
    None => WatchState::new(id.clone()),
  };
  let url = std::env::var("SAFEPUSH_PATRONUS_URL").unwrap_or_else(|_| PATRONUS_URL.to_string());
  let client = PatronusClient::new(url.trim_end_matches('/').to_string(), &format!("patronus-watch/{VERSION}"));
  let robot = RobotRef {
    url: client.robot_url(&id),
    id: id.clone(),
  };
  let states = StateDir::of_home(&home);
  let sources = Sources::new(client, move || find_token(Some(&home), std::env::var("SPACE_TOKEN").ok(), unix_now()), None);
  let runtime = tokio::runtime::Builder::new_multi_thread()
    .enable_all()
    .build()
    .map_err(|e| refused(format!("Cannot start the runtime: {e}")))?;
  // a wrapper that downloads this binary names itself, so `next` runs where the agent is
  let command = std::env::var("PATRONUS_WATCH_COMMAND").unwrap_or_else(|_| "patronus-watch".to_string());
  let event = Wait {
    sources: &sources,
    states: &states,
    runtime: &runtime,
    clock: &mut SystemClock,
    next: &|after: &Path| next_command(&command, &id, after),
    progress: &mut |progress| print_progress(&progress, args.progress),
  }
  .run(state)?;
  Ok(Output { schema: 1, robot, event })
}

fn print_progress(progress: &Progress, all: bool) {
  if let Some(line) = progress.line(all) {
    let _ = writeln!(std::io::stderr(), "{line}");
  }
}
