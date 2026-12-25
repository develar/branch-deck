//! The next step of a subject and the node of its row, as Rust decides them for the app and `bd`
//! (openspec/specs/branch/next-step/spec.md, "The table"; openspec/specs/branch/branch-row/spec.md, "Tree"): `domain_policy::next_step`
//! answers `NextStep`, the first row of the table that matches, `domain_policy::landing_node` the `LandingNode`. Both
//! carry the facts their words need, never the words: the page words them (`src/presenters/`), `bd` in its own.

use crate::conflict::RegenerateFile;
use crate::error::ApiError;
use crate::landing::{Landed, LandingEdge, LandingFix, LandingRefusal, Subject};
use crate::patronus::MissingReviewGroup;
use crate::pull_request::{MergeMethod, PullRequestAvailability};
use crate::reason::Reason;
use crate::repository_view::{FixHold, HoldView, RobotOf, WholeStackRest};
use crate::session::{BranchStatus, Parked};
use serde::{Deserialize, Serialize};

/// A fact of the remote the next step decides on, in the order the step waits for them
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum StepFact {
  /// Whether Patronus lands the repository, its robots and the view of what they hold and land
  Patronus,
  /// The pull requests GitHub lists
  PullRequests,
  /// What the Safe Push of the branch needs of a branch outside what it lands (the landing needs of the view)
  LandingNeeds,
  /// Why the robot of the subject failed: for the approvals or not
  RobotProblems,
  /// The review readiness of the subject as it is
  Readiness,
  /// What the token may do in the repository a push into the target goes to (the gate of the route)
  Permission,
  /// The rules of the target a push goes into (the gate of the route)
  TargetRules,
  /// Whether GitHub can merge the open pull request now (`mergeStateStatus`), which it computes lazily
  MergeState,
}

/// Why a read the next step decides on failed: no start is decided on it
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum StepFailure {
  /// The Safe Push CLI is not logged in to Patronus
  NotLoggedIn,
  /// Patronus fails, and it never listed the robots of the repository
  PatronusError { message: String },
  /// The session couldn't derive what the robots hold and land, and no earlier view stands
  ViewFailed { reason: ApiError },
  /// Patronus didn't give why the robot of the subject failed (`message`)
  ProblemsFailed { message: String },
}

impl StepFailure {
  /// The fact whose read failed
  #[must_use]
  pub const fn fact(&self) -> StepFact {
    match self {
      Self::NotLoggedIn | Self::PatronusError { .. } | Self::ViewFailed { .. } => StepFact::Patronus,
      Self::ProblemsFailed { .. } => StepFact::RobotProblems,
    }
  }
}

/// What helps after a read failed: the step of row 0 instead of a start
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum StepHelp {
  /// The login of the Safe Push CLI, for a terminal
  CopyLoginCommand,
  /// Ask Patronus again
  RefreshPatronus,
}

