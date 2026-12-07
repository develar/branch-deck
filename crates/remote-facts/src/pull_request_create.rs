//! A new pull request of a virtual branch, opened through the GitHub REST API by the app's form (the engine's
//! `CreatePullRequest`) and by `brd safe-push --create-pull-request`: the text of the app's form (`pull_request_text`, of the commits of the local
//! branch), the pull request with the user as its assignee and the reviewers asked, and the users of the repository a
//! review can be asked from (one GraphQL query per search).
//!
//! The creation is one `ask` of the token chain, which runs it again with the next token after a 401: `GET /user`
//! comes first, so a rejected token is replaced before anything is written, and after the `POST pulls` nothing fails
//! the request: the assignee and the reviewers that GitHub refuses are warnings of the pull request it created.

use crate::pull_request_text::{AncestorText, CommitText, PullRequestTextInput, issue_texts, pull_request_text};
use crate::pull_request_writes::{request_reviews, unique_logins};
use crate::pull_requests::{GitHubWriteError, visible_data};
use anyhow::{Result, anyhow, bail};
use domain_policy::armed::arm_of;
use domain_policy::shown::listed_title;
use domain_types::pull_request::{CreatedPullRequest, GitHubUser, NewPullRequest, PullRequest, PullRequestState, Reviewer, ReviewerState};
use git_executor::git_command_executor::GitCommandExecutor;
use git_ops::branch_description::{Description, read_descriptions};
use github::client::{GitHubClient, GitHubError};
use github::service::{GitHubFailure, GitHubService, RequestKind};
use serde::Deserialize;
use std::time::Duration;
use sync_core::github_repository::GitHubRepository;
use sync_core::issue_navigation::load_issue_navigation_config;
use sync_utils::issue_pattern::issue_lead;
use sync_utils::span::in_current_span;
use sync_utils::timestamp::parse_rfc3339_timestamp;
use tracing::instrument;
use youtrack::service::YouTrackService;

#[derive(Debug, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct GetNewPullRequestParams {
  pub repository_path: String,
  /// The full branch name on the remote, e.g. `user/virtual/feature-auth`
  pub head: String,
  /// The branch it merges into, as the remote names it: the baseline, `master`
  pub base: String,
  /// The branches it is built on, as the remote names them, the root first (`user/virtual/auth`): their commits are in
  /// the pull request too, and its text names them
  #[serde(default)]
  pub stack_ancestors: Vec<String>,
}

/// What a creation asks GitHub for (`operations`: the app's Create Pull Request and `brd safe-push --create-pull-request`)
#[derive(Debug, Clone)]
pub struct CreatePullRequestParams {
  pub repository_path: String,
  /// The virtual branch name, e.g. `feature-auth`, or the root of the whole stack: named when a pull request that already
  /// exists is not listed yet (it is found by `head`)
  pub branch_name: String,
  pub head: String,
  pub base: String,
  pub title: String,
  pub body: String,
  /// Logins; the author's own is left out, GitHub refuses it
  pub reviewers: Vec<String>,
  pub assign_self: bool,
  /// The branch (or its base) was just pushed: GitHub may not know it for a moment (a Space mirror copies it), so a
  /// creation GitHub refuses for a missing head or base is asked again until `MIRROR_WAIT` (`create_pull_request`)
  pub wait_for_mirror: bool,
  /// A draft: nobody is asked to review it until it is marked ready (a shown review before its branch landed); only a
  /// draft names `draft` in the body of `POST pulls`
  pub draft: bool,
}

#[derive(Debug, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct SearchGitHubUsersParams {
  pub repository_path: String,
  pub query: String,
}

/// The users a search shows
const SEARCH_LIMIT: u32 = 10;
/// A shorter query matches too many users to be of use
pub const MIN_SEARCH_LENGTH: usize = 2;

