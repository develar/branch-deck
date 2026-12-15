use crate::branch_table::BranchTable;
use crate::facts::{BaselineRefusal, FactResult, Needs, PatronusOf, RobotsDigest, RobotsRead, derive_patronus};
use crate::patch::PatchRejected;
use crate::patronus_view::ContentMemo;
use crate::pull_request_facts::PullRequestWrite;
use crate::readiness_facts::ReadinessAnswer;
use crate::runtime::{FRAME_INTERVAL, GitSessionHost, PATCH_INTERVAL, RunSetup, SessionEnvironment, sleep_until};
use crate::session::SyncTicket;
use crate::session::{
  IDLE_LIMIT, OneClock, Ran, RunReporter, SessionEvent, SessionEventKind, SessionHost, SessionKey, Sessions, Subscriber, SubscriberGone, SubscriptionId, SyncRun, SyncedTable,
};
use crate::state::{Joined, View};
use crate::table::table_test::{branch_status, grouped, grouping, remote_at, run_sync, synced, unapplied};
use crate::table::{RemoteSubject, TableState};
use crate::warm_start::warm_start_test::answered_facts;
use crate::warm_start::{CachedSession, FRAME_SCHEMA, frame_of};
use domain_types::actions::{ActionBlocker, ActionId, Availability};
use domain_types::error::{ApiError, ErrorCode};
use domain_types::fixtures::{pull_request, robot};
use domain_types::landing::{BaselinePush, FactWait, LandFact, LandedBy, LandingFix, LandingRefusal, StackCommit};
use domain_types::landing_route::{LandingRemote, LandingRoute, LandingSetting, LocalGitHub, RouteGate};
use domain_types::next_step::{NextStep, StepBlocker, StepRow};
use domain_types::patronus::{
  BranchReviewReadiness, EstimateBasis, FinishedRobot, PatronusAvailability, PatronusRobot, PatronusRobotStatus, PatronusRobotsResult, ReviewReadiness, RobotEstimate,
};
use domain_types::pull_request::{
  KnownMergedPullRequests, MergedPullRequest, MergedPullRequests, PullRequestAvailability, PullRequestsResult, Reviewer, ReviewerState, ViewerPermission,
};
use domain_types::reason::Reason;
use domain_types::repository_view::{LandingNeeds, PatronusView};
use domain_types::session::{
  BranchStatus, Demand, FactFamily, FactRefreshReason, FactState, PatronusPart, RepositoryView, SyncOutcome, SyncReason, SyncState, SyncStep, TableChanges, Version, ViewPatch,
};
use domain_types::stack::BlockReason;
use domain_types::worktree_epoch::WorktreeEpoch;
use domain_types::{BranchSyncStatus, CommitSyncStatus, ProgressReporter, RemoteStatusUpdate, SyncEvent};
use git_executor::git_command_executor::GitCommandExecutor;
use pretty_assertions::assert_eq;
use std::collections::{HashSet, VecDeque};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use sync_core::sync::{SyncDeferred, SyncOptions, SyncReport};
use sync_core::sync_inputs::SyncInputs;
use sync_utils::clock::TestClock;
use test_utils::git_test_utils::{TestRepo, TestWorktree};
use tokio::sync::Notify;
use tokio::time::Instant;

#[path = "session_test/archive_test.rs"]
mod archive_test;

/// The patches a window got
#[derive(Clone, Default)]
struct Window {
  patches: Arc<Mutex<Vec<ViewPatch>>>,
}

impl Window {
  fn take(&self) -> Vec<ViewPatch> {
    std::mem::take(&mut self.patches.lock().unwrap())
  }
}

impl Subscriber for Window {
  fn send(&self, patch: &ViewPatch) -> Result<(), SubscriberGone> {
    self.patches.lock().map_err(|_poisoned| SubscriberGone)?.push(patch.clone());
    Ok(())
  }
}

/// One scripted run: its events, each followed by `pace` on the runtime's clock, then its result once `gate` (if any)
/// is notified
struct Script {
  events: Vec<SyncEvent>,
  pace: Duration,
  result: Result<SyncReport, ApiError>,
  gate: Option<Arc<Notify>>,
  /// The table the run leaves; empty for most scripts, whose tables are of no repository
  table: BranchTable,
}

/// A host whose runs play scripts in order and whose fingerprint is what the test sets
#[derive(Default)]
struct ScriptedHost {
  scripts: Mutex<VecDeque<Script>>,
  /// Each run asks the merged pull requests of the session, as a check that conflicts does, and records the revision
  /// they answered
  asks_merged: Mutex<bool>,
  /// The check of each run asks them as its script ends, after its gate, as a check after a replay that took a while
  asks_merged_late: Mutex<bool>,
  merged_asked: Arc<Mutex<Vec<Option<u64>>>>,
  inputs: Mutex<Option<SyncInputs>>,
  runs: Mutex<u32>,
  checks: Mutex<u32>,
  /// How long a read of the inputs takes to answer after it read and counted them, as a blocking thread that a loaded
  /// machine preempts: a wait for the count alone goes on before the check answered
  late_answer: Mutex<Duration>,
  /// A read of the inputs waits for this gate once it counted, while the test holds it
  inputs_gate: Mutex<Option<std::sync::mpsc::Receiver<()>>>,
  /// The reporter of every run, which a test may keep using after its run ended
  reporters: Mutex<Vec<RunReporter>>,
  /// When each event of the runs was sent, on the runtime's clock
  sent_at: Arc<Mutex<Vec<Instant>>>,
  /// The `keep` of each prune of the review refs, as it ran
  prunes: Mutex<Option<tokio::sync::mpsc::UnboundedSender<Vec<u32>>>>,
  /// The prunes to hold, the next first: each says that it started, then waits for its release before it runs
  /// (`ScriptedHost::hold_prune`)
  prune_gates: Mutex<VecDeque<(tokio::sync::oneshot::Sender<()>, std::sync::mpsc::Receiver<()>)>>,
  /// The frame a session that opens reads, and whether its worktree was synced before
  frame: Mutex<Option<CachedSession>>,
  /// The history of the finished robots a session that opens reads, and each history a session had the host keep
  robot_history: Mutex<Vec<FinishedRobot>>,
  recorded_histories: Mutex<Vec<Vec<FinishedRobot>>>,
  synced_before: Mutex<bool>,
  /// The epoch of every worktree (`SessionHost::epoch`): the lease of a slot of a pool; `NotASlot` by default
  epoch: Mutex<WorktreeEpoch>,
  /// The frames the sessions saved, in order, and a notice of each
  saves: Mutex<Vec<CachedSession>>,
  saved: Notify,
  /// The derivations of the Patronus view and the computations of the landing needs that ran
  derivations: Mutex<u32>,
  needs_computed: Mutex<u32>,
  /// While set, a derivation of the Patronus view says that it started and waits for the release
  view_gate: Mutex<Option<ViewGate>>,
  /// The worktree and the baseline of each table a sync committed, in order (`SessionHost::table_committed`)
  commits: Mutex<Vec<(String, String)>>,
  /// The numbers of the waiting requests each listing asked to read ahead (`SessionHost::review_requests_listed`)
  read_ahead: Mutex<Vec<Vec<u32>>>,
  /// The lease and the time of each hide of the Landed island (`SessionHost::hide_landed`), in order
  hidden: Mutex<Vec<(WorktreeEpoch, u64)>>,
}

/// What holds the derivations of the Patronus view of a `ScriptedHost` (`ScriptedHost::hold_views`)
struct ViewGate {
  started: tokio::sync::mpsc::UnboundedSender<()>,
  release: std::sync::mpsc::Receiver<()>,
}

impl ScriptedHost {
  fn push(&self, events: Vec<SyncEvent>, result: Result<SyncReport, ApiError>) {
    self.push_gated(events, result, None);
  }

  /// Holds the next prune of the review refs not held yet: the first answer resolves once it started, and it runs once
  /// the second sends or goes
  fn hold_prune(&self) -> (tokio::sync::oneshot::Receiver<()>, std::sync::mpsc::Sender<()>) {
    let (started, on_start) = tokio::sync::oneshot::channel();
    let (release, released) = std::sync::mpsc::channel();
    self.prune_gates.lock().unwrap().push_back((started, released));
    (on_start, release)
  }

  fn push_gated(&self, events: Vec<SyncEvent>, result: Result<SyncReport, ApiError>, gate: Option<Arc<Notify>>) {
    let pace = Duration::ZERO;
    self.scripts.lock().unwrap().push_back(Script {
      events,
      pace,
      result,
      gate,
      table: BranchTable::default(),
    });
  }

  /// A run that leaves `table`
  fn push_table(&self, events: Vec<SyncEvent>, result: Result<SyncReport, ApiError>, table: BranchTable) {
    self.push_table_gated(events, result, table, None);
  }

  /// A run that leaves `table` once `gate` (if any) is notified
  fn push_table_gated(&self, events: Vec<SyncEvent>, result: Result<SyncReport, ApiError>, table: BranchTable, gate: Option<Arc<Notify>>) {
    let pace = Duration::ZERO;
    self.scripts.lock().unwrap().push_back(Script {
      events,
      pace,
      result,
      gate,
      table,
    });
  }

  /// From now on, each derivation of the Patronus view says that it started and waits for a release
  fn hold_views(&self) -> (tokio::sync::mpsc::UnboundedReceiver<()>, std::sync::mpsc::Sender<()>) {
    let (started, starts) = tokio::sync::mpsc::unbounded_channel();
    let (releases, release) = std::sync::mpsc::channel();
    *self.view_gate.lock().unwrap() = Some(ViewGate { started, release });
    (starts, releases)
  }

  fn derivations(&self) -> u32 {
    *self.derivations.lock().unwrap()
  }

  /// A run whose events stream over time: `pace` after each
  fn push_paced(&self, events: Vec<SyncEvent>, result: Result<SyncReport, ApiError>, pace: Duration) {
    self.scripts.lock().unwrap().push_back(Script {
      events,
      pace,
      result,
      gate: None,
      table: BranchTable::default(),
    });
  }

  fn set_inputs(&self, rest: u64) {
    *self.inputs.lock().unwrap() = Some(SyncInputs { rest, ..SyncInputs::default() });
  }

  fn runs(&self) -> u32 {
    *self.runs.lock().unwrap()
  }

  /// A host whose worktree was synced before, with `frame`
  fn with_frame(frame: Option<CachedSession>) -> Self {
    let host = Self::default();
    *host.frame.lock().unwrap() = frame;
    *host.synced_before.lock().unwrap() = true;
    host
  }

  /// The frames saved so far once there are `count`
  async fn saved(&self, count: usize) -> Vec<CachedSession> {
    loop {
      let notified = self.saved.notified();
      let saves = self.saves.lock().unwrap().clone();
      if saves.len() >= count {
        return saves;
      }
      notified.await;
    }
  }
}

impl SessionHost for ScriptedHost {
  fn inputs(&self, _key: &SessionKey) -> Option<SyncInputs> {
    let inputs = self.inputs.lock().unwrap().clone();
    *self.checks.lock().unwrap() += 1;
    std::thread::sleep(*self.late_answer.lock().unwrap());
    let gate = self.inputs_gate.lock().unwrap().take();
    if let Some(gate) = gate {
      let _ = gate.recv();
    }
    inputs
  }

  fn run(&self, _key: &SessionKey, _opened: WorktreeEpoch, merged: Arc<dyn MergedPullRequests>, reporter: RunReporter) -> SyncRun {
    *self.runs.lock().unwrap() += 1;
    let late = *self.asks_merged_late.lock().unwrap();
    let asks = *self.asks_merged.lock().unwrap();
    if asks && !late {
      // as the update check of a sync whose replay conflicts asks them
      let revision = merged.merged_since(0).map(|known| known.revision);
      self.merged_asked.lock().unwrap().push(revision);
    }
    let merged_asked = Arc::clone(&self.merged_asked);
    let script = self
      .scripts
      .lock()
      .unwrap()
      .pop_front()
      .unwrap_or_else(|| panic!("a script for every run, run {}", *self.runs.lock().unwrap()));
    self.reporters.lock().unwrap().push(reporter.clone());
    let sent_at = Arc::clone(&self.sent_at);
    Box::pin(async move {
      for event in script.events {
        sent_at.lock().unwrap().push(Instant::now());
        reporter.send(event).unwrap();
        if !script.pace.is_zero() {
          tokio::time::sleep(script.pace).await;
        }
      }
      if let Some(gate) = script.gate {
        gate.notified().await;
      }
      if asks && late {
        let revision = merged.merged_since(0).map(|known| known.revision);
        merged_asked.lock().unwrap().push(revision);
      }
      let table = script.table;
      script.result.map(|report| Ran::Synced(Box::new(SyncedTable { report, table })))
    })
  }

  fn syncs_on_focus(&self, _key: &SessionKey) -> bool {
    true
  }

  /// By the hashes only: the scripted tables are of no repository, so what the content tells is unknown
  fn derive_patronus(&self, key: &SessionKey, of: &PatronusOf<'_>, memo: &ContentMemo) -> Result<PatronusView, ApiError> {
    *self.derivations.lock().unwrap_or_else(PoisonError::into_inner) += 1;
    if let Some(gate) = self.view_gate.lock().unwrap_or_else(PoisonError::into_inner).as_ref() {
      let _ = gate.started.send(());
      let _ = gate.release.recv();
    }
    Ok(derive_patronus(&GitCommandExecutor::new(), &key.worktree, of, memo).unwrap_or_else(|failed| failed.view))
  }

  fn landing_needs(&self, _key: &SessionKey, _landed: &HashSet<String>) -> Result<Needs, ApiError> {
    *self.needs_computed.lock().unwrap_or_else(PoisonError::into_inner) += 1;
    Ok(Needs::new())
  }

  fn prune_review_refs(&self, _key: &SessionKey, keep: &[u32]) {
    let gate = self.prune_gates.lock().unwrap().pop_front();
    if let Some((started, release)) = gate {
      let _ = started.send(());
      let _ = release.recv();
    }
    if let Some(prunes) = self.prunes.lock().unwrap().as_ref() {
      let _ = prunes.send(keep.to_vec());
    }
  }

  fn frame(&self, _key: &SessionKey) -> Option<CachedSession> {
    self.frame.lock().unwrap().clone()
  }

  fn save_frame(&self, frame: &CachedSession) {
    self.saves.lock().unwrap().push(frame.clone());
    self.saved.notify_waiters();
  }

  fn synced_before(&self, _key: &SessionKey) -> bool {
    *self.synced_before.lock().unwrap()
  }

  fn robot_history(&self, _key: &SessionKey) -> Vec<FinishedRobot> {
    self.robot_history.lock().unwrap().clone()
  }

  fn record_robot_history(&self, _key: &SessionKey, history: &[FinishedRobot]) {
    self.recorded_histories.lock().unwrap().push(history.to_vec());
  }

  fn epoch(&self, _key: &SessionKey) -> WorktreeEpoch {
    self.epoch.lock().unwrap().clone()
  }

  fn review_requests_listed(&self, _key: &SessionKey, requests: Vec<domain_types::review_request::ReviewRequest>) {
    self.read_ahead.lock().unwrap().push(requests.iter().map(|request| request.number).collect());
  }

  fn table_committed(&self, key: &SessionKey, table: &BranchTable) {
    self.commits.lock().unwrap().push((key.worktree.clone(), table.baseline.clone()));
  }

  fn unix_now(&self, _key: &SessionKey) -> u32 {
    CHECKED_AT
  }

  fn hide_landed(&self, _key: &SessionKey, epoch: &WorktreeEpoch, landed_at: u64) {
    self.hidden.lock().unwrap().push((epoch.clone(), landed_at));
  }
}

/// Now on the clock of the scripted host (`SessionHost::unix_now`)
const CHECKED_AT: u32 = 1_795_000_000;

fn key(worktree: &str) -> SessionKey {
  SessionKey {
    worktree: worktree.to_string(),
    prefix: "test".to_string(),
  }
}

fn scripted(host: &Arc<ScriptedHost>) -> (Sessions, TestClock) {
  let clock = TestClock::new();
  let sessions = Sessions::new(
    tokio::runtime::Handle::current(),
    Arc::clone(host) as Arc<dyn SessionHost>,
    Arc::new(OneClock(Arc::new(clock.clone()))),
  );
  (sessions, clock)
}

/// Sessions on the scripted host, with a window on the session of `/repo`
async fn watched(host: &Arc<ScriptedHost>) -> (Sessions, SessionKey) {
  let (sessions, _clock) = scripted(host);
  let key = key("/repo");
  sessions.subscribe(&key, Box::new(Window::default())).await.unwrap();
  (sessions, key)
}

/// The events of a sync that builds `auth` with one commit
fn auth_built() -> Vec<SyncEvent> {
  vec![
    grouping(vec![grouped("auth", &["a1"])]),
    synced("auth", "a1", CommitSyncStatus::Created),
    branch_status("auth", BranchSyncStatus::Created),
    SyncEvent::UnappliedBranchesFound { branches: Vec::new() },
  ]
}

/// A scripted host whose inputs read the same until the test changes them, with two runs that build auth
fn two_runs_of_auth() -> Arc<ScriptedHost> {
  let host = Arc::new(ScriptedHost::default());
  host.set_inputs(1);
  host.push(auth_built(), Ok(report(false, &[])));
  host.push(auth_built(), Ok(report(false, &[])));
  host
}

fn report(retry: bool, not_built: &[&str]) -> SyncReport {
  SyncReport {
    retry,
    not_built: not_built.iter().map(|name| ((*name).to_string(), BlockReason::Error)).collect(),
    ..SyncReport::default()
  }
}

/// How the request of `ticket` ended, without the version of its answer
async fn outcome(ticket: SyncTicket) -> Result<SyncOutcome, ApiError> {
  ticket.wait().await.map(|answer| answer.outcome)
}

/// Sessions on `host`, whose next run builds `auth` once the gate opens, and a window on the session of `/repo` with the
/// view it got
async fn gated_window(host: &Arc<ScriptedHost>) -> (Sessions, SessionKey, Arc<Notify>, Window, RepositoryView) {
  let gate = Arc::new(Notify::new());
  host.push_gated(auth_built(), Ok(report(false, &[])), Some(Arc::clone(&gate)));
  let (sessions, _clock) = scripted(host);
  let key = key("/repo");
  let window = Window::default();
  let (_, view) = sessions.subscribe(&key, Box::new(window.clone())).await.unwrap();
  (sessions, key, gate, window, view)
}

async fn snapshot(sessions: &Sessions, key: &SessionKey) -> RepositoryView {
  sessions.get_snapshot(key).await.unwrap()
}

/// A window shows the session of a worktree never synced: a focus and a stamp run nothing, as its first sync is the
/// user's. `brd sync` in a terminal marks the worktree synced (`SessionHost::synced_before`, read again for them): the
/// next stamp syncs it, and so would a focus
#[tokio::test]
async fn a_focus_and_a_stamp_sync_a_worktree_never_synced_only_once_brd_synced_it() {
  let host = Arc::new(ScriptedHost::default());
  host.push(auth_built(), Ok(report(false, &[])));
  let (sessions, key) = watched(&host).await;
  assert_eq!(outcome(sessions.set_window_focus(&key, true).unwrap()).await, Ok(SyncOutcome::Skipped));
  assert_eq!(outcome(sessions.sync(&key, SyncReason::Stamp)).await, Ok(SyncOutcome::Skipped));
  assert_eq!(host.runs(), 0);

  *host.synced_before.lock().unwrap() = true;
  assert_eq!(outcome(sessions.sync(&key, SyncReason::Stamp)).await, Ok(SyncOutcome::Synced));
  assert_eq!(host.runs(), 1);
  assert_eq!(snapshot(&sessions, &key).await.order, ["auth"]);
}

/// The view says whether the session syncs of itself (`RepositoryView::synced`), which the page reads for the Ready to
/// Sync card and never decides itself: false for a worktree never synced; true by the patch of the stamp that read the
/// mark of a `brd sync`; true in the first view of a session of a worktree synced before; and true by the
/// patch of the first table a sync of the user committed
#[tokio::test]
async fn the_view_says_the_session_syncs_of_itself_once_the_worktree_was_synced() {
  let host = Arc::new(ScriptedHost::default());
  host.push(auth_built(), Ok(report(false, &[])));
  let (sessions, _clock) = scripted(&host);
  let key = key("/repo");
  let window = Window::default();
  let (_, view) = sessions.subscribe(&key, Box::new(window.clone())).await.unwrap();
  assert!(!view.synced);
  assert_eq!(outcome(sessions.sync(&key, SyncReason::Stamp)).await, Ok(SyncOutcome::Skipped));
  assert!(window.take().iter().all(|patch| patch.changes.synced.is_none()));

  *host.synced_before.lock().unwrap() = true;
  assert_eq!(outcome(sessions.sync(&key, SyncReason::Stamp)).await, Ok(SyncOutcome::Synced));
  let marked: Vec<_> = window.take().iter().filter_map(|patch| patch.changes.synced).collect();
  assert_eq!(marked, [true]);
  assert!(snapshot(&sessions, &key).await.synced);

  // another session of a worktree synced before: its first view says so
  let other = self::key("/other");
  let (_, view) = sessions.subscribe(&other, Box::new(Window::default())).await.unwrap();
  assert!(view.synced);

  // a worktree never synced, whose first sync the user asked: the patch of its table says it
  let host = Arc::new(ScriptedHost::default());
  host.push(auth_built(), Ok(report(false, &[])));
  let (sessions, _clock) = scripted(&host);
  let window = Window::default();
  sessions.subscribe(&key, Box::new(window.clone())).await.unwrap();
  assert_eq!(outcome(sessions.sync(&key, SyncReason::Manual)).await, Ok(SyncOutcome::Synced));
  let marked: Vec<_> = window.take().iter().filter_map(|patch| patch.changes.synced).collect();
  assert_eq!(marked, [true]);
}

/// A rewrite the user asked is a sync of the user too: after one whose sync failed, which committed no table, a focus of
/// the session checks what a sync reads as after the user's Sync, and answers the error of that sync while nothing
/// changed, where it was skipped before
#[tokio::test]
async fn a_focus_after_a_rewrite_whose_sync_failed_checks_the_inputs() {
  let host = Arc::new(ScriptedHost::default());
  host.set_inputs(1);
  let error = ApiError::internal("broken");
  host.push(Vec::new(), Err(error.clone()));
  let (sessions, key) = watched(&host).await;
  assert_eq!(outcome(sessions.set_window_focus(&key, true).unwrap()).await, Ok(SyncOutcome::Skipped));

  assert_eq!(outcome(sessions.sync(&key, SyncReason::AfterRewrite)).await, Err(error.clone()));
  assert_eq!(outcome(sessions.set_window_focus(&key, true).unwrap()).await, Err(error));
  assert_eq!(host.runs(), 1, "the focus ran nothing");
}

/// The ticket of a request resolves when the run that serves it ends: a request during a run waits for the quiet
/// follow-up, the first one does not; every patch the window got leads to the snapshot
#[tokio::test]
async fn a_ticket_resolves_when_its_run_ends_not_the_chain() {
  let host = Arc::new(ScriptedHost::default());
  host.push(auth_built(), Ok(report(false, &[])));
  let (sessions, key, gate, window, empty) = gated_window(&host).await;

  let first = sessions.sync(&key, SyncReason::Manual);
  let second = sessions.sync(&key, SyncReason::AfterRewrite);
  // the follow-up is held by its gate: the first ticket does not wait for it
  assert_eq!(outcome(first).await, Ok(SyncOutcome::Synced));
  gate.notify_one();
  let second = second.wait().await.unwrap();
  assert_eq!(second.outcome, SyncOutcome::Synced);
  assert_eq!(host.runs(), 2);

  let mut view = empty;
  for patch in window.take() {
    crate::patch::apply_patch(&mut view, patch).unwrap();
  }
  let snapshot = snapshot(&sessions, &key).await;
  assert_eq!(view, snapshot);
  // the answer names the version its run's last patch brought the view to
  assert_eq!(second.version, snapshot.version);
  assert_eq!(snapshot.sync, SyncState::Idle);
  assert_eq!(snapshot.branches["auth"].sync.status, BranchStatus::Created);
}

