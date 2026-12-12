use bd_cli::fixture_test::assert_covered;
use bd_cli::fixture_test::{PREFIX, assert_error, bd_in, commit_all, git, next_steps, run_json, write};
use bd_cli::remote_fixture_test::{STACK, Space, forking_stack, minutes_ago, robot};
use pretty_assertions::assert_eq;
use serde_json::{Value, json};

/// `auth` and `login` built on it on Space, synced: the Safe Push of login merged on login as the sync built it
fn merged_login() -> Space {
  let space = Space::new(&["(auth) Add auth", "(auth/login) Add login"]);
  sync(&space);
  space.set_robots(vec![merged(&space, "merged", "login", &minutes_ago(90))]);
  space
}

fn sync(space: &Space) {
  let (exit_code, output) = bd(space, &["sync"]);
  assert_eq!(exit_code, 0, "{output}");
}

/// What a refusal of a branch that landed says to do
const UPDATE: &str = "once the user approved, `brd update` archives what landed";

/// `bd --prefix test-user <args>` in the repository of `space`
pub(crate) fn bd(space: &Space, args: &[&str]) -> (i32, Value) {
  let mut all_args = vec!["--prefix", PREFIX];
  all_args.extend_from_slice(args);
  run_json(&space.environment(), &all_args)
}

/// `landed_by` of `name` in `brd status`
fn landed_by<'a>(status: &'a Value, name: &str) -> &'a Value {
  let branch = status["branches"].as_array().unwrap().iter().find(|branch| branch["name"] == json!(name)).unwrap();
  &branch["landed_by"]
}

/// The short id of `rev`, as `bd` prints it
fn short(space: &Space, rev: &str) -> String {
  git(&space.repo, &["rev-parse", rev])[..8].to_string()
}

/// `brd status` of `space`, every field of it in `brd schema`
fn covered_status(space: &Space) -> Value {
  let (exit_code, status) = bd(space, &["status"]);
  assert_eq!(exit_code, 0, "{status}");
  let (_, schema) = run_json(&space.environment(), &["schema", "--all"]);
  assert_covered(&schema["outputs"]["status"], &schema["outputs"]["status"], &status, "status");
  status
}

#[test_log::test]
fn status_names_the_branches_a_merged_safe_push_landed_and_what_is_left_of_them() {
  let space = merged_login();
  let status = covered_status(&space);
  let (auth, login) = (short(&space, "HEAD~1"), short(&space, "HEAD"));
  // login is the robot's own, auth it is built on: all of both landed
  assert_eq!(landed_by(&status, "auth")["branch"], json!("login"));
  assert_eq!(landed_by(&status, "auth")["commits"], json!([auth]));
  assert_eq!(landed_by(&status, "auth").get("after"), None);
  assert_eq!(landed_by(&status, "login")["commits"], json!([login]));
  assert_eq!(landed_by(&status, "login")["robot"]["state"], json!("success"));

  // a new commit of auth rebuilds login on it: by content, the new commit is the only work left of auth
  write(&space.repo, "token.txt", "token\n");
  let check = commit_all(&space.repo, "(auth) Check the token", 1_700_000_900)[..8].to_string();
  sync(&space);
  let (_, status) = bd(&space, &["status"]);
  assert_eq!(landed_by(&status, "auth")["after"], json!([check]));
  assert_eq!(landed_by(&status, "auth")["commits"], json!([auth]));
  assert_eq!(landed_by(&status, "login").get("after"), None);

  // the brief view says it compactly
  let (_, brief) = bd(&space, &["status", "--brief"]);
  let (_, schema) = run_json(&space.environment(), &["schema", "--all"]);
  assert_covered(&schema["outputs"]["status_brief"], &schema["outputs"]["status_brief"], &brief, "status_brief");
  let mut briefs: Vec<(String, Value)> = brief["branches"]
    .as_array()
    .unwrap()
    .iter()
    .map(|branch| (branch["name"].as_str().unwrap().to_string(), branch["landed_by"].clone()))
    .collect();
  briefs.sort_by(|a, b| a.0.cmp(&b.0));
  assert_eq!(
    briefs,
    [
      ("auth".to_string(), json!({"branch": "login", "after": 1})),
      ("login".to_string(), json!({"branch": "login", "after": 0})),
    ]
  );
}

