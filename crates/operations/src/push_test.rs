use crate::engine::Hosts;
use crate::events::{EventSink, NoEvents};
use crate::land_execute::Accepted;
use crate::push::{CheckedHolds, ExpectRemote, execute_push, prepare_push, push_planned};
use crate::registry::registry_test::{operations_until, view_operations};
use crate::registry::{Registry, RegistryFiles};
use crate::rewrite::RewriteHost;
use domain_types::error::{ApiError, ErrorCode, HolderTool, LockHolderInfo};
use domain_types::fixtures::{stack_held, stack_landed_by_own, stack_robot, whole_stack_view};
use domain_types::landing::{Confirmation, PlannedEffect, Subject};
use domain_types::operation::{EffectStatus, Intent, NewsKey, OperationEvent, OperationResult, OperationStep, Outcome, Plan, Push, PushScope, RunningOperation};
use domain_types::patronus::{PatronusRobot, PatronusRobotStatus};
use domain_types::reason::Reason;
use domain_types::session::SyncReason;
use domain_types::worktree_epoch::WorktreeEpoch;
use domain_types::{PushAction, RemoteStatusUpdate};
use git_executor::git_command_executor::GitCommandExecutor;
use git_ops::rewrite_guard::HeadMoved;
use github::service::GitHubService;
use history_rewrite::regroup::RegroupError;
use history_rewrite::repository_lock::{RepositoryLock, RewriteOptions, lock_repository_as_another_process};
use history_rewrite::squash::{SquashCommitsParams, squash_commits_core};
use object_cache::cache::ObjectCache;
use patronus::fake_patronus::start_fake;
use patronus::service::PatronusService;
use patronus::token::{Token, TokenLookup, TokenStamp};
use pretty_assertions::assert_eq;
use remote_facts::fact_sources::Read;
use remote_facts::service_sources::ServiceHost;
use repository_model::facts::Needs;
use repository_model::moved_remote::MovedRemoteAsk;
use repository_model::runtime::{GitSessionHost, RunSetup, SessionEnvironment};
use repository_model::session::{OneClock, SessionHost, SessionKey, Sessions};
use std::collections::HashSet;
use std::pin::Pin;
use std::sync::atomic::Ordering;
use std::sync::{Arc, mpsc};
use std::time::Duration;
use sync_core::github_repository::GitHubRepository;
use sync_core::patronus::PatronusRepository;
use sync_core::sync::SyncOptions;
use sync_utils::clock::TestClock;
use test_utils::git_test_utils::{TestRepo, push_to_bare_origin, stack_ahead_of_bare_origin};

/// The prefix of the branches of `stack_ahead_of_bare_origin`, which the host resolved for the push
const PREFIX: &str = "test";
/// The command line of another process that holds the repository lock: an agent's push
pub(crate) const AGENT_PUSH: &str = "brd push auth";

/// The lease a test gives the slot of its worktree (`host_under`): the one now, and the one the slot holds once the next
/// read of it answered, the lease of the next get that a return let in right after an operation began
#[derive(Default)]
pub(crate) struct TestLease {
  pub(crate) now: std::sync::Mutex<WorktreeEpoch>,
  pub(crate) after_the_next_read: std::sync::Mutex<Option<WorktreeEpoch>>,
}

impl TestLease {
  pub(crate) fn of(id: &str) -> Arc<Self> {
    Arc::new(Self {
      now: std::sync::Mutex::new(WorktreeEpoch::Lease(id.to_owned())),
      after_the_next_read: std::sync::Mutex::default(),
    })
  }

  pub(crate) fn set(&self, id: &str) {
    *self.now.lock().unwrap() = WorktreeEpoch::Lease(id.to_owned());
  }
}

/// The prunes of the review refs a test holds (`host_holding_prunes`): the next one, once held, says that it started and
/// waits for its release before it prunes
#[derive(Default)]
pub(crate) struct HeldPrunes(std::sync::Mutex<Option<(tokio::sync::oneshot::Sender<()>, mpsc::Receiver<()>)>>);

impl HeldPrunes {
  /// Holds the next prune: the first answer resolves once it started, and it prunes once the second sends or goes
  pub(crate) fn hold(&self) -> (tokio::sync::oneshot::Receiver<()>, mpsc::Sender<()>) {
    let (started, on_start) = tokio::sync::oneshot::channel();
    let (release, released) = mpsc::channel();
    *self.0.lock().unwrap() = Some((started, released));
    (on_start, release)
  }
}

/// The landing needs a test gives the sessions of its host (`host_with_needs`): what each computation answers, and the
/// next one, once held, says that it started and waits for its release
#[derive(Default)]
pub(crate) struct TestNeeds {
  pub(crate) answer: std::sync::Mutex<Needs>,
  pub(crate) held: HeldPrunes,
}

/// The syncs of the sessions of the tests: the options of a sync of the app, under the prefix of the key; the epoch of
/// the worktree is the one the test gives it (`host_under`), no slot by default; the prunes of the review refs those the
/// app runs, the one a test holds after its release (`host_holding_prunes`); no landing needs, or the ones a test gives
/// (`host_with_needs`)
#[derive(Default)]
struct TestEnvironment {
  lease: Option<Arc<TestLease>>,
  held_prunes: Option<Arc<HeldPrunes>>,
  needs: Option<Arc<TestNeeds>>,
}

impl SessionEnvironment for TestEnvironment {
  fn prune_review_refs(&self, git: &GitCommandExecutor, key: &SessionKey, keep: &[u32]) {
    let held = self.held_prunes.as_ref().and_then(|held| held.0.lock().unwrap().take());
    if let Some((started, release)) = held {
      let _ = started.send(());
      let _ = release.recv();
    }
    if let Err(error) = sync_core::review_fetch::prune_review_refs(git, &key.worktree, keep) {
      tracing::warn!("Cannot prune the review refs: {error:#}");
    }
  }

  fn epoch(&self, _key: &SessionKey) -> WorktreeEpoch {
    let Some(lease) = &self.lease else {
      return WorktreeEpoch::NotASlot;
    };
    let mut now = lease.now.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let read = now.clone();
    let next = lease.after_the_next_read.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take();
    if let Some(next) = next {
      *now = next;
    }
    read
  }

  fn run_setup(&self, key: &SessionKey) -> anyhow::Result<RunSetup> {
    Ok(RunSetup {
      options: SyncOptions::default(),
      prefix: key.prefix.clone(),
    })
  }

  fn api_error(&self, error: anyhow::Error) -> ApiError {
    ApiError::internal(format!("{error:#}"))
  }

  fn syncs_on_focus(&self, _key: &SessionKey) -> bool {
    false
  }

  fn landing_needs(&self, _key: &SessionKey, _landed: &HashSet<String>) -> anyhow::Result<Needs> {
    let Some(needs) = &self.needs else {
      return Ok(Needs::new());
    };
    let held = needs.held.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take();
    if let Some((started, release)) = held {
      let _ = started.send(());
      let _ = release.recv();
    }
    Ok(needs.answer.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone())
  }
}

/// `stack_ahead_of_bare_origin` with stacks on (`alpha`, and `beta` built on it) and the registry of the sessions of its
/// key, its session synced unless `synced` is false
pub(crate) struct Fixture {
  pub(crate) repo: TestRepo,
  pub(crate) registry: Registry,
  pub(crate) key: SessionKey,
}

pub(crate) async fn fixture(synced: bool) -> Fixture {
  let repo = stack_ahead_of_bare_origin();
  let (registry, key) = registry_of(&repo, synced).await;
  Fixture { repo, registry, key }
}

/// Syncs `repo` under the prefix `test` as another process does (`brd sync` beside the app): it writes the virtual
/// branches, and no session learns of it until it syncs
pub(crate) async fn sync_as_another_process(repo: &TestRepo) {
  let reporter = test_utils::sync_fixtures::TestReporter::new();
  sync_core::sync::sync_branches(repo.git_executor(), repo.path_str(), "test", reporter, SyncOptions::default())
    .await
    .unwrap();
}

/// The host of the sessions of the tests: their syncs run with git as the app's do
pub(crate) fn test_host() -> Arc<dyn SessionHost> {
  Arc::new(GitSessionHost::new(GitCommandExecutor::new(), TestEnvironment::default()))
}

/// `test_host` of a worktree that is a slot of a lease pool, whose lease the test gives it in `lease`
pub(crate) fn host_under(lease: Arc<TestLease>) -> Arc<dyn SessionHost> {
  Arc::new(GitSessionHost::new(
    GitCommandExecutor::new(),
    TestEnvironment {
      lease: Some(lease),
      ..TestEnvironment::default()
    },
  ))
}

/// `test_host` whose landing needs are `needs`
pub(crate) fn host_with_needs(needs: Arc<TestNeeds>) -> Arc<dyn SessionHost> {
  Arc::new(GitSessionHost::new(
    GitCommandExecutor::new(),
    TestEnvironment {
      needs: Some(needs),
      ..TestEnvironment::default()
    },
  ))
}

/// `test_host` whose prunes of the review refs `held` holds
pub(crate) fn host_holding_prunes(held: Arc<HeldPrunes>) -> Arc<dyn SessionHost> {
  Arc::new(GitSessionHost::new(
    GitCommandExecutor::new(),
    TestEnvironment {
      held_prunes: Some(held),
      ..TestEnvironment::default()
    },
  ))
}

/// The registry of the sessions of `repo` under the prefix of the tests, its session synced unless `synced` is false:
/// recorded in the registry file of the repository as the app's
pub(crate) async fn registry_of(repo: &TestRepo, synced: bool) -> (Registry, SessionKey) {
  registry_on(repo, test_host(), synced).await
}

/// `registry_of` with the sessions on `host`
pub(crate) async fn registry_on(repo: &TestRepo, host: Arc<dyn SessionHost>, synced: bool) -> (Registry, SessionKey) {
  let sessions = Arc::new(Sessions::new(tokio::runtime::Handle::current(), host, Arc::new(OneClock(Arc::new(TestClock::new())))));
  let key = SessionKey {
    worktree: repo.path_str().to_string(),
    prefix: PREFIX.to_string(),
  };
  if synced {
    sessions.sync(&key, SyncReason::Manual).wait().await.unwrap();
  }
  let files = RegistryFiles::new(HolderTool::App, |key| Some(std::path::Path::new(&key.worktree).join(".git"))).unflushed();
  (Registry::new(sessions, files), key)
}

