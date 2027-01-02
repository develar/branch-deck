//! The fixtures of the remote services: what a test sets in the shapes the page knows (`PatronusRobot`,
//! `PatronusRobotProgress`), written once into the wire form of the fake that the real service then reads, so the
//! answer the page gets went through the real client and service. `remote_fixtures_test.rs` keeps each form faithful:
//! the real parser of the wire form gives back the fixture.

use crate::remote_host::{GITHUB_TOKEN, GITHUB_VIEWER, HeldAnswer, PAGE_CLOCK_START, RemoteHost};
use crate::state::AppState;
use app_settings::journals::{activity_projects, remember_journal};
use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use domain_types::branch_names::{to_final_branch_name, to_stack_branch_name};
use domain_types::error::HolderTool;
use domain_types::landing::{PlannedEffect, StartRoute};
use domain_types::operation::{EffectRecord, EffectStatus, Intent, OperationId, OperationResult, OperationStats, OperationStep, Outcome, Resource};
use domain_types::patronus::{PatronusAvailability, PatronusProfile, PatronusPushMode, PatronusRobot, PatronusRobotProgress, PatronusRobotStatus, PatronusRobotsResult};
use domain_types::pull_request::{GitHubUser, MergedPullRequest, PullRequest, PullRequestAvailability, PullRequestsResult, TokenSource};
use domain_types::session::SyncReason;
use git_executor::git_command_executor::GitCommandExecutor;
use git_ops::revs::resolve_commit;
use github::fake_github::FakeAnswer;
use github::fake_repository::{FakePull, RepositoryState, search_data, stacks_of};
use lease_pool::lease::{Pool, Slot, canonical_path};
use operations::journal::journal_path;
use operations::registry::OperationRequest;
use operations::registry_file::{External, PendingStart, ProcessRegistry, Record, RecordStatus};
use operations::registry_watch::touch_stamp;
use patronus::client::{MERGE_PROFILE_ID_OPTION, MERGE_PROFILE_NAME_OPTION, REVIEW_APPROVAL_CHECK_SKIP_OPTION};
use remote_facts::pull_requests::parse_pull_request_maps;
use repository_model::session::SessionKey;
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use sync_core::github_repository::{GITHUB_REPOSITORY_CONFIG, GitHubRepository, parse_known_github_repository};
use sync_utils::process_scan::{host_name, process_started};
use sync_utils::span::in_current_span;
use sync_utils::timestamp::{format_utc_timestamp, unix_now};

/// `robot` as Patronus lists it, its source branch the full ref of its virtual branch or of the stack branch of its
/// whole stack under `branch_prefix`; of a robot someone else started (`started_by`) the owner is that person, else the
/// user (id 1, who asks). Its profile is in the options, where a poll and the details have it; its URL is
/// the one the client derives from its id (the pages of `PATRONUS_URL`). An empty or `~N` `sourceRevision` stays for the hook of the host, which
/// resolves it when Patronus answers (`resolve_source_revision`)
pub fn fixture_robot(robot: &PatronusRobot, branch_prefix: &str) -> anyhow::Result<serde_json::Value> {
  let source_branch = match (robot.stack_root.as_deref(), robot.branch_name.as_deref()) {
    (Some(root), _) => Some(format!("refs/heads/{}", to_stack_branch_name(branch_prefix, root)?)),
    (None, Some(branch_name)) => Some(format!("refs/heads/{}", to_final_branch_name(branch_prefix, branch_name)?)),
    (None, None) => None,
  };
  let mut wire = serde_json::json!({
    "id": robot.id,
    "name": robot.name,
    "repository": crate::remote_host::SPACE_REPOSITORY,
    "sourceBranch": source_branch,
    "sourceRevision": robot.source_revision,
    "targetBranch": robot.target_branch,
    "startDateTime": format_utc_timestamp(robot.start_time),
    "finishDateTime": robot.finish_time.map(format_utc_timestamp),
    "status": status_name(robot.status),
    "pushMode": push_mode_name(robot.push_mode),
    "cancellationReason": robot.cancellation_reason,
    "githubPrUrl": robot.pull_request.as_ref().map(|link| link.url.clone()),
    "owner": match &robot.started_by {
      Some(name) => serde_json::json!({"type": "USER", "id": format!("user-{name}"), "name": name}),
      None => serde_json::json!({"type": "USER", "id": "1", "name": "Me"}),
    },
  });
  if let Some(profile) = &robot.profile {
    let mut options = serde_json::Map::new();
    let mut option = |key: &str, value: Option<String>| {
      if let Some(value) = value {
        options.insert(key.to_string(), serde_json::Value::String(value));
      }
    };
    option(MERGE_PROFILE_ID_OPTION, profile.id.clone());
    option(MERGE_PROFILE_NAME_OPTION, profile.name.clone());
    option(REVIEW_APPROVAL_CHECK_SKIP_OPTION, profile.skips_review.map(|skips| skips.to_string()));
    wire["options"] = serde_json::Value::Object(options);
  }
  Ok(wire)
}

/// What `robot-start-supported` answers for these merge profiles (`PatronusStartOptions` names the regular and the
/// emergency ones apart, as the service splits them): start supported, each mode by its wire name
pub fn fixture_start_options(fixture: &PatronusProfilesFixture) -> serde_json::Value {
  let profile = |profile: &PatronusProfile, emergency: bool| {
    serde_json::json!({
      "id": profile.id,
      "name": profile.name,
      "description": profile.description,
      "allowedPushModes": profile.allowed_push_modes.iter().map(|mode| push_mode_name(*mode)).collect::<Vec<_>>(),
      "isEmergency": emergency,
    })
  };
  let regular = fixture.profiles.iter().map(|it| profile(it, false));
  let emergency = fixture.emergency_profiles.iter().map(|it| profile(it, true));
  serde_json::json!({"supported": true, "profiles": regular.chain(emergency).collect::<Vec<_>>()})
}

/// The merge profiles Patronus offers for a start, as `PatronusStartOptions` names them. The default profile is not
/// set here: the real service takes the profile of the branch's last robot, which a fixture robot names (`profile`)
#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PatronusProfilesFixture {
  #[serde(default)]
  pub profiles: Vec<PatronusProfile>,
  #[serde(default)]
  pub emergency_profiles: Vec<PatronusProfile>,
}