#[test_log::test]
fn push_and_safe_push_refuse_a_branch_a_merged_safe_push_landed_whole() {
  let space = merged_login();
  let brd = bd_in(&space.repo);
  let (_, status) = bd(&space, &["status"]);
  let url = landed_by(&status, "login")["robot"]["url"].as_str().unwrap().to_string();
  for (args, message) in [
    (
      vec!["push", "login"],
      format!("Nothing was pushed: login merged into master with its Safe Push ({url}): nothing of it is left to push; {UPDATE}"),
    ),
    (
      vec!["push", "auth"],
      format!("Nothing was pushed: auth landed in master with the Safe Push of login ({url}): nothing of it is left to push; {UPDATE}"),
    ),
    (
      vec!["safe-push", "login"],
      format!("Nothing was pushed or started: login merged into master with its Safe Push ({url}): nothing of it is left to land; {UPDATE}"),
    ),
  ] {
    let (exit_code, output) = bd(&space, &args);
    assert_error(&output, exit_code, (4, "landed"));
    assert_eq!(output["error"]["message"], json!(message), "{args:?}");
    // the update moves the checked out branch: the user's to approve
    assert_eq!(next_steps(&output["error"]), [(format!("{brd} update"), true)], "{args:?}");
  }
  let (exit_code, check) = bd(&space, &["safe-push", "login", "--dry-run"]);
  assert_eq!((exit_code, check["refusals"][0]["code"].clone()), (0, json!("landed")), "{check}");
  assert_eq!(next_steps(&check["refusals"][0]), [(format!("{brd} update"), true)]);

  // a new commit of auth is work left: auth pushes and lands it, login stays landed
  write(&space.repo, "token.txt", "token\n");
  commit_all(&space.repo, "(auth) Check the token", 1_700_000_900);
  let (exit_code, output) = bd(&space, &["push", "auth", "--dry-run"]);
  assert_eq!(exit_code, 0, "{output}");
  let (exit_code, check) = bd(&space, &["safe-push", "auth", "--dry-run"]);
  assert_eq!((exit_code, check.get("refusals"), check["lands"].clone()), (0, None, json!(["auth"])), "{check}");
  let (exit_code, output) = bd(&space, &["safe-push", "login", "--dry-run"]);
  assert_eq!((exit_code, output["refusals"][0]["code"].clone()), (0, json!("landed")), "{output}");
}

/// The names of the objects of the array `key` of `output`
fn names<'a>(output: &'a Value, key: &str) -> Vec<&'a Value> {
  output[key].as_array().map_or_else(Vec::new, |items| items.iter().map(|item| &item["name"]).collect())
}