/// The text of the pull request of `params.head` into `params.base` on `remote` (`pull_request_text`): the description of
/// the branch (`brd describe`), else the commits the pull request will show, those of the local branch, which the
/// creation pushes first, against `<remote>/<base>`, with the summaries of their issues that `youtrack` answers. The
/// viewer is left to the caller, who asks GitHub. Two git processes (`read_new_pull_request`).
#[instrument(skip_all, fields(head = %params.head))]
pub async fn new_pull_request(git: &GitCommandExecutor, youtrack: Option<&YouTrackService>, remote: &str, params: &GetNewPullRequestParams) -> Result<NewPullRequest> {
  let read = {
    let (git, remote, path, head, base, ancestors) = (
      git.clone(),
      remote.to_string(),
      params.repository_path.clone(),
      params.head.clone(),
      params.base.clone(),
      params.stack_ancestors.clone(),
    );
    tokio::task::spawn_blocking(in_current_span(move || {
      let commits = read_new_pull_request(&git, &path, &remote, &head, &base, &ancestors)?;
      Ok::<_, anyhow::Error>((commits, load_issue_navigation_config(&path)))
    }))
    .await
    .map_err(|e| anyhow!("The pull request text task failed: {e}"))??
  };
  let (commits, links) = read;
  let input = commits.input(&params.head);
  let issues = if input.description.is_some() {
    Vec::new()
  } else {
    issue_texts(&input.issue_keys(), links.as_ref(), youtrack).await
  };
  let (title, body) = pull_request_text(&input, &issues);
  Ok(NewPullRequest { title, body, viewer_login: None })
}

/// What the pull request of a branch will show, as `read_new_pull_request` reads it
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewPullRequestCommits {
  pub description: Option<Description>,
  /// Its own commits, oldest first
  pub commits: Vec<CommitText>,
  /// The branches it is built on, the root first, each with the commits of it the pull request shows
  pub ancestors: Vec<AncestorText>,
}

impl NewPullRequestCommits {
  /// The input of the text of the pull request of `head`
  pub fn input<'a>(&'a self, head: &'a str) -> PullRequestTextInput<'a> {
    PullRequestTextInput {
      branch_name: virtual_name(head),
      description: self.description.as_ref(),
      commits: self.commits.clone(),
      ancestors: self.ancestors.clone(),
    }
  }
}

/// `auth` of `user/virtual/auth`
fn virtual_name(full_name: &str) -> &str {
  full_name.rsplit("/virtual/").next().unwrap_or(full_name)
}

/// The description of `head`, and without one the commits of the local branch against `<remote>/<base>`, or against the
/// local virtual branch `base` of a layer of a stack of GitHub (its parent's, which the plan pushes first): the commits
/// up to the tip of each of `ancestors` (the root first) are the ancestor's, the rest the branch's own. Two git
/// processes: `config`, and without a description one `log` whose decorations are the tips of the ancestors.
#[instrument(skip(git))]
pub fn read_new_pull_request(git: &GitCommandExecutor, repository_path: &str, remote: &str, head: &str, base: &str, ancestors: &[String]) -> Result<NewPullRequestCommits> {
  let description = read_descriptions(git, repository_path)?.remove(&format!("refs/heads/{head}"));
  if description.is_some() {
    return Ok(NewPullRequestCommits {
      description,
      commits: Vec::new(),
      ancestors: Vec::new(),
    });
  }
  let range = if base.contains("/virtual/") {
    format!("refs/heads/{base}..refs/heads/{head}")
  } else {
    format!("refs/remotes/{remote}/{base}..refs/heads/{head}")
  };
  // the ancestors decorate their tips; the branch itself when there are none, so that no other ref is read
  let decorated: Vec<String> = if ancestors.is_empty() {
    vec![format!("--decorate-refs=refs/heads/{head}")]
  } else {
    ancestors.iter().map(|ancestor| format!("--decorate-refs=refs/heads/{ancestor}")).collect()
  };
  let mut args: Vec<&str> = vec!["log", "--reverse", "--format=%D%x1f%s%x1f%b%x1e"];
  args.extend(decorated.iter().map(String::as_str));
  args.extend([range.as_str(), "--"]);
  let (log, exit_code) = git.execute_command_with_status(&args, repository_path)?;
  if exit_code != 0 {
    bail!("Cannot read the commits of {range}: {log}");
  }
  let mut groups: Vec<AncestorText> = ancestors
    .iter()
    .map(|ancestor| AncestorText {
      name: virtual_name(ancestor).to_string(),
      subjects: Vec::new(),
    })
    .collect();
  let mut pending: Vec<CommitText> = Vec::new();
  for record in log.split('\x1e').map(|record| record.trim_start_matches('\n')).filter(|record| !record.is_empty()) {
    let mut fields = record.splitn(3, '\x1f');
    let (decorations, subject, body) = (fields.next().unwrap_or_default(), fields.next().unwrap_or_default(), fields.next().unwrap_or_default());
    pending.push(CommitText {
      subject: subject.trim().to_string(),
      body: body.trim().to_string(),
    });
    // `HEAD -> user/virtual/auth, user/virtual/login`: the commits so far belong to the ancestor whose tip this is
    let tip_of = decorations
      .split(", ")
      .map(|decoration| decoration.trim_start_matches("HEAD -> "))
      .find_map(|name| ancestors.iter().position(|ancestor| ancestor == name));
    if let Some(index) = tip_of {
      groups[index].subjects.extend(std::mem::take(&mut pending).into_iter().map(|commit| commit.subject));
    }
  }
  Ok(NewPullRequestCommits {
    description: None,
    commits: pending,
    ancestors: groups,
  })
}

