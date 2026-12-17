//! GitHub pull request status of the virtual branches: one GraphQL search of the user's pull requests per call, asked
//! with the token chain (`github::service`), with what the token may do in the repository (`viewerPermission`, which the
//! route into master reads). The writes are the Patronus command comment (`patronus_command.rs`), a new
//! pull request with its assignee and reviewers (`pull_request_create.rs`), and the retarget, the close and the review
//! of a pull request (`pull_request_writes.rs`). GitHub is not git: it never
//! touches the repository, and every failure of a read is an availability, not an error.

use anyhow::Result;
use domain_policy::shown::{has_shown_prefix, listed_title, shown_review};
use domain_types::branch_names::{BranchKind, reviewed_branch, strip_branch_namespace};
use domain_types::pull_request::{
  ArmScope, BotVerdict, ChecksState, ChecksSummary, ClosedShownReview, MergeMethod, MergeMethods, MergeStateStatus, MergedPullRequest, PullRequest, PullRequestAvailability,
  PullRequestStackEntry, PullRequestState, PullRequestsResult, ReviewDecision, Reviewer, ReviewerState, ShownReview, ViewerPermission,
};
use github::client::{GitHubError, GraphQlResponse};
use github::service::{GitHubFailure, GitHubService, RequestKind};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use sync_core::github_repository::GitHubRepository;
use sync_utils::issue_pattern::issue_lead;
use sync_utils::list_cut::kept;
use sync_utils::timestamp::{format_utc_date, parse_rfc3339_timestamp, unix_now};
use tracing::{instrument, warn};

/// The search of the user's pull requests, newest first: the virtual branches under review are among the 50 most
/// recently updated. The user's open shown reviews are a search of their own (`shown`), the closed ones another
/// (`closed`, a slim fragment), asked only when `$withClosed` (`domain_policy::refresh::closed_shown_due`).
/// `repository` tells "no pull requests" from "the token can't see the repository". The fields are those `gh pr list
/// --json` read; a reviewer team needs `read:org` (`PULL_REQUESTS_QUERY_WITHOUT_TEAMS`), the stack of GitHub a schema
/// that has stacks (`PULL_REQUESTS_QUERY_WITHOUT_STACKS`, docs/design/github-stacks.md).
macro_rules! pull_requests_query {
  ($team:literal, $stack:literal) => {
    concat!(
      "query($q: String!, $shown: String!, $closed: String!, $withClosed: Boolean!, $owner: String!, $name: String!) {
  repository(owner: $owner, name: $name) { viewerPermission rebaseMergeAllowed mergeCommitAllowed squashMergeAllowed autoMergeAllowed }
  search(query: $q, type: ISSUE, first: 50) { nodes { ...ListedPull } }
  shown: search(query: $shown, type: ISSUE, first: 50) { nodes { ...ListedPull ... on PullRequest { body createdAt baseRef { target { oid } } } } }
  closed: search(query: $closed, type: ISSUE, first: 50) @include(if: $withClosed) { nodes { ... on PullRequest {
    number url headRefName headRefOid baseRefName baseRefOid closedAt isCrossRepository headRepositoryOwner { login }
    headRef { target { oid } } baseRef { target { oid } }
  } } }
}
fragment ListedPull on PullRequest {
  number title url state isDraft reviewDecision
  author { login }
  headRefName headRefOid baseRefName isCrossRepository updatedAt closedAt mergeStateStatus
  autoMergeRequest { mergeMethod }
  mergedAt mergeCommit { oid author { email } }",
      $stack,
      "
  headRepositoryOwner { login }
  commits(last: 1) { nodes { commit { committedDate statusCheckRollup { contexts(first: 100) { nodes {
    __typename
    ... on CheckRun { name status conclusion }
    ... on StatusContext { context state }
  } } } } } }
  latestReviews(first: 100) { nodes { author { __typename login } state commit { oid } submittedAt } }
  comments(last: 10) { nodes { author { __typename login } url createdAt } }
  body
  reviewRequests(first: 100) { nodes { requestedReviewer {
    __typename
    ... on User { login }
    ... on Bot { login }
    ... on Mannequin { login }",
      $team,
      "
  } } }
  labels(first: 100) { nodes { name } }
}"
    )
  };
}

pub const PULL_REQUESTS_QUERY: &str = pull_requests_query!("\n    ... on Team { slug }", "\n  stack { number baseRefName size } stackEntry { position }");
/// For a token without `read:org` (a token of `GH_TOKEN` or of git), which GitHub refuses a team's slug
pub const PULL_REQUESTS_QUERY_WITHOUT_TEAMS: &str = pull_requests_query!("", "\n  stack { number baseRefName size } stackEntry { position }");
/// For a schema of GitHub without stacks, which refuses the fields of the stack (`undefinedField`)
pub const PULL_REQUESTS_QUERY_WITHOUT_STACKS: &str = pull_requests_query!("\n    ... on Team { slug }", "");
pub const PULL_REQUESTS_QUERY_WITHOUT_TEAMS_OR_STACKS: &str = pull_requests_query!("", "");