#[test_log::test]
fn push_leaves_out_a_named_branch_a_merged_safe_push_landed_whole_and_pushes_the_others() {
  // auth and login built on it, docs apart: the Safe Push of login merged, docs has work
  let space = Space::new(&["(auth) Add auth", "(auth/login) Add login", "(docs) Add docs"]);
  sync(&space);
  space.set_robots(vec![merged(&space, "merged", "login", &minutes_ago(90))]);
  let (_, status) = bd(&space, &["status"]);
  let url = landed_by(&status, "login")["robot"]["url"].as_str().unwrap().to_string();

  // login is left out with who landed it, docs goes
  let (exit_code, output) = bd(&space, &["push", "login", "docs"]);
  assert_eq!(exit_code, 0, "{output}");
  let (_, schema) = run_json(&space.environment(), &["schema", "--all"]);
  assert_covered(&schema["outputs"]["push"], &schema["outputs"]["push"], &output, "push");
  assert_eq!(names(&output, "branches"), [&json!("docs")], "{output}");
  assert_eq!(names(&output, "skipped"), [&json!("login")], "{output}");
  let skipped = &output["skipped"][0];
  assert_eq!(
    (&skipped["code"], &skipped["message"]),
    (
      &json!("landed"),
      &json!(format!("login merged into master with its Safe Push ({url}): nothing of it is left to push"))
    )
  );
  assert_eq!(
    (&skipped["landed_by"]["branch"], &skipped["landed_by"]["commits"]),
    (&json!("login"), &json!([short(&space, "HEAD~1")]))
  );
  assert_eq!(space.remote_tip("test-user/virtual/docs"), space.local_tip("test-user/virtual/docs"));
  assert_eq!(space.remote_tip("test-user/virtual/login"), "");

  // with --with-children the same: auth and login are left out, docs goes
  let (exit_code, output) = bd(&space, &["push", "auth", "docs", "--with-children", "--dry-run"]);
  assert_eq!(exit_code, 0, "{output}");
  assert_eq!(names(&output, "branches"), [&json!("docs")], "{output}");
  assert_eq!(names(&output, "skipped"), [&json!("auth"), &json!("login")], "{output}");
  assert_eq!(
    output["skipped"][0]["message"],
    json!(format!("auth landed in master with the Safe Push of login ({url}): nothing of it is left to push"))
  );

  // nothing asked for is left: refused, nothing pushed
  let (exit_code, output) = bd(&space, &["push", "login", "auth"]);
  assert_error(&output, exit_code, (4, "landed"));
  assert_eq!(
    output["error"]["message"],
    json!(format!(
      "Nothing was pushed: auth landed in master with the Safe Push of login ({url}): nothing of it is left to push; login merged into master with its Safe Push ({url}): nothing of it is left to push; {UPDATE}"
    ))
  );
}

/// A merged robot of `name` at the tip of its virtual branch, finished at `finished`
fn merged(space: &Space, id: &str, name: &str, finished: &str) -> Value {
  let mut merged = robot(id, "SUCCESS", name, &space.local_tip(&format!("test-user/virtual/{name}")));
  merged["finishDateTime"] = json!(finished);
  merged
}

/// The whole stack lands only what pieces left of it, and nothing once every branch of it landed
#[test_log::test]
fn the_whole_stack_lands_what_is_left_of_it_and_refuses_once_every_branch_of_it_landed() {
  let space = forking_stack();
  sync(&space);
  // the Safe Push of login landed auth and login: session is left
  space.set_robots(vec![merged(&space, "login-robot", "login", &minutes_ago(90))]);
  let (exit_code, output) = bd(&space, &["safe-push", "auth", "--whole-stack", "--dry-run"]);
  assert_eq!((exit_code, output["lands"].clone(), output.get("refusals")), (0, json!(["session"]), None), "{output}");

  // session landed with its own Safe Push too: nothing of the whole stack is left
  space.set_robots(vec![
    merged(&space, "login-robot", "login", &minutes_ago(90)),
    merged(&space, "session-robot", "session", &minutes_ago(30)),
  ]);
  let (exit_code, output) = bd(&space, &["safe-push", "auth", "--whole-stack"]);
  assert_error(&output, exit_code, (4, "landed"));
  assert_eq!(
    output["error"]["message"],
    json!(format!(
      "Nothing was pushed or started: every branch of the whole auth stack landed in master with the Safe Pushes of login and session: nothing of it is left to land; {UPDATE}"
    ))
  );
}