/// The login of the user of the token the pull requests are asked with
#[instrument(skip(github))]
pub async fn read_viewer_login(github: &GitHubService, repository_path: &str, repository: &GitHubRepository) -> Result<String, GitHubFailure> {
  github
    .ask(repository_path, &repository.full_name(), RequestKind::Single, |client, token| async move {
      client.viewer_login(&token).await
    })
    .await
}

/// What the creation got from GitHub
enum Creation {
  Created {
    pull_request: Box<GhCreatedPullRequest>,
    requested: Vec<String>,
    assignees: Vec<String>,
    warnings: Vec<String>,
  },
  /// GitHub already has an open pull request of the branch
  Exists,
}

/// Opens the pull request of `params.head` into `params.base`: `GET /user`, `POST pulls`, then the user as its assignee
/// (`POST issues/<n>/assignees`) and the reviewers (`POST pulls/<n>/requested_reviewers`). A pull request that already
/// exists is found instead and left as it is.
#[instrument(skip(github, params), fields(head = %params.head, base = %params.base))]
pub async fn create_pull_request(github: &GitHubService, repository: &GitHubRepository, params: &CreatePullRequestParams) -> Result<CreatedPullRequest, GitHubWriteError> {
  create_pull_request_waiting(github, repository, params, MIRROR_WAIT).await
}

/// How long a creation right after a push asks again while GitHub doesn't have the branch (`wait_for_mirror`): a
/// Space mirror copies a pushed branch a few seconds later
pub const MIRROR_WAIT: MirrorWait = MirrorWait {
  poll: Duration::from_secs(2),
  deadline: Duration::from_secs(30),
};

/// The pause between two asks and the time after which a missing branch is an error
#[derive(Clone, Copy, Debug)]
pub struct MirrorWait {
  pub poll: Duration,
  pub deadline: Duration,
}

/// `create_pull_request` with the wait for a mirror given: the tests wait milliseconds
pub(crate) async fn create_pull_request_waiting(
  github: &GitHubService,
  repository: &GitHubRepository,
  params: &CreatePullRequestParams,
  wait: MirrorWait,
) -> Result<CreatedPullRequest, GitHubWriteError> {
  let title = params.title.trim();
  if title.is_empty() || title.contains(['\n', '\r']) {
    return Err(GitHubWriteError::Refused("A pull request needs a title of one line".to_string()));
  }
  let mut waited = Duration::ZERO;
  let creation = loop {
    match post_pull_request(github, repository, params, title).await {
      // nothing was created: asking again is safe
      Err(failure) if params.wait_for_mirror && is_missing_ref(&failure) && waited < wait.deadline => {
        tokio::time::sleep(wait.poll).await;
        waited += wait.poll;
      }
      creation => break creation,
    }
  }
  .map_err(|failure| creation_error(failure, params))?;
  match creation {
    Creation::Created {
      pull_request,
      requested,
      assignees,
      warnings,
    } => Ok(CreatedPullRequest {
      created_at: created_at_of(&pull_request),
      pull_request: to_pull_request(*pull_request, requested),
      created: true,
      assignees,
      warnings,
    }),
    Creation::Exists => {
      let existing = open_pull_request_of_head(github, repository, params)
        .await
        .map_err(|failure| creation_error(failure, params))?
        .ok_or_else(|| GitHubWriteError::Refused(format!("{} already has a pull request, but GitHub does not find it", params.branch_name)))?;
      Ok(CreatedPullRequest {
        created_at: existing.1,
        pull_request: existing.0,
        created: false,
        assignees: Vec::new(),
        warnings: Vec::new(),
      })
    }
  }
}