/// What `robots/progress` folds for the robot `robot_id` that `progress` shows at `now` (Unix seconds): one running
/// check, the one that ends last, and the queued ones
pub fn fixture_progress(robot_id: &str, progress: &PatronusRobotProgress, now: u32) -> serde_json::Value {
  let finish = match (progress.remaining_seconds, progress.overtime_seconds) {
    (Some(remaining), _) => Some(now.saturating_add(remaining)),
    (None, Some(overtime)) => Some(now.saturating_sub(overtime)),
    (None, None) => None,
  };
  #[expect(clippy::cast_precision_loss, reason = "a percent of 0 to 100")]
  let fraction = progress.check_percent.map_or(0.0, |percent| percent as f32 / 100.0);
  serde_json::json!({
    "robotId": robot_id,
    "estimatedFinishAt": finish.map(format_utc_timestamp),
    "longestCheck": progress.check_name.as_ref().map(|name| serde_json::json!({"checkId": "1", "name": name, "progress": fraction})),
    "queuedChecks": progress.queued,
    "runningChecks": 1,
    "finishedChecks": 0,
    "probablyHanging": progress.probably_hanging,
  })
}

/// An empty `sourceRevision` of `robot` (wire form) is the commit its `sourceBranch` points to in the test repository
/// now, `~N` the Nth first parent of it; any other revision stays. Not resolved (no such branch): none
pub fn resolve_source_revision(git: &GitCommandExecutor, repository_path: &str, robot: &mut serde_json::Value) {
  let (Some(revision), Some(branch)) = (robot["sourceRevision"].as_str(), robot["sourceBranch"].as_str()) else {
    return;
  };
  if !(revision.is_empty() || revision.starts_with('~')) {
    return;
  }
  let resolved = resolve_commit(git, repository_path, &format!("{branch}{revision}")).ok().flatten();
  robot["sourceRevision"] = resolved.into();
}

const fn status_name(status: PatronusRobotStatus) -> &'static str {
  match status {
    PatronusRobotStatus::Running => "RUNNING",
    PatronusRobotStatus::Canceling => "CANCELING",
    PatronusRobotStatus::Canceled => "CANCELED",
    PatronusRobotStatus::Failure => "FAILURE",
    PatronusRobotStatus::Success => "SUCCESS",
    PatronusRobotStatus::Unknown => "UNKNOWN",
  }
}

const fn push_mode_name(mode: PatronusPushMode) -> &'static str {
  match mode {
    PatronusPushMode::DryRun => "DRY_RUN",
    PatronusPushMode::Rebase => "REBASE",
    PatronusPushMode::RebaseAutosquash => "REBASE_AUTOSQUASH",
    PatronusPushMode::SquashAll => "SQUASH_ALL",
    PatronusPushMode::Merge => "MERGE",
    PatronusPushMode::Unknown => "UNKNOWN",
  }
}

/// The TeamCity checks and the problems of robots, by robot id, and the failed builds of check attempts, by attempt id,
/// as Patronus answers them (`teamCityChecks`, `problems`, `builds`): what the details, the failure and the doomed robots
/// of the real service are read from. A robot or an attempt without them has none
#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PatronusDetailsFixture {
  #[serde(default)]
  checks: HashMap<String, serde_json::Value>,
  #[serde(default)]
  problems: HashMap<String, serde_json::Value>,
  #[serde(default)]
  attempt_builds: HashMap<String, serde_json::Value>,
}

pub(crate) type FixtureResult = Result<StatusCode, (StatusCode, String)>;

pub(crate) fn unknown_repository() -> (StatusCode, String) {
  (StatusCode::UNPROCESSABLE_ENTITY, "no such test repository".to_string())
}

/// The remote host of the repository `id` and its path
pub(crate) fn host_of(state: &AppState, id: &str) -> Result<(Arc<RemoteHost>, String), (StatusCode, String)> {
  let repo = state.repositories.get(id).ok_or_else(unknown_repository)?;
  Ok((repo.remote(&state.git_executor), repo.path.clone()))
}

/// Sets what Patronus answers from now on: the robots of the list, of a poll (those whose status changed) and of the
/// details; a `githubRepository` is written as the repository's `branchdeck.githubRepository` and is the repository of
/// the fake GitHub (`set_pull_requests` sets it too); off Patronus for `notPatronus`, the token rejected for `notLoggedIn`, a failure of Patronus for `error`. The
/// source branch of a robot is the full ref under the repository's `branchdeck.branchPrefix`; an empty `sourceRevision`
/// is the tip of that branch when Patronus answers, `~N` its Nth first parent
pub async fn set_patronus(Path(id): Path<String>, State(state): State<Arc<AppState>>, Json(result): Json<PatronusRobotsResult>) -> FixtureResult {
  let (host, path) = host_of(&state, &id)?;
  let git = state.git_executor.clone();
  let robots_of = result.robots;
  let github_repository = match result.github_repository.as_deref() {
    Some(known) => Some(parse_known_github_repository(Some(known)).ok_or_else(|| (StatusCode::UNPROCESSABLE_ENTITY, format!("{known} is no owner/name")))?),
    None => None,
  };
  if let Some(github) = &github_repository {
    // the one fact of both fixtures: the repository the config names is the one the fake GitHub has
    host.github_repository().update(|state| {
      state.owner.clone_from(&github.owner);
      state.name.clone_from(&github.name);
    });
  }
  let robots = tokio::task::spawn_blocking(in_current_span(move || -> anyhow::Result<Vec<serde_json::Value>> {
    // the GitHub mirror is the repository's, as the app reads it (`resolve_github_repository`)
    if let Some(github) = &github_repository {
      write_github_repository(&git, &path, Some(github))?;
    }
    let prefix = crate::state::read_local_branch_prefix(&git, &path)?.prefix;
    robots_of.iter().map(|robot| fixture_robot(robot, &prefix)).collect()
  }))
  .await
  .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
  .map_err(|e| (StatusCode::UNPROCESSABLE_ENTITY, format!("{e:#}")))?;
  let (patronus_host, status) = match result.availability {
    PatronusAvailability::NotPatronus => (false, 200),
    PatronusAvailability::NotLoggedIn => (true, 401),
    PatronusAvailability::Error { .. } => (true, 500),
    PatronusAvailability::Available => (true, 200),
  };
  host.set_patronus(patronus_host, status, robots);
  Ok(StatusCode::OK)
}

/// Sets what Patronus folds as the progress of running robots (`robots/progress`), by robot id, as of now
pub async fn set_patronus_progress(Path(id): Path<String>, State(state): State<Arc<AppState>>, Json(progress): Json<HashMap<String, PatronusRobotProgress>>) -> FixtureResult {
  let (host, _) = host_of(&state, &id)?;
  let now = unix_now();
  *host.patronus().progress.lock().expect("patronus progress lock") = progress
    .iter()
    .map(|(robot_id, progress)| (robot_id.clone(), fixture_progress(robot_id, progress, now)))
    .collect();
  Ok(StatusCode::OK)
}