/// `--with-children` pushes what is left of a stack, as the app's Push with Children does: the branches merged Safe
/// Pushes landed whole stay as they are, and so does the stack branch once every branch of it landed
#[test_log::test]
fn push_with_children_leaves_out_what_merged_safe_pushes_landed_and_refuses_once_nothing_else_is_left() {
  let space = forking_stack();
  sync(&space);
  // the stack branch is on the remote (its pull request put it there); a new commit of session rebuilds it
  git(&space.repo, &["push", "-q", "origin", &format!("refs/heads/{STACK}:refs/heads/{STACK}")]);
  let pushed_before = space.remote_tip(STACK);
  write(&space.repo, "session-more.txt", "more\n");
  commit_all(&space.repo, "(auth/session) More session", 1_700_000_900);
  sync(&space);
  assert_ne!(space.local_tip(STACK), pushed_before);

  // the Safe Pushes of login and session merged: every branch of the stack landed, nothing of it is left to push
  space.set_robots(vec![
    merged(&space, "login-robot", "login", &minutes_ago(90)),
    merged(&space, "session-robot", "session", &minutes_ago(30)),
  ]);
  let (_, status) = bd(&space, &["status"]);
  let url = landed_by(&status, "auth")["robot"]["url"].as_str().unwrap().to_string();
  let (exit_code, output) = bd(&space, &["push", "auth", "--with-children"]);
  assert_error(&output, exit_code, (4, "landed"));
  assert_eq!(
    output["error"]["message"],
    json!(format!(
      "Nothing was pushed: auth landed in master with the Safe Push of login ({url}): nothing of it is left to push; {UPDATE}"
    ))
  );
  assert_eq!(space.remote_tip(STACK), pushed_before);

  // a commit of session added since is what is left: it goes, with the stack branch; auth and login stay as they are
  write(&space.repo, "session-check.txt", "check\n");
  commit_all(&space.repo, "(auth/session) Check the session", 1_700_001_000);
  let (exit_code, output) = bd(&space, &["push", "auth", "--with-children"]);
  assert_eq!(exit_code, 0, "{output}");
  assert_eq!(names(&output, "branches"), [&json!("session")], "{output}");
  assert_eq!(names(&output, "skipped"), [&json!("auth"), &json!("login")], "{output}");
  assert_eq!((&output["stacks"][0]["name"], output.get("stack_warnings")), (&json!("auth"), None), "{output}");
  assert_eq!(space.remote_tip(STACK), space.local_tip(STACK));
}

/// `branch` of `brd status` by name
fn status_branch<'a>(status: &'a Value, name: &str) -> &'a Value {
  status["branches"].as_array().unwrap().iter().find(|branch| branch["name"] == json!(name)).unwrap()
}

/// On `space`: `util` adds `controlUrl`, `flow` uses it, `ui` is built on `flow`; the short id of the commit of `util`
pub(crate) fn util_flow_ui(space: &Space) -> String {
  write(&space.repo, "src/a/Util.kt", "package a\n\nfun controlUrl(): String = \"\"\n");
  let declares = commit_all(&space.repo, "(util) Add controlUrl", 1_700_000_100)[..8].to_string();
  write(&space.repo, "src/b/Use.kt", "package b\n\nimport a.controlUrl\n\nfun start() = controlUrl()\n");
  commit_all(&space.repo, "(flow) Start with controlUrl", 1_700_000_200);
  write(&space.repo, "src/c/Ui.kt", "package c\n\nfun show() = 1\n");
  commit_all(&space.repo, "(flow/ui) Show the start", 1_700_000_300);
  declares
}

/// On Space `brd status` says what the Safe Push of each branch needs of a branch outside what it lands, as
/// `brd safe-push` would refuse it: `flow` uses a name `util` adds, `ui` is built on `flow`; `util` needs nothing
#[test_log::test]
fn status_names_what_the_safe_push_of_a_branch_needs_of_a_branch_outside_it() {
  let space = Space::new(&[]);
  let brd = bd_in(&space.repo);
  let declares = util_flow_ui(&space);
  sync(&space);

  let status = covered_status(&space);
  let need = json!([{
    "code": "missing_declaration",
    "identifier": "controlUrl",
    "at": "src/b/Use.kt:3",
    "needs": declares,
    "needs_branch": "util",
    "reason": "\"Start with controlUrl\" of flow uses controlUrl in src/b/Use.kt, which \"Add controlUrl\" of util adds",
    "fix": format!("{brd} restack flow util"),
  }]);
  assert_eq!(status_branch(&status, "flow")["landing_needs"], need);
  assert_eq!(status_branch(&status, "ui")["landing_needs"], need);
  assert_eq!(status_branch(&status, "util")["landing_needs"], json!([]));
}

