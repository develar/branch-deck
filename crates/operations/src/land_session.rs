//! The facts of a start of the app (and of the E2E server): the session of its repository (`SessionStart`). The plan
//! is prepared again on the actor of the session over the facts its scheduler holds, the landing needs of the view
//! among them (the landing gate of a branch the session ran in the background after its sync, the one trial of a start,
//! C2), with the replay of what lands onto the newest target, fetched on its own thread, and for a whole stack its
//! landing gate, a trial check of the session's grouping through the object cache of the repository; nothing of it holds
//! the lock. A check that could not run in full holds nothing back: the outcome says so (`StartNote`). The robots and
//! the pull requests after the push are the session's as they are; the robot a comment started is looked for in a list
//! of the robots started since shortly before the comment, and every robot the start starts or cancels goes into the
//! session, so every window shows it at once. A start of a repository that lands by a push into the target runs no check
//! against the newest target (a target that moved refuses the push as no fast-forward, which fetches it), and what its
//! push landed or the refusal of the server goes into the session (`Sessions::tell_baseline_push`), a fetch after a push
//! that was no fast-forward asks the sync that builds the copies anew.

use crate::land::planned_of;
use crate::land_execute::{Current, Locker, Planned, PullRequestText, PushSettings, PushedRef, StartHost, StartServices, lock_failure, shown_remote};
use crate::push::Sent;
use domain_types::RemoteStatusUpdate;
use domain_types::branch_names::to_final_branch_name;
use domain_types::error::{ApiError, ErrorCode};
use domain_types::landing::{BaselinePush, FactWait, Land, LandFact, LandingRefusal, Subject};
use domain_types::landing_route::LandingRoute;
use domain_types::operation::{OperationId, StartNote};
use domain_types::patronus::{PatronusAvailability, PatronusRobot, RobotsAsk};
use domain_types::session::{SyncReason, Version, ViewPatch};
use git_executor::git_command_executor::GitCommandExecutor;
use git_ops::revs::{git_common_dir, resolve_commit};
use github::service::GitHubService;
use history_rewrite::repository_lock::{DEFAULT_LOCK_TIMEOUT, LockHolder, LockWaitCanceled, lock_repository_while_held};
use object_cache::cache::ObjectCache;
use patronus::service::PatronusService;
use remote_facts::fact_sources::Read;
use remote_facts::pull_request_create::{GetNewPullRequestParams, new_pull_request};
use remote_facts::service_sources::ServiceHost;
use repository_model::derive::{StartChecks, landing_route_of, with_checked_land_sources};
use repository_model::facts::listed_robots;
use repository_model::facts::{BaselineRefusal, FactStore};
use repository_model::patronus_view::landed_commits;
use repository_model::pull_request_facts::PullRequestWrite;
use repository_model::session::{SessionKey, Sessions, Subscriber, SubscriberGone, SubscriptionId};
use repository_model::table::{RemoteSubject, TableState};
use std::collections::HashSet;
use std::sync::Arc;
use sync_core::config_snapshot::ConfigSnapshot;
use sync_core::github_repository::GitHubRepository;
use sync_core::patronus::no_target_message;
use sync_core::push::LeasedPush;
use sync_core::target_conflict::{TargetOutcome, check_target, fetch_target};
use sync_utils::span::in_current_span;
use tracing::{debug, warn};
use trial_check::check::CheckSession;
use trial_check::landing_gate::check_landing_gate;

/// A start in the open session of `key`
pub struct SessionStart {
  pub sessions: Arc<Sessions>,
  pub key: SessionKey,
  pub git: GitCommandExecutor,
  /// The service and the Space repository the robot of a comment is listed from; `new_api` as the settings say. `None`
  /// for a run that starts no robot (a pull request, a review request) off Patronus or without a token
  pub patronus: Option<Arc<PatronusService>>,
  pub space: String,
  pub new_api: bool,
  /// The object cache of the repository, which the landing gate of a whole stack checks through
  pub cache: ObjectCache,
  /// The start being planned, which must not count itself as a landing already in flight
  excluded_operation: Option<OperationId>,
  /// The fetch of the target the checks of the start replay onto, once per start
  fetch: StartFetch,
  /// The facts the plan of the click waited for, when it had one (`answered_before`): a fact it had answered that a sync
  /// since made the session read again (the review of the commits it rebuilt) is waited for, never a refusal
  waited_before: Option<Vec<LandFact>>,
}

