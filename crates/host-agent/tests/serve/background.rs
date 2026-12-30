//! The background runs (`RunSpec::background`): one run of a key at a time, no limit of time, and an end that leaves no
//! process, also of a run whose supervisor was killed

use super::detached::{Detached, no_repo};
use super::{Agent, World, eventually, process_alive, wait_for};
use host_link::proto::{BackgroundRun, Reply, Request, RunSpec};
use pretty_assertions::assert_eq;
use std::fs;
use std::process::Command;
use std::thread;

fn background(world: &World, run: &str, key: &str, script: &str) -> RunSpec {
  RunSpec {
    background: Some(Box::new(BackgroundRun {
      weight: 200,
      key: Some(key.to_owned()),
    })),
    ..no_repo(world, run, script)
  }
}

fn kill_supervisor(agent: &Agent<'_>, run: &str) {
  let pid = agent.supervisor_pid(run);
  assert!(Command::new("kill").args(["-9", &pid]).status().expect("kill").success());
  eventually("the end of the supervisor", || !process_alive(&pid));
}

/// Of the starts of one key at once exactly one runs, and the others name it. The key goes free with its end, and a start
/// of a kept run again is no other run of its key
#[test]
fn one_run_of_a_key_goes_on_at_a_time() {
  let world = World::new(1, &[]);
  let agent = world.serve();
  let gate = world.home.path().join("gate");
  let script = wait_for(&gate);
  let replies: Vec<Reply> = thread::scope(|scope| {
    let starts: Vec<_> = (0..12)
      .map(|n| {
        let spec = background(&world, &format!("61-{n}"), "review-1", &script);
        let agent = &agent;
        scope.spawn(move || agent.reply(&Request::Start(spec)))
      })
      .collect();
    starts.into_iter().map(|start| start.join().expect("a start")).collect()
  });
  let started: Vec<&String> = replies
    .iter()
    .filter_map(|reply| match reply {
      Reply::Started { run } => Some(run),
      _ => None,
    })
    .collect();
  assert_eq!(started.len(), 1, "{replies:?}");
  let first = started[0].clone();
  for reply in &replies {
    assert!(
      matches!(reply, Reply::Started { .. }) || matches!(reply, Reply::Refused { code, message } if code == "key_busy" && message.contains(&first)),
      "{reply:?}"
    );
  }
  let again = agent.reply(&Request::Start(background(&world, &first, "review-1", "true")));
  assert!(matches!(&again, Reply::Refused { code, .. } if code == "run_exists"), "{again:?}");
  agent.start(background(&world, "61-other", "review-2", "true"));

  let Reply::Runs { runs, .. } = agent.reply(&Request::Runs { run: Some(first.clone()) }) else {
    panic!("no runs");
  };
  assert_eq!(runs[0].background.as_ref().and_then(|run| run.key.as_deref()), Some("review-1"));
  fs::write(&gate, "").expect("the gate");
  assert!(matches!(agent.follow(&first).end, Reply::Exit { code: 0, .. }), "{}", agent.dump(&first));
  agent.start(background(&world, "61-next", "review-1", "true"));
}

/// A background run goes on past the limit of a run that is not heavy, the heavy turn names it apart from those, and what
/// its command detached ends with it, before its exit
#[test]
fn a_background_run_has_no_limit_and_leaves_no_process() {
  let world = World::new(1, &[]);
  let agent = world.serve_with(&[("BD_HOST_TEST_LIGHT_MAX_MS", "300"), ("BD_HOST_TEST_SAMPLE_MS", "100")]);
  let left = Detached::new(&world, "left");
  let gate = world.home.path().join("gate");
  agent.start(background(&world, "62-1", "task-1", &format!("{}; {}", left.command("", "left"), wait_for(&gate))));
  assert!(left.alive());
  eventually("the run among the background ones", || {
    let Reply::Runs { heavy: Some(turn), .. } = agent.reply(&Request::Runs { run: None }) else {
      return false;
    };
    turn["background"][0]["run"] == "62-1" && turn["light"].is_null()
  });
  thread::sleep(std::time::Duration::from_millis(500));
  fs::write(&gate, "").expect("the gate");
  let ended = agent.follow("62-1");
  assert!(matches!(ended.end, Reply::Exit { code: 0, .. }), "{}", agent.dump("62-1"));
  assert!(!left.alive(), "{}", agent.dump("62-1"));
}

