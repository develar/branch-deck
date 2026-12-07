// The tests of the cases of the group `modes-and-routes` of crates/domain-policy/cases/, a test per case: written by
// `UPDATE_SCENARIO_CASES=1 cargo nextest run -p bd-remote -E 'test(/the_case_tests_are_the_cases/)'`

#[test_log::test]
fn push_to_master_of_a_piece() {
  super::assert_case("push-to-master-of-a-piece");
}

#[test_log::test]
fn push_to_master_of_a_stacked_piece_asks_for_the_checks() {
  super::assert_case("push-to-master-of-a-stacked-piece-asks-for-the-checks");
}

#[test_log::test]
fn push_to_master_of_the_whole_stack() {
  super::assert_case("push-to-master-of-the-whole-stack");
}

#[test_log::test]
fn push_to_master_refused_below_write_access() {
  super::assert_case("push-to-master-refused-below-write-access");
}

#[test_log::test]
fn push_to_master_asks_for_the_required_status_checks() {
  super::assert_case("push-to-master-asks-for-the-required-status-checks");
}

#[test_log::test]
fn push_to_master_after_a_fetch_updates_first() {
  super::assert_case("push-to-master-after-a-fetch-updates-first");
}

#[test_log::test]
fn merge_of_a_clean_pull_request() {
  super::assert_case("merge-of-a-clean-pull-request");
}

#[test_log::test]
fn auto_merge_while_the_required_checks_run() {
  super::assert_case("auto-merge-while-the-required-checks-run");
}

#[test_log::test]
fn auto_merge_enabled() {
  super::assert_case("auto-merge-enabled");
}

#[test_log::test]
fn merge_held_for_approvals() {
  super::assert_case("merge-held-for-approvals");
}

#[test_log::test]
fn merge_without_a_pull_request() {
  super::assert_case("merge-without-a-pull-request");
}

#[test_log::test]
fn merge_after_a_merge_into_a_parent_branch() {
  super::assert_case("merge-after-a-merge-into-a-parent-branch");
}

#[test_log::test]
fn safe_push_via_api() {
  super::assert_case("safe-push-via-api");
}

#[test_log::test]
fn dry_run_via_api() {
  super::assert_case("dry-run-via-api");
}

#[test_log::test]
fn dry_run_skips_missing_approvals() {
  super::assert_case("dry-run-skips-missing-approvals");
}

#[test_log::test]
fn dry_run_from_draft_pull_request() {
  super::assert_case("dry-run-from-draft-pull-request");
}

#[test_log::test]
fn dry_run_beside_pull_request_into_other_base() {
  super::assert_case("dry-run-beside-pull-request-into-other-base");
}

#[test_log::test]
fn safe_push_from_pull_request_comment() {
  super::assert_case("safe-push-from-pull-request-comment");
}

#[test_log::test]
fn pull_request_profile_goes_through_the_api() {
  super::assert_case("pull-request-profile-goes-through-the-api");
}

#[test_log::test]
fn unprotected_target() {
  super::assert_case("unprotected-target");
}
