//! The host slots (`lease_pool::host_slots`): a fill leases them as plain `ready` leases of `brd-host/<n>` that the other
//! commands of the pool leave alone, a run gets the slot of its affinity, else the one used longest ago, else waits in
//! line; a give-back stops the processes of the run and discards its changes, and quarantines the slot for an older
//! process; `reclaim` takes up what a gone process left; the clean rules run by size, by free space and after 50 runs;
//! a shrink returns its slots without `--confirm-preserved`, also without `brd-host serve`; a hand return is refused;
//! while a live process upgrades git, a fill, a clean, a shrink and `reclaim` skip, and a host-object call waits

use crate::lease_command::LeaseContext;
#[cfg(unix)]
use crate::lease_test::busy_in;
use crate::lease_test::{Fixture, assert_trash_deleted_once_free, path_of, slot_git, slot_path, states};
#[cfg(unix)]
use crate::lease_test::{GIB, ShrinkFixture, VOLUME_BYTES, files_named, leased_with_stale_units};
use crate::takeover_test::landed_lease;
use bd_cli::fixture_test::{assert_error, canonical, git, gone_process, make_lease_idle};
use git_ops::lease_slot::STATE_DIR;
use lease_pool::host_refs::have;
use lease_pool::host_slots::ReliefRule;
use lease_pool::host_slots::{
  Filled, HeldPin, HostPool, HostSlotRefusal, HostSlots, HostSlotsParams, HostState, KeepFreeOptions, Lend, LendAnswer, LendRequest, PinHold, Queued, ReclaimAction, ShrinkOutcome,
  SlotCheckout, SlotChoice, SlotMiss, changes_run, checkout, clean_idle_slots, clean_slot, fill, give_back, give_back_run, keep_free, lend, lend_waiting, read_host_slots, reclaim,
  relieve_across, relieve_host_slots, set_limit, shrink, snapshot_run, unpin,
};
#[cfg(unix)]
use lease_pool::lease::Ahead;
use lease_pool::lease::{LeaseState, Pool, ReliefRound, canonical_path};
use lease_pool::lease_clean::CleanOverrides;
use pretty_assertions::assert_eq;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::mpsc::TryRecvError;
use std::time::Duration;
#[cfg(unix)]
use std::time::UNIX_EPOCH;
#[cfg(unix)]
use sync_utils::process_scan::ProcessScan;
use sync_utils::process_scan::process_started;
use test_utils::links::directory_link;

/// The rules of the fixture: `out/` is ignored, and a clean deletes `out/cache`
const RULES: &str = "[lease]\nclean = [\n  { delete = \"out/cache\" },\n]\n";

/// A fixture whose repository keeps `slots` host slots, with the rules and the `.gitignore` of `RULES`
pub(crate) fn host_fixture(slots: u32) -> Fixture {
  let fixture = Fixture::new();
  fixture
    .repo
    .create_commit_with_files("Add the clean rules", &[(".gitignore", "out/\n"), (".branchdeck.toml", RULES)]);
  git(&fixture.repo, &["config", "branchdeck.hostSlots", &slots.to_string()]);
  fixture
}

/// The context of brd in the repository of the fixture
pub(crate) fn context(fixture: &Fixture) -> LeaseContext {
  LeaseContext::resolve(&fixture.environment(fixture.repo.path()), None).unwrap()
}

pub(crate) fn params<'a>(fixture: &'a Fixture, context: &'a LeaseContext) -> HostSlotsParams<'a> {
  HostSlotsParams {
    repository: &context.dirs,
    home: Some(fixture.home.path()),
    lock_timeout: context.lock_timeout,
    server_timeout: context.server_stop_timeout,
  }
}

/// A fixture with its host slots filled
struct Host {
  fixture: Fixture,
  context: LeaseContext,
  filled: Vec<Filled>,
}

impl Host {
  fn filled(slots: u32) -> Self {
    let fixture = host_fixture(slots);
    let context = context(&fixture);
    let filled = fill(&context.git, &params(&fixture, &context), None).unwrap();
    Self { fixture, context, filled }
  }

  /// The fixture, the context of brd and the parameters of the host slots
  fn parts(&self) -> (&Fixture, &LeaseContext, HostSlotsParams<'_>) {
    (&self.fixture, &self.context, params(&self.fixture, &self.context))
  }
}

/// The lend of `run` to this process, which lives as long as the test
pub(crate) fn lend_to(params: &HostSlotsParams<'_>, run: &str, affinity: Option<&str>) -> LendAnswer {
  let pid = std::process::id();
  lend(
    params,
    &LendRequest {
      run,
      pid,
      process_started: process_started(pid),
      affinity,
      pin: None,
    },
  )
  .unwrap()
}

fn lent(answer: LendAnswer) -> Lend {
  match answer {
    LendAnswer::Lent(lend) => lend,
    LendAnswer::Queued(queued) => panic!("queued: {queued:?}"),
  }
}

/// A lend of `run` to a process that is gone
fn lend_to_gone(params: &HostSlotsParams<'_>, run: &str) -> Lend {
  let (pid, process_started) = gone_process();
  lent(
    lend(
      params,
      &LendRequest {
        run,
        pid,
        process_started,
        affinity: None,
        pin: None,
      },
    )
    .unwrap(),
  )
}

fn table(fixture: &Fixture) -> HostSlots {
  read_host_slots(&fixture.repo.path().join(".git")).unwrap()
}

/// `$GIT_COMMON_DIR/branch-deck/host-slots.json`
fn table_file(fixture: &Fixture) -> PathBuf {
  fixture.repo.path().join(".git").join(STATE_DIR).join("host-slots.json")
}

/// Rewrite the table as a process that crashed, or time, would have left it: by a rename, as brd writes it, so a bd
/// that reads it meanwhile sees one whole table
pub(crate) fn edit_table(fixture: &Fixture, edit: impl FnOnce(&mut Value)) {
  let mut value: Value = serde_json::from_slice(&std::fs::read(table_file(fixture)).unwrap()).unwrap();
  edit(&mut value);
  let written = table_file(fixture).with_extension("json.edit");
  std::fs::write(&written, serde_json::to_vec_pretty(&value).unwrap()).unwrap();
  std::fs::rename(&written, table_file(fixture)).unwrap();
}

fn state_of(fixture: &Fixture, n: u32) -> HostState {
  table(fixture)
    .slots
    .into_iter()
    .find(|slot| slot.n == n)
    .unwrap_or_else(|| panic!("no host slot {n}"))
    .state
}

/// A fill leases `brd-host/1` and `brd-host/2` as `ready` leases, one of them in the free slot of the pool. A plain get
/// adds a slot of its own, `clean --free` skips them, and a get with a holder `brd-host/…` is refused
#[test_log::test]
fn a_fill_leases_the_host_slots_as_ready_leases_that_the_other_commands_leave_alone() {
  let fixture = host_fixture(2);
  let free = path_of(&fixture.get(&["--holder", "lane-1"]));
  fixture.give_back(&free);
  let context = context(&fixture);
  let params = params(&fixture, &context);

  let filled = fill(&context.git, &params, None).unwrap();
  assert_eq!(filled.iter().map(|slot| slot.n).collect::<Vec<_>>(), [1, 2]);
  // the gets run side by side: either one reuses the free slot, the other adds one
  let reused: Vec<&str> = filled.iter().filter(|slot| slot.reused).map(|slot| slot.path.as_str()).collect();
  assert_eq!(reused, [free.as_str()]);
  assert!(fill(&context.git, &params, None).unwrap().is_empty(), "a full table adds nothing");
  let store = Pool::new(Path::new(&canonical_path(&fixture.repo.path().join(".git")))).read().unwrap();
  let mut leases: Vec<(String, String, LeaseState)> = store
    .slots
    .iter()
    .filter_map(|slot| slot.lease.as_ref().map(|lease| (slot.path.clone(), lease.holder.clone(), lease.state)))
    .collect();
  leases.sort_by(|a, b| a.1.cmp(&b.1));
  assert_eq!(
    leases,
    [
      (filled[0].path.clone(), "brd-host/1".to_string(), LeaseState::Ready),
      (filled[1].path.clone(), "brd-host/2".to_string(), LeaseState::Ready)
    ]
  );
  assert!(table(&fixture).slots.iter().all(|slot| slot.state == HostState::Idle));

  let other = path_of(&fixture.get(&["--holder", "lane-2"]));
  assert!(filled.iter().all(|slot| slot.path != other), "a get never takes a host slot");
  fixture.give_back(&other);
  let (exit_code, cleaned) = fixture.run(&["lease", "clean", "--free"]);
  assert_eq!(exit_code, 0, "{cleaned}");
  let targets: Vec<&str> = cleaned["targets"].as_array().unwrap().iter().map(|target| target["path"].as_str().unwrap()).collect();
  assert_eq!(targets, [other.as_str()]);
  let (exit_code, refused) = fixture.run(&["lease", "get", "--holder", "brd-host/9"]);
  assert_error(&refused, exit_code, (2, "invalid_arguments"));
}

/// The gets of a fill run side by side: the get of the first slot waits, inside its first step, for the first step of
/// the second, which a fill of one get after the other never reaches
#[test_log::test]
fn the_gets_of_a_fill_run_side_by_side() {
  let fixture = host_fixture(2);
  let context = context(&fixture);
  let (second_started, started) = std::sync::mpsc::channel();
  let (second_started, started) = (std::sync::Mutex::new(second_started), std::sync::Mutex::new(Some(started)));
  let progress = |n: u32, _: lease_pool::lease::GetStep| {
    if n == 2 {
      let _ = second_started.lock().unwrap().send(());
    } else {
      let first = started.lock().unwrap().take();
      // a limit no healthy run reaches: one get after the other would wait here for ever
      if let Some(started) = first {
        started.recv_timeout(Duration::from_mins(2)).expect("the get of slot 2 runs beside the get of slot 1");
      }
    }
  };

  let filled = fill(&context.git, &params(&fixture, &context), Some(&progress)).unwrap();
  assert_eq!(filled.iter().map(|slot| slot.n).collect::<Vec<_>>(), [1, 2]);
  assert!(table(&fixture).slots.iter().all(|slot| slot.state == HostState::Idle));
}

/// A hand `brd lease return` of a host slot is refused with `host_slot`, and the slot stays leased
#[test_log::test]
fn a_hand_return_of_a_host_slot_is_refused() {
  let host = Host::filled(1);
  let (fixture, path) = (&host.fixture, &host.filled[0].path);
  let (exit_code, refused) = fixture.run_in(Path::new(&path), &["lease", "return"]);
  assert_error(&refused, exit_code, (4, "host_slot"));
  assert_eq!(refused["error"]["paths"], serde_json::json!([path]));
  assert_eq!(state_of(fixture, 1), HostState::Idle);
}

/// The slot that the run's checkout used last is lent to it; else the idle slot used longest ago; with every slot lent
/// a run waits in line, a run behind it waits for it, and the ticket of a gone process leaves the line
#[test_log::test]
fn a_run_gets_the_slot_of_its_affinity_else_the_one_used_longest_ago_else_waits_in_line() {
  let host = Host::filled(2);
  let (fixture, context, params) = host.parts();

  let first = lent(lend_to(&params, "run-1", Some("checkout-a")));
  assert_eq!((first.n, first.last_used_by_affinity), (1, None));
  assert_eq!(lent(lend_to(&params, "run-1", Some("checkout-a"))).n, 1, "a repeat gets the same slot");
  give_back(&context.git, &params, 1, "run-1").unwrap();
  let second = lent(lend_to(&params, "run-2", Some("checkout-b")));
  assert_eq!(second.n, 2, "the slot never used is the one used longest ago");
  give_back(&context.git, &params, 2, "run-2").unwrap();
  let third = lent(lend_to(&params, "run-3", Some("checkout-a")));
  assert_eq!(third.n, 1, "the slot of the affinity");
  assert!(third.last_used_by_affinity.is_some());
  let fourth = lent(lend_to(&params, "run-4", None));
  assert_eq!(fourth.n, 2);

  let LendAnswer::Queued(waiting) = lend_to(&params, "run-5", None) else {
    panic!("every slot is lent")
  };
  assert_eq!(
    (waiting.ahead, waiting.slots, waiting.lent),
    (0, 2, vec![(1, "run-3".to_string()), (2, "run-4".to_string())])
  );
  let LendAnswer::Queued(behind) = lend_to(&params, "run-6", None) else {
    panic!("run-5 waits before it")
  };
  assert_eq!(behind.ahead, 1);
  give_back(&context.git, &params, 1, "run-3").unwrap();
  assert!(matches!(lend_to(&params, "run-6", None), LendAnswer::Queued(queued) if queued.ahead == 1), "run-5 is first");
  assert_eq!(lent(lend_to(&params, "run-5", None)).n, 1);
  assert!(matches!(lend_to(&params, "run-6", None), LendAnswer::Queued(queued) if queued.ahead == 0));

  // a ticket whose process is gone leaves the line
  edit_table(fixture, |table| {
    let (pid, _) = gone_process();
    table["queue"][0]["pid"] = Value::from(pid);
  });
  give_back(&context.git, &params, 2, "run-4").unwrap();
  let LendAnswer::Lent(late) = lend_to(&params, "run-7", None) else {
    panic!("the line is empty")
  };
  assert_eq!(late.n, 2);
  assert_eq!(table(fixture).queue, []);
}

/// The lend of `run` of the checkout `affinity` that asks for a pin of its lease
fn pin_to(params: &HostSlotsParams<'_>, run: &str, affinity: &str) -> LendAnswer {
  pin_of(params, run, affinity, "the lease agent-a")
}

