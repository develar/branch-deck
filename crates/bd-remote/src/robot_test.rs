use crate::robot_command::{RobotArgs, robot_after_wait};
use bd_cli::fixture_test::writable_state;
use bd_cli::fixture_test::{PREFIX, assert_error, bd_in, commit_all, git, run_json, write};
use bd_cli::remote_fixture_test::{AUTH, STACK, Space, assert_schema, fake_github, forking_stack, minutes_ago, own_pull_request, reviewed_on_github, stack_robot};
use bd_core::context::{RepoContext, RepoOptions};
use git_ops::revs::short_id;
use pretty_assertions::assert_eq;
use robot_watch::watch::Clock;
use serde_json::{Value, json};
use std::time::Duration;
use test_utils::fake_executable::fake_executable;

/// `(commit, state)` of each commit of the map
fn commit_states(output: &Value) -> Vec<(Value, Value)> {
  output["commits"]
    .as_array()
    .unwrap_or_else(|| panic!("no commits in {output}"))
    .iter()
    .map(|commit| (commit["commit"].clone(), commit["state"].clone()))
    .collect()
}

#[test_log::test]
fn a_failed_robot_says_why_and_which_local_commits_it_tested() {
  let space = Space::new(&["(auth) Add auth", "(auth) Add login"]);
  space.sync();
  let tested = space.local_tip(AUTH);
  space.add_robot("finished", "FAILURE", "auth", &tested);
  // a fix since the robot ran, synced
  write(&space.repo, "fix.txt", "fix");
  commit_all(&space.repo, "(auth) Fix login", 1_700_000_900);
  space.sync();
  let before = writable_state(&space.repo);

  let output = space.robot_ok(&["auth"]);
  assert_eq!(writable_state(&space.repo), before, "brd robot is read only");
  assert_eq!(
    output["robot"],
    json!({
      "id": "finished", "name": "IJPL-1 fix the cache", "state": "failure", "mode": "safe_push", "commit": short_id(&tested),
      "url": output["robot"]["url"], "running": false, "profile": {"id": "broad", "name": "Broad Change"}, "target": "master",
      "started_at": output["robot"]["started_at"], "finished_at": output["robot"]["finished_at"],
    })
  );
  // the fixtures start a robot three hours ago and finish it an hour later
  assert_eq!(output["robot"]["finished_at"].as_u64().unwrap() - output["robot"]["started_at"].as_u64().unwrap(), 3600);
  let failure = &output["failure"];
  assert_eq!(failure["kind"], json!("checks"));
  assert_eq!((failure["test_revision"].clone(), failure["target_revision"].clone()), (json!("ccc111"), json!("bbb222")));
  // a finished robot: only the failed checks, by their last attempt
  assert_eq!(
    failure["checks"],
    json!([{"name": "Fast Tests", "build_configuration_id": "a", "attempt": 1, "attempt_limit": 1, "build_id": "100",
      "build_url": "https://ci.example/build/100", "failed_tests": 3, "failed_builds": 2, "failed_to_start": 0}])
  );
  assert_eq!(
    failure["problems"],
    json!([{"title": "Changes require review approval", "subsystem": "OWNERSHIP_REVIEW_APPROVAL_CHECK"}])
  );
  assert_eq!(failure.get("builds"), None, "builds only with --full");

  // by the ids of the checked-out branch, newest first: the fix is not tested
  let head: Vec<String> = git(&space.repo, &["rev-list", "--max-count=3", "HEAD"]).lines().map(|id| id[..8].to_string()).collect();
  assert_eq!(
    commit_states(&output),
    [(json!(head[0]), json!("added")), (json!(head[1]), json!("tested")), (json!(head[2]), json!("tested"))]
  );
  assert_eq!(output["commits"][0]["subject"], json!("(auth) Fix login"));
  assert_eq!(output["head_branch"], json!("master"));
  assert_eq!((output.get("source_missing"), output.get("virtual_behind_head")), (None, None));

  // a commit the virtual branch doesn't have yet is not in the map; --full-ids prints full ids
  write(&space.repo, "later.txt", "later");
  let later = commit_all(&space.repo, "(auth) Later", 1_700_001_000);
  let (exit_code, output) = space.robot(&["auth", "--full-ids"]);
  assert_eq!(exit_code, 0, "{output}");
  assert_eq!(output["virtual_behind_head"], json!(true));
  let commits = commit_states(&output);
  assert!(commits.iter().all(|(commit, _)| *commit != json!(later)), "{output}");
  assert_eq!(commits[0].0.as_str().unwrap().len(), 40, "{output}");
}

