// The tests of the cases of the group `next-step-rows` of crates/domain-policy/cases/, a test per case: written by
// `UPDATE_SCENARIO_CASES=1 cargo nextest run -p bd-remote -E 'test(/the_case_tests_are_the_cases/)'`

#[test_log::test]
fn row_1_syncing() {
  super::assert_case("row-1-syncing");
}

#[test_log::test]
fn row_1_sync_failed() {
  super::assert_case("row-1-sync-failed");
}

#[test_log::test]
fn row_1_held_by_its_running_robot() {
  super::assert_case("row-1-held-by-its-running-robot");
}

#[test_log::test]
fn row_1_parked() {
  super::assert_case("row-1-parked");
}

#[test_log::test]
fn row_1_landed_in_baseline() {
  super::assert_case("row-1-landed-in-baseline");
}

#[test_log::test]
fn row_1_merged_robot() {
  super::assert_case("row-1-merged-robot");
}

#[test_log::test]
fn row_11_merged_robot_of_earlier_commits() {
  super::assert_case("row-11-merged-robot-of-earlier-commits");
}

#[test_log::test]
fn row_1_merged_pull_request() {
  super::assert_case("row-1-merged-pull-request");
}

#[test_log::test]
fn row_1_running_robot_of_an_older_commit() {
  super::assert_case("row-1-running-robot-of-an-older-commit");
}

#[test_log::test]
fn row_1_prime_landing_needs() {
  super::assert_case("row-1-prime-landing-needs");
}

#[test_log::test]
fn row_1_prime_lands_after() {
  super::assert_case("row-1-prime-lands-after");
}

#[test_log::test]
fn row_2_failed_robot() {
  super::assert_case("row-2-failed-robot");
}

#[test_log::test]
fn row_2_canceled_robot() {
  super::assert_case("row-2-canceled-robot");
}

#[test_log::test]
fn row_3_approved_since_the_failure() {
  super::assert_case("row-3-approved-since-the-failure");
}

#[test_log::test]
fn row_3_unknown_keeps_the_pull_request() {
  super::assert_case("row-3-unknown-keeps-the-pull-request");
}

#[test_log::test]
fn row_3_robot_of_the_tip_listed_before_a_canceled_older_one() {
  super::assert_case("row-3-robot-of-the-tip-listed-before-a-canceled-older-one");
}

#[test_log::test]
fn row_5_into_the_parent() {
  super::assert_case("row-5-into-the-parent");
}

#[test_log::test]
fn row_5_into_another_branch() {
  super::assert_case("row-5-into-another-branch");
}

#[test_log::test]
fn row_5_into_a_landed_branch() {
  super::assert_case("row-5-into-a-landed-branch");
}

#[test_log::test]
fn row_5_prime_another_base() {
  super::assert_case("row-5-prime-another-base");
}

#[test_log::test]
fn row_5_prime_another_base_without_review() {
  super::assert_case("row-5-prime-another-base-without-review");
}

#[test_log::test]
fn row_6_draft() {
  super::assert_case("row-6-draft");
}

#[test_log::test]
fn row_7_no_pull_request() {
  super::assert_case("row-7-no-pull-request");
}

#[test_log::test]
fn row_7_closed_pull_request() {
  super::assert_case("row-7-closed-pull-request");
}

#[test_log::test]
fn row_8_changes_requested() {
  super::assert_case("row-8-changes-requested");
}

#[test_log::test]
fn row_9_request_review() {
  super::assert_case("row-9-request-review");
}

#[test_log::test]
fn row_10_awaiting() {
  super::assert_case("row-10-awaiting");
}

#[test_log::test]
fn row_8_prime_changes_requested_unjudged() {
  super::assert_case("row-8-prime-changes-requested-unjudged");
}

#[test_log::test]
fn row_10_prime_awaiting_unjudged() {
  super::assert_case("row-10-prime-awaiting-unjudged");
}

#[test_log::test]
fn row_11_approved() {
  super::assert_case("row-11-approved");
}

#[test_log::test]
fn row_11_not_required() {
  super::assert_case("row-11-not-required");
}

#[test_log::test]
fn row_11_unknown() {
  super::assert_case("row-11-unknown");
}

#[test_log::test]
fn row_11_unavailable() {
  super::assert_case("row-11-unavailable");
}

#[test_log::test]
fn row_11_not_asked_yet() {
  super::assert_case("row-11-not-asked-yet");
}

#[test_log::test]
fn row_11_pull_requests_unlisted() {
  super::assert_case("row-11-pull-requests-unlisted");
}

#[test_log::test]
fn not_on_space_hidden() {
  super::assert_case("not-on-space-hidden");
}

#[test_log::test]
fn mirror_merges_nothing_while_github_fails() {
  super::assert_case("mirror-merges-nothing-while-github-fails");
}

#[test_log::test]
fn not_on_github_hidden() {
  super::assert_case("not-on-github-hidden");
}

#[test_log::test]
fn landed_by_content_work_left() {
  super::assert_case("landed-by-content-work-left");
}
