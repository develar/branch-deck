//! The actions of a subject and whether each can run now, as Rust decides them for every surface of the app
//! (openspec/specs/branch/branch-row/spec.md, "Branch menu"; docs/design/rust-domain-authority.md, s8-policy): `domain_policy::actions`
//! answers an `ActionState` for each action a subject offers, by a stable id, with the operations of the session laid
//! over it (`with_operations`: its own intent runs or waits, a rewrite queues behind the one that holds HEAD, a remote
//! action waits for the operation that holds what it needs); the page presents each by its id (its label, key, icon and
//! what it runs, `src/presenters/actions.ts`) and words a blocker and an operation.

use crate::exit::Exit;
use crate::landing::Landed;
use crate::next_step::{StepBlocker, StepFact};
use crate::operation::OperationId;
use crate::pull_request::PullRequestAvailability;
use crate::reason::Reason;
use crate::repository_view::RobotOf;
use crate::session::StackBranchAlong;
use serde::{Deserialize, Serialize};

/// An action of a branch, of a whole stack or of a robot, by the id its menu item has on every surface. A whole stack is a
/// subject as a branch is: the same action of both has one id, the key of the view (`auth`, `stack:auth`) says whose it is
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "kebab-case")]
pub enum ActionId {
  // the landing of a branch or of a whole stack
  SafePush,
  SafePushWithProfile,
  DryRun,
  CheckApprovals,
  SafePushWithoutReview,
  /// The Safe Push that opens a review after landing (show of ship/show/ask, `Land::request_review`): the reviewers the
  /// user picks are asked once the robot merged
  SafePushRequestReview,
  Push,
  PushWithChildren,
  /// The commits someone else pushed to its remote branch, taken into the branch (`brd pick --remote`)
  PickRemoteCommits,
  /// The commits of its remote branch a whole stack lacks, listed with the push of its stack branch that replaces them:
  /// a stack branch has no row whose push button shows them
  ReviewRemoteCommits,
  /// The copy pushed into the target where the repository lands by a push (`Intent::Land`): of a branch, of a whole
  /// stack
  PushToBaseline,
  /// The merge of its pull request on GitHub where the repository lands by one (`Intent::Land`): of a branch, of a whole
  /// stack; now ("Merge #7"), or once the checks pass ("Auto-Merge #7")
  MergePullRequest,
  /// The auto-merge of its pull request disabled (`Intent::DisableAutoMerge`)
  CancelAutoMerge,
  /// Its pull request opened (or the open one taken) and marked, so a new approval of its head starts the Safe Push
  /// (`Land::when_approved`): the step of the groups the user named, else the opt-in of "⋯"
  SafePushWhenApproved,
  /// The mark Safe Push When Approved off its pull request (`Intent::DisarmPullRequest`)
  CancelSafePushWhenApproved,
  // its review
  ReviewChanges,
  OpenPullRequest,
  RequestReview,
  RetargetPullRequest,
  /// The stack of GitHub of a layer linked as its chain is (`Intent::LinkStack`): an old pull request into the target
  /// joins it, one outside it is linked
  LinkGithubStack,
  CreatePullRequest,
  /// More reviewers asked of its open review after landing and recorded in its body (`Intent::OpenShownReview`):
  /// Request Review… of a branch whose review is the shown one
  RequestShownReview,
  /// Its review after landing closed with its branches after a confirmation (`Intent::CloseShownReview`), approved or
  /// not
  CloseShownReview,
  /// Its review after landing marked ahead of time with the reviewers the user picks (`Intent::MarkShownReview`): a
  /// draft before it lands, which opens once anything landed it; of a branch that landed without one, the review opened
  /// now; of a draft, its reviewers recorded again
  MarkShownReview,
  /// Its review after landing marked ahead of time canceled after a confirmation: the draft closed with its branches
  /// (`Intent::CloseShownReview`) before the branch landed
  CancelShownReview,
  // its shape and its commits: the rewrites
  Rename,
  MoveTo,
  StackOn,
  Unstack,
  /// The branch made a root, the branches stacked on it onto its parent (`RewriteIntent::TakeOut`): offered on a branch
  /// that branches are stacked on
  TakeOut,
  Ungroup,
  AmendChanges,
  AddIssueReference,
  SquashFixups,
  Unapply,
  // what sets it aside without a rewrite
  Park,
  Unpark,
  // the order of landing the user declares (`brd need`)
  /// What lands before the branch, typed in a form of the row (`RewriteIntent::Need`)
  AddNeed,
  /// One declared need of the branch taken back (`RewriteIntent::Unneed`)
  RemoveNeed,
  // a branch kept outside HEAD (unapplied, archived)
  /// The unapplied branch back on top of HEAD (`RewriteIntent::Reapply`)
  Reapply,
  /// The unapplied or archived branch deleted after its name is typed (`RewriteIntent::DeleteUnapplied`,
  /// `DeleteArchived`)
  DeleteKeptBranch,
  // of a whole stack alone
  /// The Safe Push of the last branch of its main line: the stack lands in pieces while its stack branch is not built
  SafePushMainLine,
  /// The open pull request of its stack branch closed with a comment (`Intent::ClosePullRequest`): offered only while it
  /// no longer matches the stack (a landing took the root, or the stack no longer forks)
  CloseStackPullRequest,
  // a robot
  RestartRobot,
  PushAndRestartRobot,
  CancelRobot,
  CopyRobotPrompt,
  CopyRobotFullPrompt,
  /// Opens the New Session tab of Air with the prompt (openspec/specs/branch/start-in-air/spec.md)
  StartRobotInAir,
  OpenRobot,
  OpenRobotPullRequest,
  // a pull request to review (Your Turn, Reviews and the review window)
  Review,
  Approve,
  /// An approval at once, with the fixed comment of a formal approval: no review of the changes asked first
  FormalApprove,
  /// Approve and Safe Push, or the Safe Push alone after an approval of the head
  SafePushPullRequest,
  RequestChanges,
  /// Approve N Pull Requests of a stack a review window shows (Review Stack): every layer on the head the window shows,
  /// but those the user approved on it already
  ApproveStack,
  /// The branch of the table an own pull request is of
  ShowBranch,
  /// A pull request the user added by its link leaves Reviews
  RemoveFromReviews,
  // a start whose answer was lost
  /// Opens where its robot would be: Patronus, or the pull request of its comment
  OpenUnknownStart,
  /// Its record leaves the operations registry (`Intent::ForgetStart`)
  ForgetStart,
  /// A start of this process stops before its robot starts (`cancel_operation`)
  CancelStart,
}

