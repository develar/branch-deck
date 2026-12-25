//! The writes of pull requests an operation makes (docs/design/landing.md: every pull request of a virtual branch goes
//! into the target): the retarget of an open pull request into the target (`PlannedEffect::Retarget`,
//! `domain_policy::pull_request::base_of`), the first effect of a start (D11) and of a push (D3a), before the push of its
//! branch, so GitHub never compares the pushed commits with a parent's branch the pull request no longer goes into.
//!
//! The retarget the user asks of a pull request (`Intent::Retarget`: row 5 of the next step, its "⋯" for another base,
//! the Safe Push form) is an operation of its own: planned over the pull requests of the session (`retarget_plan`: an
//! open one whose base is not the target), it holds the base of the pull request (`PullRequestField::Base`), so a review
//! request of the same pull request runs beside it; its `PATCH` goes into the session at once
//! (`PullRequestWrite::Retargeted`, newer than every listing that started before).
//!
//! The creation of the pull request of a subject (`Intent::CreatePullRequest`, D6) and a review request of its open one
//! (`Intent::RequestReview`, D5) push first what the remote lacks of it (`push_step`: the push of the push button,
//! `derive::action_push_of`, the stack branch of a whole stack; the retargets of the pull requests it pushes into a
//! virtual branch before it), then write: the creation (GitHub waits for a mirror right after the push; a pull request
//! it already has of the head is found, `created: false`), "Continue on GitHub" the wait until GitHub has the pushed
//! branch (`WaitForMirror`), the request of the reviewers. They run as a start runs (`land_execute::run_planned`): the
//! witness and the lock only for the freeze of the push, the writes after it; what they wrote goes into the session.
//! The creation holds the head of its subject (`Resource::Ref`), so a second one waits and is decided again; a review
//! request the reviewers of its pull request (`PullRequestField::Reviewers`), so a retarget of it runs beside, unless its
//! push retargets the pull request too, which holds its base.

use crate::engine::{Holding, Replan, check_admitted, outcome_of, remote_holds, run, run_planned_in, with_all};
use crate::events::EventSink;
use crate::land::{LandHost, with_one_shot_sources};
use crate::land_execute::{Accepted, Planned, PushLease, PushedRef};
use crate::land_session::pull_request_start;
use crate::registry::{Ahead, Answer, OperationRequest, Registry};
use crate::robot_start::github_failure;
use crate::run_frame::{SyncWait, wait_for_facts};
use crate::witness::Witness;
use domain_policy::github_stack::stack_writes;
use domain_policy::pull_request::{creation_blocker, layer_base_of};
use domain_policy::review::{Candidates, candidates};
use domain_types::branch_names::{baseline_on_remote, to_final_branch_name, to_stack_branch_name};
use domain_types::error::{ApiError, ErrorCode};
use domain_types::landing::{PlannedEffect, Subject};
use domain_types::operation::{
  CreatePullRequest, EffectRecord, EffectStatus, Fingerprint, Intent, OperationId, OperationResult, OperationStep, Outcome, Plan, PullRequestField, Resource, RunningMove,
};
use domain_types::patronus::{PatronusPushMode, PatronusRobot};
use domain_types::pull_request::{PullRequest, PullRequestBase, PullRequestState};
use domain_types::reason::Reason;
use domain_types::session::{PullRequestsView, Version};
use github::service::GitHubService;
use remote_facts::patronus_command::UNKNOWN_GITHUB_REPOSITORY_MESSAGE;
use remote_facts::pull_request_writes::retarget_pull_request;
use remote_facts::pull_requests::GitHubWriteError;
use remote_facts::service_sources::ServiceHost;
use repository_model::derive::{ActionPushView, Holds, LandSources, action_push_of, stack_push_blocker, stack_pushes, with_pull_request_sources};
use repository_model::one_shot::OneShot;
use repository_model::pull_request_facts::PullRequestWrite;
use repository_model::session::{SessionKey, Sessions};
use repository_model::state::landed_now;
use std::collections::BTreeMap;
use std::sync::Arc;
use sync_core::github_repository::GitHubRepository;
use tracing::instrument;

/// Moves the pull request `number` into `base` (`PATCH pulls/<n>`)
///
/// # Errors
/// What GitHub refused or failed with
#[instrument(skip(github, repository))]
pub async fn retarget(github: &GitHubService, repository_path: &str, repository: &GitHubRepository, number: u32, base: &str) -> Result<(), GitHubWriteError> {
  retarget_pull_request(github, repository_path, repository, number, base).await
}