/// The fetch of the target of one start, run once (`fetched`): beside the wait of the start for the facts of its
/// session (`engine::execute_land`), and every check of the start (the plan again after a sync moved the tips, after
/// an update of the baseline) replays onto what it fetched, its error a note of each
#[derive(Clone, Default)]
pub struct StartFetch(Arc<tokio::sync::OnceCell<Option<String>>>);

impl StartFetch {
  /// The fetch of the target of the worktree `path`, run by the first call, which the next ones wait for: the error of
  /// a fetch that failed (the checks replay onto the tip fetched last)
  ///
  /// # Errors
  /// The thread of the fetch failed
  pub async fn fetched(&self, git: &GitCommandExecutor, path: &str) -> Result<Option<String>, ApiError> {
    let (git, path) = (git.clone(), path.to_owned());
    self
      .0
      .get_or_try_init(async move || {
        tokio::task::spawn_blocking(in_current_span(move || fetch_target(&git, &path, None).into_error()))
          .await
          .map_err(|error| ApiError::internal(format!("The fetch of the target of the start failed: {error}")))
      })
      .await
      .cloned()
  }
}

/// What the plan of a start reads of the session before its checks: the tip of what lands and the baseline it is
/// replayed onto, and for a whole stack the commits merged Safe Pushes landed, which its landing gate counts as landed
struct Inputs {
  tip: Option<String>,
  baseline: String,
  landed: Option<HashSet<String>>,
  /// The repository lands by a push into the target: no check runs before the plan
  push_route: bool,
}

impl SessionStart {
  /// Excludes the current start when it derives whether another landing holds its target
  pub fn exclude_operation(&mut self, operation: OperationId) {
    self.excluded_operation = Some(operation);
  }

  /// Its checks replay onto the target `fetch` fetched (or fetches), the fetch of the start that runs
  pub fn share_fetch(&mut self, fetch: StartFetch) {
    self.fetch = fetch;
  }

  /// The start was asked on a plan that waited for `waits` (none answered of them): a fact of its plan unanswered now
  /// that the plan asked had answered is one a sync made the session read again, which it waits for
  pub fn answered_before(&mut self, waits: &[FactWait]) {
    self.waited_before = Some(waits.iter().map(|wait| wait.fact.clone()).collect());
  }

  async fn inputs(&self, subject: &Subject) -> Option<Inputs> {
    let subject = subject.clone();
    let excluded_operation = self.excluded_operation.clone();
    self
      .sessions
      .read(&self.key, move |state, facts| {
        let table = facts.table_facts(state)?;
        let (tip, landed) = match &subject {
          Subject::Branch { name } => (table.table.tip_of(name).map(str::to_string), None),
          Subject::WholeStack { root } => (
            table.table.stack_branches.iter().find(|stack| stack.root == *root).and_then(|stack| stack.tip.clone()),
            Some(landed_commits(&facts.patronus.part().view)),
          ),
        };
        Some(Inputs {
          tip,
          baseline: table.table.baseline.clone(),
          landed,
          push_route: matches!(
            landing_route_of(
              state.header(),
              &state.sections().landed,
              facts,
              &state
                .operations()
                .iter()
                .filter(|operation| Some(&operation.id) != excluded_operation.as_ref())
                .cloned()
                .collect::<Vec<_>>(),
            ),
            LandingRoute::Push { .. }
          ),
        })
      })
      .await
      .flatten()
  }

