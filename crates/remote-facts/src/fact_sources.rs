//! What the scheduler of the facts (`scheduler`) reads the remote services with: one method per read, each for the
//! session it names (its worktree, and the branch prefix the robots are matched under). One implementation reads them
//! for every host (`service_sources::ServiceFactSources`): the app over its Patronus service and the GitHub mirror of each
//! repository it keeps, `bd` over the services of its command, the E2E server over the fakes of each test repository,
//! counting and holding the reads as its tests check them around it (`TestFactSources`). A list and a poll never fail: what went wrong is the answer's (the availability of Patronus, of
//! GitHub for the pull requests and the review requests); the reads of what the session asks about its robots (their details too), the rules of
//! a base, the merge profiles, the review readiness and the sign-ins answer their failure, which the facts keep.

use domain_types::error::ApiError;
use domain_types::patronus::{
  BranchReviewReadiness, KnownRobotStatus, PatronusProblem, PatronusRobotDetails, PatronusRobotsResult, PatronusStartOptions, ReviewReadinessBranch, RobotsAsk,
};
use domain_types::pull_request::{BranchRules, PullRequestsResult};
use domain_types::review_request::{ClosedReviewsResult, ReviewRequestsResult};
use domain_types::robot_failure::FailingCheck;
use domain_types::sign_in::AuthStatus;
use repository_model::moved_remote::MovedRemoteAsk;
use repository_model::session::SessionKey;
use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;

/// A read in flight
pub type Read<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

pub trait FactSources: Send + Sync + 'static {
  /// The robots of `ask` of the repository of `key`: the user's, and those of the pushed branches `ask.sources` whoever
  /// started them, started since `ask.since` (Unix seconds), else of the service's whole window, with the GitHub
  /// repository its branches are mirrored to; `background`: not asked by the user, so skipped while Patronus backs off
  /// after a failure
  fn robots<'a>(&'a self, key: &'a SessionKey, ask: RobotsAsk, background: bool) -> Read<'a, PatronusRobotsResult>;

  /// The robots of `known` whose status changed since; the others are not in the answer
  fn poll<'a>(&'a self, key: &'a SessionKey, known: Vec<KnownRobotStatus>) -> Read<'a, PatronusRobotsResult>;

  /// Of the running robots `ids`, the ones a failed required check dooms (Patronus' warning `robot_is_failing`)
  fn failing<'a>(&'a self, key: &'a SessionKey, ids: Vec<String>) -> Read<'a, Result<Vec<String>, ApiError>>;

  /// By id, the failing checks of the running robots `ids` whose checks Patronus answered
  /// (`PatronusService::failing_checks`): their checks whose finished attempts all failed
  fn failing_checks<'a>(&'a self, key: &'a SessionKey, ids: Vec<String>) -> Read<'a, Result<BTreeMap<String, Vec<FailingCheck>>, ApiError>>;

  /// The error problems of the finished robot `id`
  fn problems<'a>(&'a self, key: &'a SessionKey, id: String) -> Read<'a, Result<Vec<PatronusProblem>, ApiError>>;

  /// The robot `id` with its merge profile, CI checks, error problems and whether it will fail, of a running one the
  /// estimate of the CI for its running checks (`PatronusService::robot_details`, with the new API of the settings when
  /// they turn it on)
  fn robot_details<'a>(&'a self, key: &'a SessionKey, id: String) -> Read<'a, Result<PatronusRobotDetails, ApiError>>;

  /// The pull requests of others that wait for the user's review in the GitHub repository of the worktree of `key`
  /// (`review_requests::list_review_requests`, one search); `github_repository` (`owner/name`, as the last listing of
  /// the pull requests named it) skips resolving it; `NotGitHub` without one. With `reviews` (a window shows the Reviews
  /// view) the same request reads the rest of Reviews, the links the host keeps among them
  fn review_requests<'a>(&'a self, key: &'a SessionKey, github_repository: Option<String>, reviews: bool) -> Read<'a, ReviewRequestsResult>;

  /// The closed pull requests the user reviewed or opened in the GitHub repository of the worktree of `key` whose
  /// titles have `words` (`reviews::search_closed_reviews`, one request); `github_repository` as of `review_requests`;
  /// `NotGitHub` without one
  fn closed_reviews<'a>(&'a self, key: &'a SessionKey, github_repository: Option<String>, words: String) -> Read<'a, ClosedReviewsResult>;

  /// The GitHub pull requests of the branches and whole stacks of `key` (`pull_requests::list_pull_requests`, one
  /// query), in the GitHub repository of its worktree, with its open shown reviews and, with `closed`, the closed ones
  /// (`PullRequestsResult::closed_shown_reviews`); `NotGitHub` without one
  fn pull_requests<'a>(&'a self, key: &'a SessionKey, closed: bool) -> Read<'a, PullRequestsResult>;

  /// What the rules of the base `branch` do to the pull requests into it (`branch_rules::read_branch_rules`)
  fn branch_rules<'a>(&'a self, key: &'a SessionKey, branch: String) -> Read<'a, Result<BranchRules, ApiError>>;

  /// The merge profiles of the target `baseline` pushes to, without the default of a last robot
  /// (`PatronusService::start_options`)
  fn profiles<'a>(&'a self, key: &'a SessionKey, baseline: String) -> Read<'a, Result<PatronusStartOptions, ApiError>>;

  /// The code-owner review of `asks` at the tips they name, against `baseline` (`review_readiness::branch_review_readiness`):
  /// the commits of all of them in one read, a pre-check of Patronus for each whose kept answer doesn't hold; `recheck`
  /// asks Patronus again, never the kept answer, in the foreground. The answers in the order of `asks`
  fn readiness<'a>(&'a self, key: &'a SessionKey, baseline: String, asks: Vec<ReviewReadinessBranch>, recheck: bool) -> Read<'a, Result<Vec<BranchReviewReadiness>, ApiError>>;

  /// The fetch of the remote branches a listing of the pull requests showed at a head their remote-tracking refs lack
  /// (`moved_remote::fetch_in_session`): run in the session of `key`, the statuses it leaves go into its table
  fn fetch_moved_remotes<'a>(&'a self, key: &'a SessionKey, asks: Vec<MovedRemoteAsk>) -> Read<'a, ()>;

  /// Of `asks`, in their order, the answers the object cache keeps that still hold (`review_readiness::kept_review_readiness`),
  /// read without Patronus; `None` for each it doesn't answer
  fn cached_readiness<'a>(&'a self, key: &'a SessionKey, baseline: String, asks: Vec<ReviewReadinessBranch>) -> Read<'a, Vec<Option<BranchReviewReadiness>>>;

  /// The sign-ins of the app's accounts as the session of `key` reads them (`sign_in::SignIns::status`): one status of
  /// the app; a host without them (`bd`) answers why
  fn auth<'a>(&'a self, key: &'a SessionKey) -> Read<'a, Result<AuthStatus, ApiError>>;
}
