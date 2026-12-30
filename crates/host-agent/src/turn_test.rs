use super::*;
use lease_pool::host_slots::watches_started;
use pretty_assertions::assert_eq;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc;
use test_utils::time_shape::{is_shape, starts_with_shape};

/// The lines of `brd-host runs` of an agent of the build before, which names one holder and no cores, say who holds the
/// turn and for how long, then each run that waits; a free turn says so
#[test]
fn the_lines_of_a_heavy_turn_of_the_build_before_name_the_holder_and_each_waiting_run() {
  let now = 1_000_000_000;
  let table = serde_json::json!({
    "holder": { "run": "1788-12", "pid": 1, "repo": "/Users/u/projects/branch-deck", "command": "cargo nextest run --workspace", "since_ms": now - 250_000 },
    "queue": [
      { "run": "1790-03", "pid": 2, "repo": "/Users/u/projects/idea-1", "command": "./community/tools/bt.cmd --lane fast", "since_ms": now - 60_000 },
    ],
  });
  assert_eq!(
    lines_at(&table, now).unwrap(),
    [
      "heavy turn: run 1788-12 of branch-deck holds it 4 min: cargo nextest run --workspace",
      "  run 1790-03 of idea-1 waits 60 s: ./community/tools/bt.cmd --lane fast",
    ]
  );
  assert_eq!(lines_at(&serde_json::json!({}), now).unwrap(), ["heavy turn: free"]);
  assert_eq!(
    lines_at(&serde_json::json!({ "schema": 2 }), now).unwrap(),
    ["heavy turn: free"],
    "a turn that no run counted cores in"
  );
  let before = serde_json::json!({
    "schema": 2,
    "holders": [{ "run": "1788-12", "pid": 1, "repo": "/Users/u/projects/idea-1", "command": "bt --lane fast", "since_ms": now - 60_000 }],
  });
  assert_eq!(
    lines_at(&before, now).unwrap(),
    [
      "heavy turn: 1 run(s) hold the whole host; no run of this build counted its cores yet",
      "  run 1788-12 of idea-1 holds the whole host for 60 s (no measure): bt --lane fast",
    ],
    "the holder of the build before, ahead of the first run of this build"
  );
  assert_eq!(lines_at(&serde_json::json!({ "queue": 1 }), now).unwrap_err().code, Code::Link);
}

/// The lines of `brd-host runs` say the cores held of the cores of the host, each holder with what it holds, why and
/// for how long, a holder without a measure past its grace its live use of the last 5 min, each waiting run with what
/// it waits for, a run without a measure what gives one, a run of a class of measures without one its class, a run of
/// `--group` its group, and each run that is not heavy with its live cores
#[test]
fn the_lines_of_the_heavy_turn_name_the_cores_of_each_holder_waiting_run_and_light_run() {
  let now = 1_000_000_000;
  let table = serde_json::json!({
    "schema": 2,
    "cores": 20,
    "holders": [
      { "run": "1788-12", "pid": 1, "repo": "/Users/u/projects/branch-deck", "command": "pnpm lint:backend", "since_ms": now - 250_000, "expected": 6.5 },
      { "run": "1789-40", "pid": 1, "repo": "/Users/u/projects/accio", "command": "scripts/check.sh --smoke", "since_ms": now - 30_000, "expected": 4.0, "live": 7.5 },
      { "run": "1789-41", "pid": 1, "repo": "/Users/u/projects/accio", "command": "bash -c ./typing-gate.sh", "since_ms": now - 8_000_000, "live": 0.6, "recent": { "since_ms": now - 7_000_000, "at_ms": now - 5_000, "steps": [[now - 200_000, 1.2], [now - 20_000, 0.6]] } },
    ],
    "queue": [
      { "run": "1790-03", "pid": 2, "repo": "/Users/u/projects/idea-1", "command": "./community/tools/bt.cmd --lane fast", "since_ms": now - 60_000 },
      { "run": "1790-04", "pid": 2, "repo": "/Users/u/projects/idea-1", "command": "./community/tools/bt.cmd --lane slow", "since_ms": now - 10_000, "expected": 20.0 },
      { "run": "1790-05", "pid": 2, "repo": "/Users/u/projects/branch-deck", "command": "pnpm e2e", "since_ms": now - 5_000, "expected": 9.0 },
      { "run": "1790-06", "pid": 2, "repo": "/Users/u/projects/accio", "command": "bash -c ./gate.sh 1a2b 3c4d", "since_ms": now - 2_000, "measure_as": "accio-gate", "group": "typing" },
    ],
    "light": [{ "run": "1791-01", "pid": 3, "repo": "/Users/u/projects/idea-1", "command": "./community/tools/bt.cmd --module x", "live": 2.0 }],
  });
  assert_eq!(
    lines_at(&table, now).unwrap(),
    [
      "heavy turn: 15.2 of 20 cores held",
      "  run 1788-12 of branch-deck holds 6.5 for 4 min (measured): pnpm lint:backend",
      "  run 1789-40 of accio holds 7.5 for 30 s (live, above its measure): scripts/check.sh --smoke",
      "  run 1789-41 of accio holds 1.2 for 133 min (no measure: it held the whole host, or the cores of a run without one, for its first 10 min, now its live use of the last 5 min): bash -c ./typing-gate.sh",
      "  run 1790-03 of idea-1 waits 60 s for the whole host (no measure; a command whose text changes every run never gets one: `--measure-as <class>` gives it one): ./community/tools/bt.cmd --lane fast",
      "  run 1790-04 of idea-1 waits 10 s for the whole host (measured 20.0): ./community/tools/bt.cmd --lane slow",
      "  run 1790-05 of branch-deck waits 5 s for 9.0 (measured): pnpm e2e",
      "  run 1790-06 of accio in the group typing waits 2 s for the whole host (no measure of the class accio-gate yet): bash -c ./gate.sh 1a2b 3c4d",
      "  run 1791-01 of idea-1, not heavy, uses 2.0: ./community/tools/bt.cmd --module x",
    ]
  );
  assert_eq!(lines_at(&serde_json::json!({ "schema": 2, "cores": 20 }), now).unwrap(), ["heavy turn: free, 20 cores"]);
}