  /// The checks of the start on the blocking pool, side by side: against the newest target (the target the start
  /// fetched, `StartFetch`; a failed fetch replays onto the tip fetched last), and of a whole stack its landing gate; what
  /// did not run in full is a note, never a refusal
  async fn checks(&self, subject: &Subject, inputs: Inputs) -> Result<(StartChecks, Vec<StartNote>), ApiError> {
    let failed = |error: tokio::task::JoinError| ApiError::internal(format!("A check of the start failed: {error}"));
    let (git, path, baseline, tip, fetch) = (self.git.clone(), self.key.worktree.clone(), inputs.baseline, inputs.tip, self.fetch.clone());
    let target = async move {
      let Some(tip) = tip else {
        return Ok((None, Vec::new()));
      };
      let fetch_error = fetch.fetched(&git, &path).await?;
      tokio::task::spawn_blocking(in_current_span(move || target_check(&git, &path, &baseline, &tip, fetch_error)))
        .await
        .map_err(failed)
    };
    let gate = match (subject, inputs.landed) {
      (Subject::WholeStack { .. }, Some(landed)) => {
        let (git, path, prefix, cache, subject) = (self.git.clone(), self.key.worktree.clone(), self.key.prefix.clone(), self.cache.clone(), subject.clone());
        Some(tokio::task::spawn_blocking(in_current_span(move || {
          let session = CheckSession::open(&git, &path, &prefix, &cache)?;
          let gate = check_landing_gate(&session, &subject, &landed)?;
          anyhow::Ok(gate.refusals(&session))
        })))
      }
      // the landing gate of a branch is the landing needs of the view, which the session keeps for the refs of its sync
      _ => None,
    };
    let (target_conflict, mut notes) = target.await?;
    let gate = match gate {
      None => None,
      Some(gate) => Some(gate_refusals(gate.await.map_err(failed)?, &mut notes)),
    };
    Ok((StartChecks { gate, target_conflict }, notes))
  }

  /// The plan of `land` over the session as it is, with the checks of the start
  async fn current_plan(&self, land: &Land) -> Result<Option<Planned>, ApiError> {
    let Some(inputs) = self.inputs(&land.subject).await else {
      return Ok(None);
    };
    // a push into the target is its own check against it: one that moved refuses it as no fast-forward
    let (checks, notes) = if inputs.push_route {
      (StartChecks::default(), Vec::new())
    } else {
      self.checks(&land.subject, inputs).await?
    };
    let (prefix, land) = (self.key.prefix.clone(), land.clone());
    let planned = self
      .sessions
      .read(&self.key, move |state, facts| {
        with_checked_land_sources(state, facts, &prefix, &checks, |sources| planned_of(sources, &land))
      })
      .await;
    Ok(planned.flatten().flatten().map(|planned| Planned { notes, ..planned }))
  }

  /// Whether the facts `facts` of what `land` reads are answered in the session as it is: its plan without the checks of
  /// the start (a read of the session, no git) waits for none of them; a subject the session lacks waits for nothing
  async fn facts_answered(&self, land: &Land, facts: &[LandFact]) -> bool {
    self.sessions.read(&self.key, answered_in(&self.key.prefix, land, facts)).await.unwrap_or(true)
  }

  /// Waits until the facts `asked` of what `land` reads are answered (`facts_answered`), asked again after each patch of
  /// the session while it computes or reads them (a sync moved the tips: their landing needs, the review of the new
  /// commits; a Safe Push merged; the queue of the start held a sync), for `FACTS_WAIT` at most: past it the plan says
  /// what it waits for
  async fn wait_for_facts(&self, land: &Land, asked: &[LandFact]) -> Result<(), ApiError> {
    let answered = answered_in(&self.key.prefix, land, asked);
    let waited = when_session_answers(&self.sessions, &self.key, move |state, facts| answered(state, facts).then_some(()));
    tokio::time::timeout(FACTS_WAIT, waited).await.unwrap_or(Ok(()))
  }
}

