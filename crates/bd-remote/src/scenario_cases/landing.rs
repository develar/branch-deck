// The tests of the cases of the group `landing` of crates/domain-policy/cases/, a test per case: written by
// `UPDATE_SCENARIO_CASES=1 cargo nextest run -p bd-remote -E 'test(/the_case_tests_are_the_cases/)'`

#[test_log::test]
fn robot_on_the_remote_branch_rebuilt_on_a_newer_baseline() {
  super::assert_case("robot-on-the-remote-branch-rebuilt-on-a-newer-baseline");
}

#[test_log::test]
fn rebuilt_on_a_newer_baseline_pushes_before_the_start() {
  super::assert_case("rebuilt-on-a-newer-baseline-pushes-before-the-start");
}

#[test_log::test]
fn rebuilt_on_a_newer_baseline_held_by_a_child_dry_runs_without_a_push() {
  super::assert_case("rebuilt-on-a-newer-baseline-held-by-a-child-dry-runs-without-a-push");
}

#[test_log::test]
fn rebuilt_on_a_newer_baseline_pushes_the_branch_not_its_parent() {
  super::assert_case("rebuilt-on-a-newer-baseline-pushes-the-branch-not-its-parent");
}

#[test_log::test]
fn rebuilt_on_a_newer_baseline_into_an_approved_pull_request_dismissing_reviews() {
  super::assert_case("rebuilt-on-a-newer-baseline-into-an-approved-pull-request-dismissing-reviews");
}

#[test_log::test]
fn robot_of_a_branch_built_on_it_before_the_ancestor() {
  super::assert_case("robot-of-a-branch-built-on-it-before-the-ancestor");
}

#[test_log::test]
fn older_robot_with_a_push_needed() {
  super::assert_case("older-robot-with-a-push-needed");
}

#[test_log::test]
fn older_robot_with_a_push_needed_canceled() {
  super::assert_case("older-robot-with-a-push-needed-canceled");
}

#[test_log::test]
fn older_robot_without_a_push() {
  super::assert_case("older-robot-without-a-push");
}

#[test_log::test]
fn whole_stack_holds_a_parked_member() {
  super::assert_case("whole-stack-holds-a-parked-member");
}

#[test_log::test]
fn remote_behind() {
  super::assert_case("remote-behind");
}

#[test_log::test]
fn retarget_of_a_pushed_along_ancestor() {
  super::assert_case("retarget-of-a-pushed-along-ancestor");
}

#[test_log::test]
fn missing_declaration_allowed() {
  super::assert_case("missing-declaration-allowed");
}

#[test_log::test]
fn declared_need_refuses_the_start() {
  super::assert_case("declared-need-refuses-the-start");
}

#[test_log::test]
fn declared_need_allowed() {
  super::assert_case("declared-need-allowed");
}

#[test_log::test]
fn declared_need_on_the_push_route() {
  super::assert_case("declared-need-on-the-push-route");
}

#[test_log::test]
fn dangling_reference_removed() {
  super::assert_case("dangling-reference-removed");
}

#[test_log::test]
fn dangling_reference_changed() {
  super::assert_case("dangling-reference-changed");
}

#[test_log::test]
fn dangling_reference_allowed() {
  super::assert_case("dangling-reference-allowed");
}

#[test_log::test]
fn dry_run_over_a_running_safe_push_of_an_older_commit() {
  super::assert_case("dry-run-over-a-running-safe-push-of-an-older-commit");
}

#[test_log::test]
fn dry_run_while_a_safe_push_of_a_child_lands_the_branch() {
  super::assert_case("dry-run-while-a-safe-push-of-a-child-lands-the-branch");
}

#[test_log::test]
fn safe_push_kept_beside_a_robot_of_a_branch_built_on_it() {
  super::assert_case("safe-push-kept-beside-a-robot-of-a-branch-built-on-it");
}

#[test_log::test]
fn merged_robot_of_the_remote_branch_with_a_commit_added_since() {
  super::assert_case("merged-robot-of-the-remote-branch-with-a-commit-added-since");
}

#[test_log::test]
fn robot_of_the_whole_stack_and_of_a_branch_built_on_the_root() {
  super::assert_case("robot-of-the-whole-stack-and-of-a-branch-built-on-the-root");
}

#[test_log::test]
fn safe_push_of_a_branch_marked_for_a_review_after_landing() {
  super::assert_case("safe-push-of-a-branch-marked-for-a-review-after-landing");
}

#[test_log::test]
fn safe_push_of_a_child_lands_a_parent_marked_for_a_review_after_landing() {
  super::assert_case("safe-push-of-a-child-lands-a-parent-marked-for-a-review-after-landing");
}
