//! The process tests of `brd agents` (openspec/specs/cli/agents/spec.md, "Supervisor"): the supervisor that a spawn
//! starts is a process of the real binary in a session of its own, which outlives the spawner, and the next run is
//! supervised by a fresh process of the program of the agent. The claude is the fake of the tests of bd-agents
#![cfg(unix)]
#![expect(clippy::tests_outside_test_module, reason = "a Cargo integration test has no #[cfg(test)] module")]

mod common;

use crate::common::BRD;
use pretty_assertions::assert_eq;
use serde_json::Value;
use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};

/// The fake claude of bd-agents
const FAKE_CLAUDE: &str = include_str!("../../bd-agents/testdata/fake-claude.sh");

/// A temporary root with the fake claude on `PATH`, a checkout, its control directory and the agents directory
struct Root {
  _temp: tempfile::TempDir,
  path: PathBuf,
}

impl Root {
  fn new() -> Self {
    let temp = tempfile::tempdir().expect("a temporary directory");
    let path = std::fs::canonicalize(temp.path()).expect("its real path");
    for dir in ["bin", "checkout", "ctl"] {
      std::fs::create_dir_all(path.join(dir)).expect("a directory");
    }
    let claude = path.join("bin/claude");
    std::fs::write(&claude, FAKE_CLAUDE).expect("the fake claude");
    std::fs::set_permissions(&claude, std::fs::Permissions::from_mode(0o755)).expect("an executable");
    Self { _temp: temp, path }
  }

