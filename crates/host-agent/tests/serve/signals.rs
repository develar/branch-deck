//! The signals of a run: a cancel sends SIGINT to the command group, SIGINT again a second later to the processes that
//! started as it came and at each look a second apart to a process that started a program after a SIGINT reached it,
//! and SIGKILL after the grace time, the processes that a command leaves in its group get SIGTERM
//! and SIGKILL, and a run whose supervisor is killed ends for a cancel and a follow

use super::{Agent, World, eventually, process_alive, wait_for};
use host_link::proto::{Reply, Request, RunSpec};
use pretty_assertions::assert_eq;
use std::fs;
use std::process::Command;

/// The refusal of a run that lost its supervisor
const LOST: &str = "the supervisor of the run ended without an exit code: it was killed, or the host restarted, so whether the command ran to its end is unknown; run it again";

/// A shell loop of up to 60 s that a test interrupts, so a failed test leaves no command behind
const LOOP: &str = "i=0; while [ $i -lt 600 ]; do sleep 0.1; i=$((i + 1)); done";

#[test]
fn a_cancel_interrupts_the_command_group() {
  let world = World::new(1, &[]);
  let agent = world.serve();
  // a trap makes the end certain: without one, sh goes on when its child exits 0 at the moment of the signal. The shell
  // waits in `wait`, which the SIGINT ends at once: at the start of a foreground command a SIGINT can make bash 3.2 of
  // macOS exit 130 without its trap
  agent.start(world.spec("1-1", "trap 'echo interrupted; exit 7' INT; sleep 600 & echo ready; wait"));
  agent.follow_until("1-1", "ready");
  assert_eq!(
    agent.reply(&Request::Cancel { run: "1-1".to_owned() }),
    Reply::Done {
      message: "the supervisor of the run 1-1 has the cancel request".to_owned()
    },
    "{}",
    agent.dump("1-1")
  );
  let followed = agent.follow("1-1");
  assert_eq!(followed.end, Reply::Exit { code: 7 }, "{}", agent.dump("1-1"));
  assert!(followed.has_line("interrupted"), "{followed:?}");
  assert_eq!(cancelled(&world, "1-1"), Some(true), "the end says the cancel, whatever the command exited with");
  assert_eq!(
    agent.reply(&Request::Cancel { run: "1-1".to_owned() }),
    Reply::Done {
      message: "the run 1-1 has ended already".to_owned()
    }
  );
}

/// A process that started after the SIGINT of a cancel never saw it: here the trap starts it, as a shell that got the
/// SIGINT between two commands starts the next one before its trap. It gets SIGINT a second later, so the run ends
/// long before the grace time and without SIGKILL. The shell waits in `wait`, which the SIGINT ends at once: at the
/// start of a foreground command a SIGINT can make bash 3.2 of macOS exit 130 without its trap
#[test]
fn a_process_that_started_as_the_sigint_came_gets_it_again_and_the_run_ends_without_the_grace() {
  let world = World::new(1, &[]);
  let agent = world.serve();
  agent.start(world.spec("2-2", "trap 'sleep 60; echo trapped; exit 7' INT; sleep 600 & echo ready; wait"));
  agent.follow_until("2-2", "ready");
  assert!(matches!(agent.reply(&Request::Cancel { run: "2-2".to_owned() }), Reply::Done { .. }));
  let again = trapped_after_the_sigint_again(&agent, "2-2", "started as the SIGINT came");
  assert!(again.len() == 1 && again[0].contains("(sleep 60)"), "{again:?}");
}

/// A process of the group that got the SIGINT of a cancel and then started another program never saw it in that
/// program: here an inner shell whose trap notes the SIGINT starts `sleep` in its own process, as a fork of a shell
/// that got the SIGINT before its `exec` runs its program after it, which a loaded host delays past the first look. It
/// gets SIGINT again at the next look, so the run ends long before the grace time and without SIGKILL. The `exec` runs
/// after the trap: bash 3.2 of macOS may run a trap with SIGINT blocked, and a program that the trap `exec`s keeps that
/// mask, so no SIGINT ever reaches it (3 of 50 under a load of 140 on 18 cores) and only the SIGKILL ends it
#[test]
fn a_process_that_started_a_program_after_the_sigint_reached_it_gets_it_again_and_the_run_ends_without_the_grace() {
  let world = World::new(1, &[]);
  let agent = world.serve();
  agent.start(world.spec(
    "2-3",
    "trap 'echo trapped; exit 7' INT; sh -c 'trap \"got=1\" INT; echo ready; i=0; while [ $i -lt 600 ]; do [ -n \"$got\" ] && exec sleep 600; sleep 0.1; i=$((i + 1)); done'",
  ));
  agent.follow_until("2-3", "ready");
  // the inner shell started more than a second before the SIGINT, so it is no newcomer at the first look
  std::thread::sleep(std::time::Duration::from_millis(1500));
  assert!(matches!(agent.reply(&Request::Cancel { run: "2-3".to_owned() }), Reply::Done { .. }));
  let again = trapped_after_the_sigint_again(&agent, "2-3", "started a program after the SIGINT reached them");
  assert!(again.len() == 1 && again[0].ends_with("(sleep 600)"), "{again:?}");
}

