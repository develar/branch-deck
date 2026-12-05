//! The remote services of one test repository: a fake on a loopback port of its own behind the real service the app
//! uses, so a command of the app runs its client and service against what the test set (`remote_fixtures.rs`).
//! Started on the first need of the repository, stopped when it is deleted; nothing of the developer is reached (a
//! fixed Space token, no `teamcity` CLI; the GitHub token is only the token file of the host's own app data directory,
//! `<test root>/<id>.app-data` beside the repository (`AppState::app_data_of`), and a fake `gh` a fixture writes
//! there: no `GH_TOKEN`, no `gh` of the developer, no git credentials, no keychain).
//! The sign-ins of the app run the real ones (`remote_facts::sign_in`, `TestSignIns`): GitHub against the device flow
//! of the fake, YouTrack against the Hub of the fake YouTrack, whose page a test fetches as the browser would; a sign-in
//! or a sign-out has the sessions of the repository read their facts as the app's does in all of them.

use crate::cli_tools_fixtures::CliToolsHost;
use crate::remote_fixtures::{PatronusProfilesFixture, fixture_start_options};
use crate::remote_git_fixtures::FakeRemote;
use crate::review_fixtures::{ReviewAnswers, review_check_answer};
use app_api::app::sign_in::account_changed;
use app_api::transport::AppEvents;
use codeowners::client::CodeOwnersClient;
use codeowners::fake_codeowners::FakeCodeOwners;
use domain_types::error::ApiError;
use domain_types::sign_in::{Account, SignInProvider};
use git_executor::git_command_executor::GitCommandExecutor;
use git_ops::revs::resolve_commit;
use github::client::GitHubClient;
use github::fake_github::FakeGitHub;
use github::fake_repository::{FakeGitHubRepository, FakePull, RepositoryState};
use github::service::GitHubService;
use github::sign_in_session::GitHubSignInSession;
use github::token::{GhSource, TokenChain, TokenSources};
use github::token_store::{StoredToken, remove_token, token_file, write_token};
use patronus::client::{PATRONUS_URL, PatronusClient};
use patronus::fake_patronus::{FakePatronus, router};
use patronus::service::PatronusService;
use patronus::token::{Token, TokenLookup, TokenStamp};
use remote_facts::sign_in::{SignInHost, SignIns};
use repository_model::session::Sessions;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, RwLock, Weak};
use sync_core::patronus::{PatronusRepository, SPACE_GIT_HOST, parse_patronus_repository};
use test_utils::fake_server::{FakeGate, FakeServer};
use youtrack::client::YouTrackClient;
use youtrack::fake_youtrack::FakeYouTrack;
use youtrack::service::YouTrackService;
use youtrack::token_store::StoredToken as YouTrackToken;

/// The Space project and repository of a test repository on Space (its origin is a local path, so the host holds it)
pub const SPACE_PROJECT: &str = "e2e";
pub const SPACE_REPOSITORY: &str = "repository";

/// 2024-01-02 10:00Z in Unix seconds: the clock of every page starts there (`tests/e2e/fixtures/base-test.ts`), so a
/// robot a test starts starts then for the page, after the robots of its fixtures
pub const PAGE_CLOCK_START: u32 = 1_704_189_600;

/// The route of the fake Patronus that gives `answer`: held and failed there
const fn patronus_route(answer: HeldAnswer) -> Option<(&'static str, &'static str)> {
  match answer {
    HeldAnswer::Robots => Some(("GET", "/app/rest/v1/robots")),
    HeldAnswer::Start => Some(("POST", "/app/rest/v1/robots")),
    HeldAnswer::Restart => Some(("POST", "/app/rest/v1/robots/*/restart")),
    HeldAnswer::Cancel => Some(("PUT", "/app/rest/v1/robots/*/cancel")),
    HeldAnswer::Readiness => Some(("POST", "/app/rest/v1/pre-merge-approval-required-check")),
    // of every robot
    HeldAnswer::RobotProblems => Some(("GET", "/app/rest/v1/robots/*/problems")),
    HeldAnswer::RobotChecks => Some(("GET", "/app/rest/v1/robots/*/teamcity-checks")),
    HeldAnswer::PullRequests
    | HeldAnswer::ReviewRequests
    | HeldAnswer::LandingNeeds
    | HeldAnswer::BranchRules
    | HeldAnswer::Profiles
    | HeldAnswer::RepositoryView
    | HeldAnswer::AuthStatus
    | HeldAnswer::CliTools
    | HeldAnswer::Push
    | HeldAnswer::CreatePullRequest
    | HeldAnswer::RequestReviewers
    | HeldAnswer::SubmitReview
    | HeldAnswer::Sync
    | HeldAnswer::StackBranches
    | HeldAnswer::YouTrackConfig
    | HeldAnswer::HostDisks
    | HeldAnswer::StepTests
    | HeldAnswer::Modules
    | HeldAnswer::ReadAhead => None,
  }
}