  /// `brd agents <args> --agents-dir <root>/agents --json`: its exit code and its JSON
  fn brd(&self, args: &[&str]) -> (Option<i32>, Value) {
    let output = Command::new(&*BRD)
      .arg("agents")
      .args(args)
      .arg("--agents-dir")
      .arg(self.path.join("agents"))
      .arg("--json")
      .env("PATH", format!("{}:/usr/bin:/bin", self.path.join("bin").display()))
      .env("HOME", &self.path)
      .current_dir(&self.path)
      .stdin(Stdio::null())
      .output()
      .expect("brd runs");
    let json =
      serde_json::from_slice(&output.stdout).unwrap_or_else(|error| panic!("{error}: {}\n{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr)));
    (output.status.code(), json)
  }

  /// Hold run `n` of the fake: the FIFOs it waits on
  fn hold(&self, n: u32) -> Held {
    let held = Held {
      hold: self.path.join(format!("ctl/hold.{n}")),
      release: self.path.join(format!("ctl/release.{n}")),
    };
    for fifo in [&held.hold, &held.release] {
      assert!(Command::new("mkfifo").arg(fifo).status().expect("mkfifo runs").success());
    }
    held
  }

  /// `brd agents spawn w1` of a brief of `text` with the fake of this root
  fn spawn(&self, text: &str) -> Value {
    let brief = self.path.join("brief.md");
    std::fs::write(&brief, text).expect("the brief");
    let fake = format!("FAKE_CLAUDE={}", self.path.join("ctl").display());
    let (code, output) = self.brd(&[
      "spawn",
      "w1",
      "--brief",
      &brief.display().to_string(),
      "--dir",
      &self.path.join("checkout").display().to_string(),
      "--env",
      &fake,
    ]);
    assert_eq!(code, Some(0), "{output}");
    output
  }

  /// The record of run `n` of w1
  fn run(&self, n: u32) -> Value {
    let text = std::fs::read_to_string(self.path.join(format!("agents/w1/runs/{n}.json"))).expect("the record");
    serde_json::from_str(&text).expect("JSON")
  }
}

/// A run of the fake that waits for the test
struct Held {
  hold: PathBuf,
  release: PathBuf,
}

impl Held {
  fn reached(&self) {
    let mut text = String::new();
    std::fs::File::open(&self.hold).expect("the hold").read_to_string(&mut text).expect("its line");
  }

  fn release(&self) {
    writeln!(std::fs::OpenOptions::new().write(true).open(&self.release).expect("the release"), "go").expect("its line");
  }
}

/// The process group of `pid`, as `ps` says
fn group_of(pid: u64) -> String {
  let output = Command::new("ps").args(["-o", "pgid=", "-p", &pid.to_string()]).output().expect("ps runs");
  String::from_utf8_lossy(&output.stdout).trim().to_string()
}

#[test]
fn the_spawner_exits_and_the_run_goes_on_in_a_session_of_its_own_until_its_end() {
  let root = Root::new();
  let held = root.hold(1);
  let spawned = root.spawn("the brief");
  assert_eq!(spawned["name"], "w1");
  // the spawner has exited; its run goes on
  held.reached();
  let started = root.run(1);
  let claude = started["pid"].as_u64().expect("the pid of claude");
  let supervisor = started["supervisor_pid"].as_u64().expect("the pid of the supervisor");
  assert_eq!(group_of(claude), supervisor.to_string(), "claude is in the group of the session of its supervisor");
  assert_ne!(group_of(claude), group_of(u64::from(std::process::id())), "and not in the test's");
  // the cursor starts before the end
  assert_eq!(root.brd(&["wait", "--timeout", "0s"]).0, Some(124));

  held.release();
  let (code, waited) = root.brd(&["wait", "w1", "--timeout", "120s"]);
  assert_eq!(code, Some(0), "{waited}");
  assert_eq!(waited["ended"][0]["name"], "w1", "{waited}");
  assert_eq!(waited["ended"][0]["exit_code"], 0);
  assert_eq!(waited["ended"][0]["result_head"][0], "done 1: the brief");
}

#[test]
fn the_next_run_is_supervised_by_a_fresh_process_of_the_program_of_the_agent() {
  let root = Root::new();
  let held = root.hold(1);
  root.spawn("the brief");
  held.reached();
  assert_eq!(root.brd(&["wait", "--timeout", "0s"]).0, Some(124));
  let prompt = root.path.join("next.md");
  std::fs::write(&prompt, "the next task").expect("the prompt");
  let (code, resumed) = root.brd(&["resume", "w1", "--prompt", &prompt.display().to_string()]);
  assert_eq!(
    (code, resumed["state"].as_str(), resumed["ahead"].as_u64()),
    (Some(0), Some("queued"), Some(1)),
    "{resumed}"
  );

  held.release();
  let mut ended = Vec::new();
  // a wait answers each end it was not told of: run 1 alone, or both
  for _ in 0..2 {
    if ended.len() < 2 {
      let (code, waited) = root.brd(&["wait", "w1", "--timeout", "120s"]);
      assert_eq!(code, Some(0), "{waited}");
      ended.extend(waited["ended"].as_array().expect("the ends").iter().map(|end| end["run"].as_u64().expect("a run")));
    }
  }
  assert_eq!(ended, [1, 2]);
  assert_eq!(root.run(2)["end"]["result"], "done 2: the next task\nsecond line");
  assert_ne!(
    root.run(1)["supervisor_pid"],
    root.run(2)["supervisor_pid"],
    "the supervisor of run 1 handed over to a new one"
  );
}

#[test]
fn a_wait_starts_a_supervisor_for_the_run_of_a_killed_one_and_reports_its_end() {
  let root = Root::new();
  let held = root.hold(1);
  root.spawn("the brief");
  held.reached();
  let supervisor = root.run(1)["supervisor_pid"].as_u64().expect("the pid of the supervisor");
  assert_eq!(root.brd(&["wait", "--timeout", "0s"]).0, Some(124), "the cursor starts before the end");
  assert!(Command::new("kill").args(["-KILL", &supervisor.to_string()]).status().expect("kill runs").success());

  // its claude lives on and ends with a result; no spawn or resume comes after it
  held.release();
  let (code, waited) = root.brd(&["wait", "w1", "--timeout", "120s"]);
  assert_eq!(code, Some(0), "{waited}");
  assert_eq!(waited["ended"][0]["run"], 1, "the end, not idle: {waited}");
  assert_eq!(waited["ended"][0]["result_head"][0], "done 1: the brief");
  let end = &root.run(1)["end"];
  assert_eq!((end.get("lost"), end.get("exit_code")), (None, None), "{end}");
}
