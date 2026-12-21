//! Agent integration tests for `no_repo` runs: running without a repository or slot, default `~` and explicit `cwd`,
//! `--fetch`, `--heavy`, `Cancel`, `Runs`, `Stats`, and refusal of invalid combinations.

use super::{AFFINITY, World, eventually, gate_and_marks, wait_for};
use host_link::proto::{FileKind, Reply, Request, RunSpec, Stream};
use pretty_assertions::assert_eq;
use std::fs;

fn no_repo_spec(run: &str, script: &str) -> RunSpec {
  RunSpec {
    run: run.to_owned(),
    affinity: AFFINITY.to_owned(),
    command: vec!["/bin/sh".to_owned(), "-c".to_owned(), script.to_owned()],
    no_repo: true,
    ..RunSpec::default()
  }
}

#[test]
fn no_repo_run_executes_in_home_or_cwd_with_fetch_runs_and_stats() {
  let world = World::new(1, &[]);
  let agent = world.serve();

  // Default cwd is the host home directory; BD_HOST_RUN/AFFINITY set, BD_HOST_COMMIT/SLOT unset
  let home_run = no_repo_spec(
    "41-1",
    "pwd; printf 'run=%s aff=%s commit=%s slot=%s\\n' \"$BD_HOST_RUN\" \"$BD_HOST_AFFINITY\" \"${BD_HOST_COMMIT:-none}\" \"${BD_HOST_SLOT:-none}\"",
  );
  agent.start(home_run);
  let ended = agent.follow("41-1");
  assert_eq!(ended.end, Reply::Exit { code: 0 }, "{}", agent.dump("41-1"));
  let expected_home = fs::canonicalize(world.home.path()).expect("canonical home");
  let stdout = ended.of(Stream::Stdout);
  let actual_pwd = fs::canonicalize(stdout[0]).expect("canonical pwd");
  assert_eq!(actual_pwd, expected_home);
  assert_eq!(stdout[1], format!("run=41-1 aff={AFFINITY} commit=none slot=none"));
  assert_eq!(ended.phase_names(), ["prepare", "command", "measure", "stage"]);

  // Explicit cwd with `~/work` and `--fetch out`
  let work = world.home.path().join("work");
  fs::create_dir_all(work.join("out")).expect("work/out");
  let fetched = RunSpec {
    cwd: Some("~/work".to_owned()),
    fetch: vec!["out".to_owned()],
    ..no_repo_spec("41-2", "pwd; echo hello-from-no-repo > out/result.txt")
  };
  agent.start(fetched);
  let ended = agent.follow("41-2");
  assert_eq!(ended.end, Reply::Exit { code: 0 }, "{}", agent.dump("41-2"));
  assert_eq!(
    fs::canonicalize(ended.of(Stream::Stdout)[0]).expect("canonical work"),
    fs::canonicalize(&work).expect("canonical expected work")
  );
  let files = agent.fetch("41-2");
  assert_eq!(files, vec![("out/result.txt".to_owned(), FileKind::Staged, "hello-from-no-repo\n".to_owned())]);

  // `Request::Runs` reports `repo: None`, `slot: None`, and `Request::Stats` counts the runs
  let Reply::Runs { runs, .. } = agent.reply(&Request::Runs { run: Some("41-2".to_owned()) }) else {
    panic!("expected Reply::Runs");
  };
  assert_eq!(runs.len(), 1);
  assert_eq!(runs[0].repo, None);
  assert_eq!(runs[0].slot, None);
  assert_eq!(runs[0].exit, Some(0));

  let Reply::Stats { report } = agent.reply(&Request::Stats { days: 7 }) else {
    panic!("expected Reply::Stats");
  };
  assert!(report["runs"].as_u64().is_some_and(|n| n >= 2), "{report}");
}