/// Sets the merge profiles Patronus offers for a start (`PatronusProfilesFixture`); none until set
pub async fn set_patronus_profiles(Path(id): Path<String>, State(state): State<Arc<AppState>>, Json(fixture): Json<PatronusProfilesFixture>) -> FixtureResult {
  let (host, _) = host_of(&state, &id)?;
  host.set_patronus_start_options(fixture_start_options(&fixture));
  Ok(StatusCode::OK)
}

/// What the `CodeOwners` service of the repository answers from now on (`POST /repositories/{id}/codeowners`): the body
/// of the lookup of each group by its name, as the service answers it (`codeowners::fake_codeowners::group_json`); `real`
/// the groups that answer the lookup the real service gave (`real_lookup`: two members, one away on vacation, fields
/// Branch Deck doesn't read), under their own name. A group of neither is one the service doesn't know (404)
#[derive(Deserialize)]
pub struct CodeOwnersFixture {
  #[serde(default)]
  pub groups: HashMap<String, serde_json::Value>,
  #[serde(default)]
  pub real: Vec<String>,
}

/// Sets the groups of the fake `CodeOwners` service (`CodeOwnersFixture`), in place of those before
pub async fn set_codeowners(Path(id): Path<String>, State(state): State<Arc<AppState>>, Json(fixture): Json<CodeOwnersFixture>) -> FixtureResult {
  let (host, _) = host_of(&state, &id)?;
  let fake = host.codeowners();
  fake.groups.lock().expect("codeowners groups lock").clear();
  for (name, group) in fixture.groups {
    fake.set_group(&name, group);
  }
  for name in fixture.real {
    let mut group = codeowners::fake_codeowners::real_lookup();
    group["name"] = serde_json::Value::String(name.clone());
    fake.set_group(&name, group);
  }
  Ok(StatusCode::OK)
}

/// The names of the groups the app looked up, in order
pub async fn get_codeowners(Path(id): Path<String>, State(state): State<Arc<AppState>>) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
  let (host, _) = host_of(&state, &id)?;
  Ok(Json(serde_json::json!({ "lookups": host.codeowners().lookups() })))
}

/// How Patronus answers a start from now on: `description` refuses every start with it (400), logged as any start;
/// `null` starts again
#[derive(Deserialize)]
pub struct PatronusStartRefusalFixture {
  pub description: Option<String>,
}

/// Sets whether Patronus refuses the starts (`PatronusStartRefusalFixture`); a start goes through until set
pub async fn set_patronus_start_refusal(Path(id): Path<String>, State(state): State<Arc<AppState>>, Json(fixture): Json<PatronusStartRefusalFixture>) -> FixtureResult {
  let (host, _) = host_of(&state, &id)?;
  *host.patronus().start_refusal.lock().expect("patronus start refusal lock") = fixture.description;
  Ok(StatusCode::OK)
}

/// The answers of the fakes a test holds back (`POST /repositories/{id}/remote-gates`): `hold` from now on, `fail` (an
/// answer the bridge gives) from now on, `release` the held and the failing ones; a deleted repository releases them all
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteGatesFixture {
  #[serde(default)]
  pub hold: Vec<HeldAnswer>,
  #[serde(default)]
  pub fail: Vec<HeldAnswer>,
  #[serde(default)]
  pub release: Vec<HeldAnswer>,
}

/// Holds or releases answers of the fakes (`RemoteGatesFixture`): a held request reaches its fake and waits there
pub async fn set_remote_gates(Path(id): Path<String>, State(state): State<Arc<AppState>>, Json(fixture): Json<RemoteGatesFixture>) -> FixtureResult {
  if fixture.fail.contains(&HeldAnswer::Push) {
    return Err((
      StatusCode::BAD_REQUEST,
      "a push fails as the remote refuses it: POST /repositories/{id}/remote/refusal".to_string(),
    ));
  }
  let (host, _) = host_of(&state, &id)?;
  host.set_failing(&fixture.fail, &fixture.release);
  host.release_answers(&fixture.release);
  host.hold_answers(&fixture.hold).map_err(|e| (StatusCode::CONFLICT, format!("{e:#}")))?;
  Ok(StatusCode::OK)
}

/// The held answers a request reached and waits at (`arrived`): the page asked, the answer is still to come
pub async fn get_remote_gates(Path(id): Path<String>, State(state): State<Arc<AppState>>) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
  let (host, _) = host_of(&state, &id)?;
  Ok(Json(serde_json::json!({ "arrived": host.arrived_answers() })))
}

/// Answers once a request reached the held answer `answer` and waits there (`{"arrived": true}`), or once its gate
/// opened before one did (`false`): a test waits for this event, as long as the test lasts, instead of polling `arrived`
/// for an assertion's time while the page computes what it asks under load; 409 for an answer the test does not hold
pub async fn get_remote_gate_arrival(Path((id, answer)): Path<(String, HeldAnswer)>, State(state): State<Arc<AppState>>) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
  let (host, _) = host_of(&state, &id)?;
  match host.arrival(answer).await {
    Some(arrived) => Ok(Json(serde_json::json!({ "arrived": arrived }))),
    None => Err((
      StatusCode::CONFLICT,
      "the answer is not held: POST /repositories/{id}/remote-gates with it first".to_string(),
    )),
  }
}

/// Sets the TeamCity checks and the problems Patronus answers for robots (`PatronusDetailsFixture`)
pub async fn set_patronus_details(Path(id): Path<String>, State(state): State<Arc<AppState>>, Json(fixture): Json<PatronusDetailsFixture>) -> FixtureResult {
  let (host, _) = host_of(&state, &id)?;
  let patronus = host.patronus();
  *patronus.checks.lock().expect("patronus checks lock") = fixture.checks;
  *patronus.problems.lock().expect("patronus problems lock") = fixture.problems;
  *patronus.attempt_builds.lock().expect("patronus attempt builds lock") = fixture.attempt_builds;
  Ok(StatusCode::OK)
}

