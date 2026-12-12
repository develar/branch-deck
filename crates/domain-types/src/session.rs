//! What the session of a repository sends a window (docs/design/rust-domain-authority.md, "Представление: снимок и
//! патчи"): a snapshot of its view (`RepositoryView`) and the patches that follow it (`ViewPatch`). The table is cut
//! into parts that change for different reasons: of each branch its head and its commits (with a grouping), its sync
//! state (with its status and progress), the copies of its commits (with each commit the sync reports) and its remote
//! status, its structure (its stack, whether it is parked and the section of the table it is a row of, with a
//! grouping); the stack branches by root; the sections below the table. A patch carries a part only when it differs
//! from the one sent last, so the page keeps the identity of every part it did not get.
//!
//! The names on the wire are the ones the page reads today (`branch-sync.ts`). The statuses are data: the texts, the
//! marks of what to expand and the badges are the page's presentation of them. A fact a service or a computation
//! answers is a `Fact` with its `FactState` (the rule of a fact without an answer), and the facts of the remote services
//! are parts of the view beside the table (`FactsView`: the robots of Patronus by id), as is what the session derives
//! of them and the table (`PatronusPart`: the robot of each row and what the robots land, landed and hold, with the
//! landing needs, keyed by branch and stack), and so are the operations of the remote that run or wait in the session
//! (`RunningOperation`, by id); a window tells the session what it shows and needs (`Demand`) and asks it to read a fact
//! again (`RefreshFactsParams`).

use crate::actions::ActionState;
use crate::branch_integration::BranchIntegrationInfo;
use crate::commit::Commit;
use crate::conflict::WordResolutionSummary;
use crate::error::ApiError;
use crate::issue_navigation::IssueNavigationConfig;
use crate::landed::LandedBranch;
use crate::landing::{LandDecisions, Landed, LandedPullRequest};
use crate::landing_plan::{LandingPlan, LandingUnit};
use crate::landing_route::{LandingRemote, LandingRoute};
use crate::next_step::NextStepView;
use crate::operation::{OperationId, ReviewedLayer, RunningOperation};
use crate::patronus::{
  PatronusAvailability, PatronusProblem, PatronusReviewRequirement, PatronusRobot, PatronusRobotDetails, PatronusStartOptions, Person, ReviewReadiness, ReviewReadinessBranch,
  RobotEstimate,
};
use crate::pull_request::{BranchRules, MergeMethods, PullRequest, PullRequestAvailability, PullRequestView, ViewerPermission};
use crate::range_reading::{RequestReading, StackRowReading};
use crate::reason::Reason;
use crate::repository_view::{BranchPatronus, PatronusView, RobotLandedBranch, RobotRestart, StackPatronus};
use crate::review_request::{RequestRow, ReviewEntry, ReviewRequest};
use crate::rewrite::{AutosquashPlan, TableWitness};
use crate::sign_in::AuthStatus;
use crate::stack::{BranchStack, StackBranchUpdate};
use crate::update_project::UpdateCheck;
use crate::{BranchError, BranchOrigin, BranchSyncStatus, CommitSyncStatus, RemoteStatusUpdate, UnappliedBranchInfo};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// The version of what a window holds of a session. `epoch` is random per process and session, `seq` grows by one with
/// each patch. A patch applies only to the view at its `base`; any other view (a lost patch, another epoch) asks for a
/// snapshot. Both are `u32`, a number in TypeScript
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct Version {
  pub epoch: u32,
  pub seq: u32,
}

impl Version {
  /// The version after this one, in the same epoch
  #[must_use]
  pub const fn next(self) -> Self {
    Self {
      epoch: self.epoch,
      seq: self.seq.wrapping_add(1),
    }
  }
}

/// A fact of a session that a service or a computation answers (docs/design/rust-domain-authority.md, "Факты"): the
/// value of the last answer, how it stands now, the number of the observation that answered it (`seq`, from the one
/// counter of the session: an answer applies only when its observation is newer) and when it answered (Unix seconds).
/// `value` is `None` until the first answer
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct Fact<T> {
  pub value: Option<T>,
  pub state: FactState,
  pub seq: u32,
  pub observed_at: u32,
}

impl<T> Default for Fact<T> {
  /// A fact without an answer yet
  fn default() -> Self {
    Self {
      value: None,
      state: FactState::Loading,
      seq: 0,
      observed_at: 0,
    }
  }
}

/// How a fact stands. A fact without an answer is never "no": a read that fails is `Unavailable` with its reason, never
/// an empty value, and never a `Loading` that lasts
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum FactState {
  /// No answer yet: from the open of the session (or a change of what it is of) until the first one
  #[default]
  Loading,
  /// The value is the answer of the newest observation
  Fresh,
  /// The value is an earlier answer: the newest read failed (`reason`), or what the fact is of changed and it is being
  /// read or computed again (`None`); nothing waits for it
  Stale {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "specta", specta(optional))]
    reason: Option<ApiError>,
  },
  /// No answer: the read failed before any answer came
  Unavailable { reason: ApiError },
  /// Nothing asks for it (no window demands it)
  Unknown,
  /// The value is what the frame of an earlier run of the app saved (the warm start): no observation of this process
  /// answered it yet. The rules read it as a value (a step and a node show), a start waits for a fresh answer as it does
  /// while the fact loads, a remote action is `ActionBlocker::Cached`, and its first fresh answer is no news
  Cached,
}

/// What a window shows and needs of a session (docs/design/rust-domain-authority.md, "Demand"), the one thing the page
/// tells of itself: the facts it asks for, and how often. The session keeps the demand of each window by its
/// subscription and asks for the facts of all of them; the lists name branches by name, robots by id
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct Demand {
  /// The window has the focus
  pub focused: bool,
  /// The machine is online (`navigator.onLine`): offline, no poll asks
  pub online: bool,
  /// The branches whose rows the window shows with a step that waits for the review readiness (the page's rule of a
  /// step until the next step is decided in Rust)
  pub visible_branches: Vec<String>,
  /// The whole stacks whose island headers the window shows with such a step, by root
  pub visible_stacks: Vec<String>,
  /// The subjects a surface needs a fact of now, asked at once beside whatever is in flight (the Safe Push popover and
  /// its click, the "Create pull request" dialog): a branch by name, the whole stack of a root as `stack:<root>`
  /// (`stack_readiness_key`)
  pub needed: Vec<String>,
  /// The robots whose details a surface shows (the robot popover, the preview, a row of the landing overview)
  pub robot_details: Vec<String>,
  /// The robots of no branch the window started and follows until they finish (the Safe Push of a reviewed pull
  /// request): polled with the robots of the branches
  pub watched_robots: Vec<String>,
  /// The window shows the Reviews view: the review requests are read with the rest of Reviews
  #[serde(default)]
  pub reviews: bool,
  /// The pull requests the review windows of the window show: their actions stay in the view while a window shows them,
  /// also once no listing has them any more
  #[serde(default)]
  pub review_windows: Vec<u32>,
  /// The words the Reviews view of the window filters by (`searchWords`, joined by a space): the session searches the
  /// closed pull requests the user takes part in by them (`domain_policy::reviews::closed_search_words`)
  #[serde(default)]
  pub reviews_searches: Vec<String>,
}

impl Demand {
  /// The demand of several windows as one: focused or online when one of them is, each list the union of theirs,
  /// sorted. The session asks for the facts of the union of its subscriptions, and `brd mcp` sends the union of the
  /// views of a mirror, which share one subscription
  pub fn union<'a>(demands: impl IntoIterator<Item = &'a Self>) -> Self {
    fn names<'a>(lists: impl Iterator<Item = &'a Vec<String>>) -> Vec<String> {
      lists.flatten().cloned().collect::<BTreeSet<String>>().into_iter().collect()
    }
    let demands: Vec<&Self> = demands.into_iter().collect();
    Self {
      focused: demands.iter().any(|demand| demand.focused),
      online: demands.iter().any(|demand| demand.online),
      visible_branches: names(demands.iter().map(|demand| &demand.visible_branches)),
      visible_stacks: names(demands.iter().map(|demand| &demand.visible_stacks)),
      needed: names(demands.iter().map(|demand| &demand.needed)),
      robot_details: names(demands.iter().map(|demand| &demand.robot_details)),
      watched_robots: names(demands.iter().map(|demand| &demand.watched_robots)),
      reviews: demands.iter().any(|demand| demand.reviews),
      review_windows: demands
        .iter()
        .flat_map(|demand| demand.review_windows.iter().copied())
        .collect::<BTreeSet<u32>>()
        .into_iter()
        .collect(),
      reviews_searches: names(demands.iter().map(|demand| &demand.reviews_searches)),
    }
  }
}

/// The demand of a window, by its subscription to the session (`ViewSubscription::id`)
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct SetDemandParams {
  pub subscription: u32,
  pub demand: Demand,
}

