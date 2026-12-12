//! The failing checks of a running robot (openspec/specs/branch/patronus/spec.md, "Failing"): a check whose finished
//! attempts all failed, which Patronus retries while the robot runs on. One request for the checks of the robot, then
//! one per last failed attempt whose failures are not known yet; the failures of a finished attempt never change, so
//! they are kept by its id, in this process and by the caller (`brd` keeps them in the object cache).

use crate::client::{TeamCityCheckAttemptDetailsDto, TeamCityCheckAttemptDto, TeamCityCheckDto};
use crate::service::PatronusService;
use domain_types::robot_failure::{AttemptFailures, FailingCheck};
use std::collections::HashMap;
use sync_utils::list_cut::kept;
use tracing::{Instrument as _, instrument};

/// The failed tests and the failed builds a failing check names (all of them when only one more, `list_cut::kept`)
pub const MAX_FAILING_NAMES: usize = 5;

/// A failing check of a robot, before the failures of its last failed attempt are known
#[derive(Debug, Clone, Copy)]
pub struct Failing<'a> {
  pub check: &'a TeamCityCheckDto,
  /// The last failed attempt
  pub attempt: &'a TeamCityCheckAttemptDto,
  /// The finished attempts, each of them failed
  pub failed_attempts: u32,
}

/// The failing checks of `checks`, in their order: each that has a finished attempt, all of them failed, and did not
/// pass or get canceled as a whole
#[must_use]
pub fn failing_checks_of(checks: &[TeamCityCheckDto]) -> Vec<Failing<'_>> {
  checks
    .iter()
    .filter(|check| matches!(check.status.as_str(), "FAILURE" | "RUNNING" | "QUEUED"))
    .filter_map(|check| {
      let finished: Vec<&TeamCityCheckAttemptDto> = check.attempts.iter().filter(|attempt| attempt.status != "RUNNING").collect();
      if finished.is_empty() || finished.iter().any(|attempt| attempt.status != "FAILURE") {
        return None;
      }
      let attempt = finished.iter().max_by_key(|attempt| attempt.number)?;
      Some(Failing {
        check,
        attempt,
        failed_attempts: u32::try_from(finished.len()).unwrap_or(u32::MAX),
      })
    })
    .collect()
}

/// What failed in the attempt of `details`: the failed tests and builds that are not ignored, never a composite build,
/// a build that failed not only on tests first; a build in the chain twice counts once
#[must_use]
pub fn attempt_failures(details: &TeamCityCheckAttemptDetailsDto) -> AttemptFailures {
  let mut seen = std::collections::HashSet::new();
  let mut builds: Vec<_> = details.builds.iter().filter(|build| !build.is_composite && seen.insert(build.build_id.as_str())).collect();
  // a compilation error explains the failed tests of the builds after it
  builds.sort_by_key(|build| build.is_failed_tests_only_failure);
  let tests: Vec<&str> = builds
    .iter()
    .flat_map(|build| build.failed_tests.iter().filter(|test| !test.is_ignored_failure))
    .map(|test| test.name.as_str())
    .collect();
  AttemptFailures {
    tests: tests.iter().take(kept(tests.len(), MAX_FAILING_NAMES)).map(ToString::to_string).collect(),
    test_count: u32::try_from(tests.len()).unwrap_or(u32::MAX),
    builds: builds
      .iter()
      .take(kept(builds.len(), MAX_FAILING_NAMES))
      .map(|build| build.build_configuration_name.clone())
      .collect(),
    build_count: u32::try_from(builds.len()).unwrap_or(u32::MAX),
  }
}

/// The failing check of `failing` with the failures of its last failed attempt; without them (Patronus did not answer)
/// the counts of the checks, no names
#[must_use]
pub fn to_failing_check(failing: &Failing<'_>, failures: Option<AttemptFailures>) -> FailingCheck {
  let failures = failures.unwrap_or_else(|| AttemptFailures {
    test_count: failing.attempt.failed_tests_number.unwrap_or(0),
    build_count: failing.attempt.failed_builds_number.unwrap_or(0),
    ..AttemptFailures::default()
  });
  FailingCheck {
    name: failing.check.label().to_string(),
    failed_attempts: failing.failed_attempts,
    attempt_limit: failing.check.attempt_limit,
    retrying: failing.check.status != "FAILURE",
    build_url: failing.attempt.build_url.clone(),
    failures,
  }
}