/// The token of the app's sign-in the GitHub of a test repository accepts, and its user: the author of the pull
/// requests of the fixtures (`VIEWER_LOGIN` of pull-request-helpers.ts)
pub const GITHUB_TOKEN: &str = "e2e-github-token";
pub const GITHUB_VIEWER: &str = "user-name";

pub struct RemoteHost {
  patronus: Arc<FakePatronus>,
  patronus_server: FakeServer,
  /// Replaced on each Patronus fixture: no answer cached, no backoff and no rejected token of the answers before holds
  patronus_service: RwLock<Arc<PatronusService>>,
  patronus_host: std::sync::atomic::AtomicBool,
  github: Arc<FakeGitHub>,
  github_server: FakeServer,
  /// Replaced on each GitHub fixture: no token the chain accepted, denied or rejected before holds; shared with the
  /// sign-ins
  github_service: Arc<RwLock<Arc<GitHubService>>>,
  /// The app data directory of the host (`AppState::app_data_of`): the token files of the sign-ins, and the fake `gh`
  app_data: PathBuf,
  /// The sign-ins of the app, on the token files of `app_data`
  sign_ins: SignIns,
  /// The OAuth app of the build: None, as a build without `BRANCH_DECK_GITHUB_CLIENT_ID`, until a fixture names one
  github_client_id: Arc<RwLock<Option<String>>>,
  /// The `gh` the token chain asks: none until a fixture gives it a token
  gh: RwLock<GhSource>,
  /// What the pre-check answers by branch, in wire form (`review_fixtures::ReviewAnswersFixture`)
  review_answers: Arc<RwLock<ReviewAnswers>>,
  /// The pull requests of the review requests: GitHub keeps them beside the ones of a GitHub fixture
  review_pulls: Mutex<Vec<FakePull>>,
  /// The `CodeOwners` service the default reviewers of a review after landing come from (`set_codeowners`), asked with
  /// its token (`FAKE_TOKEN`)
  codeowners: Arc<FakeCodeOwners>,
  codeowners_server: FakeServer,
  /// The YouTrack of the issue links a test names, with its built-in Hub
  youtrack: Arc<FakeYouTrack>,
  youtrack_server: FakeServer,
  /// The app's YouTrack service on the token file of `app_data`; a fixture of the sign-in makes it read the file again
  youtrack_service: Arc<YouTrackService>,
  /// The remote of the repository (`.git/upstream.git`) as its pre-receive hook asks it: held and refused pushes
  git_remote: FakeRemote,
  /// A test wrote someone else's commit onto the remote (`POST …/remote/commit`): only then the session fetches the
  /// branches whose pull request moved past what it knows (`TestFactSources::fetch_moved_remotes`)
  remote_moved_behind: std::sync::atomic::AtomicBool,
  git: GitCommandExecutor,
  /// The answers a test holds at the fakes (`hold_answers`), each until it releases it or the repository is deleted
  held: Mutex<HashMap<HeldAnswer, Arc<FakeGate>>>,
  /// The answers the bridge fails from now on (`set_failing`), until a release: a read that failed
  failing: Mutex<std::collections::HashSet<HeldAnswer>>,
}