/// The row of the table that decided the step (openspec/specs/branch/next-step/spec.md, "The table"); `NoSlot` a repository that
/// is off Patronus, which has no slot
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub enum StepRow {
  #[serde(rename = "noSlot")]
  NoSlot,
  #[serde(rename = "0")]
  Zero,
  #[serde(rename = "1")]
  One,
  #[serde(rename = "1′")]
  OnePrime,
  #[serde(rename = "1″")]
  OneDoublePrime,
  /// Its own robot runs, and its restart helps: it took an older commit (the subject changed since, its remote lacks the
  /// work) or a required check of it failed, so it will fail: "Restart Safe Push" cancels it first
  #[serde(rename = "1‴")]
  OneTriplePrime,
  #[serde(rename = "2")]
  Two,
  #[serde(rename = "3")]
  Three,
  #[serde(rename = "5")]
  Five,
  #[serde(rename = "5′")]
  FivePrime,
  #[serde(rename = "6")]
  Six,
  #[serde(rename = "7")]
  Seven,
  /// Rows 7, 10′ and 11 where every group whose approval is missing is one the user named
  /// (`branchdeck.autoSafePushGroups`) and no new approval of the head arrived: "Safe Push" opens the pull request (or
  /// takes the open one) and starts once it is approved (Safe Push When Approved)
  #[serde(rename = "7″")]
  SevenDoublePrime,
  #[serde(rename = "8")]
  Eight,
  #[serde(rename = "9")]
  Nine,
  /// A review bot asks for a person to read the open pull request (`PullRequest::bot_verdict`): Request Review…, the
  /// mark Safe Push When Approved kept
  #[serde(rename = "9″")]
  NineDoublePrime,
  #[serde(rename = "10")]
  Ten,
  #[serde(rename = "8′")]
  EightPrime,
  #[serde(rename = "10′")]
  TenPrime,
  /// The open pull request is marked Safe Push When Approved: the wait for a new approval of its head, which starts the
  /// Safe Push by itself
  #[serde(rename = "10″")]
  TenDoublePrime,
  #[serde(rename = "11")]
  Eleven,
  /// Row 11 while a running Safe Push lands a part of what its start lands (an ancestor; of a whole stack a branch of
  /// it): "Lands after auth", the Safe Push starts beside it once the user keeps it running
  #[serde(rename = "11′")]
  ElevenPrime,
  /// The row of a repository that lands by a push into the target (openspec/specs/branch/next-step/spec.md, "A push into the
  /// target"): "Push to master"
  #[serde(rename = "push")]
  Push,
  /// The row before it while the fetched baseline has commits the copy is not built on: "Update Project"
  #[serde(rename = "push′")]
  PushPrime,
  /// The row of a repository that lands by a merge of the pull request on GitHub (openspec/specs/branch/next-step/spec.md, "A
  /// merge of the pull request") without an open pull request into the target: "Create Pull Request…"
  #[serde(rename = "pr")]
  PullRequest,
  /// Its row of an open pull request GitHub can merge: "Merge #7", "Auto-Merge #7"
  #[serde(rename = "merge")]
  Merge,
  /// Its row of an open pull request whose auto-merge is enabled: GitHub merges it once its checks pass
  #[serde(rename = "merge′")]
  MergePrime,
  /// Its row of an open pull request whose merge the rules of its base hold back, or that can't merge: the reason
  #[serde(rename = "merge″")]
  MergeDoublePrime,
}

impl StepRow {
  /// The name of the row in the table: "0", "1′", "11"; "no slot" for `NoSlot`
  #[must_use]
  pub const fn name(self) -> &'static str {
    match self {
      Self::NoSlot => "no slot",
      Self::Zero => "0",
      Self::One => "1",
      Self::OnePrime => "1′",
      Self::OneDoublePrime => "1″",
      Self::OneTriplePrime => "1‴",
      Self::Two => "2",
      Self::Three => "3",
      Self::Five => "5",
      Self::FivePrime => "5′",
      Self::Six => "6",
      Self::Seven => "7",
      Self::SevenDoublePrime => "7″",
      Self::Eight => "8",
      Self::Nine => "9",
      Self::NineDoublePrime => "9″",
      Self::Ten => "10",
      Self::EightPrime => "8′",
      Self::TenPrime => "10′",
      Self::TenDoublePrime => "10″",
      Self::Eleven => "11",
      Self::ElevenPrime => "11′",
      Self::Push => "push",
      Self::PushPrime => "push′",
      Self::PullRequest => "pr",
      Self::Merge => "merge",
      Self::MergePrime => "merge′",
      Self::MergeDoublePrime => "merge″",
    }
  }
}

/// The open pull request of the whole stack a branch is in, whose approvals count for the Safe Push of the whole stack
/// only (row 7, "In #12")
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct StackPullRequest {
  pub number: u32,
  pub root: String,
}

/// Where the start of a pull request marked Safe Push When Approved is (row 10″)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum ArmWait {
  /// No new approval of its head yet: the wait for it
  Waiting,
  /// A new approval arrived: the app starts it
  Starting,
  /// A new approval arrived, but the branch has commits its pull request lacks, which the approval didn't see: the
  /// start waits for the user's push, which asks for their review
  NeedsPush,
}