impl Fixture {
  /// The branches of the bare origin under the prefix
  pub(crate) fn remote_branches(&self) -> String {
    self.repo.git(&["--git-dir", ".git/origin.git", "for-each-ref", "--format=%(refname)", "refs/heads/test/"])
  }

  /// The commit of `branch` on the bare origin
  fn remote_tip(&self, branch: &str) -> String {
    self.repo.git(&["--git-dir", ".git/origin.git", "rev-parse", &format!("refs/heads/test/virtual/{branch}")])
  }

  /// The repository lock, held by the test as another process holds it (an agent's push)
  pub(crate) fn lock(&self) -> RepositoryLock {
    lock_repository_as_another_process(&self.repo.path().join(".git"), AGENT_PUSH).unwrap()
  }

  /// The operations of the view of the session now
  pub(crate) async fn operations(&self) -> Vec<RunningOperation> {
    view_operations(self.registry.sessions(), &self.key).await
  }

  /// The operations of the view once `done` holds of them; the other tasks run meanwhile
  pub(crate) async fn until(&self, done: impl Fn(&[RunningOperation]) -> bool) -> Vec<RunningOperation> {
    operations_until(self.registry.sessions(), &self.key, done).await
  }

  /// The operations of the view once one of them waits in the queue
  pub(crate) async fn until_queued(&self) -> Vec<RunningOperation> {
    self
      .until(|operations| operations.iter().any(|operation| matches!(operation.step, OperationStep::Queued { .. })))
      .await
  }
}

/// A host of the engine on Space with the Patronus of `patronus` (the Space repository `ultimate`) or off it, on GitHub
/// with `github` or off it: what a push of the app needs of it is git and the robots of its checks, a reconcile the
/// robots and the comments
pub(crate) struct Services {
  pub(crate) patronus: Option<Arc<PatronusService>>,
  pub(crate) github: Option<(Arc<GitHubService>, GitHubRepository)>,
}

/// Off Patronus and off GitHub
pub(crate) const OFFLINE: Services = Services { patronus: None, github: None };

// jscpd:ignore-start: the test host of the engine, as the one of `remote-facts` (`service_sources_test.rs`): a test
// module of another crate shares no code
impl ServiceHost for Services {
  fn git(&self) -> GitCommandExecutor {
    GitCommandExecutor::new()
  }

  fn patronus(&self, _key: &SessionKey) -> Result<Arc<PatronusService>, ApiError> {
    self.patronus.clone().ok_or_else(|| ApiError::new(ErrorCode::NotPatronus, "Off Patronus"))
  }

  fn github(&self, _key: &SessionKey) -> Result<Arc<GitHubService>, ApiError> {
    self.github.as_ref().map(|(github, _)| Arc::clone(github)).ok_or_else(|| ApiError::internal("No GitHub"))
  }

  fn patronus_repository<'a>(&'a self, _key: &'a SessionKey) -> Read<'a, Result<Option<PatronusRepository>, ApiError>> {
    let space = self
      .patronus
      .as_ref()
      .map(|_| sync_core::patronus::parse_patronus_repository("ssh://git@git.jetbrains.team/ij/ultimate.git").expect("a Space repository"));
    Box::pin(async { Ok(space) })
  }

  fn github_repository<'a>(&'a self, _key: &'a SessionKey) -> Read<'a, Result<Option<GitHubRepository>, ApiError>> {
    let repository = self.github.as_ref().map(|(_, repository)| repository.clone());
    Box::pin(async { Ok(repository) })
  }

  fn new_api(&self, _key: &SessionKey) -> bool {
    false
  }

  fn object_cache<'a>(&'a self, _key: &'a SessionKey) -> Read<'a, ObjectCache> {
    Box::pin(std::future::ready(ObjectCache::disabled()))
  }

  fn api_error(&self, error: anyhow::Error) -> ApiError {
    ApiError::internal(format!("{error:#}"))
  }

  fn fetch_moved_remotes<'a>(&'a self, _key: &'a SessionKey, _asks: Vec<MovedRemoteAsk>) -> Read<'a, ()> {
    Box::pin(async {})
  }
}
// jscpd:ignore-end

impl Services {
  /// These services as the hosts of the engine, of its rewrites too
  pub(crate) fn hosts(&self) -> Hosts<'_> {
    Hosts { services: self, rewrites: self }
  }
}

/// A core's failure in the words of its context chain, as a test reads it, with the code of a moved ref as
/// `app_api::api_error` gives it (the engine runs a rewrite again only after one: `resolve_and_run`), and of an undo as
/// `app_api::undo_error` gives it (a moved ref makes the token stale)
impl RewriteHost for Services {
  fn rewrite_error(&self, error: anyhow::Error) -> ApiError {
    let moved = error
      .downcast_ref::<RegroupError>()
      .and_then(RegroupError::code)
      .or_else(|| error.downcast_ref::<HeadMoved>().map(|_| ErrorCode::HeadMoved))
      .filter(|code| code.moved_ref());
    ApiError::new(moved.unwrap_or(ErrorCode::Internal), format!("{error:#}"))
  }

  fn undo_error(&self, error: anyhow::Error) -> ApiError {
    self.rewrite_error(error).in_undo()
  }
}

/// The push of `name` alone over the remote head the row showed (`expect_remote`)
pub(crate) fn alone(name: &str, expect_remote: Option<String>) -> Push {
  Push {
    subject: Subject::branch(name),
    scope: PushScope::Alone,
    expect_remote,
    force: false,
    restart_running: false,
    rebased: false,
  }
}

impl Fixture {
  /// The plan of `push` in the session now
  async fn plan(&self, push: &Push) -> Plan {
    prepare_push(self.registry.sessions(), &self.key, push).await.unwrap().plan
  }

  /// `push` run on its plan now, `accepted` among its confirmations, off Patronus
  pub(crate) async fn execute(&self, push: &Push, accepted: Vec<Confirmation>) -> Result<Outcome, ApiError> {
    self.execute_on(push, accepted, &OFFLINE, Arc::new(NoEvents)).await
  }

  /// `push` run on its plan now, `accepted` among its confirmations: the remote refuses the lease of its first effect;
  /// the outcome
  async fn assert_lease_rejected(&self, push: &Push, accepted: Vec<Confirmation>) -> Outcome {
    let outcome = self.execute(push, accepted).await.unwrap();
    let EffectStatus::Failed { error } = &outcome.effects[0].status else {
      panic!("{outcome:?}")
    };
    assert_eq!(error.code, ErrorCode::LeaseRejected);
    outcome
  }

  /// `push` run on its plan now over `services`, its events to `events`
  pub(crate) async fn execute_on(&self, push: &Push, accepted: Vec<Confirmation>, services: &dyn ServiceHost, events: Arc<dyn EventSink>) -> Result<Outcome, ApiError> {
    let fingerprint = self.plan(push).await.fingerprint;
    let accepted = Accepted {
      fingerprint,
      confirmations: accepted,
    };
    // a `dyn Future`, where the `Send` check of the tests that join it stops (else past the recursion limit of the trait
    // solver with every feature on)
    let run: Pin<Box<dyn Future<Output = Result<Outcome, ApiError>> + Send + '_>> = Box::pin(execute_push(&self.registry, &self.key, push.clone(), accepted, services, events));
    run.await
  }
}

/// The push of a branch alone is an intent of the engine: its plan pushes the branch and nothing it is built on, its run
/// sends it, tells the session the remote status it left (the version after its patch), answers the event of the
/// pushes of the branch and leaves the view; then its plan has nothing left to push
#[tokio::test(flavor = "multi_thread")]
async fn a_push_of_a_branch_alone_is_planned_and_run_by_the_engine() {
  let fixture = fixture(true).await;
  let push = alone("beta", None);
  let plan = fixture.plan(&push).await;
  assert_eq!(
    (plan.effects.as_slice(), plan.confirmations.as_slice(), plan.blockers.as_slice()),
    (
      &[PlannedEffect::Push {
        branches: vec!["beta".to_string()],
        force: false
      }][..],
      &[][..],
      &[][..]
    )
  );

  let outcome = fixture.execute(&push, Vec::new()).await.unwrap();
  assert_eq!(
    outcome.effects.iter().map(|record| record.status.clone()).collect::<Vec<_>>(),
    [EffectStatus::Done],
    "{outcome:?}"
  );
  assert_eq!(outcome.news_key, Some(NewsKey::Push { branch: "beta".to_string() }));
  assert_eq!(outcome.result, OperationResult::Push(Box::default()));
  assert!(outcome.version_after.is_some(), "the session has the remote status it left");
  assert_eq!(fixture.remote_branches(), "refs/heads/test/virtual/beta", "the branch alone, not the one it is built on");
  assert_eq!(fixture.operations().await, Vec::new());
  let tip = fixture.repo.rev_parse("test/virtual/beta").unwrap();
  let pushed = alone("beta", Some(tip));
  assert_eq!(fixture.plan(&pushed).await.effects, Vec::new(), "nothing left to push");
}

/// A copy whose sync merged a generated file by words: the baseline on the bare origin has `Cargo.lock`, alpha changes its
/// first line, beta changes it again, and the copy of beta onto the baseline without alpha resolves by words
async fn fixture_with_a_lock_file_merged_by_words() -> Fixture {
  let repo = TestRepo::new();
  repo.create_commit("Initial commit", "Cargo.lock", "call(a, b, c)\nx\ny\nend\n");
  push_to_bare_origin(&repo);
  repo.create_commit("(alpha) Change the call", "Cargo.lock", "call(A, b, c)\nx\ny\nend\n");
  repo.create_commit("(beta) Change the call again", "Cargo.lock", "call(A, b, C)\nx\ny\nend\n");
  let (registry, key) = registry_of(&repo, true).await;
  Fixture { repo, registry, key }
}