/// A family of the facts of a session, which a window asks to read again (`RefreshFactsParams`)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum FactFamily {
  /// The user's robots of Patronus (`FactsView::robots`)
  Robots,
  /// Why the failed robots of the table failed (`RobotsView::needs_review`): Check Approvals Again asks those Patronus
  /// didn't give again; their reads come as patches, the refresh answers at once
  RobotProblems,
  /// The GitHub pull requests of the branches and whole stacks (`FactsView::pull_requests`)
  PullRequests,
  /// The rules of the bases of the approved pull requests (`FactsView::rules`): those GitHub didn't give are asked again
  BranchRules,
  /// The merge profiles of the target of the baseline (`FactsView::profiles`), asked when unknown, after a failure and
  /// a minute after the last read
  Profiles,
  /// The review readiness of a subject (`FactsView::readiness`): Check Approvals Again (`Manual` with the subject) asks
  /// Patronus again instead of the kept answer; the answer is the version after its patch
  Readiness,
  /// The pull requests of others that wait for the user's review (`FactsView::review_requests`): the refresh button
  /// asks them (`Manual`); a request opened on GitHub, where the user may answer it, makes the next focus ask at once
  /// (`AfterWrite`, answered at once)
  ReviewRequests,
  /// The sign-ins of the app's accounts (`FactsView::auth`): read when a window opens the session, on a focus by the
  /// rule of the lists, and at once after a sign-in or a sign-out of any window (`AfterWrite`, which the host asks of
  /// every session)
  Auth,
}

/// Why a window asks a fact again
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum FactRefreshReason {
  /// The refresh button: always asks, the robots of the full window
  Manual,
  /// An action of the window changed the remote or needs the fact now: the robot a `/patronus` comment started, a
  /// merge Patronus closed a pull request of, a start that reads the rules and the profiles, a form that opens; asks
  /// when the rules of the family say so for a write (`domain_policy::refresh`), and once more after a read in flight
  AfterWrite,
}

/// Asks the session of a repository to read a fact again (`refresh_facts`); the answer is the version of the view after
/// the patch of that read, null when nothing was asked (the rules held it back, no session is open)
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct RefreshFactsParams {
  pub repository_path: String,
  pub family: FactFamily,
  pub reason: FactRefreshReason,
  /// The subject of a family read by subject: the readiness of a branch, `stack:<root>` of a whole stack
  #[serde(default)]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub subject: Option<String>,
}

/// What the readiness key of a whole stack starts with: `stack:<root>` (a ref name has no `:`, so no branch is one)
pub const STACK_READINESS_PREFIX: &str = "stack:";

/// The readiness key of the whole stack of `root` (`stackReadinessKey` of the page)
#[must_use]
pub fn stack_readiness_key(root: &str) -> String {
  format!("{STACK_READINESS_PREFIX}{root}")
}

/// The root of the readiness key of a whole stack; `None` for a branch's
#[must_use]
pub fn stack_root_of_readiness_key(key: &str) -> Option<&str> {
  key.strip_prefix(STACK_READINESS_PREFIX)
}

/// What the readiness key of a pull request of someone else a review window shows starts with: `request:<number>` (a
/// ref name has no `:`, so no branch is one)
pub const REQUEST_READINESS_PREFIX: &str = "request:";

/// The readiness key of the pull request `number` a review window shows
#[must_use]
pub fn request_readiness_key(number: u32) -> String {
  format!("{REQUEST_READINESS_PREFIX}{number}")
}

/// The number of the readiness key of a pull request a review window shows; `None` for a branch's and a whole stack's
#[must_use]
pub fn request_of_readiness_key(key: &str) -> Option<u32> {
  key.strip_prefix(REQUEST_READINESS_PREFIX)?.parse().ok()
}

/// Why a session syncs (`repository_model::sync_scheduler` decides what runs)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum SyncReason {
  /// ⌘R, the Sync button: always runs
  Manual,
  /// A window gained focus: runs when the inputs changed, of a session that syncs of itself (its worktree was synced
  /// before, or the user asked a sync of it); a worktree never synced waits for the user's Sync
  Focus,
  /// A rewrite, its undo or a fetch changed the branches: always runs, as a quiet follow-up while one is in flight
  AfterRewrite,
  /// A window opened the session: runs when the inputs changed, or joins the run in flight
  Open,
  /// `bd` changed the repository: it touched `$GIT_COMMON_DIR/branch-deck/stamp` after a mutation, which
  /// `operations::registry_watch` saw; runs when the inputs changed, as a focus does, and as a focus only of a session
  /// that syncs of itself (a `brd sync` marks the worktree synced)
  Stamp,
}

/// How the request of a sync ended, when it did not fail
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum SyncOutcome {
  /// A run served the request and succeeded
  Synced,
  /// Nothing a sync reads changed since the last successful sync: no run
  Unchanged,
  /// A focus or a stamp of a session that no window shows, or of one that does not sync of itself (a worktree never
  /// synced): nothing ran
  Skipped,
}

/// The answer of a request of a sync: how it ended, and the version of the view after the last patch of the run that
/// served it. The patch and the answer travel apart, so a window whose view is older waits for the patch that brings
/// it to `version`
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct SyncAnswer {
  pub outcome: SyncOutcome,
  pub version: Version,
}

/// The answer of a command whose result the session of its repository applied to the table (a push): its own outcome,
/// and the version of the view after the patch of that change, which a window waits for as it waits for the last patch
/// of a sync (`SyncAnswer`); `None` when no session of the repository is open (no window shows it). A command with no
/// outcome of its own (the deletion of an archived or unapplied branch) answers the version alone
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct ViewAnswer<T> {
  pub outcome: T,
  pub version: Option<Version>,
}

impl<T> ViewAnswer<T> {
  /// The answer with the outcome `convert` makes of this one's, at the same version
  ///
  /// # Errors
  /// What `convert` failed with
  pub fn try_map<U, E>(self, convert: impl FnOnce(T) -> Result<U, E>) -> Result<ViewAnswer<U>, E> {
    Ok(ViewAnswer {
      outcome: convert(self.outcome)?,
      version: self.version,
    })
  }
}

/// What the start of the app hands the page of the main window before it subscribes (`window.__BD_MODEL__`,
/// `src-tauri/src/warm_start.rs`): the project the view is of and the seed of its session, the view of the frame an
/// earlier run saved
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct CachedModel {
  pub repository_path: String,
  pub view: RepositoryView,
}

/// What a window subscribes to the session of a repository with (`subscribe_view`): the version of the view it holds
/// already, the seed the start of the app injected (`window.__BD_MODEL__`), null for none
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct SubscribeViewParams {
  pub repository_path: String,
  #[serde(default)]
  pub have: Option<Version>,
}

/// A window's subscription to the patches of a session: its id (`unsubscribe_view`) and what brings the window to the
/// view at the subscription, which the first patch on the channel follows: the view (`view`), the patch from the seed
/// it holds (`catch_up`), or neither when it holds that view already. A patch may reach the window before this answer:
/// the window keeps it until it has the answer
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct ViewSubscription {
  pub id: u32,
  pub view: Option<RepositoryView>,
  pub catch_up: Option<ViewPatch>,
}

/// Whether a sync runs, and what it does
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SyncState {
  #[default]
  Idle,
  Running {
    step: SyncStep,
  },
  /// The last sync failed; the table is the one of the sync before
  Failed {
    error: ApiError,
  },
  /// Git refused the last sync before it built anything: a rebase, merge, cherry-pick or revert in progress
  /// (`operation_in_progress`), a detached HEAD (`detached_head`), a checked out branch under the prefix
  /// (`managed_branch`), or commits ahead of the baseline that do not build on it (`unrelated_history`: the baseline is
  /// a history unrelated to HEAD, or an unrelated one was merged in). Nothing failed; the table is the one of the sync
  /// before, and the next sync starts once git finished, the user checked out their branch or a fetch moved the
  /// baseline (a focus sees the change)
  Deferred {
    error: ApiError,
  },
}

/// The step of a running sync, as its events tell it
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum SyncStep {
  /// The commits ahead of the baseline are read and grouped
  Grouping,
  /// The branches are grouped and are being built
  Building,
  /// The branches and the stack branches are built; the detection of the archived branches or the update check still
  /// runs (both run beside the build, and no event says which one is left)
  Detection,
}

