//! What the plan of an intent reads of the remote before it decides (docs/design/rust-domain-authority.md, "Факты",
//! "Конкурентность"): the facts of each family (`needs`), and of a start the ones its first decision waits for
//! (`waits`: the readiness of its subject, the rules of its target). `facts::fill` reads them, each once, in its order.

use domain_types::landing::{FactWait, LandFact, Subject};
use domain_types::operation::{Intent, PushScope};

/// A fact of the remote a plan reads
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FactNeed {
  /// The robots of the full list of the service's window, the user's and, whoever started them, those of the pushed
  /// branches of `RobotsOf`, and the Patronus view of the table over them
  Robots(RobotsOf),
  /// The open pull requests of the branches and of the whole stacks, one search
  PullRequests,
  /// The user's closed shown reviews too, in the same query as `PullRequests` (which a need of them reads)
  ClosedShownReviews,
  /// The merge profiles of the target of the baseline
  Profiles,
  /// The rules of the base `branch`: whether a push dismisses the approvals of a pull request into it
  Rules { branch: String },
  /// The merge profile of the last robot of a subject when the list names none (its details): the default of a start
  LastProfile(Subject),
  /// The problems of the failed robot of a subject: whether it failed for missing approvals, which its next step says
  FailedRobot(Subject),
  /// The code-owner review of a subject at its tip, with the pull request its start goes from
  Readiness(Subject),
}

/// Whose pushed branches a list of the robots asks besides the user's robots
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RobotsOf {
  /// Every pushed branch of the table (`BranchTable::robot_sources`)
  Table,
  /// The pushed branches whose robot may hold a push or a start of the subject (`BranchTable::robot_sources_of`): its
  /// stack and the stack branches of it
  Subject(Subject),
  /// These pushed branches, `{prefix}/virtual/<name>` and `{prefix}/stack/<root>`: of a command without a table
  Sources(Vec<String>),
}

impl FactNeed {
  /// A fact the others are read over: the robots, the pull requests, the profiles and the rules are read first, the
  /// ones of a robot or of a review after them and the Patronus view
  #[must_use]
  pub const fn is_first(&self) -> bool {
    matches!(self, Self::Robots(_) | Self::PullRequests | Self::Profiles | Self::Rules { .. })
  }
}

/// The facts the plan of `intent` reads before its first decision: a start reads the robots (and what they land and
/// hold), the pull requests, the profiles and the profile of the last robot of its subject; a push the robots that hold
/// it and the pull requests it retargets into the target first (D3a), none of an unapplied branch (no Safe Push runs on
/// one, its pull request stays as it was); a request of a review the pull requests, the review of
/// its subject (only without `reviewers`: the code owners it asks) and the robots, which hold the push it makes first
/// (`push_first`) and which Patronus lists before it is asked the review; an action on a robot the robots; an action on
/// a pull request the pull requests
#[must_use]
pub fn needs(intent: &Intent) -> Vec<FactNeed> {
  match intent {
    Intent::Land(land) => vec![
      FactNeed::Robots(RobotsOf::Subject(land.subject.clone())),
      FactNeed::PullRequests,
      FactNeed::Profiles,
      FactNeed::LastProfile(land.subject.clone()),
    ],
    Intent::Push(push) if push.scope == PushScope::Unapplied => Vec::new(),
    Intent::RestartRobot { .. } | Intent::CancelRobot { .. } => vec![FactNeed::Robots(RobotsOf::Table)],
    Intent::RequestReview { subject, reviewers, push_first } => {
      // the review is asked of a session whose robots Patronus listed
      let robots = (*push_first || reviewers.is_empty()).then(|| FactNeed::Robots(RobotsOf::Subject(subject.clone())));
      let readiness = reviewers.is_empty().then(|| FactNeed::Readiness(subject.clone()));
      robots.into_iter().chain([FactNeed::PullRequests]).chain(readiness).collect()
    }
    Intent::Push(push) => vec![FactNeed::Robots(RobotsOf::Subject(push.subject.clone())), FactNeed::PullRequests],
    Intent::CloseLandedPullRequests { .. } | Intent::OpenShownReview { .. } | Intent::ExtendShownReview { .. } => {
      vec![FactNeed::Robots(RobotsOf::Table), FactNeed::PullRequests]
    }
    // a mark is refused as the Safe Push with it is: by what it lands, the approvals it needs first
    Intent::MarkShownReview { branch, .. } => vec![FactNeed::Robots(RobotsOf::Table), FactNeed::PullRequests, FactNeed::Readiness(Subject::branch(branch))],
    // a close of a review closed on GitHub deletes its branches
    Intent::CloseShownReview { .. } => vec![FactNeed::Robots(RobotsOf::Table), FactNeed::PullRequests, FactNeed::ClosedShownReviews],
    Intent::DeleteClosedShownReview { .. } => vec![FactNeed::PullRequests, FactNeed::ClosedShownReviews],
    Intent::Retarget { .. }
    | Intent::CreatePullRequest(_)
    | Intent::LinkStack { .. }
    | Intent::ClosePullRequest { .. }
    | Intent::DisableAutoMerge { .. }
    | Intent::DisarmPullRequest { .. } => {
      vec![FactNeed::PullRequests]
    }
    Intent::SubmitReview { .. }
    | Intent::ApproveStack { .. }
    | Intent::SetIssueState { .. }
    | Intent::ForgetStart { .. }
    | Intent::Rewrite(_)
    | Intent::FetchBaseline
    | Intent::UpdateProject { .. }
    | Intent::DismissLanded { .. }
    | Intent::FetchReview { .. }
    | Intent::FetchReviewStack { .. }
    | Intent::Pick { .. } => Vec::new(),
  }
}

/// What the first plan of a start of `subject` into `target` waits for (`waits`) that it reads now: the review of the
/// subject, the rules of the target for a push into an approved pull request and for the gate of a push into the target,
/// the listing of the pull requests a failed first read left without the permission of the token, or whose pull request
/// GitHub had not computed whether it can merge (`UNKNOWN`: asked again once); the other facts it
/// waits for are read first or are the host's (the landing gate, the remote of a sync)
#[must_use]
pub fn waits(waits: &[FactWait], subject: &Subject, target: &str) -> Vec<FactNeed> {
  let mut needs = Vec::new();
  for wait in waits {
    let need = match wait.fact {
      LandFact::Readiness => FactNeed::Readiness(subject.clone()),
      // the rules of the target: of a push into an approved pull request, of the gate of a push into the target
      LandFact::Rules { .. } | LandFact::TargetRules => FactNeed::Rules { branch: target.to_owned() },
      // the permission of the token comes with the listing of the pull requests, read first; whether GitHub can merge a
      // pull request too, which GitHub computes once asked: the listing asked again answers it
      LandFact::Permission | LandFact::MergeState { .. } => FactNeed::PullRequests,
      LandFact::Remote | LandFact::Profiles | LandFact::PullRequests | LandFact::LandingNeeds => continue,
    };
    if !needs.contains(&need) {
      needs.push(need);
    }
  }
  needs
}
