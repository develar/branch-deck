//! The fixtures of the code-owner review and of the GitHub conversation of a pull request: what the Patronus pre-check
//! answers by branch (`POST /repositories/{id}/review-answers`, in the wire form the real client reads), how the Patronus
//! bot answers a `/patronus` comment (`/patronus-replies`), the pull requests of the review requests in the fake GitHub,
//! and a scripted answer of the fake GitHub for a failure no state of it gives (`/github-answer`).

use crate::remote_fixtures::{FixtureResult, host_of, unknown_repository};
use crate::remote_host::HeldAnswer;
use crate::state::{AppState, ReviewRequestsFixture};
use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use domain_types::error::ApiError;
use domain_types::patronus::{PatronusCommandReply, PatronusMergeRequest, PatronusReviewRequirement, PatronusReviewer, ReviewerApprovalState};
use domain_types::pull_request::{PullRequest, PullRequestState, Reviewer, ReviewerState};
use domain_types::review_request::{
  ClosedReviewsResult, LinkedAnswer, LinkedPullRequest, ReviewEntry, ReviewInvolvement, ReviewRequest, ReviewRequestsResult, ReviewSearch, ReviewsAnswer,
};
use git_ops::ownership::read_file_owners;
use git_ops::revs::ref_tips;
use github::fake_github::FakeAnswer;
use github::fake_repository::{FakePull, reviewer_nodes};
use patronus::client::PreMergeCheckResponse;
use patronus::review::to_requirement;
use repository_model::session::SessionKey;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use sync_utils::timestamp::format_utc_timestamp;

/// What the Patronus pre-check answers for the branches of a test repository
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReviewAnswersFixture {
  /// By virtual branch name, or `stack:<root>` for the stack branch of the whole stack: the answer for a pre-check
  /// whose newest commit is the tip of that branch; `request:<number>`: the answer for a pre-check of that pull request
  /// of someone else (a review window shows it). Any other branch: the owners of the files it changes by the
  /// `OWNERSHIP` files of the target, one group per owner, none approved, as a Patronus that doesn't evaluate pull
  /// requests answers
  #[serde(default)]
  pub answers: HashMap<String, PatronusReviewRequirement>,
  /// The merge request Space finds open for every branch (`GET /app/rest/v1/space/merge-requests`), whose approvals a
  /// repository only on Space counts; none by default
  #[serde(default)]
  pub merge_request: Option<MergeRequestFixture>,
}

/// The Space merge request of every branch and what the pre-check answers asked with its review (the approvals of it
/// counted), by branch as `answers`; without one of a branch, as asked without the review
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MergeRequestFixture {
  pub request: PatronusMergeRequest,
  #[serde(default)]
  pub answers: HashMap<String, PatronusReviewRequirement>,
}

/// What the pre-check answers by branch, in wire form: asked without a review, and asked with the review of the Space
/// merge request
#[derive(Clone, Debug, Default)]
pub struct ReviewAnswers {
  pub plain: HashMap<String, Value>,
  pub with_review: HashMap<String, Value>,
}

/// `requirement` as Patronus answers the pre-check of a branch with a GitHub pull request, after a check that the real
/// parser reads it back (`to_requirement`): an answer Patronus could not give fails, e.g. a merge request (Space only)
/// or a skipped review (the app's own)
pub fn fixture_review_answer(requirement: &PatronusReviewRequirement) -> anyhow::Result<Value> {
  let groups: Vec<Value> = requirement
    .groups
    .iter()
    .map(|group| {
      let mut wire = json!({
        "groupName": group.name,
        "reviewers": group.reviewers.iter().map(fixture_reviewer).collect::<Vec<_>>(),
        "requiredApprovals": group.required_approvals,
        "collectedApprovals": group.collected_approvals,
        "approved": group.approved,
        "selfApprovalAllowed": group.self_approval_allowed,
      });
      // a branch-wide group reviews every changed path: Patronus names none; a group without either is of a legacy rule
      if group.branch_wide || !group.paths.is_empty() {
        wire["branchWide"] = json!(group.branch_wide);
      }
      if !group.paths.is_empty() {
        wire["paths"] = json!(group.paths);
      }
      wire
    })
    .collect();
  let wire = json!({"approvalRequired": requirement.required, "reviewerGroups": groups});
  let back = to_requirement(&serde_json::from_value::<PreMergeCheckResponse>(wire.clone())?, None);
  anyhow::ensure!(back == *requirement, "Patronus can't answer {requirement:?}: the real parser reads {back:?}");
  Ok(wire)
}