#[test_log::test]
fn full_adds_the_failed_builds_their_tests_and_the_log_tails_of_the_teamcity_cli() {
  let space = Space::new(&["(auth) Add auth"]);
  space.sync();
  space.add_robot("finished", "FAILURE", "auth", &space.local_tip(AUTH));
  let teamcity = fake_executable(
    space.home.path(),
    "teamcity",
    r#"case "$1 $2" in
  "auth status") echo '[{"server": "https://ci.example", "status": "authenticated"}]' ;;
  "run log") echo "Compilation failed: Foo.kt:12" ;;
  "run tests") echo '{"testOccurrence": [{"name": "com.intellij.FooTest.testBar", "firstFailed": {"build": {"id": 290}}}]}' ;;
esac"#,
  );
  let environment = bd_core::context::Environment {
    teamcity: Some(teamcity),
    ..space.environment()
  };

  let (exit_code, output) = run_json(&environment, &["--prefix", PREFIX, "robot", "auth", "--full"]);
  assert_eq!(exit_code, 0, "{output}");
  assert_schema(&space, &output);
  let builds = output["failure"]["builds"].as_array().unwrap_or_else(|| panic!("no builds in {output}"));
  // the composite aggregator is left out, the compilation comes first, the ignored problem and test are left out
  assert_eq!(
    builds.iter().map(|build| build["name"].clone()).collect::<Vec<_>>(),
    [json!("Compile"), json!("Unit Tests")]
  );
  assert_eq!(
    builds[0]["problems"],
    json!([{"kind": "TC_COMPILATION_ERROR", "details": "Compilation error: Foo.kt:12: unresolved reference: bar"}])
  );
  assert!(builds[0]["log_tail"].as_str().unwrap().contains("Compilation failed: Foo.kt:12"), "{output}");
  assert_eq!(builds[1].get("log_tail"), None, "a build that failed only on tests has no log tail");
  let tests = builds[1]["failed_tests"].as_array().unwrap();
  assert_eq!(
    tests
      .iter()
      .map(|test| (test["name"].clone(), test.get("first_failed_before").cloned()))
      .collect::<Vec<_>>(),
    [(json!("com.intellij.FooTest.testBar"), Some(json!(true))), (json!("com.intellij.FooTest.testBaz"), None)]
  );
  assert!(tests[0]["message"].as_str().unwrap().starts_with("expected: <true> but was: <false>"), "{output}");
  assert_eq!(output["failure"]["omitted"], json!({"builds": 0, "tests": 0, "messages": 0, "truncated": false}));
}

#[test_log::test]
fn a_running_robot_whose_required_check_failed_is_failing() {
  let space = Space::new(&["(auth) Add auth"]);
  space.sync();
  // the fake answers `robot_is_failing` for the robot `running`
  space.add_robot("running", "RUNNING", "auth", &space.local_tip(AUTH));

  let output = space.robot_ok(&["auth"]);
  assert_eq!((output["robot"]["state"].clone(), output["robot"]["running"].clone()), (json!("running"), json!(true)));
  assert_eq!(output["robot"].get("finished_at"), None);
  // the running check whose attempt has a failed build is listed, running
  let checks: Vec<(Value, Option<Value>)> = output["failure"]["checks"]
    .as_array()
    .unwrap()
    .iter()
    .map(|check| (check["name"].clone(), check.get("running").cloned()))
    .collect();
  assert_eq!(checks, [(json!("Fast Tests"), None), (json!("Unit Tests"), Some(json!(true)))]);
  assert_eq!(commit_states(&output), [(output["commits"][0]["commit"].clone(), json!("tested"))]);
}