/// The lines of `brd-host runs` name the exclusive run that a holder started past, and the drain of an exclusive head of
/// the queue: whether a run can pass it yet. A reply of an agent before the pass names neither, and says as before
#[test]
fn the_lines_of_the_heavy_turn_name_the_drain_of_an_exclusive_head_and_who_passed_it() {
  let now = 1_000_000_000;
  let table = |head_drain: serde_json::Value| {
    serde_json::json!({
      "schema": 2,
      "cores": 20,
      "holders": [{ "run": "1789-40", "pid": 1, "repo": "/Users/u/projects/branch-deck", "command": "pnpm lint:backend", "since_ms": now - 120_000, "expected": 6.5, "passed": "1788-12" }],
      "queue": [
        { "run": "1788-12", "pid": 2, "repo": "/Users/u/projects/idea-1", "command": "zsh ./measure-ab.sh", "since_ms": now - 2_400_000, "exclusive": true },
        { "run": "1790-05", "pid": 2, "repo": "/Users/u/projects/branch-deck", "command": "pnpm e2e", "since_ms": now - 600_000, "expected": 9.0 },
      ],
      "head_drain": head_drain,
    })
  };
  assert_eq!(
    lines_at(&table(serde_json::json!({ "state": "ended", "ended_ms": now - 300_000 })), now).unwrap(),
    [
      "heavy turn: 6.5 of 20 cores held",
      "  run 1789-40 of branch-deck holds 6.5 for 2 min (measured, past the exclusive run 1788-12): pnpm lint:backend",
      "  run 1788-12 of idea-1 waits 40 min for a quiet host (exclusive; its drain ended 5 min ago without one, and the heavy runs behind it start past it while they fit): zsh ./measure-ab.sh",
      "  run 1790-05 of branch-deck waits 10 min for 9.0 (measured): pnpm e2e",
    ]
  );
  assert_eq!(
    lines_at(&table(serde_json::json!({ "state": "draining", "until_ms": now + 540_000 })), now).unwrap()[2],
    "  run 1788-12 of idea-1 waits 40 min for a quiet host (exclusive; it drains the host for 9 min more, and no run starts past it before then): zsh ./measure-ab.sh"
  );
  assert_eq!(
    lines_at(&table(serde_json::json!({ "state": "pending" })), now).unwrap()[2],
    "  run 1788-12 of idea-1 waits 40 min for a quiet host (exclusive; it drains the host once no heavy run holds cores, and no run starts past it before then): zsh ./measure-ab.sh"
  );
  assert_eq!(
    lines_at(&table(serde_json::Value::Null), now).unwrap()[2],
    "  run 1788-12 of idea-1 waits 40 min for a quiet host (exclusive): zsh ./measure-ab.sh",
    "an agent before the pass"
  );
}

/// The line after the wait names the exclusive run that the run started past, at once too, and the sample of the host
/// that its admission read; a turn taken at once says nothing
#[test]
fn the_line_after_the_wait_names_the_exclusive_run_that_the_run_passed() {
  let exclusive = TurnEntry {
    lane: None,
    expectation: None,
    ticket: lease_pool::host_slots::Ticket {
      run: "1788-12".to_owned(),
      pid: 1,
      process_started: None,
    },
    repo: "/Users/u/projects/idea-1".to_owned(),
    command: "zsh ./measure-ab.sh".to_owned(),
    since_ms: 1,
    affinity: None,
    command_key: None,
    expected: None,
    mean: None,
    live: None,
    exclusive: true,
    passed: None,
    measure_as: None,
    recent: None,
    group: None,
  };
  assert_eq!(took_line(Duration::from_millis(300), Some(Cores(50)), 20, None), None);
  assert_eq!(
    took_line(Duration::from_secs(75), Some(Cores(50)), 20, None).as_deref(),
    Some("took the heavy turn of the host after 75 s, the host busy with 5.0 of its 20 cores")
  );
  assert_eq!(
    took_line(Duration::from_millis(300), None, 20, Some(&exclusive)).as_deref(),
    Some("took the heavy turn of the host after 0 s, past the exclusive run 1788-12 of idea-1 at the head of the queue, whose drain ended without a quiet host")
  );
}