/// An answer of a fake a test holds back (`POST /repositories/{id}/remote-gates`): the request reaches the fake and
/// waits there, so the page shows what it shows before the answer
#[derive(Clone, Copy, PartialEq, Eq, Hash, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum HeldAnswer {
  /// GitHub's search of the user's pull requests (the session's list, `author:@me` of `remote_facts::pull_requests`)
  PullRequests,
  /// The review requests (`review_requests_of`, which the session reads from the fixture: held there)
  ReviewRequests,
  /// The list of the robots (the session's list, `GET /app/rest/v1/robots`)
  Robots,
  /// The start of a robot through the API (`POST /app/rest/v1/robots`): the start of a Safe Push waits at its last
  /// effect, its slot "Starting…"
  Start,
  /// The restart of a robot (`POST /app/rest/v1/robots/{id}/restart`, of every robot): the restart waits at its last
  /// effect, running in the session
  Restart,
  /// The cancel of a robot (`PUT /app/rest/v1/robots/{id}/cancel`, of every robot)
  Cancel,
  /// The pre-check of the code-owner review (the readiness reads of the sessions, `TestFactSources::readiness`)
  Readiness,
  /// The computation of the landing needs of a session (`TestSessionEnvironment::landing_needs`): held there
  LandingNeeds,
  /// Why a robot failed (`GET /app/rest/v1/robots/{id}/problems`, of every robot)
  RobotProblems,
  /// The checks of a robot (`GET /app/rest/v1/robots/{id}/teamcity-checks`, of every robot): its details, which its
  /// card asks as it opens, come at the release
  RobotChecks,
  /// The rules of a base (the session's read, `TestFactSources::branch_rules`): whether a push dismisses the approvals
  BranchRules,
  /// The merge profiles of the target (the session's read, `TestFactSources::profiles`): held there
  Profiles,
  /// The view of the robots a session derives (`TestSessionEnvironment::before_patronus_view`): what they hold and
  /// land; failed there
  RepositoryView,
  /// The status of the sign-ins: the read of the sessions (`TestFactSources::auth`) and `get_auth_status` of a window
  /// without a session (`TestHost::before_auth_status`)
  AuthStatus,
  /// The statuses of the command-line tools of Settings → Tools (`cli_tools_status`, `AppHost::before_tools_status` of
  /// `TestHost`)
  CliTools,
  /// A push to the remote of the repository (its pre-receive hook, `remote_git_fixtures`): the remote has the pack and
  /// moves no ref until the release
  Push,
  /// The creation of a pull request (`POST /repos/{owner}/{name}/pulls`): the creation of the engine waits at its last
  /// effect, the row's move made
  CreatePullRequest,
  /// A review request of a pull request (`POST /repos/{owner}/{name}/pulls/{n}/requested_reviewers`, of every one)
  RequestReviewers,
  /// A review of the user (`POST /repos/{owner}/{name}/pulls/{n}/reviews`, of every one): the `SubmitReview` of the
  /// engine waits at its review
  SubmitReview,
  /// A sync run of the session of the repository (`TestSessionEnvironment::run_setup`, before it reads anything): the
  /// session's sync runs until the release, so what waits for it (a push, `WaitingForSync`) is seen waiting
  Sync,
  /// The report of a stack branch by a sync of the session (each `SyncEvent::StackBranchUpdate`, `StackHoldingReporter`):
  /// the sync waits there with its rows shown, the stacks of its islands not built yet (no whole stack, no step of it),
  /// until the release
  StackBranches,
  /// The configuration of the fake YouTrack (`GET /api/config`), which names its Hub: the sign-in in the browser asks
  /// it first, so the page is seen while that sign-in starts
  YouTrackConfig,
  /// The reports of the hosts of `bd-host` (`TestHost::host_disks`, the fixture of `POST /repositories/{id}/host-disks`):
  /// Disk Usage measures this Mac meanwhile and shows its progress until the hosts answer
  HostDisks,
  /// The tests of the steps of a review plan (`SymbolIndex::tests` of the fixture index, `FixtureIndexes`): the plan
  /// shows what the other queries of the index answered until the release
  StepTests,
  /// The modules of a review plan (`SymbolIndex::modules` of the fixture index, `FixtureIndexes`), at the head and the
  /// base: the plan of git shows, each file of the root of the repository, until the release
  Modules,
  /// The read ahead of the waiting requests (its search of the fixture index below the app, `FixtureIndexes`): the rows
  /// say "Checking…" until the release
  ReadAhead,
}

/// The route of the fake GitHub that gives `answer`: held there
const fn github_route(answer: HeldAnswer) -> Option<(&'static str, &'static str)> {
  match answer {
    HeldAnswer::CreatePullRequest => Some(("POST", "/repos/*/*/pulls")),
    HeldAnswer::RequestReviewers => Some(("POST", "/repos/*/*/pulls/*/requested_reviewers")),
    HeldAnswer::SubmitReview => Some(("POST", "/repos/*/*/pulls/*/reviews")),
    HeldAnswer::PullRequests
    | HeldAnswer::ReviewRequests
    | HeldAnswer::Robots
    | HeldAnswer::Start
    | HeldAnswer::Restart
    | HeldAnswer::Cancel
    | HeldAnswer::Readiness
    | HeldAnswer::LandingNeeds
    | HeldAnswer::RobotProblems
    | HeldAnswer::RobotChecks
    | HeldAnswer::BranchRules
    | HeldAnswer::Profiles
    | HeldAnswer::RepositoryView
    | HeldAnswer::AuthStatus
    | HeldAnswer::CliTools
    | HeldAnswer::Push
    | HeldAnswer::Sync
    | HeldAnswer::StackBranches
    | HeldAnswer::YouTrackConfig
    | HeldAnswer::HostDisks
    | HeldAnswer::StepTests
    | HeldAnswer::Modules
    | HeldAnswer::ReadAhead => None,
  }
}

