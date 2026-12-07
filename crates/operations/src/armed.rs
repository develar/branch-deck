//! Safe Push When Approved (openspec/specs/branch/patronus/spec.md, "Safe Push When Approved";
//! `domain_policy::armed`): the pull request of a subject marked by its Safe Push (`Land::when_approved`,
//! `PlannedEffect::ArmPullRequest`) starts its Safe Push from its `/patronus merge` comment once a new approval of its
//! head arrives, without a click.
//!
//! - `Intent::DisarmPullRequest` (Cancel Safe Push When Approved): the mark leaves the body of the open pull request
//!   (`remote_facts::pull_request_writes::mark_when_approved`), its write into the session at once
//!   (`PullRequestWrite::Armed`). It holds the mark of the pull request (`PullRequestField::Mark`).
//! - The start: after each answer of the facts of a session (`Registry::apply`), the marked pull requests whose approval
//!   is new (`domain_policy::armed::approval_is_new`, against the last Safe Push of the subject) are decided as a Safe
//!   Push by the approval (`Land::by_approval`: no push for an older baseline, which would dismiss the approval), and one
//!   whose plan asks nothing of the user (`domain_policy::armed::fire`) runs as a click does (`engine::execute_land`),
//!   with the services the registry settles lost starts with. Each approval starts once in a process (`Fired`); the
//!   admission of the operations registry joins or refuses a second start of the subject, and the robot it started
//!   makes the approval old. A plan that asks the user (a robot it would cancel or start beside), waits, refuses or
//!   would push new commits starts nothing: the row says why, the user's press starts it.

use crate::engine::{Hosts, check_admitted, execute_land, outcome_of, run};
use crate::events::{EventSink, NoEvents};
use crate::land::prepare_planned;
use crate::land_execute::Accepted;
use crate::pull_request::{find, github_of, write_plan};
use crate::registry::{Answer, OperationRequest, Registry};
use crate::rewrite::RewriteHost;
use crate::robot_start::github_failure;
use domain_policy::armed::{Fire, accepted_confirmations, approval_is_new, fire_plan, last_safe_push, missing_groups, scope_holds};
use domain_types::error::{ApiError, ErrorCode};
use domain_types::landing::{Land, PlannedEffect, ProfileChoice, Subject};
use domain_types::operation::{EffectRecord, EffectStatus, Intent, OperationResult, OperationStep, Plan, PullRequestField, Resource};
use domain_types::patronus::{LandingAllowances, PatronusPushMode, ReviewReadiness};
use domain_types::pull_request::{ArmScope, PullRequest, PullRequestState, ReviewerState};
use domain_types::session::{FactState, NewsEvent, PullRequestsView, ViewPatch};
use remote_facts::pull_request_writes::mark_when_approved;
use remote_facts::service_sources::ServiceHost;
use repository_model::facts::FactStore;
use repository_model::pull_request_facts::PullRequestWrite;
use repository_model::session::{SessionKey, Sessions, Subscriber, SubscriberGone, SubscriptionId};
use repository_model::table::TableState;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, PoisonError};
use tracing::{debug, info, instrument, warn};

/// The plan of Cancel Safe Push When Approved of the pull request `number` over `pull_requests`, the listing of the
/// session: `[DisarmPullRequest]` of an open marked one, nothing of one without the mark; `None` for one the listing
/// lacks or one not open. Its fingerprint holds the pull request as listed
#[must_use]
pub fn disarm_plan(pull_requests: &PullRequestsView, number: u32) -> Option<Plan> {
  let (_, pull_request) = find(pull_requests, number).filter(|(_, pull_request)| pull_request.state == PullRequestState::Open)?;
  let effects: Vec<PlannedEffect> = pull_request.armed.map(|_| PlannedEffect::DisarmPullRequest { number }).into_iter().collect();
  Some(write_plan(Intent::DisarmPullRequest { number }, effects, Vec::new(), Some(number), [pull_request], []))
}