/// The pull request `number` among `pull_requests` (of a virtual branch, or of the stack branch of a whole stack) with
/// the branch or the root it is of
pub(crate) fn find(pull_requests: &PullRequestsView, number: u32) -> Option<(&str, &PullRequest)> {
  pull_requests
    .pull_requests
    .iter()
    .chain(&pull_requests.stack_pull_requests)
    .find(|(_, pull_request)| pull_request.number == number)
    .map(|(name, pull_request)| (name.as_str(), pull_request))
}

/// What a write of one field of pull request `number` asks the registry for
pub(crate) fn field_write_request(intent: Intent, number: u32, field: PullRequestField) -> OperationRequest {
  OperationRequest {
    intent,
    resources: vec![Resource::PullRequest { number, field }],
    step: OperationStep::Writing,
    moves: Vec::new(),
  }
}

/// Runs a single-effect pull-request operation (`execute_disarm`, `execute_disable`): admits `request`, validates the
/// prepared plan against `accepted`, returns an empty outcome when the plan has no effect, otherwise executes `write`
/// and records its single effect
pub(crate) async fn run_single_effect<P, PFut, W, WFut>(
  registry: &Registry,
  key: &SessionKey,
  request: OperationRequest,
  accepted: Accepted,
  events: Arc<dyn EventSink>,
  prepare: P,
  write: W,
) -> Answer
where
  P: FnOnce() -> PFut,
  PFut: Future<Output = Result<Plan, ApiError>>,
  W: FnOnce() -> WFut,
  WFut: Future<Output = Result<Option<Version>, ApiError>>,
{
  run(registry, key, request, events, async |guard| {
    let plan = prepare().await?;
    check_admitted(guard, &accepted, &plan)?;
    let Some(effect) = plan.effects.first().cloned() else {
      return Ok(outcome_of(guard.id().clone(), Vec::new(), None, None, OperationResult::None));
    };
    let (status, version) = match write().await {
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

/// The plan of the retarget of the pull request `number` into `target` ("master") over `pull_requests`, the listing of
/// the session: `[Retarget]` of an open one into another base, nothing of one into the target already; a merged one is
/// refused; `None` for one the listing lacks or a closed one. Its fingerprint holds the pull request as listed
#[must_use]
pub fn retarget_plan(pull_requests: &PullRequestsView, number: u32, target: &str) -> Option<Plan> {
  let (branch, pull_request) = find(pull_requests, number)?;
  let mut blockers = Vec::new();
  let mut effects = Vec::new();
  match pull_request.state {
    PullRequestState::Closed => return None,
    PullRequestState::Merged => blockers.push(Reason::PullRequestMerged { number }),
    PullRequestState::Open if pull_request.base_ref_name != target => effects.push(PlannedEffect::Retarget {
      branch: branch.to_string(),
      number,
      from: pull_request.base_ref_name.clone(),
      to: target.to_string(),
    }),
    PullRequestState::Open => {}
  }
  Some(write_plan(Intent::Retarget { number }, effects, blockers, Some(number), [pull_request], []))
}

/// A plan of writes of pull requests that pushes nothing (a retarget, closes, a review), its fingerprint over the pull
/// requests and the robots it read; `pull_request` the one it is of
pub(crate) fn write_plan<'a>(
  intent: Intent,
  effects: Vec<PlannedEffect>,
  blockers: Vec<Reason>,
  pull_request: Option<u32>,
  pull_requests: impl IntoIterator<Item = &'a PullRequest>,
  robots: impl IntoIterator<Item = &'a PatronusRobot>,
) -> Plan {
  let mut plan = Plan {
    exits: Vec::new(),
    intent,
    fingerprint: Fingerprint(String::new()),
    lands: Vec::new(),
    effects,
    confirmations: Vec::new(),
    blockers,
    waits: Vec::new(),
    alternatives: None,
    pull_request,
    approvals_skipped_by: None,
  };
  plan.fingerprint = Witness::of(BTreeMap::new(), pull_requests, robots).fingerprint(&plan);
  plan
}

/// The plan of the retarget of the pull request `number` in the open session of `key`, into the branch of origin its
/// baseline tracks (`retarget_plan`)
pub async fn prepare_retarget(sessions: &Sessions, key: &SessionKey, number: u32) -> Option<Plan> {
  sessions
    .read(key, move |state, facts| {
      // before the first sync names the baseline, nothing names the target
      let target = baseline_on_remote(&state.header().baseline_branch).to_string();
      if target.is_empty() {
        return None;
      }
      retarget_plan(facts.pull_requests.view(), number, &target)
    })
    .await
    .flatten()
}

/// What a retarget asks the registry for: the base of the pull request, which a review request of it does not hold
pub(crate) fn retarget_request(number: u32) -> OperationRequest {
  OperationRequest {
    intent: Intent::Retarget { number },
    resources: vec![Resource::PullRequest {
      number,
      field: PullRequestField::Base,
    }],
    step: OperationStep::Retargeting,
    moves: Vec::new(),
  }
}

/// Runs the retarget of the pull request `number` in the session of `key` on the plan its caller accepted: admitted
/// over the operations of the session (it holds the base of the pull request: a review request of it runs beside, a
/// second retarget joins it), planned again, then the `PATCH` with the GitHub service and repository `services`
/// resolves; the new base into the session. A `PATCH` GitHub refused is the status of its effect in the outcome
///
/// # Errors
/// A pull request the session lacks, a changed plan, a refusal (a merged one), no GitHub repository of the branches
#[instrument(skip_all, fields(number))]
pub async fn execute_retarget(registry: &Registry, key: &SessionKey, number: u32, accepted: Accepted, services: &dyn ServiceHost, events: Arc<dyn EventSink>) -> Answer {
  let sessions = registry.sessions();
  run(registry, key, retarget_request(number), events, async |guard| {
    let plan = prepare_retarget(sessions, key, number).await.ok_or_else(|| {
      ApiError::new(
        ErrorCode::NoPullRequest,
        format!("Nothing was retargeted: the session lists no open pull request #{number}"),
      )
    })?;
    if let Some(Reason::PullRequestMerged { .. }) = plan.blockers.first() {
      return Err(ApiError::new(ErrorCode::Landed, format!("Nothing was retargeted: pull request #{number} is merged")));
    }
    check_admitted(guard, &accepted, &plan)?;
    let mut version = None;
    let mut records = Vec::with_capacity(plan.effects.len());
    for effect in plan.effects.clone() {
      let status = match &effect {
        PlannedEffect::Retarget { number, to, .. } => {
          let written = write_retarget(services, key, *number, to).await;
          match written {
            Ok(()) => {
              let write = PullRequestWrite::Retargeted {
                number: *number,
                base: to.clone(),
              };
              version = sessions.write_pull_request(key, write).await.or(version);
              EffectStatus::Done
            }
            Err(error) => EffectStatus::Failed { error },
          }
        }
        _ => EffectStatus::Skipped { reason: None },
      };
      records.push(EffectRecord::new(effect, status));
    }
    Ok(retarget_outcome(guard.id().clone(), records, version))
  })
  .await
}

/// The GitHub service of the session of `key` and the GitHub repository its branches are mirrored to
///
/// # Errors
/// No GitHub repository of the branches, a host without GitHub
pub(crate) async fn github_of(services: &dyn ServiceHost, key: &SessionKey) -> Result<(Arc<GitHubService>, GitHubRepository), ApiError> {
  let repository = services
    .github_repository(key)
    .await?
    .ok_or_else(|| ApiError::new(ErrorCode::InvalidArguments, UNKNOWN_GITHUB_REPOSITORY_MESSAGE))?;
  Ok((services.github(key)?, repository))
}

/// The `PATCH` of the retarget with the GitHub service and repository of the session of `key`
async fn write_retarget(services: &dyn ServiceHost, key: &SessionKey, number: u32, base: &str) -> Result<(), ApiError> {
  let (github, repository) = github_of(services, key).await?;
  retarget(&github, &key.worktree, &repository, number, base).await.map_err(|error| {
    let failure = github_failure(error);
    ApiError::new(failure.code, format!("Cannot retarget pull request #{number} to {base}: {}", failure.message))
  })
}

/// The outcome of a retarget: the retarget of the user's own pull request is no event of an object with a toast of its own
fn retarget_outcome(op: OperationId, effects: Vec<EffectRecord>, version: Option<Version>) -> Outcome {
  outcome_of(op, effects, None, version, OperationResult::None)
}

/// What the plan of a pull request or a review request reads: the sources of the session, and the push the branch of
/// its subject needs first (`derive::action_push_of`, in the order of the push button; a whole stack pushes its stack
/// branch, which no other branch goes with)
pub struct PullRequestFacts<'s, 'a> {
  pub sources: &'s LandSources<'a>,
  pub push: ActionPushView,
  /// The push sends a subject whose remote has it on an older baseline too (`RemoteStatusUpdate::older_base`), so the
  /// builds of the pull request test the current one: Create Pull Request… (`push` is decided so,
  /// `derive::action_push_of`); a review request leaves it, its reviewers see the same changes
  pub rebased: bool,
  /// All of the subject landed, as its next step says it (`repository_model::state::landed_now`): a merged pull request
  /// of it refuses a new one
  pub landed: bool,
}

/// The push a plan of a subject makes first, when its remote lacks work of it: the retargets of the pull requests of the
/// branches it pushes that go into a virtual branch (D3a), then the push
struct PushStep<'a> {
  /// The branch locally and on the remote, without `refs/heads/`: the head of its pull request
  head: String,
  /// `Retarget`s, then `Push`; empty when the remote has it all
  effects: Vec<PlannedEffect>,
  pushes: Vec<PushedRef>,
  /// The tips of the refs the push moves and leases
  refs: BTreeMap<String, Option<String>>,
  /// The pull requests it retargets, as listed
  retargeted: Vec<&'a PullRequest>,
  /// Why the push the remote needs can't be made for the user (`ActionPushView::blocker`)
  blocker: Option<Reason>,
}

/// The push `facts` say `subject` needs first (`PushStep`); `None` for a subject the table lacks, or a whole stack
/// that doesn't fork
fn push_step<'a>(facts: &PullRequestFacts<'_, 'a>, subject: &Subject) -> Option<PushStep<'a>> {
  let sources = facts.sources;
  let full = |branch: &str| to_final_branch_name(sources.prefix, branch).ok();
  let mut refs = BTreeMap::new();
  let mut lease = |full_name: &str, tip: Option<String>, remote: Option<String>| {
    refs.insert(format!("refs/heads/{full_name}"), tip);
    refs.insert(format!("refs/remotes/origin/{full_name}"), remote);
  };
  match subject {
    Subject::Branch { name } => {
      sources.table.branch(name)?;
      let head = full(name)?;
      let mut pushes = Vec::with_capacity(facts.push.branches.len());
      for branch in &facts.push.branches {
        let pushed = PushedRef::branch(sources.table, sources.prefix, branch, PushLease::Frozen)?;
        let remote = sources.remote.branches.get(branch).and_then(|remote| remote.remote_tip.clone());
        lease(&pushed.full_name, sources.table.tips.get(&pushed.full_name).cloned(), remote);
        pushes.push(pushed);
      }
      // the pull requests of what the push sends go into the target first, where every pull request of a virtual branch
      // goes (D3a): GitHub never compares the pushed commits with a branch the pull request no longer goes into
      let retargets: Vec<(&String, &PullRequest)> = facts
        .push
        .branches
        .iter()
        .filter_map(|branch| {
          let pull_request = sources
            .pull_requests
            .pull_requests
            .get(branch)
            .filter(|pull_request| pull_request.state == PullRequestState::Open)?;
          let layer_parent = sources.github_layers.get(branch).and_then(|layer| layer.parent.as_deref());
          matches!(layer_base_of(pull_request, sources.target, sources.prefix, layer_parent), PullRequestBase::Virtual { .. }).then_some((branch, pull_request))
        })
        .collect();
      let mut effects: Vec<PlannedEffect> = retargets
        .iter()
        .map(|(branch, pull_request)| PlannedEffect::Retarget {
          branch: (*branch).clone(),
          number: pull_request.number,
          from: pull_request.base_ref_name.clone(),
          to: sources.target.to_string(),
        })
        .collect();
      let retargeted = retargets.into_iter().map(|(_, pull_request)| pull_request).collect();
      if !pushes.is_empty() {
        effects.push(PlannedEffect::Push {
          branches: facts.push.branches.clone(),
          force: false,
        });
      }
      Some(PushStep {
        head,
        blocker: facts.push.blocker.clone(),
        effects,
        pushes,
        refs,
        retargeted,
      })
    }
    Subject::WholeStack { root } => {
      let stack = sources.table.stack(root)?;
      let remote = sources.remote.stacks.get(root);
      // of the table and the robots as they are now: what a view of another table says holds nothing; the menus disable
      // the write by the same blocker
      let holds = Holds {
        view: sources.view,
        robots: sources.robots,
      };
      let blocker = stack_push_blocker(holds, &sources.table.repository(), stack, remote, |member| {
        sources.table.branch(member).map(|branch| branch.commits.as_slice())
      });
      let mut effects = Vec::new();
      let mut pushes = Vec::new();
      // a stack branch only rebuilt on a newer baseline goes with the creation of its pull request, while nothing holds it
      let rebased = facts.rebased && blocker.is_none() && remote.is_some_and(|remote| remote.older_base);
      if stack_pushes(remote) || rebased {
        lease(&stack.branch_name, stack.tip.clone(), remote.and_then(|remote| remote.remote_tip.clone()));
        pushes.push(PushedRef::stack_branch(stack, PushLease::Frozen));
        effects.push(PlannedEffect::Push {
          branches: vec![root.clone()],
          force: false,
        });
      }
      Some(PushStep {
        head: stack.branch_name.clone(),
        effects,
        pushes,
        refs,
        retargeted: Vec::new(),
        blocker,
      })
    }
  }
}

/// A plan of `intent` of `subject`, with what its run needs
fn planned(intent: Intent, subject: &Subject, first: PushStep<'_>, mut effects: Vec<PlannedEffect>, blockers: Vec<Reason>, pull_requests: &[&PullRequest]) -> Planned {
  let mut all = first.effects;
  all.append(&mut effects);
  let number = match &intent {
    Intent::RequestReview { .. } => pull_requests.first().map(|pull_request| pull_request.number),
    _ => None,
  };
  let witness = Witness::of(first.refs, pull_requests.iter().copied().chain(first.retargeted), std::iter::empty::<&PatronusRobot>());
  let mut plan = Plan {
    exits: Vec::new(),
    intent,
    fingerprint: Fingerprint(String::new()),
    lands: Vec::new(),
    effects: all,
    confirmations: Vec::new(),
    blockers,
    waits: Vec::new(),
    alternatives: None,
    pull_request: number,
    approvals_skipped_by: None,
  };
  plan.fingerprint = witness.fingerprint(&plan);
  Planned {
    plan,
    witness,
    pushes: first.pushes,
    source_ref: format!("refs/heads/{}", first.head),
    merge_request: None,
    notes: Vec::new(),
    subject: subject.clone(),
    // no robot: the mode is of none
    mode: PatronusPushMode::RebaseAutosquash,
    stack_pull_requests: BTreeMap::new(),
  }
}

/// The plan of the creation of the pull request of `create.subject` over `facts`: its push first while its remote lacks
/// work of it (`push_step`: the retargets, the push), then the creation (`PlannedEffect::CreatePullRequest`), or with
/// `on_github` the wait until GitHub has the pushed branch (`PlannedEffect::WaitForMirror`, none without a push: GitHub
/// has what the remote has). A pull request GitHub already has of the head is found by the creation (`created: false`),
/// never refused here: the listing may lag. Of a layer of a stack of GitHub (`LandSources::github_layers`) the pull
/// requests of the layers below it that have none come first, bottom first, each into the branch below it
/// (`CreateLayerPullRequest`), its own goes into its parent's branch, and the stack of GitHub is linked last
/// (`LinkStack`). `None` for a subject the table lacks
#[must_use]
pub fn create_planned(facts: &PullRequestFacts<'_, '_>, create: &CreatePullRequest) -> Option<Planned> {
  let first = push_step(facts, &create.subject)?;
  let mut blockers: Vec<Reason> = first.blocker.iter().cloned().collect();
  // never a second pull request of a subject whose pull request refuses one, as the menus offer Open Pull Request in
  // its place (`creation_blocker`): GitHub would refuse it (422) after the push
  let listed = match &create.subject {
    Subject::Branch { name } => facts.sources.pull_requests.pull_requests.get(name),
    Subject::WholeStack { root } => facts.sources.pull_requests.stack_pull_requests.get(root),
  };
  if let Some(reason) = creation_blocker(listed, facts.landed) {
    blockers.insert(0, reason);
  }
  let pushes = !first.pushes.is_empty();
  let sources = facts.sources;
  let layer = match &create.subject {
    Subject::Branch { name } => sources.github_layers.get(name),
    Subject::WholeStack { .. } => None,
  };
  let full = |branch: &str| to_final_branch_name(sources.prefix, branch).ok();
  let then = match (create.on_github, pushes, layer) {
    (false, _, None) => vec![PlannedEffect::CreatePullRequest { base: None }],
    (false, _, Some(layer)) => {
      let base_of_layer = |branch: &str| {
        let at = layer.chain.iter().position(|name| name == branch)?;
        match at.checked_sub(1) {
          None => Some(sources.target.to_owned()),
          Some(below) => full(&layer.chain[below]),
        }
      };
      let mut effects: Vec<PlannedEffect> = layer
        .creates
        .iter()
        .filter_map(|branch| {
          Some(PlannedEffect::CreateLayerPullRequest {
            branch: branch.clone(),
            base: base_of_layer(branch)?,
          })
        })
        .collect();
      effects.push(PlannedEffect::CreatePullRequest {
        base: layer.parent.as_deref().and_then(full),
      });
      effects.push(PlannedEffect::LinkStack {
        chain: layer.chain.clone(),
        join: false,
      });
      effects
    }
    (true, true, _) => vec![PlannedEffect::WaitForMirror { branch: first.head.clone() }],
    (true, false, _) => Vec::new(),
  };
  let mut planned = planned(Intent::CreatePullRequest(create.clone()), &create.subject, first, then, blockers, &[]);
  if let Some(layer) = layer {
    planned.stack_pull_requests = layer
      .chain
      .iter()
      .filter_map(|branch| {
        let pull_request = sources.pull_requests.pull_requests.get(branch)?;
        (pull_request.state == PullRequestState::Open).then(|| (branch.clone(), pull_request.clone()))
      })
      .collect();
  }
  Some(planned)
}

/// The open pull request of `subject` (of its branch, or of the stack branch of its whole stack) among `facts`
fn open_pull_request_of<'a>(facts: &PullRequestFacts<'_, 'a>, subject: &Subject) -> Option<&'a PullRequest> {
  let pull_requests = facts.sources.pull_requests;
  match subject {
    Subject::Branch { name } => pull_requests.pull_requests.get(name),
    Subject::WholeStack { root } => pull_requests.stack_pull_requests.get(root),
  }
  .filter(|pull_request| pull_request.state == PullRequestState::Open)
}

/// The plan of the review request of the open pull request of `subject` over `facts`, asking `reviewers` (none: the
/// code owners Request Review… preselects, `domain_policy::review::candidates` over the readiness of the subject): its
/// push first while the remote lacks work of the subject, so the reviewers see the commits (D5), only when `push_first`
/// says so (else `NeedsPush` refuses it), then the request (`PlannedEffect::RequestReviewers`; none when each code owner
/// of a missing group is asked already). A draft refuses it (a draft asks nobody), and so does a missing group whose code
/// owners have no GitHub login (`NoReviewer`). `None` for a subject without an open pull request
#[must_use]
pub fn review_planned(facts: &PullRequestFacts<'_, '_>, subject: &Subject, reviewers: &[String], push_first: bool) -> Option<Planned> {
  let pull_request = open_pull_request_of(facts, subject)?;
  let first = push_step(facts, subject)?;
  let mut blockers = Vec::new();
  if pull_request.is_draft {
    blockers.push(Reason::Draft { number: pull_request.number });
  }
  let (asked, without_reviewer) = if reviewers.is_empty() {
    let readiness = (facts.sources.readiness)(&subject.key())
      .and_then(|fact| fact.value.as_ref())
      .map(|answer| &answer.readiness);
    let Candidates { candidates, without_reviewer } = candidates(readiness, pull_request);
    let chosen = candidates.into_iter().filter(|candidate| candidate.preselected).map(|candidate| candidate.login).collect();
    (chosen, without_reviewer)
  } else {
    (unique_reviewers(reviewers), Vec::new())
  };
  // a missing group whose code owners have no login to ask is for the user to name; one asked already waits for them
  if asked.is_empty() && !without_reviewer.is_empty() {
    blockers.push(Reason::NoReviewer { groups: without_reviewer });
  }
  // a push the user decides (it drops remote commits) or that can't be made is said as such, `--push` or not
  if let Some(blocker) = &first.blocker {
    blockers.push(blocker.clone());
  } else if !first.pushes.is_empty() && !push_first {
    blockers.push(Reason::NeedsPush {
      branch: subject.name().to_string(),
    });
  }
  let intent = Intent::RequestReview {
    subject: subject.clone(),
    reviewers: reviewers.to_vec(),
    push_first,
  };
  // nobody left to ask (each code owner of a missing group is asked already): the request asks nobody, its push still
  // goes
  let request = (!asked.is_empty()).then_some(PlannedEffect::RequestReviewers {
    number: pull_request.number,
    reviewers: asked,
  });
  Some(planned(intent, subject, first, request.into_iter().collect(), blockers, &[pull_request]))
}

/// `logins` trimmed, each once (GitHub logins ignore the case), in their order
fn unique_reviewers(logins: &[String]) -> Vec<String> {
  let mut unique: Vec<String> = Vec::new();
  for login in logins.iter().map(|login| login.trim()).filter(|login| !login.is_empty()) {
    if !unique.iter().any(|known| known.eq_ignore_ascii_case(login)) {
      unique.push(login.to_string());
    }
  }
  unique
}

/// The plan of the pull request or review request `intent` in the open session of `key`, over the facts it holds now
/// (`create_planned`, `review_planned`); `None` for a session that is not open, before its first table and before the
/// first sync names the target, for a subject its table lacks, or one without an open pull request to review
pub async fn prepare_planned(sessions: &Sessions, key: &SessionKey, intent: &Intent) -> Option<Planned> {
  let (prefix, intent) = (key.prefix.clone(), intent.clone());
  sessions
    .read(key, move |state, facts| {
      with_pull_request_sources(state, facts, &prefix, |sources| {
        if sources.target.is_empty() {
          return None;
        }
        planned_of(
          sources,
          |name, rebased| action_push_of(state, facts, name, rebased),
          |key| landed_now(state, facts, key),
          &intent,
        )
      })
      .flatten()
    })
    .await
    .flatten()
}

/// The plan of `intent` over `sources`, `push` the push the branch of its subject needs first (with the branches on an
/// older baseline for Create Pull Request…, its second argument), `landed` whether all of a subject landed by its key, as
/// its next step says it; `None` for another intent
pub fn planned_of(sources: &LandSources<'_>, push: impl FnOnce(&str, bool) -> ActionPushView, landed: impl FnOnce(&str) -> bool, intent: &Intent) -> Option<Planned> {
  let link;
  let subject = match intent {
    Intent::CreatePullRequest(create) => &create.subject,
    Intent::RequestReview { subject, .. } => subject,
    Intent::LinkStack { branch } => {
      link = Subject::branch(branch);
      &link
    }
    _ => return None,
  };
  // the builds of a new pull request test the current baseline: a subject only rebuilt on it is pushed first
  let rebased = matches!(intent, Intent::CreatePullRequest(_));
  let facts = PullRequestFacts {
    sources,
    push: match subject {
      Subject::Branch { name } => push(name, rebased),
      Subject::WholeStack { .. } => ActionPushView::default(),
    },
    rebased,
    landed: landed(&subject.key()),
  };
  let planned = match intent {
    Intent::CreatePullRequest(create) => create_planned(&facts, create),
    Intent::RequestReview { subject, reviewers, push_first } => review_planned(&facts, subject, reviewers, *push_first),
    Intent::LinkStack { branch } => link_planned(&facts, branch),
    _ => None,
  };
  planned.map(|planned| planned.keeping(sources.remote, sources.prefix))
}

/// The plan of Link GitHub Stack of `branch` over `facts` (`Intent::LinkStack`): the push of what the chain below it
/// lacks on the remote first (the bases of its layers), then the link of its stack with `join`, an old pull request into
/// the target above the bottom retargeted into the branch below it (`LinkStack`); no effect while the stack is in line.
/// `None` for a branch that is no layer of a stack of GitHub
#[must_use]
pub fn link_planned(facts: &PullRequestFacts<'_, '_>, branch: &str) -> Option<Planned> {
  let sources = facts.sources;
  let layer = sources.github_layers.get(branch)?;
  let subject = Subject::branch(branch);
  let first = push_step(facts, &subject)?;
  let blockers: Vec<Reason> = first.blocker.iter().cloned().collect();
  let open = |name: &str| {
    sources
      .pull_requests
      .pull_requests
      .get(name)
      .filter(|pull_request| pull_request.state == PullRequestState::Open)
  };
  let chain: Vec<&str> = layer.chain.iter().map(String::as_str).collect();
  let writes = stack_writes(&chain, open, sources.target, sources.prefix, true);
  let link = (!writes.is_empty()).then(|| PlannedEffect::LinkStack {
    chain: layer.chain.clone(),
    join: true,
  });
  let layers: Vec<&PullRequest> = chain.iter().filter_map(|name| open(name)).collect();
  let mut planned = planned(
    Intent::LinkStack { branch: branch.to_owned() },
    &subject,
    first,
    link.into_iter().collect(),
    blockers,
    &layers,
  );
  planned.stack_pull_requests = chain.iter().filter_map(|name| Some(((*name).to_owned(), open(name)?.clone()))).collect();
  Some(planned)
}

/// The plan of the pull request or review request `intent` over the one-shot session of a command (`brd request-review`)
/// as it is now: no read; `None` as `prepare_planned`
#[must_use]
pub fn one_shot_planned(session: &OneShot, host: &LandHost<'_>, intent: &Intent) -> Option<Planned> {
  with_one_shot_sources(session, host, |sources| {
    planned_of(
      sources,
      |name, rebased| action_push_of(session.state(), session.facts(), name, rebased),
      |key| landed_now(session.state(), session.facts(), key),
      intent,
    )
  })
}

/// What a pull request intent asks the registry for: the head of its subject (a creation of it, or a push of it, waits
/// for the one before and is decided again), or the reviewers of the pull request a review request writes (a retarget
/// of it runs beside), with the refs its push writes and the bases it retargets (of `planned`, its plan as the session
/// has it now); the move of the row of its subject from the click on
pub(crate) fn pull_request_request(intent: &Intent, planned: Option<&Planned>) -> OperationRequest {
  let mut resources = Vec::new();
  let mut moves = Vec::new();
  if let Some(planned) = planned {
    let subject = planned.subject.key();
    if matches!(intent, Intent::LinkStack { .. }) {
      // the bases of the layers it links: a retarget of one of them waits for it
      resources.extend(planned.stack_pull_requests.values().map(|pull_request| Resource::PullRequest {
        number: pull_request.number,
        field: PullRequestField::Base,
      }));
    } else if let Some(number) = planned.plan.pull_request {
      resources.push(Resource::PullRequest {
        number,
        field: PullRequestField::Reviewers,
      });
      moves.push(RunningMove::RequestingReview { subject, number });
    } else {
      resources.push(Resource::Ref {
        name: planned.source_ref.trim_start_matches("refs/heads/").to_string(),
      });
      moves.push(RunningMove::CreatingPullRequest { subject });
    }
    for pushed in &planned.pushes {
      let name = Resource::Ref { name: pushed.full_name.clone() };
      if !resources.contains(&name) {
        resources.push(name);
      }
    }
    // the bases it retargets, and of the layers its link brings in line
    resources = with_all(resources, remote_holds(planned));
  }
  OperationRequest {
    intent: intent.clone(),
    resources,
    step: OperationStep::Checking,
    moves,
  }
}

/// What a pull request intent of a session of `prefix` holds with no plan as the session has it (the frame of an earlier
/// run, a subject the table lacks): the head of the subject it opens or asks a review of; what its plan once admitted
/// needs more it holds then (`engine::Holding::cover`)
fn unplanned_holds(prefix: &str, intent: &Intent) -> Vec<Resource> {
  let subject = match intent {
    Intent::CreatePullRequest(create) => &create.subject,
    Intent::RequestReview { subject, .. } => subject,
    _ => return Vec::new(),
  };
  let name = match subject {
    Subject::WholeStack { root } => to_stack_branch_name(prefix, root),
    Subject::Branch { name } => to_final_branch_name(prefix, name),
  };
  name.ok().map(|name| Resource::Ref { name }).into_iter().collect()
}

/// The intent has no plan in the session: "Nothing was pushed or created: the last sync has no auth"
fn no_plan(intent: &Intent) -> ApiError {
  match intent {
    Intent::RequestReview { subject, .. } => ApiError::new(
      ErrorCode::NoPullRequest,
      format!("Nothing was pushed or requested: {} has no open pull request", subject.words()),
    ),
    Intent::CreatePullRequest(create) => ApiError::new(
      ErrorCode::UnknownBranch,
      format!("Nothing was pushed or created: the last sync has no {}", create.subject.words()),
    ),
    Intent::LinkStack { branch } => ApiError::new(ErrorCode::InvalidArguments, format!("Nothing was linked: {branch} is no layer of a stack of GitHub")),
    _ => ApiError::new(ErrorCode::InvalidArguments, "No pull request intent"),
  }
}

/// Runs the creation of a pull request or a review request (`intent`) in the session of `key` on the plan its caller
/// accepted: admitted over the operations of the session with what its plan as the session has it now holds (a second
/// click of the same joins it), then planned again and run as a start runs (`land_execute::run_planned`: the witness,
/// the lock only for the freeze of its push, the retargets and the push after it, then its last effect) over the
/// services of `services` (`pull_request_start`: no Patronus needed), its steps in the view and its outcome to
/// `events`; the pull request it opened and the reviewers it asked go into the session
///
/// # Errors
/// What refuses it before its first effect, a subject the session has no plan of, a session that closed, no GitHub
/// repository of the branches
#[instrument(skip_all)]
pub async fn execute_pull_request(registry: &Registry, key: &SessionKey, intent: Intent, accepted: Accepted, services: &dyn ServiceHost, events: Arc<dyn EventSink>) -> Answer {
  let sessions = registry.sessions();
  let planned = prepare_planned(sessions, key, &intent).await;
  let mut request = pull_request_request(&intent, planned.as_ref());
  if planned.is_none() {
    request.resources = unplanned_holds(&key.prefix, &intent);
  }
  let mut holding = Holding::new(request.resources.clone());
  run(registry, key, request, events, async |guard| {
    let mut replan = Replan::after(wait_for_facts(sessions, key, guard, Ahead::head(), SyncWait::Running).await?.waited);
    let start = pull_request_start(services, sessions, key).await?;
    // decided again once admitted: an operation it waited for changed what it decides on; what it holds more is held
    // before its first effect
    loop {
      let planned = prepare_planned(sessions, key, &intent).await.ok_or_else(|| no_plan(&intent))?;
      let needs = pull_request_request(&intent, Some(&planned)).resources;
      if holding.covers(guard, &needs, &intent, &mut replan.waited).await?
        && let Some(answer) = run_planned_in(guard, (sessions, key), &start, planned, &accepted, &mut replan).await
      {
        return answer;
      }
    }
  })
  .await
}

#[cfg(test)]
#[path = "pull_request_test.rs"]
pub(crate) mod pull_request_test;
