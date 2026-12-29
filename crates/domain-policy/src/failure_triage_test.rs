use crate::failure_triage::{
  BROKEN_CONFIGURATION_BRANCHES, FailedBuildProblem, FailedTest, History, HistoryRun, Silent, Verdict, Wake, history_of, is_environment_error, triage_build, triage_test,
};
use pretty_assertions::assert_eq;

const ROBOT: &str = "refs/patronus/jane-doe-5b618e83-4554-4683-9333-91e5594da5e9/checks";

const fn clean(runs: usize) -> History {
  History {
    runs,
    branches: 0,
    baseline_failures: 0,
    baseline_broken: false,
  }
}

const fn elsewhere(branches: usize, baseline_failures: usize, baseline_broken: bool) -> History {
  History {
    runs: 290,
    branches,
    baseline_failures,
    baseline_broken,
  }
}

/// The table of the rule: the history, the error, the retry
#[test]
fn a_failed_test_wakes_when_only_this_branch_can_have_broken_it() {
  let assertion = "java.lang.AssertionError: expected true\n\tat com.intellij.FooTest.testBar(FooTest.java:10)";
  let download = "org.gradle.Failure: Could not install Gradle distribution\nCaused by: java.net.SocketTimeoutException: Read timed out";
  let one_branch = elsewhere(1, 0, false);
  let master_once = elsewhere(0, 1, false);
  let master_broken = elsewhere(3, 2, true);
  let only_failures = History {
    runs: 2,
    ..elsewhere(2, 0, false)
  };
  let table = [
    ("fails nowhere else", Some(clean(290)), assertion, false, Verdict::Wake(Wake::OnlyHere { runs: 290 })),
    ("a new test", Some(clean(0)), assertion, false, Verdict::Wake(Wake::LittleHistory { runs: 0 })),
    ("the history does not answer", None, assertion, false, Verdict::Wake(Wake::NoHistory)),
    (
      "fails on another branch",
      Some(one_branch),
      assertion,
      false,
      Verdict::Silent(Silent::Elsewhere(one_branch)),
    ),
    ("fails in master", Some(master_once), assertion, false, Verdict::Silent(Silent::Elsewhere(master_once))),
    (
      "an exception listed as a test",
      Some(only_failures),
      assertion,
      false,
      Verdict::Silent(Silent::Elsewhere(only_failures)),
    ),
    ("the machine failed", Some(clean(290)), download, false, Verdict::Silent(Silent::Environment)),
    ("the machine failed on the retry too", Some(clean(290)), download, true, Verdict::Wake(Wake::Again)),
    ("fails elsewhere, and on the retry", Some(one_branch), assertion, true, Verdict::Wake(Wake::Again)),
    (
      "broken in master, and on the retry",
      Some(master_broken),
      assertion,
      true,
      Verdict::Silent(Silent::BaselineBroken(master_broken)),
    ),
  ];
  for (name, history, error, again, expected) in table {
    let verdict = triage_test(FailedTest {
      history,
      error: Some(error),
      again,
    });
    assert_eq!(verdict, expected, "{name}");
  }
  let unread = triage_test(FailedTest {
    history: Some(clean(290)),
    error: None,
    again: false,
  });
  assert_eq!(unread, Verdict::Wake(Wake::OnlyHere { runs: 290 }), "an error that can't be read holds nothing back");
}

/// The error is judged by what it says first, not by the output of the test below it
#[test]
fn an_error_of_the_machine_is_told_by_its_first_lines() {
  assert!(is_environment_error("java.util.concurrent.TimeoutException: no row"));
  assert!(is_environment_error("java.lang.AssertionError: Thread leaked: Thread[#45]"));
  assert!(!is_environment_error("expected:<[class A]> but was:<[]>"));
  let output_below = format!("java.lang.AssertionError: no\n{}INFO request timed out", "  line of the output\n".repeat(6));
  assert!(!is_environment_error(&output_below));
  assert!(!is_environment_error(
    "java.lang.AssertionError: no\n\tat com.intellij.TimeoutUtil.sleep(TimeoutUtil.java:1)"
  ));
}

/// The runs of the same owner are the change itself, and master is not one of the branches
#[test]
fn the_history_leaves_out_the_robots_of_the_owner() {
  let run = |build, branch, failed| HistoryRun {
    build,
    branch: Some(branch),
    baseline: branch == "refs/heads/master",
    failed,
  };
  let runs = [
    run(1, "refs/heads/master", true),
    run(9, "refs/heads/master", false),
    run(2, ROBOT, true),
    run(3, "refs/patronus/jane-doe-a7c275f6-53f0-40a1-a0c1-98c9c87c2c99/checks", true),
    run(4, "refs/patronus/john-doe-a7c275f6-53f0-40a1-a0c1-98c9c87c2c99/checks", true),
    run(5, "refs/patronus/john-doe-a7c275f6-53f0-40a1-a0c1-98c9c87c2c99/checks", true),
    run(6, "refs/heads/feature", false),
  ];
  assert_eq!(
    history_of(runs, ROBOT),
    History {
      runs: 5,
      branches: 1,
      baseline_failures: 1,
      baseline_broken: false
    }
  );

  // the robots of an application have no owner in their branch
  let application = "refs/patronus/a7c275f6-53f0-40a1-a0c1-98c9c87c2c99/checks";
  assert_eq!(history_of(runs, application).branches, 3);
  assert_eq!(history_of([run(7, application, true)], application), History::default());
}

/// The problems of a build: only the code wakes at once
#[test]
fn a_failed_build_wakes_for_a_compilation_and_for_a_problem_that_stays() {
  let compile = "Compilation error: Action \"JvmCompile\" failed to execute.";
  let table = [
    ("compilation", "TC_COMPILATION_ERROR", compile, Some(3), false, Verdict::Wake(Wake::Compilation)),
    (
      "compilation, history unread",
      "TC_COMPILATION_ERROR",
      compile,
      None,
      false,
      Verdict::Wake(Wake::Compilation),
    ),
    (
      "the configuration is broken for everyone",
      "TC_COMPILATION_ERROR",
      compile,
      Some(BROKEN_CONFIGURATION_BRANCHES),
      false,
      Verdict::Silent(Silent::ConfigurationBroken {
        branches: BROKEN_CONFIGURATION_BRANCHES,
      }),
    ),
    (
      "compilation on the retry too",
      "TC_COMPILATION_ERROR",
      compile,
      Some(29),
      true,
      Verdict::Wake(Wake::Compilation),
    ),
    (
      "a test runner that died",
      "TC_COMPILATION_ERROR",
      "Compilation error: Action \"TestRunner\" failed to execute.",
      Some(0),
      false,
      Verdict::Silent(Silent::FirstProblem),
    ),
    ("an exit code", "TC_EXIT_CODE", "exit code 1", None, false, Verdict::Silent(Silent::FirstProblem)),
    ("an exit code on the retry too", "TC_EXIT_CODE", "exit code 1", None, true, Verdict::Wake(Wake::Again)),
    ("the checkout", "UPDATE_SOURCES", "", None, true, Verdict::Silent(Silent::NotTheCode)),
    ("a build it needs", "SNAPSHOT_DEPENDENCY_ERROR", "", None, true, Verdict::Silent(Silent::NotTheCode)),
    ("the failed tests say it", "TC_FAILED_TESTS", "", None, true, Verdict::Silent(Silent::NotTheCode)),
  ];
  for (name, kind, details, broken_on, again, expected) in table {
    let verdict = triage_build(FailedBuildProblem { kind, details, broken_on, again });
    assert_eq!(verdict, expected, "{name}");
  }
}