/// The push of a copy that holds a generated file the words merged asks first, naming the file, also when forced: run
/// without that confirmation it is refused and nothing is pushed; accepted, it pushes
#[tokio::test(flavor = "multi_thread")]
async fn a_push_of_a_copy_with_a_generated_file_merged_by_words_asks_first_and_runs_once_accepted() {
  let fixture = fixture_with_a_lock_file_merged_by_words().await;
  let push = alone("beta", None);
  let plan = fixture.plan(&push).await;
  let [Confirmation::Regenerate { subject, files }] = plan.confirmations.as_slice() else {
    panic!("{:?}", plan.confirmations)
  };
  assert_eq!(subject, &Subject::branch("beta"));
  assert_eq!(files.iter().map(|file| file.path.as_str()).collect::<Vec<_>>(), ["Cargo.lock"]);
  let forced = Push { force: true, ..push.clone() };
  assert_eq!(fixture.plan(&forced).await.confirmations, plan.confirmations, "a forced push asks too");
  assert!(fixture.plan(&alone("alpha", None)).await.confirmations.is_empty(), "the copy of alpha is clean");

  let refused = fixture.execute(&push, Vec::new()).await.unwrap_err();
  assert_eq!(refused.code, ErrorCode::PlanChanged, "{refused:?}");
  assert_eq!(fixture.remote_branches(), "");
  let outcome = fixture.execute(&push, plan.confirmations.clone()).await.unwrap();
  assert_done(&Ok(outcome));
  assert_eq!(fixture.remote_branches(), "refs/heads/test/virtual/beta");
}

/// A push of a ref whose moved-remote fetch runs (its claim held) goes at once: the fetch moves the remote-tracking ref
/// only from the tip it read (`sync_core::push_lease::fetch_remote_branches`), so it never writes over the head the push
/// sets, and the push waits for no fetch
#[tokio::test(flavor = "multi_thread")]
async fn a_push_does_not_wait_for_the_fetch_of_its_ref() {
  let fixture = fixture(true).await;
  let common_dir = git_ops::revs::git_common_dir(fixture.repo.git_executor(), fixture.repo.path_str()).unwrap();
  let (_fetching, claimed) = repository_model::ref_claims::claim_free_refs(std::path::Path::new(&common_dir), &names(&["test/virtual/beta"]));
  assert_eq!(claimed.len(), 1, "the fetch holds beta");
  let outcome = fixture.execute(&alone("beta", None), Vec::new()).await.unwrap();
  assert!(
    outcome.effects.iter().all(|record| record.status == EffectStatus::Done),
    "pushed while the fetch holds beta: {outcome:?}"
  );
  assert_eq!(
    fixture.repo.rev_parse("refs/remotes/origin/test/virtual/beta").ok(),
    fixture.repo.rev_parse("test/virtual/beta").ok()
  );
}

/// The same push twice side by side is one push (the second joins the first); another push of the same ref, clicked
/// while the first one runs, waits for it (`Queued` behind it, here behind the repository lock the test holds) and is
/// decided again on what it left: the remote has the branch, so it pushes nothing, and no `plan_changed` refuses it
#[tokio::test(flavor = "multi_thread")]
async fn a_push_queued_behind_a_push_of_its_ref_is_decided_again_on_what_that_one_left() {
  let fixture = fixture(true).await;
  let held = fixture.lock();
  let push = alone("alpha", None);
  let forced = Push { force: true, ..push.clone() };
  let (pushes, forces) = (Intent::Push(push.clone()), Intent::Push(forced.clone()));
  // the forced push is clicked once the push waits for the lock and the second click joined it: the registry admits the
  // requests in the order of their clicks, which the order their plans happen to end in is not
  let forced_later = async {
    let joined = |operation: &RunningOperation| operation.intent == pushes && operation.joined == 1 && matches!(operation.step, OperationStep::WaitingForLock { .. });
    fixture.until(|operations| operations.iter().any(joined)).await;
    fixture.execute(&forced, Vec::new()).await
  };
  let release = async {
    let operations = fixture.until_queued().await;
    assert_eq!(operations.len(), 2, "the second click joined the first, the forced push waits: {operations:?}");
    let op_of = |intent: &Intent| operations.iter().find(|operation| operation.intent == *intent);
    assert_eq!(
      op_of(&forces).map(|operation| &operation.step),
      op_of(&pushes).map(|operation| OperationStep::Queued { behind: operation.id.clone() }).as_ref(),
      "the forced push waits behind the push: {operations:?}"
    );
    drop(held);
  };
  let (first, again, queued, ()) = Box::pin(tokio::time::timeout(Duration::from_mins(1), async {
    tokio::join!(fixture.execute(&push, Vec::new()), fixture.execute(&push, Vec::new()), forced_later, release)
  }))
  .await
  .unwrap();
  let (first, again, queued) = (first.unwrap(), again.unwrap(), queued.unwrap());
  assert_eq!(first.op, again.op, "one push");
  assert_eq!(first.effects.len(), 1);
  assert_eq!(queued.effects, Vec::new(), "the remote had the branch already: {queued:?}");
  assert_eq!(fixture.remote_branches(), "refs/heads/test/virtual/alpha");
}

/// A push whose facts changed between its plan and its click (another plan than the one the click accepted, no wait
/// between them) pushes nothing, and says so in the words of the push: what the user asked, and to push again
#[tokio::test(flavor = "multi_thread")]
async fn a_push_on_a_plan_that_changed_under_the_click_is_refused_in_the_words_of_the_push() {
  let fixture = fixture(true).await;
  let accepted = Accepted {
    fingerprint: domain_types::operation::Fingerprint("another plan".to_string()),
    confirmations: Vec::new(),
  };
  let refused = execute_push(&fixture.registry, &fixture.key, alone("beta", None), accepted, &OFFLINE, Arc::new(NoEvents))
    .await
    .unwrap_err();
  assert_eq!(
    (refused.code, refused.message.as_str()),
    (
      ErrorCode::PlanChanged,
      "What the push of beta was decided on changed before it began; nothing was done: push again"
    )
  );
  assert_eq!(fixture.remote_branches(), "", "nothing was pushed");
}

/// A push leases on the remote head the row showed, also when the remote-tracking ref says another one (a push from a
/// terminal, a fetch the session has not synced yet): no witness refuses it before the push, the remote refuses the
/// lease, the push fetches what it has and goes again over it, once, as nothing of it is lost
#[tokio::test(flavor = "multi_thread")]
async fn a_push_over_a_remote_head_the_row_no_longer_shows_leases_on_it_and_goes_again_over_the_remote() {
  let fixture = fixture(true).await;
  let push = alone("alpha", Some("0000000000000000000000000000000000000001".to_string()));
  let outcome = fixture.execute(&push, Vec::new()).await;
  assert_done(&outcome);
  let OperationResult::Push(result) = outcome.unwrap().result else {
    panic!("no push result")
  };
  assert_eq!(result.pushed_over.len(), 1, "it went again over the remote it found");
  assert_eq!(fixture.remote_branches(), "refs/heads/test/virtual/alpha");
}

/// The fixture with the unapplied branch `old` at the tip of alpha, synced
async fn with_unapplied_old() -> Fixture {
  let fixture = fixture(false).await;
  let tip = fixture.repo.rev_parse("test/virtual/alpha").unwrap();
  fixture.repo.git(&["update-ref", "refs/heads/test/unapplied/old", &tip]);
  fixture.registry.sessions().sync(&fixture.key, SyncReason::Manual).wait().await.unwrap();
  fixture
}

/// The push of an unapplied branch is an intent too: under its own name, no robot read, nothing to retarget
#[tokio::test(flavor = "multi_thread")]
async fn a_push_of_an_unapplied_branch_is_planned_and_run_by_the_engine() {
  let fixture = with_unapplied_old().await;
  let push = Push {
    scope: PushScope::Unapplied,
    ..alone("old", None)
  };
  let plan = fixture.plan(&push).await;
  assert_eq!(
    plan.effects,
    [PlannedEffect::Push {
      branches: vec!["old".to_string()],
      force: false
    }]
  );
  let outcome = fixture.execute(&push, Vec::new()).await.unwrap();
  assert_eq!(outcome.effects[0].status, EffectStatus::Done, "{outcome:?}");
  assert_eq!(fixture.remote_branches(), "refs/heads/test/unapplied/old");
}

/// The push of `name` with `scope`
fn scoped(name: &str, scope: PushScope) -> Push {
  Push { scope, ..alone(name, None) }
}

/// The push effect of a plan: the branches it sends, root first, and whether it forces
fn pushed_by(plan: &Plan) -> Option<(Vec<String>, bool)> {
  plan.effects.iter().find_map(|effect| match effect {
    PlannedEffect::Push { branches, force } => Some((branches.clone(), *force)),
    _ => None,
  })
}

fn names(names: &[&str]) -> Vec<String> {
  names.iter().map(ToString::to_string).collect()
}

impl Fixture {
  /// A commit of someone else on the remote branch of `branch`, fetched, and the session synced on it: the push of the
  /// branch drops it
  async fn someone_else_on(&self, branch: &str) {
    let full = format!("refs/heads/test/virtual/{branch}");
    let remote = self.remote_tip(branch);
    let tree = self.repo.git(&["rev-parse", &format!("{full}^{{tree}}")]);
    let theirs = self.repo.git(&["--git-dir", ".git/origin.git", "commit-tree", &tree, "-p", &remote, "-m", "Someone else"]);
    self.repo.git(&["--git-dir", ".git/origin.git", "update-ref", &full, &theirs]);
    self.repo.git(&["fetch", "-q", "origin"]);
    self.registry.sessions().sync(&self.key, SyncReason::Manual).wait().await.unwrap();
  }
}

/// Push Stack of a stacked branch, the push of its button, is one atomic push of the branches it is built on that have
/// work, root first, then the branch: it tells the session what it left and the event of the pushes of the branch, and
/// then has nothing left to push; Push with Children of the root has nothing left either
#[tokio::test(flavor = "multi_thread")]
async fn a_push_of_a_stack_is_one_push_of_the_branches_it_covers() {
  let fixture = fixture(true).await;
  let push = scoped("beta", PushScope::WithAncestors);
  let plan = fixture.plan(&push).await;
  assert_eq!((pushed_by(&plan), plan.confirmations.as_slice()), (Some((names(&["alpha", "beta"]), false)), &[][..]));
  let outcome = fixture.execute(&push, Vec::new()).await.unwrap();
  assert_eq!((outcome.effects.len(), &outcome.effects[0].status), (1, &EffectStatus::Done), "{outcome:?}");
  assert_eq!(outcome.news_key, Some(NewsKey::Push { branch: "beta".to_string() }));
  assert!(outcome.version_after.is_some(), "the session has the remote statuses it left");
  assert_eq!(fixture.remote_branches(), "refs/heads/test/virtual/alpha\nrefs/heads/test/virtual/beta");
  assert_eq!(fixture.plan(&push).await.effects, Vec::new(), "nothing left to push");
  assert_eq!(fixture.plan(&scoped("alpha", PushScope::WithChildren)).await.effects, Vec::new());
}