/// A heavy run whose turn another run holds says the line of its wait at once, keeps one watch of the table for all the
/// looks of its wait, and a stop ends the wait, its ticket kept for the end of the run to take out; the run that holds
/// the turn takes it again at once
#[test]
fn a_heavy_run_says_its_wait_at_once_and_a_stop_ends_it() {
  let dir = tempfile::tempdir().unwrap();
  let home = Home::new(dir.path().to_path_buf());
  let command = vec!["pnpm".to_owned(), "e2e".to_owned()];
  let never = || false;
  let mut quiet = |_: &str| {};
  let run = |run, repo| TurnRun {
    run,
    repo,
    affinity: "checkout-0123456789ab",
    command: &command,
    cores: 20,
    ..TurnRun::default()
  };
  let first = take(&home, &run("run-1", "/r/branch-deck"), &within(Duration::from_mins(1)), &never, &mut quiet).unwrap();
  assert_eq!(first, Some(TurnAnswer::Taken));

  let looks = AtomicU32::new(0);
  // the wait asks `stop` once before each look: two looks of 2 s, then the stop
  let stop = || looks.fetch_add(1, Ordering::SeqCst) >= 2;
  let before = watches_started();
  let said = lines_until_stopped(&home, &run("run-2", "/r/idea-1"), &stop);
  assert_eq!(watches_started() - before, 1, "one watch of the table for the whole wait");
  assert_eq!(said.len(), 1, "{said:?}");
  // the first line has waited nothing; how long run-1 holds is measured
  assert!(
    starts_with_shape(
      &said[0],
      "run run-2 waits 0 s for the heavy turn of the host, all its 20 cores, as the command has no measure yet (a command whose text changes every run never gets one: `--measure-as <class>` gives it one), 60 s left: run run-1 of branch-deck holds the whole host for <time> (pnpm e2e, no measure), no run ahead; a wait, not a hang: do not cancel it and do not run it on the client; `brd-host runs <host>` shows the heavy turn"
    ),
    "{said:?}"
  );
  let table = live(&home).unwrap();
  assert_eq!((table["holder"]["run"].as_str(), table["queue"][0]["run"].as_str()), (Some("run-1"), Some("run-2")));

  assert_eq!(
    take(&home, &run("run-1", "/r/branch-deck"), &within(Duration::ZERO), &never, &mut quiet).unwrap(),
    Some(TurnAnswer::Taken)
  );
  assert!(!leave(&home, "run-2").unwrap(), "a ticket is no turn");
  assert!(leave(&home, "run-1").unwrap());
  assert_eq!(lines(&live(&home).unwrap()).unwrap(), ["heavy turn: free, 20 cores"]);
}

/// A later run of the same checkout and command says that it replaces the waiting one and for how long that waited,
/// and names a run of the checkout that waits with another command; the superseded run learns the later one at its next
/// look, and its message says that nothing ran and how to follow the later run
#[test]
fn a_later_run_says_whom_it_replaces_and_who_else_of_its_checkout_waits() {
  let dir = tempfile::tempdir().unwrap();
  let home = Home::new(dir.path().to_path_buf());
  let (e2e, lint) = (vec!["pnpm".to_owned(), "e2e".to_owned()], vec!["pnpm".to_owned(), "lint".to_owned()]);
  let run = |run, command| TurnRun {
    run,
    repo: "/r/branch-deck",
    affinity: "checkout-0123456789ab",
    command,
    cores: 20,
    ..TurnRun::default()
  };
  let never = || false;
  let at_once = || true;
  let mut quiet = |_: &str| {};
  assert_eq!(
    take(&home, &run("holder", &lint), &within(Duration::ZERO), &never, &mut quiet).unwrap(),
    Some(TurnAnswer::Taken)
  );
  for waiting in [run("old", &e2e), run("other", &lint)] {
    assert_eq!(take(&home, &waiting, &within(Duration::from_mins(1)), &at_once, &mut quiet).unwrap(), None, "it waits");
  }
  let mut said = Vec::new();
  assert_eq!(
    take(&home, &run("new", &e2e), &within(Duration::from_mins(1)), &at_once, &mut |line| said.push(line.to_owned())).unwrap(),
    None
  );
  assert_eq!(said.len(), 3, "{said:?}");
  // how long old and other waited is measured
  assert!(
    is_shape(
      &said[0],
      "replaces run old, which waited <time> for the heavy turn with the same checkout and command, or of another commit with the same measures: it ends with `superseded` and runs nothing, and this run takes its place in the queue"
    ),
    "{said:?}"
  );
  assert!(
    is_shape(
      &said[1],
      "run other of this checkout also waits for the heavy turn, <time>: pnpm lint. Both run, one after the other; if this run replaces it, withdraw it: `brd-host withdraw <host> other --reason <why>`"
    ),
    "{said:?}"
  );
  assert!(
    said[2].starts_with(
      "run new waits 0 s for the heavy turn of the host, all its 20 cores, as the command has no measure yet (a command whose text changes every run never gets one: `--measure-as <class>` gives it one), 60 s left: run holder of branch-deck holds the whole host for "
    ),
    "{said:?}"
  );
  assert_eq!(
    take(&home, &run("old", &e2e), &within(Duration::from_mins(1)), &never, &mut quiet).unwrap(),
    Some(TurnAnswer::Superseded { by: "new".to_owned() })
  );
  assert_eq!(
    superseded_message("old", "new"),
    "run old was superseded by run new of the same checkout and command, or of another commit with the same measures, before it started: nothing ran; do not run it again, here or on the client; follow new: `brd-host follow <host> new`"
  );
}