#[test_log::test]
fn a_successful_robot_has_no_failure_and_a_branch_without_one_has_no_robot() {
  let space = Space::new(&["(auth) Add auth"]);
  space.sync();
  space.set_robots(Vec::new());
  let output = space.robot_ok(&["auth"]);
  assert_eq!(output["robot"], Value::Null);
  assert_eq!((output.get("failure"), output.get("commits")), (None, None));

  space.add_robot("done", "SUCCESS", "auth", &space.local_tip(AUTH));
  let output = space.robot_ok(&["auth"]);
  assert_eq!(
    (output["robot"]["id"].clone(), output["robot"]["state"].clone(), output["robot"]["running"].clone()),
    (json!("done"), json!("success"), json!(false))
  );
  assert_eq!((output.get("failure"), output.get("commits"), output.get("head_branch")), (None, None, None));

  let (exit_code, output) = space.robot(&["nope"]);
  assert_error(&output, exit_code, (2, "unknown_branch"));
}

/// A Safe Merge someone else started from the merge request of the pushed branch (a reviewer after the approval) is
/// the robot of the branch, though no list of the user's robots has it: `brd robot` reports it with who started it, as
/// the session of the app shows it
#[test_log::test]
fn robot_reports_a_safe_merge_someone_else_started_on_the_branch() {
  let space = Space::new(&["(auth) Add auth"]);
  space.sync();
  git(&space.repo, &["push", "--quiet", "origin", AUTH]);
  let mut reviewers = bd_cli::remote_fixture_test::robot("reviewers", "RUNNING", "auth", &space.local_tip(AUTH));
  reviewers["owner"] = json!({"type": "USER", "id": "2", "name": "Jane Doe"});
  reviewers["type"] = json!("SPACE_SAFE_MERGE");
  // the details answer the owner too
  space.fake.details.lock().unwrap().insert("reviewers".to_string(), reviewers.clone());
  space.set_robots(vec![reviewers]);
  let output = space.robot_ok(&["auth"]);
  assert_eq!(
    (output["robot"]["id"].clone(), output["robot"]["state"].clone(), output["robot"]["started_by"].clone()),
    (json!("reviewers"), json!("running"), json!("Jane Doe"))
  );
}

/// D7: a merged Safe Push lists the open pull requests of the branches it landed whole (auth, which login is built on,
/// its pull request at the tip of auth), which the app closes, its own too as it started through the API (one it
/// started from by its comment is Patronus' to close); brd closes none: nothing is written to GitHub. A robot that
/// didn't merge lists none
#[test_log::test]
fn a_merged_robot_lists_the_pull_requests_its_landing_closes_and_closes_none() {
  let space = Space::new(&["(auth) Add auth", "(auth/login) Add form"]);
  space.sync();
  let login = "test-user/virtual/login";
  let pull_request = |number: u32, branch: &str| {
    let mut pull_request = own_pull_request();
    pull_request["number"] = json!(number);
    pull_request["url"] = json!(format!("https://github.com/acme/monorepo/pull/{number}"));
    pull_request["headRefName"] = json!(branch);
    pull_request["headRefOid"] = json!(space.local_tip(branch));
    pull_request
  };
  let (github, url) = fake_github(&space, &[pull_request(5, AUTH), pull_request(6, login)]);
  let environment = reviewed_on_github(&space, &url);
  space.add_robot("running", "RUNNING", "login", &space.local_tip(login));
  let robot = |args: &[&str]| {
    let (exit_code, output) = run_json(&environment, &[&["--prefix", PREFIX, "robot"], args].concat());
    assert_eq!(exit_code, 0, "{output}");
    output
  };
  assert_eq!(robot(&["login"]).get("closes"), None, "a robot that didn't merge");

  space.add_robot("merged", "SUCCESS", "login", &space.local_tip(login));
  let output = robot(&["login", "--robot", "merged"]);
  assert_eq!(output["closes"], json!([{"branch": "auth", "number": 5}, {"branch": "login", "number": 6}]));
  let writes: Vec<String> = github
    .requests()
    .iter()
    .filter(|request| request.method != "GET" && request.path != "/graphql")
    .map(|request| format!("{} {}", request.method, request.path))
    .collect();
  assert_eq!(writes, Vec::<String>::new(), "brd closes none");
}

