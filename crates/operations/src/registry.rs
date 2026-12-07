//! The in-process registry of the operations of the remote (docs/design/rust-domain-authority.md, "Конкурентность"):
//! the one writer of the `operations` part of each session. Its data is the session's (`TableState::operations`, which
//! the view sends every window); the registry changes it only on the actor of the session (`Sessions::apply_with`), so
//! the admission of an operation over the ones that run or wait (`domain_policy::admission::admit`) and its entry into
//! the session are one change, as are its end and the admission again of the ones that waited behind it.
//!
//! An admitted operation runs (`Admitted::Run`, a `RunningGuard` that changes its step and moves and ends it with its
//! answer), or waits in the queue first: it is in the session with the step `Queued` until the operations before it that
//! hold what it needs end, then it runs, in the order the waiting ones came. A request of the same intent joins it
//! (`Admitted::Joined`), which its record counts (`RunningOperation::joined`), and gets its answer. A guard that is
//! dropped without an answer (its future dropped, a panic) ends the operation all the same, with an internal error for
//! the requests that joined it, so nothing waits forever.
//! Besides the session the registry keeps only the channels of the operations it admitted: the answer of each for the
//! requests that join it, and the wake-up of each one that waits.
//!
//! Between processes the operations registry of the repository admits first (`registry_file`, `RegistryFiles`): on the
//! blocking pool, before the actor sees the operation, its record goes into the file of its repository unless an
//! operation of another process holds what it needs, which makes it `busy`; once the actor ended it, its record leaves
//! the file, with its entry in the journal of the repository (`journal`: what it did and what it cost, its tally from
//! the admission on). The file is never read or written on the actor, and its lock is never held across an `await`. A window
//! that subscribes through the registry (`subscribe`) watches the file while it shows the session
//! (`registry_watch`): the operations of other processes are in its view, and a stamp of `bd` syncs it.
//!
//! A start whose answer was lost (`registry_file::RecordStatus::Unknown`) is settled by a read of Patronus
//! (`reconcile`) over the services the files name (`RegistryFiles::settled_with`): at an admission it holds back, and
//! after each list of the robots of a session the registry applies as the port of the facts (`FactsPort`).

use crate::events::EventSink;
use crate::journal::stats_of;
use crate::reconcile::{ReconcileSources, Reconciled, SettleWith, StartedRobot, admit_settled, reconcile_all};
use crate::registry_file::{Entry, ProcessRegistry, RecordHandle, RecordStatus};
use crate::registry_watch::{SessionWatch, Watches};
use domain_policy::admission::admit;
use domain_types::error::{ApiError, HolderTool};
use domain_types::operation::{Admission, Intent, JournalTransition, OperationEvent, OperationId, OperationStep, Origin, Outcome, Resource, RunningMove, RunningOperation};
use domain_types::session::{Version, ViewPatch};
use remote_facts::fact_sources::Read;
use remote_facts::scheduler::FactsPort;
use remote_facts::service_sources::ServiceHost;
use repository_model::facts::{AppliedFacts, FactResult, FactTicket, RobotsRead};
use repository_model::session::{Applied, SessionHold, SessionKey, Sessions, Subscriber, SubscriberGone, SubscriptionId};
use repository_model::table::{OperationPatch, TableState};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use sync_core::transfer_progress::TransferProgress;
use sync_utils::operation_tally::OperationTally;
use sync_utils::span::in_current_span;
use sync_utils::timestamp::unix_now;
use tokio::sync::{Notify, oneshot, watch};
use tracing::{Instrument, debug};

/// How an operation ended, which the requests that joined it get too
pub type Answer = Result<Outcome, ApiError>;

/// What an operation waits behind without holding it (`RunningGuard::wait_behind`): the operations of this process
/// admitted before it that hold one of `holding`, and while `update` an Update Project of this process admitted before
/// it, also during its fetch, which holds nothing of HEAD yet (`operations::update`): a start waits for it, as the sync
/// it asks rebuilds the branches the start pushes, while a rewrite runs during the fetch
#[derive(Clone, Debug, Default)]
pub struct Ahead {
  pub holding: Vec<Resource>,
  pub update: bool,
}

impl Ahead {
  /// Behind the holders of HEAD: the rewrites of the process and an Update Project from its check on
  #[must_use]
  pub fn head() -> Self {
    Self {
      holding: vec![Resource::Head],
      update: false,
    }
  }

  /// Behind the holders of HEAD and an Update Project through its fetch too
  #[must_use]
  pub fn head_and_update() -> Self {
    Self { update: true, ..Self::head() }
  }

  fn is_ahead(&self, operation: &RunningOperation) -> bool {
    operation.resources.iter().any(|held| self.holding.contains(held)) || (self.update && matches!(operation.intent, Intent::UpdateProject { .. }))
  }
}

/// What an operation asks the registry for
#[derive(Clone, Debug)]
pub struct OperationRequest {
  pub intent: Intent,
  /// What it holds while it runs or waits
  pub resources: Vec<Resource>,
  /// The step it starts at once it runs
  pub step: OperationStep,
  /// The moves of rows it makes from its admission on (a start: from the click on, its wait included)
  pub moves: Vec<RunningMove>,
}

/// What the registry answers a request
pub enum Admitted {
  /// It runs: the guard ends it with its answer. Boxed: on Windows the guard is over 200 bytes, `large_enum_variant`
  Run(Box<RunningGuard>),
  /// The same intent runs: its answer is this request's too
  Joined(Joined),
}

/// The operations of the process by session; a clone is the same registry
#[derive(Clone)]
pub struct Registry {
  sessions: Arc<Sessions>,
  files: RegistryFiles,
  channels: Arc<Mutex<HashMap<OperationId, Channel>>>,
  /// The watches of the registries of the repositories whose sessions a window shows
  watches: Watches,
  /// The reconciles after a list that run, one per registry file (`reconcile_after_robots`)
  reconciling: Arc<Mutex<Reconciling>>,
  /// The approvals whose Safe Push this process started (`armed::start_due`): each starts once
  fired: crate::armed::Fired,
  /// The sessions a marked pull request keeps watched without a window (`armed::keep_watched`)
  keeping: crate::armed::Keeping,
}

/// By the directory of a registry file, the reconcile after a list that runs for it, with the lists that came meanwhile
/// and run in it once it ended: the newest of each session
type Reconciling = HashMap<PathBuf, HashMap<SessionKey, Vec<domain_types::patronus::PatronusRobot>>>;