/// The events of a run that is not in flight any more never reach the table: the run is the actor's, not the sender's
#[tokio::test]
async fn the_late_events_of_an_ended_run_are_dropped() {
  let host = Arc::new(ScriptedHost::default());
  host.push(auth_built(), Ok(report(false, &[])));
  host.push(auth_built(), Ok(report(false, &[])));
  let (sessions, key) = watched(&host).await;
  sessions.sync(&key, SyncReason::Manual).wait().await.unwrap();
  sessions.sync(&key, SyncReason::Manual).wait().await.unwrap();
  let synced = snapshot(&sessions, &key).await;

  let reporters = host.reporters.lock().unwrap().clone();
  for reporter in reporters {
    reporter.send(grouping(vec![grouped("ghost", &["g1"])])).unwrap();
  }
  // a change outside a sync sends its patch at once, with whatever else changed
  assert_eq!(sessions.apply(&key, |_| {}).version().await, Some(synced.version));
  assert_eq!(snapshot(&sessions, &key).await, synced);
}

/// Focuses during a run cost one check of the inputs after it, and no run when the run saw them
#[tokio::test]
async fn a_focus_during_a_run_is_one_check_after_it() {
  let host = Arc::new(ScriptedHost::default());
  host.set_inputs(1);
  host.push(auth_built(), Ok(report(false, &[])));
  let gate = Arc::new(Notify::new());
  host.push_gated(auth_built(), Ok(report(false, &[])), Some(Arc::clone(&gate)));
  let (sessions, key) = watched(&host).await;
  assert_eq!(outcome(sessions.sync(&key, SyncReason::Open)).await, Ok(SyncOutcome::Synced));
  let checks_after_open = *host.checks.lock().unwrap();

  let manual = sessions.sync(&key, SyncReason::Manual);
  let focuses = [sessions.set_window_focus(&key, true).unwrap(), sessions.set_window_focus(&key, true).unwrap()];
  gate.notify_one();
  assert_eq!(outcome(manual).await, Ok(SyncOutcome::Synced));
  for focus in focuses {
    assert_eq!(outcome(focus).await, Ok(SyncOutcome::Unchanged));
  }
  assert_eq!(host.runs(), 2);
  // one read before the manual run, one check after the chain
  assert_eq!(*host.checks.lock().unwrap() - checks_after_open, 2);
}

/// The check of a focus that finds the inputs as the last sync read them is a fact of the session: every window of it
/// gets its time in the patch before the answer, which names its version, and a run that ends after it takes it back, as
/// it read the inputs anew; the check of an open says nothing
#[tokio::test]
async fn a_focus_that_finds_nothing_changed_is_told_to_every_window_until_a_run_ends() {
  let host = two_runs_of_auth();
  let (sessions, _clock) = scripted(&host);
  let key = key("/repo");
  let windows = [Window::default(), Window::default()];
  for window in &windows {
    sessions.subscribe(&key, Box::new(window.clone())).await.unwrap();
  }
  assert_eq!(outcome(sessions.sync(&key, SyncReason::Open)).await, Ok(SyncOutcome::Synced));
  assert_eq!(snapshot(&sessions, &key).await.inputs_checked_at, None, "no check before the first sync");
  // a window that watches the session anew checks the inputs too, which says nothing a focus asked
  assert_eq!(outcome(sessions.sync(&key, SyncReason::Open)).await, Ok(SyncOutcome::Unchanged));
  assert_eq!(snapshot(&sessions, &key).await.inputs_checked_at, None, "an open is no check of a focus");
  for window in &windows {
    window.take();
  }

  let answer = sessions.set_window_focus(&key, true).unwrap().wait().await.unwrap();
  assert_eq!(answer.outcome, SyncOutcome::Unchanged);
  for window in &windows {
    let patches = window.take();
    let checks: Vec<_> = patches.iter().map(|patch| patch.changes.inputs_checked_at).collect();
    assert_eq!(checks, [Some(Some(CHECKED_AT))], "each window gets the check once");
    assert_eq!(patches[0].next, answer.version, "the answer names the version of the check");
  }
  assert_eq!(snapshot(&sessions, &key).await.inputs_checked_at, Some(CHECKED_AT));

  // a commit in a terminal: the focus runs, and the check before it is no answer any more
  host.set_inputs(2);
  assert_eq!(outcome(sessions.set_window_focus(&key, true).unwrap()).await, Ok(SyncOutcome::Synced));
  assert_eq!(snapshot(&sessions, &key).await.inputs_checked_at, None);
  for window in &windows {
    let cleared = window.take().iter().filter(|patch| patch.changes.inputs_checked_at == Some(None)).count();
    assert_eq!(cleared, 1, "each window hears that the check is gone");
  }
  assert_eq!(host.runs(), 2);
}

/// Each session syncs on its own scheduler (a window that opens another repository while the sync of the first one
/// runs): held in its run, the sync of /repo makes the sync of /other wait for nothing, and ends once let go
#[tokio::test]
async fn the_sync_of_another_session_ends_while_the_sync_of_one_is_held() {
  let host = Arc::new(ScriptedHost::default());
  let (sessions, key, gate, _window, _view) = gated_window(&host).await;
  let held = sessions.sync(&key, SyncReason::Manual);
  while host.runs() == 0 {
    tokio::task::yield_now().await;
  }
  host.push(auth_built(), Ok(report(false, &[])));
  let other = self::key("/other");
  sessions.subscribe(&other, Box::new(Window::default())).await.unwrap();
  assert_eq!(outcome(sessions.sync(&other, SyncReason::Open)).await, Ok(SyncOutcome::Synced));
  assert_eq!(snapshot(&sessions, &other).await.branches["auth"].sync.status, BranchStatus::Created);
  assert!(matches!(snapshot(&sessions, &key).await.sync, SyncState::Running { .. }), "the sync of /repo is still held");

  gate.notify_one();
  assert_eq!(outcome(held).await, Ok(SyncOutcome::Synced));
  assert_eq!(host.runs(), 2);
}

/// A run whose report asks for a retry runs once more, its unbuilt branches `Syncing` meanwhile; a second ask is not
/// retried
#[tokio::test]
async fn a_moved_branch_is_retried_once_and_syncing_until_then() {
  let host = Arc::new(ScriptedHost::default());
  let gate = Arc::new(Notify::new());
  let mut moved = auth_built();
  moved[2] = branch_status("auth", BranchSyncStatus::Error);
  host.push(moved.clone(), Ok(report(true, &["auth"])));
  host.push_gated(Vec::new(), Ok(report(true, &["auth"])), Some(Arc::clone(&gate)));
  let (sessions, key) = watched(&host).await;
  let ticket = sessions.sync(&key, SyncReason::Manual);
  // the retry holds: the row says `Syncing`, and the sync still runs
  while host.runs() < 2 {
    tokio::task::yield_now().await;
  }
  let during = loop {
    let view = snapshot(&sessions, &key).await;
    if view.branches.get("auth").is_some_and(|branch| branch.sync.status == BranchStatus::Syncing) {
      break view;
    }
    tokio::task::yield_now().await;
  };
  assert!(matches!(during.sync, SyncState::Running { .. }));
  gate.notify_one();
  assert_eq!(outcome(ticket).await, Ok(SyncOutcome::Synced));
  assert_eq!(host.runs(), 2, "one retry");
}

/// A sync that commits its table tells the host once, with that table, so the app reads ahead what its windows will
/// ask of it; a run the sync retries and a failed sync tell it nothing (`SessionHost::table_committed`)
#[tokio::test]
async fn the_host_hears_each_table_a_sync_commits() {
  let host = Arc::new(ScriptedHost::default());
  let table = BranchTable {
    baseline: "origin/master".to_string(),
    ..BranchTable::default()
  };
  host.push(auth_built(), Ok(report(true, &["auth"])));
  host.push_table(Vec::new(), Ok(report(false, &[])), table);
  host.push(Vec::new(), Err(ApiError::internal("broken")));
  let (sessions, key) = watched(&host).await;
  assert_eq!(outcome(sessions.sync(&key, SyncReason::Manual)).await, Ok(SyncOutcome::Synced));
  assert_eq!(host.runs(), 2, "one retry");
  assert_eq!(outcome(sessions.sync(&key, SyncReason::Manual)).await, Err(ApiError::internal("broken")));
  assert_eq!(*host.commits.lock().unwrap(), [("/repo".to_string(), "origin/master".to_string())]);
}

/// The events of a sync that builds `auth`, whose grouping names `landing`
fn auth_built_on(landing: LandingRemote) -> Vec<SyncEvent> {
  let mut events = auth_built();
  if let SyncEvent::BranchesGrouped { landing: grouped, .. } = &mut events[0] {
    **grouped = landing;
  }
  events
}

/// The patches a window on `/repo` gets of a sync that builds `auth`, whose grouping names `landing`
async fn patches_of_a_sync_on(landing: LandingRemote) -> Vec<ViewPatch> {
  let host = Arc::new(ScriptedHost::default());
  let (sessions, _clock) = scripted(&host);
  synced_window_with(&sessions, &host, "/repo", auth_built_on(landing)).await.2
}

/// What the patches of a window say of the robots and of the pull requests of the remote, with the branches they bring:
/// per patch, its branches, the availability of Patronus, of GitHub
fn remote_heads(patches: &[ViewPatch]) -> Vec<(Vec<String>, Option<PatronusAvailability>, Option<PullRequestAvailability>)> {
  patches
    .iter()
    .map(|patch| {
      let facts = patch.changes.facts.as_ref();
      (
        patch.changes.branches.keys().cloned().collect::<Vec<String>>(),
        facts
          .and_then(|facts| facts.robots.as_ref()?.head.as_ref()?.value.as_ref())
          .map(|head| head.availability.clone()),
        facts.and_then(|facts| facts.pull_requests.as_ref()?.head.as_ref()?.value.clone()),
      )
    })
    .filter(|(branches, robots, pull_requests)| !branches.is_empty() || robots.is_some() || pull_requests.is_some())
    .collect()
}

/// What git tells of the remote without a request comes with the rows of a sync, in their patch: a repository Patronus
/// doesn't know has no robots, branches on no repository of GitHub no pull requests, so a row shows its first push with
/// itself (openspec/specs/branch/branch-row/spec.md). A repository Patronus knows, on GitHub, waits for their answers
#[tokio::test]
async fn the_facts_git_tells_of_the_remote_come_with_the_rows_of_a_sync() {
  let off_services = LandingRemote {
    github: LocalGitHub::None,
    ..LandingRemote::default()
  };
  assert_eq!(
    remote_heads(&patches_of_a_sync_on(off_services).await),
    [(vec!["auth".to_string()], Some(PatronusAvailability::NotPatronus), Some(PullRequestAvailability::NotGitHub))]
  );
  let on_services = LandingRemote {
    patronus_host: true,
    patronus: true,
    github: LocalGitHub::Repository {
      name: "acme/monorepo".to_string(),
    },
    ..LandingRemote::default()
  };
  assert_eq!(remote_heads(&patches_of_a_sync_on(on_services).await), [(vec!["auth".to_string()], None, None)]);
}

/// A failed sync keeps the table of the sync before, its rows as they were, with the error; a deferred one keeps it
/// too and says nothing failed, only why it waits (`Deferred`), until the next run; its ticket gets the code. So does a
/// sync whose commits ahead do not build on the baseline (a server served another repository as master), with the
/// history the page names
#[tokio::test]
async fn a_failed_sync_keeps_the_table() {
  let host = Arc::new(ScriptedHost::default());
  host.push(auth_built(), Ok(report(false, &[])));
  host.push(vec![grouping(vec![grouped("other", &["o1"])])], Err(ApiError::internal("broken")));
  let deferred = ApiError::new(ErrorCode::OperationInProgress, SyncDeferred::OperationInProgress("rebase").to_string());
  host.push(Vec::new(), Err(deferred.clone()));
  let refusal = SyncDeferred::UnrelatedHistory {
    branch: "master".to_string(),
    baseline: "origin/master".to_string(),
    root: "41b940fd533a6fb7cdac7dd16052a3968da12f64".to_string(),
    shallow: false,
  };
  let unrelated = ApiError::new(refusal.code(), refusal.to_string()).with_details(refusal.details().unwrap());
  host.push(Vec::new(), Err(unrelated.clone()));
  host.push(auth_built(), Ok(report(false, &[])));
  let (sessions, key) = watched(&host).await;
  sessions.sync(&key, SyncReason::Manual).wait().await.unwrap();
  let synced = snapshot(&sessions, &key).await;

  assert_eq!(outcome(sessions.sync(&key, SyncReason::Manual)).await, Err(ApiError::internal("broken")));
  let failed = snapshot(&sessions, &key).await;
  assert_eq!(
    failed.sync,
    SyncState::Failed {
      error: ApiError::internal("broken")
    }
  );
  assert_eq!((&failed.order, &failed.branches), (&synced.order, &synced.branches));

  assert_eq!(outcome(sessions.sync(&key, SyncReason::Manual)).await, Err(deferred.clone()));
  let deferred_view = snapshot(&sessions, &key).await;
  assert_eq!(deferred_view.sync, SyncState::Deferred { error: deferred });
  assert_eq!(deferred_view.branches, synced.branches);

  assert_eq!(outcome(sessions.sync(&key, SyncReason::Manual)).await, Err(unrelated.clone()));
  let unrelated_view = snapshot(&sessions, &key).await;
  assert_eq!(unrelated_view.sync, SyncState::Deferred { error: unrelated });
  assert_eq!((&unrelated_view.order, &unrelated_view.branches), (&synced.order, &synced.branches));

  assert_eq!(outcome(sessions.sync(&key, SyncReason::Manual)).await, Ok(SyncOutcome::Synced));
  assert_eq!(snapshot(&sessions, &key).await.sync, SyncState::Idle);
}

/// A failed sync is not repeated on every focus: a focus that finds what the failed run read reads the fingerprint (two
/// processes), answers the error and leaves the view as it is; a commit since runs again
#[tokio::test]
async fn a_focus_after_a_failed_sync_reads_only_the_fingerprint() {
  // no commit yet: the sync fails
  let repo = TestRepo::new();
  let key = SessionKey {
    worktree: repo.path_str().to_string(),
    prefix: "test".to_string(),
  };
  let (git, sessions, window) = watched_with_focus(&key, true).await;
  // the user's Sync: the session syncs of itself from then on, also after a run that failed
  let error = outcome(sessions.sync(&key, SyncReason::Manual)).await.unwrap_err();
  let failed = snapshot(&sessions, &key).await;
  assert_eq!(failed.sync, SyncState::Failed { error: error.clone() });
  window.take();

  let before = git.process_stats().unwrap().counts();
  assert_eq!(outcome(sessions.set_window_focus(&key, true).unwrap()).await, Err(error.clone()));
  assert_eq!(processes_since(&git, &before), [("for-each-ref".to_string(), 1), ("rev-parse".to_string(), 1)]);
  assert_eq!(snapshot(&sessions, &key).await, failed, "no run");
  assert_eq!(window.take(), []);

  repo.create_commit("(auth) Add auth", "auth.txt", "auth");
  assert!(sessions.set_window_focus(&key, false).is_none());
  assert_eq!(
    outcome(sessions.set_window_focus(&key, true).unwrap()).await,
    Ok(SyncOutcome::Synced),
    "a commit since: the sync runs again"
  );
}

/// The environment of the app's sessions in a test: the default options, a deferred sync with its code, whether a
/// focus syncs (Auto-sync on Focus), the prefix the git config names (`None`: the session's own), and what the landing
/// needs and the view of the robots answer
#[derive(Default)]
struct TestEnvironment {
  syncs_on_focus: bool,
  /// Patronus knows the repository (`LandingRemote::patronus`, the test seam of a sync): its robots wait for the
  /// answers the test gives, which a repository it doesn't know has with its grouping
  patronus: bool,
  config_prefix: Option<String>,
  facts: Arc<HostFacts>,
  leases: Arc<TestLeases>,
}

/// The epoch of the worktrees (`NotASlot` by default), and the lease the next run moves its slot to as it begins (an agent
/// returns the slot and leases it again while the run runs)
#[derive(Default)]
struct TestLeases {
  /// How often a session opened, its frame read as it opens (`SessionEnvironment::frame`)
  opens: std::sync::atomic::AtomicU32,
  epoch: Mutex<WorktreeEpoch>,
  leased_again_in_run: Mutex<Option<WorktreeEpoch>>,
  /// The lease and the count of branches each record of a sync named (`SessionEnvironment::record_synced`), in order
  recorded: Mutex<Vec<(WorktreeEpoch, usize)>>,
  /// The lease and the time each hide of the Landed island named (`SessionEnvironment::hide_landed`), in order, and a
  /// notice of each
  hidden: Mutex<Vec<(WorktreeEpoch, u64)>>,
  hid: Notify,
  /// Where the next run waits in its setup until the test lets it go (`Gate`)
  run_gate: Mutex<Option<GateSide>>,
  /// Where the next read of whether the worktree was synced before (the read of a stamp) waits until the test lets it go
  read_gate: Mutex<Option<GateSide>>,
}

/// The side of a gate a blocking call of the environment takes: it says it arrived, then waits for the go
struct GateSide {
  arrived: std::sync::mpsc::Sender<()>,
  go: std::sync::mpsc::Receiver<()>,
}

impl GateSide {
  fn pass(self) {
    let _ = self.arrived.send(());
    let _ = self.go.recv();
  }
}

/// The side of a gate the test holds: it waits until the call arrived, then lets it go
struct Gate {
  arrived: Option<std::sync::mpsc::Receiver<()>>,
  go: std::sync::mpsc::Sender<()>,
}

impl Gate {
  /// A gate the next call that takes `slot` waits at
  fn arm(slot: &Mutex<Option<GateSide>>) -> Self {
    let (arrived_sender, arrived) = std::sync::mpsc::channel();
    let (go, go_receiver) = std::sync::mpsc::channel();
    *slot.lock().unwrap() = Some(GateSide {
      arrived: arrived_sender,
      go: go_receiver,
    });
    Self { arrived: Some(arrived), go }
  }

  async fn arrived(&mut self) {
    let arrived = self.arrived.take().expect("once");
    tokio::time::timeout(UNHURRIED, tokio::task::spawn_blocking(move || arrived.recv()))
      .await
      .expect("the call arrives at the gate")
      .unwrap()
      .unwrap();
  }

  fn go(&self) {
    self.go.send(()).unwrap();
  }
}

/// What the landing needs answer (nothing, by default) with the landed commits of each computation, and whether the view
/// of the robots fails
#[derive(Default)]
struct HostFacts {
  needs: Mutex<Needs>,
  computed: Mutex<Vec<HashSet<String>>>,
  fails_view: Mutex<bool>,
  /// Where the next computation of the landing needs waits until the test lets it go (`Gate`)
  needs_gate: Mutex<Option<GateSide>>,
}

impl SessionEnvironment for TestEnvironment {
  fn run_setup(&self, key: &SessionKey) -> anyhow::Result<RunSetup> {
    let gate = self.leases.run_gate.lock().unwrap_or_else(PoisonError::into_inner).take();
    if let Some(gate) = gate {
      gate.pass();
    }
    let leased_again = self.leases.leased_again_in_run.lock().unwrap_or_else(PoisonError::into_inner).take();
    if let Some(epoch) = leased_again {
      *self.leases.epoch.lock().unwrap_or_else(PoisonError::into_inner) = epoch;
    }
    Ok(RunSetup {
      options: SyncOptions {
        test_patronus: self.patronus.then_some(true),
        ..SyncOptions::default()
      },
      prefix: self.config_prefix.clone().unwrap_or_else(|| key.prefix.clone()),
    })
  }

  fn api_error(&self, error: anyhow::Error) -> ApiError {
    match error.downcast_ref::<SyncDeferred>() {
      Some(deferred) => ApiError::new(deferred.code(), deferred.to_string()),
      None => ApiError::internal(format!("{error:#}")),
    }
  }

  fn syncs_on_focus(&self, _key: &SessionKey) -> bool {
    self.syncs_on_focus
  }

  fn frame(&self, _key: &SessionKey) -> Option<CachedSession> {
    self.leases.opens.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    None
  }

  fn record_synced(&self, _key: &SessionKey, epoch: &WorktreeEpoch, branch_count: usize) {
    self.leases.recorded.lock().unwrap_or_else(PoisonError::into_inner).push((epoch.clone(), branch_count));
  }

  fn epoch(&self, _key: &SessionKey) -> WorktreeEpoch {
    self.leases.epoch.lock().unwrap_or_else(PoisonError::into_inner).clone()
  }

  fn hide_landed(&self, _key: &SessionKey, epoch: &WorktreeEpoch, landed_at: u64) {
    self.leases.hidden.lock().unwrap_or_else(PoisonError::into_inner).push((epoch.clone(), landed_at));
    self.leases.hid.notify_one();
  }

  fn synced_before(&self, _key: &SessionKey) -> bool {
    let gate = self.leases.read_gate.lock().unwrap_or_else(PoisonError::into_inner).take();
    if let Some(gate) = gate {
      gate.pass();
    }
    false
  }

  fn landing_needs(&self, _key: &SessionKey, landed: &HashSet<String>) -> anyhow::Result<Needs> {
    let gate = self.facts.needs_gate.lock().unwrap_or_else(PoisonError::into_inner).take();
    if let Some(gate) = gate {
      gate.pass();
    }
    self.facts.computed.lock().unwrap_or_else(PoisonError::into_inner).push(landed.clone());
    Ok(self.facts.needs.lock().unwrap_or_else(PoisonError::into_inner).clone())
  }

  fn before_patronus_view(&self, _key: &SessionKey) -> Result<(), ApiError> {
    if *self.facts.fails_view.lock().unwrap_or_else(PoisonError::into_inner) {
      return Err(ApiError::internal("the test fails the view"));
    }
    Ok(())
  }
}

/// Sessions that sync with `git`, on a clock the test moves; a focus syncs
fn with_git(git: GitCommandExecutor) -> (Sessions, TestClock) {
  with_git_facts(git, Arc::default(), false)
}

/// `with_git` whose host answers the landing needs and the view of the robots with `facts`, of a repository `patronus`
/// knows or not (`TestEnvironment::patronus`)
fn with_git_facts(git: GitCommandExecutor, facts: Arc<HostFacts>, patronus: bool) -> (Sessions, TestClock) {
  with_environment(
    git,
    TestEnvironment {
      syncs_on_focus: true,
      patronus,
      facts,
      ..TestEnvironment::default()
    },
  )
}

/// Sessions that sync with `git` in `environment`
fn with_environment(git: GitCommandExecutor, environment: TestEnvironment) -> (Sessions, TestClock) {
  let clock = TestClock::new();
  let host = Arc::new(GitSessionHost::new(git, environment));
  (Sessions::new(tokio::runtime::Handle::current(), host, Arc::new(OneClock(Arc::new(clock.clone())))), clock)
}

/// The processes `git` started since its counts were `before`, by subcommand
fn processes_since(git: &GitCommandExecutor, before: &[(String, u32)]) -> Vec<(String, u32)> {
  let earlier = |command: &str| before.iter().find(|(name, _)| name == command).map_or(0, |(_, count)| *count);
  git
    .process_stats()
    .unwrap()
    .counts()
    .into_iter()
    .map(|(command, count)| {
      let since = count - earlier(&command);
      (command, since)
    })
    .filter(|(_, count)| *count > 0)
    .collect()
}

/// A repository on a bare `origin` that has its first commit, with a commit ahead of it for each subject
fn ahead_of_origin(subjects: &[&str]) -> TestRepo {
  let repo = TestRepo::new();
  repo.create_commit("Initial commit", "README.md", "# Test");
  let origin = repo.path().join(".git/origin.git");
  let origin = origin.to_str().unwrap();
  repo.git(&["init", "--bare", "-q", "--template=", "--initial-branch=master", origin]);
  repo.git(&["remote", "add", "origin", origin]);
  repo.git(&["push", "-q", "origin", "master"]);
  for (index, subject) in subjects.iter().enumerate() {
    repo.create_commit(subject, &format!("file{index}.txt"), subject);
  }
  repo
}

/// The branches of a view by name
fn branch_names(view: &RepositoryView) -> Vec<&str> {
  let mut names: Vec<&str> = view.order.iter().map(String::as_str).collect();
  names.sort_unstable();
  names
}

/// A repository with a commit of `auth` ahead of its origin, a slot of a lease pool under the lease `lease-a`
/// (`TestLeases`), its session opened by a window: the repository, the key, the leases and the sessions
async fn opened_under_lease_a() -> (TestRepo, SessionKey, Arc<TestLeases>, Sessions) {
  opened_under(lease("lease-a")).await
}

/// `opened_under_lease_a`, the slot under the epoch `epoch` as the session opens
async fn opened_under(epoch: WorktreeEpoch) -> (TestRepo, SessionKey, Arc<TestLeases>, Sessions) {
  let (repo, key, leases, sessions, _clock, _window) = opened_with_clock(epoch).await;
  (repo, key, leases, sessions)
}