/// What `read` answers of the session of `key` once it answers something (`Some`), read again after each patch of the
/// session: a wait for what the session computes, the fresh landing needs of a start or of a fix of row 1′
///
/// # Errors
/// The session closed meanwhile
pub(crate) async fn when_session_answers<T: Send + 'static>(
  sessions: &Arc<Sessions>,
  key: &SessionKey,
  read: impl Fn(&TableState, &FactStore) -> Option<T> + Clone + Send + 'static,
) -> Result<T, ApiError> {
  let closed = || ApiError::internal("The session closed while the operation waited for what it computes");
  if let Some(answer) = sessions.read(key, read.clone()).await.flatten() {
    return Ok(answer);
  }
  let (changed, mut changes) = tokio::sync::mpsc::unbounded_channel();
  let Some((id, _)) = sessions.subscribe(key, Box::new(PlanChanges(changed))).await else {
    return Err(closed());
  };
  let _subscription = PlanSubscription {
    sessions: Arc::clone(sessions),
    id,
  };
  loop {
    if let Some(answer) = sessions.read(key, read.clone()).await.flatten() {
      return Ok(answer);
    }
    if changes.recv().await.is_none() {
      return Err(closed());
    }
  }
}

/// The facts the plan waits for that nobody answered yet (none failed): the landing needs of what it lands, the review of
/// the commits a sync rebuilt, as the page waits for them before its click (openspec/specs/branch/patronus/spec.md, "A
/// click waits for the facts its plan needs")
fn unanswered(planned: &Planned) -> Vec<LandFact> {
  planned.plan.waits.iter().filter(|wait| wait.failed.is_none()).map(|wait| wait.fact.clone()).collect()
}

/// Whether the plan of `land` without the checks of the start, over a session of `prefix`, waits for none of `facts`
fn answered_in(prefix: &str, land: &Land, facts: &[LandFact]) -> impl Fn(&TableState, &FactStore) -> bool + Clone + Send + 'static {
  let (prefix, land, asked) = (prefix.to_owned(), land.clone(), facts.to_vec());
  move |state, facts| {
    let planned = with_checked_land_sources(state, facts, &prefix, &StartChecks::default(), |sources| planned_of(sources, &land));
    planned.flatten().is_none_or(|planned| !waits_for_any(&planned, &asked))
  }
}

/// The plan waits for one of `facts`, unanswered
fn waits_for_any(planned: &Planned, facts: &[LandFact]) -> bool {
  planned.plan.waits.iter().any(|wait| wait.failed.is_none() && facts.contains(&wait.fact))
}

/// How long a start waits for the facts of its plan the session has not answered (`SessionStart::wait_for_facts`): the
/// session answers each, a failure too; one it never asks leaves the start refused as a plan that waits, not stuck
const FACTS_WAIT: std::time::Duration = std::time::Duration::from_mins(1);

struct PlanChanges(tokio::sync::mpsc::UnboundedSender<()>);

impl Subscriber for PlanChanges {
  fn send(&self, _patch: &ViewPatch) -> Result<(), SubscriberGone> {
    self.0.send(()).map_err(|_closed| SubscriberGone)
  }
}

struct PlanSubscription {
  sessions: Arc<Sessions>,
  id: SubscriptionId,
}

impl Drop for PlanSubscription {
  fn drop(&mut self) {
    self.sessions.unsubscribe(self.id);
  }
}

/// The refusals of the landing gate of a whole stack; one that could not run refuses nothing, and the note says so
fn gate_refusals(checked: anyhow::Result<Vec<LandingRefusal>>, notes: &mut Vec<StartNote>) -> Vec<LandingRefusal> {
  checked.unwrap_or_else(|error| {
    warn!(error = format!("{error:#}"), "the landing gate of the whole stack did not run: it holds nothing back");
    notes.push(StartNote::LandingNotChecked { error: format!("{error:#}") });
    Vec::new()
  })
}