/// The kept runs of a busy day are more than one message holds: the list then leaves out those that ended first, says how
/// many, and names each run that goes on
#[test]
fn the_list_of_the_runs_stays_within_one_message_and_names_what_goes_on() {
  let world = World::new(1, &[]);
  let agent = world.serve();
  let gate = world.home.path().join("gate");
  agent.start(background(&world, "65-0", "goes-on", &wait_for(&gate)));
  for n in 1..=5 {
    let run = format!("65-{n}");
    let mut spec = background(&world, &run, &run, "");
    spec.command = std::iter::once("true".to_owned()).chain((0..3).map(|_| "x".repeat(100_000))).collect();
    agent.start(spec);
    assert!(matches!(agent.follow(&run).end, Reply::Exit { code: 0, .. }), "{}", agent.dump(&run));
  }
  let Reply::Runs { runs, left_out, .. } = agent.reply(&Request::Runs { run: None }) else {
    panic!("no runs");
  };
  assert_eq!(runs.iter().map(|run| run.run.as_str()).collect::<Vec<_>>(), ["65-0", "65-3", "65-4", "65-5"]);
  assert_eq!(left_out, Some(2));
  fs::write(&gate, "").expect("the gate");
}

/// The processes of a run whose supervisor was killed end before the key goes free
#[test]
fn a_lost_background_run_ends_its_processes_before_its_key_is_free() {
  let world = World::new(1, &[]);
  let agent = world.serve();
  let left = Detached::new(&world, "left");
  let gate = world.home.path().join("gate");
  agent.start(background(&world, "63-1", "fix-1", &format!("{}; {}", left.command("", "left"), wait_for(&gate))));
  assert!(left.alive());
  kill_supervisor(&agent, "63-1");
  agent.start(background(&world, "63-2", "fix-1", "true"));
  assert!(!left.alive(), "{}", agent.dump("63-1"));
  fs::write(&gate, "").expect("the gate");
}

/// Where systemd delegated the group of the unit, the kernel holds the processes of a run: one that no environment and no
/// parent leads to ends with its run too, whether the command ends, a cancel does it, or the supervisor is killed
#[cfg(target_os = "linux")]
#[test]
fn the_kernel_group_of_a_background_run_holds_every_process_of_it() {
  let own = fs::read_to_string("/proc/self/cgroup").expect("the group of the test");
  let Some(own) = own.lines().find_map(|line| line.strip_prefix("0::/")) else {
    return;
  };
  let unit = std::path::Path::new("/sys/fs/cgroup").join(own).join(format!("bd-test-{}", std::process::id()));
  // a container gives its processes no group to change
  if fs::create_dir_all(&unit).is_err() {
    return;
  }
  let world = World::new(1, &[]);
  let agent = world.serve_with(&[("BD_HOST_TEST_GROUPS", &unit.display().to_string()), ("BD_HOST_TEST_GRACE_MS", "2000")]);
  let gate = world.home.path().join("gate");
  for (n, end) in ["exit", "cancel", "kill"].into_iter().enumerate() {
    let (run, pid_file) = (format!("64-{n}"), world.home.path().join(format!("{end}.pid")));
    let hidden = format!("env -i /usr/bin/setsid /bin/sh -c 'echo $$ > {}; exec sleep 600' >/dev/null 2>&1 &", pid_file.display());
    let rest = if end == "exit" {
      format!("while [ ! -s '{}' ]; do sleep 0.05; done", pid_file.display())
    } else {
      wait_for(&gate)
    };
    agent.start(background(&world, &run, "task-1", &format!("{hidden} {rest}")));
    eventually("the hidden process", || fs::read_to_string(&pid_file).is_ok_and(|pid| pid.ends_with('\n')));
    let pid = fs::read_to_string(&pid_file).expect("the pid").trim().to_owned();
    match end {
      "cancel" => assert!(matches!(agent.reply(&Request::Cancel { run: run.clone() }), Reply::Done { .. })),
      "kill" => kill_supervisor(&agent, &run),
      _ => {}
    }
    agent.follow(&run);
    assert!(!process_alive(&pid), "{end}: {}", agent.dump(&run));
    assert!(!unit.join(format!("run-{run}")).exists(), "{end}: the group of {run} stays");
  }
  drop(agent);
  for group in ["agent", ""] {
    let _ = fs::remove_dir(unit.join(group));
  }
}