/// `opened_under`, with the clock of the sessions and the subscription of the window
async fn opened_with_clock(epoch: WorktreeEpoch) -> (TestRepo, SessionKey, Arc<TestLeases>, Sessions, TestClock, SubscriptionId) {
  let repo = ahead_of_origin(&["(auth) Add auth"]);
  let key = SessionKey {
    worktree: repo.path_str().to_string(),
    prefix: "test".to_string(),
  };
  let leases = Arc::new(TestLeases::default());
  *leases.epoch.lock().unwrap() = epoch;
  let environment = TestEnvironment {
    leases: Arc::clone(&leases),
    ..TestEnvironment::default()
  };
  let (sessions, clock) = with_environment(GitCommandExecutor::new(), environment);
  let (window, _) = sessions.subscribe(&key, Box::new(Window::default())).await.unwrap();
  (repo, key, leases, sessions, clock, window)
}

/// A run writes the files of the lease of its worktree (the mark of a sync, the landed state) only under the lease its
/// session opened under: a slot an agent returned and leased again while the run ran is a worktree this run did not
/// sync, whose return took the files of the lease before, so nothing of the run reaches the new lease, neither the mark,
/// after which its session would sync of itself, nor where the branch was and what landed of it. The next run of that
/// session syncs nothing and the session opens anew for the new lease, as a run that begins under another lease does; a
/// run under one lease throughout writes both
#[tokio::test]
async fn a_run_writes_the_files_of_the_lease_only_under_the_lease_it_began_under() {
  let (repo, key, leases, sessions) = opened_under_lease_a().await;
  let landed_state = sync_core::lease_state::LeasePaths::of_worktree(repo.path()).unwrap().landed();
  *leases.leased_again_in_run.lock().unwrap() = Some(lease("lease-b"));
  assert_eq!(outcome(sessions.sync(&key, SyncReason::Manual)).await, Ok(SyncOutcome::Synced));
  assert!(!sync_core::synced_mark::synced_before(&key.worktree, &key.prefix), "no mark of a run across two leases");
  assert!(!landed_state.exists(), "no landed state of a run across two leases");
  assert!(snapshot(&sessions, &key).await.order.contains(&"auth".to_owned()), "the run built its table all the same");

  assert_eq!(
    outcome(sessions.sync(&key, SyncReason::Manual)).await,
    Ok(SyncOutcome::Skipped),
    "the session of lease-a syncs no more"
  );
  assert!(!sync_core::synced_mark::synced_before(&key.worktree, &key.prefix));
  assert_eq!(outcome(sessions.sync(&key, SyncReason::Manual)).await, Ok(SyncOutcome::Synced));
  assert!(sync_core::synced_mark::synced_before(&key.worktree, &key.prefix), "a run under one lease marks it");
  assert!(landed_state.exists(), "a run under one lease records where the branch is");
}

/// A run of a session opened under `lease-a` that begins once the slot holds `lease-b` (returned and leased again, its
/// stamp not heard yet), asked by a rewrite or by the user, syncs nothing and writes no file of the next lease: neither
/// the mark, after which the session of `lease-b` would sync of itself, nor the landed state. The request is skipped and
/// the session opens anew for `lease-b`, whose next sync marks it
#[tokio::test]
async fn a_run_of_a_session_whose_slot_holds_another_lease_syncs_nothing_and_the_session_opens_anew() {
  for reason in [SyncReason::AfterRewrite, SyncReason::Manual] {
    let (repo, key, leases, sessions) = opened_under_lease_a().await;
    let landed_state = sync_core::lease_state::LeasePaths::of_worktree(repo.path()).unwrap().landed();
    *leases.epoch.lock().unwrap() = lease("lease-b");
    assert_eq!(outcome(sessions.sync(&key, reason)).await, Ok(SyncOutcome::Skipped), "{reason:?}");
    assert!(!sync_core::synced_mark::synced_before(&key.worktree, &key.prefix), "{reason:?}: no mark of lease-b");
    assert!(!landed_state.exists(), "{reason:?}: no landed state of lease-b");

    assert_eq!(outcome(sessions.sync(&key, SyncReason::Manual)).await, Ok(SyncOutcome::Synced));
    assert!(
      sync_core::synced_mark::synced_before(&key.worktree, &key.prefix),
      "{reason:?}: the session of lease-b marks it"
    );
  }
}

/// A session numbers its news under the epoch it opened at (`news_line`), and a session opened anew in place numbers on
/// under the line of the open before, so the windows it hands over to the new epoch tell each news of the new open and
/// take none of them for one they told
#[tokio::test]
async fn a_session_opened_anew_numbers_its_news_on_under_the_line_of_the_open_before() {
  let (_repo, key, leases, sessions) = opened_under_lease_a().await;
  let before = snapshot(&sessions, &key).await;
  assert_eq!(before.news_line, before.version.epoch);
  *leases.epoch.lock().unwrap() = lease("lease-b");
  assert_eq!(outcome(sessions.sync(&key, SyncReason::Manual)).await, Ok(SyncOutcome::Skipped));
  let after = snapshot(&sessions, &key).await;
  assert_ne!(after.version.epoch, before.version.epoch, "the session opened anew");
  assert_eq!(after.news_line, before.news_line);
}

/// A run records the time of its sync (`lastSyncTime`, which its sessions sync of themselves by) and the count of the
/// branches of its table (`lastBranchCount`, the room of the loading table of the next start) under the lease its session
/// opened under, also when the slot was leased again while it ran (the writer of the settings then records
/// nothing: `a_record_of_a_sync_is_of_the_lease_its_session_opened_under`); a run that syncs nothing records nothing
#[tokio::test]
async fn a_run_records_the_time_of_its_sync_under_the_lease_its_session_opened_under() {
  let (_repo, key, leases, sessions) = opened_under_lease_a().await;
  assert_eq!(outcome(sessions.sync(&key, SyncReason::Manual)).await, Ok(SyncOutcome::Synced));
  *leases.leased_again_in_run.lock().unwrap() = Some(lease("lease-b"));
  assert_eq!(outcome(sessions.sync(&key, SyncReason::Manual)).await, Ok(SyncOutcome::Synced));
  assert_eq!(
    *leases.recorded.lock().unwrap(),
    [(lease("lease-a"), 1), (lease("lease-a"), 1)],
    "the lease and the one branch of the table"
  );
  assert_eq!(outcome(sessions.sync(&key, SyncReason::Manual)).await, Ok(SyncOutcome::Skipped));
  assert_eq!(leases.recorded.lock().unwrap().len(), 2, "the run of a slot under another lease synced nothing");
}

/// When a stamp that finds another lease comes, against a run refused for that lease
#[derive(Clone, Copy, Debug)]
enum StampComes {
  /// The stamp is handled while the run is in flight, the session waiting for it to end
  DuringTheRun,
  /// The read of the stamp is in flight as the refusal opens the session anew
  ReadDuringTheRefusal,
  /// The stamp comes once the refusal opened the session anew
  AfterTheRefusal,
  /// The stamp comes before the run, which then begins in the session it opened
  BeforeTheRun,
}

/// A run refused for another lease and a stamp that finds that lease at the same time (the probe of the review), in each
/// order they can come in, each made by gates in the setup of the run and in the read of the stamp: the session opens
/// anew once, each request is answered with nothing failed, and the session of the new lease syncs. The stamp that came
/// first keeps its waiter for the reopen; a refusal that took its place lost it, and its request failed as the session
/// closed before its sync ended. The orders were 20 rounds of the two requests at once before, which took 13 s on a
/// quiet machine and over 100 s under load, and hit the stamp during the run only
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_refused_run_and_a_stamp_at_once_open_the_session_anew_once() {
  for order in [
    StampComes::DuringTheRun,
    StampComes::ReadDuringTheRefusal,
    StampComes::AfterTheRefusal,
    StampComes::BeforeTheRun,
  ] {
    let (_repo, key, leases, sessions) = opened_under_lease_a().await;
    let mut events = sessions.events().unwrap();
    *leases.epoch.lock().unwrap() = lease("lease-b");
    let (manual, stamp) = match order {
      StampComes::DuringTheRun => {
        let mut run = Gate::arm(&leases.run_gate);
        let manual = sessions.sync(&key, SyncReason::Manual);
        run.arrived().await;
        let stamp = sessions.sync(&key, SyncReason::Stamp);
        // the stamp found lease-b while the run is in flight: the scheduler of the facts hears the session close
        tokio::time::timeout(UNHURRIED, async {
          while !matches!(
            events.recv().await,
            Some(SessionEvent {
              kind: SessionEventKind::Closed,
              ..
            })
          ) {}
        })
        .await
        .expect("the stamp is heard during the run");
        run.go();
        (outcome(manual).await, outcome(stamp).await)
      }
      StampComes::ReadDuringTheRefusal => {
        let mut read = Gate::arm(&leases.read_gate);
        let stamp = sessions.sync(&key, SyncReason::Stamp);
        read.arrived().await;
        let manual = outcome(sessions.sync(&key, SyncReason::Manual)).await;
        read.go();
        (manual, outcome(stamp).await)
      }
      StampComes::AfterTheRefusal => {
        let manual = outcome(sessions.sync(&key, SyncReason::Manual)).await;
        (manual, outcome(sessions.sync(&key, SyncReason::Stamp)).await)
      }
      StampComes::BeforeTheRun => {
        let stamp = outcome(sessions.sync(&key, SyncReason::Stamp)).await;
        (outcome(sessions.sync(&key, SyncReason::Manual)).await, stamp)
      }
    };
    assert!(manual.is_ok() && stamp.is_ok(), "{order:?}: no failure: {manual:?} {stamp:?}");
    let after = sessions.view_version(&key).await.unwrap().epoch;
    assert_eq!(
      outcome(sessions.sync(&key, SyncReason::Manual)).await,
      Ok(SyncOutcome::Synced),
      "{order:?}: a session of lease-b syncs"
    );
    assert_eq!(leases.opens.load(std::sync::atomic::Ordering::SeqCst), 2, "{order:?}: the open and one reopen");
    assert_eq!(sessions.view_version(&key).await.unwrap().epoch, after, "{order:?}: no further reopen");
  }
}

/// A session opened while the epoch of its slot could not be told acts under no lease it knows: its runs sync, write no
/// file of the lease and record nothing the writer takes (the lease of the record is unknown). Once the slot reads a
/// lease, the session is of another lease than it opened under (`holds_another_lease`), whether a run or a stamp finds it
/// first: it opens anew under that lease, once, and its next sync marks the worktree and records under it. Without it
/// that session wrote nothing of its lease while it lived (the probe of the review: opened once, never marked), so the
/// slot never showed "Last synced" and was Ready to Sync again after a restart
#[tokio::test]
async fn a_session_opened_under_an_unknown_epoch_writes_nothing_of_a_lease_and_opens_anew_once_the_slot_reads_one() {
  for found_by in [SyncReason::Manual, SyncReason::Stamp] {
    let (repo, key, leases, sessions) = opened_under(WorktreeEpoch::Unknown).await;
    let landed_state = sync_core::lease_state::LeasePaths::of_worktree(repo.path()).unwrap().landed();
    let marked = || sync_core::synced_mark::synced_before(&key.worktree, &key.prefix);
    let opens = || leases.opens.load(std::sync::atomic::Ordering::SeqCst);
    assert_eq!(outcome(sessions.sync(&key, SyncReason::Manual)).await, Ok(SyncOutcome::Synced));
    assert!(!marked(), "{found_by:?}: no mark while the epoch is unknown");
    assert!(!landed_state.exists(), "{found_by:?}: no landed state while the epoch is unknown");
    assert_eq!(
      *leases.recorded.lock().unwrap(),
      [(WorktreeEpoch::Unknown, 1)],
      "{found_by:?}: a record of no lease the writer takes"
    );

    *leases.epoch.lock().unwrap() = lease("lease-a");
    let found = outcome(sessions.sync(&key, found_by)).await;
    assert!(found.is_ok(), "{found_by:?}: nothing failed: {found:?}");
    assert!(!marked(), "{found_by:?}: the session of no lease marks nothing of lease-a");
    // a refused run answers its requests before the actor opens the session anew (`finish_run`, then `reopened`): a
    // message after the reopen is its barrier
    assert!(sessions.view_version(&key).await.is_some(), "{found_by:?}: the session is open");
    assert_eq!(opens(), 2, "{found_by:?}: the open and one reopen under lease-a");
    for _ in 0..2 {
      assert_eq!(outcome(sessions.sync(&key, SyncReason::Manual)).await, Ok(SyncOutcome::Synced), "{found_by:?}");
    }
    assert!(marked(), "{found_by:?}: the session of lease-a marks it");
    assert!(landed_state.exists(), "{found_by:?}: and records where the branch is");
    assert_eq!(leases.recorded.lock().unwrap().last(), Some(&(lease("lease-a"), 1)), "{found_by:?}: a record of lease-a");
    assert_eq!(opens(), 2, "{found_by:?}: no further reopen");
  }
}

/// An intent of a session that opened while the epoch of its slot could not be told, asked once the slot reads a lease,
/// is refused as of a lease the session did not know (`AnotherLease::ReadAgain`), and the refusal opens the session anew
/// under the lease read at once, with no run or stamp (a worktree never synced runs none until the user syncs): the
/// window moves to the view of that lease, on which the next intent is of it. A session of another known lease is
/// refused as of another lease (`Held`) and opens anew at the stamp of that lease, not at the refusal
#[tokio::test]
async fn an_intent_of_a_session_that_knew_no_lease_opens_it_anew_under_the_lease_read() {
  let (_repo, key, leases, sessions) = opened_under(WorktreeEpoch::Unknown).await;
  let opens = || leases.opens.load(std::sync::atomic::Ordering::SeqCst);
  let before = sessions.view_version(&key).await.unwrap().epoch;
  *leases.epoch.lock().unwrap() = lease("lease-a");
  assert_eq!(sessions.lease_guard(&key).await.err(), Some(crate::session::AnotherLease::ReadAgain));
  // the actor opens the session anew right after the message of the refusal, before it answers the next
  assert_ne!(sessions.view_version(&key).await.unwrap().epoch, before, "the view of lease-a");
  assert_eq!(opens(), 2, "the open and one reopen, without a sync");
  assert!(sessions.lease_guard(&key).await.is_ok(), "the next intent is of lease-a");
  assert_eq!(opens(), 2, "no further reopen");

  let (_repo, key, leases, sessions) = opened_under_lease_a().await;
  let before = sessions.view_version(&key).await.unwrap().epoch;
  *leases.epoch.lock().unwrap() = lease("lease-b");
  assert_eq!(sessions.lease_guard(&key).await.err(), Some(crate::session::AnotherLease::Held));
  assert_eq!(sessions.view_version(&key).await.unwrap().epoch, before, "another known lease waits for its stamp");
  assert_eq!(leases.opens.load(std::sync::atomic::Ordering::SeqCst), 1);
}

/// A session opened under lease-a whose slot then reads no epoch (the state of the pool cannot be read) syncs and
/// writes no file of the lease, opens nothing anew, and marks again once the epoch reads lease-a (the probe of the review)
#[tokio::test]
async fn an_epoch_that_cannot_be_read_writes_nothing_and_opens_nothing_anew() {
  let (_repo, key, leases, sessions) = opened_under_lease_a().await;
  let epoch = sessions.view_version(&key).await.unwrap().epoch;
  *leases.epoch.lock().unwrap() = WorktreeEpoch::Unknown;
  for _ in 0..3 {
    assert_eq!(outcome(sessions.sync(&key, SyncReason::Manual)).await, Ok(SyncOutcome::Synced));
  }
  assert!(!sync_core::synced_mark::synced_before(&key.worktree, &key.prefix));
  assert_eq!(sessions.view_version(&key).await.unwrap().epoch, epoch, "no reopen while the epoch is unknown");
  *leases.epoch.lock().unwrap() = lease("lease-a");
  assert_eq!(outcome(sessions.sync(&key, SyncReason::Manual)).await, Ok(SyncOutcome::Synced));
  assert!(sync_core::synced_mark::synced_before(&key.worktree, &key.prefix), "lease-a again: marked");
}

/// An intent of a session that knew no lease of its slot, asked while a run is in flight, opens the session anew under the
/// lease read once that run ended, not at once: a run in flight is never cancelled (`Actor::reopen_for_lease`), so the
/// view of that lease comes after it
#[tokio::test]
async fn an_intent_of_a_session_that_knew_no_lease_opens_it_anew_once_the_run_in_flight_ended() {
  let (_repo, key, leases, sessions) = opened_under(WorktreeEpoch::Unknown).await;
  let before = sessions.view_version(&key).await.unwrap().epoch;
  let mut run = Gate::arm(&leases.run_gate);
  let manual = sessions.sync(&key, SyncReason::Manual);
  run.arrived().await;
  *leases.epoch.lock().unwrap() = lease("lease-a");
  assert_eq!(sessions.lease_guard(&key).await.err(), Some(crate::session::AnotherLease::ReadAgain));
  assert_eq!(sessions.view_version(&key).await.unwrap().epoch, before, "the run in flight ends first");
  assert_eq!(leases.opens.load(std::sync::atomic::Ordering::SeqCst), 1);
  run.go();
  let ran = outcome(manual).await;
  assert!(ran.is_ok(), "nothing failed: {ran:?}");
  assert_ne!(sessions.view_version(&key).await.unwrap().epoch, before, "the view of lease-a once the run ended");
  assert_eq!(leases.opens.load(std::sync::atomic::Ordering::SeqCst), 2, "the open and one reopen");
  assert!(sessions.lease_guard(&key).await.is_ok(), "the next intent is of lease-a");
}

/// The Landed island a window with the focus saw hides at the first successful sync of its session at least 10 s after
/// (`domain_policy::landed_island::MIN_SEEN`) while that window has the focus: one hide for the repository under the
/// lease the session opened under, which every window of it hears (`SessionHost::hide_landed`, `landedHiddenUntil`),
/// also the window that never saw it. A sighting while the window has no focus as the sync ends hides nothing until a
/// sync with the focus; one on the view of another epoch is of no report the session shows; a hide spends what it hid
#[tokio::test]
async fn the_island_a_focused_window_saw_hides_at_the_first_sync_ten_seconds_after_for_the_repository() {
  let host = Arc::new(ScriptedHost::default());
  *host.epoch.lock().unwrap() = lease("lease-a");
  let (sessions, clock) = scripted(&host);
  let key = key("/repo");
  let (seer, _) = sessions.subscribe(&key, Box::new(Window::default())).await.unwrap();
  let (other, _) = sessions.subscribe(&key, Box::new(Window::default())).await.unwrap();
  let focus = |id, focused| sessions.set_demand(id, &Demand { focused, ..Demand::default() });
  focus(seer, true);
  focus(other, false);
  let sync = || {
    host.push(auth_built(), Ok(report(false, &[])));
    outcome(sessions.sync(&key, SyncReason::Manual))
  };
  let hidden = || host.hidden.lock().unwrap().clone();

  sessions.landed_seen(&key, vec![seer], 100, None);
  // the sighting is at the time the session hears it: the clock moves after it
  sessions.view_version(&key).await;
  assert_eq!(sync().await, Ok(SyncOutcome::Synced));
  assert_eq!(hidden(), [], "the sync right after the sighting keeps the island");
  clock.advance(Duration::from_secs(9));
  sessions.landed_seen(&key, vec![seer], 100, None);
  sessions.view_version(&key).await;
  assert_eq!(sync().await, Ok(SyncOutcome::Synced));
  assert_eq!(hidden(), [], "9 s after it, though seen again");
  clock.advance(Duration::from_secs(1));
  assert_eq!(sync().await, Ok(SyncOutcome::Synced));
  assert_eq!(hidden(), [(lease("lease-a"), 100)], "10 s after it: one hide for the repository");
  assert_eq!(sync().await, Ok(SyncOutcome::Synced));
  assert_eq!(hidden().len(), 1, "the hide spent the sighting");

  sessions.landed_seen(&key, vec![seer], 200, None);
  sessions.view_version(&key).await;
  focus(seer, false);
  clock.advance(Duration::from_secs(10));
  assert_eq!(sync().await, Ok(SyncOutcome::Synced));
  assert_eq!(hidden().len(), 1, "the window that saw it has no focus as the sync ends");
  focus(seer, true);
  assert_eq!(sync().await, Ok(SyncOutcome::Synced));
  assert_eq!(hidden(), [(lease("lease-a"), 100), (lease("lease-a"), 200)], "a sync with the focus hides it");

  let epoch = sessions.view_version(&key).await.unwrap().epoch;
  sessions.landed_seen(&key, vec![seer, other], 300, Some(epoch + 1));
  sessions.view_version(&key).await;
  clock.advance(Duration::from_secs(10));
  assert_eq!(sync().await, Ok(SyncOutcome::Synced));
  assert_eq!(hidden().len(), 2, "a sighting on the view of another epoch");
  sessions.landed_seen(&key, vec![seer], 300, Some(epoch));
  sessions.view_version(&key).await;
  clock.advance(Duration::from_secs(10));
  assert_eq!(sync().await, Ok(SyncOutcome::Synced));
  assert_eq!(hidden().last(), Some(&(lease("lease-a"), 300)), "a sighting on the view the session shows");
}

/// The hides the sessions wrote so far once one of them is `last`
async fn hidden_until(leases: &TestLeases, last: (WorktreeEpoch, u64)) -> Vec<(WorktreeEpoch, u64)> {
  tokio::time::timeout(UNHURRIED, async {
    loop {
      let notified = leases.hid.notified();
      let hidden = leases.hidden.lock().unwrap().clone();
      if hidden.contains(&last) {
        return hidden;
      }
      notified.await;
    }
  })
  .await
  .expect("the hide is written")
}

/// The Landed island seen in the view of a session that knew no lease of its slot, which reads one by the next run: the
/// run syncs nothing and the session opens anew under the lease read, and the island stays seen as it was, so the next
/// sync hides what was seen under that lease (as the refused hide of the page asked again, `lease_read_again`). Of a
/// session of another known lease, the sighting goes with its report: the session of the next lease hides only what its
/// windows saw
#[tokio::test]
async fn the_island_seen_before_a_reopen_hides_under_the_lease_read_only_for_a_session_that_knew_none() {
  let (_repo, key, leases, sessions, clock, window) = opened_with_clock(WorktreeEpoch::Unknown).await;
  sessions.set_demand(
    window,
    &Demand {
      focused: true,
      ..Demand::default()
    },
  );
  sessions.landed_seen(&key, vec![window], 100, None);
  // the sighting is at the time the session hears it: the clock moves after it
  sessions.view_version(&key).await;
  clock.advance(Duration::from_secs(10));
  *leases.epoch.lock().unwrap() = lease("lease-a");
  assert_eq!(outcome(sessions.sync(&key, SyncReason::Manual)).await, Ok(SyncOutcome::Skipped), "the session opens anew");
  assert_eq!(outcome(sessions.sync(&key, SyncReason::Manual)).await, Ok(SyncOutcome::Synced));
  assert_eq!(hidden_until(&leases, (lease("lease-a"), 100)).await, [(lease("lease-a"), 100)]);

  let (_repo, key, leases, sessions, clock, window) = opened_with_clock(lease("lease-a")).await;
  sessions.set_demand(
    window,
    &Demand {
      focused: true,
      ..Demand::default()
    },
  );
  sessions.landed_seen(&key, vec![window], 100, None);
  sessions.view_version(&key).await;
  clock.advance(Duration::from_secs(10));
  *leases.epoch.lock().unwrap() = lease("lease-b");
  assert_eq!(outcome(sessions.sync(&key, SyncReason::Manual)).await, Ok(SyncOutcome::Skipped), "the session opens anew");
  assert_eq!(outcome(sessions.sync(&key, SyncReason::Manual)).await, Ok(SyncOutcome::Synced));
  sessions.landed_seen(&key, vec![window], 200, None);
  sessions.view_version(&key).await;
  clock.advance(Duration::from_secs(10));
  assert_eq!(outcome(sessions.sync(&key, SyncReason::Manual)).await, Ok(SyncOutcome::Synced));
  assert_eq!(
    hidden_until(&leases, (lease("lease-b"), 200)).await,
    [(lease("lease-b"), 200)],
    "nothing of what was seen of lease-a"
  );
}