impl Fixture {
  /// Someone's commit on `master` of the bare origin, fetched, and the branch rebased onto it as Update Project does,
  /// then the session synced: the virtual branches are rebuilt on the newer baseline, their remote branches have the
  /// same commits on the older one
  async fn rebuild_on_a_newer_baseline(&self) {
    let origin = ["--git-dir", ".git/origin.git"];
    let master = self.repo.git(&[&origin[..], &["rev-parse", "refs/heads/master"]].concat());
    let tree = format!("{master}^{{tree}}");
    let upstream = self.repo.git(&[&origin[..], &["commit-tree", &tree, "-p", &master, "-m", "Upstream change"]].concat());
    self.repo.git(&[&origin[..], &["update-ref", "refs/heads/master", &upstream]].concat());
    self.repo.git(&["fetch", "-q", "origin"]);
    self.repo.git(&["rebase", "-q", "origin/master"]);
    self.registry.sessions().sync(&self.key, SyncReason::Manual).wait().await.unwrap();
  }
}

/// Push Rebased Branch: alpha and beta pushed, then rebuilt on a newer baseline. The push of the button has nothing to
/// send, they are up to date by content; with the user's consent (`Push::rebased`) Push Stack of beta sends both, root
/// first, each leased on its remote head, asking nothing and forcing no drop, and then nothing is left to push
#[tokio::test(flavor = "multi_thread")]
async fn a_rebased_push_sends_the_branches_only_rebuilt_on_a_newer_baseline_with_a_lease_and_without_a_question() {
  let fixture = fixture(true).await;
  let stack = scoped("beta", PushScope::WithAncestors);
  fixture.execute(&stack, Vec::new()).await.unwrap();
  let pushed = [fixture.remote_tip("alpha"), fixture.remote_tip("beta")];
  fixture.rebuild_on_a_newer_baseline().await;
  assert_eq!(fixture.plan(&stack).await.effects, Vec::new(), "up to date by content: nothing without the consent");
  assert_eq!(fixture.plan(&alone("beta", Some(pushed[1].clone()))).await.effects, Vec::new());

  // leased on the remote head the row showed, as the page's push sends it
  let rebased = Push {
    rebased: true,
    expect_remote: Some(pushed[1].clone()),
    ..stack.clone()
  };
  let plan = fixture.plan(&rebased).await;
  assert_eq!(
    (pushed_by(&plan), plan.confirmations.as_slice(), plan.blockers.as_slice()),
    (Some((names(&["alpha", "beta"]), false)), &[][..], &[][..])
  );
  assert!(!plan.effects.iter().any(|effect| matches!(effect, PlannedEffect::Retarget { .. })));
  let outcome = fixture.execute(&rebased, Vec::new()).await.unwrap();
  assert_eq!((outcome.effects.len(), &outcome.effects[0].status), (1, &EffectStatus::Done), "{outcome:?}");
  for (branch, before) in ["alpha", "beta"].into_iter().zip(&pushed) {
    let tip = fixture.repo.rev_parse(&format!("test/virtual/{branch}")).unwrap();
    assert_eq!((branch, fixture.remote_tip(branch)), (branch, tip.clone()), "the copy on the current baseline");
    assert_ne!(&tip, before);
  }
  assert_eq!(fixture.plan(&rebased).await.effects, Vec::new(), "on the current baseline: nothing left");
  let tip = fixture.repo.rev_parse("test/virtual/beta").unwrap();
  let alone_rebased = Push {
    rebased: true,
    ..alone("beta", Some(tip))
  };
  assert_eq!(fixture.plan(&alone_rebased).await.effects, Vec::new());
}

/// An ancestor whose push drops remote commits is left to its own row by the push button, which pushes above it; Push
/// Stack, forced (its description named every drop), pushes it too and asks nothing; the branch itself asks first
/// (`ForcePushDrops`), as Push with Children of it does
#[tokio::test(flavor = "multi_thread")]
async fn a_push_of_a_stack_leaves_an_ancestor_that_asks_first_unless_forced() {
  let fixture = fixture(true).await;
  fixture.execute(&alone("alpha", None), Vec::new()).await.unwrap();
  fixture.someone_else_on("alpha").await;

  let button = fixture.plan(&scoped("beta", PushScope::WithAncestors)).await;
  assert_eq!((pushed_by(&button), button.confirmations.as_slice()), (Some((names(&["beta"]), false)), &[][..]));
  let forced = fixture
    .plan(&Push {
      force: true,
      ..scoped("beta", PushScope::WithAncestors)
    })
    .await;
  assert_eq!((pushed_by(&forced), forced.confirmations.as_slice()), (Some((names(&["alpha", "beta"]), true)), &[][..]));
  // the remote head the row of alpha shows: the push replaces it only while it is there
  let seen = fixture.repo.rev_parse("refs/remotes/origin/test/virtual/alpha").ok();
  let with_children = Push {
    expect_remote: seen,
    ..scoped("alpha", PushScope::WithChildren)
  };
  let children = fixture.plan(&with_children).await;
  assert_eq!(pushed_by(&children), Some((names(&["alpha", "beta"]), true)));
  assert_eq!(
    children.confirmations,
    [Confirmation::ForcePushDrops {
      branch: "alpha".to_string(),
      commits: 1
    }]
  );
  let outcome = fixture.execute(&with_children, children.confirmations.clone()).await.unwrap();
  assert_eq!(outcome.effects[0].status, EffectStatus::Done, "{outcome:?}");
  assert_eq!(
    fixture.remote_tip("alpha"),
    fixture.repo.rev_parse("test/virtual/alpha").unwrap(),
    "the push dropped the commit it asked about"
  );
}

/// Push with Children of a branch whose own push drops remote commits asks of that drop alone: a child whose push drops
/// remote commits too is left out unless forced. Run on the drop the user accepted, the intent as it was (what the Force
/// Push of the push button of the page runs), it sends the branch over its remote and leaves the commit of someone else
/// on the remote of the child, which nobody showed, where it is; forced, it would drop that one too
#[tokio::test(flavor = "multi_thread")]
async fn push_with_children_run_on_the_accepted_drop_leaves_a_child_that_drops_remote_commits_out() {
  let fixture = fixture(true).await;
  assert_done(&fixture.execute(&scoped("beta", PushScope::WithAncestors), Vec::new()).await);
  fixture.someone_else_on("alpha").await;
  fixture.someone_else_on("beta").await;
  let theirs = fixture.remote_tip("beta");
  let push = Push {
    expect_remote: fixture.repo.rev_parse("refs/remotes/origin/test/virtual/alpha").ok(),
    ..scoped("alpha", PushScope::WithChildren)
  };
  let plan = fixture.plan(&push).await;
  let shown = [Confirmation::ForcePushDrops {
    branch: "alpha".to_string(),
    commits: 1,
  }];
  assert_eq!((pushed_by(&plan), plan.confirmations.as_slice()), (Some((names(&["alpha"]), true)), &shown[..]));
  let forced = fixture.plan(&Push { force: true, ..push.clone() }).await;
  assert_eq!(pushed_by(&forced), Some((names(&["alpha", "beta"]), true)), "forced, the drop of beta nobody saw goes too");

  assert_done(&fixture.execute(&push, shown.to_vec()).await);
  assert_eq!(
    fixture.remote_tip("alpha"),
    fixture.repo.rev_parse("test/virtual/alpha").unwrap(),
    "the drop the user accepted"
  );
  assert_eq!(fixture.remote_tip("beta"), theirs, "the commit of someone else on the remote of beta stays");
}

/// A push of a stack leases its branch on the remote head its intent names and counts the drops it asks of on the head
/// the session has. A fetch brought a second commit of someone else after the first ask: on the head of the first press
/// the plan asks of both, and run with both accepted the remote refuses the lease, so nothing of the remote is lost; on
/// the head the session has, which the row shows (what the Force Push of the page runs the push again over), the same
/// accepted drop goes
#[tokio::test(flavor = "multi_thread")]
async fn a_push_of_a_stack_on_an_accepted_drop_goes_only_over_the_remote_head_its_drops_are_counted_on() {
  let fixture = fixture(true).await;
  assert_done(&fixture.execute(&scoped("beta", PushScope::WithAncestors), Vec::new()).await);
  let tracking = "refs/remotes/origin/test/virtual/alpha";
  let drops = |commits: u32| Confirmation::ForcePushDrops {
    branch: "alpha".to_string(),
    commits,
  };
  fixture.someone_else_on("alpha").await;
  let pressed = Push {
    expect_remote: fixture.repo.rev_parse(tracking).ok(),
    ..scoped("alpha", PushScope::WithChildren)
  };
  assert_eq!(fixture.plan(&pressed).await.confirmations, vec![drops(1)]);
  fixture.someone_else_on("alpha").await;
  let theirs = fixture.remote_tip("alpha");
  assert_eq!(fixture.plan(&pressed).await.confirmations, vec![drops(2)], "counted on the head the session has");

  fixture.assert_lease_rejected(&pressed, vec![drops(2)]).await;
  assert_eq!(fixture.remote_tip("alpha"), theirs, "the lease of the first press drops nothing");

  let shown = Push {
    expect_remote: Some(theirs),
    ..pressed
  };
  assert_done(&fixture.execute(&shown, vec![drops(2)]).await);
  assert_eq!(fixture.remote_tip("alpha"), fixture.repo.rev_parse("test/virtual/alpha").unwrap());
}

