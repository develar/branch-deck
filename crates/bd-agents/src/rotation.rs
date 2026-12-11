//! The rotation of the session of an agent (openspec/specs/cli/agents/spec.md, "Rotation"; docs/design/agent-runs.md,
//! "The rotation"): before a prompt runs in a session whose last turn had more context than the threshold of the agent,
//! a handoff run asks that session to write `gen<g>.handoff.md`. A handoff written makes generation g+1, a new session
//! that the prompt starts after the text that names the handoff and the old transcript; none keeps the old session,
//! and the record of the prompt's run says so

use crate::agents_dir::{AgentDir, AgentsDir};
use crate::records::{AgentFile, Generation, QueueEntry, Rotation, RunKind, log_line, now, read_agent, update_agent};
use crate::supervisor::{ForEntry, new_record, run_recorded};
use crate::transcript::last_context;
use std::path::Path;
use std::time::SystemTime;

/// The text of the handoff request when the agent names none: `@HANDOFF@` is the file to write
pub const DEFAULT_HANDOFF_REQUEST: &str = "\
Your session is being rotated to a fresh one because its context is large. Do no other work now: do not stop or start \
runs, do not return the lease. Write @HANDOFF@ (overwrite) for your successor, who knows nothing of this session:
- the task, its issues and the lead's decisions on it;
- the lease path and its holder name;
- every commit of your series with its SHA from `git log` output, and which are landed, pushed or local;
- brd-host runs submitted, their ids from brd-host output, and which you still wait for;
- review verdicts received and blockers still open;
- what you were doing and the exact next step;
- files, notes and issue comments worth reading.
Facts only; a discarded approach only when it prevents a repeat. Then stop.
";

/// The text before the prompt of the first run of a rotated session when the agent names none: `@NAME@`, `@HANDOFF@`
/// and `@TRANSCRIPT@` are the agent, the handoff and the transcript of the old session
pub const DEFAULT_CONTINUATION: &str = "\
You continue the work of agent @NAME@, whose session was rotated for its context size. You keep its name, lease, \
branches, runs and notes. Read @HANDOFF@ first, your predecessor's handoff; its full transcript is @TRANSCRIPT@ when a \
detail is missing. Then the message:

";

/// The effort of a handoff run
const HANDOFF_EFFORT: &str = "medium";

/// The rotation before `entry` runs: none while the context of the last turn is within the threshold of the agent, else
/// the handoff run and what came of it
///
/// # Errors
/// The files of the agent cannot be read or written
pub fn rotate_if_due(agents: &AgentsDir, dir: &AgentDir, entry: &QueueEntry) -> std::io::Result<Option<Rotation>> {
  let agent = read_agent(dir)?.ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, format!("no agent {}", dir.name())))?;
  let generation = agent.current().clone();
  if !generation.session_started {
    return Ok(None);
  }
  let Some(context) = last_context(&generation.transcript).filter(|context| *context > agent.rotate_at) else {
    return Ok(None);
  };
  let handoff = dir.handoff(generation.n);
  log_line(
    dir,
    &format!("rotate {} ctx={context} gen={}: handoff first, {}", dir.name(), generation.n, handoff.display()),
  );
  let request = template(agent.handoff_request.as_deref(), DEFAULT_HANDOFF_REQUEST)?.replace("@HANDOFF@", &handoff.display().to_string());
  let handoff_entry = QueueEntry {
    prompt_file: agent.handoff_request.clone(),
    effort: Some(HANDOFF_EFFORT.to_string()),
    model: entry.model.clone(),
    ..entry.clone()
  };
  let mut record = new_record(dir, &agent, RunKind::Handoff, &handoff_entry)?;
  let asked = SystemTime::now();
  if !run_recorded(agents, dir, &agent, &mut record, &request, ForEntry::Kept(entry.seq))? {
    // a stop dropped the prompt: no handoff for it
    return Ok(None);
  }
  if !written_since(&handoff, asked) {
    let reason = "no handoff written".to_string();
    log_line(dir, &format!("rotate {}: {reason}, keeping the session", dir.name()));
    return Ok(Some(Rotation::Kept { reason }));
  }
  let next = generation.n + 1;
  update_agent(dir, |agent| {
    let current = agent.current_mut();
    current.handoff = Some(handoff.clone());
    current.rotated_at = Some(now());
    agent.generations.push(Generation::new(next, dir.transcript(next)));
  })?;
  log_line(dir, &format!("rotate {}: generation {} to {next}", dir.name(), generation.n));
  Ok(Some(Rotation::Rotated {
    from: generation.n,
    to: next,
    handoff,
  }))
}

/// The rotation whose continuation no run gave yet: the current generation is past the first and made no session, and
/// the one before it has its handoff: the run of its prompt did not follow the rotation (its supervisor died, the
/// prompt left the queue), and the next prompt starts the fresh session after the continuation
pub fn pending_rotation(agent: &AgentFile) -> Option<Rotation> {
  let current = agent.current();
  if current.n < 2 || current.session_started {
    return None;
  }
  let previous = agent.generations.iter().find(|generation| generation.n == current.n - 1)?;
  Some(Rotation::Rotated {
    from: previous.n,
    to: current.n,
    handoff: previous.handoff.clone()?,
  })
}

/// Whether `file` is there, not empty, and written at `since` or after it
fn written_since(file: &Path, since: SystemTime) -> bool {
  std::fs::metadata(file).is_ok_and(|metadata| metadata.len() > 0 && metadata.modified().is_ok_and(|modified| modified >= since))
}

/// The text of `file`, else `default`
fn template(file: Option<&Path>, default: &str) -> std::io::Result<String> {
  file.map_or_else(|| Ok(default.to_string()), std::fs::read_to_string)
}

/// The prompt of the first run of the generation after `from`: the continuation of the agent, then `text`
///
/// # Errors
/// The continuation of the agent cannot be read
pub fn continuation(dir: &AgentDir, agent: &AgentFile, from: u32, handoff: &Path, text: &str) -> std::io::Result<String> {
  let transcript = agent
    .generations
    .iter()
    .find(|generation| generation.n == from)
    .map_or_else(|| dir.transcript(from), |generation| generation.transcript.clone());
  let before = template(agent.continuation.as_deref(), DEFAULT_CONTINUATION)?
    .replace("@NAME@", dir.name())
    .replace("@HANDOFF@", &handoff.display().to_string())
    .replace("@TRANSCRIPT@", &transcript.display().to_string());
  Ok(format!("{before}{text}"))
}
