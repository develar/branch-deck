// The tests of the cases of the group `stack-and-whole-stack` of crates/domain-policy/cases/, a test per case: written by
// `UPDATE_SCENARIO_CASES=1 cargo nextest run -p bd-remote -E 'test(/the_case_tests_are_the_cases/)'`

#[test_log::test]
fn stacked_own_pull_request_awaiting() {
  super::assert_case("stacked-own-pull-request-awaiting");
}

#[test_log::test]
fn stacked_parent_failed() {
  super::assert_case("stacked-parent-failed");
}

#[test_log::test]
fn stacked_blocked_safe_push_runs() {
  super::assert_case("stacked-blocked-safe-push-runs");
}

#[test_log::test]
fn stacked_parent_conflict_landed_by_child() {
  super::assert_case("stacked-parent-conflict-landed-by-child");
}

#[test_log::test]
fn stacked_built_on_parked() {
  super::assert_case("stacked-built-on-parked");
}

#[test_log::test]
fn stacked_robot_lands_an_ancestor() {
  super::assert_case("stacked-robot-lands-an-ancestor");
}

#[test_log::test]
fn stacked_dry_run_beside_an_ancestor_robot() {
  super::assert_case("stacked-dry-run-beside-an-ancestor-robot");
}

#[test_log::test]
fn row_2_waits_for_the_earlier_piece() {
  super::assert_case("row-2-waits-for-the-earlier-piece");
}

#[test_log::test]
fn landed_with_a_branch_built_on_it() {
  super::assert_case("landed-with-a-branch-built-on-it");
}

#[test_log::test]
fn landed_with_the_whole_stack() {
  super::assert_case("landed-with-the-whole-stack");
}

#[test_log::test]
fn row_7_piece_of_a_whole_stack_whose_pull_request_is_open() {
  super::assert_case("row-7-piece-of-a-whole-stack-whose-pull-request-is-open");
}

#[test_log::test]
fn whole_stack_built() {
  super::assert_case("whole-stack-built");
}

#[test_log::test]
fn whole_stack_root_own_start() {
  super::assert_case("whole-stack-root-own-start");
}

#[test_log::test]
fn whole_stack_needs_a_branch_outside_it() {
  super::assert_case("whole-stack-needs-a-branch-outside-it");
}

#[test_log::test]
fn whole_stack_lands_after() {
  super::assert_case("whole-stack-lands-after");
}

#[test_log::test]
fn whole_stack_needs_a_failed_branch() {
  super::assert_case("whole-stack-needs-a-failed-branch");
}

#[test_log::test]
fn whole_stack_need_of_a_branch_of_it() {
  super::assert_case("whole-stack-need-of-a-branch-of-it");
}

#[test_log::test]
fn stack_need_of_a_branch_built_on_it() {
  super::assert_case("stack-need-of-a-branch-built-on-it");
}

#[test_log::test]
fn whole_stack_need_of_a_sibling() {
  super::assert_case("whole-stack-need-of-a-sibling");
}

#[test_log::test]
fn whole_stack_merged_robot_of_an_earlier_stack_branch() {
  super::assert_case("whole-stack-merged-robot-of-an-earlier-stack-branch");
}

#[test_log::test]
fn whole_stack_conflict() {
  super::assert_case("whole-stack-conflict");
}

#[test_log::test]
fn whole_stack_not_built() {
  super::assert_case("whole-stack-not-built");
}

#[test_log::test]
fn whole_stack_lands_the_rest() {
  super::assert_case("whole-stack-lands-the-rest");
}

#[test_log::test]
fn whole_stack_all_landed() {
  super::assert_case("whole-stack-all-landed");
}

#[test_log::test]
fn whole_stack_straight_chain() {
  super::assert_case("whole-stack-straight-chain");
}
