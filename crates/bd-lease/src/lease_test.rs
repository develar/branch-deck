use crate::clones_lock_test::{get_with_steps, kinds, new_slot_steps, printed};
#[cfg(unix)]
use crate::clones_lock_test::{reused_check, steps_of_reuse, wait_for_the_slot};
use crate::lease_command::{LeaseContext, LeaseStatusArgs, lease_get_output, lease_status};
#[cfg(unix)]
use crate::lease_command::{LeaseGetArgs, lease_get_reporting};
use crate::takeover_test::mark_synced_in;
use bd_cli::fixture_test::assert_covered;
#[cfg(unix)]
use bd_cli::fixture_test::beside_a_held_sync;
use bd_cli::fixture_test::{PREFIX, assert_error, canonical, environment, git, gone_process, repo_on_baseline, repo_with_baseline, run_json};
#[cfg(unix)]
use bd_core::bd_command::shell_word;
use bd_core::context::Environment;
use domain_types::worktree_epoch::WorktreeEpoch;
use git_executor::git_command_executor::GitCommandExecutor;
use git_ops::lease_slot::STATE_DIR;
use lease_pool::epoch::worktree_epoch;
use lease_pool::host_slots::HOST_HOLDER_PREFIX;
use lease_pool::landed_work::{LandedCommit, Proof};
use lease_pool::lease::{GetStep, Rebinder, Rebound, StatusScan, lease_status_with, rebind_holder, rebind_session};
use pretty_assertions::assert_eq;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::Duration;
use sync_utils::process_scan::{Ancestors, ProcessInfo, ProcessScan};
#[cfg(unix)]
use test_utils::fsmonitor_daemon::FsmonitorDaemon;
use test_utils::git_test_utils::{TestRepo, TestWorktree, append_config};
use test_utils::history::HistoryCommit;
use test_utils::killed::Killed;

/// A repository with a commit on master, the home directory its pool lives in and the global git config of bd
pub(crate) struct Fixture {
  pub(crate) repo: TestRepo,
  pub(crate) home: tempfile::TempDir,
  /// Empty unless a test writes it
  pub(crate) global_config: tempfile::NamedTempFile,
}

/// brd started in `cwd`, the pool in `home`, `global_config` its global git config: the environment of a `Fixture`, also
/// in a child process that has only its paths
pub(crate) fn pool_environment(cwd: &Path, home: &Path, global_config: &Path) -> Environment {
  let mut environment = environment(cwd);
  environment.home = Some(home.to_path_buf());
  environment.git_config_global = Some(global_config.to_path_buf());
  environment.lock_timeout = Duration::from_secs(10);
  environment
}

impl Fixture {
  /// `brd lease get` of the holder `low` with the minimum of 100 GiB on the volume `space` tells, each step told to
  /// `progress`
  pub(crate) fn get_low_on(&self, space: &lease_pool::free_space::SpaceOf<'_>, progress: &(dyn Fn(GetStep) + Sync)) -> anyhow::Result<lease_pool::lease::LeaseGot> {
    let environment = self.environment(self.repo.path());
    let context = LeaseContext::resolve(&environment, None).map_err(|error| anyhow::anyhow!("{}", error.message))?;
    lease_pool::lease::lease_get_core(
      &context.git,
      &lease_pool::lease::LeaseGetParams {
        source: &context.dirs,
        home: environment.home.as_deref(),
        holder: Some("low".to_string()),
        branch: None,
        at: None,
        min_free: Some(100 * GIB),
        server_timeout: context.server_stop_timeout,
        bazel: None,
        host_cancel: &lease_pool::host_cancel::HostCancel::NONE,
        lock_timeout: context.lock_timeout,
        progress: Some(progress),
        space: Some(space),
        cached_build: None,
        queue: context.queue,
        proof_deadline: context.proof_deadline,
      },
    )
  }

  pub(crate) fn new() -> Self {
    let (repo, _) = repo_on_baseline(&[("a.txt", "a\n")], &[HistoryCommit::new("Add b", &[("b.txt", "b\n")])], ".");
    Self {
      repo,
      home: tempfile::tempdir().unwrap(),
      global_config: tempfile::NamedTempFile::new().unwrap(),
    }
  }

  /// brd started in `cwd`, the pool in the fixture's home
  pub(crate) fn environment(&self, cwd: &Path) -> Environment {
    pool_environment(cwd, self.home.path(), self.global_config.path())
  }

  /// `bd <args>` in the repository
  pub(crate) fn run(&self, args: &[&str]) -> (i32, Value) {
    self.run_in(self.repo.path(), args)
  }

  pub(crate) fn run_in(&self, cwd: &Path, args: &[&str]) -> (i32, Value) {
    run_json(&self.environment(cwd), args)
  }

  /// `brd lease get <args>`, which must succeed
  pub(crate) fn get(&self, args: &[&str]) -> Value {
    let (exit_code, output) = self.run(&[&["lease", "get"][..], args].concat());
    assert_eq!(exit_code, 0, "{output}");
    output
  }

  /// `brd lease return` run inside the slot, which must succeed
  pub(crate) fn give_back(&self, path: &str) -> Value {
    let (exit_code, output) = self.run_in(Path::new(path), &["lease", "return"]);
    assert_eq!(exit_code, 0, "{output}");
    output
  }

  pub(crate) fn status(&self) -> Value {
    let (exit_code, output) = self.run(&["lease", "status"]);
    assert_eq!(exit_code, 0, "{output}");
    output
  }

  /// `$GIT_COMMON_DIR/branch-deck/leases.json`
  pub(crate) fn state_file(&self) -> PathBuf {
    self.repo.path().join(".git").join(STATE_DIR).join("leases.json")
  }
}

/// `path` as the pool names a slot: canonical, with backslashes on Windows
pub(crate) fn slot_path(path: &str) -> String {
  canonical(Path::new(path)).to_string_lossy().into_owned()
}

/// git in a slot; panics on a failure
pub(crate) fn slot_git(path: &str, args: &[&str]) -> String {
  GitCommandExecutor::new()
    .execute_command(args, path)
    .unwrap_or_else(|e| panic!("git {args:?} in {path}: {e}"))
}

pub(crate) fn path_of(output: &Value) -> String {
  output["path"].as_str().unwrap_or_else(|| panic!("no path: {output}")).to_string()
}

/// The `state` of each slot of `brd lease status`, by path
pub(crate) fn states(status: &Value) -> Vec<(String, String)> {
  status["slots"]
    .as_array()
    .unwrap()
    .iter()
    .map(|slot| (slot["path"].as_str().unwrap().to_string(), slot["state"].as_str().unwrap().to_string()))
    .collect()
}

/// A `sleep` with its working directory in `dir`, in a process group of its own, which keeps a slot busy (a child in the
/// test's group is of the session that runs bd, as the `jq` of its pipeline). A return of a lease of the test may see it
/// as a command of the holder (`kind: holder`), as this process runs below the holder: `busy_of_another_session` is
/// another session's for every command
#[cfg(unix)]
pub(crate) fn busy_in(dir: &str) -> Killed {
  use std::os::unix::process::CommandExt;
  Killed(std::process::Command::new("sleep").arg("30").current_dir(dir).process_group(0).spawn().unwrap())
}

/// A process of another session, killed when dropped: it runs below no process of this one
#[cfg(unix)]
pub(crate) struct OtherSession {
  pid: u32,
  started: u64,
}

#[cfg(unix)]
impl OtherSession {
  pub(crate) const fn id(&self) -> u32 {
    self.pid
  }

  pub(crate) fn running(&self) -> bool {
    sync_utils::process_scan::is_running(self.pid, Some(self.started))
  }
}

#[cfg(unix)]
impl Drop for OtherSession {
  fn drop(&mut self) {
    sync_utils::process_scan::kill(self.pid, self.started);
  }
}

/// A `sleep 30` with its working directory in `dir` whose shell exited at once, so it runs below the init process, as
/// a command of a session that is gone or that no process of this one started
#[cfg(unix)]
pub(crate) fn busy_of_another_session(dir: &str) -> OtherSession {
  use std::os::unix::process::CommandExt;
  let output = std::process::Command::new("sh")
    .args(["-c", "sleep 30 </dev/null >/dev/null 2>&1 & echo $!"])
    .current_dir(dir)
    .process_group(0)
    .stdin(std::process::Stdio::null())
    .output()
    .unwrap();
  let pid: u32 = String::from_utf8_lossy(&output.stdout).trim().parse().unwrap();
  wait_for_exec(pid, "sleep");
  let started = sync_utils::process_scan::process_started(pid).unwrap();
  OtherSession { pid, started }
}

/// Wait until the process `pid` runs `program`: a child that the shell forked is the shell until its `exec`, which under
/// load comes late, and a scan meanwhile names it by the argv of the shell (`bash (… sh -c sleep 30 & wait)`), not
/// as the command a test expects
#[cfg(unix)]
fn wait_for_exec(pid: u32, program: &str) {
  let deadline = std::time::Instant::now() + Duration::from_secs(10);
  loop {
    let ran = sync_utils::process_scan::process_list()
      .unwrap_or_default()
      .into_iter()
      .any(|process| process.pid == pid && process.name == program);
    if ran {
      return;
    }
    assert!(std::time::Instant::now() < deadline, "{pid} never ran {program}");
    std::thread::sleep(Duration::from_millis(1));
  }
}

/// A command of the session that holds a lease of the test, as a coding agent runs one in the background: a shell in
/// `dir` with a `sleep` below it, in a session of its own without a terminal; with the start of the shell and the
/// `sleep`, once it runs
#[cfg(unix)]
pub(crate) fn holder_command(dir: &str) -> (Killed, u64, sync_utils::process_scan::Descendant) {
  let shell = test_utils::session::spawn_in_session(std::process::Command::new("sh").args(["-c", "sleep 30 & wait"]).current_dir(dir));
  let started = sync_utils::process_scan::process_started(shell.id()).unwrap();
  let deadline = std::time::Instant::now() + Duration::from_secs(10);
  loop {
    let below = sync_utils::process_scan::descendants(shell.id(), started).unwrap();
    if let Some(sleep) = below.first() {
      wait_for_exec(sleep.pid, "sleep");
      return (shell, started, *sleep);
    }
    assert!(std::time::Instant::now() < deadline, "the shell started no sleep");
    std::thread::sleep(Duration::from_millis(1));
  }
}

/// `brd lease return` in the slot at `path` that waits 500 ms for its servers, which must refuse as `slot_busy`
#[cfg(unix)]
fn refused_with_a_short_server_stop(fixture: &Fixture, path: &str) -> Value {
  let mut environment = fixture.environment(Path::new(path));
  environment.server_stop_timeout = Duration::from_millis(500);
  let (exit_code, output) = run_json(&environment, &["lease", "return"]);
  assert_error(&output, exit_code, (4, "slot_busy"));
  output
}

/// The `pid` and `kind` of each process of a `slot_busy`, by pid
#[cfg(unix)]
fn busy_kinds(output: &Value) -> Vec<(u64, String)> {
  let mut processes: Vec<(u64, String)> = output["error"]["processes"]
    .as_array()
    .unwrap_or_else(|| panic!("{output}"))
    .iter()
    .map(|process| (process["pid"].as_u64().unwrap(), process["kind"].as_str().unwrap().to_string()))
    .collect();
  processes.sort();
  processes
}

/// A command of the holder pid by pid, of a shell and its sleep, as `busy_kinds` lists them
#[cfg(unix)]
fn holder_kinds(shell: &Killed, sleep: &sync_utils::process_scan::Descendant, kind: &str) -> Vec<(u64, String)> {
  let mut kinds = vec![(u64::from(shell.id()), kind.to_string()), (u64::from(sleep.pid), kind.to_string())];
  kinds.sort();
  kinds
}

/// A background command of the agent that holds the lease (a Monitor, a run in the background: in a session of its own,
/// below the agent) keeps the slot busy as `kind: holder`, and the message names `--stop-own`, the return with it the
/// first of `next_steps`; nothing is signalled
#[cfg(unix)]
#[test_log::test]
fn a_background_command_of_the_holder_is_named_holder_and_keeps_the_slot_without_stop_own() {
  let fixture = Fixture::new();
  let path = path_of(&fixture.get(&[]));
  let (mut shell, _, sleep) = holder_command(&path);
  let (exit_code, output) = fixture.run_in(Path::new(&path), &["lease", "return"]);
  assert_error(&output, exit_code, (4, "slot_busy"));
  assert_eq!(busy_kinds(&output), holder_kinds(&shell, &sleep, "holder"));
  let message = output["error"]["message"].as_str().unwrap();
  assert!(
    message.contains(&format!("sleep ({}, a command of your own session: sleep 30)", sleep.pid)) && message.contains("`brd lease return --stop-own` ends them"),
    "{output}"
  );
  assert_eq!(
    output["error"]["next_steps"],
    json!([{ "command": format!("brd lease return --workspace {} --stop-own", shell_word(&slot_path(&path))), "needs_approval": false }]),
    "{output}"
  );
  assert!(shell.try_wait().unwrap().is_none(), "a refusal signals no command");
  assert!(sync_utils::process_scan::is_running(sleep.pid, Some(sleep.started)));
  assert_eq!(states(&fixture.status())[0].1, "ready");
}

/// `--stop-own` ends each tree of the commands of the holder in the slot, its root last, and returns the slot, naming
/// the processes it ended
#[cfg(unix)]
#[test_log::test]
fn stop_own_ends_the_trees_of_the_holder_and_returns_the_slot() {
  let fixture = Fixture::new();
  let path = path_of(&fixture.get(&[]));
  let (mut shell, _, sleep) = holder_command(&path);
  let (exit_code, output) = fixture.run_in(Path::new(&path), &["lease", "return", "--stop-own"]);
  assert_eq!(exit_code, 0, "{output}");
  let mut stopped: Vec<(u64, String)> = output["stopped_processes"]
    .as_array()
    .unwrap_or_else(|| panic!("{output}"))
    .iter()
    .map(|process| (process["pid"].as_u64().unwrap(), process["argv"].as_str().unwrap().to_string()))
    .collect();
  stopped.sort();
  let mut expected = vec![(u64::from(shell.id()), "sh -c sleep 30 & wait".to_string()), (u64::from(sleep.pid), "sleep 30".to_string())];
  expected.sort();
  assert_eq!(stopped, expected);
  let status = shell.wait().unwrap();
  assert_eq!(std::os::unix::process::ExitStatusExt::signal(&status), Some(9), "SIGKILL: {status:?}");
  assert!(sync_utils::process_scan::exited(sleep.pid, sleep.started));
  assert_eq!(states(&fixture.status())[0].1, "free");
  crate::takeover_test::assert_matches_schema(&fixture, "lease_return", &output);
}

/// `--stop-own` never ends a process of another session: with one in the slot the return refuses as `slot_busy`, and
/// the command of the holder runs on too
#[cfg(unix)]
#[test_log::test]
fn stop_own_never_ends_a_process_of_another_session() {
  let fixture = Fixture::new();
  let path = path_of(&fixture.get(&[]));
  let (mut shell, _, sleep) = holder_command(&path);
  let other = busy_of_another_session(&path);
  let (exit_code, output) = fixture.run_in(Path::new(&path), &["lease", "return", "--stop-own"]);
  assert_error(&output, exit_code, (4, "slot_busy"));
  let mut expected = holder_kinds(&shell, &sleep, "holder");
  expected.push((u64::from(other.id()), "other".to_string()));
  expected.sort();
  assert_eq!(busy_kinds(&output), expected);
  assert!(output["error"]["message"].as_str().unwrap().contains("never those of another session"), "{output}");
  assert_eq!(output["error"].get("next_steps"), None, "`--stop-own` would end only some: {output}");
  assert!(other.running() && shell.try_wait().unwrap().is_none());
  assert_eq!(states(&fixture.status())[0].1, "ready");
}

/// `--stop-own` ends nothing while another check refuses the return: an unlanded commit refuses first, with the command
/// of the holder still running
#[cfg(unix)]
#[test_log::test]
fn stop_own_stops_nothing_when_a_check_refuses() {
  let fixture = Fixture::new();
  let path = path_of(&fixture.get(&[]));
  std::fs::write(
    Path::new(&path).join("c.txt"),
    "c
",
  )
  .unwrap();
  slot_git(&path, &["add", "c.txt"]);
  slot_git(&path, &["commit", "-q", "-m", "(lane) Add c"]);
  let (mut shell, _, sleep) = holder_command(&path);
  let (exit_code, output) = fixture.run_in(Path::new(&path), &["lease", "return", "--stop-own"]);
  assert_error(&output, exit_code, (4, "unlanded_commits"));
  assert!(shell.try_wait().unwrap().is_none());
  assert!(sync_utils::process_scan::is_running(sleep.pid, Some(sleep.started)));
}

/// A command whose session has a controlling terminal (the shell of a terminal tab, of tmux, of the terminal of an IDE)
/// is the user's, never a command of the holder: `kind: other`, and `--stop-own` ends nothing
#[cfg(unix)]
#[test_log::test]
fn a_command_with_a_terminal_stays_other() {
  let fixture = Fixture::new();
  let path = path_of(&fixture.get(&[]));
  let tab = test_utils::session::spawn_in_terminal(std::process::Command::new("sleep").arg("30").current_dir(&path));
  let (exit_code, output) = fixture.run_in(Path::new(&path), &["lease", "return", "--stop-own"]);
  assert_error(&output, exit_code, (4, "slot_busy"));
  assert_eq!(busy_kinds(&output), vec![(u64::from(tab.child.id()), "other".to_string())]);
  assert!(sync_utils::process_scan::is_running(tab.child.id(), None));
}

/// A `brd` that the holder of the lease does not run (a coordinator, a resumed session, which runs as another process)
/// sees every process of the slot as another session's
#[cfg(unix)]
#[test_log::test]
fn a_caller_that_is_not_the_holder_sees_other() {
  let fixture = Fixture::new();
  let path = path_of(&fixture.get(&[]));
  let (mut shell, _, sleep) = holder_command(&path);
  let holder = busy_of_another_session(fixture.repo.path().to_str().unwrap());
  crate::takeover_test::update_lease(&fixture, &path, |lease| {
    lease["holder_pid"] = json!(holder.id());
    lease["holder_started"] = json!(sync_utils::process_scan::process_started(holder.id()).unwrap());
  });
  let (exit_code, output) = fixture.run_in(Path::new(&path), &["lease", "return", "--stop-own"]);
  assert_error(&output, exit_code, (4, "slot_busy"));
  assert_eq!(busy_kinds(&output), holder_kinds(&shell, &sleep, "other"));
  assert!(shell.try_wait().unwrap().is_none());
}

/// The bug of the Treehouse pool: a free slot parked at a commit that a rewrite of master made unreachable was never
/// reused. The pool reuses it, and only the diff to the new HEAD is written
#[test_log::test]
fn a_free_slot_is_reused_after_master_was_rewritten_past_its_commit() {
  let fixture = Fixture::new();
  let repo = &fixture.repo;
  let first = fixture.get(&["--holder", "lane-1"]);
  let path = path_of(&first);
  assert_eq!(
    (&first["reused"], &first["source_head"], &first["holder"], &first["seeded"]),
    (&json!(false), &json!(repo.head()), &json!("lane-1"), &json!([]))
  );
  // the leaf directory keeps the name of the repository
  assert_eq!(Path::new(&path).file_name(), repo.path().file_name());
  assert!(Path::new(&path).starts_with(canonical(fixture.home.path()).join(".branch-deck/pool")), "{path}");
  assert_eq!(slot_git(&path, &["rev-parse", "HEAD"]), repo.head());
  fixture.give_back(&path);
  assert_eq!(states(&fixture.status()), [(path.clone(), "free".to_string())]);

  let parked = repo.head();
  std::fs::write(repo.path().join("b.txt"), "rewritten\n").unwrap();
  git(repo, &["commit", "-q", "-a", "--amend", "-m", "Add b, rewritten"]);
  let (_, ancestor) = repo
    .git_executor()
    .execute_command_with_status(&["merge-base", "--is-ancestor", &parked, "master"], repo.path_str())
    .unwrap();
  assert_ne!(ancestor, 0, "the parked commit is no longer in master");

  let second = fixture.get(&[]);
  assert_eq!(
    (path_of(&second), &second["reused"], &second["source_head"], &second["slot"]),
    (path.clone(), &json!(true), &json!(repo.head()), &first["slot"])
  );
  assert!(second["holder"].as_str().unwrap().starts_with("agent-"), "{second}");
  assert_ne!(second["lease_id"], first["lease_id"]);
  assert_eq!(slot_git(&path, &["rev-parse", "HEAD"]), repo.head());
  assert_eq!(std::fs::read_to_string(Path::new(&path).join("b.txt")).unwrap(), "rewritten\n");
  // detached: no branch of the slot moves with a later commit
  let (_, attached) = GitCommandExecutor::new().execute_command_with_status(&["symbolic-ref", "-q", "HEAD"], &path).unwrap();
  assert_ne!(attached, 0);
  assert_eq!(states(&fixture.status()), [(path.clone(), "ready".to_string())]);

  // master is rewritten past the leased commit again: the commit the slot started with is no unlanded work
  git(repo, &["commit", "-q", "--amend", "-m", "Add b, rewritten again"]);
  fixture.give_back(&path);
}

/// A free slot of the pool with the untracked `left.txt` in it
fn free_slot_with_a_stray_file(fixture: &Fixture) -> String {
  let slot = path_of(&fixture.get(&[]));
  fixture.give_back(&slot);
  std::fs::write(Path::new(&slot).join("left.txt"), "left behind\n").unwrap();
  slot
}

/// A free slot with local changes is skipped, marked dirty and tried last; with no other free slot the pool grows
#[test_log::test]
fn a_dirty_free_slot_is_skipped_and_a_new_slot_is_added() {
  let fixture = Fixture::new();
  let first = free_slot_with_a_stray_file(&fixture);

  let second = fixture.get(&[]);
  assert_eq!(second["reused"], json!(false));
  assert_ne!(path_of(&second), first);
  assert_eq!(
    second["skipped"],
    json!([{ "slot": fixture.status()["slots"][0]["slot"], "path": first, "reason": "dirty", "paths": ["left.txt"] }])
  );
  assert_eq!(fixture.status()["slots"][0]["dirty"], json!(true));

  // once clean, the dirty slot is reused, the mark cleared
  std::fs::remove_file(Path::new(&first).join("left.txt")).unwrap();
  let third = fixture.get(&[]);
  assert_eq!((path_of(&third), &third["reused"]), (first, &json!(true)));
  assert_eq!(fixture.status()["slots"][0].get("dirty"), None);
}

/// A get skips a dirty slot without a `status` while one of its dirty paths has its stat of the `status` that found it
/// and the slot did not move: an edit elsewhere in the tree keeps it skipped; a change of `info/exclude`, which may hide
/// the stray file, brings the `status` back, and so does one of `.gitignore`
#[test_log::test]
fn a_dirty_slot_that_its_files_prove_dirty_is_skipped_without_a_status() {
  let fixture = Fixture::new();
  let first = free_slot_with_a_stray_file(&fixture);
  let marked = fixture.get(&[]);
  let steps = std::sync::Mutex::new(Vec::new());
  let get = |holder: &str| {
    steps.lock().unwrap().clear();
    let got = serde_json::to_value(get_with_steps(&fixture, holder, &steps).unwrap()).unwrap();
    assert_eq!(got["reused"], json!(false), "{got}");
    (got["skipped"][0]["paths"].clone(), kinds(&steps))
  };
  let without_status = [&["reserve", "reserve adding"][..], new_slot_steps()].concat();
  assert_eq!(get("unchanged"), (marked["skipped"][0]["paths"].clone(), without_status.clone()));
  std::fs::write(Path::new(&first).join("another.txt"), "elsewhere\n").unwrap();
  assert_eq!(get("an edit elsewhere"), (json!(["left.txt"]), without_status));
  let exclude = fixture.repo.path().join(".git/info/exclude");
  std::fs::create_dir_all(exclude.parent().unwrap()).unwrap();
  std::fs::write(&exclude, "/left.txt\n").unwrap();
  assert_eq!(
    get("a change of info/exclude"),
    (json!(["another.txt"]), [&["reserve", "status", "reserve", "reserve adding"][..], new_slot_steps()].concat())
  );
  // the clone of this template, whose untracked `.gitignore` hides a file, is clean too
  // (`a_clone_of_a_template_with_an_untracked_gitignore_is_clean`)
  std::fs::write(Path::new(&first).join(".gitignore"), "/another.txt\n").unwrap();
  assert_eq!(
    get("a change of .gitignore"),
    (json!([".gitignore"]), [&["reserve", "status", "reserve", "reserve adding"][..], new_slot_steps()].concat())
  );
}

/// A free slot with a process in it is skipped as busy, and the get adds a new slot
#[cfg(unix)]
#[test_log::test]
fn a_busy_free_slot_is_skipped() {
  let fixture = Fixture::new();
  let first = path_of(&fixture.get(&[]));
  fixture.give_back(&first);
  let mut sleep = busy_in(&first);
  let (exit_code, second) = fixture.run(&["lease", "get"]);
  sleep.kill().unwrap();
  sleep.wait().unwrap();
  assert_eq!(exit_code, 0, "{second}");
  assert_ne!(path_of(&second), first);
  let skipped = &second["skipped"][0];
  assert_eq!(
    (&skipped["path"], &skipped["reason"], &skipped["processes"][0]),
    (
      &json!(first),
      &json!("busy"),
      &json!({ "pid": sleep.id(), "command": "sleep", "argv": "sleep 30", "kind": "other" })
    )
  );
}

/// The `argv` of every git that started since the trace file was emptied, from its trace2 `start` events
#[cfg(unix)]
fn started_gits(trace: &Path) -> Vec<Vec<String>> {
  let text = std::fs::read_to_string(trace).unwrap_or_default();
  std::fs::write(trace, "").unwrap();
  text
    .lines()
    .filter_map(|line| serde_json::from_str::<Value>(line).ok())
    .filter(|event| event["event"] == json!("start"))
    .map(|event| event["argv"].as_array().unwrap().iter().map(|arg| arg.as_str().unwrap().to_string()).collect())
    .collect()
}

/// The `argv` of the gits whose subcommand (after the `-c` options) is `subcommand`
#[cfg(unix)]
fn gits_of<'a>(gits: &'a [Vec<String>], subcommand: &str) -> Vec<&'a Vec<String>> {
  gits
    .iter()
    .filter(|argv| {
      argv
        .iter()
        .skip(1)
        .filter(|arg| !arg.starts_with('-') && !arg.contains('='))
        .take(1)
        .any(|arg| arg == subcommand)
    })
    .collect()
}

/// The writes of a checkout can make git's fsmonitor daemon lose events and drop its tokens (here the daemon does it as
/// the checkout starts): the index the get wrote is then vouched for by nobody, and each `status` that may not write it
/// would stat every file. The get ends with one `status` that writes the index, whether the checkout moved the slot or
/// kept it, and the index is warm; a get whose daemon kept its tokens runs none
#[cfg(unix)]
#[test_log::test]
fn a_get_whose_checkout_outdates_the_fsmonitor_token_writes_a_status_into_the_index() {
  let fixture = Fixture::new();
  fixture.repo.set_config("branchdeck.leaseFsmonitor", "true").unwrap();
  let path = path_of(&fixture.get(&[]));
  let daemon = FsmonitorDaemon::watching(Path::new(&path));
  let get = |resyncs: bool| {
    fixture.give_back(&path);
    let environment = fixture.environment(fixture.repo.path());
    let context = LeaseContext::resolve(&environment, None).unwrap();
    let steps = std::sync::Mutex::new(Vec::new());
    let got = lease_get_reporting(&context, &environment, &LeaseGetArgs::default(), &|step| {
      if resyncs && matches!(step, GetStep::Checkout { .. }) {
        daemon.resync();
      }
      steps.lock().unwrap().push(step);
    })
    .unwrap();
    assert_eq!((got.path.as_str(), got.reused), (path.as_str(), true));
    kinds(&steps)
  };
  // a tracked file that the daemon vouches for is tagged in lower case
  let tag = || slot_git(&path, &["-c", "core.fsmonitor=true", "ls-files", "-f", "a.txt"]);

  assert_eq!(get(false), ["reserve", reused_check(), "checkout"]);
  assert_eq!(tag(), "h a.txt");
  assert_eq!(get(true), ["reserve", reused_check(), "checkout", "warm"], "a slot at the commit already");
  assert_eq!(tag(), "h a.txt");
  fixture.repo.create_commit("Add c", "c.txt", "c\n");
  assert_eq!(get(true), ["reserve", reused_check(), "checkout", "warm"], "a slot moved by the diff");
  assert_eq!(tag(), "h a.txt");
}

/// An ignored file in the source checkout that nobody can read: `clonefile(2)` of the source fails with `EACCES`, and
/// the get checks out instead. Readable again when the guard drops, so the temporary directory goes
#[cfg(unix)]
struct UnreadableFile(PathBuf);

#[cfg(unix)]
impl UnreadableFile {
  fn new(repo: &TestRepo) -> Self {
    use std::os::unix::fs::PermissionsExt;
    let info = repo.path().join(".git/info");
    std::fs::create_dir_all(&info).unwrap();
    std::fs::write(info.join("exclude"), "/unreadable.bin\n").unwrap();
    let path = repo.path().join("unreadable.bin");
    std::fs::write(&path, "secret").unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();
    Self(path)
  }
}