fn fixture_reviewer(reviewer: &PatronusReviewer) -> Value {
  let state = reviewer.approval_state.map(|state| match state {
    ReviewerApprovalState::Approved => "APPROVED",
    ReviewerApprovalState::AuthorSelfApproved => "AUTHOR_SELF_APPROVED",
    ReviewerApprovalState::Reviewing => "REVIEWING",
    ReviewerApprovalState::NotAdded => "NOT_ADDED",
    ReviewerApprovalState::NotEligible => "NOT_ELIGIBLE",
  });
  json!({
    "spaceUsername": reviewer.username,
    "fullName": reviewer.full_name,
    "githubUsername": reviewer.github_login,
    "isAvailable": reviewer.available,
    "isSuggested": reviewer.suggested,
    "approvalState": state,
  })
}

/// What the fake Patronus answers the pre-check `body` of the test repository at `repository_path` (its hook): the
/// answer of the fixture branch whose tip is the newest commit of the request, else the owners of the paths it changes
/// (`ReviewAnswersFixture`). Branches and `OWNERSHIP` files are read as they are when Patronus is asked
pub fn review_check_answer(git: &git_executor::git_command_executor::GitCommandExecutor, repository_path: &str, answers: &ReviewAnswers, body: &Value) -> (u16, Value) {
  // asked with the review of a merge request, its approvals count
  let answers = if body["spaceReviewKey"].is_string() && !answers.with_review.is_empty() {
    &answers.with_review
  } else {
    &answers.plain
  };
  match answer_for(git, repository_path, answers, body) {
    Ok(answer) => (200, answer),
    Err(error) => (500, json!({"error": "INTERNAL_ERROR", "description": format!("{error:#}")})),
  }
}

fn answer_for(git: &git_executor::git_command_executor::GitCommandExecutor, repository_path: &str, answers: &HashMap<String, Value>, body: &Value) -> anyhow::Result<Value> {
  let commits = body["commits"].as_array().cloned().unwrap_or_default();
  // newest first: the tip of the branch asked about
  let tip = commits.first().and_then(|commit| commit["hash"].as_str()).unwrap_or_default();
  // a pull request of someone else, by its number: its head is no branch of the prefix
  let pull_request = body["githubPullRequest"]["number"].as_u64();
  if let Some(answer) = pull_request.and_then(|number| answers.get(&format!("request:{number}"))) {
    return Ok(answer.clone());
  }
  let target = body["targetBranch"].as_str().unwrap_or("master");
  // the code owners of the target decide: its branch of origin, else the local one
  let origin_target = format!("refs/remotes/origin/{target}");
  let local_target = format!("refs/heads/{target}");
  let branches: Vec<(String, &Value)> = if answers.is_empty() {
    Vec::new()
  } else {
    let prefix = crate::state::read_local_branch_prefix(git, repository_path)?.prefix;
    answers
      .iter()
      .filter(|(key, _)| !key.starts_with("request:"))
      .map(|(key, answer)| {
        let branch = key
          .strip_prefix("stack:")
          .map_or_else(|| format!("refs/heads/{prefix}/virtual/{key}"), |root| format!("refs/heads/{prefix}/stack/{root}"));
        (branch, answer)
      })
      .collect()
  };
  // the tips of the answered branches and of the target from one `for-each-ref`, not one `rev-parse` per ref
  let mut names: Vec<&str> = branches.iter().map(|(branch, _)| branch.as_str()).collect();
  names.extend([origin_target.as_str(), local_target.as_str()]);
  let tips = ref_tips(git, repository_path, &names)?;
  if let Some((_, answer)) = branches.iter().find(|(branch, _)| tips.get(branch).map(String::as_str) == Some(tip)) {
    return Ok((*answer).clone());
  }
  let paths: Vec<String> = commits
    .iter()
    .flat_map(|commit| commit["changedPaths"].as_array().cloned().unwrap_or_default())
    .filter_map(|path| path.as_str().map(str::to_string))
    .collect::<BTreeSet<_>>()
    .into_iter()
    .collect();
  let target_ref = if tips.contains_key(&origin_target) { origin_target } else { local_target };
  // as Patronus answers an ownership rule: one group per owner with the paths it owns
  let mut owners: BTreeMap<String, Vec<String>> = BTreeMap::new();
  for owner in read_file_owners(git, repository_path, &target_ref, &paths)? {
    owners.entry(owner.owner).or_default().push(owner.path);
  }
  let groups: Vec<Value> = owners
    .iter()
    .map(|(owner, paths)| json!({"groupName": owner, "reviewers": [], "paths": paths, "branchWide": false}))
    .collect();
  Ok(json!({"approvalRequired": !groups.is_empty(), "reviewerGroups": groups}))
}

