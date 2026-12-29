//! The wait for what happens to a running Patronus robot (`openspec/specs/cli/robot-watch/spec.md`): it reads the robot once
//! a minute and ends at the first thing an agent has to act on, a failure that is its own while the robot still runs
//! first of all. Read only: it cancels, restarts and marks nothing.
//!
//! - `source`: one reading of the robot from Patronus and `TeamCity`
//! - `state`: what was told and decided, which the next wait goes on from (`--after`)
//! - `failed_tests`, `failed_builds`: the failures of a reading, each decided by `domain_policy::failure_triage`
//! - `queued_builds`: the builds that no agent can run
//! - `event`: what the wait ends with, its words
//! - `watch`: the loop
//! - `target`: the robot of an id or a URL
//!
//! `brd robot --wait` links it; `patronus-watch` is the same wait for a checkout without Branch Deck. So it reaches no
//! git.

pub mod event;
pub mod failed_builds;
pub mod failed_tests;
pub mod queued_builds;
pub mod source;
pub mod state;
pub mod target;
pub mod watch;

#[cfg(test)]
mod event_test;
#[cfg(test)]
mod state_test;
#[cfg(test)]
mod target_test;
#[cfg(test)]
mod watch_test;
