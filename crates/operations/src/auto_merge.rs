//! Cancel Auto-Merge (`Intent::DisableAutoMerge`, openspec/specs/branch/landing-routes/spec.md, "Merge"): the auto-merge of an
//! open pull request of the session, which a start of the pull-request route enabled (`PlannedEffect::EnableAutoMerge`),
//! is disabled on GitHub, so GitHub merges it no more by itself. It holds the auto-merge of the pull request
//! (`PullRequestField::AutoMerge`), so a second cancel joins it and a retarget or a review request of the same pull
//! request runs beside; its write goes into the session at once (`PullRequestWrite::AutoMerge`).

use crate::{
  events::EventSink,
  land_execute::Accepted,
  pull_request::{field_write_request, find, github_of, run_single_effect, write_plan},
  registry::{Answer, OperationRequest, Registry},
  robot_start::github_failure,
};
use domain_types::error::{ApiError, ErrorCode};
use domain_types::landing::PlannedEffect;
use domain_types::operation::{Intent, Plan, PullRequestField};
use domain_types::pull_request::PullRequestState;
use domain_types::reason::Reason;
use domain_types::session::PullRequestsView;
use remote_facts::pull_request_writes::{MergeWrite, disable_auto_merge};
use remote_facts::service_sources::ServiceHost;
use repository_model::pull_request_facts::PullRequestWrite;
use repository_model::session::{SessionKey, Sessions};
use std::sync::Arc;
use tracing::instrument;

/// The plan of the cancel of the auto-merge of the pull request `number` over `pull_requests`, the listing of the
/// session: `[DisableAutoMerge]` of an open one whose auto-merge is enabled, nothing of one without it; a merged one is
/// refused; `None` for one the listing lacks or a closed one. Its fingerprint holds the pull request as listed
#[must_use]
pub fn disable_plan(pull_requests: &PullRequestsView, number: u32) -> Option<Plan> {
  let (_, pull_request) = find(pull_requests, number).filter(|(_, pull_request)| pull_request.state != PullRequestState::Closed)?;
  let merged = pull_request.state == PullRequestState::Merged;
  let blockers = if merged { vec![Reason::PullRequestMerged { number }] } else { Vec::new() };
  let effects: Vec<PlannedEffect> = pull_request
    .auto_merge
    .filter(|_| !merged)
    .map(|_| PlannedEffect::DisableAutoMerge { number })
    .into_iter()
    .collect();
  Some(write_plan(Intent::DisableAutoMerge { number }, effects, blockers, Some(number), [pull_request], []))
}

/// The plan of the cancel of the auto-merge of the pull request `number` in the open session of `key` (`disable_plan`)
pub async fn prepare_disable(sessions: &Sessions, key: &SessionKey, number: u32) -> Option<Plan> {
  sessions.read(key, move |_, facts| disable_plan(facts.pull_requests.view(), number)).await.flatten()
}

/// What a cancel of an auto-merge asks the registry for: the auto-merge of the pull request
pub(crate) fn disable_request(number: u32) -> OperationRequest {
  field_write_request(Intent::DisableAutoMerge { number }, number, PullRequestField::AutoMerge)
}

/// Runs the cancel of the auto-merge of the pull request `number` in the session of `key` on the plan its caller
/// accepted: admitted over the operations of the session, planned again, then the mutation with the GitHub service and
/// repository `services` resolves; the auto-merge off into the session. What GitHub refused is the status of its effect
///
/// # Errors
/// A pull request the session lacks, a changed plan, a merged one, no GitHub repository of the branches
#[instrument(skip_all, fields(number))]
pub async fn execute_disable(registry: &Registry, key: &SessionKey, number: u32, accepted: Accepted, services: &dyn ServiceHost, events: Arc<dyn EventSink>) -> Answer {
  let sessions = registry.sessions();
  run_single_effect(
    registry,
    key,
    disable_request(number),
    accepted,
    events,
    || async {
      let nothing = |why: String| format!("Nothing was canceled: {why}");
      let plan = prepare_disable(sessions, key, number)
        .await
        .ok_or_else(|| ApiError::new(ErrorCode::NoPullRequest, nothing(format!("the session lists no open pull request #{number}"))))?;
      if !plan.blockers.is_empty() {
        return Err(ApiError::new(ErrorCode::Landed, nothing(format!("pull request #{number} is merged"))));
      }
      Ok(plan)
    },
    || async {
      write_disable(services, key, number).await?;
      Ok(sessions.write_pull_request(key, PullRequestWrite::AutoMerge { number, method: None }).await)
    },
  )
  .await
}

/// The mutation of the cancel with the GitHub service and repository of the session of `key`
async fn write_disable(services: &dyn ServiceHost, key: &SessionKey, number: u32) -> Result<(), ApiError> {
  let (github, repository) = github_of(services, key).await?;
  let written = disable_auto_merge(&github, &key.worktree, &repository, number).await;
  written.map(|_: MergeWrite| ()).map_err(|error| {
    let failure = github_failure(error);
    ApiError::new(failure.code, format!("Cannot cancel the auto-merge of pull request #{number}: {}", failure.message))
  })
}

#[cfg(test)]
#[path = "auto_merge_test.rs"]
mod auto_merge_test;