/// Sets what the Patronus pre-check answers by branch from now on (`ReviewAnswersFixture`)
pub async fn set_review_answers(Path(id): Path<String>, State(state): State<Arc<AppState>>, Json(fixture): Json<ReviewAnswersFixture>) -> FixtureResult {
  let (host, _) = host_of(&state, &id)?;
  let wire = |answers: &HashMap<String, PatronusReviewRequirement>| {
    answers
      .iter()
      .map(|(branch, requirement)| Ok((branch.clone(), fixture_review_answer(requirement)?)))
      .collect::<anyhow::Result<HashMap<_, _>>>()
      .map_err(|e| (StatusCode::UNPROCESSABLE_ENTITY, format!("{e:#}")))
  };
  let answers = ReviewAnswers {
    plain: wire(&fixture.answers)?,
    with_review: fixture
      .merge_request
      .as_ref()
      .map(|merge_request| wire(&merge_request.answers))
      .transpose()?
      .unwrap_or_default(),
  };
  host.set_review_answers(answers);
  let merge_request = fixture.merge_request.map(|merge_request| json!(merge_request.request));
  *host.patronus().merge_request.lock().expect("merge request lock") = merge_request;
  Ok(StatusCode::OK)
}

/// The readiness reads of the sessions (`calls`: the subjects and the recheck of each, `TestFactSources::readiness`), and the pre-checks
/// that reached the fake Patronus (`checks`: the tip and the pull request of each), in order
pub async fn get_review_answers(Path(id): Path<String>, State(state): State<Arc<AppState>>) -> Result<Json<Value>, (StatusCode, String)> {
  let calls = {
    let repo = state.repositories.get(&id).ok_or_else(unknown_repository)?;
    repo.review_readiness_calls.lock().expect("review readiness calls lock").clone()
  };
  let (host, _) = host_of(&state, &id)?;
  let fake = host.patronus();
  let tips = fake.checked_tips.lock().expect("checked tips lock").clone();
  let pull_requests = fake.checked_pull_requests.lock().expect("checked pull requests lock").clone();
  let checks: Vec<Value> = tips
    .into_iter()
    .zip(pull_requests)
    .map(|(tip, pull_request)| json!({"tip": tip, "pullRequest": pull_request}))
    .collect();
  Ok(Json(json!({"calls": calls, "checks": checks})))
}

/// How the Patronus bot answers a `/patronus` comment, by pull request number (`PatronusCommandReply`); accepted for a
/// pull request not named
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PatronusRepliesFixture {
  pub replies: BTreeMap<u32, PatronusCommandReply>,
}

pub async fn set_patronus_replies(Path(id): Path<String>, State(state): State<Arc<AppState>>, Json(fixture): Json<PatronusRepliesFixture>) -> FixtureResult {
  host_of(&state, &id)?.0.set_patronus_replies(fixture.replies);
  Ok(StatusCode::OK)
}