/// A run that is not heavy waits while an exclusive run holds the turn, says what it waits for at once, ends its wait
/// when its time is up or a stop comes, and goes on at once when no exclusive run holds
#[test]
fn a_run_that_is_not_heavy_waits_for_the_end_of_an_exclusive_run() {
  let dir = tempfile::tempdir().unwrap();
  let home = Home::new(dir.path().to_path_buf());
  let command = vec!["zsh".to_owned(), "./measure-ab.sh".to_owned()];
  let never = || false;
  let mut quiet = |_: &str| {};
  let exclusive = TurnRun {
    lane: None,
    here: false,
    assumed: Cores::default(),
    run: "ab",
    repo: "/r/idea-1",
    affinity: "checkout-0123456789ab",
    command: &command,
    cores: 20,
    exclusive: true,
    fetch: &[],
    measure_as: None,
    group: None,
    priority: None,
    commit: "",
    background: false,
  };
  assert_eq!(take(&home, &exclusive, &within(Duration::ZERO), &never, &mut quiet).unwrap(), Some(TurnAnswer::Taken));
  let shown = lines(&live(&home).unwrap()).unwrap();
  assert!(
    shown
      .iter()
      .any(|line| line.starts_with("  run ab of idea-1 holds the whole host for a measurement for ") && line.ends_with(" (exclusive): zsh ./measure-ab.sh")),
    "{shown:?}"
  );
  assert_eq!(wait_for_measurement(&home, "light", Duration::ZERO, &never, &mut quiet), Some(false), "the time is up");
  let mut said = Vec::new();
  let at_once = || true;
  assert_eq!(
    wait_for_measurement(&home, "light", Duration::from_mins(1), &at_once, &mut |line| said.push(line.to_owned())),
    None
  );
  assert!(said.is_empty(), "a stop before the first line: {said:?}");
  let mut said = Vec::new();
  let looks = AtomicU32::new(0);
  let second_look = || looks.fetch_add(1, Ordering::Relaxed) >= 1;
  assert_eq!(
    wait_for_measurement(&home, "light", Duration::from_mins(1), &second_look, &mut |line| said.push(line.to_owned())),
    None
  );
  assert_eq!(said.len(), 1, "{said:?}");
  assert!(
    starts_with_shape(&said[0], "run light waits <time> for a measurement: run ab of idea-1 holds the host for ")
      && said[0].ends_with(" (zsh ./measure-ab.sh); a measurement holds the host; this run starts when it ends"),
    "{said:?}"
  );
  assert!(leave(&home, "ab").unwrap());
  assert_eq!(wait_for_measurement(&home, "light", Duration::from_mins(1), &never, &mut quiet), Some(true));
}

/// A look that finds the lock of the table held by another process costs the look, not the run: a run that asks for its
/// first place asks again, a run of the queue that the table admits keeps its place ahead of a later run, each says so
/// at once, and the run takes the turn once the lock is free
#[test]
fn a_held_lock_of_the_table_retries_and_the_run_keeps_its_place_in_the_queue() {
  let dir = tempfile::tempdir().unwrap();
  let home = Home::new(dir.path().to_path_buf());
  let command = vec!["pnpm".to_owned(), "e2e".to_owned()];
  let run = |run| TurnRun {
    run,
    repo: "/r/branch-deck",
    affinity: run,
    command: &command,
    cores: 20,
    ..TurnRun::default()
  };
  let never = || false;
  let mut quiet = |_: &str| {};
  assert_eq!(take(&home, &run("holder"), &within(Duration::ZERO), &never, &mut quiet).unwrap(), Some(TurnAnswer::Taken));
  // the lock as another process holds it: a lock of a file of its own, outside the line of the locks of this process
  let dir = home.heavy_dir();
  let lock = std::fs::OpenOptions::new().write(true).open(dir.join(lease_pool::host_turn::LOCK_FILE)).unwrap();
  lock.lock().unwrap();
  let (said, lines) = mpsc::channel::<String>();
  std::thread::scope(|scope| {
    let waiter = scope.spawn(|| {
      let mut say = |line: &str| said.send(line.to_owned()).unwrap();
      take_with(&home, &run("first"), &within(Duration::from_mins(1)), Duration::from_millis(100), &never, &mut say).unwrap()
    });
    let held = lines.recv().unwrap();
    assert!(
      starts_with_shape(&held, "the heavy turn of the host is locked by another process of the host for <time> (")
        && held.ends_with("turn.lock); this run asks again for its place in the queue"),
      "{held}"
    );
    lock.unlock().unwrap();
    let queued = lines.recv().unwrap();
    assert!(queued.starts_with("run first waits 0 s for the heavy turn of the host"), "{queued}");
    let TurnAnswer::Queued(later) = take(&home, &run("later"), &within(Duration::ZERO), &never, &mut quiet).unwrap().unwrap() else {
      panic!("the holder holds the turn");
    };
    assert_eq!(later.ahead.iter().map(|entry| entry.ticket.run.as_str()).collect::<Vec<_>>(), ["first"]);

    lock.lock().unwrap();
    // the holder leaves the table under the lock, as a process whose entry another one dropped: the change wakes the
    // wait of the run, whose look finds the turn free and takes the lock to take it, which another process holds (a
    // look that the table admits not reads it without the lock and says nothing)
    let mut table: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.join("turn.json")).unwrap()).unwrap();
    table["holders"] = serde_json::json!([]);
    let table = serde_json::to_vec(&table).unwrap();
    sync_utils::atomic_file::write_atomically(&dir.join("turn.json"), &table, sync_utils::atomic_file::AtomicWrite::default()).unwrap();
    let held = lines.recv().unwrap();
    assert!(held.ends_with("turn.lock); this run keeps its place in the queue and looks again"), "{held}");
    lock.unlock().unwrap();
    assert_eq!(waiter.join().unwrap(), Some(TurnAnswer::Taken), "no refusal: the lock cost looks only");
  });
  let table = live(&home).unwrap();
  assert_eq!((table["holder"]["run"].as_str(), table["queue"][0]["run"].as_str()), (Some("first"), Some("later")));
}