impl RemoteHost {
  /// The fakes of the repository at `repository_path`, off Patronus until a fixture says so, with the app's token files
  /// in `app_data`, the fake CLIs of `cli_tools`, and the sessions and the pages a sign-in tells; call inside a Tokio
  /// runtime
  pub fn start(git: &GitCommandExecutor, repository_path: &str, app_data: PathBuf, cli_tools: Arc<CliToolsHost>, sessions: Weak<Sessions>, events: Arc<dyn AppEvents>) -> Self {
    let patronus = Arc::new(FakePatronus::default());
    patronus.set_status(200);
    patronus.state_only.store(true, Ordering::SeqCst);
    *patronus.start_options.lock().expect("start options lock") = Some(fixture_start_options(&PatronusProfilesFixture::default()));
    *patronus.clock.lock().expect("patronus clock lock") = Some(PAGE_CLOCK_START);
    let git = git.clone();
    let (git_of_hook, path) = (git.clone(), repository_path.to_string());
    *patronus.robots_hook.lock().expect("robots hook lock") = Some(Arc::new(move |robot| crate::remote_fixtures::resolve_source_revision(&git_of_hook, &path, robot)));
    let review_answers: Arc<RwLock<ReviewAnswers>> = Arc::default();
    let (git_of_review, path_of_review, answers) = (git.clone(), repository_path.to_string(), Arc::clone(&review_answers));
    *patronus.review_hook.lock().expect("review hook lock") = Some(Arc::new(move |body| {
      // a copy: the git of the answer runs outside the lock a fixture writes under
      let answers = answers.read().expect("review answers lock").clone();
      Some(review_check_answer(&git_of_review, &path_of_review, &answers, body))
    }));
    let patronus_server = FakeServer::serve(router(Arc::clone(&patronus)));
    let patronus_service = RwLock::new(Arc::new(new_patronus_service(&patronus_server.url)));

    let repository = Arc::new(FakeGitHubRepository::default());
    repository.set(RepositoryState {
      token: GITHUB_TOKEN.to_string(),
      viewer: GITHUB_VIEWER.to_string(),
      next_number: 1,
      clock: PAGE_CLOCK_START,
      ..RepositoryState::default()
    });
    // GitHub has the branches of the repository itself, not only those a push gave its remote (`.git/upstream.git`): a
    // pull request a test sets on a branch it never pushed finds its head (an empty `headRefOid`) at the local tip; a
    // branch only the remote has (the head and the base of a review after landing, which only a push writes) as the
    // mirror of the remote copies it
    let (git_of_tip, path_of_tip) = (git.clone(), repository_path.to_string());
    let origin_of_tip = test_utils::remote_git::bare_origin(std::path::Path::new(repository_path));
    repository.set_branch_tip(Box::new(move |branch| {
      let name = format!("refs/heads/{branch}");
      resolve_commit(&git_of_tip, &path_of_tip, &name).ok().flatten().or_else(|| {
        let origin = origin_of_tip.to_str()?;
        origin_of_tip.is_dir().then(|| resolve_commit(&git_of_tip, origin, &name).ok().flatten()).flatten()
      })
    }));
    // a merge of a pull request on its base is a fast-forward of the remote (`.git/upstream.git`), which the fetch of
    // the update brings in
    let path_of_merge = PathBuf::from(repository_path);
    repository.set_merger(Box::new(move |base, head| {
      test_utils::remote_git::merge_on_remote(&path_of_merge, base, head).map_err(|error| format!("{error:#}"))
    }));
    let github = Arc::new(FakeGitHub::with_repository(repository));
    let github_server = FakeServer::serve(github::fake_github::router(Arc::clone(&github)));
    std::fs::create_dir_all(&app_data).expect("the app data directory of the test repository");
    let github_service = Arc::new(RwLock::new(Arc::new(new_github_service(&github_server.url, &app_data, GhSource::None, &git))));
    let codeowners = Arc::new(FakeCodeOwners::default());
    let codeowners_server = FakeServer::serve(codeowners::fake_codeowners::router(Arc::clone(&codeowners)));
    let youtrack = Arc::new(FakeYouTrack::default());
    youtrack.set_clock(PAGE_CLOCK_START);
    let youtrack_server = FakeServer::serve(youtrack::fake_youtrack::router(Arc::clone(&youtrack)));
    let youtrack_service = Arc::new(YouTrackService::new(
      YouTrackClient::new("Branch Deck test server"),
      None,
      Some(youtrack::token_store::token_file(&app_data)),
    ));
    let github_client_id = Arc::default();
    let sign_in_host = TestSignIns {
      github: Arc::clone(&github_service),
      client_id: Arc::clone(&github_client_id),
      youtrack: Arc::clone(&youtrack_service),
      cli_tools,
      handed_token: remote_facts::youtrack_cli::handed_token_file(&app_data),
      sessions,
      worktree: repository_path.to_owned(),
      events,
    };
    let sign_ins = SignIns::new(Arc::new(sign_in_host), GitHubSignInSession::new(Some(token_file(&app_data))));
    let host = Self {
      patronus,
      patronus_server,
      patronus_service,
      patronus_host: std::sync::atomic::AtomicBool::new(false),
      github,
      github_server,
      github_service,
      app_data,
      sign_ins,
      github_client_id,
      gh: RwLock::new(GhSource::None),
      review_answers,
      review_pulls: Mutex::default(),
      codeowners,
      codeowners_server,
      youtrack,
      youtrack_server,
      youtrack_service,
      git_remote: FakeRemote::start(repository_path),
      remote_moved_behind: std::sync::atomic::AtomicBool::new(false),
      git,
      held: Mutex::default(),
      failing: Mutex::default(),
    };
    host.set_github_signed_in(true);
    host
  }