/// A scripted answer of the fake GitHub to `method path` from now on, before its state: a failure no state gives
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GitHubAnswerFixture {
  pub method: String,
  /// Without the query, e.g. `/repos/acme/monorepo/pulls/101/reviews`
  pub path: String,
  pub status: u16,
  pub body: Value,
}

pub async fn set_github_answer(Path(id): Path<String>, State(state): State<Arc<AppState>>, Json(fixture): Json<GitHubAnswerFixture>) -> FixtureResult {
  host_of(&state, &id)?
    .0
    .github()
    .answer(&fixture.method, &fixture.path, FakeAnswer::status(fixture.status, fixture.body));
  Ok(StatusCode::OK)
}

/// The pull requests of the review requests as the fake GitHub holds them, open, of their authors, the user asked to
/// review; an empty head is the tip of the branch the request names when GitHub is asked
pub fn review_request_pulls(result: &ReviewRequestsResult) -> Vec<FakePull> {
  result.requests.iter().map(review_request_pull).collect()
}

/// Every pull request of the fixture the fake GitHub has: the requests, the rest of Reviews and those a link can name,
/// with the node GraphQL answers for each asked by its number
pub fn fixture_pulls(fixture: &ReviewRequestsFixture) -> (Vec<FakePull>, BTreeMap<u32, Value>) {
  let result = &fixture.result;
  let others = result
    .others
    .iter()
    .flat_map(|others| others.team.entries.iter().chain(&others.reviewed.entries).chain(&others.authored.entries));
  let mut requests: Vec<(&ReviewRequest, bool)> = result.requests.iter().map(|request| (request, true)).collect();
  requests.extend(result.answered.iter().map(|answered| (&answered.request, true)));
  requests.extend(others.map(|entry| (&entry.request, true)));
  requests.extend(fixture.linkable.iter().map(|pull| (&pull.request, !pull.closed && !pull.request.is_closed())));
  requests.extend(fixture.closed.iter().map(|entry| (&entry.request, false)));
  let pulls = requests.iter().map(|(request, _)| review_request_pull(request)).collect();
  let nodes = requests.iter().map(|(request, open)| (request.number, pull_request_node(request, *open))).collect();
  (pulls, nodes)
}

/// The rest of Reviews the session of a test repository reads while the Reviews view shows: that of the fixture, and
/// each link of the user as the fixture has its pull request (open, merged or closed, or none)
pub fn fixture_reviews(fixture: &ReviewRequestsFixture, links: &[LinkedPullRequest]) -> ReviewsAnswer {
  let mut answer = fixture.result.others.clone().unwrap_or_default();
  let known = |number: u32| {
    let others = answer
      .team
      .entries
      .iter()
      .chain(&answer.reviewed.entries)
      .chain(&answer.authored.entries)
      .map(|entry| (&entry.request, true));
    let requests = fixture.result.requests.iter().map(|request| (request, true));
    let linkable = fixture.linkable.iter().map(|pull| (&pull.request, !pull.closed && !pull.request.is_closed()));
    others
      .chain(requests)
      .chain(linkable)
      .find(|(request, _)| request.number == number)
      .map(|(request, open)| (request.clone(), open))
  };
  let mut links = links.to_vec();
  links.sort_by_key(|link| std::cmp::Reverse(link.linked_at));
  let linked = links
    .iter()
    .map(|link| match known(link.number) {
      Some((request, true)) => LinkedAnswer::Open {
        entry: Box::new(ReviewEntry {
          request,
          involvement: ReviewInvolvement::Linked { linked_at: link.linked_at },
        }),
      },
      Some((_, false)) => LinkedAnswer::Closed { number: link.number },
      None => LinkedAnswer::Missing { number: link.number },
    })
    .collect();
  answer.linked = linked;
  answer
}

