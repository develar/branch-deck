use crate::no_agent::{NO_AGENT_SECONDS, has_no_agent, is_stuck, waits_for_agent};
use pretty_assertions::assert_eq;

/// Only two zeros mean that nothing can run the build
#[test]
fn a_build_has_no_agent_only_when_both_counts_are_zero() {
  let table = [
    (Some(0), Some(0), true),
    (Some(1), Some(0), false),
    (Some(0), Some(1), false),
    (None, Some(0), false),
    (Some(0), None, false),
    (None, None, false),
  ];
  for (agents, images, expected) in table {
    assert_eq!(has_no_agent(agents, images), expected, "{agents:?} agents, {images:?} images");
  }
}

/// The text of `TeamCity`, as it answered in December 2026
#[test]
fn the_wait_reason_of_a_build_without_an_agent_is_known() {
  assert!(waits_for_agent("There are no idle compatible agents which can run this build"));
  for reason in ["Build dependencies have not been built yet", "Waiting for starting agent", ""] {
    assert!(!waits_for_agent(reason), "{reason}");
  }
}

#[test]
fn a_build_is_stuck_after_ten_minutes_without_an_agent() {
  assert!(!is_stuck(100, 100 + NO_AGENT_SECONDS - 1));
  assert!(is_stuck(100, 100 + NO_AGENT_SECONDS));
  assert!(!is_stuck(200, 100), "a clock that went back");
}
