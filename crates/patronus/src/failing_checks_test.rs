use crate::client::{PatronusClient, TeamCityCheckAttemptDetailsDto, TeamCityCheckDto};
use crate::failing_checks::{attempt_failures, failing_checks_of};
use crate::fake_patronus::start_fake;
use crate::service_test::{service, token};
use domain_types::robot_failure::{AttemptFailures, FailingCheck};
use pretty_assertions::assert_eq;
use serde_json::{Value, json};
use std::collections::HashMap;

fn attempt(id: &str, number: u32, status: &str) -> Value {
  json!({"id": id, "number": number, "buildId": format!("b-{id}"), "buildUrl": format!("https://ci.example/build/{id}"), "status": status,
    "failedTestsNumber": 4, "failedBuildsNumber": 1})
}

fn check(name: &str, status: &str, attempts: &[Value]) -> Value {
  json!({"name": name, "buildConfigurationName": format!("{name} Build"), "status": status, "attemptLimit": 3, "attempts": attempts})
}

fn checks(value: &Value) -> Vec<TeamCityCheckDto> {
  serde_json::from_value(value.clone()).unwrap()
}

fn build(id: &str, name: &str, tests_only: bool, tests: &[&str]) -> Value {
  let tests: Vec<Value> = tests
    .iter()
    .enumerate()
    .map(|(index, test)| json!({"name": test, "buildId": id, "testId": format!("-{index}"), "testRunId": "1", "isIgnoredFailure": test.starts_with("ignored")}))
    .collect();
  json!({"buildId": id, "buildConfigurationName": name, "isComposite": false, "isFailedTestsOnlyFailure": tests_only, "problems": [], "failedTests": tests})
}

/// A check is failing while every attempt of it that finished failed: retried while it runs or waits for the next
/// attempt, failed for good as a whole; never one that passed or was canceled in an attempt, nor one without a
/// finished attempt
#[test]
fn a_check_whose_finished_attempts_all_failed_is_failing() {
  let answer = json!([
    check(
      "Air Tests",
      "RUNNING",
      &[attempt("a1", 0, "FAILURE"), attempt("a2", 1, "FAILURE"), attempt("a3", 2, "RUNNING")]
    ),
    check("UI Tests", "QUEUED", &[attempt("u1", 0, "FAILURE")]),
    check("Compile", "FAILURE", &[attempt("c1", 0, "FAILURE")]),
    check("Flaky", "RUNNING", &[attempt("f1", 0, "SUCCESS"), attempt("f2", 1, "FAILURE"), attempt("f3", 2, "RUNNING")]),
    check("Canceled", "RUNNING", &[attempt("x1", 0, "CANCELED"), attempt("x2", 1, "RUNNING")]),
    check("First", "RUNNING", &[attempt("r1", 0, "RUNNING")]),
    check("Passed", "SUCCESS", &[attempt("p1", 0, "FAILURE"), attempt("p2", 1, "SUCCESS")]),
    check("Waiting", "QUEUED", &[]),
  ]);
  let checks = checks(&answer);
  let failing: Vec<(&str, &str, u32)> = failing_checks_of(&checks)
    .iter()
    .map(|failing| (failing.check.label(), failing.attempt.id.as_deref().unwrap(), failing.failed_attempts))
    .collect();
  assert_eq!(failing, [("Air Tests", "a2", 2), ("UI Tests", "u1", 1), ("Compile", "c1", 1)]);
}

/// The failures of an attempt: the first 5 failed tests and builds that are not ignored, a build that failed not only on
/// tests first, never a composite one, each build once, with the counts of all of them
#[test]
fn the_failures_of_an_attempt_name_the_first_tests_and_builds_with_their_counts() {
  let mut builds = vec![
    json!({"buildId": "agg", "buildConfigurationName": "Aggregator", "isComposite": true, "failedTests": []}),
    build("t1", "Unit Tests", true, &["a.T.t1", "a.T.t2", "ignored.T.t", "a.T.t3"]),
    build("c", "Code Rules", false, &["r.R.r1"]),
    build("t2", "UI Tests", true, &["u.U.u1", "u.U.u2", "u.U.u3", "u.U.u4", "u.U.u5", "u.U.u6", "u.U.u7"]),
    build("t1", "Unit Tests", true, &["a.T.t1"]),
  ];
  builds.extend((0..4).map(|index| build(&format!("x{index}"), &format!("Build {index}"), true, &[])));
  let details: TeamCityCheckAttemptDetailsDto = serde_json::from_value(json!({"builds": builds})).unwrap();
  assert_eq!(
    attempt_failures(&details),
    AttemptFailures {
      tests: ["r.R.r1", "a.T.t1", "a.T.t2", "a.T.t3", "u.U.u1"].map(str::to_string).to_vec(),
      test_count: 11,
      builds: ["Code Rules", "Unit Tests", "UI Tests", "Build 0", "Build 1"].map(str::to_string).to_vec(),
      build_count: 7,
    }
  );
  // all of them when only one more
  let details: TeamCityCheckAttemptDetailsDto = serde_json::from_value(json!({"builds": [build("t", "Tests", true, &["a", "b", "c", "d", "e", "f"])]})).unwrap();
  assert_eq!(attempt_failures(&details).tests.len(), 6);
}