/// Push Up to Here pushes the branches the commit is built on that have work, whole, then its branch up to the commit:
/// the commits after it stay unpushed, and the status the push left counts them as the user's, as a sync does (the
/// author of the branch's commits). A commit no Push Up to Here is offered of (the remote has it, a sync rebuilt the
/// branch) has no plan, and a run of it pushes nothing
#[tokio::test(flavor = "multi_thread")]
async fn push_up_to_here_pushes_the_branch_up_to_the_commit_after_what_it_is_built_on() {
  let fixture = fixture(false).await;
  fixture.repo.create_commit("(alpha/beta) Beta, part 2", "beta-2.txt", "beta 2\n");
  fixture.registry.sessions().sync(&fixture.key, SyncReason::Manual).wait().await.unwrap();
  // the common answer, which the view sends as none: every commit the remote lacks offers it, after alpha
  let view = fixture.registry.sessions().get_snapshot(&fixture.key).await.unwrap();
  assert_eq!(view.pushes.get("beta").and_then(|push| push.up_to.clone()), None);
  let status = view.branches["beta"].remote.status.as_ref().unwrap();
  let unpushed = status.unpushed_commits.clone();
  assert_eq!((unpushed.len(), status.my_unpushed_count), (2, 2), "the user authored both");
  let first = unpushed[0].clone();
  let push = scoped("beta", PushScope::UpTo { commit: first.clone() });
  assert_eq!(pushed_by(&fixture.plan(&push).await), Some((names(&["alpha", "beta"]), false)));
  let outcome = fixture.execute(&push, Vec::new()).await.unwrap();
  assert_eq!(outcome.effects[0].status, EffectStatus::Done, "{outcome:?}");
  assert_eq!(fixture.remote_tip("beta"), first, "the branch up to the commit");
  assert_eq!(fixture.remote_tip("alpha"), fixture.repo.rev_parse("test/virtual/alpha").unwrap());
  let view = fixture.registry.sessions().get_snapshot(&fixture.key).await.unwrap();
  let left = view.branches["beta"].remote.status.as_ref().unwrap();
  assert_eq!(left.unpushed_commits, &unpushed[1..], "the commit after it stays unpushed");
  assert_eq!(left.my_unpushed_count, 1, "a commit of the user to push, not of someone else");

  assert!(prepare_push(fixture.registry.sessions(), &fixture.key, &push).await.is_none(), "the remote has it now");
  let accepted = Accepted {
    fingerprint: domain_types::operation::Fingerprint(String::new()),
    confirmations: Vec::new(),
  };
  let refused = execute_push(&fixture.registry, &fixture.key, push, accepted, &OFFLINE, Arc::new(NoEvents))
    .await
    .unwrap_err();
  assert_eq!(refused.code, ErrorCode::PlanChanged, "{refused:?}");
}

/// The stack branch of a whole stack that forks is pushed alone (the push a refused start of the whole stack offers),
/// and Push with Children of the root takes it along once it is on the remote; a stack that doesn't fork has none
#[tokio::test(flavor = "multi_thread")]
async fn the_stack_branch_of_a_whole_stack_is_pushed_alone_and_goes_along_once_on_the_remote() {
  let fixture = fixture(true).await;
  let whole = Push {
    subject: Subject::whole_stack("alpha"),
    ..alone("alpha", None)
  };
  let straight = fixture.plan(&whole).await;
  assert_eq!(straight.blockers, [Reason::NoStackBranch { root: "alpha".to_string() }]);

  fixture.repo.create_commit("(alpha/gamma) Gamma", "gamma.txt", "gamma\n");
  fixture.registry.sessions().sync(&fixture.key, SyncReason::Manual).wait().await.unwrap();
  let plan = fixture.plan(&whole).await;
  assert_eq!((pushed_by(&plan), plan.blockers.as_slice()), (Some((names(&["stack:alpha"]), false)), &[][..]));
  let outcome = fixture.execute(&whole, Vec::new()).await.unwrap();
  assert_eq!(outcome.effects[0].status, EffectStatus::Done, "{outcome:?}");
  assert_eq!(
    outcome.news_key,
    Some(NewsKey::Push {
      branch: "stack:alpha".to_string()
    })
  );
  assert_eq!(fixture.remote_branches(), "refs/heads/test/stack/alpha");

  // a new commit of a branch of it: Push with Children of the root sends the branches and the stack branch, last
  fixture.repo.create_commit("(alpha/gamma) Gamma, part 2", "gamma-2.txt", "gamma 2\n");
  fixture.registry.sessions().sync(&fixture.key, SyncReason::Manual).wait().await.unwrap();
  let children = scoped("alpha", PushScope::WithChildren);
  let plan = fixture.plan(&children).await;
  let (mut sent, force) = pushed_by(&plan).unwrap();
  // the root first and the stack branch last; the siblings in the order of the table, which the times of their commits
  // decide (the same second in a quick run)
  sent[1..3].sort();
  assert_eq!((sent, force), (names(&["alpha", "beta", "gamma", "stack:alpha"]), false));
  let outcome = fixture.execute(&children, Vec::new()).await.unwrap();
  assert_eq!(outcome.effects[0].status, EffectStatus::Done, "{outcome:?}");
  assert_eq!(fixture.plan(&whole).await.effects, Vec::new(), "the stack branch went along");
}

impl Fixture {
  /// The plan of `push` over `checked`, a Patronus view derived for another table with the robots as they are now, in
  /// place of the session's (`push_planned`, as a run checks the robots it asked)
  async fn plan_over(&self, push: &Push, checked: CheckedHolds) -> Plan {
    let (prefix, push) = (self.key.prefix.clone(), push.clone());
    let planned = self
      .registry
      .sessions()
      .read(&self.key, move |state, facts| {
        push_planned(state, facts, &prefix, &push, Some(&checked), ExpectRemote::OfIntent)
      })
      .await
      .flatten();
    planned.unwrap().plan
  }

  /// The original commits of `branch` as the table of the last sync has them
  async fn commits_of(&self, branch: &str) -> Vec<String> {
    let branch = branch.to_string();
    let commits = self.registry.sessions().read(&self.key, move |_, facts| {
      let table = facts.table.value()?;
      Some(table.branch(&branch)?.commits.iter().map(|commit| commit.id.clone()).collect::<Vec<_>>())
    });
    commits.await.flatten().unwrap()
  }

  /// The whole stack of alpha (beta and gamma on it) with its stack branch pushed: on the remote as it is
  async fn whole_stack_pushed(&self) {
    self.repo.create_commit("(alpha/gamma) Gamma", "gamma.txt", "gamma\n");
    self.registry.sessions().sync(&self.key, SyncReason::Manual).wait().await.unwrap();
    assert_done(&self.execute(&whole_stack_alone(), Vec::new()).await);
  }

  /// A commit of `branch` adding `file`, and the session synced on it
  async fn commit_on(&self, message: &str, file: &str) {
    self.repo.create_commit(message, file, &format!("{file}\n"));
    self.registry.sessions().sync(&self.key, SyncReason::Manual).wait().await.unwrap();
  }
}

/// The push of the stack branch of the whole stack of alpha alone
fn whole_stack_alone() -> Push {
  Push {
    subject: Subject::whole_stack("alpha"),
    ..alone("alpha", None)
  }
}

/// The robot `whole` of the whole stack of alpha with `status`
fn whole_robot(status: PatronusRobotStatus) -> PatronusRobot {
  PatronusRobot {
    finish_time: (status == PatronusRobotStatus::Success).then_some(20),
    ..stack_robot("whole", "alpha", status, "older")
  }
}

/// Whether the push of `plan` sends the stack branch of alpha
fn sends_stack_branch(plan: &Plan) -> bool {
  pushed_by(plan).is_some_and(|(sent, _)| sent.iter().any(|branch| branch == "stack:alpha"))
}

/// Push with Children of the root and the push of the stack branch alone decide what holds the stack branch of the
/// table and the robots as they are (`Holds::stack_hold`), never as a view of another table decided it: the view says
/// every branch of it landed, gamma has a commit since, and both push the stack branch; a view that says its own robot
/// runs, which ended since, holds nothing either; while that robot runs, it holds the stack branch
#[tokio::test(flavor = "multi_thread")]
async fn the_stack_branch_goes_by_the_branches_and_the_robots_as_they_are_whatever_a_view_of_another_table_held_it_by() {
  let fixture = fixture(true).await;
  fixture.whole_stack_pushed().await;
  let mut landed = Vec::new();
  for branch in ["alpha", "beta", "gamma"] {
    landed.push((branch, fixture.commits_of(branch).await));
  }
  fixture.commit_on("(alpha/gamma) Gamma, part 2", "gamma-2.txt").await;
  let children = scoped("alpha", PushScope::WithChildren);
  // a view of the table before the commit of gamma: the robot of the whole stack landed every branch of it
  let merged = || CheckedHolds {
    view: whole_stack_view("alpha", "whole", &landed, Some(stack_landed_by_own("alpha", "whole"))),
    robots: vec![whole_robot(PatronusRobotStatus::Success)],
  };
  assert!(sends_stack_branch(&fixture.plan_over(&children, merged()).await), "gamma has a commit since the view");
  let alone = fixture.plan_over(&whole_stack_alone(), merged()).await;
  assert_eq!((pushed_by(&alone), alone.blockers), (Some((names(&["stack:alpha"]), false)), Vec::new()));

  let running = stack_held("alpha", "whole");
  let held = |status| CheckedHolds {
    view: whole_stack_view("alpha", "whole", &[], Some(running.clone())),
    robots: vec![whole_robot(status)],
  };
  assert!(
    sends_stack_branch(&fixture.plan_over(&children, held(PatronusRobotStatus::Failure)).await),
    "its robot ended since the view"
  );
  assert_eq!(fixture.plan_over(&whole_stack_alone(), held(PatronusRobotStatus::Failure)).await.blockers, Vec::new());
  assert!(
    !sends_stack_branch(&fixture.plan_over(&children, held(PatronusRobotStatus::Running)).await),
    "its robot runs"
  );
  assert_eq!(fixture.plan_over(&whole_stack_alone(), held(PatronusRobotStatus::Running)).await.blockers, [running]);
}