/// The plan of Cancel Safe Push When Approved of the pull request `number` in the open session of `key` (`disarm_plan`)
pub async fn prepare_disarm(sessions: &Sessions, key: &SessionKey, number: u32) -> Option<Plan> {
  sessions.read(key, move |_, facts| disarm_plan(facts.pull_requests.view(), number)).await.flatten()
}

/// What a cancel of the mark asks the registry for: the mark of the pull request
pub(crate) fn disarm_request(number: u32) -> OperationRequest {
  OperationRequest {
    intent: Intent::DisarmPullRequest { number },
    resources: vec![Resource::PullRequest {
      number,
      field: PullRequestField::Mark,
    }],
    step: OperationStep::Writing,
    moves: Vec::new(),
  }
}

/// Runs Cancel Safe Push When Approved of the pull request `number` in the session of `key` on the plan its caller
/// accepted: admitted over the operations of the session, planned again, then the write of its body; the mark off in the
/// session. What GitHub refused is the status of its effect
///
/// # Errors
/// A pull request the session lacks or that is not open, a changed plan, no GitHub repository of the branches
#[instrument(skip_all, fields(number))]
pub async fn execute_disarm(registry: &Registry, key: &SessionKey, number: u32, accepted: Accepted, services: &dyn ServiceHost, events: Arc<dyn EventSink>) -> Answer {
  let sessions = registry.sessions();
  run(registry, key, disarm_request(number), events, async |guard| {
    let plan = prepare_disarm(sessions, key, number)
      .await
      .ok_or_else(|| ApiError::new(ErrorCode::NoPullRequest, format!("Nothing was canceled: the session lists no open pull request #{number}")))?;
    check_admitted(guard, &accepted, &plan)?;
    // one effect at most: the mark off, none of a pull request without one
    let Some(effect) = plan.effects.first().cloned() else {
      return Ok(outcome_of(guard.id().clone(), Vec::new(), None, None, OperationResult::None));
    };
    let (status, version) = match write_mark(sessions, services, key, number, None).await {
      Ok(version) => (EffectStatus::Done, version),
      Err(error) => (EffectStatus::Failed { error }, None),
    };
    Ok(outcome_of(
      guard.id().clone(),
      vec![EffectRecord::new(effect, status)],
      None,
      version,
      OperationResult::None,
    ))
  })
  .await
}

/// The mark Safe Push When Approved of the body of the pull request `number` is `scope` (`None`: off), with the GitHub
/// service and repository of the session of `key`, and so in the session at once
///
/// # Errors
/// What GitHub refused, no GitHub repository of the branches
pub(crate) async fn write_mark(
  sessions: &Sessions,
  services: &dyn ServiceHost,
  key: &SessionKey,
  number: u32,
  scope: Option<ArmScope>,
) -> Result<Option<domain_types::session::Version>, ApiError> {
  let (github, repository) = github_of(services, key).await?;
  mark_when_approved(&github, &key.worktree, &repository, number, scope).await.map_err(|error| {
    let failure = github_failure(error);
    let verb = if scope.is_some() { "mark" } else { "unmark" };
    ApiError::new(failure.code, format!("Cannot {verb} pull request #{number} Safe Push When Approved: {}", failure.message))
  })?;
  Ok(sessions.write_pull_request(key, PullRequestWrite::Armed { number, scope }).await)
}

/// The approvals whose start this process runs or ran, by the session, the subject and the time of the approval: each
/// starts once; one whose plan held it back, or that was refused before its first effect, is decided again
pub(crate) type Fired = Arc<Mutex<HashSet<(SessionKey, String, u32)>>>;

/// A marked pull request whose approval is new: the start of its subject is due
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Due {
  pub subject: Subject,
  pub approved_at: u32,
  /// Its pull request
  pub number: u32,
  pub url: String,
  /// Who approved its head, of the listing: a reviewer whose latest review approved it
  pub by: Option<String>,
}