/// The order of landing the user declared (`brd need`) refuses the start of the branch and of a branch built on it,
/// `brd status` names it on every route, and `--allow-unlanded` starts anyway
#[test_log::test]
fn a_declared_need_refuses_the_start_of_the_branch_and_of_the_one_built_on_it_until_it_lands() {
  let space = Space::new(&["(docs) Write the guide", "(auth) Add auth", "(auth/ui) Show the form"]);
  let brd = bd_in(&space.repo);
  sync(&space);
  let (exit_code, output) = bd(&space, &["need", "auth", "docs"]);
  assert_eq!((exit_code, &output["needs"]), (0, &json!(["docs"])), "{output}");

  let status = covered_status(&space);
  let own = json!([{
    "code": "unlanded_need",
    "needs_branch": "docs",
    "state": "active",
    "reason": "you declared that docs lands before auth",
  }]);
  assert_eq!(status_branch(&status, "auth")["landing_needs"], own);
  // ui lands in the same robot as auth, so it inherits the need; unstacking it lands it alone
  assert_eq!(
    status_branch(&status, "ui")["landing_needs"],
    json!([{
      "code": "unlanded_need",
      "needs_branch": "docs",
      "state": "active",
      "inherited_from": "auth",
      "reason": "you declared that docs lands before auth; ui is built on auth, so they land in one robot",
      "fix": format!("{brd} unstack ui"),
    }])
  );
  assert_eq!(status_branch(&status, "docs")["landing_needs"], json!([]));
  assert_eq!(next_step_of(&status, "branches", "auth")["step"], json!("needs_branch"));
  assert_eq!(next_step_of(&status, "branches", "ui")["step"], json!("needs_branch"));

  // nothing starts: the refusal names what lands first, how to take the need back and the flag of the user's word
  let (exit_code, output) = bd(&space, &["safe-push", "auth"]);
  assert_error(&output, exit_code, (4, "unlanded_need"));
  assert_eq!(
    output["error"]["message"],
    json!(format!(
      "you declared that docs lands before auth; land docs first, remove the need (`{brd} need auth --remove docs`), or \
       --allow-unlanded starts anyway, only when the user says the order no longer holds"
    ))
  );
  assert_eq!((space.fake.starts.lock().unwrap().len(), space.remote_tip("test-user/virtual/auth")), (0, String::new()));
  // the branch built on it: the unstack lands it alone, after the user approves
  let (_, output) = bd(&space, &["safe-push", "ui", "--dry-run"]);
  let refusal = &output["refusals"][0];
  assert_eq!(refusal["code"], json!("unlanded_need"), "{output}");
  assert!(refusal["message"].as_str().unwrap().contains(&format!("`{brd} need auth --remove docs`")), "{output}");
  assert_eq!(next_steps(refusal), [(format!("{brd} unstack ui"), true)]);

  // the user says the order no longer holds
  let (exit_code, output) = bd(&space, &["safe-push", "auth", "--dry-run", "--allow-unlanded"]);
  assert_eq!(exit_code, 0, "{output}");
  assert!(!output["refusals"].to_string().contains("unlanded_need"), "{output}");

  // the need is met once the branch it names is integrated: docs landed, the baseline has it, and the sync drops the
  // line
  let docs = git(&space.repo, &["rev-parse", "HEAD~2"]);
  git(&space.repo, &["update-ref", "refs/remotes/origin/master", &docs]);
  space.publish_target();
  sync(&space);
  let status = covered_status(&space);
  assert_eq!(status_branch(&status, "auth")["landing_needs"], json!([]));
  assert_eq!(status_branch(&status, "ui")["landing_needs"], json!([]));
  assert_ne!(next_step_of(&status, "branches", "auth")["step"], json!("needs_branch"));
}