/// The check of `tip` against the newest `baseline`, fetched by the start (`fetch_error` when that fetch failed): the
/// replay of what lands onto its tip, as Patronus rebases it; the conflict (a copy of the virtual branch and its files),
/// and what did not run in full
fn target_check(git: &GitCommandExecutor, path: &str, baseline: &str, tip: &str, fetch_error: Option<String>) -> (Option<(String, Vec<String>)>, Vec<StartNote>) {
  let mut notes: Vec<StartNote> = fetch_error
    .iter()
    .map(|error| StartNote::TargetFetchFailed {
      target: baseline.to_string(),
      error: error.clone(),
    })
    .collect();
  let target_tip = match resolve_commit(git, path, baseline) {
    Ok(Some(target_tip)) => target_tip,
    Ok(None) => return (None, notes),
    Err(error) => {
      warn!(error = format!("{error:#}"), "the target of the start can't be read: no check against it");
      notes.push(StartNote::TargetNotChecked {
        target: baseline.to_string(),
        error: format!("{error:#}"),
      });
      return (None, notes);
    }
  };
  match check_target(git, path, baseline, &target_tip, tip, fetch_error).outcome {
    TargetOutcome::Conflict(conflict) => (Some((conflict.commit.id, conflict.files)), notes),
    TargetOutcome::Clean => (None, notes),
    TargetOutcome::NotRun { error } => {
      notes.push(StartNote::TargetNotChecked {
        target: baseline.to_string(),
        error,
      });
      (None, notes)
    }
  }
}

impl StartHost for SessionStart {
  /// The plan of `land` on answered facts: a start reads only fresh landing needs, never those an earlier table left
  /// standing while the needs of new tips are computed, and waits for them and for every fact of its plan the plan of the
  /// click had answered (`answered_before`: the review of the commits a sync rebuilt since), never refuses for them,
  /// within `FACTS_WAIT`; the checks of
  /// the start (the replay onto the target its one fetch brought) run once they are answered, and again only after a
  /// sync that moved the tips while they ran
  fn plan<'a>(&'a self, land: &'a Land) -> Read<'a, Result<Option<Planned>, ApiError>> {
    Box::pin(async move {
      let deadline = tokio::time::Instant::now() + FACTS_WAIT;
      // the landing needs first, which the checks read; then what the plan with its checks waits for that the plan of the
      // click had answered
      let mut asked = vec![LandFact::LandingNeeds];
      loop {
        if !self.facts_answered(land, &asked).await {
          self.wait_for_facts(land, &asked).await?;
        }
        let Some(planned) = self.current_plan(land).await? else {
          return Ok(None);
        };
        asked = unanswered(&planned)
          .into_iter()
          .filter(|fact| self.waited_before.as_ref().is_some_and(|before| !before.contains(fact)))
          .collect();
        if asked.is_empty() || tokio::time::Instant::now() >= deadline {
          return Ok(Some(planned));
        }
        debug!(?asked, "the start waits for the facts of its plan a sync made the session read again");
      }
    })
  }

