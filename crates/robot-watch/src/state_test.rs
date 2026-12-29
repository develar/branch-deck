use crate::state::{Decision, StateDir, WatchState};
use pretty_assertions::assert_eq;
use std::time::{Duration, SystemTime};
use tempfile::TempDir;

/// Each event has a state of its own, so an older one tells its event again; those of a week ago go
#[test]
fn every_state_is_a_new_file_and_the_old_ones_go() {
  let home = TempDir::new().unwrap();
  let states = StateDir::of_home(home.path());
  let state = WatchState {
    failing: true,
    ..WatchState::new("robot".to_string())
  };
  let first = states.save(&state).unwrap();
  let file = std::fs::File::options().write(true).open(&first).unwrap();
  file.set_modified(SystemTime::now() - Duration::from_hours(8 * 24)).unwrap();
  drop(file);
  let second = states.save(&state).unwrap();
  assert!(!first.exists() && second != first);
  assert_eq!(WatchState::load(&second, "robot"), Ok(state));

  let other = WatchState::load(&second, "other").unwrap_err();
  assert!(other.ends_with("is of the robot robot, not of other"), "{other}");
  assert!(WatchState::load(&first, "robot").unwrap_err().starts_with("Cannot read the state of the wait"));
}

/// The numbers of every decision stay for the tuning of the rule
#[test]
fn the_decisions_are_logged_one_per_line() {
  let home = TempDir::new().unwrap();
  let states = StateDir::of_home(home.path());
  let decision = Decision {
    at: 1,
    robot: "robot",
    what: "FooTest",
    builds: &[7],
    wake: true,
    why: "the retry failed too",
  };
  states.log_decision(&decision);
  states.log_decision(&decision);
  let log = std::fs::read_to_string(home.path().join(".branch-deck/robot-watch/decisions.jsonl")).unwrap();
  let line = r#"{"at":1,"robot":"robot","what":"FooTest","builds":[7],"wake":true,"why":"the retry failed too"}"#;
  assert_eq!(log, format!("{line}\n{line}\n"));
}