#[cfg(unix)]
impl Drop for UnreadableFile {
  fn drop(&mut self) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(0o644));
  }
}

/// The checkouts and the moves of the pool (the `reset --merge` of a reused slot, the checkout of a cloned one and of a
/// new one after its `worktree add --no-checkout`) run with `checkout.workers=0`, one worker per core, unless the
/// repository sets `checkout.workers` itself
#[cfg(unix)]
#[test_log::test]
fn every_checkout_of_the_pool_runs_with_a_worker_per_core_unless_the_repository_sets_it() {
  let fixture = Fixture::new();
  let trace = fixture.home.path().join("trace2.json");
  let _env = test_utils::env_vars::EnvVars::set(&[("GIT_TRACE2_EVENT", &trace)]);
  let parallel = |argv: &&Vec<String>| argv.windows(2).any(|pair| pair[0] == "-c" && pair[1] == "checkout.workers=0");
  let moves = |gits: &[Vec<String>]| gits_of(gits, "reset").into_iter().filter(|argv| argv.contains(&"--merge".to_string())).count();

  // a new slot by a registration and a full checkout: the clone of the source fails on a file it can't read
  let unreadable = UnreadableFile::new(&fixture.repo);
  let added = fixture.get(&[]);
  drop(unreadable);
  assert_eq!(added["created_by"], json!("checkout"), "{added}");
  let registered = |gits: &[Vec<String>]| {
    gits_of(gits, "worktree")
      .iter()
      .any(|argv| argv.contains(&"add".to_string()) && argv.contains(&"--no-checkout".to_string()))
  };
  let gits = started_gits(&trace);
  let checkouts = gits_of(&gits, "checkout");
  assert!(registered(&gits) && !checkouts.is_empty() && checkouts.iter().all(parallel), "{gits:?}");
  // a reused slot, then a new one by a clone of the source on macOS, by a registration and a checkout elsewhere
  let path = path_of(&added);
  fixture.give_back(&path);
  fixture.repo.create_commit("Add c", "c.txt", "c\n");
  started_gits(&trace);
  fixture.get(&[]);
  let cloned = fixture.get(&[]);
  let gits = started_gits(&trace);
  let checkouts = gits_of(&gits, "checkout");
  let resets = gits_of(&gits, "reset");
  assert!(moves(&gits) == 1 && resets.iter().all(parallel), "the reused slot moves by the diff: {gits:?}");
  if cfg!(target_os = "macos") {
    assert_eq!(cloned["created_by"], json!("clone"), "{cloned}");
  } else {
    assert!(registered(&gits), "{gits:?}");
  }
  assert!(!checkouts.is_empty() && checkouts.iter().all(parallel), "{gits:?}");

  fixture.give_back(&path);
  fixture.repo.set_config("checkout.workers", "2").unwrap();
  fixture.repo.create_commit("Add d", "d.txt", "d\n");
  started_gits(&trace);
  fixture.get(&[]);
  let gits = started_gits(&trace);
  let resets = gits_of(&gits, "reset");
  assert!(moves(&gits) == 1 && !resets.iter().any(parallel), "{gits:?}");
}

/// `branchdeck.leaseFsmonitor=true` (`auto` in a repository of 100 000 index entries): the end of a get starts git's
/// fsmonitor daemon of its slot without waiting for it, and the gits of the get ran as configured; once the daemon
/// watches, the `status` of the return and the `status` and the move of the next get name it with `-c`, the return
/// starts no other, and the daemon is no process of the slot that holds the return
#[cfg(unix)]
#[test_log::test]
fn a_get_starts_the_fsmonitor_daemon_of_its_slot_and_the_gits_of_the_pool_name_it_once_it_watches() {
  let fixture = Fixture::new();
  fixture.repo.set_config("branchdeck.leaseFsmonitor", "true").unwrap();
  let trace = fixture.home.path().join("trace2.json");
  let _env = test_utils::env_vars::EnvVars::set(&[("GIT_TRACE2_EVENT", &trace)]);
  let named = |argv: &&Vec<String>| argv.windows(2).any(|pair| pair[0] == "-c" && pair[1] == "core.fsmonitor=true");
  let starts = |gits: &[Vec<String>]| gits_of(gits, "fsmonitor--daemon").into_iter().filter(|argv| argv.contains(&"start".to_string())).count();

  let path = path_of(&fixture.get(&[]));
  let gits = started_gits(&trace);
  // before the asserts: a failed one stops the daemon too
  let _daemon = FsmonitorDaemon::watching(Path::new(&path));
  assert_eq!(starts(&gits), 1, "{gits:?}");
  assert!(!gits.iter().any(|argv| named(&argv)), "no git of the get waits for the daemon: {gits:?}");

  started_gits(&trace);
  fixture.give_back(&path);
  let gits = started_gits(&trace);
  let statuses = gits_of(&gits, "status");
  assert!(!statuses.is_empty() && statuses.iter().all(named), "{gits:?}");
  assert_eq!(starts(&gits), 0, "the daemon watches already: {gits:?}");

  fixture.repo.create_commit("Add c", "c.txt", "c\n");
  started_gits(&trace);
  assert_eq!(path_of(&fixture.get(&[])), path);
  let gits = started_gits(&trace);
  let moves = gits_of(&gits, "reset");
  assert!(!moves.is_empty() && moves.iter().all(named), "the move names the daemon: {gits:?}");
  assert!(gits_of(&gits, "status").iter().all(named), "{gits:?}");
}

/// Every `status` of the pool lists untracked files in the mode `status.showUntrackedFiles` configures, `all` or
/// `normal`: git's untracked cache answers only in the mode it was built for. `no` lists them as `normal` does, so an
/// untracked file still makes a slot dirty
#[cfg(unix)]
#[test_log::test]
fn every_status_of_the_pool_lists_untracked_files_in_the_mode_the_repository_configures() {
  let fixture = Fixture::new();
  let trace = fixture.home.path().join("trace2.json");
  let _env = test_utils::env_vars::EnvVars::set(&[("GIT_TRACE2_EVENT", &trace)]);
  // the `--untracked-files` of each `status`, of a get and the return of its slot
  let modes = |gits: &[Vec<String>]| -> Vec<String> {
    gits_of(gits, "status")
      .iter()
      .map(|argv| argv.iter().find(|arg| arg.starts_with("--untracked-files=")).cloned().unwrap_or_default())
      .collect()
  };
  let get_and_return = || {
    let path = path_of(&fixture.get(&[]));
    fixture.give_back(&path);
    (path, modes(&started_gits(&trace)))
  };

  let (path, unset) = get_and_return();
  assert!(!unset.is_empty() && unset.iter().all(|mode| mode == "--untracked-files=normal"), "{unset:?}");
  fixture.repo.set_config("status.showUntrackedFiles", "all").unwrap();
  let (_, all) = get_and_return();
  assert!(!all.is_empty() && all.iter().all(|mode| mode == "--untracked-files=all"), "{all:?}");

  fixture.repo.set_config("status.showUntrackedFiles", "no").unwrap();
  std::fs::write(Path::new(&path).join("left.txt"), "left behind\n").unwrap();
  let got = fixture.get(&[]);
  assert_eq!((&got["skipped"][0]["path"], &got["skipped"][0]["paths"]), (&json!(path), &json!(["left.txt"])), "{got}");
  let no = modes(&started_gits(&trace));
  assert!(!no.is_empty() && no.iter().all(|mode| mode == "--untracked-files=normal"), "{no:?}");
}

/// A get takes the free slot returned last first: its index, fsmonitor daemon and build caches are the warmest and its
/// commit the closest; the order they joined the pool decides only among the slots never returned. Each return records
/// its number in the pool and its time, by which the shrink orders the slots of every pool. The number alone orders the
/// pool for a get: a time that a step back of the clock made earlier does not change it
#[test_log::test]
fn the_free_slot_returned_last_is_leased_first() {
  let fixture = Fixture::new();
  let first = path_of(&fixture.get(&[]));
  let second = path_of(&fixture.get(&[]));
  let before = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
  fixture.give_back(&first);
  fixture.give_back(&second);
  let state: Value = serde_json::from_str(&std::fs::read_to_string(fixture.state_file()).unwrap()).unwrap();
  let returns: Vec<(&Value, bool)> = state["slots"]
    .as_array()
    .unwrap()
    .iter()
    .map(|slot| (&slot["returned"], slot["returned_at"].as_u64().is_some_and(|at| at >= before)))
    .collect();
  assert_eq!(returns, [(&json!(1), true), (&json!(2), true)], "{state}");
  // the second return an hour before the first, as a brd before the bound of `stamp_returned` records a step back
  let mut state = state;
  state["slots"][1]["returned_at"] = json!(before - 3_600);
  std::fs::write(fixture.state_file(), serde_json::to_vec(&state).unwrap()).unwrap();
  assert_eq!(path_of(&fixture.get(&[])), second);
  assert_eq!(path_of(&fixture.get(&[])), first);
}

/// A sync in a lease marks its worktree synced (`synced_mark`), in the git directory of the slot, which the slot keeps
/// across its leases: the return takes the mark out, and so does the get of a free slot that still has one, so the next
/// lease of the slot is a worktree no sync built anything for, and a window that opens it shows the Ready to Sync card
/// rather than syncing it of itself
#[test_log::test]
fn a_return_takes_out_the_mark_of_a_sync_in_the_lease() {
  let fixture = Fixture::new();
  let path = path_of(&fixture.get(&[]));
  mark_synced_in(&path);

  fixture.give_back(&path);
  assert!(!sync_core::synced_mark::synced_before(&path, PREFIX));
  assert_eq!(path_of(&fixture.get(&[])), path, "the same slot again");
  assert!(!sync_core::synced_mark::synced_before(&path, PREFIX));

  // a free slot a return of an older build left marked: the get takes the mark out too
  fixture.give_back(&path);
  mark_synced_in(&path);
  assert_eq!(path_of(&fixture.get(&[])), path);
  assert!(!sync_core::synced_mark::synced_before(&path, PREFIX));
}

/// `brd -C <slot>` started under one lease of the slot writes nothing into the files of the lease once the slot was
/// returned and leased again meanwhile: from a directory outside the slot, which the process check of a return does not
/// see, its sync neither marks the slot of the new lease synced nor records a landed state there; a command that starts
/// under the new lease writes them
#[test_log::test]
fn a_command_in_a_slot_writes_nothing_of_the_lease_once_the_slot_holds_another() {
  let fixture = Fixture::new();
  let path = path_of(&fixture.get(&["-b", "first"]));
  let in_slot = || {
    let options = bd_core::context::RepoOptions {
      repo: Some(Path::new(&path)),
      prefix: Some(PREFIX),
      full_ids: false,
      no_cache: true,
    };
    bd_core::context::RepoContext::resolve(&fixture.environment(fixture.home.path()), &options).unwrap()
  };
  let landed = || sync_core::lease_state::LeasePaths::of_worktree(Path::new(&path)).unwrap().landed();
  let started = in_slot();
  fixture.give_back(&path);
  assert_eq!(path_of(&fixture.get(&["-b", "second"])), path, "the same slot again");
  bd_core::sync_command::sync(&started).unwrap();
  assert!(!sync_core::synced_mark::synced_before(&path, PREFIX), "no mark of the lease before");
  assert!(!landed().exists(), "no landed state of the lease before");

  bd_core::sync_command::sync(&in_slot()).unwrap();
  assert!(sync_core::synced_mark::synced_before(&path, PREFIX), "a command under the new lease marks its slot");
  assert!(landed().exists(), "and records where its branch is");
}

/// Every file a lease leaves in the git directory of its slot (`lease_state::LeasePaths::all`: the mark of a sync, the landed
/// state, where each branch was at the last sync and a report of what landed not dismissed yet) goes with the return,
/// and with the get of a free slot that still has them: the next lease of the slot inherits none of them
#[test_log::test]
fn a_new_lease_of_a_slot_inherits_nothing_the_lease_before_left_in_its_git_directory() {
  let fixture = Fixture::new();
  let path = path_of(&fixture.get(&[]));
  // what a lease leaves, named here apart from the list the return goes by, so a file the list lacks fails
  let lease_files = ["synced.d", "synced", "landed.json"].map(|file| format!("{STATE_DIR}/{file}"));
  let leave = || {
    for file in &lease_files {
      let at = slot_git(&path, &["rev-parse", "--path-format=absolute", "--git-path", file]);
      let at = Path::new(at.trim());
      std::fs::create_dir_all(at.parent().unwrap()).unwrap();
      if file.ends_with("/synced.d") {
        std::fs::create_dir_all(at).unwrap();
        std::fs::write(at.join("prefix"), PREFIX).unwrap();
      } else {
        std::fs::write(at, "of the lease before").unwrap();
      }
    }
  };
  let left = || {
    lease_files
      .iter()
      .filter(|file| {
        let at = slot_git(&path, &["rev-parse", "--path-format=absolute", "--git-path", file]);
        Path::new(at.trim()).exists()
      })
      .cloned()
      .collect::<Vec<_>>()
  };
  leave();
  assert_eq!(left().len(), lease_files.len());
  fixture.give_back(&path);
  assert_eq!(path_of(&fixture.get(&[])), path, "the same slot again");
  assert_eq!(left(), Vec::<String>::new(), "the return took them out");

  // a free slot a return of an older build left them in: the get takes them out too
  fixture.give_back(&path);
  leave();
  assert_eq!(path_of(&fixture.get(&[])), path);
  assert_eq!(left(), Vec::<String>::new(), "the get took them out");
}

/// The epoch of a worktree is the lease its slot holds now (`worktree_epoch`): what the app recorded of the slot by its
/// path under one lease is of another epoch once the slot is returned and leased again, so it counts as absent; the
/// main checkout, which is no slot, has none
#[test_log::test]
fn the_epoch_of_a_slot_is_its_lease_and_changes_with_each_return_and_get() {
  let fixture = Fixture::new();
  let got = fixture.get(&[]);
  let path = path_of(&got);
  let first = worktree_epoch(Path::new(&path));
  assert_eq!(first, WorktreeEpoch::Lease(got["lease_id"].as_str().unwrap().to_owned()));

  fixture.give_back(&path);
  let free = worktree_epoch(Path::new(&path));
  assert!(matches!(&free, WorktreeEpoch::Lease(epoch) if epoch.starts_with("returned ")), "{free:?}");

  let again = fixture.get(&[]);
  assert_eq!(path_of(&again), path, "the same slot again");
  let second = worktree_epoch(Path::new(&path));
  assert_eq!(second, WorktreeEpoch::Lease(again["lease_id"].as_str().unwrap().to_owned()));
  assert!(second != first && second != free);

  assert_eq!(worktree_epoch(fixture.repo.path()), WorktreeEpoch::NotASlot, "the main checkout is no slot");
}

/// The epoch reads only what it needs of the state of the pool: a state a later build wrote, with a state of a lease
/// and fields this build does not know, still tells the lease of the slot; a state that cannot be parsed tells nothing
/// (`Unknown`), never that the slot is no slot, so nothing the app recorded of the slot is forgotten for it
#[test_log::test]
fn the_epoch_reads_a_state_of_a_later_build_and_is_unknown_for_one_it_cannot_parse() {
  let fixture = Fixture::new();
  let got = fixture.get(&[]);
  let path = path_of(&got);
  let lease = WorktreeEpoch::Lease(got["lease_id"].as_str().unwrap().to_owned());
  let state = std::fs::read_to_string(fixture.state_file()).unwrap();
  let mut later: Value = serde_json::from_str(&state).unwrap();
  later["slots"][0]["lease"]["state"] = json!("a_state_of_a_later_build");
  later["slots"][0]["a_field_of_a_later_build"] = json!(true);
  write_state(&fixture, &serde_json::to_string(&later).unwrap());
  assert_eq!(worktree_epoch(Path::new(&path)), lease);

  write_state(&fixture, &state[..state.len() / 2]);
  assert_eq!(worktree_epoch(Path::new(&path)), WorktreeEpoch::Unknown);
  write_state(&fixture, &state);
  assert_eq!(worktree_epoch(Path::new(&path)), lease);
}