/// A branch parked since the view keeps the stack branch that holds its commits local
/// (openspec/specs/branch/parked-branches/spec.md): Push with Children of the root pushes the branches with work (alpha
/// and beta are on no remote of their own) without it, and the push of the stack branch alone pushes nothing, whatever
/// the view of the table before the park held it by
#[tokio::test(flavor = "multi_thread")]
async fn a_member_parked_since_the_view_keeps_the_stack_branch_local() {
  use history_rewrite::parked::{ParkLine, park_core};

  let fixture = fixture(true).await;
  fixture.whole_stack_pushed().await;
  let before_the_park = || CheckedHolds {
    view: whole_stack_view("alpha", "whole", &[], None),
    robots: Vec::new(),
  };
  fixture.commit_on("(alpha/beta) Beta, part 2", "beta-2.txt").await;
  let children = scoped("alpha", PushScope::WithChildren);
  assert!(sends_stack_branch(&fixture.plan_over(&children, before_the_park()).await), "nothing parked yet");
  let line = ParkLine { branch: "gamma", note: "waits" };
  tokio::task::block_in_place(|| park_core(&GitCommandExecutor::new(), fixture.repo.path_str(), &[line], &RewriteOptions::default())).unwrap();
  fixture.registry.sessions().sync(&fixture.key, SyncReason::Manual).wait().await.unwrap();
  let plan = fixture.plan_over(&children, before_the_park()).await;
  assert_eq!(pushed_by(&plan), Some((names(&["alpha", "beta"]), false)), "the branches with work, not the parked one");
  let alone = fixture.plan_over(&whole_stack_alone(), before_the_park()).await;
  assert_eq!(
    (pushed_by(&alone), alone.blockers),
    (
      None,
      vec![Reason::StackParked {
        root: "alpha".to_string(),
        member: "gamma".to_string(),
      }]
    )
  );
}

impl Fixture {
  /// A commit of Ann, who authored none of the commits of the fixture, adding `file`, and the session synced on it
  async fn ann_commits(&self, message: &str, file: &str) {
    std::fs::write(self.repo.path().join(file), format!("{file}\n")).unwrap();
    self.repo.git(&["add", "--", file]);
    self
      .repo
      .commit_with(&["-m", message], &[("GIT_AUTHOR_NAME", "Ann"), ("GIT_AUTHOR_EMAIL", "ann@example.com")]);
    self.registry.sessions().sync(&self.key, SyncReason::Manual).wait().await.unwrap();
  }
}

/// The remote status a push of the stack branch of a whole stack leaves counts the commits of the author of its
/// members as the user's, as the sync does (`StackBranchUpdate::my_email`), not those of the author of its root: refused
/// because someone else's commit is on its remote, the push leaves the status the next sync computes
#[tokio::test(flavor = "multi_thread")]
async fn a_push_of_a_stack_branch_counts_the_commits_of_its_members_author_as_the_sync_does() {
  let fixture = fixture(true).await;
  // alpha and beta are the fixture's; gamma, a second child of alpha, and the second commit of beta Ann's: she is the
  // author of the stack, not of its root
  fixture.ann_commits("(alpha/gamma) Gamma", "gamma.txt").await;
  fixture.ann_commits("(alpha/gamma) Gamma, part 2", "gamma-2.txt").await;
  fixture.ann_commits("(alpha/beta) Beta, part 2", "beta-2.txt").await;
  let whole = Push {
    subject: Subject::whole_stack("alpha"),
    ..alone("alpha", None)
  };
  assert_done(&fixture.execute(&whole, Vec::new()).await);
  let stack = "refs/heads/test/stack/alpha";
  let pushed = fixture.repo.git(&["--git-dir", ".git/origin.git", "rev-parse", stack]);
  fixture.ann_commits("(alpha/gamma) Gamma, part 3", "gamma-3.txt").await;
  // someone else's commit on the remote stack branch, which the session has not fetched: the remote refuses the lease
  let tree = fixture.repo.git(&["rev-parse", &format!("{pushed}^{{tree}}")]);
  let theirs = fixture
    .repo
    .git(&["--git-dir", ".git/origin.git", "commit-tree", &tree, "-p", &pushed, "-m", "Someone else"]);
  fixture.repo.git(&["--git-dir", ".git/origin.git", "update-ref", stack, &theirs]);

  let refused = Push {
    expect_remote: Some(pushed),
    ..whole
  };
  let plan = fixture.plan(&refused).await;
  fixture.assert_lease_rejected(&refused, plan.confirmations).await;
  let status = |view: &domain_types::session::RepositoryView| {
    let remote = view.stacks["alpha"].remote.clone().unwrap();
    (remote.unpushed_commits, remote.my_unpushed_count)
  };
  let left = status(&fixture.registry.sessions().get_snapshot(&fixture.key).await.unwrap());
  assert_eq!(left.1, 1, "the commit of Ann the remote lacks is the user's: {left:?}");
  fixture.registry.sessions().sync(&fixture.key, SyncReason::Manual).wait().await.unwrap();
  assert_eq!(status(&fixture.registry.sessions().get_snapshot(&fixture.key).await.unwrap()), left);
}

/// Where a held push tells it holds (`held`): its first progress, the network push after the lock, waits until the
/// sender of `released` sends or drops
struct HeldPush {
  released: std::sync::Mutex<Option<mpsc::Receiver<()>>>,
  holds: tokio::sync::mpsc::UnboundedSender<&'static str>,
}

impl EventSink for HeldPush {
  fn send(&self, event: OperationEvent) {
    if !matches!(event, OperationEvent::Progress { .. }) {
      return;
    }
    let released = self.released.lock().unwrap().take();
    if let Some(released) = released {
      self.holds.send("pushes").unwrap();
      // an error is a dropped sender (a failed step of the test), which ends the hold as well
      let _released = released.recv_timeout(Duration::from_mins(1));
    }
  }
}

impl Fixture {
  /// `push` held in its network push, after the lock, until the sender it answers sends or drops; the receiver hears
  /// "pushes" once it holds
  fn held(
    &self,
    push: Push,
  ) -> (
    impl Future<Output = Result<Outcome, ApiError>>,
    tokio::sync::mpsc::UnboundedReceiver<&'static str>,
    mpsc::Sender<()>,
  ) {
    let (holds, heard) = tokio::sync::mpsc::unbounded_channel();
    let (release, released) = mpsc::channel::<()>();
    let sink = Arc::new(HeldPush {
      released: std::sync::Mutex::new(Some(released)),
      holds,
    });
    (async move { self.execute_on(&push, Vec::new(), &OFFLINE, sink).await }, heard, release)
  }
}

/// The outcome pushed everything it planned
pub(crate) fn assert_done(outcome: &Result<Outcome, ApiError>) {
  let statuses: Option<Vec<&EffectStatus>> = outcome.as_ref().ok().map(|outcome| outcome.effects.iter().map(|record| &record.status).collect());
  assert_eq!(statuses, Some(vec![&EffectStatus::Done]), "{outcome:?}");
}

/// The push of a stack runs the git processes of a run of the engine and of the core push, and nothing more: the
/// common dir of the lock (`rev-parse`) and the size limit (`config`) of the start, the cheap witness and the freeze
/// under the lock (`for-each-ref` of the tips and the leases), the size check (`log`, `cat-file`), one `push` and the
/// check of its remote-tracking refs (`for-each-ref`), the remote statuses after it (`for-each-ref`, `reflog`); no robot is asked off Patronus. Before the first sync it has no
/// plan
#[tokio::test(flavor = "multi_thread")]
async fn a_push_of_a_stack_runs_the_processes_of_the_core_push() {
  let unsynced = fixture(false).await;
  assert!(
    prepare_push(unsynced.registry.sessions(), &unsynced.key, &scoped("beta", PushScope::WithAncestors))
      .await
      .is_none()
  );

  let fixture = fixture(true).await;
  let git = GitCommandExecutor::new().with_process_stats("test");
  fixture.push_stack_with(git.clone()).await;
  assert_eq!(
    git.process_stats().unwrap().counts(),
    PROCESSES_OF_A_STACK_PUSH.map(|(name, count)| (name.to_string(), count))
  );
  assert_eq!(fixture.operations().await, Vec::new());
  assert_eq!(fixture.remote_branches(), "refs/heads/test/virtual/alpha\nrefs/heads/test/virtual/beta");
}

/// The processes of `a_push_of_a_stack_runs_the_processes_of_the_core_push`
const PROCESSES_OF_A_STACK_PUSH: [(&str, u32); 7] = [
  ("cat-file", 1),
  ("config", 1),
  ("for-each-ref", 4),
  ("log", 1),
  ("push", 1),
  ("reflog", 1),
  ("rev-parse", 1),
];

impl Fixture {
  /// The push of `beta` with what it is built on, run by the engine with `git`: everything it planned pushed
  async fn push_stack_with(&self, git: GitCommandExecutor) {
    let services = Counted { git };
    let outcome = self.execute_on(&scoped("beta", PushScope::WithAncestors), Vec::new(), &services, Arc::new(NoEvents)).await;
    assert_done(&outcome);
  }
}

/// `OFFLINE` with the git of the test: what the run of the engine starts is counted
struct Counted {
  git: GitCommandExecutor,
}

impl ServiceHost for Counted {
  fn git(&self) -> GitCommandExecutor {
    self.git.clone()
  }

  fn patronus(&self, key: &SessionKey) -> Result<Arc<PatronusService>, ApiError> {
    OFFLINE.patronus(key)
  }

  fn github(&self, key: &SessionKey) -> Result<Arc<GitHubService>, ApiError> {
    OFFLINE.github(key)
  }

  fn patronus_repository<'a>(&'a self, key: &'a SessionKey) -> Read<'a, Result<Option<PatronusRepository>, ApiError>> {
    OFFLINE.patronus_repository(key)
  }

  fn github_repository<'a>(&'a self, key: &'a SessionKey) -> Read<'a, Result<Option<GitHubRepository>, ApiError>> {
    OFFLINE.github_repository(key)
  }

  fn new_api(&self, key: &SessionKey) -> bool {
    OFFLINE.new_api(key)
  }

  fn object_cache<'a>(&'a self, key: &'a SessionKey) -> Read<'a, ObjectCache> {
    OFFLINE.object_cache(key)
  }

  fn api_error(&self, error: anyhow::Error) -> ApiError {
    OFFLINE.api_error(error)
  }