/// A measure of the command that comes while a run waits counts at its next look, also the measure of a run that wrote
/// its outputs to another directory that it fetched
#[test]
fn a_measure_that_comes_while_a_run_waits_counts_at_its_next_look() {
  let dir = tempfile::tempdir().unwrap();
  let home = Home::new(dir.path().to_path_buf());
  let lint = vec!["pnpm".to_owned(), "lint".to_owned()];
  let lane = |out: &str| {
    vec![
      "zsh".to_owned(),
      "-lc".to_owned(),
      format!("mkdir -p {out} && ./community/tools/vm.cmd --stream run --lane ui-light > {out}/run.json"),
    ]
  };
  let (light1, light5) = (lane("out/air/light1"), lane("out/air/light5"));
  let (fetch1, fetch5) = (vec!["out/air/light1".to_owned()], vec!["out/air/light5".to_owned()]);
  let run = |run, command, fetch| TurnRun {
    lane: None,
    here: false,
    assumed: Cores::default(),
    run,
    repo: "/r/idea-1",
    affinity: run,
    command,
    cores: 20,
    exclusive: false,
    fetch,
    measure_as: None,
    group: None,
    priority: None,
    commit: "",
    background: false,
  };
  let never = || false;
  let mut quiet = |_: &str| {};
  assert_eq!(
    take(&home, &run("holder", &lint, &[]), &within(Duration::ZERO), &never, &mut quiet).unwrap(),
    Some(TurnAnswer::Taken)
  );
  let looks = AtomicU32::new(0);
  // before its first look the other run of the command ends with its measure, and the second look stops
  let stop = || match looks.fetch_add(1, Ordering::SeqCst) {
    0 => {
      record(&home, &run("earlier", &light1, &fetch1), &ended(Cores(15), Cores(136), Duration::from_mins(1)), true).unwrap();
      false
    }
    _ => true,
  };
  let said = lines_until_stopped(&home, &run("waiting", &light5, &fetch5), &stop);
  assert!(
    said[0].contains(", all its 20 cores, as the command has no measure yet (a command whose text changes every run never gets one: `--measure-as <class>` gives it one), "),
    "{said:?}"
  );
  let table = live(&home).unwrap();
  assert_eq!(
    (table["queue"][0]["run"].as_str(), table["queue"][0]["expected"].as_f64()),
    (Some("waiting"), Some(1.5)),
    "the look after the measure expects it"
  );
}

/// The cores of a command that ended after `wall` with `mean` and `peak`, without samples
fn ended(mean: Cores, peak: Cores, wall: Duration) -> crate::cores::CoresFile {
  crate::cores::CoresFile {
    mean,
    peak,
    wall_ms: u64::try_from(wall.as_millis()).unwrap(),
    ended: true,
    ..crate::cores::CoresFile::default()
  }
}

/// A run whose command passed 3 times in at most 2 min is short: its first ask says which runs it went ahead of and
/// how often each was passed, and the lines of `brd-host runs` mark it short with its wall and the run it passed with
/// its passes; a failed run adds no wall, so a command with 2 passed runs is not short yet
#[test]
fn a_short_run_says_whom_it_went_ahead_of_and_the_lines_mark_both() {
  let dir = tempfile::tempdir().unwrap();
  let home = Home::new(dir.path().to_path_buf());
  let (e2e, lint) = (vec!["pnpm".to_owned(), "e2e".to_owned()], vec!["pnpm".to_owned(), "lint:backend".to_owned()]);
  let run = |run, command| TurnRun {
    run,
    repo: "/r/branch-deck",
    affinity: run,
    command,
    cores: 20,
    ..TurnRun::default()
  };
  let never = || false;
  let at_once = || true;
  let mut quiet = |_: &str| {};
  for (earlier, passed) in [("lint-1", true), ("lint-2", true), ("lint-failed", false)] {
    record(&home, &run(earlier, &lint), &ended(Cores(60), Cores(90), Duration::from_secs(50)), passed).unwrap();
  }
  assert_eq!(
    take(&home, &run("holder", &e2e), &within(Duration::ZERO), &never, &mut quiet).unwrap(),
    Some(TurnAnswer::Taken)
  );
  assert_eq!(
    take(&home, &run("long", &e2e), &within(Duration::from_mins(1)), &at_once, &mut quiet).unwrap(),
    None,
    "it waits"
  );
  let mut said = Vec::new();
  assert_eq!(
    take(&home, &run("not-yet", &lint), &within(Duration::from_mins(1)), &at_once, &mut |line| said
      .push(line.to_owned()))
    .unwrap(),
    None,
    "2 passed runs: it waits behind"
  );
  assert!(!said.iter().any(|line| line.starts_with("a short run")), "{said:?}");
  assert!(!leave(&home, "not-yet").unwrap(), "it leaves the queue");
  record(&home, &run("lint-3", &lint), &ended(Cores(60), Cores(90), Duration::from_secs(40)), true).unwrap();
  let mut said = Vec::new();
  assert_eq!(
    take(&home, &run("lint", &lint), &within(Duration::from_mins(1)), &at_once, &mut |line| said
      .push(line.to_owned()))
    .unwrap(),
    None,
    "no run joins the whole host"
  );
  assert_eq!(
    said[0],
    "a short run, ~50 s by its last passed runs: goes ahead of 1 run(s) that wait for the heavy turn, each passed at most 4 times: run long of branch-deck (passed 1 time)",
    "{said:?}"
  );
  let lines = lines(&live(&home).unwrap()).unwrap();
  assert!(
    is_shape(&lines[2], "  run lint of branch-deck waits <time> for 6.0 (measured, short: ~50 s): pnpm lint:backend"),
    "{lines:?}"
  );
  assert!(
    is_shape(
      &lines[3],
      "  run long of branch-deck waits <time> for the whole host (no measure; a command whose text changes every run never gets one: `--measure-as <class>` gives it one), passed by 1 short run (at most 4): pnpm e2e"
    ),
    "{lines:?}"
  );
}