/// The query of the listing with the teams and the stacks the token and the schema allow
const fn listing_query(teams: bool, stacks: bool) -> &'static str {
  match (teams, stacks) {
    (true, true) => PULL_REQUESTS_QUERY,
    (false, true) => PULL_REQUESTS_QUERY_WITHOUT_TEAMS,
    (true, false) => PULL_REQUESTS_QUERY_WITHOUT_STACKS,
    (false, false) => PULL_REQUESTS_QUERY_WITHOUT_TEAMS_OR_STACKS,
  }
}

/// An error of GitHub's schema about a field of the stack: the schema has no stacks of GitHub
fn refuses_stack_fields(error: &github::client::GraphQlError) -> bool {
  let extensions = error.extensions.as_ref();
  let code = extensions.and_then(|extensions| extensions.get("code")).and_then(serde_json::Value::as_str);
  let field = extensions.and_then(|extensions| extensions.get("fieldName")).and_then(serde_json::Value::as_str);
  code == Some("undefinedField") && matches!(field, Some("stack" | "stackEntry"))
}

/// The search of the user's pull requests in `repository`
pub fn pull_requests_search(repository: &GitHubRepository) -> String {
  format!("repo:{} is:pr author:@me sort:updated-desc", repository.full_name())
}

/// The search of the user's open shown reviews in `repository` (`{prefix}/review/<branch>/head`): GitHub's `head:` is a
/// match of the start of the name, so the listing takes only the heads of exactly that form (`reviewed_branch`)
pub fn shown_reviews_search(repository: &GitHubRepository, branch_prefix: &str) -> String {
  format!(
    "repo:{} is:pr is:open author:@me head:{}/review/ sort:updated-desc",
    repository.full_name(),
    branch_prefix.trim_end_matches('/')
  )
}

/// The search of the user's shown reviews in `repository` closed since `since` (Unix seconds, by the day of its last
/// update): a close on GitHub leaves their branches, which go an hour after it (`domain_policy::shown::closed_elsewhere`)
pub fn closed_shown_search(repository: &GitHubRepository, branch_prefix: &str, since: u32) -> String {
  format!(
    "repo:{} is:pr is:closed author:@me head:{}/review/ updated:>={} sort:updated-desc",
    repository.full_name(),
    branch_prefix.trim_end_matches('/'),
    format_utc_date(i64::from(since))
  )
}

/// How far back the search of the closed shown reviews looks: a session of the last week deletes what it closed
pub const CLOSED_SHOWN_DAYS: u32 = 7;

/// The label Patronus puts on a pull request it merged: it rebases, so GitHub closes the pull request instead of
/// marking it merged
pub const MERGED_LABEL: &str = "merged";

/// Failed check names kept for the popover (all of them when only one more, `list_cut::kept`)
const MAX_FAILED_NAMES: usize = 3;

/// The message of a request about the pull requests of a repository whose branches are not on GitHub
pub const NOT_ON_GITHUB_MESSAGE: &str = "The pull requests of the branches are not on GitHub";

/// The message of a write without any GitHub token
pub const SIGNED_OUT_MESSAGE: &str = "No GitHub token: run gh auth login, set GH_TOKEN, or store HTTPS credentials of github.com in git";

/// The pull requests of the user's virtual branches in `repository`, the GitHub repository of the branches
/// (`resolve_github_repository`), with the open shown reviews and, with `closed`, the shown reviews closed in the last
/// `CLOSED_SHOWN_DAYS`; `repository_path` is where git reads the credential config
#[instrument(skip(github))]
pub async fn list_pull_requests(github: &GitHubService, repository_path: &str, repository: &GitHubRepository, branch_prefix: &str, closed: bool) -> PullRequestsResult {
  let full_name = repository.full_name();
  let variables = serde_json::json!({
    "q": pull_requests_search(repository),
    "shown": shown_reviews_search(repository, branch_prefix),
    "closed": closed_shown_search(repository, branch_prefix, unix_now().saturating_sub(CLOSED_SHOWN_DAYS * 24 * 3600)),
    "withClosed": closed,
    "owner": repository.owner,
    "name": repository.name,
  });
  let (variables, full_name_ref) = (&variables, full_name.as_str());
  let answer = github
    .ask(repository_path, &full_name, RequestKind::Listing, |client, token| async move {
      // a token GitHub refused the teams once, a schema that refused the stack once, asks without them from then on:
      // one search per refresh, not two
      let (mut teams, mut stacks) = (!github.lacks_read_org(&token), !github.lacks_stacks());
      loop {
        let response = client.graphql::<PullRequestsData>(&token, listing_query(teams, stacks), variables).await?;
        if teams && response.errors.iter().any(|error| error.kind.as_deref() == Some("INSUFFICIENT_SCOPES")) {
          github.note_lacks_read_org(&token);
          teams = false;
        } else if stacks && response.errors.iter().any(refuses_stack_fields) {
          github.note_lacks_stacks();
          stacks = false;
        } else {
          return visible_data(response, full_name_ref, |data| data.repository.is_some()).map(|data| (data, stacks));
        }
      }
    })
    .await;
  match answer {
    Ok((data, github_stacks)) => {
      let merge_methods = data.repository.as_ref().map(GhRepository::merge_methods);
      let viewer_permission = data
        .repository
        .and_then(|repository| repository.viewer_permission)
        .and_then(|permission| ViewerPermission::parse(&permission));
      let ListedPullRequests {
        branches: pull_requests,
        stacks: stack_pull_requests,
        merged: merged_pull_requests,
      } = to_pull_requests(data.search.map_or_default(|search| search.nodes), branch_prefix, &repository.owner);
      let shown_reviews = to_shown_reviews(data.shown.map_or_default(|search| search.nodes), branch_prefix, &repository.owner);
      let closed_shown_reviews = closed.then(|| to_closed_shown_reviews(data.closed.map_or_default(|search| search.nodes), branch_prefix, &repository.owner));
      PullRequestsResult {
        availability: PullRequestAvailability::Available {
          owner: repository.owner.clone(),
          name: repository.name.clone(),
        },
        viewer_permission,
        merge_methods,
        pull_requests,
        stack_pull_requests,
        github_stacks,
        shown_reviews,
        closed_shown_reviews,
        merged_pull_requests,
      }
    }
    Err(failure) => PullRequestsResult::unavailable(availability_of(failure)),
  }
}