/// The snapshot of the view of a session: the branch table, what the robots land, landed and hold of it, the facts of
/// the remote services and their news
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct RepositoryView {
  pub version: Version,
  /// The table is the frame an earlier run of the app saved, seeded when the session opened, until the first sync of
  /// this process commits: its rows show, a remote action waits for that sync (`ActionBlocker::Cached`), no robot needs
  /// the user
  pub cached: bool,
  /// The session syncs of itself (`Actor::synced` of repository-model): its worktree was synced before under its prefix,
  /// by the app or by `brd` (`SessionHost::synced_before`), or a sync of this session committed its table. It syncs then
  /// as it opens and as a window watches it anew; while it is false the first sync is the user's, which the Ready to Sync
  /// card asks for
  pub synced: bool,
  pub sync: SyncState,
  pub header: TableHeader,
  /// The names of the branches in the order of the table, as the sync grouped them (newest first); the rows of each
  /// section are this order split by the section of each branch (`BranchStructure::section`), which the view sends
  /// once, never a second list of the same names
  pub order: Vec<String>,
  pub branches: BTreeMap<String, BranchView>,
  /// The stack branches the last sync reported, by the root of their stack
  pub stacks: BTreeMap<String, StackBranchUpdate>,
  /// What the pushes of each branch send, as the rules order them over the table and the holds of the robots
  /// (`domain_policy::push`); a branch whose pushes send it alone is not listed
  pub pushes: BTreeMap<String, BranchPush>,
  /// The open pull request of each subject (a branch, `stack:<root>` the whole stack) as the rules read it: where it
  /// goes, a draft, the code owners Request Review… offers (`domain_policy::pull_request`, `domain_policy::review`); a
  /// subject without an open pull request is not listed
  pub open_pull_requests: BTreeMap<String, PullRequestView>,
  /// What a Safe Push and a Dry Run of each subject (a branch, `stack:<root>` the whole stack) do now and what stands in
  /// their way, the decisions of their default intents (`domain_policy::land::decide`); none before the Patronus view
  pub lands: BTreeMap<String, LandDecisions>,
  /// What landed each subject (a branch, `stack:<root>` the whole stack), as `domain_policy::landed::landed_state`
  /// decides it over the landing report, the Patronus view and the pull requests: the fetched baseline, merged Safe
  /// Pushes (also a part of it), its pull request merged with its commits; a subject nothing landed is not listed
  pub landed_states: BTreeMap<String, Landed>,
  /// The next step and the node of each subject (a branch, `stack:<root>` the whole stack of a root that forks), as
  /// `domain_policy::next_step` and `domain_policy::landing_node` decide them over the table and the facts; none before
  /// the first sync
  pub next_steps: BTreeMap<String, NextStepView>,
  /// The actions of each subject (a branch, `stack:<root>` the whole stack of a root, `robot:<id>` a robot of the user)
  /// and whether each can run now, as `domain_policy::actions` decides them over the table, its next steps and the facts;
  /// none before the first sync
  pub actions: BTreeMap<String, Vec<ActionState>>,
  /// The subjects (a branch, `stack:<root>` the whole stack) whose robot needs the user, as `domain_policy::attention`
  /// decides it over the rows as they are and the robots: it failed on the subject as it is and nothing else holds the
  /// subject. The landing overview, Attention and the Dock badge count them; none before the first sync
  pub attention: BTreeMap<String, RobotAttention>,
  /// How long each running robot of the user usually runs, by robot id, as `domain_policy::robot_estimate` decides it
  /// over the robots the session lists and the history of the repository's finished robots: the time left of its row,
  /// its line and the Dock count down from it; a robot without one (no robot like it finished) is not listed
  #[serde(default)]
  pub robot_estimates: BTreeMap<String, RobotEstimate>,
  /// The branches that are layers of a stack of GitHub on a route without Patronus, by name, as
  /// `domain_policy::github_stack::chain_of` decides them over the table, what landed and the listing: the pull request
  /// of each goes into the branch of the one below it (docs/design/github-stacks.md); none on a route of Patronus
  #[serde(default)]
  pub github_layers: BTreeMap<String, GitHubLayer>,
  /// The reviewer groups of each pull request a review window shows by `pull:<number>`, as
  /// `domain_policy::reviewer_groups` reads them of the readiness of the request (`request:<number>`): the groups that
  /// need an approval, which of them the user can approve for and which have theirs. A pull request without an answer of
  /// Patronus, or whose changes need no approval, is not listed
  #[serde(default)]
  pub review_groups: BTreeMap<String, Vec<ReviewerGroupView>>,
  /// What an approval of each pull request to review counts for by `pull:<number>`, as `domain_policy::approval_landing`
  /// decides it of its base and the target Patronus pushes into: none where Patronus doesn't merge, before the target is
  /// known, and for an own pull request
  #[serde(default)]
  pub approval_landing: BTreeMap<String, ApprovalLanding>,
  /// Approve N Pull Requests of each stack a review window shows by `review-stack:<top>`, as
  /// `domain_policy::stack_approval` decides it over the heads the fetch of the window brought and the user's approvals:
  /// the layers it approves and those approved already; whether it can run is the action of `review-stack:<top>` in
  /// `actions`, the one action of the stack. A stack no window fetched is not listed
  #[serde(default)]
  pub review_stacks: BTreeMap<String, ReviewStackApproval>,
  /// The operations of the remote that run or wait in the session, by id, as `operations::registry` admitted them
  pub operations: BTreeMap<OperationId, RunningOperation>,
  /// The rewrite of this process whose Undo the session offers, by the operation its outcome named (`Outcome::undo`):
  /// the last one that had one, while HEAD is still the head it left, as the rewrites of this process and the syncs
  /// after it saw HEAD; none once HEAD moved (another rewrite or an undo, a commit, an update, a rewrite of `bd`) and
  /// before the first. The toast and the Activity entry of a rewrite offer its Undo while it is this one
  pub undo: Option<OperationId>,
  /// When the check of a focus last found the inputs as the last sync read them (Unix seconds, `SessionHost::unix_now`):
  /// it answered `unchanged`, so the branches are as current as a sync would make them, which every window of the
  /// session says ("Checked just now"); `None` before such a check and once a run ended after it (it read the inputs
  /// anew)
  pub inputs_checked_at: Option<u32>,
  pub sections: TableSections,
  /// Every open pull request of the repository the user takes part in beside the requests by name, by section, as
  /// `domain_policy::reviews` orders them over the review requests and the table
  pub reviews: ReviewsView,
  /// What the robots of Patronus land, landed and hold of the table, as the session derives it
  pub patronus: PatronusPart,
  /// The route of the repository into master with its gate (`domain_policy::landing_route::route`), over what its last
  /// grouping read of git, the facts of GitHub the session holds and the refusal of the server of its last push into
  /// the target
  pub route: LandingRoute,
  /// The units of the landing plan, by name (the branch, or the root of the stack): a part of their own, keyed, so the
  /// node of one that changes sends that unit alone; the page lists them in the order of the rows
  #[serde(default)]
  pub landing_units: BTreeMap<String, LandingUnit>,
  /// The landing plan of the table (`domain_policy::landing_plan`) without its units (`landing_units`): the edges
  /// between them, the waves and the offers to land two in one robot with their price
  #[serde(default)]
  pub landing_plan: LandingPlan,
  /// What the remote services answered, beside the table
  pub facts: FactsView,
  /// The last news of the session (at most `NEWS_KEPT`), oldest first: a window tells each once, by its id, and none
  /// that its first view of their numbering (`news_line`) had already
  pub news: Vec<News>,
  /// The numbering of the ids of `news`: the epoch of the open it began at. A session opened anew in place
  /// (`Actor::reopened`: the slot of a lease pool leased again) numbers on under the line of the open before it, so a
  /// window that held a view of that line tells every news past the last one it told, its view read anew in any epoch;
  /// another session numbers under another line, whose news a window took as told at its first view of the line
  #[serde(default)]
  pub news_line: u32,
}

/// A branch as a layer of a stack of GitHub (`RepositoryView::github_layers`)
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct GitHubLayer {
  /// The branches of the stack of GitHub, bottom first, this one among them
  pub chain: Vec<String>,
  /// The branch below it, whose branch its pull request goes into; `None` for the bottom, whose pull request goes into
  /// the target
  pub parent: Option<String>,
  /// The branches below it without an open pull request, bottom first: the creation of its pull request creates theirs
  /// too, as a stack of GitHub has a pull request on every layer
  pub creates: Vec<String>,
}

/// A reviewer group a pull request to review needs (`RepositoryView::review_groups`)
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct ReviewerGroupView {
  /// e.g. "Editor Release Team"
  pub name: String,
  /// The changed paths the group owes the review of, sorted; empty when it reviews every change (`branch_wide`) or
  /// nobody tells its paths
  pub paths: Vec<String>,
  /// Any change of the pull request needs the group
  pub branch_wide: bool,
  /// The pull request has the approvals of the group
  pub approved: bool,
  /// The user is a member whose approval can count: the GitHub login of the app's sign-in is the group's; `None` while
  /// the sign-in names no login (signed out, or a token of `gh` or the environment), so nobody knows
  pub yours: Option<bool>,
}