/// The lend of `run` of the checkout `affinity` that asks for a pin of the lease `by`
fn pin_of(params: &HostSlotsParams<'_>, run: &str, affinity: &str, by: &str) -> LendAnswer {
  let pid = std::process::id();
  lend(
    params,
    &LendRequest {
      run,
      pid,
      process_started: process_started(pid),
      affinity: Some(affinity),
      pin: Some(by),
    },
  )
  .unwrap()
}

/// A volume with room for each new slot of a fill: no minimum and a reserve of one byte
/// Where no free space is measured (Windows) a fill adds no slot past `branchdeck.hostSlots` (1 here): true there, and
/// the test of a fill past it ends
fn fills_nothing_without_free_space(fixture: &Fixture, context: &LeaseContext, params: &HostSlotsParams<'_>) -> bool {
  if cfg!(unix) {
    return false;
  }
  assert!(fill(&context.git, params, None).unwrap().is_empty(), "no free space measured, no slot past hostSlots");
  assert_eq!(table(fixture).slots.len(), 1);
  true
}

fn room_for_slots(fixture: &Fixture) {
  git(&fixture.repo, &["config", "branchdeck.leaseMinFree", "0"]);
  git(&fixture.repo, &["config", "branchdeck.hostSlotReserve", "1"]);
}

/// The first run of a pin takes an idle slot and pins it; each later run of the pin waits for that slot alone, while
/// the runs of other checkouts take the other slots, and not the pinned one while a run of its pin waits for it, even
/// when it is the only idle slot; the waiting run says which run of its lease holds the slot, and gets it at its
/// give-back, ahead of runs that waited longer
#[test_log::test]
fn a_pin_keeps_one_slot_for_the_runs_of_its_lease_that_wait_for_it() {
  let host = Host::filled(2);
  let (fixture, context, params) = host.parts();

  let gate = lent(pin_to(&params, "gate", "checkout-a"));
  assert!(gate.pinned, "the first run of the pin pins its slot");
  let pin = table(fixture).slots.iter().find(|slot| slot.n == gate.n).and_then(|slot| slot.pin.clone()).expect("a pin");
  assert_eq!((pin.affinity.as_str(), pin.by.as_str()), ("checkout-a", "the lease agent-a"));
  let LendAnswer::Queued(focused) = pin_to(&params, "focused", "checkout-a") else {
    panic!("the run of the pin waits for its slot, never another one")
  };
  let wait = focused.pinned.expect("a wait for the slot of the pin");
  assert_eq!((wait.n, wait.holder.map(|(run, _)| run)), (gate.n, Some("gate".to_owned())));
  let other = lent(lend_to(&params, "other", Some("checkout-b")));
  assert_ne!(other.n, gate.n, "another checkout takes the other slot");
  assert!(!other.pinned);
  give_back(&context.git, &params, other.n, "other").unwrap();

  give_back(&context.git, &params, gate.n, "gate").unwrap();
  assert!(matches!(lend_to(&params, "stranger", Some("checkout-c")), LendAnswer::Lent(lend) if lend.n == other.n));
  let LendAnswer::Queued(behind) = lend_to(&params, "late", Some("checkout-d")) else {
    panic!("the idle pinned slot that a queued run of its pin waits for is no slot for another checkout")
  };
  assert_eq!((behind.ahead, behind.pinned), (0, None), "the run of the pin waits for nobody's slot");
  assert_eq!(
    behind.held,
    [HeldPin {
      n: gate.n,
      by: "the lease agent-a".to_owned(),
      why: PinHold::Awaited { run: "focused".to_owned() },
    }],
    "the run says why it takes no idle slot"
  );
  let again = lent(pin_to(&params, "focused", "checkout-a"));
  assert_eq!((again.n, again.pinned, again.choice), (gate.n, true, Some(SlotChoice::Affinity)));
  assert_eq!(table(fixture).pin_waits.len(), 0, "the run of the pin left its wait");
}

/// A pin lives 6 hours after its last run, then it is none; while it lives, a run of another checkout that finds no
/// idle unpinned slot takes its slot and the pin goes; the end of its lease unpins it at once; a run without a pin of
/// its lease, or one of a pin whose slot is gone, pins a slot anew
#[test_log::test]
fn a_pin_lapses_six_hours_after_its_last_run_and_the_end_of_its_lease_unpins_it() {
  let host = Host::filled(1);
  let (fixture, context, params) = host.parts();
  let first = lent(pin_to(&params, "gate", "checkout-a"));
  give_back(&context.git, &params, first.n, "gate").unwrap();
  let yielded = lent(lend_to(&params, "stranger", Some("checkout-b")));
  assert_eq!(
    (yielded.choice, yielded.pinned, yielded.yielded.map(|pin| pin.by)),
    (Some(SlotChoice::Yielded), false, Some("the lease agent-a".to_owned())),
    "a live pin yields its idle slot when no unpinned slot is idle"
  );
  give_back(&context.git, &params, yielded.n, "stranger").unwrap();
  assert_eq!(table(fixture).slots[0].pin, None, "the give-back of a run without a pin refreshes none");

  let again = lent(pin_to(&params, "gate-1", "checkout-a"));
  give_back(&context.git, &params, again.n, "gate-1").unwrap();
  edit_table(fixture, |table| {
    let last = table["slots"][0]["pin"]["last_ms"].as_u64().unwrap();
    table["slots"][0]["pin"]["last_ms"] = Value::from(last - 6 * 3_600_000);
  });
  let taken = lent(lend_to(&params, "stranger-1", Some("checkout-b")));
  assert_eq!((taken.pinned, taken.choice, taken.yielded), (false, Some(SlotChoice::Idle), None), "a lapsed pin is none");
  assert_eq!(table(fixture).slots[0].pin, None, "the lend took the lapsed pin away");
  give_back(&context.git, &params, taken.n, "stranger-1").unwrap();

  let pinned = lent(pin_to(&params, "gate-2", "checkout-a"));
  assert!(pinned.pinned);
  give_back(&context.git, &params, pinned.n, "gate-2").unwrap();
  assert_eq!(unpin(&params, "checkout-a").unwrap(), Some(pinned.n));
  assert_eq!(unpin(&params, "checkout-a").unwrap(), None, "a second unpin finds none");
  assert!(
    matches!(lend_to(&params, "stranger-2", Some("checkout-b")), LendAnswer::Lent(lend) if lend.choice != Some(SlotChoice::Yielded)),
    "the slot is the pool's again"
  );
}

/// A run that waits for the slot of its pin and finds the pin gone at its next ask (its lease ended) leaves its wait:
/// it waits for a slot of the pool, names no pinned slot, and counts as a run ahead of the runs behind it, so the slot
/// given back goes to it first and it pins it anew
#[test_log::test]
fn a_run_whose_pin_went_while_it_waited_leaves_its_wait_and_counts_as_a_run_ahead() {
  let host = Host::filled(2);
  let (fixture, context, params) = host.parts();
  let gate = lent(pin_to(&params, "gate", "checkout-a"));
  assert!(matches!(pin_to(&params, "focused", "checkout-a"), LendAnswer::Queued(queued) if queued.pinned.is_some()));
  let other = lent(lend_to(&params, "o-1", Some("checkout-o")));
  assert_eq!(unpin(&params, "checkout-a").unwrap(), Some(gate.n));

  let LendAnswer::Queued(focused) = pin_to(&params, "focused", "checkout-a") else {
    panic!("no slot is idle")
  };
  assert_eq!((focused.ahead, focused.pinned), (0, None), "a wait for a pin that went is over");
  assert_eq!(table(fixture).pin_waits.len(), 0, "the run left its wait");
  let LendAnswer::Queued(late) = lend_to(&params, "late", Some("checkout-d")) else {
    panic!("no slot is idle")
  };
  assert_eq!(late.ahead, 1, "the run that waited for its pin now waits for a slot of the pool, ahead");

  give_back(&context.git, &params, gate.n, "gate").unwrap();
  assert!(matches!(lend_to(&params, "late", Some("checkout-d")), LendAnswer::Queued(queued) if queued.ahead == 1));
  let again = lent(pin_to(&params, "focused", "checkout-a"));
  assert_eq!((again.n, again.pinned), (gate.n, true), "it pins the slot anew");
  give_back(&context.git, &params, other.n, "o-1").unwrap();
}

/// Moves the last run of the pin of slot `n` `ago_ms` into the past
fn age_pin(fixture: &Fixture, n: u32, ago_ms: u64) {
  edit_table(fixture, |table| {
    let slots = table["slots"].as_array_mut().unwrap();
    let slot = slots.iter_mut().find(|slot| slot["n"] == n).unwrap();
    let last = slot["pin"]["last_ms"].as_u64().unwrap();
    slot["pin"]["last_ms"] = Value::from(last - ago_ms);
  });
}

/// A pin is a preference: a run of another checkout takes an idle unpinned slot first, and with none left the idle
/// pinned slot whose pin was used longest ago, which loses its pin. A pinning run pins it to its own lease, a run that
/// pins nothing leaves it unpinned, and its give-back refreshes no pin; the next run of the lease that lost its pin
/// takes another slot, cold, and pins it
#[test_log::test]
fn a_run_of_another_checkout_takes_the_idle_pin_used_longest_ago_once_no_unpinned_slot_is_idle() {
  let host = Host::filled(3);
  let (fixture, context, params) = host.parts();
  let a = lent(pin_of(&params, "a-1", "checkout-a", "the lease agent-a"));
  give_back(&context.git, &params, a.n, "a-1").unwrap();
  let b = lent(pin_of(&params, "b-1", "checkout-b", "the lease agent-b"));
  assert_ne!(b.n, a.n, "a pin of another lease is no idle unpinned slot");
  give_back(&context.git, &params, b.n, "b-1").unwrap();
  let unpinned = lent(lend_to(&params, "u-1", Some("checkout-u")));
  assert_eq!((unpinned.choice, unpinned.yielded), (Some(SlotChoice::Idle), None), "an idle unpinned slot first");
  assert!(unpinned.n != a.n && unpinned.n != b.n);
  age_pin(fixture, a.n, 3_600_000);
  age_pin(fixture, b.n, 60_000);

  let c = lent(pin_of(&params, "c-1", "checkout-c", "the lease agent-c"));
  assert_eq!((c.n, c.choice, c.pinned, c.missed), (a.n, Some(SlotChoice::Yielded), true, Some(SlotMiss::NoSlot)));
  let taken = c.yielded.expect("the pin it took");
  assert_eq!((taken.by.as_str(), taken.affinity.as_str()), ("the lease agent-a", "checkout-a"));
  assert!(taken.idle_ms >= 3_600_000, "{taken:?}");
  let pin = table(fixture).slots.iter().find(|slot| slot.n == a.n).and_then(|slot| slot.pin.clone()).expect("a pin");
  assert_eq!(
    (pin.affinity.as_str(), pin.by.as_str(), pin.since_ms),
    ("checkout-c", "the lease agent-c", pin.last_ms),
    "the pin of its own lease, not the old one refreshed"
  );

  let n = lent(lend_to(&params, "n-1", Some("checkout-n")));
  assert_eq!((n.n, n.choice, n.pinned), (b.n, Some(SlotChoice::Yielded), false));
  give_back(&context.git, &params, n.n, "n-1").unwrap();
  assert_eq!(
    table(fixture).slots.iter().find(|slot| slot.n == b.n).and_then(|slot| slot.pin.clone()),
    None,
    "a run that pins nothing leaves the slot unpinned, and its give-back refreshes no pin"
  );

  let cold = lent(pin_of(&params, "a-2", "checkout-a", "the lease agent-a"));
  assert_eq!(
    (cold.n, cold.choice, cold.pinned, cold.missed),
    (b.n, Some(SlotChoice::Idle), true, Some(SlotMiss::NoSlot)),
    "the lease that lost its pin pins another slot, cold"
  );
}

/// A lent pinned slot never yields; nor does the pin of the lease of a run that asked for no pin, which says why it
/// waits and, ahead in the queue, holds back the run behind it until a slot is given back; two waiting runs take two
/// idle pins in the order of the queue
#[test_log::test]
fn a_pinned_slot_yields_to_no_run_while_lent_or_to_a_run_of_its_own_lease() {
  let host = Host::filled(2);
  let (_, context, params) = host.parts();
  let a = lent(pin_of(&params, "a-1", "checkout-a", "the lease agent-a"));
  let other = lent(lend_to(&params, "o-1", Some("checkout-o")));
  let LendAnswer::Queued(waits) = lend_to(&params, "s-1", Some("checkout-s")) else {
    panic!("a lent pinned slot never yields")
  };
  assert_eq!((waits.ahead, waits.held), (0, Vec::new()));
  give_back_run(&context.git, &params, "s-1").unwrap();

  give_back(&context.git, &params, a.n, "a-1").unwrap();
  let LendAnswer::Queued(own) = lend_to(&params, "a-nopin", Some("checkout-a")) else {
    panic!("a run of the lease without a pin runs in another slot than its pin")
  };
  assert_eq!(
    own.held,
    [HeldPin {
      n: a.n,
      by: "the lease agent-a".to_owned(),
      why: PinHold::OwnLease,
    }]
  );
  let LendAnswer::Queued(behind) = lend_to(&params, "t-1", Some("checkout-t")) else {
    panic!("the run ahead counts as one that could take the idle pin")
  };
  assert_eq!(behind.ahead, 1, "held back by the run of the lease of the pin ahead of it");
  give_back(&context.git, &params, other.n, "o-1").unwrap();
  assert!(matches!(lend_to(&params, "a-nopin", Some("checkout-a")), LendAnswer::Lent(lend) if lend.n == other.n));
  assert!(matches!(lend_to(&params, "t-1", Some("checkout-t")), LendAnswer::Lent(lend) if lend.n == a.n && lend.choice == Some(SlotChoice::Yielded)));
  give_back(&context.git, &params, other.n, "a-nopin").unwrap();
  give_back(&context.git, &params, a.n, "t-1").unwrap();

  // two pins, both lent: two runs wait, and take the idle pins one after the other in the order of the queue
  let x = lent(pin_of(&params, "x-1", "checkout-x", "the lease agent-x"));
  let y = lent(pin_of(&params, "y-1", "checkout-y", "the lease agent-y"));
  assert!(matches!(lend_to(&params, "r-1", Some("checkout-r")), LendAnswer::Queued(queued) if queued.ahead == 0));
  assert!(matches!(lend_to(&params, "r-2", Some("checkout-r2")), LendAnswer::Queued(queued) if queued.ahead == 1));
  give_back(&context.git, &params, x.n, "x-1").unwrap();
  assert!(
    matches!(lend_to(&params, "r-2", Some("checkout-r2")), LendAnswer::Queued(queued) if queued.ahead == 1),
    "one idle pin, and a run ahead that takes it"
  );
  assert!(matches!(lend_to(&params, "r-1", Some("checkout-r")), LendAnswer::Lent(lend) if lend.n == x.n && lend.choice == Some(SlotChoice::Yielded)));
  give_back(&context.git, &params, y.n, "y-1").unwrap();
  assert!(matches!(lend_to(&params, "r-2", Some("checkout-r2")), LendAnswer::Lent(lend) if lend.n == y.n && lend.choice == Some(SlotChoice::Yielded)));
}