/// The reconcile of a registry file that runs; dropped before its lists ran (its task stopped), it lets the next list
/// start one again
struct ReconcileRun<'a> {
  reconciling: &'a Mutex<Reconciling>,
  dir: Option<PathBuf>,
}

impl ReconcileRun<'_> {
  /// The next list that came while it ran, or none: the run ends, and the next list starts one
  fn next(&mut self) -> Option<(SessionKey, Vec<domain_types::patronus::PatronusRobot>)> {
    let dir = self.dir.as_ref()?;
    let mut reconciling = self.reconciling.lock().unwrap_or_else(PoisonError::into_inner);
    let lists = reconciling.get_mut(dir)?;
    let next = lists.keys().next().cloned().and_then(|key| lists.remove_entry(&key));
    if next.is_none() {
      reconciling.remove(dir);
      self.dir = None;
    }
    next
  }
}

impl Drop for ReconcileRun<'_> {
  fn drop(&mut self) {
    if let Some(dir) = self.dir.take() {
      self.reconciling.lock().unwrap_or_else(PoisonError::into_inner).remove(&dir);
    }
  }
}

/// Where the operations of the sessions of a registry are recorded for the other processes of their repositories
/// (`registry_file::ProcessRegistry` of the `$GIT_COMMON_DIR` of each), and as which program
#[derive(Clone)]
pub struct RegistryFiles {
  tool: HolderTool,
  /// The `$GIT_COMMON_DIR` of the worktree of a session, called on the blocking pool; none: nothing is recorded
  common_dir: Option<Arc<CommonDir>>,
  /// The services a start whose answer was lost is settled with (`reconcile`); none: never, it stays until forgotten
  settle: Option<Arc<dyn ServiceHost>>,
  /// Unix seconds now for the session of a key, which a reconcile compares the time of a start with: the system's but in
  /// a test
  now: Arc<dyn Fn(&SessionKey) -> u32 + Send + Sync>,
  /// Called when the watch of a repository saw its journal change (`registry_watch`): an operation of this process or
  /// of another ended, and Activity reads the journals again
  journaled: Option<JournalListener>,
  /// Whether a write of a registry reaches the drive before its rename (`ProcessRegistry::unflushed`): but in a test
  flush: bool,
}

/// What hears that the journal of a watched repository changed, with the keys of the sessions that watch it (the e2e
/// server tells the pages of their test repositories)
pub type JournalListener = Arc<dyn Fn(&[SessionKey]) + Send + Sync>;

/// The `$GIT_COMMON_DIR` of the worktree of a session; `None` outside a repository
type CommonDir = dyn Fn(&SessionKey) -> Option<PathBuf> + Send + Sync;

impl RegistryFiles {
  /// The operations of `tool` recorded in the registry of the `$GIT_COMMON_DIR` that `common_dir` resolves for a session
  /// (the app's: the directories it keeps by worktree, no git process after the first)
  pub fn new(tool: HolderTool, common_dir: impl Fn(&SessionKey) -> Option<PathBuf> + Send + Sync + 'static) -> Self {
    Self {
      tool,
      common_dir: Some(Arc::new(common_dir)),
      settle: None,
      now: Arc::new(|_key| unix_now()),
      journaled: None,
      flush: true,
    }
  }

  /// The same files, written without a flush of the drive (`ProcessRegistry::unflushed`): a test, the E2E server
  #[must_use]
  pub const fn unflushed(mut self) -> Self {
    self.flush = false;
    self
  }

  /// The same files, whose journal changes `listener` hears while a window watches its repository, with the keys of the
  /// sessions that watch it (the app tells its windows `activity-changed`)
  #[must_use]
  pub fn on_journal(mut self, listener: impl Fn(&[SessionKey]) + Send + Sync + 'static) -> Self {
    self.journaled = Some(Arc::new(listener));
    self
  }

  /// The same files, whose starts whose answer was lost are settled by reads over `host` (the app's services)
  #[must_use]
  pub fn settled_with(mut self, host: Arc<dyn ServiceHost>) -> Self {
    self.settle = Some(host);
    self
  }

  /// The same files, a reconcile at `now` of the session of a key (Unix seconds): a test that must not wait for a start
  /// to settle, the E2E server on the clock of the sessions of each test
  #[must_use]
  pub fn at(mut self, now: impl Fn(&SessionKey) -> u32 + Send + Sync + 'static) -> Self {
    self.now = Arc::new(now);
    self
  }

  /// Nothing recorded: no other process sees the operations (the tests of the registry, over sessions without a
  /// repository)
  #[must_use]
  pub fn none() -> Self {
    Self {
      tool: HolderTool::App,
      common_dir: None,
      settle: None,
      now: Arc::new(|_key| unix_now()),
      journaled: None,
      flush: true,
    }
  }

  /// The record of the operation `id` of the session of `key` that asks `request`, in the registry of its repository,
  /// a start whose answer was lost in its way settled first (`reconcile::admit_settled`); none when nothing is
  /// recorded. A start that did start goes into the sessions (`write_started`) before the admission is refused
  async fn enter(&self, sessions: &Sessions, key: &SessionKey, id: &OperationId, request: &OperationRequest) -> Result<Option<Entry>, ApiError> {
    let Some(registry) = self.registry_of(key).await else {
      return Ok(None);
    };
    let settle = self.settle.as_deref().map(|host| SettleWith::Host(host, (self.now)(key)));
    let admitted = admit_settled(&registry, id, self.tool, key, request, settle).await;
    if let Some(started) = admitted.started {
      write_started(sessions, key, started).await;
    }
    admitted.entry.map(Some)
  }

  /// The registry of the repository of the session of `key`, resolved on the blocking pool; none when nothing is
  /// recorded or outside a repository
  async fn registry_of(&self, key: &SessionKey) -> Option<ProcessRegistry> {
    let common_dir = self.common_dir.clone()?;
    let key = key.clone();
    let dir = tokio::task::spawn_blocking(in_current_span(move || common_dir(&key))).await.ok().flatten()?;
    let registry = ProcessRegistry::of(&dir);
    Some(if self.flush { registry } else { registry.unflushed() })
  }
}

/// A subscription that watches the registry of the repository of its session while it lives (`Registry::subscribe`)
struct Watching {
  subscriber: Box<dyn Subscriber>,
  _watch: SessionWatch,
}

