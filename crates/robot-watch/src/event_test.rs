use crate::event::{EndStatus, Failure, Happened, RobotName, error_lines, message};
use pretty_assertions::assert_eq;

/// What an error says, not where: no stack trace, no empty line, no endless one
#[test]
fn an_error_is_its_first_lines() {
  assert_eq!(error_lines("\n  boom\n\n\tat Foo.bar(Foo.java:1)\nCaused by: x"), ["boom"]);
  assert_eq!(error_lines("a\nb\nc\nd"), ["a", "b", "c"]);
  assert_eq!(error_lines(&"ё".repeat(300))[0].chars().count(), 101);
}

/// A robot that ended says how, and leaves out what to do with a running one
#[test]
fn the_message_of_an_ended_robot_says_how_it_ended() {
  let robot = RobotName {
    name: "IJPL-1 Fix",
    url: "https://patronus/robot/1",
  };
  let failure = Happened::TestFailed {
    failure: Failure {
      name: "(IdeException\n  FooTest)".to_string(),
      url: "https://ci/build/1".to_string(),
      why: "the retry failed too".to_string(),
      error: Vec::new(),
    },
  };
  let ended = |status, problems: &[&str]| Happened::Ended {
    status,
    problems: problems.iter().map(ToString::to_string).collect(),
  };
  assert_eq!(
    message(robot, &[failure, ended(EndStatus::Failure, &["Checks failed"])], 1),
    "The Patronus robot \"IJPL-1 Fix\" failed: https://patronus/robot/1\n\
     - Checks failed\n\
     Failed test: (IdeException FooTest) (the retry failed too)\n  https://ci/build/1\n\
     1 other failure looked flaky or broken elsewhere (`silent`)."
  );
  assert_eq!(
    message(robot, &[ended(EndStatus::Canceled, &[])], 0),
    "The Patronus robot \"IJPL-1 Fix\" was cancelled: https://patronus/robot/1"
  );
}
