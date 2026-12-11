//! `brd agents import` (openspec/specs/cli/agents/spec.md, "import"; docs/design/agent-runs.md, "The import"): the
//! agents of a directory of the scripts that ran headless workers before `brd agents`, without a restart. Each
//! `NAME.session` with its `NAME.jsonl` is an agent: the session id, the transcript where it is (the script may still
//! append to it), each `NAME.gen<N>.session` and `.jsonl` as generation N, the checkout of the last init record of the
//! transcript, the effort and the model of the last start line of `NAME.log`. A log whose last `=== ` line is no `end`
//! has a run in flight, as run-after.sh of the scripts tells it. One whose last line is a `rotate` is in the handoff of
//! its script, which then moves `NAME.session` and `NAME.jsonl` aside: it is skipped until its next run started. A run
//! whose claude lives is adopted, and its supervisor records its end once the script writes its `end` line; one whose
//! claude is gone (its script died) is closed as lost

use crate::agents_dir::AgentDir;
use crate::records::log_line;
use crate::transcript::{last_init, length};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use sync_utils::dir_watch::{RECHECK, WatchedDir, watch};
use tracing::debug;

/// An agent of a directory of the scripts
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptAgent {
  pub name: String,
  pub session_id: String,
  pub transcript: PathBuf,
  /// The earlier generations, by their numbers: the session id and the transcript of each
  pub generations: Vec<(u32, String, PathBuf)>,
  /// `NAME.handoff.md`, the handoff of the last rotation
  pub handoff: Option<PathBuf>,
  pub log: PathBuf,
  /// The `cwd` of the last init record of the transcript
  pub checkout: Option<PathBuf>,
  /// Whether the transcript holds an init record of the session
  pub session_started: bool,
  /// `effort=` and `model=` of the last start line of the log; `model=default` is none
  pub effort: Option<String>,
  pub model: Option<String>,
  /// The run in flight: the last `=== ` line of the log is no `end` and no `rotate`
  pub running: Option<ScriptRun>,
  /// The last `=== ` line of the log is a `rotate`: the script asks the session for a handoff, then moves its files
  pub rotating: bool,
}

/// The run of a script that goes on
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptRun {
  /// Unix seconds of its start line, else of the last `=== ` line
  pub started_at: u64,
  pub prompt_file: Option<PathBuf>,
  /// The length of the log as the import read it: its end line comes after it
  pub log_from: u64,
}

/// The names of the agents of `dir`: each `NAME.session` beside a `NAME.jsonl`, sorted
pub fn script_agents(dir: &Path) -> std::io::Result<Vec<String>> {
  let mut names: Vec<String> = crate::agents_dir::entries_of(dir)?
    .into_iter()
    .filter_map(|entry| entry.file_name().to_str().and_then(|name| name.strip_suffix(".session")).map(str::to_string))
    .filter(|name| !is_generation(name) && dir.join(format!("{name}.jsonl")).is_file())
    .collect();
  names.sort();
  Ok(names)
}

/// Whether `name` is of an earlier generation of an agent of the scripts: `NAME.gen<N>`
pub fn is_generation(name: &str) -> bool {
  name.rsplit_once(".gen").is_some_and(|(_, n)| !n.is_empty() && n.bytes().all(|byte| byte.is_ascii_digit()))
}

/// The agent `name` of the directory of the scripts `dir`; `None` without its session or transcript
///
/// # Errors
/// Its files cannot be read
pub fn read_script_agent(dir: &Path, name: &str) -> std::io::Result<Option<ScriptAgent>> {
  let transcript = dir.join(format!("{name}.jsonl"));
  let Some(session_id) = read_trimmed(&dir.join(format!("{name}.session")))? else {
    return Ok(None);
  };
  if !transcript.is_file() {
    return Ok(None);
  }
  let mut generations = Vec::new();
  let mut n = 1;
  while let Some(id) = read_trimmed(&dir.join(format!("{name}.gen{n}.session")))? {
    generations.push((n, id, dir.join(format!("{name}.gen{n}.jsonl"))));
    n += 1;
  }
  let init = last_init(&transcript);
  let log = dir.join(format!("{name}.log"));
  let log_text = std::fs::read_to_string(&log).unwrap_or_default();
  let start = log_text.lines().rev().find(|line| line.starts_with("=== ") && line.contains(&format!(" start {name} ")));
  let field = |key: &str| start.and_then(|line| line.split(' ').find_map(|word| word.strip_prefix(key)).map(str::to_string));
  // the last `=== ` line: an `end` ends the run, as run-after.sh of the scripts tests it
  let last = log_text.lines().rev().find(|line| line.starts_with("=== "));
  let word = last.and_then(|line| line.split(' ').nth(2));
  let rotating = word == Some("rotate");
  let time_of = |line: &str| line.split(' ').nth(1).and_then(sync_utils::timestamp::parse_rfc3339_timestamp).map_or(0, u64::from);
  let running = last.filter(|_| !rotating && word != Some("end")).map(|line| ScriptRun {
    started_at: time_of(start.unwrap_or(line)),
    prompt_file: field("prompt=").map(PathBuf::from),
    log_from: log_text.len() as u64,
  });
  let handoff = Some(dir.join(format!("{name}.handoff.md"))).filter(|handoff| handoff.is_file());
  Ok(Some(ScriptAgent {
    name: name.to_string(),
    session_started: init.as_ref().is_some_and(|(session, _)| *session == session_id),
    checkout: init.and_then(|(_, cwd)| cwd),
    session_id,
    transcript,
    generations,
    handoff,
    log,
    effort: field("effort="),
    model: field("model=").filter(|model| model != "default"),
    running,
    rotating,
  }))
}

