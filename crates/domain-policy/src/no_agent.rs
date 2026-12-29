//! Whether a queued build of a robot waits for an agent that does not exist (openspec/specs/cli/robot-watch/spec.md): no
//! agent of `TeamCity` can run it, so it waits until somebody changes the agents or the build, and the robot with it.

/// So long a queue without a compatible agent is no moment between two agents
pub const NO_AGENT_SECONDS: u64 = 10 * 60;
/// The wait reason of a build without an agent. `TeamCity` gives no code for it, only this text
const NO_IDLE_AGENT: &str = "There are no idle compatible agents which can run this build";

/// Whether the build `wait_reason` says that no agent is free, which alone is the state of every busy queue
#[must_use]
pub fn waits_for_agent(wait_reason: &str) -> bool {
  wait_reason.starts_with(NO_IDLE_AGENT)
}

/// Whether nothing can run the build: no agent and no cloud image is compatible. A count that is missing is unknown, not
/// zero
#[must_use]
pub const fn has_no_agent(agents: Option<u32>, cloud_images: Option<u32>) -> bool {
  matches!((agents, cloud_images), (Some(0), Some(0)))
}

/// Whether a build that has had no agent since `since` is told at `now`, both in seconds. The time counts from the first
/// reading that saw it, not from the start of the queue: the agents may have gone a moment ago
#[must_use]
pub const fn is_stuck(since: u64, now: u64) -> bool {
  now.saturating_sub(since) >= NO_AGENT_SECONDS
}