impl Subscriber for Watching {
  fn send(&self, patch: &ViewPatch) -> Result<(), SubscriberGone> {
    self.subscriber.send(patch)
  }
}

/// What the registry keeps of an operation it admitted, from its admission until its end
struct Channel {
  key: SessionKey,
  /// Its answer once it ended, for the requests that joined it
  answer: watch::Sender<Option<Answer>>,
  /// While it waits: its wake-up and the step it starts at
  waiting: Option<(oneshot::Sender<()>, OperationStep)>,
  /// Its caller: it hears each step the queue gives it (`Queued` behind another, then the step it starts at)
  events: Arc<dyn EventSink>,
  /// Set by `Registry::cancel`: the operation stops waiting for the lock and makes no effect after it
  canceled: Arc<AtomicBool>,
  /// Woken by `Registry::cancel`: an async wait of the operation ends with it (`RunningGuard::stopped`)
  stop: Arc<Notify>,
}

/// The channels of a registry; the lock is held only for a lookup or an entry, never across a wait
type Channels = Arc<Mutex<HashMap<OperationId, Channel>>>;

fn lock(channels: &Mutex<HashMap<OperationId, Channel>>) -> MutexGuard<'_, HashMap<OperationId, Channel>> {
  channels.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What the admission on the actor of the session decided
enum Decision {
  Run,
  Queued,
  Join {
    op: OperationId,
    answer: watch::Receiver<Option<Answer>>,
  },
  /// The operation it would join is gone with its session
  Closed,
}

impl Registry {
  /// What the watches of the registries hold now (`registry_watch::WatchCounts`): the counts of the E2E server
  #[must_use]
  pub fn watch_counts(&self) -> crate::registry_watch::WatchCounts {
    self.watches.counts()
  }

  /// The registry of the operations of `sessions`, recorded for the other processes in `files`
  #[must_use]
  pub fn new(sessions: Arc<Sessions>, files: RegistryFiles) -> Self {
    Self::watched_as(sessions, files, sync_utils::dir_watch::WatchConfig::default())
  }

  /// `new`, whose watches learn of a change as `config` says: a test of the events alone, of the looks alone, or with
  /// looks at the pace of the test (the app of `cross_process_test` of bd-cli)
  pub fn watched_as(sessions: Arc<Sessions>, files: RegistryFiles, config: sync_utils::dir_watch::WatchConfig) -> Self {
    Self {
      sessions,
      watches: Watches::new(files.journaled.clone(), config),
      files,
      channels: Arc::new(Mutex::new(HashMap::new())),
      reconciling: Arc::new(Mutex::new(HashMap::new())),
      fired: crate::armed::Fired::default(),
      keeping: crate::armed::Keeping::default(),
    }
  }

  /// The journal of the repository of the session of `key` (`$GIT_COMMON_DIR/branch-deck/journal.jsonl`), which
  /// Activity reads; none when nothing is recorded or outside a repository
  pub async fn journal_of(&self, key: &SessionKey) -> Option<PathBuf> {
    let registry = self.files.registry_of(key).await?;
    Some(crate::journal::journal_path_in(registry.dir()))
  }

  /// Subscribes a window that holds the view at `have` to the session of `key` (`Sessions::subscribe_from`, opening it),
  /// and watches the operations registry of its repository while the subscription lives (`registry_watch`): the view
  /// shows the operations of the other processes of the repository from the first read of the registry on, a patch after
  /// what the window got, and a stamp of `bd` syncs the session. `None` only when the session's actor is gone
  pub async fn subscribe(&self, key: &SessionKey, subscriber: Box<dyn Subscriber>, have: Option<Version>) -> Option<(SubscriptionId, repository_model::state::Joined)> {
    let Some(registry) = self.files.registry_of(key).await else {
      return self.sessions.subscribe_from(key, subscriber, have).await;
    };
    let watch = self.watches.watch(&self.sessions, &registry, key);
    let subscribed = self.sessions.subscribe_from(key, Box::new(Watching { subscriber, _watch: watch }), have).await;
    // the session is open now: the first read shows in it, also when the watch read the file before as it is now
    self.watches.read(&registry);
    subscribed
  }

  /// Looks at the operations registry, the stamp and the journal of the repository of the session of `key` at once, when
  /// a window watches it, and reads the registry whatever its stat (`Wake::read`): a window of it gained the focus, and
  /// shows the registry as it is now, whether the processes of its records still run (until 2026-11-15 a focus read the
  /// registry alone, and a journal whose event was lost told Activity nothing)
  pub async fn reread(&self, key: &SessionKey) {
    if let Some(registry) = self.files.registry_of(key).await {
      self.watches.read(&registry);
    }
  }

  /// Looks at the registry, the stamp and the journal of the repository of the session of `key` at once, as an event of
  /// its watch does, when a window watches it: the E2E server, which touched the stamp, tells every session that
  /// watches the repository without waiting for the event or the next look
  pub async fn look(&self, key: &SessionKey) {
    if let Some(registry) = self.files.registry_of(key).await {
      self.watches.look(&registry);
    }
  }

  /// The watch of the registry of the repository of the session of `key`, which a test of the events gives its events to
  #[cfg(test)]
  pub(crate) async fn watch_wake(&self, key: &SessionKey) -> Option<Arc<crate::registry_watch::Wake>> {
    let registry = self.files.registry_of(key).await?;
    self.watches.wake_of(&registry)
  }

  /// The sessions whose operations it admits
  #[must_use]
  pub const fn sessions(&self) -> &Arc<Sessions> {
    &self.sessions
  }

  /// The program its operations are of
  pub(crate) const fn tool(&self) -> HolderTool {
    self.files.tool
  }

  /// The operations registry of the repository of the session of `key`; none when nothing is recorded
  pub(crate) async fn process_registry(&self, key: &SessionKey) -> Option<ProcessRegistry> {
    self.files.registry_of(key).await
  }

  /// What the windows show of `registry` is read again: a record left it
  pub(crate) fn reread_registry(&self, registry: &ProcessRegistry) {
    self.watches.look(registry);
  }

