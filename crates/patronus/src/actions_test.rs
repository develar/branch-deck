use crate::actions::{StartFailure, summarize_checks};
use crate::client::TeamCityCheckDto;
use crate::fake_patronus::start_fake;
use crate::service_test::{service, token};
use crate::teamcity_cli::TeamCityCli;
use crate::token::TokenLookup;
use domain_types::patronus::{PatronusChecks, PatronusProblem, PatronusPushMode, PatronusRobotProgress, PatronusRobotStatus, RobotsAsk};
use domain_types::robot_failure::{BuildProblem, FailedBuild, FailedCheck, FailedTest, OmittedFailures, RobotFailureKind, RobotFailureProblem};
use pretty_assertions::assert_eq;
use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::time::Duration;
use test_utils::fake_executable::fake_executable;

#[tokio::test]
async fn details_have_the_profile_the_checks_and_the_error_problems() {
  let (_, client) = start_fake().await;
  let (service, _) = service(client, token("t"));
  let details = service.robot_details("me", "running").await.unwrap();
  assert_eq!(details.robot.branch_name.as_deref(), Some("IJPL-1"));
  assert_eq!((details.profile_id.as_deref(), details.profile_name.as_deref()), (Some("broad"), Some("Broad Change")));
  assert_eq!(
    details.checks,
    Some(PatronusChecks {
      failed: 1,
      running: 3,
      passed: 2,
      canceled: 0,
      failed_names: vec!["Fast Tests".to_string()],
    })
  );
  // the warning that the robot will fail is not a problem to show, it marks the robot
  assert_eq!(
    details.problems,
    vec![PatronusProblem {
      title: "Changes require review approval".to_string(),
      subsystem: Some("OWNERSHIP_REVIEW_APPROVAL_CHECK".to_string()),
    }]
  );
  assert!(details.failing);
  assert!(!service.robot_details("me", "finished").await.unwrap().failing);
}

