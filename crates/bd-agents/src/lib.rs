//! `brd agents`: the headless Claude Code agents of a lead (openspec/specs/cli/agents/spec.md; the design:
//! docs/design/agent-runs.md). An agent is a directory of the agents directory (`agents_dir`) with its records
//! (`records`); a supervisor of brd in a session of its own runs its queued prompts as `claude -p` runs of a fixed
//! session (`supervisor`), rotating a session past its context threshold (`rotation`), and records each end, read
//! from the stream-json transcript (`transcript`); a waiter learns
//! of the ends by a watch of the agents directory (`wait`). bd-cli parses the arguments and prints the answers of
//! `agents_command`, with the leases, the runs of brd-host and the load of `facts`; `import` adopts the agents of the
//! scripts before it. It runs no git

pub mod agents_command;
pub mod agents_dir;
pub mod facts;
pub mod import;
pub mod records;
pub mod rotation;
pub mod supervisor;
pub mod transcript;
pub mod wait;

#[cfg(all(test, unix))]
mod import_test;
#[cfg(all(test, unix))]
mod resume_test;
#[cfg(all(test, unix))]
mod rotation_test;
#[cfg(all(test, unix))]
mod spawn_test;
#[cfg(all(test, unix))]
mod status_test;
#[cfg(all(test, unix))]
mod supervisor_test;
#[cfg(all(test, unix))]
mod test_support;
#[cfg(all(test, unix))]
mod wait_test;
