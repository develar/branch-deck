use crate::lease_test::{Fixture, path_of, slot_git};
use bd_cli::fixture_test::{PREFIX, canonical, git};
use bd_core::bd_command::{CLI_NAME, shell_word};
use domain_types::landing_route::AGENT_PULL_REQUEST_OFF_UNDER_PUSH;
use pretty_assertions::assert_eq;
use serde_json::{Value, json};
use std::path::Path;

fn workspace_in(fixture: &Fixture, cwd: &Path) -> Value {
  let (exit_code, output) = fixture.run_in(cwd, &["workspace"]);
  assert_eq!(exit_code, 0, "{output}");
  output
}

/// A worktree of the repository outside the pool, detached, in a directory of its own that lives as long as the first
fn linked_worktree(fixture: &Fixture) -> (tempfile::TempDir, std::path::PathBuf) {
  let linked = tempfile::tempdir().unwrap();
  let linked_path = linked.path().join("linked");
  git(&fixture.repo, &["worktree", "add", "-q", "--detach", linked_path.to_str().unwrap()]);
  (linked, linked_path)
}

fn display(path: &Path) -> String {
  canonical(path).to_string_lossy().into_owned()
}

/// The `next` of the lease `lease` of `slot`: its pick, the push of its branch from `push_from` where the landing includes
/// the pull request, its pick with the return, the command that finds its notes
fn lease_next(slot: &str, push_from: Option<&str>, lease: &Value) -> Value {
  let mut next = vec![format!("{CLI_NAME} -C {} lease pick", shell_word(slot))];
  if let Some(shared) = push_from {
    next.push(format!("{CLI_NAME} -C {} push <branch>", shell_word(shared)));
  }
  next.push(format!("{CLI_NAME} -C {} lease pick --return", shell_word(slot)));
  let lease_id = lease["lease_id"].as_str().unwrap();
  next.push(format!("brd lease notes --lease-id {lease_id}"));
  json!(next)
}

/// By default an agent leases a worktree from the shared checkout and writes the subject as the repository does; inside
/// the lease it picks each commit into the shared checkout and returns the lease, whose local changes it does not have
#[test_log::test]
fn by_default_the_agent_leases_a_worktree_picks_its_commits_and_returns_it() {
  let fixture = Fixture::new();
  let shared = display(fixture.repo.path());
  std::fs::create_dir_all(fixture.repo.path().join("crates/x")).unwrap();
  std::fs::write(fixture.repo.path().join("local.txt"), "the user's\n").unwrap();

  let output = workspace_in(&fixture, &fixture.repo.path().join("crates/x"));
  assert_eq!(
    (&output["kind"], &output["lease"], &output["subject_branch"], &output["pull_request"], output.get("stacks")),
    (
      &json!("main"),
      &json!({ "on": true, "source": "default" }),
      &json!({ "on": true, "source": "default" }),
      &json!({ "on": false, "source": "default" }),
      None
    )
  );
  assert_eq!(
    (&output["top_level"], &output["subdir"], &output["shared_checkout"], &output["local_changes"]),
    (&json!(shared), &json!("crates/x"), &json!(shared), &json!(1))
  );
  assert_eq!(output["next"], json!([format!("brd lease get --holder <your name> -C {}", shell_word(&shared))]));
  assert_eq!(output["active_leases"], json!([]));

  let lease = fixture.get(&["--holder", "lane-1"]);
  let slot = path_of(&lease);
  let output = workspace_in(&fixture, Path::new(&slot));
  assert_eq!(
    (&output["kind"], &output["lease"]["on"], &output["shared_checkout"], &output["lease_id"], &output["holder"]),
    (&json!("lease"), &json!(true), &json!(shared), &lease["lease_id"], &json!("lane-1"))
  );
  assert_eq!(output["local_changes"], json!(1), "the shared checkout's, which the lease lacks");
  assert_eq!(output["home"], json!({ "checkout": shared, "branch": "master" }));
  assert_eq!(output["next"], lease_next(&slot, None, &lease));
  assert!(
    output["next"].as_array().unwrap().iter().all(|command| command.as_str().unwrap().starts_with(CLI_NAME)),
    "{output}"
  );
  // the get recorded the process it runs for on every platform, and it still runs
  assert_eq!(
    output["active_leases"],
    json!([{ "lease_id": lease["lease_id"], "holder": "lane-1", "path": slot, "holder_alive": true }])
  );
  // the shared checkout names the lease too: a session that lost its path finds it by its holder
  assert_eq!(workspace_in(&fixture, fixture.repo.path())["active_leases"], output["active_leases"]);
}