/// More robots of the list, after those of `set_patronus` (`POST /repositories/{id}/patronus-history`): the history
/// the statistics count, the user's (owner `1`) and other people's
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PatronusHistoryFixture {
  pub robots: Vec<HistoryRobotFixture>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryRobotFixture {
  pub id: String,
  /// `1` is the user
  pub owner: String,
  pub status: PatronusRobotStatus,
  /// Unix seconds
  pub start_time: u32,
  pub finish_time: Option<u32>,
  /// The virtual branch it ran on, of the user's
  #[serde(default)]
  pub branch: Option<String>,
  #[serde(default)]
  pub dry_run: bool,
  #[serde(default)]
  pub source_robot_id: Option<String>,
}

/// `robot` as Patronus lists it to the statistics, its branch under `branch_prefix`
pub fn fixture_history_robot(robot: &HistoryRobotFixture, branch_prefix: &str) -> anyhow::Result<serde_json::Value> {
  let source_branch = robot
    .branch
    .as_deref()
    .map(|branch| to_final_branch_name(branch_prefix, branch).map(|name| format!("refs/heads/{name}")))
    .transpose()?;
  Ok(serde_json::json!({
    "id": robot.id,
    "name": robot.id,
    "repository": crate::remote_host::SPACE_REPOSITORY,
    "sourceBranch": source_branch,
    "sourceRevision": "",
    "targetBranch": "master",
    "startDateTime": format_utc_timestamp(robot.start_time),
    "finishDateTime": robot.finish_time.map(format_utc_timestamp),
    "status": status_name(robot.status),
    "pushMode": if robot.dry_run { "DRY_RUN" } else { "REBASE_AUTOSQUASH" },
    "type": "WEB_UI",
    "isEmergency": false,
    "sourceRobotId": robot.source_robot_id,
    "owner": {"type": "USER", "id": robot.owner, "name": format!("User {}", robot.owner)},
  }))
}

/// Adds the robots of `PatronusHistoryFixture` to the list of the fake Patronus
pub async fn set_patronus_history(Path(id): Path<String>, State(state): State<Arc<AppState>>, Json(fixture): Json<PatronusHistoryFixture>) -> FixtureResult {
  let (host, path) = host_of(&state, &id)?;
  let git = state.git_executor.clone();
  let prefix = tokio::task::spawn_blocking(in_current_span(move || crate::state::read_local_branch_prefix(&git, &path).map(|prefix| prefix.prefix)))
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
    .map_err(|e| (StatusCode::UNPROCESSABLE_ENTITY, format!("{e:#}")))?;
  let listed = fixture
    .robots
    .iter()
    .map(|robot| fixture_history_robot(robot, &prefix))
    .collect::<anyhow::Result<Vec<_>>>()
    .map_err(|e| (StatusCode::UNPROCESSABLE_ENTITY, format!("{e:#}")))?;
  let patronus = host.patronus();
  let mut robots = patronus.robots.lock().expect("patronus robots lock");
  robots.get_or_insert_with(Vec::new).extend(listed);
  Ok(StatusCode::OK)
}

/// What the app asked (`listCalls`, `pollCalls`, `detailCalls`: the lists, the polls and the reads of the details of the
/// session, which the caches of the service may answer), the robots the lists and polls answered by id (`robots`), what reached
/// the fake Patronus (`requests`), and the actions it took, in order: the bodies of the start requests (`starts`), the
/// robots restarted (`restarts`), canceled (`cancels`) and whose status was read (`statusReads`)
pub async fn get_patronus_fixture(Path(id): Path<String>, State(state): State<Arc<AppState>>) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
  let repo = state.repositories.get(&id).ok_or_else(unknown_repository)?;
  let host = repo.remote(&state.git_executor);
  let fake = host.patronus();
  let ordering = Ordering::SeqCst;
  Ok(Json(serde_json::json!({
    "listCalls": repo.patronus_list_calls.load(ordering),
    "pollCalls": repo.patronus_poll_calls.load(ordering),
    "robots": repo.patronus_answered.lock().expect("patronus answered lock").clone(),
    "detailCalls": repo.patronus_detail_calls.load(ordering),
    "requests": {
      "list": fake.list_calls.load(ordering),
      "updates": fake.update_calls.load(ordering),
      "details": fake.detail_calls.load(ordering),
      "problems": fake.problem_calls.lock().expect("patronus problem calls lock").clone(),
      "progress": fake.progress_calls.lock().expect("patronus progress calls lock").clone(),
      "startOptions": fake.start_supported_calls.load(ordering),
      "listQueries": fake.list_queries.lock().expect("patronus list queries lock").clone(),
      "checks": fake.checks_calls.lock().expect("patronus checks calls lock").clone(),
    },
    "starts": fake.starts.lock().expect("patronus starts lock").clone(),
    "restarts": fake.restarts.lock().expect("patronus restarts lock").clone(),
    "cancels": fake.canceled.lock().expect("patronus cancels lock").clone(),
    "statusReads": fake.status_calls.lock().expect("patronus status calls lock").clone(),
  })))
}

/// What the GitHub of a test repository holds (`POST /repositories/{id}/pull-requests`): the listing of the session's
/// pull requests (`PullRequestsResult`), and what only the writes and the other reads see
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitHubFixture {
  /// The availability says what GitHub answers: `available` names the repository, `notGitHub` names none (no
  /// `branchdeck.githubRepository`), `signedOut` has no token file, the others answer every request with their failure
  #[serde(flatten)]
  pub result: PullRequestsResult,
  /// `owner/name` of the repository of an availability that doesn't name it
  #[serde(default)]
  pub repository: Option<String>,
  /// Who can be assigned and asked to review
  #[serde(default)]
  pub users: Vec<GitHubUser>,
  /// The rules of every branch dismiss the approvals of a pull request on a push
  #[serde(default)]
  pub dismiss_stale_reviews_on_push: bool,
  /// The rules of every branch require status checks, which a push into the target lands without
  #[serde(default)]
  pub required_status_checks: bool,
  /// What the token may do in the repository (`READ`, `WRITE`, `MAINTAIN`, `ADMIN`); unset is `WRITE`
  #[serde(default)]
  pub viewer_permission: Option<String>,
  /// The number of the next pull request or stack created; one more than the highest of the fixture without it
  #[serde(default)]
  pub next_number: Option<u32>,
  /// Branches GitHub doesn't have yet although the test repository does: a mirror has not copied them
  #[serde(default)]
  pub missing_branches: std::collections::BTreeSet<String>,
  /// The reviews after landing of the user GitHub holds beside the pull requests of the branches (their heads under
  /// `{prefix}/review/`, their bases the fork points), each with its body, whose records the listing reads
  #[serde(default)]
  pub shown: Vec<ShownFixture>,
}

/// A review after landing a GitHub fixture holds (`GitHubFixture::shown`): its pull request, its body, and when it was
/// opened (Unix seconds; 0 by default: what landed its branch any time opens it)
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShownFixture {
  pub pull_request: PullRequest,
  pub body: String,
  #[serde(default)]
  pub created_at: u32,
}

/// The GitHub repository a fixture names, and how GitHub answers: signed in, and the failure of every request
pub struct GitHubAnswers {
  pub repository: Option<GitHubRepository>,
  pub signed_in: bool,
  pub refusal: Option<FakeAnswer>,
}

