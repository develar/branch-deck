// The tests of the cases of the group `profiles` of crates/domain-policy/cases/, a test per case: written by
// `UPDATE_SCENARIO_CASES=1 cargo nextest run -p bd-remote -E 'test(/the_case_tests_are_the_cases/)'`

#[test_log::test]
fn default_checks() {
  super::assert_case("default-checks");
}

#[test_log::test]
fn last_robot_profile() {
  super::assert_case("last-robot-profile");
}

#[test_log::test]
fn last_robot_profile_from_the_list() {
  super::assert_case("last-robot-profile-from-the-list");
}

#[test_log::test]
fn chosen_profile() {
  super::assert_case("chosen-profile");
}

#[test_log::test]
fn none_drops_the_last_robot_profile() {
  super::assert_case("none-drops-the-last-robot-profile");
}

#[test_log::test]
fn emergency_profile_refused() {
  super::assert_case("emergency-profile-refused");
}