/// The whole stack lands every branch of it in one robot, so a need any of them declared refuses its start
#[test_log::test]
fn a_declared_need_of_a_member_refuses_the_start_of_the_whole_stack() {
  let space = Space::new(&["(docs) Write the guide", "(auth) Add auth", "(auth/login) Add login", "(auth/session) Add session"]);
  sync(&space);
  let (_, output) = bd(&space, &["safe-push", "auth", "--whole-stack", "--dry-run"]);
  assert!(!output.to_string().contains("unlanded_need"), "{output}");
  bd(&space, &["need", "session", "docs"]);
  let (_, output) = bd(&space, &["safe-push", "auth", "--whole-stack", "--dry-run"]);
  let refusal = &output["refusals"][0];
  assert_eq!(refusal["code"], json!("unlanded_need"), "{output}");
  assert!(refusal["message"].as_str().unwrap().starts_with("you declared that docs lands before session"), "{output}");
  assert_eq!(next_step_of(&covered_status(&space), "stacks", "auth")["step"], json!("needs_branch"));
}

/// `brd need --remove` takes the declared order back: the start is no longer refused
#[test_log::test]
fn a_removed_need_refuses_nothing() {
  let space = Space::new(&["(docs) Write the guide", "(auth) Add auth"]);
  sync(&space);
  bd(&space, &["need", "auth", "docs"]);
  let (exit_code, output) = bd(&space, &["need", "auth", "--remove", "docs"]);
  assert_eq!((exit_code, &output["needs"]), (0, &json!([])), "{output}");
  assert_eq!(status_branch(&covered_status(&space), "auth")["landing_needs"], json!([]));
  let (_, output) = bd(&space, &["safe-push", "auth", "--dry-run"]);
  assert!(!output["refusals"].to_string().contains("unlanded_need"), "{output}");
}

/// `next_step` of a branch or a whole stack of `brd status`
fn next_step_of<'a>(status: &'a Value, key: &str, name: &str) -> &'a Value {
  let found = status[key]
    .as_array()
    .unwrap()
    .iter()
    .find(|it| it[if key == "stacks" { "root" } else { "name" }] == json!(name))
    .unwrap();
  &found["next_step"]
}

/// `brd status` gives every branch and whole stack the next step the app's row shows (`domain_policy::next_step`) over
/// what it read: a branch merged Safe Pushes landed has nothing to start (row 1); one with work waits for the pull
/// requests, which `brd status` doesn't list (row 0), as the whole stack of a stack that forks does
#[test_log::test]
fn status_gives_each_branch_and_whole_stack_the_next_step_of_the_apps_row() {
  let space = merged_login();
  let status = covered_status(&space);
  let merged = next_step_of(&status, "branches", "login");
  assert_eq!((&merged["row"], &merged["step"]), (&json!("1"), &json!("settled")));
  assert_eq!(merged["safe_push_blocked"], merged["dry_run_blocked"]);
  assert!(merged["safe_push_blocked"].as_str().unwrap().contains("login"), "{merged}");
  assert_eq!(next_step_of(&status, "branches", "auth")["row"], json!("1"), "landed with login");

  let stack = forking_stack();
  sync(&stack);
  let status = covered_status(&stack);
  let waits = json!({
    "row": "0",
    "step": "pending",
    "waits_for": "pull_requests",
    "safe_push_blocked": "Waits for GitHub to list the pull requests",
    "dry_run_blocked": null,
  });
  assert_eq!(next_step_of(&status, "branches", "login"), &waits);
  assert_eq!(next_step_of(&status, "stacks", "auth"), &waits);
}