/// The idle clean never touches the slot of a live pin, and cleans it once the pin lapsed
#[test_log::test]
fn the_idle_clean_keeps_the_slot_of_a_live_pin_hot() {
  let host = Host::filled(1);
  let (fixture, context, params) = host.parts();
  git(&fixture.repo, &["config", "branchdeck.leaseMinFree", "0"]);
  let slot = lent(pin_to(&params, "gate", "checkout-a"));
  let cache = Path::new(&slot.path).join("out/cache");
  std::fs::create_dir_all(cache.parent().unwrap()).unwrap();
  std::fs::write(&cache, "x\n").unwrap();
  give_back(&context.git, &params, slot.n, "gate").unwrap();
  let returned = table(fixture).slots[0].returned.expect("a give-back records when");
  let hour = 3_600_000;
  assert!(
    clean_idle_slots(&context.git, &params, returned + 5 * hour + 59 * 60_000).unwrap().is_empty(),
    "the pin lives"
  );
  git(&fixture.repo, &["config", "branchdeck.hostSlotIdleClean", "1h"]);
  assert!(
    clean_idle_slots(&context.git, &params, returned + 2 * hour).unwrap().is_empty(),
    "a live pin, whatever the idle clean"
  );
  assert!(cache.exists());
  assert_eq!(clean_idle_slots(&context.git, &params, returned + 6 * hour).unwrap().len(), 1, "the pin lapsed");
  assert!(!cache.exists());
}

/// A relief takes the slot of a live pin after every other idle slot, and only below half of the minimum free space: a
/// volume a little below the minimum keeps the warm tree of the series and cleans the unpinned slot
#[test_log::test]
fn a_relief_takes_the_slot_of_a_live_pin_last_and_only_below_half_of_the_minimum() {
  let host = Host::filled(2);
  let (_, context, params) = host.parts();
  let pinned = lent(pin_to(&params, "gate", "checkout-a"));
  give_back(&context.git, &params, pinned.n, "gate").unwrap();
  std::thread::sleep(Duration::from_millis(5));
  let plain = lent(lend_to(&params, "other", Some("checkout-b")));
  give_back(&context.git, &params, plain.n, "other").unwrap();
  let relieved = |free: u64| {
    relieve_host_slots(&context.git, &params, (None, &ReliefRound::default()), 1000, &|_| Some(free))
      .unwrap()
      .map_or_else(Vec::new, |relieved| relieved.host_slots.iter().map(|slot| slot.n).collect::<Vec<u32>>())
  };
  assert_eq!(relieved(700), [plain.n], "below the minimum, above its half: the pinned slot stays warm");
  assert_eq!(relieved(400), [plain.n, pinned.n], "below half: the pinned slot goes too, after the unpinned one");
}

/// The relief of every pool of a volume (`relieve_across`) takes the idle host slot used longest ago first, whatever its
/// repository: the pool that comes first in the list loses its slot only when it is the colder one
#[test_log::test]
fn a_relief_across_the_pools_takes_the_coldest_slot_first_whatever_its_repository() {
  let (first, second) = (Host::filled(1), Host::filled(1));
  let order = |older: &Host, newer: &Host| {
    for host in [older, newer] {
      let (_, context, params) = host.parts();
      let slot = lent(lend_to(&params, "run", None));
      give_back(&context.git, &params, slot.n, "run").unwrap();
      std::thread::sleep(Duration::from_millis(5));
    }
    for host in [first.parts().0, second.parts().0] {
      git(&host.repo, &["config", "branchdeck.leaseMinFree", "1000"]);
    }
    let pools = [first.parts(), second.parts()].map(|(_, context, params)| HostPool { git: &context.git, params });
    relieve_across(&pools, &|_| Some(0)).unwrap().slots.iter().map(|(index, _)| *index).collect::<Vec<usize>>()
  };
  assert_eq!(order(&second, &first), [1, 0], "the slot of the second pool was used longer ago");
  assert_eq!(order(&first, &second), [0, 1]);
}

/// The relief of every pool keeps the slot of a live pin of one pool warm above half of the minimum, though it was used
/// longer ago than the unpinned slot of another pool, and takes it below half, after that one; each relieved slot names
/// the rule that took it
#[test_log::test]
fn a_relief_across_the_pools_takes_a_pinned_slot_last_and_only_below_half_and_names_each_rule() {
  let (first, second) = (Host::filled(1), Host::filled(1));
  {
    let (fixture, context, params) = first.parts();
    let slot = lent(pin_to(&params, "gate", "checkout-a"));
    give_back(&context.git, &params, slot.n, "gate").unwrap();
    git(&fixture.repo, &["config", "branchdeck.leaseMinFree", "1000"]);
  }
  std::thread::sleep(Duration::from_millis(5));
  {
    let (fixture, context, params) = second.parts();
    let slot = lent(lend_to(&params, "run", None));
    give_back(&context.git, &params, slot.n, "run").unwrap();
    git(&fixture.repo, &["config", "branchdeck.leaseMinFree", "1000"]);
  }
  let relieved = |free: u64| {
    let pools = [first.parts(), second.parts()].map(|(_, context, params)| HostPool { git: &context.git, params });
    relieve_across(&pools, &|_| Some(free))
      .unwrap()
      .slots
      .iter()
      .map(|(index, slot)| (*index, slot.rule))
      .collect::<Vec<(usize, ReliefRule)>>()
  };
  assert_eq!(relieved(700), [(1, ReliefRule::Coldest)], "the pinned slot of the first pool stays warm");
  assert_eq!(relieved(400), [(1, ReliefRule::Coldest), (0, ReliefRule::PinnedBelowHalf)]);
}

/// A fill keeps a slot for each live pin and one unpinned slot beside them, past `branchdeck.hostSlots` up to
/// `branchdeck.hostSlotsMax`, and only while the volume has room for each new one beside `branchdeck.leaseMinFree`
/// (`branchdeck.hostSlotReserve` each). Where no free space is measured (Windows) the volume has no room it can tell,
/// and a fill adds none past `branchdeck.hostSlots`
#[test_log::test]
fn a_fill_keeps_a_slot_for_each_pin_and_one_beside_them_up_to_the_max_while_the_volume_has_room() {
  let host = Host::filled(1);
  let (fixture, context, params) = host.parts();
  room_for_slots(fixture);
  let count = || table(fixture).slots.len();
  assert!(fill(&context.git, &params, None).unwrap().is_empty(), "no pin, no slot past hostSlots");
  let a = lent(pin_to(&params, "a", "checkout-a"));
  assert!(fill(&context.git, &params, None).unwrap().is_empty(), "without hostSlotsMax, none past hostSlots");
  git(&fixture.repo, &["config", "branchdeck.hostSlotsMax", "3"]);
  if fills_nothing_without_free_space(fixture, context, &params) {
    return;
  }
  assert_eq!(fill(&context.git, &params, None).unwrap().len(), 1, "a pin and one slot beside it");
  assert_eq!(count(), 2);
  let b = lent(pin_of(&params, "b", "checkout-b", "the lease agent-b"));
  assert_ne!(a.n, b.n);
  assert_eq!(fill(&context.git, &params, None).unwrap().len(), 1, "two pins and one beside them");
  assert_eq!(count(), 3);
  let c = lent(pin_of(&params, "c", "checkout-c", "the lease agent-c"));
  assert!(c.pinned);
  assert!(fill(&context.git, &params, None).unwrap().is_empty(), "at hostSlotsMax");
  for (n, run) in [(a.n, "a"), (b.n, "b"), (c.n, "c")] {
    give_back(&context.git, &params, n, run).unwrap();
  }
  git(&fixture.repo, &["config", "branchdeck.hostSlotsMax", "5"]);
  git(&fixture.repo, &["config", "branchdeck.hostSlotReserve", "1P"]);
  assert!(fill(&context.git, &params, None).unwrap().is_empty(), "no room on the volume for a new slot");
}

/// The limit of a shrink caps the count of a fill, and does not switch the pins off: under a limit above
/// `branchdeck.hostSlots` a fill still keeps a slot for a pin and one beside it, up to the limit and not past it; where
/// no free space is measured (Windows), none past `branchdeck.hostSlots`
#[test_log::test]
fn a_fill_under_the_limit_of_a_shrink_keeps_a_slot_for_each_pin_up_to_the_limit() {
  let host = Host::filled(1);
  let (fixture, context, params) = host.parts();
  room_for_slots(fixture);
  git(&fixture.repo, &["config", "branchdeck.hostSlotsMax", "3"]);
  set_limit(&params, Some(2)).unwrap();
  let count = || table(fixture).slots.len();
  let a = lent(pin_to(&params, "a", "checkout-a"));
  if fills_nothing_without_free_space(fixture, context, &params) {
    return;
  }
  assert_eq!(fill(&context.git, &params, None).unwrap().len(), 1, "a pin and one slot beside it, within the limit");
  assert_eq!(count(), 2);
  let b = lent(pin_of(&params, "b", "checkout-b", "the lease agent-b"));
  assert!(b.pinned);
  assert!(fill(&context.git, &params, None).unwrap().is_empty(), "two pins want 3, and the limit keeps 2");
  assert_eq!(count(), 2);
  for (n, run) in [(a.n, "a"), (b.n, "b")] {
    give_back(&context.git, &params, n, run).unwrap();
  }
}

/// Each lend says how it chose its slot, as it happened: the slot no run used is another idle slot, a run after a wait
/// in the queue gets the slot of its affinity when that one comes free, a run at once the slot its affinity used last,
/// a run of another affinity after a wait another idle slot, and a repeat of a lend does not know
#[test_log::test]
fn a_lend_says_whether_it_got_the_slot_of_its_affinity_and_whether_it_waited() {
  let host = Host::filled(1);
  let (_, context, params) = host.parts();
  let choice = |lend: &Lend| (lend.n, lend.choice, lend.waited);

  let first = lent(lend_to(&params, "run-1", Some("checkout-a")));
  assert_eq!(choice(&first), (1, Some(SlotChoice::Idle), false), "no run used the slot");
  assert!(matches!(lend_to(&params, "run-2", Some("checkout-a")), LendAnswer::Queued(_)));
  give_back(&context.git, &params, 1, "run-1").unwrap();
  let after_wait = lent(lend_to(&params, "run-2", Some("checkout-a")));
  assert_eq!(choice(&after_wait), (1, Some(SlotChoice::Affinity), true));
  give_back(&context.git, &params, 1, "run-2").unwrap();
  let at_once = lent(lend_to(&params, "run-3", Some("checkout-a")));
  assert_eq!(choice(&at_once), (1, Some(SlotChoice::Affinity), false));
  assert!(matches!(lend_to(&params, "run-4", Some("checkout-b")), LendAnswer::Queued(_)));
  give_back(&context.git, &params, 1, "run-3").unwrap();
  let other = lent(lend_to(&params, "run-4", Some("checkout-b")));
  assert_eq!(choice(&other), (1, Some(SlotChoice::Idle), true), "checkout-a used the slot last");
  assert_eq!(choice(&lent(lend_to(&params, "run-4", Some("checkout-b")))), (1, None, false), "a repeat");
}

/// With two idle slots the lend takes the slot whose last lend had the affinity of the run, though the other one waited
/// idle longer, and a run of a new affinity the slot idle longest, though another affinity used the other one later
#[test_log::test]
fn a_lend_names_the_slot_of_its_affinity_over_one_idle_longer_and_else_the_one_idle_longest() {
  let host = Host::filled(2);
  let (_, context, params) = host.parts();
  let choice = |lend: &Lend| (lend.n, lend.choice, lend.waited, lend.cleaned);

  assert_eq!(choice(&lent(lend_to(&params, "run-1", Some("checkout-a")))), (1, Some(SlotChoice::Idle), false, false));
  give_back(&context.git, &params, 1, "run-1").unwrap();
  assert_eq!(
    choice(&lent(lend_to(&params, "run-2", Some("checkout-b")))),
    (2, Some(SlotChoice::Idle), false, false),
    "never used"
  );
  give_back(&context.git, &params, 2, "run-2").unwrap();
  assert_eq!(
    choice(&lent(lend_to(&params, "run-3", Some("checkout-b")))),
    (2, Some(SlotChoice::Affinity), false, false),
    "slot 1 waited idle longer"
  );
  give_back(&context.git, &params, 2, "run-3").unwrap();
  assert_eq!(
    choice(&lent(lend_to(&params, "run-4", Some("checkout-c")))),
    (1, Some(SlotChoice::Idle), false, false),
    "slot 1 waited idle longest, slot 2 is of checkout-b"
  );
}