/// The rules of a workspace joined, to look for words in them
fn rules_in(fixture: &Fixture, cwd: &Path) -> String {
  let output = workspace_in(fixture, cwd);
  let rules: Vec<&str> = output["rules"].as_array().unwrap().iter().map(|rule| rule.as_str().unwrap()).collect();
  assert!(rules.len() <= 9 && rules.iter().all(|rule| rule.len() <= 260), "{rules:#?}");
  rules.join("\n")
}

/// `rules` says in plain words what applies in this place and nothing else: the shared checkout sends the agent to its
/// lease, the lease says how to land and return, and a rule that is off is not named
#[test_log::test]
fn the_rules_say_only_what_applies_here() {
  let fixture = Fixture::new();
  let shared = fixture.repo.path().to_path_buf();
  let rules = rules_in(&fixture, &shared);
  assert!(rules.contains("Do not edit here") && !rules.contains("uncommitted files"), "{rules}");
  assert!(rules.contains("`(branch) `") && rules.contains("Ask the user before you push"), "{rules}");
  std::fs::write(shared.join("local.txt"), "the user's\n").unwrap();
  assert!(rules_in(&fixture, &shared).contains("lacks the uncommitted files of this checkout (1)"));

  let slot = path_of(&fixture.get(&["--holder", "lane-1"]));
  let rules = rules_in(&fixture, Path::new(&slot));
  assert!(rules.contains(&format!("only in {slot}.")), "{rules}");
  for words in [
    "Never git stash, rebase, merge, cherry-pick or worktree add",
    "`brd lease follow`",
    "`brd lease pick --return`",
  ] {
    assert!(rules.contains(words), "{words}: {rules}");
  }

  // the lease and the subject branch off, the pull request on: no word of a lease or a prefix
  for (key, value) in [("agentLease", "false"), ("agentSubjectBranch", "false"), ("agentPullRequest", "true")] {
    fixture.repo.set_config(&format!("branchdeck.{key}"), value).unwrap();
  }
  let rules = rules_in(&fixture, &shared);
  assert!(rules.contains("Work here.") && rules.contains("You need not ask for these two"), "{rules}");
  assert!(!rules.contains("lease") && !rules.contains("(branch)"), "{rules}");
  fixture.repo.set_config("branchdeck.landing", "push").unwrap();
  assert!(rules_in(&fixture, &shared).contains("do not push a branch or open one"));

  let nowhere = tempfile::tempdir().unwrap();
  assert_eq!(workspace_in(&fixture, nowhere.path())["rules"], json!([]));
}

/// `notes` names the command whose `path` is where the notes of the session go: in a lease `brd -C <slot> notes`, the
/// notes of the lease; in the shared checkout and in a worktree of its own `brd notes --holder <your name>`; no field
/// without a working tree
#[test_log::test]
fn workspace_names_where_the_notes_go() {
  let fixture = Fixture::new();
  let shared = display(fixture.repo.path());
  assert_eq!(
    workspace_in(&fixture, fixture.repo.path())["notes"],
    json!(format!("brd notes --holder <your name> -C {}", shell_word(&shared)))
  );
  let slot = path_of(&fixture.get(&["--holder", "lane-1"]));
  assert_eq!(workspace_in(&fixture, Path::new(&slot))["notes"], json!(format!("brd -C {} notes", shell_word(&slot))));

  let (_linked, linked_path) = linked_worktree(&fixture);
  assert_eq!(
    workspace_in(&fixture, &linked_path)["notes"],
    json!(format!("brd notes --holder <your name> -C {}", shell_word(&display(&linked_path))))
  );
  let nowhere = tempfile::tempdir().unwrap();
  assert_eq!(workspace_in(&fixture, nowhere.path()).get("notes"), None);
}

