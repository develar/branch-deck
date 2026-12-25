use super::*;
use crate::host_slots::now_ms;
use crate::host_turn::host_turn_test::{command, note_live, params, request as turn_request};
use crate::host_turn::{DRAIN_BAR, HostWindow, TurnAnswer, TurnRequest, leave, note_host, note_host_window, take};
use pretty_assertions::assert_eq;

/// A request of this process from a checkout of its own, whose command measured `tenths` (`None`: no measure)
fn request<'a>(run: &'a str, command: &'a [String], tenths: Option<u32>) -> TurnRequest<'a> {
  TurnRequest {
    command_key: run,
    expected: tenths.map(Cores),
    ..turn_request(run, command)
  }
}

/// The minute of `dir` now
fn minute_now(dir: &Path, drain_bar: Duration) -> TurnMinute {
  let busy = MinuteBusy {
    mean: Cores(130),
    most: Cores(150),
  };
  minute(dir, 20, now_ms(), drain_bar, Some(busy)).unwrap().expect("a minute of a turn with runs")
}

/// A minute names each holder with what it counts and uses, the head of the queue with its need and fit, the busy cores
/// outside the heavy runs, and why the head did not start: the cores, the holders before their command, the whole host
#[test]
fn a_minute_names_the_holders_the_head_and_why_no_run_started() {
  let dir = tempfile::tempdir().unwrap();
  let params = params(dir.path());
  let command = command();
  assert_eq!(minute(dir.path(), 20, now_ms(), DRAIN_BAR, None).unwrap(), None, "no table, no minute");
  assert_eq!(take(&params, &request("lane", &command, Some(120))).unwrap(), TurnAnswer::Taken);
  assert_eq!(minute_now(dir.path(), DRAIN_BAR).queue, 0);

  assert!(matches!(take(&params, &request("next", &command, Some(100))).unwrap(), TurnAnswer::Queued(_)));
  note_host(dir.path(), Cores(0)).unwrap();
  let before_command = minute_now(dir.path(), DRAIN_BAR);
  assert_eq!(before_command.cause, Some(IdleCause::Slots), "12.0 counted before the command of the holder");

  note_live(&params, "lane", &command, 120);
  note_host(dir.path(), Cores(130)).unwrap();
  let minute = minute_now(dir.path(), DRAIN_BAR);
  assert_eq!(
    (minute.cores, minute.busy, minute.busy_most, minute.outside, minute.queue, minute.cause),
    (20, Some(Cores(130)), Some(Cores(150)), Some(Cores(10)), 1, Some(IdleCause::Cores))
  );
  assert_eq!(
    minute.holders,
    vec![MinuteHolder {
      run: "lane".to_owned(),
      repo: "branch-deck".to_owned(),
      command: "cargo nextest run --workspace".to_owned(),
      measure_as: None,
      exclusive: false,
      counted: Cores(120),
      mean: None,
      whole: false,
      live: Some(Cores(120)),
      since_ms: minute.holders[0].since_ms,
    }]
  );
  assert_eq!(minute.held, Some(Cores(120)));
  let head = minute.head.clone().unwrap();
  assert_eq!((head.run.as_str(), head.need, head.whole, head.fits, head.drain), ("next", Cores(100), false, false, None));

  assert!(!leave(&params, "next").unwrap());
  assert!(matches!(take(&params, &request("first", &command, None)).unwrap(), TurnAnswer::Queued(_)));
  assert_eq!(minute_now(dir.path(), DRAIN_BAR).cause, Some(IdleCause::WholeHost));
  assert!(leave(&params, "lane").unwrap());
  note_host(dir.path(), Cores(0)).unwrap();
  let fits = minute_now(dir.path(), DRAIN_BAR);
  assert_eq!(
    (fits.cause, fits.head.map(|head| head.fits)),
    (None, Some(true)),
    "a head that fits starts at its next look"
  );
  let json = serde_json::to_string(&minute).unwrap();
  assert_eq!(serde_json::from_str::<TurnMinute>(&json).unwrap(), minute, "{json}");

  // a holder without a measure counts the whole host in its grace
  assert!(!leave(&params, "first").unwrap());
  assert_eq!(take(&params, &request("gate", &command, None)).unwrap(), TurnAnswer::Taken);
  assert!(matches!(take(&params, &request("lint", &command, Some(30))).unwrap(), TurnAnswer::Queued(_)));
  assert_eq!(minute_now(dir.path(), DRAIN_BAR).cause, Some(IdleCause::Slots), "before its command");
  note_live(&params, "gate", &command, 10);
  let whole = minute_now(dir.path(), DRAIN_BAR);
  assert_eq!(
    (whole.cause, whole.holders[0].whole, whole.holders[0].counted),
    (Some(IdleCause::WholeHolder), true, Cores(200)),
    "its command runs on 1 core"
  );
}