/// What the step is, with the facts its words need (the table's rows)
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum StepKind {
  /// The repository is off Patronus: no slot, the reasons of the subject stay
  Hidden,
  /// Row 1: nothing to start now, the Status cell says why (a sync, a failure, a block, a hold, parked, landed, a
  /// robot that runs or merged)
  Settled,
  /// Row 0: `fact` has no answer yet: "Checking…", never a step a later answer turns into another
  Pending { fact: StepFact },
  /// Row 0: the read of a fact failed: what helps (`help`), else the start (the restart of the robot `robot_id`)
  /// disabled with the failure
  Unavailable {
    failure: StepFailure,
    help: Option<StepHelp>,
    robot_id: Option<String>,
  },
  /// Row 1′: the build of what the Safe Push lands needs a commit of a branch outside it, as the landing gate refuses
  /// the start, or the user declared that another branch lands first; `edges` its refusals merged by the branch they
  /// need (`domain_policy::landing_edges::edges_of`), whose first the row names. A lost binding is no edge: only its
  /// commit fixes it
  NeedsBranch { refusals: Vec<LandingRefusal>, edges: Vec<LandingEdge> },
  /// Row 1′ while every edge of its needs waits (`EdgeState::Waits`): `needed`, the branch of the first, is landing in
  /// `robot`, and the start lands after it ("Lands after util"), as a start beside it fails; `restart` its own failed
  /// robot, whose restart waits for that landing too ("Restart after util")
  AfterLanding {
    needed: String,
    robot: RobotOf,
    edges: Vec<LandingEdge>,
    restart: Option<String>,
  },
  /// Row 1′ of a branch that lands only with another subject, whose own row starts it: a state here ("Lands with
  /// hosted-exit"), its click that row. `with` is the branch built on both, or the whole stack, that a cycle needs
  /// (every edge of `edges` is one, the first `needed`); or the whole stack its root's row hosts, one unit of the landing
  /// plan that has every need of the branch, which that row shows once and fixes
  LandsWith { with: Subject, needed: String, edges: Vec<LandingEdge> },
  /// Row 1″: someone else pushed `count` commits to the remote branch that the branch lacks (`others_behind`): a push,
  /// also the one before a start, drops them, so they come in first (Pick Remote Commits)
  PickRemoteCommits { count: u32 },
  /// Rows 2 and 3: restart the robot `robot_id` (`RepositoryView.patronus.view.restarts` says how)
  Restart { robot_id: String },
  /// Row 3 while nobody can tell whether the approvals count: the pull request collects them, a restart may fail
  /// again; `number` the open one, `None` a pull request to create
  RobotPullRequest { number: Option<u32> },
  /// Row 5: the open pull request goes into the virtual branch `base`: retarget it into the target
  Retarget { number: u32, base: String },
  /// Row 5: the open pull request `number` goes into the branch of the layer below it, outside a stack of GitHub: Link
  /// GitHub Stack (`Intent::LinkStack`), as its merge would land nothing
  LinkStack { number: u32 },
  /// Row 5′: the open pull request goes into another base, which may be meant: it opens
  OtherBase { number: u32, base: String },
  /// Row 6: an open draft, which Patronus merges once it is ready for review
  Draft { number: u32 },
  /// Row 7: the approvals of `groups` are missing and no pull request is open; `stack` the open pull request of the
  /// whole stack the branch is in ("In #12"); `repository` whether the GitHub repository of the branches is known (a
  /// pull request can be created)
  CreatePullRequest {
    groups: Vec<MissingReviewGroup>,
    stack: Option<StackPullRequest>,
    repository: bool,
  },
  /// Row 8: a member of a missing group requested changes on `number`
  ChangesRequested { number: u32, groups: Vec<MissingReviewGroup> },
  /// Row 9: missing groups ask fewer people than the approvals they need (`groups`, the ones short of requests, or all
  /// of them); `no_eligible`: nobody of a group can approve, no request helps
  RequestReview { number: u32, groups: Vec<MissingReviewGroup>, no_eligible: bool },
  /// Row 10: someone of every missing group is asked: the wait (`groups` with whom the pull request asks)
  Awaiting { number: u32, groups: Vec<MissingReviewGroup> },
  /// Row 9″: the review bot `by` asks for a person to read the open pull request `number` in its comment `url`:
  /// Request Review…; `groups` the groups whose approval is missing as Patronus names them (empty while it doesn't say);
  /// `armed` its mark Safe Push When Approved, which the approval of that person starts
  PersonAsked {
    number: u32,
    by: String,
    url: String,
    groups: Vec<String>,
    armed: bool,
  },
  /// Row 8′: Patronus can't judge the approvals, and `by` requested changes on `number` (bots left out)
  ChangesRequestedUnjudged { number: u32, by: Vec<String> },
  /// Row 10′: Patronus can't judge the approvals, and `number` waits for `reviewers` (bots left out)
  AwaitingUnjudged { number: u32, reviewers: Vec<String> },
  /// Row 11: "Safe Push" (also row 2 where Patronus can't restart, row 3 approved outside the robot's pull request)
  SafePush,
  /// Row 7″: "Safe Push" pushes the work, opens the pull request (`number` the open one, else `None`: it opens one) and
  /// marks it, so a new approval of its head starts the Safe Push; `groups` the groups whose approval is missing, all of
  /// them the user's (`branchdeck.autoSafePushGroups`)
  SafePushWhenApproved { number: Option<u32>, groups: Vec<String> },
  /// Row 10″: the open pull request `number` is marked Safe Push When Approved: the Safe Push starts by itself once a new
  /// approval of its head arrives; `groups` the groups whose approval is missing as Patronus named them (empty while it
  /// doesn't say); `state` where the start by the approval is
  StartsWhenApproved { number: u32, groups: Vec<String>, state: ArmWait },
  /// Row 11′: a Safe Push could start, but the running robot `robot` lands a part of what it lands (`reason`, a
  /// `Reason::Ancestor`): the start lands after it ("Lands after auth"), or starts beside it once the user keeps it
  /// running (`Confirmation::KeepsRobotRunning`); its start is `NextStep::safe_push`
  AfterAncestor { robot: RobotOf, reason: Reason },
  /// The row `push` of a repository that lands by a push into the target: "Push to master", its copy pushed into
  /// `target` as a fast-forward (`NextStep::lands` the branches it lands); its start is `NextStep::safe_push`
  PushToBaseline { target: String },
  /// The row `push′`: the fetched baseline `upstream` has commits the fork point of the checked out branch lacks, which
  /// the copy is built on, so a push of it is no fast-forward: Update Project builds it anew on them first; Push to
  /// master is disabled with `Reason::BaselineAhead` (`NextStep::safe_push`)
  UpdateProject { upstream: String },
  /// The row `pr` of a repository that lands by a merge of the pull request: no open pull request into the target,
  /// "Create Pull Request…"
  OpenPullRequest,
  /// The row `merge`: GitHub merges the open pull request `number` now by `method` ("Merge #7"), or, `auto`, once the
  /// checks of the commit it lands pass ("Auto-Merge #7": they still run, or the push before it restarts them); its
  /// start is `NextStep::safe_push`
  MergePullRequest { number: u32, auto: bool, method: MergeMethod },
  /// The row `merge′`: the auto-merge of the open pull request `number` is enabled, GitHub merges it by `method` once its
  /// checks pass (Cancel Auto-Merge)
  AutoMerging { number: u32, method: MergeMethod },
  /// The row `merge″`: the merge of the open pull request `number` waits, or can't: the reason is
  /// `NextStep::safe_push` (approvals, checks, changes requested, a conflict, a head behind its base, a draft)
  MergeHeld { number: u32 },
}