/// Follows the cancelled run `run` to its end by the trap of its shell (`echo trapped; exit 7`) without SIGKILL, and
/// answers the lines of its log that sent SIGINT again to the processes that `why`
fn trapped_after_the_sigint_again(agent: &Agent<'_>, run: &str, why: &str) -> Vec<String> {
  let followed = agent.follow(run);
  assert_eq!(followed.end, Reply::Exit { code: 7 }, "{}", agent.dump(run));
  assert!(followed.has_line("trapped"), "{followed:?}");
  assert!(!followed.lines.iter().any(|(_, line)| line.contains("SIGKILL")), "{followed:?}");
  let prefix = format!("brd-host: SIGINT again to the processes that {why}: ");
  followed.lines.into_iter().map(|(_, line)| line).filter(|line| line.starts_with(&prefix)).collect()
}

#[test]
fn a_command_that_ignores_sigint_gets_sigkill_after_the_grace_time() {
  let world = World::new(1, &[]);
  let agent = world.serve_with(&[("BD_HOST_TEST_GRACE_MS", "500")]);
  agent.start(world.spec("2-1", &format!("trap '' INT; echo ready; {LOOP}")));
  agent.follow_until("2-1", "ready");
  assert!(matches!(agent.reply(&Request::Cancel { run: "2-1".to_owned() }), Reply::Done { .. }));
  let followed = agent.follow("2-1");
  assert_eq!(followed.end, Reply::Exit { code: 128 + 9 }, "{}", agent.dump("2-1"));
  assert!(followed.has_line("brd-host: the command did not end 500 ms after SIGINT; SIGKILL"), "{followed:?}");
  assert_eq!(cancelled(&world, "2-1"), Some(true));
}

/// The command of a run that is not heavy holds its slot without the heavy turn, so past its limit it gets the SIGINT of
/// a cancel and the run ends with `light_timeout`, after the stage, without `cancelled`; the slot goes back, and the
/// heavy run that waited for it runs past the same time to its end
#[test]
fn a_command_that_is_not_heavy_is_interrupted_at_its_limit_and_its_slot_goes_back() {
  let world = World::new(1, &[]);
  let agent = world.serve_with(&[("BD_HOST_TEST_LIGHT_MAX_MS", "1000"), ("BD_HOST_TEST_CORES", "20"), ("BD_HOST_TEST_GROUP_TERM_MS", "100")]);
  agent.start(world.spec("6-1", &format!("trap 'echo interrupted; exit 7' INT; echo ready; {LOOP} & wait")));
  agent.follow_until("6-1", "ready");
  let heavy = RunSpec {
    heavy: true,
    ..world.spec("6-2", "sleep 2; echo heavy done")
  };
  agent.start(heavy);
  let followed = agent.follow("6-1");
  assert_eq!(
    followed.end,
    Reply::Refused {
      code: "light_timeout".to_owned(),
      message: "the command of run 6-1 ran for 1 s, the most a run that is not heavy holds a slot of the host: the agent interrupted it (it exited with 7; its output is above) and gave the slot back. A longer command is a heavy run, `brd-host run --heavy` or a pattern of `heavy` in `[host]` of `.branchdeck.toml`, which takes the heavy turn and has no such limit".to_owned(),
    },
    "{}",
    agent.dump("6-1")
  );
  assert!(
    followed.has_line("brd-host: the command ran for 1 s, the most of a run that is not heavy; SIGINT"),
    "{followed:?}"
  );
  assert!(followed.has_line("interrupted"), "{followed:?}");
  assert_eq!(cancelled(&world, "6-1"), None, "no cancel interrupted it");
  let heavy = agent.follow("6-2");
  assert_eq!(heavy.end, Reply::Exit { code: 0 }, "{}", agent.dump("6-2"));
  assert!(heavy.has_line("heavy done"), "{heavy:?}");
}

/// `cancelled` of `exit.json` of the run `run`: `None` while the file says none
fn cancelled(world: &World, run: &str) -> Option<bool> {
  let exit: serde_json::Value = serde_json::from_slice(&fs::read(world.run_dir(run).join("exit.json")).expect("exit.json")).expect("JSON");
  exit["cancelled"].as_bool()
}

/// A cancel that comes after the command exited, while the supervisor ends the processes that it left in its group,
/// interrupts no command: the end keeps the exit of the command and says no `cancelled`
#[test]
fn a_cancel_after_the_command_exited_leaves_its_run_complete() {
  let world = World::new(1, &[]);
  // the left process ignores SIGTERM, so the end of the group waits the whole 3 s for it
  let agent = world.serve_with(&[("BD_HOST_TEST_GROUP_SETTLE_MS", "50"), ("BD_HOST_TEST_GROUP_TERM_MS", "3000")]);
  let trapped = world.home.path().join("trapped");
  agent.start(world.spec("5-1", &format!("(trap '' TERM; : > '{}'; {LOOP}) & {}; exit 0", trapped.display(), wait_for(&trapped))));
  agent.follow_until("5-1", "brd-host: the command left processes in its group; SIGTERM");
  assert!(matches!(agent.reply(&Request::Cancel { run: "5-1".to_owned() }), Reply::Done { .. }));
  let followed = agent.follow("5-1");
  assert_eq!(followed.end, Reply::Exit { code: 0 }, "{}", agent.dump("5-1"));
  assert_eq!(cancelled(&world, "5-1"), None, "the cancel came after the command");
}