/// The guard an operation of a session writes the files of the lease under (an intent of a window: Update Project, its
/// undo, a dismiss) holds while the slot holds the lease the session opened under, the lease of its view, and stops
/// holding once the slot holds another; asked while the slot holds another lease than the session opened under, there is
/// none: the operation would act on a worktree of another lease
#[tokio::test]
async fn an_operation_of_a_session_writes_the_files_of_the_lease_only_under_the_lease_of_its_view() {
  let (repo, key, leases, sessions) = opened_under_lease_a().await;
  let paths = sync_core::lease_state::LeasePaths::of_worktree(repo.path()).unwrap();
  let marked = |prefix: &str| sync_core::synced_mark::synced_before(&key.worktree, prefix);

  let guard = sessions.lease_guard(&key).await.unwrap();
  sync_core::synced_mark::mark_synced(&guard, &paths, "of-the-view");
  assert!(marked("of-the-view"), "a write under the lease of the view lands");
  *leases.epoch.lock().unwrap() = lease("lease-b");
  sync_core::synced_mark::mark_synced(&guard, &paths, "after-the-change");
  assert!(!marked("after-the-change"), "a write after the slot changed its lease lands nowhere");
  assert_eq!(sessions.lease_guard(&key).await.err(), Some(crate::session::AnotherLease::Held));
}

/// Two worktrees of one repository are two sessions, each with the table of its own HEAD
#[tokio::test]
async fn two_worktrees_of_one_repository_are_two_sessions() {
  let repo = ahead_of_origin(&["(alpha) Alpha", "(beta) Beta"]);
  let lane = TestWorktree::detached(&repo);
  lane.git(&["checkout", "-q", "-b", "work", "origin/master"]);
  lane.write("gamma.txt", "gamma");
  lane.git(&["add", "gamma.txt"]);
  lane.git(&["commit", "-q", "-m", "(gamma) Add gamma"]);

  let (sessions, _clock) = with_git(GitCommandExecutor::new());
  let main = SessionKey {
    worktree: repo.path_str().to_string(),
    prefix: "test".to_string(),
  };
  // each agent lane has a prefix of its own, or the syncs of both would archive each other's branches
  let other = SessionKey {
    worktree: lane.path.clone(),
    prefix: "lane".to_string(),
  };
  for key in [&main, &other] {
    sessions.subscribe(key, Box::new(Window::default())).await.unwrap();
    assert_eq!(outcome(sessions.sync(key, SyncReason::Open)).await, Ok(SyncOutcome::Synced));
  }
  let (main_view, other_view) = (snapshot(&sessions, &main).await, snapshot(&sessions, &other).await);
  assert_eq!(branch_names(&main_view), ["alpha", "beta"]);
  assert_eq!(branch_names(&other_view), ["gamma"]);
  assert_ne!(main_view.version.epoch, other_view.version.epoch);
  // the table each sync finished is the table of the session of its worktree and prefix, which the guards read
  for key in [&main, &other] {
    let table = sessions.table(key).await.expect("the session keeps the table of its sync");
    assert_eq!(table.table.branches.len(), branch_names(&snapshot(&sessions, key).await).len(), "{key:?}");
  }
}

/// Closing the sessions of a worktree drops its windows at once, whatever keeps the session; the sessions of another
/// worktree stay
#[tokio::test]
async fn closing_a_worktree_drops_its_sessions_and_their_windows() {
  let host = Arc::new(ScriptedHost::default());
  let (sessions, _clock) = scripted(&host);
  let (gone, kept) = (key("/gone"), key("/kept"));
  let window = Window::default();
  sessions.subscribe(&gone, Box::new(window.clone())).await.unwrap();
  let other_prefix = SessionKey {
    prefix: "other".to_string(),
    ..gone.clone()
  };
  sessions.subscribe(&other_prefix, Box::new(Window::default())).await.unwrap();
  sessions.subscribe(&kept, Box::new(Window::default())).await.unwrap();

  assert_eq!(sessions.close_worktree("/gone"), 2);
  assert!(!sessions.is_open(&gone) && !sessions.is_open(&other_prefix));
  assert!(sessions.is_open(&kept));
  // the actor dropped the subscriber: the window's stream ends
  while Arc::strong_count(&window.patches) > 1 {
    tokio::task::yield_now().await;
  }
}

/// A session whose last window left runs nothing: a focus starts no git process; it is removed once idle for
/// `IDLE_LIMIT` on its clock, and opened again it starts a new epoch
#[tokio::test]
async fn a_session_without_subscribers_runs_nothing_and_goes_away() {
  let repo = ahead_of_origin(&["(auth) Add auth"]);
  let git = GitCommandExecutor::new().with_process_stats("sessions");
  let (sessions, clock) = with_git(git.clone());
  let key = SessionKey {
    worktree: repo.path_str().to_string(),
    prefix: "test".to_string(),
  };
  let (id, _) = sessions.subscribe(&key, Box::new(Window::default())).await.unwrap();
  sessions.sync(&key, SyncReason::Open).wait().await.unwrap();
  let epoch = snapshot(&sessions, &key).await.version.epoch;
  sessions.unsubscribe(id);

  let processes = git.process_stats().unwrap().total();
  repo.create_commit("(ui) Add ui", "ui.rs", "// ui");
  let focus = sessions.set_window_focus(&key, true).unwrap();
  assert_eq!(outcome(focus).await, Ok(SyncOutcome::Skipped));
  assert_eq!(git.process_stats().unwrap().total(), processes, "no git process for a session no window shows");

  clock.advance(IDLE_LIMIT.checked_sub(Duration::from_secs(1)).unwrap());
  assert_eq!(sessions.sweep(), Vec::<SessionKey>::new());
  assert!(sessions.is_open(&key));
  clock.advance(Duration::from_secs(1));
  assert_eq!(sessions.sweep(), std::slice::from_ref(&key));
  assert!(!sessions.is_open(&key));
  assert_eq!(sessions.get_snapshot(&key).await, None);

  let (_, reopened) = sessions.subscribe(&key, Box::new(Window::default())).await.unwrap();
  assert_ne!(reopened.version.epoch, epoch, "a new epoch: a window of the old session asks for a snapshot");
  assert_eq!(reopened.version.seq, 0);
  // before any sync, the view names the prefix of its key: the page names the branches by it
  assert_eq!((reopened.header.prefix.as_str(), reopened.header.head.as_str()), ("test", ""));
}

/// The sessions of a git that counts its processes, Auto-sync on Focus `syncs_on_focus`, with a window on `key`
async fn watched_with_focus(key: &SessionKey, syncs_on_focus: bool) -> (GitCommandExecutor, Sessions, Window) {
  let git = GitCommandExecutor::new().with_process_stats("sessions");
  let environment = TestEnvironment {
    syncs_on_focus,
    ..TestEnvironment::default()
  };
  let (sessions, _clock) = with_environment(git.clone(), environment);
  let window = Window::default();
  sessions.subscribe(key, Box::new(window.clone())).await.unwrap();
  (git, sessions, window)
}

/// A focus of a session a window shows, with nothing a sync reads changed, reads the fingerprint (two processes) and
/// syncs nothing; a lost focus and, with Auto-sync on Focus off, a gained one ask nothing and start no git process
#[tokio::test]
async fn a_focus_with_unchanged_inputs_reads_only_the_fingerprint() {
  let repo = ahead_of_origin(&["(auth) Add auth"]);
  let key = SessionKey {
    worktree: repo.path_str().to_string(),
    prefix: "test".to_string(),
  };
  for syncs_on_focus in [true, false] {
    let (git, sessions, window) = watched_with_focus(&key, syncs_on_focus).await;
    sessions.sync(&key, SyncReason::Open).wait().await.unwrap();
    // the robots of a repository Patronus doesn't know come with the grouping, the landing needs computed over them
    let synced = view_when(&sessions, &key, |view| view.patronus.landing_needs == FactState::Fresh).await;
    window.take();

    let before = git.process_stats().unwrap().counts();
    assert!(sessions.set_window_focus(&key, false).is_none(), "a lost focus asks nothing");
    let focus = sessions.set_window_focus(&key, true);
    if syncs_on_focus {
      assert_eq!(outcome(focus.unwrap()).await, Ok(SyncOutcome::Unchanged));
      assert_eq!(processes_since(&git, &before), [("for-each-ref".to_string(), 1), ("rev-parse".to_string(), 1)]);
    } else {
      assert!(focus.is_none(), "Auto-sync on Focus off: the session is told, nothing syncs");
      assert_eq!(processes_since(&git, &before), []);
    }
    // no run: the view and the window get only the time of the check, which a focus not asked has not
    let view = snapshot(&sessions, &key).await;
    assert_eq!(view.inputs_checked_at.is_some(), syncs_on_focus);
    assert_eq!(
      RepositoryView {
        inputs_checked_at: None,
        version: synced.version,
        ..view
      },
      synced
    );
    let patches = window.take();
    assert_eq!(patches.len(), usize::from(syncs_on_focus));
    for patch in patches {
      assert_eq!(
        TableChanges {
          inputs_checked_at: None,
          ..patch.changes
        },
        TableChanges::default(),
        "only the check"
      );
    }
  }
}

/// What a push of the virtual branch `branch` sends
fn pushing(branch: &str) -> Vec<RemoteSubject> {
  vec![RemoteSubject::Branch(branch.to_string())]
}

/// The remote statuses a push of `branch` left: the remote at `tip`
fn pushed(branch: &str, tip: &str) -> Vec<RemoteStatusUpdate> {
  vec![remote_at(branch, tip)]
}

/// The push of `subjects` in the session of `key` as the engine tells it (`operations::land_execute`): begun, then
/// ended with the remote statuses it left, or failed; answers the version of the patch of its end
async fn push(sessions: &Sessions, key: &SessionKey, subjects: Vec<RemoteSubject>, outcome: anyhow::Result<Vec<RemoteStatusUpdate>>) -> anyhow::Result<Option<Version>> {
  drop(sessions.begin_push(key, subjects.clone()));
  let pushed = outcome.is_ok();
  let version = sessions.tell_push(key, subjects, outcome.as_ref().ok().cloned(), pushed).version().await;
  outcome.map(|_| version)
}

/// The remote tip `branch` shows in the view
fn remote_tip(view: &RepositoryView, branch: &str) -> Option<String> {
  view.branches.get(branch)?.remote.status.as_ref()?.remote_tip.clone()
}

/// A window on a session synced once by `events`
async fn synced_window(sessions: &Sessions, host: &ScriptedHost, worktree: &str, events: Vec<SyncEvent>) -> (SessionKey, Window) {
  let (key, window, _) = synced_window_with(sessions, host, worktree, events).await;
  (key, window)
}

/// `synced_window`, with the patches that sync sent the window
async fn synced_window_with(sessions: &Sessions, host: &ScriptedHost, worktree: &str, events: Vec<SyncEvent>) -> (SessionKey, Window, Vec<ViewPatch>) {
  host.push(events, Ok(report(false, &[])));
  let key = key(worktree);
  let window = Window::default();
  sessions.subscribe(&key, Box::new(window.clone())).await.unwrap();
  sessions.sync(&key, SyncReason::Manual).wait().await.unwrap();
  let patches = window.take();
  (key, window, patches)
}

/// A push without a sync: its outcome reaches the window as one patch of the remote status it left, and the answer names
/// the version of that patch; nothing syncs. A failed push changes nothing, after which a sync shows what it computes
/// again
#[tokio::test]
async fn a_push_without_a_sync_patches_the_remote_status_it_left() {
  let host = Arc::new(ScriptedHost::default());
  let (sessions, _clock) = scripted(&host);
  let (key, window) = synced_window(&sessions, &host, "/repo", auth_built()).await;

  let version = push(&sessions, &key, pushing("auth"), Ok(pushed("auth", "pushed"))).await.unwrap();
  let patches = window.take();
  assert_eq!(patches.len(), 1, "{patches:?}");
  let change = &patches[0].changes.branches["auth"];
  assert_eq!((change.head.is_none(), change.sync.is_none()), (true, true), "only the remote status: {change:?}");
  assert_eq!(version, Some(patches[0].next));
  assert_eq!(remote_tip(&snapshot(&sessions, &key).await, "auth").as_deref(), Some("pushed"));
  assert_eq!(host.runs(), 1, "no sync after the push");

  push(&sessions, &key, pushing("auth"), Err(anyhow::anyhow!("rejected"))).await.unwrap_err();
  let mut events = auth_built();
  events.push(SyncEvent::RemoteStatusUpdate(remote_at("auth", "fetched")));
  host.push(events, Ok(report(false, &[])));
  sessions.sync(&key, SyncReason::Manual).wait().await.unwrap();
  assert_eq!(remote_tip(&snapshot(&sessions, &key).await, "auth").as_deref(), Some("fetched"), "no push runs any more");
}

/// A focus right after the session's own push syncs nothing (C4): the push moved the remote-tracking ref of what it sent,
/// which a sync reads, and the session puts the ref into the inputs it knows without a git process, so the check reads
/// the two processes of the inputs and finds them unchanged. A remote-tracking ref moved from elsewhere still syncs
#[tokio::test]
async fn a_focus_after_the_sessions_own_push_runs_no_sync() {
  let repo = ahead_of_origin(&["(auth) Add auth"]);
  let key = SessionKey {
    worktree: repo.path_str().to_string(),
    prefix: "test".to_string(),
  };
  let git = GitCommandExecutor::new().with_process_stats("sessions");
  let (sessions, _clock) = with_git(git.clone());
  sessions.subscribe(&key, Box::new(Window::default())).await.unwrap();
  assert_eq!(outcome(sessions.sync(&key, SyncReason::Open)).await, Ok(SyncOutcome::Synced));

  let tip = repo.rev_parse("test/virtual/auth").unwrap();
  drop(sessions.begin_push(&key, pushing("auth")));
  repo.git(&["push", "-q", "origin", "test/virtual/auth"]);
  sessions
    .tell_push(&key, pushing("auth"), Some(vec![remote_at("auth", &tip)]), true)
    .version()
    .await
    .unwrap();
  assert_eq!(repo.rev_parse("refs/remotes/origin/test/virtual/auth").unwrap(), tip, "the push moved the ref a sync reads");
  let before = git.process_stats().unwrap().counts();
  assert_eq!(outcome(sessions.set_window_focus(&key, true).unwrap()).await, Ok(SyncOutcome::Unchanged));
  assert_eq!(processes_since(&git, &before), [("for-each-ref".to_string(), 1), ("rev-parse".to_string(), 1)]);

  let baseline = repo.rev_parse("origin/master").unwrap();
  repo.git(&["update-ref", "refs/remotes/origin/test/virtual/auth", &baseline]);
  assert_eq!(outcome(sessions.set_window_focus(&key, true).unwrap()).await, Ok(SyncOutcome::Synced));
}

/// The session keeps the table of its last successful sync with the memo of its views: none before the first sync, the
/// one a sync finished after it, and that one still after a sync that failed or was deferred
#[tokio::test]
async fn the_session_keeps_the_table_of_its_last_successful_sync() {
  let host = Arc::new(ScriptedHost::default());
  let (sessions, repo) = watched(&host).await;
  assert!(sessions.table(&repo).await.is_none(), "no sync yet");
  host.push(auth_built(), Ok(report(false, &[])));
  sessions.sync(&repo, SyncReason::Manual).wait().await.unwrap();
  let synced = sessions.table(&repo).await.expect("the table of the sync");

  let deferred = ApiError::new(ErrorCode::OperationInProgress, "Not synced: rebase is in progress");
  host.push(Vec::new(), Err(deferred));
  host.push(Vec::new(), Err(ApiError::internal("the sync failed")));
  sessions.sync(&repo, SyncReason::Manual).wait().await.unwrap_err();
  sessions.sync(&repo, SyncReason::Manual).wait().await.unwrap_err();
  let kept = sessions.table(&repo).await.expect("the table of the last successful sync");
  assert!(Arc::ptr_eq(&kept.table, &synced.table));
  assert!(Arc::ptr_eq(&kept.memo, &synced.memo));
  assert!(sessions.table(&key("/other")).await.is_none(), "a session that is not open");
}

/// The outcome of a push goes to the session of the key its command resolved: the branch of the same name in another
/// worktree's session (the window switched to it while the push ran) keeps what it showed, and its window gets nothing
#[tokio::test]
async fn the_outcome_of_a_push_in_one_session_leaves_the_branch_of_the_same_name_in_another() {
  let host = Arc::new(ScriptedHost::default());
  let (sessions, _clock) = scripted(&host);
  let (pushed_in, _window) = synced_window(&sessions, &host, "/a", auth_built()).await;
  let (other, other_window) = synced_window(&sessions, &host, "/b", auth_built()).await;
  let before = snapshot(&sessions, &other).await;

  push(&sessions, &pushed_in, pushing("auth"), Ok(pushed("auth", "pushed"))).await.unwrap();
  assert_eq!(remote_tip(&snapshot(&sessions, &pushed_in).await, "auth").as_deref(), Some("pushed"));
  assert_eq!(snapshot(&sessions, &other).await, before);
  assert_eq!(other_window.take(), []);
}

/// The deletion of an archived or unapplied branch is a patch of its section, the version of which the change answers;
/// no sync runs for it
#[tokio::test]
async fn deleting_an_archived_or_unapplied_branch_answers_a_patch_and_runs_no_sync() {
  let host = Arc::new(ScriptedHost::default());
  let (sessions, _clock) = scripted(&host);
  let mut events = auth_built();
  events.pop();
  events.push(SyncEvent::ArchivedBranchesFound {
    branch_names: vec!["test/archived/old".to_string()],
    newly_archived: Vec::new(),
  });
  events.push(SyncEvent::UnappliedBranchesFound {
    branches: vec![unapplied("docs", None)],
  });
  let (key, window) = synced_window(&sessions, &host, "/repo", events).await;

  let version = sessions.apply(&key, |state| state.remove_archived("test/archived/old")).version().await;
  let patches = window.take();
  assert_eq!(patches.len(), 1);
  assert_eq!(patches[0].changes.archived.as_ref().and_then(|archived| archived.names.clone()), Some(Vec::new()));
  assert_eq!(version, Some(patches[0].next));

  let version = sessions.apply(&key, |state| state.remove_unapplied("test/unapplied/docs")).version().await;
  let patches = window.take();
  assert_eq!((patches.len(), patches[0].changes.unapplied.clone()), (1, Some(Vec::new())));
  assert_eq!(version, Some(patches[0].next));
  assert_eq!(host.runs(), 1, "no sync after a deletion");
  let not_open = self::key("/not-open");
  assert_eq!(sessions.apply(&not_open, |state| state.remove_archived("test/archived/old")).version().await, None);
}

/// A run whose git config names the branches by another prefix than its session's (a `git config` in a terminal before
/// any command resolved the prefix again) builds nothing: its request gets `prefix_changed`, which says nothing failed,
/// and no branch is written under the prefix the config left
#[tokio::test]
async fn a_run_under_a_prefix_the_config_left_builds_nothing() {
  let repo = ahead_of_origin(&["(auth) Add auth"]);
  let environment = TestEnvironment {
    syncs_on_focus: true,
    config_prefix: Some("team".to_string()),
    ..TestEnvironment::default()
  };
  let (sessions, _clock) = with_environment(GitCommandExecutor::new(), environment);
  let key = SessionKey {
    worktree: repo.path_str().to_string(),
    prefix: "test".to_string(),
  };
  let (_, empty) = sessions.subscribe(&key, Box::new(Window::default())).await.unwrap();

  let refused = outcome(sessions.sync(&key, SyncReason::Manual)).await.unwrap_err();
  assert_eq!(refused.code, ErrorCode::PrefixChanged, "{refused:?}");
  let view = snapshot(&sessions, &key).await;
  assert_eq!(view.sync, SyncState::Idle, "nothing failed: the window resolves the prefix again");
  assert_eq!(view.order, empty.order);
  assert_eq!(
    repo.git(&["for-each-ref", "--format=%(refname)", "refs/heads/test/", "refs/heads/team/"]),
    "",
    "no branch built"
  );
}

/// A session whose actor panicked opens again in a new epoch: `sweep` removes it at once (its subscribers, which the
/// actor never counted out, went with it), and so does the next call that opens it, whose sync runs in the fresh session
#[tokio::test]
async fn a_session_whose_actor_panicked_opens_again_in_a_new_epoch() {
  let host = Arc::new(ScriptedHost::default());
  let (sessions, _clock) = scripted(&host);
  let (key, _window) = synced_window(&sessions, &host, "/repo", auth_built()).await;
  let epoch = snapshot(&sessions, &key).await.version.epoch;
  let panic_in_actor = |sessions: &Sessions| sessions.apply(&key, |_| panic!("a defect of the actor")).version();

  assert_eq!(panic_in_actor(&sessions).await, None, "the change never got its patch");
  assert_eq!(sessions.get_snapshot(&key).await, None, "a window of the dead session subscribes again");
  assert_eq!(sessions.sweep(), std::slice::from_ref(&key), "removed without waiting for IDLE_LIMIT");

  let (_, reopened) = sessions.subscribe(&key, Box::new(Window::default())).await.unwrap();
  assert_ne!(reopened.version.epoch, epoch);
  assert_eq!(panic_in_actor(&sessions).await, None);
  host.push(auth_built(), Ok(report(false, &[])));
  assert_eq!(outcome(sessions.sync(&key, SyncReason::Manual)).await, Ok(SyncOutcome::Synced));
  let fresh = snapshot(&sessions, &key).await;
  assert!(fresh.version.epoch != epoch && fresh.version.epoch != reopened.version.epoch, "{fresh:?}");
  assert_eq!(fresh.branches["auth"].sync.status, BranchStatus::Created);
}

/// The patches a window got, each with when it came on the runtime's clock
#[derive(Clone, Default)]
struct TimedWindow {
  patches: Arc<Mutex<Vec<(Instant, ViewPatch)>>>,
}

impl Subscriber for TimedWindow {
  fn send(&self, patch: &ViewPatch) -> Result<(), SubscriberGone> {
    self.patches.lock().map_err(|_poisoned| SubscriberGone)?.push((Instant::now(), patch.clone()));
    Ok(())
  }
}

/// While the events of a run stream, its patches go out at most one per `PATCH_INTERVAL` (B15), so a run of T ms costs
/// ⌈T / 16⌉ + 2 patches at most (B1), not one per event; the end of the build goes out at once with the event that ended
/// it (`UnappliedBranchesFound`): the tips are known before the detection and the update check end, whose own patches
/// and the run's end come after it
#[tokio::test(start_paused = true)]
async fn the_patches_of_a_run_keep_the_interval_and_leave_at_once_when_the_build_ends() {
  const PACE: Duration = Duration::from_millis(3);
  let commits: Vec<String> = (0..32).map(|index| format!("c{index}")).collect();
  let commits: Vec<&str> = commits.iter().map(String::as_str).collect();
  let mut events = vec![grouping(vec![grouped("auth", &commits)])];
  events.extend(commits.iter().map(|commit| synced("auth", commit, CommitSyncStatus::Created)));
  events.push(branch_status("auth", BranchSyncStatus::Created));
  let build_end = events.len();
  events.push(SyncEvent::UnappliedBranchesFound { branches: Vec::new() });
  // the detection: the remote status of the branch moves on
  events.extend((0..5).map(|index| SyncEvent::RemoteStatusUpdate(remote_at("auth", &format!("tip{index}")))));
  let event_count = events.len();
  let host = Arc::new(ScriptedHost::default());
  host.push_paced(events, Ok(report(false, &[])), PACE);
  let (sessions, _clock) = scripted(&host);
  let key = key("/repo");
  let window = TimedWindow::default();
  let (_, empty) = sessions.subscribe(&key, Box::new(window.clone())).await.unwrap();

  let started = Instant::now();
  sessions.sync(&key, SyncReason::Manual).wait().await.unwrap();
  let elapsed = started.elapsed();
  let patches = std::mem::take(&mut *window.patches.lock().unwrap());
  let sent_at = host.sent_at.lock().unwrap().clone();
  assert_eq!(sent_at.len(), event_count);

  let budget = usize::try_from(elapsed.as_millis().div_ceil(PATCH_INTERVAL.as_millis())).unwrap() + 2;
  assert!(
    patches.len() <= budget,
    "{} patches for {event_count} events in {elapsed:?}, B1 allows {budget}",
    patches.len()
  );
  let detection = patches
    .iter()
    .position(|(_, patch)| patch.changes.sync == Some(SyncState::Running { step: SyncStep::Detection }))
    .expect("a patch that says the detection runs");
  assert_eq!(patches[detection].0, sent_at[build_end], "the end of the build is not held for the interval");
  assert!(patches[detection].1.changes.branches.contains_key("auth"), "the built branch comes with it");
  let last = patches.len() - 1;
  assert!(detection < last, "the detection and the end of the run come in later patches");
  assert_eq!(patches[last].1.changes.sync, Some(SyncState::Idle));
  // the patches between the start, the end of the build and the end of the run come by the interval
  for index in (1..last).filter(|index| *index != detection) {
    let since = patches[index].0 - patches[index - 1].0;
    assert!(since >= PATCH_INTERVAL, "patch {index} came {since:?} after the one before");
  }
  // each patch follows the one before, and together they make the snapshot
  let mut view = empty;
  for (_, patch) in patches {
    crate::patch::apply_patch(&mut view, patch).unwrap();
  }
  assert_eq!(view, snapshot(&sessions, &key).await);
}