/// A submodule and a checkout of a separate git directory have a `.git` file too, which names a git directory without a
/// `commondir`: no linked worktree, so no slot (`NotASlot`), as the main checkout; their frames seed. A `.git` file that
/// cannot be read tells nothing (`Unknown`)
#[test_log::test]
fn a_submodule_and_a_separate_git_directory_are_no_slot_and_an_unreadable_git_file_is_unknown() {
  let fixture = Fixture::new();
  let place = tempfile::tempdir().unwrap();
  let separate = place.path().join("checkout");
  let status = test_utils::git_test_utils::git_command()
    .args(["init", "--quiet", "--separate-git-dir"])
    .arg(place.path().join("checkout.git"))
    .arg(&separate)
    .status()
    .unwrap();
  assert!(status.success());
  assert!(separate.join(".git").is_file());
  assert_eq!(worktree_epoch(&separate), WorktreeEpoch::NotASlot);
  // a commit, so the checkout can be the repository of a submodule
  let status = test_utils::git_test_utils::git_command()
    .args([
      "-c",
      "user.name=Test User",
      "-c",
      "user.email=test@example.com",
      "commit",
      "--quiet",
      "--allow-empty",
      "-m",
      "Initial",
    ])
    .current_dir(&separate)
    .status()
    .unwrap();
  assert!(status.success());

  let status = test_utils::git_test_utils::git_command()
    .args(["-c", "protocol.file.allow=always", "submodule", "--quiet", "add"])
    .arg(&separate)
    .arg("sub")
    .current_dir(fixture.repo.path())
    .status()
    .unwrap();
  assert!(status.success());
  let submodule = fixture.repo.path().join("sub");
  assert!(submodule.join(".git").is_file());
  assert_eq!(worktree_epoch(&submodule), WorktreeEpoch::NotASlot);

  #[cfg(unix)]
  {
    use std::os::unix::fs::PermissionsExt;
    let dot_git = submodule.join(".git");
    std::fs::set_permissions(&dot_git, std::fs::Permissions::from_mode(0o000)).unwrap();
    let unreadable = worktree_epoch(&submodule);
    std::fs::set_permissions(&dot_git, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(unreadable, WorktreeEpoch::Unknown);
  }
}

/// The parse of the state of a pool is kept by its bytes: a state written in place with the size and the time of the one
/// before (a time by the millisecond on Linux, an inode given again, no inode on Windows) is read anew
#[test_log::test]
fn the_epoch_reads_a_state_anew_that_keeps_the_size_and_the_time_of_the_one_before() {
  let fixture = Fixture::new();
  let got = fixture.get(&[]);
  let path = path_of(&got);
  let id = got["lease_id"].as_str().unwrap().to_owned();
  assert_eq!(worktree_epoch(Path::new(&path)), WorktreeEpoch::Lease(id.clone()));
  let state = std::fs::read_to_string(fixture.state_file()).unwrap();
  let modified = std::fs::metadata(fixture.state_file()).unwrap().modified().unwrap();
  // another id of the same length, written over the file, its time set back
  let other: String = id
    .chars()
    .map(|char| {
      if char == '-' {
        '-'
      } else if char == 'f' {
        'e'
      } else {
        'f'
      }
    })
    .collect();
  std::fs::write(fixture.state_file(), state.replace(&id, &other)).unwrap();
  std::fs::File::options().write(true).open(fixture.state_file()).unwrap().set_modified(modified).unwrap();
  assert_eq!(worktree_epoch(Path::new(&path)), WorktreeEpoch::Lease(other));
}

/// Replaces the state of the pool of `fixture` with `text` by a rename, as every writer of the pool does
fn write_state(fixture: &Fixture, text: &str) {
  let temporary = fixture.state_file().with_extension("next");
  std::fs::write(&temporary, text).unwrap();
  std::fs::rename(&temporary, fixture.state_file()).unwrap();
}

/// The `status` of the pool writes the slot's index: after a get and its return, a `status` that may not write (the
/// executor's default) finds the untracked cache filled and opens almost no directory, where a cold index opens all
#[cfg(unix)]
#[test_log::test]
fn the_status_of_a_slot_leaves_its_untracked_cache_warm() {
  let fixture = Fixture::new();
  fixture.repo.set_config("core.untrackedCache", "true").unwrap();
  let files: Vec<(String, String)> = (0..20).map(|n| (format!("dir{n}/sub/file.txt"), format!("{n}\n"))).collect();
  let files: Vec<(&str, &str)> = files.iter().map(|(path, content)| (path.as_str(), content.as_str())).collect();
  fixture.repo.create_commit_with_files("Add the directories", &files);
  let trace = fixture.home.path().join("trace2.json");
  // the counters of `read_directory` are nested deeper than the 2 levels trace2 keeps by default
  let _env = test_utils::env_vars::EnvVars::set(&[("GIT_TRACE2_EVENT", trace.as_os_str()), ("GIT_TRACE2_EVENT_NESTING", std::ffi::OsStr::new("10"))]);
  // `opendir` of the `read_directory` of one `status` in the slot that may not write its index
  let opened = |path: &str| -> u64 {
    std::fs::write(&trace, "").unwrap();
    slot_git(path, &["status", "--porcelain=v1", "-z", "--untracked-files=normal"]);
    std::fs::read_to_string(&trace)
      .unwrap()
      .lines()
      .filter_map(|line| serde_json::from_str::<Value>(line).ok())
      .filter(|event| event["event"] == json!("data") && event["category"] == json!("read_directory") && event["key"] == json!("opendir"))
      .filter_map(|event| event["value"].as_str().and_then(|value| value.parse().ok()))
      .next_back()
      .unwrap_or_else(|| panic!("no read_directory in the trace"))
  };

  let path = path_of(&fixture.get(&[]));
  // git leaves a directory changed in the second of the index write out of the cache; a real slot's are older
  let hour_ago = std::time::SystemTime::now() - Duration::from_secs(3600);
  for (dir, _) in &files {
    for dir in Path::new(dir).ancestors().skip(1).filter(|dir| !dir.as_os_str().is_empty()) {
      std::fs::File::open(Path::new(&path).join(dir)).unwrap().set_modified(hour_ago).unwrap();
    }
  }
  fixture.give_back(&path);
  let warm = opened(&path);
  assert!(warm <= 2, "a warm status opened {warm} directories");
  // the same `status` on an index whose cache is empty opens every directory, again and again
  slot_git(&path, &["update-index", "--no-untracked-cache"]);
  slot_git(&path, &["update-index", "--untracked-cache"]);
  let cold = (opened(&path), opened(&path));
  assert!(cold.0 > 40 && cold.1 > 40, "a cold status opened {cold:?} directories");
}

/// The entries of the number directories of the pool directory of `got`, the notes of the leases beside them left out:
/// what a clone may leave behind
#[cfg(unix)]
fn pool_entries(got: &Value) -> Vec<String> {
  let mut entries: Vec<String> = std::fs::read_dir(got["pool"].as_str().unwrap())
    .unwrap()
    .flatten()
    // the notes of the leases beside the slots (`lease_notes`)
    .filter(|number| number.file_name() != "notes")
    .flat_map(|number| {
      std::fs::read_dir(number.path())
        .unwrap()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
    })
    .collect();
  entries.sort();
  entries
}

/// A source with an ignored build output, a change of a tracked file, a staged new file and an untracked file
#[cfg(target_os = "macos")]
fn source_with_local_work(fixture: &Fixture) {
  let repo = &fixture.repo;
  repo.create_commit("Ignore the build", ".gitignore", "/build/\n");
  std::fs::create_dir_all(repo.path().join("build")).unwrap();
  std::fs::write(repo.path().join("build/out.txt"), "warm\n").unwrap();
  std::fs::write(repo.path().join("a.txt"), "peer edit\n").unwrap();
  std::fs::write(repo.path().join("staged.txt"), "staged\n").unwrap();
  git(repo, &["add", "staged.txt"]);
  std::fs::write(repo.path().join("peer.txt"), "untracked\n").unwrap();
}

/// A clone gives each tracked file a new inode and ctime. The index of the template held the old ones, and the
/// `checkout --force` of the get wrote every tracked file again: 14 GB of blocks of its own and 16 minutes of writes in
/// a new slot of idea-1. Now the index takes the stat data of the cloned files, so an unchanged file keeps the birth
/// time of the source (the clone shares its blocks), and a `status` that may write the index writes nothing
#[cfg(target_os = "macos")]
#[test_log::test]
fn a_clone_keeps_the_cloned_files_that_the_checkout_does_not_change() {
  use std::os::unix::fs::MetadataExt;
  let fixture = Fixture::new();
  let source_file = fixture.repo.path().join("a.txt");
  // an mtime in 2020 moves the birth time of the file there too, so a file written by the get differs from it
  std::fs::File::options()
    .write(true)
    .open(&source_file)
    .unwrap()
    .set_times(std::fs::FileTimes::new().set_modified(std::time::UNIX_EPOCH + Duration::from_secs(1_600_000_000)))
    .unwrap();
  git(&fixture.repo, &["update-index", "-q", "--refresh"]);
  let born = std::fs::metadata(&source_file).unwrap().created().unwrap();

  let got = fixture.get(&[]);
  let path = path_of(&got);
  assert_eq!(got["created_by"], json!("clone"));
  let slot_file = Path::new(&path).join("a.txt");
  assert_eq!(std::fs::metadata(&slot_file).unwrap().created().unwrap(), born, "the checkout wrote a.txt again");
  let index = PathBuf::from(slot_git(&path, &["rev-parse", "--path-format=absolute", "--git-path", "index"]));
  let index_bytes = std::fs::read(&index).unwrap();
  let status = GitCommandExecutor::new()
    .cmd(&["status", "--porcelain"], &path)
    .env(&[("GIT_OPTIONAL_LOCKS", "1")])
    .output()
    .unwrap()
    .into_text();
  assert_eq!(status, "");
  assert!(std::fs::read(&index).unwrap() == index_bytes, "the status refreshed the index");
  assert_ne!(std::fs::metadata(&slot_file).unwrap().ino(), std::fs::metadata(&source_file).unwrap().ino());
  fixture.give_back(&path);
}

/// A linked worktree of the repository inside the source, untracked (`.claude/worktrees/a`, where Claude Code makes
/// them) or ignored (`build/wt`), is never part of a clone: its copy would share the index and HEAD of the original, and
/// `clean -fd` kept the untracked one, so every get failed. The get on a new branch passes, and the source keeps both
/// (issue 293)
#[cfg(target_os = "macos")]
#[test_log::test]
fn a_clone_leaves_out_the_linked_worktrees_inside_its_source() {
  let fixture = Fixture::new();
  source_with_local_work(&fixture);
  let root = fixture.repo.path();
  let nested = [".claude/worktrees/a", "build/wt"];
  for path in nested {
    git(&fixture.repo, &["worktree", "add", "--quiet", "--detach", root.join(path).to_str().unwrap()]);
  }
  let got = fixture.get(&["-b", "nested"]);
  let path = path_of(&got);
  assert_eq!(got["created_by"], json!("clone"), "{got}");
  let slot = Path::new(&path);
  for nested in nested {
    assert!(!slot.join(nested).exists(), "{nested} in the slot");
  }
  assert_eq!(std::fs::read_to_string(slot.join("build/out.txt")).unwrap(), "warm\n");
  assert_eq!(slot_git(&path, &["status", "--porcelain", "--untracked-files=all"]), "");
  assert_eq!(slot_git(&path, &["symbolic-ref", "HEAD"]), "refs/heads/nested");
  // the source as it was: both worktrees registered, none prunable, each with its index
  let listed = git(&fixture.repo, &["worktree", "list", "--porcelain"]);
  assert!(!listed.contains("prunable"), "{listed}");
  for nested in nested {
    assert_eq!(slot_git(&root.join(nested).to_string_lossy(), &["status", "--porcelain"]), "", "{nested}");
  }
  fixture.give_back(&path);
}

/// A nested repository of the source (a `git init` inside it, not a worktree of the repository) is a copy in the clone,
/// which `clean -fd` kept: the clean of a clone removes it (`clean -ffd`), and the source keeps its own (issue 293)
#[cfg(target_os = "macos")]
#[test_log::test]
fn a_clone_removes_a_nested_repository_of_its_source() {
  let fixture = Fixture::new();
  let nested = fixture.repo.path().join("nested");
  std::fs::create_dir_all(&nested).unwrap();
  slot_git(&nested.to_string_lossy(), &["init", "--quiet"]);
  std::fs::write(nested.join("n.txt"), "n\n").unwrap();
  let got = fixture.get(&[]);
  let path = path_of(&got);
  assert_eq!(got["created_by"], json!("clone"), "{got}");
  assert!(!Path::new(&path).join("nested").exists());
  assert_eq!(slot_git(&path, &["status", "--porcelain", "--untracked-files=all"]), "");
  assert!(nested.join(".git").is_dir() && nested.join("n.txt").exists());
  fixture.give_back(&path);
}

/// With no free slot, a new slot is an APFS clone of the source checkout: its HEAD's files, its ignored build outputs
/// (the warm cache), never its local changes, staged files or untracked files; the source keeps all of them
#[cfg(target_os = "macos")]
#[test_log::test]
fn a_new_slot_is_a_clone_of_the_source_without_its_local_work() {
  let fixture = Fixture::new();
  source_with_local_work(&fixture);
  let got = fixture.get(&[]);
  let path = path_of(&got);
  assert_eq!(
    (&got["created_by"], &got["cloned_from"], &got["reused"]),
    (&json!("clone"), &json!(git(&fixture.repo, &["rev-parse", "--show-toplevel"])), &json!(false))
  );
  let slot = Path::new(&path);
  assert_eq!(std::fs::read_to_string(slot.join("a.txt")).unwrap(), "a\n");
  assert_eq!(std::fs::read_to_string(slot.join("build/out.txt")).unwrap(), "warm\n");
  assert!(!slot.join("staged.txt").exists() && !slot.join("peer.txt").exists());
  assert_eq!(slot_git(&path, &["status", "--porcelain", "--untracked-files=all"]), "");
  assert_eq!(slot_git(&path, &["rev-parse", "HEAD"]), fixture.repo.head());
  // a linked worktree of the repository, its `.git` a file
  assert!(slot.join(".git").is_file());
  assert_eq!(
    slot_git(&path, &["rev-parse", "--path-format=absolute", "--git-common-dir"]),
    git(&fixture.repo, &["rev-parse", "--path-format=absolute", "--git-common-dir"])
  );
  assert_eq!(pool_entries(&got), [fixture.repo.path().file_name().unwrap().to_string_lossy()]);
  // the source as it was
  assert_eq!(std::fs::read_to_string(fixture.repo.path().join("a.txt")).unwrap(), "peer edit\n");
  // the output is trimmed: the first line loses its leading space
  assert_eq!(git(&fixture.repo, &["status", "--porcelain"]), "M a.txt\nA  staged.txt\n?? peer.txt");
  fixture.give_back(&path);
}

/// A free slot the get passed over (here a dirty one) is the template of the new slot: marked `templating` for the
/// clone, free again afterwards; the new slot is at the source HEAD, without the template's untracked file and with
/// its ignored files
#[cfg(target_os = "macos")]
#[test_log::test]
fn a_new_slot_is_a_clone_of_a_free_slot() {
  let fixture = Fixture::new();
  fixture.repo.create_commit("Ignore the build", ".gitignore", "/build/\n");
  let template = path_of(&fixture.get(&[]));
  fixture.give_back(&template);
  std::fs::create_dir_all(Path::new(&template).join("build")).unwrap();
  std::fs::write(Path::new(&template).join("build/cache.txt"), "warm\n").unwrap();
  std::fs::write(Path::new(&template).join("left.txt"), "left\n").unwrap();
  fixture.repo.create_commit("Add c", "c.txt", "c\n");

  let got = fixture.get(&[]);
  let path = path_of(&got);
  assert_ne!(path, template);
  assert_eq!((&got["created_by"], &got["cloned_from"]), (&json!("clone"), &json!(template)), "{got}");
  let slot = Path::new(&path);
  assert_eq!(std::fs::read_to_string(slot.join("c.txt")).unwrap(), "c\n");
  assert_eq!(std::fs::read_to_string(slot.join("build/cache.txt")).unwrap(), "warm\n");
  assert!(!slot.join("left.txt").exists());
  assert_eq!(slot_git(&path, &["status", "--porcelain"]), "");
  // the template is free again, still dirty, its files as they were
  let status = fixture.status();
  assert_eq!(states(&status), [(template.clone(), "free".to_string()), (path, "ready".to_string())]);
  assert_eq!(status["slots"][0]["dirty"], json!(true));
  assert!(Path::new(&template).join("left.txt").exists());
}

/// A clone that `clonefile(2)` refuses (here a file it can't read) leaves nothing behind, and the get checks out instead
#[cfg(unix)]
#[test_log::test]
fn a_clone_that_fails_falls_back_to_a_checkout() {
  let fixture = Fixture::new();
  let unreadable = UnreadableFile::new(&fixture.repo);
  let got = fixture.get(&[]);
  drop(unreadable);
  assert_eq!((&got["created_by"], got.get("cloned_from")), (&json!("checkout"), None), "{got}");
  assert_eq!(pool_entries(&got), [fixture.repo.path().file_name().unwrap().to_string_lossy()]);
  let path = path_of(&got);
  assert_eq!(slot_git(&path, &["status", "--porcelain"]), "");
  assert_eq!(std::fs::read_to_string(Path::new(&path).join("b.txt")).unwrap(), "b\n");
}

/// A new slot by a full checkout (here the clone fails) ends with one `status` that writes the index, without the
/// clones lock: the fsmonitor token of the checkout is older than the files it wrote, and its index has no untracked
/// cache yet. The reuse of the slot by the diff, after its own check, runs no such `status`
#[cfg(unix)]
#[test_log::test]
fn a_new_slot_by_a_full_checkout_writes_a_status_into_its_index() {
  let fixture = Fixture::new();
  let unreadable = UnreadableFile::new(&fixture.repo);
  let steps = std::sync::Mutex::new(Vec::new());
  let added = printed(&fixture, &get_with_steps(&fixture, "first", &steps).unwrap());
  drop(unreadable);
  assert_eq!(added["created_by"], json!("checkout"), "{added}");
  let failed_clone: &[&str] = if cfg!(target_os = "macos") { &["clone"] } else { &[] };
  assert_eq!(kinds(&steps), [&["reserve", "reserve adding"][..], failed_clone, &["checkout", "warm"]].concat());
  let path = path_of(&added);
  assert_eq!(
    steps.lock().unwrap().last().map(ToString::to_string),
    Some(format!("writing the stat data, the fsmonitor token and the untracked cache of {path} into its index"))
  );
  assert_eq!(steps_of_reuse(&fixture, &path, &steps), ["reserve", reused_check(), "checkout"]);
}

/// The trash of the pool of `fixture` is empty, and the log `text` has `freed.1` lines `freed.0`, one per slot a command
/// freed, each before the line `deleted` of the delete of their trash: the command deleted it once every slot was free
pub(crate) fn assert_trash_deleted_once_free(fixture: &Fixture, text: &str, freed: (&str, usize), deleted: &str) {
  let trash = fixture.repo.path().join(".git").join(STATE_DIR).join("trash");
  assert_eq!(std::fs::read_dir(&trash).map_or(0, Iterator::count), 0, "the trash is empty");
  let lines: Vec<usize> = text.match_indices(freed.0).map(|(at, _)| at).collect();
  let deleted = text.find(deleted).unwrap_or_else(|| panic!("no {deleted:?} in {text}"));
  assert!(lines.len() == freed.1 && lines.iter().all(|&at| at < deleted), "{text}");
}

/// Commit `file` in the slot at `path`
pub(crate) fn commit_in(path: &str, subject: &str, file: &str) -> String {
  commit_content(path, subject, file, &format!("{subject}\n"))
}

/// A lease whose commits landed by `brd pick --follow`, on master with a peer commit, after which a peer rewrote master:
/// the slot's HEAD is reachable from no branch. Returns the fixture and the slot
fn followed_then_rewritten() -> (Fixture, String) {
  let fixture = Fixture::new();
  let path = path_of(&fixture.get(&[]));
  commit_in(&path, "(lane) Add a", "lane-a.txt");
  commit_in(&path, "(lane) Add b", "lane-b.txt");
  fixture.repo.create_commit("(peer) Add p", "p.txt", "p\n");
  let (exit_code, picked) = bd_cli::fixture_test::run_in(&fixture.repo, &["pick", "--from", &path, "--follow"]);
  assert_eq!((exit_code, &picked["followed"]["state"]), (0, &json!("moved")), "{picked}");
  let followed = slot_git(&path, &["rev-parse", "HEAD"]);
  git(&fixture.repo, &["commit", "-q", "--amend", "-m", "(lane) Add b, reworded"]);
  let (_, reachable) = fixture
    .repo
    .git_executor()
    .execute_command_with_status(&["merge-base", "--is-ancestor", &followed, "master"], fixture.repo.path_str())
    .unwrap();
  assert_ne!(reachable, 0, "the followed tip is no longer in master");
  (fixture, path)
}

/// After a follow and a rewrite of master, the slot's commits are landed by content: the return decides by a dry run
/// of the pick onto the source branch, not by reachability
#[test_log::test]
fn a_return_after_a_follow_and_a_rewrite_of_master_finds_the_work_landed_by_content() {
  let (fixture, path) = followed_then_rewritten();
  let returned = fixture.give_back(&path);
  assert_eq!((&returned["landed_check"], &returned["landed_branch"]), (&json!("content"), &json!("master")), "{returned}");
  assert_eq!(returned.get("given_up"), None);
}

/// Write `content` into `file` of the slot at `path` and commit it as `subject`
pub(crate) fn commit_content(path: &str, subject: &str, file: &str, content: &str) -> String {
  std::fs::write(Path::new(path).join(file), content).unwrap();
  slot_git(path, &["add", file]);
  slot_git(path, &["commit", "-q", "-m", subject]);
  slot_git(path, &["rev-parse", "HEAD"])
}

fn commit_as_other_author(repo: &TestRepo, subject: &str, files: &[(&str, &str)]) -> String {
  for (file, content) in files {
    std::fs::write(repo.path().join(file), content).unwrap();
    git(repo, &["add", file]);
  }
  slot_git(
    repo.path_str(),
    &["-c", "user.name=Target Author", "-c", "user.email=target@example.com", "commit", "-q", "-m", subject],
  );
  git(repo, &["rev-parse", "HEAD"])
}

/// The `(commit, proof)` of each commit a return or a takeover found landed
pub(crate) fn proofs(landed: &Value) -> Vec<(String, String)> {
  landed
    .as_array()
    .unwrap_or_else(|| panic!("no landed commits: {landed}"))
    .iter()
    .map(|commit| (commit["commit"].as_str().unwrap().to_string(), commit["proof"].as_str().unwrap().to_string()))
    .collect()
}

/// A commit of the slot landed on master with a conflict resolution, as the twin of `brd update`: the same identity, and
/// a change that holds every line of the commit and its fixup, with a line more. Its pick conflicts, its patch id
/// differs, and the ladder proves nothing; the twin proves both
#[test_log::test]
fn a_return_finds_a_commit_that_landed_with_a_conflict_resolution() {
  let fixture = Fixture::new();
  fixture.repo.create_commit("Add f", "f.txt", "a\nz\n");
  let path = path_of(&fixture.get(&[]));
  let commit = commit_content(&path, "(lane) Add b to f", "f.txt", "a\nb\nz\n");
  let fixup = commit_content(&path, "fixup! (lane) Add b to f", "f.txt", "a\nb\nb2\nz\n");
  fixture.repo.create_commit("(peer) Add m to f", "f.txt", "a\nm\nz\n");
  // the robot's resolution: the commit with its fixup folded in, onto the peer's line, and one line of its own
  std::fs::write(fixture.repo.path().join("f.txt"), "a\nb\nb2\nm\nz2\n").unwrap();
  git(&fixture.repo, &["commit", "-q", "-a", "-C", &commit]);

  let returned = fixture.give_back(&path);
  assert_eq!(
    (proofs(&returned["landed"]), &returned["landed_check"]),
    (vec![(fixup, "twin".to_string()), (commit, "twin".to_string())], &json!("content")),
    "{returned}"
  );
}

#[test_log::test]
fn a_return_counts_two_folded_fixups_as_landed_without_confirmation() {
  let fixture = Fixture::new();
  fixture.repo.create_commit("Add f", "f.txt", "a\nz\n");
  let source_head = git(&fixture.repo, &["rev-parse", "HEAD"]);
  let path = path_of(&fixture.get(&[]));
  let target = commit_as_other_author(&fixture.repo, "(lane) X", &[("target.txt", "target\n")]);
  let first = commit_content(&path, "fixup! (lane) X", "folded-one.txt", "first\n");
  let second = commit_content(&path, "fixup! (lane) X", "folded-two.txt", "second\n");

  let (pick_code, picked) = fixture.run(&["--prefix", PREFIX, "pick", "--from", &path]);
  assert_eq!(pick_code, 0, "{picked}");
  let (fold_code, folded) = fixture.run(&["--prefix", PREFIX, "fold"]);
  assert_eq!(fold_code, 0, "{folded}");
  assert!(target.starts_with(folded["folded"][0]["commit"].as_str().unwrap()), "{folded}");
  let folded_fixups = folded["folded"][0]["fixups"].as_array().unwrap();
  assert_eq!(folded_fixups.len(), 2, "{folded}");
  assert_eq!(std::fs::read_to_string(fixture.repo.path().join("folded-one.txt")).unwrap(), "first\n");
  assert_eq!(std::fs::read_to_string(fixture.repo.path().join("folded-two.txt")).unwrap(), "second\n");
  assert_eq!(git(&fixture.repo, &["show", "HEAD:folded-one.txt"]), "first");
  assert_eq!(git(&fixture.repo, &["show", "HEAD:folded-two.txt"]), "second");
  assert_eq!(git(&fixture.repo, &["rev-parse", "HEAD~1"]), source_head);
  let folded_head = git(&fixture.repo, &["rev-parse", "HEAD"]);
  let pairs = [(vec![first.as_str()], folded_head.as_str()), (vec![second.as_str()], folded_head.as_str())];
  let interdiffs = git_ops::landed_pairing::interdiffs(fixture.repo.git_executor(), &path, &pairs).unwrap();
  assert!(interdiffs.iter().all(|interdiff| interdiff.local_only.is_empty()), "{interdiffs:?}");

  let twin = commit_content(&path, "(lane) Add b to f", "f.txt", "a\nb\nz\n");
  fixture.repo.create_commit("(peer) Add m to f", "f.txt", "a\nm\nz\n");
  std::fs::write(fixture.repo.path().join("f.txt"), "a\nb\nm\nz\n").unwrap();
  git(&fixture.repo, &["add", "f.txt"]);
  git(&fixture.repo, &["commit", "-q", "-C", &twin, "--date=2001-02-03T04:05:06Z"]);
  let newest_target = git(&fixture.repo, &["log", "--format=%H", "-1", "--grep=X", "master"]);
  assert_eq!(newest_target, folded_head);

  let returned = fixture.give_back(&path);
  let landed = proofs(&returned["landed"]);
  assert_eq!(landed.len(), 3, "{returned}");
  for fixup in [&first, &second] {
    assert_eq!(
      landed.iter().find(|(commit, _)| commit == fixup).map(|(_, proof)| proof.as_str()),
      Some("folded_fixup"),
      "{returned}"
    );
  }
  assert_eq!(
    landed.iter().find(|(commit, _)| commit == &twin).map(|(_, proof)| proof.as_str()),
    Some("subject_twin"),
    "{returned}"
  );
  assert_eq!(returned.get("given_up"), None, "{returned}");
}

#[test_log::test]
fn a_folded_fixup_stays_unlanded_when_its_target_lacks_a_changed_line() {
  let fixture = Fixture::new();
  let path = path_of(&fixture.get(&[]));
  commit_as_other_author(&fixture.repo, "(lane) X", &[("folded-one.txt", "first\n")]);
  std::fs::write(Path::new(&path).join("folded-one.txt"), "first\n").unwrap();
  std::fs::write(Path::new(&path).join("folded-two.txt"), "second\n").unwrap();
  slot_git(&path, &["add", "folded-one.txt", "folded-two.txt"]);
  slot_git(&path, &["commit", "-q", "-m", "fixup! (lane) X"]);
  let fixup = slot_git(&path, &["rev-parse", "HEAD"]);

  let (exit_code, output) = fixture.run_in(Path::new(&path), &["lease", "return"]);
  assert_error(&output, exit_code, (4, "unlanded_commits"));
  assert_eq!(output["error"]["commits"], json!([fixup]), "{output}");
}

#[test]
fn a_folded_fixup_proof_is_named_in_the_return_output() {
  let output = crate::lease_command::landed_output(&[LandedCommit {
    id: "fixup-id".to_string(),
    subject: "fixup! (lane) X".to_string(),
    proof: Proof::FoldedFixup { target: "target-id".to_string() },
  }]);
  assert_eq!(serde_json::to_value(output).unwrap()[0]["proof"], json!("folded_fixup"));
}

/// Issue #351: a prefixed `(b) fixup! <subject>` commit made in a lease that modifies and deletes lines introduced by
/// its target `(b) <subject>` (plus shared blank and brace lines), picked with `brd lease pick` and folded on master
/// with `brd fold --branch b`, is proven as `folded_fixup` on `brd lease return` without `--confirm-preserved`
#[test_log::test]
fn a_return_counts_a_prefixed_fixup_picked_and_folded_into_its_target_as_landed() {
  let fixture = Fixture::new();
  fixture
    .repo
    .create_commit("(b) Add login", "login.rs", "fn login() {\n  old_check();\n  debug_log();\n\n}\n");
  fixture.repo.create_commit("(peer) Unrelated", "peer.txt", "peer\n");
  let path = path_of(&fixture.get(&[]));

  commit_content(&path, "(b) fixup! Add login", "login.rs", "fn login() {\n  new_check();\n\n}\n\nfn helper() {\n}\n");
  let (pick_code, picked) = fixture.run_in(Path::new(&path), &["--prefix", PREFIX, "lease", "pick"]);
  assert_eq!(pick_code, 0, "{picked}");
  let fixup = slot_git(&path, &["rev-parse", "HEAD"]);

  let (fold_code, folded) = fixture.run(&["--prefix", PREFIX, "fold", "--branch", "b"]);
  assert_eq!(fold_code, 0, "{folded}");
  assert_eq!(folded["folded"].as_array().map(Vec::len), Some(1), "{folded}");
  assert_eq!(
    std::fs::read_to_string(fixture.repo.path().join("login.rs")).unwrap(),
    "fn login() {\n  new_check();\n\n}\n\nfn helper() {\n}\n"
  );

  let returned = fixture.give_back(&path);
  assert_eq!(
    (proofs(&returned["landed"]), &returned["landed_check"]),
    (vec![(fixup, "folded_fixup".to_string())], &json!("content")),
    "{returned}"
  );
  assert_eq!(returned.get("given_up"), None, "{returned}");
}

/// An unfolded prefixed `(b) fixup! <subject>` that deletes a line its target introduced stays unlanded even when the
/// target commit on master was rewritten without folding the fixup in
#[test_log::test]
fn a_return_refuses_an_unfolded_prefixed_fixup_that_deletes_a_target_line() {
  let fixture = Fixture::new();
  fixture.repo.create_commit("(b) Add login", "login.rs", "fn login() {\n  dbg!(user);\n}\n");
  let path = path_of(&fixture.get(&[]));
  let fixup = commit_content(&path, "(b) fixup! Add login", "login.rs", "fn login() {\n}\n");

  // Rewrite `(b) Add login` on master without folding `fixup` in: `login.rs` still keeps `dbg!(user);`
  std::fs::write(fixture.repo.path().join("other.txt"), "other\n").unwrap();
  git(&fixture.repo, &["add", "other.txt"]);
  git(&fixture.repo, &["commit", "-q", "--amend", "--no-edit"]);

  let (exit_code, output) = fixture.run_in(Path::new(&path), &["lease", "return"]);
  assert_error(&output, exit_code, (4, "unlanded_commits"));
  assert_eq!(output["error"]["commits"], json!([fixup]), "{output}");
}

/// A commit of the slot removes a line that master rewrote meanwhile, and the robot's resolution removed the rewritten
/// one: its twin lacks the removal of the old line, which the twin's parent no longer had, so nothing is lost. A commit
/// whose twin lacks the removal of a line the parent of the twin still holds is unlanded
#[test_log::test]
fn a_return_finds_a_commit_whose_twin_lacks_only_a_removal_master_made_before() {
  let fixture = Fixture::new();
  fixture.repo.create_commit_with_files("Add f and h", &[("f.txt", "a\nx\nz\n"), ("h.txt", "dup\nk\ndup\n")]);
  let path = path_of(&fixture.get(&[]));
  std::fs::write(Path::new(&path).join("g.txt"), "g\n").unwrap();
  slot_git(&path, &["add", "g.txt"]);
  let commit = commit_content(&path, "(lane) Drop x, add g", "f.txt", "a\nz\n");
  let kept = commit_content(&path, "(lane) Drop a dup", "h.txt", "k\ndup\n");
  fixture.repo.create_commit("(peer) Rewrite x", "f.txt", "a\ny\nz\n");
  // the resolution: the rewritten line goes, g comes
  std::fs::write(fixture.repo.path().join("f.txt"), "a\nz\n").unwrap();
  std::fs::write(fixture.repo.path().join("g.txt"), "g\n").unwrap();
  git(&fixture.repo, &["add", "f.txt", "g.txt"]);
  git(&fixture.repo, &["commit", "-q", "-C", &commit]);
  // a later change where the line was, so the pick of the commit onto master conflicts and proves nothing
  fixture.repo.create_commit("(peer) Add w", "f.txt", "a\nw\nz\n");
  // a twin of the second without its removal, while its parent still holds the line
  std::fs::write(fixture.repo.path().join("other.txt"), "other\n").unwrap();
  git(&fixture.repo, &["add", "other.txt"]);
  git(&fixture.repo, &["commit", "-q", "-C", &kept]);

  let (exit_code, output) = fixture.run_in(Path::new(&path), &["lease", "return"]);
  assert_error(&output, exit_code, (4, "unlanded_commits"));
  assert_eq!(output["error"]["commits"], json!([kept]), "{output}");
  slot_git(&path, &["reset", "-q", "--hard", "HEAD^"]);
  let returned = fixture.give_back(&path);
  assert_eq!(proofs(&returned["landed"]), vec![(commit, "twin_removed_before".to_string())], "{returned}");
}

/// A commit of the slot is on master made anew, at another author time: the same author and subject pair it, and its
/// lines decide, as for a twin. A commit of the same author and subject that lacks a line of the slot's is unlanded
#[test_log::test]
fn a_return_finds_a_commit_made_anew_by_its_author_and_subject() {
  let fixture = Fixture::new();
  fixture.repo.create_commit_with_files("Add f and h", &[("f.txt", "a\nz\n"), ("h.txt", "q\n")]);
  let path = path_of(&fixture.get(&[]));
  let commit = commit_content(&path, "(lane) Add b to f", "f.txt", "a\nb\nz\n");
  let other = commit_content(&path, "(lane) Add r to h", "h.txt", "q\nr\n");
  fixture.repo.create_commit("(peer) Add m to f", "f.txt", "a\nm\nz\n");
  let anew = |file: &str, content: &str, message_of: &str| {
    std::fs::write(fixture.repo.path().join(file), content).unwrap();
    git(&fixture.repo, &["add", file]);
    git(&fixture.repo, &["commit", "-q", "-C", message_of, "--date=2001-02-03T04:05:06Z"]);
  };
  anew("f.txt", "a\nb\nm\nz\n", &commit);
  // the same subject without the line of the slot's commit
  anew("h.txt", "q\ns\n", &other);

  let (exit_code, output) = fixture.run_in(Path::new(&path), &["lease", "return"]);
  assert_error(&output, exit_code, (4, "unlanded_commits"));
  assert_eq!(output["error"]["commits"], json!([other]), "{output}");
  slot_git(&path, &["reset", "-q", "--hard", "HEAD^"]);
  let returned = fixture.give_back(&path);
  assert_eq!(proofs(&returned["landed"]), vec![(commit, "subject_twin".to_string())], "{returned}");
}

/// A commit of the slot landed by its virtual copy: the sync resolved it by words into another change (its mapping
/// note, `v-commit-v1`), and the robot cherry-picked that copy onto master. Nothing of the commit itself is on master,
/// so only the note proves it
#[test_log::test]
fn a_return_finds_a_commit_that_landed_by_its_virtual_copy() {
  let fixture = Fixture::new();
  let got = fixture.get(&[]);
  let path = path_of(&got);
  let commit = commit_content(&path, "(lane) Add n", "n.txt", "n\n");
  let repo = &fixture.repo;
  git(repo, &["switch", "-q", "-c", "lane/virtual/lane", got["source_head"].as_str().unwrap()]);
  std::fs::write(repo.path().join("n.txt"), "n by words\n").unwrap();
  git(repo, &["add", "n.txt"]);
  git(repo, &["commit", "-q", "-m", "Add n", "--date=2001-02-03T04:05:06Z"]);
  let copy = repo.head();
  git(repo, &["switch", "-q", "master"]);
  git(repo, &["branch", "-q", "-D", "lane/virtual/lane"]);
  git(repo, &["cherry-pick", &copy]);
  git(repo, &["notes", "add", "-m", &format!("v-commit-v1:{copy}"), &commit]);

  let returned = fixture.give_back(&path);
  assert_eq!(proofs(&returned["landed"]), vec![(commit, "note".to_string())], "{returned}");
  assert_eq!(returned["landed"][0]["virtual_commit"], json!(copy), "{returned}");
}

/// A pick that landed the commit by a fast-forward and a reset of master that took it back by hand: the reflog of
/// master names the commit as a fork point, so a dry run of the pick finds nothing to pick, yet master lacks it. No
/// proof finds it there, and the return refuses it
#[test_log::test]
fn a_lease_whose_home_was_reset_past_its_commits_is_not_landed() {
  assert_unlanded_after_a_move_taken_back("merge: Fast-forward", "reset: moving to HEAD~1");
}

/// A fast-forward of master to the slot's commit (reflog message `moved`), then a move back (`back`): the return refuses
/// the commit, which master lacks
fn assert_unlanded_after_a_move_taken_back(moved: &str, back: &str) {
  let fixture = Fixture::new();
  let path = path_of(&fixture.get(&[]));
  let base = fixture.repo.head();
  let commit = commit_in(&path, "(lane) Add c", "lane-c.txt");
  fixture.repo.git(&["update-ref", "-m", moved, "refs/heads/master", &commit, &base]);
  fixture.repo.git(&["update-ref", "-m", back, "refs/heads/master", &base, &commit]);

  let (exit_code, output) = fixture.run_in(Path::new(&path), &["lease", "return"]);
  assert_error(&output, exit_code, (4, "unlanded_commits"));
  assert_eq!(output["error"]["commits"], json!([commit]));
}

/// A commit that master lacks is refused, and the refusal names only it: not the followed, landed commits that the
/// rewrite left unreachable
#[test_log::test]
fn a_return_refuses_only_the_commit_that_the_source_branch_lacks() {
  let (fixture, path) = followed_then_rewritten();
  let unlanded = commit_in(&path, "(lane) Add c", "lane-c.txt");
  let (exit_code, output) = fixture.run_in(Path::new(&path), &["lease", "return"]);
  assert_error(&output, exit_code, (4, "unlanded_commits"));
  assert_eq!(output["error"]["commits"], json!([unlanded]));
  assert!(output["error"]["message"].as_str().unwrap().contains("master lacks by content"), "{output}");
  // a source without a branch: reachability decides, and says why
  let mut state: Value = serde_json::from_slice(&std::fs::read(fixture.state_file()).unwrap()).unwrap();
  state["slots"][0]["lease"].as_object_mut().unwrap().remove("source_branch");
  std::fs::write(fixture.state_file(), state.to_string()).unwrap();
  let (exit_code, output) = fixture.run_in(Path::new(&path), &["lease", "return"]);
  assert_error(&output, exit_code, (4, "unlanded_commits"));
  assert!(output["error"]["commits"].as_array().unwrap().len() > 1, "{output}");
  assert!(output["error"]["message"].as_str().unwrap().contains("detached HEAD"), "{output}");
}

/// A coordinator returns the lease of another session by its id from the shared checkout, without `--workspace`; a
/// second return of the same id is `no_lease` that names the lease, not the checkout it ran in
#[test_log::test]
fn a_return_by_lease_id_from_another_checkout_returns_the_slot_of_the_lease() {
  let fixture = Fixture::new();
  let got = fixture.get(&[]);
  let lease_id = got["lease_id"].as_str().unwrap();
  let (exit_code, output) = fixture.run(&["lease", "return", "--lease-id", lease_id]);
  assert_eq!(exit_code, 0, "{output}");
  assert_eq!((&output["lease_id"], &output["repository"]), (&got["lease_id"], &got["path"]), "{output}");
  assert_eq!(states(&fixture.status())[0].1, "free");

  let (exit_code, output) = fixture.run(&["lease", "return", "--lease-id", lease_id]);
  assert_error(&output, exit_code, (2, "no_lease"));
  let message = output["error"]["message"].as_str().unwrap();
  assert!(
    message.contains(&format!("No slot of this repository's pool holds the lease {lease_id}: it was returned already")),
    "{output}"
  );
}

/// A fast-forward pick of the slot's commit that rolled back left the commit in the reflog of master, and its rollback
/// took it back: the commit is unlanded, not a fork point that makes it landed
#[test_log::test]
fn a_return_after_a_pick_that_rolled_back_refuses_the_commit() {
  assert_unlanded_after_a_move_taken_back("branch-deck: pick", "branch-deck: pick rolled back");
}

/// A session lands a commit with `brd pick --follow`, then fixes its message on the shared branch from its own worktree
/// (`brd -C <shared checkout> reword`): the worktree needs nothing, its old tip is landed by content, a later pick
/// lands only a new commit and moves the worktree, and the return passes
#[test_log::test]
fn a_session_rewords_its_landed_commit_from_its_lease() {
  let fixture = Fixture::new();
  let path = path_of(&fixture.get(&[]));
  commit_in(&path, "(lane) Add a with a subject that is far longer than the rule of the repository allows", "lane-a.txt");
  // a fast-forward: the shared branch is at the worktree's tip
  let (exit_code, picked) = bd_cli::fixture_test::run_in(&fixture.repo, &["pick", "--from", &path, "--follow"]);
  assert_eq!((exit_code, &picked["followed"]["state"]), (0, &json!("at_tip")), "{picked}");
  let shared = fixture.repo.path_str();
  let head = fixture.repo.head();

  let (exit_code, reworded) = fixture.run_in(
    Path::new(&path),
    &["-C", shared, "--prefix", PREFIX, "reword", &head, "--subject", "(lane) Add a", "--expect-head", &head],
  );
  assert_eq!((exit_code, &reworded["rewritten"]), (0, &json!(1)), "{reworded}");
  assert_eq!(git(&fixture.repo, &["log", "-1", "--format=%s"]), "(lane) Add a");
  assert_eq!(slot_git(&path, &["rev-parse", "HEAD"]), head, "the worktree stays where it was");

  // nothing left to pick: the old tip is the fork point
  let (exit_code, output) = bd_cli::fixture_test::run_in(&fixture.repo, &["pick", "--from", &path, "--dry-run"]);
  assert_eq!((exit_code, &output["state"]), (0, &json!("up_to_date")), "{output}");

  // a new commit lands alone, and the worktree follows onto the reworded branch
  let new = commit_in(&path, "(lane) Add b", "lane-b.txt");
  let (exit_code, output) = bd_cli::fixture_test::run_in(&fixture.repo, &["pick", "--from", &path, "--follow"]);
  assert_eq!((exit_code, &output["followed"]["state"]), (0, &json!("moved")), "{output}");
  let picked: Vec<&str> = output["picked"].as_array().unwrap().iter().map(|commit| commit["subject"].as_str().unwrap()).collect();
  assert_eq!(picked, ["(lane) Add b"], "{output}");
  assert_eq!(output.get("already_present"), None, "{output}");
  assert_eq!(slot_git(&path, &["rev-parse", "HEAD"]), fixture.repo.head());
  assert_ne!(fixture.repo.head(), new, "a copy on the shared branch");

  let returned = fixture.give_back(&path);
  assert_eq!(returned.get("given_up"), None, "{returned}");
}

/// A session drops its own commit after the pick landed it: `brd drop` in the lease refuses it as `drop_in_home` and names
/// the two steps; the drop in the shared checkout takes it and its file out there, and the next pick lands nothing,
/// moves the lease past it and lets the lease go back
#[test_log::test]
fn a_session_drops_its_landed_commit_in_the_shared_checkout_and_its_lease_follows() {
  let fixture = Fixture::new();
  let path = path_of(&fixture.get(&[]));
  let base = fixture.repo.head();
  commit_in(&path, "(lane) Add a", "lane-a.txt");
  let (exit_code, picked) = bd_cli::fixture_test::run_in(&fixture.repo, &["pick", "--from", &path, "--follow"]);
  assert_eq!(exit_code, 0, "{picked}");
  let shared = fixture.repo.path_str();
  let head = fixture.repo.head();

  let (exit_code, refused) = fixture.run_in(Path::new(&path), &["--prefix", PREFIX, "drop", &head]);
  assert_error(&refused, exit_code, (4, "drop_in_home"));
  let steps: Vec<&str> = refused["error"]["next_steps"]
    .as_array()
    .unwrap()
    .iter()
    .map(|step| step["command"].as_str().unwrap())
    .collect();
  assert_eq!(steps.len(), 2, "{refused}");
  assert!(steps[0].ends_with(&format!("drop {head}")) && steps[1].ends_with("lease pick"), "{refused}");
  assert_eq!(fixture.repo.head(), head, "nothing changed");

  let (exit_code, dropped) = fixture.run_in(Path::new(&path), &["-C", shared, "--prefix", PREFIX, "drop", &head, "--expect-head", &head]);
  assert_eq!(exit_code, 0, "{dropped}");
  assert_eq!(fixture.repo.head(), base);
  assert!(!fixture.repo.path().join("lane-a.txt").exists());

  // nothing to land: the lease moves past the dropped commit, its file with it
  let (exit_code, output) = bd_cli::fixture_test::run_in(&fixture.repo, &["pick", "--from", &path, "--follow"]);
  assert_eq!((exit_code, &output["state"]), (0, &json!("up_to_date")), "{output}");
  assert_eq!(slot_git(&path, &["rev-parse", "HEAD"]), base);
  assert!(!Path::new(&path).join("lane-a.txt").exists());

  let returned = fixture.give_back(&path);
  assert_eq!(returned.get("given_up"), None, "{returned}");
}

/// A session rewords its own commit in the lease before the pick: `brd reword` moves the detached HEAD of the lease, which
/// stays detached, and the pick lands the new message; a commit the home branch has is `not_ahead_of_baseline`
#[test_log::test]
fn a_session_rewords_its_unlanded_commit_in_the_detached_lease() {
  let fixture = Fixture::new();
  let path = path_of(&fixture.get(&[]));
  let landed = fixture.repo.head();
  let own = commit_in(&path, "(lane) write the date", "lane-a.txt");

  let reword = |commit: &str, subject: &str| fixture.run_in(Path::new(&path), &["--prefix", PREFIX, "reword", commit, "--subject", subject]);
  let (exit_code, reworded) = reword(&own, "(lane) setup build: write the date");
  assert_eq!((exit_code, &reworded["rewritten"]), (0, &json!(1)), "{reworded}");
  assert_eq!(slot_git(&path, &["log", "-1", "--format=%s"]), "(lane) setup build: write the date");
  assert_eq!(slot_git(&path, &["rev-parse", "--abbrev-ref", "HEAD"]), "HEAD", "the lease stays detached");
  assert_eq!(fixture.repo.head(), landed, "the home branch stays");

  let (exit_code, refused) = reword(&landed, "Something else");
  assert_error(&refused, exit_code, (2, "not_ahead_of_baseline"));

  let (exit_code, picked) = fixture.run_in(Path::new(&path), &["--prefix", PREFIX, "lease", "pick"]);
  assert_eq!(exit_code, 0, "{picked}");
  assert_eq!(git(&fixture.repo, &["log", "-1", "--format=%s"]), "(lane) setup build: write the date");
  let returned = fixture.give_back(&path);
  assert_eq!(returned.get("given_up"), None, "{returned}");
}

/// A session folds its own fixup in the lease before the pick: `brd fold` moves the detached HEAD of the lease, which
/// stays detached, `brd undo` moves it back, and the pick lands the one folded commit
#[test_log::test]
fn a_session_folds_its_unlanded_fixup_in_the_detached_lease() {
  let fixture = Fixture::new();
  let path = path_of(&fixture.get(&[]));
  let landed = fixture.repo.head();
  commit_in(&path, "(lane) Add a", "lane-a.txt");
  let fixup = commit_content(&path, "fixup! (lane) Add a", "lane-a.txt", "fixed\n");
  let run = |args: &[&str]| fixture.run_in(Path::new(&path), &[&["--prefix", PREFIX], args].concat());
  let detached = || slot_git(&path, &["rev-parse", "--abbrev-ref", "HEAD"]) == "HEAD";

  let (exit_code, folded) = run(&["fold"]);
  assert_eq!((exit_code, folded["folded"].as_array().map(Vec::len)), (0, Some(1)), "{folded}");
  assert_eq!(slot_git(&path, &["log", "--format=%s", &format!("{landed}..HEAD")]), "(lane) Add a");
  assert!(detached(), "the lease stays detached");
  assert_eq!(fixture.repo.head(), landed, "the home branch stays");

  let (exit_code, undone) = run(&["undo", folded["undo_token"].as_str().unwrap()]);
  assert_eq!(exit_code, 0, "{undone}");
  assert_eq!(slot_git(&path, &["rev-parse", "HEAD"]), fixup);
  assert!(detached(), "the lease stays detached");

  let (exit_code, folded) = run(&["fold"]);
  assert_eq!(exit_code, 0, "{folded}");
  assert_picked_and_returned(&fixture, &path, &landed, "(lane) Add a");
  assert_eq!(std::fs::read_to_string(fixture.repo.path().join("lane-a.txt")).unwrap(), "fixed\n");
}

/// A session squashes and drops its own commits in the lease before the pick: both move the detached HEAD of the lease,
/// which stays detached, the drop with its files and its undo; a commit the home branch has is `not_ahead_of_baseline`,
/// and `--sync` is refused before anything is written, since a sync needs HEAD on a branch
#[test_log::test]
fn a_session_squashes_and_drops_its_unlanded_commits_in_the_detached_lease() {
  let fixture = Fixture::new();
  let path = path_of(&fixture.get(&[]));
  let landed = fixture.repo.head();
  let a = commit_in(&path, "(lane) Add a", "lane-a.txt");
  let b = commit_in(&path, "(lane) Add b", "lane-b.txt");
  let c = commit_in(&path, "(lane) Add c", "lane-c.txt");
  let run = |args: &[&str]| fixture.run_in(Path::new(&path), &[&["--prefix", PREFIX], args].concat());
  let detached = || slot_git(&path, &["rev-parse", "--abbrev-ref", "HEAD"]) == "HEAD";
  let subjects = || slot_git(&path, &["log", "--format=%s", &format!("{landed}..HEAD")]);

  let (exit_code, refused) = run(&["squash", &a, &b, "--sync"]);
  assert_error(&refused, exit_code, (4, "detached_head"));
  assert!(refused["error"]["next_steps"][0]["command"].as_str().unwrap().ends_with("lease pick"), "{refused}");
  let (exit_code, refused) = run(&["reword", &a, "--subject", "(lane) Add a2", "--sync"]);
  assert_error(&refused, exit_code, (4, "detached_head"));
  let (exit_code, refused) = run(&["squash", &landed, &a]);
  assert_error(&refused, exit_code, (2, "not_ahead_of_baseline"));
  assert_eq!(slot_git(&path, &["rev-parse", "HEAD"]), c, "nothing changed");

  let (exit_code, squashed) = run(&["squash", &a, &b, "--subject", "(lane) Add a and b"]);
  assert_eq!(exit_code, 0, "{squashed}");
  assert_eq!(subjects(), "(lane) Add c\n(lane) Add a and b");
  assert!(detached(), "the lease stays detached");

  let c = slot_git(&path, &["rev-parse", "HEAD"]);
  let (exit_code, dropped) = run(&["drop", &c]);
  assert_eq!(exit_code, 0, "{dropped}");
  assert_eq!(subjects(), "(lane) Add a and b");
  assert!(!Path::new(&path).join("lane-c.txt").exists());
  assert!(detached(), "the lease stays detached");
  let (exit_code, undone) = run(&["undo", dropped["undo_token"].as_str().unwrap()]);
  assert_eq!(exit_code, 0, "{undone}");
  assert_eq!(slot_git(&path, &["rev-parse", "HEAD"]), c);
  assert!(Path::new(&path).join("lane-c.txt").exists());
  assert!(detached(), "the lease stays detached");
  let (exit_code, dropped) = run(&["drop", &c]);
  assert_eq!(exit_code, 0, "{dropped}");
  assert_eq!(fixture.repo.head(), landed, "the home branch stays");

  assert_picked_and_returned(&fixture, &path, &landed, "(lane) Add a and b");
}

/// A session fixes its own commit in the lease before the pick: `brd fixup HEAD~1 --fold` commits the staged change and
/// folds it into that commit on the detached HEAD of the lease, which stays detached; the pick lands the one commit
#[test_log::test]
fn a_session_fixes_its_unlanded_commit_with_brd_fixup_in_the_detached_lease() {
  let fixture = Fixture::new();
  let path = path_of(&fixture.get(&[]));
  let landed = fixture.repo.head();
  commit_in(&path, "(lane) Add a", "lane-a.txt");
  commit_in(&path, "(lane) Add b", "lane-b.txt");
  std::fs::write(Path::new(&path).join("lane-a.txt"), "fixed\n").unwrap();
  slot_git(&path, &["add", "lane-a.txt"]);

  let (exit_code, fixed) = fixture.run_in(Path::new(&path), &["--prefix", PREFIX, "fixup", "HEAD~1", "--fold"]);
  assert_eq!((exit_code, &fixed["subject"]), (0, &json!("(lane) fixup! Add a")), "{fixed}");
  assert_eq!(slot_git(&path, &["log", "--format=%s", &format!("{landed}..HEAD")]), "(lane) Add b\n(lane) Add a");
  assert_eq!(slot_git(&path, &["rev-parse", "--abbrev-ref", "HEAD"]), "HEAD", "the lease stays detached");
  let (exit_code, refused) = fixture.run_in(Path::new(&path), &["--prefix", PREFIX, "fixup", &landed]);
  assert_error(&refused, exit_code, (2, "not_ahead_of_baseline"));

  assert_picked_and_returned(&fixture, &path, &landed, "(lane) Add b\n(lane) Add a");
  assert_eq!(std::fs::read_to_string(fixture.repo.path().join("lane-a.txt")).unwrap(), "fixed\n");
}

/// The repro of #328: the home branch of the lease is behind its upstream, which holds a fixup with its target, and the
/// session works on the upstream (`git switch --detach origin/master`). `brd fold` folds only the lease's own fixup, and
/// `reword`, `drop`, `squash` and `fixup` refuse the published commit as `not_ahead_of_baseline`, as a commit the home
/// branch has: what the upstream has is published, whatever the home branch lacks
#[test_log::test]
fn a_session_on_the_upstream_of_a_home_behind_it_rewrites_only_its_own_commits() {
  let fixture = Fixture::new();
  append_config(fixture.repo.path(), &[("branch.master.remote", "origin"), ("branch.master.merge", "refs/heads/master")]);
  let path = path_of(&fixture.get(&[]));
  slot_git(&path, &["switch", "-q", "--detach", "origin/master"]);
  let published = commit_in(&path, "feat(x): a", "x.txt");
  let published_fixup = commit_content(&path, "fixup! feat(x): a", "x.txt", "x fixed\n");
  // another session pushed them, and the fetch brought them: the home branch stays behind
  slot_git(&path, &["update-ref", "refs/remotes/origin/master", "HEAD"]);
  commit_in(&path, "(y) feat(y): b", "y.txt");
  commit_content(&path, "(y) fixup! feat(y): b", "y.txt", "y fixed\n");
  let run = |args: &[&str]| fixture.run_in(Path::new(&path), &[&["--prefix", PREFIX], args].concat());
  let folded = |output: &Value| -> Vec<String> {
    output["folded"]
      .as_array()
      .unwrap_or_else(|| panic!("no folded: {output}"))
      .iter()
      .map(|group| group["subject"].as_str().unwrap().to_string())
      .collect()
  };

  let (exit_code, planned) = run(&["fold", "--dry-run"]);
  assert_eq!((exit_code, folded(&planned)), (0, vec!["(y) feat(y): b".to_string()]), "{planned}");
  for args in [
    &["reword", published.as_str(), "--subject", "feat(x): b"][..],
    &["drop", &published],
    &["squash", &published, &published_fixup],
  ] {
    let (exit_code, refused) = run(args);
    assert_error(&refused, exit_code, (2, "not_ahead_of_baseline"));
  }

  let (exit_code, output) = run(&["fold"]);
  assert_eq!((exit_code, folded(&output)), (0, vec!["(y) feat(y): b".to_string()]), "{output}");
  assert_eq!(slot_git(&path, &["log", "--format=%s", "origin/master..HEAD"]), "(y) feat(y): b");
  assert_eq!(slot_git(&path, &["rev-parse", "HEAD~1"]), published_fixup, "the published commits stay");

  std::fs::write(Path::new(&path).join("x.txt"), "x again\n").unwrap();
  slot_git(&path, &["add", "x.txt"]);
  let (exit_code, refused) = run(&["fixup", &published]);
  assert_error(&refused, exit_code, (2, "not_ahead_of_baseline"));
  let (exit_code, returned) = fixture.run(&["lease", "return", "--workspace", &path, "--confirm-preserved"]);
  assert_eq!(exit_code, 0, "{returned}");
}

/// `brd lease pick` in the slot at `path` lands `subjects` (newest first) on the home branch, which was at `landed`,
/// then the lease goes back with nothing given up
fn assert_picked_and_returned(fixture: &Fixture, path: &str, landed: &str, subjects: &str) {
  let (exit_code, picked) = fixture.run_in(Path::new(path), &["--prefix", PREFIX, "lease", "pick"]);
  assert_eq!(exit_code, 0, "{picked}");
  assert_eq!(git(&fixture.repo, &["log", "--format=%s", &format!("{landed}..HEAD")]), subjects);
  let returned = fixture.give_back(path);
  assert_eq!(returned.get("given_up"), None, "{returned}");
}

/// A worktree that did not follow its pick still has its own commit: after a reword of the copy on the shared branch,
/// a pick finds it present by its patch, never an empty commit, and the return passes by content
#[test_log::test]
fn a_pick_without_follow_finds_the_reworded_commit_present_by_patch_id() {
  let fixture = Fixture::new();
  let path = path_of(&fixture.get(&[]));
  let own = commit_in(&path, "(lane) Add a with a subject that is far longer than the rule allows", "lane-a.txt");
  // a peer's commit first, so that the pick lands a copy
  fixture.repo.create_commit("(peer) Add p", "p.txt", "p\n");
  let (exit_code, picked) = bd_cli::fixture_test::run_in(&fixture.repo, &["pick", "--from", &path]);
  assert_eq!(exit_code, 0, "{picked}");
  let head = fixture.repo.head();
  let (exit_code, reworded) = bd_cli::fixture_test::run_in(&fixture.repo, &["reword", &head, "--subject", "(lane) Add a"]);
  assert_eq!(exit_code, 0, "{reworded}");

  let (exit_code, output) = bd_cli::fixture_test::run_in(&fixture.repo, &["pick", "--from", &path, "--dry-run"]);
  assert_eq!((exit_code, &output["state"]), (0, &json!("up_to_date")), "{output}");
  let present = &output["already_present"][0];
  assert_eq!(
    (&present["commit"], &present["by"], &present["on"]),
    (
      &json!(git_ops::revs::short_id(&own)),
      &json!("patch_id"),
      &json!(git_ops::revs::short_id(&fixture.repo.head()))
    ),
    "{output}"
  );
  let returned = fixture.give_back(&path);
  assert_eq!(returned.get("given_up"), None, "{returned}");
}

/// A fake Bazel server: `sh` blocked in `read` on a pipe (no child process), its argv naming `workspace` as Bazel's
/// does, its working directory `cwd`; `trap` keeps it alive on SIGTERM. Killed when dropped
#[cfg(unix)]
struct FakeServer {
  child: std::process::Child,
  _ready: tempfile::TempDir,
}

/// How long a test waits for a state of a fake server that a healthy run reaches at once: a limit no run reaches, which
/// turns a hang into a failure
#[cfg(unix)]
const SERVER_STATE: Duration = Duration::from_mins(2);

#[cfg(unix)]
impl FakeServer {
  fn start(workspace: &str, cwd: &Path, ignore_term: bool) -> Self {
    use std::os::unix::process::CommandExt;
    // the file says that `sh` runs the script: its argv shows from the exec on, its `trap` only once `sh` ran it, and a
    // SIGTERM before that ends a server meant to ignore it. Outside the slot, which it would make dirty
    let ready = tempfile::tempdir().unwrap();
    let ready_file = ready.path().join("ready");
    let script = if ignore_term {
      "trap '' TERM; : > \"$FAKE_SERVER_READY\"; read line"
    } else {
      ": > \"$FAKE_SERVER_READY\"; read line"
    };
    // a group of its own, as a Bazel server leads its own session
    let child = std::process::Command::new("sh")
      .process_group(0)
      .args([
        "-c",
        script,
        "bazel(fake)",
        "--output_base=/tmp/fake-output-base",
        &format!("--workspace_directory={workspace}"),
      ])
      .env("FAKE_SERVER_READY", &ready_file)
      .current_dir(cwd)
      .stdin(std::process::Stdio::piped())
      .spawn()
      .unwrap();
    let mut server = Self { child, _ready: ready };
    let deadline = std::time::Instant::now() + SERVER_STATE;
    let pid = server.pid();
    while !ready_file.exists() || !ProcessScan::scan().inside(Path::new(workspace)).iter().any(|process| process.pid == pid) {
      assert!(server.running(), "the fake server exited before it was ready");
      assert!(std::time::Instant::now() < deadline, "the fake server never showed up");
      std::thread::sleep(Duration::from_millis(20));
    }
    server
  }

  fn pid(&self) -> u32 {
    self.child.id()
  }

  /// Whether it still runs; reaps it once it exited
  fn running(&mut self) -> bool {
    self.child.try_wait().unwrap().is_none()
  }

  /// Whether it exits: a stop names a server gone once the system tells its pid gone, a moment before its parent (the
  /// test) can reap it on macOS, so `running` right after a stop may still see it
  fn exits(&mut self) -> bool {
    let deadline = std::time::Instant::now() + SERVER_STATE;
    while self.running() {
      if std::time::Instant::now() >= deadline {
        return false;
      }
      std::thread::sleep(Duration::from_millis(10));
    }
    true
  }
}

#[cfg(unix)]
impl Drop for FakeServer {
  fn drop(&mut self) {
    let _ = self.child.kill();
    let _ = self.child.wait();
  }
}

/// The return asks the Bazel servers of the slot (its root and `community/`) to exit with SIGTERM, waits for them and
/// names them; their output bases stay
#[cfg(unix)]
#[test_log::test]
fn a_return_stops_the_bazel_servers_of_the_slot() {
  let fixture = Fixture::new();
  let path = path_of(&fixture.get(&[]));
  let mut root = FakeServer::start(&path, Path::new(&path), false);
  let mut community = FakeServer::start(&format!("{path}/community"), Path::new(&path), false);
  let returned = fixture.give_back(&path);
  let mut stopped: Vec<(u64, String, String)> = returned["stopped_servers"]
    .as_array()
    .unwrap_or_else(|| panic!("{returned}"))
    .iter()
    .map(|server| {
      (
        server["pid"].as_u64().unwrap(),
        server["workspace"].as_str().unwrap().to_string(),
        server["output_base"].as_str().unwrap().to_string(),
      )
    })
    .collect();
  stopped.sort();
  let mut expected = vec![
    (u64::from(root.pid()), path.clone(), "/tmp/fake-output-base".to_string()),
    (u64::from(community.pid()), format!("{path}/community"), "/tmp/fake-output-base".to_string()),
  ];
  expected.sort();
  assert_eq!(stopped, expected);
  assert!(root.exits() && community.exits());
  assert_eq!(states(&fixture.status())[0].1, "free");
}

/// Another process in the slot refuses before any server is signalled, and the refusal names each process with its
/// argv and kind; a server that ignores SIGTERM keeps the slot busy
#[cfg(unix)]
#[test_log::test]
fn a_return_signals_no_other_process_and_a_server_that_does_not_exit_keeps_the_slot_busy() {
  let fixture = Fixture::new();
  let path = path_of(&fixture.get(&[]));
  let mut server = FakeServer::start(&path, Path::new(&path), false);
  let other = busy_of_another_session(&path);
  let (exit_code, output) = fixture.run_in(Path::new(&path), &["lease", "return"]);
  let other_pid = other.id();
  drop(other);
  assert_error(&output, exit_code, (4, "slot_busy"));
  let mut expected = vec![(u64::from(other_pid), "other".to_string()), (u64::from(server.pid()), "bazel_server".to_string())];
  expected.sort();
  assert_eq!(busy_kinds(&output), expected);
  let message = output["error"]["message"].as_str().unwrap();
  assert!(
    message.contains(&format!("sleep ({other_pid}: sleep 30)")) && message.contains("stops the servers of the slot itself") && message.contains("ask the user, never kill it"),
    "{output}"
  );
  assert!(server.running(), "a refusal signals no server");
  drop(server);

  let mut stubborn = FakeServer::start(&path, Path::new(&path), true);
  let output = refused_with_a_short_server_stop(&fixture, &path);
  assert_eq!(output["error"]["processes"][0]["pid"], json!(stubborn.pid()), "{output}");
  assert!(output["error"]["message"].as_str().unwrap().contains("did not exit on SIGTERM"), "{output}");
  assert!(stubborn.running());
  assert_eq!(states(&fixture.status())[0].1, "ready");
}

/// The `[slot]` table of the fake tool (`FakeTool`), in `.branchdeck.toml` of the main worktree of the fixture
#[cfg(unix)]
pub(crate) const SLOT_TABLE: &str = "[slot]\nservers = [{ program = \"fake-guardian\" }, { program = \"fake-router\" }]\nignore = [{ program = \"fake-host\" }]\n";

/// The programs of a fake tool whose daemons work in a slot, as a language tool runs a guardian with a router below it
/// and a host of the user: links to `sh` outside the slot whose names are the file names of their `argv[0]`. Not to
/// `sleep`: the one of uutils (Ubuntu 26.04) refuses to run by another name. The router and the host wait at `HOLD`, a
/// pipe that nobody writes to, until a signal ends them or the tool drops. Each daemon runs in a session of its own
/// without a terminal, as a detached daemon does
#[cfg(unix)]
pub(crate) struct FakeTool {
  dir: tempfile::TempDir,
}

#[cfg(unix)]
impl FakeTool {
  pub(crate) fn new() -> Self {
    let dir = tempfile::tempdir().unwrap();
    for name in ["fake-guardian", "fake-router", "fake-host"] {
      std::os::unix::fs::symlink("/bin/sh", dir.path().join(name)).unwrap();
    }
    let tool = Self { dir };
    assert!(std::process::Command::new("mkfifo").arg(tool.hold()).status().unwrap().success());
    tool
  }

  fn hold(&self) -> PathBuf {
    self.dir.path().join("hold")
  }

  fn program(&self, name: &str) -> PathBuf {
    self.dir.path().join(name)
  }

  /// A guardian in `slot` that runs `script` with `$ROUTER`, `$WAIT`, `$READY` and `$RESTARTED` set; the script writes `$READY`
  /// once its traps are set. Waits for that file and for each child of the guardian to run its program
  pub(crate) fn guardian(&self, slot: &str, script: &str) -> (Killed, u64) {
    static GUARDIANS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let ready = self.dir.path().join(format!("ready-{}", GUARDIANS.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    let guardian = test_utils::session::spawn_in_session(
      std::process::Command::new(self.program("fake-guardian"))
        .args(["-c", script])
        .env("ROUTER", self.program("fake-router"))
        .env("WAIT", WAIT)
        .env("HOLD", self.hold())
        .env("READY", &ready)
        .env("RESTARTED", self.dir.path().join("restarted"))
        .current_dir(slot),
    );
    let started = sync_utils::process_scan::process_started(guardian.id()).unwrap();
    let deadline = std::time::Instant::now() + SERVER_STATE;
    while !ready.exists() {
      assert!(std::time::Instant::now() < deadline, "the fake guardian never got ready");
      std::thread::sleep(Duration::from_millis(5));
    }
    // a forked child runs the guardian's argv until its exec, and a scan meanwhile would see a second guardian
    let guardian_program = self.program("fake-guardian").to_string_lossy().into_owned();
    for child in sync_utils::process_scan::descendants(guardian.id(), started).unwrap() {
      while ProcessScan::scan()
        .processes()
        .iter()
        .any(|process| process.pid == child.pid && process.argv.first().is_none_or(|program| *program == guardian_program))
      {
        assert!(std::time::Instant::now() < deadline, "a child of the fake guardian never ran its program");
        std::thread::sleep(Duration::from_millis(5));
      }
    }
    (guardian, started)
  }

  /// A host of the user in `slot`, which `[slot] ignore` declares
  pub(crate) fn host(&self, slot: &str) -> Killed {
    test_utils::session::spawn_in_session(
      std::process::Command::new(self.program("fake-host"))
        .args(["-c", WAIT])
        .env("HOLD", self.hold())
        .current_dir(slot),
    )
  }
}

/// A router that a test started again and did not end goes with the tool: the open for a write frees each wait
#[cfg(unix)]
impl Drop for FakeTool {
  fn drop(&mut self) {
    let _ = std::fs::OpenOptions::new().read(true).write(true).open(self.hold());
  }
}

/// The script of the router and the host, with `$HOLD` set
#[cfg(unix)]
const WAIT: &str = ": < \"$HOLD\"";

/// A guardian that ends its router on SIGTERM, as a guardian ends the group of its child; the router ignores SIGTERM,
/// so only the end of the guardian ends it
#[cfg(unix)]
pub(crate) const GUARDIAN_WITH_ROUTER: &str = "trap '' TERM; \"$ROUTER\" -c \"$WAIT\" & child=$!; trap 'kill -HUP $child; exit 0' TERM; : > \"$READY\"; wait";

/// A fixture whose main worktree declares the fake tool in `[slot]`
#[cfg(unix)]
fn declaring_fixture() -> Fixture {
  let fixture = Fixture::new();
  std::fs::write(fixture.repo.path().join(".branchdeck.toml"), SLOT_TABLE).unwrap();
  fixture
}

/// The `pid` and `rule` of each server of `stopped_servers`, by pid
#[cfg(unix)]
fn stopped_rules(returned: &Value) -> Vec<(u64, Option<String>)> {
  let mut servers: Vec<(u64, Option<String>)> = returned["stopped_servers"]
    .as_array()
    .unwrap_or_else(|| panic!("{returned}"))
    .iter()
    .map(|server| (server["pid"].as_u64().unwrap(), server["rule"].as_str().map(str::to_string)))
    .collect();
  servers.sort();
  servers
}

/// The return asks the server that `[slot] servers` of the main worktree declares to exit with SIGTERM, only the guardian
/// and not the router below it, which ends with the guardian; it waits for both and names them with their rule. A host
/// that `[slot] ignore` declares keeps no slot busy and gets no signal
#[cfg(unix)]
#[test_log::test]
fn a_return_stops_the_declared_servers_of_the_slot_and_leaves_an_ignored_daemon() {
  let fixture = declaring_fixture();
  let path = path_of(&fixture.get(&[]));
  let tool = FakeTool::new();
  let (mut guardian, started) = tool.guardian(&path, GUARDIAN_WITH_ROUTER);
  let router = sync_utils::process_scan::descendants(guardian.id(), started).unwrap()[0];
  let mut host = tool.host(&path);
  let (_, status) = fixture.run(&["lease", "status", "--processes"]);
  let mut listed: Vec<(u64, String, String)> = status["slots"][0]["processes"]
    .as_array()
    .unwrap_or_else(|| panic!("{status}"))
    .iter()
    .map(|process| {
      (
        process["pid"].as_u64().unwrap(),
        process["kind"].as_str().unwrap().to_string(),
        process["rule"].as_str().unwrap().to_string(),
      )
    })
    .collect();
  listed.sort();
  let mut expected = vec![
    (u64::from(guardian.id()), "slot_server".to_string(), "fake-guardian".to_string()),
    (u64::from(router.pid), "slot_server".to_string(), "fake-router".to_string()),
    (u64::from(host.id()), "ignored".to_string(), "fake-host".to_string()),
  ];
  expected.sort();
  assert_eq!(listed, expected);
  let returned = fixture.give_back(&path);
  let mut expected = vec![
    (u64::from(guardian.id()), Some("fake-guardian".to_string())),
    (u64::from(router.pid), Some("fake-router".to_string())),
  ];
  expected.sort();
  assert_eq!(stopped_rules(&returned), expected);
  assert_eq!(guardian.wait().unwrap().code(), Some(0), "the guardian ended on its SIGTERM");
  assert!(host.try_wait().unwrap().is_none(), "an ignored daemon gets no signal");
  assert_eq!(states(&fixture.status())[0].1, "free");
}

/// A process below a declared server that no rule declares (a build the server runs) keeps the slot busy, and the
/// return signals nothing; the refusal names the declared servers as `slot_server`
#[cfg(unix)]
#[test_log::test]
fn the_work_of_a_declared_server_keeps_the_slot_busy_and_nothing_is_signalled() {
  let fixture = declaring_fixture();
  let path = path_of(&fixture.get(&[]));
  let tool = FakeTool::new();
  let (mut guardian, started) = tool.guardian(&path, "sleep 30 & : > \"$READY\"; wait");
  let work = sync_utils::process_scan::descendants(guardian.id(), started).unwrap()[0];
  wait_for_exec(work.pid, "sleep");
  let (exit_code, output) = fixture.run_in(Path::new(&path), &["lease", "return"]);
  assert_error(&output, exit_code, (4, "slot_busy"));
  let mut expected = vec![(u64::from(guardian.id()), "slot_server".to_string()), (u64::from(work.pid), "holder".to_string())];
  expected.sort();
  assert_eq!(busy_kinds(&output), expected);
  assert_eq!(
    output["error"]["processes"]
      .as_array()
      .unwrap()
      .iter()
      .find(|process| process["kind"] == "slot_server")
      .unwrap()["rule"],
    json!("fake-guardian"),
    "{output}"
  );
  assert!(guardian.try_wait().unwrap().is_none(), "a refusal signals no server");
  assert_eq!(states(&fixture.status())[0].1, "ready");
}

/// A declared server that ignores SIGTERM keeps the slot busy as `slot_server`, and one that a supervisor starts again
/// as the old one ends is found by the scan after the stop: the return refuses rather than frees a slot it works in
#[cfg(unix)]
#[test_log::test]
fn a_declared_server_that_does_not_exit_or_comes_back_keeps_the_slot_busy() {
  let fixture = declaring_fixture();
  let path = path_of(&fixture.get(&[]));
  let tool = FakeTool::new();
  let (stubborn, started) = tool.guardian(&path, "trap '' TERM; \"$ROUTER\" -c \"$WAIT\" & : > \"$READY\"; wait");
  let router = sync_utils::process_scan::descendants(stubborn.id(), started).unwrap()[0];
  let output = refused_with_a_short_server_stop(&fixture, &path);
  let mut expected = vec![(u64::from(stubborn.id()), "slot_server".to_string()), (u64::from(router.pid), "slot_server".to_string())];
  expected.sort();
  assert_eq!(busy_kinds(&output), expected);
  assert!(output["error"]["message"].as_str().unwrap().contains("did not exit on SIGTERM"), "{output}");
  sync_utils::process_scan::kill(router.pid, router.started);
  drop(stubborn);

  // the old router ends with its guardian, and a new one starts in the slot, which outlives them
  let script = "trap '' TERM; \"$ROUTER\" -c \"$WAIT\" & child=$!; trap '\"$ROUTER\" -c \"$WAIT\" </dev/null >/dev/null 2>&1 & echo $! > \"$RESTARTED\"; kill -HUP $child; exit 0' TERM; : > \"$READY\"; wait";
  let (_guardian, _) = tool.guardian(&path, script);
  let (exit_code, output) = fixture.run_in(Path::new(&path), &["lease", "return"]);
  let again: u32 = std::fs::read_to_string(tool.dir.path().join("restarted")).unwrap().trim().parse().unwrap();
  if let Some(again_started) = sync_utils::process_scan::process_started(again) {
    sync_utils::process_scan::kill(again, again_started);
  }
  assert_error(&output, exit_code, (4, "slot_busy"));
  assert_eq!(busy_kinds(&output), vec![(u64::from(again), "slot_server".to_string())]);
  assert_eq!(states(&fixture.status())[0].1, "ready");
}

/// A get stops the Bazel server of a free slot, also one whose working directory is elsewhere (its argv names the
/// slot), and leases the slot; a server that does not exit skips the slot as busy
#[cfg(unix)]
#[test_log::test]
fn a_get_stops_the_bazel_server_of_a_free_slot_and_leases_it() {
  let fixture = Fixture::new();
  let first = path_of(&fixture.get(&[]));
  fixture.give_back(&first);
  let mut server = FakeServer::start(&first, fixture.home.path(), false);
  let second = fixture.get(&[]);
  assert_eq!((path_of(&second), &second["reused"]), (first.clone(), &json!(true)), "{second}");
  assert_eq!(
    (&second["stopped_servers"][0]["pid"], &second["stopped_servers"][0]["workspace"]),
    (&json!(server.pid()), &json!(first)),
    "{second}"
  );
  assert!(server.exits());
  fixture.give_back(&first);

  let stubborn = FakeServer::start(&first, fixture.home.path(), true);
  let mut environment = fixture.environment(fixture.repo.path());
  environment.server_stop_timeout = Duration::from_millis(500);
  let (exit_code, third) = run_json(&environment, &["lease", "get"]);
  assert_eq!(exit_code, 0, "{third}");
  assert_ne!(path_of(&third), first);
  assert_eq!(
    (
      &third["skipped"][0]["reason"],
      &third["skipped"][0]["processes"][0]["pid"],
      &third["skipped"][0]["processes"][0]["kind"]
    ),
    (&json!("busy"), &json!(stubborn.pid()), &json!("bazel_server")),
    "{third}"
  );
  assert_eq!(states(&fixture.status())[0], (first, "free".to_string()));
}

/// A get stops a server that `[slot] servers` declares in a free slot as it stops a Bazel server, and leases the slot;
/// a daemon that `[slot] ignore` declares keeps no free slot busy
#[cfg(unix)]
#[test_log::test]
fn a_get_stops_the_declared_server_of_a_free_slot_and_leases_it() {
  let fixture = declaring_fixture();
  let first = path_of(&fixture.get(&[]));
  fixture.give_back(&first);
  let tool = FakeTool::new();
  let (mut guardian, _) = tool.guardian(&first, GUARDIAN_WITH_ROUTER);
  let mut host = tool.host(&first);
  let second = fixture.get(&[]);
  assert_eq!((path_of(&second), &second["reused"]), (first, &json!(true)), "{second}");
  assert!(stopped_rules(&second).contains(&(u64::from(guardian.id()), Some("fake-guardian".to_string()))), "{second}");
  assert_eq!(guardian.wait().unwrap().code(), Some(0), "the guardian ended on its SIGTERM");
  assert!(host.try_wait().unwrap().is_none(), "an ignored daemon gets no signal");
}

/// A process in the slot that runs in the process group of bd (the `jq` of `brd lease return | jq`, the `caffeinate` of
/// the agent) is of the session that returns the slot: it keeps no slot busy
#[cfg(unix)]
#[test_log::test]
fn a_process_of_the_group_of_bd_does_not_keep_the_slot_busy() {
  let fixture = Fixture::new();
  let path = path_of(&fixture.get(&[]));
  let mut pipeline = std::process::Command::new("sleep").arg("30").current_dir(&path).spawn().unwrap();
  let (exit_code, output) = fixture.run_in(Path::new(&path), &["lease", "return"]);
  let _ = pipeline.kill();
  let _ = pipeline.wait();
  assert_eq!(exit_code, 0, "{output}");
  assert_eq!(states(&fixture.status())[0].1, "free");
}

/// A fake `git maintenance run --auto --detach` in `cwd`: `sh` named `git` in its argv, blocked in `read` on a pipe (no
/// child process); it ends when its stdin closes
#[cfg(unix)]
fn fake_maintenance(cwd: &str) -> std::process::Child {
  use std::os::unix::process::CommandExt;
  let child = std::process::Command::new("sh")
    .arg0("git")
    .process_group(0)
    .args(["-c", "read line", "maintenance", "run", "--auto", "--detach"])
    .current_dir(cwd)
    .stdin(std::process::Stdio::piped())
    .spawn()
    .unwrap();
  let deadline = std::time::Instant::now() + Duration::from_mins(1);
  while !ProcessScan::scan().git_maintenance().contains(&child.id()) {
    assert!(std::time::Instant::now() < deadline, "the fake maintenance never showed up");
    std::thread::sleep(Duration::from_millis(20));
  }
  child
}

/// git's background maintenance in the slot (a repack after a commit, minutes in a large repository) keeps it busy for
/// neither a return, which names it, nor a get
#[cfg(unix)]
#[test_log::test]
fn git_maintenance_keeps_no_slot_busy_and_is_named() {
  let fixture = Fixture::new();
  let path = path_of(&fixture.get(&[]));
  let mut stuck = fake_maintenance(&path);
  let returned = fixture.give_back(&path);
  let _ = stuck.kill();
  let _ = stuck.wait();
  assert_eq!(returned["maintenance"], json!([stuck.id()]), "{returned}");

  // a free slot with maintenance in it is reused, not skipped
  let mut running = fake_maintenance(&path);
  let got = fixture.get(&[]);
  let _ = running.kill();
  let _ = running.wait();
  assert_eq!((path_of(&got), &got["reused"], got.get("skipped")), (path, &json!(true), None), "{got}");
}

/// With `maintenance.auto` false (as every fixture sets it) a commit in a slot starts no maintenance; with
/// `branchdeck.leaseMaintenance` the return starts it once the slot is free, in the common dir, and without it none
#[cfg(unix)]
#[test_log::test]
fn a_return_starts_the_maintenance_that_branchdeck_lease_maintenance_asks_for() {
  let fixture = Fixture::new();
  let trace = fixture.home.path().join("trace2.json");
  let _env = test_utils::env_vars::EnvVars::set(&[("GIT_TRACE2_EVENT", &trace)]);
  let started = |gits: &[Vec<String>]| gits_of(gits, "maintenance").len();
  let path = path_of(&fixture.get(&[]));
  started_gits(&trace);
  let returned = fixture.give_back(&path);
  assert_eq!((started(&started_gits(&trace)), returned.get("maintenance_started")), (0, None), "{returned}");

  git(&fixture.repo, &["config", "branchdeck.leaseMaintenance", "true"]);
  let path = path_of(&fixture.get(&[]));
  commit_in(&path, "Add c", "c.txt");
  slot_git(&path, &["branch", "keep-c"]);
  assert_eq!(started(&started_gits(&trace)), 0, "a commit starts no maintenance");
  let returned = fixture.give_back(&path);
  let gits = started_gits(&trace);
  assert_eq!(returned["maintenance_started"], json!(true), "{returned}");
  let maintenance = gits_of(&gits, "maintenance");
  assert!(
    maintenance
      .iter()
      .any(|argv| argv.ends_with(&["run".to_string(), "--auto".to_string(), "--detach".to_string()])),
    "{gits:?}"
  );
}

/// A run that was killed leaves the lock of git's maintenance, and every later run finds it and does nothing. A lock
/// older than a day stays while a maintenance runs, and the return says so instead of a start; a younger one is the
/// lock of a run that goes on
#[cfg(unix)]
#[test_log::test]
fn a_return_names_an_old_maintenance_lock_and_starts_none_while_a_maintenance_may_own_it() {
  let fixture = Fixture::new();
  git(&fixture.repo, &["config", "branchdeck.leaseMaintenance", "true"]);
  let lock = fixture.repo.path().join(".git").join("objects").join("maintenance.lock");
  std::fs::File::create(&lock).unwrap();
  let returned = fixture.give_back(&path_of(&fixture.get(&[])));
  assert_eq!((returned.get("maintenance_started"), returned.get("maintenance_lock")), (None, None), "{returned}");

  let two_days_ago = std::time::SystemTime::now() - Duration::from_hours(48);
  std::fs::File::options().write(true).open(&lock).unwrap().set_modified(two_days_ago).unwrap();
  let path = path_of(&fixture.get(&[]));
  let mut running = fake_maintenance(&path);
  let returned = fixture.give_back(&path);
  let _ = running.kill();
  let _ = running.wait();
  assert_eq!(
    (returned.get("maintenance_started"), &returned["maintenance_lock"]["state"]),
    (None, &json!("kept")),
    "{returned}"
  );
  assert!(returned["maintenance_lock"]["age_s"].as_u64().unwrap() >= 48 * 3600, "{returned}");
  assert!(returned["maintenance_lock"]["path"].as_str().unwrap().ends_with("maintenance.lock"), "{returned}");
  assert!(lock.exists());
}

/// A get refuses below the free space that `--min-free` or `branchdeck.leaseMinFree` asks, naming both and the free
/// slots, with nothing leased; a minimum past the size of the volume deletes no build output and no free slot for it,
/// as nothing could reach it, and the message says so; `--min-free 0` checks nothing; a size that does not parse is an
/// invalid argument
#[cfg(unix)]
#[test_log::test]
fn a_get_below_the_minimum_free_space_refuses_and_names_it() {
  let fixture = Fixture::new();
  let first = path_of(&fixture.get(&[]));
  fixture.give_back(&first);
  let (exit_code, output) = fixture.run(&["lease", "get", "--min-free", "1P"]);
  assert_error(&output, exit_code, (4, "low_disk_space"));
  let message = output["error"]["message"].as_str().unwrap();
  assert!(
    message.contains("1048576.0 GiB")
      && message.contains("1 free slot(s)")
      && message.contains("in all, less than the minimum, so the get deleted no build output and no free slot for it")
      && message.contains("never pass `--min-free 0` on your own"),
    "{output}"
  );
  assert_eq!(states(&fixture.status()), [(first, "free".to_string())]);

  git(&fixture.repo, &["config", "branchdeck.leaseMinFree", "1P"]);
  let (exit_code, output) = fixture.run(&["lease", "get"]);
  assert_error(&output, exit_code, (4, "low_disk_space"));
  let got = fixture.get(&["--min-free", "0"]);
  assert!(got["free_bytes"].as_u64().unwrap() > 0, "{got}");
  fixture.give_back(&path_of(&got));

  git(&fixture.repo, &["config", "branchdeck.leaseMinFree", "lots"]);
  let (exit_code, output) = fixture.run(&["lease", "get"]);
  assert_error(&output, exit_code, (2, "invalid_arguments"));
  assert!(output["error"]["message"].as_str().unwrap().contains("branchdeck.leaseMinFree"), "{output}");
  let (exit_code, output) = fixture.run(&["lease", "get", "--min-free", "1 week"]);
  assert_error(&output, exit_code, (2, "invalid_arguments"));
}

pub(crate) const GIB: u64 = 1 << 30;
/// The size of the volume of a `ShrinkFixture`, which holds its minimum of 100 GiB
pub(crate) const VOLUME_BYTES: u64 = 1024 * GIB;
/// The bytes of the cargo unit each free slot of a `ShrinkFixture` keeps
const UNIT_BYTES: usize = 64 * 1024;

/// Three free slots of the pool, returned in order (the first longest ago), each with a cargo unit of its last build in
/// `target/`, which the committed rule `cargo target` keeps (one of the 8 newest), and a volume of the test's own
/// (`Volume`), against a minimum of 100 GiB
pub(crate) struct ShrinkFixture {
  pub(crate) fixture: Fixture,
  /// The slots, the first returned first
  pub(crate) slots: [String; 3],
}

impl ShrinkFixture {
  pub(crate) fn new() -> Self {
    let fixture = Self::with_rules();
    let slots: Vec<String> = (1..=3).map(|n| path_of(&fixture.get(&["--holder", &format!("lane-{n}")]))).collect();
    for slot in &slots {
      fixture.give_back(slot);
      Self::build(slot);
    }
    Self {
      fixture,
      slots: slots.try_into().unwrap(),
    }
  }

  /// Two free slots, returned in order, and a third with an idle lease whose commit landed on master by a pick, quiet
  /// since before the two were returned, each with its unit
  fn with_idle() -> Self {
    let fixture = Self::with_rules();
    let idle = path_of(&fixture.get(&["--holder", "gone-agent"]));
    let free: Vec<String> = (1..=2).map(|n| path_of(&fixture.get(&["--holder", &format!("lane-{n}")]))).collect();
    commit_in(&idle, "(lane) Add c", "lane-c.txt");
    fixture.repo.create_commit("(peer) Add p", "p.txt", "p\n");
    let (exit_code, picked) = bd_cli::fixture_test::run_in(&fixture.repo, &["pick", "--from", &idle]);
    assert_eq!(exit_code, 0, "{picked}");
    for slot in &free {
      fixture.give_back(slot);
      Self::build(slot);
    }
    Self::build(&idle);
    bd_cli::fixture_test::make_lease_idle(&fixture.state_file(), &slot_path(&idle));
    Self {
      fixture,
      slots: [free[0].clone(), free[1].clone(), idle],
    }
  }

  /// A pool whose source commits the rule `cargo target`, which keeps the 8 newest units younger than an hour
  fn with_rules() -> Fixture {
    let fixture = Fixture::new();
    fixture.repo.create_commit_with_files(
      "Add the clean rules",
      &[
        (".gitignore", "/target/\n"),
        (".branchdeck.toml", "[lease]\nclean = [{ cargo = \"target\", keep = 8, age = \"1h\" }]\n"),
      ],
    );
    fixture
  }

  /// The cargo unit of a build in `slot`
  fn build(slot: &str) {
    let unit = Self::unit(slot);
    std::fs::create_dir_all(unit.parent().unwrap()).unwrap();
    std::fs::write(Path::new(slot).join("target/debug/.cargo-lock"), "").unwrap();
    std::fs::write(unit, vec![b'x'; UNIT_BYTES]).unwrap();
  }

  /// The file of the cargo unit of `slot`
  pub(crate) fn unit(slot: &str) -> PathBuf {
    Path::new(slot).join("target/debug/build/git-ops/0123456789abcdef/fingerprint/dep")
  }

  /// `brd lease get` on `volume`, each step recorded in `steps`
  fn get(&self, volume: Volume, steps: &std::sync::Mutex<Vec<GetStep>>) -> anyhow::Result<lease_pool::lease::LeaseGot> {
    self.get_reporting(volume, &|step| steps.lock().unwrap().push(step))
  }

  /// `brd lease get` on `volume`, each step told to `progress`
  fn get_reporting(&self, volume: Volume, progress: &(dyn Fn(GetStep) + Sync)) -> anyhow::Result<lease_pool::lease::LeaseGot> {
    // what the shrink or the eviction moved into the trash still takes its space, as on a volume, until it is deleted
    let trash = self.fixture.repo.path().join(".git").join(STATE_DIR).join("trash");
    let space = |_: &Path| {
      let gone = |path: fn(&str) -> PathBuf, in_trash: &str| (self.slots.iter().filter(|slot| !path(slot).exists()).count() as u64).saturating_sub(files_named(&trash, in_trash));
      Some(lease_pool::free_space::VolumeSpace {
        available: (volume.base + volume.per_unit * gone(Self::unit, "dep") + volume.per_slot * gone(|slot| PathBuf::from(slot), ".branchdeck.toml")) * GIB,
        total: VOLUME_BYTES,
      })
    };
    self.get_on(&space, progress)
  }

  /// `brd lease get` on the volume `space` tells, each step told to `progress`
  fn get_on(&self, space: &lease_pool::free_space::SpaceOf<'_>, progress: &(dyn Fn(GetStep) + Sync)) -> anyhow::Result<lease_pool::lease::LeaseGot> {
    self.fixture.get_low_on(space, progress)
  }

  /// A get on `volume` that refuses as `low_disk_space`, each step recorded in `steps`
  fn refused(&self, volume: Volume, steps: &std::sync::Mutex<Vec<GetStep>>) -> Refused {
    let error = self.get(volume, steps).unwrap_err();
    let refusal = error.downcast_ref::<lease_pool::lease::LeaseRefusal>().unwrap_or_else(|| panic!("{error:#}"));
    let lease_pool::lease::LeaseRefusal::LowDiskSpace { available, freed, .. } = refusal else {
      panic!("{refusal}");
    };
    Refused {
      available: *available,
      freed: **freed,
      message: refusal.to_string(),
    }
  }

  /// The output of `got` as brd prints it, checked against `brd schema`
  fn printed(&self, got: &lease_pool::lease::LeaseGot) -> Value {
    let environment = self.fixture.environment(self.fixture.repo.path());
    let context = LeaseContext::resolve(&environment, None).unwrap();
    printed(&self.fixture, &lease_get_output(&context, got).unwrap())
  }

  /// Which of the slots still have their unit
  fn units(&self) -> Vec<bool> {
    self.slots.iter().map(|slot| Self::unit(slot).exists()).collect()
  }
}

/// 99 GiB, 111 once one slot lost its unit: past the 110 of the minimum and its margin
const ONE_SLOT_LIFTS: Volume = Volume {
  base: 99,
  per_unit: 12,
  per_slot: 0,
};

/// What a `ShrinkFixture` get that refused saw and freed
struct Refused {
  available: u64,
  freed: lease_pool::lease::FreedBy,
  message: String,
}

/// The free space a `ShrinkFixture` get sees, in GiB: `base`, `per_unit` more for each slot whose unit is gone and
/// `per_slot` more for each slot that is gone itself
#[derive(Clone, Copy)]
struct Volume {
  base: u64,
  per_unit: u64,
  per_slot: u64,
}

/// The paths of the slots a shrink cleaned, in its order
fn shrunk_paths(got: &lease_pool::lease::LeaseGot) -> Vec<String> {
  got
    .shrunk
    .as_ref()
    .map_or_else(Vec::new, |shrunk| shrunk.slots.iter().map(|slot| slot.path.clone()).collect())
}

/// Below the minimum free space, once the trim deleted nothing (the pool is within `branchdeck.leaseMaxSlots`), a get
/// deletes the build output of the free slots by their clean rules with keep 0, the one returned longest ago first,
/// measures after each and stops once the volume has the minimum and a tenth of it: the slot returned last keeps its
/// unit, and the get leases it, warm. The worktrees stay, free
#[test_log::test]
fn a_get_below_the_minimum_free_space_deletes_the_build_output_of_the_free_slots_returned_longest_ago_first() {
  let shrink = ShrinkFixture::new();
  let [first, second, third] = &shrink.slots;
  let steps = std::sync::Mutex::new(Vec::new());
  // 99 GiB, 105 after the first slot, 111 after the second: past the 110 of the minimum and its margin
  let got = shrink
    .get(
      Volume {
        base: 99,
        per_unit: 6,
        per_slot: 0,
      },
      &steps,
    )
    .unwrap();
  assert_eq!(shrunk_paths(&got), [first.clone(), second.clone()]);
  assert_eq!(shrink.units(), [false, false, true]);
  let shrunk = got.shrunk.as_ref().unwrap();
  assert!(shrunk.slots.iter().all(|slot| slot.freed_bytes() >= UNIT_BYTES as u64), "{shrunk:?}");
  assert!(got.trimmed.as_ref().is_some_and(lease_pool::trim::Trimmed::is_empty), "{:?}", got.trimmed);
  assert_eq!((&got.slot.path, got.free_bytes), (third, Some(111 * GIB)));
  assert_eq!(kinds(&steps)[..3], ["trim", "shrink", "reserve"]);
  assert_eq!(
    states(&shrink.fixture.status()),
    [
      (first.clone(), "free".to_string()),
      (second.clone(), "free".to_string()),
      (third.clone(), "ready".to_string())
    ]
  );
  // what the rules moved into the trash is deleted
  let trash = shrink.fixture.repo.path().join(".git").join(STATE_DIR).join("trash");
  assert_eq!(std::fs::read_dir(&trash).map_or(0, Iterator::count), 0);
}

/// A free slot with a process in it stays as it is (`busy`, with the process), and so does one without clean rules: the
/// shrink goes on to the next slot, here the one the get takes, and the answer names both, as brd prints it
#[cfg(unix)]
#[test_log::test]
fn a_shrink_passes_over_a_free_slot_with_a_process_in_it_and_one_without_rules() {
  let shrink = ShrinkFixture::new();
  let [first, second, third] = &shrink.slots;
  let _busy = busy_in(first);
  std::fs::remove_file(Path::new(second).join(".branchdeck.toml")).unwrap();
  let steps = std::sync::Mutex::new(Vec::new());
  let got = shrink.get(ONE_SLOT_LIFTS, &steps).unwrap();
  assert_eq!(shrunk_paths(&got), std::slice::from_ref(third));
  assert_eq!(shrink.units(), [true, true, false]);
  assert_eq!(got.slot.path, *third);
  let output = shrink.printed(&got);
  let shrunk = &output["shrunk"];
  assert_eq!(shrunk["busy"].as_array().map(Vec::len), Some(1), "{output}");
  assert_eq!(shrunk["busy"][0]["path"], json!(first), "{output}");
  assert_eq!(
    shrunk["busy"][0]["processes"][0]["command"].as_str().map(|command| command.contains("sleep")),
    Some(true),
    "{output}"
  );
  assert_eq!((&shrunk["slots"][0]["path"], &shrunk["processes_checked"]), (&json!(third), &json!(true)), "{output}");
  assert!(shrunk["freed_bytes"].as_u64().is_some_and(|freed| freed >= UNIT_BYTES as u64), "{output}");
}

/// The files below `dir` whose name `counted` admits, none when it is gone
fn files_below_matching(dir: &Path, counted: &dyn Fn(&std::ffi::OsStr) -> bool) -> u64 {
  std::fs::read_dir(dir).map_or(0, |entries| {
    entries
      .flatten()
      .map(|entry| {
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
          files_below_matching(&entry.path(), counted)
        } else {
          u64::from(counted(&entry.file_name()))
        }
      })
      .sum()
  })
}

/// The files named `name` below `dir`
pub(crate) fn files_named(dir: &Path, name: &str) -> u64 {
  files_below_matching(dir, &|file| file == name)
}

/// The files below `dir`
fn files_below(dir: &Path) -> u64 {
  files_below_matching(dir, &|_| true)
}

/// The delete of the shrink stops once the volume has the minimum and its margin, inside the build output of a slot of
/// many files (a slot of idea-1 is 1.4 million, minutes to delete): the rest waits in the trash for the next get below
/// the minimum (`left-…`), no other slot is cleaned, and the get leases at once
#[test_log::test]
fn a_shrink_stops_inside_the_delete_of_a_slot_once_the_volume_has_the_target() {
  let shrink = ShrinkFixture::new();
  let [first, second, third] = &shrink.slots;
  // the unit of the first slot, 1,000 files more
  let unit_dir = ShrinkFixture::unit(first).parent().unwrap().to_path_buf();
  for file in 0..1000 {
    std::fs::write(unit_dir.join(format!("f{file}")), "x").unwrap();
  }
  let output = files_below(&unit_dir);
  let trash = shrink.fixture.repo.path().join(".git").join(STATE_DIR).join("trash");
  // 99 GiB, and 1 GiB more for each 30 files of it deleted: the 110 of the minimum and its margin once 330 are gone
  let space = |_: &Path| {
    let deleted = output - files_below(&unit_dir) - files_below(&trash);
    Some(lease_pool::free_space::VolumeSpace {
      available: 99 * GIB + deleted * GIB / 30,
      total: VOLUME_BYTES,
    })
  };
  let got = shrink.get_on(&space, &|_| {}).unwrap();
  assert_eq!(shrunk_paths(&got), std::slice::from_ref(first));
  assert_eq!(shrink.units(), [false, true, true]);
  assert_eq!(got.slot.path, *third);
  assert!(got.free_bytes.is_some_and(|free| (110 * GIB..117 * GIB).contains(&free)), "{:?}", got.free_bytes);
  // asked once every 256 entries: stopped at the first ask past the 330 files, the rest left to a sweep
  let left: Vec<String> = std::fs::read_dir(&trash)
    .unwrap()
    .flatten()
    .map(|entry| entry.file_name().to_string_lossy().into_owned())
    .collect();
  assert!(left.len() == 1 && left[0].starts_with("left-"), "{left:?}");
  let kept = files_below(&trash);
  assert!((output - 512..=output - 330).contains(&kept), "{kept} of {output}");
  assert!(ShrinkFixture::unit(second).exists());
}

/// Below the minimum a get returns an idle lease whose work landed before the trim, as of when it went quiet: its slot
/// comes before the free slots returned after that time, so the shrink cleans it first, and the get leases the free
/// slot returned last, warm. Without that time the reclaimed slot would be the next slot of the pool: the shrink would
/// clean a free slot, and the get would lease the stale one
#[test_log::test]
fn a_get_below_the_minimum_reclaims_an_idle_lease_and_shrinks_its_slot_before_the_hot_one() {
  let shrink = ShrinkFixture::with_idle();
  let [_, last, idle] = &shrink.slots;
  let state = || -> Value { serde_json::from_slice(&std::fs::read(shrink.fixture.state_file()).unwrap()).unwrap() };
  let entry = |state: &Value| state["slots"].as_array().unwrap().iter().find(|slot| slot["path"] == json!(idle)).cloned().unwrap();
  let quiet_at = entry(&state())["lease"]["leased_at"].clone();
  let steps = std::sync::Mutex::new(Vec::new());
  let got = shrink.get(ONE_SLOT_LIFTS, &steps).unwrap();
  assert_eq!(kinds(&steps)[..4], ["reclaim", "trim", "shrink", "reserve"]);
  assert_eq!(got.reclaimed.iter().map(|reclaimed| reclaimed.path.clone()).collect::<Vec<_>>(), std::slice::from_ref(idle));
  assert_eq!(shrunk_paths(&got), std::slice::from_ref(idle));
  assert_eq!(shrink.units(), [true, true, false]);
  assert_eq!(got.slot.path, *last);
  let reclaimed = entry(&state());
  assert_eq!(
    (&reclaimed["lease"], &reclaimed["reclaimed"]["holder"]),
    (&Value::Null, &json!("gone-agent")),
    "{reclaimed}"
  );
  assert_eq!(reclaimed["returned_at"], quiet_at, "{reclaimed}");
  assert_eq!(shrink.printed(&got)["reclaimed"][0]["holder"], json!("gone-agent"));
}

/// A shrink stops at the first slot past the minimum and its margin: the others keep their build output
#[test_log::test]
fn a_shrink_that_one_slot_lifts_past_the_minimum_cleans_only_that_slot() {
  let shrink = ShrinkFixture::new();
  let steps = std::sync::Mutex::new(Vec::new());
  let got = shrink.get(ONE_SLOT_LIFTS, &steps).unwrap();
  assert_eq!(shrunk_paths(&got), std::slice::from_ref(&shrink.slots[0]));
  assert_eq!(shrink.units(), [false, true, true]);
  assert_eq!(got.slot.path, shrink.slots[2]);
}

/// When the test gives back the turn of the shrink it holds (`behind_held_turn`)
#[derive(Clone, Copy, PartialEq, Eq)]
enum Release {
  /// Once the holder deleted what it deletes, before the get answered
  BeforeAnswer,
  /// Only once the get answered: a get that waits for the turn never answers
  AfterAnswer,
}

/// A get of `shrink` on `volume` behind the turn of the shrink of the machine (`lock_pressure`), which the test holds:
/// once the get tells its wait, `holder` deletes what the shrink of the get whose turn it is would, and the turn is given
/// back as `release` says
fn behind_held_turn(shrink: &ShrinkFixture, volume: Volume, release: Release, holder: impl FnOnce()) -> lease_pool::lease::LeaseGot {
  let environment = shrink.fixture.environment(shrink.fixture.repo.path());
  let pool = lease_pool::lease::Pool::new(&shrink.fixture.repo.path().join(".git"));
  let mut held = Some(lease_pool::shrink::lock_pressure(environment.home.as_deref(), &pool, Duration::from_secs(10), &mut |_| {}, &|| false).unwrap());
  let (waiting, waits) = std::sync::mpsc::channel();
  let got = std::thread::scope(|scope| {
    let get = scope.spawn(move || {
      // dropped with the get: a get that never waits ends the test's wait with an error
      let waiting = std::sync::Mutex::new(waiting);
      shrink.get_reporting(volume, &|step| {
        if let GetStep::WaitForPressure { holder, .. } = step {
          waiting.lock().unwrap().send(holder.pid).unwrap();
        }
      })
    });
    assert_eq!(waits.recv().unwrap(), std::process::id());
    holder();
    if release == Release::BeforeAnswer {
      held = None;
    }
    get.join().unwrap().unwrap()
  });
  drop(held);
  got
}

/// The shrink and the eviction of the gets of the machine take turns (`lock_pressure`): a get below the minimum that
/// waits for the shrink of another tells the wait, measures once the volume has the minimum (in its wait, or after its
/// turn), finds the target that one left, and cleans nothing
#[test_log::test]
fn a_get_that_waited_for_the_shrink_of_another_cleans_nothing_once_the_volume_has_the_target() {
  let shrink = ShrinkFixture::new();
  let volume = Volume {
    base: 88,
    per_unit: 11,
    per_slot: 0,
  };
  let got = behind_held_turn(&shrink, volume, Release::BeforeAnswer, || {
    // what the shrink of the get that holds the turn deletes: 99 GiB after the first slot, below the minimum of 100,
    // then 110, the minimum and its margin; the get measures once it has the minimum, in its wait or after its turn
    for slot in &shrink.slots[..2] {
      std::fs::remove_file(ShrinkFixture::unit(slot)).unwrap();
    }
  });
  assert_eq!(shrunk_paths(&got), Vec::<String>::new());
  assert_eq!(shrink.units(), [false, false, true]);
  assert_eq!((&got.slot.path, got.free_bytes), (&shrink.slots[2], Some(110 * GIB)));
}

/// A get below the minimum that waits for the shrink of another stops waiting once the volume has the minimum (the
/// holder frees it slot by slot, and a slot of idea-1 takes minutes to delete): it cleans nothing and leases while the
/// other still holds the lock, which the test gives back only after the get answered
#[test_log::test]
fn a_get_that_waits_for_the_shrink_of_another_goes_on_once_the_volume_has_the_minimum_before_the_turn() {
  let shrink = ShrinkFixture::new();
  let volume = Volume {
    base: 99,
    per_unit: 6,
    per_slot: 0,
  };
  let got = behind_held_turn(&shrink, volume, Release::AfterAnswer, || {
    // the first slot the holder deletes: 105 GiB, the minimum of 100, short of the 110 of its margin
    std::fs::remove_file(ShrinkFixture::unit(&shrink.slots[0])).unwrap();
  });
  assert_eq!(shrunk_paths(&got), Vec::<String>::new());
  assert_eq!(shrink.units(), [false, true, true]);
  assert_eq!((&got.slot.path, got.free_bytes), (&shrink.slots[2], Some(105 * GIB)));
}

/// The paths of the slots the eviction of a get deleted, in its order
fn evicted_paths(got: &lease_pool::lease::LeaseGot) -> Vec<String> {
  got.evicted.as_ref().map_or_else(Vec::new, |evicted| {
    evicted.pools.iter().flat_map(|pool| &pool.removed).map(|slot| slot.path.clone()).collect()
  })
}

/// A get that the shrink leaves below the minimum deletes free slots below `branchdeck.leaseMaxSlots` (3 of 10 here),
/// the one returned longest ago first, one at a time, until the volume has the minimum, and leases the slot that is
/// left
#[test_log::test]
fn a_get_still_below_the_minimum_after_the_shrink_deletes_free_slots_below_the_limit_returned_longest_ago_first() {
  let shrink = ShrinkFixture::new();
  let [first, second, third] = &shrink.slots;
  let steps = std::sync::Mutex::new(Vec::new());
  // 53 GiB after the shrink, 83 once the first slot is gone, 113 once the second is
  let got = shrink
    .get(
      Volume {
        base: 50,
        per_unit: 1,
        per_slot: 30,
      },
      &steps,
    )
    .unwrap();
  assert_eq!(shrunk_paths(&got), shrink.slots);
  assert_eq!(evicted_paths(&got), [first.clone(), second.clone()]);
  let evicted = &got.evicted.as_ref().unwrap().pools[0];
  assert_eq!((evicted.max_slots, evicted.slots), (10, 3));
  assert!(evicted.removed.iter().all(|slot| slot.freed_bytes() > 0), "{evicted:?}");
  for slot in [first, second] {
    assert!(!Path::new(slot).parent().unwrap().exists(), "{slot}");
  }
  assert_eq!((&got.slot.path, got.free_bytes), (third, Some(113 * GIB)));
  assert_eq!(kinds(&steps)[..4], ["trim", "shrink", "evict", "reserve"]);
  assert_eq!(states(&shrink.fixture.status()), [(third.clone(), "ready".to_string())]);
  // as brd prints it: the shrink of the three slots, and the eviction as `brd lease trim` prints its slots
  let output = shrink.printed(&got);
  assert_eq!(output["shrunk"]["slots"].as_array().map(Vec::len), Some(3), "{output}");
  let removed: Vec<&Value> = output["evicted"]["pools"][0]["removed"].as_array().unwrap().iter().map(|slot| &slot["path"]).collect();
  assert_eq!(removed, [&json!(first), &json!(second)], "{output}");
}

/// The eviction stops at the minimum itself, not at the margin of the shrink: a slot is a whole worktree, and the one
/// that lifts the volume past the minimum is the last to go
#[test_log::test]
fn the_eviction_stops_at_the_minimum_without_the_margin_of_the_shrink() {
  let shrink = ShrinkFixture::new();
  let [first, second, third] = &shrink.slots;
  let steps = std::sync::Mutex::new(Vec::new());
  // 53 GiB after the shrink, 101 once the first slot is gone: past the minimum of 100, below the 110 of its margin
  let got = shrink
    .get(
      Volume {
        base: 50,
        per_unit: 1,
        per_slot: 48,
      },
      &steps,
    )
    .unwrap();
  assert_eq!(evicted_paths(&got), std::slice::from_ref(first));
  assert_eq!((&got.slot.path, got.free_bytes), (third, Some(101 * GIB)));
  assert_eq!(
    states(&shrink.fixture.status()),
    [(second.clone(), "free".to_string()), (third.clone(), "ready".to_string())]
  );
}

/// A get that the trim, the shrink and the eviction leave below the minimum refuses, with nothing leased, and names
/// what it freed: the slots whose build output it deleted, the slot of its next get last, and the slots it deleted,
/// every free slot but that one, which it would reuse rather than clone the same worktree again
#[test_log::test]
fn a_get_still_below_the_minimum_after_the_shrink_and_the_eviction_refuses_and_names_what_it_freed() {
  let shrink = ShrinkFixture::new();
  let steps = std::sync::Mutex::new(Vec::new());
  let Refused { available, freed, message } = shrink.refused(
    Volume {
      base: 50,
      per_unit: 1,
      per_slot: 0,
    },
    &steps,
  );
  assert_eq!((available, freed.trim.slots, freed.shrink.slots, freed.evict.slots), (53 * GIB, 0, 3, 2), "{message}");
  assert!(freed.shrink.bytes >= 3 * UNIT_BYTES as u64 && freed.evict.bytes > 0, "{message}");
  assert!(
    message.contains("the get cleaned the build output of 3 slot(s) of the pools of this machine")
      && message.contains("then it deleted 2 free slot(s), returned longest ago first"),
    "{message}"
  );
  assert_eq!(kinds(&steps), ["trim", "shrink", "evict"]);
  assert_eq!(states(&shrink.fixture.status()), [(shrink.slots[2].clone(), "free".to_string())]);
}

/// A leased slot with no stale unit is pruned and frees nothing: the refusal counts only the two free slots whose build
/// output went
#[test_log::test]
fn the_refusal_counts_only_the_shrunk_slots_that_freed_bytes() {
  let shrink = ShrinkFixture::new();
  let leased = path_of(&shrink.fixture.get(&["--holder", "quiet-agent"]));
  let steps = std::sync::Mutex::new(Vec::new());
  let error = shrink
    .get(
      Volume {
        base: 50,
        per_unit: 1,
        per_slot: 0,
      },
      &steps,
    )
    .unwrap_err();
  let refusal = error.downcast_ref::<lease_pool::lease::LeaseRefusal>().unwrap_or_else(|| panic!("{error:#}"));
  let lease_pool::lease::LeaseRefusal::LowDiskSpace { freed, .. } = refusal else {
    panic!("{refusal}");
  };
  let message = refusal.to_string();
  assert_eq!(freed.shrink.slots, 2, "{message}");
  assert!(message.contains("the get cleaned the build output of 2 slot(s) of the pools of this machine"), "{message}");
  assert!(ShrinkFixture::unit(&leased).exists(), "the unit of the lease stays");
}

/// The eviction keeps a free slot marked dirty, whose changes made without a lease may be their only copy, and one
/// never returned, such as a worktree `brd lease adopt` kept where it was: with the get's next slot kept too, it deletes
/// nothing here, and the get refuses
#[test_log::test]
fn the_eviction_keeps_dirty_and_never_returned_free_slots() {
  let shrink = ShrinkFixture::new();
  let mut state: Value = serde_json::from_str(&std::fs::read_to_string(shrink.fixture.state_file()).unwrap()).unwrap();
  let slots = state["slots"].as_array_mut().unwrap();
  slots[0]["dirty"] = json!(true);
  let adopted = slots[1].as_object_mut().unwrap();
  adopted.remove("returned");
  adopted.remove("returned_at");
  std::fs::write(shrink.fixture.state_file(), state.to_string()).unwrap();
  let steps = std::sync::Mutex::new(Vec::new());
  let Refused { freed, message, .. } = shrink.refused(
    Volume {
      base: 50,
      per_unit: 1,
      per_slot: 30,
    },
    &steps,
  );
  assert_eq!((freed.shrink.slots, freed.evict.slots), (3, 0), "{message}");
  assert_eq!(kinds(&steps), ["trim", "shrink", "evict"]);
  assert_eq!(states(&shrink.fixture.status()).len(), 3);
}

/// A get records the process it ran for, the nearest ancestor that is no shell, and the status tells whether it runs;
/// once it is gone, a get that adds a new slot names the lease, and the lease stays the holder's. On Windows too, where
/// the holder comes from a snapshot of the process list
#[test_log::test]
fn the_status_tells_whether_the_holder_of_a_lease_is_alive() {
  let fixture = Fixture::new();
  let first = fixture.get(&["--holder", "gone-agent"]);
  let (path, first_id) = (path_of(&first), &first["lease_id"]);
  let lease = &fixture.status()["slots"][0]["lease"];
  assert_eq!(lease["holder_alive"], json!(true), "{lease}");
  assert!(lease["holder_pid"].as_u64().unwrap() > 1, "{lease}");

  // the holder exits: a child's pid with its start time, once it has been reaped
  let (pid, started) = gone_process();
  let mut state: Value = serde_json::from_slice(&std::fs::read(fixture.state_file()).unwrap()).unwrap();
  state["slots"][0]["lease"]["holder_pid"] = json!(pid);
  state["slots"][0]["lease"]["holder_started"] = json!(started.unwrap_or(1));
  std::fs::write(fixture.state_file(), serde_json::to_vec(&state).unwrap()).unwrap();
  assert_eq!(fixture.status()["slots"][0]["lease"]["holder_alive"], json!(false));
  // got a moment ago, it is not quiet yet: the get adds a slot and names it, unchecked
  let second = fixture.get(&[]);
  assert_eq!(
    second["idle_leases"],
    json!([{ "path": path, "holder": "gone-agent", "lease_id": first_id, "idle": { "state": "idle" } }]),
    "{second}"
  );
  assert_eq!(states(&fixture.status())[0], (path, "ready".to_string()));
  assert_eq!(fixture.status()["slots"][0]["lease"]["idle"], json!({ "state": "idle" }));
}

/// A live process that a fake list names as the session of brd, with its start
fn live_process() -> (Killed, u64) {
  let child = Killed(bd_cli::fixture_test::waiting_process());
  let started = sync_utils::process_scan::process_started(child.id()).unwrap();
  (child, started)
}

/// A lease of the holder `resumed` whose holder is gone (`make_lease_idle`), its slot, and a live process for the
/// session of a fake list
fn idle_lease_and_session() -> (Fixture, String, (Killed, u64)) {
  let fixture = Fixture::new();
  let path = path_of(&fixture.get(&["--holder", "resumed"]));
  bd_cli::fixture_test::make_lease_idle(&fixture.state_file(), &slot_path(&path));
  (fixture, path, live_process())
}

/// A process of a fake list: whether it has a controlling terminal and whether it leads its session
fn info(pid: u32, parent: u32, name: &str, started: u64, (terminal, session_leader): (bool, bool)) -> ProcessInfo {
  ProcessInfo {
    pid,
    parent,
    group: 0,
    name: name.to_string(),
    cwd: None,
    argv: vec![name.to_string()],
    started: Some(started),
    terminal,
    session_leader,
  }
}

/// The ancestors of this process as `brd` in a fake list, run by `between` (each a name, whether it has a controlling
/// terminal and whether it leads its session, the parent first), below the session `session` (its pid, start and
/// terminal), which leads its own
fn ancestors_below(between: &[(&str, bool, bool)], session: (u32, u64, bool)) -> Option<Ancestors> {
  let me = std::process::id();
  // pids no other process of the list has
  let link = |index: usize| u32::try_from(index).unwrap() + me.max(session.0) + 1;
  let mut processes = vec![info(me, if between.is_empty() { session.0 } else { link(0) }, "brd", 3, (false, false))];
  for (index, (name, terminal, leader)) in between.iter().enumerate() {
    let parent = if index + 1 == between.len() { session.0 } else { link(index + 1) };
    processes.push(info(link(index), parent, name, 2, (*terminal, *leader)));
  }
  processes.push(info(session.0, 1, "claude", session.1, (session.2, true)));
  ProcessScan::Done {
    processes,
    own: std::collections::HashSet::new(),
  }
  .ancestors()
}

/// `rebind_holder` of the slot at `path` by a `brd` in `cwd` with the ancestors `ancestors`
fn rebind(fixture: &Fixture, path: &str, cwd: &Path, ancestors: &dyn Fn() -> Option<Ancestors>) -> Option<Rebound> {
  let rebinder = Rebinder {
    cwd,
    lock_timeout: Duration::from_secs(10),
    ancestors,
  };
  rebind_holder(&fixture.repo.path().join(".git"), path, &rebinder).unwrap()
}

/// The lease of the slot at `path` in `brd lease status`
fn lease_of(fixture: &Fixture, path: &str) -> Value {
  let status = fixture.status();
  let slot = status["slots"].as_array().unwrap().iter().find(|slot| slot["path"] == json!(slot_path(path))).cloned();
  slot.unwrap_or_else(|| panic!("no slot {path}: {status}"))["lease"].clone()
}

/// Change the entry of the slot at `path` in the state file
fn change_slot(fixture: &Fixture, path: &str, change: &dyn Fn(&mut Value)) {
  let mut state: Value = serde_json::from_slice(&std::fs::read(fixture.state_file()).unwrap()).unwrap();
  change(
    state["slots"]
      .as_array_mut()
      .unwrap()
      .iter_mut()
      .find(|entry| entry["path"] == json!(slot_path(path)))
      .unwrap(),
  );
  std::fs::write(fixture.state_file(), serde_json::to_vec(&state).unwrap()).unwrap();
}

/// A session that runs `brd` in the slot of a lease whose holder is gone becomes its holder: a shell that inherits the
/// terminal of the session runs `brd` and leads no session, as the command shell of an agent with a TUI in a tab of a
/// terminal. The list of the processes is read only for a gone holder
#[test]
fn a_session_in_its_slot_becomes_the_holder_of_a_lease_whose_holder_is_gone() {
  let (fixture, path, (session, started)) = idle_lease_and_session();
  let got_id = lease_of(&fixture, &path)["lease_id"].clone();
  assert_eq!(lease_of(&fixture, &path)["idle"], json!({ "state": "idle" }));
  let reads = std::cell::Cell::new(0);
  let ancestors = || {
    reads.set(reads.get() + 1);
    ancestors_below(&[("zsh", true, false)], (session.id(), started, true))
  };
  let below = Path::new(&path).join("sub");
  std::fs::create_dir_all(&below).unwrap();
  assert_eq!(
    rebind(&fixture, &path, &below, &ancestors),
    Some(Rebound {
      lease_id: got_id.as_str().unwrap().to_string(),
      holder_pid: session.id(),
      holder_started: started,
    })
  );
  let lease = lease_of(&fixture, &path);
  assert_eq!(
    (&lease["holder_pid"], &lease["holder_alive"], lease.get("idle")),
    (&json!(session.id()), &json!(true), None),
    "{lease}"
  );
  // the holder lives: one read of the state, no list of the processes and no lock
  assert_eq!(rebind(&fixture, &path, &below, &ancestors), None);
  assert_eq!(reads.get(), 1);
}

/// A shell that leads its session with a controlling terminal between the session and `brd` is a person's shell in a
/// tab of a terminal, and a chain of shells alone names no session: neither rebinds
#[test]
fn a_shell_that_owns_a_terminal_between_the_session_and_brd_rebinds_nothing() {
  let (fixture, path, (session, started)) = idle_lease_and_session();
  let slot = Path::new(&path);
  let pid = session.id();
  let below = |between: &'static [(&'static str, bool, bool)], terminal: bool| move || ancestors_below(between, (pid, started, terminal));
  assert_eq!(rebind(&fixture, &path, slot, &below(&[("bash", false, false), ("zsh", true, true)], true)), None);
  assert_eq!(rebind(&fixture, &path, slot, &below(&[("zsh", true, true)], false)), None);
  let me = std::process::id();
  let shells = || {
    ProcessScan::Done {
      processes: vec![info(me, me + 1, "brd", 3, (false, false)), info(me + 1, 1, "zsh", 2, (false, true))],
      own: std::collections::HashSet::new(),
    }
    .ancestors()
  };
  assert_eq!(rebind(&fixture, &path, slot, &shells), None, "no session");
  assert_eq!(lease_of(&fixture, &path)["holder_alive"], json!(false));
  // a shell that only inherits the terminal leads no session, and it does
  assert!(rebind(&fixture, &path, slot, &below(&[("bash", false, false), ("zsh", true, false)], true)).is_some());
}

