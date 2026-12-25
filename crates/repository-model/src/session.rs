//! The sessions of a process (docs/design/rust-domain-authority.md, "Идентичность и версии", "Рендер"): one session per
//! worktree and resolved branch prefix (`SessionKey`), which owns the branch table of that worktree, runs its syncs and
//! sends its windows a snapshot and then patches. A session belongs to the process, not to a window: the main window and
//! its sub-windows subscribe to the same one. Each session is an actor on the runtime (`runtime`): every call is a
//! message to it, so the table, the sync schedule and the subscribers change on one task, never under a lock.
//!
//! Life: a session lives while a window subscribes to it or one of its operations runs (a sync, a request that waits for
//! one). Without subscribers nothing runs for it (a focus syncs nothing), and `sweep` removes it once it has been idle
//! for `IDLE_LIMIT` on the session clock (`Clock`: `SystemClock` in the app, `TestClock` in the tests and the E2E
//! server). A session opened again starts a new epoch, so a window that held the old one asks for a snapshot.
//!
//! Warm start (`warm_start`): a session that opens seeds from the frame its host kept of the worktree, when it is of its
//! key and schema, and its view starts at that frame (the seed, at the first version of the epoch); a worktree synced
//! before syncs as it opens. A window that holds the seed catches up by one patch (`subscribe_from`). The session saves
//! its frame after each commit of its table, after a change of its facts at most every `runtime::FRAME_INTERVAL`, and
//! when it goes.
//!
//! Events: what the facts of the sessions are asked by (`SessionEvent`: a window watches a session or no longer does,
//! its focus and demand, a sync committed the table, the robots the poll asks about changed, a window asks a fact
//! again) go to the one consumer that takes `events`, the scheduler of the remote facts (`remote_facts::scheduler`); its
//! reads number themselves with `begin` and apply with `apply_facts`. Without a consumer nothing is sent.

use crate::branch_table::BranchTable;
use crate::facts::{AppliedFacts, BaselineRefusal, FactResult, FactStore, FactTicket, Needs, PatronusOf, RobotsDigest, TableFacts};
use crate::moved_remote::{FetchedRemote, MovedRemoteAsk};
use crate::patronus_view::ContentMemo;
use crate::pull_request_facts::{PullRequestWrite, PushedHead};
use crate::readiness_facts::ReadinessDigest;
use crate::review_readings::ReadAheadAnswer;
use crate::runtime::{Message, spawn_actor};
use crate::state::Joined;
use crate::sync_scheduler::Settled;
use crate::table::{RemoteSubject, TableState};
use crate::warm_start::CachedSession;
use domain_types::RemoteStatusUpdate;
use domain_types::commit::CommitGroup;
use domain_types::error::ApiError;
use domain_types::landing::BaselinePush;
use domain_types::patronus::{FinishedRobot, PatronusRobot};
use domain_types::pull_request::{MergedPullRequests, PullRequestReviewEvent};
use domain_types::repository_view::PatronusView;
use domain_types::review_request::{ReviewEntry, ReviewRequest};
use domain_types::session::{Demand, FactFamily, FactRefreshReason, RepositoryView, SyncAnswer, SyncReason, Version, ViewPatch};
use domain_types::worktree_epoch::WorktreeEpoch;
use history_rewrite::commit_grouper::{GroupingInputs, group_of};
use history_rewrite::store_lines::StoreLines;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::Duration;
use sync_core::lease_state::LeaseGuard;
use sync_core::sync::SyncReport;
use sync_core::sync_inputs::SyncInputs;
use sync_utils::clock::Clock;
use sync_utils::commit_subject::subject_of;
use sync_utils::span::in_current_span;
use sync_utils::timestamp::unix_now;
use tokio::runtime::Handle;
use tokio::sync::{mpsc, oneshot};
use tracing::Instrument;

/// How long a session without subscribers and operations stays before `sweep` removes it
pub const IDLE_LIMIT: Duration = Duration::from_mins(2);

/// One worktree under one branch prefix: the table never mixes two. The prefix is the one the caller resolved
/// (`BranchPrefixes` of the app's settings and the git config); two worktrees of one repository are two sessions, and
/// the caller names a worktree by one spelling of its top level. A record of the operations registry of the repository
/// names the session of its operation by it
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct SessionKey {
  pub worktree: String,
  pub prefix: String,
}

/// What happened to a session that its facts are asked by (the module's header), for the scheduler of the facts
#[derive(Debug)]
pub struct SessionEvent {
  pub key: SessionKey,
  pub kind: SessionEventKind,
}

#[derive(Debug)]
pub enum SessionEventKind {
  /// A window subscribed and the session had none (`true`), or its last window went (`false`): nothing is asked for a
  /// session no window shows
  Watched(bool),
  /// The session was removed (idle, its repository went away); a session of the same key opened later is a new one
  Closed,
  /// A window of the session gained (`true`) or lost the focus (`set_window_focus`)
  Focus(bool),
  /// The demand of all the windows of the session changed (`set_demand`)
  Demand(Demand),
  /// A sync of the session succeeded: the table is committed, with `baseline` (the merge profiles are of its target) and
  /// its pushed branches and those of the drafts of reviews after landing (`BranchTable::robot_sources_with`), whose robots
  /// are listed whoever started them
  TableCommitted { baseline: String, robot_sources: Vec<String> },
  /// A push of the app ended and pushed `heads` (the remote did not move): the pull requests are listed again, once more
  /// a little later when GitHub still shows another head of one
  PushEnded { heads: Vec<PushedHead> },
  /// The app wrote a pull request that the next step reads (a retarget, the reviewers asked, one created): the pull
  /// requests are listed again, as after a push
  PullRequestWritten,
  /// What the scheduler asks about the robots changed (`facts::robots_digest`), as of the view at `version`: an answer
  /// applied before it (`AppliedFacts::version` not newer) carries an older digest
  Robots { digest: RobotsDigest, version: Version },
  /// The subjects whose review readiness is asked changed (`ReadinessFact::digest`)
  Readiness(ReadinessDigest),
  /// A test asks whether the facts of the session rest (`Sessions::quiet`): the scheduler answers `reply` once it took
  /// every event the actor sent before this one, with whether no read of the session is in flight; with no task of the
  /// session, `true`
  Quiet { reply: oneshot::Sender<bool> },
  /// A window asks to read a fact again (`refresh`), of `subject` for a family read by subject; `reply` gets the version
  /// of the view after the patch of that read, `None` when nothing was asked
  Refresh {
    family: FactFamily,
    reason: FactRefreshReason,
    subject: Option<String>,
    reply: oneshot::Sender<Option<Version>>,
  },
}

/// Where the actors and the registry send the events of the sessions: nowhere until a consumer takes them (`events`)
#[derive(Default)]
pub(crate) struct EventSink(OnceLock<mpsc::UnboundedSender<SessionEvent>>);

impl EventSink {
  /// Whether a consumer takes the events
  pub(crate) fn is_taken(&self) -> bool {
    self.0.get().is_some_and(|sender| !sender.is_closed())
  }

  pub(crate) fn emit(&self, key: &SessionKey, kind: SessionEventKind) {
    if let Some(sender) = self.0.get() {
      // a consumer that went away hears nothing
      let _ = sender.send(SessionEvent { key: key.clone(), kind });
    }
  }
}

/// A window's subscription to the patches of a session, unique within the registry (`u32`: a number in TypeScript)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SubscriptionId(pub u32);

/// What one ask of `Sessions::quiet` found of a session
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Quiet {
  /// The messages its actor handled so far, the ask included: a second ask that finds one more found it handle nothing
  /// else between them
  pub handled: u64,
  /// Nothing of the actor is in flight or due: no run or check of the inputs, no patch that waits for its interval, no
  /// end of a run that waits for the view of its robots, no derivation of that view or of its landing needs
  pub actor: bool,
  /// The scheduler of the facts took every event the actor sent before the ask, and no read of the session is in flight
  pub facts: bool,
}

impl Quiet {
  /// Whether neither the actor nor the facts had anything in flight
  #[must_use]
  pub const fn rests(&self) -> bool {
    self.actor && self.facts
  }
}

/// The window that went away; the session drops its subscription
#[derive(Debug)]
pub struct SubscriberGone;