/// The lines of `brd-host runs` of a reply with marks: a short run with its wall and its own join, a run passed by short
/// runs with how often; a reply of an agent before the short runs has none and says as before
#[test]
fn the_lines_of_the_heavy_turn_mark_a_short_run_and_the_runs_it_passed() {
  let now = 1_000_000_000;
  let table = serde_json::json!({
    "schema": 2,
    "cores": 20,
    "holders": [{ "run": "1788-12", "pid": 1, "repo": "/Users/u/projects/idea-1", "command": "bt --lane fast", "since_ms": now - 600_000 }],
    "queue": [
      { "run": "1790-05", "pid": 2, "repo": "/Users/u/projects/branch-deck", "command": "pnpm lint:backend", "since_ms": now - 1_800_000, "expected": 9.0 },
      { "run": "1790-03", "pid": 2, "repo": "/Users/u/projects/idea-1", "command": "./community/tools/bt.cmd --lane fast", "since_ms": now - 1_800_000 },
    ],
    "marks": { "1790-05": { "short_ms": 50_000, "passes": 0, "joined_ms": now - 180_000 }, "1790-03": { "passes": 2 } },
  });
  assert_eq!(
    lines_at(&table, now).unwrap()[2..],
    [
      "  run 1790-05 of branch-deck waits 3 min for 9.0 (measured, short: ~50 s): pnpm lint:backend",
      "  run 1790-03 of idea-1 waits 30 min for the whole host (no measure; a command whose text changes every run never gets one: `--measure-as <class>` gives it one), passed by 2 short runs (at most 4): ./community/tools/bt.cmd --lane fast",
    ]
  );
  let mut before = table;
  before.as_object_mut().unwrap().remove("marks");
  assert_eq!(
    lines_at(&before, now).unwrap()[2],
    "  run 1790-05 of branch-deck waits 30 min for 9.0 (measured): pnpm lint:backend",
    "an agent before the short runs"
  );
}

