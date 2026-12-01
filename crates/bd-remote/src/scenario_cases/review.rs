// The tests of the cases of the group `review` of crates/domain-policy/cases/, a test per case: written by
// `UPDATE_SCENARIO_CASES=1 cargo nextest run -p bd-remote -E 'test(/the_case_tests_are_the_cases/)'`

#[test_log::test]
fn approvals_missing_without_pull_request() {
  super::assert_case("approvals-missing-without-pull-request");
}

#[test_log::test]
fn approvals_missing_in_pull_request() {
  super::assert_case("approvals-missing-in-pull-request");
}

#[test_log::test]
fn without_approvals() {
  super::assert_case("without-approvals");
}

#[test_log::test]
fn without_approvals_with_profile() {
  super::assert_case("without-approvals-with-profile");
}

#[test_log::test]
fn skips_review_profile() {
  super::assert_case("skips-review-profile");
}

#[test_log::test]
fn readiness_unknown() {
  super::assert_case("readiness-unknown");
}

#[test_log::test]
fn readiness_unavailable() {
  super::assert_case("readiness-unavailable");
}

#[test_log::test]
fn readiness_space_required() {
  super::assert_case("readiness-space-required");
}

#[test_log::test]
fn pull_requests_unlisted() {
  super::assert_case("pull-requests-unlisted");
}

#[test_log::test]
fn approved_pull_request_into_another_base_pushes() {
  super::assert_case("approved-pull-request-into-another-base-pushes");
}

#[test_log::test]
fn rules_dismiss_not_counted() {
  super::assert_case("rules-dismiss-not-counted");
}

#[test_log::test]
fn rules_unknown_allowed() {
  super::assert_case("rules-unknown-allowed");
}