/// The marked open pull requests of the session whose approval of the head is newer than the last Safe Push of their
/// subject, the robots matched by the branch they run on (a comment starts them on it), each whose scope covers the
/// groups Patronus names as missing (`scope_holds`): of the branches, then of the whole stacks
pub(crate) fn due_starts(state: &TableState, facts: &FactStore) -> Vec<Due> {
  let auto_groups = &state.header().landing.auto_safe_push_groups;
  let pull_requests = facts.pull_requests.view();
  let robots = &facts.robots.view().robots;
  let due = |subject: Subject, pull_request: &PullRequest, last: Option<u32>| -> Option<Due> {
    let scope = pull_request.armed.filter(|_| pull_request.state == PullRequestState::Open && !pull_request.is_draft)?;
    let readiness = facts
      .readiness
      .fact(&subject.key())
      .filter(|fact| fact.state == FactState::Fresh)
      .and_then(|fact| fact.value.as_ref());
    // a new approval of the head arrived since the last Safe Push, or Patronus says the approvals are there before any
    // Safe Push of the subject (a robot that failed since restarts by no answer of the readiness)
    let approved = last.is_none() && readiness.is_some_and(|answer| matches!(answer.readiness, ReviewReadiness::Approved { .. } | ReviewReadiness::NotRequired));
    if !approved && !approval_is_new(pull_request, last) {
      return None;
    }
    let requirement = readiness.and_then(|answer| answer.requirement.as_ref());
    let missing = missing_groups(requirement);
    if !scope_holds(scope, missing.as_deref(), auto_groups).is_empty() {
      debug!(subject = subject.key(), "the mark of the user's groups holds: the change needs another group too");
      return None;
    }
    let by = pull_request
      .reviewers
      .iter()
      .find(|reviewer| reviewer.state == ReviewerState::Approved && pull_request.author.as_deref() != Some(reviewer.login.as_str()))
      .map(|reviewer| reviewer.login.clone());
    Some(Due {
      subject,
      approved_at: pull_request.approved_at.unwrap_or_default(),
      number: pull_request.number,
      url: pull_request.url.clone(),
      by,
    })
  };
  let branches = pull_requests.pull_requests.iter().filter_map(|(name, pull_request)| {
    let last = last_safe_push(robots.values().filter(|robot| robot.branch_name.as_deref() == Some(name.as_str())));
    due(Subject::branch(name), pull_request, last)
  });
  let stacks = pull_requests.stack_pull_requests.iter().filter_map(|(root, pull_request)| {
    let last = last_safe_push(robots.values().filter(|robot| robot.stack_root.as_deref() == Some(root.as_str())));
    due(Subject::whole_stack(root), pull_request, last)
  });
  branches.chain(stacks).collect()
}

/// The Safe Push of `subject` by the approval of its pull request: the default profile (a comment takes none), no push
/// for an older baseline
pub(crate) fn by_approval(subject: Subject) -> Land {
  Land {
    subject,
    mode: PatronusPushMode::RebaseAutosquash,
    profile: ProfileChoice::Default,
    without_approvals: false,
    create_pull_request: false,
    allow: LandingAllowances::default(),
    anyway: None,
    request_review: None,
    when_approved: None,
    by_approval: true,
  }
}

/// What an armed start runs with that a start never asks: no rewrite
struct NoRewrites;

impl RewriteHost for NoRewrites {
  fn rewrite_error(&self, error: anyhow::Error) -> ApiError {
    ApiError::internal(format!("{error:#}"))
  }

  fn undo_error(&self, error: anyhow::Error) -> ApiError {
    ApiError::internal(format!("{error:#}"))
  }
}