fn names(names: &[&str]) -> Vec<String> {
  names.iter().map(ToString::to_string).collect()
}

/// A window tells its session what it shows and needs: the session keeps the demand of each subscription, in place of
/// what that window said before, and asks for the union of all its windows; the demand of a window goes with its
/// subscription, and the demand of a subscription of another session is that session's
#[tokio::test]
async fn the_demand_of_a_session_is_the_union_of_its_windows_and_goes_with_each() {
  let host = Arc::new(ScriptedHost::default());
  let (sessions, _clock) = scripted(&host);
  let (repo, other) = (key("/repo"), key("/other"));
  let (main, _) = sessions.subscribe(&repo, Box::new(Window::default())).await.unwrap();
  let (review, _) = sessions.subscribe(&repo, Box::new(Window::default())).await.unwrap();
  let (elsewhere, _) = sessions.subscribe(&other, Box::new(Window::default())).await.unwrap();
  assert_eq!(sessions.demand(&repo).await, Some(Demand::default()));

  let shown = Demand {
    focused: true,
    online: true,
    visible_branches: names(&["ui", "auth"]),
    needed: names(&["auth"]),
    ..Demand::default()
  };
  sessions.set_demand(main, &shown);
  let reviewed = Demand {
    online: true,
    visible_branches: names(&["api", "auth"]),
    watched_robots: names(&["robot-7"]),
    ..Demand::default()
  };
  sessions.set_demand(review, &reviewed);
  let details = Demand {
    robot_details: names(&["robot-1"]),
    ..Demand::default()
  };
  sessions.set_demand(elsewhere, &details);
  let both = Demand {
    focused: true,
    online: true,
    visible_branches: names(&["api", "auth", "ui"]),
    needed: names(&["auth"]),
    watched_robots: names(&["robot-7"]),
    ..Demand::default()
  };
  assert_eq!(sessions.demand(&repo).await, Some(both));

  sessions.set_demand(main, &Demand::default());
  assert_eq!(sessions.demand(&repo).await, Some(reviewed), "the main window said it shows nothing now");
  sessions.unsubscribe(review);
  assert_eq!(sessions.demand(&repo).await, Some(Demand::default()), "gone with the subscription");
  assert_eq!(sessions.demand(&other).await, Some(details));
  // the details a window shows are in the view from its demand on, `Loading` until read, and go with it
  let shown_details = |view: RepositoryView| view.facts.robot_details.into_iter().map(|(id, fact)| (id, fact.state)).collect::<Vec<_>>();
  assert_eq!(shown_details(snapshot(&sessions, &other).await), vec![("robot-1".to_owned(), FactState::Loading)]);
  sessions.set_demand(elsewhere, &Demand::default());
  assert_eq!(sessions.demand(&other).await, Some(Demand::default()));
  assert_eq!(shown_details(snapshot(&sessions, &other).await), vec![]);
}

/// A window of the session of `/repo` whose host sends the `keep` of each prune of the review refs
async fn pruned_window() -> (Arc<ScriptedHost>, tokio::sync::mpsc::UnboundedReceiver<Vec<u32>>, Sessions, SessionKey, SubscriptionId) {
  let host = Arc::new(ScriptedHost::default());
  let (sent, prunes) = tokio::sync::mpsc::unbounded_channel();
  *host.prunes.lock().unwrap() = Some(sent);
  let (sessions, _clock) = scripted(&host);
  let repo = key("/repo");
  let (main, _) = sessions.subscribe(&repo, Box::new(Window::default())).await.unwrap();
  (host, prunes, sessions, repo, main)
}

/// The demand of a window that shows the review windows of `numbers`
fn windows(numbers: &[u32]) -> Demand {
  Demand {
    review_windows: numbers.to_vec(),
    ..Demand::default()
  }
}

/// The review refs are those of the pull requests the review windows of the session show: each change of them (a
/// window shows one, another, none, or goes) prunes the others, and a demand that keeps them prunes nothing
#[tokio::test]
async fn a_change_of_the_review_windows_prunes_the_review_refs_of_the_others() {
  let (_host, mut prunes, sessions, repo, main) = pruned_window().await;
  let (review, _) = sessions.subscribe(&repo, Box::new(Window::default())).await.unwrap();
  sessions.set_demand(main, &windows(&[7]));
  assert_eq!(prunes.recv().await, Some(vec![7]), "a window shows #7: the refs of the others go");
  sessions.set_demand(review, &windows(&[7, 8]));
  assert_eq!(prunes.recv().await, Some(vec![7, 8]));
  // the same windows with a focus, and the main window leaving #7 to the other, prune nothing: the next prune is the
  // one of the last window going
  sessions.set_demand(
    review,
    &Demand {
      focused: true,
      ..windows(&[8, 7])
    },
  );
  sessions.set_demand(main, &windows(&[]));
  sessions.unsubscribe(review);
  assert_eq!(prunes.recv().await, Some(vec![]), "no review window: every review ref goes");
}

/// "Fetch and refs": the first prune of a session deletes the refs of an earlier start also when it keeps nothing: a
/// change of the demand that names no review window prunes nothing, the first listing prunes once, the same listing again
/// nothing, and the next change of the windows prunes as before
#[tokio::test]
async fn the_first_prune_of_a_session_that_keeps_nothing_prunes_once() {
  use crate::review_request_facts::review_request_facts_test::available;
  let (_host, mut prunes, sessions, repo, main) = pruned_window().await;
  sessions.set_demand(
    main,
    &Demand {
      focused: true,
      ..Demand::default()
    },
  );
  for _ in 0..2 {
    let ticket = sessions.begin(&repo).await.unwrap();
    sessions.apply_facts(&repo, ticket, FactResult::ReviewRequests(available(Vec::new()))).await.unwrap();
  }
  sessions.set_demand(main, &windows(&[7]));
  assert_eq!(prunes.recv().await, Some(vec![]), "the first listing, with nothing to keep");
  assert_eq!(prunes.recv().await, Some(vec![7]), "nothing pruned between");
}

/// openspec/specs/repository/review-requests/spec.md, "Read ahead": a listing asks the host to read ahead its waiting
/// requests, the readings it tells come to the windows in the part `reviewReadings`, which no frame keeps, and the review
/// refs the prunes keep are those of the waiting requests with those of the review windows
#[tokio::test]
async fn a_listing_reads_ahead_its_waiting_requests_and_the_prunes_keep_their_refs() {
  use crate::review_readings::{ReadAheadAnswer, ReadAheadState};
  use crate::review_request_facts::review_request_facts_test::available;
  use domain_types::fixtures::review_request;
  let (host, mut prunes, sessions, repo, main) = pruned_window().await;
  let ticket = sessions.begin(&repo).await.unwrap();
  let listing = available(vec![review_request(7, 100), review_request(8, 200)]);
  sessions.apply_facts(&repo, ticket, FactResult::ReviewRequests(listing)).await.unwrap();
  assert_eq!(prunes.recv().await, Some(vec![7, 8]), "the refs of the requests that wait stay");
  assert_eq!(*host.read_ahead.lock().unwrap(), vec![vec![7, 8]]);

  let checking = ReadAheadAnswer {
    number: 7,
    head: String::new(),
    base: String::new(),
    state: ReadAheadState::Checking,
  };
  sessions.review_readings(&repo, vec![checking]).await.unwrap();
  let readings = snapshot(&sessions, &repo).await.facts.review_readings.requests;
  assert_eq!(readings.iter().map(|reading| reading.number).collect::<Vec<_>>(), vec![7]);
  // the same listing again asks only what is not being read
  let ticket = sessions.begin(&repo).await.unwrap();
  let listing = available(vec![review_request(7, 100), review_request(8, 200)]);
  sessions.apply_facts(&repo, ticket, FactResult::ReviewRequests(listing)).await.unwrap();
  assert_eq!(*host.read_ahead.lock().unwrap(), vec![vec![7, 8], vec![8]]);

  let windows = Demand {
    review_windows: vec![9],
    ..Demand::default()
  };
  sessions.set_demand(main, &windows);
  assert_eq!(prunes.recv().await, Some(vec![7, 8, 9]), "a window of another pull request keeps its refs too");
}

/// openspec/specs/repository/review-requests/spec.md, "Fetch and refs": a review window asks for its fetch apart from
/// its demand, which may reach the session after the fetch; a listing that withdraws the pull request in between prunes
/// nothing of its refs, nor does its demand, and they go once the window shows another pull request
#[tokio::test]
async fn a_fetch_before_the_demand_of_its_window_keeps_its_refs_at_a_listing_that_withdraws_it() {
  use crate::review_request_facts::review_request_facts_test::available;
  use domain_types::fixtures::review_request;
  let (_host, mut prunes, sessions, repo, main) = pruned_window().await;
  let ticket = sessions.begin(&repo).await.unwrap();
  let listing = available(vec![review_request(7, 100), review_request(8, 200)]);
  sessions.apply_facts(&repo, ticket, FactResult::ReviewRequests(listing)).await.unwrap();
  assert_eq!(prunes.recv().await, Some(vec![7, 8]));

  // the window of #7 fetches it before its demand comes; #7 no longer waits meanwhile
  sessions.review_fetching(&repo, 7).await;
  sessions.review_fetched(&repo, 7, "head".to_owned()).await;
  let ticket = sessions.begin(&repo).await.unwrap();
  sessions
    .apply_facts(&repo, ticket, FactResult::ReviewRequests(available(vec![review_request(8, 200)])))
    .await
    .unwrap();
  let (review, _) = sessions.subscribe(&repo, Box::new(Window::default())).await.unwrap();
  sessions.set_demand(review, &windows(&[7]));
  sessions.set_demand(
    main,
    &Demand {
      focused: true,
      ..Demand::default()
    },
  );
  // the next prune is the one of the window showing #9: the refs of #7 go then, not before
  sessions.set_demand(review, &windows(&[9]));
  assert_eq!(prunes.recv().await, Some(vec![8, 9]), "the listing and the late demand pruned nothing of #7");
}

/// The session of `/repo` with the review request #8 listed, and a window of its own, whose review windows it shows
async fn listed_eight(sessions: &Sessions, repo: &SessionKey, prunes: &mut tokio::sync::mpsc::UnboundedReceiver<Vec<u32>>) -> SubscriptionId {
  use crate::review_request_facts::review_request_facts_test::available;
  use domain_types::fixtures::review_request;
  let ticket = sessions.begin(repo).await.unwrap();
  sessions
    .apply_facts(repo, ticket, FactResult::ReviewRequests(available(vec![review_request(8, 200)])))
    .await
    .unwrap();
  assert_eq!(prunes.recv().await, Some(vec![8]));
  let (review, _) = sessions.subscribe(repo, Box::new(Window::default())).await.unwrap();
  review
}

/// openspec/specs/repository/review-requests/spec.md, "Fetch and refs": a window shows #7 while its fetch runs and moves
/// on before the fetch ends: the end of the fetch prunes nothing, the set the prunes keep being the same, and what it
/// wrote after the prune of the move goes with the next prune, which keeps no #7; so for a stack whose window closes
#[tokio::test]
async fn a_fetch_that_ends_after_its_window_moved_on_keeps_none_of_its_refs() {
  let (_host, mut prunes, sessions, repo, _main) = pruned_window().await;
  let review = listed_eight(&sessions, &repo, &mut prunes).await;
  sessions.set_demand(review, &windows(&[7]));
  assert_eq!(prunes.recv().await, Some(vec![7, 8]));
  sessions.review_fetching(&repo, 7).await;
  sessions.set_demand(review, &windows(&[9]));
  assert_eq!(prunes.recv().await, Some(vec![8, 9]), "the window moved on while the fetch of #7 ran");
  sessions.review_fetched(&repo, 7, "head".to_owned()).await;

  sessions.review_fetching(&repo, 9).await;
  sessions.set_demand(review, &windows(&[]));
  assert_eq!(prunes.recv().await, Some(vec![8]), "the end of the fetch of #7 pruned nothing, and nothing keeps #7");
  sessions.review_stack_fetched(&repo, 9, vec![(8, "eight".to_owned()), (9, "nine".to_owned())]).await;
  sessions.set_demand(review, &windows(&[10]));
  assert_eq!(prunes.recv().await, Some(vec![8, 10]), "nothing keeps #9 or its layers either");
}

/// "Fetch and refs": a fetch that fails or is stopped before the demand of its window came keeps nothing, what it wrote
/// going with the next prune; one whose window shows its pull request keeps its refs
#[tokio::test]
async fn a_fetch_that_ends_without_a_head_keeps_its_refs_only_while_its_window_shows_them() {
  use crate::review_request_facts::review_request_facts_test::available;
  let (_host, mut prunes, sessions, repo, _main) = pruned_window().await;
  let review = listed_eight(&sessions, &repo, &mut prunes).await;
  sessions.review_fetching(&repo, 7).await;
  sessions.review_fetch_ended(&repo, 7);
  sessions.set_demand(review, &windows(&[9]));
  assert_eq!(prunes.recv().await, Some(vec![8, 9]), "it failed before the demand of its window came");

  sessions.set_demand(review, &windows(&[7]));
  assert_eq!(prunes.recv().await, Some(vec![7, 8]));
  sessions.review_fetching(&repo, 7).await;
  sessions.review_fetch_ended(&repo, 7);
  // a listing that withdraws #8: the failure left the pull request the window shows kept
  let ticket = sessions.begin(&repo).await.unwrap();
  sessions.apply_facts(&repo, ticket, FactResult::ReviewRequests(available(Vec::new()))).await.unwrap();
  assert_eq!(prunes.recv().await, Some(vec![7]));
}

/// "Fetch and refs": a window fetches #7 while a stack window that showed #7 closes before the demand of the window of
/// #7 came: the refs go with that change, but the head the fetch brought is the one the readiness of #7 is asked at
#[tokio::test]
async fn a_fetch_keeps_its_head_when_another_window_drops_its_pull_request_while_it_runs() {
  use crate::review_request_facts::review_request_facts_test::available;
  use domain_types::fixtures::review_request;
  use domain_types::review_request::ReviewRequest;
  let (_host, _prunes, sessions, repo, main) = pruned_window().await;
  let request = ReviewRequest {
    head_ref_oid: "head-7".to_owned(),
    base_is_default: true,
    ..review_request(7, 100)
  };
  let ticket = sessions.begin(&repo).await.unwrap();
  sessions.apply_facts(&repo, ticket, FactResult::ReviewRequests(available(vec![request]))).await.unwrap();
  let (review, _) = sessions.subscribe(&repo, Box::new(Window::default())).await.unwrap();
  sessions.set_demand(main, &windows(&[7, 8, 9]));
  sessions.review_fetching(&repo, 7).await;
  sessions.set_demand(main, &windows(&[]));
  sessions.review_fetched(&repo, 7, "head-7".to_owned()).await;
  sessions.set_demand(review, &windows(&[7]));
  let tip = sessions
    .read(&repo, |_, facts| facts.review_requests.readiness_asks(&[7]).remove(&7).flatten().map(|ask| ask.tip))
    .await;
  assert_eq!(tip, Some(Some("head-7".to_owned())));
}

/// "Fetch and refs": the prunes decided while one runs wait as one, the newest: a burst of changes of the windows runs
/// the prune that ran and the last one, and a fetch that started meanwhile waits for both
#[tokio::test]
async fn the_prunes_decided_while_one_runs_run_as_the_newest() {
  let (host, mut prunes, sessions, repo, main) = pruned_window().await;
  let (started, release) = host.hold_prune();
  sessions.set_demand(main, &windows(&[1]));
  started.await.unwrap();
  for number in 2..=5 {
    sessions.set_demand(main, &windows(&[number]));
  }
  let mut fetching = std::pin::pin!(sessions.review_fetching(&repo, 9));
  let mut context = std::task::Context::from_waker(std::task::Waker::noop());
  assert!(fetching.as_mut().poll(&mut context).is_pending());
  assert_eq!(sessions.demand(&repo).await.map(|demand| demand.review_windows), Some(vec![5]));
  release.send(()).unwrap();
  fetching.await;
  assert_eq!(prunes.try_recv(), Ok(vec![1]));
  assert_eq!(prunes.try_recv(), Ok(vec![5]), "the prunes of #2, #3 and #4 gave their place to the newest");
  assert_eq!(prunes.try_recv(), Err(tokio::sync::mpsc::error::TryRecvError::Empty));
}

/// "Fetch and refs": the prunes of a session run one after another in the order it decided them, so an older `keep`
/// never runs after a newer one
#[tokio::test]
async fn the_prunes_of_a_session_run_in_the_order_it_decided_them() {
  let (host, mut prunes, sessions, repo, main) = pruned_window().await;
  let (started, release) = host.hold_prune();
  sessions.set_demand(main, &windows(&[7]));
  started.await.unwrap();
  sessions.set_demand(main, &windows(&[8]));
  assert_eq!(
    sessions.demand(&repo).await.map(|demand| demand.review_windows),
    Some(vec![8]),
    "the second prune is decided"
  );
  release.send(()).unwrap();
  assert_eq!(prunes.recv().await, Some(vec![7]), "the first one ends first");
  assert_eq!(prunes.recv().await, Some(vec![8]));
}

/// "Fetch and refs": a review fetch writes only once every prune the session decided before it started has ended, so
/// none of them deletes what it writes; with no prune running the session answers it at once
#[tokio::test]
async fn a_review_fetch_writes_once_the_prunes_decided_before_it_ended() {
  let (host, mut prunes, sessions, repo, main) = pruned_window().await;
  sessions.review_fetching(&repo, 9).await;
  let (started, release) = host.hold_prune();
  sessions.set_demand(main, &windows(&[7]));
  started.await.unwrap();
  let mut fetching = std::pin::pin!(sessions.review_fetching(&repo, 8));
  let mut context = std::task::Context::from_waker(std::task::Waker::noop());
  assert!(fetching.as_mut().poll(&mut context).is_pending());
  // the session has the start of the fetch
  assert_eq!(sessions.demand(&repo).await.map(|demand| demand.review_windows), Some(vec![7]));
  assert!(fetching.as_mut().poll(&mut context).is_pending(), "the prune decided before it runs");
  release.send(()).unwrap();
  fetching.await;
  assert_eq!(prunes.try_recv(), Ok(vec![7, 9]), "the prune ended before the fetch was answered");
}

/// A timer of a session waits on the session clock: on a test clock until an advance reaches its time, not before; a
/// time that has come waits nothing
#[tokio::test]
async fn a_timer_waits_on_the_test_clock_until_an_advance_reaches_its_time() {
  let clock = TestClock::new();
  sleep_until(&clock, Duration::ZERO).await;
  let timer = tokio::spawn({
    let clock = clock.clone();
    async move { sleep_until(&clock, Duration::from_mins(1)).await }
  });
  for _ in 0..10 {
    tokio::task::yield_now().await;
  }
  clock.advance(Duration::from_secs(59));
  for _ in 0..10 {
    tokio::task::yield_now().await;
  }
  assert!(!timer.is_finished(), "59 s of 60");
  clock.advance(Duration::from_secs(1));
  tokio::time::timeout(UNHURRIED, timer).await.unwrap().unwrap();
}

/// What the scheduler of the facts heard of the session since the last call, by kind
fn heard(events: &mut tokio::sync::mpsc::UnboundedReceiver<SessionEvent>) -> Vec<String> {
  let mut kinds = Vec::new();
  while let Ok(SessionEvent { kind, .. }) = events.try_recv() {
    kinds.push(match kind {
      SessionEventKind::Watched(watched) => format!("watched {watched}"),
      SessionEventKind::Closed => "closed".to_owned(),
      SessionEventKind::Focus(focused) => format!("focus {focused}"),
      SessionEventKind::Demand(demand) => format!("demand focused {}", demand.focused),
      SessionEventKind::TableCommitted { .. } => "table committed".to_owned(),
      SessionEventKind::PushEnded { heads } => format!("pushed {:?}", heads.iter().map(|head| head.subject.name()).collect::<Vec<_>>()),
      SessionEventKind::PullRequestWritten => "pull request written".to_owned(),
      SessionEventKind::Robots {
        digest: RobotsDigest { active, .. },
        ..
      } => format!("robots {:?}", active.iter().map(|robot| robot.id.as_str()).collect::<Vec<_>>()),
      SessionEventKind::Readiness(digest) => format!("readiness {:?}", digest.subjects.iter().map(|subject| subject.key.as_str()).collect::<Vec<_>>()),
      SessionEventKind::Refresh { .. } => "refresh".to_owned(),
      SessionEventKind::Quiet { .. } => "quiet".to_owned(),
    });
  }
  kinds
}

/// Patronus lists one running robot, `auth-robot` of the branch `auth`
fn auth_robot_listed() -> PatronusRobotsResult {
  PatronusRobotsResult {
    availability: PatronusAvailability::Available,
    robots: vec![robot("auth-robot", Some("auth"), PatronusRobotStatus::Running, 10)],
    github_repository: None,
  }
}

/// A session rests once its sync ended: the actor has nothing in flight, and its ask of the facts goes to the scheduler
/// behind every event the actor sent before (here the window and the committed table), which answers whether a read is
/// in flight; a second ask finds the actor handled that ask alone between them. Without a scheduler the facts rest
#[tokio::test]
async fn a_session_whose_sync_ended_rests_and_its_ask_of_the_facts_comes_behind_its_events() {
  let host = Arc::new(ScriptedHost::default());
  host.push(auth_built(), Ok(report(false, &[])));
  let (sessions, _clock) = scripted(&host);
  let (mut events, key) = (sessions.events().unwrap(), key("/repo"));
  let window = Window::default();
  sessions.subscribe(&key, Box::new(window)).await.unwrap();
  let synced = sessions.sync(&key, SyncReason::Manual);
  synced.wait().await.unwrap();

  let scheduler = async {
    let mut before = Vec::new();
    loop {
      match events.recv().await.unwrap().kind {
        SessionEventKind::Quiet { reply } => {
          reply.send(false).unwrap();
          return before;
        }
        kind => before.push(format!("{kind:?}").split([' ', '(', '{']).next().unwrap().to_owned()),
      }
    }
  };
  let (first, before) = tokio::join!(sessions.quiet(&key), scheduler);
  assert_eq!(before, ["Watched", "TableCommitted"]);
  let first = first.unwrap();
  assert!(first.actor && !first.facts && !first.rests(), "{first:?}");

  drop(events);
  let second = sessions.quiet(&key).await.unwrap();
  assert!(second.rests(), "no scheduler: no read in flight");
  assert_eq!(second.handled, first.handled + 1);
}