/// The failing checks of robots, and the failures of the attempts read for them now, by attempt id: the caller keeps
/// them for the next read
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FailingChecksRead {
  /// By robot id, of each robot whose checks Patronus answered
  pub robots: HashMap<String, Vec<FailingCheck>>,
  /// Sorted by attempt id
  pub read: Vec<(String, AttemptFailures)>,
}

/// What failed in a finished attempt as the caller kept it, by attempt id
pub type KeptAttempts<'a> = &'a (dyn Fn(&str) -> Option<AttemptFailures> + Sync);

impl PatronusService {
  /// The failing checks of the running robots `robot_ids`: the checks of each in parallel, then, in parallel too, the
  /// failures of each last failed attempt that neither `kept` nor this process knows. A robot whose checks Patronus does
  /// not answer is left out; an attempt it does not answer for gives the counts of the checks and is asked again by the
  /// next read.
  ///
  /// # Errors
  /// No token, or Patronus rejected it or backs off
  #[instrument(skip(self, robot_ids, kept), fields(count = robot_ids.len()))]
  pub async fn failing_checks(&self, robot_ids: &[String], kept: KeptAttempts<'_>) -> Result<FailingChecksRead, String> {
    if robot_ids.is_empty() {
      return Ok(FailingChecksRead::default());
    }
    let token = self.token(true).map_err(|result| crate::actions::availability_message(result.availability))?;
    let mut pending = tokio::task::JoinSet::new();
    for robot_id in robot_ids {
      let client = self.client().clone();
      let (token, robot_id) = (token.value.clone(), robot_id.clone());
      pending.spawn(async move { (robot_id.clone(), client.get_teamcity_checks(&token, &robot_id).await) }.in_current_span());
    }
    let mut answered: Vec<(String, Vec<TeamCityCheckDto>)> = Vec::new();
    while let Some(Ok((robot_id, answer))) = pending.join_next().await {
      if let Ok(checks) = self.settle(answer, &token.stamp) {
        answered.push((robot_id, checks));
      }
    }
    let known = |id: &str| kept(id).or_else(|| self.caches.attempt_failures.get(id));
    let mut asked = std::collections::HashSet::new();
    let mut pending = tokio::task::JoinSet::new();
    for (_, checks) in &answered {
      for failing in failing_checks_of(checks) {
        let Some(id) = failing.attempt.id.as_deref() else { continue };
        if known(id).is_none() && asked.insert(id.to_string()) {
          let client = self.client().clone();
          let (token, id) = (token.value.clone(), id.to_string());
          pending.spawn(async move { (id.clone(), client.get_attempt_details(&token, &id).await) }.in_current_span());
        }
      }
    }
    let mut read = Vec::new();
    while let Some(Ok((id, answer))) = pending.join_next().await {
      if let Ok(details) = self.settle(answer, &token.stamp) {
        let failures = attempt_failures(&details);
        self.caches.attempt_failures.insert(id.clone(), failures.clone());
        read.push((id, failures));
      }
    }
    read.sort_by(|a, b| a.0.cmp(&b.0));
    let failures_of = |id: &str| read.iter().find(|(read, _)| read == id).map(|(_, failures)| failures.clone()).or_else(|| known(id));
    let robots = answered
      .iter()
      .map(|(robot_id, checks)| {
        let failing = failing_checks_of(checks)
          .iter()
          .map(|failing| to_failing_check(failing, failing.attempt.id.as_deref().and_then(failures_of)))
          .collect();
        (robot_id.clone(), failing)
      })
      .collect();
    Ok(FailingChecksRead { robots, read })
  }
}