  /// Settles the starts whose answer was lost of the prefix of `key` in the registry of its repository after a list of
  /// the session brought `listed`, the user's robots, over the services of the files (`reconcile::reconcile_all`): one
  /// whose robot it has started; else through the API one list the reconcile asks for all of them once they settled
  /// tells (the list of the session may be one the service kept from before), and for a comment the reply of the bot.
  /// A settled one leaves the registry and the windows read it again; the robot of one that started goes into the
  /// sessions (`write_started`). One such reconcile of a repository runs at a time, and a list that comes meanwhile (of
  /// another window) joins it: it answers at once, and the reconcile that runs takes it once it ended, reads the records
  /// again and asks nothing for what it settled. Nothing waits for another reconcile, and nothing is locked across the
  /// reads of the registry and of Patronus. Nothing without such a start, or without the services
  pub async fn reconcile_after_robots(&self, key: &SessionKey, listed: &[domain_types::patronus::PatronusRobot]) {
    if self.files.settle.is_none() {
      return;
    }
    let Some(registry) = self.files.registry_of(key).await else {
      return;
    };
    let dir = registry.dir().to_path_buf();
    {
      let mut reconciling = self.reconciling.lock().unwrap_or_else(PoisonError::into_inner);
      if let Some(lists) = reconciling.get_mut(&dir) {
        lists.insert(key.clone(), listed.to_vec());
        return;
      }
      reconciling.insert(dir.clone(), HashMap::new());
    }
    let mut run = ReconcileRun {
      reconciling: &self.reconciling,
      dir: Some(dir),
    };
    self.reconcile_once(&registry, key, listed).await;
    while let Some((key, listed)) = run.next() {
      self.reconcile_once(&registry, &key, &listed).await;
    }
  }

  /// One reconcile of `reconcile_after_robots`
  async fn reconcile_once(&self, registry: &ProcessRegistry, key: &SessionKey, listed: &[domain_types::patronus::PatronusRobot]) {
    let Some(host) = self.files.settle.as_deref() else {
      return;
    };
    let reading = registry.clone();
    let records = tokio::task::spawn_blocking(in_current_span(move || reading.of_other_processes())).await;
    let unknown: Vec<_> = match records {
      Ok(Ok(records)) => records
        .into_iter()
        .filter(|record| record.status == RecordStatus::Unknown && record.session.prefix == key.prefix)
        .collect(),
      _ => return,
    };
    if unknown.is_empty() {
      return;
    }
    let sources = ReconcileSources::of(host, key, (self.files.now)(key)).await;
    let reconciled = reconcile_all(&unknown, &sources, Some(listed)).await;
    let mut settled = false;
    for (record, reconciled) in unknown.into_iter().zip(reconciled) {
      let transition = match &reconciled {
        Reconciled::Unknown => continue,
        Reconciled::Started(robot) => JournalTransition::Started { robot: robot.clone() },
        Reconciled::Failed => JournalTransition::NotStarted,
      };
      let session = record.session.clone();
      let settling = registry.clone();
      let removed = tokio::task::spawn_blocking(in_current_span(move || settling.settle(&record, transition))).await;
      settled |= matches!(removed, Ok(Ok(true)));
      if let Reconciled::Started(Some(robot)) = reconciled {
        write_started(&self.sessions, key, StartedRobot { session, robot: *robot }).await;
      }
    }
    if settled {
      debug!("a list of the robots settled a start whose answer was lost");
      self.watches.look(registry);
    }
  }

  /// The robots after whose list the starts whose answer was lost are settled (`reconcile_after_robots`): those of the
  /// answer `result` of a list that Patronus answered, of the whole window or since a time; none for any other read,
  /// and in a registry that settles none
  fn listed_robots(&self, result: &FactResult) -> Option<Vec<domain_types::patronus::PatronusRobot>> {
    self.files.settle.as_ref()?;
    match result {
      FactResult::Robots {
        read: RobotsRead::List { .. },
        result,
      } if result.availability == domain_types::patronus::PatronusAvailability::Available => Some(result.robots.clone()),
      _ => None,
    }
  }

  /// Stops the operation `op` of this process (`cancel_operation`): a wait for the repository lock or for the first
  /// sync of its session ends with `canceled`, and no effect starts after it; an effect that runs (a push that sends)
  /// goes to its end. `false` for an operation that ended, or of another process
  pub fn cancel(&self, op: &OperationId) -> bool {
    lock(&self.channels).get(op).is_some_and(|channel| {
      channel.canceled.store(true, Ordering::SeqCst);
      channel.stop.notify_waiters();
      true
    })
  }

  /// Admits `request` as the operation `id` in the session of `key` (opened when it is not), with `events` for its
  /// caller: it runs at once, runs after the operations it waits for (this future waits with it, and dropping it gives
  /// its place up), or joins the same intent
  ///
  /// # Errors
  /// `busy` when an operation of another process holds what it needs (`registry_file`, the only place that decides it),
  /// with the errors of its registry file; `internal` when the session closed meanwhile
  pub async fn admit(&self, key: &SessionKey, id: OperationId, request: OperationRequest, events: Arc<dyn EventSink>) -> Result<Admitted, ApiError> {
    // between processes first, and on the blocking pool: the actor never waits for the file
    let entry = self.files.enter(&self.sessions, key, &id, &request).await?;
    // what it costs from here on: its record's when it has one
    let tally = entry.as_ref().map_or_else(OperationTally::begin, |entry| Arc::clone(entry.tally()));
    // the admission read the file: what the windows show of the other processes is read again too, without a watch
    if let Some(entry) = &entry {
      self.watches.look(entry.registry());
    }
    // from here on the guard ends what the actor admits: a caller that stops waiting, for the admission or in the queue,
    // gives the place up, as its end follows the admission on the actor
    let queue_events = Arc::clone(&events);
    let mut guard = RunningGuard {
      id: id.clone(),
      key: key.clone(),
      sessions: Arc::clone(&self.sessions),
      channels: Arc::clone(&self.channels),
      events,
      reported: AtomicBool::new(false),
      ended: false,
      queued: false,
      entry,
      tally,
      watches: self.watches.clone(),
      _hold: self.sessions.hold(key),
    };
    let (wake, woken) = oneshot::channel();
    let channels = Arc::clone(&self.channels);
    let decided_key = key.clone();
    let decision = self
      .sessions
      .apply_with(key, move |state| decide(state, &channels, decided_key, id, request, (wake, queue_events)))
      .await;
    match decision.unwrap_or(Decision::Closed) {
      Decision::Run => Ok(Admitted::Run(Box::new(guard))),
      Decision::Queued => {
        woken.await.map_err(|_closed| closed())?;
        guard.queued = true;
        Ok(Admitted::Run(Box::new(guard)))
      }
      // nothing of it entered the session: it did not run
      Decision::Join { op, answer } => {
        guard.discard();
        Ok(Admitted::Joined(Joined { op, answer }))
      }
      Decision::Closed => {
        guard.discard();
        Err(closed())
      }
    }
  }
}

