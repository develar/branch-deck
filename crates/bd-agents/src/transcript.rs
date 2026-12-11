//! What the stream-json transcript of a session tells (docs/design/agent-runs.md, "The transcript"): the init record
//! of a session, the result of a run, its cost, and the context of the last turn of the main thread (input, cache read
//! and cache creation tokens of its usage; a turn of a subagent, with a `parent_tool_use_id`, is not the context of the
//! session). A run's records are those after the length the transcript had as it started; the facts of a session now
//! come from the end of the file, read backwards, so a transcript of hundreds of megabytes costs a read of its tail

use serde_json::Value;
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::Path;

/// The result record of a run
#[derive(Debug, Clone, PartialEq)]
pub struct RunResult {
  pub text: Option<String>,
  pub is_error: bool,
  pub cost_usd: Option<f64>,
}

/// What the records of a run tell
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RunFacts {
  /// The session ids of its init records
  pub sessions: Vec<String>,
  /// Its last result record
  pub result: Option<RunResult>,
  /// The context of its last turn of the main thread
  pub context_tokens: Option<u64>,
}

/// The length of the transcript at `path`, 0 when it is not there
pub fn length(path: &Path) -> u64 {
  std::fs::metadata(path).map_or(0, |metadata| metadata.len())
}

/// The facts of the records of `path` after byte `from`; none when the file is not there
///
/// # Errors
/// The file cannot be read
pub fn run_facts(path: &Path, from: u64) -> std::io::Result<RunFacts> {
  let mut file = match File::open(path) {
    Ok(file) => file,
    Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(RunFacts::default()),
    Err(error) => return Err(error),
  };
  file.seek(SeekFrom::Start(from))?;
  let mut facts = RunFacts::default();
  let mut reader = BufReader::new(file);
  let mut line = Vec::new();
  loop {
    line.clear();
    if reader.read_until(b'\n', &mut line)? == 0 {
      break;
    }
    let Ok(text) = std::str::from_utf8(&line) else { continue };
    if let Some(session) = init_session(text) {
      facts.sessions.push(session);
    } else if let Some(result) = result_of(text) {
      facts.result = Some(result);
    } else if let Some(context) = context_of(text) {
      facts.context_tokens = Some(context);
    }
  }
  Ok(facts)
}

/// The context of the last turn of the main thread in `path`
pub fn last_context(path: &Path) -> Option<u64> {
  last_matching(path, "\"type\":\"assistant\"", context_of)
}

/// The last result of `path`
pub fn last_result(path: &Path) -> Option<RunResult> {
  last_matching(path, "\"type\":\"result\"", result_of)
}

/// The session and the working directory of the last init record of `path`
pub fn last_init(path: &Path) -> Option<(String, Option<std::path::PathBuf>)> {
  last_matching(path, "\"subtype\":\"init\"", |line| {
    let record: Value = serde_json::from_str(line).ok()?;
    let session = init_session(line)?;
    Some((session, record["cwd"].as_str().map(std::path::PathBuf::from)))
  })
}

/// The session of an init record
fn init_session(line: &str) -> Option<String> {
  if !line.contains("\"subtype\":\"init\"") {
    return None;
  }
  let record: Value = serde_json::from_str(line).ok()?;
  (record["type"] == "system" && record["subtype"] == "init")
    .then(|| record["session_id"].as_str().map(str::to_string))
    .flatten()
}

/// The result of a result record
fn result_of(line: &str) -> Option<RunResult> {
  if !line.contains("\"type\":\"result\"") {
    return None;
  }
  let record: Value = serde_json::from_str(line).ok()?;
  (record["type"] == "result").then(|| RunResult {
    text: record["result"].as_str().map(str::to_string),
    is_error: record["is_error"].as_bool().unwrap_or(false),
    cost_usd: record["total_cost_usd"].as_f64(),
  })
}

/// The context of an assistant turn of the main thread
fn context_of(line: &str) -> Option<u64> {
  if !line.contains("\"type\":\"assistant\"") {
    return None;
  }
  let record: Value = serde_json::from_str(line).ok()?;
  if record["type"] != "assistant" || !record["parent_tool_use_id"].is_null() {
    return None;
  }
  let usage = &record["message"]["usage"];
  usage.is_object().then(|| {
    ["input_tokens", "cache_read_input_tokens", "cache_creation_input_tokens"]
      .iter()
      .filter_map(|key| usage[*key].as_u64())
      .sum()
  })
}

/// How much of the end of a transcript a look reads at a time
const CHUNK: u64 = 1 << 20;

/// How far back from the end a look goes for a line
const MAX_BACK: u64 = 256 << 20;

/// The last line of `path` that holds `needle` and that `parse` answers, read backwards from the end in chunks of
/// `CHUNK`, up to `MAX_BACK`
fn last_matching<T>(path: &Path, needle: &str, parse: impl Fn(&str) -> Option<T>) -> Option<T> {
  let mut file = File::open(path).ok()?;
  let length = file.metadata().ok()?.len();
  let mut end = length;
  // the start of the line that the chunk before may continue
  let mut carry: Vec<u8> = Vec::new();
  while end > 0 && length - end < MAX_BACK {
    let start = end.saturating_sub(CHUNK);
    let mut chunk = vec![0; usize::try_from(end - start).ok()?];
    file.seek(SeekFrom::Start(start)).ok()?;
    file.read_exact(&mut chunk).ok()?;
    chunk.extend_from_slice(&carry);
    // every line after the first newline of the chunk is whole; the part before it goes on in the chunk before
    let first_newline = if start == 0 { Some(0) } else { chunk.iter().position(|byte| *byte == b'\n') };
    let Some(first_newline) = first_newline else {
      carry = chunk;
      end = start;
      continue;
    };
    let whole = &chunk[first_newline..];
    for line in whole.split(|byte| *byte == b'\n').rev() {
      let Ok(text) = std::str::from_utf8(line) else { continue };
      if text.contains(needle)
        && let Some(found) = parse(text)
      {
        return Some(found);
      }
    }
    carry = chunk[..first_newline].to_vec();
    end = start;
  }
  None
}