/// How the fake answers `fixture`'s availability. The token is the one of the app's sign-in, so a failure of a token
/// names that source (`branchDeck`)
pub fn github_answers(fixture: &GitHubFixture) -> anyhow::Result<GitHubAnswers> {
  let repository = match &fixture.result.availability {
    PullRequestAvailability::Available { owner, name } => Some(GitHubRepository {
      owner: owner.clone(),
      name: name.clone(),
    }),
    PullRequestAvailability::NotGitHub => None,
    _ => Some(parse_known_github_repository(fixture.repository.as_deref()).ok_or_else(|| anyhow::anyhow!("the fixture names no repository (`repository`)"))?),
  };
  let only_sign_in = |source: TokenSource| {
    anyhow::ensure!(
      source == TokenSource::BranchDeck,
      "the token of the test server is the one of the app's sign-in (`branchDeck`), not {source:?}"
    );
    Ok(())
  };
  let message = |message: &str| serde_json::json!({"message": message});
  let refusal = match &fixture.result.availability {
    PullRequestAvailability::Available { .. } | PullRequestAvailability::NotGitHub | PullRequestAvailability::SignedOut => None,
    PullRequestAvailability::NotAuthenticated { source } => {
      only_sign_in(*source)?;
      Some(FakeAnswer::status(401, message("Bad credentials")))
    }
    PullRequestAvailability::NoAccess { source, message: text } => {
      only_sign_in(*source)?;
      Some(FakeAnswer::status(404, message(text)))
    }
    PullRequestAvailability::RateLimited { retry_at } => Some(
      FakeAnswer::status(403, message("API rate limit exceeded"))
        .header("x-ratelimit-remaining", "0")
        .header("x-ratelimit-reset", &retry_at.to_string()),
    ),
    PullRequestAvailability::SsoRequired { url } => Some(
      FakeAnswer::status(403, message("Resource protected by organization SAML enforcement"))
        .header("x-github-sso", &url.as_ref().map_or_else(|| "required".to_string(), |url| format!("required; url={url}"))),
    ),
    PullRequestAvailability::Error { message: text } => Some(FakeAnswer::status(400, message(text))),
  };
  Ok(GitHubAnswers {
    repository,
    signed_in: fixture.result.availability != PullRequestAvailability::SignedOut,
    refusal,
  })
}

/// The pull requests of `result` as the fake holds them, after a check that the real parser reads the search of them
/// back into `result` (`parse_pull_request_maps`): a fixture GitHub could not answer fails, e.g. one of another author
/// or a requested reviewer listed before one who reviewed, or a merge commit of no merged pull request of the fixture
pub fn fixture_pulls(result: &PullRequestsResult, owner: &str, branch_prefix: &str) -> anyhow::Result<Vec<FakePull>> {
  let pull_requests: Vec<PullRequest> = result.pull_requests.values().chain(result.stack_pull_requests.values()).cloned().collect();
  let merges = fixture_merges(result);
  let data = serde_json::to_vec(&search_data(owner, GITHUB_VIEWER, pull_requests.clone(), &merges))?;
  let listed = parse_pull_request_maps(&data, branch_prefix, owner)?;
  anyhow::ensure!(
    listed.branches == result.pull_requests && listed.stacks == result.stack_pull_requests,
    "GitHub can't answer these pull requests: the real parser reads {:?} and the stacks {:?}",
    listed.branches,
    listed.stacks
  );
  // the merge commits, of the merged pull requests of the fixture only; their heads are those of the pull requests
  let merge_of = |merged: &MergedPullRequest| (merged.number, merged.merge_commit.clone(), merged.merge_author_email.clone(), merged.merged_at);
  let mut read: Vec<_> = listed.merged.iter().map(merge_of).collect();
  let mut wanted: Vec<_> = result.merged_pull_requests.iter().map(merge_of).collect();
  read.sort();
  wanted.sort();
  anyhow::ensure!(
    read == wanted,
    "GitHub can't answer these merge commits: the real parser reads {read:?}; each is of a merged pull request of the fixture"
  );
  Ok(
    pull_requests
      .into_iter()
      .map(|pull_request| FakePull {
        created_at: 0,
        pull_request,
        body: String::new(),
        comments: Vec::new(),
        reviews: Vec::new(),
        assignees: Vec::new(),
      })
      .collect(),
  )
}

/// The merge commits of the merged pull requests of `result`, by number, as the fake answers them
fn fixture_merges(result: &PullRequestsResult) -> std::collections::BTreeMap<u32, MergedPullRequest> {
  result.merged_pull_requests.iter().map(|merged| (merged.number, merged.clone())).collect()
}

/// `branchdeck.githubRepository` of the test repository, the GitHub repository the app resolves (its `origin` is a
/// local path): `owner/name`, or unset for none
pub fn write_github_repository(git: &GitCommandExecutor, repository_path: &str, repository: Option<&GitHubRepository>) -> anyhow::Result<()> {
  if let Some(repository) = repository {
    git.execute_command(&["config", "--local", GITHUB_REPOSITORY_CONFIG, &repository.full_name()], repository_path)?;
  } else {
    // 5: it was not set
    let (output, code) = git.execute_command_with_status(&["config", "--local", "--unset-all", GITHUB_REPOSITORY_CONFIG], repository_path)?;
    anyhow::ensure!(code == 0 || code == 5, "Cannot unset {GITHUB_REPOSITORY_CONFIG}: {output}");
  }
  Ok(())
}