/// A brd that `-C` points into the slot from outside, a lease that a get takes over, before the read of brd or between
/// its read and its write, a slot with the record of a takeover and a host slot rebind nothing
#[test]
fn a_brd_outside_the_slot_a_takeover_a_reclaimed_slot_and_a_host_slot_rebind_nothing() {
  let (fixture, path, (session, started)) = idle_lease_and_session();
  let ancestors = || ancestors_below(&[], (session.id(), started, false));
  let slot = Path::new(&path);
  assert_eq!(rebind(&fixture, &path, fixture.repo.path(), &ancestors), None, "a coordinator");

  let take_over = |slot: &mut Value| slot["lease"]["taking_over"] = slot["lease"].clone();
  change_slot(&fixture, &path, &take_over);
  assert_eq!(rebind(&fixture, &path, slot, &ancestors), None, "a get takes it over");
  let give_back = |slot: &mut Value| {
    slot["lease"].as_object_mut().unwrap().remove("taking_over");
  };
  change_slot(&fixture, &path, &give_back);
  // the get reserves the lease after the read of brd: the compare-and-swap finds it taken
  let racing = || {
    change_slot(&fixture, &path, &take_over);
    ancestors()
  };
  assert_eq!(rebind(&fixture, &path, slot, &racing), None, "a get between the read and the write");
  change_slot(&fixture, &path, &give_back);

  change_slot(&fixture, &path, &|slot| {
    slot["reclaimed"] = json!({ "lease_id": "old", "holder": "gone-agent", "leased_at": 1, "at": 2 });
  });
  assert_eq!(rebind(&fixture, &path, slot, &ancestors), None, "the lease of a takeover");
  change_slot(&fixture, &path, &|slot| {
    slot.as_object_mut().unwrap().remove("reclaimed");
    slot["lease"]["holder"] = json!(format!("{HOST_HOLDER_PREFIX}1"));
  });
  assert_eq!(rebind(&fixture, &path, slot, &ancestors), None, "a host slot");
  assert_eq!(lease_of(&fixture, &path)["holder_alive"], json!(false));
}