impl StepKind {
  /// A state the subject waits in, no action of the app (openspec/specs/branch/next-step/spec.md, "A wait is a state"):
  /// the reviewers, a draft, changes requested, another base, the merge of GitHub, the pull request of the whole stack
  /// or the one that collects the approvals of a failed robot, the landing of a branch its start needs, the start of the
  /// subject it lands with. Its status says it; a slot of actions shows none, as a
  /// click on it would only open the pull request its status opens
  #[must_use]
  pub const fn is_wait(&self) -> bool {
    match self {
      Self::Draft { .. }
      | Self::ChangesRequested { .. }
      | Self::Awaiting { .. }
      | Self::ChangesRequestedUnjudged { .. }
      | Self::AwaitingUnjudged { .. }
      | Self::OtherBase { .. }
      | Self::AutoMerging { .. }
      | Self::MergeHeld { .. }
      | Self::AfterLanding { .. }
      | Self::AfterAncestor { .. }
      | Self::LandsWith { .. }
      | Self::StartsWhenApproved {
        state: ArmWait::Waiting | ArmWait::Starting,
        ..
      } => true,
      Self::CreatePullRequest { stack, .. } => stack.is_some(),
      Self::RobotPullRequest { number } => number.is_some(),
      Self::StartsWhenApproved { state: ArmWait::NeedsPush, .. }
      | Self::Hidden
      | Self::Settled
      | Self::Pending { .. }
      | Self::Unavailable { .. }
      | Self::NeedsBranch { .. }
      | Self::PickRemoteCommits { .. }
      | Self::Restart { .. }
      | Self::Retarget { .. }
      | Self::LinkStack { .. }
      | Self::RequestReview { .. }
      | Self::PersonAsked { .. }
      | Self::SafePush
      | Self::SafePushWhenApproved { .. }
      | Self::PushToBaseline { .. }
      | Self::UpdateProject { .. }
      | Self::OpenPullRequest
      | Self::MergePullRequest { .. } => false,
    }
  }
}