/// A priority that is not normal shows in the line of a waiting run, a low one as yielding to the runs of other groups;
/// a run that went ahead of runs of its group by its priority says whom, and a low run that it yields; `prioritize`
/// answers where a waiting run moved, for a low one that it yields, that a holder's priority orders nothing, and
/// refuses a run that the turn does not name
#[test]
fn the_lines_name_a_priority_and_prioritize_says_where_the_run_moved() {
  let now = 1_000_000_000;
  let table = serde_json::json!({
    "schema": 2,
    "cores": 20,
    "queue": [{ "run": "1790-05", "pid": 2, "repo": "/Users/u/projects/branch-deck", "command": "pnpm e2e", "since_ms": now - 60_000, "expected": 9.0 }],
    "groups": { "1790-05": { "group": "session-0123456789ab", "priority": "high" } },
  });
  assert_eq!(
    lines_at(&table, now).unwrap()[1],
    "  run 1790-05 of branch-deck waits 60 s for 9.0 (measured), priority high in its group: pnpm e2e"
  );
  let mut low = table;
  low["groups"]["1790-05"]["priority"] = "low".into();
  assert_eq!(
    lines_at(&low, now).unwrap()[1],
    "  run 1790-05 of branch-deck waits 60 s for 9.0 (measured), priority low: yields to the runs of other groups: pnpm e2e"
  );
  let mut of_lane = low.clone();
  of_lane["queue"][0]["lane"] = 8.0.into();
  assert_eq!(
    lines_at(&of_lane, now).unwrap()[1],
    "  run 1790-05 of branch-deck waits 60 s for 9.0 (measured), of the lane: ahead of the other runs, up to 8.0 past the host, priority low: yields to the runs of other groups: pnpm e2e"
  );
  let ahead = TurnEntry {
    ticket: lease_pool::host_slots::Ticket {
      run: "1790-04".to_owned(),
      ..lease_pool::host_slots::Ticket::default()
    },
    repo: "/Users/u/projects/branch-deck".to_owned(),
    ..TurnEntry::default()
  };
  let joined = Joined {
    notes: Vec::new(),
    answer: TurnAnswer::Taken,
    replaced: Vec::new(),
    beside: Vec::new(),
    short: None,
    passed: Vec::new(),
    prioritized: vec![ahead.clone()],
    low: false,
    lane: None,
  };
  assert_eq!(joined_lines(&joined, now), ["by its priority, goes ahead of 1 run(s) of its group: 1790-04 of branch-deck"]);
  let of_lane = Joined {
    prioritized: Vec::new(),
    lane: Some((Cores::whole(8), vec![ahead])),
    ..joined.clone()
  };
  assert_eq!(
    joined_lines(&of_lane, now),
    [
      "a run of the lane of the host (branchdeck.hostLaneClasses names its class), goes ahead of 1 run(s) that wait for the heavy turn: 1790-04 of branch-deck; it starts once its cores fit beside the holders, 8.0 past the cores of the host (branchdeck.hostLaneCores)"
    ]
  );
  let yields = Joined {
    prioritized: Vec::new(),
    low: true,
    ..joined
  };
  assert_eq!(
    joined_lines(&yields, now),
    ["priority low: the runs of other groups that join go ahead of it, at most 8 times"]
  );

  let dir = tempfile::tempdir().unwrap();
  let home = Home::new(dir.path().to_path_buf());
  let command = vec!["pnpm".to_owned(), "e2e".to_owned()];
  // the runs of one group, each of a checkout of its own
  let run = |run| TurnRun {
    group: Some("session"),
    affinity: run,
    run,
    cores: 20,
    command: &command,
    repo: "/r/branch-deck",
    ..TurnRun::default()
  };
  let (never, at_once) = (|| false, || true);
  let mut quiet = |_: &str| {};
  assert_eq!(take(&home, &run("holder"), &within(Duration::ZERO), &never, &mut quiet).unwrap(), Some(TurnAnswer::Taken));
  for waiting in ["s1", "s2", "s3"] {
    assert_eq!(take(&home, &run(waiting), &within(Duration::from_mins(1)), &at_once, &mut quiet).unwrap(), None, "it waits");
  }
  assert_eq!(
    prioritize(&home, "s3", host_link::proto::Priority::High).unwrap(),
    Reply::Done {
      message:
        "run s3 waits with the priority high in its group: place 2 of the queue, was 3, ahead of s2 of branch-deck in the group session; the runs of other groups keep their turns"
          .to_owned()
    }
  );
  assert_eq!(
    prioritize(&home, "s2", host_link::proto::Priority::Low).unwrap(),
    Reply::Done {
      message: "run s2 waits with the priority low in its group: place 3 of the queue, was 3; it yields to the runs of other groups that join, at most 8 times".to_owned()
    }
  );
  assert_eq!(
    prioritize(&home, "holder", host_link::proto::Priority::Low).unwrap(),
    Reply::Done {
      message: "run holder holds the heavy turn already: its priority orders nothing".to_owned()
    }
  );
  assert_eq!(prioritize(&home, "nobody", host_link::proto::Priority::Low).unwrap_err().code, Code::UnknownRun);
}

/// The reason of a withdraw is one line of at most 300 characters, and none says so; the message of a withdrawn run
/// names who withdrew it and why, or that a rewrite of an older build lost them
#[test]
fn a_withdrawn_run_names_who_withdrew_it_and_why_in_one_line() {
  assert_eq!(withdraw_reason(Some("  its head\n is stale ")), "its head is stale");
  assert_eq!(withdraw_reason(Some(" \n ")), "no reason given");
  assert_eq!(withdraw_reason(None), "no reason given");
  let long = withdraw_reason(Some(&"é".repeat(400)));
  assert_eq!(long.chars().count(), 301, "300 characters and the ellipsis");
  let withdrawal = Withdrawal {
    by: "the checkout checkout-0123456789ab of the client 1a2b3c4d5e6f".to_owned(),
    reason: "its head is stale".to_owned(),
  };
  assert_eq!(
    withdrawn_message("1-1", Some(&withdrawal)),
    "run 1-1 was withdrawn from the heavy queue before it started by the checkout checkout-0123456789ab of the client 1a2b3c4d5e6f: its head is stale; nothing ran; do not run it again, here or on the client"
  );
  assert_eq!(
    withdrawn_message("1-1", None),
    "run 1-1 was withdrawn from the heavy queue before it started (who and why are lost: a supervisor of an older build rewrote the heavy turn); nothing ran; do not run it again, here or on the client"
  );
}