/// A get passes over a lease whose session became its holder again and takes over the other idle lease, whose work
/// landed as well
#[test]
fn a_get_passes_over_a_rebound_lease_and_takes_over_an_idle_one() {
  let fixture = Fixture::new();
  let rebound = path_of(&fixture.get(&["--holder", "resumed"]));
  let idle = fixture.get(&["--holder", "idle"]);
  for path in [&rebound, &path_of(&idle)] {
    bd_cli::fixture_test::make_lease_idle(&fixture.state_file(), &slot_path(path));
  }
  let (session, started) = live_process();
  assert!(rebind(&fixture, &rebound, Path::new(&rebound), &|| ancestors_below(&[], (session.id(), started, false))).is_some());
  let got = fixture.get(&["--holder", "next"]);
  assert_eq!(got["took_over"]["lease_id"], idle["lease_id"], "{got}");
  assert_eq!(lease_of(&fixture, &rebound)["holder"], json!("resumed"));
}

/// A write that `-C` points into the slot from outside and a command of the pool run in the slot rebind nothing: the
/// reclaim run in the slot returns its idle lease
#[test]
fn a_command_of_the_pool_and_a_write_from_outside_rebind_nothing() {
  let (fixture, path, _) = idle_lease_and_session();
  let lease_id = lease_of(&fixture, &path)["lease_id"].clone();
  let (exit_code, output) = fixture.run(&["-C", &path, "--prefix", PREFIX, "lease", "pick"]);
  assert_eq!(exit_code, 0, "{output}");
  assert_eq!(lease_of(&fixture, &path)["holder_alive"], json!(false), "a write from outside");
  let (exit_code, output) = fixture.run_in(Path::new(&path), &["lease", "reclaim", "--idle"]);
  assert_eq!(exit_code, 0, "{output}");
  assert_eq!(output["reclaimed"][0]["lease_id"], lease_id, "{output}");
}