/// Why "Safe Push" (or a Dry Run) can't open now, the same on every surface
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "code", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum StepBlocker {
  /// A reason of the rules: the robots (`landing.start` of the view), what landed it, its build blocked, parked
  Rule {
    reason: Reason,
  },
  /// The sync runs
  Syncing,
  /// The branch failed to sync: `problem` the reason of its stack problem, where the sync says it
  SyncFailed {
    problem: Option<String>,
  },
  NoCommits,
  /// The step's own reason (row 0's fact, 5′'s base, 6's draft, 7 to 10's approvals): its words are the step's
  Step,
  /// The step stands on a stale answer of the readiness: its action waits for the new one
  StaleReadiness,
}

/// The retarget "⋯" offers of an open pull request into another base than the target
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct StepRetarget {
  pub number: u32,
  pub base: String,
  pub target: String,
}

/// The next step of a subject (openspec/specs/branch/next-step/spec.md, "The table"), the first row that matches
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct NextStep {
  pub row: StepRow,
  pub kind: StepKind,
  /// The step is a state the subject waits in (`StepKind::is_wait`): the status of the subject says it, the slot of its
  /// actions shows none; left out of the JSON when false, as most steps are actions
  #[serde(default, skip_serializing_if = "std::ops::Not::not")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub wait: bool,
  /// Why "Safe Push" can't open now; `None` when it can
  pub safe_push: Option<StepBlocker>,
  /// Why a Dry Run can't start: never the approvals, a draft, another base or a robot that lands an ancestor
  pub dry_run: Option<StepBlocker>,
  /// The step depends on the readiness of the subject: the session asks Patronus for it
  pub needs_readiness: bool,
  /// The step stands on a stale answer of the readiness: it stays while the new one loads, its action waits for it
  pub stale_readiness: bool,
  /// What landed all of the subject (row 1): what disables its starts and its Create Pull Request…; `None` while work
  /// is left
  pub landed: Option<Landed>,
  /// The retarget of an open pull request into another base, for "⋯"
  pub retarget: Option<StepRetarget>,
  /// Rows 7 to 10 (beside an open pull request through the API, whose approvals it doesn't count) and 11 while GitHub
  /// doesn't list the pull requests: a Safe Push without review is offered beside, with why it can't start now (the
  /// reasons of the subject, never the approvals)
  pub without_review: Option<WithoutReview>,
  /// The branches a Safe Push of the subject lands now, in one robot (1 for a lone branch): what its start is called
  pub lands: u32,
  /// Why GitHub lists no pull request of a repository on GitHub (signed out, offline, SSO): the approvals are unknown,
  /// never "none", and the start says that Patronus checks them; `None` while GitHub lists them and off GitHub
  pub unlisted: Option<PullRequestAvailability>,
  /// The robot of the subject, by id, while it is of an earlier state of it: it took other commits than the subject has
  /// now (a merged one included: it landed only what it took), so the step is that of the subject as it is; its chip
  /// keeps it in the preview and the overview with the warning dot and the notice of what changed. `None` without a
  /// robot, and for a robot of the subject as it is. While Patronus is pending for the subject it is the verdict of the
  /// facts there are: the view to come may still say by content that the robot landed the subject as it is
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub earlier_robot: Option<String>,
}

/// The Safe Push without review a step offers beside it
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct WithoutReview {
  pub blocker: Option<StepBlocker>,
}