  fn fetch_moved_remotes<'a>(&'a self, key: &'a SessionKey, asks: Vec<MovedRemoteAsk>) -> Read<'a, ()> {
    OFFLINE.fetch_moved_remotes(key, asks)
  }

  fn config_git(&self, _key: &SessionKey) -> GitCommandExecutor {
    self.git.clone()
  }
}

/// Whether the first operation waits for the lock that the agent's push of `Fixture::lock` holds, named in its step as
/// its record names it, so every window says whom it waits for
pub(crate) fn waits_for_the_agent(operations: &[RunningOperation]) -> bool {
  operations.first().is_some_and(|operation| match &operation.step {
    OperationStep::WaitingForLock {
      holder: Some(LockHolderInfo { tool, command, pid, .. }),
    } => (*tool, command.as_str(), *pid) == (HolderTool::Bd, AGENT_PUSH, std::process::id()),
    _ => false,
  })
}

/// Another process that holds the repository lock (an agent's `brd push`) keeps the push waiting as long as it lives:
/// the view shows it waiting for the lock with the holder its record names, and nothing is pushed; once the holder
/// released the lock, the push goes. Stop Waiting (`Registry::cancel`) ends such a wait instead: nothing pushed, the
/// lock still the holder's
#[tokio::test(flavor = "multi_thread")]
async fn a_push_waits_while_the_holder_of_the_lock_lives_and_stops_when_told() {
  let fixture = fixture(true).await;
  let held = fixture.lock();
  let waiting = waits_for_the_agent;
  let push = scoped("beta", PushScope::WithAncestors);
  let holder = async {
    fixture.until(waiting).await;
    assert_eq!(fixture.remote_branches(), "");
    drop(held);
  };
  let (pushed, ()) = tokio::time::timeout(Duration::from_mins(1), async { tokio::join!(fixture.execute(&push, Vec::new()), holder) })
    .await
    .unwrap();
  assert_done(&pushed);
  assert_eq!(fixture.remote_branches(), "refs/heads/test/virtual/alpha\nrefs/heads/test/virtual/beta");

  let fixture = fixture_again(fixture).await;
  let held = fixture.lock();
  let stop = async {
    let [operation] = fixture.until(waiting).await.try_into().unwrap();
    assert!(fixture.registry.cancel(&operation.id));
  };
  let alpha = alone("alpha", None);
  let (stopped, ()) = tokio::time::timeout(Duration::from_mins(1), async { tokio::join!(fixture.execute(&alpha, Vec::new()), stop) })
    .await
    .unwrap();
  assert_eq!(stopped.map_err(|error| error.code), Err(ErrorCode::Canceled));
  assert_eq!(fixture.remote_branches(), "");
  drop(held);
}

/// A fresh repository of `fixture`'s shape, synced
async fn fixture_again(previous: Fixture) -> Fixture {
  drop(previous);
  fixture(true).await
}

/// Pushes again over the new remote tip when the remote has no commits the branch lacks: nothing is lost. The remote
/// branch of `alpha` was deleted since the row showed it: the lease on the head the user saw is refused, the push fetches
/// it and goes again, once, the same commit it froze under the lock, leased on what the remote has now, and says what it
/// went over (`pushed_over`). Someone's commit on the remote instead is told, never pushed over. The record of each push
/// says what the remote was as the push found it, which its toast and its Activity entry word: the status the session
/// showed, the one it went over once more, what the remote has now
#[tokio::test(flavor = "multi_thread")]
async fn pushes_again_over_a_moved_remote_only_when_the_remote_has_no_commits_the_branch_lacks() {
  let fixture = fixture(true).await;
  let found = |outcome: &Outcome| -> Vec<Option<(bool, PushAction, usize, u32)>> {
    let status = |status: &RemoteStatusUpdate| (status.remote_exists, status.action, status.unpushed_commits.len(), status.commits_behind);
    outcome.effects[0].remote.iter().map(|remote| remote.as_ref().map(status)).collect()
  };
  let first = fixture.execute(&alone("alpha", None), Vec::new()).await;
  assert_done(&first);
  assert_eq!(found(first.as_ref().unwrap()), [Some((false, PushAction::Create, 1, 0))], "the status the session showed");
  let alpha = "refs/heads/test/virtual/alpha";
  let seen = fixture.remote_tip("alpha");
  fixture.repo.git(&["--git-dir", ".git/origin.git", "update-ref", "-d", alpha]);
  let local_tip = fixture.repo.git(&["rev-parse", alpha]);
  // a rewrite of alpha since: the push has work, leased on the head the row shows
  fixture.repo.create_commit("(alpha) Alpha, part 2", "alpha-2.txt", "alpha 2\n");
  fixture.registry.sessions().sync(&fixture.key, SyncReason::Manual).wait().await.unwrap();
  let rebuilt = fixture.repo.git(&["rev-parse", alpha]);
  assert_ne!(rebuilt, local_tip);

  let outcome = fixture.execute(&alone("alpha", Some(seen)), Vec::new()).await;
  assert_done(&outcome);
  assert_eq!(
    found(outcome.as_ref().unwrap()),
    [Some((false, PushAction::Create, 2, 0))],
    "the status it went over once more"
  );
  let OperationResult::Push(result) = outcome.unwrap().result else {
    panic!("no push result")
  };
  assert_eq!(
    result.pushed_over.iter().map(|status| (status.remote_exists, status.action)).collect::<Vec<_>>(),
    [(false, PushAction::Create)],
    "the push went over the deleted remote branch"
  );
  assert_eq!(fixture.remote_tip("alpha"), rebuilt);

  // someone's commit on the remote branch: the push is told what the remote has, and pushes nothing over it
  let tree = fixture.repo.git(&["rev-parse", &format!("{alpha}^{{tree}}")]);
  let theirs = fixture
    .repo
    .git(&["--git-dir", ".git/origin.git", "commit-tree", &tree, "-p", &rebuilt, "-m", "Someone else"]);
  fixture.repo.git(&["--git-dir", ".git/origin.git", "update-ref", alpha, &theirs]);
  fixture.repo.create_commit("(alpha) Alpha, part 3", "alpha-3.txt", "alpha 3\n");
  fixture.registry.sessions().sync(&fixture.key, SyncReason::Manual).wait().await.unwrap();
  let refused = fixture.assert_lease_rejected(&alone("alpha", Some(rebuilt)), Vec::new()).await;
  assert_eq!(
    found(&refused),
    [Some((true, PushAction::Force { drops: true, replaces: false }, 1, 1))],
    "what the remote has now"
  );
  assert_eq!(fixture.remote_tip("alpha"), theirs, "nothing was pushed over it");
}

/// Two pushes of different branches run side by side: the registry admits each per ref it writes and the lock is held
/// only while a push is decided, so while the first one pushes (held in its network push) the second one decides,
/// pushes and ends before the first does
#[tokio::test(flavor = "multi_thread")]
async fn the_pushes_of_two_branches_run_side_by_side() {
  let fixture = fixture(true).await;
  let (first, mut holds, release) = fixture.held(alone("alpha", None));
  let second = async {
    assert_eq!(holds.recv().await, Some("pushes"));
    drop(fixture.lock());
    assert_done(&fixture.execute(&alone("beta", None), Vec::new()).await);
    release.send(()).unwrap();
  };
  let (first, ()) = Box::pin(tokio::time::timeout(Duration::from_mins(1), async { tokio::join!(first, second) })).await.unwrap();
  assert_done(&first);
  assert_eq!(fixture.remote_branches(), "refs/heads/test/virtual/alpha\nrefs/heads/test/virtual/beta");
}

/// A push of a ref another push writes (Push Stack while the push of its root runs) waits for it in the registry
/// (`Queued` behind it), is decided again on what it left (the root is on the remote: only the branch built on it goes),
/// and pushes it; a second click of the same push joins it
#[tokio::test(flavor = "multi_thread")]
async fn the_pushes_of_one_ref_wait_for_each_other_and_both_push() {
  let fixture = fixture(true).await;
  let (first, mut holds, release) = fixture.held(alone("alpha", None));
  let (stack_push, again_push) = (scoped("beta", PushScope::WithAncestors), alone("alpha", None));
  let pushes_alpha = Intent::Push(again_push.clone());
  let stack = async {
    assert_eq!(holds.recv().await, Some("pushes"));
    tokio::join!(fixture.execute(&stack_push, Vec::new()), fixture.execute(&again_push, Vec::new()))
  };
  // the first push sends once the push of the stack waits behind it and the second click joined it
  let wait = async {
    let operations = fixture
      .until(|operations| {
        operations.iter().any(|operation| matches!(operation.step, OperationStep::Queued { .. }))
          && operations.iter().any(|operation| operation.intent == pushes_alpha && operation.joined == 1)
      })
      .await;
    assert_eq!(operations.len(), 2, "the push of the stack waits, the second click joined: {operations:?}");
    release.send(()).unwrap();
  };
  let (first, (stack, again), ()) = Box::pin(tokio::time::timeout(Duration::from_mins(1), async { tokio::join!(first, stack, wait) }))
    .await
    .unwrap();
  assert_done(&first);
  assert_eq!(
    first.as_ref().map(|outcome| outcome.op.clone()).ok(),
    again.as_ref().map(|outcome| outcome.op.clone()).ok(),
    "one push"
  );
  assert_done(&stack);
  assert_eq!(fixture.remote_branches(), "refs/heads/test/virtual/alpha\nrefs/heads/test/virtual/beta");
}