  fn current(&self) -> Read<'_, Current> {
    Box::pin(async move {
      self
        .sessions
        .read(&self.key, |_, facts| {
          let pull_requests = facts.pull_requests.view();
          Current {
            robots: listed_robots(facts.robots.view()),
            pull_requests: pull_requests.pull_requests.values().chain(pull_requests.stack_pull_requests.values()).cloned().collect(),
          }
        })
        .await
        .unwrap_or_default()
    })
  }

  fn robots_since(&self, since: u32) -> Read<'_, Result<Vec<PatronusRobot>, ApiError>> {
    Box::pin(async move {
      let Some(patronus) = &self.patronus else {
        return Err(ApiError::new(ErrorCode::NotPatronus, "Patronus does not land the repository"));
      };
      robots_since(patronus, &self.space, &self.key.prefix, self.new_api, since).await
    })
  }

  fn shown_remote<'a>(&'a self, pushes: &'a [PushedRef]) -> Read<'a, Vec<Option<RemoteStatusUpdate>>> {
    Box::pin(async move {
      let pushes = pushes.to_vec();
      let count = pushes.len();
      let shown = self
        .sessions
        .read(&self.key, move |state, _facts| pushes.iter().map(|pushed| shown_remote(state, pushed)).collect())
        .await;
      shown.unwrap_or_else(|| vec![None; count])
    })
  }

  fn begin_push(&self, subjects: Vec<RemoteSubject>) {
    drop(self.sessions.begin_push(&self.key, subjects));
  }

  fn end_push<'a>(&'a self, subjects: Vec<RemoteSubject>, sent: Option<&'a Sent>) -> Read<'a, Option<Version>> {
    Box::pin(async move {
      let pushed = sent.is_some_and(|sent| matches!(sent.answer, LeasedPush::Pushed(_)));
      let statuses = match sent.map(|sent| (&sent.answer, sent.prepared.clone())) {
        Some((LeasedPush::Pushed(_), prepared)) => {
          let git = self.git.clone();
          tokio::task::spawn_blocking(in_current_span(move || prepared.statuses(&git)))
            .await
            .ok()
            .and_then(|statuses| statuses.inspect_err(|error| warn!(error = format!("{error:#}"), "no remote status after the push")).ok())
        }
        Some((LeasedPush::RemoteMoved { remote_statuses, .. }, _)) => Some(remote_statuses.clone()),
        _ => None,
      };
      self.sessions.tell_push(&self.key, subjects, statuses, pushed).version().await
    })
  }

  fn write_robot(&self, robot: PatronusRobot) -> Read<'_, Option<Version>> {
    Box::pin(async move { self.sessions.write_robot(&self.key, robot).await })
  }

  fn write_pull_request(&self, write: PullRequestWrite) -> Read<'_, Option<Version>> {
    Box::pin(async move { self.sessions.write_pull_request(&self.key, write).await })
  }

  fn baseline_pushed(&self, landed: Vec<(String, BaselinePush)>, refused: Option<BaselineRefusal>) -> Read<'_, Option<Version>> {
    Box::pin(async move { self.sessions.tell_baseline_push(&self.key, landed, refused).await })
  }

  fn baseline_fetched(&self) {
    drop(self.sessions.sync(&self.key, SyncReason::AfterRewrite));
  }

  /// The text of the pull request of a layer below the subject of Create Pull Request, of its own commits against `base`
  /// (`remote_facts::pull_request_create::new_pull_request`), the summaries of its issues left out: no YouTrack is asked
  fn layer_text<'a>(&'a self, repository_path: &'a str, head: &'a str, base: &'a str) -> Read<'a, Result<(String, String), ApiError>> {
    Box::pin(async move {
      let params = GetNewPullRequestParams {
        repository_path: repository_path.to_owned(),
        head: head.to_owned(),
        base: base.to_owned(),
        stack_ancestors: Vec::new(),
      };
      new_pull_request(&self.git, None, "origin", &params)
        .await
        .map(|text| (text.title, text.body))
        .map_err(|error| ApiError::new(ErrorCode::GitError, format!("Cannot read the commits of {head}: {error:#}")))
    })
  }

  /// The text of the draft of a shown review: the description of the virtual branch (`brd describe`), else its commits
  /// against the target (`remote_facts::pull_request_create::new_pull_request`), the summaries of its issues left out
  /// (no YouTrack is asked); assigned to the user, as a pull request of Create Pull Request is
  fn shown_text<'a>(&'a self, branch: &'a str, target: &'a str, _sent: Option<&'a Sent>) -> Read<'a, Result<PullRequestText, ApiError>> {
    Box::pin(async move {
      let head = to_final_branch_name(&self.key.prefix, branch).map_err(|error| ApiError::new(ErrorCode::InvalidArguments, format!("{error:#}")))?;
      let (title, body) = self.layer_text(&self.key.worktree, &head, target).await?;
      Ok(PullRequestText {
        head,
        base: target.to_owned(),
        title,
        body,
        reviewers: Vec::new(),
        assign_self: true,
      })
    })
  }

  /// A start of the app opens no pull request: Create Pull Request does, with its own text
  fn pull_request_text<'a>(&'a self, _sent: Option<&'a Sent>) -> Read<'a, Result<PullRequestText, ApiError>> {
    Box::pin(std::future::ready(Err(ApiError::new(
      ErrorCode::InvalidArguments,
      "A start of the app opens no pull request: Create Pull Request opens it",
    ))))
  }
}