/// Starts the due Safe Pushes of the session of `key` (`due_starts`) over `services`, each approval once in this process
/// (`fired`): decided as a Safe Push by the approval, run as a click does when its plan asks nothing of the user
pub(crate) async fn start_due(registry: &Registry, key: &SessionKey, services: &dyn ServiceHost, fired: &Fired) {
  let sessions = registry.sessions();
  let due = sessions.read(key, due_starts).await.unwrap_or_default();
  for Due {
    subject,
    approved_at,
    number,
    url,
    by,
  } in due
  {
    let told = (key.clone(), subject.key(), approved_at);
    if !fired.lock().unwrap_or_else(PoisonError::into_inner).insert(told.clone()) {
      continue;
    }
    let land = by_approval(subject.clone());
    let Some(planned) = prepare_planned(sessions, key, land.clone()).await else {
      fired.lock().unwrap_or_else(PoisonError::into_inner).remove(&told);
      continue;
    };
    let verdict = fire_plan(&planned.plan);
    if verdict != Fire::Start {
      // a later answer of the facts decides again: the same approval starts once nothing holds it back
      debug!(subject = subject.key(), ?verdict, "the approval starts nothing: the plan asks the user, waits or pushes");
      fired.lock().unwrap_or_else(PoisonError::into_inner).remove(&told);
      continue;
    }
    info!(subject = subject.key(), "a new approval of the marked pull request starts its Safe Push");
    let accepted = Accepted {
      fingerprint: planned.plan.fingerprint.clone(),
      confirmations: accepted_confirmations(&planned.plan.confirmations),
    };
    let hosts = Hosts { services, rewrites: &NoRewrites };
    let events: Arc<dyn EventSink> = Arc::new(NoEvents);
    let answer = Box::pin(execute_land(registry, key, land, accepted, hosts, events)).await;
    if answer.is_ok() {
      let event = NewsEvent::ArmedStarted {
        number,
        url: url.clone(),
        subject: subject.key(),
        by: by.clone(),
      };
      let _ = sessions.tell_news(key, event).await;
    }
    if let Err(error) = answer {
      // refused before its first effect: what it was decided on changed meanwhile (a sync), or another operation holds
      // the subject; the next answer of the facts decides again, as the approval is still new
      if matches!(error.code, ErrorCode::PlanChanged | ErrorCode::Busy) {
        debug!(subject = subject.key(), code = ?error.code, "the start by the approval is decided again at the next answer");
        fired.lock().unwrap_or_else(PoisonError::into_inner).remove(&told);
      } else {
        warn!(subject = subject.key(), code = ?error.code, error = error.message, "the start by the approval was refused");
      }
    }
  }
}

/// The subscriptions that keep a session with a marked open pull request watched while no window shows it, by session
pub(crate) type Keeping = Arc<Mutex<HashMap<SessionKey, SubscriptionId>>>;

/// A subscriber of no window: it keeps its session watched, so the scheduler asks its facts (the listing, the
/// readiness) and an approval starts its Safe Push while the window is closed
struct Keeper;

impl Subscriber for Keeper {
  fn send(&self, _patch: &ViewPatch) -> Result<(), SubscriberGone> {
    Ok(())
  }
}

/// The session of `key` has an open pull request marked Safe Push When Approved
fn has_marked(facts: &FactStore) -> bool {
  let pull_requests = facts.pull_requests.view();
  pull_requests
    .pull_requests
    .values()
    .chain(pull_requests.stack_pull_requests.values())
    .any(|pull_request| pull_request.state == PullRequestState::Open && pull_request.armed.is_some())
}

/// Keeps the session of `key` watched while it has a marked open pull request (`Keeper`), and lets it go once it has
/// none: its window may close, the approval still starts the Safe Push
pub(crate) async fn keep_watched(sessions: &Sessions, key: &SessionKey, keeping: &Keeping) {
  let Some(marked) = sessions.read(key, |_, facts| has_marked(facts)).await else {
    return;
  };
  let kept = keeping.lock().unwrap_or_else(PoisonError::into_inner).contains_key(key);
  if marked && !kept {
    let Some((id, _)) = sessions.subscribe(key, Box::new(Keeper)).await else {
      return;
    };
    let before = keeping.lock().unwrap_or_else(PoisonError::into_inner).insert(key.clone(), id);
    // two answers raced: one subscription is enough
    if let Some(before) = before {
      sessions.unsubscribe(before);
    }
    debug!(worktree = key.worktree, "a marked pull request keeps the session watched");
  } else if !marked && kept {
    let id = keeping.lock().unwrap_or_else(PoisonError::into_inner).remove(key);
    if let Some(id) = id {
      sessions.unsubscribe(id);
    }
  }
}

#[cfg(test)]
#[path = "armed_test.rs"]
mod armed_test;