/// The data of a query that also asks for `repository(owner, name)`: GitHub answers a repository the token can't see
/// with null and a `NOT_FOUND` (or no error at all, for an organization that restricts OAuth apps), and one behind SAML
/// SSO with a `FORBIDDEN` saml failure or `X-GitHub-SSO: partial-results`. Other errors come with the data and are
/// logged.
pub fn visible_data<T>(response: GraphQlResponse<T>, full_name: &str, sees_repository: impl Fn(&T) -> bool) -> Result<T, GitHubError> {
  for error in &response.errors {
    warn!(kind = error.kind.as_deref(), message = error.message.as_deref(), "GitHub answered with an error");
  }
  match response.data {
    Some(data) if sees_repository(&data) => Ok(data),
    _ if response.sso_partial || response.errors.iter().any(github::client::GraphQlError::is_saml_failure) => Err(GitHubError::SsoRequired { url: None }),
    None if response.errors.is_empty() => Err(GitHubError::InvalidResponse("no data".to_string())),
    None if !response.errors.iter().any(|error| matches!(error.kind.as_deref(), Some("NOT_FOUND" | "FORBIDDEN"))) => {
      let messages: Vec<&str> = response.errors.iter().filter_map(|error| error.message.as_deref()).collect();
      Err(GitHubError::InvalidResponse(messages.join("; ")))
    }
    _ => Err(GitHubError::NoAccess {
      status: 404,
      message: format!("no repository {full_name}"),
    }),
  }
}

/// The availability a failed read means
pub fn availability_of(failure: GitHubFailure) -> PullRequestAvailability {
  match failure {
    GitHubFailure::SignedOut => PullRequestAvailability::SignedOut,
    GitHubFailure::Failed { error, source } => match error {
      GitHubError::Unauthorized => PullRequestAvailability::NotAuthenticated { source },
      GitHubError::RateLimited { retry_at } => PullRequestAvailability::RateLimited { retry_at },
      GitHubError::SsoRequired { url } => PullRequestAvailability::SsoRequired { url },
      GitHubError::NoAccess { message, .. } => PullRequestAvailability::NoAccess { source, message },
      error => PullRequestAvailability::Error { message: error.message() },
    },
  }
}

/// Why a write to GitHub failed
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GitHubWriteError {
  /// GitHub could not be asked, or it refused the request
  GitHub(GitHubFailure),
  /// Refused before it was sent: a malformed id, a merged pull request to close
  Refused(String),
}

impl std::fmt::Display for GitHubWriteError {
  fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    match self {
      Self::GitHub(failure) => f.write_str(&failure_message(failure)),
      Self::Refused(message) => f.write_str(message),
    }
  }
}

impl From<GitHubFailure> for GitHubWriteError {
  fn from(failure: GitHubFailure) -> Self {
    Self::GitHub(failure)
  }
}

/// The message of a failed request
pub fn failure_message(failure: &GitHubFailure) -> String {
  match failure {
    GitHubFailure::SignedOut => SIGNED_OUT_MESSAGE.to_string(),
    GitHubFailure::Failed {
      error: GitHubError::Unauthorized,
      source,
    } => format!("GitHub rejected the token from {}", source.label()),
    GitHubFailure::Failed {
      error: GitHubError::SsoRequired { url: Some(url) },
      ..
    } => format!("The organization requires SAML SSO: authorize the token at {url}"),
    GitHubFailure::Failed {
      error: error @ GitHubError::NoAccess { .. },
      source,
    } => format!("{} (the token from {})", error.message(), source.label()),
    GitHubFailure::Failed { error, .. } => error.message(),
  }
}

// ---- the GraphQL answer of `PULL_REQUESTS_QUERY`; nulls are possible everywhere a node is gone or hidden ----