/// A clean of the slot since its last run keeps its affinity, so the lend still chooses it, and says that its files were
/// cleaned, whichever clean it was: one by hand, the clean after a run once one is due, the idle clean, a relief; the
/// next run of the affinity after a plain give-back finds them warm again. A table whose give-back wrote no `returned` (a build
/// before it) tells it by the time of the clean against the last lend
#[test_log::test]
fn a_lend_of_the_slot_of_its_affinity_says_whether_a_clean_came_since_its_last_run() {
  let host = Host::filled(1);
  let (fixture, context, params) = host.parts();
  // no minimum free space of the host's own config makes a give-back clean the slot
  git(&fixture.repo, &["config", "branchdeck.leaseMinFree", "0"]);
  let choice = |lend: &Lend| (lend.choice, lend.cleaned);
  let run = |name: &str| {
    let lend = lent(lend_to(&params, name, Some("checkout-a")));
    give_back(&context.git, &params, 1, name).unwrap();
    choice(&lend)
  };
  let next = |name: &str| choice(&lent(lend_to(&params, name, Some("checkout-a"))));

  run("run-1");
  clean_slot(&context.git, &params, 1, CleanOverrides::default()).unwrap();
  assert_eq!(run("run-2"), (Some(SlotChoice::Affinity), true), "a clean by hand");
  assert_eq!(run("run-3"), (Some(SlotChoice::Affinity), false), "a plain give-back");

  edit_table(fixture, |table| table["slots"][0]["runs_since_clean"] = Value::from(49));
  run("run-4");
  assert_eq!(table(fixture).slots[0].runs_since_clean, 0, "the give-back of the 50th run cleaned the slot");
  assert_eq!(run("run-5"), (Some(SlotChoice::Affinity), true), "the clean after a run");

  let returned = table(fixture).slots[0].returned.expect("a give-back records when");
  assert_eq!(clean_idle_slots(&context.git, &params, returned + 7 * 3_600_000).unwrap().len(), 1);
  assert_eq!(run("run-6"), (Some(SlotChoice::Affinity), true), "the idle clean");

  // below a minimum free space that no relief reaches, the keeper relieves every idle slot
  let relieved = relieve_host_slots(&context.git, &params, (None, &ReliefRound::default()), 1000, &|_| Some(0))
    .unwrap()
    .expect("a relief below the minimum");
  assert_eq!(relieved.host_slots.iter().map(|slot| slot.n).collect::<Vec<_>>(), [1]);
  assert_eq!(run("run-relieved"), (Some(SlotChoice::Affinity), true), "the relief");

  // a give-back of a build before `returned`: the clean of the second of the last lend counts, an earlier one does not
  let used = table(fixture).slots[0].used.expect("a lend");
  edit_table(fixture, |table| {
    table["slots"][0].as_object_mut().unwrap().remove("returned");
    table["slots"][0]["cleaned_at"] = Value::from(used / 1000);
  });
  assert_eq!(run("run-7"), (Some(SlotChoice::Affinity), true), "no `returned`, a clean after the last lend");
  let used = table(fixture).slots[0].used.expect("a lend");
  edit_table(fixture, |table| {
    table["slots"][0].as_object_mut().unwrap().remove("returned");
    table["slots"][0]["cleaned_at"] = Value::from(used / 1000 - 1);
  });
  assert_eq!(next("run-8"), (Some(SlotChoice::Affinity), false), "no `returned`, the clean before the last lend");
}

/// A lend that finds no idle slot of its affinity says why, as the table shows it: no slot had the affinity last, a slot
/// of it is lent to another run of the same checkout, or a slot of it is not ready (here in quarantine)
#[test_log::test]
fn a_lend_that_misses_the_slot_of_its_affinity_says_why() {
  let host = Host::filled(2);
  let (fixture, context, params) = host.parts();
  let missed = |lend: Lend| (lend.n, lend.choice, lend.missed);

  assert_eq!(
    missed(lent(lend_to(&params, "run-1", Some("checkout-a")))),
    (1, Some(SlotChoice::Idle), Some(SlotMiss::NoSlot))
  );
  assert_eq!(
    missed(lent(lend_to(&params, "run-2", Some("checkout-a")))),
    (2, Some(SlotChoice::Idle), Some(SlotMiss::Lent))
  );
  give_back(&context.git, &params, 1, "run-1").unwrap();
  give_back(&context.git, &params, 2, "run-2").unwrap();
  edit_table(fixture, |table| {
    table["slots"][1]["affinity"] = Value::from("checkout-c");
    table["slots"][1]["state"] = json!({"kind": "quarantined", "processes": []});
  });
  assert_eq!(
    missed(lent(lend_to(&params, "run-3", Some("checkout-c")))),
    (1, Some(SlotChoice::Idle), Some(SlotMiss::Unavailable))
  );
  give_back(&context.git, &params, 1, "run-3").unwrap();
  assert_eq!(
    missed(lent(lend_to(&params, "run-4", Some("checkout-b")))),
    (1, Some(SlotChoice::Idle), Some(SlotMiss::NoSlot))
  );
  assert_eq!(lent(lend_to(&params, "run-4", Some("checkout-b"))).missed, None, "a repeat");
}

/// A give-back discards the changes of the run, untracked files too, and keeps the ignored ones; a lend whose process is
/// gone is not lent again until `reclaim` gave it back
#[test_log::test]
fn an_abandoned_lend_is_given_back_by_reclaim_before_another_run_gets_the_slot() {
  let host = Host::filled(1);
  let (_, context, params) = host.parts();
  let slot = lend_to_gone(&params, "run-1");
  let path = Path::new(&slot.path);
  std::fs::write(path.join("a.txt"), "changed\n").unwrap();
  std::fs::write(path.join("untracked.txt"), "x\n").unwrap();
  std::fs::create_dir_all(path.join("out")).unwrap();
  std::fs::write(path.join("out/keep"), "warm\n").unwrap();

  assert!(matches!(lend_to(&params, "run-2", None), LendAnswer::Queued(_)), "an abandoned lend is not lent again");
  let reclaimed = reclaim(&context.git, &params).unwrap();
  assert_eq!(
    reclaimed.iter().map(|done| (done.n, done.action, done.error.clone())).collect::<Vec<_>>(),
    [(1, ReclaimAction::GaveBack, None)]
  );
  assert_eq!(slot_git(&slot.path, &["status", "--porcelain"]), "");
  assert!(path.join("out/keep").exists(), "the ignored files stay as the warm cache");
  let next = lent(lend_to(&params, "run-2", None));
  assert_eq!((next.n, next.generation), (1, 1), "the give-back discarded changes: a new generation of the files");
}

/// A process that the run started in its slot is stopped by the give-back; a process older than the lend is never
/// signalled, also one that started in the millisecond of the lend: it quarantines the slot, no run gets it, and
/// `reclaim` ends the quarantine once the process is gone
#[cfg(unix)]
#[test_log::test]
fn the_give_back_stops_the_processes_of_the_run_and_quarantines_the_slot_for_an_older_one() {
  let host = Host::filled(1);
  let (fixture, context, params) = host.parts();

  let slot = lent(lend_to(&params, "run-1", None));
  // the lend a moment earlier: on Linux the start of a process is known to the second
  edit_table(fixture, |table| {
    let since = table["slots"][0]["state"]["since_ms"].as_u64().unwrap();
    table["slots"][0]["state"]["since_ms"] = Value::from(since - 5000);
  });
  let mut runs = busy_in(&slot.path);
  let pid = runs.id();
  let reaped = std::thread::spawn(move || runs.wait().unwrap());
  let gave_back = give_back(&context.git, &params, 1, "run-1").unwrap();
  assert!(!reaped.join().unwrap().success(), "the process of the run was stopped");
  assert_eq!(
    (gave_back.stopped.iter().map(|process| process.pid).collect::<Vec<_>>(), gave_back.quarantined),
    (vec![pid], vec![])
  );
  assert_eq!(state_of(fixture, 1), HostState::Idle);

  let mut older = busy_in(&slot.path);
  lent(lend_to(&params, "run-2", None));
  // the lend in the millisecond the process started, after it: the lend is known to the millisecond (`since_ms`), so
  // the process seems to have started after it
  let started = ProcessScan::scan()
    .inside(Path::new(&slot.path))
    .iter()
    .find(|process| process.pid == older.id())
    .and_then(|process| process.started_at())
    .expect("the process works in the slot");
  let started_ms = u64::try_from(started.duration_since(UNIX_EPOCH).unwrap().as_millis()).unwrap();
  edit_table(fixture, |table| table["slots"][0]["state"]["since_ms"] = Value::from(started_ms));
  let gave_back = give_back(&context.git, &params, 1, "run-2").unwrap();
  assert_eq!(gave_back.quarantined.iter().map(|process| process.pid).collect::<Vec<_>>(), [older.id()]);
  assert_eq!(older.try_wait().unwrap(), None, "an older process is never signalled");
  let LendAnswer::Queued(waiting) = lend_to(&params, "run-3", None) else {
    panic!("the slot is in quarantine")
  };
  assert_eq!(
    waiting.quarantined.iter().map(|(n, processes)| (*n, processes[0].pid)).collect::<Vec<_>>(),
    [(1, older.id())]
  );
  assert!(reclaim(&context.git, &params).unwrap().is_empty(), "the process still works in it");

  older.kill().unwrap();
  older.wait().unwrap();
  let reclaimed = reclaim(&context.git, &params).unwrap();
  assert_eq!(
    reclaimed.iter().map(|done| (done.n, done.action, done.error.clone())).collect::<Vec<_>>(),
    [(1, ReclaimAction::Requarantined, None)]
  );
  assert_eq!(lent(lend_to(&params, "run-3", None)).n, 1);
}

/// The fsmonitor daemon of a worktree, stopped when the test ends
#[cfg(target_os = "macos")]
struct FsmonitorDaemon(String);

#[cfg(target_os = "macos")]
impl FsmonitorDaemon {
  /// Start it in `dir` without `HOME`, so it keeps `dir` as its working directory, in a process group of its own, so
  /// it is no process of the session that runs bd, and without the pipes of the test: the daemon inherits them, and
  /// nextest fails a test whose handles a process still holds after it ended (`LEAK-FAIL`), as the daemon may while
  /// its `stop` finishes
  fn start(dir: &str) -> Self {
    use std::os::unix::process::CommandExt;
    let status = test_utils::git_test_utils::git_command()
      .args(["fsmonitor--daemon", "start"])
      .current_dir(dir)
      .env_remove("HOME")
      .process_group(0)
      .stdin(std::process::Stdio::null())
      .stdout(std::process::Stdio::null())
      .stderr(std::process::Stdio::null())
      .status()
      .unwrap();
    assert!(status.success(), "git fsmonitor--daemon start in {dir}: {status}");
    Self(dir.to_string())
  }

  fn git(&self, subcommand: &str) -> bool {
    test_utils::git_test_utils::git_command()
      .args(["fsmonitor--daemon", subcommand])
      .current_dir(&self.0)
      .stdout(std::process::Stdio::null())
      .status()
      .is_ok_and(|status| status.success())
  }
}

#[cfg(target_os = "macos")]
impl Drop for FsmonitorDaemon {
  fn drop(&mut self) {
    self.git("stop");
  }
}

/// The traces of every git of this process from `start` on, for the message of an assertion that fails only now and then:
/// `GIT_TRACE_FSMONITOR` (the queries of the clients, the cookies, batches and answers of the daemon) into one file,
/// `GIT_TRACE2_PERF` into a file per git process. Read only when the assertion fails
#[cfg(target_os = "macos")]
struct GitTraces {
  dir: tempfile::TempDir,
  _env: test_utils::env_vars::EnvVars,
}

#[cfg(target_os = "macos")]
impl GitTraces {
  fn start() -> Self {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("perf")).unwrap();
    let env = test_utils::env_vars::EnvVars::set(&[
      ("GIT_TRACE_FSMONITOR", dir.path().join("fsmonitor.txt").into_os_string()),
      ("GIT_TRACE2_PERF", dir.path().join("perf").into_os_string()),
    ]);
    Self { dir, _env: env }
  }

  /// The files of the slot at `path` before a step, and every trace so far
  fn evidence(&self, files: &[String]) -> String {
    let mut perf: Vec<PathBuf> = std::fs::read_dir(self.dir.path().join("perf")).unwrap().map(|entry| entry.unwrap().path()).collect();
    perf.sort();
    let mut text = format!("the files of the slot before the give-back: {files:?}\n--- GIT_TRACE_FSMONITOR\n");
    text.push_str(&std::fs::read_to_string(self.dir.path().join("fsmonitor.txt")).unwrap_or_default());
    for file in perf {
      text.push_str("--- GIT_TRACE2_PERF ");
      text.push_str(&file.display().to_string());
      text.push('\n');
      text.push_str(&std::fs::read_to_string(&file).unwrap_or_default());
    }
    text
  }
}

/// The names of the files at the top of the slot at `path`, sorted
#[cfg(target_os = "macos")]
fn top_files(path: &Path) -> Vec<String> {
  let mut files: Vec<String> = std::fs::read_dir(path)
    .unwrap()
    .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
    .collect();
  files.sort();
  files
}