/// The robots of the user in the Space repository `space` started since `since` (Unix seconds), asked now: where the
/// robot of a `/patronus` comment is looked for
///
/// # Errors
/// What Patronus answered instead: an error, a token it rejected, a repository off Patronus
pub(crate) async fn robots_since(patronus: &PatronusService, space: &str, prefix: &str, new_api: bool, since: u32) -> Result<Vec<PatronusRobot>, ApiError> {
  let result = patronus.robots(space, prefix, &RobotsAsk::mine_since(since), false, new_api).await;
  match result.availability {
    PatronusAvailability::Available => Ok(result.robots),
    PatronusAvailability::Error { message } => Err(ApiError::new(ErrorCode::PatronusError, message)),
    PatronusAvailability::NotLoggedIn => Err(ApiError::new(ErrorCode::NotLoggedIn, "Patronus rejected the Space token")),
    PatronusAvailability::NotPatronus => Err(ApiError::new(ErrorCode::NotPatronus, "Patronus does not land the repository")),
  }
}

/// The start of the app in the open session of `key` and what it runs on, over the services `services` resolves (the
/// app's and the E2E server's `ServiceHost`): the Patronus service with the Space repository, the GitHub repository of
/// the branches, the target of the baseline, the size limit of a push; the repository lock waited for while its holder
/// lives (`lock_repository_while_held`), until the user stops the start; the reply of a comment on the clock of the
/// session, its robot looked for until it is listed
///
/// # Errors
/// A session that is not open or has no table yet, a repository off Patronus, a baseline without a target (no branch
/// of `origin` or of the GitHub repository of the branches, `BranchTable::target_branch`), git failing
pub async fn session_start(services: &dyn ServiceHost, sessions: &Arc<Sessions>, key: &SessionKey) -> Result<(SessionStart, StartServices), ApiError> {
  let space = services
    .patronus_repository(key)
    .await?
    .ok_or_else(|| ApiError::new(ErrorCode::NotPatronus, "Patronus does not land the repository: no robot can push it"))?;
  let patronus = services.patronus(key)?;
  let github = match services.github_repository(key).await? {
    Some(repository) => Some((services.github(key)?, repository)),
    None => None,
  };
  start_of(services, sessions, key, Some((patronus, space.name)), github, Target::Required).await
}

/// What the creation of a pull request and a review request of the app run on (`session_start` without Patronus: they
/// start no robot, off Patronus too); the Patronus service while there is one. Without the GitHub repository of the
/// branches an effect that writes to GitHub fails, the push before it goes ("Continue on GitHub" of a pushed branch
/// writes nothing)
///
/// # Errors
/// As `session_start`, but for Space
pub async fn pull_request_start(services: &dyn ServiceHost, sessions: &Arc<Sessions>, key: &SessionKey) -> Result<(SessionStart, StartServices), ApiError> {
  let (patronus, github) = optional_services(services, key).await?;
  start_of(services, sessions, key, patronus, github, Target::Required).await
}

/// What a push of the app runs on (`operations::push::execute_push`): `pull_request_start` without the target, which a
/// push needs not (no robot starts, its retarget names its base); GitHub for the retarget of its pull request and
/// Patronus for the restart of its Safe Push while there are
///
/// # Errors
/// A session without a sync yet, the git of the inputs failing
pub async fn push_start(services: &dyn ServiceHost, sessions: &Arc<Sessions>, key: &SessionKey) -> Result<(SessionStart, StartServices), ApiError> {
  let (patronus, github) = optional_services(services, key).await?;
  start_of(services, sessions, key, patronus, github, Target::None).await
}