/// `branchdeck.agentLease false` and `branchdeck.agentSubjectBranch false` in the global config turn both rules off
/// everywhere, a repository's own value wins
#[test_log::test]
fn the_global_config_turns_a_rule_off_and_a_repository_keeps_its_own() {
  let fixture = Fixture::new();
  std::fs::write(fixture.global_config.path(), "[branchdeck]\n\tagentLease = false\n\tagentSubjectBranch = false\n").unwrap();

  let output = workspace_in(&fixture, fixture.repo.path());
  assert_eq!(
    (&output["lease"], &output["subject_branch"], &output["next"]),
    (&json!({ "on": false, "source": "global" }), &json!({ "on": false, "source": "global" }), &json!([]))
  );

  fixture.repo.set_config("branchdeck.agentLease", "true").unwrap();
  fixture.repo.set_config("branchdeck.agentSubjectBranch", "maybe").unwrap();
  let output = workspace_in(&fixture, fixture.repo.path());
  assert_eq!(
    (&output["lease"], &output["subject_branch"]),
    (
      &json!({ "on": true, "source": "local" }),
      &json!({ "on": true, "source": "local", "invalid": "maybe is not a boolean (true or false)" })
    )
  );
}

/// `branchdeck.agentPullRequest true` of the repository makes the landing of a commit include its pull request: the
/// `next` of the get and of `brd workspace` in the lease pushes the branch from the shared checkout after the pick
#[test_log::test]
fn the_pull_request_rule_pushes_the_branch_after_the_pick() {
  let fixture = Fixture::new();
  let shared = display(fixture.repo.path());
  fixture.repo.set_config("branchdeck.agentPullRequest", "true").unwrap();
  assert_eq!(workspace_in(&fixture, fixture.repo.path())["pull_request"], json!({ "on": true, "source": "local" }));

  let lease = fixture.get(&["--holder", "lane-1"]);
  let slot = path_of(&lease);
  let next = lease_next(&slot, Some(&shared), &lease);
  assert_eq!(lease["next"], next);
  let output = workspace_in(&fixture, Path::new(&slot));
  assert_eq!((&output["pull_request"], &output["next"]), (&json!({ "on": true, "source": "local" }), &next));
}

/// The Push route of the repository lands the work without a pull request: with `branchdeck.agentPullRequest true` the
/// rule is off with the reason, and neither the get nor `brd workspace` in the lease pushes the branch after the pick. A
/// `push` of the global config is unset: the rule applies, and both name the push, the same answer
#[test_log::test]
fn the_push_route_turns_the_pull_request_rule_off_and_a_global_push_route_does_not() {
  let fixture = Fixture::new();
  let shared = display(fixture.repo.path());
  fixture.repo.set_config("branchdeck.agentPullRequest", "true").unwrap();
  fixture.repo.set_config("branchdeck.landing", "push").unwrap();
  let off = json!({ "on": false, "source": "local", "reason": AGENT_PULL_REQUEST_OFF_UNDER_PUSH });
  assert_eq!(workspace_in(&fixture, fixture.repo.path())["pull_request"], off);

  let lease = fixture.get(&["--holder", "lane-1"]);
  let slot = path_of(&lease);
  let pick_only = lease_next(&slot, None, &lease);
  assert_eq!(lease["next"], pick_only);
  let output = workspace_in(&fixture, Path::new(&slot));
  assert_eq!((&output["pull_request"], &output["next"]), (&off, &pick_only));
  fixture.give_back(&slot);

  // a push into master of every repository of the user is a trap: the global route is unset, the rule stays on
  git(&fixture.repo, &["config", "--unset", "branchdeck.landing"]);
  std::fs::write(fixture.global_config.path(), "[branchdeck]\n\tlanding = push\n").unwrap();
  let lease = fixture.get(&["--holder", "lane-2"]);
  let slot = path_of(&lease);
  let with_push = lease_next(&slot, Some(&shared), &lease);
  assert_eq!(lease["next"], with_push);
  let output = workspace_in(&fixture, Path::new(&slot));
  assert_eq!((&output["pull_request"], &output["next"]), (&json!({ "on": true, "source": "local" }), &with_push));
}

