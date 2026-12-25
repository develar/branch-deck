//! The ways out of a refusal (openspec/specs/branch/refusals/spec.md): what a surface offers beside a reason, the same in
//! the popover of a start, its toast, the menus and `brd`. Every reason decides it here: the matches are exhaustive, so a
//! new one does not compile until it names its way out, or stands among those that have none, with why. The first exit
//! is the one a surface with room for one offers.

use domain_types::actions::ActionBlocker;
use domain_types::exit::Exit;
use domain_types::next_step::StepBlocker;
use domain_types::reason::Reason;
use domain_types::repository_view::RobotOf;
use domain_types::stack::StackBranchState;

/// The ways out of `reason`; empty when nothing here helps
#[expect(clippy::match_same_arms, reason = "each group without a way out says why it has none")]
#[must_use]
pub fn exits(reason: &Reason) -> Vec<Exit> {
  match reason {
    Reason::Blocked { by: Some(by), .. } => show(by),
    // the branch itself says it in its row; its parent is not known
    Reason::Blocked { by: None, .. } => Vec::new(),
    Reason::CantPush { branch, .. } => show(branch),
    Reason::LastCommit { robot_id, .. } | Reason::StackHeld { robot_id, .. } => vec![Exit::OpenRobot { robot_id: robot_id.clone() }],
    Reason::Descendant { by, .. } | Reason::Ancestor { landing: by, .. } | Reason::Landed { by, .. } => robot(by),
    Reason::Held { hold, .. } => robot(&hold.by),
    Reason::StackLanded { by, .. } => by.first().map_or_default(robot),
    Reason::StackNotBuilt { root, state, blocked_by, .. } => {
      let pieces = Exit::LandInPieces { root: root.clone() };
      match (state, blocked_by) {
        (StackBranchState::Blocked, Some(by)) => vec![Exit::ShowBranch { branch: by.clone() }, pieces],
        // its order conflicts, which no sync resolves
        (StackBranchState::Conflict | StackBranchState::Blocked, _) => vec![pieces],
        (StackBranchState::Built | StackBranchState::Stale, _) => vec![Exit::Sync, pieces],
      }
    }
    Reason::StackParked { root, member } => vec![Exit::Unpark { branch: member.clone() }, Exit::LandInPieces { root: root.clone() }],
    // the branch it is parked with holds it
    Reason::Parked { branch, with, .. } => vec![Exit::Unpark {
      branch: with.as_ref().unwrap_or(branch).clone(),
    }],
    Reason::DropsRemote { subject, .. } => vec![Exit::ReviewRemoteCommits { subject: subject.clone() }],
    Reason::RewrittenSincePush { .. } | Reason::NeedsPush { .. } | Reason::DismissesApprovals { .. } | Reason::MergeHeadBehind { .. } => vec![Exit::PushAlone],
    Reason::ApprovalsMissing { .. } => vec![Exit::ShowReview],
    Reason::PullRequestMerged { number }
    | Reason::PullRequestOpen { number }
    | Reason::Draft { number }
    | Reason::OtherBase { number, .. }
    | Reason::MergeDraft { number }
    | Reason::MergeConflict { number }
    | Reason::MergeNeedsApprovals { number }
    | Reason::MergeChangesRequested { number, .. }
    | Reason::MergeChecksFail { number }
    | Reason::MergeChecksRunning { number }
    | Reason::MergeBlocked { number }
    | Reason::LayerNotLinked { number, .. }
    | Reason::MergedIntoBranch { number, .. }
    | Reason::ShowReviewOpen { number }
    | Reason::ReviewNotApproved { number, .. } => vec![Exit::OpenPullRequest { number: *number }],
    Reason::TargetConflict { .. } | Reason::BaselineAhead { .. } | Reason::MergeBehind { .. } | Reason::LayerRebased { .. } => vec![Exit::UpdateProject],
    Reason::NoPullRequestToMerge { branch } => show(branch),
    // the landing gate offers its own fix and Start Anyway beside each refusal (`LandingRefusal`)
    Reason::LandingRefused { .. } => Vec::new(),
    // the form that says it has the field: the reviewers, the profile
    Reason::NoReviewer { .. } | Reason::ProfileCountsNoApprovals { .. } => Vec::new(),
    // all of it is in master
    Reason::LandedIn { .. } | Reason::ShowNothingLanded { .. } => Vec::new(),
    // it lands as its branches do: there is no whole stack to start
    Reason::NoStackBranch { .. } => Vec::new(),
    // the menu that says it has Reapply; another worktree has the branch checked out
    Reason::KeptLandsNothing { .. } | Reason::KeptCheckedOut { .. } => Vec::new(),
    // what the repository, its server or the rights of the user decide
    Reason::Unprotected { .. }
    | Reason::NotPatronus
    | Reason::NoWriteAccess { .. }
    | Reason::BaselineRequiresPullRequest { .. }
    | Reason::BaselineRequiresMergeQueue { .. }
    | Reason::BaselineRestrictsUpdates { .. }
    | Reason::BaselineRequiresSignatures { .. }
    | Reason::BaselineRequiresStatusChecks { .. }
    | Reason::BaselineRefusedPush { .. }
    | Reason::LocalBaseline { .. }
    | Reason::GitHubMirror { .. }
    | Reason::NotOnGitHub
    | Reason::DryRunNeedsPatronus => Vec::new(),
    // a review after landing is not for it: the Safe Push beside it lands it without one
    Reason::ShowNeedsApprovals { .. } | Reason::ShowNeedsPatronus | Reason::ShowLandsStack { .. } => Vec::new(),
  }
}