/// The open pull request of `params.head` in `repository`, from `GET pulls?head=<owner>:<head>&state=open`: the REST
/// list reads the pull requests themselves, so one created a moment ago (a retry after a timeout, the app and `bd
/// --create-pull-request` at once) is found while GitHub's search does not list it yet
async fn open_pull_request_of_head(github: &GitHubService, repository: &GitHubRepository, params: &CreatePullRequestParams) -> Result<Option<(PullRequest, u32)>, GitHubFailure> {
  let head = format!("{}:{}", repository.owner, params.head);
  let (owner, name, head) = (repository.owner.as_str(), repository.name.as_str(), head.as_str());
  let found = github
    .ask(&params.repository_path, &repository.full_name(), RequestKind::Single, |client, token| async move {
      client
        .get::<Vec<GhCreatedPullRequest>>(&token, &["repos", owner, name, "pulls"], &[("head", head), ("state", "open")])
        .await
    })
    .await?;
  Ok(
    found
      .into_iter()
      .find(|pull_request| pull_request.head.git_ref == params.head)
      .map(|pull_request| (created_at_of(&pull_request), pull_request))
      .map(|(created_at, pull_request)| (to_pull_request(pull_request, Vec::new()), created_at)),
  )
}

/// `GET /user`, `POST pulls`, then the assignee and the reviewers of the pull request it created (`create_pull_request`)
async fn post_pull_request(github: &GitHubService, repository: &GitHubRepository, params: &CreatePullRequestParams, title: &str) -> Result<Creation, GitHubFailure> {
  let mut request = serde_json::json!({"title": title, "body": params.body, "head": params.head, "base": params.base});
  // only a draft names it: an ordinary pull request sends the body it always sent
  if params.draft {
    request["draft"] = serde_json::Value::Bool(true);
  }
  let (owner, name, request) = (repository.owner.as_str(), repository.name.as_str(), &request);
  github
    .ask(&params.repository_path, &repository.full_name(), RequestKind::Single, |client, token| async move {
      // first: a 401 here replaces the token before anything is written
      let viewer = client.viewer_login(&token).await?;
      let pull_request = match client.post::<GhCreatedPullRequest, _>(&token, &["repos", owner, name, "pulls"], request).await {
        Ok(pull_request) => pull_request,
        Err(GitHubError::Http { status: 422, message }) if message.contains("already exists") => return Ok(Creation::Exists),
        Err(error) => return Err(error),
      };
      // from here on, nothing fails the request: the pull request exists
      let number = pull_request.number.to_string();
      let mut warnings = Vec::new();
      let assignees = if params.assign_self {
        assign(&client, &token, [owner, name, number.as_str()], &viewer, &mut warnings).await
      } else {
        Vec::new()
      };
      let reviewers = unique_logins(&params.reviewers, Some(&viewer));
      let requested = match request_reviews(&client, &token, [owner, name, number.as_str()], &reviewers).await {
        Ok(answer) => {
          warnings.extend(
            answer
              .refused
              .iter()
              .map(|refused| format!("cannot request review from {}: {}", refused.login, refused.reason)),
          );
          answer.requested
        }
        Err(error) => {
          warnings.push(format!("cannot request review from {}: {}", reviewers.join(", "), error.message()));
          Vec::new()
        }
      };
      Ok(Creation::Created {
        pull_request: Box::new(pull_request),
        requested,
        assignees,
        warnings,
      })
    })
    .await
}

/// Waits until GitHub has `branch` (`GET repos/…/branches/<name>` every `wait.poll`): GitHub's form of a new pull
/// request opened right after a push shows nothing while a mirror hasn't copied the branch yet. False after
/// `wait.deadline`; an error other than the missing branch (404) ends the wait at once.
#[instrument(skip(github))]
pub async fn wait_for_branch(github: &GitHubService, repository_path: &str, repository: &GitHubRepository, branch: &str, wait: MirrorWait) -> Result<bool, GitHubFailure> {
  wait_for(github, repository_path, repository, branch, None, wait).await
}

