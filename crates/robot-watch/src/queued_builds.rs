//! The queued builds of a reading that no agent can run

use crate::event::Happened;
use crate::failed_tests::{Builds, unless_signed_out};
use crate::source::ReadError;
use crate::state::Stuck;
use domain_policy::no_agent::{has_no_agent, is_stuck, waits_for_agent};
use std::collections::BTreeMap;

/// Tells the builds that have had no agent for 10 minutes. A build that found one, or left the queue, starts anew
pub(crate) async fn read_queued_builds(builds: Builds<'_>, now: u64, stuck: &mut BTreeMap<u64, Stuck>) -> Result<Vec<Happened>, ReadError> {
  let Builds { cli, server, branch, .. } = builds;
  // a robot of the default branch has no queue of its own
  if branch.is_empty() {
    return Ok(Vec::new());
  }
  let queued = cli.queued_builds(server, branch).await?;
  stuck.retain(|id, _| queued.iter().any(|build| build.id == *id && waits_for_agent(&build.wait_reason)));
  let mut happened = Vec::new();
  for build in queued.into_iter().filter(|build| waits_for_agent(&build.wait_reason)) {
    // no answer says nothing: the build may have left the queue meanwhile
    let Some(runners) = unless_signed_out(cli.runners(server, build.id).await)? else {
      continue;
    };
    if !has_no_agent(runners.agents, runners.cloud_images) {
      stuck.remove(&build.id);
      continue;
    }
    let seen = stuck.entry(build.id).or_insert(Stuck { since: now, told: false });
    if !seen.told && is_stuck(seen.since, now) {
      seen.told = true;
      happened.push(Happened::NoAgent { name: build.name, url: build.url });
    }
  }
  Ok(happened)
}