/// The Patronus service with the Space repository and the GitHub service with the repository of the branches, while
/// the host has them
async fn optional_services(
  services: &dyn ServiceHost,
  key: &SessionKey,
) -> Result<(Option<(Arc<PatronusService>, String)>, Option<(Arc<GitHubService>, GitHubRepository)>), ApiError> {
  let github = match services.github_repository(key).await? {
    Some(repository) => Some((services.github(key)?, repository)),
    None => None,
  };
  let patronus = match services.patronus_repository(key).await {
    Ok(Some(space)) => services.patronus(key).ok().map(|patronus| (patronus, space.name)),
    _ => None,
  };
  Ok((patronus, github))
}

/// Whether a run needs the branch its robots push into and its pull requests go into (`BranchTable::target_branch`)
#[derive(Clone, Copy, PartialEq, Eq)]
enum Target {
  /// It starts a robot, or opens a pull request into it
  Required,
  /// A push: it needs none
  None,
}

/// The run in the open session of `key` over `services`, with the Patronus service and the Space repository `patronus`
/// and the GitHub of the branches `github`, and the target the robots push into as `target` says (empty without it)
async fn start_of(
  services: &dyn ServiceHost,
  sessions: &Arc<Sessions>,
  key: &SessionKey,
  patronus: Option<(Arc<PatronusService>, String)>,
  github: Option<(Arc<GitHubService>, GitHubRepository)>,
  target: Target,
) -> Result<(SessionStart, StartServices), ApiError> {
  let (baseline, target_branch) = sessions
    .table(key)
    .await
    .map(|table| (table.table.baseline.clone(), table.table.target_branch.clone()))
    .ok_or_else(|| ApiError::new(ErrorCode::NoSession, "The repository has no open session with a sync yet"))?;
  let (patronus, space) = patronus.map_or((None, String::new()), |(patronus, space)| (Some(patronus), space));
  // the target the sync of the table found, as every view of the session shows it: no git
  let target = match target {
    Target::Required => target_branch.ok_or_else(|| ApiError::new(ErrorCode::NotPatronus, no_target_message(&baseline, github.as_ref().map(|(_, repository)| repository))))?,
    Target::None => String::new(),
  };
  let (git, config_git, path) = (services.git(), services.config_git(key), key.worktree.clone());
  let (common_dir, size_limit) = tokio::task::spawn_blocking(in_current_span(move || {
    let common_dir = git_common_dir(&git, &path)?;
    let size_limit = ConfigSnapshot::read(&config_git, &path)?.push_size_limit()?;
    anyhow::Ok((std::path::PathBuf::from(common_dir), size_limit))
  }))
  .await
  .map_err(|error| ApiError::internal(format!("The inputs of the start failed: {error}")))?
  .map_err(|error| ApiError::new(ErrorCode::GitError, format!("{error:#}")))?;
  let start = SessionStart {
    sessions: Arc::clone(sessions),
    key: key.clone(),
    git: services.git(),
    patronus: patronus.clone(),
    space: space.clone(),
    new_api: services.new_api(key),
    cache: services.object_cache(key).await,
    excluded_operation: None,
    fetch: StartFetch::default(),
    waited_before: None,
  };
  let lock_dir = common_dir.clone();
  let lock: Locker = Arc::new(move |on_wait, canceled| {
    let mut on_holder = |holder: &LockHolder| on_wait(Some(holder));
    lock_repository_while_held(&lock_dir, DEFAULT_LOCK_TIMEOUT, &mut on_holder, canceled).map_err(|error| {
      if error.downcast_ref::<LockWaitCanceled>().is_some() {
        return ApiError::new(ErrorCode::Canceled, "The start was stopped while it waited for the repository lock; nothing was done");
      }
      lock_failure(&error)
    })
  });
  let run = StartServices {
    git: services.git(),
    repository_path: key.worktree.clone(),
    git_common_dir: common_dir,
    prefix: key.prefix.clone(),
    patronus,
    space,
    github,
    target,
    push: PushSettings {
      remote: "origin".to_string(),
      baseline,
      size_limit,
    },
    lock,
    clock: sessions.clock(key),
    wait_for_robot: true,
  };
  Ok((start, run))
}