/// The expectation of a run is the measure of its command, else of its program, else the cores the host assumes of a
/// run without one; an exclusive run and a host that assumes none take the whole host. The line of a waiting run says
/// which
#[test]
fn a_run_is_expected_by_its_command_its_program_or_the_cores_the_host_assumes() {
  let dir = tempfile::tempdir().unwrap();
  let home = Home::new(dir.path().to_path_buf());
  let heavy = heavy_dir(&home);
  std::fs::create_dir_all(&heavy).unwrap();
  let words = |text: &str| text.split_whitespace().map(str::to_owned).collect::<Vec<_>>();
  let (first, second) = (words("scripts/bench gate --base 593e5c6e"), words("scripts/bench gate --base 4ca6601b"));
  let run = |command| TurnRun {
    run: "1-1",
    repo: "/r/accio",
    command,
    cores: 20,
    assumed: Cores(100),
    ..TurnRun::default()
  };
  let of = |cores: Option<u32>, mean: Option<u32>, from| Expects {
    cores: cores.map(Cores),
    mean: mean.map(Cores),
    from,
  };
  let expectation = |of: &TurnRun<'_>| of.expectation(&heavy, &of.measure_key()).unwrap();
  assert_eq!(expectation(&run(&first)), of(Some(100), None, Some(Expectation::Assumed)));
  let measure = Measure {
    run: "0-1".to_owned(),
    mean: Cores(60),
    peak: Cores(140),
    level: Some(Cores(120)),
    wall_ms: 600_000,
    at_ms: 1_000,
  };
  let (key, program) = (run(&first).measure_key(), run(&first).program_key());
  let keys = MeasureKeys {
    command: &key,
    program: program.as_deref(),
  };
  lease_pool::host_cores::record(&heavy, Duration::from_secs(5), Duration::ZERO, "/r/accio", keys, measure, true).unwrap();
  assert_eq!(expectation(&run(&first)), of(Some(120), Some(60), None), "its own measure");
  assert_eq!(
    expectation(&run(&second)),
    of(Some(120), Some(60), Some(Expectation::Program)),
    "the measure of its program"
  );
  let exclusive = TurnRun { exclusive: true, ..run(&second) };
  assert_eq!(expectation(&exclusive), Expects::default());
  let none = TurnRun {
    assumed: Cores::default(),
    command: &words("cargo nextest run"),
    ..run(&second)
  };
  assert_eq!(expectation(&none), Expects::default(), "a host that assumes no cores: the whole host");

  let now = 1_000_000_000;
  let table = serde_json::json!({
    "schema": 2,
    "cores": 20,
    "queue": [
      { "run": "1790-05", "pid": 2, "repo": "/Users/u/projects/accio", "command": "scripts/bench gate --base 4ca6601b", "since_ms": now - 60_000, "expected": 12.0, "expectation": "program" },
      { "run": "1790-06", "pid": 2, "repo": "/Users/u/projects/accio", "command": "zsh -c ./x.sh", "since_ms": now - 60_000, "expected": 10.0, "expectation": "assumed" },
    ],
  });
  assert_eq!(
    lines_at(&table, now).unwrap()[1..],
    [
      "  run 1790-05 of accio waits 60 s for 12.0 (measured by the runs of its program): scripts/bench gate --base 4ca6601b",
      "  run 1790-06 of accio waits 60 s for 10.0 (no measure yet: the cores the host assumes of a run without one): zsh -c ./x.sh",
    ]
  );
}

/// A note of the files of the heavy queue that the first ask of a run read, a `groups.json` that does not parse, reaches
/// the line of the run (`joined_lines`, said at once) and the log of the agent (`log_notes`, through
/// `log::supervisor_after_end` with the id of the run)
#[test]
fn a_note_of_the_groups_of_the_queue_reaches_the_line_of_the_run_and_the_log_of_the_agent() {
  let dir = tempfile::tempdir().unwrap();
  let home = Home::new(dir.path().to_path_buf());
  let command = vec!["pnpm".to_owned(), "e2e".to_owned()];
  let at_once = || true;
  let mut quiet = |_: &str| {};
  let run = |run| TurnRun {
    run,
    repo: "/r/branch-deck",
    affinity: run,
    command: &command,
    cores: 20,
    ..TurnRun::default()
  };
  assert_eq!(
    take(&home, &run("run-1"), &within(Duration::from_mins(1)), &at_once, &mut quiet).unwrap(),
    Some(TurnAnswer::Taken)
  );
  std::fs::write(home.heavy_dir().join("groups.json"), "{").unwrap();
  let mut said = Vec::new();
  take(&home, &run("run-2"), &within(Duration::from_mins(1)), &at_once, &mut |line| said.push(line.to_owned())).unwrap();
  assert!(
    said
      .iter()
      .any(|line| line.contains("groups.json does not parse") && line.ends_with("every waiting run may be passed 8 times again")),
    "{said:?}"
  );

  let joined = Joined {
    answer: TurnAnswer::Taken,
    replaced: Vec::new(),
    beside: Vec::new(),
    short: None,
    passed: Vec::new(),
    notes: vec!["groups.json has the schema 2 of a later build of brd-host".to_owned()],
    prioritized: Vec::new(),
    low: false,
    lane: None,
  };
  assert_eq!(joined_lines(&joined, 0), joined.notes, "the line of the run");
  let mut logged = Vec::new();
  log_notes("run-3", &joined, &mut |run, note| logged.push((run.to_owned(), note.to_owned())));
  assert_eq!(logged, [("run-3".to_owned(), joined.notes[0].clone())], "the log of the agent, by the id of the run");
}

/// The deadline of a wait of `wait` from now, as a fixed patience
fn within(wait: Duration) -> impl Fn() -> Instant {
  let until = Instant::now() + wait;
  move || until
}

/// The lines that a wait of up to a minute for the turn of `of` says until `stop` ends it, which it must
fn lines_until_stopped(home: &Home, of: &TurnRun<'_>, stop: &dyn Fn() -> bool) -> Vec<String> {
  let mut said = Vec::new();
  let waited = take(home, of, &within(Duration::from_mins(1)), stop, &mut |line| said.push(line.to_owned())).unwrap();
  assert_eq!(waited, None, "the stop ended the wait");
  said
}