/// The checks of the running robots are asked each read, the failures of an attempt once: those kept by the caller or by
/// the process are not asked again. A robot whose checks Patronus fails for is left out; an attempt it fails for gives
/// the counts of the checks, and is asked again
#[tokio::test]
async fn the_failing_checks_of_a_running_robot_ask_each_attempt_once() {
  let (fake, client) = start_fake().await;
  let (service, _) = service(client, token("t"));
  fake.checks.lock().unwrap().insert(
    "running".to_string(),
    json!([
      check(
        "Air Tests",
        "RUNNING",
        &[attempt("a1", 0, "FAILURE"), attempt("a2", 1, "FAILURE"), attempt("a3", 2, "RUNNING")]
      ),
      check("UI Tests", "RUNNING", &[attempt("u1", 0, "FAILURE"), attempt("u2", 1, "RUNNING")]),
      check("Compile", "SUCCESS", &[attempt("c1", 0, "SUCCESS")]),
    ]),
  );
  fake
    .attempt_builds
    .lock()
    .unwrap()
    .insert("a2".to_string(), json!([build("t", "Code Rules", true, &["a.Rules.one", "a.Rules.two"])]));
  let kept_ui = AttemptFailures {
    tests: vec!["u.U.kept".to_string()],
    test_count: 1,
    builds: vec!["UI".to_string()],
    build_count: 1,
  };
  let kept = HashMap::from([("u1".to_string(), kept_ui.clone())]);
  let kept = |id: &str| kept.get(id).cloned();
  let robots = ["running".to_string(), "passing".to_string()];
  fake
    .checks
    .lock()
    .unwrap()
    .insert("passing".to_string(), json!([check("Compile", "RUNNING", &[attempt("p1", 0, "RUNNING")])]));
  let read = service.failing_checks(&robots, &kept).await.unwrap();
  let air = AttemptFailures {
    tests: vec!["a.Rules.one".to_string(), "a.Rules.two".to_string()],
    test_count: 2,
    builds: vec!["Code Rules".to_string()],
    build_count: 1,
  };
  assert_eq!(read.robots["passing"], []);
  assert_eq!(
    read.robots["running"],
    [
      FailingCheck {
        name: "Air Tests".to_string(),
        failed_attempts: 2,
        attempt_limit: Some(3),
        retrying: true,
        build_url: Some("https://ci.example/build/a2".to_string()),
        failures: air.clone(),
      },
      FailingCheck {
        name: "UI Tests".to_string(),
        failed_attempts: 1,
        attempt_limit: Some(3),
        retrying: true,
        build_url: Some("https://ci.example/build/u1".to_string()),
        failures: kept_ui,
      },
    ]
  );
  assert_eq!(read.read, [("a2".to_string(), air.clone())]);
  assert_eq!(*fake.attempt_detail_calls.lock().unwrap(), ["a2"]);

  // the process knows a2 now: only the checks are asked
  let again = service.failing_checks(&robots[..1], &kept).await.unwrap();
  assert_eq!((&again.robots["running"], again.read), (&read.robots["running"], Vec::new()));
  assert_eq!(fake.checks_calls.lock().unwrap().len(), 3);
  assert_eq!(*fake.attempt_detail_calls.lock().unwrap(), ["a2"]);

  // a new process that keeps nothing, whose read of the failures fails: the counts of the checks, no names
  let (fresh, _) = crate::service_test::service(PatronusClient::new(service.base_url(), "test"), token("t"));
  fake.set_failing("GET", "/app/rest/v1/teamcity-checks/attempts/*", true);
  let failed = fresh.failing_checks(&robots[..1], &|_| None).await.unwrap();
  assert_eq!(
    failed.robots["running"].iter().map(|check| check.failures.clone()).collect::<Vec<_>>(),
    [
      AttemptFailures {
        test_count: 4,
        build_count: 1,
        ..AttemptFailures::default()
      },
      AttemptFailures {
        test_count: 4,
        build_count: 1,
        ..AttemptFailures::default()
      },
    ]
  );
  assert_eq!(failed.read, Vec::new());

  // the checks themselves fail: the robot is left out
  fake.set_failing("GET", "/app/rest/v1/robots/*/teamcity-checks", true);
  let (fresh, _) = crate::service_test::service(PatronusClient::new(service.base_url(), "test"), token("t"));
  assert_eq!(fresh.failing_checks(&robots[..1], &|_| None).await.unwrap().robots, HashMap::new());
}
