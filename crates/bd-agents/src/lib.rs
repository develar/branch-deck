//! `brd agents`: the headless Claude Code agents of a lead (openspec/specs/cli/agents/spec.md; the design:
//! docs/design/agent-runs.md). An agent is a directory of the agents directory (`agents_dir`) with its records
//! (`records`); a supervisor of brd in a session of its own runs its queued prompts as `claude -p` runs of a fixed
//! session (`supervisor`) and records each end, read from the stream-json transcript (`transcript`). bd-cli parses
//! the arguments and prints the answers of `agents_command`. It runs no git

pub mod agents_command;
pub mod agents_dir;
pub mod records;
pub mod supervisor;
pub mod transcript;

#[cfg(all(test, unix))]
mod spawn_test;
#[cfg(all(test, unix))]
mod supervisor_test;
#[cfg(all(test, unix))]
mod test_support;