/// `wait_for_branch` until GitHub has `branch` at `tip`: the push of a branch it has moved it, which a mirror copies a
/// moment later (a shown review asks its reviewers again only once GitHub shows them the fix)
#[instrument(skip(github))]
pub async fn wait_for_branch_at(
  github: &GitHubService,
  repository_path: &str,
  repository: &GitHubRepository,
  branch: &str,
  tip: &str,
  wait: MirrorWait,
) -> Result<bool, GitHubFailure> {
  wait_for(github, repository_path, repository, branch, Some(tip), wait).await
}

async fn wait_for(github: &GitHubService, repository_path: &str, repository: &GitHubRepository, branch: &str, at: Option<&str>, wait: MirrorWait) -> Result<bool, GitHubFailure> {
  let mut waited = Duration::ZERO;
  loop {
    let answer = github
      .ask(repository_path, &repository.full_name(), RequestKind::Single, |client, token| async move {
        let mut path = vec!["repos", repository.owner.as_str(), repository.name.as_str(), "branches"];
        path.extend(branch.split('/'));
        match client.get::<GhBranch>(&token, &path, &[]).await {
          Ok(found) => Ok(at.is_none_or(|tip| found.commit.and_then(|commit| commit.sha).as_deref() == Some(tip))),
          Err(GitHubError::NoAccess { status: 404, .. }) => Ok(false),
          Err(error) => Err(error),
        }
      })
      .await?;
    if answer {
      return Ok(true);
    }
    if waited >= wait.deadline {
      return Ok(false);
    }
    tokio::time::sleep(wait.poll).await;
    waited += wait.poll;
  }
}

/// A branch of the REST API (`GET branches/<name>`), by the commit it is at
#[derive(Debug, serde::Deserialize)]
struct GhBranch {
  commit: Option<GhBranchCommit>,
}

#[derive(Debug, serde::Deserialize)]
struct GhBranchCommit {
  sha: Option<String>,
}

/// GitHub refused the creation for a head or a base it doesn't have: a mirror copies a pushed branch a moment later
fn is_missing_ref(failure: &GitHubFailure) -> bool {
  matches!(failure, GitHubFailure::Failed { error: GitHubError::Http { status: 422, message }, .. } if message.contains("head invalid") || message.contains("base invalid"))
}

/// The user as the assignee of pull request `<n>`; GitHub leaves out a user it can't assign without an error, so the
/// answer's assignees are what counts
async fn assign(client: &GitHubClient, token: &str, [owner, name, number]: [&str; 3], viewer: &str, warnings: &mut Vec<String>) -> Vec<String> {
  let body = serde_json::json!({"assignees": [viewer]});
  match client.post::<GhAssignees, _>(token, &["repos", owner, name, "issues", number, "assignees"], &body).await {
    Ok(answer) => {
      let assignees: Vec<String> = answer.assignees.into_iter().map(|assignee| assignee.login).collect();
      if !assignees.iter().any(|login| login.eq_ignore_ascii_case(viewer)) {
        warnings.push(format!("cannot assign the pull request to {viewer}: GitHub left the assignee out"));
      }
      assignees
    }
    Err(error) => {
      warnings.push(format!("cannot assign the pull request to {viewer}: {}", error.message()));
      Vec::new()
    }
  }
}

/// A failed creation in the words of the form: GitHub doesn't know a branch it was just pushed to (a mirror copies it
/// a moment later), or the commits are in the base already
fn creation_error(failure: GitHubFailure, params: &CreatePullRequestParams) -> GitHubWriteError {
  if let GitHubFailure::Failed {
    error: GitHubError::Http { status: 422, message },
    ..
  } = &failure
  {
    if message.contains("head invalid") {
      return GitHubWriteError::Refused(format!(
        "GitHub doesn't have {} yet: a mirror copies a pushed branch a moment later; try again",
        params.head
      ));
    }
    if message.contains("base invalid") {
      return GitHubWriteError::Refused(format!("GitHub doesn't have the base {}: push it first", params.base));
    }
  }
  GitHubWriteError::GitHub(failure)
}

/// When GitHub opened the pull request, Unix seconds; 0 where it didn't say
fn created_at_of(gh: &GhCreatedPullRequest) -> u32 {
  gh.created_at.as_deref().and_then(parse_rfc3339_timestamp).unwrap_or(0)
}