/// Where a session sends its patches: a Tauri channel of a window, a server-sent event stream of the E2E server
pub trait Subscriber: Send + 'static {
  /// Delivers one patch; an error drops the subscription
  ///
  /// # Errors
  /// `SubscriberGone` when the window can no longer take patches
  fn send(&self, patch: &ViewPatch) -> Result<(), SubscriberGone>;
}

/// A sync of a session in flight
pub type SyncRun = Pin<Box<dyn Future<Output = Result<Ran, ApiError>> + Send>>;

/// How a run of a session ended that is no failure
#[derive(Debug)]
pub enum Ran {
  /// The sync ran: its report and the table it built
  Synced(Box<SyncedTable>),
  /// The worktree holds another lease than the session opened under (`lease_began`): nothing synced, and the session
  /// opens anew for that lease
  AnotherLease,
}

/// What a successful sync of a session left: its report and the table it built, with the remote statuses its events
/// carried, which the session keeps as the table of its last sync (`Sessions::table`)
#[derive(Debug)]
pub struct SyncedTable {
  pub report: SyncReport,
  pub table: BranchTable,
}

/// What a session asks of its host: the sync itself, the inputs it reads, whether a focus syncs, and the git work of its
/// facts (the Patronus view, the landing needs). `runtime::GitSessionHost` runs them with git; a test runs a script
pub trait SessionHost: Send + Sync + 'static {
  /// The inputs of a sync of the session (`sync_core::sync_inputs::read_sync_inputs`); `None` when git cannot tell,
  /// which runs the sync. Blocking: the runtime calls it on the blocking pool
  fn inputs(&self, key: &SessionKey) -> Option<SyncInputs>;

  /// One sync of the session that opened under the lease `opened` (`SessionLife::opened_epoch`); its events go to
  /// `reporter`, the session's mailbox. A deferred sync (a rebase in progress, a detached HEAD, a branch under the
  /// prefix, commits ahead that do not build on the baseline) answers its `ApiError` code (`operation_in_progress`,
  /// `detached_head`, `managed_branch`, `unrelated_history`); a run of a
  /// worktree that holds another lease than `opened` syncs nothing and answers `Ran::AnotherLease` (`lease_began`), and the
  /// session opens anew for that lease. The update check of the sync pairs with `merged`, the merged pull requests of the
  /// session as the run began (`SyncOptions::merged_pull_requests`)
  fn run(&self, key: &SessionKey, opened: WorktreeEpoch, merged: Arc<dyn MergedPullRequests>, reporter: RunReporter) -> SyncRun;

  /// Whether a window of `key` that gains focus syncs (the app's `autoSyncOnFocus`)
  fn syncs_on_focus(&self, key: &SessionKey) -> bool;

  /// What the robots land, landed and hold of the table of `of` (`facts::derive_patronus`), the content the hashes and
  /// `memo` don't answer read with git. Blocking: the runtime calls it on the blocking pool
  ///
  /// # Errors
  /// Why there is no view (the E2E server fails it as a test sets)
  fn derive_patronus(&self, key: &SessionKey, of: &PatronusOf<'_>, memo: &ContentMemo) -> Result<PatronusView, ApiError>;

  /// The landing needs of the current grouping of `key` with `landed`, the commits merged Safe Pushes landed
  /// (`trial_check::landing_gate::landing_needs_of`, through the host). Blocking: the runtime calls it on the blocking
  /// pool
  ///
  /// # Errors
  /// What the computation failed with
  fn landing_needs(&self, key: &SessionKey, landed: &HashSet<String>) -> Result<Needs, ApiError>;

  /// The review refs of the repository of `key` but those of the pull requests `keep` go
  /// (`sync_core::review_fetch::prune_review_refs`, best effort): the review windows of the session show `keep` now,
  /// their fetches write it or it waits. Blocking: the runtime calls it on the blocking pool, one prune of a session at
  /// a time, in the order it decided them. Nothing by default (a host without git)
  fn prune_review_refs(&self, _key: &SessionKey, _keep: &[u32]) {}

  /// The frame the worktree of `key` was saved with last (`warm_start`), which the session seeds from when it opens, if
  /// it is of its key and schema (`CachedSession::seeds`). Blocking: the runtime calls it on the blocking pool. None by
  /// default (a host that keeps no frames)
  fn frame(&self, _key: &SessionKey) -> Option<CachedSession> {
    None
  }

  /// Keeps `frame` as the frame of its worktree, in place of the one before (`warm_start::write_frame`). Blocking: the
  /// runtime calls it on the blocking pool, one save of a session at a time. Nothing by default
  fn save_frame(&self, _frame: &CachedSession) {}

  /// The finished robots of the repository of `key` its sessions saw, the newest finish first, which the estimates learn
  /// from beside the robots the session lists (`robot_history::read_history`), read as the session opens. Blocking:
  /// the runtime calls it on the blocking pool, with `frame`. None by default (a host that keeps no history)
  fn robot_history(&self, _key: &SessionKey) -> Vec<FinishedRobot> {
    Vec::new()
  }

  /// Keeps the finished robots of `history`, the session's, in the history of the repository of `key`, with those it has
  /// (`robot_history::record_history`: another process of the user writes it too). Blocking: the runtime calls it on the
  /// blocking pool, never waited for. Nothing by default
  fn record_robot_history(&self, _key: &SessionKey, _history: &[FinishedRobot]) {}

  /// The epoch of the worktree of `key` (`lease_pool::epoch::worktree_epoch`: the lease a slot of a lease pool holds
  /// now): a frame of another epoch seeds nothing, and a session kept under another one is of an earlier lease of the
  /// slot, whose path the next lease keeps; an epoch the files could not tell (`Unknown`) decides neither. Blocking:
  /// the runtime calls it on the blocking pool, with `frame`. `NotASlot` by default
  fn epoch(&self, _key: &SessionKey) -> WorktreeEpoch {
    WorktreeEpoch::NotASlot
  }

  /// A sync of `key` succeeded and committed `table`, its tips and its baseline (not a retry, not a deferred or failed
  /// sync; a sync that changed nothing too). Called on the actor of the session, in the order of the commits and before
  /// the windows get the patch of the table, so it must not block: a host starts what it does on a commit and returns
  /// (the app reads ahead the review plans of the branches the sync moved). Nothing by default
  fn table_committed(&self, _key: &SessionKey, _table: &BranchTable) {}

  /// A listing of the review requests of `key` answered, and `requests` wait without their last reading
  /// (`review_readings::ReviewReadingsFact::asks`): the host reads what each leaves to read and tells the session
  /// (`Sessions::review_readings`). Called on the actor of the session, so it must not block. Nothing by default
  fn review_requests_listed(&self, _key: &SessionKey, _requests: Vec<ReviewRequest>) {}

  /// Whether the worktree of `key` was synced before (the `lastSyncTime` of its state, which the app's writer keeps): the
  /// session then syncs when it opens (`SyncReason::Open`), with or without a window. Blocking, called with `frame`.
  /// False by default
  fn synced_before(&self, _key: &SessionKey) -> bool {
    false
  }

  /// Now, in Unix seconds, on the clock the windows read the time of the last sync by (`lastSyncTime`): the time of a
  /// check that found the inputs unchanged (`RepositoryView::inputs_checked_at`). The system's by default; the E2E
  /// server's is the clock of the page, as is the time of the sync it records
  fn unix_now(&self, _key: &SessionKey) -> u32 {
    unix_now()
  }

  /// A successful sync of `key` hid the Landed island up to `landed_at` (Unix seconds,
  /// `domain_policy::landed_island::hidden_by_sync`), the session opened under `epoch`: the app records it for the
  /// worktree (`landedHiddenUntil`, `app_settings::projects::hide_landed`) only while the worktree holds `epoch`, as
  /// each lease has its own report, and its windows hear it. Called on the actor of the session, so it must not block:
  /// `runtime::GitSessionHost` writes it on the blocking pool. Nothing by default
  fn hide_landed(&self, _key: &SessionKey, _epoch: &WorktreeEpoch, _landed_at: u64) {}
}

/// The reporter of a sync run: its events go to the session's mailbox, tagged with the run, so the events of a run that
/// is not in flight any more are dropped
#[derive(Clone)]
pub struct RunReporter {
  pub(crate) run: u64,
  pub(crate) mailbox: mpsc::UnboundedSender<Message>,
  pub(crate) archive_active: Arc<AtomicBool>,
}