/// A rebind whose write of the state fails is a warning: `brd workspace` answers, and the holder stays as it was
#[cfg(unix)]
#[test]
fn a_failed_rebind_fails_no_command() {
  use std::os::unix::fs::PermissionsExt;
  let fixture = Fixture::new();
  let path = path_of(&fixture.get(&["--holder", "resumed"]));
  bd_cli::fixture_test::make_lease_idle(&fixture.state_file(), &slot_path(&path));
  assert!(Ancestors::of_this_process().as_ref().and_then(rebind_session).is_some(), "the session of the test rebinds");
  let state_dir = fixture.state_file().parent().unwrap().to_path_buf();
  let set_mode = |mode: u32| std::fs::set_permissions(&state_dir, std::fs::Permissions::from_mode(mode)).unwrap();
  set_mode(0o555);
  let probe = std::fs::File::create(state_dir.join("probe"));
  let (exit_code, output) = fixture.run_in(Path::new(&path), &["workspace"]);
  set_mode(0o755);
  assert!(probe.is_err(), "the state dir takes no new file");
  assert_eq!((exit_code, output.get("holder_rebound")), (0, None), "{output}");
  assert_eq!(lease_of(&fixture, &path)["holder_alive"], json!(false));
}

/// `brd workspace` and a command that writes, run in the slot, make the session of brd the holder of a lease whose
/// holder is gone; a read and a `brd -C <slot>` from outside do not. The session is the one of this test process, as
/// the rule finds it in the list of its ancestors (`rebind_session`), on macOS and Linux always
#[test]
fn brd_workspace_and_a_write_in_the_slot_rebind_the_holder_and_a_read_does_not() {
  let fixture = Fixture::new();
  let path = path_of(&fixture.get(&["--holder", "resumed"]));
  let slot = Path::new(&path);
  let make_idle = || bd_cli::fixture_test::make_lease_idle(&fixture.state_file(), &slot_path(&path));
  make_idle();
  let (exit_code, output) = fixture.run_in(slot, &["lease", "status"]);
  assert_eq!(exit_code, 0, "{output}");
  let (exit_code, output) = fixture.run(&["-C", &path, "workspace"]);
  assert_eq!((exit_code, output.get("holder_rebound")), (0, None), "{output}");
  assert_eq!(lease_of(&fixture, &path)["holder_alive"], json!(false), "a read and a brd from outside");

  let session = Ancestors::of_this_process().as_ref().and_then(rebind_session);
  #[cfg(unix)]
  assert!(session.is_some(), "the session of the test process");
  let rebinds = session.is_some();
  let (exit_code, output) = fixture.run_in(slot, &["workspace"]);
  assert_eq!(exit_code, 0, "{output}");
  assert_eq!(output.get("holder_rebound"), rebinds.then_some(&json!(true)), "{output}");
  let listed = output["active_leases"]
    .as_array()
    .unwrap()
    .iter()
    .find(|lease| lease["path"] == json!(slot_path(&path)))
    .unwrap();
  assert_eq!((&listed["holder_alive"], listed.get("idle").is_some()), (&json!(rebinds), !rebinds), "{output}");
  if let Some((pid, _)) = session {
    assert_eq!(lease_of(&fixture, &path)["holder_pid"], json!(pid));
  }

  make_idle();
  let (exit_code, output) = fixture.run_in(slot, &["--prefix", PREFIX, "lease", "pick"]);
  assert_eq!(exit_code, 0, "{output}");
  assert_eq!(lease_of(&fixture, &path)["holder_alive"], json!(rebinds), "the write rebinds");
}