/// Sets what the GitHub of the repository holds and answers from now on (`GitHubFixture`), read by the real service; a
/// fixture the real parser would not read back as it is fails (`fixture_pulls`). The stacks of GitHub are those the
/// `stack` of the pull requests names (`stacks_of`): every layer listed, positions 1 to the size
pub async fn set_pull_requests(Path(id): Path<String>, State(state): State<Arc<AppState>>, Json(fixture): Json<GitHubFixture>) -> FixtureResult {
  let (host, path) = host_of(&state, &id)?;
  let answers = github_answers(&fixture).map_err(|e| (StatusCode::UNPROCESSABLE_ENTITY, format!("{e:#}")))?;
  let (git, repository, result) = (state.git_executor.clone(), answers.repository.clone(), fixture.result.clone());
  let mut pulls = tokio::task::spawn_blocking(in_current_span(move || -> anyhow::Result<Vec<FakePull>> {
    write_github_repository(&git, &path, repository.as_ref())?;
    let prefix = crate::state::read_local_branch_prefix(&git, &path)?.prefix;
    match &repository {
      Some(repository) => fixture_pulls(&result, &repository.owner, &prefix),
      None if result.pull_requests.is_empty() && result.stack_pull_requests.is_empty() => Ok(Vec::new()),
      None => anyhow::bail!("pull requests of a repository that is not on GitHub"),
    }
  }))
  .await
  .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
  .map_err(|e| (StatusCode::UNPROCESSABLE_ENTITY, format!("{e:#}")))?;
  pulls.extend(fixture.shown.into_iter().map(|shown| FakePull {
    created_at: shown.created_at,
    pull_request: shown.pull_request,
    body: shown.body,
    comments: Vec::new(),
    reviews: Vec::new(),
    assignees: Vec::new(),
  }));
  let stacks = stacks_of(&pulls).map_err(|e| (StatusCode::UNPROCESSABLE_ENTITY, e))?;
  let next_number = fixture.next_number.unwrap_or_else(|| {
    let numbers = pulls.iter().map(|pull| pull.pull_request.number).chain(stacks.iter().map(|stack| stack.number));
    numbers.max().unwrap_or(0) + 1
  });
  let (owner, name) = answers.repository.map_or_default(|repository| (repository.owner, repository.name));
  let github = RepositoryState {
    owner,
    name,
    token: GITHUB_TOKEN.to_string(),
    viewer: GITHUB_VIEWER.to_string(),
    refusal: answers.refusal,
    pulls,
    next_number,
    stacks,
    async_merges: Vec::new(),
    users: fixture.users,
    missing_branches: fixture.missing_branches,
    dismiss_stale_reviews_on_push: fixture.dismiss_stale_reviews_on_push,
    required_status_checks: fixture.required_status_checks,
    viewer_permission: fixture.viewer_permission.clone(),
    clock: PAGE_CLOCK_START,
    // the host keeps the replies and the pull request nodes of the fixtures before
    patronus_replies: std::collections::BTreeMap::new(),
    pull_request_nodes: std::collections::BTreeMap::new(),
    merge_methods: fixture.result.merge_methods,
    merges: fixture_merges(&fixture.result),
  };
  host.set_github(github, answers.signed_in);
  Ok(StatusCode::OK)
}

/// A review someone else submitted on GitHub (`POST /repositories/{id}/github-review`): `login` reviewed the pull
/// request `number` the fake holds (one the app created too) in `state` (`approved`, `changesRequested`, `commented`),
/// and is asked no more
#[derive(Deserialize)]
pub struct GitHubReviewFixture {
  pub number: u32,
  pub login: String,
  pub state: domain_types::pull_request::ReviewerState,
}

/// Submits the review of `GitHubReviewFixture` on the fake GitHub, as its author would on the page of the pull request;
/// 404 for a pull request the fake doesn't hold
pub async fn submit_github_review(Path(id): Path<String>, State(state): State<Arc<AppState>>, Json(fixture): Json<GitHubReviewFixture>) -> FixtureResult {
  let (host, _) = host_of(&state, &id)?;
  let mut found = false;
  host.github_repository().update(|github| {
    let Some(pull) = github.pulls.iter_mut().find(|pull| pull.pull_request.number == fixture.number) else {
      return;
    };
    found = true;
    let reviewers = &mut pull.pull_request.reviewers;
    match reviewers.iter_mut().find(|reviewer| reviewer.login.eq_ignore_ascii_case(&fixture.login)) {
      Some(reviewer) => {
        reviewer.state = fixture.state;
        reviewer.requested = false;
      }
      None => reviewers.push(domain_types::pull_request::Reviewer {
        login: fixture.login.clone(),
        state: fixture.state,
        requested: false,
      }),
    }
  });
  if found {
    Ok(StatusCode::OK)
  } else {
    Err((StatusCode::NOT_FOUND, format!("GitHub holds no pull request #{}", fixture.number)))
  }
}

/// What the app asked of GitHub (`calls`: the session's lists of the pull requests) and every request that reached the fake GitHub, in
/// order: method, path and JSON body (null for none)
pub async fn get_github_log(Path(id): Path<String>, State(state): State<Arc<AppState>>) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
  let repo = state.repositories.get(&id).ok_or_else(unknown_repository)?;
  let requests: Vec<serde_json::Value> = repo
    .remote(&state.git_executor)
    .github()
    .requests()
    .iter()
    .map(|request| serde_json::json!({"method": request.method, "path": request.path, "body": request.json()}))
    .collect();
  Ok(Json(serde_json::json!({"calls": repo.pull_request_calls.load(Ordering::SeqCst), "requests": requests})))
}

/// The app's GitHub sign-in from now on; a field left out changes nothing
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GitHubSignInFixture {
  /// The OAuth app of the build: the test server's build has none, as one without `BRANCH_DECK_GITHUB_CLIENT_ID`
  #[serde(default)]
  pub client_id: Option<String>,
  /// The user entered the codes issued so far on GitHub: the wait of a sign-in gets the token of the host's user
  #[serde(default)]
  pub authorize: bool,
  /// The token file holds the sign-in of the host's user (signed in elsewhere, by `bd` or another window), or none
  #[serde(default)]
  pub signed_in: Option<bool>,
  /// `gh` is signed in with this token (letters, digits, `_` and `-`)
  #[serde(default)]
  pub gh_token: Option<String>,
}

/// Sets the app's GitHub sign-in (`GitHubSignInFixture`), which the real session and token chain read
pub async fn set_github_sign_in(Path(id): Path<String>, State(state): State<Arc<AppState>>, Json(fixture): Json<GitHubSignInFixture>) -> FixtureResult {
  let (host, _) = host_of(&state, &id)?;
  if let Some(token) = &fixture.gh_token {
    if token.is_empty() || !token.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
      return Err((StatusCode::UNPROCESSABLE_ENTITY, format!("the gh token {token:?} is not letters, digits, `_` and `-`")));
    }
    host.set_gh_token(token);
  }
  if let Some(client_id) = fixture.client_id {
    host.set_github_client_id(client_id);
  }
  if let Some(signed_in) = fixture.signed_in {
    host.set_github_signed_in(signed_in);
  }
  if fixture.authorize {
    host.github().authorize_device_codes(GITHUB_TOKEN);
  }
  Ok(StatusCode::OK)
}

/// The sign-in as the session holds it (`pending`: a sign-in waits for its code) and what reached the device flow of
/// the fake GitHub: the codes asked for and the polls for the token
pub async fn get_github_sign_in(Path(id): Path<String>, State(state): State<Arc<AppState>>) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
  let (host, _) = host_of(&state, &id)?;
  let count = |path: &str| host.github().requests_to("POST", path).len();
  Ok(Json(serde_json::json!({
    "pending": host.sign_ins().github_pending(),
    "codes": count("/login/device/code"),
    "polls": count("/login/oauth/access_token"),
  })))
}

/// The operation an agent's `bd` runs in a test repository (`set_foreign_operation`): its record in the operations
/// registry of the repository and the process it names, which runs until the fixture ends
pub struct ForeignOperation {
  registry: ProcessRegistry,
  id: OperationId,
  process: std::process::Child,
}