impl domain_types::ProgressReporter for RunReporter {
  fn send(&self, event: domain_types::SyncEvent) -> anyhow::Result<()> {
    self
      .mailbox
      .send(Message::Event {
        run: self.run,
        event: Box::new(event),
      })
      .map_err(|_closed| anyhow::anyhow!("The session of the sync is closed"))
  }
}

impl RunReporter {
  /// A reporter for archive checks that can finish after this run. A new run or a closed session cancels it.
  pub(crate) fn archive_reporter(&self) -> Arc<ArchiveReporter> {
    Arc::new(ArchiveReporter {
      mailbox: self.mailbox.downgrade(),
      active: Arc::clone(&self.archive_active),
    })
  }
}

pub(crate) struct ArchiveReporter {
  mailbox: mpsc::WeakUnboundedSender<Message>,
  active: Arc<AtomicBool>,
}

impl ArchiveReporter {
  /// Mark the archives that this background check will report.
  pub(crate) fn start(&self, names: &[String]) -> anyhow::Result<()> {
    anyhow::ensure!(self.active.load(Ordering::Acquire), "The archive checks were cancelled");
    let mailbox = self.mailbox.upgrade().ok_or_else(|| anyhow::anyhow!("The session of the archive checks is closed"))?;
    mailbox
      .send(Message::ArchivePending {
        active: Arc::clone(&self.active),
        names: names.to_vec(),
      })
      .map_err(|_closed| anyhow::anyhow!("The session of the archive checks is closed"))
  }
}

impl Drop for ArchiveReporter {
  fn drop(&mut self) {
    if let Some(mailbox) = self.mailbox.upgrade() {
      let _ = mailbox.send(Message::ArchivesFinished { active: Arc::clone(&self.active) });
    }
  }
}

impl domain_types::ProgressReporter for ArchiveReporter {
  fn send(&self, event: domain_types::SyncEvent) -> anyhow::Result<()> {
    anyhow::ensure!(self.active.load(Ordering::Acquire), "The archive checks were cancelled");
    let domain_types::SyncEvent::BranchIntegrationDetected { info } = event else {
      return Ok(());
    };
    let mailbox = self.mailbox.upgrade().ok_or_else(|| anyhow::anyhow!("The session of the archive checks is closed"))?;
    mailbox
      .send(Message::ArchiveDetected {
        active: Arc::clone(&self.active),
        info: Box::new(info),
      })
      .map_err(|_closed| anyhow::anyhow!("The session of the archive checks is closed"))
  }
}

/// The request of a sync: resolves when the run that serves it ends (or with the check that found nothing changed),
/// never after the follow-ups of the chain
#[derive(Debug)]
pub struct SyncTicket(pub(crate) oneshot::Receiver<Result<SyncAnswer, ApiError>>);

impl SyncTicket {
  /// How the request ended, with the version of the view after the run's last patch
  ///
  /// # Errors
  /// The `ApiError` of the run that served it (a deferred sync with its code), or an internal one when the session
  /// went away first
  pub async fn wait(self) -> Result<SyncAnswer, ApiError> {
    self.0.await.unwrap_or_else(|_| Err(ApiError::internal("The session closed before its sync ended")))
  }
}

/// What keeps a session alive, counted where its actor and the registry both see it
pub(crate) struct SessionLife {
  subscribers: AtomicUsize,
  operations: AtomicUsize,
  /// When a subscriber or an operation ended last, nanoseconds of the session clock
  last_active: AtomicU64,
  clock: Arc<dyn Clock>,
  /// The epoch of the worktree the session is of (`SessionHost::epoch`): as it opened, or the lease its slot held when a
  /// stamp found another one and the session opened anew (`Actor::reopened`); `Unknown` before its actor read it
  epoch: Mutex<Option<WorktreeEpoch>>,
}

impl SessionLife {
  fn new(clock: Arc<dyn Clock>) -> Self {
    let life = Self {
      subscribers: AtomicUsize::new(0),
      operations: AtomicUsize::new(0),
      last_active: AtomicU64::new(0),
      clock,
      epoch: Mutex::new(None),
    };
    life.touch();
    life
  }

  /// The actor read the epoch of the worktree as the session opened
  pub(crate) fn opened_under(&self, epoch: WorktreeEpoch) {
    *self.epoch.lock().unwrap_or_else(PoisonError::into_inner) = Some(epoch);
  }

  /// The epoch of the worktree the session is of; none before its actor read it
  fn epoch(&self) -> Option<WorktreeEpoch> {
    self.epoch.lock().unwrap_or_else(PoisonError::into_inner).clone()
  }

  /// The epoch of the worktree the session is of, `Unknown` before its actor read it
  pub(crate) fn opened_epoch(&self) -> WorktreeEpoch {
    self.epoch().unwrap_or(WorktreeEpoch::Unknown)
  }

  /// The time on the session clock
  pub(crate) fn now(&self) -> Duration {
    self.clock.now()
  }

  /// The clock of the session, which its timers wait on
  pub(crate) fn clock(&self) -> Arc<dyn Clock> {
    Arc::clone(&self.clock)
  }

  fn touch(&self) {
    let now = u64::try_from(self.clock.now().as_nanos()).unwrap_or(u64::MAX);
    self.last_active.store(now, Ordering::SeqCst);
  }

  fn subscriber_joined(&self) {
    self.subscribers.fetch_add(1, Ordering::SeqCst);
  }

  pub(crate) fn subscriber_left(&self) {
    self.subscribers.fetch_sub(1, Ordering::SeqCst);
    self.touch();
  }

  /// How long nothing kept the session alive; `None` while something does
  fn idle_for(&self) -> Option<Duration> {
    if self.subscribers.load(Ordering::SeqCst) > 0 || self.operations.load(Ordering::SeqCst) > 0 {
      return None;
    }
    let last = Duration::from_nanos(self.last_active.load(Ordering::SeqCst));
    Some(self.clock.now().saturating_sub(last))
  }
}

/// The worktree of a session holds another lease now than the session is of (`Sessions::lease_guard`, `lease_began`)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnotherLease {
  /// Another known lease than the session opened under, or a view of a session that opened anew since
  Held,
  /// The session opened while the epoch of its slot could not be told, and the slot reads a lease now: the session was
  /// of no lease it knew, and opens anew under the one read (`Sessions::lease_guard` asks it to at once)
  ReadAgain,
}

/// Whether the worktree holds another lease now (`now`) than a session that opened under `opened` is of: two known epochs
/// that differ, or a known one where the session opened while the epoch could not be told (`WorktreeEpoch::Unknown`),
/// whose lease it never knew, so it opens anew under the one it can tell now; an epoch that cannot be told now is no
/// other lease (the run, `lease_began`, and a stamp, `Actor::leased_anew`)
#[must_use]
pub fn holds_another_lease(opened: &WorktreeEpoch, now: &WorktreeEpoch) -> bool {
  match (opened.recorded(), now.recorded()) {
    (Some(then), Some(now)) => then != now,
    (None, Some(_)) => true,
    (_, None) => false,
  }
}

/// The lease an operation of a session that opened under `opened` acts under, the worktree holding `now`: the one the
/// session opened under, the lease of its view. A session of a known lease whose slot reads no epoch now acts under
/// its own, and its operations write nothing of a lease meanwhile (`lease_writes`), as the slot may hold another lease by
/// then. `AnotherLease` when the worktree holds another lease than the session is of (`holds_another_lease`: a session
/// that opened while the epoch could not be told is of none, and opens anew once the slot reads one;
/// `Sessions::lease_guard`, `SessionHost::run`)
///
/// # Errors
/// `AnotherLease`, as above
pub fn lease_began(opened: WorktreeEpoch, now: &WorktreeEpoch) -> Result<WorktreeEpoch, AnotherLease> {
  if holds_another_lease(&opened, now) {
    return Err(if opened.recorded().is_none() { AnotherLease::ReadAgain } else { AnotherLease::Held });
  }
  Ok(opened)
}

/// Whether the files of the lease are written while the worktree holds `now`, the operation acting under `began`
/// (`lease_began`): only under the lease it began under, a known one; never under one the files could not tell, on
/// either side
#[must_use]
pub fn lease_writes(began: &WorktreeEpoch, now: &WorktreeEpoch) -> bool {
  began.recorded().is_some() && now == began
}