#[test_log::test]
fn robot_takes_a_robot_by_id_of_the_branch_only() {
  let space = Space::new(&["(auth) Add auth", "(login) Add login"]);
  space.sync();
  space.add_robot("finished-old", "FAILURE", "auth", &space.local_tip(AUTH));
  space.add_robot("running-new", "RUNNING", "auth", &space.local_tip(AUTH));
  space.add_robot("finished-login", "FAILURE", "login", &space.local_tip("test-user/virtual/login"));

  // a running robot wins
  let (_, output) = space.robot(&["auth"]);
  assert_eq!(output["robot"]["id"], json!("running-new"), "{output}");

  let (exit_code, output) = space.robot(&["auth", "--robot", "finished-old"]);
  assert_eq!(exit_code, 0, "{output}");
  assert_eq!((output["robot"]["id"].clone(), output["failure"]["kind"].clone()), (json!("finished-old"), json!("checks")));

  let (exit_code, output) = space.robot(&["auth", "--robot", "finished-login"]);
  assert_error(&output, exit_code, (2, "invalid_arguments"));
  assert_eq!(
    output["error"]["message"],
    json!(format!(
      "Robot finished-login runs on login, not on auth: `{} robot login --robot finished-login`",
      bd_in(&space.repo)
    ))
  );
}

#[test_log::test]
fn robot_without_a_token_or_space_asks_nothing() {
  let space = Space::new(&["(auth) Add auth"]);
  let environment = bd_core::context::Environment {
    home: Some(space.repo.path().join("no-home")),
    ..space.environment()
  };
  let (exit_code, output) = run_json(&environment, &["--prefix", PREFIX, "robot", "auth"]);
  assert_error(&output, exit_code, (4, "not_logged_in"));

  git(&space.repo, &["remote", "set-url", "origin", space.repo.path().to_str().unwrap()]);
  let (exit_code, output) = space.robot(&["auth"]);
  assert_error(&output, exit_code, (4, "not_patronus"));
  assert_eq!(space.fake.list_calls.load(std::sync::atomic::Ordering::SeqCst), 0);
}

#[test_log::test]
fn a_newer_robot_of_a_stacked_branch_tells_the_parent_with_the_commits_of_the_whole_stack() {
  let space = Space::new(&["(auth) Add auth", "(auth/login) Add form"]);
  space.sync();
  space.add_robot("finished-own", "FAILURE", "auth", &space.local_tip(AUTH));
  // the Safe Push of the child built the parent too, an hour later
  space.add_robot("finished-child", "FAILURE", "login", &space.local_tip("test-user/virtual/login"));
  for robot in space.fake.robots.lock().unwrap().iter_mut().flatten().filter(|robot| robot["id"] == "finished-child") {
    robot["startDateTime"] = json!(minutes_ago(120));
  }
  space.fake.details.lock().unwrap().get_mut("finished-child").unwrap()["startDateTime"] = json!(minutes_ago(120));

  let output = space.robot_ok(&["auth"]);
  assert_eq!((output["robot"]["id"].clone(), output["robot_branch"].clone()), (json!("finished-child"), json!("login")));
  assert_eq!(commit_branches(&output), [(json!("login"), json!("tested")), (json!("auth"), json!("tested"))]);

  // the child's own robot is its own
  let output = space.robot_ok(&["login"]);
  assert_eq!((output["robot"]["id"].clone(), output.get("robot_branch")), (json!("finished-child"), None));
  // the parent's robot by id, as the child's is
  let output = space.robot_ok(&["auth", "--robot", "finished-own"]);
  assert_eq!(output.get("robot_branch"), None);
}