impl ActionId {
  /// Every id, in the order of the enum: the catalog the page's presenter is tested on
  pub const ALL: [Self; 62] = [
    Self::SafePush,
    Self::SafePushWithProfile,
    Self::DryRun,
    Self::CheckApprovals,
    Self::SafePushWithoutReview,
    Self::SafePushRequestReview,
    Self::Push,
    Self::PushWithChildren,
    Self::PickRemoteCommits,
    Self::ReviewRemoteCommits,
    Self::PushToBaseline,
    Self::MergePullRequest,
    Self::CancelAutoMerge,
    Self::SafePushWhenApproved,
    Self::CancelSafePushWhenApproved,
    Self::ReviewChanges,
    Self::OpenPullRequest,
    Self::RequestReview,
    Self::RetargetPullRequest,
    Self::LinkGithubStack,
    Self::CreatePullRequest,
    Self::RequestShownReview,
    Self::CloseShownReview,
    Self::MarkShownReview,
    Self::CancelShownReview,
    Self::Rename,
    Self::MoveTo,
    Self::StackOn,
    Self::Unstack,
    Self::TakeOut,
    Self::Ungroup,
    Self::AmendChanges,
    Self::AddIssueReference,
    Self::SquashFixups,
    Self::Unapply,
    Self::Park,
    Self::Unpark,
    Self::AddNeed,
    Self::RemoveNeed,
    Self::Reapply,
    Self::DeleteKeptBranch,
    Self::SafePushMainLine,
    Self::CloseStackPullRequest,
    Self::RestartRobot,
    Self::PushAndRestartRobot,
    Self::CancelRobot,
    Self::CopyRobotPrompt,
    Self::CopyRobotFullPrompt,
    Self::StartRobotInAir,
    Self::OpenRobot,
    Self::OpenRobotPullRequest,
    Self::Review,
    Self::Approve,
    Self::FormalApprove,
    Self::SafePushPullRequest,
    Self::RequestChanges,
    Self::ApproveStack,
    Self::ShowBranch,
    Self::RemoveFromReviews,
    Self::OpenUnknownStart,
    Self::ForgetStart,
    Self::CancelStart,
  ];

