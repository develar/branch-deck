//! A failing check of a running robot as the outputs print it (`brd status`, openspec/specs/branch/patronus/spec.md,
//! "Failing"): a check whose finished attempts all failed, which Patronus retries while the robot runs on.

use domain_types::robot_failure::FailingCheck;
use schemars::JsonSchema;
use serde::Serialize;

/// A check of the running robot whose finished attempts all failed: Patronus retries it, so the robot runs on, maybe
/// for an hour, while this check fails
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct FailingCheckSummary {
  /// The name of the check in the merge profile, else its build configuration, e.g. "Air Plugin Tests Aggregator"
  pub name: String,
  /// The finished attempts, each of them failed
  pub failed_attempts: u32,
  /// How many attempts the check may take; omitted when Patronus doesn't say
  #[serde(skip_serializing_if = "Option::is_none")]
  pub attempt_limit: Option<u32>,
  /// Another attempt runs or waits; `false` once the check failed for good, so the robot will fail
  pub retrying: bool,
  /// The TeamCity build of the last failed attempt; open it for the user
  #[serde(skip_serializing_if = "Option::is_none")]
  pub url: Option<String>,
  /// The first failed tests of the last failed attempt (5, all of them when only one more), the ignored ones left out
  pub failed_tests: Vec<String>,
  /// Every failed test of that attempt; empty `failed_tests` with a count: Patronus did not name them
  pub failed_test_count: u32,
  /// The build configurations that failed in that attempt, those that failed not only on tests first, as many as
  /// `failed_tests`
  pub failed_builds: Vec<String>,
  pub failed_build_count: u32,
}

impl From<&FailingCheck> for FailingCheckSummary {
  fn from(check: &FailingCheck) -> Self {
    Self {
      name: check.name.clone(),
      failed_attempts: check.failed_attempts,
      attempt_limit: check.attempt_limit,
      retrying: check.retrying,
      url: check.build_url.clone(),
      failed_tests: check.failures.tests.clone(),
      failed_test_count: check.failures.test_count,
      failed_builds: check.failures.builds.clone(),
      failed_build_count: check.failures.build_count,
    }
  }
}