/// With the repository's `core.fsmonitor`, git's fsmonitor daemon of a host slot outlives the give-back, also when it
/// started after the lend with its working directory in the slot: it is no process of the run, so the slot is idle
/// again, not in quarantine. The `status` of the next give-back asks the daemon and still finds the changes of its run.
/// Under load it failed twice (2026-10-31): the second give-back named again the `untracked.txt` the first one deleted,
/// in about 1,100 runs since never. Its assertions carry the traces of git (`GitTraces`), so the next failure tells
/// whether the file was still there or the untracked cache named a deleted one
#[cfg(target_os = "macos")]
#[test_log::test]
fn the_fsmonitor_daemon_of_a_host_slot_outlives_the_give_back_and_the_changes_of_a_run_are_still_found() {
  let host = Host::filled(1);
  let (fixture, context, params) = host.parts();
  let traces = GitTraces::start();
  git(&fixture.repo, &["config", "core.fsmonitor", "true"]);
  git(&fixture.repo, &["config", "core.untrackedCache", "true"]);

  let slot = lent(lend_to(&params, "run-1", None));
  let daemon = FsmonitorDaemon::start(&slot.path);
  let ProcessScan::Done { processes, .. } = ProcessScan::scan() else {
    panic!("macOS has a process scan")
  };
  let canonical_slot = std::fs::canonicalize(&slot.path).unwrap();
  assert!(
    processes
      .iter()
      .any(|process| { process.argv.iter().any(|arg| arg == "fsmonitor--daemon") && process.cwd.as_ref().is_some_and(|cwd| cwd.starts_with(&canonical_slot)) }),
    "the daemon works in the slot"
  );
  let path = Path::new(&slot.path);
  std::fs::write(path.join("a.txt"), "changed\n").unwrap();
  std::fs::write(path.join("untracked.txt"), "x\n").unwrap();
  let files = top_files(path);
  let gave_back = give_back(&context.git, &params, 1, "run-1").unwrap();
  let mut discarded = gave_back.discarded.clone();
  discarded.sort();
  assert_eq!(
    (gave_back.stopped.len(), gave_back.quarantined.len(), discarded),
    (0, 0, vec!["a.txt".to_string(), "untracked.txt".to_string()]),
    "{}",
    traces.evidence(&files)
  );
  assert_eq!(state_of(fixture, 1), HostState::Idle);
  assert!(daemon.git("status"), "the give-back leaves the daemon");

  lent(lend_to(&params, "run-2", None));
  std::fs::write(path.join("a.txt"), "changed again\n").unwrap();
  let files = top_files(path);
  let gave_back = give_back(&context.git, &params, 1, "run-2").unwrap();
  assert_eq!(gave_back.discarded, ["a.txt"], "{}", traces.evidence(&files));
  assert_eq!(slot_git(&slot.path, &["-c", "core.fsmonitor=false", "status", "--porcelain"]), "");
  assert!(daemon.git("status"));
}

/// With `branchdeck.hostSlotMaxSize`, a give-back cleans the slot when the rules would free more than it; without it,
/// after 50 runs, or when the volume has less than `branchdeck.leaseMinFree`. `brd lease clean --host` cleans the idle
/// host slots now, `--dry-run` only measures, and a lent one is skipped
#[test_log::test]
fn a_host_slot_is_cleaned_by_size_by_free_space_and_after_fifty_runs() {
  let host = Host::filled(1);
  let (fixture, context, params) = host.parts();
  let run = |name: &str, bytes: usize| {
    let slot = lent(lend_to(&params, name, None));
    std::fs::create_dir_all(Path::new(&slot.path).join("out")).unwrap();
    std::fs::write(Path::new(&slot.path).join("out/cache"), vec![b'x'; bytes]).unwrap();
    let gave_back = give_back(&context.git, &params, 1, name).unwrap();
    (slot.path, gave_back.cleaned.is_some())
  };

  git(&fixture.repo, &["config", "branchdeck.hostSlotMaxSize", "1M"]);
  let (path, cleaned) = run("small", 10);
  assert!(!cleaned, "under the size");
  assert!(Path::new(&path).join("out/cache").exists());
  let (path, cleaned) = run("large", 2 << 20);
  assert!(cleaned, "over the size");
  assert!(!Path::new(&path).join("out/cache").exists());
  assert_eq!(table(fixture).slots[0].runs_since_clean, 0);

  git(&fixture.repo, &["config", "--unset", "branchdeck.hostSlotMaxSize"]);
  edit_table(fixture, |table| table["slots"][0]["runs_since_clean"] = Value::from(48));
  assert!(!run("run-49", 10).1);
  assert!(run("run-50", 10).1, "the 50th run since the clean");

  git(&fixture.repo, &["config", "branchdeck.leaseMinFree", "1000P"]);
  // where the system tells no free space (Windows), there is no minimum to fall under
  let tells_free_space = lease_pool::free_space::available_bytes(Path::new(&path)).is_some();
  assert_eq!(run("low-disk", 10).1, tells_free_space, "the volume has less than the minimum");
  git(&fixture.repo, &["config", "--unset", "branchdeck.leaseMinFree"]);

  std::fs::create_dir_all(Path::new(&path).join("out")).unwrap();
  std::fs::write(Path::new(&path).join("out/cache"), "x\n").unwrap();
  let (exit_code, measured) = fixture.run(&["lease", "clean", "--host", "--dry-run"]);
  assert_eq!((exit_code, &measured["targets"][0]["path"]), (0, &Value::from(path.clone())), "{measured}");
  assert!(Path::new(&path).join("out/cache").exists(), "a dry run deletes nothing");
  lent(lend_to(&params, "busy", None));
  let (exit_code, skipped) = fixture.run(&["lease", "clean", "--host"]);
  assert_eq!(exit_code, 0, "{skipped}");
  assert!(skipped["targets"][0]["skipped"].as_str().unwrap().contains("lent to the run busy"), "{skipped}");
  give_back(&context.git, &params, 1, "busy").unwrap();
  std::fs::create_dir_all(Path::new(&path).join("out")).unwrap();
  std::fs::write(Path::new(&path).join("out/cache"), "x\n").unwrap();
  let (exit_code, cleaned) = fixture.run(&["lease", "clean", "--host"]);
  assert_eq!(exit_code, 0, "{cleaned}");
  assert!(!Path::new(&path).join("out/cache").exists());
  let (exit_code, refused) = fixture.run(&["lease", "clean", "--host", "--free"]);
  assert_error(&refused, exit_code, (2, "invalid_arguments"));
}

/// An idle host slot whose kept units hold stale objects of rustc past `branchdeck.hostSlotMaxSize`, and no stale unit:
/// what its rules would free counts the objects, so the give-back cleans it and they go
#[cfg(unix)]
#[test_log::test]
fn a_host_slot_is_due_by_the_stale_objects_of_its_kept_units() {
  let fixture = Fixture::new();
  let rules = "[lease]\nclean = [{ cargo = \"out/target\", keep = 8, age = \"1h\" }]\n";
  fixture
    .repo
    .create_commit_with_files("Add the clean rules", &[(".gitignore", "out/\n"), (".branchdeck.toml", rules)]);
  git(&fixture.repo, &["config", "branchdeck.hostSlots", "1"]);
  git(&fixture.repo, &["config", "branchdeck.hostSlotMaxSize", "1M"]);
  let context = context(&fixture);
  let params = params(&fixture, &context);
  fill(&context.git, &params, None).unwrap();
  let slot = lent(lend_to(&params, "objects", None));
  let profile = Path::new(&slot.path).join("out/target/debug");
  let out = profile.join("build/app/h1/out");
  std::fs::create_dir_all(&out).unwrap();
  std::fs::write(profile.join(".cargo-lock"), "").unwrap();
  std::fs::write(out.join("libapp-h1.rlib"), "rlib").unwrap();
  let old = std::time::SystemTime::now() - Duration::from_hours(3);
  let objects: Vec<PathBuf> = (0..4).map(|index| out.join(format!("app-h1.cgu{index}.0aaaaaa.rcgu.o"))).collect();
  for object in &objects {
    std::fs::write(object, vec![b'o'; 1 << 20]).unwrap();
    std::fs::File::open(object).unwrap().set_modified(old).unwrap();
  }
  let gave_back = give_back(&context.git, &params, 1, "objects").unwrap();
  assert!(gave_back.cleaned.is_some(), "the stale objects pass the size");
  assert!(objects.iter().all(|object| !object.exists()) && out.join("libapp-h1.rlib").exists());
}

/// The keeper applies the clean rules of a host slot that waited idle `branchdeck.hostSlotIdleClean` since its last run
/// (6 hours without it): not sooner, never with `0`, and once: a slot cleaned after its last run waits for the next one
#[test_log::test]
fn an_idle_host_slot_is_cleaned_once_it_waited_after_its_last_run() {
  let host = Host::filled(1);
  let (fixture, context, params) = host.parts();
  // no minimum free space of the host's own config makes a give-back clean the slot first
  git(&fixture.repo, &["config", "branchdeck.leaseMinFree", "0"]);
  let hour = 3_600_000;
  let run = |name: &str| {
    let slot = lent(lend_to(&params, name, None));
    let cache = Path::new(&slot.path).join("out/cache");
    std::fs::create_dir_all(cache.parent().unwrap()).unwrap();
    std::fs::write(&cache, "x\n").unwrap();
    give_back(&context.git, &params, 1, name).unwrap();
    (cache, table(fixture).slots[0].returned.expect("a give-back records when"))
  };

  let (cache, returned) = run("run-1");
  assert!(clean_idle_slots(&context.git, &params, returned + 5 * hour).unwrap().is_empty(), "idle less than 6 hours");
  git(&fixture.repo, &["config", "branchdeck.hostSlotIdleClean", "0"]);
  assert!(clean_idle_slots(&context.git, &params, returned + 7 * hour).unwrap().is_empty(), "`0`: never");
  assert!(cache.exists());
  git(&fixture.repo, &["config", "--unset", "branchdeck.hostSlotIdleClean"]);
  let cleaned = clean_idle_slots(&context.git, &params, returned + 6 * hour).unwrap();
  assert_eq!(cleaned.len(), 1, "idle 6 hours");
  assert!(!cache.exists());
  std::fs::create_dir_all(cache.parent().unwrap()).unwrap();
  std::fs::write(&cache, "x\n").unwrap();
  assert!(
    clean_idle_slots(&context.git, &params, returned + 12 * hour).unwrap().is_empty(),
    "cleaned after its last run"
  );
  assert!(cache.exists());

  git(&fixture.repo, &["config", "branchdeck.hostSlotIdleClean", "1h"]);
  let (cache, returned) = run("run-2");
  assert_eq!(clean_idle_slots(&context.git, &params, returned + hour).unwrap().len(), 1, "idle the hour of the key");
  assert!(!cache.exists());

  // a table of an agent before `returned`: the start of the last lend after the last clean stands for it
  let (cache, returned) = run("run-3");
  edit_table(fixture, |table| {
    table["slots"][0].as_object_mut().unwrap().remove("returned");
    table["slots"][0]["used"] = Value::from(returned);
    table["slots"][0]["cleaned_at"] = Value::from(returned / 1000 - 10);
  });
  assert_eq!(
    clean_idle_slots(&context.git, &params, returned + hour).unwrap().len(),
    1,
    "a run since the clean, idle an hour"
  );
  assert!(!cache.exists());
  assert!(
    clean_idle_slots(&context.git, &params, returned + 2 * hour).unwrap().is_empty(),
    "the clean came after that lend"
  );
}

/// Below `branchdeck.leaseMinFree` the keeper takes the steps of a get without one (`keep_free`): the trim keeps the
/// free slot past `branchdeck.leaseMaxSlots`, as a get's trim does (a warm slot is worth more than its bytes), and the
/// host slot, a lease, stays in the pool, its clean rules applied (`relieve_host_slots`). A minimum past the volume
/// deletes no build output and no slot, and the answer says what went, not the refusal of a get. A second call of the
/// round on the same volume takes no step of the pools again, only the host slots of its repository. Without a minimum,
/// and where the system tells no free space, it measures only
#[test]
fn the_keeper_keeps_the_free_slots_past_the_limit_below_the_minimum_free_space_without_a_get() {
  let host = Host::filled(1);
  let (fixture, context, params) = host.parts();
  let lanes: Vec<String> = (1..=2).map(|n| path_of(&fixture.get(&["--holder", &format!("lane-{n}")]))).collect();
  for lane in &lanes {
    fixture.give_back(lane);
  }
  git(&fixture.repo, &["config", "branchdeck.leaseMaxSlots", "2"]);
  assert!(
    keep_free(&context.git, &params, &mut ReliefRound::default(), &KeepFreeOptions::default())
      .unwrap()
      .is_none(),
    "without a minimum"
  );
  assert_eq!(states(&fixture.status()).len(), 3, "without a minimum nothing goes");

  git(&fixture.repo, &["config", "branchdeck.leaseMinFree", "1P"]);
  let tells_free_space = lease_pool::free_space::volume_space(Path::new(&lanes[0])).is_some();
  let mut round = ReliefRound::default();
  let relieved = keep_free(&context.git, &params, &mut round, &KeepFreeOptions::default()).unwrap();
  let again = keep_free(&context.git, &params, &mut round, &KeepFreeOptions::default()).unwrap();
  let slots: Vec<String> = states(&fixture.status()).into_iter().map(|(path, _)| path).collect();
  if !tells_free_space {
    assert!(relieved.is_none(), "no free space told, no minimum to fall under");
    assert_eq!(slots.len(), 3);
    return;
  }
  let relieved = relieved.expect("a relief below the minimum");
  assert!(relieved.after.is_some_and(|after| after < relieved.required), "still below 1 PiB: {relieved:?}");
  assert_eq!(relieved.trimmed.as_ref().map(lease_pool::trim::Trimmed::removed_slots), Some(0), "{relieved:?}");
  assert!(relieved.shrunk.is_none() && relieved.evicted.is_none(), "{relieved:?}");
  let host_slots = |relieved: &lease_pool::lease::Relieved| relieved.host_slots.iter().map(|slot| slot.n).collect::<Vec<_>>();
  assert_eq!(host_slots(&relieved), [1], "{relieved:?}");
  let again = again.expect("the host slots again");
  assert!(again.trimmed.is_none() && again.shrunk.is_none() && !again.swept, "once per volume and round: {again:?}");
  assert_eq!(host_slots(&again), [1], "{again:?}");
  assert!(
    slots.contains(&lanes[0]) && slots.contains(&lanes[1]) && slots.contains(&host.filled[0].path),
    "the free slots past the limit stay: {slots:?}"
  );
}