/// The `idle` of a lease in `status`, by the path of its slot
#[cfg(unix)]
fn idle_of(status: &Value, path: &str) -> Value {
  let path = slot_path(path);
  let slot = status["slots"].as_array().unwrap().iter().find(|slot| slot["path"] == json!(path));
  slot.unwrap_or_else(|| panic!("no slot {path}: {status}"))["lease"]["idle"].clone()
}

/// A lease whose holder is gone is `busy` while a process of another session works in its slot, with that process and
/// the work a check found; its Bazel server alone keeps it as it was, and `brd workspace` lists it as the status does
#[cfg(unix)]
#[test]
fn an_idle_lease_with_a_process_of_another_session_in_its_slot_is_busy() {
  let fixture = Fixture::new();
  let path = path_of(&fixture.get(&["--holder", "resumed"]));
  bd_cli::fixture_test::make_lease_idle(&fixture.state_file(), &slot_path(&path));
  std::fs::write(Path::new(&path).join("work.txt"), "work\n").unwrap();
  // the get checks the idle lease, finds the file and adds a slot
  fixture.get(&[]);
  let idle = idle_of(&fixture.status(), &path);
  assert_eq!((&idle["state"], &idle["paths"]), (&json!("idle_with_work"), &json!(["work.txt"])), "{idle}");

  let server = FakeServer::start(&slot_path(&path), Path::new(&path), false);
  assert_eq!(idle_of(&fixture.status(), &path), idle, "its Bazel server alone");
  let other = busy_of_another_session(&path);
  let busy = idle_of(&fixture.status(), &path);
  assert_eq!(
    (&busy["state"], &busy["paths"], &busy["checked_at"]),
    (&json!("busy"), &json!(["work.txt"]), &idle["checked_at"]),
    "{busy}"
  );
  let pids: Vec<&Value> = busy["processes"].as_array().unwrap().iter().map(|process| &process["pid"]).collect();
  assert_eq!(pids, [&json!(other.id())], "the process of the other session, not the server {}: {busy}", server.pid());
  assert_eq!(busy["processes"][0]["kind"], json!("other"), "{busy}");

  let (exit_code, workspace) = fixture.run(&["workspace"]);
  assert_eq!(exit_code, 0, "{workspace}");
  let listed = workspace["active_leases"]
    .as_array()
    .unwrap()
    .iter()
    .find(|lease| lease["path"] == json!(slot_path(&path)))
    .unwrap();
  assert_eq!(listed["idle"], busy, "{workspace}");
}

/// The status scans the processes once, and only when a lease has a gone holder; `--processes` always
#[test]
fn the_status_scans_the_processes_only_for_a_lease_whose_holder_is_gone() {
  let fixture = Fixture::new();
  let path = path_of(&fixture.get(&["--holder", "resumed"]));
  let git_common_dir = fixture.repo.path().join(".git");
  let scans = std::cell::Cell::new(0);
  let scan = || {
    scans.set(scans.get() + 1);
    ProcessScan::Unavailable
  };
  let count = |mode: StatusScan| {
    let before = scans.get();
    lease_status_with(&git_common_dir, mode, &scan).unwrap();
    scans.get() - before
  };
  assert_eq!((count(StatusScan::Idle), count(StatusScan::All)), (0, 1), "a live holder");
  bd_cli::fixture_test::make_lease_idle(&fixture.state_file(), &slot_path(&path));
  assert_eq!((count(StatusScan::Idle), count(StatusScan::All), count(StatusScan::None)), (1, 1, 0), "a gone holder");
}

/// Concurrent gets reserve their slots under the pool lock: never one slot twice, whether reused or new. The two new
/// slots are registered one after the other: a `worktree add` beside another read its half written admin directory
/// ("failed to read .git/worktrees/<name>/commondir"), and a get's `worktree prune` deleted it
#[test_log::test]
fn two_leases_never_get_the_same_slot() {
  let fixture = Fixture::new();
  let free: Vec<String> = (0..2).map(|_| path_of(&fixture.get(&[]))).collect();
  for path in &free {
    fixture.give_back(path);
  }
  let paths: Vec<String> = std::thread::scope(|scope| {
    let gets: Vec<_> = (0..4).map(|_| scope.spawn(|| fixture.run(&["lease", "get"]))).collect();
    gets
      .into_iter()
      .map(|get| {
        let (exit_code, output) = get.join().unwrap();
        assert_eq!(exit_code, 0, "{output}");
        path_of(&output)
      })
      .collect()
  });
  let unique: std::collections::BTreeSet<&String> = paths.iter().collect();
  assert_eq!(unique.len(), 4, "{paths:?}");
  assert!(free.iter().all(|path| paths.contains(path)), "{paths:?} reuse {free:?}");
  assert_eq!(states(&fixture.status()).iter().filter(|(_, state)| state == "ready").count(), 4);
}

/// The environment variable that makes `a_get_held_at_its_registration_in_a_child` run: `<repository>|<home of the
/// pool>|<global git config>|<the held git>`
#[cfg(unix)]
const HELD_GET_ENV: &str = "BD_HELD_GET_CHILD";

/// The child of `no_worktree_command_of_the_pool_runs_beside_the_registration_of_a_new_slot`: a `brd lease get` of
/// another process, held at the `worktree add` of its new slot by the git `held_environment` wrote; does nothing in a
/// normal run
#[cfg(unix)]
#[test_log::test]
fn a_get_held_at_its_registration_in_a_child() {
  let Ok(spec) = std::env::var(HELD_GET_ENV) else { return };
  let [repo, home, global_config, git] = spec.split('|').collect::<Vec<_>>().try_into().unwrap();
  let mut environment = pool_environment(Path::new(repo), Path::new(home), Path::new(global_config));
  environment.git = Some(git.to_string());
  let (exit_code, output) = run_json(&environment, &["lease", "get"]);
  assert_eq!(exit_code, 0, "{output}");
}

/// The `worktree add` that registers a new slot holds the lock of the pool's `worktree` commands (`worktrees.lock`), so
/// no other `worktree` command of the pool reads its admin directory half written: the move of an adopt beside it in
/// another process waits, and one that can't wait is refused, naming the lock (in one process the adopt would wait in
/// the line of the process instead). The pool lock stays free: that get reserved its slot. Another get that adds a
/// slot waits for the clones lock before any `worktree` command (`clones_lock_test.rs`)
#[cfg(unix)]
#[test_log::test]
fn no_worktree_command_of_the_pool_runs_beside_the_registration_of_a_new_slot() {
  let fixture = Fixture::new();
  let dir = tempfile::tempdir().unwrap();
  let (lane, old, held) = lane_beside_a_held(&fixture, dir.path(), "*\" worktree add \"*");
  let spec = [
    fixture.repo.path(),
    fixture.home.path(),
    fixture.global_config.path(),
    Path::new(held.git.as_deref().unwrap()),
  ]
  .map(|path| path.to_str().unwrap())
  .join("|");
  let child = std::process::Command::new(std::env::current_exe().unwrap())
    .args(["--exact", "lease_test::a_get_held_at_its_registration_in_a_child", "--nocapture"])
    .env(HELD_GET_ENV, spec)
    .spawn()
    .unwrap();
  let mut child = Killed(child);
  while !dir.path().join("held").exists() {
    assert!(child.0.try_wait().unwrap().is_none(), "the get ended before its registration");
    std::thread::sleep(Duration::from_millis(10));
  }
  let mut impatient = fixture.environment(fixture.repo.path());
  impatient.lock_timeout = Duration::from_millis(200);
  let (exit_code, output) = run_json(&impatient, &["lease", "adopt", "--move", &lane.path]);
  // released before any assertion, so a failure never leaves the held get waiting
  std::fs::write(dir.path().join("go"), "").unwrap();
  assert_eq!((exit_code, &output["refused"][0]["code"]), (4, &json!("git_error")), "{output}");
  assert!(output["refused"][0]["message"].as_str().unwrap().contains("worktrees.lock"), "{output}");
  assert!(child.0.wait().unwrap().success(), "the held get failed");
  // the lock is free once the registration is done
  let (exit_code, output) = run_json(&impatient, &["lease", "adopt", "--move", &lane.path]);
  assert_eq!((exit_code, &output["adopted"][0]["moved_from"]), (0, &json!(old)), "{output}");
}

/// A slot deleted by hand leaves its registration behind: the next new slot takes its path and the registration over
/// (`worktree add --force`). No get runs `worktree prune`, whose run beside the `worktree add` of another get deleted
/// the admin directory that add had just made, and that get failed (`two_leases_never_get_the_same_slot`)
#[test_log::test]
fn a_slot_deleted_by_hand_gives_its_path_to_the_next_new_slot() {
  let fixture = Fixture::new();
  let path = path_of(&fixture.get(&[]));
  fixture.give_back(&path);
  std::fs::remove_dir_all(Path::new(&path).parent().unwrap()).unwrap();

  let got = fixture.get(&[]);
  assert_eq!((path_of(&got), &got["reused"]), (path.clone(), &json!(false)), "{got}");
  let listed = git(&fixture.repo, &["worktree", "list", "--porcelain"]);
  let registered = format!("worktree {}", git_path(&path));
  assert_eq!(listed.lines().filter(|line| *line == registered).count(), 1, "{listed}");
}

/// A free slot with an untracked top-level `.gitignore` that ignores the untracked `left.txt`
#[cfg(target_os = "macos")]
fn free_slot_with_an_untracked_gitignore(fixture: &Fixture) -> String {
  let slot = path_of(&fixture.get(&[]));
  fixture.give_back(&slot);
  write_a_hidden_file(&slot);
  slot
}

/// An untracked top-level `.gitignore` in `slot` that ignores the untracked `left.txt`
fn write_a_hidden_file(slot: &str) {
  std::fs::write(Path::new(slot).join(".gitignore"), "/left.txt\n").unwrap();
  std::fs::write(Path::new(slot).join("left.txt"), "left\n").unwrap();
}

/// The slot at `path` holds its commit's tree and nothing else: no change, no untracked file, no ignored one but the link
/// to the notes of its lease (`notes.local`, which `info/exclude` ignores)
fn assert_pristine(path: &str) {
  let status = slot_git(path, &["status", "--porcelain", "--untracked-files=all", "--ignored"]);
  let others: Vec<&str> = status.lines().filter(|line| *line != "!! notes.local").collect();
  assert_eq!(others, Vec::<&str>::new(), "{path}");
}

/// One `clean -fd` judges what is ignored by the ignore files as it finds them when it starts: it deleted an untracked
/// `.gitignore` and kept the file it ignored, untracked from then on, and the clone of such a template was rolled back.
/// The clone removes the untracked `.gitignore` first: the new slot is clean, and the template keeps its files
#[cfg(target_os = "macos")]
#[test_log::test]
fn a_clone_of_a_template_with_an_untracked_gitignore_is_clean() {
  let fixture = Fixture::new();
  let template = free_slot_with_an_untracked_gitignore(&fixture);
  let got = fixture.get(&[]);
  assert_eq!((&got["created_by"], &got["cloned_from"]), (&json!("clone"), &json!(template)), "{got}");
  assert_pristine(&path_of(&got));
  assert!(Path::new(&template).join(".gitignore").exists() && Path::new(&template).join("left.txt").exists());
}

/// A return with `--confirm-preserved` discards an untracked `.gitignore` and the file it ignored: the slot is clean
#[test_log::test]
fn a_confirmed_return_discards_the_file_an_untracked_gitignore_hid() {
  let fixture = Fixture::new();
  let path = path_of(&fixture.get(&[]));
  write_a_hidden_file(&path);
  let (exit_code, returned) = fixture.run(&["lease", "return", "--workspace", &path, "--confirm-preserved"]);
  assert_eq!((exit_code, &returned["discarded"]), (0, &json!([".gitignore"])), "{returned}");
  assert_pristine(&path);
}

/// A return refuses unlanded commits, a dirty tree and a busy slot, each with nothing changed; --confirm-preserved
/// discards the changes and gives up the commits
#[test_log::test]
fn a_return_refuses_unlanded_commits_a_dirty_tree_and_a_busy_slot() {
  let fixture = Fixture::new();
  let got = fixture.get(&[]);
  let path = path_of(&got);
  std::fs::write(Path::new(&path).join("c.txt"), "c\n").unwrap();
  slot_git(&path, &["add", "c.txt"]);
  slot_git(&path, &["commit", "-q", "-m", "(lane) Add c"]);
  let commit = slot_git(&path, &["rev-parse", "HEAD"]);

  let (exit_code, output) = fixture.run_in(Path::new(&path), &["lease", "return"]);
  assert_error(&output, exit_code, (4, "unlanded_commits"));
  assert_eq!(output["error"]["commits"], json!([commit]));
  assert!(output["error"]["message"].as_str().unwrap().contains("lease pick`"), "{output}");

  // a branch holds the commit now; a local change refuses next
  slot_git(&path, &["branch", "keep", "HEAD"]);
  std::fs::write(Path::new(&path).join("a.txt"), "changed\n").unwrap();
  let (exit_code, output) = fixture.run(&["lease", "return", "--workspace", &path]);
  assert_error(&output, exit_code, (4, "dirty_worktree"));
  assert_eq!(output["error"]["paths"], json!(["a.txt"]));

  #[cfg(unix)]
  {
    let sleep = busy_of_another_session(&path);
    let (exit_code, output) = fixture.run(&["lease", "return", "--workspace", &path, "--confirm-preserved"]);
    let sleep_pid = sleep.id();
    drop(sleep);
    assert_error(&output, exit_code, (4, "slot_busy"));
    assert!(output["error"]["message"].as_str().unwrap().contains(&format!("sleep ({sleep_pid}: sleep 30)")), "{output}");
  }
  assert_eq!(states(&fixture.status())[0].1, "ready");

  // another lease id, and a worktree without a lease
  let (exit_code, output) = fixture.run(&["lease", "return", "--workspace", &path, "--lease-id", "other"]);
  assert_error(&output, exit_code, (2, "lease_mismatch"));
  let (exit_code, output) = fixture.run(&["lease", "return"]);
  assert_error(&output, exit_code, (2, "no_lease"));
  // an id no slot holds, from a checkout without a lease
  let (exit_code, output) = fixture.run(&["lease", "return", "--lease-id", "other"]);
  assert_error(&output, exit_code, (2, "no_lease"));

  slot_git(&path, &["branch", "-D", "keep"]);
  let (exit_code, output) = fixture.run(&[
    "lease",
    "return",
    "--workspace",
    &path,
    "--confirm-preserved",
    "--lease-id",
    got["lease_id"].as_str().unwrap(),
  ]);
  assert_eq!(exit_code, 0, "{output}");
  assert_eq!(
    (&output["discarded"], &output["given_up"]),
    (&json!(["a.txt"]), &json!([{ "commit": commit, "subject": "(lane) Add c" }]))
  );
  assert_eq!(std::fs::read_to_string(Path::new(&path).join("a.txt")).unwrap(), "a\n");
  assert_eq!(slot_git(&path, &["status", "--porcelain"]), "");
  assert_eq!(states(&fixture.status())[0].1, "free");
}

/// `--branch` creates the branch at the source HEAD and checks it out; the return detaches HEAD and the branch stays
#[test_log::test]
fn a_lease_on_a_new_branch_keeps_the_branch_after_the_return() {
  let fixture = Fixture::new();
  let got = fixture.get(&["-b", "feature"]);
  let path = path_of(&got);
  assert_eq!(got["branch"], json!("feature"));
  assert_eq!(slot_git(&path, &["symbolic-ref", "HEAD"]), "refs/heads/feature");
  let (exit_code, output) = fixture.run(&["lease", "get", "--branch", "feature"]);
  assert_error(&output, exit_code, (4, "branch_exists"));
  let (exit_code, output) = fixture.run(&["lease", "get", "--branch", "bad..name"]);
  assert_error(&output, exit_code, (2, "invalid_arguments"));

  let returned = fixture.give_back(&path);
  assert_eq!(returned["detached_branch"], json!("feature"));
  assert_eq!(git(&fixture.repo, &["rev-parse", "refs/heads/feature"]), fixture.repo.head());
  let (_, attached) = GitCommandExecutor::new().execute_command_with_status(&["symbolic-ref", "-q", "HEAD"], &path).unwrap();
  assert_ne!(attached, 0);
  // a reused slot on a new branch
  let again = fixture.get(&["-b", "second"]);
  assert_eq!((path_of(&again), &again["reused"]), (path.clone(), &json!(true)));
  assert_eq!(slot_git(&path, &["symbolic-ref", "HEAD"]), "refs/heads/second");
}

/// The ignored files `.worktreeinclude` names are copied into the slot; the return removes them. A tracked file and
/// a file git does not ignore are never seeded
#[test_log::test]
fn the_seed_copies_the_included_ignored_files_and_the_return_removes_them() {
  let fixture = Fixture::new();
  let repo = &fixture.repo;
  repo.create_commit_with_files(
    "Add the seed lists",
    &[
      (".gitignore", ".claude/settings.local.json\n"),
      (".worktreeinclude", "# local settings\n/.claude/settings.local.json\n/a.txt\n/plain.txt\n"),
    ],
  );
  std::fs::create_dir_all(repo.path().join(".claude")).unwrap();
  std::fs::write(repo.path().join(".claude/settings.local.json"), "{\"local\":true}\n").unwrap();
  std::fs::write(repo.path().join("plain.txt"), "not ignored\n").unwrap();

  let got = fixture.get(&[]);
  let path = path_of(&got);
  assert_eq!(got["seeded"], json!([".claude/settings.local.json"]));
  let seeded = Path::new(&path).join(".claude/settings.local.json");
  assert_eq!(std::fs::read_to_string(&seeded).unwrap(), "{\"local\":true}\n");
  assert!(!Path::new(&path).join("plain.txt").exists());

  let returned = fixture.give_back(&path);
  assert_eq!(returned["removed"], json!([".claude/settings.local.json"]));
  assert!(!seeded.exists());
}

/// `brd lease adopt` adds a linked worktree of this repository where it is, and refuses the main worktree, a worktree
/// of another repository, one the pool holds, a dirty one and a busy one; the next get reuses the adopted slot
#[test_log::test]
fn adopt_adds_clean_linked_worktrees_and_refuses_the_rest() {
  let fixture = Fixture::new();
  let lane = TestWorktree::detached(&fixture.repo);
  let dirty = TestWorktree::detached(&fixture.repo);
  dirty.write("left.txt", "left\n");
  let other_repo = repo_with_baseline(&[("x.txt", "x\n")]);
  let other = TestWorktree::detached(&other_repo);
  let main = fixture.repo.path().to_str().unwrap().to_string();

  let (exit_code, output) = fixture.run(&["lease", "adopt", &lane.path, &main, &other.path, &dirty.path]);
  assert_eq!(exit_code, 4, "{output}");
  assert_eq!(output["adopted"], json!([{ "slot": "lane", "path": slot_path(&lane.path) }]));
  let refused: Vec<(&Value, &Value)> = output["refused"].as_array().unwrap().iter().map(|refused| (&refused["path"], &refused["code"])).collect();
  assert_eq!(
    refused,
    [
      (&json!(canonical(fixture.repo.path()).to_string_lossy()), &json!("not_a_slot")),
      (&json!(slot_path(&other.path)), &json!("not_a_slot")),
      (&json!(slot_path(&dirty.path)), &json!("dirty_worktree")),
    ]
  );
  let (exit_code, output) = fixture.run(&["lease", "adopt", &lane.path]);
  assert_eq!((exit_code, &output["refused"][0]["code"]), (4, &json!("slot_in_pool")), "{output}");

  #[cfg(unix)]
  {
    let busy = TestWorktree::detached(&fixture.repo);
    let mut sleep = busy_in(&busy.path);
    let (exit_code, output) = fixture.run(&["lease", "adopt", &busy.path]);
    sleep.kill().unwrap();
    sleep.wait().unwrap();
    assert_eq!((exit_code, &output["refused"][0]["code"]), (4, &json!("slot_busy")), "{output}");
  }

  let got = fixture.get(&[]);
  assert_eq!((path_of(&got), &got["reused"], &got["slot"]), (slot_path(&lane.path), &json!(true), &json!("lane")));
}

/// `brd lease adopt --move` moves a linked worktree into the pool directory with `git worktree move`: git knows the new
/// path, the old directory and its empty parent are gone, and the next get reuses the slot there
#[test_log::test]
fn adopt_with_move_moves_the_worktree_into_the_pool() {
  let fixture = Fixture::new();
  let lane = TestWorktree::detached(&fixture.repo);
  let old = slot_path(&lane.path);
  let (exit_code, output) = fixture.run(&["lease", "adopt", "--move", &lane.path]);
  assert_eq!(exit_code, 0, "{output}");
  let adopted = &output["adopted"][0];
  let path = adopted["path"].as_str().unwrap().to_string();
  assert_eq!((&adopted["slot"], &adopted["moved_from"]), (&json!("lane"), &json!(old)));
  assert!(Path::new(&path).ends_with(Path::new("1").join(fixture.repo.path().file_name().unwrap())), "{path}");
  assert!(!Path::new(&old).exists() && !Path::new(&old).parent().unwrap().exists());
  let listed = git(&fixture.repo, &["worktree", "list", "--porcelain"]);
  assert!(listed.lines().any(|line| line == format!("worktree {}", git_path(&path))), "{listed}");
  assert_eq!(slot_git(&path, &["status", "--porcelain"]), "");
  let got = fixture.get(&[]);
  assert_eq!((path_of(&got), &got["reused"]), (path, &json!(true)));
}

/// `brd lease adopt --move` stops git's fsmonitor daemon of the worktree before the move: on Linux the daemon of a
/// linked worktree outlives a rename of its worktree and would watch the old path until a reboot
#[cfg(unix)]
#[test_log::test]
fn adopt_with_move_stops_the_fsmonitor_daemon_of_the_worktree() {
  let fixture = Fixture::new();
  let lane = TestWorktree::detached(&fixture.repo);
  let started = test_utils::git_test_utils::git_command()
    .args(["fsmonitor--daemon", "start", "--start-timeout=0"])
    .current_dir(&lane.path)
    .output()
    .unwrap();
  assert!(matches!(started.status.code(), Some(0 | 1)), "{started:?}");
  let daemon = FsmonitorDaemon::watching(Path::new(&lane.path));
  let (exit_code, output) = fixture.run(&["lease", "adopt", "--move", &lane.path]);
  assert_eq!(exit_code, 0, "{output}");
  assert!(output["adopted"][0]["moved_from"].is_string(), "{output}");
  assert!(!daemon.listens(), "the daemon of the moved worktree stopped");
}

/// The first record of an adopt with `--move`, written before the move, names its slot: an adopt killed during the move
/// leaves a free slot with a name, which no get takes for one whose add never finished and removes
#[test_log::test]
fn the_first_record_of_an_adopt_with_move_names_its_slot() {
  let fixture = Fixture::new();
  let lane = TestWorktree::detached(&fixture.repo);
  let pool = lease_pool::lease::Pool::new(Path::new(&slot_path(&fixture.repo.path().join(".git").to_string_lossy())));
  std::thread::scope(|scope| {
    // the move waits for the lock of the pool's worktree commands, which the test holds until it read the record
    let (entry, adopt) = pool
      .worktree_command(Duration::from_secs(10), || {
        let adopt = scope.spawn(|| fixture.run(&["lease", "adopt", "--move", &lane.path]));
        loop {
          let store = pool.read().unwrap();
          if let Some(entry) = store
            .slots
            .into_iter()
            .find(|slot| slot.lease.as_ref().is_some_and(|lease| lease.holder == "brd lease adopt"))
          {
            return Ok((entry, adopt));
          }
          assert!(!adopt.is_finished(), "the adopt ended before its first record");
          std::thread::sleep(Duration::from_millis(10));
        }
      })
      .unwrap();
    assert_eq!(entry.name, "lane", "{entry:?}");
    let (exit_code, output) = adopt.join().unwrap();
    assert_eq!((exit_code, &output["adopted"][0]["slot"]), (0, &json!("lane")), "{output}");
  });
}

/// `brd lease adopt --move` holds no pool lock across `git worktree move`, only the lock of the pool's `worktree`
/// commands: while the move is held, the state can be written at once, and the target path is `preparing` under an
/// entry of the adopt, so no get takes it; once the move is done the entry is the free slot
#[cfg(unix)]
#[test_log::test]
fn adopt_with_move_holds_no_pool_lock_across_the_move() {
  let fixture = Fixture::new();
  let dir = tempfile::tempdir().unwrap();
  let (lane, old, held) = lane_beside_a_held(&fixture, dir.path(), "*\" worktree move \"*");
  let pool = lease_pool::lease::Pool::new(Path::new(&slot_path(&fixture.repo.path().join(".git").to_string_lossy())));
  let ((exit_code, output), written, states_during) = std::thread::scope(|scope| {
    let adopt = scope.spawn(|| run_json(&held, &["lease", "adopt", "--move", &lane.path]));
    wait_until_held(dir.path(), &adopt);
    let written = pool.update(Duration::from_millis(500), |_| Ok(()));
    let states_during = pool
      .read()
      .map(|store| store.slots.into_iter().map(|slot| (slot.path, slot.lease.map(|lease| lease.state))).collect::<Vec<_>>());
    // released before any assertion, so a failure never leaves the held adopt waiting
    std::fs::write(dir.path().join("go"), "").unwrap();
    (adopt.join().unwrap(), written, states_during)
  });
  assert!(written.is_ok(), "the pool lock is free during the move: {written:?}");
  assert_eq!(exit_code, 0, "{output}");
  let adopted = &output["adopted"][0];
  let path = adopted["path"].as_str().unwrap().to_string();
  assert_eq!(adopted["moved_from"], json!(old));
  assert_eq!(states_during.unwrap(), [(path.clone(), Some(lease_pool::lease::LeaseState::Preparing))]);
  assert_eq!(states(&fixture.status()), [(slot_path(&path), "free".to_string())]);
}

/// `path` as `git worktree list` names it: `/`-separated on Windows too
fn git_path(path: &str) -> String {
  path.replace('\\', "/")
}

/// `brd lease status` reads the state file: the repository and the pool config, no `status` of any slot
#[test_log::test]
fn the_status_reads_the_state_without_a_git_status() {
  let fixture = Fixture::new();
  let leased = path_of(&fixture.get(&["--holder", "lane-1"]));
  let free = path_of(&fixture.get(&[]));
  fixture.give_back(&free);

  let environment = fixture.environment(fixture.repo.path());
  let context = LeaseContext::resolve(&environment, None).unwrap();
  let status = lease_status(&context, &environment, &LeaseStatusArgs::default()).unwrap();
  let counted: Vec<(String, u32)> = context
    .git
    .process_stats()
    .unwrap()
    .by_command()
    .into_iter()
    .map(|(subcommand, stats)| (subcommand, stats.count))
    .collect();
  assert_eq!(counted, [("config".to_string(), 1), ("rev-parse".to_string(), 1)]);
  let slots: Vec<(&str, String, Option<&str>)> = status
    .slots
    .iter()
    .map(|slot| (slot.path.as_str(), format!("{:?}", slot.state), slot.lease.as_ref().map(|lease| lease.holder.as_str())))
    .collect();
  assert_eq!(slots, [(leased.as_str(), "Ready".to_string(), Some("lane-1")), (free.as_str(), "Free".to_string(), None)]);
  // `lease list`, which agents call, is the status
  let (exit_code, listed) = fixture.run(&["lease", "list"]);
  assert_eq!((exit_code, &listed["slots"]), (0, &fixture.status()["slots"]), "{listed}");
}