/// Where a subject is on its way into master, the node of its row (docs/design/landing.md): filled while the next step
/// is the user's and on this row, hollow while it waits for others, is done, or stays local
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum LandingNodeKind {
  /// Patronus counts the approvals, a Safe Push lands it
  Ready,
  /// The user's step first: a pull request, a review, a retarget, a branch its build needs, a Safe Push whose
  /// approvals Patronus checks at the start
  YourStep,
  /// A conflict, a failed robot, changes requested
  NeedsFix,
  Landing,
  /// Waits for others: reviewers, its parent, a robot, the first answer of a fact
  Waiting,
  /// It lands only with another subject (its whole stack, a branch it needs), whose step is the move: it waits for
  /// nobody itself
  LandsTogether,
  /// Patronus or GitHub answered with a failure: nobody knows where it is until it answers again
  Unavailable,
  /// The rules of the repository or the rights of the user refuse its landing: no wait helps
  CannotLand,
  /// Nothing of it is left to land: no count of a header has it
  Nothing,
  /// Kept local, never pushed
  Parked,
  InMaster,
}

/// Why the node is what it is, with the facts its words need
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum NodeLabel {
  /// It stays local (`parked`), `conflict`: it doesn't build either
  Parked {
    parked: Parked,
    conflict: bool,
  },
  /// The sync failed (`status`), `problem` the reason of its stack problem
  SyncFailed {
    status: BranchStatus,
    problem: Option<String>,
  },
  /// Nothing of it is left to land
  Landed {
    landed: Landed,
  },
  NoCommits,
  /// Its parent `by` doesn't build
  Blocked {
    by: Option<String>,
  },
  /// Its own robot runs: a Dry Run checks it, a Safe Push lands it (`failing`: a required check failed)
  RobotRunning {
    dry_run: bool,
    failing: bool,
  },
  /// A running Safe Push of a branch built on it, or of the whole stack, lands it
  LandsWith {
    by: RobotOf,
  },
  /// A fact has no answer yet
  Waits {
    fact: StepFact,
  },
  /// A read of Patronus failed
  Unavailable {
    failure: StepFailure,
  },
  /// A running Safe Push holds it
  Held,
  /// Its robot failed on it as it is; `problems` why Patronus didn't tell why
  RobotFailed {
    problems: Option<String>,
  },
  /// A start can't now (`reason`): it lands with a robot that lands a part of it, later; `beside` a Safe Push starts
  /// beside that robot once the user keeps it running (`StepFacts::beside` on the robot's route)
  StartWaits {
    reason: Reason,
    #[serde(default)]
    beside: bool,
  },
  /// Patronus counts the approvals: a Safe Push of `lands` branches lands it
  Ready {
    lands: u32,
  },
  /// A Safe Push of `lands` branches, whose approvals Patronus checks when the robot starts; `unlisted` why GitHub
  /// lists no pull request
  AtStart {
    lands: u32,
    unlisted: Option<PullRequestAvailability>,
  },
  /// The reason of the step of the node (the step with no start refused by the robots): a pull request, a review, a
  /// retarget, a draft, a wait
  Step {
    step: Box<NextStep>,
  },
  /// Off Patronus: not on the remote yet, push it
  PushIt,
  /// Off Patronus: pushed, it lands through its pull request (GitHub doesn't list them)
  Pushed,
  /// Off Patronus: no open pull request
  NoPullRequest,
  /// Off Patronus: the pull request `number` is a draft
  Draft {
    number: u32,
  },
  /// Off Patronus: `by` requested changes on `number`
  ChangesRequestedBy {
    number: u32,
    by: Vec<String>,
  },
  /// Off Patronus: GitHub's decision on `number` requests changes
  ChangesRequested {
    number: u32,
  },
  /// Off Patronus: the checks of `number` fail
  ChecksFail {
    number: u32,
  },
  /// Off Patronus: `number` waits for `reviewers`
  WaitsFor {
    number: u32,
    reviewers: Vec<String>,
  },
  /// Off Patronus: it lands through `number`
  LandsThrough {
    number: u32,
  },
}

/// The node of a subject
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
#[expect(clippy::struct_excessive_bools, reason = "independent facts of a node: a pending answer, its robot, a move over it, the ring")]
pub struct LandingNode {
  pub kind: LandingNodeKind,
  pub label: NodeLabel,
  /// It waits for the first answer of a fact: the header counts no move of it yet
  pub pending: bool,
  /// The label tells the state of the robot of the subject: its hover shows the robot with its actions
  pub robot: bool,
  /// The branch the label names, which the hover offers to show (the parent a blocked branch waits for, the branch whose
  /// robot lands a part of it)
  pub shows: Option<String>,
  /// A running move of the row (a start, a review request) shows in place of this node, the state after the move; a
  /// node of the subject itself (parked, a failure, landed, blocked, its robot running) stays
  pub move_shows: bool,
  /// Its own robot runs: the ring around the node, whatever the node says (a conflict that needs a fix meanwhile)
  pub ring: bool,
}