/// The ways out of what disables an action of a menu
#[expect(clippy::match_same_arms, reason = "each group without a way out says why it has none")]
#[must_use]
pub fn action_exits(blocker: &ActionBlocker) -> Vec<Exit> {
  match blocker {
    ActionBlocker::Rule { reason } | ActionBlocker::ParkHeld { reason } => exits(reason),
    ActionBlocker::Step { blocker } => step_exits(blocker),
    ActionBlocker::Draft { number } | ActionBlocker::OtherBase { number, .. } | ActionBlocker::PullRequestClosed { number, .. } | ActionBlocker::Shown { number } => {
      vec![Exit::OpenPullRequest { number: *number }]
    }
    // it goes on by itself once the answer, the sync or the operation is there
    ActionBlocker::Pending { .. } | ActionBlocker::Syncing | ActionBlocker::Cached | ActionBlocker::Busy { .. } | ActionBlocker::TargetUnread => Vec::new(),
    // the row says it, with its fix; Patronus is read again by its refresh
    ActionBlocker::SyncFailed { .. } | ActionBlocker::ProblemsFailed { .. } => Vec::new(),
    // nothing is left to do, or the item that does it stands beside
    ActionBlocker::NoCommits
    | ActionBlocker::UpToDate
    | ActionBlocker::NoOpenPullRequest { .. }
    | ActionBlocker::AllReferenced
    | ActionBlocker::NothingBeyond { .. }
    | ActionBlocker::Landed { .. }
    | ActionBlocker::OwnPullRequest
    | ActionBlocker::Approved { .. }
    | ActionBlocker::StackApproved
    | ActionBlocker::NoTarget => Vec::new(),
  }
}

/// The ways out of why the next step holds a start back; its own reason (`Step`) has the step itself
fn step_exits(blocker: &StepBlocker) -> Vec<Exit> {
  match blocker {
    StepBlocker::Rule { reason } => exits(reason),
    StepBlocker::Syncing | StepBlocker::SyncFailed { .. } | StepBlocker::NoCommits | StepBlocker::Step | StepBlocker::StaleReadiness => Vec::new(),
  }
}

fn show(branch: &str) -> Vec<Exit> {
  vec![Exit::ShowBranch { branch: branch.to_string() }]
}

fn robot(of: &RobotOf) -> Vec<Exit> {
  vec![Exit::OpenRobot { robot_id: of.robot_id.clone() }]
}

#[cfg(test)]
#[path = "exits_test.rs"]
mod exits_test;