/// `brd status` names the checks of the running Safe Push of a branch whose finished attempts all failed, which Patronus
/// retries while the robot runs on: the attempts, the build and the first failed tests and builds of the last one; `[]`
/// for a running robot without one; `--brief` the same
#[test_log::test]
fn status_names_the_failing_checks_of_a_running_safe_push() {
  let space = Space::new(&["(auth) Add auth", "(login) Add login"]);
  sync(&space);
  space.set_robots(vec![
    robot("auth-robot", "RUNNING", "auth", &space.local_tip("test-user/virtual/auth")),
    robot("login-robot", "RUNNING", "login", &space.local_tip("test-user/virtual/login")),
  ]);
  let attempt = |id: &str, number: u32, status: &str| {
    json!({"id": id, "number": number, "buildId": id, "buildUrl": format!("https://ci.example/build/{id}"), "status": status,
      "failedTestsNumber": 4, "failedBuildsNumber": 1})
  };
  let checks = json!([
    {"name": "Air Plugin Tests Aggregator", "buildConfigurationName": "Aggregator", "status": "RUNNING", "attemptLimit": 3,
     "attempts": [attempt("a1", 0, "FAILURE"), attempt("a2", 1, "FAILURE"), attempt("a3", 2, "RUNNING")]},
    {"name": "Compilation", "buildConfigurationName": "Compile", "status": "SUCCESS", "attempts": [attempt("c1", 0, "SUCCESS")]},
  ]);
  space.fake.checks.lock().unwrap().insert("auth-robot".to_string(), checks);
  space.fake.checks.lock().unwrap().insert(
    "login-robot".to_string(),
    json!([{"name": "Fast Tests", "buildConfigurationName": "Fast", "status": "RUNNING", "attempts": [attempt("f1", 0, "RUNNING")]}]),
  );
  let tests: Vec<Value> = (1..=4)
    .map(|index| json!({"name": format!("com.intellij.CodeRulesTest.rule{index}"), "buildId": "r", "testId": format!("-{index}"), "testRunId": "1"}))
    .collect();
  space.fake.attempt_builds.lock().unwrap().insert(
    "a2".to_string(),
    json!([{"buildId": "r", "buildConfigurationName": "Code Rules", "isFailedTestsOnlyFailure": true, "failedTests": tests}]),
  );

  let status = covered_status(&space);
  let failing = json!([{
    "name": "Air Plugin Tests Aggregator",
    "failed_attempts": 2,
    "attempt_limit": 3,
    "retrying": true,
    "url": "https://ci.example/build/a2",
    "failed_tests": ["com.intellij.CodeRulesTest.rule1", "com.intellij.CodeRulesTest.rule2", "com.intellij.CodeRulesTest.rule3", "com.intellij.CodeRulesTest.rule4"],
    "failed_test_count": 4,
    "failed_builds": ["Code Rules"],
    "failed_build_count": 1,
  }]);
  assert_eq!(status_branch(&status, "auth")["failing_checks"], failing);
  assert_eq!(status_branch(&status, "auth")["next_step"]["status"], json!(["robot_running"]));
  assert_eq!(status_branch(&status, "login")["failing_checks"], json!([]));

  let (exit_code, brief) = bd(&space, &["status", "--brief"]);
  assert_eq!(exit_code, 0, "{brief}");
  assert_eq!(status_branch(&brief, "auth")["failing_checks"], failing);
  assert_eq!(status_branch(&brief, "login")["failing_checks"], json!([]));
}

/// A branch a running Safe Push of a branch built on it lands (`lands_with`) names the failing checks of that robot
#[test_log::test]
fn status_names_the_failing_checks_of_the_safe_push_that_lands_a_branch() {
  let space = Space::new(&["(auth) Add auth", "(auth/login) Add login"]);
  sync(&space);
  space.set_robots(vec![robot("login-robot", "RUNNING", "login", &space.local_tip("test-user/virtual/login"))]);
  let attempt = json!({"id": "l1", "number": 0, "buildId": "l1", "status": "FAILURE", "failedTestsNumber": 1, "failedBuildsNumber": 1});
  space.fake.checks.lock().unwrap().insert(
    "login-robot".to_string(),
    json!([{"name": "Fast Tests", "buildConfigurationName": "Fast", "status": "RUNNING", "attemptLimit": 2, "attempts": [attempt]}]),
  );
  let status = covered_status(&space);
  let auth = status_branch(&status, "auth");
  assert!(auth["next_step"]["status"].as_array().unwrap().contains(&json!("lands_with")), "{auth}");
  assert_eq!(auth["failing_checks"], status_branch(&status, "login")["failing_checks"]);
  assert_eq!(auth["failing_checks"][0]["name"], json!("Fast Tests"));
  assert_eq!(auth["failing_checks"][0]["failed_attempts"], json!(1));
}