#[test]
fn a_process_that_the_command_leaves_in_its_group_gets_sigterm_and_sigkill_before_the_exit() {
  let world = World::new(1, &[]);
  // the process ignores SIGTERM, so it outlives both windows whatever their length
  let agent = world.serve_with(&[("BD_HOST_TEST_GROUP_SETTLE_MS", "50"), ("BD_HOST_TEST_GROUP_TERM_MS", "100")]);
  let pid_file = world.home.path().join("left.pid");
  // the command ends only once the process ignores SIGTERM, so a short settle never signals it before its trap
  let trapped = world.home.path().join("trapped");
  agent.start(world.spec(
    "3-1",
    &format!(
      "(trap '' TERM; : > '{}'; {LOOP}) & echo $! > '{}'; {}; echo done",
      trapped.display(),
      pid_file.display(),
      wait_for(&trapped)
    ),
  ));
  let followed = agent.follow("3-1");
  assert_eq!(followed.end, Reply::Exit { code: 0 }, "{}", agent.dump("3-1"));
  assert!(followed.has_line("brd-host: the command left processes in its group; SIGTERM"), "{followed:?}");
  assert!(followed.has_line("brd-host: the processes of the group did not end after SIGTERM; SIGKILL"), "{followed:?}");
  // the system reaps the killed process a moment later; its parent, the command, has ended
  let left = fs::read_to_string(&pid_file).expect("the pid");
  eventually("the end of the process of the group", || !process_alive(left.trim()));
}

#[test]
fn a_killed_supervisor_ends_the_run_for_cancel_and_follow() {
  let world = World::new(1, &[]);
  let agent = world.serve();
  let gate = world.home.path().join("gate");
  let pid_file = world.home.path().join("command.pid");
  agent.start(world.spec("4-1", &format!("echo $$ > '{}'; echo holding; {}", pid_file.display(), wait_for(&gate))));
  agent.follow_until("4-1", "holding");
  let command = fs::read_to_string(&pid_file).expect("the pid of the command");
  let pid = agent.supervisor_pid("4-1");
  assert!(Command::new("kill").args(["-9", &pid]).status().expect("kill").success());
  // `serve` reaps its supervisor, and the flock of the run goes with the last descriptor of the killed process
  eventually("the end of the supervisor", || !process_alive(&pid));
  let lock = world.run_dir("4-1").join("lock");
  eventually("the release of the run lock", || fs::File::open(&lock).is_ok_and(|file| file.try_lock_shared().is_ok()));
  // the follow of `follow_until` can see the lost run first, while its connection ends
  let done = agent.reply(&Request::Cancel { run: "4-1".to_owned() });
  assert!(
    matches!(&done, Reply::Done { message } if message.starts_with("the run 4-1 had lost its supervisor; it has ended") || message.starts_with("the run 4-1 has ended already")),
    "{done:?}; {}",
    agent.dump("4-1")
  );
  let followed = agent.follow("4-1");
  assert!(
    matches!(&followed.end, Reply::Refused { code, message } if code == "agent_error" && message == LOST),
    "{followed:?}"
  );
  // by the cancel, or by the give-back of the lost run when that came first; on macOS the environment of its
  // shell is hidden, so the give-back alone ends it, by its directory
  eventually("the end of the command that lost its supervisor", || !process_alive(command.trim()));
}

/// The list of the runs ends a run whose supervisor was killed, as a follow does: it never reads as going on, and its
/// refusal says what to do
#[test]
fn a_killed_supervisor_ends_its_run_in_the_list_of_the_runs() {
  let world = World::new(1, &[]);
  let agent = world.serve();
  let gate = world.home.path().join("gate");
  agent.start(world.spec("4-2", &format!("echo holding; {}", wait_for(&gate))));
  agent.follow_until("4-2", "holding");
  let pid = agent.supervisor_pid("4-2");
  assert!(Command::new("kill").args(["-9", &pid]).status().expect("kill").success());
  eventually("the end of the supervisor", || !process_alive(&pid));
  let lock = world.run_dir("4-2").join("lock");
  eventually("the release of the run lock", || fs::File::open(&lock).is_ok_and(|file| file.try_lock_shared().is_ok()));
  let Reply::Runs { runs, .. } = agent.reply(&Request::Runs { run: None }) else {
    panic!("no list of the runs; {}", agent.dump("4-2"));
  };
  let run = runs.iter().find(|run| run.run == "4-2").expect("the run in the list");
  assert_eq!(run.exit, Some(255), "{run:?}");
  assert_eq!(
    run.refused.as_ref().map(|refused| (refused.code.as_str(), refused.message.as_str())),
    Some(("agent_error", LOST))
  );
  fs::write(&gate, "").expect("the gate opens");
}
