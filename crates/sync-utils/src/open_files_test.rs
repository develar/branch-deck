use super::*;
use pretty_assertions::assert_eq;

/// The target is 65536 under a higher hard limit, else the lowest of the hard limit and the most per process
#[test]
fn the_target_is_the_open_files_limit_or_the_lower_hard_limit() {
  assert_eq!(target(u64::MAX, u64::MAX), OPEN_FILES);
  assert_eq!(target(10_240, u64::MAX), 10_240);
  assert_eq!(target(u64::MAX, 24_576), 24_576);
}

/// The soft limit after the raise is the one the process has, at least the target (a higher one stays); Windows has
/// none to raise
#[test]
fn the_soft_open_files_limit_goes_up_to_the_target_or_the_hard_limit() {
  let raised = raise_open_files().expect("the limit");
  #[cfg(unix)]
  {
    let (soft, hard) = platform::limits().expect("the limits");
    assert_eq!(raised, soft);
    assert!(soft >= target(hard, platform::max_files_per_process()), "{soft} of {hard}");
  }
  #[cfg(windows)]
  assert_eq!(raised, u64::MAX);
}