/// The scheduler hears what the facts of a session are asked by: a window watches it, its table is committed, the
/// robots the poll asks about (those of its branches, on the tips of the table); a read numbers itself when it starts,
/// its answer reaches the windows as a patch, and the answer of a read of a session that closed meanwhile applies to the
/// session opened again under the key no more
#[tokio::test]
async fn the_reads_of_the_facts_reach_the_windows_and_the_scheduler_hears_what_it_asks_by() {
  let host = Arc::new(ScriptedHost::default());
  host.push(auth_built(), Ok(report(false, &[])));
  let (sessions, _clock) = scripted(&host);
  let mut events = sessions.events().unwrap();
  assert!(sessions.events().is_none(), "one consumer");
  let key = key("/repo");
  let window = Window::default();
  sessions.subscribe(&key, Box::new(window.clone())).await.unwrap();
  sessions.sync(&key, SyncReason::Manual).wait().await.unwrap();
  assert_eq!(heard(&mut events), vec!["watched true", "table committed"]);

  let ticket = sessions.begin(&key).await.unwrap();
  let listed = auth_robot_listed();
  let read = RobotsRead::List { full: true };
  let applied = sessions.apply_facts(&key, ticket, FactResult::Robots { read, result: listed.clone() }).await.unwrap();
  assert_eq!(heard(&mut events), vec![r#"robots ["auth-robot"]"#]);
  let version = applied.version;
  assert_eq!(
    applied.robots.unknown_failing,
    vec!["auth-robot".to_owned()],
    "a running robot of the table, not known failing"
  );
  // the view of the robots derives from the answer in the blocking pool: its patch may have come after this one already
  let patch = window.take().into_iter().find(|patch| patch.next == version).expect("the patch of the answer");
  assert_eq!(patch.changes.facts.unwrap().robots.unwrap().robots.keys().collect::<Vec<_>>(), vec!["auth-robot"]);

  // a start's robot: newer than every read before, polled from now on
  let started = robot("started", Some("auth"), PatronusRobotStatus::Running, 20);
  sessions.write_robot(&key, started).await.unwrap();
  assert_eq!(heard(&mut events), vec![r#"robots ["started"]"#]);
  assert_eq!(snapshot(&sessions, &key).await.facts.robots.robots["started"].status, PatronusRobotStatus::Running);

  let late = sessions.begin(&key).await.unwrap();
  sessions.close_worktree("/repo");
  sessions.subscribe(&key, Box::new(Window::default())).await.unwrap();
  assert_eq!(heard(&mut events), vec!["closed", "watched true"]);
  assert_eq!(sessions.apply_facts(&key, late, FactResult::Robots { read, result: listed }).await, None);
  assert!(snapshot(&sessions, &key).await.facts.robots.robots.is_empty());
}

/// The readiness: a subject a window needs is in the view at once (`Loading` until Patronus answers), the scheduler hears
/// what to ask with the tip the row shows; its answer reaches the windows; a new tip makes it `Stale` in the patch that
/// shows the tip, and Check Approvals Again makes it `Stale` at once and tells the scheduler to recheck it
#[tokio::test]
async fn the_readiness_a_window_needs_is_in_its_view_and_stale_in_the_patch_of_a_new_tip() {
  let host = Arc::new(ScriptedHost::default());
  host.push(auth_built(), Ok(report(false, &[])));
  let (sessions, _clock) = scripted(&host);
  let sessions = Arc::new(sessions);
  let mut events = sessions.events().unwrap();
  let key = key("/repo");
  let window = Window::default();
  let (id, _) = sessions.subscribe(&key, Box::new(window.clone())).await.unwrap();
  sessions.sync(&key, SyncReason::Manual).wait().await.unwrap();
  let ticket = sessions.begin(&key).await.unwrap();
  let listed = PatronusRobotsResult::from(PatronusAvailability::Available);
  sessions
    .apply_facts(
      &key,
      ticket,
      FactResult::Robots {
        read: RobotsRead::List { full: true },
        result: listed,
      },
    )
    .await
    .unwrap();
  drop(heard(&mut events));

  let needs = Demand {
    needed: vec!["auth".to_owned()],
    ..Demand::default()
  };
  sessions.set_demand(id, &needs);
  assert_eq!(snapshot(&sessions, &key).await.facts.readiness["auth"].state, FactState::Loading);
  assert_eq!(heard(&mut events), vec!["demand focused false", r#"readiness ["auth"]"#]);
  let subject = sessions.readiness_digest(&key).await.subjects.remove(0);
  assert_eq!((subject.ask.tip.as_str(), subject.recheck), ("copy-a1", false));

  let ticket = sessions.begin(&key).await.unwrap();
  let answer = ReadinessAnswer {
    result: Ok(BranchReviewReadiness {
      branch_name: "auth".to_owned(),
      tip: "copy-a1".to_owned(),
      requirement: None,
      readiness: ReviewReadiness::NotRequired,
    }),
    subject,
  };
  sessions.apply_facts(&key, ticket, FactResult::Readiness(vec![answer])).await.unwrap();
  let fact = snapshot(&sessions, &key).await.facts.readiness["auth"].clone();
  assert_eq!(
    (fact.state, fact.value.map(|value| value.readiness)),
    (FactState::Fresh, Some(ReviewReadiness::NotRequired))
  );

  // the copy of a new sync moves the tip: the patch that shows it has the readiness stale
  drop(window.take());
  sessions
    .apply(&key, |state| state.apply(synced("auth", "a1", CommitSyncStatus::Created)))
    .version()
    .await
    .unwrap();
  let version = sessions
    .apply(&key, |state| {
      state.apply(SyncEvent::CommitSynced {
        branch_name: "auth".to_owned(),
        commit_hash: "a1".to_owned(),
        new_hash: "copy-a1-new".to_owned(),
        status: CommitSyncStatus::Created,
        resolved: None,
      });
    })
    .version()
    .await
    .unwrap();
  // the view of the robots and its landing needs derive in the blocking pool: their patches may still come after it
  let patch = window.take().into_iter().find(|patch| patch.next == version).expect("the patch of the new tip");
  assert!(patch.changes.branches.contains_key("auth"));
  assert_eq!(patch.changes.facts.unwrap().readiness["auth"].state, FactState::Stale { reason: None });
  drop(heard(&mut events));

  // Check Approvals Again: stale at once, the scheduler asks it with the recheck
  let refresh = tokio::spawn({
    let (sessions, key) = (Arc::clone(&sessions), key.clone());
    async move { sessions.refresh(&key, FactFamily::Readiness, FactRefreshReason::Manual, Some("auth".to_owned())).await }
  });
  let mut told = Vec::new();
  while told.len() < 2 {
    told.push(events.recv().await.unwrap().kind);
  }
  assert!(matches!(&told[0], SessionEventKind::Readiness(digest) if digest.subjects[0].recheck));
  let SessionEventKind::Refresh { subject, reply, .. } = told.remove(1) else {
    panic!("{told:?}")
  };
  assert_eq!(subject.as_deref(), Some("auth"));
  drop(reply);
  assert_eq!(refresh.await.unwrap(), None);
}

/// A listing of `acme/monorepo` with the pull request of `auth` into `master`, which alice approved, and what the token
/// may do there
fn approved_listing(viewer_permission: Option<ViewerPermission>) -> PullRequestsResult {
  let mut approved = pull_request("auth", 7);
  approved.reviewers.push(Reviewer {
    login: "alice".to_owned(),
    state: ReviewerState::Approved,
    requested: false,
  });
  PullRequestsResult {
    viewer_permission,
    pull_requests: [("auth".to_owned(), approved)].into(),
    ..PullRequestsResult::unavailable(PullRequestAvailability::Available {
      owner: "acme".to_owned(),
      name: "monorepo".to_owned(),
    })
  }
}

/// The pull requests: a listing reaches the windows as a patch and tells the scheduler the bases whose rules it reads; a
/// retarget of the app applies at once, newer than the listing that started before it, which keeps it, and lists them
/// again (a close lists nothing); a push that pushed lists them again with the heads it left, an unapplied branch none
#[tokio::test]
async fn the_writes_of_the_pull_requests_apply_at_once_and_a_late_listing_keeps_them() {
  let host = Arc::new(ScriptedHost::default());
  let (sessions, _clock) = scripted(&host);
  let mut events = sessions.events().unwrap();
  let (key, window) = synced_window(&sessions, &host, "/repo", auth_built()).await;
  let listed = approved_listing(Some(ViewerPermission::Write));
  let ticket = sessions.begin(&key).await.unwrap();
  let applied = sessions.apply_facts(&key, ticket, FactResult::PullRequests(listed.clone())).await.unwrap();
  assert_eq!(applied.rule_bases, vec!["master".to_owned()]);
  let patch = window.take().pop().unwrap();
  let pull_requests = patch.changes.facts.unwrap().pull_requests.unwrap();
  assert_eq!(pull_requests.pull_requests.keys().collect::<Vec<_>>(), vec!["auth"]);
  // what the token may do there goes with the answer
  assert_eq!(
    (pull_requests.repository.as_deref(), pull_requests.viewer_permission),
    (Some("acme/monorepo"), Some(ViewerPermission::Write))
  );
  drop(heard(&mut events));

  let late = sessions.begin(&key).await.unwrap();
  let retarget = PullRequestWrite::Retargeted {
    number: 7,
    base: "release".to_owned(),
  };
  let version = sessions.write_pull_request(&key, retarget).await.unwrap();
  assert_eq!(window.take().pop().unwrap().next, version);
  assert_eq!(heard(&mut events), vec!["pull request written"]);
  sessions.apply_facts(&key, late, FactResult::PullRequests(listed)).await.unwrap();
  assert_eq!(snapshot(&sessions, &key).await.facts.pull_requests.pull_requests["auth"].base_ref_name, "release");
  sessions.write_pull_request(&key, PullRequestWrite::Closed { number: 7 }).await.unwrap();
  assert_eq!(heard(&mut events), Vec::<String>::new(), "a close lists nothing");

  push(&sessions, &key, pushing("auth"), Ok(pushed("auth", "pushed"))).await.unwrap();
  assert_eq!(heard(&mut events), vec![r#"pushed ["auth"]"#]);
  let unapplied = vec![RemoteSubject::Unapplied("old".to_owned())];
  push(&sessions, &key, unapplied, Ok(pushed("old", "pushed"))).await.unwrap();
  assert_eq!(heard(&mut events), Vec::<String>::new(), "an unapplied branch has no pull request");
}

/// A repository that lands by a push into its target on GitHub reads the rules of the target besides those of the
/// approved bases, each once; the route a sync read reaches the header of the view
#[tokio::test]
async fn a_push_route_reads_the_rules_of_the_target() {
  let host = Arc::new(ScriptedHost::default());
  let (sessions, _clock) = scripted(&host);
  let mut events = auth_built();
  let landing = LandingRemote {
    setting: Some(LandingSetting::Push),
    patronus_host: false,
    patronus_default: false,
    patronus: false,
    github: LocalGitHub::Repository { name: "acme/monorepo".to_owned() },
    push_repository: Some("acme/monorepo".to_owned()),
    target: Some("main".to_owned()),
    remote: Some("origin".to_owned()),
    auto_safe_push_groups: Vec::new(),
  };
  if let SyncEvent::BranchesGrouped { landing: read, .. } = &mut events[0] {
    **read = landing.clone();
  }
  let (key, _window) = synced_window(&sessions, &host, "/repo", events).await;
  assert_eq!(snapshot(&sessions, &key).await.header.landing, landing);
  let ticket = sessions.begin(&key).await.unwrap();
  let applied = sessions.apply_facts(&key, ticket, FactResult::PullRequests(approved_listing(None))).await.unwrap();
  assert_eq!(applied.rule_bases, vec!["main".to_owned(), "master".to_owned()]);
}

/// The table a sync of `auth` leaves (`auth_built`): `auth` built at its copy
fn auth_table() -> BranchTable {
  BranchTable {
    prefix: "test".to_owned(),
    baseline: "origin/master".to_owned(),
    branches: vec![grouped("auth", &["a1"])],
    tips: [("test/virtual/auth".to_owned(), "copy-a1".to_owned())].into(),
    ..BranchTable::default()
  }
}

/// What a push into the target told the session: the copy it landed lands its subject at the tip it pushed, until a
/// fetch shows it, so a second click pushes nothing; a refusal of the server stays for the gate of the route, which asks
/// about it before the next push, and a push that lands forgets it. The route reaches the view as its own part
#[tokio::test]
async fn a_push_into_the_target_lands_its_subject_and_a_refusal_of_the_server_stays_for_the_gate() {
  let host = Arc::new(ScriptedHost::default());
  let (sessions, _clock) = scripted(&host);
  let mut events = auth_built();
  // off GitHub: no gate but the server's
  if let SyncEvent::BranchesGrouped { landing, .. } = &mut events[0] {
    **landing = LandingRemote {
      setting: Some(LandingSetting::Push),
      target: Some("master".to_owned()),
      remote: Some("origin".to_owned()),
      ..LandingRemote::default()
    };
  }
  host.push_table(events, Ok(report(false, &[])), auth_table());
  let key = key("/repo");
  sessions.subscribe(&key, Box::new(Window::default())).await.unwrap();
  sessions.sync(&key, SyncReason::Manual).wait().await.unwrap();
  let open = LandingRoute::Push {
    gate: RouteGate::Open,
    remote: Some("origin".to_owned()),
  };
  assert_eq!(snapshot(&sessions, &key).await.route, open);
  assert_eq!(snapshot(&sessions, &key).await.landed_states.get("auth"), None);

  let pushed = |tip: &str| BaselinePush {
    tip: tip.to_owned(),
    upstream: "origin/master".to_owned(),
  };
  let refusal = BaselineRefusal {
    target: "master".to_owned(),
    message: "remote: master is protected".to_owned(),
  };
  sessions.tell_baseline_push(&key, Vec::new(), Some(refusal)).await.unwrap();
  let view = snapshot(&sessions, &key).await;
  assert_eq!(
    view.route,
    LandingRoute::Push {
      gate: RouteGate::Confirm {
        confirmations: vec![Reason::BaselineRefusedPush {
          target: "master".to_owned(),
          message: "remote: master is protected".to_owned(),
        }],
      },
      remote: Some("origin".to_owned()),
    }
  );
  assert_eq!(view.landed_states.get("auth"), None, "a refused push landed nothing");

  sessions.tell_baseline_push(&key, vec![("auth".to_owned(), pushed("copy-a1"))], None).await.unwrap();
  let view = snapshot(&sessions, &key).await;
  assert_eq!(view.route, open, "the server took this one");
  assert_eq!(
    view.landed_states.get("auth").map(|landed| &landed.by),
    Some(&LandedBy::Baseline {
      upstream: "origin/master".to_owned()
    })
  );
  // a copy built anew since (another tip) is new work
  sessions.tell_baseline_push(&key, vec![("auth".to_owned(), pushed("older-copy"))], None).await.unwrap();
  assert_eq!(snapshot(&sessions, &key).await.landed_states.get("auth"), None);
}

/// The Patronus part of the session's view once `done` says it is, asked again until then (the view and the landing
/// needs are derived in the blocking pool)
async fn patronus_when(sessions: &Sessions, key: &SessionKey, done: impl Fn(&PatronusPart) -> bool) -> PatronusPart {
  view_when(sessions, key, |view| done(&view.patronus)).await.patronus
}

/// How long a poll of the tests waits for its state: a limit no run reaches, so a loaded machine fails no test by it (the
/// count of 2000 polls of 5 ms before ran out in a run at load 43)
const UNHURRIED: Duration = Duration::from_mins(1);

/// The view of the session of `key` once `done` holds of it
async fn view_when(sessions: &Sessions, key: &SessionKey, done: impl Fn(&RepositoryView) -> bool) -> RepositoryView {
  let started = std::time::Instant::now();
  while started.elapsed() < UNHURRIED {
    let view = snapshot(sessions, key).await;
    if done(&view) {
      return view;
    }
    tokio::time::sleep(Duration::from_millis(5)).await;
  }
  panic!("the view never came: {:?}", snapshot(sessions, key).await)
}

/// Waits until `done` holds of what a host counted
async fn counted(done: impl Fn() -> bool) {
  let started = std::time::Instant::now();
  while !done() {
    assert!(started.elapsed() < UNHURRIED, "the host never counted it");
    tokio::time::sleep(Duration::from_millis(5)).await;
  }
}

/// Every window of a session counts the same time left: the view says the estimate of each running robot, over the
/// robots it lists and the history of finished robots the host had as the session opened; a robot that finishes goes
/// into the history the host keeps, and the estimate of the next robot learns from it, while the finished one has none
#[tokio::test]
async fn the_view_estimates_the_running_robots_over_the_history_it_opened_with_and_keeps_the_robots_that_finish() {
  const STARTED: u32 = 1_704_189_600;
  let host = Arc::new(ScriptedHost::default());
  let earlier = PatronusRobot {
    finish_time: Some(STARTED - 3600 + 40 * 60),
    ..robot("earlier", Some("ui"), PatronusRobotStatus::Success, STARTED - 3600)
  };
  *host.robot_history.lock().unwrap() = vec![FinishedRobot::of(&earlier).unwrap()];
  let (sessions, _clock) = scripted(&host);
  let key = key("/repo");
  sessions.subscribe(&key, Box::new(Window::default())).await.unwrap();
  let running = robot("r1", Some("auth"), PatronusRobotStatus::Running, STARTED);
  list_robots(&sessions, &key, vec![running.clone()]).await;
  let view = view_when(&sessions, &key, |view| view.robot_estimates.contains_key("r1")).await;
  let rough = |seconds| RobotEstimate {
    seconds,
    basis: EstimateBasis::Mode,
  };
  assert_eq!(view.robot_estimates["r1"], rough(40 * 60));

  let merged = PatronusRobot {
    status: PatronusRobotStatus::Success,
    finish_time: Some(STARTED + 60 * 60),
    ..running
  };
  let next = robot("r2", Some("auth"), PatronusRobotStatus::Running, STARTED + 2 * 3600);
  list_robots(&sessions, &key, vec![merged, next]).await;
  let view = view_when(&sessions, &key, |view| view.robot_estimates.contains_key("r2")).await;
  assert_eq!(view.robot_estimates.get("r1"), None, "a finished robot has none");
  assert_eq!(view.robot_estimates["r2"], rough(50 * 60), "the median of 40 and 60 minutes");
  counted(|| {
    host
      .recorded_histories
      .lock()
      .unwrap()
      .last()
      .is_some_and(|history| history.iter().any(|robot| robot.id == "r1"))
  })
  .await;
  let kept: Vec<String> = host.recorded_histories.lock().unwrap().last().unwrap().iter().map(|robot| robot.id.clone()).collect();
  assert_eq!(kept, ["r1", "earlier"], "the newest finish first");
}

/// Patronus answered the session of `key` with `robots`, a full list
async fn list_robots(sessions: &Sessions, key: &SessionKey, robots: Vec<PatronusRobot>) {
  let ticket = sessions.begin(key).await.unwrap();
  let listed = PatronusRobotsResult {
    availability: PatronusAvailability::Available,
    robots,
    github_repository: None,
  };
  let read = RobotsRead::List { full: true };
  sessions.apply_facts(key, ticket, FactResult::Robots { read, result: listed }).await.unwrap();
}

/// `util` adds a name `flow` uses, synced in a session with a window; the host answers that `flow` needs `util`
async fn util_and_flow(facts: &Arc<HostFacts>) -> (TestRepo, Sessions, SessionKey) {
  let repo = ahead_of_origin(&["(util) Add controlUrl", "(flow) Start with controlUrl"]);
  let declared_by = StackCommit {
    id: "util-commit".to_string(),
    subject: "Add controlUrl".to_string(),
    branch: "util".to_string(),
  };
  let need = LandingRefusal::MissingDeclaration {
    branch: "flow".to_string(),
    identifier: "controlUrl".to_string(),
    file: "src/b/Use.kt".to_string(),
    line: 3,
    used_by: StackCommit {
      branch: "flow".to_string(),
      ..declared_by.clone()
    },
    declared_by,
    fix: LandingFix::Restack {
      branch: "flow".to_string(),
      onto: "util".to_string(),
    },
    landing_in: None,
  };
  *facts.needs.lock().unwrap() = Needs::from([("flow".to_string(), vec![need])]);
  let (sessions, _clock) = with_git_facts(GitCommandExecutor::new(), Arc::clone(facts), true);
  let key = SessionKey {
    worktree: repo.path_str().to_string(),
    prefix: "test".to_string(),
  };
  sessions.subscribe(&key, Box::new(Window::default())).await.unwrap();
  assert_eq!(outcome(sessions.sync(&key, SyncReason::Open)).await, Ok(SyncOutcome::Synced));
  (repo, sessions, key)
}

/// The session derives what the robots land, landed and hold once Patronus answered (`Loading` until then, the table
/// alone tells nothing), names the robot of each row, then computes the landing needs of the table with what the view
/// names landed, once: a missing declaration names the running Safe Push of the branch that adds the name, and an
/// answer of the same robots derives and computes nothing again
#[tokio::test]
async fn the_session_derives_the_patronus_view_and_its_landing_needs_once_patronus_answered() {
  let facts = Arc::new(HostFacts::default());
  let (_repo, sessions, key) = util_and_flow(&facts).await;
  let before = snapshot(&sessions, &key).await.patronus;
  assert_eq!((before.state, before.view), (FactState::Loading, PatronusView::default()), "Patronus has not answered");

  let table = sessions.table(&key).await.unwrap();
  let util_tip = table.table.tip_of("util").unwrap().to_string();
  let running = PatronusRobot {
    source_revision: Some(util_tip),
    ..robot("robot-1", Some("util"), PatronusRobotStatus::Running, 100)
  };
  list_robots(&sessions, &key, vec![running.clone()]).await;
  let part = patronus_when(&sessions, &key, |part| part.landing_needs == FactState::Fresh).await;
  assert_eq!(part.state, FactState::Fresh);
  let util = &part.view.branches["util"];
  assert_eq!(util.robot_id.as_deref(), Some("robot-1"));
  let LandingNeeds::Known { refusals } = &part.view.branches["flow"].landing_needs else {
    panic!("{part:?}")
  };
  let [LandingRefusal::MissingDeclaration { landing_in, .. }] = &refusals[..] else {
    panic!("{refusals:?}")
  };
  assert_eq!(landing_in.as_ref().map(|robot| robot.robot_id.as_str()), Some("robot-1"));
  assert_eq!(part.view.branches["util"].landing_needs, LandingNeeds::Known { refusals: Vec::new() });
  assert_eq!(facts.computed.lock().unwrap().len(), 1);

  list_robots(&sessions, &key, vec![running]).await;
  assert_eq!(snapshot(&sessions, &key).await.patronus, part, "the same robots derive nothing again");
  assert_eq!(facts.computed.lock().unwrap().len(), 1, "nor compute the needs again");
}

/// A sync that moved a tip on the same baseline keeps the needs of the tips before while the new ones are computed (the
/// part `Stale`): flow still needs util and util nothing, so no patch carries another step of either, and the default
/// start of flow waits for the fresh needs meanwhile; their answer makes them fresh, the step as it was
#[tokio::test]
async fn a_sync_that_moved_a_tip_keeps_the_steps_of_the_needs_before_and_its_start_waits_for_the_new_ones() {
  let facts = Arc::new(HostFacts::default());
  let (repo, sessions, key) = util_and_flow(&facts).await;
  list_robots(&sessions, &key, Vec::new()).await;
  let answered = view_when(&sessions, &key, |view| view.patronus.landing_needs == FactState::Fresh).await;
  assert_eq!(answered.next_steps["flow"].step.row, StepRow::OnePrime, "flow needs util");
  let window = Window::default();
  sessions.subscribe(&key, Box::new(window.clone())).await.unwrap();

  let mut gate = Gate::arm(&facts.needs_gate);
  repo.create_commit("(flow) Start twice with controlUrl", "flow-twice.txt", "twice");
  assert_eq!(outcome(sessions.sync(&key, SyncReason::Manual)).await, Ok(SyncOutcome::Synced));
  gate.arrived().await;
  let stale = view_when(&sessions, &key, |view| view.patronus.landing_needs == FactState::Stale { reason: None }).await;
  for name in ["flow", "util"] {
    assert_eq!(stale.next_steps[name].step, answered.next_steps[name].step, "{name} keeps its step");
  }
  let needs = FactWait {
    fact: LandFact::LandingNeeds,
    failed: None,
  };
  assert!(
    stale.lands["flow"].safe_push.waits.contains(&needs),
    "its start waits for the fresh needs: {:?}",
    stale.lands["flow"]
  );

  gate.go();
  let fresh = view_when(&sessions, &key, |view| view.patronus.landing_needs == FactState::Fresh).await;
  assert_eq!(fresh.next_steps["flow"].step, answered.next_steps["flow"].step);
  assert!(!fresh.lands["flow"].safe_push.waits.contains(&needs), "{:?}", fresh.lands["flow"]);
  let patches = window.take();
  // flow, which the sync rebuilds, says its sync meanwhile (row 1, `Syncing`): that is the sync's, not the needs'; no
  // patch carries a wait for the needs or another step of the needs, and util, whose tip stayed, gets no patch at all
  let other: Vec<_> = patches
    .iter()
    .filter_map(|patch| patch.changes.next_steps.get("flow"))
    .map(|view| &view.step)
    .filter(|step| **step != answered.next_steps["flow"].step && !(step.row == StepRow::One && step.safe_push == Some(StepBlocker::Syncing)))
    .collect();
  assert_eq!(other, Vec::<&NextStep>::new(), "no patch of another step of flow");
  assert!(
    patches.iter().all(|patch| !patch.changes.next_steps.contains_key("util")),
    "util: no patch of its next step"
  );
}

/// A view the host can't derive is `Unavailable` with why, never an empty view; the next answer of Patronus derives it
/// again, also of the same robots
#[tokio::test]
async fn a_view_that_failed_is_derived_again_after_the_next_answer_of_patronus() {
  let facts = Arc::new(HostFacts::default());
  let (_repo, sessions, key) = util_and_flow(&facts).await;
  *facts.fails_view.lock().unwrap() = true;
  list_robots(&sessions, &key, Vec::new()).await;
  let failed = patronus_when(&sessions, &key, |part| part.state != FactState::Loading).await;
  assert_eq!(
    failed.state,
    FactState::Unavailable {
      reason: ApiError::internal("the test fails the view")
    }
  );
  assert_eq!(failed.view, PatronusView::default());

  *facts.fails_view.lock().unwrap() = false;
  list_robots(&sessions, &key, Vec::new()).await;
  // without robots the view is Fresh and empty before its landing needs come: each branch has them after
  let part = patronus_when(&sessions, &key, |part| part.landing_needs == FactState::Fresh).await;
  assert_eq!(part.state, FactState::Fresh);
  assert!(part.view.branches.contains_key("util"), "{part:?}");
}

/// A derivation git fails to tell the content of a robot's commit to fails (`facts::derive_patronus`, `ContentFailed`):
/// the view is `Stale` with why, read of the robots as they are meanwhile, and the next answer of Patronus derives it
/// again, also of the same robots; here the merged robot of util took a commit no copy is, and the repository is gone
/// (its `.git` moved away) while the view is derived
#[tokio::test]
async fn a_derivation_git_fails_to_tell_the_content_to_is_stale_and_derived_again_after_the_next_answer_of_patronus() {
  use sync_utils::fs_retry::rename;
  let facts = Arc::new(HostFacts::default());
  let (repo, sessions, key) = util_and_flow(&facts).await;
  list_robots(&sessions, &key, Vec::new()).await;
  assert_eq!(patronus_when(&sessions, &key, |part| part.state != FactState::Loading).await.state, FactState::Fresh);

  let table = sessions.table(&key).await.unwrap();
  let merged = PatronusRobot {
    source_revision: Some(table.table.branch("util").unwrap().commits[0].id.clone()),
    finish_time: Some(200),
    ..robot("robot-1", Some("util"), PatronusRobotStatus::Success, 100)
  };
  let (git_dir, away) = (repo.path().join(".git"), repo.path().join("git-away"));
  rename(&git_dir, &away).unwrap();
  list_robots(&sessions, &key, vec![merged.clone()]).await;
  // the derivation of the robot answered: it failed, or it is the view of the robot
  let failed = patronus_when(&sessions, &key, |part| match &part.state {
    FactState::Stale { reason } => reason.is_some(),
    state => *state == FactState::Fresh && part.view.branches.get("util").is_some_and(|util| util.robot_id.is_some()),
  })
  .await;
  let FactState::Stale { reason: Some(reason) } = &failed.state else {
    panic!("{:?}", failed.state)
  };
  assert!(reason.message.starts_with("Cannot tell what the merged Safe Pushes landed"), "{reason:?}");
  assert_eq!(failed.view.branches["util"].robot_id.as_deref(), Some("robot-1"), "the robots as they are");

  rename(&away, &git_dir).unwrap();
  list_robots(&sessions, &key, vec![merged]).await;
  let part = patronus_when(&sessions, &key, |part| part.state == FactState::Fresh).await;
  assert_eq!(part.view.branches["util"].robot_id.as_deref(), Some("robot-1"));
}

/// The frame of `/repo` under the prefix of the tests: the table of a sync of `auth`, the facts Patronus and GitHub
/// answered, through JSON as the object cache keeps it
fn auth_frame() -> CachedSession {
  let mut state = TableState::with_prefix("test");
  run_sync(&mut state, auth_built());
  let frame = frame_of(&key("/repo"), None, &state, &answered_facts());
  serde_json::from_value(serde_json::to_value(frame).unwrap()).unwrap()
}

/// A session that opens with a frame of its key answers the frame at once, `cached`, with its facts `Cached`, and syncs
/// by itself (the worktree was synced before): that first sync patches only what differs from the frame (no row of a
/// quiet resync), and a focus during it runs no second one
#[tokio::test]
async fn a_seeded_session_answers_its_frame_cached_and_its_first_sync_patches_only_what_differs() {
  let host = Arc::new(ScriptedHost::with_frame(Some(auth_frame())));
  host.set_inputs(1);
  let (sessions, key, gate, window, view) = gated_window(&host).await;
  assert!(view.cached);
  assert_eq!(view.branches["auth"].sync.status, BranchStatus::Created);
  assert_eq!(view.facts.robots.head.state, FactState::Cached);
  assert_eq!(view.sync, SyncState::Running { step: SyncStep::Grouping }, "its own sync runs");

  let focus = sessions.set_window_focus(&key, true).unwrap();
  let opened = sessions.sync(&key, SyncReason::Open);
  gate.notify_one();
  assert_eq!(outcome(opened).await, Ok(SyncOutcome::Synced));
  assert_eq!(outcome(focus).await, Ok(SyncOutcome::Unchanged));
  assert_eq!(host.runs(), 1, "the open and the focus are one run");

  let patches = window.take();
  assert!(patches.iter().all(|patch| patch.changes.branches.is_empty() && patch.changes.removed_branches.is_empty()));
  let mut folded = view;
  for patch in patches {
    crate::patch::apply_patch(&mut folded, patch).unwrap();
  }
  let synced = snapshot(&sessions, &key).await;
  assert_eq!(folded, synced);
  assert!(!synced.cached);
  assert_eq!(synced.facts.robots.head.state, FactState::Cached, "no answer of this process yet");
}

/// A window that holds the seed of a session (the start showed it the frame) catches up by one patch to the view the
/// session sent since; one that holds the view of the last patch gets nothing more
#[tokio::test]
async fn a_window_that_holds_the_seed_catches_up_by_one_patch() {
  let frame = auth_frame();
  let host = Arc::new(ScriptedHost::with_frame(Some(frame.clone())));
  host.push(auth_built(), Ok(report(false, &[])));
  // the windows that subscribe after the sync find what it read unchanged
  host.set_inputs(1);
  let (sessions, _clock) = scripted(&host);
  let key = key("/repo");
  sessions.sync(&key, SyncReason::Open).wait().await.unwrap();
  let synced = snapshot(&sessions, &key).await;
  let epoch = synced.version.epoch;

  // the seed the session made of the frame, of a worktree synced before (`with_frame`)
  let (mut state, mut facts) = frame.seed();
  state.synced = true;
  facts.number_news(epoch, 0);
  let mut seed = View::seeded(epoch, &state, &facts).snapshot();
  let have = Some(Version { epoch, seq: 0 });
  let (_, joined) = sessions.subscribe_from(&key, Box::new(Window::default()), have).await.unwrap();
  let Joined::CatchUp(catch_up) = joined else {
    panic!("a window that holds the seed catches up, not {joined:?}");
  };
  assert_eq!((catch_up.base.seq, catch_up.next), (0, synced.version));
  crate::patch::apply_patch(&mut seed, *catch_up).unwrap();
  assert_eq!(seed, synced);
  let (_, joined) = sessions.subscribe_from(&key, Box::new(Window::default()), Some(synced.version)).await.unwrap();
  assert_eq!(joined, Joined::Holds);
}

/// The session of /repo as the start of the app opens it (`open_seeded`): synced before, with no frame of the host (the
/// seed can only be the start's), its first sync, which builds auth, held until the gate is notified; the seed it answers
async fn opened_from_the_start_with_the_sync_held() -> (Arc<ScriptedHost>, Sessions, SessionKey, Arc<Notify>, RepositoryView) {
  let host = Arc::new(ScriptedHost::with_frame(None));
  host.set_inputs(1);
  let gate = Arc::new(Notify::new());
  host.push_gated(auth_built(), Ok(report(false, &[])), Some(Arc::clone(&gate)));
  let (sessions, _clock) = scripted(&host);
  let key = key("/repo");
  let seed = sessions.open_seeded(&key, auth_frame()).await.unwrap();
  (host, sessions, key, gate, seed)
}

/// The start of the app opens the session of the frame it read (`open_seeded`): the session answers the seed of that
/// frame, `cached` at the first version of its epoch, the host's own frame not read, and syncs with no window (the
/// worktree was synced before); a window that holds the seed and subscribes during that sync catches up and joins it;
/// a reload of it after that sync's table, which installs the seed again, catches up from the seed too
#[tokio::test]
async fn a_session_opened_from_the_frame_of_the_start_answers_its_seed_and_syncs_with_no_window() {
  let (host, sessions, key, gate, seed) = opened_from_the_start_with_the_sync_held().await;
  assert!(seed.cached);
  assert_eq!((seed.version.seq, seed.order.clone()), (0, vec!["auth".to_string()]));
  assert_eq!(seed.facts.robots.head.state, FactState::Cached);
  let running = view_when(&sessions, &key, |view| matches!(view.sync, SyncState::Running { .. })).await;
  assert!(running.version.seq > 0, "the sync of the open patched the view with no window");

  let window = Window::default();
  let (id, joined) = sessions.subscribe_from(&key, Box::new(window.clone()), Some(seed.version)).await.unwrap();
  let Joined::CatchUp(catch_up) = joined else {
    panic!("the window that holds the seed catches up, not {joined:?}");
  };
  let mut shown = seed.clone();
  crate::patch::apply_patch(&mut shown, *catch_up).unwrap();
  assert!(matches!(shown.sync, SyncState::Running { .. }));
  gate.notify_one();
  let synced = view_when(&sessions, &key, |view| !view.cached && view.sync == SyncState::Idle).await;
  for patch in window.take() {
    crate::patch::apply_patch(&mut shown, patch).unwrap();
  }
  assert_eq!(shown, synced);
  assert_eq!(host.runs(), 1, "the window joined the sync of the open");

  // a reload of the window: the page knows whether it saw that end (`src/model/store.ts`), the session catches it up
  sessions.unsubscribe(id);
  let (_, joined) = sessions.subscribe_from(&key, Box::new(Window::default()), Some(seed.version)).await.unwrap();
  assert!(matches!(joined, Joined::CatchUp(_)), "{joined:?}");
}

/// A page that reloads while the first sync of a seeded session commits: the patch of the table of this run goes to its
/// channel before the page load ends its subscription, and a Tauri channel to a page that went away takes a send
/// without a failure, so the page never sees that patch although the session sent it. The reloaded page installs the
/// seed again and catches up from it to the table of this run, the end of that run in it (the page ends it there unless
/// it saw it before the reload)
#[tokio::test]
async fn a_page_that_reloads_as_the_first_sync_commits_catches_up_from_the_seed_to_the_table_of_this_run() {
  let (host, sessions, key, gate, seed) = opened_from_the_start_with_the_sync_held().await;
  // the page that reloads: its channel takes every patch, and nothing of it reaches a page
  let gone = Window::default();
  let (id, _) = sessions.subscribe_from(&key, Box::new(gone.clone()), Some(seed.version)).await.unwrap();
  gate.notify_one();
  let synced = view_when(&sessions, &key, |view| !view.cached && view.sync == SyncState::Idle).await;
  assert!(
    gone.take().iter().any(|patch| patch.changes.cached == Some(false)),
    "the patch of the table of this run went to the channel of the page that went away"
  );
  // the page load ends the old subscription; the new page holds the seed of its init script
  sessions.unsubscribe(id);
  let (_, joined) = sessions.subscribe_from(&key, Box::new(Window::default()), Some(seed.version)).await.unwrap();
  let Joined::CatchUp(catch_up) = joined else {
    panic!("the reloaded page catches up from the seed, not {joined:?}");
  };
  assert_eq!(catch_up.changes.cached, Some(false), "the end of the first sync the page never saw");
  let mut shown = seed;
  crate::patch::apply_patch(&mut shown, *catch_up).unwrap();
  assert_eq!(shown, synced);
  assert_eq!(host.runs(), 1);
}

/// A window that comes back to a session kept idle (a switch back within `IDLE_LIMIT`) syncs it as a window that opens
/// it: a sync of the session committed its table, so the inputs are read and it runs when they changed; a session never
/// synced reads nothing
#[tokio::test]
async fn a_window_that_watches_a_kept_session_anew_syncs_it_when_the_inputs_changed() {
  let host = two_runs_of_auth();
  // the checks answer after the test saw their count: what a run at load 43 did
  *host.late_answer.lock().unwrap() = Duration::from_millis(50);
  let (sessions, _clock) = scripted(&host);
  let key = key("/repo");
  let (id, _) = sessions.subscribe(&key, Box::new(Window::default())).await.unwrap();
  sessions.unsubscribe(id);
  let (id, _) = sessions.subscribe(&key, Box::new(Window::default())).await.unwrap();
  snapshot(&sessions, &key).await;
  assert_eq!((*host.checks.lock().unwrap(), host.runs()), (0, 0), "never synced: nothing is read");
  sessions.sync(&key, SyncReason::Manual).wait().await.unwrap();
  let checks = *host.checks.lock().unwrap();
  sessions.unsubscribe(id);

  // back with nothing changed: the inputs read once, no run. The open of the window ends with the answer of its check
  // (an open joins the check in flight, and the view shows none): the next one checks on its own, after a commit
  let (id, _) = sessions.subscribe(&key, Box::new(Window::default())).await.unwrap();
  counted(|| *host.checks.lock().unwrap() == checks + 1).await;
  assert_eq!(outcome(sessions.sync(&key, SyncReason::Open)).await, Ok(SyncOutcome::Unchanged));
  assert_eq!(host.runs(), 1);
  sessions.unsubscribe(id);

  // back after a commit elsewhere: it syncs
  host.set_inputs(2);
  sessions.subscribe(&key, Box::new(Window::default())).await.unwrap();
  counted(|| host.runs() == 2).await;
}

/// The frame keeps what the sync built of the rows beside them (`CachedBuild`), so the session it seeds derives the next
/// step and the actions of each row before its first sync: the rewrites run, a push waits for that sync
/// (`ActionBlocker::Cached`, "Waits for the first sync")
#[tokio::test]
async fn a_seeded_session_shows_the_steps_and_the_actions_of_its_rows_a_push_waiting_for_the_first_sync() {
  let host = Arc::new(ScriptedHost::default());
  host.push_table(auth_built(), Ok(report(false, &[])), auth_table());
  let (sessions, _clock) = scripted(&host);
  let key = key("/repo");
  sessions.sync(&key, SyncReason::Manual).wait().await.unwrap();
  let frame = host.saved(1).await.remove(0);
  let built = frame.table.built.clone().expect("the frame keeps the build of its sync");
  assert_eq!((built.baseline.as_str(), built.tips.len()), ("origin/master", 1));
  let synced = snapshot(&sessions, &key).await;

  // the next start of the app
  let (other, _clock) = scripted(&host);
  let seed = other
    .open_seeded(&key, serde_json::from_value(serde_json::to_value(frame).unwrap()).unwrap())
    .await
    .unwrap();
  assert!(seed.cached);
  assert_eq!(seed.next_steps.get("auth").map(|step| &step.step), synced.next_steps.get("auth").map(|step| &step.step));
  let action = |id: ActionId| seed.actions["auth"].iter().find(|action| action.id == id).map(|action| action.availability.clone());
  assert_eq!(action(ActionId::Push), Some(Availability::Disabled { reason: ActionBlocker::Cached }));
  assert!(seed.actions["auth"].iter().any(|action| action.availability == Availability::Enabled), "the rewrites run");
}

/// A frame of another prefix of the worktree, or of another schema, seeds nothing: the session opens empty
#[tokio::test]
async fn a_frame_of_another_prefix_or_schema_seeds_nothing() {
  let other_prefix = CachedSession {
    key: SessionKey {
      prefix: "other".to_string(),
      ..key("/repo")
    },
    ..auth_frame()
  };
  let other_schema = CachedSession {
    schema: FRAME_SCHEMA + 1,
    ..auth_frame()
  };
  for frame in [other_prefix, other_schema] {
    let host = host_of(frame, WorktreeEpoch::NotASlot);
    let (_sessions, view) = first_view(&host).await;
    assert!(!view.cached);
    assert_eq!(view.order, Vec::<String>::new());
    assert_eq!(view.facts.robots.head.state, FactState::Loading);
  }
}

/// A host whose worktree was not synced before, its frame `frame`, its epoch `epoch`
fn host_of(frame: CachedSession, epoch: WorktreeEpoch) -> Arc<ScriptedHost> {
  let host = Arc::new(ScriptedHost::with_frame(Some(frame)));
  *host.synced_before.lock().unwrap() = false;
  *host.epoch.lock().unwrap() = epoch;
  host
}

/// The epoch of a slot that holds the lease `id`
fn lease(id: &str) -> WorktreeEpoch {
  WorktreeEpoch::Lease(id.to_owned())
}

/// Sessions on `host` and the view of a window that subscribes to the session of `/repo`
async fn first_view(host: &Arc<ScriptedHost>) -> (Sessions, RepositoryView) {
  let (sessions, _clock) = scripted(host);
  let (_, view) = sessions.subscribe(&key("/repo"), Box::new(Window::default())).await.unwrap();
  (sessions, view)
}

/// `auth_frame` saved under the lease `epoch` of the slot
fn frame_of_lease(epoch: &str) -> CachedSession {
  CachedSession {
    epoch: Some(epoch.to_owned()),
    ..auth_frame()
  }
}

/// A slot of a lease pool keeps its path from one lease to the next: a frame saved under an earlier lease
/// (`CachedSession::epoch`) seeds nothing of the lease the slot holds now, which shows no rows of that lease, and the
/// frames a session saves are of its epoch
#[tokio::test]
async fn a_frame_of_an_earlier_lease_of_the_slot_seeds_nothing() {
  let host = host_of(frame_of_lease("lease-a"), lease("lease-b"));
  let (sessions, view) = first_view(&host).await;
  assert!(!view.cached);
  assert_eq!(view.order, Vec::<String>::new());

  // the first sync of the lease of now saves the frame of it
  host.push(auth_built(), Ok(report(false, &[])));
  sessions.sync(&key("/repo"), SyncReason::Manual).wait().await.unwrap();
  assert_eq!(host.saved(1).await[0].epoch.as_deref(), Some("lease-b"));

  // the frame of the lease of now seeds
  let (_sessions, view) = first_view(&host_of(frame_of_lease("lease-b"), lease("lease-b"))).await;
  assert!(view.cached);
  assert_eq!(view.order, ["auth"]);
}

/// The session of `/repo` under the lease `lease-a`, seeded from its frame and kept idle as its window left: the host,
/// the sessions, its key and the view the window had
async fn kept_under_lease_a() -> (Arc<ScriptedHost>, Sessions, SessionKey, RepositoryView) {
  let host = host_of(frame_of_lease("lease-a"), lease("lease-a"));
  let (sessions, _clock) = scripted(&host);
  let key = key("/repo");
  let (first, view) = sessions.subscribe(&key, Box::new(Window::default())).await.unwrap();
  assert_eq!(view.order, ["auth"]);
  sessions.unsubscribe(first);
  (host, sessions, key, view)
}

/// A session kept idle after its window left (`IDLE_LIMIT`) is of the lease its slot held then: a window that comes back
/// once the slot was returned and leased again opens a new session, as for a worktree it never showed, whose frame of
/// the lease before seeds nothing; under the same lease it joins the kept one
#[tokio::test]
async fn a_window_that_comes_back_to_a_session_kept_under_an_earlier_lease_opens_a_new_one() {
  let (host, sessions, key, view) = kept_under_lease_a().await;
  let (again, kept) = sessions.subscribe(&key, Box::new(Window::default())).await.unwrap();
  assert_eq!(kept.version.epoch, view.version.epoch, "the same lease joins the kept session");
  sessions.unsubscribe(again);

  *host.epoch.lock().unwrap() = lease("lease-b");
  let (_, fresh) = sessions.subscribe(&key, Box::new(Window::default())).await.unwrap();
  assert_ne!(fresh.version.epoch, view.version.epoch, "another session");
  assert!(!fresh.cached);
  assert_eq!(fresh.order, Vec::<String>::new());
}

/// A window shows a slot of a lease pool while the slot goes back and an agent leases it again: the stamp of that `brd
/// lease get` reads the epoch, and the session opens anew for the new lease by the code of an open, in a new epoch of
/// the view. Its window gets one patch from the version it holds into that epoch, which applies to no view, so the
/// window reads the snapshot, which has none of the rows of the lease before; the scheduler of the facts hears the
/// session close and watched again, and the answer of a read of the lease before applies to the session no more. The
/// first sync of the new worktree is the user's, and an epoch the files could not tell changes nothing
#[tokio::test]
async fn a_stamp_under_another_lease_opens_the_session_anew_for_that_lease() {
  let host = host_of(frame_of_lease("lease-a"), lease("lease-a"));
  let (sessions, _clock) = scripted(&host);
  let mut events = sessions.events().unwrap();
  let key = key("/repo");
  let window = Window::default();
  let (_, view) = sessions.subscribe(&key, Box::new(window.clone())).await.unwrap();
  assert_eq!(view.order, ["auth"]);

  *host.epoch.lock().unwrap() = WorktreeEpoch::Unknown;
  assert_eq!(outcome(sessions.sync(&key, SyncReason::Stamp)).await, Ok(SyncOutcome::Skipped));
  assert_eq!(snapshot(&sessions, &key).await.order, ["auth"], "an unknown epoch changes nothing");

  *host.epoch.lock().unwrap() = lease("lease-b");
  let held = snapshot(&sessions, &key).await;
  let late = sessions.begin(&key).await.unwrap();
  window.take();
  heard(&mut events);
  assert_eq!(outcome(sessions.sync(&key, SyncReason::Stamp)).await, Ok(SyncOutcome::Skipped));
  let now = snapshot(&sessions, &key).await;
  assert_eq!((now.order.clone(), now.synced, now.cached), (Vec::<String>::new(), false, false));
  assert_ne!(now.version.epoch, held.version.epoch, "a new epoch of the view: no row of the lease before mixes in");
  assert_eq!(heard(&mut events), vec!["closed", "watched true"]);

  let patches = window.take();
  let hand_over = patches.first().expect("the patch into the new epoch");
  assert_eq!((hand_over.base, hand_over.next.epoch), (held.version, now.version.epoch));
  assert_eq!(hand_over.changes, TableChanges::default());
  assert!(
    matches!(crate::patch::apply_patch(&mut held.clone(), hand_over.clone()), Err(PatchRejected::ForeignEpoch { .. })),
    "no window applies it: it reads the snapshot"
  );
  assert!(patches[1..].iter().all(|patch| patch.base.epoch == now.version.epoch), "{patches:#?}");

  let read = RobotsRead::List { full: true };
  let listed = auth_robot_listed();
  assert_eq!(
    sessions.apply_facts(&key, late, FactResult::Robots { read, result: listed }).await,
    None,
    "a read of the lease before"
  );
  assert!(snapshot(&sessions, &key).await.facts.robots.robots.is_empty());
  assert_eq!(host.runs(), 0, "the first sync of the new worktree is the user's");
}

/// A window subscribes to the session of `key` and asks a manual sync, whose run started when this answers: the window's
/// subscription, the view it got and the ticket of the sync
async fn a_run_in_flight(sessions: &Sessions, host: &ScriptedHost, key: &SessionKey) -> (SubscriptionId, RepositoryView, SyncTicket) {
  let (id, view) = sessions.subscribe(key, Box::new(Window::default())).await.unwrap();
  let manual = sessions.sync(key, SyncReason::Manual);
  while host.runs() == 0 {
    tokio::task::yield_now().await;
  }
  (id, view, manual)
}

/// Waits until the scheduler of the facts hears the session close, as a stamp finds the new lease of its slot
async fn hears_closed(events: &mut tokio::sync::mpsc::UnboundedReceiver<SessionEvent>) {
  let closed = async {
    while let Some(SessionEvent { kind, .. }) = events.recv().await {
      if matches!(kind, SessionEventKind::Closed) {
        return;
      }
    }
  };
  tokio::time::timeout(UNHURRIED, closed).await.expect("the session closes as the stamp finds the new lease");
}

/// A stamp of another lease comes while a run of the session under the lease before is in flight, with the inputs
/// changed and a request waiting for the follow-up: the run cannot be cancelled and ends for its request, while the
/// scheduler of the facts hears the session close at once; then the session opens anew for the new lease, its table of
/// no run, and no recheck of the stamp and no follow-up of the session before runs: the waiting request gets nothing
#[tokio::test]
async fn a_stamp_under_another_lease_during_a_run_opens_the_session_anew_once_the_run_ended() {
  let host = host_of(frame_of_lease("lease-a"), lease("lease-a"));
  host.set_inputs(1);
  let gate = Arc::new(Notify::new());
  host.push_gated(auth_built(), Ok(report(false, &[])), Some(Arc::clone(&gate)));
  // what a recheck or a follow-up of the session before would run
  host.push(auth_built(), Ok(report(false, &[])));
  let (sessions, _clock) = scripted(&host);
  let mut events = sessions.events().unwrap();
  let key = key("/repo");
  let (_, view, manual) = a_run_in_flight(&sessions, &host, &key).await;
  let follow_up = sessions.sync(&key, SyncReason::AfterRewrite);
  heard(&mut events);

  *host.epoch.lock().unwrap() = lease("lease-b");
  host.set_inputs(2);
  let stamp = sessions.sync(&key, SyncReason::Stamp);
  // the stamp found the new lease during the run: nothing of the lease before is read from now
  hears_closed(&mut events).await;
  assert_eq!(snapshot(&sessions, &key).await.version.epoch, view.version.epoch, "the run in flight ends first");

  gate.notify_one();
  assert_eq!(outcome(manual).await, Ok(SyncOutcome::Synced), "the run ended for its request");
  assert_eq!(outcome(follow_up).await, Ok(SyncOutcome::Skipped), "no follow-up of the session before");
  assert_eq!(outcome(stamp).await, Ok(SyncOutcome::Skipped), "the first sync of the new worktree is the user's");
  let now = snapshot(&sessions, &key).await;
  assert_ne!(now.version.epoch, view.version.epoch, "the session of the new lease");
  assert_eq!((now.order.clone(), now.synced), (Vec::<String>::new(), false), "nothing of the run of the lease before");
  assert_eq!(host.runs(), 1, "no recheck of the stamp under the session before");
  // closed again as it opened anew: a close of a session the scheduler holds no task of does nothing
  assert_eq!(heard(&mut events), vec!["closed", "watched true"]);
}

/// A stamp of another lease comes while a run of the session under the lease before is in flight, and the last window
/// leaves and comes back during the run while the files cannot tell the epoch of the slot (a read during a rename), so
/// the window watches the session of the lease before again (`close_of_another_epoch` closes only on two known epochs):
/// the scheduler of the facts heard the session close at the stamp, then heard a window watch it, for which it makes a
/// task of the session of the lease before; the session closes again as it opens anew for the new lease, so that task
/// ends, and the window watches the session of the new lease
#[tokio::test]
async fn a_window_back_during_the_run_before_a_new_lease_hears_the_session_close_again_as_it_opens_anew() {
  let host = host_of(frame_of_lease("lease-a"), lease("lease-a"));
  host.set_inputs(1);
  let gate = Arc::new(Notify::new());
  host.push_gated(auth_built(), Ok(report(false, &[])), Some(Arc::clone(&gate)));
  let (sessions, _clock) = scripted(&host);
  let mut events = sessions.events().unwrap();
  let key = key("/repo");
  let (first, _, manual) = a_run_in_flight(&sessions, &host, &key).await;
  *host.epoch.lock().unwrap() = lease("lease-b");
  let stamp = sessions.sync(&key, SyncReason::Stamp);
  hears_closed(&mut events).await;

  // the last window leaves and comes back while the run of the lease before is in flight
  *host.epoch.lock().unwrap() = WorktreeEpoch::Unknown;
  sessions.unsubscribe(first);
  let (_back, _) = sessions.subscribe(&key, Box::new(Window::default())).await.unwrap();
  *host.epoch.lock().unwrap() = lease("lease-b");
  gate.notify_one();
  assert_eq!(outcome(manual).await, Ok(SyncOutcome::Synced), "the run ended for its request");
  assert_eq!(outcome(stamp).await, Ok(SyncOutcome::Skipped));
  let heard = heard(&mut events);
  let back = heard.iter().position(|kind| kind == "watched true").expect("the window came back");
  let closed_again = heard.iter().rposition(|kind| kind == "closed").expect("the session closes as it opens anew");
  assert!(back < closed_again, "the task of the window that came back is of the lease before, and ends: {heard:?}");
  assert_eq!(
    heard.last().map(String::as_str),
    Some("watched true"),
    "a window watches the session of the new lease: {heard:?}"
  );
}

/// A stamp of another lease comes while a check of the inputs of a focus is in flight: no run holds the worktree, so the
/// session opens anew at once; the focus answers nothing of the session before, and the answer of its check, which comes
/// later, is no answer of the session of the new lease
#[tokio::test]
async fn a_stamp_under_another_lease_during_a_check_opens_the_session_anew_at_once() {
  let host = host_of(frame_of_lease("lease-a"), lease("lease-a"));
  *host.synced_before.lock().unwrap() = true;
  host.set_inputs(1);
  host.push(auth_built(), Ok(report(false, &[])));
  let (sessions, _clock) = scripted(&host);
  let mut events = sessions.events().unwrap();
  let key = key("/repo");
  sessions.subscribe(&key, Box::new(Window::default())).await.unwrap();
  let opened = view_when(&sessions, &key, |view| view.sync == SyncState::Idle && host.runs() == 1).await;
  let checks = *host.checks.lock().unwrap();
  let (release, gate) = std::sync::mpsc::channel();
  *host.inputs_gate.lock().unwrap() = Some(gate);
  let focus = sessions.set_window_focus(&key, true).unwrap();
  while *host.checks.lock().unwrap() == checks {
    tokio::task::yield_now().await;
  }
  heard(&mut events);

  *host.epoch.lock().unwrap() = lease("lease-b");
  *host.synced_before.lock().unwrap() = false;
  let stamp = tokio::time::timeout(UNHURRIED, outcome(sessions.sync(&key, SyncReason::Stamp))).await;
  assert_eq!(
    stamp.expect("the stamp waits for no check"),
    Ok(SyncOutcome::Skipped),
    "the first sync of the new worktree is the user's"
  );
  assert_eq!(outcome(focus).await, Ok(SyncOutcome::Skipped), "nothing of the session before answers the focus");
  let now = snapshot(&sessions, &key).await;
  assert_ne!(now.version.epoch, opened.version.epoch, "the session opened anew during the check");
  release.send(()).unwrap();
  // the late answer of the check reached the session of the new lease, which ran nothing for it
  assert_eq!(outcome(sessions.sync(&key, SyncReason::Stamp)).await, Ok(SyncOutcome::Skipped));
  assert_eq!(host.runs(), 1);
  assert_eq!(heard(&mut events), vec!["closed", "watched true"]);
}

/// An epoch the files could not tell (a state of the pool this build cannot parse, a read during a rename) decides
/// nothing of the frame: it seeds nothing then, as it may be of another lease, and the frames the session saves keep the
/// epoch the frame of the worktree names, so the next start under that lease seeds from them
#[tokio::test]
async fn a_frame_keeps_its_epoch_while_the_epoch_of_the_worktree_cannot_be_read() {
  let host = host_of(frame_of_lease("lease-a"), WorktreeEpoch::Unknown);
  let (sessions, view) = first_view(&host).await;
  assert!(!view.cached, "no seed under an epoch the files could not tell");
  host.push(auth_built(), Ok(report(false, &[])));
  sessions.sync(&key("/repo"), SyncReason::Manual).wait().await.unwrap();
  assert_eq!(host.saved(1).await[0].epoch.as_deref(), Some("lease-a"));
}

/// A session kept idle is closed for a window that comes back only when two known epochs differ: an epoch the files
/// could not tell keeps it, so a failed read costs no sync of a session opened anew
#[tokio::test]
async fn a_kept_session_stays_while_the_epoch_of_the_worktree_cannot_be_read() {
  let (host, sessions, key, view) = kept_under_lease_a().await;
  *host.epoch.lock().unwrap() = WorktreeEpoch::Unknown;
  let (_, kept) = sessions.subscribe(&key, Box::new(Window::default())).await.unwrap();
  assert_eq!(kept.version.epoch, view.version.epoch, "the same session");
  assert_eq!(kept.order, ["auth"]);
}

/// The start of the app opens the session of the prefix the git config names now: a frame its worktree saved under
/// another prefix (the prefix changed since, in Settings or in a terminal) seeds nothing, so the window shows no rows of
/// that prefix; the session of now opens unseeded all the same and syncs at once, as the worktree was synced before
#[tokio::test]
async fn the_start_seeds_nothing_from_a_frame_of_another_prefix_than_the_one_of_now() {
  let host = Arc::new(ScriptedHost::with_frame(None));
  host.set_inputs(1);
  host.push(auth_built(), Ok(report(false, &[])));
  let (sessions, _clock) = scripted(&host);
  let now = SessionKey {
    prefix: "team".to_string(),
    ..key("/repo")
  };
  assert_ne!(auth_frame().key, now, "the frame is of the prefix before");

  assert_eq!(sessions.open_seeded(&now, auth_frame()).await, None);
  assert!(sessions.get_snapshot(&key("/repo")).await.is_none(), "no session of the frame's prefix");
  let synced = view_when(&sessions, &now, |view| view.sync == SyncState::Idle && host.runs() == 1).await;
  assert!(!synced.cached, "the table is of the sync of now, no frame of it");
  assert_eq!(synced.header.prefix, "team");
}

fn robot_ids(frame: &CachedSession) -> Vec<&str> {
  frame.facts.robots.robots.keys().map(String::as_str).collect()
}

/// Patronus answered the session of `key` with `robots`, and the session derived its view of them
async fn robots_derived(sessions: &Sessions, key: &SessionKey, robots: Vec<PatronusRobot>) {
  list_robots(sessions, key, robots).await;
  patronus_when(sessions, key, |part| part.state == FactState::Fresh).await;
}

/// The frame is saved at once when a sync commits the table, at most every `FRAME_INTERVAL` of the session clock after
/// a change of the facts (the last change waits for it), and when the session goes (swept) with what changed since
#[tokio::test]
async fn the_frame_is_saved_when_the_table_commits_after_the_facts_and_when_the_session_goes() {
  let host = Arc::new(ScriptedHost::default());
  host.push(auth_built(), Ok(report(false, &[])));
  let (sessions, clock) = scripted(&host);
  let key = key("/repo");
  let (id, _) = sessions.subscribe(&key, Box::new(Window::default())).await.unwrap();
  assert_eq!(host.saves.lock().unwrap().len(), 0, "no table, no frame");
  sessions.sync(&key, SyncReason::Manual).wait().await.unwrap();
  let saves = host.saved(1).await;
  assert_eq!((saves[0].key.clone(), saves[0].table.order.clone()), (key.clone(), vec!["auth".to_string()]));

  robots_derived(&sessions, &key, vec![robot("r1", Some("auth"), PatronusRobotStatus::Running, 10)]).await;
  assert_eq!(host.saves.lock().unwrap().len(), 1, "a change of the facts within the interval waits");
  clock.advance(FRAME_INTERVAL);
  assert_eq!(robot_ids(&host.saved(2).await[1]), ["r1"]);

  sessions.unsubscribe(id);
  // the actor counted the window out before the time moves
  snapshot(&sessions, &key).await;
  clock.advance(IDLE_LIMIT);
  robots_derived(&sessions, &key, vec![robot("r2", Some("auth"), PatronusRobotStatus::Running, 20)]).await;
  assert_eq!(robot_ids(&host.saved(3).await[2]), ["r2"], "the interval passed: at once");
  list_robots(&sessions, &key, vec![robot("r3", Some("auth"), PatronusRobotStatus::Running, 30)]).await;
  assert_eq!(sessions.sweep(), std::slice::from_ref(&key));
  assert_eq!(robot_ids(&host.saved(4).await[3]), ["r3"], "the change that waited goes with the session");
}

/// The branches of `three_built`
const THREE: [&str; 3] = ["one", "two", "three"];

/// The events of a sync that builds `one`, `two` and `three` with a commit each
fn three_built() -> Vec<SyncEvent> {
  let mut events = vec![grouping(THREE.iter().map(|name| grouped(name, &[&format!("{name}-1")])).collect())];
  for name in THREE {
    events.push(synced(name, &format!("{name}-1"), CommitSyncStatus::Created));
    events.push(branch_status(name, BranchSyncStatus::Created));
  }
  events.push(SyncEvent::UnappliedBranchesFound { branches: Vec::new() });
  events
}

/// The table a sync of `three_built` leaves: each branch built at its copy, listed in another order than its rows (the
/// table of a sync has the order of the grouping, a table rebuilt from a frame the order of the view)
fn three_table() -> BranchTable {
  BranchTable {
    prefix: "test".to_owned(),
    baseline: "origin/master".to_owned(),
    branches: THREE.iter().rev().map(|name| grouped(name, &[&format!("{name}-1")])).collect(),
    tips: THREE.iter().map(|name| (format!("test/virtual/{name}"), format!("copy-{name}-1"))).collect(),
    ..BranchTable::default()
  }
}

/// A robot of `one`
fn robots_of_one() -> Vec<PatronusRobot> {
  vec![robot("r1", Some("one"), PatronusRobotStatus::Running, 10)]
}

/// Sessions on `host` whose two next runs leave `three_table`, a window on the session of `/repo`, synced once with the
/// view of a robot of `one` derived
async fn three_with_robots(host: &Arc<ScriptedHost>) -> (Sessions, SessionKey, Window) {
  for _ in 0..2 {
    host.push_table(three_built(), Ok(report(false, &[])), three_table());
  }
  let (sessions, _clock) = scripted(host);
  let key = key("/repo");
  let window = Window::default();
  sessions.subscribe(&key, Box::new(window.clone())).await.unwrap();
  sessions.sync(&key, SyncReason::Manual).wait().await.unwrap();
  robots_derived(&sessions, &key, robots_of_one()).await;
  window.take();
  (sessions, key, window)
}

/// The end of a sync whose commit derives the Patronus view again waits for that view: the table, the view of its
/// robots and what the rules decide over both go in one patch, and the waiters of the run resolve after it, so no
/// window sees the view go stale and fresh again in patches of their own
#[tokio::test(start_paused = true)]
async fn the_end_of_a_sync_goes_with_the_view_of_its_robots_in_one_patch() {
  let host = Arc::new(ScriptedHost::default());
  let (sessions, key, window) = three_with_robots(&host).await;
  let derived = host.derivations();
  let answer = sessions.sync(&key, SyncReason::Manual).wait().await.unwrap();
  assert_eq!(host.derivations(), derived + 1, "the commit derived the view again");
  let patches = window.take();
  let end = patches.last().unwrap();
  assert_eq!(end.changes.sync, Some(SyncState::Idle));
  assert_eq!(answer.version, end.next, "the waiters of the run resolve with the patch of its end");
  assert!(patches.iter().all(|patch| patch.changes.patronus.is_none()), "the view never went stale: {patches:?}");
  assert_eq!(snapshot(&sessions, &key).await.patronus.state, FactState::Fresh);
}

/// The view of the session is of the robots as they are while their derivation runs: a Safe Push of two started since
/// the view of the robot of one was derived, and before that derivation answers (the host holds it), two is held, its
/// step says so, and the view says it is derived anew (`Stale`)
#[tokio::test(start_paused = true)]
async fn a_robot_started_while_the_derivation_of_the_view_runs_holds_its_branch_at_once() {
  use domain_types::repository_view::HoldKind;

  let host = Arc::new(ScriptedHost::default());
  let (sessions, key, _window) = three_with_robots(&host).await;
  assert_eq!(snapshot(&sessions, &key).await.next_steps["two"].hold, None);
  let (mut started, release) = host.hold_views();
  let mut robots = robots_of_one();
  robots.push(robot("r2", Some("two"), PatronusRobotStatus::Running, 20));
  list_robots(&sessions, &key, robots).await;
  started.recv().await.unwrap();
  let view = snapshot(&sessions, &key).await;
  assert_eq!(view.patronus.state, FactState::Stale { reason: None });
  let hold = view.next_steps["two"].hold.as_ref().map(|hold| (hold.kind, hold.by.robot_id.as_str()));
  assert_eq!(hold, Some((HoldKind::Own, "r2")));
  release.send(()).unwrap();
  patronus_when(&sessions, &key, |part| part.state == FactState::Fresh).await;
}

/// The end of a sync waits for the view of its robots one interval at most: a view that takes longer comes in a patch
/// of its own after the end, which goes with the view `Stale` and resolves the waiters of the run
#[tokio::test(start_paused = true)]
async fn the_end_of_a_sync_waits_for_the_view_of_its_robots_one_interval_at_most() {
  let host = Arc::new(ScriptedHost::default());
  let (sessions, key, window) = three_with_robots(&host).await;
  let (mut started, release) = host.hold_views();
  let ticket = sessions.sync(&key, SyncReason::Manual);
  // the commit's derivation runs, held by the host: the time moves by the interval only
  started.recv().await.unwrap();
  tokio::time::advance(PATCH_INTERVAL).await;
  let answer = ticket.wait().await.unwrap();
  let end = window.take().pop().unwrap();
  assert_eq!((end.changes.sync, answer.version), (Some(SyncState::Idle), end.next));
  let stale = end.changes.patronus.and_then(|patronus| patronus.state);
  assert_eq!(stale, Some(FactState::Stale { reason: None }), "the view is derived anew");

  release.send(()).unwrap();
  patronus_when(&sessions, &key, |part| part.state == FactState::Fresh).await;
  let late = window.take();
  assert_eq!(late.len(), 1, "{late:?}");
  assert_eq!(late[0].changes.patronus.as_ref().and_then(|patronus| patronus.state.clone()), Some(FactState::Fresh));
}

/// Whether `patch` carries the next step, the starts or the actions of every branch of `three_built`
fn carries_every_subject(patch: &ViewPatch) -> bool {
  let changes = &patch.changes;
  THREE
    .iter()
    .all(|name| changes.next_steps.contains_key(*name) || changes.lands.contains_key(*name) || changes.actions.contains_key(*name))
}

/// A session seeded from the frame of a run that knew the robots and the landing needs (the frame keeps the needs with
/// the inputs they are of): the view of the robots Patronus answers keeps those needs, and a first sync that leaves the
/// tips of the frame computes none; the next steps, the starts and the actions of every subject change in one patch
/// after its commit at most, the end of that sync (its rows no longer cached), never once more for the view or the needs
#[tokio::test(start_paused = true)]
async fn a_warm_first_sync_that_leaves_the_tips_of_the_frame_changes_every_subject_in_one_patch_at_most() {
  let before = Arc::new(ScriptedHost::default());
  let (sessions, key, _window) = three_with_robots(&before).await;
  patronus_when(&sessions, &key, |part| part.landing_needs == FactState::Fresh).await;
  let of = key.clone();
  let frame = sessions.read(&key, move |state, facts| frame_of(&of, None, state, facts)).await.unwrap();
  assert!(frame.facts.landing_needs.is_some(), "the frame keeps the needs");

  // the next start: the session seeded from the frame syncs as it opens, until Patronus answered the same robots
  let host = Arc::new(ScriptedHost::with_frame(Some(frame)));
  let gate = Arc::new(Notify::new());
  host.push_table_gated(three_built(), Ok(report(false, &[])), three_table(), Some(Arc::clone(&gate)));
  host.set_inputs(1);
  let (sessions, _clock) = scripted(&host);
  let window = Window::default();
  let (_, seeded) = sessions.subscribe(&key, Box::new(window.clone())).await.unwrap();
  assert!(seeded.cached);
  robots_derived(&sessions, &key, robots_of_one()).await;
  let ticket = sessions.sync(&key, SyncReason::Open);
  gate.notify_one();
  ticket.wait().await.unwrap();
  let synced = patronus_when(&sessions, &key, |part| part.state == FactState::Fresh && part.landing_needs == FactState::Fresh).await;
  assert_eq!(synced.view.branches["one"].landing_needs, LandingNeeds::Known { refusals: Vec::new() });

  let patches = window.take();
  let commit = patches.iter().position(|patch| patch.changes.sync == Some(SyncState::Idle)).unwrap();
  let wide: Vec<u32> = patches[commit..].iter().filter(|patch| carries_every_subject(patch)).map(|patch| patch.next.seq).collect();
  assert!(wide.len() <= 1, "the patches of every subject after the commit: {wide:?}");
  assert!(
    patches[..commit].iter().all(|patch| !carries_every_subject(patch)),
    "the view over the frame changed every subject"
  );
  assert_eq!(*host.needs_computed.lock().unwrap(), 0, "the needs of the frame answer its tips");
}

/// A listing of `acme/monorepo` with the merged pull request #9 of `auth`
fn merged_listing() -> PullRequestsResult {
  PullRequestsResult {
    merged_pull_requests: vec![MergedPullRequest {
      number: 9,
      head_ref_name: "user/virtual/auth".to_owned(),
      head_ref_oid: "1".repeat(40),
      merge_commit: "2".repeat(40),
      merge_author_email: Some("1+user@users.noreply.github.com".to_owned()),
      merged_at: 1_700_000_500,
    }],
    ..approved_listing(None)
  }
}

/// The run of a session pairs with the merged pull requests of its listing as it began. A listing with others than
/// those the update check of the last run asked (a conflict) syncs again, once, so the header decides on the facts a
/// click on Update would; a check that asked nothing syncs nothing on a listing
#[tokio::test]
async fn a_listing_with_other_merged_pull_requests_syncs_again_when_the_last_check_asked_them() {
  let host = Arc::new(ScriptedHost::default());
  *host.asks_merged.lock().unwrap() = true;
  // inputs that stay: an open after a run that ended runs nothing
  host.set_inputs(1);
  let (sessions, _clock) = scripted(&host);
  let (key, _window) = synced_window(&sessions, &host, "/repo", auth_built()).await;
  assert_eq!(*host.merged_asked.lock().unwrap(), [None], "no listing stands yet");

  host.push(auth_built(), Ok(report(false, &[])));
  let ticket = sessions.begin(&key).await.unwrap();
  sessions.apply_facts(&key, ticket, FactResult::PullRequests(merged_listing())).await.unwrap();
  // an open joins the run in flight, or answers that nothing changed
  sessions.sync(&key, SyncReason::Open).wait().await.unwrap();
  let revision = KnownMergedPullRequests::new(merged_listing().merged_pull_requests).revision;
  assert_eq!((host.runs(), host.merged_asked.lock().unwrap().clone()), (2, vec![None, Some(revision)]));

  // the same merged ones again: nothing to check again
  let ticket = sessions.begin(&key).await.unwrap();
  sessions.apply_facts(&key, ticket, FactResult::PullRequests(merged_listing())).await.unwrap();
  let answer = sessions.sync(&key, SyncReason::Open).wait().await.unwrap();
  assert_eq!((host.runs(), answer.outcome), (2, SyncOutcome::Unchanged));

  // a session whose checks ask nothing syncs nothing on a listing
  let host = Arc::new(ScriptedHost::default());
  host.set_inputs(1);
  let (sessions, _clock) = scripted(&host);
  let (key, _window) = synced_window(&sessions, &host, "/other", auth_built()).await;
  let ticket = sessions.begin(&key).await.unwrap();
  sessions.apply_facts(&key, ticket, FactResult::PullRequests(merged_listing())).await.unwrap();
  let answer = sessions.sync(&key, SyncReason::Open).wait().await.unwrap();
  assert_eq!((host.runs(), answer.outcome), (1, SyncOutcome::Unchanged));
}

/// A listing that comes while a run replays, before its update check asked the merged pull requests, is the one that
/// check pairs with: the header shows what a click on Update would do after that one run, with no sync more
#[tokio::test]
async fn a_listing_during_a_run_before_its_check_asked_is_the_one_its_check_pairs_with() {
  let host = Arc::new(ScriptedHost::default());
  host.set_inputs(1);
  let (sessions, _clock) = scripted(&host);
  let (key, _window) = synced_window(&sessions, &host, "/repo", auth_built()).await;
  *host.asks_merged.lock().unwrap() = true;
  *host.asks_merged_late.lock().unwrap() = true;

  let gate = Arc::new(Notify::new());
  host.push_gated(auth_built(), Ok(report(false, &[])), Some(Arc::clone(&gate)));
  let sync = sessions.sync(&key, SyncReason::Manual);
  // the run began with no merged pull requests listed; the listing comes before its check asks
  let ticket = sessions.begin(&key).await.unwrap();
  sessions.apply_facts(&key, ticket, FactResult::PullRequests(merged_listing())).await.unwrap();
  gate.notify_one();
  sync.wait().await.unwrap();
  let revision = KnownMergedPullRequests::new(merged_listing().merged_pull_requests).revision;
  assert_eq!((host.runs(), host.merged_asked.lock().unwrap().clone()), (2, vec![Some(revision)]));

  // the check asked the listing there is: an open runs nothing
  let answer = sessions.sync(&key, SyncReason::Open).wait().await.unwrap();
  assert_eq!((host.runs(), answer.outcome), (2, SyncOutcome::Unchanged));
}