/// An operation of a session in flight (a request that waits, a run, a check): the session stays while one lives
pub(crate) struct Busy(Arc<SessionLife>);

impl Busy {
  pub(crate) fn new(life: &Arc<SessionLife>) -> Self {
    life.operations.fetch_add(1, Ordering::SeqCst);
    Self(Arc::clone(life))
  }
}

impl Drop for Busy {
  fn drop(&mut self) {
    self.0.operations.fetch_sub(1, Ordering::SeqCst);
    self.0.touch();
  }
}

/// A request of a sync as the actor keeps it until the run that serves it ends
pub(crate) struct Waiter {
  reply: oneshot::Sender<Result<SyncAnswer, ApiError>>,
  /// A window gained focus (`SyncReason::Focus`): its check that finds the inputs unchanged is the time of the view
  /// (`RepositoryView::inputs_checked_at`)
  pub(crate) focus: bool,
  _busy: Busy,
}

impl Waiter {
  /// A request whose caller hears nothing (the session's own sync when it opens): it keeps the session while it runs
  pub(crate) fn unheard(life: &Arc<SessionLife>) -> Self {
    let (reply, _) = oneshot::channel();
    Self {
      reply,
      focus: false,
      _busy: Busy::new(life),
    }
  }

  /// Answers the request; `version` is the view's after the patch of what ended
  pub(crate) fn settle(self, settled: Settled, version: Version) {
    // a caller that stopped waiting has nothing to hear
    let _ = self.reply.send(settled.map(|outcome| SyncAnswer { outcome, version }));
  }
}

struct Entry {
  mailbox: mpsc::UnboundedSender<Message>,
  life: Arc<SessionLife>,
  /// Answers once the actor ended and its last frame is saved
  frames_saved: oneshot::Receiver<()>,
}

impl Entry {
  /// The actor ended without the registry removing the session (a panic): no message reaches it any more, and its
  /// subscribers, which it never counts out, went with it
  fn is_dead(&self) -> bool {
    self.mailbox.is_closed()
  }
}

/// The clock of each session (`Clock`), which it ages on and its facts are asked by: one for every session in the app
/// (`OneClock`), one per worktree in the E2E server, so a test that moves the time of its repository moves no session
/// of another test
pub trait SessionClocks: Send + Sync + 'static {
  fn of(&self, key: &SessionKey) -> Arc<dyn Clock>;
}

/// The one clock of every session
pub struct OneClock(pub Arc<dyn Clock>);

impl SessionClocks for OneClock {
  fn of(&self, _key: &SessionKey) -> Arc<dyn Clock> {
    Arc::clone(&self.0)
  }
}

/// A session open now and what keeps it (`Sessions::open_sessions`): with neither a window nor an operation it is idle,
/// and `sweep` removes it once it was for `IDLE_LIMIT`
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenSession {
  pub key: SessionKey,
  /// The windows subscribed to it
  pub subscribers: usize,
  /// Its operations in flight: a sync, a request that waits for one, a hold of an operation of the registry
  pub operations: usize,
}

/// The sessions of the process, by key
pub struct Sessions {
  runtime: Handle,
  host: Arc<dyn SessionHost>,
  clocks: Arc<dyn SessionClocks>,
  entries: Mutex<HashMap<SessionKey, Entry>>,
  next_subscription: AtomicU32,
  events: Arc<EventSink>,
}

impl Sessions {
  /// The sessions run their actors on `runtime`, their syncs through `host`, and each ages on its clock of `clocks`
  #[must_use]
  pub fn new(runtime: Handle, host: Arc<dyn SessionHost>, clocks: Arc<dyn SessionClocks>) -> Self {
    Self {
      runtime,
      host,
      clocks,
      entries: Mutex::new(HashMap::new()),
      next_subscription: AtomicU32::new(1),
      events: Arc::new(EventSink::default()),
    }
  }
  /// The clock the session of `key` ages on and its facts are asked by: the timers of its operations wait on it too
  #[must_use]
  pub fn clock(&self, key: &SessionKey) -> Arc<dyn Clock> {
    self.clocks.of(key)
  }

  /// The events of every session from now on, for the one consumer (the scheduler of the facts); `None` once taken
  pub fn events(&self) -> Option<mpsc::UnboundedReceiver<SessionEvent>> {
    let (sender, receiver) = mpsc::unbounded_channel();
    self.events.0.set(sender).is_ok().then_some(receiver)
  }

  /// The number of a read of a fact of the open session of `key`, newer than everything the session saw (the
  /// module `facts`); `None` for a session that is not open
  pub async fn begin(&self, key: &SessionKey) -> Option<FactTicket> {
    self.ask(key, Message::Begin).await
  }

  /// Applies the answer of the read of `ticket` to the facts of the session of `key`, and answers the version of the
  /// view after its patch with what the scheduler asks about the robots now; `None` when the session is not open or is
  /// another one than the ticket's (opened again)
  pub async fn apply_facts(&self, key: &SessionKey, ticket: FactTicket, result: FactResult) -> Option<AppliedFacts> {
    self.ask(key, |reply| Message::ApplyFacts { ticket, result, reply }).await.flatten()
  }

  /// The robot an action of the app answered (a start, a restart, a cancel) goes into the robots of the open session of
  /// `key`, newer than every read that started before: it is polled from now on. Answers the version of the view after
  /// its patch; `None` for a session that is not open
  pub async fn write_robot(&self, key: &SessionKey, robot: PatronusRobot) -> Option<Version> {
    self.ask(key, |reply| Message::WriteRobot { robot, reply }).await
  }

  /// A push into the target of the session of `key` ended: the copies it landed (`landed`, by subject key, each at the
  /// tip it pushed) land their subjects until a fetch shows them in the baseline, and a refusal of the server
  /// (`refused`) is what the gate of the route asks about before the next push; a push that landed forgets the refusal
  /// before it. Answers the version of the view after its patch; `None` for a session that is not open
  pub async fn tell_baseline_push(&self, key: &SessionKey, landed: Vec<(String, BaselinePush)>, refused: Option<BaselineRefusal>) -> Option<Version> {
    self.ask(key, |reply| Message::BaselinePushed { landed, refused, reply }).await
  }

  /// The review the user submitted from the app on `commit` goes into the review requests of the open session of `key`:
  /// the actions of the pull request know it until a listing gives it. Answers the version of the view after its patch;
  /// `None` for a session that is not open
  pub async fn write_review(&self, key: &SessionKey, number: u32, verdict: PullRequestReviewEvent, commit: String) -> Option<Version> {
    self.ask(key, |reply| Message::WriteReview { number, verdict, commit, reply }).await
  }

  /// The pull request of `entry` the user linked joins the links of Reviews of the open session of `key` at once
  /// (`ReviewRequestsFact::linked`). Answers the version of the view after its patch; `None` for a session that is not
  /// open
  pub async fn linked(&self, key: &SessionKey, entry: ReviewEntry) -> Option<Version> {
    self.ask(key, |reply| Message::Linked { entry: Box::new(entry), reply }).await
  }

  /// The pull request `number` the user removed leaves the links of Reviews of the open session of `key` at once
  /// (`ReviewRequestsFact::unlinked`). Answers the version of the view after its patch; `None` for a session that is
  /// not open
  pub async fn unlinked(&self, key: &SessionKey, number: u32) -> Option<Version> {
    self.ask(key, |reply| Message::Unlinked { number, reply }).await
  }

  /// A review fetch of the pull request `number` (of a stack its top) of the open session of `key` starts, before it
  /// writes a review ref (`ReviewRequestsFact::fetching`): the prunes keep its refs from now until the window that shows
  /// the pull request closes, also when the demand of the window reaches the session after the fetch. Resolves once the
  /// session has it and every prune it decided before has ended, so none deletes what the fetch writes. Its end is
  /// `review_fetched` (`review_stack_fetched`), else `review_fetch_ended`
  pub async fn review_fetching(&self, key: &SessionKey, number: u32) {
    self.ask(key, |reply| Message::ReviewFetching { number, reply }).await;
  }