/// The node of `request` as the GraphQL of Reviews reads it (`remote_facts::reviews`)
fn pull_request_node(request: &ReviewRequest, open: bool) -> Value {
  let review = request.reviewed_commit.as_ref().map(|commit| {
    let state = match request.reviewed_state {
      Some(ReviewerState::Approved) => "APPROVED",
      Some(ReviewerState::ChangesRequested) => "CHANGES_REQUESTED",
      _ => "COMMENTED",
    };
    serde_json::json!({"state": state, "submittedAt": "2026-01-01T00:00:00Z", "commit": {"oid": commit}})
  });
  let (latest_reviews, review_requests) = reviewer_nodes(&request.reviewers);
  let time = format_utc_timestamp;
  serde_json::json!({
    "number": request.number,
    "title": request.title,
    "url": request.url,
    "body": request.body,
    "state": match (open, request.state) {
      (true, _) => "OPEN",
      (false, PullRequestState::Closed) => "CLOSED",
      (false, _) => "MERGED",
    },
    "mergedAt": (!open && request.state != PullRequestState::Closed).then(|| time(request.closed_at.unwrap_or(request.updated_at))),
    "closedAt": (!open).then(|| time(request.closed_at.unwrap_or(request.updated_at))),
    "isDraft": false,
    "author": request.author.as_ref().map(|login| serde_json::json!({"login": login})),
    "createdAt": time(request.created_at),
    "updatedAt": time(request.updated_at),
    "additions": request.additions,
    "deletions": request.deletions,
    "changedFiles": request.changed_files,
    "reviewDecision": null,
    "headRefName": request.head_ref_name,
    "headRefOid": request.head_ref_oid,
    "baseRefName": request.base_ref_name,
    "baseRefOid": request.base_ref_oid,
    "isCrossRepository": request.is_cross_repository,
    "baseRepository": {"defaultBranchRef": {"name": if request.base_is_default { request.base_ref_name.as_str() } else { "master" }}},
    "statusCheckRollup": null,
    "viewerLatestReview": review,
    "latestReviews": {"nodes": latest_reviews},
    "reviewRequests": {"nodes": review_requests}
  })
}

fn review_request_pull(request: &ReviewRequest) -> FakePull {
  FakePull {
    created_at: 0,
    pull_request: PullRequest {
      number: request.number,
      title: request.title.clone(),
      title_lead: None,
      url: request.url.clone(),
      state: PullRequestState::Open,
      is_draft: false,
      review_decision: request.review_decision,
      head_ref_name: request.head_ref_name.clone(),
      base_ref_name: request.base_ref_name.clone(),
      head_ref_oid: request.head_ref_oid.clone(),
      checks: None,
      updated_at: request.updated_at,
      closed_at: None,
      reviewers: vec![Reviewer {
        login: crate::remote_host::GITHUB_VIEWER.to_string(),
        state: ReviewerState::Requested,
        requested: true,
      }],
      author: request.author.clone(),
      merge_state: None,
      auto_merge: None,
      stack: None,
      armed: None,
      approved_at: None,
      bot_verdict: None,
    },
    body: request.body.clone(),
    comments: Vec::new(),
    assignees: Vec::new(),
    reviews: Vec::new(),
  }
}

/// The review requests of the fixture set by `POST /repositories/{id}/review-requests`, as the session of a test
/// repository reads them (`TestFactSources`): GitHub is never asked in E2E; counted
pub(crate) async fn review_requests_of(state: &AppState, key: &SessionKey, reviews: bool) -> Result<ReviewRequestsResult, ApiError> {
  let mut result = {
    let repo = state.repository(&key.worktree)?;
    let fixture = repo.review_requests.read().expect("review request fixture lock").clone();
    let mut result = fixture.result.clone();
    // the rest of Reviews only while the view shows, its links as the app keeps them; a link that went is forgotten
    result.others = None;
    if reviews && let domain_types::pull_request::PullRequestAvailability::Available { owner, name } = &result.availability {
      let full_name = format!("{owner}/{name}");
      let others = fixture_reviews(&fixture, &app_settings::linked_pull_requests::linked(&repo.store, &full_name));
      let gone = domain_policy::reviews::gone_links(&others);
      if !gone.is_empty() {
        let _ = app_settings::linked_pull_requests::forget(&repo.store, &full_name, &gone);
      }
      result.others = Some(others);
    }
    result
  };
  // an empty head is the tip of the branch the request names, as GitHub would show it (the fetch reviews that commit);
  // resolved before the call is counted, so a test that sees the count sees an answer that only has to be applied
  resolve_review_heads(&key.worktree, &mut result);
  let host = {
    let repo = state.repository(&key.worktree)?;
    repo.review_request_calls.fetch_add(1, Ordering::SeqCst);
    if reviews {
      repo.reviews_calls.fetch_add(1, Ordering::SeqCst);
    }
    repo.existing_remote()
  };
  // a test that holds the answer (`/remote-gates`) sees the page before it; no entry of the map is held meanwhile, so the
  // deletion of the repository, which releases it, can remove the repository
  if let Some(host) = host {
    host.pass_held(HeldAnswer::ReviewRequests).await;
  }
  Ok(result)
}