/// A cause, a drain state of a later build reads as `Other`, so a minute and a summary of a later agent still read
#[test]
fn a_value_of_a_later_build_reads_as_other() {
  let minute: TurnMinute = serde_json::from_str(
    r#"{"at_ms":1,"cores":20,"queue":2,"cause":"memory","head":{"run":"r","repo":"x","command":"c","need":2.0,"since_ms":0,"drain":{"state":"paused","for_ms":3}}}"#,
  )
  .unwrap();
  assert_eq!((minute.cause, minute.head.unwrap().drain), (Some(IdleCause::Other), Some(MinuteDrain::Other)));
  let totals: SeriesTotals = serde_json::from_str(r#"{"minutes":1,"waiting":1,"causes":[{"cause":"memory","minutes":1}]}"#).unwrap();
  assert_eq!(totals.causes[0].cause, Some(IdleCause::Other));
  assert!(totals.line(1).contains("a cause of a later build 1 min"), "{}", totals.line(1));
}

/// An exclusive run that holds, an exclusive head that waits for the holders, drains, or waits for a quiet host with no
/// run behind it to pass, each is a cause; a run behind a drain that ended and fits passes at the next look
#[test]
fn a_minute_names_the_phase_of_an_exclusive_run() {
  let dir = tempfile::tempdir().unwrap();
  let params = params(dir.path());
  let command = command();
  let exclusive = TurnRequest {
    exclusive: true,
    ..request("ab", &command, None)
  };
  assert_eq!(take(&params, &exclusive).unwrap(), TurnAnswer::Taken, "a free turn without a sample of the host");
  assert!(matches!(take(&params, &request("lint", &command, Some(20))).unwrap(), TurnAnswer::Queued(_)));
  let held = minute_now(dir.path(), DRAIN_BAR);
  assert_eq!(held.cause, Some(IdleCause::Exclusive));
  assert!(leave(&params, "ab").unwrap());
  assert!(!leave(&params, "lint").unwrap());

  assert_eq!(take(&params, &request("gate", &command, Some(80))).unwrap(), TurnAnswer::Taken);
  assert!(matches!(take(&params, &exclusive).unwrap(), TurnAnswer::Queued(_)));
  assert_eq!(minute_now(dir.path(), DRAIN_BAR).cause, Some(IdleCause::Pending));
  assert!(leave(&params, "gate").unwrap());

  note_live(&params, "bench", &command, 0);
  assert!(matches!(take(&params, &exclusive).unwrap(), TurnAnswer::Queued(_)));
  let draining = minute_now(dir.path(), DRAIN_BAR);
  assert_eq!(draining.cause, Some(IdleCause::Drain));
  assert!(matches!(draining.head.unwrap().drain, Some(MinuteDrain::Draining { .. })));
  assert_eq!(minute_now(dir.path(), Duration::ZERO).cause, Some(IdleCause::Quiet), "no run behind it");
  assert!(matches!(take(&params, &request("lint", &command, Some(20))).unwrap(), TurnAnswer::Queued(_)));
  let ended = minute_now(dir.path(), Duration::ZERO);
  assert_eq!(
    (ended.cause, ended.head.unwrap().passer.as_deref()),
    (None, Some("lint")),
    "the run behind an ended drain fits and passes at its next look"
  );

  // behind an ended drain the cause is of the run that may pass the exclusive head
  assert!(!leave(&params, "lint").unwrap());
  for (run, tenths) in [("big", 180), ("small", 10)] {
    assert!(matches!(take(&params, &request(run, &command, Some(tenths))).unwrap(), TurnAnswer::Queued(_)));
  }
  // the estimate of the start of the head reads the most of 30 s
  let mut window = HostWindow::default();
  for at in (0..=30_000).step_by(2_000) {
    window.push(now_ms() - 30_000 + at, Cores(100));
  }
  note_host_window(dir.path(), &window).unwrap();
  let past = minute_now(dir.path(), Duration::ZERO);
  assert_eq!(
    (past.cause, past.head.unwrap().passer.as_deref()),
    (Some(IdleCause::Cores), Some("big")),
    "18.0 beside 10.0 outside"
  );
}

/// A minute of a build that kept the dry backfill, with its `backfills` and `dry_holders`, still reads: the files of
/// past days hold them for 30 days
#[test]
fn a_minute_of_the_dry_backfill_still_reads() {
  let minute: TurnMinute = serde_json::from_str(
    r#"{"schema":1,"at_ms":1,"cores":20,"busy":13.0,"queue":2,"cause":"cores","backfills":[{"run":"r","command":"c","cores":3.0,"wall_ms":120000,"head":"h","head_start_ms":600000}],"dry_holders":1}"#,
  )
  .unwrap();
  assert_eq!((minute.at_ms, minute.queue, minute.cause, minute.busy), (1, 2, Some(IdleCause::Cores), Some(Cores(130))));
  let totals: SeriesTotals = serde_json::from_str(r#"{"minutes":1,"waiting":1,"causes":[],"backfill_minutes":1,"backfill_runs":1}"#).unwrap();
  assert_eq!((totals.minutes, totals.waiting), (1, 1));
}

/// The summary of the minutes: the minutes in which heavy runs waited, their idle cores by the mean busy cores of each
/// minute, by cause with the most idle core minutes first
#[test]
fn the_summary_of_the_minutes_gives_the_idle_cores_by_cause() {
  let at = |cause: Option<IdleCause>, queue: u32, busy: Option<u32>| TurnMinute {
    schema: SCHEMA,
    at_ms: 0,
    cores: 20,
    busy: busy.map(Cores),
    queue,
    cause,
    ..TurnMinute::default()
  };
  let minutes = [
    at(None, 0, Some(50)),
    at(Some(IdleCause::Drain), 3, Some(40)),
    at(Some(IdleCause::Drain), 3, Some(60)),
    at(Some(IdleCause::Cores), 5, Some(190)),
    at(Some(IdleCause::Cores), 5, None),
    at(None, 2, Some(100)),
  ];
  let totals = aggregate(&minutes);
  assert_eq!(
    totals,
    SeriesTotals {
      minutes: 6,
      waiting: 5,
      idle: Some(Cores(103)),
      causes: vec![
        CauseTotal {
          cause: Some(IdleCause::Drain),
          minutes: 2,
          idle: Some(Cores(150))
        },
        CauseTotal {
          cause: None,
          minutes: 1,
          idle: Some(Cores(100))
        },
        CauseTotal {
          cause: Some(IdleCause::Cores),
          minutes: 2,
          idle: Some(Cores(10))
        },
      ],
      outsiders: Vec::new(),
    }
  );
  assert_eq!(
    totals.line(90),
    "  heavy turn by the minute in the last 30 day(s): 6 min recorded, heavy runs waited in 5, 10.3 cores idle on average: an exclusive head drains 2 min at 15.0, the run that can start fitted 1 min at 10.0, the cores 2 min at 1.0"
  );
}

/// The summary sums the outsiders of the minutes by their command: the minutes that named each and its mean cores in
/// them, the most core minutes first, a process that a run left apart, and its line names them
#[test]
fn the_summary_sums_the_outsiders_of_the_minutes_by_their_command() {
  let outsider = |command: &str, cores: u32| Outsider {
    pid: 1,
    command: command.to_owned(),
    cores: Cores(cores),
    cwd: None,
    run: None,
  };
  let left = Outsider {
    run: Some("1-1".to_owned()),
    ..outsider("fseventsd", 10)
  };
  let minute = |at_ms: u64, outsiders: Vec<Outsider>| TurnMinute {
    at_ms,
    cores: 20,
    outsiders,
    ..TurnMinute::default()
  };
  let minutes = [
    minute(1, vec![outsider("fseventsd", 20), outsider("bazel(idea-1)", 80)]),
    minute(2, vec![outsider("bazel(idea-1)", 100)]),
    minute(3, vec![left]),
  ];
  let totals = aggregate(&minutes);
  assert_eq!(
    totals.outsiders,
    [
      OutsiderTotal {
        command: "bazel(idea-1)".to_owned(),
        minutes: 2,
        cores: Cores(90)
      },
      OutsiderTotal {
        command: "fseventsd".to_owned(),
        minutes: 1,
        cores: Cores(20)
      },
      OutsiderTotal {
        command: "fseventsd (left by an ended run)".to_owned(),
        minutes: 1,
        cores: Cores(10)
      },
    ]
  );
  assert!(
    totals
      .line(1)
      .ends_with("; outside the runs, in the minutes of a load of 4.0 or more: bazel(idea-1) 2 min at 9.0, fseventsd 1 min at 2.0, fseventsd (left by an ended run) 1 min at 1.0"),
    "{}",
    totals.line(1)
  );
}