/// A linked worktree outside the pool is a checkout of its own: no lease, no pick; outside a working tree there is
/// nothing to edit, and that is an answer, not an error
#[test_log::test]
fn a_worktree_of_its_own_needs_no_lease_and_no_working_tree_is_an_answer() {
  let fixture = Fixture::new();
  let (_linked, linked_path) = linked_worktree(&fixture);

  let output = workspace_in(&fixture, &linked_path);
  assert_eq!(
    (&output["kind"], &output["lease"]["on"], &output["next"], output.get("shared_checkout")),
    (&json!("linked"), &json!(false), &json!([]), None)
  );
  assert!(output["lease"]["reason"].as_str().unwrap().starts_with("A worktree of its own"), "{output}");

  let nowhere = tempfile::tempdir().unwrap();
  let output = workspace_in(&fixture, nowhere.path());
  assert_eq!((&output["kind"], &output["lease"]["on"], &output["next"]), (&json!("none"), &json!(false), &json!([])));
}

/// A pool that can't be written, as in a sandbox, turns the lease off with the reason: a get would fail there
#[cfg(unix)]
#[test_log::test]
fn a_pool_that_cant_be_written_turns_the_lease_off() {
  use std::os::unix::fs::PermissionsExt;
  let fixture = Fixture::new();
  let pool = tempfile::tempdir().unwrap();
  std::fs::set_permissions(pool.path(), std::fs::Permissions::from_mode(0o500)).unwrap();
  fixture.repo.set_config("branchdeck.leasePool", pool.path().join("slots").to_str().unwrap()).unwrap();

  let output = workspace_in(&fixture, fixture.repo.path());
  std::fs::set_permissions(pool.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
  assert_eq!((&output["lease"]["on"], &output["next"]), (&json!(false), &json!([])));
  let reason = output["lease"]["reason"].as_str().unwrap();
  assert!(reason.contains(&display(pool.path())) && reason.contains("can't be written"), "{reason}");
}

/// Commits `files` in the worktree at `path`, with their directories
fn commit_files(path: &str, subject: &str, files: &[(&str, &str)]) {
  for (file, content) in files {
    let file = Path::new(path).join(file);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, content).unwrap();
  }
  let names: Vec<&str> = files.iter().map(|(file, _)| *file).collect();
  slot_git(path, &[&["add", "--"][..], &names].concat());
  slot_git(path, &["commit", "-q", "-m", subject]);
}

/// `home.build_config_changed` of `brd workspace` in the lease at `slot`; `None` when it is omitted
fn build_config_changed(fixture: &Fixture, slot: &str) -> Option<Value> {
  workspace_in(fixture, Path::new(slot))["home"].get("build_config_changed").cloned()
}

/// `brd lease pick` in the lease at `slot`, which must land or follow
fn pick(fixture: &Fixture, slot: &str) {
  let (exit_code, output) = fixture.run_in(Path::new(slot), &["--prefix", PREFIX, "lease", "pick"]);
  assert_eq!(exit_code, 0, "{output}");
}