/// What an approval of a pull request to review counts for where Patronus merges (`RepositoryView::approval_landing`,
/// `domain_policy::approval_landing`): Patronus counts the approvals of the one pull request a Safe Push starts from, into
/// its base, for all it lands
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum ApprovalLanding {
  /// It goes into the target: the Safe Push started from it counts the approval, for it alone
  OwnSafePush,
  /// It goes into `base`, not into `target` (a layer of a stack goes into the branch of the one below): no Safe Push into
  /// the target counts the approval until its base is the target. The approval stays with the pull request, not with its
  /// head; then its Safe Push counts it for all it lands, the layers below it not yet landed too
  OnceIntoTarget { base: String, target: String },
  /// A shown review (`domain_policy::shown::is_shown`): what it shows is in master already, and the review gates nothing;
  /// an approval counts for no Safe Push, it closes the review once every reviewer it asked approved
  Shown,
}

/// Approve N Pull Requests of a stack a review window shows (`RepositoryView::review_stacks`)
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct ReviewStackApproval {
  /// The layers it approves, the bottom first, each on the head the window shows
  pub approves: Vec<ReviewedLayer>,
  /// The layers the user approved on the head the window shows: skipped, never approved again
  pub approved: Vec<u32>,
}

/// The robot of a subject that needs the user (`RepositoryView::attention`)
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct RobotAttention {
  /// The robot of the subject's row (`robotId` of the Patronus view), by id
  pub robot_id: String,
}

/// How many news a view keeps, for a window that lost a patch and asks a snapshot
pub const NEWS_KEPT: usize = 32;

/// The Patronus view of the session (`repository_model::facts::derive_patronus`, the rule `bd` reads too): the robot of
/// each branch and whole stack and what the robots land, landed and hold of the table of the last sync, on the remote
/// branches as the session knows them (a push moves them), with the landing needs of each branch
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct PatronusPart {
  /// How the view stands: `Loading` until Patronus answered once and the view of that answer is derived, `Stale` while
  /// the view of newer robots, a newer table or a push is derived (nothing waits for it), `Unavailable` when the
  /// derivation failed without an earlier view, `Stale` with the reason when it failed after one
  pub state: FactState,
  /// How the landing needs of `view` stand: `Loading` while they are computed for the table and what the view names
  /// landed (the needs of a branch are `unknown` meanwhile), `Fresh` once they are, `Unavailable` when the computation
  /// failed for them; `Stale` while the needs of tips that moved or of a moved baseline are computed, the answer before
  /// standing for each branch it still answers (the others `unknown`): the steps keep it, a start waits for the fresh
  /// needs
  pub landing_needs: FactState,
  pub view: PatronusView,
}

/// The facts of the remote services a session keeps, each with how it stands (docs/design/rust-domain-authority.md,
/// "Факты")
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct FactsView {
  pub robots: RobotsView,
  pub pull_requests: PullRequestsView,
  /// By branch, the rules of the bases of the open pull requests someone approved: what a push of new commits does to
  /// the approvals; a base the session has not read yet has none
  pub rules: BTreeMap<String, Fact<BranchRules>>,
  /// The merge profiles of the target the baseline pushes to (`targetBranch`), without the default of the last robot
  /// (the page's until the policy moves into Rust): `Unknown` until a start or its popover asks for them
  pub profiles: Fact<PatronusStartOptions>,
  /// By subject (a branch, `stack:<root>`), the code-owner review a Safe Push would meet: `Loading` until its first
  /// answer, `Stale` while it is asked again for other inputs (another tip, start or reviews, Check Approvals Again),
  /// `Unavailable` when it can't be asked (Patronus not available, a read that failed); a subject nothing asked has none
  pub readiness: BTreeMap<String, Fact<SubjectReadiness>>,
  /// By robot id, the details of the robots a window shows them of (`Demand::robot_details`: the robot popover, a row of
  /// the landing overview, a toast that names the failed checks): the checks, the problems, the merge profile and, of a
  /// running robot, the estimate of the CI; `Loading` until the first answer, read again when the robot's status
  /// changes and every `RUNNING_DETAILS_REFRESH` while it runs; a robot no window demands any more has none
  pub robot_details: BTreeMap<String, Fact<PatronusRobotDetails>>,
  pub review_requests: ReviewRequestsView,
  /// What the waiting requests of `review_requests` leave to read, read ahead; no frame keeps it
  pub review_readings: ReviewReadingsView,
  /// The sign-ins of the app's accounts and where their tokens come from (`remote_facts::sign_in`): one status of the
  /// app, which every session reads by its rule (`domain_policy::refresh::auth_due`)
  pub auth: Fact<AuthStatus>,
}

/// The pull requests of others that wait for the user's review ("Your Turn"), as the session listed them: the
/// availability of the last answer with how the listing stands (`head`: `Loading` until the first answer; `Fresh` while
/// GitHub lists them, and for a repository not on GitHub; `Stale` with the reason when GitHub failed for a while after a
/// listing, whose requests stay; `Unavailable` when none stands: a failure before any listing, no token, a token GitHub
/// rejects, no access), the requests waiting the longest first, how many wait in all, and when GitHub gave them
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct ReviewRequestsView {
  pub head: Fact<PullRequestAvailability>,
  /// Waiting the longest first, then by number; those of the last listing, kept through a failure, none without a token
  /// GitHub accepts or off GitHub
  pub requests: Vec<ReviewRequest>,
  /// The rows of `requests` in their order: a chain of requests each into the branch of the one below is one stack
  /// (`domain_policy::review_request_chains`), at the place of its layer that waits the longest
  pub rows: Vec<RequestRow>,
  /// All that wait, also beyond the 50 GitHub returns
  pub total_count: u32,
  /// Unix seconds of the last answer with the requests, 0 = never: how old the rows are after a failure
  pub checked_at: u32,
}

/// What the waiting requests leave to read as the session read them ahead (openspec/specs/repository/review-requests/spec.md,
/// "Read ahead"; `domain_policy::range_reading::request_readings`): each request being read or read at the head and
/// the base its listing names, in the order of the requests, and each stack of the rows with a layer being read or every
/// layer read; a request the read ahead could not read, or of a repository that reads no review plans, has none
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct ReviewReadingsView {
  pub requests: Vec<RequestReading>,
  pub stacks: Vec<StackRowReading>,
}

/// Reviews (openspec/specs/repository/reviews/spec.md) as the session derives it: how the rest of Reviews beside the requests by
/// name stands (`head`: `Unknown` while no window shows the view and nothing was read, `Loading` until its first answer,
/// then as the review requests), its sections in their order, the empty ones left out, each pull request in the first
/// section that has it, and when GitHub gave them
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct ReviewsView {
  pub head: Fact<PullRequestAvailability>,
  pub sections: Vec<ReviewSection>,
  /// Unix seconds of the last answer with them, 0 = never
  pub checked_at: u32,
  /// The searches of the closed pull requests by the words the windows filter by (`Demand::reviews_searches`), each
  /// words the session searches by; none for words it doesn't search by (too short)
  pub closed_searches: Vec<ClosedSearchView>,
}