fn to_pull_request(gh: GhCreatedPullRequest, requested: Vec<String>) -> PullRequest {
  let requested = if requested.is_empty() {
    gh.requested_reviewers.into_iter().map(|reviewer| reviewer.login).collect()
  } else {
    requested
  };
  // of a shown review without its prefix, which its badge says
  let title = listed_title(&gh.title, &gh.base.git_ref).to_owned();
  PullRequest {
    number: gh.number,
    title_lead: issue_lead(&title),
    title,
    url: gh.html_url,
    state: PullRequestState::Open,
    is_draft: gh.draft,
    review_decision: None,
    head_ref_name: gh.head.git_ref,
    base_ref_name: gh.base.git_ref,
    head_ref_oid: gh.head.sha,
    checks: None,
    updated_at: gh.updated_at.as_deref().and_then(parse_rfc3339_timestamp).unwrap_or(0),
    closed_at: None,
    reviewers: requested
      .into_iter()
      .map(|login| Reviewer {
        login,
        state: ReviewerState::Requested,
        requested: true,
      })
      .collect(),
    author: gh.user.map(|user| user.login),
    merge_state: None,
    auto_merge: None,
    stack: None,
    armed: gh.body.as_deref().and_then(arm_of),
    approved_at: None,
    bot_verdict: None,
  }
}

/// The users of `repository` a review can be asked from whose login or name matches `query` (GitHub's
/// `assignableUsers`: who can push); empty for a query shorter than `MIN_SEARCH_LENGTH`
#[instrument(skip(github))]
pub async fn search_github_users(github: &GitHubService, repository_path: &str, repository: &GitHubRepository, query: &str) -> Result<Vec<GitHubUser>, GitHubFailure> {
  let query = query.trim();
  if query.chars().count() < MIN_SEARCH_LENGTH {
    return Ok(Vec::new());
  }
  let full_name = repository.full_name();
  let variables = serde_json::json!({"owner": repository.owner, "name": repository.name, "q": query, "first": SEARCH_LIMIT});
  let (variables, full_name_ref) = (&variables, full_name.as_str());
  let data = github
    .ask(repository_path, &full_name, RequestKind::Listing, |client, token| async move {
      let response = client.graphql::<GhUsersData>(&token, USERS_QUERY, variables).await?;
      visible_data(response, full_name_ref, |data| data.repository.is_some())
    })
    .await?;
  Ok(
    data
      .repository
      .map_or_default(|repository| repository.assignable_users.nodes.into_iter().flatten().collect()),
  )
}

const USERS_QUERY: &str = "query($owner: String!, $name: String!, $q: String!, $first: Int!) {
  repository(owner: $owner, name: $name) { assignableUsers(query: $q, first: $first) { nodes { login name } } }
}";

#[derive(Deserialize)]
struct GhUsersData {
  repository: Option<GhUsersRepository>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GhUsersRepository {
  assignable_users: GhUserNodes,
}

#[derive(Deserialize)]
struct GhUserNodes {
  #[serde(default)]
  nodes: Vec<Option<GitHubUser>>,
}

/// The answer to `POST /repos/{owner}/{repo}/pulls`
#[derive(Debug, Deserialize)]
struct GhCreatedPullRequest {
  number: u32,
  html_url: String,
  title: String,
  #[serde(default)]
  draft: bool,
  head: GhBranchRef,
  base: GhBranchRef,
  updated_at: Option<String>,
  #[serde(default)]
  created_at: Option<String>,
  #[serde(default)]
  requested_reviewers: Vec<GhUserLogin>,
  user: Option<GhUserLogin>,
  /// Its text, whose mark says Safe Push When Approved (`domain_policy::armed::arm_of`)
  #[serde(default)]
  body: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GhBranchRef {
  #[serde(rename = "ref")]
  git_ref: String,
  #[serde(default)]
  sha: String,
}

#[derive(Debug, Deserialize)]
struct GhUserLogin {
  login: String,
}

/// The issue `POST issues/<n>/assignees` answers with
#[derive(Debug, Deserialize)]
struct GhAssignees {
  #[serde(default)]
  assignees: Vec<GhUserLogin>,
}