  /// The windows of the subscriptions `windows` (those of one window, `app_api::session::windows::Windows`) show the
  /// Landed island of the open session of `key` up to `landed_at` with the focus, on the view of the epoch `epoch`
  /// (`Version.epoch`; a sighting on the view of another epoch is of no report the session shows): the session keeps the
  /// sighting of each, and a successful sync after it hides what was seen (`domain_policy::landed_island`). Sent without
  /// waiting
  pub fn landed_seen(&self, key: &SessionKey, windows: Vec<SubscriptionId>, landed_at: u64, epoch: Option<u32>) {
    if let Some(entry) = self.lock().get(key) {
      let _ = entry.mailbox.send(Message::LandedSeen { windows, landed_at, epoch });
    }
  }

  /// The review fetch of the pull request `number` (of a stack its top) of the open session of `key` ended without a
  /// head: it failed, was stopped, or its operation went (`ReviewRequestsFact::fetch_ended`). The session drops it when
  /// no window shows the pull request, and the refs it wrote go with the next prune. Sent without waiting, so a drop can
  /// send it
  pub fn review_fetch_ended(&self, key: &SessionKey, number: u32) {
    if let Some(entry) = self.lock().get(key) {
      let _ = entry.mailbox.send(Message::ReviewFetchEnded { number });
    }
  }

  /// The review fetch of the pull request `number` brought `head` into the review refs of the open session of `key`
  /// (`ReviewRequestsFact::fetched`), its end: once it is the head the listing names, the readiness of the pull request
  /// is asked while a review window shows it, whatever change of the windows came meanwhile; the refs of a fetch whose
  /// window closed while it ran stay unkept and go with the next prune. Answers the version of the view after its patch;
  /// `None` for a session that is not open
  pub async fn review_fetched(&self, key: &SessionKey, number: u32, head: String) -> Option<Version> {
    self.ask(key, |reply| Message::ReviewFetched { number, head, reply }).await
  }

  /// The fetch of the stack of `top` brought `layers` (the bottom first, each with its head) into the review refs of the
  /// open session of `key` (`ReviewRequestsFact::stack_fetched`): the heads of its pull requests as `review_fetched`
  /// records them, and the stack, which Approve N Pull Requests is decided on while a window shows it. Answers the
  /// version of the view after its patch; `None` for a session that is not open
  pub async fn review_stack_fetched(&self, key: &SessionKey, top: u32, layers: Vec<(u32, String)>) -> Option<Version> {
    self.ask(key, |reply| Message::ReviewStackFetched { top, layers, reply }).await
  }

  /// What the read ahead says of waiting requests of the open session of `key` (`ReviewReadingsFact::answer`): an
  /// answer of a head or a base the listing no longer names is kept but shows nothing. Answers the version of the view
  /// after its patch; `None` for a session that is not open
  pub async fn review_readings(&self, key: &SessionKey, answers: Vec<ReadAheadAnswer>) -> Option<Version> {
    self.ask(key, |reply| Message::ReviewReadings { answers, reply }).await
  }

  /// The write of the app to a pull request (`PullRequestWrite`, as its command answered it) goes into the pull
  /// requests of the open session of `key`, newer than every listing that started before; a write that changes what
  /// the next step reads lists them again. Answers the version of the view after its patch; `None` for a session that
  /// is not open
  pub async fn write_pull_request(&self, key: &SessionKey, write: PullRequestWrite) -> Option<Version> {
    self.ask(key, |reply| Message::WritePullRequest { write, reply }).await
  }

  /// A run of a news of the shown review `number` failed in the open session of `key`: its news is due again at the next
  /// answer of the listing or the robots, a few times per session (`FactStore::retell_shown`). Answers the version of the
  /// view; `None` for a session that is not open
  pub async fn retell_shown(&self, key: &SessionKey, number: u32) -> Option<Version> {
    self.ask(key, |reply| Message::RetellShown { number, reply }).await
  }

  /// The news `event` of an operation of the engine goes to the windows of the open session of `key`, as a news of its
  /// facts does (`NewsEvent::ArmedStarted`). Answers the version of the view; `None` for a session that is not open
  pub async fn tell_news(&self, key: &SessionKey, event: domain_types::session::NewsEvent) -> Option<Version> {
    self.ask(key, |reply| Message::TellNews { event, reply }).await
  }

  /// A window of the open session of `key` asks to read a fact again, of `subject` for a family read by subject;
  /// answers the version of the view after the patch of that read once it is applied, `None` when nothing was asked
  /// (the rules held it back, the session is not open, nothing takes the events). Check Approvals Again (the readiness
  /// of a subject, `Manual`) goes through the session, whose readiness of it is `Stale` at once
  pub async fn refresh(&self, key: &SessionKey, family: FactFamily, reason: FactRefreshReason, subject: Option<String>) -> Option<Version> {
    if !self.is_open(key) || !self.events.is_taken() {
      return None;
    }
    let (reply, version) = oneshot::channel();
    match (family, reason, subject) {
      (FactFamily::Readiness, FactRefreshReason::Manual, Some(subject)) => {
        let sent = self.lock().get(key).is_some_and(|entry| entry.mailbox.send(Message::Recheck { subject, reply }).is_ok());
        if !sent {
          return None;
        }
      }
      (family, reason, subject) => self.events.emit(key, SessionEventKind::Refresh { family, reason, subject, reply }),
    }
    version.await.ok().flatten()
  }

  /// Every open session reads a fact of `family` again for `reason`, by the rules of the family, and nothing waits
  /// for the reads: the host after a change of what all of them read alike (a sign-in or a sign-out of an account)
  pub fn refresh_all(&self, family: FactFamily, reason: FactRefreshReason) {
    self.refresh_where(family, reason, |_| true);
  }

  /// `refresh` of the open session of `key`, and nothing waits for the read: a write whose answer the caller already
  /// has (a link of Reviews) asks the listing behind it
  pub fn refresh_later(&self, key: &SessionKey, family: FactFamily, reason: FactRefreshReason) {
    self.refresh_where(family, reason, |open| open == key);
  }

  /// `refresh_all` of the sessions of `worktree` only: the E2E server, whose accounts are of each test repository
  pub fn refresh_worktree(&self, worktree: &str, family: FactFamily, reason: FactRefreshReason) {
    self.refresh_where(family, reason, |key| key.worktree == worktree);
  }

  fn refresh_where(&self, family: FactFamily, reason: FactRefreshReason, of: impl Fn(&SessionKey) -> bool) {
    let keys: Vec<SessionKey> = self.lock().keys().filter(|key| of(key)).cloned().collect();
    for key in keys {
      // the answer of the read goes to no one
      let (reply, _) = oneshot::channel();
      let subject = None;
      self.events.emit(&key, SessionEventKind::Refresh { family, reason, subject, reply });
    }
  }

  /// The sessions open now with what keeps each: the counts of the E2E server (`/debug/counts`), which tell a session
  /// that outlived the windows and the repository of its test, and whether a window or an operation still holds it
  #[must_use]
  pub fn open_sessions(&self) -> Vec<OpenSession> {
    let mut open: Vec<OpenSession> = self
      .lock()
      .iter()
      .map(|(key, entry)| OpenSession {
        key: key.clone(),
        subscribers: entry.life.subscribers.load(Ordering::SeqCst),
        operations: entry.life.operations.load(Ordering::SeqCst),
      })
      .collect();
    open.sort_by(|a, b| (&a.key.worktree, &a.key.prefix).cmp(&(&b.key.worktree, &b.key.prefix)));
    open
  }

  /// The code-owner groups Patronus names for the user's own branches in the open sessions of `worktree`, of any prefix
  /// (`ReadinessFact::own_group_names`), sorted: what Settings → Landing offers for `branchdeck.autoSafePushGroups`;
  /// none while no session of it is open
  pub async fn review_groups(&self, worktree: &str) -> Vec<String> {
    let worktree = worktree.trim_end_matches('/');
    let keys: Vec<SessionKey> = self.lock().keys().filter(|key| key.worktree.trim_end_matches('/') == worktree).cloned().collect();
    let mut names = BTreeSet::new();
    for key in keys {
      if let Some(own) = self.read(&key, |_, facts| facts.readiness.own_group_names()).await {
        names.extend(own);
      }
    }
    names.into_iter().collect()
  }

  #[must_use]
  pub fn is_open(&self, key: &SessionKey) -> bool {
    self.lock().contains_key(key)
  }