#[tokio::test]
async fn a_running_robot_whose_required_check_failed_is_failing() {
  let (fake, client) = start_fake().await;
  let (service, _) = service(client, token("t"));
  let ids = ["newer", "running", "started"].map(str::to_string);
  assert_eq!(service.failing_robots(&ids).await.unwrap(), ["running"]);
  let mut asked = fake.problem_calls.lock().unwrap().clone();
  asked.sort();
  assert_eq!(asked, ["newer", "running", "started"]);
  // nothing to ask
  fake.problem_calls.lock().unwrap().clear();
  assert_eq!(service.failing_robots(&[]).await.unwrap(), Vec::<String>::new());
  assert!(fake.problem_calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn the_problems_of_a_finished_robot_are_its_errors() {
  let (_, client) = start_fake().await;
  let (service, _) = service(client, token("t"));
  let problems = service.robot_problems("running").await.unwrap();
  assert_eq!(
    problems.iter().map(|problem| problem.title.as_str()).collect::<Vec<_>>(),
    ["Changes require review approval"]
  );
}

#[tokio::test]
async fn the_progress_of_a_running_robot_is_one_request_kept_for_a_minute() {
  let (fake, client) = start_fake().await;
  let (service, _) = service(client, token("t"));
  let details = service.robot_details("me", "running").await.unwrap();
  let progress = details.progress.unwrap();
  // the finish Patronus estimated is 9 minutes away; a second may have passed
  assert!(matches!(progress.remaining_seconds, Some(538..=540)), "{progress:?}");
  assert_eq!(
    (
      progress.check_name.as_deref(),
      progress.check_percent,
      progress.overtime_seconds,
      progress.queued,
      progress.probably_hanging
    ),
    (Some("Unit Tests"), Some(93), None, 1, false)
  );
  assert_eq!(*fake.progress_calls.lock().unwrap(), ["running"]);
  // the details asked again (another window): the progress is kept for a minute
  service.caches.details.invalidate("running");
  service.robot_details("me", "running").await.unwrap();
  assert_eq!(fake.progress_calls.lock().unwrap().len(), 1);
  // a finished robot has no progress to ask
  assert_eq!(service.robot_details("me", "finished").await.unwrap().progress, None);
  assert_eq!(fake.progress_calls.lock().unwrap().len(), 1);
}

/// Patronus does not answer the progress (an error, a 404 of its flag): the details of the robot show without it
#[tokio::test]
async fn the_details_of_a_running_robot_show_without_the_progress_patronus_does_not_answer() {
  let (fake, client) = start_fake().await;
  fake.progress_unavailable.store(true, Ordering::SeqCst);
  let (service, _) = service(client, token("t"));
  let details = service.robot_details("me", "running").await.unwrap();
  assert_eq!((details.robot.id.as_str(), details.progress), ("running", None));
  assert_eq!(fake.progress_calls.lock().unwrap().len(), 1);
}

/// What Patronus folds reads against now: the time left or the overtime, the percent of the longest check; a robot
/// without a running or waiting check has no progress, as before its checks run
#[test]
fn the_progress_patronus_folded_reads_against_now() {
  let robot = |finish: Option<&str>, running: u32, queued: u32| crate::client::RobotProgressDto {
    robot_id: "r".to_string(),
    estimated_finish_at: finish.map(str::to_string),
    longest_check: finish.map(|_| crate::client::RobotProgressCheckDto {
      name: "Unit Tests".to_string(),
      progress: 0.934,
    }),
    queued_checks: queued,
    running_checks: running,
    finished_checks: 3,
    probably_hanging: true,
  };
  let now = 1_792_000_000;
  let ahead = summarize(&robot(Some("2026-10-14T17:55:40Z"), 2, 1), now).unwrap();
  assert_eq!(
    (ahead.remaining_seconds, ahead.overtime_seconds, ahead.check_percent, ahead.queued),
    (Some(540), None, Some(93), 1)
  );
  assert!(ahead.probably_hanging);
  let overtime = summarize(&robot(Some("2026-10-14T17:45:40Z"), 1, 0), now).unwrap();
  assert_eq!((overtime.remaining_seconds, overtime.overtime_seconds), (None, Some(60)));
  // running checks without an estimate yet
  let unknown = summarize(&robot(None, 1, 0), now).unwrap();
  assert_eq!((unknown.remaining_seconds, unknown.check_name, unknown.check_percent), (None, None, None));
  assert_eq!(summarize(&robot(None, 0, 0), now), None);
}

fn summarize(robot: &crate::client::RobotProgressDto, now: u32) -> Option<PatronusRobotProgress> {
  crate::actions::progress_of(robot, now)
}

/// The failed checks a robot names: all of them up to one more than the limit, never "and 1 more"; from two more on,
/// the first three (`list_cut::kept`)
#[test]
fn the_failed_checks_of_a_robot_are_named_whole_when_only_one_is_past_the_limit() {
  let failed = |count: usize| -> Vec<TeamCityCheckDto> {
    (1..=count)
      .map(|index| TeamCityCheckDto {
        name: None,
        build_configuration_id: None,
        build_configuration_name: format!("Check {index}"),
        status: "FAILURE".to_string(),
        attempt_limit: None,
        attempts: Vec::new(),
      })
      .collect()
  };
  let names = |count: usize| summarize_checks(&failed(count)).map(|checks| (checks.failed, checks.failed_names));
  let listed = |names: &[&str]| names.iter().map(ToString::to_string).collect::<Vec<_>>();
  assert_eq!(names(3), Some((3, listed(&["Check 1", "Check 2", "Check 3"]))));
  assert_eq!(names(4), Some((4, listed(&["Check 1", "Check 2", "Check 3", "Check 4"]))));
  assert_eq!(names(5), Some((5, listed(&["Check 1", "Check 2", "Check 3"]))));
}

#[tokio::test]
async fn details_of_a_finished_robot_are_asked_once() {
  let (fake, client) = start_fake().await;
  let (service, _) = service(client, token("t"));
  service.robot_details("me", "finished").await.unwrap();
  service.robot_details("me", "finished").await.unwrap();
  assert_eq!(fake.detail_calls.load(Ordering::SeqCst), 1);
  // a running robot is cached for a minute too
  service.robot_details("me", "running").await.unwrap();
  service.robot_details("me", "running").await.unwrap();
  assert_eq!(fake.detail_calls.load(Ordering::SeqCst), 2);
}

/// The card of a failed robot asks Patronus for its robot and its checks, not again for the problems the session read
/// ahead of it (`robot_problems`), and neither does its failure; the details read first keep no problems for the read
/// ahead, which asks its own
#[tokio::test]
async fn the_card_of_a_failed_robot_asks_no_problems_again() {
  let (fake, client) = start_fake().await;
  let (service, _) = service(client, token("t"));
  let read = service.robot_problems("finished").await.unwrap();
  let details = service.robot_details("me", "finished").await.unwrap();
  assert_eq!(details.problems, read);
  assert_eq!(read.iter().map(|problem| problem.title.as_str()).collect::<Vec<_>>(), ["Changes require review approval"]);
  assert_eq!(*fake.problem_calls.lock().unwrap(), ["finished"]);
  assert_eq!(
    (fake.detail_calls.load(Ordering::SeqCst), fake.checks_calls.lock().unwrap().clone()),
    (1, vec!["finished".to_string()])
  );

  // the failure of a robot whose problems only the read ahead asked
  service.robot_problems("finished-failure").await.unwrap();
  let failure = service.robot_failure("me", "finished-failure").await.unwrap();
  assert_eq!(
    failure.problems.iter().map(|problem| problem.title.as_str()).collect::<Vec<_>>(),
    ["Changes require review approval"]
  );
  assert_eq!(*fake.problem_calls.lock().unwrap(), ["finished", "finished-failure"]);

  // the details first: they don't know whether the robot had finished as Patronus answered
  service.robot_details("me", "finished-other").await.unwrap();
  assert_eq!(service.robot_problems("finished-other").await.unwrap(), read);
  assert_eq!(*fake.problem_calls.lock().unwrap(), ["finished", "finished-failure", "finished-other", "finished-other"]);
}

/// The details of a robot that just failed, read while the read ahead asks its problems, join that read: one request
#[tokio::test]
async fn the_details_and_the_read_ahead_of_a_failed_robot_ask_its_problems_once() {
  let (fake, client) = start_fake().await;
  let (service, _) = service(client, token("t"));
  let gate = fake.hold("GET", "/app/rest/v1/robots/*/problems");
  let mut read = Box::pin(service.robot_problems("finished"));
  gate.reached_by(&mut read).await;
  let release = async {
    tokio::task::yield_now().await;
    gate.open();
  };
  let (read, details, ()) = tokio::join!(read, service.robot_details("me", "finished"), release);
  assert_eq!(details.unwrap().problems, read.unwrap());
  assert_eq!(*fake.problem_calls.lock().unwrap(), ["finished"]);
}

/// The details of a robot read while it ran ask its problems on their own: the read ahead once it failed sends its own
/// request, keeps what Patronus says of the failed robot, and the warning of the running one is not kept for it
#[tokio::test]
async fn the_read_ahead_of_a_robot_that_failed_joins_no_problems_read_of_its_details_while_it_ran() {
  let (fake, client) = start_fake().await;
  let (service, _) = service(client, token("t"));
  let problem = |unique: Option<&str>, title: &str, severity: &str, subsystem: &str| serde_json::json!({"id": title, "uniqueId": unique, "title": title, "detailsMarkdown": null, "severity": severity, "subsystem": subsystem});
  let warning = problem(Some("robot_is_failing"), "This Safe Push will fail", "WARNING", "TEAMCITY_CHECKS");
  fake.problems.lock().unwrap().insert("flip".to_string(), serde_json::json!([warning]));
  let gate = fake.hold("GET", "/app/rest/v1/robots/*/problems");
  let mut details = Box::pin(service.robot_details("me", "flip"));
  gate.reached_by(&mut details).await;
  // the robot failed meanwhile: the poll told the session, which reads why
  let review = problem(None, "Changes require review approval", "ERROR", "OWNERSHIP_REVIEW_APPROVAL_CHECK");
  fake.problems.lock().unwrap().insert("flip".to_string(), serde_json::json!([review]));
  let release = async {
    gate.arrived_times(2).await;
    gate.open();
  };
  let (details, read, ()) = tokio::join!(details, service.robot_problems("flip"), release);
  // the details answered what Patronus had of the running robot: the warning that it will fail, no error
  let details = details.unwrap();
  assert!(details.failing);
  assert_eq!(details.problems, Vec::new());
  assert_eq!(
    read.unwrap(),
    vec![PatronusProblem {
      title: "Changes require review approval".to_string(),
      subsystem: Some("OWNERSHIP_REVIEW_APPROVAL_CHECK".to_string()),
    }]
  );
  assert_eq!(*fake.problem_calls.lock().unwrap(), ["flip", "flip"]);
  // kept: asked no more
  assert_eq!(service.robot_problems("flip").await.unwrap().len(), 1);
  assert_eq!(fake.problem_calls.lock().unwrap().len(), 2);
}

/// Problems Patronus did not give the details are no answer: the details are not kept, and the read ahead asks Patronus
/// and has them; a reopen of the card asks the details again with the problems kept
#[tokio::test]
async fn problems_the_details_could_not_read_are_asked_again() {
  let (fake, client) = start_fake().await;
  let (service, _) = service(client, token("t"));
  fake.set_failing("GET", "/app/rest/v1/robots/*/problems", true);
  assert_eq!(service.robot_details("me", "finished").await.unwrap().problems, Vec::new());
  fake.set_failing("GET", "/app/rest/v1/robots/*/problems", false);
  let asked = fake.problem_calls.lock().unwrap().len();
  let read = service.robot_problems("finished").await.unwrap();
  assert_eq!(read.iter().map(|problem| problem.title.as_str()).collect::<Vec<_>>(), ["Changes require review approval"]);
  assert_eq!(fake.problem_calls.lock().unwrap().len(), asked + 1);
  assert_eq!(service.robot_details("me", "finished").await.unwrap().problems, read);
  assert_eq!((fake.detail_calls.load(Ordering::SeqCst), fake.problem_calls.lock().unwrap().len()), (2, asked + 1));
}

/// The profiles of the target, the emergency ones apart: only of those Patronus says that they skip the review; the
/// default of a start is the profile the list names of its last robot (`domain_policy::land::default_profile`)
#[tokio::test]
async fn start_options_keep_the_emergency_profiles_apart() {
  let (fake, client) = start_fake().await;
  let (service, _) = service(client, token("t"));
  let options = service.start_options("atlas", "master").await.unwrap();
  assert!(options.supported);
  assert_eq!(options.target_branch, "master");
  assert_eq!(options.profiles.iter().map(|profile| profile.id.as_str()).collect::<Vec<_>>(), ["default", "broad"]);
  assert_eq!(options.profiles[1].allowed_push_modes, [PatronusPushMode::RebaseAutosquash, PatronusPushMode::DryRun]);
  assert_eq!(options.profiles.iter().map(|profile| profile.skips_review).collect::<Vec<_>>(), [None, None]);
  assert_eq!(
    options
      .emergency_profiles
      .iter()
      .map(|profile| (profile.id.as_str(), profile.skips_review))
      .collect::<Vec<_>>(),
    [("emergency", Some(true))]
  );
  service.start_options("atlas", "master").await.unwrap();
  assert_eq!(fake.start_supported_calls.load(Ordering::SeqCst), 1, "the profiles are cached");
  assert_eq!(fake.detail_calls.load(Ordering::SeqCst), 0, "no robot is read");
}

/// Patronus finds the repository by its alias, on Space and on GitHub alike: the profiles are asked with it, never with
/// the coordinates of Space
#[tokio::test]
async fn the_profiles_are_asked_by_the_alias_of_the_repository() {
  let (fake, client) = start_fake().await;
  let (service, _) = service(client, token("t"));
  service.start_options("atlas", "master").await.unwrap();
  let queries = fake.start_supported_queries.lock().unwrap().clone();
  assert_eq!(
    queries,
    [HashMap::from([
      ("repository".to_string(), "atlas".to_string()),
      ("branchName".to_string(), "master".to_string()),
    ])]
  );
}

#[tokio::test]
async fn starts_a_robot_on_the_pushed_branch_and_keeps_the_branch() {
  let (fake, client) = start_fake().await;
  let (service, _) = service(client, token("t"));
  let robot = service
    .start_robot(
      "atlas",
      "me",
      "refs/heads/me/virtual/IJPL-1",
      "master",
      PatronusPushMode::RebaseAutosquash,
      Some("broad".to_string()),
      None,
    )
    .await
    .unwrap();
  assert_eq!(robot.id, "started");
  // Patronus has not written the profile into the new robot's options yet: the robot knows the one it was started with
  assert_eq!(robot.profile.and_then(|profile| profile.id).as_deref(), Some("broad"));
  assert_eq!(
    fake.last_start(),
    serde_json::json!({
      "type": "CUSTOM",
      "repository": "atlas",
      "robotName": "me/virtual/IJPL-1",
      "sourceBranch": "refs/heads/me/virtual/IJPL-1",
      "targetBranch": "master",
      "mode": "REBASE_AUTOSQUASH",
      "sourceBranchDeletePolicy": "NEVER",
      "mergeProfileId": "broad",
    })
  );
}

#[tokio::test]
async fn a_failed_start_is_never_repeated() {
  let (fake, client) = start_fake().await;
  let (service, _) = service(client, token("t"));
  fake.set_status(503);
  let error = service
    .start_robot("atlas", "me", "refs/heads/me/virtual/IJPL-1", "master", PatronusPushMode::DryRun, None, None)
    .await
    .unwrap_err();
  assert_eq!(error, StartFailure::Refused("no such repository".to_string()));
  assert_eq!(fake.starts.lock().unwrap().len(), 1);

  // nor a 400 right after a push: Patronus fetches the pushed branch while it handles the start
  fake.set_status(400);
  service
    .start_robot("atlas", "me", "refs/heads/me/virtual/IJPL-1", "master", PatronusPushMode::DryRun, None, None)
    .await
    .unwrap_err();
  assert_eq!(fake.starts.lock().unwrap().len(), 2);
}

/// Patronus refuses the start twice because its copy of the pushed branch lags: nothing started, so the start goes
/// again and the third one starts the robot
#[tokio::test]
async fn a_start_whose_branch_patronus_lacks_yet_goes_again_until_it_starts() {
  let (fake, client) = start_fake().await;
  fake.start_lags.store(2, Ordering::SeqCst);
  let (service, _) = service(client.with_retry_delay(Duration::ZERO), token("t"));
  let robot = service
    .start_robot("atlas", "me", "refs/heads/me/virtual/IJPL-1", "master", PatronusPushMode::RebaseAutosquash, None, None)
    .await
    .unwrap();
  assert_eq!(robot.id, "started");
  assert_eq!(fake.starts.lock().unwrap().len(), 3);
}

/// Patronus lacks the pushed branch through every wait: the start is refused in its words after the last one
#[tokio::test]
async fn a_start_whose_branch_patronus_never_gets_is_refused_after_the_last_wait() {
  let (fake, client) = start_fake().await;
  fake.start_lags.store(u32::MAX, Ordering::SeqCst);
  let (service, _) = service(client.with_retry_delay(Duration::ZERO), token("t"));
  let error = service
    .start_robot("atlas", "me", "refs/heads/me/virtual/IJPL-1", "master", PatronusPushMode::RebaseAutosquash, None, None)
    .await
    .unwrap_err();
  let StartFailure::Refused(message) = error else {
    panic!("{error:?}");
  };
  assert!(message.contains("is not an object"), "{message}");
  assert_eq!(fake.starts.lock().unwrap().len(), 6);
}

/// The connection of the start breaks off after Patronus took it: whether a robot runs is not known, and the start is
/// never sent again by itself
#[tokio::test]
async fn a_start_whose_answer_was_lost_is_lost_and_sent_once() {
  let (fake, client) = start_fake().await;
  fake.lose_start_answers.store(true, Ordering::SeqCst);
  let (service, _) = service(client, token("t"));
  let error = service
    .start_robot("atlas", "me", "refs/heads/me/virtual/IJPL-1", "master", PatronusPushMode::RebaseAutosquash, None, None)
    .await
    .unwrap_err();
  assert!(matches!(error, StartFailure::Lost(_)), "{error:?}");
  assert_eq!(fake.starts.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn a_refused_start_shows_the_description_of_patronus_and_lists_no_robot() {
  let (fake, client) = start_fake().await;
  fake.state_only.store(true, Ordering::SeqCst);
  *fake.robots.lock().unwrap() = Some(Vec::new());
  *fake.start_refusal.lock().unwrap() = Some("Patronus is restarting".to_string());
  let (service, _) = service(client, token("t"));
  let error = service
    .start_robot("atlas", "me", "refs/heads/me/stack/air", "master", PatronusPushMode::RebaseAutosquash, None, None)
    .await
    .unwrap_err();
  assert_eq!(error, StartFailure::Refused("Patronus is restarting".to_string()));
  assert_eq!(fake.last_start()["sourceBranch"], "refs/heads/me/stack/air");
  // the refusal is no outage: the robots are still listed, none started
  assert_eq!(fake.robots.lock().unwrap().as_ref().map(Vec::len), Some(0));
  assert_eq!(service.cancel_robot("me", "started-1").await.unwrap_err(), "no such robot");
}

#[tokio::test]
async fn restart_answers_the_new_robot_and_cancel_the_canceling_one() {
  let (fake, client) = start_fake().await;
  let (service, _) = service(client, token("t"));
  assert_eq!(service.restart_robot("me", "finished").await.unwrap().id, "restarted");
  assert_eq!(service.cancel_robot("me", "running").await.unwrap().id, "running");
  assert_eq!(service.robot_status("running").await.unwrap(), PatronusRobotStatus::Canceling);
  assert_eq!((fake.restarts.lock().unwrap().len(), fake.canceled.lock().unwrap().len()), (1, 1));
}

#[tokio::test]
async fn a_fake_of_the_state_only_lists_the_robots_a_start_and_a_restart_start_and_cancels_them() {
  let (fake, client) = start_fake().await;
  fake.state_only.store(true, Ordering::SeqCst);
  *fake.clock.lock().unwrap() = Some(1_704_189_600);
  let (service, _) = service(client, token("t"));
  let source = "refs/heads/me/virtual/IJPL-1";
  let started = service
    .start_robot("atlas", "me", source, "master", PatronusPushMode::DryRun, Some("broad".to_string()), None)
    .await
    .unwrap();
  assert_eq!(
    (started.id.as_str(), started.status, started.push_mode, started.branch_name.as_deref(), started.start_time),
    ("started-1", PatronusRobotStatus::Running, PatronusPushMode::DryRun, Some("IJPL-1"), 1_704_189_601)
  );
  assert_eq!(fake.last_start()["mergeProfileId"], "broad");

  // as Patronus: a running robot is restarted once a cancel made it canceling
  assert_eq!(service.cancel_robot("me", "started-1").await.unwrap().status, PatronusRobotStatus::Canceling);
  let restarted = service.restart_robot("me", "started-1").await.unwrap();
  assert_eq!(
    (restarted.id.as_str(), restarted.push_mode, restarted.branch_name.as_deref(), restarted.start_time),
    ("restarted-1", PatronusPushMode::DryRun, Some("IJPL-1"), 1_704_189_602)
  );
  assert_eq!(service.robot_status("restarted-1").await.unwrap(), PatronusRobotStatus::Running);
  assert_eq!(
    service.restart_robot("me", "restarted-1").await.map(|robot| robot.id).unwrap_err(),
    "Safe Push restarted-1 is still running"
  );
  let listed: Vec<String> = fake
    .robots
    .lock()
    .unwrap()
    .iter()
    .flatten()
    .map(|robot| format!("{} {}", robot["id"], robot["status"]))
    .collect();
  assert_eq!(listed, ["\"started-1\" \"CANCELING\"", "\"restarted-1\" \"RUNNING\""]);
  assert_eq!(service.restart_robot("me", "unknown").await.map(|robot| robot.id).unwrap_err(), "no such robot");
}

#[tokio::test]
async fn an_action_without_a_token_tells_how_to_log_in() {
  let (fake, client) = start_fake().await;
  let (service, _) = service(client, TokenLookup::Missing);
  assert_eq!(service.cancel_robot("me", "running").await.unwrap_err(), "Run ./safePush.cmd once to log in to Patronus");
  assert_eq!(fake.canceled.lock().unwrap().len(), 0);
  // the checks of a push see no robots then
  assert_eq!(service.robots_for_checks("atlas", "me", Vec::new()).await, Vec::new());
}

fn failed_check(name: &str, build_id: &str, attempt: u32, limit: u32) -> FailedCheck {
  FailedCheck {
    name: name.to_string(),
    build_configuration_id: None,
    attempt,
    attempt_limit: Some(limit),
    build_id: build_id.to_string(),
    build_url: Some(format!("https://ci.example/build/{build_id}")),
    failed_tests: None,
    failed_builds: None,
    failed_to_start: None,
    running: false,
  }
}

/// One failed check whose attempt `attempt` has these counts
fn one_failed_check(attempt: &str, failed_tests: u32, failed_to_start: u32) -> serde_json::Value {
  serde_json::json!([
    {"id": "1", "name": "Fast Tests", "buildConfigurationId": "a", "buildConfigurationName": "Aggregator", "status": "FAILURE", "attemptLimit": 1, "attempts": [
      {"id": attempt, "number": 0, "buildId": "100", "buildUrl": "https://ci.example/build/100", "status": "FAILURE",
       "failedTestsNumber": failed_tests, "failedBuildsNumber": 1, "failedToStartBuildsNumber": failed_to_start},
    ]},
    {"id": "2", "buildConfigurationId": "b", "buildConfigurationName": "Compilation", "status": "SUCCESS", "attempts": [
      {"id": "ok", "number": 0, "buildId": "99", "status": "SUCCESS"},
    ]},
  ])
}

fn error_problem(title: &str, subsystem: &str, details: Option<&str>) -> serde_json::Value {
  serde_json::json!({"id": "p", "uniqueId": null, "title": title, "detailsMarkdown": details, "severity": "ERROR", "subsystem": subsystem})
}

#[tokio::test]
async fn the_failure_of_a_finished_robot_is_its_failed_checks_and_error_problems_without_a_request() {
  let (fake, client) = start_fake().await;
  let (service, _) = service(client, token("t"));
  service.robot_details("me", "finished").await.unwrap();
  let failure = service.robot_failure("me", "finished").await.unwrap();
  assert_eq!(fake.detail_calls.load(Ordering::SeqCst), 1, "the failure is read from the cached details");
  assert_eq!(failure.robot.branch_name.as_deref(), Some("IJPL-1"));
  assert!(!failure.running);
  assert_eq!((failure.test_revision.as_deref(), failure.target_revision.as_deref()), (Some("ccc111"), Some("bbb222")));
  // the running Unit Tests of a finished robot don't count, its first attempt was retried
  assert_eq!(
    failure.checks,
    [FailedCheck {
      build_configuration_id: Some("a".to_string()),
      failed_tests: Some(3),
      failed_builds: Some(2),
      failed_to_start: Some(0),
      ..failed_check("Fast Tests", "100", 1, 1)
    }]
  );
  // the approval is a problem too: the caller tells a missing review by its subsystem
  assert_eq!(
    failure.problems,
    [RobotFailureProblem {
      title: "Changes require review approval".to_string(),
      subsystem: Some("OWNERSHIP_REVIEW_APPROVAL_CHECK".to_string()),
      details: None,
    }]
  );
  assert_eq!(failure.kind, RobotFailureKind::Checks);
  assert_eq!((failure.builds, failure.omitted), (None, OmittedFailures::default()));
  assert!(fake.attempt_detail_calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_running_robot_fails_also_by_the_running_checks_with_a_failed_build() {
  let (_, client) = start_fake().await;
  let (service, _) = service(client, token("t"));
  let failure = service.robot_failure("me", "running").await.unwrap();
  assert!(failure.running);
  // Integration Tests runs without a failure yet
  assert_eq!(
    failure.checks.iter().map(|check| (check.name.as_str(), check.attempt, check.running)).collect::<Vec<_>>(),
    [("Fast Tests", 1, false), ("Unit Tests", 2, true)]
  );
  assert_eq!(failure.checks[1].build_url.as_deref(), Some("https://ci.example/build/102"));
}

#[tokio::test]
async fn a_running_robot_retried_check_has_its_last_failed_attempt() {
  let (fake, client) = start_fake().await;
  fake.checks.lock().unwrap().insert(
    "retried".to_string(),
    serde_json::json!([
      {"id": "air", "name": "Air Tests", "buildConfigurationId": "air", "buildConfigurationName": "Air Tests", "status": "RUNNING", "attemptLimit": 3, "attempts": [
        {"id": "air-1", "number": 0, "buildId": "401", "buildUrl": "https://ci.example/build/401", "status": "FAILURE", "failedTestsNumber": 2, "failedBuildsNumber": 1},
        {"id": "air-2", "number": 1, "buildId": "402", "status": "RUNNING", "failedTestsNumber": 0, "failedBuildsNumber": 0}
      ]}
    ]),
  );
  let (service, _) = service(client, token("t"));

  let failure = service.robot_failure("me", "retried").await.unwrap();

  assert_eq!(failure.checks.len(), 1);
  assert_eq!(
    failure.checks[0],
    FailedCheck {
      name: "Air Tests".to_string(),
      build_configuration_id: Some("air".to_string()),
      attempt: 1,
      attempt_limit: Some(3),
      build_id: "401".to_string(),
      build_url: Some("https://ci.example/build/401".to_string()),
      failed_tests: Some(2),
      failed_builds: Some(1),
      failed_to_start: None,
      running: true,
    }
  );
}

#[tokio::test]
async fn the_full_failure_has_the_failed_builds_without_composite_and_ignored_ones_asked_once() {
  let (fake, client) = start_fake().await;
  let (service, _) = service(client, token("t"));
  let failure = service.robot_failure_full("me", "finished", None).await.unwrap();
  let message = |test_id: &str| Some(format!("expected: <true> but was: <false>\n\tat com.intellij.Test{test_id}.run(Test.kt:1)"));
  let test = |name: &str, test_id: &str| FailedTest {
    name: name.to_string(),
    url: Some(format!("https://ci.example/test/{test_id}")),
    message: message(test_id),
    first_failed_before: None,
  };
  assert_eq!(
    failure.builds,
    Some(vec![
      FailedBuild {
        name: "Compile".to_string(),
        project: Some("Product / Build".to_string()),
        build_id: "300".to_string(),
        build_url: Some("https://ci.example/build/300".to_string()),
        failed_to_start: false,
        problems: vec![BuildProblem {
          kind: Some("TC_COMPILATION_ERROR".to_string()),
          details: "Compilation error: Foo.kt:12: unresolved reference: bar".to_string(),
        }],
        failed_tests: vec![],
        log_tail: None,
      },
      FailedBuild {
        name: "Unit Tests".to_string(),
        project: Some("Product / Tests".to_string()),
        build_id: "301".to_string(),
        build_url: Some("https://ci.example/build/301".to_string()),
        failed_to_start: false,
        problems: vec![BuildProblem {
          kind: Some("TC_FAILED_TESTS".to_string()),
          details: "2 tests failed".to_string(),
        }],
        failed_tests: vec![test("com.intellij.FooTest.testBar", "-7"), test("com.intellij.FooTest.testBaz", "-8")],
        log_tail: None,
      },
    ])
  );
  assert_eq!(failure.omitted, OmittedFailures::default());
  assert_eq!(*fake.attempt_detail_calls.lock().unwrap(), ["a0"]);
  assert_eq!(fake.test_run_calls.lock().unwrap().len(), 2);

  // a finished robot does not change: the builds are not asked again
  let again = service.robot_failure_full("me", "finished", None).await.unwrap();
  assert_eq!(again.builds, failure.builds);
  assert_eq!(fake.attempt_detail_calls.lock().unwrap().len(), 1);
  assert_eq!(fake.test_run_calls.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn a_build_in_the_chains_of_two_failed_attempts_is_listed_once() {
  let (fake, client) = start_fake().await;
  let (service, _) = service(client, token("t"));
  let failure = service.robot_failure_full("me", "running", None).await.unwrap();
  let mut asked = fake.attempt_detail_calls.lock().unwrap().clone();
  asked.sort();
  assert_eq!(asked, ["a0", "a2"]);
  let builds: Vec<String> = failure.builds.unwrap().into_iter().map(|build| build.build_id).collect();
  assert_eq!(builds, ["300", "301"]);
  // a running robot is asked again
  service.caches.details.invalidate("running");
  service.robot_failure_full("me", "running", None).await.unwrap();
  assert_eq!(fake.attempt_detail_calls.lock().unwrap().len(), 4);
}

#[tokio::test]
async fn the_full_failure_keeps_to_its_limits_and_tells_what_it_left_out() {
  let (fake, client) = start_fake().await;
  fake.test_runs_overlap.set(8);
  fake.checks.lock().unwrap().insert("finished-big".to_string(), one_failed_check("big", 50, 0));
  let builds: Vec<serde_json::Value> = (0..7)
    .map(|build| {
      let tests: Vec<serde_json::Value> = (0..10)
        .map(|test| serde_json::json!({"name": format!("Test{build}.test{test}"), "url": null, "isIgnoredFailure": false, "buildId": format!("{build}"), "testId": format!("{test}"), "testRunId": "1"}))
        .collect();
      // the last one failed not only on tests
      serde_json::json!({"buildId": format!("{build}"), "buildUrl": null, "buildConfigurationName": format!("Tests {build}"), "isComposite": false,
        "isFailedToStart": false, "isFailedTestsOnlyFailure": build != 6,
        "problems": [{"details": "x".repeat(5000), "type": "TC_FAILED_TESTS", "isIgnoredProblem": false, "problemId": "p"}], "failedTests": tests})
    })
    .collect();
  fake.attempt_builds.lock().unwrap().insert("big".to_string(), serde_json::Value::Array(builds));
  let (service, _) = service(client, token("t"));
  let failure = service.robot_failure_full("me", "finished-big", None).await.unwrap();
  let builds = failure.builds.unwrap();
  assert_eq!(builds.iter().map(|build| build.build_id.as_str()).collect::<Vec<_>>(), ["6", "0", "1", "2", "3"]);
  assert_eq!(builds[0].problems[0].details.len(), 4 * 1024);
  assert_eq!(builds.iter().map(|build| build.failed_tests.len()).sum::<usize>(), 40);
  assert_eq!(builds.iter().flat_map(|build| &build.failed_tests).filter(|test| test.message.is_some()).count(), 20);
  assert_eq!(
    failure.omitted,
    OmittedFailures {
      builds: 2,
      tests: 10,
      messages: 20,
      truncated: true,
    }
  );
  assert_eq!(fake.test_run_calls.lock().unwrap().len(), 20);
  assert_eq!(fake.max_test_runs_in_flight.load(Ordering::SeqCst), 8, "test messages at once");
}

#[tokio::test]
async fn a_list_of_the_full_failure_one_longer_than_its_limit_is_given_whole() {
  let (fake, client) = start_fake().await;
  // builds of failed tests only, `tests[i]` tests in build i
  let failed_builds = |tests: &[usize]| -> serde_json::Value {
    let builds: Vec<serde_json::Value> = tests
      .iter()
      .enumerate()
      .map(|(build, &count)| {
        let tests: Vec<serde_json::Value> = (0..count)
          .map(|test| serde_json::json!({"name": format!("Test{build}.test{test}"), "url": null, "isIgnoredFailure": false, "buildId": format!("{build}"), "testId": format!("{test}"), "testRunId": "1"}))
          .collect();
        serde_json::json!({"buildId": format!("{build}"), "buildUrl": null, "buildConfigurationName": format!("Tests {build}"), "isComposite": false,
          "isFailedToStart": false, "isFailedTestsOnlyFailure": true, "problems": [], "failedTests": tests})
      })
      .collect();
    serde_json::Value::Array(builds)
  };
  // 6 builds of 21 tests: one more than the limits of the builds (5) and of the messages (20)
  fake.checks.lock().unwrap().insert("finished-six".to_string(), one_failed_check("six", 21, 0));
  fake.attempt_builds.lock().unwrap().insert("six".to_string(), failed_builds(&[4, 4, 4, 3, 3, 3]));
  // 41 tests: one more than the limit of the names (40)
  fake.checks.lock().unwrap().insert("finished-names".to_string(), one_failed_check("names", 41, 0));
  fake.attempt_builds.lock().unwrap().insert("names".to_string(), failed_builds(&[21, 20]));
  let (service, _) = service(client, token("t"));

  let six = service.robot_failure_full("me", "finished-six", None).await.unwrap();
  let builds = six.builds.unwrap();
  assert_eq!(builds.len(), 6);
  assert_eq!(builds.iter().flat_map(|build| &build.failed_tests).filter(|test| test.message.is_some()).count(), 21);
  assert_eq!(six.omitted, OmittedFailures::default());

  let names = service.robot_failure_full("me", "finished-names", None).await.unwrap();
  assert_eq!(names.builds.unwrap().iter().map(|build| build.failed_tests.len()).sum::<usize>(), 41);
  assert_eq!(names.omitted.tests, 0);
  // the messages leave out more than one: the first 20
  assert_eq!(names.omitted.messages, 21);
}

#[tokio::test]
async fn the_kind_of_a_failure_decides_the_first_step() {
  let (fake, client) = start_fake().await;
  let set = |robot: &str, checks: serde_json::Value, problems: Vec<serde_json::Value>| {
    fake.checks.lock().unwrap().insert(robot.to_string(), checks);
    fake.problems.lock().unwrap().insert(robot.to_string(), serde_json::Value::Array(problems));
  };
  let passed =
    serde_json::json!([{"id": "1", "buildConfigurationName": "Aggregator", "status": "SUCCESS", "attempts": [{"id": "ok", "number": 0, "buildId": "1", "status": "SUCCESS"}]}]);
  set("finished-infra", one_failed_check("x", 0, 2), vec![]);
  set("finished-tests", one_failed_check("x", 3, 2), vec![]);
  set(
    "finished-massive",
    one_failed_check("x", 900, 0),
    vec![error_problem("Too many tests failed", "MASSIVE_TEST_FAILURE_DETECTOR", None)],
  );
  let conflict = format!("CONFLICT (content): Merge conflict in Foo.kt\n{}", "y".repeat(5000));
  set(
    "finished-rebase",
    passed.clone(),
    vec![error_problem("Cannot rebase onto master", "VCS_INIT", Some(&conflict))],
  );
  set("finished-nothing", passed, vec![]);
  let (service, _) = service(client, token("t"));
  let kind = async |robot: &str| service.robot_failure("me", robot).await.unwrap().kind;
  // only builds that never started: the CI, a restart is the first step
  assert_eq!(kind("finished-infra").await, RobotFailureKind::Infrastructure);
  assert_eq!(kind("finished-tests").await, RobotFailureKind::Checks);
  assert_eq!(kind("finished-massive").await, RobotFailureKind::Massive);
  assert_eq!(kind("finished-nothing").await, RobotFailureKind::Unknown);
  let rebase = service.robot_failure("me", "finished-rebase").await.unwrap();
  assert_eq!(rebase.kind, RobotFailureKind::Patronus);
  let details = rebase.problems[0].details.as_deref().unwrap();
  assert!(details.starts_with("CONFLICT (content)") && details.len() == 4 * 1024);
  assert!(rebase.omitted.truncated);
}

#[tokio::test]
async fn the_teamcity_cli_adds_the_log_of_a_build_that_failed_not_only_on_tests_and_whether_a_test_failed_before() {
  let (fake, client) = start_fake().await;
  let dir = tempfile::tempdir().unwrap();
  let shown = dir.path().display();
  std::fs::write(
    dir.path().join("tests.json"),
    r#"{"testOccurrence": [{"name": "com.intellij.FooTest.testBar", "firstFailed": {"build": {"id": 290}}}, {"name": "com.intellij.FooTest.testBaz"}]}"#,
  )
  .unwrap();
  let binary = fake_executable(
    dir.path(),
    "teamcity",
    &format!(
      r#"echo "$*" >> '{shown}/calls'
case "$1 $2" in
  "auth status") echo '[{{"server": "https://ci.example/", "status": "authenticated"}}]' ;;
  "run log") echo "the log of $3" ;;
  "run tests") cat '{shown}/tests.json' ;;
esac"#
    ),
  );
  let teamcity = TeamCityCli::open(binary, Duration::from_secs(10)).await.unwrap();
  let (service, _) = service(client, token("t"));
  let failure = service.robot_failure_full("me", "finished", Some(&teamcity)).await.unwrap();
  // the CLI read every build: no server waits for its sign-in
  assert_eq!(failure.teamcity_unavailable_at, None);
  let builds = failure.builds.unwrap();
  assert_eq!(
    builds.iter().map(|build| (build.build_id.as_str(), build.log_tail.as_deref())).collect::<Vec<_>>(),
    [("300", Some("the log of 300")), ("301", None)]
  );
  assert_eq!(builds[1].failed_tests.iter().map(|test| test.first_failed_before).collect::<Vec<_>>(), [Some(true), None]);
  let mut calls: Vec<String> = std::fs::read_to_string(dir.path().join("calls")).unwrap().lines().map(str::to_string).collect();
  calls.sort();
  assert_eq!(
    calls,
    [
      "auth status --json --no-input --no-color",
      "run log 300 --tail 150 --raw --no-input --no-color",
      "run tests 301 --failed --json --limit 500 --no-input --no-color",
    ]
  );
  // the builds without the CLI are another answer
  let without = service.robot_failure_full("me", "finished", None).await.unwrap();
  // the server of the builds, for the sign-in of the CLI
  assert_eq!(without.teamcity_unavailable_at.as_deref(), Some("https://ci.example"));
  assert_eq!(without.builds.unwrap()[0].log_tail, None);
  assert_eq!(fake.attempt_detail_calls.lock().unwrap().len(), 2);
}

/// A start, a restart and a cancel change the robots, so the page's next full list asks Patronus instead of reusing the
/// one just fetched: a reused list would show the robot the page canceled still running and lack the one it started.
/// Only the page's lists are at stake: the check of the app's push (`robots_for_checks`) never answers from a kept list
#[tokio::test]
async fn a_start_a_restart_and_a_cancel_forget_the_full_list() {
  let (fake, client) = start_fake().await;
  fake.state_only.store(true, Ordering::SeqCst);
  let (service, _) = service(client, token("t"));
  let statuses =
    |result: domain_types::patronus::PatronusRobotsResult| -> Vec<(String, PatronusRobotStatus)> { result.robots.into_iter().map(|robot| (robot.id, robot.status)).collect() };
  assert_eq!(statuses(service.robots("atlas", "me", &RobotsAsk::mine(), false).await), []);
  let source = "refs/heads/me/virtual/IJPL-1";
  service
    .start_robot("atlas", "me", source, "master", PatronusPushMode::RebaseAutosquash, None, None)
    .await
    .unwrap();
  assert_eq!(
    statuses(service.robots("atlas", "me", &RobotsAsk::mine(), false).await),
    [("started-1".to_string(), PatronusRobotStatus::Running)]
  );
  service.cancel_robot("me", "started-1").await.unwrap();
  assert_eq!(
    statuses(service.robots("atlas", "me", &RobotsAsk::mine(), false).await),
    [("started-1".to_string(), PatronusRobotStatus::Canceling)]
  );
  service.restart_robot("me", "started-1").await.unwrap();
  assert_eq!(service.robots("atlas", "me", &RobotsAsk::mine(), false).await.robots.len(), 2);
  assert_eq!(fake.list_calls.load(Ordering::SeqCst), 4);
}