  pub fn patronus(&self) -> &FakePatronus {
    &self.patronus
  }

  /// The fake `CodeOwners` service: the groups a test set, the lookups that reached it
  pub fn codeowners(&self) -> &FakeCodeOwners {
    &self.codeowners
  }

  /// A client of the app on the fake `CodeOwners` service, which asks a failed lookup again at once, with the token it
  /// takes
  pub fn codeowners_access(&self) -> remote_facts::show_reviewers::CodeOwnersAccess {
    let client = CodeOwnersClient::new(self.codeowners_server.url.clone(), "Branch Deck test server").with_retry_delay(std::time::Duration::ZERO);
    remote_facts::show_reviewers::CodeOwnersAccess {
      client: Arc::new(client),
      token: codeowners::fake_codeowners::FAKE_TOKEN.to_owned(),
    }
  }

  /// The fake remote the pre-receive hook of the repository's remote asks
  pub const fn git_remote(&self) -> &FakeRemote {
    &self.git_remote
  }

  /// A test wrote someone else's commit onto the remote of the repository
  pub fn note_remote_moved_behind(&self) {
    self.remote_moved_behind.store(true, Ordering::SeqCst);
  }

  /// Whether a test moved the remote behind the app's back, so the session fetches the moved branches of pull requests
  pub fn remote_moved_behind(&self) -> bool {
    self.remote_moved_behind.load(Ordering::SeqCst)
  }

  pub fn patronus_service(&self) -> Arc<PatronusService> {
    Arc::clone(&self.patronus_service.read().expect("patronus service lock"))
  }

  /// The repository Patronus knows the test repository by, a Space one; None while off Patronus
  pub fn patronus_repository(&self) -> Option<PatronusRepository> {
    self
      .patronus_host
      .load(Ordering::SeqCst)
      .then(|| parse_patronus_repository(&format!("https://{SPACE_GIT_HOST}/{SPACE_PROJECT}/{SPACE_REPOSITORY}.git")))
      .flatten()
  }

  /// What Patronus answers from now on: `status` to every request, these robots (wire form); a new service
  pub fn set_patronus(&self, patronus_host: bool, status: u16, robots: Vec<serde_json::Value>) {
    self.patronus_host.store(patronus_host, Ordering::SeqCst);
    self.patronus.set_status(status);
    *self.patronus.robots.lock().expect("patronus robots lock") = Some(robots);
    self.renew_patronus_service();
  }

  /// What `robot-start-supported` answers from now on (wire form); a new service, which has not cached the answer before
  pub fn set_patronus_start_options(&self, options: serde_json::Value) {
    *self.patronus.start_options.lock().expect("start options lock") = Some(options);
    self.renew_patronus_service();
  }

  /// The fake GitHub of the repository: its request log; `github_repository` holds its state
  pub fn github(&self) -> &FakeGitHub {
    &self.github
  }