/// The closed pull requests of the fixture whose titles have every word of `words`, as the session of a test repository
/// searches them (`TestFactSources`): GitHub is never asked in E2E; each search logged with its words
pub(crate) fn closed_reviews_of(state: &AppState, key: &SessionKey, words: &str) -> Result<ClosedReviewsResult, ApiError> {
  let repo = state.repository(&key.worktree)?;
  repo.closed_searches.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push(words.to_owned());
  let fixture = repo.review_requests.read().unwrap_or_else(std::sync::PoisonError::into_inner);
  let availability = fixture.result.availability.clone();
  if !matches!(availability, domain_types::pull_request::PullRequestAvailability::Available { .. }) {
    return Ok(ClosedReviewsResult::unavailable(availability));
  }
  let found = |authored: bool| {
    let entries: Vec<ReviewEntry> = fixture
      .closed
      .iter()
      .filter(|entry| matches!(entry.involvement, ReviewInvolvement::Authored { .. }) == authored)
      .filter(|entry| {
        let title = entry.request.title.to_lowercase();
        words.split_whitespace().all(|word| title.contains(word))
      })
      .cloned()
      .collect();
    ReviewSearch {
      total_count: u32::try_from(entries.len()).unwrap_or(u32::MAX),
      entries,
    }
  };
  Ok(ClosedReviewsResult {
    availability,
    reviewed: found(false),
    authored: found(true),
  })
}

/// The heads of the fixture's pull requests that are empty, as the tips of the branches they name (else `HEAD`), read
/// from the refs of the repository without a git process: the answer of a listing stays as quick as the fixture
fn resolve_review_heads(path: &str, result: &mut ReviewRequestsResult) {
  let git_dir = std::path::Path::new(path).join(".git");
  if !git_dir.is_dir() {
    return;
  }
  let packed = std::fs::read_to_string(git_dir.join("packed-refs")).unwrap_or_default();
  let tip = |reference: &str| -> Option<String> {
    let loose = std::fs::read_to_string(git_dir.join(reference)).ok().map(|id| id.trim().to_owned());
    loose.filter(|id| id.len() == 40).or_else(|| {
      packed
        .lines()
        .find_map(|line| line.strip_suffix(reference).and_then(|id| id.strip_suffix(' ')).map(str::to_owned))
    })
  };
  let head = std::fs::read_to_string(git_dir.join("HEAD"))
    .ok()
    .and_then(|head| head.trim().strip_prefix("ref: ").map(str::to_owned))
    .and_then(|reference| tip(&reference))
    .unwrap_or_default();
  let mut resolve = |request: &mut ReviewRequest| {
    if request.head_ref_oid.is_empty() {
      request.head_ref_oid = tip(&format!("refs/heads/{}", request.head_ref_name)).unwrap_or_else(|| head.clone());
    }
  };
  result.requests.iter_mut().for_each(&mut resolve);
  result.answered.iter_mut().for_each(|answered| resolve(&mut answered.request));
  if let Some(others) = &mut result.others {
    let linked = others.linked.iter_mut().filter_map(|linked| match linked {
      LinkedAnswer::Open { entry } => Some(entry.as_mut()),
      _ => None,
    });
    for entry in others
      .team
      .entries
      .iter_mut()
      .chain(&mut others.reviewed.entries)
      .chain(&mut others.authored.entries)
      .chain(linked)
    {
      resolve(&mut entry.request);
    }
  }
}