/// The text of `file`, trimmed; `None` when it is missing or empty
fn read_trimmed(file: &Path) -> std::io::Result<Option<String>> {
  match std::fs::read_to_string(file) {
    Ok(text) => Ok(Some(text.trim().to_string()).filter(|text| !text.is_empty())),
    Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
    Err(error) => Err(error),
  }
}

/// The claude of the session `session_id` among the processes of `scan`, its pid and start time: a process whose
/// arguments name the session after `--resume` or `--session-id`
pub fn claude_of_session(scan: &sync_utils::process_scan::ProcessScan, session_id: &str) -> Option<(u32, u64)> {
  scan.processes().iter().find_map(|process| {
    let names = process
      .argv
      .windows(2)
      .any(|pair| matches!(pair[0].as_str(), "--resume" | "--session-id") && pair[1] == session_id);
    names.then_some(process.pid).zip(process.started)
  })
}

/// How long after the start line of a run a missing claude may still be starting: the script writes the line, then
/// starts claude
pub const START_GRACE: Duration = Duration::from_secs(10);

/// A `run-after.sh` of the scripts that waits to start a run of `name` at the next `end` line of its log (its pid):
/// a process whose arguments are the script followed by the name
pub fn waiting_script(scan: &sync_utils::process_scan::ProcessScan, name: &str) -> Option<u32> {
  scan
    .processes()
    .iter()
    .find(|process| process.argv.windows(2).any(|pair| pair[0].ends_with("run-after.sh") && pair[1] == name))
    .map(|process| process.pid)
}

/// How long the supervisor of an adopted run waits for the end line after its claude is gone: the script writes it at
/// once, and one that died with its claude never does
const END_LINE_GRACE: Duration = Duration::from_secs(30);

/// The end of an adopted run as its log tells it: its exit code (a `claude exit N` line after its start, else 0) once
/// the log of the script has the `end` line of `name` after byte `from`; `None` when its claude is gone (or none is
/// known) and no end line came within `END_LINE_GRACE`. A watch of the directory of the log wakes it, and a look every
/// `RECHECK`
///
/// # Errors
/// The log cannot be read
pub fn wait_for_end_line(dir: &AgentDir, log: &Path, name: &str, from: u64, claude: Option<(u32, u64)>) -> std::io::Result<Option<i32>> {
  let parent = log.parent().unwrap_or_else(|| Path::new("."));
  let (sender, events) = std::sync::mpsc::channel();
  let _watch = watch(parent, sender);
  let watched = WatchedDir::new(parent);
  let file_name = log.file_name().and_then(|name| name.to_str()).unwrap_or_default().to_string();
  let mut gone_since: Option<Instant> = None;
  let mut read_at: Option<u64> = None;
  log_line(dir, &format!("adopt {name}: waiting for the end line of {}", log.display()));
  loop {
    // every transcript of the directory wakes the watch: the log is read again only when it grew
    let now_at = length(log);
    if read_at == Some(now_at) {
      wait_for_event(&events, &watched, &file_name);
      continue;
    }
    read_at = Some(now_at);
    let text = std::fs::read(log)?;
    let after = String::from_utf8_lossy(text.get(usize::try_from(from).unwrap_or(usize::MAX)..).unwrap_or_default()).into_owned();
    if let Some(exit) = end_of(&after, name) {
      return Ok(Some(exit));
    }
    if claude.is_none_or(|(pid, started)| !crate::supervisor::is_alive(Some(pid), Some(started))) {
      let since = *gone_since.get_or_insert_with(Instant::now);
      if since.elapsed() >= END_LINE_GRACE {
        debug!(name, "the claude of the adopted run is gone, and its script wrote no end");
        return Ok(None);
      }
    }
    wait_for_event(&events, &watched, &file_name);
  }
}

/// Until an event that may be a change of `file_name` in the watched directory, or `RECHECK`
fn wait_for_event(events: &std::sync::mpsc::Receiver<notify::Result<notify::Event>>, watched: &WatchedDir, file_name: &str) {
  let look_at = Instant::now() + RECHECK;
  loop {
    match events.recv_timeout(look_at.saturating_duration_since(Instant::now())) {
      Ok(event) if watched.wake_of(&event, &[file_name]).names(0) => return,
      Ok(_) => {}
      Err(std::sync::mpsc::RecvTimeoutError::Timeout) => return,
      Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
        std::thread::sleep(look_at.saturating_duration_since(Instant::now()));
        return;
      }
    }
  }
}

/// The exit of the run in `text`, the lines of a log after its start: a `claude exit N` line, else 0, once its
/// `=== <time> end <name>` line is there
pub(crate) fn end_of(text: &str, name: &str) -> Option<i32> {
  let mut exit = 0;
  for line in text.lines() {
    if let Some(code) = line.strip_prefix("claude exit ") {
      exit = code.split(' ').next().and_then(|code| code.parse().ok()).unwrap_or(exit);
    }
    if line.starts_with("=== ") && line.split(' ').nth(2) == Some("end") && line.split(' ').nth(3) == Some(name) {
      return Some(exit);
    }
  }
  None
}