  /// The view of an open session at the version of its last patch; `None` for a session that is not open
  pub async fn get_snapshot(&self, key: &SessionKey) -> Option<RepositoryView> {
    self.ask(key, Message::Snapshot).await
  }

  /// The version of the view of an open session at its last patch, its epoch the session's (a session opened anew has
  /// another); `None` for a session that is not open
  pub async fn view_version(&self, key: &SessionKey) -> Option<Version> {
    self.ask(key, Message::ViewVersion).await
  }

  /// Whether the open session of `key` rests now, for a test that waits until neither a sync nor a read of a fact moves
  /// its view any more (`Quiet`); `None` when no session of `key` is open. One answer is a look: the session rests once
  /// two answers in a row rest and the actor handled nothing between them (`Quiet::handled`)
  pub async fn quiet(&self, key: &SessionKey) -> Option<Quiet> {
    let (facts, facts_rest) = oneshot::channel();
    let actor = self.ask(key, |reply| Message::Quiet { reply, facts }).await?;
    // a scheduler that went answers nothing: no read of it moves the view
    let facts = facts_rest.await.unwrap_or(true);
    Some(Quiet { facts, ..actor })
  }

  /// The guard of the writes of an operation of the session of `key` into the files of the lease of its worktree (the
  /// mark of a sync, the landed state; `LeaseGuard`): they land only while the worktree holds the lease the session
  /// opened under, the lease of its view, asked of the host right before each write (`SessionHost::epoch`), and at any
  /// time for a worktree that is no slot. Of a session that is not open, the lease now. `AnotherLease` when the worktree
  /// holds another known lease now than the session opened under: the operation would act on a worktree of another lease
  /// before the session opens anew for it
  pub async fn lease_guard(&self, key: &SessionKey) -> Result<LeaseGuard, AnotherLease> {
    let began = self.lease_now(key).await?;
    if began == WorktreeEpoch::NotASlot {
      return Ok(LeaseGuard::any());
    }
    let (host, of) = (Arc::clone(&self.host), key.clone());
    Ok(LeaseGuard::while_held(move || lease_writes(&began, &host.epoch(&of))))
  }
  /// The lease the operations of the session of `key` act under (`lease_began`): the one it opened under, the worktree
  /// holding the lease the host reads now
  async fn lease_now(&self, key: &SessionKey) -> Result<WorktreeEpoch, AnotherLease> {
    let opened = self.lock().get(key).and_then(|entry| entry.life.epoch());
    let (host, of) = (Arc::clone(&self.host), key.clone());
    let now = tokio::task::spawn_blocking(in_current_span(move || host.epoch(&of)))
      .await
      .unwrap_or(WorktreeEpoch::Unknown);
    // a session that is not open: the lease now
    let began = lease_began(opened.unwrap_or_else(|| now.clone()), &now);
    if began == Err(AnotherLease::ReadAgain)
      && let Some(entry) = self.lock().get(key)
    {
      // the session knew no lease of its slot, which reads one now: it opens anew under it at once, or once the run in
      // flight ended (`Actor::reopen_for_lease`), not at the next run or stamp, which a worktree never synced runs only
      // once the user syncs; another known lease waits for its stamp
      let _ = entry.mailbox.send(Message::LeaseRead { epoch: now });
    }
    began
  }

  /// The group `message` would put its commit into (`history_rewrite::commit_grouper::group_of` of its subject as git
  /// reads it) with the issue groups and the stack parents the table of the open session of `key`
  /// was grouped with: the preview of a typed message or branch name; `None` for a commit it leaves unassigned and for a
  /// session that is not open
  pub async fn preview_group(&self, key: &SessionKey, message: &str) -> Option<CommitGroup> {
    let subject = subject_of(message);
    self
      .read(key, move |state, _| {
        let header = state.header();
        let lines = |entries: &BTreeMap<String, String>| StoreLines {
          entries: entries.clone(),
          ..StoreLines::default()
        };
        let inputs = GroupingInputs {
          issue_groups: lines(&header.issue_groups),
          stack_parents: lines(&header.stack_parents),
          ..GroupingInputs::default()
        };
        group_of(&subject, &inputs)
      })
      .await
      .flatten()
  }

  /// The table of the last successful sync of an open session, with the memo of the content walks of its views and the
  /// remote branches as the session knows them; `None` for a session that is not open or never synced
  pub async fn table(&self, key: &SessionKey) -> Option<TableFacts> {
    self.ask(key, Message::Table).await.flatten()
  }