/// Below `branchdeck.leaseMinFree` the keeper returns the idle leases whose work landed without a get (`keep_free`),
/// before the trim: the slot is free with the record of its lease, and the relief names it. The host slot is no idle
/// lease and stays. A second call of the round on the same volume takes no step of the pools again
#[test]
fn the_keeper_reclaims_the_idle_leases_whose_work_landed_without_a_get() {
  let host = Host::filled(1);
  let (fixture, context, params) = host.parts();
  let (landed, _) = landed_lease(fixture, "gone-agent");
  let landed = path_of(&landed);
  make_lease_idle(&fixture.state_file(), &slot_path(&landed));
  git(&fixture.repo, &["config", "branchdeck.leaseMinFree", "1P"]);
  let mut round = ReliefRound::default();
  let relieved = keep_free(&context.git, &params, &mut round, &KeepFreeOptions::default()).unwrap();
  let again = keep_free(&context.git, &params, &mut round, &KeepFreeOptions::default()).unwrap();
  let state = |path: &str| states(&fixture.status()).into_iter().find(|(slot, _)| slot == path).map(|(_, state)| state);
  if lease_pool::free_space::volume_space(Path::new(&landed)).is_none() {
    assert!(relieved.is_none(), "no free space told, no minimum to fall under");
    assert_eq!(state(&landed).as_deref(), Some("ready"));
    return;
  }
  let relieved = relieved.expect("a relief below the minimum");
  assert_eq!(
    relieved.reclaimed.iter().map(|reclaimed| reclaimed.path.clone()).collect::<Vec<_>>(),
    [slot_path(&landed)],
    "{relieved:?}"
  );
  assert_eq!(state(&landed).as_deref(), Some("free"));
  assert_eq!(state(&host.filled[0].path).as_deref(), Some("ready"), "the host slot stays");
  assert!(again.is_none_or(|again| again.reclaimed.is_empty() && again.trimmed.is_none()), "once per volume and round");
}

/// Above `branchdeck.leaseMinFree` but below one and a half of it the keeper prunes ahead of the minimum (`keep_free`,
/// `Relieved::ahead`), up to that threshold. The leased slot loses its stale units by the cargo rules of its lease, and
/// the shrink stops once the volume has the threshold. The trash that earlier deletes left goes first, and the shrink
/// does not run once the volume has the threshold after it. Then the free slot returned longest ago loses its build
/// output, while the free slot the next get takes keeps it, though the volume is still below the threshold. No reclaim,
/// trim or eviction runs. Above the threshold, while a get holds the lock of the shrink of the machine, and while the
/// keeper waits after a prune ahead that freed nothing (`skip_ahead`), it deletes nothing. What the shrink moved into
/// the trash still takes its space until it is deleted, as on a volume
#[cfg(unix)]
#[test_log::test]
fn the_keeper_prunes_ahead_of_the_minimum_and_keeps_the_free_slot_of_the_next_get() {
  let shrink = ShrinkFixture::new();
  let (leased, stale) = leased_with_stale_units(&shrink, "busy-agent");
  // returned in order: the next get takes the second
  let free: Vec<&String> = shrink.slots.iter().filter(|slot| **slot != leased).collect();
  let fixture = &shrink.fixture;
  git(&fixture.repo, &["config", "branchdeck.leaseMinFree", "100G"]);
  let context = context(fixture);
  let params = params(fixture, &context);
  let trash = fixture.repo.path().join(".git").join(STATE_DIR).join("trash");
  // each unit, stale or of a free slot, holds 5 GiB until it is gone from its place and from the trash
  let base = std::cell::Cell::new(160);
  let space = |_: &Path| {
    let units = stale.iter().cloned().chain(free.iter().map(|slot| ShrinkFixture::unit(slot)));
    let gone = units.filter(|unit| !unit.exists()).count() as u64;
    Some(lease_pool::free_space::VolumeSpace {
      available: (base.get() + 5 * gone - 5 * files_named(&trash, "dep")) * GIB,
      total: VOLUME_BYTES,
    })
  };
  let options = |skip_ahead| KeepFreeOptions {
    skip_ahead,
    cached_build: None,
    space: Some(&space),
    skip_host_slots: false,
  };
  let keep = || keep_free(&context.git, &params, &mut ReliefRound::default(), &options(false)).unwrap();
  let untouched = || stale.iter().all(|unit| unit.exists()) && free.iter().all(|slot| ShrinkFixture::unit(slot).exists());
  let free_kept = || free.iter().all(|slot| ShrinkFixture::unit(slot).exists());
  let not_below = |relieved: &lease_pool::lease::Relieved| {
    !relieved.swept && relieved.reclaimed.is_empty() && relieved.trimmed.is_none() && relieved.evicted.is_none() && relieved.host_slots.is_empty()
  };
  assert!(keep().is_none(), "160 GiB free, above one and a half of the minimum");
  assert!(untouched());

  base.set(140);
  {
    let pool = Pool::new(&fixture.repo.path().join(".git"));
    let _held = lease_pool::shrink::lock_pressure(Some(fixture.home.path()), &pool, Duration::from_secs(5), &mut |_| {}, &|| false).unwrap();
    assert!(keep().is_none(), "a get holds the lock of the shrink of the machine");
    assert!(untouched());
  }
  assert!(
    keep_free(&context.git, &params, &mut ReliefRound::default(), &options(true)).unwrap().is_none(),
    "the keeper waits"
  );
  assert!(untouched());

  // 140 GiB: the prune of the leased slot lifts the volume to the threshold, and the shrink stops there
  let relieved = keep().expect("a prune ahead of the minimum");
  assert_eq!(
    relieved.ahead,
    Some(Ahead {
      threshold: 150 * GIB,
      trash_freed: 0
    }),
    "{relieved:?}"
  );
  assert_eq!((relieved.required, relieved.before, relieved.after), (100 * GIB, 140 * GIB, Some(150 * GIB)));
  let shrunk = relieved.shrunk.as_ref().expect("the shrink");
  let pruned: Vec<(&str, Option<&str>)> = shrunk.leased.iter().map(|slot| (slot.path.as_str(), slot.holder.as_deref())).collect();
  assert_eq!(pruned, [(leased.as_str(), Some("busy-agent"))]);
  assert!(shrunk.slots.is_empty(), "the shrink stops at the threshold: {relieved:?}");
  assert!(
    stale.iter().all(|unit| !unit.exists()) && ShrinkFixture::unit(&leased).exists(),
    "only the stale units of the lease go"
  );
  assert!(free_kept());
  assert!(not_below(&relieved), "{relieved:?}");

  // 140 GiB, of which the trash an earlier delete left holds 10: its delete lifts the volume to the threshold, so no
  // shrink runs
  let left = trash.join("left-0-0-earlier");
  for unit in ["a", "b"] {
    std::fs::create_dir_all(left.join(unit)).unwrap();
    std::fs::write(left.join(unit).join("dep"), vec![b'x'; 64 * 1024]).unwrap();
  }
  let relieved = keep().expect("a prune ahead of the minimum");
  assert_eq!((relieved.before, relieved.after), (140 * GIB, Some(150 * GIB)), "{relieved:?}");
  assert!(relieved.ahead.is_some_and(|ahead| ahead.trash_freed > 0), "{relieved:?}");
  assert!(relieved.shrunk.is_none(), "{relieved:?}");
  assert!(!left.exists(), "the trash an earlier delete left is gone");
  assert!(free_kept());
  assert!(not_below(&relieved), "{relieved:?}");

  // 140 GiB again: the leased slot was pruned within the age of its rules; the free slot returned longest ago loses its
  // output, and the free slot of the next get keeps it
  base.set(130);
  let relieved = keep().expect("a prune ahead of the minimum");
  assert_eq!((relieved.before, relieved.after), (140 * GIB, Some(145 * GIB)), "{relieved:?}");
  let shrunk = relieved.shrunk.as_ref().expect("the shrink");
  assert!(shrunk.leased.is_empty(), "{relieved:?}");
  assert_eq!(shrunk.slots.iter().map(|slot| slot.path.as_str()).collect::<Vec<_>>(), [free[0].as_str()]);
  assert!(!ShrinkFixture::unit(free[0]).exists());
  assert!(ShrinkFixture::unit(free[1]).exists(), "the free slot of the next get stays warm");
  assert!(not_below(&relieved), "{relieved:?}");
}

/// A prune ahead that ends below the minimum, as builds wrote meanwhile, relieves no host slot in its round: the round
/// measured the volume above the minimum (`ReliefRound`). The next round measures it below the minimum and runs the
/// whole relief, the idle host slots among it
#[cfg(unix)]
#[test]
fn a_prune_ahead_that_ends_below_the_minimum_leaves_the_host_slots_to_the_next_round() {
  let host = Host::filled(1);
  let (fixture, context, params) = host.parts();
  git(&fixture.repo, &["config", "branchdeck.leaseMinFree", "100G"]);
  let cache = PathBuf::from(&host.filled[0].path).join("out/cache");
  std::fs::create_dir_all(cache.parent().unwrap()).unwrap();
  std::fs::write(&cache, vec![1u8; 4096]).unwrap();
  // the first measure has 101 GiB, every later one 99 GiB
  let first = std::cell::Cell::new(true);
  let space = |_: &Path| {
    Some(lease_pool::free_space::VolumeSpace {
      available: if first.replace(false) { 101 } else { 99 } * GIB,
      total: VOLUME_BYTES,
    })
  };
  let options = KeepFreeOptions {
    skip_ahead: false,
    cached_build: None,
    space: Some(&space),
    skip_host_slots: false,
  };

  let relieved = keep_free(&context.git, &params, &mut ReliefRound::default(), &options).unwrap().expect("a prune ahead");
  assert_eq!(relieved.ahead.map(|ahead| ahead.threshold), Some(150 * GIB), "{relieved:?}");
  assert_eq!((relieved.before, relieved.after), (101 * GIB, Some(99 * GIB)));
  assert!(relieved.host_slots.is_empty(), "{relieved:?}");
  assert!(cache.is_file(), "no host slot in the round of a prune ahead");

  let relieved = keep_free(&context.git, &params, &mut ReliefRound::default(), &options).unwrap().expect("the whole relief");
  assert!(relieved.ahead.is_none(), "{relieved:?}");
  assert_eq!(relieved.host_slots.iter().map(|slot| slot.n).collect::<Vec<_>>(), [1], "{relieved:?}");
  assert!(!cache.exists());
}

/// Below the minimum free space after the steps of the pools, which take free slots only, the keeper relieves the idle
/// host slots of the repository, used longest ago first (`relieve_host_slots`): in each its clean rules with keep 0,
/// then, below the minimum still, its Bazel output bases, and it stops once the volume has its minimum. A lent slot is
/// never touched; without a minimum nothing is. The output bases are fakes found through the `out/bazel-out` link of
/// the source checkout, as in the trim's tests
#[test]
fn the_keeper_relieves_the_idle_host_slots_used_longest_ago_first_until_the_volume_has_its_minimum() {
  let host = Host::filled(3);
  let (fixture, context, params) = host.parts();
  // lent in the order 1, 2, 3, 1: slot 2 was used longest ago, then 3, then 1; then 2 goes to a run that keeps it
  for (run, n) in [("run-a", 1), ("run-b", 2), ("run-c", 3), ("run-d", 1)] {
    let slot = lent(lend_to(&params, run, None));
    assert_eq!(slot.n, n, "{run}");
    give_back(&context.git, &params, n, run).unwrap();
    std::thread::sleep(Duration::from_millis(5));
  }
  let busy = lent(lend_to(&params, "busy", None));
  assert_eq!(busy.n, 2);
  let path = |n: u32| PathBuf::from(&host.filled.iter().find(|slot| slot.n == n).unwrap().path);
  let cache = |n: u32| path(n).join("out/cache");
  let root = canonical(fixture.home.path()).join("bazel-root");
  let base = |name: &str| root.join(name);
  for (name, workspace) in [("main", canonical(fixture.repo.path())), ("slot-1", path(1)), ("slot-2", path(2)), ("slot-3", path(3))] {
    std::fs::create_dir_all(base(name).join("execroot/_main/bazel-out")).unwrap();
    std::fs::write(base(name).join("DO_NOT_BUILD_HERE"), workspace.to_string_lossy().as_bytes()).unwrap();
    std::fs::write(base(name).join("execroot/_main/bazel-out/action"), vec![7u8; 4096]).unwrap();
  }
  let source = canonical(fixture.repo.path());
  std::fs::write(source.join("MODULE.bazel"), "").unwrap();
  std::fs::create_dir_all(source.join("out")).unwrap();
  directory_link(&base("main").join("execroot/_main/bazel-out"), &source.join("out/bazel-out"));
  for n in 1..=3 {
    std::fs::create_dir_all(path(n).join("out")).unwrap();
    std::fs::write(cache(n), vec![1u8; 4096]).unwrap();
  }
  let generation = |n: u32| table(fixture).slots.iter().find(|slot| slot.n == n).unwrap().generation;
  let before = generation(3);

  assert!(
    relieve_host_slots(&context.git, &params, (None, &ReliefRound::default()), 0, &|_| Some(0))
      .unwrap()
      .is_none(),
    "without a minimum"
  );
  assert!(cache(3).is_file());

  // low until the output base of slot 3 is gone: its clean does not suffice, its output bases do, and slot 1 stays warm
  let low_until = base("slot-3");
  let relieved = relieve_host_slots(&context.git, &params, (None, &ReliefRound::default()), 1000, &|_| {
    Some(if low_until.exists() { 0 } else { u64::MAX })
  })
  .unwrap()
  .expect("a relief below the minimum");
  let slots: Vec<u32> = relieved.host_slots.iter().map(|slot| slot.n).collect();
  assert_eq!(slots, [3], "{relieved:?}");
  let slot = &relieved.host_slots[0];
  assert!(slot.error.is_none(), "{slot:?}");
  assert!(slot.cleaned.iter().any(|rule| rule.rule == "delete out/cache" && rule.freed_bytes > 0), "{slot:?}");
  assert_eq!(
    slot.output_bases.iter().map(|base| PathBuf::from(&base.path)).collect::<Vec<_>>(),
    [base("slot-3")],
    "{slot:?}"
  );
  assert!(slot.freed_bytes() >= 8192, "{slot:?}");
  assert_eq!(relieved.after, Some(u64::MAX));
  assert!(!cache(3).exists() && !base("slot-3").exists());
  assert!(cache(1).is_file() && base("slot-1").is_dir(), "the slot used last stays warm");
  assert!(cache(2).is_file() && base("slot-2").is_dir(), "a lent slot is never touched");
  assert!(generation(3) > before, "a run keys the outputs of its prepare steps by it");
  assert_eq!(table(fixture).slots.iter().filter(|slot| slot.state == HostState::Idle).count(), 2, "idle again");

  // never enough: every idle slot in turn, slot 3 (used longest ago) before slot 1, and still not the lent one
  let relieved = relieve_host_slots(&context.git, &params, (None, &ReliefRound::default()), 1000, &|_| Some(0))
    .unwrap()
    .expect("a relief below the minimum");
  assert_eq!(relieved.host_slots.iter().map(|slot| slot.n).collect::<Vec<_>>(), [3, 1], "{relieved:?}");
  assert!(!cache(1).exists() && !base("slot-1").exists());
  assert!(
    cache(2).is_file() && base("slot-2").is_dir() && base("main").is_dir(),
    "the lent slot and the source checkout stay"
  );
}