impl ForeignOperation {
  /// The record leaves the registry and its process ends: the agent's `bd` is done
  pub fn end(mut self) {
    if let Err(error) = self.registry.remove(&self.id) {
      tracing::warn!("Cannot remove the record of the foreign operation: {}", error.message);
    }
    let _ = self.process.kill();
    let _ = self.process.wait();
  }
}

/// The path of the test repository `id`
pub(crate) fn path_of(state: &AppState, id: &str) -> Result<String, (StatusCode, String)> {
  state.repositories.get(id).map(|repo| repo.path.clone()).ok_or_else(unknown_repository)
}

/// The sessions of every worktree of the test repository `id` (`worktrees_of`) that watch its operations registry look
/// at the registry, the stamp and the journal at once (`Registry::look`), as at an event of their watch: a fixture
/// that wrote one of them waits for neither the event, which runs behind the writes on a loaded machine, nor the next
/// look
async fn look_at_once(state: &AppState, id: &str, path: &str) {
  for worktree in &worktrees_of(state, id, path) {
    if let Ok(key) = session_of(state, worktree).await {
      state.registry.look(&key).await;
    }
  }
}

/// The worktrees of the test repository `id` whose path is `path`: the repository, then the slots of its lease pool a
/// test leased (`disk_fixtures::lease_slot`), the one a window shows last
fn worktrees_of(state: &AppState, id: &str, path: &str) -> Vec<String> {
  let slots = state
    .path_to_id
    .iter()
    .filter(|entry| entry.value() == id && entry.key() != path)
    .map(|entry| entry.key().clone());
  std::iter::once(path.to_owned()).chain(slots).collect()
}

/// The app of the test repository at `path`, what its commands run with (`AppState::context_of`)
pub(crate) fn context_of(state: &AppState, path: &str) -> Result<Arc<app_api::context::AppContext>, (StatusCode, String)> {
  state
    .repository(path)
    .map(|repository| Arc::clone(&repository.context))
    .map_err(|_unknown| unknown_repository())
}

/// The key of the session of the repository at `path`, as the commands of its app key it (`AppContext::session_key`)
pub(crate) async fn session_of(state: &AppState, path: &str) -> Result<SessionKey, (StatusCode, String)> {
  context_of(state, path)?
    .session_key(path)
    .await
    .map_err(|_refused| (StatusCode::UNPROCESSABLE_ENTITY, "the repository has no branch prefix".to_string()))
}

/// `POST /repositories/{id}/foreign-operation`: the operation `intent` that `bd` of another process runs in the
/// repository, holding what it lands and pushes (`resources`, by default the branch of a start or a push: what it lands
/// and its ref); `unknown`: a start of it whose answer was lost, sent now on the clock of the sessions of the repository
/// (`registry_now`) through the API, whose robot Patronus may run (`https://patronus.test/` its place), or as the
/// `/patronus` comment `comment` on a pull request; `null` ends the one before
#[derive(Deserialize)]
pub struct ForeignOperationRequest {
  intent: Option<Intent>,
  resources: Option<Vec<Resource>>,
  #[serde(default)]
  unknown: bool,
  #[serde(default)]
  comment: Option<CommentStart>,
}

/// A start as a `/patronus` comment on the pull request `number`, which is at `url`
#[derive(Deserialize)]
pub struct CommentStart {
  number: u32,
  url: String,
}

/// What a start or a push of a branch holds under `prefix`: what it lands and the ref of the branch
fn held_by(intent: &Intent, prefix: &str) -> Vec<Resource> {
  let branch = match intent {
    Intent::Land(land) => Some((land.subject.name().to_string(), true)),
    Intent::Push(push) => Some((push.subject.name().to_string(), false)),
    _ => None,
  };
  branch.map_or_default(|(name, lands)| {
    let reference = to_final_branch_name(prefix, &name).ok().map(|name| Resource::Ref { name });
    lands.then(|| Resource::Lands { branch: name.clone() }).into_iter().chain(reference).collect()
  })
}

/// A process of this host that runs until it is killed, which the record of a foreign operation names
fn agent_process() -> std::io::Result<std::process::Child> {
  let mut command = if cfg!(windows) {
    let mut ping = sync_utils::child_process::windowless_command("ping");
    ping.args(["-n", "3600", "127.0.0.1"]);
    ping
  } else {
    let mut sleep = sync_utils::child_process::windowless_command("sleep");
    sleep.arg("3600");
    sleep
  };
  command.stdout(std::process::Stdio::null()).spawn()
}

/// Records `intent` in the operations registry of the repository as `bd` of another process runs it (a child of the
/// server, alive until the fixture ends, so the record is of a process that runs): the app's sessions show it from a
/// look of the watch of the registry, which the fixture asks at once (`look_at_once`), as at the end of the operation
/// before, and refuse what needs what it holds as `busy`. Answers the id of the operation and its pid
pub async fn set_foreign_operation(
  Path(id): Path<String>,
  State(state): State<Arc<AppState>>,
  Json(request): Json<ForeignOperationRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
  let (path, foreign) = {
    let repo = state.repositories.get(&id).ok_or_else(unknown_repository)?;
    (repo.path.clone(), Arc::clone(&repo.foreign_operation))
  };
  let ended = foreign.lock().unwrap_or_else(std::sync::PoisonError::into_inner).take();
  if let Some(ended) = ended {
    ended.end();
    look_at_once(&state, &id, &path).await;
  }
  let Some(intent) = request.intent else {
    return Ok(Json(serde_json::Value::Null));
  };
  let key = session_of(&state, &path).await?;
  let failed = |error: String| (StatusCode::INTERNAL_SERVER_ERROR, error);
  let process = agent_process().map_err(|error| failed(format!("Cannot start the process of the agent: {error}")))?;
  let pid = process.id();
  let now = unix_now();
  let (route, pr, url) = match request.comment {
    Some(comment) => (StartRoute::Comment { number: comment.number }, Some(comment.number), comment.url),
    None => (StartRoute::Api { profile: None }, None, "https://patronus.test/".to_string()),
  };
  let external = request.unknown.then(|| External {
    pending_start: Some(PendingStart {
      source_ref: intent
        .subject()
        .and_then(|subject| to_final_branch_name(&key.prefix, &subject).ok())
        .map_or_default(|name| format!("refs/heads/{name}")),
      tip: String::new(),
      route,
      pr,
      comment_id: None,
      sent_at: crate::registry_now(&state.session_clocks, &path),
      url: Some(url),
    }),
  });
  let record = Record {
    id: OperationId(sync_utils::operation_id::OperationId::new().to_string()),
    tool: HolderTool::Bd,
    pid,
    process_started_at: process_started(pid),
    host: host_name().to_string(),
    started_at: now,
    heartbeat_at: now,
    resources: request.resources.unwrap_or_else(|| held_by(&intent, &key.prefix)),
    session: key,
    intent,
    step: if request.unknown { OperationStep::Starting } else { OperationStep::Checking },
    status: if request.unknown { RecordStatus::Unknown } else { RecordStatus::Running },
    external,
  };
  let registry = ProcessRegistry::of(&std::path::Path::new(&path).join(".git")).unflushed();
  let operation = ForeignOperation {
    id: record.id.clone(),
    registry: registry.clone(),
    process,
  };
  let op = record.id.0.clone();
  let inserted = registry.insert_of_another_process(record);
  if let Err(error) = inserted {
    operation.end();
    return Err(failed(error.message));
  }
  *foreign.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(operation);
  look_at_once(&state, &id, &path).await;
  Ok(Json(serde_json::json!({ "op": op, "pid": pid })))
}