/// The registry is the port the scheduler of the facts applies its answers through (`Sessions::apply_facts`): after a list
/// of the robots of a session, the starts whose answer was lost of its prefix are settled (`reconcile_after_robots`), and
/// after every answer the Safe Pushes a new approval of a marked pull request makes due start (`armed::start_due`), each
/// on a task of its own, so the scheduler never waits for them; both over the services lost starts are settled with
impl FactsPort for Registry {
  fn begin<'a>(&'a self, key: &'a SessionKey) -> Read<'a, Option<FactTicket>> {
    Box::pin(self.sessions.begin(key))
  }

  fn apply<'a>(&'a self, key: &'a SessionKey, ticket: FactTicket, result: FactResult) -> Read<'a, Option<AppliedFacts>> {
    let listed = self.listed_robots(&result);
    Box::pin(async move {
      let applied = self.sessions.apply_facts(key, ticket, result).await;
      if let Some(listed) = listed {
        let (registry, key) = (self.clone(), key.clone());
        tokio::spawn(async move { registry.reconcile_after_robots(&key, &listed).await }.in_current_span());
      }
      if applied.is_some()
        && let Some(host) = self.files.settle.clone()
      {
        let (registry, key) = (self.clone(), key.clone());
        tokio::spawn(
          async move {
            crate::armed::keep_watched(registry.sessions(), &key, &registry.keeping).await;
            crate::armed::start_due(&registry, &key, &*host, &registry.fired).await;
          }
          .in_current_span(),
        );
      }
      applied
    })
  }
}

/// The robot that a start whose answer was lost started, found by a reconcile, goes into the robots of the open session
/// of `key`, which settled it, and of the session of its record when that is another (a worktree of the repository with
/// the same prefix): newer than every read that began before, so a list that lacks it (one the service kept from
/// before) never takes it out, and neither row offers to start it once more. A session not open keeps no robots
async fn write_started(sessions: &Sessions, key: &SessionKey, started: StartedRobot) {
  if started.session != *key {
    let _ = sessions.write_robot(&started.session, started.robot.clone()).await;
  }
  let _ = sessions.write_robot(key, started.robot).await;
}

/// The session closed before the operation could run
fn closed() -> ApiError {
  ApiError::internal("The session of the repository closed before the operation could run")
}

/// The admission of `request` as `id`, on the actor of the session: an operation that runs or waits enters the session
/// with its channel, so a request of the same intent always finds the channel of the one it joins; one that waits tells
/// its caller behind which operation (`events`), as the view shows it
fn decide(
  state: &mut TableState,
  channels: &Mutex<HashMap<OperationId, Channel>>,
  key: SessionKey,
  id: OperationId,
  request: OperationRequest,
  (wake, events): (oneshot::Sender<()>, Arc<dyn EventSink>),
) -> Decision {
  let (step, waiting) = match admit(state.operations(), &request.intent, &request.resources) {
    Admission::Run => (request.step, None),
    Admission::Queue { op } => (OperationStep::Queued { behind: op }, Some((wake, request.step))),
    Admission::Join { op } => {
      let answer = lock(channels).get(&op).map(|channel| channel.answer.subscribe());
      // an operation is in the session only while its channel is kept, but for a session that closed
      let Some(answer) = answer else { return Decision::Closed };
      // the view counts the join: every window, and a test, sees the second click admitted
      state.apply_operation(OperationPatch::Joined(op.clone()));
      return Decision::Join { op, answer };
    }
  };
  let queued = waiting.is_some();
  if queued {
    events.send(OperationEvent::Step {
      op: id.clone(),
      step: step.clone(),
    });
  }
  let (answer, _) = watch::channel(None);
  lock(channels).insert(
    id.clone(),
    Channel {
      key,
      answer,
      waiting,
      events,
      canceled: Arc::new(AtomicBool::new(false)),
      stop: Arc::new(Notify::new()),
    },
  );
  state.apply_operation(OperationPatch::Admitted(RunningOperation {
    id,
    intent: request.intent,
    resources: request.resources,
    step,
    origin: Origin::ThisProcess,
    moves: request.moves,
    joined: 0,
  }));
  if queued { Decision::Queued } else { Decision::Run }
}

/// The admission again of `id`, which needs `resources` besides what it holds (`RunningGuard::hold`), on the actor of
/// the session: over the other operations but those that wait for it, directly or behind one that does
/// (`waiting_for`), at the end of the line; it waits behind the newest that holds one of them, or goes on at its step,
/// its caller told either way. The ones that wait for it follow it at the end of the line, in their order, so none of
/// them runs while it holds what they need, and none is one it waits for: no wait goes round. Then the ones that wait are
/// admitted again as at an end (`readmit`), each over the ones before it now
fn requeue(
  state: &mut TableState,
  channels: &Mutex<HashMap<OperationId, Channel>>,
  id: &OperationId,
  resources: Vec<Resource>,
  (step, wake): (OperationStep, oneshot::Sender<()>),
) -> Decision {
  let Some(mut operation) = state.operations().iter().find(|operation| operation.id == *id).cloned() else {
    return Decision::Closed;
  };
  for resource in resources {
    if !operation.resources.contains(&resource) {
      operation.resources.push(resource);
    }
  }
  // the ones that wait in the queue: one queued behind it inside `wait_behind` runs already, and follows nothing
  let queued: Vec<OperationId> = lock(channels)
    .iter()
    .filter(|(_, channel)| channel.waiting.is_some())
    .map(|(queued, _)| queued.clone())
    .collect();
  let after_it = waiting_for(state.operations(), &queued, id);
  let others: Vec<RunningOperation> = state
    .operations()
    .iter()
    .filter(|other| other.id != *id && !after_it.contains(&other.id))
    .cloned()
    .collect();
  let behind = match admit(&others, &operation.intent, &operation.resources) {
    Admission::Queue { op } => Some(op),
    Admission::Run | Admission::Join { .. } => None,
  };
  // one that waits behind it inside `wait_behind` runs while it waits for it: a wait behind that one would go round.
  // Unreachable while only a holder of HEAD is waited behind and holds no more than HEAD (`RunningGuard::hold`)
  debug_assert!(
    behind.as_ref().is_none_or(|holder| {
      let waits_behind_it = OperationStep::Queued { behind: id.clone() };
      !state
        .operations()
        .iter()
        .any(|other| other.id == *holder && other.step == waits_behind_it && !queued.contains(&other.id))
    }),
    "{id} would wait behind {behind:?}, which waits behind it in `wait_behind`"
  );
  {
    let mut channels = lock(channels);
    let Some(channel) = channels.get_mut(id) else {
      return Decision::Closed;
    };
    operation.step = match &behind {
      Some(op) => {
        channel.waiting = Some((wake, step));
        OperationStep::Queued { behind: op.clone() }
      }
      None => step,
    };
    told(channel, id, &operation.step);
  }
  state.apply_operation(OperationPatch::Requeued(operation));
  let followers: Vec<RunningOperation> = state.operations().iter().filter(|other| after_it.contains(&other.id)).cloned().collect();
  for follower in followers {
    state.apply_operation(OperationPatch::Requeued(follower));
  }
  readmit(state, channels);
  debug_assert_queued_behind_earlier(state, channels);
  if behind.is_some() { Decision::Queued } else { Decision::Run }
}