/// The robot of the whole stack runs on the stack branch of its root: `--whole-stack` of any branch of the stack finds
/// it, and a newer one wins for a branch of the stack, as a newer robot of a branch stacked on it does, named by
/// `stack_root`; the stack branch has no mapping notes, so its failure maps no commits
#[test_log::test]
fn the_robot_of_the_whole_stack_is_found_from_any_branch_of_it() {
  let space = forking_stack();
  space.sync();
  space.add_robot("own", "FAILURE", "login", &space.local_tip("test-user/virtual/login"));
  let mut whole = stack_robot("whole", "FAILURE", &space.local_tip(STACK));
  // an hour after the branch's own
  whole["startDateTime"] = json!(minutes_ago(120));
  space.add_listed_robot("whole", whole);

  let output = space.robot_ok(&["login"]);
  assert_eq!(
    (output["robot"]["id"].clone(), output["stack_root"].clone(), output.get("robot_branch")),
    (json!("whole"), json!("auth"), None)
  );
  // the robot built the commits of every branch of the stack, each named with its branch
  assert_eq!(
    (output["failure"]["kind"].clone(), commit_branches(&output)),
    (
      json!("checks"),
      vec![(json!("session"), json!("tested")), (json!("login"), json!("tested")), (json!("auth"), json!("tested"))]
    )
  );
  let output = space.robot_ok(&["session", "--whole-stack"]);
  assert_eq!((output["robot"]["id"].clone(), output["stack_root"].clone()), (json!("whole"), json!("auth")));
  // the branch's own robot by id, and the whole stack's for a branch of it
  let output = space.robot_ok(&["login", "--robot", "own"]);
  assert_eq!((output["robot"]["id"].clone(), output.get("stack_root")), (json!("own"), None));
  let output = space.robot_ok(&["session", "--robot", "whole"]);
  assert_eq!(output["stack_root"], json!("auth"));
  // with --whole-stack, only the whole stack's
  let (exit_code, output) = space.robot(&["session", "--whole-stack", "--robot", "own"]);
  assert_error(&output, exit_code, (2, "invalid_arguments"));
  assert!(
    output["error"]["message"]
      .as_str()
      .unwrap()
      .contains(&format!("`{} robot login --robot own`", bd_in(&space.repo))),
    "{output}"
  );
}

/// The branch and the state of each commit of a robot's output, newest first
fn commit_branches(output: &Value) -> Vec<(Value, Value)> {
  output["commits"]
    .as_array()
    .unwrap()
    .iter()
    .map(|commit| (commit["branch"].clone(), commit["state"].clone()))
    .collect()
}

/// The time of a wait that the test moves its robot in
struct Steps<'a> {
  now: u64,
  pauses: Vec<Duration>,
  step: &'a mut dyn FnMut(usize),
}

impl Clock for Steps<'_> {
  fn now(&self) -> u64 {
    self.now
  }

  fn pause(&mut self, duration: Duration) {
    self.now += duration.as_secs();
    self.pauses.push(duration);
    (self.step)(self.pauses.len());
  }
}