#[test]
fn no_repo_run_rejects_invalid_combinations() {
  let world = World::new(1, &[]);
  let agent = world.serve();
  let file_path = world.home.path().join("not-a-dir");
  fs::write(&file_path, "x").expect("file");

  let cases: Vec<(&str, RunSpec)> = vec![
    (
      "changes",
      RunSpec {
        changes: true,
        ..no_repo_spec("42-1", "true")
      },
    ),
    (
      "outputs",
      RunSpec {
        outputs: true,
        ..no_repo_spec("42-2", "true")
      },
    ),
    (
      "pin",
      RunSpec {
        pin: Some("the lease a".to_owned()),
        ..no_repo_spec("42-3", "true")
      },
    ),
    (
      "repo",
      RunSpec {
        repo: world.repo.path_str().to_owned(),
        ..no_repo_spec("42-4", "true")
      },
    ),
    (
      "commit",
      RunSpec {
        commit: world.repo.head(),
        ..no_repo_spec("42-5", "true")
      },
    ),
    (
      "empty_command",
      RunSpec {
        command: Vec::new(),
        ..no_repo_spec("42-6", "true")
      },
    ),
    (
      "relative_cwd",
      RunSpec {
        cwd: Some("relative/path".to_owned()),
        ..no_repo_spec("42-7", "true")
      },
    ),
    (
      "missing_cwd",
      RunSpec {
        cwd: Some(world.home.path().join("does-not-exist").display().to_string()),
        ..no_repo_spec("42-8", "true")
      },
    ),
    (
      "file_cwd",
      RunSpec {
        cwd: Some(file_path.display().to_string()),
        ..no_repo_spec("42-9", "true")
      },
    ),
    (
      "cwd_without_no_repo",
      RunSpec {
        cwd: Some(world.home.path().display().to_string()),
        ..world.spec("42-10", "true")
      },
    ),
  ];

  for (label, spec) in cases {
    let reply = agent.reply(&Request::Start(spec));
    assert!(
      matches!(&reply, Reply::Refused { code, .. } if code == "bad_request"),
      "case {label}: expected bad_request, got {reply:?}"
    );
  }
}

#[test]
fn no_repo_heavy_run_takes_heavy_turn_and_can_be_cancelled() {
  let world = World::new(1, &[]);
  let agent = world.serve_with(&[("BD_HOST_TEST_CORES", "8")]);
  let (gate, marks) = gate_and_marks(&world);

  let heavy = RunSpec {
    heavy: true,
    ..no_repo_spec("43-1", &format!(": > '{}'; {}", marks.join("43-1").display(), wait_for(&gate)))
  };
  agent.start(heavy);
  eventually("heavy no-repo run started", || marks.join("43-1").exists());

  // While running, the heavy turn lists 43-1 as holder
  let Reply::Runs { heavy: Some(turn), .. } = agent.reply(&Request::Runs { run: None }) else {
    panic!("expected heavy turn");
  };
  assert!(turn["holders"].as_array().is_some_and(|holders| holders.iter().any(|h| h["run"] == "43-1")), "{turn}");

  // Cancel interrupts the run cleanly and releases the heavy turn
  assert!(matches!(agent.reply(&Request::Cancel { run: "43-1".to_owned() }), Reply::Done { .. }));
  let ended = agent.follow("43-1");
  assert!(matches!(ended.end, Reply::Exit { .. }), "{}", agent.dump("43-1"));
  eventually(
    "heavy turn released after cancel",
    || matches!(agent.reply(&Request::Runs { run: None }), Reply::Runs { heavy: Some(h), .. } if h["holders"].as_array().is_some_and(Vec::is_empty)),
  );
}

#[test]
fn keeper_restart_with_existing_no_repo_run_does_not_open_empty_repo() {
  let world = World::new(1, &[]);
  let agent = world.serve();
  agent.start(no_repo_spec("44-1", "true"));
  assert_eq!(agent.follow("44-1").end, Reply::Exit { code: 0 }, "{}", agent.dump("44-1"));
  drop(agent);

  let _restarted = world.serve_with(&[("BD_HOST_TEST_KEEPER_ROUNDS", "1")]);
  eventually("keeper completed its first round after restart", || world.serve_log().contains("the keeper round 1:"));
  assert!(
    !world.serve_log().contains("cannot keep the host slots of"),
    "keeper tried to open an empty repository for a no_repo run:\n{}",
    world.serve_log()
  );
}