/// The closed pull requests the user takes part in whose titles have `words` (`Demand::reviews_searches`), as GitHub
/// found them: the reviewed and the user's own, the newest closed first, none that a section of Reviews shows
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct ClosedSearchView {
  pub words: String,
  pub state: ClosedSearchState,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum ClosedSearchState {
  /// No answer for the words yet
  Searching,
  /// `total_count`: how many GitHub matched, also beyond the entries it returned
  Found { total_count: u32, entries: Vec<ReviewEntry> },
  /// GitHub could not be asked: the state of the view says why
  Failed,
}

/// A section of Reviews after the requests by name (Your Turn's rows lead it)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum ReviewSectionKind {
  /// Added by link
  Linked,
  /// Requested from the user's teams
  Team,
  /// Reviewed by the user
  Reviewed,
  /// The user's own pull requests
  Authored,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct ReviewSection {
  pub kind: ReviewSectionKind,
  pub entries: Vec<ReviewEntry>,
  /// How many match the search of the section, also beyond the 50 GitHub returns; the entries of a linked section
  pub total_count: u32,
  /// The pull requests of the section whose move is the user's, in its order (`domain_policy::reviews::is_users_move`)
  pub moves: Vec<u32>,
}

/// The review readiness of a subject as Patronus answered it, with what it was asked for: the tip, the start and the
/// reviews of the pull request of the start (`ask.branch_name` is the subject)
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct SubjectReadiness {
  pub ask: ReviewReadinessBranch,
  /// What Patronus answered; null when it didn't
  pub requirement: Option<PatronusReviewRequirement>,
  pub readiness: ReviewReadiness,
}

/// The GitHub pull requests of the virtual branches and the whole stacks, as the session listed them and the app's
/// writes left them: the availability of the last answer with how the listing stands (`head`: `Loading` until the first
/// answer; `Fresh` while GitHub lists them, and for a repository not on GitHub; `Stale` with the reason when GitHub
/// failed for a while after a listing, which stays; `Unavailable` when no listing stands: a failure before any, or
/// GitHub refused the token), the pull requests by branch and by the root of the stack. A failed listing is never an
/// empty one: without a standing listing no pull request of a branch is known
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct PullRequestsView {
  pub head: Fact<PullRequestAvailability>,
  /// `owner/name` of the GitHub repository of the listing that stands; `None` without one
  pub repository: Option<String>,
  /// What the token may do in that repository, as the listing named it; `None` without one or when GitHub named none:
  /// never "no access"
  pub viewer_permission: Option<ViewerPermission>,
  /// The merge methods that repository allows, as the listing named them; `None` without one
  #[serde(default)]
  pub merge_methods: Option<MergeMethods>,
  /// By virtual branch name (without the `{prefix}/virtual/` namespace)
  pub pull_requests: BTreeMap<String, PullRequest>,
  /// By the root of the stack whose stack branch (`{prefix}/stack/<root>`) is the head; never a branch's
  pub stack_pull_requests: BTreeMap<String, PullRequest>,
  /// Whether the repository of the listing that stands can have stacks of GitHub (`PullRequestsResult::github_stacks`);
  /// false without one
  #[serde(default)]
  pub github_stacks: bool,
  /// The open shown reviews of the user, by the virtual branch they review (`PullRequestsResult::shown_reviews`): a
  /// branch keeps its review after it landed and left the table
  #[serde(default)]
  pub shown_reviews: BTreeMap<String, crate::pull_request::ShownReview>,
}

/// The user's robots of Patronus in the repository, as the session listed and polled them: what Patronus said of the
/// repository and how the fact stands (`head`: `Loading` until the first answer, `Stale` with the robots of an earlier
/// answer after a failure, `Unavailable` after a failure without one), the robots by id, and what the session asked of
/// them after its answers: which running ones a failed required check dooms, why the failed robots of the table failed
/// (their problems, and whether for missing approvals)
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct RobotsView {
  pub head: Fact<RobotsHead>,
  pub robots: BTreeMap<String, PatronusRobot>,
  /// The running robots a failed required check dooms (Patronus' warning `robot_is_failing`), by id, sorted
  pub failing: Vec<String>,
  /// By id, the failed robots of the table whose problems were read: whether they failed for missing code-owner
  /// approvals
  pub needs_review: BTreeMap<String, bool>,
  /// By id, the failed robots of the table whose problems were read (those of `needs_review`): their problems of
  /// severity error, why each failed, which its card shows as it opens, before the details of the robot come
  pub problems: BTreeMap<String, Vec<PatronusProblem>>,
  /// By id, the failed robots of the table whose problems Patronus didn't give, with why
  pub problems_failed: BTreeMap<String, String>,
  /// By id, the running robots whose checks were read, each with its checks whose finished attempts all failed
  /// (openspec/specs/branch/patronus/spec.md, "Failing"), empty when none; asked with each poll while they run
  #[serde(default)]
  pub failing_checks: BTreeMap<String, Vec<crate::robot_failure::FailingCheck>>,
}

/// What a news tells, as a client of the backend claims it before it tells it (`claim_news`,
/// `x-branch-deck/claimNews`; openspec/specs/repository/backend-protocol/spec.md, "Events: A news is told once by the
/// backend"): the same in every session of a repository, unlike the id of the news, which each session counts from 1
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum NewsClaim {
  /// The failure of the robot `robotId` (`NewsEvent::RobotFailed`)
  RobotFailed {
    #[serde(rename = "robotId")]
    robot_id: String,
  },
}

/// A transition the session saw in the answers of a remote service, which a window tells once (a toast, an OS
/// notification); `id` grows by one per news of a session
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct News {
  pub id: u32,
  pub event: NewsEvent,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum NewsEvent {
  /// A robot known running or canceling succeeded and pushed (not a dry run): it merged what it tested. Told once the
  /// Patronus view of the robots it merged in stands, with the open pull requests of the branches it landed whole besides
  /// its own (`closes`, `domain_policy::landed::pull_requests_to_close`), which the app closes
  RobotMerged {
    #[serde(rename = "robotId")]
    robot_id: String,
    closes: Vec<LandedPullRequest>,
    /// The branches it landed, root first, of those the view knows as the table has them now (a view of another table
    /// says nothing of a branch whose commits changed since): what its toast names
    landed: Vec<String>,
  },
  /// A landing without a robot landed branches whose open pull requests hold nothing more (`closes`,
  /// `domain_policy::landed::pull_requests_to_close`), which the app closes (`CloseLandedPullRequests` of
  /// `LandingKey::Told` with `landing`): a push of this session into the target, told as it ended; the fetched
  /// baseline that has every commit of branches of the table; a pull request GitHub merged with the commits of its
  /// branch. Each pull request is told once
  Landed { landing: String, closes: Vec<LandedPullRequest> },
  /// A robot known running or canceling failed, told once why is known: for missing code-owner approvals
  /// (`needsReview`), or not; null when the session doesn't read its problems (a robot of no branch of the table) or
  /// Patronus didn't give them
  RobotFailed {
    #[serde(rename = "robotId")]
    robot_id: String,
    #[serde(rename = "needsReview")]
    needs_review: Option<bool>,
  },
  /// Pull requests of others asked the user for a review since the last listing (`numbers`, of the requests of
  /// `FactsView::review_requests`): a request whose number and request time the listing before lacked, a re-request
  /// too; never one back to the user after their answer, and nothing in the first listing of a session a window
  /// watches anew
  ReviewRequested { numbers: Vec<u32> },
  /// The approvals of a subject that waited for them arrived (`domain_policy::news::approval_news`): whose
  /// approval counts now in the groups that waited (none named: the code owners), in the pull request of its start
  ApprovalsArrived {
    subject: String,
    #[serde(rename = "pullRequest")]
    pull_request: u32,
    approvers: Vec<Person>,
    groups: Vec<String>,
  },
  /// Someone else pushed to the remote branch of `branch`, which the session fetched when its pull request showed the
  /// new head (`moved_remote`): `count` commits of others (`others_behind`) the branch lacks at the remote tip `tip`, by
  /// `authors` (newest first, each once). Told once per tip
  RemoteCommits { branch: String, tip: String, count: u32, authors: Vec<String> },
  /// GitHub merged the pull request `number` of `subject` (a branch, `stack:<root>`) into `into` by its auto-merge, which
  /// the session knew enabled on it open (`domain_policy::news::auto_merged`): no update follows by itself, the page
  /// offers Update Project
  AutoMerged { number: u32, subject: String, into: String },
  /// A review bot asks for a person to read the open pull request `number` of `subject` (a branch, `stack:<root>`), in
  /// its comment `url` (`domain_policy::news::person_asked`): told once per comment
  PersonAsked { number: u32, subject: String, by: String, url: String },
  /// The app started the Safe Push of `subject` (a branch, `stack:<root>`) from the comment of its marked pull request
  /// `number` by a new approval of its head (`operations::armed`); `by` the reviewer whose approval it was, when the
  /// listing names one
  ArmedStarted { number: u32, url: String, subject: String, by: Option<String> },
  /// The Safe Push of `branch` merged while its shown review `number` is a draft (`domain_policy::shown::shown_news`):
  /// the app opens it (`Intent::OpenShownReview`), its head on what the robot landed, its reviewers asked
  ShownReviewLanded { branch: String, number: u32 },
  /// Every reviewer the shown review `number` of `branch` asked approved it: the app closes it
  /// (`Intent::CloseShownReview`) and deletes its refs
  ShownReviewApproved { branch: String, number: u32 },
  /// The Safe Push `robot_id` of a fix of `branch` merged after its shown review `number` opened: the app extends the
  /// review (`Intent::ExtendShownReview`), the fix on its head, its reviewers asked again
  ShownReviewFixLanded {
    branch: String,
    number: u32,
    #[serde(rename = "robotId")]
    robot_id: String,
  },
  /// The shown review `number` of `branch` was closed elsewhere (on GitHub) an hour ago or more, and the remote still has
  /// a branch of it at the tip of its pull request, while no open shown review of the branch is listed
  /// (`domain_policy::shown::closed_elsewhere`): the app deletes them (`Intent::DeleteClosedShownReview`)
  ShownReviewClosedElsewhere { branch: String, number: u32 },
}

/// What the last answer of Patronus said of the repository
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct RobotsHead {
  /// Whether Patronus lands the repository, the Safe Push CLI logged in, Patronus answering
  pub availability: PatronusAvailability,
  /// `owner/name` of the GitHub repository the branches are mirrored to, as the last list named it
  /// (`PatronusRobotsResult::github_repository`)
  pub github_repository: Option<String>,
}

/// Whether this repository is the primary or one of its companions
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum LinkRole {
  Primary,
  Companion,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct RepositoryLink {
  /// The directory name of the linked repository
  pub name: String,
  /// Its main worktree path
  pub path: String,
  /// Whether this is the primary or one of its companions
  pub role: LinkRole,
  /// Why it can not be read; `None` when the path is a Git repository
  pub problem: Option<String>,
}

/// What the table as a whole was grouped and checked with
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct TableHeader {
  /// The prefix the session names the branches with (`branchdeck.branchPrefix`, the app's prefix), as it was opened
  /// with: the page names the virtual branches by it before any sync
  pub prefix: String,
  /// The baseline the sync compared with (`origin/master`); empty before the first grouping
  pub baseline_branch: String,
  /// Issue key -> branch name: the issue groups the commits were grouped with
  pub issue_groups: BTreeMap<String, String>,
  /// Child -> parent: the stack parents the branches were placed with
  pub stack_parents: BTreeMap<String, String>,
  /// Branch -> note: the parked branches
  pub parked: BTreeMap<String, String>,
  /// Branch -> what the user declared lands before it, the names space-separated (`refs/branch-deck/needs`)
  #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub needs: BTreeMap<String, String>,
  /// Repositories related to this one, as the last grouping read them
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub companions: Vec<RepositoryLink>,
  /// The issue links of the IntelliJ IDEA configuration, the last a sync found
  pub issue_navigation_config: Option<IssueNavigationConfig>,
  /// The branch Patronus pushes into and a pull request goes into, the branch the baseline tracks on origin or on the
  /// remote of the GitHub repository of the branches; none before the first grouping and for a baseline without one
  pub target_branch: Option<String>,
  /// The commit HEAD pointed at when the commits were grouped; empty before the first grouping
  pub head: String,
  /// The checked out branch whose commits were grouped (`main`); empty before the first grouping
  pub branch: String,
  /// The tips of the refs of Branch Deck the commits were grouped with
  pub store_tips: StoreTips,
  /// What the route into master is decided on of git (`branchdeck.landing`, where the remotes push), as the last
  /// grouping read it
  pub landing: LandingRemote,
  /// The review windows show the review plan (`branchdeck.reviewExperimental`), as the last grouping read it: the main
  /// window passes it to the review of a branch it opens
  pub review_experimental: bool,
}

impl TableHeader {
  /// What a rewrite asked on this table names it by (`RewriteIntent`): HEAD and the store tips of the grouping
  #[must_use]
  pub fn witness(&self) -> TableWitness {
    TableWitness {
      head: self.head.clone(),
      store_tips: self.store_tips.clone(),
      epoch: None,
    }
  }
}

/// The commits of the refs of Branch Deck that a grouping reads and the rewrites write
/// (`refs/branch-deck/issue-groups`, `stack-parents`, `parked`); `None` for a ref that does not exist
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct StoreTips {
  pub issue_groups: Option<String>,
  pub stack_parents: Option<String>,
  pub parked: Option<String>,
}

/// The check of the checked out branch against the last fetched baseline
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct BaselineStatus {
  pub baseline_branch: String,
  /// `None` for a local baseline, which has nothing to update from
  pub update: Option<UpdateCheck>,
  /// Why the check failed, e.g. a rebase in progress
  pub check_error: Option<String>,
}

/// A branch of the table, in the parts that change for different reasons
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct BranchView {
  pub head: BranchHead,
  /// Newest first, as the sync grouped them; they change only with a grouping
  pub commits: Vec<Commit>,
  pub sync: BranchSync,
  /// What the sync made of each commit, in the order of `commits`
  pub copies: Vec<CommitSync>,
  pub remote: BranchRemote,
  /// Where the branch is among the others: its stack and whether it is parked; it changes only with a grouping (and,
  /// of the root of a whole stack, with its stack branch)
  pub structure: BranchStructure,
}

/// Where a branch is among the branches of the table, as the rules of `domain_policy::stack` and `domain_policy::parked`
/// decide it for the app and `bd` alike (`repository_model::derive`)
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase", default)]
pub struct BranchStructure {
  /// The branch of the table it stacks on, its declared parent; absent for a root or a parent the table lacks
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub parent: Option<String>,
  /// The branches stacked directly on it, in the order of the table
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub children: Vec<String>,
  /// The branches it is built on, root first: the chain of its effective bases among the branches of the table
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub ancestors: Vec<String>,
  /// The branches stacked on it, directly or further down, each after its parent
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub descendants: Vec<String>,
  /// The main line of its stack below it: at each fork the child with the longest chain (lane 0 of the stack graph),
  /// empty when nothing is stacked on it. A Safe Push of its last branch lands the branch and the line in one robot
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub main_line: Vec<String>,
  /// Why it stays local: its own line of the parked branches, or a parked branch it is built on; absent otherwise
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub parked: Option<Parked>,
  /// Of the root of a stack that forks: the first member of its stack branch that is parked, which keeps the stack
  /// branch local; absent otherwise
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub stack_parked: Option<ParkedMember>,
  /// What the user declared lands before it (`brd need`), as it is written: Remove Need of its menu names each
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub needs: Vec<String>,
  /// Of the root of a stack: its whole stack, which one Safe Push lands (`domain_policy::stack::whole_stack_of`, by
  /// declared parent); absent for a branch alone and for a branch that heads no stack
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub whole_stack: Option<WholeStackView>,
  /// The table it is a row of, in the order of the table (`RepositoryView::order`); absent for the main one
  #[serde(default, skip_serializing_if = "BranchSection::is_main")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub section: BranchSection,
  /// The commits of it a move back takes into a branch, by id (`domain_policy::move_back::ways_back`): what Ungroup of
  /// it and the way back of a selection of its commits do. One with a prefix it does not list goes to the unassigned
  /// commits, one without a prefix it does not list has no way back; absent while none goes into a branch
  #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub ways_back: BTreeMap<String, WayBack>,
}

/// The branch a move back (Ungroup, the way back of a selection, a drop on the unassigned commits) takes a commit into
/// (`domain_policy::move_back::way_back`, openspec/specs/branch/move-commits/spec.md)
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct WayBack {
  /// The branch it goes to: the issue group of its key, else the issue branch of the key
  pub to: String,
  /// It leaves the issue group of its key for the issue branch of the key (it has no prefix); else its prefix goes
  pub leaves_issue_group: bool,
}

/// The whole stack of a root (openspec/specs/branch/whole-stack/spec.md): the stack branch of a stack that forks, or the last
/// branch of a straight chain, which carries every commit of it
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum WholeStackView {
  /// The stack forks: its stack branch `{prefix}/stack/<root>` lands it (what of it is left to land:
  /// `StackLanding::rest`); `not_built` why the sync did not build it, the stack lands in pieces then
  Forking {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "specta", specta(optional))]
    not_built: Option<Reason>,
  },
  /// A straight chain of two branches or more: `leaf`, its last branch that is not parked, lands it
  Chain { leaf: String },
}

/// Why a branch is parked (openspec/specs/branch/parked-branches/spec.md)
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct Parked {
  /// The note of its line, or of the line of `with`; empty without one
  pub note: String,
  /// The parked branch it is built on, whose commits it carries; `None` when its own line parks it
  pub with: Option<String>,
}

/// A member of a whole stack and why it is parked
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct ParkedMember {
  pub member: String,
  pub parked: Parked,
}

/// The table a branch is a row of: the main one, or the Parked card of the branches kept local
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum BranchSection {
  #[default]
  Main,
  Parked,
}

impl BranchSection {
  #[must_use]
  pub const fn is_main(&self) -> bool {
    matches!(self, Self::Main)
  }
}

/// What the pushes of a branch send besides the branch, root first, as `domain_policy::push::push_plan` orders them over
/// the table and the holds of the robots: the branch goes last in each, and an empty list sends it alone. A list absent
/// is the one of its structure, most of the time: the view sends only what differs (`RepositoryView::pushes`)
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct BranchPush {
  /// Push Stack: the branches it is built on that have work for the remote, root first, up to the nearest one a running
  /// Safe Push holds; one a merged Safe Push landed whole, or the fetched baseline has whole, is left out. Absent while
  /// it is every branch it is built on (`BranchStructure::ancestors`)
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub stack: Option<Vec<String>>,
  /// The push of the push button and of an action that needs the branch on the remote (a pull request, a review
  /// request): as `stack`, starting above the nearest branch whose push drops remote commits, which asks first in its
  /// row; absent while none of `stack` asks first (`stack` then). A Safe Push start pushes what its decision does (the
  /// `Push` effect, `domain_policy::push::start_push`)
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub action: Option<Vec<String>>,
  /// The push button pushes the stack, `action` and then the branch: the branch has work for the remote and asks nothing
  #[serde(default, skip_serializing_if = "std::ops::Not::not")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub button: bool,
  /// Push Rebased Branch, the push of the push button of a branch only rebuilt on a newer baseline since its push (its
  /// remote has it on an older one, `RemoteStatusUpdate::older_base`): the branches it is built on that have work or
  /// are on an older baseline too, root first, then the branch (`domain_policy::push::rebased_push`); absent for any
  /// other branch
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub rebased: Option<Vec<String>>,
  /// Push with Children; absent for a branch nothing but parked branches is stacked on
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub children: Option<ChildrenPush>,
  /// Push Up to Here of the commits of the branch the remote lacks; absent while every one of them offers it, it sends
  /// the branches of Push Stack first (`stack`) and nothing stops it
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub up_to: Option<PushUpTo>,
  /// Why the push an action needs (`action`, then the branch: a pull request, a review request, the push a refused
  /// start offers) can't be made for the user, of the table as it is (`derive::action_push_of`): the branch stays local,
  /// a running Safe Push holds it, the last sync did not build it, its push drops remote commits, or a branch of its chain
  /// up to the nearest held one the sync did not build or whose push drops remote commits (`ActionPush::stop`)
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub action_blocker: Option<Reason>,
}

/// Push Up to Here of a branch (`domain_policy::push::up_to_push`): the branches it is built on that have work for the
/// remote go first, whole, root first, then the branch up to the commit, in one atomic push. A field absent is the
/// common answer, so most branches send none
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct PushUpTo {
  /// The copies of the commits of the branch that offer it, oldest first: of its own commits the remote lacks, those no
  /// merged Safe Push landed; absent while it is every one of them (`RemoteStatusUpdate::unpushed_commits`). The last
  /// commit the remote lacks pushes the whole branch
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub commits: Option<Vec<String>>,
  /// The branches it is built on that it pushes first, whole, root first; absent while they are those of Push Stack
  /// (`BranchPush::stack`)
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub ancestors: Option<Vec<String>>,
  /// Why it can't push now: the branch stays local, a Safe Push holds it, the sync did not build it, it was rewritten
  /// since its push, or a branch it is built on is held, not built or asks first
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub blocker: Option<Reason>,
}

/// What Push with Children of a branch sends, in one atomic push, parents first
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct ChildrenPush {
  /// The branch while it has work for the remote, then the branches stacked on it that have work, each after its
  /// parent: none parked, none a Safe Push holds or a merged one landed, none whose push drops remote commits. Absent
  /// while it is the branch and every branch stacked on it (`BranchStructure::descendants`)
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub order: Option<Vec<String>>,
  /// The branches stacked on it whose push drops remote commits they lack: left out, each asks first in its row
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub ask_first: Vec<String>,
  /// Of the root of a stack that forks: what the push does with the stack branch of the whole stack
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub stack_branch: Option<StackBranchAlong>,
  /// It pushes more than the branch itself: a branch stacked on it, or the stack branch along
  #[serde(default, skip_serializing_if = "std::ops::Not::not")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub offers: bool,
}

/// What Push with Children of the root of a stack that forks does with the stack branch of its whole stack
/// (`domain_policy::push::stack_branch_along`): `along` pushes it in the same atomic push, after the branches, so the
/// pull request of the whole stack follows them; any other kind leaves it as it is, and says why
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum StackBranchAlong {
  /// Built, on the remote or with its pull request open, its remote lacking commits of it
  Along,
  /// On the remote as it is
  UpToDate,
  /// Neither on the remote nor with an open pull request: the pull request or the Safe Push of the whole stack puts it
  /// there
  Unpublished,
  /// The sync did not build it: never pushed
  NotBuilt { reason: Reason },
  /// Its remote branch has commits it lacks: a push would drop them, as a child that asks first in its row
  DropsRemote,
  /// Its push is held (`StackLanding::hold`): a member is parked, every branch of the stack landed, its own robot runs,
  /// or the sync did not build it
  Held { reason: Reason },
}

/// What the grouping says of a branch; a field without a value is absent
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct BranchHead {
  pub name: String,
  pub latest_commit_time: u32,
  pub summary: String,
  /// The title of the branch's description (`brd describe`); `None` without one
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub description_title: Option<String>,
  /// `description_title` split at the issue key it starts with, which a row that shows the key leaves out
  /// (`sync_utils::issue_pattern::issue_lead`)
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub description_lead: Option<crate::commit::IssueLead>,
  /// The issue key the name starts with (`IJPL-1` of `IJPL-1` and of `IJPL-1-cache`), which the row shows in the name
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub name_issue_key: Option<String>,
  pub all_commits_have_issue_references: bool,
  /// Most frequent author email in this branch's commits
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub my_email: Option<String>,
  pub origin: BranchOrigin,
  /// The issue the branch belongs to
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub issue_key: Option<String>,
  /// Where the branch sits in its stack; `None` for a branch the sync did not place
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub stack: Option<BranchStack>,
}

/// What the sync made of a commit: its virtual copy; the fields are absent until the sync reported the commit
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct CommitSync {
  /// The virtual copy the sync wrote or kept
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub hash: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub status: Option<CommitSyncStatus>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub error: Option<BranchError>,
  /// The conflict of git that the copy resolved by words (`branchdeck.resolveByWords`)
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub resolved: Option<WordResolutionSummary>,
}

/// The status of a branch in the table: `Syncing` until the sync reports how it ended
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum BranchStatus {
  Syncing,
  Created,
  Updated,
  Unchanged,
  Error,
  MergeConflict,
  AnalyzingConflict,
  Blocked,
}

impl From<BranchSyncStatus> for BranchStatus {
  fn from(status: BranchSyncStatus) -> Self {
    match status {
      BranchSyncStatus::Created => Self::Created,
      BranchSyncStatus::Updated => Self::Updated,
      BranchSyncStatus::Unchanged => Self::Unchanged,
      BranchSyncStatus::Error => Self::Error,
      BranchSyncStatus::MergeConflict => Self::MergeConflict,
      BranchSyncStatus::AnalyzingConflict => Self::AnalyzingConflict,
      BranchSyncStatus::Blocked => Self::Blocked,
    }
  }
}

/// What the sync made of a branch
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct BranchSync {
  pub status: BranchStatus,
  /// The commits the sync reported while the branch was `Syncing` (the progress of its row)
  pub processed_count: u32,
  pub has_error: bool,
  /// The error of the branch or of its last failed commit
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub error_details: Option<BranchError>,
  /// Why a `Blocked` branch was not rebuilt (its parent can't be built on); `None` otherwise
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub blocked_reason: Option<String>,
}

impl BranchSync {
  /// The state of a branch the sync has not reported yet
  pub const SYNCING: Self = Self {
    status: BranchStatus::Syncing,
    processed_count: 0,
    has_error: false,
    error_details: None,
    blocked_reason: None,
  };
}

/// What the remote has of a branch
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct BranchRemote {
  /// The last remote status a sync computed; `None` until one did, kept while the branch is rebuilt
  pub status: Option<RemoteStatusUpdate>,
}

/// The sections below the branch table
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct TableSections {
  /// The commits no prefix and no issue key groups
  pub unassigned: Vec<Commit>,
  /// The fixups of the commits ahead of the baseline and their targets, as the sync that grouped them planned them
  /// (`SyncEvent::Fixups`): the badge of a row, the squash of a list, the target of a fixup
  pub fixups: AutosquashPlan,
  pub archived: ArchivedSection,
  /// The unapplied branches, newest first
  pub unapplied: Vec<UnappliedBranchInfo>,
  pub landed: LandedSection,
}

/// The archived branches: their names as the sync found them, the integration each detection reported, and the names
/// a finished run reported none of
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct ArchivedSection {
  /// In the order the sync reported them (the page sorts them by the integration date)
  pub names: Vec<String>,
  /// The branches a sync of this session archived and that are still archived, oldest mark first
  pub newly_archived: Vec<String>,
  /// The integration of the archived branches whose detection reported
  pub integration: BTreeMap<String, BranchIntegrationInfo>,
  /// The names, in their order, a finished run left without integration (its detection of them failed), set by the
  /// session as the run commits (`TableState::finish_sync`; a failed run restores the ones before it): the page shows
  /// them "Not checked" instead of waiting for a result; a later result takes the name out
  pub unchecked: Vec<String>,
}

/// The check of the checked out branch against the last fetched baseline and the commits that landed or are landing
/// with its update, which the sync reports together from the update check it runs beside its build
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct LandedSection {
  /// Whether the checked out branch can be updated onto the last fetched baseline; `None` until a sync reported it
  pub baseline: Option<BaselineStatus>,
  /// Local commits that the fetched baseline already has: the update drops them
  pub landing: Vec<LandedBranch>,
  /// Commits that landed with an update and that the user has not dismissed yet
  pub landed: Vec<LandedBranch>,
}

/// A part of a change that is absent when it did not change and `null` when it was cleared: a present value, `null`
/// included, is a change (`Some`), which the default of serde would read as no change
#[expect(clippy::option_option, reason = "the three states of a part of a change: absent, cleared, set")]
fn set_or_cleared<'de, D, T>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
  D: serde::Deserializer<'de>,
  T: Deserialize<'de>,
{
  Option::<T>::deserialize(deserializer).map(Some)
}

/// The change of a view from `base` to `next` (`next` is `base.next()`): the parts that differ from the ones sent last,
/// each whole. A window applies it only to the view at `base`
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct ViewPatch {
  pub base: Version,
  pub next: Version,
  pub changes: TableChanges,
}

/// The parts of a `RepositoryView` a patch replaces; a part absent is unchanged. The keyed parts (branches, stacks, the
/// integration of the archived branches) carry only the keys that changed and the keys removed
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct TableChanges {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub cached: Option<bool>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub synced: Option<bool>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub sync: Option<SyncState>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub header: Option<TableHeader>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub order: Option<Vec<String>>,
  /// The branches whose parts changed. A branch the view lacks comes with its head and its commits; without its sync
  /// part it is `BranchSync::SYNCING`, without its copies none of its commits is reported, without its remote part it
  /// has no remote status, without its structure it is a root of the main table with nothing stacked on it
  #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub branches: BTreeMap<String, BranchChange>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub removed_branches: Vec<String>,
  #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub stacks: BTreeMap<String, StackBranchUpdate>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub removed_stacks: Vec<String>,
  #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub pushes: BTreeMap<String, BranchPush>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub removed_pushes: Vec<String>,
  #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub open_pull_requests: BTreeMap<String, PullRequestView>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub removed_open_pull_requests: Vec<String>,
  #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub lands: BTreeMap<String, LandDecisions>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub removed_lands: Vec<String>,
  #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub landed_states: BTreeMap<String, Landed>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub removed_landed_states: Vec<String>,
  #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub next_steps: BTreeMap<String, NextStepView>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub removed_next_steps: Vec<String>,
  #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub actions: BTreeMap<String, Vec<ActionState>>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub removed_actions: Vec<String>,
  #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub attention: BTreeMap<String, RobotAttention>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub removed_attention: Vec<String>,
  #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub robot_estimates: BTreeMap<String, RobotEstimate>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub removed_robot_estimates: Vec<String>,
  #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub github_layers: BTreeMap<String, GitHubLayer>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub removed_github_layers: Vec<String>,
  #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub review_groups: BTreeMap<String, Vec<ReviewerGroupView>>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub removed_review_groups: Vec<String>,
  #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub approval_landing: BTreeMap<String, ApprovalLanding>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub removed_approval_landing: Vec<String>,
  #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub review_stacks: BTreeMap<String, ReviewStackApproval>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub removed_review_stacks: Vec<String>,
  #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub operations: BTreeMap<OperationId, RunningOperation>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub removed_operations: Vec<OperationId>,
  /// The rewrite whose Undo the session offers now, `null` for none; absent when it did not change
  #[serde(default, deserialize_with = "set_or_cleared", skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional, type = Option<OperationId>))]
  pub undo: Option<Option<OperationId>>,
  /// When the check of a focus last found the inputs unchanged, `null` since a run ended; absent when it did not change
  #[serde(default, deserialize_with = "set_or_cleared", skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional, type = Option<u32>))]
  pub inputs_checked_at: Option<Option<u32>>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub unassigned: Option<Vec<Commit>>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub fixups: Option<AutosquashPlan>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub archived: Option<ArchivedChanges>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub unapplied: Option<Vec<UnappliedBranchInfo>>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub landed: Option<LandedSection>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub reviews: Option<ReviewsView>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub patronus: Option<PatronusChange>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub route: Option<LandingRoute>,
  #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub landing_units: BTreeMap<String, LandingUnit>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub removed_landing_units: Vec<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub landing_plan: Option<LandingPlan>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub facts: Option<FactsChanges>,
  /// The news since the patch before, oldest first
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub news: Vec<News>,
}

/// What changed of the Patronus view: its states when they differ, the branches and the stacks whose facts changed
/// with the keys that went, the landings of the merged robots and the restarts of the robots when they differ
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct PatronusChange {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub state: Option<FactState>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub landing_needs: Option<FactState>,
  #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub branches: BTreeMap<String, BranchPatronus>,
  #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub stacks: BTreeMap<String, StackPatronus>,
  /// Only Rust's, never on the wire (`PatronusView::landed_by_robot`): what landed is Rust's answer of the table as it
  /// is (`landedStates`, the news of a merge)
  #[serde(skip)]
  pub landed_by_robot: Option<BTreeMap<String, Vec<RobotLandedBranch>>>,
  /// The restarts of the robots, whole, when they differ
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub restarts: Option<BTreeMap<String, RobotRestart>>,
  /// The branches and the stacks the view no longer lists
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub removed_branches: Vec<String>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub removed_stacks: Vec<String>,
}

/// The parts of the facts that changed
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct FactsChanges {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub robots: Option<RobotsChange>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub pull_requests: Option<PullRequestsChange>,
  /// All the rules, when one of them changed: a handful of bases
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub rules: Option<BTreeMap<String, Fact<BranchRules>>>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub profiles: Option<Fact<PatronusStartOptions>>,
  /// The readiness of the subjects that changed, and the subjects that went
  #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub readiness: BTreeMap<String, Fact<SubjectReadiness>>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub removed_readiness: Vec<String>,
  /// The details of the robots that changed, and the robots no window demands any more
  #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub robot_details: BTreeMap<String, Fact<PatronusRobotDetails>>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub removed_robot_details: Vec<String>,
  /// The whole part when it changed: at most 50 requests
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub review_requests: Option<ReviewRequestsView>,
  /// The whole part when it changed: a few entries per waiting request
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub review_readings: Option<ReviewReadingsView>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub auth: Option<Fact<AuthStatus>>,
}

/// What changed of the pull requests: the head when it differs, the pull requests that changed and the keys that went
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct PullRequestsChange {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub head: Option<Fact<PullRequestAvailability>>,
  /// With a head, the repository of the listing that stands and what the token may do there, which change only with
  /// an answer, and every answer changes the head; without a head they stay
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub repository: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub viewer_permission: Option<ViewerPermission>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub merge_methods: Option<MergeMethods>,
  #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub pull_requests: BTreeMap<String, PullRequest>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub removed_pull_requests: Vec<String>,
  #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub stack_pull_requests: BTreeMap<String, PullRequest>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub removed_stack_pull_requests: Vec<String>,
  #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub shown_reviews: BTreeMap<String, crate::pull_request::ShownReview>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub removed_shown_reviews: Vec<String>,
}

/// What changed of the robots: the head when it differs, the robots that changed and the ids that went
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct RobotsChange {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub head: Option<Fact<RobotsHead>>,
  #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub robots: BTreeMap<String, PatronusRobot>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub removed_robots: Vec<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub failing: Option<Vec<String>>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub needs_review: Option<BTreeMap<String, bool>>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub problems: Option<BTreeMap<String, Vec<PatronusProblem>>>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub problems_failed: Option<BTreeMap<String, String>>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub failing_checks: Option<BTreeMap<String, Vec<crate::robot_failure::FailingCheck>>>,
}

impl TableChanges {
  /// Nothing changed
  #[must_use]
  pub fn is_empty(&self) -> bool {
    self == &Self::default()
  }
}

/// The parts of one branch that changed
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct BranchChange {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub head: Option<BranchHead>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub commits: Option<Vec<Commit>>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub sync: Option<BranchSync>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub copies: Option<Vec<CommitSync>>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub remote: Option<BranchRemote>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub structure: Option<BranchStructure>,
}

/// The parts of the archived section that changed
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct ArchivedChanges {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub names: Option<Vec<String>>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub newly_archived: Option<Vec<String>>,
  #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub integration: BTreeMap<String, BranchIntegrationInfo>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub removed_integration: Vec<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub unchecked: Option<Vec<String>>,
}

#[cfg(test)]
#[path = "session_test.rs"]
mod session_test;
