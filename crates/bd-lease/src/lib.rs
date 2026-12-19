//! `brd lease`: the worktrees of the lease pool, one agent session per slot (openspec/specs/cli/lease/spec.md), and `brd workspace`,
//! which tells an agent whether to lease one (openspec/specs/cli/workspace/spec.md). The cores are `lease_pool::lease` and
//! `lease_pool::agent_workspace`; bd-cli parses the arguments and prints the outputs of `lease_command` and
//! `workspace_command`. The tests run brd through the whole Cli, with the fixtures of bd-cli

pub mod disk_command;
pub mod lease_command;
pub mod notes_command;
pub mod series_command;
pub mod trim_command;
pub mod workspace_command;

#[cfg(test)]
mod clean_proof_test;
#[cfg(test)]
mod clones_lock_test;
#[cfg(all(test, unix))]
mod host_git_test;
#[cfg(test)]
mod host_objects_test;
#[cfg(test)]
mod host_slots_test;
#[cfg(test)]
mod lease_at_test;
#[cfg(test)]
mod lease_clean_test;
#[cfg(all(test, unix))]
mod lease_host_runs_test;
#[cfg(test)]
mod lease_pick_test;
#[cfg(test)]
mod lease_test;
#[cfg(test)]
mod lfs_test;
#[cfg(test)]
mod notes_test;
#[cfg(test)]
mod preserve_test;
#[cfg(test)]
mod series_test;
#[cfg(test)]
mod takeover_test;
#[cfg(test)]
mod trim_test;
#[cfg(test)]
mod unfinished_test;
#[cfg(test)]
mod workspace_test;