  pub fn github_repository(&self) -> &FakeGitHubRepository {
    self.github.repository().expect("the GitHub repository of the test repository")
  }

  pub fn github_service(&self) -> Arc<GitHubService> {
    Arc::clone(&self.github_service.read().expect("github service lock"))
  }

  /// The token file of the app's sign-in to GitHub
  fn github_token_file(&self) -> PathBuf {
    token_file(&self.app_data)
  }

  /// What GitHub holds and answers from now on, with the pull requests of the review requests and the replies of the
  /// Patronus bot kept; signed in with the host's token or not; a new service
  pub fn set_github(&self, mut state: RepositoryState, signed_in: bool) {
    let before = self.github_repository().state();
    state.patronus_replies = before.patronus_replies;
    state.pull_request_nodes = before.pull_request_nodes;
    let review_pulls = self.review_pulls.lock().expect("review pulls lock").clone();
    add_pulls(&mut state, review_pulls);
    self.github_repository().set(state);
    self.set_github_signed_in(signed_in);
  }

  /// The pull requests of review requests GitHub holds from now on, besides the ones before (a request that leaves
  /// the list keeps its pull request), in the repository `owner/name` unless a GitHub fixture named one
  pub fn add_review_pulls(&self, owner: &str, name: &str, pulls: Vec<FakePull>) {
    {
      let mut review_pulls = self.review_pulls.lock().expect("review pulls lock");
      review_pulls.retain(|old| !pulls.iter().any(|pull| pull.pull_request.number == old.pull_request.number));
      review_pulls.extend(pulls.iter().cloned());
    }
    self.github_repository().update(|state| {
      add_pulls(state, pulls);
      if state.owner.is_empty() {
        owner.clone_into(&mut state.owner);
        name.clone_into(&mut state.name);
      }
    });
  }

  /// The nodes the fake GitHub answers for the pull requests asked by their numbers (`pullRequest(number: $number)`)
  pub fn set_pull_request_nodes(&self, nodes: std::collections::BTreeMap<u32, serde_json::Value>) {
    self.github_repository().update(|state| state.pull_request_nodes = nodes);
  }

  /// How the Patronus bot answers a `/patronus` comment from now on, by pull request number
  pub fn set_patronus_replies(&self, replies: std::collections::BTreeMap<u32, domain_types::patronus::PatronusCommandReply>) {
    self.github_repository().update(|state| state.patronus_replies = replies);
  }

  /// What the pre-check answers by branch from now on (wire form); a new service, which has kept no answer
  pub fn set_review_answers(&self, answers: ReviewAnswers) {
    *self.review_answers.write().expect("review answers lock") = answers;
    self.renew_patronus_service();
  }

  /// Stores the token of the app's sign-in (`GITHUB_TOKEN` of `GITHUB_VIEWER`), or removes it; a new service
  pub fn set_github_signed_in(&self, signed_in: bool) {
    let file = self.github_token_file();
    let written = if signed_in {
      let token = StoredToken {
        token: GITHUB_TOKEN.to_string(),
        login: GITHUB_VIEWER.to_string(),
        scopes: "read:org,repo".to_string(),
        created_at: PAGE_CLOCK_START,
      };
      write_token(&file, &token)
    } else {
      remove_token(&file)
    };
    written.expect("the GitHub token file of the test repository");
    self.renew_github_service();
  }

  /// The sign-ins of the app, run by the real ones
  pub const fn sign_ins(&self) -> &SignIns {
    &self.sign_ins
  }

  /// The OAuth app of the build the sign-in runs with; None for a build without it
  pub fn github_client_id(&self) -> Option<String> {
    self.github_client_id.read().expect("client id lock").clone()
  }

  /// The build has the OAuth app `client_id` from now on
  pub fn set_github_client_id(&self, client_id: String) {
    *self.github_client_id.write().expect("client id lock") = Some(client_id);
  }

  /// `gh` is signed in with `token` from now on: a fake `gh` in the app data directory answers it; a new service
  pub fn set_gh_token(&self, token: &str) {
    let bin = self.app_data.join("bin");
    std::fs::create_dir_all(&bin).expect("the directory of the fake gh");
    let gh = test_utils::fake_executable::fake_executable(&bin, "gh", &format!("echo {token}"));
    *self.gh.write().expect("gh lock") = GhSource::At(gh);
    self.renew_github_service();
  }

  /// Ends the wait of a sign-in in progress: the repository is deleted, and no command may outlive it
  pub fn end_sign_ins(&self) {
    for provider in [SignInProvider::GitHub, SignInProvider::YouTrack, SignInProvider::YouTrackCli] {
      self.sign_ins.cancel(provider);
    }
  }