/// A home commit that changes the cargo config at the root and below it and the toolchain is named in `home`, a code
/// change is not, and the first command of `next` is the pick; once the lease follows, `home` names nothing
#[test_log::test]
fn a_lease_names_the_build_config_that_its_home_branch_changed_until_it_follows() {
  let fixture = Fixture::new();
  let shared = display(fixture.repo.path());
  let lease = fixture.get(&[]);
  let slot = path_of(&lease);
  fixture.repo.create_commit_with_files(
    "Build on the new config",
    &[
      (".cargo/config.toml", "[build]\nrustflags = [\"-Csplit-debuginfo=off\"]\n"),
      ("tools/x/.cargo/config.toml", "[build]\n"),
      ("rust-toolchain.toml", "[toolchain]\nchannel = \"1.99\"\n"),
      ("src/a.rs", "fn a() {}\n"),
    ],
  );

  let output = workspace_in(&fixture, Path::new(&slot));
  assert_eq!(
    output["home"],
    json!({
      "checkout": shared,
      "branch": "master",
      "build_config_changed": [".cargo/config.toml", "rust-toolchain.toml", "tools/x/.cargo/config.toml"],
    })
  );
  assert_eq!(output["next"][0], json!(format!("{CLI_NAME} -C {} lease pick", shell_word(&slot))));

  pick(&fixture, &slot);
  assert_eq!(workspace_in(&fixture, Path::new(&slot))["home"], json!({ "checkout": shared, "branch": "master" }));
}

/// In a repository with `pick_requires_check`, a lease with nothing to land follows a build config change of its home
/// branch without a green check, as the skill says: the pick lands nothing, so the gate does not stop it
#[test_log::test]
fn a_lease_with_nothing_to_land_follows_a_build_config_change_without_a_check() {
  let fixture = Fixture::new();
  fixture.repo.create_commit("Require a check", ".branchdeck.toml", "[lease]\npick_requires_check = true\n");
  let slot = path_of(&fixture.get(&[]));
  fixture
    .repo
    .create_commit("Build on the new config", ".cargo/config.toml", "[build]\nrustflags = [\"-Csplit-debuginfo=off\"]\n");
  assert_eq!(build_config_changed(&fixture, &slot), Some(json!([".cargo/config.toml"])));

  let (exit_code, output) = fixture.run_in(Path::new(&slot), &["--prefix", PREFIX, "lease", "pick"]);
  assert_eq!(
    (exit_code, &output["state"], &output["check"]["state"]),
    (0, &json!("up_to_date"), &json!("missing")),
    "{output}"
  );
  assert_eq!(slot_git(&slot, &["rev-parse", "HEAD"]), fixture.repo.head(), "the lease follows the tip");
  assert_eq!(build_config_changed(&fixture, &slot), None);
}

/// A dependency of a manifest, the `[commit]` table of `.branchdeck.toml` and the holder's own profile are no build
/// config; a profile that the home branch changed and its `[host]` table are
#[test_log::test]
fn only_the_profile_of_a_manifest_and_the_host_table_of_branchdeck_toml_count() {
  let fixture = Fixture::new();
  let manifest =
    |profile: &str, dependency: &str| format!("[workspace]\nmembers = [\"crates/a\"]\n\n[profile.dev]\n{profile}\n\n[workspace.dependencies]\nanyhow = \"{dependency}\"\n");
  let member = |dependency: &str| format!("[package]\nname = \"a\"\n\n[dependencies]\nanyhow = \"{dependency}\"\n");
  let branch_deck = |check: &str, outputs: &str| format!("[commit]\ncheck = [\"{check}\"]\n\n[host]\noutputs = [\"{outputs}\"]\n");
  fixture.repo.create_commit_with_files(
    "Add the manifests",
    &[
      ("Cargo.toml", &manifest("debug = 1", "1.0")),
      ("crates/a/Cargo.toml", &member("1.0")),
      (".branchdeck.toml", &branch_deck(".+", "out")),
    ],
  );
  let slot = path_of(&fixture.get(&[]));
  commit_files(&slot, "(lane) Build without debug info", &[("Cargo.toml", &manifest("debug = 0", "1.0"))]);

  fixture
    .repo
    .create_commit_with_files("Bump anyhow", &[("Cargo.toml", &manifest("debug = 1", "1.1")), ("crates/a/Cargo.toml", &member("1.1"))]);
  assert_eq!(build_config_changed(&fixture, &slot), None, "the home branch changed no profile");

  fixture.repo.create_commit_with_files(
    "Build with line tables and check every subject",
    &[
      ("Cargo.toml", &manifest("debug = \"line-tables-only\"", "1.1")),
      (".branchdeck.toml", &branch_deck(".*", "out")),
    ],
  );
  assert_eq!(build_config_changed(&fixture, &slot), Some(json!(["Cargo.toml"])));

  fixture
    .repo
    .create_commit_with_files("Take the logs back", &[(".branchdeck.toml", &branch_deck(".*", "logs"))]);
  assert_eq!(build_config_changed(&fixture, &slot), Some(json!([".branchdeck.toml", "Cargo.toml"])));
}