/// `brd lease status --brief` prints one flat object per slot, a lease's `holder`, `branch`, `lease_id` and
/// `holder_alive` beside the slot's `slot`, `state` and `path`; `--holder` keeps only the slots of that holder, in both
/// forms
#[test_log::test]
fn the_brief_status_is_one_flat_object_per_slot_and_holder_keeps_the_slots_of_a_holder() {
  let fixture = Fixture::new();
  let got = fixture.get(&["--holder", "lane-1", "-b", "lane-branch"]);
  let leased = path_of(&got);
  let other = path_of(&fixture.get(&["--holder", "lane-2"]));
  let free = path_of(&fixture.get(&[]));
  fixture.give_back(&free);
  let full = fixture.status();
  let full_of = |path: &str| full["slots"].as_array().unwrap().iter().find(|slot| slot["path"] == path).unwrap().clone();
  let slot_of = |path: &str| full_of(path)["slot"].clone();

  let (exit_code, brief) = fixture.run(&["lease", "status", "--brief"]);
  assert_eq!(exit_code, 0, "{brief}");
  let slots = brief["slots"].as_array().unwrap();
  assert_eq!(slots.len(), 3, "{brief}");
  let of = |path: &str| slots.iter().find(|slot| slot["path"] == path).unwrap().clone();
  let mut leased_brief = of(&leased);
  let alive = leased_brief.as_object_mut().unwrap().remove("holder_alive");
  assert_eq!(alive.as_ref(), full_of(&leased)["lease"].get("holder_alive"), "{brief}");
  assert_eq!(
    leased_brief,
    json!({ "slot": slot_of(&leased), "state": "ready", "path": leased, "holder": "lane-1", "branch": "lane-branch", "lease_id": got["lease_id"] }),
    "{brief}"
  );
  assert_eq!(of(&free), json!({ "slot": slot_of(&free), "state": "free", "path": free }), "{brief}");
  crate::takeover_test::assert_matches_schema(&fixture, "lease_status_brief", &brief);

  // what a gone run left in the trash is measured for the whole status alone
  test_utils::fs_fixture::sized_file(&fixture.repo.path().join(".git").join(git_ops::lease_slot::STATE_DIR).join("trash"), "left-1/0/trace.zip", 8192);
  assert!(fixture.status()["trash_bytes"].as_u64().unwrap() >= 8192);
  assert_eq!(fixture.run(&["lease", "status", "--brief"]).1.get("trash_bytes"), None);

  let (exit_code, mine) = fixture.run(&["lease", "status", "--brief", "--holder", "lane-1"]);
  assert_eq!(exit_code, 0, "{mine}");
  let paths: Vec<&Value> = mine["slots"].as_array().unwrap().iter().map(|slot| &slot["path"]).collect();
  assert_eq!(paths, [&json!(leased)], "{mine}");
  let (_, full_of_holder) = fixture.run(&["lease", "status", "--holder", "lane-2"]);
  let paths: Vec<&Value> = full_of_holder["slots"].as_array().unwrap().iter().map(|slot| &slot["path"]).collect();
  assert_eq!(paths, [&json!(other)], "{full_of_holder}");
  let (exit_code, none) = fixture.run(&["lease", "status", "--brief", "--holder", "nobody"]);
  assert_eq!((exit_code, &none["slots"]), (0, &json!([])), "{none}");
}

/// `brd lease return --holder <name>` from the shared checkout returns the one lease of that holder; a holder of
/// several leases is refused with the return of each by its id, one of none is `no_lease`
#[test_log::test]
fn a_return_by_holder_returns_the_one_lease_of_the_holder() {
  let fixture = Fixture::new();
  let first = fixture.get(&["--holder", "lane-1"]);
  let second = fixture.get(&["--holder", "lane-1"]);
  let (exit_code, refused) = fixture.run(&["lease", "return", "--holder", "lane-1"]);
  assert_error(&refused, exit_code, (2, "invalid_arguments"));
  let commands: Vec<&Value> = refused["error"]["next_steps"].as_array().unwrap().iter().map(|step| &step["command"]).collect();
  let expected: Vec<Value> = [&first, &second]
    .iter()
    .map(|got| json!(format!("brd lease return --lease-id {}", got["lease_id"].as_str().unwrap())))
    .collect();
  assert_eq!(commands, expected.iter().collect::<Vec<_>>(), "{refused}");

  fixture.give_back(&path_of(&first));
  let (exit_code, returned) = fixture.run(&["lease", "return", "--holder", "lane-1"]);
  assert_eq!((exit_code, &returned["lease_id"]), (0, &second["lease_id"]), "{returned}");
  let (exit_code, refused) = fixture.run(&["lease", "return", "--holder", "lane-1"]);
  assert_error(&refused, exit_code, (2, "no_lease"));
}

/// A get that died while preparing a lease leaves it `preparing`; once its process is gone the slot is abandoned, and
/// the next get takes it: on Windows too, which tells the start of a process though it has no scan
#[test_log::test]
fn a_preparing_lease_of_a_gone_process_is_taken_by_the_next_get() {
  let fixture = Fixture::new();
  let path = path_of(&fixture.get(&[]));
  let mut gone = std::process::Command::new(if cfg!(windows) { "cmd" } else { "true" });
  if cfg!(windows) {
    gone.args(["/c", "exit"]);
  }
  let mut gone = gone.spawn().unwrap();
  let pid = gone.id();
  gone.wait().unwrap();
  let mut state: Value = serde_json::from_slice(&std::fs::read(fixture.state_file()).unwrap()).unwrap();
  let lease = &mut state["slots"][0]["lease"];
  lease["state"] = json!("preparing");
  lease["pid"] = json!(pid);
  lease["process_started"] = json!(1);
  std::fs::write(fixture.state_file(), state.to_string()).unwrap();
  assert_eq!(states(&fixture.status()), [(path.clone(), "abandoned".to_string())]);
  let got = fixture.get(&[]);
  assert_eq!((path_of(&got), &got["reused"]), (path, &json!(true)));
}

/// A get that fails after it recorded the lease gives the slot back and says so
#[test_log::test]
fn a_failed_get_rolls_the_lease_back() {
  let fixture = Fixture::new();
  let got = fixture.get(&[]);
  let path = path_of(&got);
  fixture.give_back(&path);
  // an index git can't read fails the `status` of the get
  let index = fixture.repo.path().join(".git/worktrees").join(got["slot"].as_str().unwrap()).join("index");
  std::fs::write(&index, "not an index").unwrap();
  let (exit_code, output) = fixture.run(&["lease", "get"]);
  assert_error(&output, exit_code, (5, "git_error"));
  assert!(output["error"]["message"].as_str().unwrap().contains("The lease was rolled back"), "{output}");
  assert_eq!(states(&fixture.status()), [(path, "free".to_string())]);
}

/// The `index.lock` of the slot that `got` leased
#[cfg(unix)]
fn index_lock_of(fixture: &Fixture, got: &Value) -> PathBuf {
  fixture.repo.path().join(".git/worktrees").join(got["slot"].as_str().unwrap()).join("index.lock")
}

/// A `status` beside an `index.lock` answers and writes no index, so an `index.lock` that a killed git left would keep the
/// index of the slot cold for ever: the return removes it before its `status`, and a get whose slot is at the commit
/// already, which moves nothing, removes it too
#[cfg(unix)]
#[test_log::test]
fn a_return_and_a_get_that_moves_nothing_remove_the_index_lock_a_killed_git_left() {
  let fixture = Fixture::new();
  let got = fixture.get(&[]);
  let path = path_of(&got);
  let lock = index_lock_of(&fixture, &got);
  std::fs::write(&lock, "").unwrap();
  fixture.give_back(&path);
  assert!(!lock.exists(), "the return removes the lock");

  std::fs::write(&lock, "").unwrap();
  let again = fixture.get(&[]);
  assert_eq!((path_of(&again), &again["reused"]), (path, &json!(true)), "{again}");
  assert!(!lock.exists(), "the get removes the lock");
}

/// The `index.lock` of a live process (here the test, which has the file open) is never removed, and the return, whose
/// `status` needs no lock to answer, goes on without it
#[cfg(unix)]
#[test_log::test]
fn a_return_leaves_the_index_lock_of_a_live_process_in_place() {
  let fixture = Fixture::new();
  let got = fixture.get(&[]);
  let lock = index_lock_of(&fixture, &got);
  let _held = std::fs::File::create_new(&lock).unwrap();
  fixture.give_back(&path_of(&got));
  assert!(lock.exists());
}

/// A git killed in a slot leaves its `index.lock`, which no process owns: the move of the next get waits for it, removes
/// it, and moves the slot by the diff. Windows has no process scan to tell that no process owns it, so the lock stays
/// there (`index_lock_test.rs`, `a_lock_that_no_process_owns_is_removed_and_the_step_runs_again`)
#[cfg(unix)]
#[test_log::test]
fn a_get_removes_the_index_lock_a_killed_git_left_in_the_slot() {
  let fixture = Fixture::new();
  let got = fixture.get(&[]);
  let path = path_of(&got);
  fixture.give_back(&path);
  let head = fixture.repo.create_commit("Add c", "c.txt", "c\n");
  let lock = index_lock_of(&fixture, &got);
  std::fs::write(&lock, "").unwrap();
  let again = fixture.get(&[]);
  assert_eq!((path_of(&again), &again["reused"]), (path.clone(), &json!(true)), "{again}");
  assert!(!lock.exists());
  assert_eq!(std::fs::read_to_string(Path::new(&path).join("c.txt")).unwrap(), "c\n");
  assert_eq!(slot_git(&path, &["rev-parse", "HEAD"]), head);
}

/// The outputs match `brd schema`, with their optional parts
#[test_log::test]
fn lease_outputs_match_the_schema() {
  let fixture = Fixture::new();
  let (_, schema) = fixture.run(&["schema", "--all"]);
  let outputs = &schema["outputs"];
  let first = path_of(&fixture.get(&[]));
  fixture.give_back(&first);
  std::fs::write(Path::new(&first).join("left.txt"), "left\n").unwrap();
  let got = fixture.get(&["-b", "feature"]);
  assert_eq!(got["skipped"].as_array().map(Vec::len), Some(1), "{got}");
  assert_covered(&outputs["lease_get"], &outputs["lease_get"], &got, "lease_get");

  let (_, status) = fixture.run(&["lease", "status", "--processes"]);
  assert_eq!(status["processes_checked"], json!(cfg!(unix)), "{status}");
  assert_covered(&outputs["lease_status"], &outputs["lease_status"], &status, "lease_status");

  // on a branch with a local change: `discarded` and `detached_branch`
  let path = path_of(&got);
  std::fs::write(Path::new(&path).join("a.txt"), "changed\n").unwrap();
  let (exit_code, returned) = fixture.run(&["lease", "return", "--workspace", &path, "--confirm-preserved"]);
  assert_eq!(exit_code, 0, "{returned}");
  assert!(returned.get("discarded").is_some() && returned.get("detached_branch").is_some(), "{returned}");
  assert_covered(&outputs["lease_return"], &outputs["lease_return"], &returned, "lease_return");
  // detached with an unlanded commit: `given_up`
  let path = path_of(&fixture.get(&[]));
  std::fs::write(Path::new(&path).join("c.txt"), "c\n").unwrap();
  slot_git(&path, &["add", "c.txt"]);
  slot_git(&path, &["commit", "-q", "-m", "Add c"]);
  let (exit_code, returned) = fixture.run(&["lease", "return", "--workspace", &path, "--confirm-preserved"]);
  assert_eq!((exit_code, returned["given_up"].as_array().map(Vec::len)), (0, Some(1)), "{returned}");
  assert_covered(&outputs["lease_return"], &outputs["lease_return"], &returned, "lease_return");

  let (_, adopt) = fixture.run(&["lease", "adopt", &path, fixture.repo.path().to_str().unwrap()]);
  assert_eq!(adopt["refused"].as_array().map(Vec::len), Some(2), "{adopt}");
  assert_covered(&outputs["lease_adopt"], &outputs["lease_adopt"], &adopt, "lease_adopt");
  let (_, error) = fixture.run(&["lease", "return"]);
  assert_covered(&outputs["error"], &outputs["error"], &error, "error");

  // in a lease whose home branch changed the build config: `home.build_config_changed`
  let path = path_of(&fixture.get(&[]));
  fixture.repo.create_commit("Build without split debug info", ".cargo/config.toml", "[build]\n");
  let (exit_code, workspace) = fixture.run_in(Path::new(&path), &["workspace"]);
  assert_eq!((exit_code, &workspace["home"]["build_config_changed"]), (0, &json!([".cargo/config.toml"])), "{workspace}");
  assert_covered(&outputs["workspace"], &outputs["workspace"], &workspace, "workspace in a lease");
}

/// brd of the fixture in `cwd` with a git that holds its first command whose arguments match `pattern` (a `case`
/// pattern of `" $* "`) until the test writes `<dir>/go`; `<dir>/held` tells it is held. It waits outside the slot, so
/// the process scan of another command finds no process in it
#[cfg(unix)]
pub(crate) fn held_environment(fixture: &Fixture, cwd: &Path, dir: &Path, pattern: &str) -> Environment {
  let dir_text = test_utils::fake_executable::shell_path(dir);
  let script = test_utils::fake_executable::fake_executable(
    dir,
    "git",
    &format!(
      "case \" $* \" in {pattern}) if [ ! -f '{dir_text}/held' ]; then here=$(pwd); cd /; touch '{dir_text}/held'; {wait}; cd \"$here\"; fi;; esac\nexec git \"$@\"",
      wait = test_utils::fake_executable::wait_for_file(&format!("{dir_text}/go"))
    ),
  );
  let mut environment = fixture.environment(cwd);
  environment.git = Some(script.to_str().unwrap().to_string());
  environment
}

/// Until `run` reached the command that `held_environment` in `dir` holds; it must not end first
#[cfg(unix)]
pub(crate) fn wait_until_held<T>(dir: &Path, run: &std::thread::ScopedJoinHandle<'_, T>) {
  while !dir.join("held").exists() && !run.is_finished() {
    std::thread::yield_now();
  }
  assert!(dir.join("held").exists(), "the return reached the held command");
}

/// A detached linked worktree of the repository to adopt, its canonical path, and an environment whose git holds at
/// the first command `pattern` matches (`held_environment` in `dir`)
#[cfg(unix)]
fn lane_beside_a_held(fixture: &Fixture, dir: &Path, pattern: &str) -> (TestWorktree, String, Environment) {
  let lane = TestWorktree::detached(&fixture.repo);
  let old = slot_path(&lane.path);
  (lane, old, held_environment(fixture, fixture.repo.path(), dir, pattern))
}

/// A directory of 1 MiB in the trash of the pool, as a run leaves it: of a process that is gone (`gone`), else of
/// this one, which still runs
pub(crate) fn trash_of_a_run(fixture: &Fixture, gone: bool) -> PathBuf {
  let (pid, started, name) = if gone {
    let (pid, started) = gone_process();
    (pid, started, "gone")
  } else {
    (std::process::id(), sync_utils::process_scan::process_started(std::process::id()), "running")
  };
  let started = started.unwrap_or(1);
  let dir = fixture.repo.path().join(".git").join(STATE_DIR).join("trash").join(format!("{pid}-{started}-{name}"));
  std::fs::create_dir_all(dir.join("0")).unwrap();
  std::fs::write(dir.join("0").join("out.bin"), vec![1; 1 << 20]).unwrap();
  dir
}

/// `brd lease return` in `path`, held as `held_environment` holds it, while `during` runs; its exit code and output
#[cfg(unix)]
fn return_held_while(fixture: &Fixture, path: &str, pattern: &str, during: impl FnOnce()) -> (i32, Value) {
  let dir = tempfile::tempdir().unwrap();
  let environment = held_environment(fixture, Path::new(path), dir.path(), pattern);
  std::thread::scope(|scope| {
    let held_return = scope.spawn(|| run_json(&environment, &["lease", "return"]));
    wait_until_held(dir.path(), &held_return);
    during();
    std::fs::write(dir.path().join("go"), "").unwrap();
    held_return.join().unwrap()
  })
}

/// An agent returns its lease again while its first return still checks the slot, and the retry wins; another agent
/// leases the freed slot at once. The first return finds the lease it checked gone: it answers that the lease was
/// returned (`joined`) and changes nothing of the slot of the next lease: no detach of its branch, no discard, no clean
#[cfg(unix)]
#[test_log::test]
fn a_return_that_a_retry_overtook_answers_joined_and_leaves_the_next_lease_of_the_slot_alone() {
  let fixture = Fixture::new();
  let first = fixture.get(&["-b", "first"]);
  let path = path_of(&first);
  let mut lease_id = Value::Null;
  let (exit_code, output) = return_held_while(&fixture, &path, "*\" status \"*", || {
    lease_id = fixture.give_back(&path)["lease_id"].clone();
    let next = fixture.get(&["-b", "second"]);
    assert_eq!(path_of(&next), path, "the freed slot");
    // the next holder starts to work: a check of the overtaken return finds its change
    std::fs::write(Path::new(&path).join("next.txt"), "next\n").unwrap();
  });
  assert_eq!(exit_code, 0, "{output}");
  assert_eq!(
    (&output["joined"], &output["lease_id"], &output["detached_branch"]),
    (&json!(true), &lease_id, &Value::Null),
    "{output}"
  );
  assert!(Path::new(&path).join("next.txt").exists(), "the change of the next holder stays");
  assert_eq!(slot_git(&path, &["symbolic-ref", "HEAD"]), "refs/heads/second");
  assert_eq!(states(&fixture.status()), [(slot_path(&path), "ready".to_string())]);
}

/// An agent's return is slow and its tool call times out, so it returns the lease again: the retry passes its checks
/// while the first return acts on the slot, waits for it instead of failing, and answers that the lease was returned
/// (`joined`); the first return frees the slot. Neither fails
#[cfg(unix)]
#[test_log::test]
fn a_return_retried_while_the_first_acts_on_the_slot_waits_for_it_and_answers_joined() {
  let fixture = Fixture::new();
  let path = path_of(&fixture.get(&["-b", "feature"]));
  let (retry_dir, first_dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
  // the retry in its checks, before its reservation; the first return at the detach of HEAD, after its reservation
  let retry_environment = held_environment(&fixture, Path::new(&path), retry_dir.path(), "*\" status \"*");
  let first_environment = held_environment(&fixture, Path::new(&path), first_dir.path(), "*\" update-ref \"*");
  let (first, retry) = std::thread::scope(|scope| {
    let retry = scope.spawn(|| run_json(&retry_environment, &["lease", "return"]));
    wait_until_held(retry_dir.path(), &retry);
    let first = scope.spawn(|| run_json(&first_environment, &["lease", "return"]));
    wait_until_held(first_dir.path(), &first);
    assert_eq!(states(&fixture.status()), [(slot_path(&path), "returning".to_string())]);
    // the retry reaches its reservation while the first return runs, or after it freed the slot: it joins either way
    std::fs::write(retry_dir.path().join("go"), "").unwrap();
    std::fs::write(first_dir.path().join("go"), "").unwrap();
    (first.join().unwrap(), retry.join().unwrap())
  });
  assert_eq!(first.0, 0, "{}", first.1);
  assert_eq!(first.1["detached_branch"], json!("feature"));
  assert_eq!(retry.0, 0, "{}", retry.1);
  assert_eq!((&retry.1["joined"], &retry.1["lease_id"]), (&json!(true), &first.1["lease_id"]), "{}", retry.1);
  assert_eq!(retry.1["detached_branch"], Value::Null, "the retry changed nothing");
  assert_eq!(states(&fixture.status()), [(slot_path(&path), "free".to_string())]);
}

/// While a return acts on the slot (`returning`), a get leases neither it nor a new slot: it waits for the return
/// (`waiting for the return of <slot>`), the return frees the slot, and the get leases that slot
#[cfg(unix)]
#[test_log::test]
fn a_running_return_reserves_the_slot_against_a_get() {
  let fixture = Fixture::new();
  let path = path_of(&fixture.get(&["-b", "feature"]));
  let steps = std::sync::Mutex::new(Vec::new());
  let (got, (exit_code, output)) = std::thread::scope(|scope| {
    let mut get = None;
    // the detach of HEAD, after the reservation
    let returned = return_held_while(&fixture, &path, "*\" update-ref \"*", || {
      assert_eq!(states(&fixture.status()), [(slot_path(&path), "returning".to_string())]);
      let waiting = scope.spawn(|| get_with_steps(&fixture, "other", &steps));
      let wait = wait_for_the_slot(&steps, &waiting);
      assert!(matches!(&wait, GetStep::WaitForSlot { slot, clean: false, .. } if *slot == path), "{wait:?}");
      assert_eq!(states(&fixture.status()), [(slot_path(&path), "returning".to_string())], "the get reserved nothing");
      get = Some(waiting);
    });
    (get.unwrap().join().unwrap().unwrap(), returned)
  });
  assert_eq!(exit_code, 0, "{output}");
  assert_eq!(output["detached_branch"], json!("feature"));
  assert_eq!((&got.path, got.reused), (&path, true));
  assert_eq!(kinds(&steps), ["reserve", "reserve adding", "wait for slot", "reserve adding", reused_check(), "checkout"]);
  assert_eq!(states(&fixture.status()), [(slot_path(&path), "ready".to_string())]);
}

/// An agent leases a worktree and gives it back while another agent's `brd sync` of the repository is held in its
/// merges: a sync takes neither the repository lock nor the pool lock, so the get and the return end while that sync is
/// still held, which then ends too
#[cfg(unix)]
#[test_log::test]
fn a_get_and_a_return_beside_a_held_sync_do_not_wait_for_it() {
  let fixture = Fixture::new();
  // below it a commit of no branch: the sync merges `own` onto the baseline
  fixture.repo.create_commit("(own) Add c", "c.txt", "c\n");
  let head = fixture.repo.head();
  let mut path = String::new();
  beside_a_held_sync(&fixture.repo, || {
    path = path_of(&fixture.get(&["-b", "lane"]));
    assert_eq!(slot_git(&path, &["rev-parse", "HEAD"]).trim(), head, "the lease is cut at the HEAD the sync reads");
    fixture.give_back(&path);
  });
  assert_eq!(states(&fixture.status()), [(slot_path(&path), "free".to_string())]);
}

/// A slot of a `ShrinkFixture` leased again, by `holder`, with nine more units of `git-ops` built 3 hours ago and later:
/// with the fresh unit of the fixture, the rule `keep = 8` leaves the two oldest stale. The paths of those two
#[cfg(unix)]
pub(crate) fn leased_with_stale_units(shrink: &ShrinkFixture, holder: &str) -> (String, Vec<PathBuf>) {
  let leased = path_of(&shrink.fixture.get(&["--holder", holder]));
  let units: Vec<PathBuf> = (0..9u64)
    .map(|index| {
      let unit = Path::new(&leased).join(format!("target/debug/build/git-ops/{index:016x}"));
      std::fs::create_dir_all(unit.join("fingerprint")).unwrap();
      std::fs::write(unit.join("fingerprint/dep"), vec![b'x'; UNIT_BYTES]).unwrap();
      let built = std::time::SystemTime::now() - Duration::from_mins(180 + 10 * (9 - index));
      for path in [unit.join("fingerprint/dep"), unit.join("fingerprint"), unit.clone()] {
        std::fs::File::open(path).unwrap().set_modified(built).unwrap();
      }
      unit
    })
    .collect();
  (leased, units[..2].to_vec())
}

/// Below the minimum a get prunes the leased slots first, by the cargo rules of their leases with their own `keep` and
/// `age`: the leased slot loses its two stale units only, keeps its lease, its newer units and its `notes.local`, and the
/// stamp of the prune; the free slots keep their units, as the prune lifted the volume
#[cfg(unix)]
#[test_log::test]
fn a_shrink_prunes_the_leased_slots_by_their_own_keep_and_age_before_the_free_slots() {
  let shrink = ShrinkFixture::new();
  let (leased, stale) = leased_with_stale_units(&shrink, "busy-agent");
  let space = |_: &Path| {
    let gone = stale.iter().all(|unit| !unit.exists());
    Some(lease_pool::free_space::VolumeSpace {
      available: if gone { 120 } else { 50 } * GIB,
      total: VOLUME_BYTES,
    })
  };
  let got = shrink.get_on(&space, &|_| {}).unwrap();
  let shrunk = got.shrunk.as_ref().expect("a shrink");
  let pruned: Vec<(&str, Option<&str>)> = shrunk.leased.iter().map(|slot| (slot.path.as_str(), slot.holder.as_deref())).collect();
  assert_eq!(pruned, [(leased.as_str(), Some("busy-agent"))]);
  assert!(shrunk.slots.is_empty(), "{shrunk:?}");
  assert!(stale.iter().all(|unit| !unit.exists()));
  assert!(ShrinkFixture::unit(&leased).exists() && Path::new(&leased).join("target/debug/build/git-ops/0000000000000002").exists());
  assert!(Path::new(&leased).join("notes.local").exists());
  let others: Vec<bool> = shrink.slots.iter().filter(|slot| **slot != leased).map(|slot| ShrinkFixture::unit(slot).exists()).collect();
  assert_eq!(others, [true, true]);
  let status = shrink.fixture.status();
  let entry = status["slots"].as_array().unwrap().iter().find(|slot| slot["path"] == json!(leased)).cloned().unwrap();
  assert_eq!(entry["lease"]["holder"], json!("busy-agent"), "{entry}");
  assert!(entry["lease"]["pruned_at"].as_u64().is_some(), "{entry}");
  let printed = shrink.printed(&got);
  assert_eq!(printed["shrunk"]["leased"][0]["holder"], json!("busy-agent"), "{printed}");
}

/// A second get below the minimum within the `age` of the cargo rule passes over the leased slot it pruned: a stale unit
/// that a build left there since stays, and the shrink goes on to the free slots
#[cfg(unix)]
#[test_log::test]
fn a_second_shrink_within_the_age_passes_over_a_pruned_leased_slot() {
  let shrink = ShrinkFixture::new();
  let (leased, stale) = leased_with_stale_units(&shrink, "busy-agent");
  let lifted = |_: &Path| {
    Some(lease_pool::free_space::VolumeSpace {
      available: if stale.iter().all(|unit| !unit.exists()) { 120 } else { 50 } * GIB,
      total: VOLUME_BYTES,
    })
  };
  let first = shrink.get_on(&lifted, &|_| {}).unwrap();
  assert_eq!(first.shrunk.as_ref().unwrap().leased.len(), 1);
  // a unit older than any that stays is stale again
  let again = Path::new(&leased).join("target/debug/build/git-ops/00000000000000ff");
  std::fs::create_dir_all(again.join("fingerprint")).unwrap();
  std::fs::write(again.join("fingerprint/dep"), "x").unwrap();
  let old = std::time::SystemTime::now() - Duration::from_hours(10);
  for path in [again.join("fingerprint/dep"), again.join("fingerprint"), again.clone()] {
    std::fs::File::open(path).unwrap().set_modified(old).unwrap();
  }
  let free: Vec<String> = shrink.slots.iter().filter(|slot| **slot != leased && **slot != first.slot.path).cloned().collect();
  let free_unit = ShrinkFixture::unit(&free[0]);
  let low_until_a_free_slot_goes = |_: &Path| {
    Some(lease_pool::free_space::VolumeSpace {
      available: if free_unit.exists() { 50 } else { 120 } * GIB,
      total: VOLUME_BYTES,
    })
  };
  let second = shrink.get_on(&low_until_a_free_slot_goes, &|_| {}).unwrap();
  let shrunk = second.shrunk.as_ref().unwrap();
  // the lease of the first get is no stamped one: it is pruned, and frees nothing
  assert_eq!(
    shrunk.leased.iter().map(|slot| slot.path.clone()).collect::<Vec<_>>(),
    std::slice::from_ref(&first.slot.path),
    "{shrunk:?}"
  );
  assert_eq!(shrunk.slots.iter().map(|slot| slot.path.clone()).collect::<Vec<_>>(), free);
  assert!(again.exists(), "the stamp passes over the slot");
}

/// A process holds `.cargo-build-lock` of the leased slot, as a build does: the shrink leaves the slot as it is and names
/// it in `building`, then cleans the free slot
#[cfg(unix)]
#[test_log::test]
fn a_shrink_passes_over_a_leased_slot_whose_cargo_lock_is_held() {
  let shrink = ShrinkFixture::new();
  let (leased, stale) = leased_with_stale_units(&shrink, "building-agent");
  let lock = Path::new(&leased).join("target/debug/.cargo-build-lock");
  std::fs::write(&lock, "").unwrap();
  let held = std::fs::File::open(&lock).unwrap();
  held.try_lock().unwrap();
  let first_free = shrink.slots.iter().find(|slot| **slot != leased).cloned().unwrap();
  let free_unit = ShrinkFixture::unit(&first_free);
  let space = |_: &Path| {
    Some(lease_pool::free_space::VolumeSpace {
      available: if free_unit.exists() { 50 } else { 120 } * GIB,
      total: VOLUME_BYTES,
    })
  };
  let got = shrink.get_on(&space, &|_| {}).unwrap();
  drop(held);
  let shrunk = got.shrunk.as_ref().unwrap();
  let building: Vec<(&str, &str, &[String])> = shrunk
    .building
    .iter()
    .map(|slot| (slot.path.as_str(), slot.holder.as_str(), slot.profiles.as_slice()))
    .collect();
  assert_eq!(building, [(leased.as_str(), "building-agent", &["target/debug".to_string()][..])]);
  assert!(shrunk.leased.is_empty() && stale.iter().all(|unit| unit.exists()), "{shrunk:?}");
  assert_eq!(shrunk.slots.iter().map(|slot| slot.path.clone()).collect::<Vec<_>>(), [first_free]);
  assert_eq!(shrink.printed(&got)["shrunk"]["building"][0]["holder"], json!("building-agent"));
}
