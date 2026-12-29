use crate::event::{EndStatus, Happened, WatchEvent};
use crate::source::{ReadCause, ReadError, Sources};
use crate::state::{StateDir, WatchState};
use crate::watch::{Clock, GATHER, PAUSE, Progress, Wait};
use patronus::client::PatronusClient;
use patronus::fake_patronus::{FakePatronus, robot_json, start_fake};
use patronus::token::find_token;
use pretty_assertions::assert_eq;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tempfile::TempDir;
use test_utils::fake_executable::{fake_executable, shell_path};
use tokio::runtime::Runtime;

const ROBOT: &str = "5b618e83-4554-4683-9333-91e5594da5e9";
const BRANCH: &str = "refs/patronus/jane-doe-5b618e83-4554-4683-9333-91e5594da5e9/checks";
const SECOND_OF_THE_OWNER: &str = "refs/patronus/jane-doe-a7c275f6-53f0-40a1-a0c1-98c9c87c2c99/checks";

/// A `teamcity` signed in to `ci.example` that answers each question from the file of its kind in its directory, `{}`
/// without one; the history of a test only from its file
const TEAMCITY: &str = r#"dir='@DIR@'
if [ "$1" = auth ]; then echo '{"server": "https://ci.example", "status": "authenticated"}'; exit 0; fi
if [ -f "$dir/signed-out" ]; then echo "Error: denied" >&2; echo "Tip: Run 'teamcity auth login' to re-authenticate" >&2; exit 1; fi
if [ -f "$dir/down" ]; then echo "Error: no answer" >&2; exit 1; fi
id=$(printf %s "$2" | sed 's/^[^0-9]*\([0-9]*\).*/\1/')
case "$2" in
  *'fields=branchName') echo '{"branchName": "@BRANCH@"}'; exit 0;;
  */testOccurrences'?locator=build:'*) file="failed-$id";;
  */testOccurrences'?locator=test:(item'*) file=passed;;
  */testOccurrences'?locator=test:(id'*) file="history-$id"; [ -f "$dir/$file" ] || exit 1;;
  */testOccurrences/*) file="error";;
  */builds'?locator=buildType'*) file=configuration;;
  */builds'?locator=defaultFilter:false,state:queued'*) file=queued;;
  */builds'?locator=defaultFilter'*) file=builds;;
  */buildQueue/*) file="runners-$id";;
esac
if [ -f "$dir/$file" ]; then cat "$dir/$file"; else echo '{}'; fi"#;

/// A robot with one check, whose attempts and builds the test moves
struct Fixture {
  runtime: Runtime,
  fake: Arc<FakePatronus>,
  client: PatronusClient,
  dir: TempDir,
  /// Always a path: None looks up the CLI of this machine
  teamcity: Option<PathBuf>,
}

impl Fixture {
  fn new() -> Self {
    let runtime = Runtime::new().unwrap();
    let (fake, client) = runtime.block_on(start_fake());
    let dir = TempDir::new().unwrap();
    let script = TEAMCITY.replace("@DIR@", &shell_path(dir.path())).replace("@BRANCH@", BRANCH);
    let teamcity = fake_executable(dir.path(), "teamcity", &script);
    let fixture = Self {
      runtime,
      fake,
      client: client.with_retry_delay(Duration::ZERO),
      dir,
      teamcity: Some(teamcity),
    };
    fixture.robot("RUNNING");
    fixture.attempts(&["RUNNING"]);
    fixture
  }

  fn robot(&self, status: &str) {
    let robot = robot_json(ROBOT, status, "feature", "2026-12-29T10:00:00Z");
    self.fake.details.lock().unwrap().insert(ROBOT.to_string(), robot);
  }

  /// The check with these attempts, whose builds are 100, 101, …
  fn attempts(&self, statuses: &[&str]) {
    let attempts: Vec<Value> = statuses
      .iter()
      .enumerate()
      .map(|(number, status)| {
        let build = 100 + number;
        json!({"id": format!("a{number}"), "number": number, "buildId": build.to_string(), "buildUrl": format!("https://ci.example/build/{build}"), "status": status})
      })
      .collect();
    let status = statuses.last().unwrap();
    let check = json!([{"name": "Aggregator", "buildConfigurationName": "Aggregator", "status": status, "attempts": attempts}]);
    self.fake.checks.lock().unwrap().insert(ROBOT.to_string(), check);
  }

  /// The tests that Patronus counts in an attempt
  fn counted(&self, attempt: &str, names: &[&str]) {
    let tests: Vec<Value> = names.iter().map(|name| json!({"name": name, "buildId": "1", "testId": "1", "testRunId": "1"})).collect();
    let builds = json!([{"buildId": "1", "buildConfigurationName": "Tests", "failedTests": tests}]);
    self.fake.attempt_builds.lock().unwrap().insert(attempt.to_string(), builds);
  }

  fn answer(&self, file: &str, answer: &Value) {
    std::fs::write(self.dir.path().join(file), answer.to_string()).unwrap();
  }

  /// The failed tests of a check's build: the id of the test and the build it ran in
  fn failed(&self, build: u64, tests: &[(u64, u64)]) {
    self.answer(&format!("failed-{build}"), &runs(tests));
  }

  /// The runs of a test on other branches: the branch and whether it failed
  fn history(&self, test: u64, failed_on: &[&str]) {
    let passed = (0..30).map(|build| json!({"status": "SUCCESS", "build": {"id": build, "branchName": "refs/heads/other"}}));
    let failed = failed_on
      .iter()
      .enumerate()
      .map(|(index, branch)| json!({"status": "FAILURE", "build": {"id": 50 + index, "branchName": branch, "defaultBranch": *branch == "refs/heads/master"}}));
    self.answer(&format!("history-{test}"), &json!({"testOccurrence": passed.chain(failed).collect::<Vec<_>>()}));
  }

  fn error(&self, details: &str) {
    self.answer("error", &json!({"details": details}));
  }

  fn wait(&self, state: WatchState, clock: &mut TestClock<'_>) -> (Result<WatchEvent, ReadError>, Vec<Progress>) {
    let sources = Sources::new(self.client.clone(), || find_token(None, Some("token".to_string()), 0), self.teamcity.clone());
    let mut progress = Vec::new();
    let event = Wait {
      sources: &sources,
      states: &StateDir::of_home(self.dir.path()),
      runtime: &self.runtime,
      clock,
      next: &|after: &Path| format!("watch --after {}", after.display()),
      progress: &mut |said| progress.push(said),
    }
    .run(state);
    (event, progress)
  }

  /// The wait from the start, `step` moving the robot at each pause
  fn waited(&self, step: &mut dyn FnMut(usize)) -> (WatchEvent, TestTimes) {
    self.waited_from(WatchState::new(ROBOT.to_string()), step)
  }

  fn waited_from(&self, state: WatchState, step: &mut dyn FnMut(usize)) -> (WatchEvent, TestTimes) {
    let mut clock = TestClock {
      now: 1000,
      pauses: Vec::new(),
      step,
    };
    let (event, _) = self.wait(state, &mut clock);
    (event.unwrap(), clock.pauses)
  }

  fn state_of(event: &WatchEvent) -> WatchState {
    WatchState::load(event.after.as_ref().unwrap(), ROBOT).unwrap()
  }
}

type TestTimes = Vec<Duration>;

struct TestClock<'a> {
  now: u64,
  pauses: TestTimes,
  step: &'a mut dyn FnMut(usize),
}

impl Clock for TestClock<'_> {
  fn now(&self) -> u64 {
    self.now
  }

  fn pause(&mut self, duration: Duration) {
    self.now += duration.as_secs();
    self.pauses.push(duration);
    assert!(self.pauses.len() < 50, "the wait does not end");
    (self.step)(self.pauses.len());
  }
}

fn runs(tests: &[(u64, u64)]) -> Value {
  let tests: Vec<Value> = tests
    .iter()
    .map(|(test, build)| {
      json!({"id": format!("build:(id:{build}),id:{test}"), "name": format!("FooTest.test{test}"), "test": {"id": test.to_string()}, "build": {"id": build, "buildTypeId": "Tests_1"}})
    })
    .collect();
  json!({"testOccurrence": tests})
}

const fn no_step(_: usize) {}

fn names(event: &WatchEvent) -> Vec<(&str, &str)> {
  event
    .events
    .iter()
    .map(|event| match event {
      Happened::TestFailed { failure } => ("test", failure.name.as_str()),
      Happened::BuildFailed { failure } => ("build", failure.name.as_str()),
      Happened::CheckFailed { failure } => ("check", failure.name.as_str()),
      Happened::NoAgent { name, .. } => ("no agent", name.as_str()),
      Happened::NoLongerFails { name, .. } => ("gone", name.as_str()),
      Happened::CannotSucceed { .. } => ("cannot succeed", ""),
      Happened::Ended { .. } => ("ended", ""),
    })
    .collect()
}

/// The point of it all: a test the change broke wakes while the check still runs, with why, its error and its build
#[test]
fn a_test_that_fails_nowhere_else_ends_the_wait_while_the_robot_runs() {
  let fixture = Fixture::new();
  fixture.failed(100, &[(1, 200)]);
  // the earlier robot of the owner ran the same broken change
  fixture.history(1, &[SECOND_OF_THE_OWNER, BRANCH]);
  fixture.error("java.lang.AssertionError: expected true\n\tat com.intellij.FooTest.test1(FooTest.java:10)");

  let (event, pauses) = fixture.waited(&mut no_step);
  assert_eq!(names(&event), [("test", "FooTest.test1")]);
  assert_eq!(pauses, [GATHER], "the failures of the next minutes come along");
  assert_eq!(
    event.message,
    format!(
      "The Patronus robot \"IJPL-1 fix the cache\" still runs: {}\n\
       Failed test: FooTest.test1 (fails on no other branch in 30 runs)\n  \
       java.lang.AssertionError: expected true\n  \
       https://ci.example/build/200\n\
       Start the fix now. When it is ready, propose to the user to cancel this robot and to start a new one.",
      fixture.client.robot_url(ROBOT)
    )
  );
  assert_eq!(event.next.as_deref(), Some(format!("watch --after {}", event.after.as_ref().unwrap().display()).as_str()));
}

/// The next wait goes on from the state: the told test is not told again, but that it passed on the retry is. The state
/// before tells it again, for a message that got lost
#[test]
fn a_failure_is_told_once_and_that_it_passed_on_the_retry_too() {
  let fixture = Fixture::new();
  fixture.failed(100, &[(1, 200)]);
  fixture.history(1, &[]);
  let (event, _) = fixture.waited(&mut no_step);

  fixture.counted("a0", &["FooTest.test1"]);
  let (second, _) = fixture.waited_from(Fixture::state_of(&event), &mut |pause| match pause {
    1 => fixture.attempts(&["FAILURE", "RUNNING"]),
    2 => fixture.answer("passed", &runs(&[(1, 201)])),
    _ => panic!("the test passed"),
  });
  assert_eq!(names(&second), [("gone", "FooTest.test1")]);
  assert!(second.message.contains("FooTest.test1: it passed on the retry. Stop the work on it."), "{}", second.message);

  let (last, _) = fixture.waited_from(Fixture::state_of(&second), &mut |_| fixture.robot("SUCCESS"));
  assert_eq!(names(&last), [("ended", "")]);
  assert_eq!((last.after, last.next), (None, None), "nothing is left to wait for");

  std::fs::remove_file(fixture.dir.path().join("passed")).unwrap();
  let (again, _) = fixture.waited(&mut |_| {
    fixture.robot("RUNNING");
    fixture.attempts(&["RUNNING"]);
  });
  assert_eq!(names(&again), [("ended", "")], "a robot that succeeded has nothing to fix");
}

/// A wait that starts late finds the failure and its passed retry at once, and wakes for neither
#[test]
fn a_test_that_passed_on_the_retry_before_the_wait_is_not_told() {
  let fixture = Fixture::new();
  fixture.attempts(&["FAILURE", "RUNNING"]);
  fixture.counted("a0", &["FooTest.test1", "FooTest.test2"]);
  fixture.failed(100, &[(1, 200), (2, 200)]);
  fixture.history(1, &[]);
  fixture.history(2, &[]);
  fixture.answer("passed", &runs(&[(1, 201), (2, 199)]));
  let (event, _) = fixture.waited(&mut no_step);
  assert_eq!(names(&event), [("test", "FooTest.test2")], "an older run that passed says nothing");
  assert_eq!((event.silent[0].name.as_str(), event.silent[0].why.as_str()), ("FooTest.test1", "it passed on the retry"));
}

/// A test that others break too waits for the retry, and stays silent when master is broken
#[test]
fn a_test_that_fails_elsewhere_wakes_only_on_the_retry() {
  let fixture = Fixture::new();
  fixture.failed(100, &[(1, 200), (2, 200)]);
  fixture.history(1, &["refs/heads/feature"]);
  fixture.history(2, &["refs/heads/master"]);
  fixture.counted("a0", &["FooTest.test1", "FooTest.test2"]);
  let (event, pauses) = fixture.waited(&mut |pause| {
    if pause == 3 {
      fixture.attempts(&["FAILURE", "RUNNING"]);
      fixture.failed(101, &[(1, 201), (2, 201)]);
    }
  });
  assert_eq!(names(&event), [("test", "FooTest.test1")]);
  assert_eq!(pauses, [PAUSE, PAUSE, PAUSE, GATHER]);
  assert!(event.message.contains("the retry failed too"), "{}", event.message);
  assert_eq!(event.silent[0].name, "FooTest.test2");
  assert_eq!(event.silent[0].why, "fails in master (1), in 31 runs, and its last run in master failed");
}

/// An error of the machine waits for the retry as well
#[test]
fn an_error_of_the_machine_stays_silent_until_the_robot_ends() {
  let fixture = Fixture::new();
  fixture.failed(100, &[(1, 200)]);
  fixture.history(1, &[]);
  fixture.error("java.net.SocketTimeoutException: Read timed out");
  let (event, _) = fixture.waited(&mut |pause| {
    if pause == 2 {
      fixture.robot("FAILURE");
    }
  });
  assert_eq!(
    event.events,
    [Happened::Ended {
      status: EndStatus::Failure,
      problems: vec!["Changes require review approval".to_string()]
    }]
  );
  assert_eq!(event.silent[0].why, "the error is of the machine, the network or the time; waits for the retry");
}

/// No history: the failure wakes and says that it is not checked
#[test]
fn a_test_without_a_history_wakes_and_says_so() {
  let fixture = Fixture::new();
  fixture.failed(100, &[(1, 200), (2, 200)]);
  fixture.answer("history-2", &json!({}));
  let (event, _) = fixture.waited(&mut no_step);
  assert_eq!(names(&event), [("test", "FooTest.test1"), ("test", "FooTest.test2")]);
  assert!(
    event.message.contains("FooTest.test1 (not checked: TeamCity did not give its history)"),
    "{}",
    event.message
  );
  assert!(event.message.contains("FooTest.test2 (not checked: no other branch ran it)"), "{}", event.message);
}

/// Patronus leaves the failures it ignores out of an attempt that ended
#[test]
fn a_test_that_patronus_ignores_is_not_told() {
  let fixture = Fixture::new();
  fixture.attempts(&["FAILURE", "RUNNING"]);
  fixture.counted("a0", &[]);
  fixture.failed(100, &[(1, 200)]);
  fixture.history(1, &[]);
  let (event, _) = fixture.waited(&mut |_| fixture.robot("CANCELED"));
  assert_eq!(names(&event), [("ended", "")]);
  assert_eq!(event.silent, []);
}

/// One broken change fails many tests: one event, a short message
#[test]
fn many_failures_come_as_one_short_message() {
  let fixture = Fixture::new();
  let tests: Vec<(u64, u64)> = (1..=45).map(|test| (test, 200)).collect();
  fixture.failed(100, &tests[..1]);
  for (test, _) in &tests {
    fixture.history(*test, &[]);
  }
  fixture.error("boom");
  let (event, _) = fixture.waited(&mut |_| fixture.failed(100, &tests));
  assert_eq!(event.events.len(), 45);
  assert!(event.message.lines().count() <= 20, "{}", event.message);
  assert!(event.message.contains("more in `events`."), "{}", event.message);
}

/// A compilation wakes at once, another problem of a build on the retry
#[test]
fn a_failed_compilation_wakes_and_another_problem_on_the_retry() {
  let build = |id: u64, kind: &str, details: &str| json!({"id": id, "buildTypeId": "Compile_1", "webUrl": "", "buildType": {"name": "Compile"}, "problemOccurrences": {"problemOccurrence": [{"type": kind, "details": details}]}});
  let fixture = Fixture::new();
  fixture.answer("builds", &json!({"build": [build(300, "TC_COMPILATION_ERROR", "Foo.kt:12: unresolved reference")]}));
  let (event, _) = fixture.waited(&mut no_step);
  assert_eq!(names(&event), [("build", "Compile (TC_COMPILATION_ERROR)")]);
  assert!(event.message.contains("Foo.kt:12: unresolved reference"), "{}", event.message);

  fixture.answer("builds", &json!({"build": [build(300, "TC_EXIT_CODE", "exit code 1")]}));
  let (event, pauses) = fixture.waited(&mut |pause| {
    if pause == 2 {
      fixture.answer(
        "builds",
        &json!({"build": [build(300, "TC_EXIT_CODE", "exit code 1"), build(301, "TC_EXIT_CODE", "exit code 1")]}),
      );
    }
  });
  assert_eq!(names(&event), [("build", "Compile (TC_EXIT_CODE)")]);
  assert_eq!(pauses, [PAUSE, PAUSE, GATHER]);
}

/// A build that nothing can run is told once, 10 minutes after the wait saw it first. One that found an agent before is
/// not, nor one whose queue is only busy
#[test]
fn a_build_without_an_agent_is_told_after_ten_minutes() {
  let queue = |ids: &[u64], reason: &str| {
    let builds: Vec<Value> = ids
      .iter()
      .map(|id| json!({"id": id, "buildTypeId": format!("Build{id}"), "webUrl": format!("https://ci.example/build/{id}"), "waitReason": reason}))
      .collect();
    json!({"build": builds})
  };
  let runners = |agents: u32| json!({"compatibleAgents": {"count": agents}, "compatibleCloudImages": {"count": 0}});
  let no_agent = "There are no idle compatible agents which can run this build";
  let fixture = Fixture::new();
  fixture.answer("queued", &queue(&[1, 2, 3], no_agent));
  fixture.answer("runners-1", &runners(0));
  fixture.answer("runners-2", &runners(0));
  // the counts of 3 are missing: unknown, not zero
  let (event, pauses) = fixture.waited(&mut |pause| {
    if pause == 9 {
      fixture.answer("runners-2", &runners(1));
    }
  });
  assert_eq!(names(&event), [("no agent", "Build1")]);
  assert_eq!(pauses, [PAUSE; 10]);
  assert!(
    event
      .message
      .contains("No agent can run the build Build1, for 10 minutes now\n  https://ci.example/build/1\nTell the user: "),
    "{}",
    event.message
  );

  let (event, _) = fixture.waited_from(Fixture::state_of(&event), &mut |pause| {
    if pause == 15 {
      fixture.robot("FAILURE");
    }
  });
  assert_eq!(names(&event), [("ended", "")], "told once");

  // the time starts anew when the state ends in between
  fixture.robot("RUNNING");
  let (event, pauses) = fixture.waited(&mut |pause| match pause {
    8 => fixture.answer("queued", &queue(&[1], "Waiting for starting agent")),
    9 => fixture.answer("queued", &queue(&[1], no_agent)),
    _ => {}
  });
  assert_eq!((names(&event), pauses.len()), (vec![("no agent", "Build1")], 19));
}

/// Without the CLI every failed check wakes, once, and the wait says at its start what it lacks
#[test]
fn without_teamcity_every_failed_check_wakes_once() {
  let fixture = Fixture {
    teamcity: Some(PathBuf::from("/no/teamcity")),
    ..Fixture::new()
  };
  fixture.counted("a0", &["FooTest.test1"]);
  let mut step = |pause| {
    if pause == 1 {
      fixture.attempts(&["FAILURE", "RUNNING"]);
    }
  };
  let mut clock = TestClock {
    now: 1000,
    pauses: Vec::new(),
    step: &mut step,
  };
  let (event, progress) = fixture.wait(WatchState::new(ROBOT.to_string()), &mut clock);
  let event = event.unwrap();
  assert_eq!(names(&event), [("check", "Aggregator")]);
  assert!(event.message.contains("  FooTest.test1\n"), "{}", event.message);
  assert!(event.message.contains("\nFind out first whether your change caused it."), "{}", event.message);
  assert!(
    matches!(&progress[0], Progress::Note { text } if text.ends_with("Sign in: teamcity auth login --server https://ci.example")),
    "{progress:?}"
  );
  let (event, _) = fixture.waited_from(Fixture::state_of(&event), &mut |_| fixture.robot("SUCCESS"));
  assert_eq!(names(&event), [("ended", "")]);
}

/// A user who signs in while the wait runs gets the history of the tests from then on
#[test]
fn a_sign_in_during_the_wait_is_seen() {
  let fixture = Fixture::new();
  let teamcity = fixture.teamcity.clone().unwrap();
  let away = teamcity.with_extension("away");
  std::fs::rename(&teamcity, &away).unwrap();
  fixture.history(1, &["refs/heads/other"]);
  fixture.history(2, &[]);
  let (event, _) = fixture.waited(&mut |pause| match pause {
    1 => std::fs::rename(&away, &teamcity).unwrap(),
    2 => fixture.failed(100, &[(1, 200), (2, 200)]),
    _ => {}
  });
  assert_eq!(names(&event), [("test", "FooTest.test2")]);
  assert!(event.message.contains("fails on no other branch"), "{}", event.message);
}

/// A robot that cannot succeed any more is told once, while it runs
#[test]
fn a_robot_that_cannot_succeed_is_told_once() {
  let fixture = Fixture::new();
  let failing = json!([{"id": "w", "uniqueId": "robot_is_failing", "title": "Will fail", "severity": "WARNING"}]);
  fixture.fake.problems.lock().unwrap().insert(ROBOT.to_string(), failing);
  let (event, pauses) = fixture.waited(&mut no_step);
  assert_eq!((names(&event), pauses), (vec![("cannot succeed", "")], vec![]));
  let (event, _) = fixture.waited_from(Fixture::state_of(&event), &mut |_| fixture.robot("FAILURE"));
  assert_eq!(names(&event), [("ended", "")]);
}

/// A broken wait ends with an error instead of a silence: at once when asking again cannot help, else after ten more
/// readings
#[test]
fn a_wait_that_cannot_read_ends_with_an_error() {
  let fixture = Fixture::new();
  let ended = |step: &mut dyn FnMut(usize)| {
    let mut clock = TestClock {
      now: 1000,
      pauses: Vec::new(),
      step,
    };
    let (event, _) = fixture.wait(WatchState::new(ROBOT.to_string()), &mut clock);
    (event.unwrap_err().cause, clock.pauses.len())
  };

  std::fs::write(fixture.dir.path().join("down"), "").unwrap();
  assert_eq!(ended(&mut no_step), (ReadCause::Transient, 10));
  let (event, _) = fixture.waited(&mut |pause| {
    if pause == 9 {
      fixture.robot("FAILURE");
    }
  });
  assert_eq!(names(&event), [("ended", "")], "the end is told without TeamCity");
  fixture.robot("RUNNING");
  std::fs::write(fixture.dir.path().join("signed-out"), "").unwrap();
  assert_eq!(ended(&mut no_step), (ReadCause::SignedOut, 0));
  fixture.fake.set_status(401);
  assert_eq!(ended(&mut no_step), (ReadCause::SignedOut, 0));
  fixture.fake.set_status(404);
  assert_eq!(ended(&mut no_step), (ReadCause::Permanent, 0));
}