  /// Holds `answers` at their fakes from now on: a request waits there until `release_answers`
  pub fn hold_answers(&self, answers: &[HeldAnswer]) -> anyhow::Result<()> {
    let mut held = self.held.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    for answer in answers {
      let gate = match answer {
        HeldAnswer::Push => self.git_remote.hold()?,
        HeldAnswer::PullRequests => self.github.hold_with_body("POST", "/graphql", "author:@me"),
        HeldAnswer::CreatePullRequest | HeldAnswer::RequestReviewers | HeldAnswer::SubmitReview => {
          let (method, path) = github_route(*answer).expect("a route of the fake GitHub");
          self.github.hold(method, path)
        }
        HeldAnswer::Robots | HeldAnswer::Start | HeldAnswer::Restart | HeldAnswer::Cancel | HeldAnswer::Readiness | HeldAnswer::RobotProblems | HeldAnswer::RobotChecks => {
          let (method, path) = patronus_route(*answer).expect("a route of the fake Patronus");
          self.patronus.hold(method, path)
        }
        HeldAnswer::YouTrackConfig => self.youtrack.hold("GET", "/api/config"),
        HeldAnswer::ReviewRequests
        | HeldAnswer::LandingNeeds
        | HeldAnswer::BranchRules
        | HeldAnswer::Profiles
        | HeldAnswer::RepositoryView
        | HeldAnswer::AuthStatus
        | HeldAnswer::CliTools
        | HeldAnswer::Sync
        | HeldAnswer::StackBranches
        | HeldAnswer::HostDisks
        | HeldAnswer::StepTests
        | HeldAnswer::Modules
        | HeldAnswer::ReadAhead => Arc::new(FakeGate::default()),
      };
      if let Some(before) = held.insert(*answer, gate) {
        before.open();
      }
    }
    Ok(())
  }

  /// Fails `fail` from now on (an answer the bridge gives, a route of the fake Patronus), and `released` no more; before
  /// the gates of `released` open, so a request held until now fails when `fail` names it too
  pub fn set_failing(&self, fail: &[HeldAnswer], released: &[HeldAnswer]) {
    let mut failing = self.failing.lock().expect("failing answers lock");
    for answer in released {
      failing.remove(answer);
    }
    failing.extend(fail.iter().copied());
    for answer in released.iter().chain(fail) {
      if let Some((method, path)) = patronus_route(*answer) {
        self.patronus.set_failing(method, path, failing.contains(answer));
      }
    }
  }

  /// `answer` fails now (`set_failing`)
  pub fn fails(&self, answer: HeldAnswer) -> bool {
    self.failing.lock().expect("failing answers lock").contains(&answer)
  }

  /// Lets the held requests of `answers` through, and the later ones
  pub fn release_answers(&self, answers: &[HeldAnswer]) {
    let mut held = self.held.lock().expect("held answers lock");
    for answer in answers {
      if let Some(gate) = held.remove(answer) {
        gate.open();
      }
    }
  }

  /// Waits while `answer` is held: an answer the server gives itself (`review_requests_of`)
  pub async fn pass_held(&self, answer: HeldAnswer) {
    let gate = self.held.lock().expect("held answers lock").get(&answer).cloned();
    if let Some(gate) = gate {
      gate.pass().await;
    }
  }

  /// Resolves once a request reached the held answer `answer` (true) or its gate opened before one did (false, a
  /// release or the deletion of the repository); `None` while `answer` is not held
  pub async fn arrival(&self, answer: HeldAnswer) -> Option<bool> {
    let gate = self.held.lock().expect("held answers lock").get(&answer).cloned()?;
    Some(tokio::select! {
      biased;
      () = gate.arrived() => true,
      () = gate.opened() => gate.has_arrived(),
    })
  }

  /// The held answers a request reached (it waits at the gate now)
  pub fn arrived_answers(&self) -> Vec<HeldAnswer> {
    let held = self.held.lock().expect("held answers lock");
    held.iter().filter(|(_, gate)| gate.has_arrived()).map(|(answer, _)| *answer).collect()
  }

  /// Lets every held request through: the repository is deleted, and no command may wait for a test that ended
  pub fn release_all_answers(&self) {
    for (_, gate) in self.held.lock().expect("held answers lock").drain() {
      gate.open();
    }
  }