/// `brd robot --wait` answers once the robot it found has ended: a newer robot of the branch changes nothing about it.
/// Between two reads it waits a minute, here moved by the test
#[test_log::test]
fn a_wait_answers_at_the_end_of_the_robot_it_found() {
  let space = Space::new(&["(auth) Add auth"]);
  space.sync();
  let tip = space.local_tip(AUTH);
  space.add_robot("found", "RUNNING", "auth", &tip);
  space.fake.checks.lock().unwrap().insert("found".to_string(), json!([]));
  let environment = space.environment();
  let context = RepoContext::resolve(
    &environment,
    &RepoOptions {
      repo: None,
      prefix: Some(PREFIX),
      full_ids: false,
      no_cache: false,
    },
  )
  .unwrap();
  let args = RobotArgs {
    branch: Some("auth".to_string()),
    wait: true,
    ..RobotArgs::default()
  };

  let mut step = |pause| match pause {
    1 => space.add_robot("newer", "RUNNING", "auth", &tip),
    2 => {
      space.fake.details.lock().unwrap().get_mut("found").unwrap()["status"] = json!("SUCCESS");
    }
    _ => panic!("the robot ended"),
  };
  let mut clock = Steps {
    now: 0,
    pauses: Vec::new(),
    step: &mut step,
  };
  let output = robot_after_wait(&context, &args, &environment, &mut clock).unwrap();
  let state = output.robot.unwrap();
  assert_eq!((state.summary.id.as_str(), state.running), ("found", false));
  assert_eq!(output.wait.unwrap().next, None);
  assert_eq!(clock.pauses, [Duration::from_mins(1); 2]);
}

/// A robot that will fail ends the wait while it still runs: the agent fixes it now, not hours later. `next` waits on
/// from there. A branch without a robot has nothing to wait for
#[test_log::test]
fn a_wait_ends_at_the_first_failed_check_and_without_a_robot_at_once() {
  let space = Space::new(&["(auth) Add auth"]);
  space.sync();
  let output = space.robot_ok(&["auth", "--wait"]);
  assert_eq!((&output["robot"], output.get("events")), (&Value::Null, None));
  // the fake answers `robot_is_failing` for the robot `running`
  space.add_robot("running", "RUNNING", "auth", &space.local_tip(AUTH));
  let output = space.robot_ok(&["auth", "--wait"]);
  assert_eq!(output["robot"]["running"], json!(true));
  assert!(output["robot"]["failing"] == json!(true) && output["failure"].is_object(), "{output}");
  let kinds: Vec<&Value> = output["events"].as_array().unwrap().iter().map(|event| &event["kind"]).collect();
  assert_eq!(
    kinds,
    ["check_failed", "check_failed", "cannot_succeed"],
    "without the teamcity CLI every failed check is told"
  );
  let after = output["after"].as_str().unwrap();
  let next = output["next"].as_str().unwrap();
  assert!(next.contains(" robot auth --robot running --wait --after ") && next.ends_with(after), "{next}");

  // what was told is not told again: only the end is left
  space.fake.details.lock().unwrap().get_mut("running").unwrap()["status"] = json!("SUCCESS");
  let output = space.robot_ok(&["auth", "--robot", "running", "--wait", "--after", after]);
  assert_eq!(output.get("events"), None, "the robot had ended before this wait");
}

/// A robot of anyone, by its id or by its URL, outside every repository
#[test_log::test]
fn a_wait_needs_no_branch_for_a_robot_by_id_or_url() {
  let id = "5b618e83-4554-4683-9333-91e5594da5e9";
  let space = Space::new(&["(auth) Add auth"]);
  space.add_robot(id, "SUCCESS", "of-someone-else", &space.local_tip("master"));
  let outside = bd_core::context::Environment {
    cwd: space.home.path().to_path_buf(),
    ..space.environment()
  };
  let url = format!("https://patronus.labs.jb.gg/robot/{id}");
  for target in [id, &url] {
    let (exit_code, output) = run_json(&outside, &["robot", "--robot", target, "--wait"]);
    assert_eq!(exit_code, 0, "{output}");
    assert_eq!(output["robot"]["id"], json!(id));
    assert_eq!(output["events"], json!([{"kind": "ended", "status": "success", "problems": []}]));
  }
  let (exit_code, output) = run_json(&outside, &["robot", "--robot", id]);
  assert_error(&output, exit_code, (2, "invalid_arguments"));
  let (exit_code, output) = run_json(&outside, &["robot", "--robot", "auth", "--wait"]);
  assert_error(&output, exit_code, (2, "invalid_arguments"));
}