/// What a test asks of the stamp fixture: `answer`, what the session of the repository did of a stamp
#[derive(Deserialize, Default)]
pub struct StampRequest {
  #[serde(default)]
  answer: bool,
}

/// `POST /repositories/{id}/stamp`: `bd` did a mutation in the repository behind the app's back, as after an agent's
/// `brd group` (`touch_stamp`): the sessions a window shows sync once the inputs changed, of a repository synced before.
/// The sessions that watch the repository look at once (`Registry::look`), as at an event of their watch, which runs
/// behind the writes on a loaded machine: a test waits for neither the event nor the next look. With `answer`, the
/// session the window shows (of the slot of the lease pool the test leased, else of the repository) is asked for that
/// sync of a stamp instead, as the watch asks it, and the fixture answers its outcome (`skipped` for a session that
/// does not sync of itself): what the watch's own request did, which nothing waits for, a test cannot read
pub async fn touch_repository_stamp(
  Path(id): Path<String>,
  State(state): State<Arc<AppState>>,
  Json(request): Json<StampRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
  let path = path_of(&state, &id)?;
  touch_stamp(&std::path::Path::new(&path).join(".git"));
  if !request.answer {
    look_at_once(&state, &id, &path).await;
    return Ok(Json(serde_json::json!({})));
  }
  let worktrees = worktrees_of(&state, &id, &path);
  let shown = worktrees.last().unwrap_or(&path);
  let key = session_of(&state, shown).await?;
  let answer = state.sessions.sync(&key, SyncReason::Stamp).wait().await;
  Ok(Json(match answer {
    Ok(answer) => serde_json::json!({ "outcome": answer.outcome }),
    Err(error) => serde_json::json!({ "error": error.code }),
  }))
}

/// `POST /repositories/{id}/agent-operation`: an agent's `bd` ran `intent` in a slot of the lease pool of the repository
/// (a directory that `leases.json` of the repository lists) and it ended with each of `effects` done
#[derive(Deserialize)]
pub struct AgentOperationRequest {
  intent: Intent,
  effects: Vec<PlannedEffect>,
}

/// Journals the operation of an agent as `bd` does at its end: admitted into the operations registry of the repository
/// in the session of the slot, then finished, so the journal tells it the operation of an agent (`leaseSlot`) by the state
/// of the pool, as it does for a real one. The page reads it at its next read of Activity. Answers the id of the
/// operation and the worktree of the slot
pub async fn journal_agent_operation(
  Path(id): Path<String>,
  State(state): State<Arc<AppState>>,
  Json(request): Json<AgentOperationRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
  let path = path_of(&state, &id)?;
  let key = session_of(&state, &path).await?;
  let failed = |error: String| (StatusCode::INTERNAL_SERVER_ERROR, error);
  let common_dir = std::path::Path::new(&path).join(".git");
  // inside the repository, so it goes with it
  let worktree = common_dir.join("e2e-agent-slot");
  std::fs::create_dir_all(&worktree).map_err(|error| failed(format!("Cannot make the slot of the agent: {error}")))?;
  let slot = canonical_path(&worktree);
  Pool::new(&common_dir)
    .update(std::time::Duration::from_secs(2), |store| {
      if !store.slots.iter().any(|known| known.path == slot) {
        store.slots.push(Slot {
          name: "e2e-agent-slot".to_string(),
          path: slot.clone(),
          dirty: false,
          dirty_check: None,
          clean_proof: None,
          returned: None,
          returned_at: None,
          lease: None,
          series: None,
          reclaimed: None,
        });
      }
      Ok(())
    })
    .map_err(|error| failed(format!("Cannot list the slot of the agent: {error:#}")))?;
  let session = SessionKey {
    worktree: slot.clone(),
    prefix: key.prefix,
  };
  let op = OperationId(sync_utils::operation_id::OperationId::new().to_string());
  let admitted = OperationRequest {
    intent: request.intent,
    resources: Vec::new(),
    step: OperationStep::Checking,
    moves: Vec::new(),
  };
  let entry = ProcessRegistry::of(&common_dir)
    .unflushed()
    .admit(&op, HolderTool::Bd, &session, &admitted)
    .map_err(|error| failed(error.message))?;
  let outcome = Outcome {
    op: op.clone(),
    effects: request.effects.into_iter().map(|effect| EffectRecord::new(effect, EffectStatus::Done)).collect(),
    news_key: None,
    version_after: None,
    result: OperationResult::None,
    undo: None,
    stats: OperationStats::default(),
  };
  let stats = entry.stats();
  entry.finish(Ok(&outcome), stats);
  Ok(Json(serde_json::json!({ "op": op.0, "worktree": slot })))
}

/// `POST /repositories/{id}/journal-gone`: the disk of the journal of the repository is gone, as a removed one is: the
/// settings remember the journal of each project of the repository at a path under a directory that does not exist
/// (as `subscribe_view` remembers the real one, until the next subscription of a window). Answers that path
pub async fn lose_journal(Path(id): Path<String>, State(state): State<Arc<AppState>>) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
  let path = path_of(&state, &id)?;
  let key = session_of(&state, &path).await?;
  // the journal as `subscribe_view` remembers it
  let journal = state.registry.journal_of(&key).await.map(|journal| journal.to_string_lossy().into_owned());
  let gone = journal_path(&std::path::Path::new(&path).join("removed-disk").join(".git")).to_string_lossy().into_owned();
  let repo = state.repositories.get(&id).ok_or_else(unknown_repository)?;
  let mut projects: Vec<String> = activity_projects(&repo.store)
    .into_iter()
    .filter(|(_, remembered)| remembered.is_some() && *remembered == journal)
    .map(|(project, _)| project)
    .collect();
  if projects.is_empty() {
    projects.push(path);
  }
  for project in projects {
    remember_journal(&repo.store, &project, &gone).map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))?;
  }
  Ok(Json(serde_json::json!({ "journal": gone })))
}