#[derive(Debug, Deserialize)]
pub struct PullRequestsData {
  /// Null when the token can't see the repository
  repository: Option<GhRepository>,
  search: Option<GhSearch>,
  /// The user's open shown reviews (`shown_reviews_search`); absent of an answer without them
  #[serde(default)]
  shown: Option<GhSearch>,
  /// The user's closed shown reviews (`closed_shown_search`); absent of an answer that didn't ask them
  #[serde(default)]
  closed: Option<GhSearch>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
#[expect(clippy::struct_excessive_bools, reason = "the merge settings of a repository, each a boolean of GitHub's answer")]
struct GhRepository {
  /// `ADMIN`, `MAINTAIN`, `WRITE`, `TRIAGE`, `READ`; null when GitHub names none
  viewer_permission: Option<String>,
  #[serde(default)]
  rebase_merge_allowed: bool,
  #[serde(default)]
  merge_commit_allowed: bool,
  #[serde(default)]
  squash_merge_allowed: bool,
  #[serde(default)]
  auto_merge_allowed: bool,
}

impl GhRepository {
  const fn merge_methods(&self) -> MergeMethods {
    MergeMethods {
      rebase: self.rebase_merge_allowed,
      merge: self.merge_commit_allowed,
      squash: self.squash_merge_allowed,
      auto_merge: self.auto_merge_allowed,
    }
  }
}

#[derive(Debug, Deserialize)]
struct GhSearch {
  #[serde(default, deserialize_with = "skip_null_nodes")]
  nodes: Vec<GhPullRequest>,
}

/// A connection's `nodes`, without the null ones
#[derive(Debug, Deserialize)]
#[serde(bound(deserialize = "T: Deserialize<'de>"))]
pub(crate) struct Nodes<T> {
  #[serde(default = "Vec::new", deserialize_with = "skip_null_nodes")]
  nodes: Vec<T>,
}

fn skip_null_nodes<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(deserializer: D) -> Result<Vec<T>, D::Error> {
  let nodes: Option<Vec<Option<T>>> = Deserialize::deserialize(deserializer)?;
  Ok(nodes.unwrap_or_default().into_iter().flatten().collect())
}

impl<T> Nodes<T> {
  pub(crate) fn into_nodes(nodes: Option<Self>) -> Vec<T> {
    nodes.map_or_default(|nodes| nodes.nodes)
  }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct GhPullRequest {
  /// None for a node of another type
  number: Option<u32>,
  #[serde(default)]
  title: String,
  #[serde(default)]
  url: String,
  #[serde(default)]
  state: String,
  #[serde(default)]
  is_draft: bool,
  review_decision: Option<String>,
  #[serde(default)]
  head_ref_name: String,
  #[serde(default)]
  head_ref_oid: String,
  #[serde(default)]
  base_ref_name: String,
  head_repository_owner: Option<GhLogin>,
  author: Option<GhLogin>,
  #[serde(default)]
  is_cross_repository: bool,
  updated_at: Option<String>,
  commits: Option<Nodes<GhCommitNode>>,
  latest_reviews: Option<Nodes<GhReview>>,
  /// The last comments, of which those of a review bot ask for a person (`bot_verdict`); absent of a query that doesn't
  /// ask them
  #[serde(default)]
  comments: Option<Nodes<GhListedComment>>,
  review_requests: Option<Nodes<GhReviewRequestNode>>,
  labels: Option<Nodes<GhLabel>>,
  /// `CLEAN`, `BLOCKED`, …; absent of a query that doesn't ask it
  merge_state_status: Option<String>,
  /// Null while no auto-merge is enabled
  auto_merge_request: Option<GhAutoMerge>,
  /// Null outside a stack of GitHub; absent of a query that doesn't ask it
  stack: Option<GhStack>,
  stack_entry: Option<GhStackEntry>,
  /// Its text: of a shown review the record of the reviewers it asks, of a pull request of the user the mark Safe Push
  /// When Approved (`domain_policy::armed`)
  #[serde(default)]
  body: Option<String>,
  /// Of a shown review: the branch its base names, null when the remote lacks it; `Unasked` of an answer that doesn't
  /// ask it
  #[serde(default, deserialize_with = "asked")]
  base_ref: Asked<GhRef>,
  /// Of a closed shown review only (the `closed` search): its head branch, null when the remote lacks it
  #[serde(default)]
  head_ref: Option<GhRef>,
  #[serde(default)]
  base_ref_oid: String,
  /// Of every listed one: when it was merged or closed; null of an open one
  closed_at: Option<String>,
  /// Of a shown review only (the `shown` search): when it was opened
  #[serde(default)]
  created_at: Option<String>,
  /// Null until GitHub merged it; absent of a query that doesn't ask it
  merged_at: Option<String>,
  /// The commit GitHub merged it as; null of one it did not merge (Patronus closes its pull requests)
  merge_commit: Option<GhMergeCommit>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct GhMergeCommit {
  oid: Option<String>,
  author: Option<GhGitActor>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct GhGitActor {
  email: Option<String>,
}

/// A field of a node that a query may not ask: absent, null, or a value
#[derive(Debug, Default)]
enum Asked<T> {
  #[default]
  Unasked,
  Null,
  Value(T),
}

impl<T> Asked<T> {
  const fn value(&self) -> Option<&T> {
    match self {
      Self::Value(value) => Some(value),
      Self::Unasked | Self::Null => None,
    }
  }
}

/// A field the answer names, null or not (an absent one is `Asked::Unasked`, its default)
fn asked<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(deserializer: D) -> Result<Asked<T>, D::Error> {
  Ok(Option::<T>::deserialize(deserializer)?.map_or(Asked::Null, Asked::Value))
}

/// A branch of GitHub (`Ref`) with the commit it points to
#[derive(Debug, Deserialize)]
struct GhRef {
  target: Option<GhTarget>,
}

#[derive(Debug, Deserialize)]
struct GhTarget {
  oid: Option<String>,
}

impl GhRef {
  /// The tip of a branch the answer names, `None` of one the remote lacks
  fn tip(reference: Option<&Self>) -> Option<String> {
    reference.and_then(|reference| reference.target.as_ref()?.oid.clone())
  }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GhStack {
  number: Option<u32>,
  #[serde(default)]
  base_ref_name: String,
  #[serde(default)]
  size: u32,
}

#[derive(Debug, Deserialize)]
struct GhStackEntry {
  position: Option<u32>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GhAutoMerge {
  merge_method: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GhCommitNode {
  commit: Option<GhCommit>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GhCommit {
  status_check_rollup: Option<GhRollup>,
  /// When the head was committed, which a copy of the sync makes when it is pushed: a comment before it is of another head
  #[serde(default)]
  committed_date: Option<String>,
}

/// A comment of the pull request, as the listing reads it
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GhListedComment {
  author: Option<GhLogin>,
  url: Option<String>,
  created_at: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GhRollup {
  contexts: Option<Nodes<GhCheck>>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct GhLabel {
  pub(crate) name: Option<String>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct GhLogin {
  pub(crate) login: Option<String>,
  /// `User`, `Bot`, …; absent of a query that doesn't ask it
  #[serde(default, rename = "__typename")]
  pub(crate) kind: Option<String>,
}

impl GhLogin {
  /// A GitHub App or a bot account, as GraphQL types it
  fn is_bot(&self) -> bool {
    self.kind.as_deref() == Some("Bot")
  }
}

#[derive(Debug, Deserialize)]
#[serde(tag = "__typename")]
enum GhCheck {
  CheckRun {
    name: Option<String>,
    status: Option<String>,
    conclusion: Option<String>,
  },
  StatusContext {
    context: Option<String>,
    state: Option<String>,
  },
  #[serde(other)]
  Other,
}

#[derive(Debug, Deserialize)]
pub(crate) struct GhReview {
  author: Option<GhLogin>,
  state: Option<String>,
  /// The commit it reviewed; absent of a query that doesn't ask it
  #[serde(default)]
  commit: Option<GhTarget>,
  /// When it was submitted (RFC 3339); absent of a query that doesn't ask it
  #[serde(default, rename = "submittedAt")]
  submitted_at: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct GhReviewRequestNode {
  pub(crate) requested_reviewer: Option<GhReviewRequest>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct GhReviewRequest {
  /// A user, a bot or a mannequin
  pub(crate) login: Option<String>,
  /// A team (asked only with `read:org`)
  pub(crate) slug: Option<String>,
}

/// Parses the `data` of `PULL_REQUESTS_QUERY`: the pull requests of the virtual branches, see `to_pull_requests`
#[cfg(test)]
pub(crate) fn parse_pull_requests(json: &[u8], branch_prefix: &str, owner: &str) -> serde_json::Result<BTreeMap<String, PullRequest>> {
  Ok(parse_pull_request_maps(json, branch_prefix, owner)?.branches)
}

/// What a listing reads of the search of the user's pull requests (`to_pull_requests`)
#[derive(Debug, Default, PartialEq, Eq)]
pub struct ListedPullRequests {
  /// By virtual branch name
  pub branches: BTreeMap<String, PullRequest>,
  /// By the root of a stack branch
  pub stacks: BTreeMap<String, PullRequest>,
  /// Every merged pull request with its merge commit, of any branch, newest first as GitHub answers them
  pub merged: Vec<MergedPullRequest>,
}

/// Parses the `data` of `PULL_REQUESTS_QUERY`: the pull requests of the virtual branches and of the stack branches, and
/// the merged ones, as `list_pull_requests` answers them (`to_pull_requests`)
pub fn parse_pull_request_maps(json: &[u8], branch_prefix: &str, owner: &str) -> serde_json::Result<ListedPullRequests> {
  let data: PullRequestsData = serde_json::from_slice(json)?;
  Ok(to_pull_requests(data.search.map_or_default(|search| search.nodes), branch_prefix, owner))
}

/// Whether `gh` is a pull request of a branch pushed to `owner`'s repository: a fork's branch of the same name is not
/// ours
pub(crate) fn of_owner(gh: &GhPullRequest, owner: &str) -> bool {
  let same_owner = gh
    .head_repository_owner
    .as_ref()
    .and_then(|it| it.login.as_deref())
    .is_some_and(|login| login.eq_ignore_ascii_case(owner));
  same_owner && !gh.is_cross_repository
}

/// `gh` as a merged pull request with the commit GitHub merged it as (`mergedAt`, `mergeCommit`); `None` of one GitHub
/// did not merge or names no merge commit of (a pull request Patronus closed)
pub(crate) fn merged_pull_request(gh: &GhPullRequest) -> Option<MergedPullRequest> {
  let merge_commit = gh.merge_commit.as_ref()?;
  Some(MergedPullRequest {
    number: gh.number?,
    head_ref_name: gh.head_ref_name.clone(),
    head_ref_oid: gh.head_ref_oid.clone(),
    merge_commit: merge_commit.oid.clone().filter(|oid| !oid.is_empty())?,
    merge_author_email: merge_commit.author.as_ref().and_then(|author| author.email.clone()).filter(|email| !email.is_empty()),
    merged_at: gh.merged_at.as_deref().and_then(parse_rfc3339_timestamp)?,
  })
}

/// The pull requests of virtual branches pushed to `owner`'s repository, by virtual branch name, and those of the stack
/// branches (`{prefix}/stack/<root>`), by the root. A fork's branch of the same name is not ours. Of several pull
/// requests of one branch, an open one wins over a merged one over a closed one, then the most recently updated. Every
/// merged one with its merge commit is kept besides, before that pick, of any branch: an update pairs the squash of a
/// pull request by it (`MergedPullRequest`)
fn to_pull_requests(nodes: Vec<GhPullRequest>, branch_prefix: &str, owner: &str) -> ListedPullRequests {
  let bots = review_bots(&nodes);
  let mut branches: BTreeMap<String, PullRequest> = BTreeMap::new();
  let mut stacks: BTreeMap<String, PullRequest> = BTreeMap::new();
  let mut merged: Vec<MergedPullRequest> = Vec::new();
  for gh in nodes {
    if !of_owner(&gh, owner) {
      continue;
    }
    merged.extend(merged_pull_request(&gh));
    let (result, name) = if let Some(name) = strip_branch_namespace(&gh.head_ref_name, branch_prefix, BranchKind::Virtual) {
      (&mut branches, name.to_string())
    } else if let Some(root) = strip_branch_namespace(&gh.head_ref_name, branch_prefix, BranchKind::Stack) {
      (&mut stacks, root.to_string())
    } else {
      continue;
    };
    let Some(pull_request) = to_pull_request(gh, &bots) else {
      continue;
    };
    if result.get(&name).is_none_or(|existing| preference(&pull_request) > preference(existing)) {
      result.insert(name, pull_request);
    }
  }
  ListedPullRequests { branches, stacks, merged }
}

/// The open shown reviews among `nodes` (the `shown` search), by the virtual branch each reviews: a head of exactly
/// `{prefix}/review/<branch>/head` in `owner`'s repository, with the reviewers the record of its body names and what it
/// waits for (`domain_policy::shown::shown_review`); of two of one branch the newest
fn to_shown_reviews(nodes: Vec<GhPullRequest>, branch_prefix: &str, owner: &str) -> BTreeMap<String, ShownReview> {
  let mut reviews: BTreeMap<String, ShownReview> = BTreeMap::new();
  for mut gh in nodes {
    let Some(branch) = reviewed_branch(&gh.head_ref_name, branch_prefix).map(str::to_owned) else {
      continue;
    };
    if !of_owner(&gh, owner) {
      continue;
    }
    let body = gh.body.take().unwrap_or_default();
    let created_at = gh.created_at.as_deref().and_then(parse_rfc3339_timestamp).unwrap_or(0);
    // asked and null: the remote lacks its base
    let base_missing = match &gh.base_ref {
      Asked::Unasked => false,
      Asked::Null | Asked::Value(_) => GhRef::tip(gh.base_ref.value()).is_none(),
    };
    let prefix_missing = !has_shown_prefix(&gh.title);
    let Some(pull_request) = to_pull_request(gh, &BTreeSet::new()).filter(|pull_request| pull_request.state == PullRequestState::Open) else {
      continue;
    };
    if reviews.get(&branch).is_none_or(|existing| pull_request.updated_at > existing.pull_request.updated_at) {
      reviews.insert(
        branch,
        ShownReview {
          base_missing,
          created_at,
          prefix_missing,
          ..shown_review(pull_request, &body)
        },
      );
    }
  }
  reviews
}

/// The closed shown reviews among `nodes` (the `closed` search), newest first as GitHub answers them: a head of exactly
/// `{prefix}/review/<branch>/head` in `owner`'s repository, with the tips its pull request ended at and what the remote
/// has of its branches now
fn to_closed_shown_reviews(nodes: Vec<GhPullRequest>, branch_prefix: &str, owner: &str) -> Vec<ClosedShownReview> {
  nodes
    .into_iter()
    .filter(|gh| of_owner(gh, owner))
    .filter_map(|gh| {
      Some(ClosedShownReview {
        branch: reviewed_branch(&gh.head_ref_name, branch_prefix)?.to_owned(),
        number: gh.number?,
        head_tip: GhRef::tip(gh.head_ref.as_ref()),
        base_tip: GhRef::tip(gh.base_ref.value()),
        closed_at: gh.closed_at.as_deref().and_then(parse_rfc3339_timestamp)?,
        url: gh.url,
        head_ref_oid: gh.head_ref_oid,
        base_ref_oid: gh.base_ref_oid,
      })
    })
    .collect()
}

const fn preference(pull_request: &PullRequest) -> (u8, u32) {
  let state = match pull_request.state {
    PullRequestState::Open => 2,
    PullRequestState::Merged => 1,
    PullRequestState::Closed => 0,
  };
  (state, pull_request.updated_at)
}

/// The review bots of a listing: the bots that reviewed one of its pull requests (a review of any state)
fn review_bots(nodes: &[GhPullRequest]) -> BTreeSet<String> {
  nodes
    .iter()
    .flat_map(|gh| gh.latest_reviews.as_ref().map_or(&[][..], |reviews| reviews.nodes.as_slice()))
    .filter_map(|review| review.author.as_ref().filter(|author| author.is_bot())?.login.clone())
    .collect()
}

/// The newest comment of a review bot of the listing (`bots`) after the head (`head_at`) and the newest approval
/// (`approved_at`): the bot answered without approving, it asks for a person
fn bot_verdict(comments: &[GhListedComment], bots: &BTreeSet<String>, head_at: Option<u32>, approved_at: Option<u32>) -> Option<BotVerdict> {
  let after = head_at.max(approved_at).unwrap_or(0);
  comments
    .iter()
    .filter_map(|comment| {
      let author = comment.author.as_ref().filter(|author| author.is_bot())?;
      let login = author.login.clone().filter(|login| bots.contains(login))?;
      let at = comment.created_at.as_deref().and_then(parse_rfc3339_timestamp).filter(|at| *at > after)?;
      Some(BotVerdict {
        login,
        url: comment.url.clone()?,
        at,
      })
    })
    .max_by_key(|verdict| verdict.at)
}

fn to_pull_request(gh: GhPullRequest, bots: &BTreeSet<String>) -> Option<PullRequest> {
  let labels = Nodes::into_nodes(gh.labels);
  let merged_by_patronus = || labels.iter().any(|label| label.name.as_deref().is_some_and(|name| name.eq_ignore_ascii_case(MERGED_LABEL)));
  let state = match gh.state.as_str() {
    "MERGED" => PullRequestState::Merged,
    "CLOSED" if merged_by_patronus() => PullRequestState::Merged,
    "CLOSED" => PullRequestState::Closed,
    _ => PullRequestState::Open,
  };
  let review_decision = parse_review_decision(gh.review_decision.as_deref());
  let head_commits: Vec<GhCommit> = Nodes::into_nodes(gh.commits).into_iter().filter_map(|node| node.commit).collect();
  let head_at = head_commits
    .iter()
    .filter_map(|commit| commit.committed_date.as_deref().and_then(parse_rfc3339_timestamp))
    .max();
  let checks: Vec<GhCheck> = head_commits
    .into_iter()
    .filter_map(|commit| commit.status_check_rollup?.contexts)
    .flat_map(|contexts| contexts.nodes)
    .collect();
  let requests = Nodes::into_nodes(gh.review_requests).into_iter().filter_map(|node| node.requested_reviewer).collect();
  let author = gh.author.and_then(|author| author.login);
  let reviews = Nodes::into_nodes(gh.latest_reviews);
  let approved_at = approved_at(&reviews, &gh.head_ref_oid, author.as_deref());
  let bot_verdict = bot_verdict(&Nodes::into_nodes(gh.comments), bots, head_at, approved_at);
  // of a shown review without its prefix, which its badge says
  let title = listed_title(&gh.title, &gh.base_ref_name).to_owned();
  Some(PullRequest {
    number: gh.number?,
    title_lead: issue_lead(&title),
    title,
    url: gh.url,
    state,
    is_draft: gh.is_draft,
    review_decision,
    head_ref_name: gh.head_ref_name,
    head_ref_oid: gh.head_ref_oid,
    base_ref_name: gh.base_ref_name,
    checks: summarize_checks(&checks),
    updated_at: gh.updated_at.as_deref().and_then(parse_rfc3339_timestamp).unwrap_or(0),
    closed_at: gh.closed_at.as_deref().and_then(parse_rfc3339_timestamp),
    reviewers: collect_reviewers(reviews, requests),
    author,
    merge_state: gh.merge_state_status.as_deref().and_then(MergeStateStatus::parse),
    // an auto-merge of a method this version doesn't know merges all the same: a rebase is what it shows
    auto_merge: gh
      .auto_merge_request
      .map(|request| request.merge_method.as_deref().and_then(MergeMethod::parse).unwrap_or(MergeMethod::Rebase)),
    stack: gh.stack.zip(gh.stack_entry).and_then(|(stack, entry)| {
      Some(PullRequestStackEntry {
        number: stack.number?,
        base_ref_name: stack.base_ref_name,
        size: stack.size,
        position: entry.position?,
      })
    }),
    armed: gh.body.as_deref().and_then(ArmScope::of_body),
    approved_at,
    bot_verdict,
  })
}

/// When the newest approval of the commit `head` by someone other than `author` was submitted, of the latest review of
/// each reviewer (`latestReviews`): a review of another commit, which GitHub didn't dismiss, approved what the pull
/// request no longer shows
fn approved_at(reviews: &[GhReview], head: &str, author: Option<&str>) -> Option<u32> {
  reviews
    .iter()
    .filter(|review| review.state.as_deref() == Some("APPROVED"))
    .filter(|review| review.commit.as_ref().and_then(|commit| commit.oid.as_deref()) == Some(head))
    .filter(|review| {
      let login = review.author.as_ref().and_then(|author| author.login.as_deref());
      login.is_some_and(|login| author.is_none_or(|author| !author.eq_ignore_ascii_case(login)))
    })
    .filter_map(|review| review.submitted_at.as_deref().and_then(parse_rfc3339_timestamp))
    .max()
}

/// GitHub's `reviewDecision`; None for none or an empty one
pub fn parse_review_decision(value: Option<&str>) -> Option<ReviewDecision> {
  match value {
    Some("APPROVED") => Some(ReviewDecision::Approved),
    Some("CHANGES_REQUESTED") => Some(ReviewDecision::ChangesRequested),
    Some("REVIEW_REQUIRED") => Some(ReviewDecision::ReviewRequired),
    _ => None,
  }
}

enum CheckOutcome {
  Passed,
  Failed,
  Pending,
}

fn check_outcome(check: &GhCheck) -> Option<(CheckOutcome, Option<&str>)> {
  match check {
    GhCheck::CheckRun { name, status, conclusion } => {
      let outcome = if status.as_deref() == Some("COMPLETED") {
        match conclusion.as_deref() {
          Some("FAILURE" | "TIMED_OUT" | "CANCELLED" | "ACTION_REQUIRED" | "STARTUP_FAILURE") => CheckOutcome::Failed,
          _ => CheckOutcome::Passed,
        }
      } else {
        CheckOutcome::Pending
      };
      Some((outcome, name.as_deref()))
    }
    GhCheck::StatusContext { context, state } => {
      let outcome = match state.as_deref() {
        Some("FAILURE" | "ERROR") => CheckOutcome::Failed,
        Some("PENDING" | "EXPECTED") => CheckOutcome::Pending,
        _ => CheckOutcome::Passed,
      };
      Some((outcome, context.as_deref()))
    }
    GhCheck::Other => None,
  }
}

/// Failing if any check failed, else pending if any is running, else passing; None without checks
fn summarize_checks(checks: &[GhCheck]) -> Option<ChecksSummary> {
  let mut summary = ChecksSummary {
    state: ChecksState::Passing,
    passed: 0,
    failed: 0,
    pending: 0,
    failed_names: Vec::new(),
  };
  for (outcome, name) in checks.iter().filter_map(check_outcome) {
    match outcome {
      CheckOutcome::Passed => summary.passed += 1,
      CheckOutcome::Pending => summary.pending += 1,
      CheckOutcome::Failed => {
        summary.failed += 1;
        if let Some(name) = name {
          summary.failed_names.push(name.to_string());
        }
      }
    }
  }
  summary.failed_names.truncate(kept(summary.failed_names.len(), MAX_FAILED_NAMES));
  if summary.passed + summary.failed + summary.pending == 0 {
    return None;
  }
  summary.state = if summary.failed > 0 {
    ChecksState::Failing
  } else if summary.pending > 0 {
    ChecksState::Pending
  } else {
    ChecksState::Passing
  };
  Some(summary)
}

/// The latest submitted review per reviewer (pending and dismissed ones say nothing), then the open review requests: a
/// reviewer asked again after a review keeps the state of the review and is `requested` (a re-requested approval still
/// counts for Patronus), one never reviewed is `Requested`.
pub(crate) fn collect_reviewers(reviews: Vec<GhReview>, requests: Vec<GhReviewRequest>) -> Vec<Reviewer> {
  let mut reviewers: Vec<Reviewer> = reviews
    .into_iter()
    .filter_map(|review| {
      let state = match review.state.as_deref()? {
        "APPROVED" => ReviewerState::Approved,
        "CHANGES_REQUESTED" => ReviewerState::ChangesRequested,
        "COMMENTED" => ReviewerState::Commented,
        _ => return None,
      };
      Some(Reviewer {
        login: review.author?.login?,
        state,
        requested: false,
      })
    })
    .collect();
  for login in requests.into_iter().filter_map(|request| request.login.or(request.slug)) {
    match reviewers.iter_mut().find(|reviewer| reviewer.login == login) {
      Some(reviewer) => reviewer.requested = true,
      None => reviewers.push(Reviewer {
        login,
        state: ReviewerState::Requested,
        requested: true,
      }),
    }
  }
  reviewers
}