/// A push holds no lock while it sends (C1): held in its network push, the push of another branch, a squash of the
/// user's history (a rewrite under the lock with `RewriteOptions::default()`, which a held lock would refuse) and a sync
/// of the session that rebuilds the branch all finish; released, the push sends the commit it froze under the lock, not
/// the one the sync built since
#[tokio::test(flavor = "multi_thread")]
async fn a_push_that_sends_holds_no_lock_and_sends_the_commit_it_froze() {
  let fixture = fixture(true).await;
  let frozen = fixture.repo.rev_parse("test/virtual/alpha").unwrap();
  let (first, mut holds, release) = fixture.held(alone("alpha", None));
  let others = async {
    assert_eq!(holds.recv().await, Some("pushes"));
    assert_done(&fixture.execute(&alone("beta", None), Vec::new()).await);
    let params = SquashCommitsParams {
      repository_path: fixture.repo.path_str().to_string(),
      commit_ids: vec![fixture.repo.rev_parse("HEAD~1").unwrap(), fixture.repo.rev_parse("HEAD").unwrap()],
      message: "(alpha) Alpha and beta".to_string(),
    };
    tokio::task::block_in_place(|| squash_commits_core(&GitCommandExecutor::new(), &params, &RewriteOptions::default())).unwrap();
    fixture.registry.sessions().sync(&fixture.key, SyncReason::Manual).wait().await.unwrap();
    assert_ne!(fixture.repo.rev_parse("test/virtual/alpha").unwrap(), frozen, "the sync rebuilt alpha meanwhile");
    release.send(()).unwrap();
  };
  let (first, ()) = Box::pin(tokio::time::timeout(Duration::from_mins(1), async { tokio::join!(first, others) })).await.unwrap();
  assert_done(&first);
  assert_eq!(fixture.remote_tip("alpha"), frozen);
}

/// What a push runs under the repository lock (C1): only the full witness and the freeze of its commits and leases, one
/// `for-each-ref`; the size check, the network push and the remote statuses after it (docs/design/git-operations.md,
/// "Lock spans")
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn a_push_locks_only_the_witness_and_the_freeze() {
  let fixture = fixture(true).await;
  let span = test_utils::lock_span::LockSpan::new(&fixture.repo.path().join(".git"));
  fixture.push_stack_with(span.executor().clone()).await;
  span.assert_span(&["for-each-ref"], &["push"]);
}

/// A host on Space with a fake Patronus, signed in
pub(crate) async fn patronus_host() -> (Arc<patronus::fake_patronus::FakePatronus>, Services) {
  let (fake, client) = start_fake().await;
  let service = PatronusService::new(client, |_| {
    TokenLookup::Found(Token {
      value: "t".to_string(),
      stamp: TokenStamp::Env,
    })
  });
  let services = Services {
    patronus: Some(Arc::new(service)),
    github: None,
  };
  (fake, services)
}

/// The push of an unapplied branch reads no robots (C3): no Safe Push runs on one. The push of a virtual branch reads
/// one full list, before the lock
#[tokio::test(flavor = "multi_thread")]
async fn the_push_of_an_unapplied_branch_reads_no_robots() {
  let fixture = with_unapplied_old().await;
  let (fake, patronus_host) = patronus_host().await;
  let unapplied = Push {
    scope: PushScope::Unapplied,
    ..alone("old", None)
  };
  assert_done(&fixture.execute_on(&unapplied, Vec::new(), &patronus_host, Arc::new(NoEvents)).await);
  assert_eq!(fake.list_calls.load(Ordering::SeqCst), 0);
  assert_done(&fixture.execute_on(&alone("alpha", None), Vec::new(), &patronus_host, Arc::new(NoEvents)).await);
  assert_eq!(fake.list_calls.load(Ordering::SeqCst), 1);
}

/// `auth` of `sources` built on `root`
fn on_root(sources: &mut crate::robot::robot_test::Sources) {
  sources.table.branches[0].stack = Some(domain_types::stack::BranchStack {
    declared_parent: Some("root".to_owned()),
    effective_base: Some("root".to_owned()),
    ..domain_types::stack::BranchStack::default()
  });
}

/// A push of a layer of a stack of GitHub links the stack while it is out of line with its chain (`LinkStack`, after the
/// push, over the open pull requests of the chain), nothing while it is in line; a layer GitHub moved onto the target
/// after the layers below it merged waits for Update Project (`LayerRebased`) while the branch is still built on them
#[test]
fn a_push_of_a_layer_links_its_stack_and_one_github_moved_waits_for_the_update() {
  use crate::robot::robot_test::Sources;
  use domain_types::pull_request::{PullRequest, PullRequestStackEntry};
  use domain_types::reason::Reason;
  use domain_types::repository_view::RestartAction;
  use domain_types::session::GitHubLayer;
  let mut sources = Sources::new(Some("older"), false, Vec::new(), RestartAction::Restart);
  on_root(&mut sources);
  let chain = vec!["root".to_owned(), "auth".to_owned()];
  sources.github_layers.insert(
    "auth".to_owned(),
    GitHubLayer {
      chain: chain.clone(),
      parent: Some("root".to_owned()),
      creates: Vec::new(),
    },
  );
  let pull_request = |branch: &str, number: u32, base: &str| PullRequest {
    head_ref_name: format!("user/virtual/{branch}"),
    base_ref_name: base.to_owned(),
    ..domain_types::fixtures::pull_request(branch, number)
  };
  sources.pull_requests.pull_requests.insert("root".to_owned(), pull_request("root", 5, "master"));
  sources.pull_requests.pull_requests.insert("auth".to_owned(), pull_request("auth", 7, "user/virtual/root"));
  let push = PlannedEffect::Push {
    branches: vec!["auth".to_owned()],
    force: false,
  };
  // a plan whose one effect is the push of auth: a creation's, its effects replaced
  let base = {
    use crate::pull_request::pull_request_test::{create, created, pushes};
    created(&Sources::new(Some("older"), true, Vec::new(), RestartAction::Restart), pushes(&[], None), &create(false))
  };
  let planned = || {
    let mut planned = base.clone();
    planned.plan.effects = vec![push.clone()];
    planned
  };
  let linked = sources.with(|sources| super::linking_stacks(sources, planned()));
  assert_eq!(linked.plan.effects, [push.clone(), PlannedEffect::LinkStack { chain, join: false }]);
  assert_eq!(linked.stack_pull_requests.keys().collect::<Vec<_>>(), ["auth", "root"]);

  let entry = |position| PullRequestStackEntry {
    number: 4,
    base_ref_name: "master".to_owned(),
    size: 2,
    position,
  };
  for (branch, position) in [("root", 1), ("auth", 2)] {
    sources.pull_requests.pull_requests.get_mut(branch).unwrap().stack = Some(entry(position));
  }
  let in_line = sources.with(|sources| super::linking_stacks(sources, planned()));
  assert_eq!((in_line.plan.effects, in_line.plan.blockers), (vec![push.clone()], Vec::new()));

  // the layer below merged: GitHub moved auth's #7 onto master, and auth is still built on root
  sources.pull_requests.pull_requests.remove("root");
  sources.pull_requests.pull_requests.get_mut("auth").unwrap().base_ref_name = "master".to_owned();
  let moved = sources.with(|sources| super::linking_stacks(sources, planned()));
  assert_eq!(
    moved.plan.blockers,
    [Reason::LayerRebased {
      branch: "auth".to_owned(),
      number: 7,
      target: "master".to_owned(),
    }]
  );
}

/// A push is admitted with what its plan as the session has it holds and what its plan decided once admitted may add
/// over the robots it asks then (`admission_holds`): the base of the open pull request of each branch of the stack of its
/// subject, below and above it, and, where it restarts the Safe Push of its branch, every robot listed of the branch (its
/// own, the robot of its row) with the branch; nothing of a branch outside the stack, nothing more for an unapplied branch
#[test]
fn a_push_is_admitted_with_the_bases_of_its_stack_and_the_robots_of_the_branch_it_restarts() {
  use crate::robot::robot_test::Sources;
  use domain_types::fixtures::{pull_request, robot};
  use domain_types::operation::{PullRequestField, Resource};
  use domain_types::repository_view::{BranchPatronus, RestartAction};
  let robots = vec![
    robot("f", Some("auth"), PatronusRobotStatus::Running, 1),
    robot("g", None, PatronusRobotStatus::Running, 2),
    robot("h", Some("login"), PatronusRobotStatus::Running, 3),
  ];
  let mut sources = Sources::new(Some("older"), false, robots, RestartAction::Restart);
  on_root(&mut sources);
  sources.view.branches.insert(
    "auth".to_owned(),
    BranchPatronus {
      robot_id: Some("g".to_owned()),
      ..BranchPatronus::default()
    },
  );
  for (branch, number) in [("root", 5), ("auth", 7), ("other", 9)] {
    sources.pull_requests.pull_requests.insert(branch.to_owned(), pull_request(branch, number));
  }
  let base = |number| Resource::PullRequest {
    number,
    field: PullRequestField::Base,
  };
  let push = |restart_running, scope| Push {
    restart_running,
    scope,
    ..alone("auth", None)
  };
  assert_eq!(sources.with(|sources| super::admission_holds(sources, &push(false, PushScope::Alone))), [base(7), base(5)]);
  assert_eq!(
    sources.with(|sources| super::admission_holds(sources, &push(true, PushScope::Alone))),
    [
      base(7),
      base(5),
      Resource::Robot { id: "f".to_owned() },
      Resource::Robot { id: "g".to_owned() },
      Resource::Lands { branch: "auth".to_owned() }
    ]
  );
  assert_eq!(sources.with(|sources| super::admission_holds(sources, &push(true, PushScope::Unapplied))), []);
}

/// A branch another process rebuilt after the sync of the session (`brd sync` beside the app, after a commit) moved
/// before the first effect of its push: the push waits for the sync of the session that shows it and pushes that build,
/// decided again once, never refused as a plan that changed
#[tokio::test(flavor = "multi_thread")]
async fn a_push_whose_branch_another_process_rebuilt_pushes_that_build_after_the_sync_that_shows_it() {
  let fixture = fixture(true).await;
  let push = alone("beta", None);
  let accepted = Accepted {
    fingerprint: fixture.plan(&push).await.fingerprint,
    confirmations: Vec::new(),
  };
  fixture.repo.create_commit("(alpha/beta) More beta", "more.txt", "more\n");
  sync_as_another_process(&fixture.repo).await;
  let rebuilt = fixture.repo.rev_parse("test/virtual/beta").unwrap();

  let outcome = execute_push(&fixture.registry, &fixture.key, push, accepted, &OFFLINE, Arc::new(NoEvents)).await.unwrap();
  assert!(matches!(outcome.effects.as_slice(), [pushed] if pushed.status == EffectStatus::Done), "{outcome:?}");
  assert_eq!(fixture.remote_tip("beta"), rebuilt, "the build of the other process went");
}