  /// Runs `read` over the table state and the facts of an open session on its actor, after the events the session got
  /// before, and answers what it answered: a read, no change, no lock (`operations::land::prepare` decides a start over
  /// them); `None` for a session that is not open
  pub async fn read<T: Send + 'static>(&self, key: &SessionKey, read: impl FnOnce(&TableState, &FactStore) -> T + Send + 'static) -> Option<T> {
    self
      .ask(key, |reply| {
        Message::Read(Box::new(move |state: &TableState, facts: &FactStore| {
          // a caller that stopped waiting has nothing to hear
          let _ = reply.send(read(state, facts));
        }))
      })
      .await
  }

  /// Subscribes a window that holds the view at `have` (the seed the start of the app showed it; `None`: nothing) to the
  /// session of `key`, opening it: what it gets then (`Joined`: nothing more when it holds the view of the last patch,
  /// the catch-up when it holds the seed, else the snapshot), then every patch after it. `None` only when the session's
  /// actor is gone
  pub async fn subscribe_from(&self, key: &SessionKey, subscriber: Box<dyn Subscriber>, have: Option<Version>) -> Option<(SubscriptionId, Joined)> {
    self.close_of_another_epoch(key).await;
    let id = SubscriptionId(self.next_subscription.fetch_add(1, Ordering::SeqCst));
    let (reply, answer) = oneshot::channel();
    self.with_entry(key, |entry| {
      entry.life.subscriber_joined();
      if entry.mailbox.send(Message::Subscribe { id, subscriber, have, reply }).is_err() {
        entry.life.subscriber_left();
      }
    });
    answer.await.ok().map(|joined| (id, joined))
  }

  /// Opens the session of `key`, the key the window's subscription resolves now (the prefix the git config names now),
  /// seeded from `frame` rather than from the host's frame: the start of the app, which read the frame of its last
  /// project before its window (`warm_start` of the app), and the E2E server's `/warm-start`. Answers the seed, the view
  /// of the frame at the first version of the session's epoch, which the window shows before it subscribes and then
  /// names as what it holds (`subscribe_from`); `None` when the frame seeds nothing of `key` (another prefix, the one of
  /// a save before the prefix changed; another schema), the session was open already without a seed, or its actor is
  /// gone. The session syncs as it opens when the host says its worktree was synced before, with no window yet, seeded
  /// or not
  pub async fn open_seeded(&self, key: &SessionKey, frame: CachedSession) -> Option<RepositoryView> {
    let (reply, answer) = oneshot::channel();
    self.with_entry_from(key, Some(frame), |entry| {
      let _ = entry.mailbox.send(Message::Seed(reply));
    });
    answer.await.ok().flatten()
  }

  /// Closes the open session of `key` when it opened under another epoch of its worktree than the epoch now
  /// (`SessionHost::epoch`): it is of an earlier lease of a slot of a lease pool, kept idle while the slot went back and
  /// was leased again, so a window that comes back opens a new one, as for a worktree it never showed. Only two known
  /// epochs that differ close it: an epoch the files could not tell, then or now, keeps the session
  async fn close_of_another_epoch(&self, key: &SessionKey) {
    let Some(opened) = self.lock().get(key).and_then(|entry| entry.life.epoch()) else {
      return;
    };
    let (host, of) = (Arc::clone(&self.host), key.clone());
    let Ok(now) = tokio::task::spawn_blocking(in_current_span(move || host.epoch(&of))).await else {
      return;
    };
    if !matches!((opened.recorded(), now.recorded()), (Some(then), Some(now)) if then != now) {
      return;
    }
    let mut entries = self.lock();
    if entries.get(key).is_some_and(|entry| entry.life.epoch().as_ref() == Some(&opened))
      && let Some(entry) = entries.remove(key)
    {
      tracing::info!(worktree = %key.worktree, prefix = %key.prefix, "The worktree of the session holds another lease: the session opens again");
      let _ = entry.mailbox.send(Message::Close);
      self.events.emit(key, SessionEventKind::Closed);
    }
  }

  /// `subscribe_from` of a window that holds nothing: the snapshot at the subscription, then every patch after it
  pub async fn subscribe(&self, key: &SessionKey, subscriber: Box<dyn Subscriber>) -> Option<(SubscriptionId, RepositoryView)> {
    let (id, joined) = self.subscribe_from(key, subscriber, None).await?;
    match joined {
      Joined::Snapshot(view) => Some((id, *view)),
      Joined::Holds | Joined::CatchUp(_) => unreachable!("a window that holds nothing gets the snapshot"),
    }
  }

  /// Ends a subscription, of whichever session holds it; the last one makes its session idle
  pub fn unsubscribe(&self, id: SubscriptionId) {
    for entry in self.lock().values() {
      let _ = entry.mailbox.send(Message::Unsubscribe(id));
    }
  }

  /// A window of the session gained or lost focus: a gained one syncs when the inputs changed and the host syncs on
  /// focus (the ticket of that check); nothing for a session that is not open. The facts read the focus of each window
  /// from its demand (`set_demand`)
  pub fn set_window_focus(&self, key: &SessionKey, focused: bool) -> Option<SyncTicket> {
    if !self.is_open(key) {
      return None;
    }
    self.events.emit(key, SessionEventKind::Focus(focused));
    (focused && self.host.syncs_on_focus(key)).then(|| self.sync(key, SyncReason::Focus))
  }

  /// What the window of the subscription `id` shows and needs, of whichever session holds it, in place of what it said
  /// before; the window's demand goes with its subscription. The session asks for the facts of the demands of all its
  /// windows
  pub fn set_demand(&self, id: SubscriptionId, demand: &Demand) {
    for entry in self.lock().values() {
      let _ = entry.mailbox.send(Message::Demand { id, demand: demand.clone() });
    }
  }

  /// The demand of all the windows of an open session
  #[cfg(test)]
  pub(crate) async fn demand(&self, key: &SessionKey) -> Option<Demand> {
    self.ask(key, Message::DemandOf).await
  }

  /// What the scheduler asks the readiness of now, of an open session
  #[cfg(test)]
  pub(crate) async fn readiness_digest(&self, key: &SessionKey) -> ReadinessDigest {
    self.ask(key, Message::ReadinessDigestOf).await.unwrap_or_default()
  }

  /// Asks the session of `key` for a sync, opening it; the ticket resolves when the run that serves the request ends
  pub fn sync(&self, key: &SessionKey, reason: SyncReason) -> SyncTicket {
    let (reply, answer) = oneshot::channel();
    self.with_entry(key, |entry| {
      let waiter = Waiter {
        reply,
        focus: reason == SyncReason::Focus,
        _busy: Busy::new(&entry.life),
      };
      // a send fails only when the actor is gone: the dropped waiter closes the ticket
      let _ = entry.mailbox.send(Message::Sync { reason, waiter });
    });
    SyncTicket(answer)
  }

  /// The sync of the writes of the open session of `key` that has not ended (`SyncReason::AfterRewrite`: an Update
  /// Project, a rewrite, a fetch asked it), running, checked or waiting as a follow-up: its ticket resolves when the run
  /// that serves the last of them ends. `None` when every write is synced or the session is not open: nothing to wait
  /// for. It asks no run; the operation that waits decides on the table that run commits
  pub async fn after_writes(&self, key: &SessionKey) -> Option<SyncTicket> {
    let (reply, answer) = oneshot::channel();
    let (pending, is_pending) = oneshot::channel();
    let sent = self.lock().get(key).is_some_and(|entry| {
      let waiter = Waiter {
        reply,
        focus: false,
        _busy: Busy::new(&entry.life),
      };
      entry.mailbox.send(Message::AfterWrites { waiter, pending }).is_ok()
    });
    (sent && is_pending.await.unwrap_or(false)).then_some(SyncTicket(answer))
  }

  /// Changes the table of an open session outside a sync (the result of an operation): the windows get the patch at
  /// once, after the events the session got before. Nothing for a session that is not open
  pub fn apply(&self, key: &SessionKey, change: impl FnOnce(&mut TableState) + Send + 'static) -> Applied {
    let (reply, version) = oneshot::channel();
    let sent = self
      .lock()
      .get(key)
      .is_some_and(|entry| entry.mailbox.send(Message::Apply { change: Box::new(change), reply }).is_ok());
    Applied(sent.then_some(version))
  }

  /// Runs `change` on the table state of the session of `key` on its actor, opening the session when it is not open (as
  /// a sync does); the windows get the patch of what it changed at once, after the events the session got before.
  /// Answers what `change` answered; `None` when the actor went away before it ran. What runs on the actor is atomic
  /// with every other change of the session: `operations::registry` admits an operation over the ones the state holds
  /// and adds it in one change
  pub async fn apply_with<T: Send + 'static>(&self, key: &SessionKey, change: impl FnOnce(&mut TableState) -> T + Send + 'static) -> Option<T> {
    let (answer, answered) = oneshot::channel();
    self.with_entry(key, |entry| {
      let (reply, _version) = oneshot::channel();
      let change = Box::new(move |state: &mut TableState| {
        // a caller that stopped waiting has nothing to hear; the change stands
        let _ = answer.send(change(state));
      });
      // a send fails only when the actor is gone: the dropped change closes the answer
      let _ = entry.mailbox.send(Message::Apply { change, reply });
    });
    answered.await.ok()
  }

  /// Keeps the session of `key` while the hold lives, opening it when it is not open: an operation of it runs or waits,
  /// so `sweep` doesn't remove it
  pub fn hold(&self, key: &SessionKey) -> SessionHold {
    let mut hold = None;
    self.with_entry(key, |entry| hold = Some(SessionHold { _busy: Busy::new(&entry.life) }));
    hold.unwrap_or_else(|| unreachable!("with_entry runs its action"))
  }

  /// A push of `subjects` (`RemoteSubject::of` each branch of its parameters, in their order) starts in the session of
  /// `key`: from now on a sync shows no remote status of them, until its end (`tell_push`). Nothing for a session that is
  /// not open
  pub fn begin_push(&self, key: &SessionKey, subjects: Vec<RemoteSubject>) -> Applied {
    self.apply(key, move |state| state.begin_push(&subjects))
  }

  /// The push of `subjects` that `begin_push` began ended: `statuses`, the remote statuses it left in their order
  /// (pushed, or fetched when the remote moved), go into the table (`TableState::end_push`), newer than any sync that
  /// started before, and their remote-tracking refs into the inputs the session knows, so a focus after it syncs nothing;
  /// `None` for a push that failed, which leaves the status a sync computed meanwhile. `pushed`: it pushed (the remote
  /// did not move), and the pull requests of its subjects are listed again. The applied change answers the version of
  /// the view after its patch; nothing for a session that is not open
  pub fn tell_push(&self, key: &SessionKey, subjects: Vec<RemoteSubject>, statuses: Option<Vec<RemoteStatusUpdate>>, pushed: bool) -> Applied {
    self.send_end(key, |reply| Message::PushEnded {
      subjects,
      statuses,
      pushed,
      reply,
    })
  }

  /// The fetch of the remote branches of `asks` in the session of `key` (`moved_remote`), `fetch` being the host's
  /// fetch of them (`moved_remote::fetch_asked`), run as a push of them runs (`begin_push`, `tell_push`): from now on a sync shows no
  /// remote status of them, and at the end the statuses it fetched go into the table, their remote-tracking refs into the
  /// inputs the session knows, the commits of others it brought into the news; no listing of the pull requests follows.
  /// A future dropped ends it with nothing fetched. Answers the version of the view after its patch (`None`: the session
  /// is not open)
  pub async fn fetch_moved_remotes(&self, key: &SessionKey, asks: &[MovedRemoteAsk], fetch: impl Future<Output = Vec<FetchedRemote>>) -> Option<Version> {
    let subjects: Vec<RemoteSubject> = asks.iter().map(|ask| RemoteSubject::Branch(ask.branch.clone())).collect();
    let begun = subjects.clone();
    drop(self.apply(key, move |state| state.begin_push(&begun)));
    let mut running = RunningFetch {
      sessions: self,
      key,
      subjects: Some(subjects),
    };
    let fetched = fetch.await;
    running.end(Some(fetched)).version().await
  }

  /// Sends the end of an operation that runs in the session of `key` (`message` of its reply), whose patch's version the
  /// answer resolves to; none when the session is not open
  fn send_end(&self, key: &SessionKey, message: impl FnOnce(oneshot::Sender<Version>) -> Message) -> Applied {
    let (reply, version) = oneshot::channel();
    let sent = self.lock().get(key).is_some_and(|entry| entry.mailbox.send(message(reply)).is_ok());
    Applied(sent.then_some(version))
  }

  /// Removes the sessions idle for `IDLE_LIMIT` (no subscriber, no operation) and those whose actor is gone, and answers
  /// their keys; the host calls it on a timer, the E2E server after it moved its clock
  pub fn sweep(&self) -> Vec<SessionKey> {
    let mut entries = self.lock();
    let idle: Vec<SessionKey> = entries
      .iter()
      .filter(|(_, entry)| entry.is_dead() || entry.life.idle_for().is_some_and(|idle| idle >= IDLE_LIMIT))
      .map(|(key, _)| key.clone())
      .collect();
    // the actor saves what changed of its frame and ends with its mailbox
    for key in &idle {
      if let Some(entry) = entries.remove(key) {
        let _ = entry.mailbox.send(Message::Close);
      }
      self.events.emit(key, SessionEventKind::Closed);
    }
    idle
  }

  /// Closes every session of `worktree` (all prefixes) now, whatever keeps it: its subscribers are dropped at once (their
  /// streams end); a sync in flight ends unseen by any window, the requests it serves get its outcome and the ones queued
  /// after it an internal error. The host calls it when the repository goes away (the E2E server's deletion of a test
  /// repository); answers how many it closed
  pub fn close_worktree(&self, worktree: &str) -> usize {
    self.close(worktree).len()
  }

  /// `close_worktree`, then waits until each session it closed ended and saved its last frame (`warm_start`), as the
  /// next start of the app reads it: the E2E server's quit of the app
  pub async fn close_worktree_saved(&self, worktree: &str) {
    self.close_worktree_ended(worktree).await;
  }

  /// `close_worktree` now, answering what resolves once each session it closed ended: the actor ends only when the runs
  /// in flight let go of its mailbox, so every git of its syncs ended too, and its last frame is saved. The E2E server's
  /// deletion of a test repository removes the files only then
  pub fn close_worktree_ended(&self, worktree: &str) -> impl Future<Output = ()> + Send + 'static {
    let saved = self.close(worktree);
    async move {
      for saved in saved {
        let _ = saved.await;
      }
    }
  }

  /// Closes the sessions of `worktree`; what answers once each ended and saved its last frame
  fn close(&self, worktree: &str) -> Vec<oneshot::Receiver<()>> {
    let mut entries = self.lock();
    let closed: Vec<SessionKey> = entries.keys().filter(|key| key.worktree == worktree).cloned().collect();
    let mut saved = Vec::new();
    for key in &closed {
      if let Some(entry) = entries.remove(key) {
        let _ = entry.mailbox.send(Message::Close);
        self.events.emit(key, SessionEventKind::Closed);
        saved.push(entry.frames_saved);
      }
    }
    saved
  }

  /// Sweeps the sessions every `every` (wall time; what is idle is decided on the session clock) while the registry
  /// lives: the app's timer. The E2E server sweeps after it moved its clock instead. The timer logs in the span
  /// `session_sweep`, a root like the span of an actor: it outlives whatever started it and serves no one operation
  pub fn sweep_every(self: &Arc<Self>, every: Duration) {
    let sessions = Arc::downgrade(self);
    let span = tracing::info_span!(parent: None, "session_sweep");
    let _entered = span.enter();
    self.runtime.spawn(
      async move {
        let mut ticks = tokio::time::interval(every);
        ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
          ticks.tick().await;
          let Some(sessions) = sessions.upgrade() else {
            break;
          };
          let removed = sessions.sweep();
          if !removed.is_empty() {
            tracing::debug!(?removed, "Removed the idle sessions");
          }
        }
      }
      .in_current_span(),
    );
  }

  /// Sends the open session of `key` the message `message` makes with a reply, and answers the reply; `None` when the
  /// session is not open or its actor went away first
  async fn ask<T>(&self, key: &SessionKey, message: impl FnOnce(oneshot::Sender<T>) -> Message) -> Option<T> {
    let (reply, answer) = oneshot::channel();
    let sent = self.lock().get(key).is_some_and(|entry| entry.mailbox.send(message(reply)).is_ok());
    if !sent {
      return None;
    }
    answer.await.ok()
  }

  fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<SessionKey, Entry>> {
    self.entries.lock().unwrap_or_else(PoisonError::into_inner)
  }

  /// Runs `action` on the entry of `key` under the registry's lock, creating the session first, so `sweep` never removes
  /// one between the lookup and the message. A session whose actor is gone (it panicked) opens again, in a new epoch:
  /// its subscribers went with the actor, and a window subscribes to the new one once the answer of a request (a sync, a
  /// push) names another epoch than its view's and `get_snapshot` has none of the view's epoch either
  /// (`whenServedViewAt` in `src/model/store.ts`)
  fn with_entry(&self, key: &SessionKey, action: impl FnOnce(&Entry)) {
    self.with_entry_from(key, None, action);
  }

  /// `with_entry`, a session it creates seeded from `frame` (`open_seeded`) rather than from the host's
  fn with_entry_from(&self, key: &SessionKey, frame: Option<CachedSession>, action: impl FnOnce(&Entry)) {
    let mut entries = self.lock();
    if entries.get(key).is_some_and(Entry::is_dead) {
      tracing::warn!(worktree = %key.worktree, prefix = %key.prefix, "The actor of the session is gone: the session opens again");
      entries.remove(key);
      self.events.emit(key, SessionEventKind::Closed);
    }
    let entry = entries.entry(key.clone()).or_insert_with(|| {
      // in the span of what opens it (the subscription of a window, a command, a task), which a log tells by it
      tracing::debug!(worktree = %key.worktree, prefix = %key.prefix, "The session opens");
      let life = Arc::new(SessionLife::new(self.clocks.of(key)));
      let (mailbox, frames_saved) = spawn_actor(&self.runtime, key.clone(), Arc::clone(&self.host), Arc::clone(&life), Arc::clone(&self.events), frame);
      Entry { mailbox, life, frames_saved }
    });
    action(entry);
  }
}