  /// Whether a start of the action opens a form, a confirmation or a popover under the row of its subject in the main
  /// window: the inline forms of a row (rename, park, amend, the issue reference, the squash of the fixups, unapply, the
  /// typed delete of a kept branch, the confirmation of an ungroup and of the close of the pull request of a whole stack),
  /// the target picker of a move or a stack, the popover of a Safe Push and of its rarer starts (a review after landing
  /// among them), of Request Review (of a review after landing too) and the confirmation of the close of a review after
  /// landing, the question of a push that would drop remote commits. A review window asks the main window to run
  /// it there (`review/run`, openspec/specs/review/review-window/spec.md#actions); every other action runs where it is chosen.
  #[must_use]
  pub const fn opens_row_form(self) -> bool {
    matches!(
      self,
      Self::SafePush
        | Self::SafePushWithProfile
        | Self::DryRun
        | Self::SafePushWithoutReview
        | Self::SafePushRequestReview
        | Self::Push
        | Self::PushWithChildren
        | Self::PickRemoteCommits
        | Self::PushToBaseline
        | Self::MergePullRequest
        | Self::RequestReview
        | Self::RequestShownReview
        | Self::CloseShownReview
        | Self::MarkShownReview
        | Self::CancelShownReview
        | Self::Rename
        | Self::MoveTo
        | Self::StackOn
        | Self::Ungroup
        | Self::AmendChanges
        | Self::AddIssueReference
        | Self::SquashFixups
        | Self::Unapply
        | Self::Park
        | Self::AddNeed
        | Self::DeleteKeptBranch
        | Self::SafePushMainLine
        | Self::CloseStackPullRequest
    )
  }

  /// The actions that open a form under their row (`opens_row_form`), in the order of `ALL`: the bindings carry them to
  /// the page (`ROW_FORM_ACTIONS`), the catalog lists them (`actions.json`)
  #[must_use]
  pub fn row_forms() -> Vec<Self> {
    Self::ALL.into_iter().filter(|id| id.opens_row_form()).collect()
  }
}

/// An action a subject offers now, and whether it can run
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct ActionState {
  pub id: ActionId,
  pub availability: Availability,
  /// The ways out of what disables it (`domain_policy::exits`), offered under it; empty while it can run, and for a
  /// blocker nothing here lifts
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub exits: Vec<Exit>,
}

/// Whether an action can run now: disabled with the reason, never hidden for it (UX Writing, "Actions"), or what an
/// operation of the session does to it
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Availability {
  Enabled,
  Disabled {
    reason: ActionBlocker,
  },
  /// Its intent runs in this process as the operation `op`: a start of it joins it (a spinner in place of its icon)
  Running {
    op: OperationId,
  },
  /// Its intent waits in the queue of the session as the operation `op`, behind `behind`: a start of it joins it
  Queued {
    op: OperationId,
    behind: OperationId,
  },
  /// It can start, and its start waits in the queue of the session behind `op`, the newest operation of this process that
  /// holds HEAD (a rewrite, the check and the move of Update Project): a rewrite behind a rewrite
  Waits {
    op: OperationId,
  },
}