/// The invariant of the line, checked in a debug build after each admission again: every operation that waits in the
/// queue (its channel has a wake-up) waits behind one before it, so no wait goes round
fn debug_assert_queued_behind_earlier(state: &TableState, channels: &Mutex<HashMap<OperationId, Channel>>) {
  if !cfg!(debug_assertions) {
    return;
  }
  let channels = lock(channels);
  let operations = state.operations();
  for (index, operation) in operations.iter().enumerate() {
    let OperationStep::Queued { behind } = &operation.step else {
      continue;
    };
    if channels.get(&operation.id).is_some_and(|channel| channel.waiting.is_some()) {
      debug_assert!(
        operations[..index].iter().any(|before| before.id == *behind),
        "{} waits behind {behind}, which is not before it in the line",
        operation.id
      );
    }
  }
}

/// The operations of this process in `operations` that wait for `id` in the queue (`queued`: the ones with a wake-up):
/// queued behind it, or behind one that does
fn waiting_for(operations: &[RunningOperation], queued: &[OperationId], id: &OperationId) -> Vec<OperationId> {
  let mut waiting: Vec<OperationId> = Vec::new();
  loop {
    let more: Vec<OperationId> = operations
      .iter()
      .filter(|operation| operation.origin == Origin::ThisProcess && queued.contains(&operation.id) && !waiting.contains(&operation.id))
      .filter(|operation| matches!(&operation.step, OperationStep::Queued { behind } if behind == id || waiting.contains(behind)))
      .map(|operation| operation.id.clone())
      .collect();
    if more.is_empty() {
      return waiting;
    }
    waiting.extend(more);
  }
}

/// The newest operation of this process admitted before `id` that is `ahead` of it, on the actor of the session: `id`
/// goes to the step `Queued` behind it, its caller told, and waits for its answer; `None` while none is
fn behind_holder(state: &mut TableState, channels: &Mutex<HashMap<OperationId, Channel>>, id: &OperationId, ahead: &Ahead) -> Option<watch::Receiver<Option<Answer>>> {
  let operations = state.operations();
  let at = operations.iter().position(|operation| operation.id == *id)?;
  let holder = operations[..at]
    .iter()
    .rfind(|operation| operation.origin == Origin::ThisProcess && ahead.is_ahead(operation))?
    .id
    .clone();
  let channels = lock(channels);
  let answer = channels.get(&holder)?.answer.subscribe();
  let step = OperationStep::Queued { behind: holder };
  if let Some(channel) = channels.get(id) {
    told(channel, id, &step);
  }
  drop(channels);
  state.apply_operation(OperationPatch::Step { id: id.clone(), step });
  Some(answer)
}

/// The end of `id` with `answer`, on the actor of the session: it leaves the session, the ones that waited are admitted
/// again (`readmit`), and the requests that joined it get its answer
fn end(state: &mut TableState, channels: &Mutex<HashMap<OperationId, Channel>>, id: &OperationId, answer: Answer) {
  state.apply_operation(OperationPatch::Ended(id.clone()));
  readmit(state, channels);
  let ended = lock(channels).remove(id);
  if let Some(channel) = ended {
    channel.answer.send_replace(Some(answer));
  }
}

/// The operations that wait are admitted again in the order they came, each over the ones before it, on the actor of the
/// session: one that holds nothing they need runs, its caller told its step; one whose newest holder changed waits
/// behind that one, its caller told; after an end (`end`) and an admission again (`requeue`)
fn readmit(state: &mut TableState, channels: &Mutex<HashMap<OperationId, Channel>>) {
  let mut channels = lock(channels);
  let operations = state.operations().to_vec();
  for (index, operation) in operations.iter().enumerate() {
    let OperationStep::Queued { behind } = &operation.step else {
      continue;
    };
    match admit(&operations[..index], &operation.intent, &operation.resources) {
      Admission::Run => {
        if let Some(channel) = channels.get_mut(&operation.id)
          && let Some((wake, step)) = channel.waiting.take()
        {
          told(channel, &operation.id, &step);
          state.apply_operation(OperationPatch::Step { id: operation.id.clone(), step });
          // a request that stopped waiting has ended it already: its end follows on the actor
          let _ = wake.send(());
        }
      }
      Admission::Queue { op } if op != *behind => {
        let step = OperationStep::Queued { behind: op };
        if let Some(channel) = channels.get(&operation.id) {
          told(channel, &operation.id, &step);
        }
        state.apply_operation(OperationPatch::Step { id: operation.id.clone(), step });
      }
      // the same newest holder: it waits on
      _ => {}
    }
  }
}

/// The caller of the operation `id` of `channel` hears its new `step`
fn told(channel: &Channel, id: &OperationId, step: &OperationStep) {
  channel.events.send(OperationEvent::Step {
    op: id.clone(),
    step: step.clone(),
  });
}

/// The end of `id` when its session is gone: the requests that joined it get `answer`, and the ones of the session that
/// wait are woken by the drop of their wake-up, to fail as the session closed
fn end_without_session(channels: &Mutex<HashMap<OperationId, Channel>>, key: &SessionKey, id: &OperationId, answer: Answer) {
  let mut channels = lock(channels);
  if let Some(channel) = channels.remove(id) {
    channel.answer.send_replace(Some(answer));
  }
  for channel in channels.values_mut().filter(|channel| channel.key == *key) {
    channel.waiting = None;
  }
}