  /// The fake YouTrack of the repository and its URL, the YouTrack of the issue links of a test
  pub fn youtrack(&self) -> &FakeYouTrack {
    &self.youtrack
  }

  pub fn youtrack_url(&self) -> &str {
    &self.youtrack_server.url
  }

  pub fn youtrack_service(&self) -> &YouTrackService {
    &self.youtrack_service
  }

  /// The YouTrack of the repository for the operations of its session (`ServiceHost::youtrack`)
  pub fn shared_youtrack_service(&self) -> Arc<YouTrackService> {
    Arc::clone(&self.youtrack_service)
  }

  /// The token file holds `token` from now on, or none; the service reads it again
  pub fn set_youtrack_token(&self, token: Option<YouTrackToken>) -> std::io::Result<()> {
    let file = youtrack::token_store::token_file(&self.app_data);
    match token {
      Some(token) => sync_utils::secret_store::write_secret_json(&file, &token)?,
      None => sync_utils::secret_store::remove_secret(&file)?,
    }
    self.youtrack_service.forget();
    Ok(())
  }

  fn renew_github_service(&self) {
    let gh = self.gh.read().expect("gh lock").clone();
    *self.github_service.write().expect("github service lock") = Arc::new(new_github_service(&self.github_server.url, &self.app_data, gh, &self.git));
  }

  fn renew_patronus_service(&self) {
    *self.patronus_service.write().expect("patronus service lock") = Arc::new(new_patronus_service(&self.patronus_server.url));
  }
}

/// `pulls` added to `state`, but none of a number it has
fn add_pulls(state: &mut RepositoryState, pulls: Vec<FakePull>) {
  for pull in pulls {
    if !state.pulls.iter().any(|it| it.pull_request.number == pull.pull_request.number) {
      state.pulls.push(pull);
    }
  }
}

fn new_patronus_service(url: &str) -> PatronusService {
  let token = Token {
    value: "e2e-space-token".to_string(),
    stamp: TokenStamp::Env,
  };
  // the robot pages where Patronus has them, as the robots of a fixture link them
  let client = PatronusClient::new(url, "Branch Deck test server").with_web_url(PATRONUS_URL);
  PatronusService::new(client, move |_| TokenLookup::Found(token.clone()))
}

/// The GitHub service of the app on the fake, asking only `gh` and the token file in `app_data_dir`
fn new_github_service(url: &str, app_data_dir: &std::path::Path, gh: GhSource, git: &GitCommandExecutor) -> GitHubService {
  let sources = TokenSources {
    environment: None,
    gh,
    token_file: Some(token_file(app_data_dir)),
    git_credential: false,
  };
  GitHubService::new(GitHubClient::with_urls(url, url, "Branch Deck test server"), TokenChain::new(sources, git.clone()))
}

/// What the sign-ins of a test repository run with: its services (the GitHub one as its fixtures renew it), the OAuth
/// app of its fixture, the fake CLIs, and the sessions of its worktree and the pages of the repository, which a sign-in
/// or a sign-out tells as the app tells all of its sessions and windows (the accounts of the server are of each test
/// repository)
struct TestSignIns {
  github: Arc<RwLock<Arc<GitHubService>>>,
  client_id: Arc<RwLock<Option<String>>>,
  youtrack: Arc<YouTrackService>,
  cli_tools: Arc<CliToolsHost>,
  handed_token: PathBuf,
  sessions: Weak<Sessions>,
  worktree: String,
  events: Arc<dyn AppEvents>,
}

impl SignInHost for TestSignIns {
  fn github(&self) -> Arc<GitHubService> {
    Arc::clone(&self.github.read().expect("github service lock"))
  }

  fn github_client_id(&self) -> Option<String> {
    self.client_id.read().expect("client id lock").clone()
  }

  fn youtrack(&self) -> Arc<YouTrackService> {
    Arc::clone(&self.youtrack)
  }

  fn youtrack_cli(&self) -> (cli_tools::environment::ToolEnvironment, Option<PathBuf>) {
    (self.cli_tools.environment(), Some(self.handed_token.clone()))
  }

  fn api_error(&self, error: anyhow::Error) -> ApiError {
    app_api::api_error::api_error(error)
  }

  /// The rule of the app's host (`account_changed`), on the sessions of the worktree of the test repository; every page
  /// hears it
  fn changed(&self, account: Account) {
    let sessions = self.sessions.upgrade();
    let refresh = |family, reason| {
      if let Some(sessions) = &sessions {
        sessions.refresh_worktree(&self.worktree, family, reason);
      }
    };
    account_changed(account, refresh, &*self.events);
  }
}