/// Where the page shows the push of a branch and in what shape (`domain_policy::push_slot`): the push track of its row,
/// the row of an island root whose header shows the push of its stack, and the surfaces that keep the push in its place
/// (the preview, the review window). What runs lies over it on the page: a push of the row shows its progress. Each field
/// absent is the common answer, a push on its row and where it keeps its place, so most branches send none
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct PushSlot {
  #[serde(default, skip_serializing_if = "RowPush::is_push")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub row: RowPush,
  /// The row of an island root, whose header shows Push with Children, the row the push of the branch alone; absent
  /// while it is `row`
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub in_header: Option<RowPush>,
  /// The header of the island it heads shows no push: Push with Children has nothing to send beyond the branch, or a
  /// running Safe Push holds it. Its item in "⋯" stays, disabled with why
  #[serde(default, skip_serializing_if = "std::ops::Not::not")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub header_none: bool,
  /// The branch has no push anywhere, nor where the push keeps its place: its sync failed, or it has no commits
  #[serde(default, skip_serializing_if = "std::ops::Not::not")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub none: bool,
  /// Why the push waits where it keeps its place: its first push is a step of its landing, or the answer that tells it
  /// is to come; absent while it pushes
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub first: Option<FirstPush>,
  /// It and every branch stacked on it have nothing wrong and nothing for the remote (`domain_policy::stack::is_quiet`):
  /// the side stack it heads is collapsed until the user expands it
  #[serde(default, skip_serializing_if = "std::ops::Not::not")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub quiet: bool,
}

impl PushSlot {
  /// The common answer, which the view leaves out
  #[must_use]
  pub fn is_default(&self) -> bool {
    *self == Self::default()
  }
}

/// The push track of a row
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct RowPush {
  /// What it shows while nothing of the row runs; absent: the push of the branch
  #[serde(default, skip_serializing_if = "RowPushKind::is_push")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub kind: RowPushKind,
  /// What a push of the row shows while it runs: the push of the branch (absent), or Push with Children of a branch with
  /// nothing of its own to send
  #[serde(default, skip_serializing_if = "PushShape::is_own")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub shape: PushShape,
  /// The answer the track waits for before it shows a push, which a push shown before it would leave with
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub waits_for: Option<StepFact>,
}

impl RowPush {
  /// The push of the branch on the row, nothing it waits for: the common one
  #[must_use]
  pub fn is_push(&self) -> bool {
    *self == Self::default()
  }
}

/// What the push track of a row shows
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum RowPushKind {
  /// No push: nothing to push, its landing makes its first push, a Safe Push holds it, or an answer is to come
  None,
  /// The push of the branch
  #[default]
  Push,
  /// Push with Children of a branch up to date with its remote whose children have work
  WithChildren,
}

impl RowPushKind {
  #[must_use]
  pub fn is_push(&self) -> bool {
    *self == Self::Push
  }
}

/// The push a run of the row shows
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum PushShape {
  #[default]
  Own,
  Children,
}

impl PushShape {
  /// The push of the branch, which the view leaves out
  #[must_use]
  pub fn is_own(&self) -> bool {
    *self == Self::Own
  }
}

/// Why the first push of a branch the remote lacks waits where the push keeps its place
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum FirstPush {
  /// Its landing pushes it: Create Pull Request…, and Safe Push where Patronus answers (`patronus`)
  Landing { patronus: bool },
  /// The answer that tells whether its landing pushes it is to come
  Waits { fact: StepFact },
}

/// The Status cell of a branch row, what happens to it (openspec/specs/branch/branch-row/spec.md, "Status cell";
/// `domain_policy::row_status`): its first column says `main`, and the exceptional facts `main` covers stay beside it as a
/// mark whose hover names them, so a running robot never hides a conflict, nor a conflict a running robot
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct RowStatus {
  /// What the first column says; `None`: the sync or the push state of the branch, which the page words as it changes
  pub main: Option<RowFact>,
  /// The exceptional facts besides `main`, in its order
  pub also: Vec<RowFact>,
}

