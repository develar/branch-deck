use crate::teamcity_cli::{TeamCityCli, TeamCityError};
use crate::teamcity_failures::{ChainBuildProblem, ConfigurationFailure, FailedChainBuild, FailedTestRun, QueuedBuild, Runners, TestBuild, TestRun};
use pretty_assertions::assert_eq;
use std::time::Duration;
use tempfile::TempDir;
use test_utils::fake_executable::{fake_executable, shell_path};

const SERVER: &str = "https://ci.example";

/// A `teamcity` that answers `answer` to every question of the REST API and keeps the last one in `asked`
async fn cli(dir: &TempDir, answer: &str) -> TeamCityCli {
  std::fs::write(dir.path().join("answer"), answer).unwrap();
  let shown = shell_path(dir.path());
  let body = format!(
    r#"case "$1" in
  auth) echo '{{"server": "{SERVER}", "status": "authenticated"}}' ;;
  api) printf %s "$2" > '{shown}/asked'; cat '{shown}/answer' ;;
esac"#
  );
  let binary = fake_executable(dir.path(), "teamcity", &body);
  TeamCityCli::open(binary, Duration::from_secs(10)).await.unwrap()
}

fn asked(dir: &TempDir) -> String {
  std::fs::read_to_string(dir.path().join("asked")).unwrap()
}

/// One request reads all the builds of a robot, without the muted and the ignored failures
#[tokio::test]
async fn the_failed_tests_of_all_builds_are_one_request() {
  let dir = TempDir::new().unwrap();
  let answer = r#"{"testOccurrence": [{"id": "build:(id:7),id:1", "name": "FooTest.testBar", "test": {"id": "-42"}, "build": {"id": 7, "buildTypeId": "Tests_2"}}]}"#;
  let cli = cli(&dir, answer).await;
  assert_eq!(cli.failed_tests(SERVER, &[]).await, Ok(Vec::new()));
  assert!(!dir.path().join("asked").exists(), "no build: no request");

  let run = FailedTestRun {
    occurrence: "build:(id:7),id:1".to_string(),
    test: "-42".to_string(),
    name: "FooTest.testBar".to_string(),
    build: TestBuild {
      id: 7,
      configuration: "Tests_2".to_string(),
    },
  };
  assert_eq!(cli.failed_tests(SERVER, &["5", "6"]).await, Ok(vec![run.clone()]));
  assert!(
    asked(&dir).starts_with("/app/rest/testOccurrences?locator=build:(item:(id:5),item:(id:6)),status:FAILURE,muted:false,ignored:false,"),
    "{}",
    asked(&dir)
  );
  assert_eq!(cli.passed_tests(SERVER, &["-42"], &["5"]).await, Ok(vec![run]));
  assert!(asked(&dir).contains("locator=test:(item:(id:-42)),build:(item:(id:5)),status:SUCCESS,"), "{}", asked(&dir));
}

#[tokio::test]
async fn the_history_of_a_test_tells_master_from_the_branches() {
  let dir = TempDir::new().unwrap();
  let answer = r#"{"testOccurrence": [
    {"status": "FAILURE", "build": {"id": 9, "branchName": "refs/heads/master", "defaultBranch": true}},
    {"status": "SUCCESS", "build": {"id": 8, "branchName": "refs/patronus/a/checks"}}, {"status": "UNKNOWN", "build": {"id": 7}}]}"#;
  let cli = cli(&dir, answer).await;
  let run = |build, branch: Option<&str>, baseline, failed| TestRun {
    build,
    branch: branch.map(str::to_string),
    baseline,
    failed,
  };
  assert_eq!(
    cli.test_history(SERVER, "-42").await,
    Ok(vec![
      run(9, Some("refs/heads/master"), true, true),
      run(8, Some("refs/patronus/a/checks"), false, false),
      run(7, None, false, false)
    ])
  );
}

