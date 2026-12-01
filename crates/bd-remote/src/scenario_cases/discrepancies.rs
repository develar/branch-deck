// The tests of the cases of the group `discrepancies` of crates/domain-policy/cases/, a test per case: written by
// `UPDATE_SCENARIO_CASES=1 cargo nextest run -p bd-remote -E 'test(/the_case_tests_are_the_cases/)'`

#[test_log::test]
fn push_dismisses_the_counted_approvals() {
  super::assert_case("push-dismisses-the-counted-approvals");
}

#[test_log::test]
fn skips_review_profile_of_the_api_start() {
  super::assert_case("skips-review-profile-of-the-api-start");
}

#[test_log::test]
fn retarget_before_or_after_the_push() {
  super::assert_case("retarget-before-or-after-the-push");
}

#[test_log::test]
fn pull_request_into_another_base() {
  super::assert_case("pull-request-into-another-base");
}

#[test_log::test]
fn push_over_a_moved_remote() {
  super::assert_case("push-over-a-moved-remote");
}

#[test_log::test]
fn request_review_pushes_first() {
  super::assert_case("request-review-pushes-first");
}

#[test_log::test]
fn create_pull_request_waits_for_the_mirror() {
  super::assert_case("create-pull-request-waits-for-the-mirror");
}

#[test_log::test]
fn close_the_pull_requests_a_robot_landed() {
  super::assert_case("close-the-pull-requests-a-robot-landed");
}

#[test_log::test]
fn d8_whole_stack_parent() {
  super::assert_case("d8-whole-stack-parent");
}

#[test_log::test]
fn rules_unknown_keep_the_approvals() {
  super::assert_case("rules-unknown-keep-the-approvals");
}

#[test_log::test]
fn direct_ipc_skips_the_checks() {
  super::assert_case("direct-ipc-skips-the-checks");
}

#[test_log::test]
fn pull_request_into_a_virtual_base() {
  super::assert_case("pull-request-into-a-virtual-base");
}

#[test_log::test]
fn push_over_the_commits_of_someone_else() {
  super::assert_case("push-over-the-commits-of-someone-else");
}

#[test_log::test]
fn merged_pull_request_of_the_commits() {
  super::assert_case("merged-pull-request-of-the-commits");
}

#[test_log::test]
fn review_without_an_answer() {
  super::assert_case("review-without-an-answer");
}

#[test_log::test]
fn dry_run_pushes_into_a_held_branch() {
  super::assert_case("dry-run-pushes-into-a-held-branch");
}