/// An exceptional fact of a branch row
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum RowFact {
  /// Its robot: `running`, or finished on the branch as it is (`failed`: failed, also for the approvals)
  Robot { running: bool, failed: bool },
  /// A running Safe Push of another branch built on it, or of its whole stack (`by`), lands it with it: work in flight,
  /// whose push the hold of that robot waits for; `failing`, a required check of it failed; `after`, how many commits
  /// of the branch its commit lacks (added since it started; one changed since it has in an earlier version), unknown
  /// while its content doesn't tell
  LandsWith {
    by: RobotOf,
    failing: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "specta", specta(optional))]
    after: Option<u32>,
  },
  /// The sync failed (`status`: an error, a conflict, its analysis)
  SyncFailed { status: BranchStatus },
  /// Its parent `by` doesn't build
  Blocked { by: Option<String> },
  /// The baseline or a merged Safe Push of another branch has all of it
  Landed,
  /// It stays local
  Parked,
  /// Its next step is a state it waits in (`StepKind::is_wait`: the reviewers, a draft, changes requested): the cell
  /// says the step, never beside another fact
  Wait,
  /// The copy it pushes and lands holds generated files the words merged in a conflict of its sync, not written by their
  /// generator (`domain_policy::regenerate`), each with the commit the copy lacks; `fix` gives the copy that commit
  Regenerate { files: Vec<RegenerateFile>, fix: Option<LandingFix> },
  /// Its shown review `number` (docs/design/landing.md, "Show: a review after landing"): it landed, and the review after
  /// it waits (`state`); a draft, it is landing or marked ahead of time, its open asks `reviewers`; beside the facts of its
  /// landing, never in their place
  Shown {
    number: u32,
    state: crate::pull_request::ShownState,
    /// Whom the review asks, as the record of its body names them
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "specta", specta(optional))]
    reviewers: Vec<String>,
  },
}

/// What the row of the root of a stack that forks shows of the whole stack it hosts (`NextStepView::hosted`)
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct HostedStack {
  /// The node of the whole stack, unless something of the root itself decides it (`landing_node::root_own_node`)
  pub node: LandingNode,
  /// Its Status cell: the facts of the root, and the state the step of the whole stack waits in
  /// (`row_status::hosting_row_status`)
  pub status: RowStatus,
}

/// The next step and the node of a subject, the part of the view of a session (`RepositoryView.next_steps`)
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct NextStepView {
  pub step: NextStep,
  pub node: LandingNode,
  /// The Status cell of a branch row; empty for a whole stack, which has none
  pub status: RowStatus,
  /// Of a whole stack, what its Safe Push lands of the table as it is now (`whole_stack_rest`): what the page says of
  /// it reads this, never what the view of another table says; `None` of a branch
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub rest: Option<Box<WholeStackRest>>,
  /// Of a branch, what holds its push now (`derive::hold_now`): a running Safe Push that runs on it or lands it, or a
  /// merged one that landed all of it as it is now; what the page says of the hold reads this, never what the view of
  /// another table says. `None` while nothing holds it, and of a whole stack
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub hold: Option<Box<HoldView>>,
  /// Of a branch, what its hold means for a fix of a conflict that changes it (`domain_policy::holds::fix_hold`):
  /// `None` while nothing holds it, and of a whole stack
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub fix_hold: Option<Box<FixHold>>,
  /// Of a branch, where the page shows its push and whether the side stack it heads is quiet (`domain_policy::push_slot`),
  /// derived with its actions over the pushes of the view; absent while it is the common one (a push on its row and where
  /// the push keeps its place), and of a whole stack
  #[serde(default, skip_serializing_if = "PushSlot::is_default")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub push: PushSlot,
  /// Of the root of a stack that forks, which lands as its whole stack, with work of its own left and a slot to show
  /// (`landing_node::hosts_whole_stack`): its row hosts that whole stack, which has no row of its own. Its slot, S and
  /// the first start of its "⋯" are those of `stack:<root>`, its own start stays in its "⋯" ("Safe Push Root Only"), and
  /// the row shows the node and the Status cell of `hosted` in place of `node` and `status`, which stay the root's own:
  /// an island shows the whole stack in its header, so its root's row keeps them (and leaves its slot to the header).
  /// `None` of every other branch, of a stack that holds a parked branch (it lands in pieces), of a root all of which is
  /// in master, and of a whole stack
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub hosted: Option<Box<HostedStack>>,
}