/// A give-back holds the slot only for the git of its measure: `ls-files` runs while the slot is given back, and the
/// walk of the sizes once it is idle; the clean that follows deletes its trash once the slot is idle again
#[test]
fn a_give_back_walks_the_sizes_and_a_clean_deletes_its_trash_once_the_slot_is_idle() {
  let log = test_utils::captured_log::CapturedLog::install(true);
  let host = Host::filled(1);
  let (fixture, context, params) = host.parts();
  git(&fixture.repo, &["config", "branchdeck.hostSlotMaxSize", "1M"]);
  let slot = lent(lend_to(&params, "run-1", None));
  std::fs::create_dir_all(Path::new(&slot.path).join("out")).unwrap();
  std::fs::write(Path::new(&slot.path).join("out/cache"), vec![b'x'; 2 << 20]).unwrap();
  let start = log.text().len();

  let gave_back = give_back(&context.git, &params, 1, "run-1").unwrap();
  let cleaned = gave_back.cleaned.expect("over the size");
  assert_eq!((cleaned.cleaned[0].freed_bytes > 0, cleaned.trash_left), (true, Vec::<String>::new()));
  assert!(!Path::new(&slot.path).join("out/cache").exists());
  let text = log.text().split_off(start);
  let at = |line: &str| text.find(line).unwrap_or_else(|| panic!("no {line:?} in {text}"));
  let measured = at("ls-files");
  let idle = at("a give-back left the host slot idle");
  let walked = at("measuring what the clean rules of the idle host slot would free");
  let deleted = at("a clean left the host slot idle: deleting its trash");
  assert!(measured < idle && idle < walked && walked < deleted, "{text}");
  assert_eq!(state_of(fixture, 1), HostState::Idle);
}

/// A shrink returns the host slots past the count without `--confirm-preserved`: a slot whose run committed a snapshot
/// and left changes, and whose lend is abandoned (no `bd-host serve`), goes back to the pool; a live lend is refused.
/// The count stays the limit of the fills until it is lifted
#[test_log::test]
fn a_shrink_returns_the_host_slots_past_the_count_also_without_the_agent() {
  let host = Host::filled(2);
  let (fixture, context, params) = host.parts();
  let first = lend_to_gone(&params, "run-1");
  std::fs::write(Path::new(&first.path).join("snapshot.txt"), "x\n").unwrap();
  slot_git(&first.path, &["add", "snapshot.txt"]);
  slot_git(&first.path, &["commit", "-q", "-m", "A snapshot of the client"]);
  std::fs::write(Path::new(&first.path).join("a.txt"), "changed\n").unwrap();
  let second = lent(lend_to(&params, "run-2", None));

  let shrunk = shrink(&context.git, &params, 0).unwrap();
  let outcomes: Vec<(u32, &str)> = shrunk
    .iter()
    .map(|slot| {
      (
        slot.n,
        match &slot.outcome {
          ShrinkOutcome::Returned(_) => "returned",
          ShrinkOutcome::Dropped => "dropped",
          ShrinkOutcome::Refused(_) => "refused",
        },
      )
    })
    .collect();
  assert_eq!(outcomes, [(1, "returned"), (2, "refused")]);
  assert!(matches!(&shrunk[1].outcome, ShrinkOutcome::Refused(reason) if reason.contains("lent to the run run-2")));
  let store = Pool::new(Path::new(&canonical_path(&fixture.repo.path().join(".git")))).read().unwrap();
  assert!(store.slots.iter().any(|slot| slot.path == first.path && slot.lease.is_none()), "back in the pool");
  assert_eq!(table(fixture).slots.iter().map(|slot| slot.n).collect::<Vec<_>>(), [2]);
  assert_eq!(table(fixture).limit, Some(0));

  give_back(&context.git, &params, 2, "run-2").unwrap();
  assert_eq!(second.n, 2);
  assert!(matches!(shrink(&context.git, &params, 0).unwrap()[0].outcome, ShrinkOutcome::Returned(_)));
  assert!(fill(&context.git, &params, None).unwrap().is_empty(), "the limit of the shrink holds");
  set_limit(&params, None).unwrap();
  assert_eq!(fill(&context.git, &params, None).unwrap().len(), 2);
}

/// A shrink returns each slot without deleting its trash, and deletes what the clean rules of all of them moved there
/// once the last one is free; nothing is left
#[test]
fn a_shrink_deletes_the_trash_once_every_slot_it_returns_is_free() {
  let log = test_utils::captured_log::CapturedLog::install(false);
  let host = Host::filled(2);
  let (fixture, context, params) = host.parts();
  for slot in &host.filled {
    std::fs::create_dir_all(Path::new(&slot.path).join("out")).unwrap();
    std::fs::write(Path::new(&slot.path).join("out/cache"), vec![b'x'; 1 << 16]).unwrap();
  }

  let shrunk = shrink(&context.git, &params, 0).unwrap();
  for (slot, filled) in shrunk.iter().zip(&host.filled) {
    let ShrinkOutcome::Returned(returned) = &slot.outcome else {
      panic!("not returned: {slot:?}")
    };
    assert_eq!((returned.cleaned[0].freed_bytes > 0, &returned.trash_left), (true, &Vec::new()), "{returned:?}");
    assert!(!Path::new(&filled.path).join("out/cache").exists());
  }
  assert_trash_deleted_once_free(fixture, &log.text(), ("a shrink is done with the host slot", 2), "deleting the trash of the shrink");
}

/// The steps of `reclaim` run side by side: of two abandoned lends, the process of the run in the first slot exits on
/// SIGTERM only once the process in the second got its own, which a give-back of one slot after the other sends only
/// after it killed the first
#[cfg(unix)]
#[test_log::test]
fn the_steps_of_reclaim_run_side_by_side() {
  use std::os::unix::process::CommandExt;
  let host = Host::filled(2);
  let (fixture, context, params) = host.parts();
  let signals = tempfile::tempdir().unwrap();
  let second_signalled = signals.path().join("second");
  let scripts = [
    format!(
      "trap 'while [ ! -e \"{}\" ]; do sleep 0.05; done; exit 0' TERM; touch \"$0\"; while :; do sleep 0.05; done",
      second_signalled.display()
    ),
    format!("trap 'touch \"{}\"; exit 0' TERM; touch \"$0\"; while :; do sleep 0.05; done", second_signalled.display()),
  ];
  let runs: Vec<test_utils::killed::Killed> = scripts
    .iter()
    .enumerate()
    .map(|(index, script)| {
      let slot = lend_to_gone(&params, &format!("run-{index}"));
      let ready = signals.path().join(format!("ready-{index}"));
      let child = std::process::Command::new("sh")
        .args(["-c", script, &ready.display().to_string()])
        .current_dir(&slot.path)
        .process_group(0)
        .spawn()
        .unwrap();
      while !ready.exists() {
        std::thread::sleep(Duration::from_millis(10));
      }
      test_utils::killed::Killed(child)
    })
    .collect();
  // the lends a moment earlier: on Linux the start of a process is known to the second
  edit_table(fixture, |table| {
    for slot in table["slots"].as_array_mut().unwrap() {
      let since = slot["state"]["since_ms"].as_u64().unwrap();
      slot["state"]["since_ms"] = Value::from(since - 5000);
    }
  });

  let reclaimed = reclaim(&context.git, &params).unwrap();
  assert_eq!(
    reclaimed.iter().map(|done| (done.n, done.action, done.error.clone())).collect::<Vec<_>>(),
    [(1, ReclaimAction::GaveBack, None), (2, ReclaimAction::GaveBack, None)]
  );
  for mut run in runs {
    let status = run.0.wait().unwrap();
    assert!(status.success(), "the process exited on its SIGTERM, not killed: {status}");
  }
  assert!(table(fixture).slots.iter().all(|slot| slot.state == HostState::Idle));
}

/// `reclaim` drops the record of a fill that died before its get and returns a `bd-host/<n>` lease that the table does
/// not name (a fill that died after its get)
#[test_log::test]
fn reclaim_drops_a_dead_fill_and_returns_a_lease_the_table_does_not_name() {
  let host = Host::filled(1);
  let (fixture, context, params) = host.parts();
  let path = &host.filled[0].path;
  edit_table(fixture, |table| {
    table["slots"] = serde_json::json!([{ "n": 2, "state": { "kind": "filling", "pid": 0 } }]);
  });

  let mut reclaimed: Vec<(u32, ReclaimAction, Option<String>)> = reclaim(&context.git, &params).unwrap().into_iter().map(|done| (done.n, done.action, done.error)).collect();
  reclaimed.sort_by_key(|done| done.0);
  assert_eq!(reclaimed, [(1, ReclaimAction::Returned, None), (2, ReclaimAction::DroppedFill, None)]);
  assert_eq!(table(fixture).slots, []);
  let store = Pool::new(Path::new(&canonical_path(&fixture.repo.path().join(".git")))).read().unwrap();
  assert!(store.slots.iter().any(|slot| &slot.path == path && slot.lease.is_none()), "back in the pool");
}

/// The lease of a host slot in `leases.json` has the fields of any other lease: an older brd and the app read the pool
/// as before
#[test_log::test]
fn a_host_slot_lease_keeps_the_format_of_leases_json() {
  let host = Host::filled(1);
  let fixture = &host.fixture;
  fixture.get(&["--holder", "lane-1"]);
  let state: Value = serde_json::from_slice(&std::fs::read(fixture.state_file()).unwrap()).unwrap();
  let keys: Vec<Vec<String>> = state["slots"]
    .as_array()
    .unwrap()
    .iter()
    .map(|slot| {
      let mut keys: Vec<String> = slot["lease"].as_object().unwrap().keys().cloned().collect();
      keys.sort();
      keys
    })
    .collect();
  assert_eq!(keys[0], keys[1]);
}

/// The upgrade of git that a live process records, `brew upgrade git` since the millisecond 1: this process
pub(crate) fn record_live_upgrade(fixture: &Fixture) {
  let pid = std::process::id();
  edit_table(fixture, |table| {
    table["git"] = json!({
      "kind": "upgrading",
      "owner": { "pid": pid, "process_started": process_started(pid) },
      "command": "brew upgrade git",
      "since_ms": 1,
    });
  });
}

/// Remove the record of the upgrade of git from the table
pub(crate) fn remove_upgrade(fixture: &Fixture) {
  edit_table(fixture, |table| {
    table.as_object_mut().unwrap().remove("git");
  });
}

/// Whether `error` is the refusal of a step while git is upgrading by `brew upgrade git`
fn is_upgrading(error: &anyhow::Error) -> bool {
  matches!(error.downcast_ref::<HostSlotRefusal>(), Some(HostSlotRefusal::GitUpgrading(command)) if command == "brew upgrade git")
}