/// What keeps a session while an operation of it runs or waits (`Sessions::hold`)
pub struct SessionHold {
  _busy: Busy,
}

/// The change of `Sessions::apply` on its way to the session's actor
#[derive(Debug)]
#[must_use = "dropped, the change still applies; `version` waits for its patch"]
pub struct Applied(Option<oneshot::Receiver<Version>>);

impl Applied {
  /// No change: nothing went to a session
  pub const fn none() -> Self {
    Self(None)
  }

  /// The change went to the actor of an open session, which runs it
  #[must_use]
  pub const fn is_sent(&self) -> bool {
    self.0.is_some()
  }

  /// The version of the view after the patch of the change; `None` when the session was not open or closed first
  pub async fn version(self) -> Option<Version> {
    match self.0 {
      Some(version) => version.await.ok(),
      None => None,
    }
  }
}

/// A fetch of moved remote branches the session knows runs (`Sessions::fetch_moved_remotes`): its end goes to the
/// session once, also when its future is dropped (nothing fetched then)
struct RunningFetch<'a> {
  sessions: &'a Sessions,
  key: &'a SessionKey,
  /// `None` once the end was sent
  subjects: Option<Vec<RemoteSubject>>,
}

impl RunningFetch<'_> {
  fn end(&mut self, fetched: Option<Vec<FetchedRemote>>) -> Applied {
    let Some(subjects) = self.subjects.take() else {
      return Applied(None);
    };
    self.sessions.send_end(self.key, |reply| Message::RemotesFetched { subjects, fetched, reply })
  }
}

impl Drop for RunningFetch<'_> {
  fn drop(&mut self) {
    drop(self.end(None));
  }
}

#[cfg(test)]
#[path = "session_test.rs"]
mod session_test;