/// Why an action can't run now, as a code with the facts its words need
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "code", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum ActionBlocker {
  /// A reason of the rules: its build blocked, parked, a robot that holds or lands it, a stack branch not built
  Rule {
    reason: Reason,
  },
  /// What the next step of the subject says against its start (`NextStep::safe_push`, `dry_run`, `without_review`): the
  /// step words it
  Step {
    blocker: StepBlocker,
  },
  /// A fact of the remote it needs has no answer yet
  Pending {
    fact: StepFact,
  },
  /// Patronus didn't tell why the robot failed: a restart and a prompt would act as if it hadn't failed for approvals
  ProblemsFailed {
    message: String,
  },
  /// A sync rebuilds the branch, whose push waits for its build; of Push with Children, the remote statuses a running
  /// sync computes are to come. No rewrite waits for a sync: the session admits it at once, named on the table its window
  /// showed
  Syncing,
  /// A remote action on a frame nobody checked yet: the table is the frame an earlier run of the app saved
  /// (`RepositoryView::cached`), or a fact the action reads is a value of it (`FactState::Cached`). It waits for the first
  /// sync and the fresh answers of this process; a rewrite does not, the session runs it after that sync
  Cached,
  /// The operation `op` holds what it needs (a ref it pushes, a robot, a field of a pull request): of this process, it
  /// would wait for it in the queue of the session; of another process, the registry refuses it as `busy`
  Busy {
    op: OperationId,
  },
  /// The last sync didn't build the branch: `problem` the reason of its stack problem, where the sync says it
  SyncFailed {
    problem: Option<String>,
  },
  NoCommits,
  /// The remote branch has every commit of the branch
  UpToDate,
  /// Its open pull request is a draft: nobody is asked to review it
  Draft {
    number: u32,
  },
  /// GitHub lists no open pull request of it, whose review a request would ask; `unlisted` why GitHub can't list the
  /// pull requests, which are unknown then
  NoOpenPullRequest {
    unlisted: Option<PullRequestAvailability>,
  },
  /// Every commit of the branch has an issue reference
  AllReferenced,
  /// A robot lands the branch (`reason`, its hold): it lands whatever a park says
  ParkHeld {
    reason: Reason,
  },
  /// Push with Children has nothing to push beyond the branch itself
  NothingBeyond {
    why: NothingBeyond,
  },
  /// All of it landed: nothing is left to review in a new pull request
  Landed {
    landed: Landed,
  },
  /// The pull request is the user's own: GitHub takes no review of its author
  OwnPullRequest,
  /// The pull request `number` is merged (`merged`) or closed: nothing is decided of it any more
  PullRequestClosed {
    number: u32,
    merged: bool,
  },
  /// The user approved the commit the pull request shows
  Approved {
    commit: String,
  },
  /// The user approved every pull request of the stack on the head the review window shows
  StackApproved,
  /// The branch Patronus pushes into for the baseline is known after the first sync
  TargetUnread,
  /// The baseline is no branch of origin, which Patronus pushes into
  NoTarget,
  /// The pull request goes into another branch than the one Patronus pushes into (a layer of a stack goes into the branch
  /// of the one below): Patronus starts a Safe Push of a pull request into its base and refuses a base no protected group
  /// names before the start, so none is offered until it goes into the target (`approval_landing`, decision 31 of
  /// docs/design/change-review.md)
  OtherBase {
    number: u32,
    base: String,
    target: String,
  },
  /// A shown review (`domain_types::branch_names::is_review_base`): its change is in master already, and the review
  /// gates nothing; it goes into the fork point of what landed, so no Safe Push of it is offered
  Shown {
    number: u32,
  },
}

/// Why Push with Children of a branch pushes nothing beyond the branch itself
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum NothingBeyond {
  /// The branches stacked on it whose push drops remote commits: each asks first in its row
  AskFirst { names: Vec<String> },
  /// Only the branch has commits to push: its own push sends them
  OnlyBranch,
  /// Merged Safe Pushes landed the branch and every branch stacked on it whole: `by` each robot once, in the order they
  /// merged, `own` when the robot of the whole stack of the branch landed them all; `target` of the first
  Landed { by: Vec<RobotOf>, own: bool, target: String },
  /// The branches are on the remote; the stack branch of the whole stack of the root stays, and why
  StackBranch { along: StackBranchAlong },
  /// The branches are on the remote
  OnRemote,
}

impl Availability {
  /// Disabled with `reason`, enabled without one
  #[must_use]
  pub fn of(reason: Option<ActionBlocker>) -> Self {
    reason.map_or(Self::Enabled, |reason| Self::Disabled { reason })
  }
}