/// While a live process upgrades git, a fill adds no slot, a clean and the steps of `reclaim` skip
/// with the refusal, `brd lease clean --host` says that git is upgrading, and a shrink refuses each slot. The upgrade of
/// a gone process holds nothing back
#[test_log::test]
fn a_fill_a_clean_a_shrink_and_reclaim_skip_while_git_is_upgrading() {
  let host = Host::filled(1);
  let (fixture, context, params) = host.parts();
  git(&fixture.repo, &["config", "branchdeck.hostSlots", "2"]);
  lend_to_gone(&params, "run-1");
  record_live_upgrade(fixture);

  assert!(is_upgrading(&fill(&context.git, &params, None).unwrap_err()));
  assert_eq!(table(fixture).slots.len(), 1, "no slot added");
  assert!(is_upgrading(&clean_slot(&context.git, &params, 1, CleanOverrides::default()).unwrap_err()));
  let reclaimed = reclaim(&context.git, &params).unwrap();
  assert_eq!(
    reclaimed.iter().map(|done| (done.n, done.action, done.error.clone())).collect::<Vec<_>>(),
    [(1, ReclaimAction::GaveBack, Some("The git of the host is upgrading (`brew upgrade git`)".to_string()))]
  );
  assert!(matches!(state_of(fixture, 1), HostState::Lent(_)), "the abandoned lend waits for a later reclaim");
  let (exit_code, cleaned) = fixture.run(&["lease", "clean", "--host"]);
  assert_eq!(exit_code, 0, "{cleaned}");
  assert_eq!(
    cleaned["targets"][0]["skipped"],
    json!("The git of the host is upgrading (`brew upgrade git`)"),
    "{cleaned}"
  );
  let shrunk = shrink(&context.git, &params, 0).unwrap();
  assert!(matches!(&shrunk[..], [slot] if matches!(&slot.outcome, ShrinkOutcome::Refused(reason) if reason.contains("upgrading"))));
  assert_eq!(table(fixture).slots.len(), 1, "the slot stays");

  edit_table(fixture, |table| table["git"]["owner"]["pid"] = Value::from(gone_process().0));
  set_limit(&params, None).unwrap();
  let reclaimed = reclaim(&context.git, &params).unwrap();
  assert_eq!(
    reclaimed.iter().map(|done| (done.n, done.action, done.error.clone())).collect::<Vec<_>>(),
    [(1, ReclaimAction::GaveBack, None)]
  );
  assert_eq!(fill(&context.git, &params, None).unwrap().iter().map(|slot| slot.n).collect::<Vec<_>>(), [2]);
}

/// A host-object call waits while a live process upgrades git and no slot is busy, and goes on once the upgrade is gone;
/// it leaves `users` at its end. While a slot is lent, Homebrew can't start, so a scan of the lent run goes on at once:
/// the run and the upgrade never wait for each other
#[test_log::test]
fn a_host_object_call_waits_for_an_upgrade_of_git_but_a_scan_of_a_lent_run_goes_on() {
  let host = Host::filled(1);
  let (fixture, context, params) = host.parts();
  let head = fixture.repo.head();
  record_live_upgrade(fixture);
  // a gone git user: each look of a call at the table under its lock lets it go, so its leave is the word of the call
  // that it looked while the upgrade was recorded
  let (gone, started) = gone_process();
  edit_table(fixture, |table| table["users"] = json!([{ "pid": gone, "process_started": started }]));

  std::thread::scope(|scope| {
    let (done, answered) = std::sync::mpsc::channel();
    let (context, head) = (&context, &head);
    scope.spawn(move || done.send(have(&context.git, &context.dirs, std::slice::from_ref(head), context.lock_timeout).map_err(|error| format!("{error:#}"))));
    let looking = std::time::Instant::now();
    while !table(fixture).users.is_empty() {
      assert!(looking.elapsed() < Duration::from_mins(1), "the call never looked at the table");
      std::thread::sleep(Duration::from_millis(10));
    }
    // it looked, stayed out of the users and has no answer: it waits for the upgrade
    assert_eq!(answered.try_recv(), Err(TryRecvError::Empty), "it waits for the upgrade");
    remove_upgrade(fixture);
    assert_eq!(answered.recv().unwrap(), Ok(vec![head.clone()]));
  });
  assert_eq!(table(fixture).users, [], "the call left the users");

  lent(lend_to(&params, "run-1", None));
  record_live_upgrade(fixture);
  assert_eq!(snapshot_run(&context.git, &params, "run-1").unwrap().changed, 0);
  assert_eq!(table(fixture).users, []);
}

/// The refusal of the host slots in `error`
fn refusal(error: &anyhow::Error) -> &HostSlotRefusal {
  error.downcast_ref::<HostSlotRefusal>().unwrap_or_else(|| panic!("no refusal of the host slots: {error:#}"))
}

/// checkout: the slot of a run moves to the commit of the run by the diff, stays at it on a repeat, and checks out every
/// file with git's reason when an untracked file is in a path of the diff; a run without a slot is `NoSlot`
#[test_log::test]
fn a_run_checks_out_its_commit_in_its_slot_by_the_diff() {
  let host = Host::filled(1);
  let (fixture, context, params) = host.parts();
  let path = PathBuf::from(lent(lend_to(&params, "run-1", None)).path);
  let check_out = |commit: &str| checkout(&context.git, &params, "run-1", commit).unwrap();

  let first = fixture.repo.create_commit("Add c", "c.txt", "c\n");
  let moved = check_out(&first);
  assert_eq!((moved.n, moved.moved), (1, SlotCheckout::Switched));
  assert_eq!(std::fs::read_to_string(path.join("c.txt")).unwrap(), "c\n");
  assert_eq!(check_out(&first).moved, SlotCheckout::Kept);

  let second = fixture.repo.create_commit("Add d", "d.txt", "d\n");
  std::fs::write(path.join("d.txt"), "in the way\n").unwrap();
  let SlotCheckout::Forced(reason) = check_out(&second).moved else {
    panic!("git took the diff over an untracked file in its way");
  };
  assert!(reason.contains("d.txt"), "{reason}");
  assert_eq!(std::fs::read_to_string(path.join("d.txt")).unwrap(), "d\n");

  let refused = checkout(&context.git, &params, "run-2", &second).unwrap_err();
  assert!(matches!(refusal(&refused), HostSlotRefusal::NoSlot(run) if run == "run-2"), "{refused:#}");
}

/// A process that sleeps for 30 s
fn sleeping() -> std::process::Child {
  let mut command = if cfg!(windows) {
    let mut command = std::process::Command::new("powershell");
    command.args(["-NoProfile", "-Command", "Start-Sleep 30"]);
    command
  } else {
    let mut command = std::process::Command::new("sleep");
    command.arg("30");
    command
  };
  command.spawn().unwrap()
}

/// `lend_waiting`: a run that waits behind a lent slot gets it once the slot is given back, without a second call; a
/// wait whose time is up answers its place in the queue; a process that ends while it waits is `ProcessGone`, and its
/// ticket leaves the queue
#[test_log::test]
fn a_lend_that_waits_gets_the_slot_once_it_is_given_back() {
  let host = Host::filled(1);
  let (fixture, context, params) = host.parts();
  lent(lend_to(&params, "run-1", None));
  let pid = std::process::id();
  let request = |run| LendRequest {
    run,
    pid,
    process_started: process_started(pid),
    affinity: None,
    pin: None,
  };
  let queue = || table(fixture).queue.into_iter().map(|ticket| ticket.run).collect::<Vec<_>>();
  let quiet = |_: &Queued, _: Duration| {};

  let timed_out = lend_waiting(&context.git, &params, &request("run-2"), Duration::from_secs(1), &quiet).unwrap();
  assert!(matches!(timed_out, LendAnswer::Queued(Queued { ahead: 0, .. })), "{timed_out:?}");
  assert_eq!(queue(), ["run-2"], "the ticket stays while its process lives");

  let (params, context) = (&params, &context);
  let waited = std::thread::scope(|scope| {
    let waiting = scope.spawn(|| lend_waiting(&context.git, params, &request("run-3"), Duration::from_secs(120), &quiet).unwrap());
    while queue() != ["run-2", "run-3"] {
      std::thread::yield_now();
    }
    // run-2 leaves the queue, then the slot comes free
    give_back_run(&context.git, params, "run-2").unwrap();
    give_back_run(&context.git, params, "run-1").unwrap();
    waiting.join().unwrap()
  });
  assert_eq!(lent(waited).n, 1);

  let mut child = test_utils::killed::Killed(sleeping());
  let child_pid = child.0.id();
  let gone = LendRequest {
    run: "run-4",
    pid: child_pid,
    process_started: process_started(child_pid),
    affinity: None,
    pin: None,
  };
  let refused = std::thread::scope(|scope| {
    let waiting = scope.spawn(|| lend_waiting(&context.git, params, &gone, Duration::from_secs(120), &quiet));
    while queue() != ["run-4"] {
      std::thread::yield_now();
    }
    let _ = child.0.kill();
    let _ = child.0.wait();
    waiting.join().unwrap().unwrap_err()
  });
  assert!(matches!(refusal(&refused), HostSlotRefusal::ProcessGone(gone) if *gone == child_pid), "{refused:#}");
  assert_eq!(queue(), Vec::<String>::new(), "the ticket of a gone process left the queue");
}

/// A waiting lend gives back a slot that no process acts on itself and gets it at once, without the tick of `reclaim`:
/// an abandoned lend, its changes discarded, and a quarantine whose processes are gone
#[test_log::test]
fn a_waiting_lend_gives_back_an_abandoned_slot_itself() {
  let host = Host::filled(1);
  let (fixture, context, params) = host.parts();
  let pid = std::process::id();
  let request = |run| LendRequest {
    run,
    pid,
    process_started: process_started(pid),
    affinity: None,
    pin: None,
  };
  let quiet = |_: &Queued, _: Duration| {};
  // a limit no run reaches: no file event tells that a process ended, so without its own give-back the wait would end
  // queued
  let wait = Duration::from_mins(2);
  let abandoned = lend_to_gone(&params, "run-1");
  std::fs::write(Path::new(&abandoned.path).join("a.txt"), "changed\n").unwrap();

  let got = lent(lend_waiting(&context.git, &params, &request("run-2"), wait, &quiet).unwrap());
  assert_eq!((got.n, got.generation), (1, 1), "the give-back discarded the changes of the gone run");
  assert_eq!(slot_git(&got.path, &["status", "--porcelain"]), "");
  give_back(&context.git, &params, 1, "run-2").unwrap();

  let (gone, started_at) = gone_process();
  edit_table(fixture, |table| {
    table["slots"][0]["state"] = json!({
      "kind": "quarantined",
      "processes": [{ "pid": gone, "started": started_at, "name": "sleep", "command": "sleep 30" }],
    });
  });
  assert_eq!(lent(lend_waiting(&context.git, &params, &request("run-3"), wait, &quiet).unwrap()).n, 1);
}

/// snapshot and changes: the tree of the slot of a run before its command is the tree of its commit, without a change of
/// the slot index; after the command, the patch from that tree to the new one applies to the commit elsewhere, and a
/// tree that did not change writes no patch; a run without a slot is `NoSlot`
#[test_log::test]
fn the_scans_of_a_slot_name_its_tree_and_the_patch_of_its_command() {
  let host = Host::filled(1);
  let (fixture, context, params) = host.parts();
  let path = PathBuf::from(lent(lend_to(&params, "run-1", None)).path);
  let commit = fixture.repo.create_commit("Add c", "c.txt", "c\n");
  checkout(&context.git, &params, "run-1", &commit).unwrap();

  let before = snapshot_run(&context.git, &params, "run-1").unwrap();
  let tree = git(&fixture.repo, &["rev-parse", &format!("{commit}^{{tree}}")]);
  assert_eq!((before.tree.as_str(), before.head.as_str(), before.changed), (tree.as_str(), commit.as_str(), 0));

  std::fs::write(path.join("c.txt"), "c\nchanged by the command\n").unwrap();
  std::fs::write(path.join("made.txt"), "made\n").unwrap();
  let dir = tempfile::tempdir().unwrap();
  let patch = dir.path().join("run-1.patch");
  let changes = changes_run(&context.git, &params, "run-1", &tree, &patch).unwrap();
  assert_eq!(changes.patch_bytes, Some(std::fs::metadata(&patch).unwrap().len()));
  let slot_status = slot_git(path.to_str().unwrap(), &["status", "--porcelain"]);
  assert_eq!(slot_status, " M c.txt\n?? made.txt".trim(), "the slot index stays: {slot_status}");

  let elsewhere = test_utils::git_test_utils::TestRepo::new_empty();
  elsewhere.clone_from(fixture.repo.path()).unwrap();
  elsewhere.git(&["apply", patch.to_str().unwrap()]);
  assert_eq!(std::fs::read_to_string(elsewhere.path().join("made.txt")).unwrap(), "made\n");

  let none = dir.path().join("none.patch");
  assert_eq!(changes_run(&context.git, &params, "run-1", &changes.tree, &none).unwrap().patch_bytes, None);
  assert!(!none.exists());
  let refused = snapshot_run(&context.git, &params, "run-2").unwrap_err();
  assert!(matches!(refusal(&refused), HostSlotRefusal::NoSlot(run) if run == "run-2"), "{refused:#}");
}

/// The slot limit of the runs of a repository is the smaller of `branchdeck.hostSlots` and the limit of the last shrink;
/// at 0 it says why no run gets a slot, each limit that is 0 with the command that raises it
#[test]
fn a_slot_limit_of_0_names_each_limit_and_how_to_raise_it() {
  use lease_pool::host_slots::SlotLimit;
  let limit = |host_slots, shrink| SlotLimit { host_slots, shrink };
  assert_eq!((limit(4, None).effective(), limit(4, Some(2)).effective(), limit(1, Some(3)).effective()), (4, 2, 1));
  assert_eq!(limit(4, Some(2)).no_slots("/r/idea-1"), None);
  assert_eq!(
    limit(0, Some(0)).no_slots("/r/idea-1").as_deref(),
    Some(
      "the host keeps no slot for the runs of /r/idea-1: `branchdeck.hostSlots` is 0 (`git -C /r/idea-1 config branchdeck.hostSlots 4` on the host raises it), and the last shrink kept 0 slots (`brd-host slots --local -C /r/idea-1 --shrink 4` on the host raises it); a run there would wait for a slot forever, so nothing ran"
    )
  );
}