#[tokio::test]
async fn the_failed_builds_have_their_problems_without_the_muted_ones() {
  let dir = TempDir::new().unwrap();
  let answer = r#"{"build": [{"id": 3, "buildTypeId": "Compile", "webUrl": "https://ci.example/build/3", "buildType": {"name": "Compile All"}, "branchName": "b",
    "problemOccurrences": {"problemOccurrence": [{"type": "TC_COMPILATION_ERROR", "details": "boom"}, {"type": "TC_EXIT_CODE", "muted": true}]}}]}"#;
  let cli = cli(&dir, answer).await;
  assert_eq!(
    cli.failed_builds(SERVER, &["1"]).await,
    Ok(vec![FailedChainBuild {
      id: 3,
      configuration: "Compile".to_string(),
      name: "Compile All".to_string(),
      url: "https://ci.example/build/3".to_string(),
      problems: vec![ChainBuildProblem {
        kind: "TC_COMPILATION_ERROR".to_string(),
        details: "boom".to_string()
      }],
    }])
  );
  assert_eq!(
    cli.configuration_failures(SERVER, "Compile").await,
    Ok(vec![ConfigurationFailure {
      build: 3,
      branch: Some("b".to_string()),
      baseline: false,
      problems: vec!["TC_COMPILATION_ERROR".to_string(), "TC_EXIT_CODE".to_string()],
    }])
  );
  assert_eq!(cli.build_branch(SERVER, "3").await, Ok(None), "the default branch");
}

/// A count that `TeamCity` leaves out is unknown, never zero
#[tokio::test]
async fn a_queued_build_has_its_reason_and_what_can_run_it() {
  let dir = TempDir::new().unwrap();
  let queue = r#"{"build": [{"id": 5, "buildTypeId": "Rider", "webUrl": "https://ci.example/build/5", "waitReason": "Waiting"}, {"id": 6, "buildTypeId": "A", "buildType": {"name": "All"}}]}"#;
  let build = |id, name: &str, url: &str, reason: &str| QueuedBuild {
    id,
    name: name.to_string(),
    url: url.to_string(),
    wait_reason: reason.to_string(),
  };
  assert_eq!(
    cli(&dir, queue).await.queued_builds(SERVER, "refs/patronus/a/checks").await,
    Ok(vec![build(5, "Rider", "https://ci.example/build/5", "Waiting"), build(6, "All", "", "")])
  );
  assert!(asked(&dir).contains("state:queued,branch:(name:refs/patronus/a/checks),"), "{}", asked(&dir));
  for (answer, agents, cloud_images) in [
    (r#"{"compatibleAgents": {"count": 0}, "compatibleCloudImages": {"count": 0}}"#, Some(0), Some(0)),
    (r#"{"compatibleAgents": {"count": 2}, "compatibleCloudImages": {}}"#, Some(2), None),
    ("{}", None, None),
  ] {
    assert_eq!(cli(&dir, answer).await.runners(SERVER, 5).await, Ok(Runners { agents, cloud_images }), "{answer}");
  }
}

/// No answer is an error with its reason, never an empty list
#[tokio::test]
async fn a_question_without_an_answer_says_why() {
  let dir = TempDir::new().unwrap();
  let unreadable = cli(&dir, "<html>").await.failed_tests(SERVER, &["1"]).await;
  assert!(
    matches!(&unreadable, Err(TeamCityError::Failed(message)) if message.starts_with("Unexpected TeamCity answer")),
    "{unreadable:?}"
  );
  let refusing = |stderr: &str| {
    fake_executable(
      dir.path(),
      "refusing",
      &format!(r#"if [ "$1" = auth ]; then echo '{{"server": "{SERVER}", "status": "authenticated"}}'; else printf '{stderr}' >&2; exit 1; fi"#),
    )
  };
  for (stderr, error) in [
    ("Error: Token is malformed\\n\\nTip: Run teamcity auth login to re-authenticate", TeamCityError::SignedOut),
    (
      "Error: No build found\\n\\nTip: Use teamcity run list",
      TeamCityError::Failed("Error: No build found".to_string()),
    ),
  ] {
    let cli = TeamCityCli::open(refusing(stderr), Duration::from_secs(10)).await.unwrap();
    assert_eq!(cli.test_error(SERVER, "id:1").await, Err(error));
  }
}