/// An operation that runs: its step and moves go into the view, its progress to its caller, and its end with its answer
/// (`finish`) to the session and the requests that joined it; dropped without an answer, it ends with an internal error
pub struct RunningGuard {
  id: OperationId,
  key: SessionKey,
  sessions: Arc<Sessions>,
  channels: Channels,
  events: Arc<dyn EventSink>,
  /// Its first outcome was sent before an in-guard follow-up; the final outcome is still journaled at `finish`
  reported: AtomicBool,
  ended: bool,
  /// It waited in the queue for the operations before it
  queued: bool,
  /// Its record in the registry of its repository, which leaves it after its end went to the session
  entry: Option<Entry>,
  /// What it costs from its admission on (`OperationStats` of its outcome and its entry in the journal)
  tally: Arc<OperationTally>,
  /// Read again once the record left: a start whose answer was lost stays in the file, as the windows show it then
  watches: Watches,
  /// Dropped after the end went to the session
  _hold: SessionHold,
}

impl RunningGuard {
  #[must_use]
  pub const fn id(&self) -> &OperationId {
    &self.id
  }

  /// It waited in the queue for the operations before it that held what it needs: what they did changed the facts its
  /// caller planned it on
  #[must_use]
  pub const fn queued(&self) -> bool {
    self.queued
  }

  /// The operation goes on to `step`: the view shows it, the caller hears it
  pub fn step(&self, step: OperationStep) {
    self.stepper().step(step);
  }

  /// The operation needs `resources` besides what it holds from now on (the check and the move of Update Project need
  /// HEAD after its fetch, which held nothing of it; a plan decided again once admitted that needs more than its
  /// admission held). Between processes first: its record in the registry of its repository holds them
  /// too (`RecordHandle::extend`), or the operation of another process that holds one makes it `busy`, as no process
  /// waits for another. Then in this process it is admitted again as a new operation is, at the end of the line, so it
  /// waits behind the newest operation of this process that holds one of them (its step `Queued`, its caller told), and
  /// the ones admitted after it wait for it; then it goes on at `step`. It never waits for one that waits for it, and the
  /// ones that wait for it wait on (`requeue`). Whether it waited in the queue: what the ones before it did changed the
  /// facts it decided on. An operation others wait behind in `wait_behind` (a holder of HEAD) holds no more than HEAD:
  /// it would wait for them while they wait for it. Call it only before the first effect on what it holds: a hold that waits lets the operations
  /// before it in the line now take what it held (one that waited behind another for it, not behind it, runs first), so
  /// its caller decides again after it
  ///
  /// # Errors
  /// `busy` while an operation of another process holds one of `resources`, with the errors of the registry file;
  /// `internal` when the session closed meanwhile
  pub async fn hold(&self, resources: Vec<Resource>, step: OperationStep) -> Result<bool, ApiError> {
    if let Some(record) = self.record() {
      let extended = resources.clone();
      tokio::task::spawn_blocking(in_current_span(move || record.extend(&extended)))
        .await
        .map_err(|error| ApiError::internal(format!("The record of the operation could not be extended: {error}")))??;
    }
    let (wake, woken) = oneshot::channel();
    let (channels, id) = (Arc::clone(&self.channels), self.id.clone());
    let decision = self
      .sessions
      .apply_with(&self.key, move |state| requeue(state, &channels, &id, resources, (step, wake)))
      .await;
    match decision.unwrap_or(Decision::Closed) {
      Decision::Run => Ok(false),
      Decision::Queued => woken.await.map(|()| true).map_err(|_closed| closed()),
      Decision::Join { .. } | Decision::Closed => Err(closed()),
    }
  }

  /// Waits, without holding what they hold, until no operation of this process admitted before it is `ahead` of it: a
  /// push waits for the rewrites before it (`Resource::Head`), so it sends what they leave, while a rewrite after it runs
  /// beside it; a start waits for an Update Project before it through its fetch too (`Ahead::update`). Its step is
  /// `Queued` behind the newest of them while it waits (its caller told, the view shows it), then `step`; the user stops
  /// the wait (`Registry::cancel`), which its caller reads (`RunningGuard::canceled`). Whether it waited
  pub async fn wait_behind(&self, ahead: Ahead, step: OperationStep) -> bool {
    let mut waited = false;
    loop {
      let (channels, id, ahead) = (Arc::clone(&self.channels), self.id.clone(), ahead.clone());
      let holder = self
        .sessions
        .apply_with(&self.key, move |state| behind_holder(state, &channels, &id, &ahead))
        .await
        .flatten();
      let Some(mut ended) = holder else { break };
      waited = true;
      // the end of the holder, or of its channel with its session: either way it is no longer ahead
      tokio::select! {
        _ = ended.wait_for(Option::is_some) => {}
        () = self.stopped() => break,
      }
    }
    if waited {
      self.step(step);
    }
    waited
  }

  /// How far its push or its fetch is, as git said it last: only the caller hears it
  pub fn progress(&self, tick: &TransferProgress) {
    self.stepper().progress(tick);
  }

  /// What tells the step and the progress of the operation from a blocking step of it, on another thread
  #[must_use]
  pub fn stepper(&self) -> Stepper {
    Stepper {
      id: self.id.clone(),
      key: self.key.clone(),
      sessions: Arc::clone(&self.sessions),
      events: Arc::clone(&self.events),
    }
  }

  /// Whether the user stopped the operation (`Registry::cancel`), read by its steps on any thread
  #[must_use]
  pub fn canceled(&self) -> Arc<AtomicBool> {
    lock(&self.channels)
      .get(&self.id)
      .map_or_else(|| Arc::new(AtomicBool::new(false)), |channel| Arc::clone(&channel.canceled))
  }

  /// Ends once the user stopped the operation (`Registry::cancel`), at once when they did already: an async wait of it
  /// (the first sync of a seeded session, `rewrite`) ends with the stop. Never for an operation the registry has no
  /// channel of
  pub async fn stopped(&self) {
    let signal = lock(&self.channels).get(&self.id).map(|channel| (Arc::clone(&channel.canceled), Arc::clone(&channel.stop)));
    let Some((canceled, stop)) = signal else {
      return std::future::pending().await;
    };
    loop {
      // listening before the flag is read: a stop between the two still wakes it
      let mut notified = std::pin::pin!(stop.notified());
      notified.as_mut().enable();
      if canceled.load(Ordering::SeqCst) {
        return;
      }
      notified.await;
    }
  }