/// The holder's own change of the cargo config is not named, also as a copy on a home branch rewritten after the pick,
/// and neither is a change that only the lease made; a change of the home branch is
#[test_log::test]
fn a_config_change_of_the_lease_or_its_copy_on_a_rewritten_home_is_not_named() {
  let fixture = Fixture::new();
  fixture.repo.create_commit_with_files(
    "Add the build config",
    &[
      (".cargo/config.toml", "[build]\n"),
      ("tools/x/.cargo/config.toml", "[build]\n"),
      ("rust-toolchain.toml", "[toolchain]\nchannel = \"1.98\"\n"),
    ],
  );
  let slot = path_of(&fixture.get(&[]));
  commit_files(
    &slot,
    "(lane) Build without split debug info",
    &[(".cargo/config.toml", "[build]\nrustflags = [\"-Csplit-debuginfo=off\"]\n")],
  );
  pick(&fixture, &slot);
  // the home tip gets another id: the fork point of the lease is no longer on the branch
  git(&fixture.repo, &["commit", "-q", "--amend", "-m", "Build without split debug info, reworded"]);
  assert_ne!(fixture.repo.head(), slot_git(&slot, &["rev-parse", "HEAD"]).trim());

  fixture
    .repo
    .create_commit_with_files("Take the next toolchain", &[("rust-toolchain.toml", "[toolchain]\nchannel = \"1.99\"\n")]);
  commit_files(&slot, "(lane) Build the tool alone", &[("tools/x/.cargo/config.toml", "[build]\njobs = 1\n")]);
  assert_eq!(build_config_changed(&fixture, &slot), Some(json!(["rust-toolchain.toml"])));
}

/// A read of the build config that fails omits the field, and `brd workspace` answers as it does without it: a home
/// branch that shares no commit with the lease, and a home branch that no longer exists
#[test_log::test]
fn a_failed_read_of_the_build_config_omits_the_field() {
  let fixture = Fixture::new();
  let slot = path_of(&fixture.get(&[]));
  git(&fixture.repo, &["checkout", "-q", "--orphan", "orphan"]);
  fixture.repo.create_commit("Start anew", ".cargo/config.toml", "[build]\njobs = 1\n");
  git(&fixture.repo, &["branch", "-M", "master"]);
  let output = workspace_in(&fixture, Path::new(&slot));
  assert_eq!((output.get("error"), output["home"].get("build_config_changed")), (None, None), "{output}");
  assert_eq!(output["home"]["branch"], json!("master"));

  let fixture = Fixture::new();
  let slot = path_of(&fixture.get(&[]));
  fixture.repo.create_commit("Build without split debug info", ".cargo/config.toml", "[build]\n");
  assert_eq!(build_config_changed(&fixture, &slot), Some(json!([".cargo/config.toml"])));
  git(&fixture.repo, &["branch", "-m", "master", "main"]);
  let output = workspace_in(&fixture, Path::new(&slot));
  assert_eq!(
    (output.get("error"), &output["home"]["switched_to"], output["home"].get("build_config_changed")),
    (None, &json!("main"), None),
    "{output}"
  );
}