  /// Its record in the registry of its repository, which tells the other processes what its start sends; none when
  /// nothing is recorded
  #[must_use]
  pub fn record(&self) -> Option<RecordHandle> {
    self.entry.as_ref().map(Entry::handle)
  }

  /// Sends the outcome of the operation's main effect before its follow-up; `finish` still ends and journals it once
  pub fn report(&self, outcome: &Outcome) {
    if !self.reported.swap(true, Ordering::SeqCst) {
      self.events.send(OperationEvent::Done {
        outcome: Box::new(Outcome {
          stats: stats_of(&self.tally),
          ..outcome.clone()
        }),
      });
    }
  }

  /// The moves of rows the operation makes from now on
  pub fn moves(&self, moves: Vec<RunningMove>) {
    let id = self.id.clone();
    drop(self.sessions.apply(&self.key, move |state| state.apply_operation(OperationPatch::Moves { id, moves })));
  }

  /// What the operation costs from its admission on: its work counts into it while it runs inside it
  /// (`OperationTally::counting`, as `engine::run` runs the body of a family)
  #[must_use]
  pub fn tally(&self) -> Arc<OperationTally> {
    Arc::clone(&self.tally)
  }

  /// Ends the operation with `answer`, its outcome with what it cost (`OperationStats`): its caller hears the outcome,
  /// the requests that joined it get the answer, and the ones that waited behind it are admitted again; done once its
  /// record left the registry of its repository with its entry in the journal, so another process admits what it held
  /// from then on, and once the session sent the patch that took it out of the view (`RepositoryView.operations`), so a
  /// window that hears the answer shows no run of it any more: a press right after a refused start is a new start, never
  /// one the page drops as the run it still shows. The answer as it ended
  pub async fn finish(mut self, answer: Answer) -> Answer {
    let stats = stats_of(&self.tally);
    let answer = answer.map(|outcome| Outcome { stats: stats.clone(), ..outcome });
    if let Ok(outcome) = &answer
      && !self.reported.swap(true, Ordering::SeqCst)
    {
      self.events.send(OperationEvent::Done {
        outcome: Box::new(outcome.clone()),
      });
    }
    let left_view = self.end(answer.clone());
    if let Some(entry) = self.entry.take() {
      let registry = entry.registry().clone();
      let ended = answer.clone();
      // the removal of its record and its entry in the journal read and write the files: on the blocking pool
      let _ = tokio::task::spawn_blocking(in_current_span(move || entry.finish(ended.as_ref(), stats))).await;
      // a start whose answer was lost stays in the file, which its removal left as it was: the windows show it now
      self.watches.look(&registry);
    }
    // the patch of the end went out with the version it answers: no version when the session closed first
    let _ = left_view.version().await;
    answer
  }

  /// The operation did not run: it joined another, or its session closed before; its record leaves, nothing is
  /// journaled
  fn discard(&mut self) {
    self.ended = true;
    if let Some(entry) = self.entry.take() {
      leave_on_blocking_pool(move || entry.discard());
    }
  }

  /// The end of the operation in its session, whose `Applied` names the patch that takes it out of the view
  fn end(&mut self, answer: Answer) -> Applied {
    self.ended = true;
    let (channels, id, fallback) = (Arc::clone(&self.channels), self.id.clone(), answer.clone());
    let applied = self.sessions.apply(&self.key, move |state| end(state, &channels, &id, answer));
    if !applied.is_sent() {
      end_without_session(&self.channels, &self.key, &self.id, fallback);
    }
    applied
  }
}

impl Drop for RunningGuard {
  fn drop(&mut self) {
    if !self.ended {
      // a drop answers no caller: nothing waits for its patch
      drop(self.end(Err(ApiError::internal(format!("The operation {} ended without an answer", self.id)))));
    }
    // a dropped future, a panic: the record leaves with the entry of an operation that ended without an answer
    if let Some(entry) = self.entry.take() {
      leave_on_blocking_pool(move || drop(entry));
    }
  }
}

/// `leave`, the removal of a record, on the blocking pool when there is a runtime, here else
fn leave_on_blocking_pool(leave: impl FnOnce() + Send + 'static) {
  match tokio::runtime::Handle::try_current() {
    Ok(runtime) => drop(runtime.spawn_blocking(in_current_span(leave))),
    Err(_) => leave(),
  }
}

/// The step and the progress of a running operation, told from any thread (`RunningGuard::stepper`); its end stays the
/// guard's
#[derive(Clone)]
pub struct Stepper {
  id: OperationId,
  key: SessionKey,
  sessions: Arc<Sessions>,
  events: Arc<dyn EventSink>,
}

impl Stepper {
  /// The operation goes on to `step`: the view shows it, the caller hears it
  pub fn step(&self, step: OperationStep) {
    self.events.send(OperationEvent::Step {
      op: self.id.clone(),
      step: step.clone(),
    });
    let id = self.id.clone();
    drop(self.sessions.apply(&self.key, move |state| state.apply_operation(OperationPatch::Step { id, step })));
  }

  /// How far its push or its fetch is, as git said it last: only the caller hears it
  pub fn progress(&self, tick: &TransferProgress) {
    self.events.send(OperationEvent::Progress {
      op: self.id.clone(),
      percent: u32::from(tick.percent),
      line: tick.line.clone(),
      transferred: tick.transferred.clone(),
      speed: tick.speed.clone(),
    });
  }
}

/// A request that joined the operation of the same intent
pub struct Joined {
  op: OperationId,
  answer: watch::Receiver<Option<Answer>>,
}

impl Joined {
  /// The operation it joined
  #[must_use]
  pub const fn op(&self) -> &OperationId {
    &self.op
  }

  /// The answer of the operation it joined, once that ended
  pub async fn answer(mut self) -> Answer {
    let ended = self.answer.wait_for(Option::is_some).await.ok().and_then(|answer| answer.clone());
    ended.unwrap_or_else(|| Err(ApiError::internal(format!("The operation {} ended without an answer", self.op))))
  }
}

#[cfg(test)]
#[path = "registry_test.rs"]
pub(crate) mod registry_test;
