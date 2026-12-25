//! The next step of a branch or of a whole stack, for the app and `bd` alike (openspec/specs/branch/next-step/spec.md, "The
//! table", "Facts without an answer", "The whole stack"; docs/design/rust-domain-authority.md, R6): `next_step` is the
//! first row of the table that matches over `StepFacts`, the facts of the subject and of the remote as the session (or
//! `bd`) holds them, each of which may have no answer yet.
//!
//! - Row 0 waits for the first fact the rows below would read without an answer (Patronus, the pull requests, the
//!   landing needs, why the robot failed, the readiness): never a step a later answer turns into another. A reason of
//!   the subject (a sync, a failure, a block, parked, landed, a robot of a branch below) outranks it, a known landing
//!   need too. A read that failed is an answer, never "no": the step is what helps (`StepHelp`), the starts disabled.
//! - Row 1 has nothing to start: the Status cell says why; held only by the span hold of a robot a Safe Push starts
//!   beside, its Safe Push asks to keep that robot running, held back by the rows past 1 only. Row 1‴ restarts its own
//!   running robot where the restart helps: it took an older commit, or it will fail (`running_restart`). Row 1′ needs a branch outside what the Safe Push lands. Row 1″
//!   takes in the commits someone else pushed to the remote branch, which a push would drop. Rows
//!   2 and 3 restart a failed robot; 5 and 5′ a pull request into another base; 6 a draft; 7 to 10 the approvals that
//!   count are missing; 8′ and 10′ the wait GitHub tells while Patronus can't judge them; 11 "Safe Push", 11′ "Lands
//!   after auth" while a running robot lands an ancestor of it (the Safe Push starts beside it once the user keeps it
//!   running).
//! - A stale answer of the readiness keeps its step, its action waits for the new one (`stale_readiness`). The landing
//!   needs before, which stand for a branch while those of new tips or of a moved baseline are computed
//!   (`Needs::Known` under `Stale`), keep its very step, with no mark: the start waits for the fresh needs in its
//!   decision (`land::decide`), never in the step, so a step whose needs didn't change is never patched.
//! - A value of the cached frame of an earlier run (`FactState::Cached`) is a value: the step and the node it decides
//!   show; of the readiness it is a stale answer, whose action waits for the fresh one.
//! - "Safe Push elsewhere" is the step's `safe_push`; a Dry Run (`dry_run`) is never held back by the approvals, a
//!   draft, another base or a robot that lands an ancestor.
//!
//! The whole stack of a root that forks takes the same table over the facts of its stack branch: its robot, the robot
//! of a branch of it that lands a part of it, its own pull request (never retargeted), the readiness of `stack:<root>`.
//! What runs on the row (an operation, a start, a push) the page lays over the step, which the facts alone decide.
//!
//! A repository that lands by a push of the copy into the target (`LandingRoute::Push`) takes the table of its route
//! (openspec/specs/branch/next-step/spec.md, "A push into the target"; `push_step`): row 1 as above, row 0 while the gate of the
//! route or the pull requests have no answer, 1′ and 1″ as above, then the row `push`, "Push to master", disabled with
//! the refusal of the gate; a Dry Run is a robot of Patronus, which no push runs.
//!
//! A repository that lands by a merge of the pull request on GitHub (`LandingRoute::PullRequest` where no robot of
//! Patronus lands it, `land::merges_on_github`) takes the table of its route too (openspec/specs/branch/next-step/spec.md, "A merge
//! of the pull request"; `merge_step`): rows 1, 0, 1′ and 1″ as a push's (row 0 also while GitHub computes whether it
//! can merge), then by `land_direct::merge_of`: `pr` Create Pull Request… (why: no open pull request, or the one GitHub
//! merged into another branch than the target, `MergedIntoBranch`), 5 and 5′ a pull request into another base,
//! `merge` "Merge #7" or "Auto-Merge #7", `merge′` its auto-merge enabled, `merge″` what holds the merge back.

use crate::armed::{approval_is_new, arms_by_default, missing_groups};
use crate::facts::RemoteBranch;
use crate::github_stack::layers_below;
use crate::holds::{is_active, is_pushing};
use crate::land::merges_on_github;
use crate::land_direct::{MergeAnswer, merge_of};
use crate::pull_request::merged_elsewhere;
use crate::readiness::waiting_reviewers;
use domain_types::error::ErrorCode;
use domain_types::landing::{EdgeState, Landed, LandedBy, LandingEdge, LandingFix, LandingRefusal, Subject};
use domain_types::landing_route::{LandingRemote, LandingRoute, LocalGitHub, RouteFact, RouteGate};
use domain_types::next_step::{ArmWait, NextStep, StackPullRequest, StepBlocker, StepFact, StepFailure, StepHelp, StepKind, StepRetarget, StepRow, WithoutReview};
use domain_types::patronus::{
  MissingApprovalsReason, MissingReviewGroup, PatronusAvailability, PatronusPushMode, PatronusRobot, PatronusRobotStatus, ReviewReadiness, UnavailableReadinessReason,
};
use domain_types::pull_request::{MergeMethods, PullRequest, PullRequestAvailability, PullRequestBase, PullRequestState, ReviewerState};
use domain_types::reason::Reason;
use domain_types::repository_view::LandingNeeds;
use domain_types::session::{Fact, FactState, Parked, RobotsHead, SubjectReadiness};
use std::collections::BTreeMap;

/// How Patronus answers for the repository, as the next step reads it
#[derive(Clone, Copy, Debug)]
pub enum PatronusAnswer<'a> {
  /// No answer yet, or the view of the robots it listed first isn't in: nobody knows what they hold and land
  Pending,
  /// The repository is off Patronus: no slot
  NotPatronus,
  /// It answers for the repository; `failure` a read of it that failed (the Safe Push CLI not logged in, an error
  /// before it ever listed the robots, a view the session couldn't derive)
  Answers { failure: Option<&'a StepFailure> },
}

/// How Patronus stands for the repository, read once of its facts (`of`): what `PatronusAnswer` borrows
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PatronusStanding {
  Pending,
  NotPatronus,
  Answers(Option<StepFailure>),
}

impl PatronusStanding {
  /// Of the head of the robots of the session (`RobotsView::head`) and how the view of what they hold and land stands
  /// (`PatronusPart::state`). No answer is pending; an answer that the repository is available is pending until the
  /// view of the robots it listed first is in. A failure is an answer: not logged in, an error before any list (an
  /// error after one leaves the steps on the robots it listed, `Stale`), a view that failed without an earlier one
  #[must_use]
  pub fn of(head: &Fact<RobotsHead>, view: &FactState) -> Self {
    let Some(answered) = &head.value else {
      return Self::Pending;
    };
    let failure = match &answered.availability {
      PatronusAvailability::NotPatronus => return Self::NotPatronus,
      PatronusAvailability::NotLoggedIn => Some(StepFailure::NotLoggedIn),
      PatronusAvailability::Error { message } if !matches!(head.state, FactState::Stale { .. }) => Some(StepFailure::PatronusError { message: message.clone() }),
      PatronusAvailability::Available if matches!(view, FactState::Loading | FactState::Unknown) => return Self::Pending,
      PatronusAvailability::Available | PatronusAvailability::Error { .. } => None,
    };
    let failure = failure.or_else(|| match view {
      FactState::Unavailable { reason } => Some(StepFailure::ViewFailed { reason: reason.clone() }),
      _ => None,
    });
    Self::Answers(failure)
  }

  /// How Patronus stands for a subject the view doesn't know as it is (the view the session shows is of another table,
  /// `view` how it stands): pending while the view of this table is derived, what the view says of the subject being of
  /// other commits; once that derivation failed (`Stale` with its reason), the failure of the view; a failure Patronus
  /// answered with stays
  #[must_use]
  pub fn of_unknown(&self, view: &FactState) -> Self {
    match (self, view) {
      (Self::Answers(None), FactState::Stale { reason: Some(reason) }) => Self::Answers(Some(StepFailure::ViewFailed { reason: reason.clone() })),
      (Self::Answers(None), _) => Self::Pending,
      (standing, _) => standing.clone(),
    }
  }

  /// `of`, with what the remotes tell before Patronus answers (`LandingRemote::patronus`): where Patronus doesn't know
  /// the repository its answer that it doesn't needs no request, so it is known at the first view (no start, no wait
  /// for it); once Patronus answered, its answer
  #[must_use]
  pub fn of_remote(head: &Fact<RobotsHead>, view: &FactState, remote: &LandingRemote) -> Self {
    if head.value.is_none() && !remote.patronus {
      return Self::NotPatronus;
    }
    Self::of(head, view)
  }

  #[must_use]
  pub const fn answer(&self) -> PatronusAnswer<'_> {
    match self {
      Self::Pending => PatronusAnswer::Pending,
      Self::NotPatronus => PatronusAnswer::NotPatronus,
      Self::Answers(failure) => PatronusAnswer::Answers { failure: failure.as_ref() },
    }
  }
}

/// What GitHub lists of the pull requests of the repository
#[derive(Clone, Copy, Debug)]
pub enum Listing<'a> {
  /// No answer yet: no pull request is known, never "none"
  Loading,
  /// A listing stands: GitHub lists them, or failed for a while after a listing, whose pull requests stay
  Listed,
  /// GitHub can't list them; `why` the availability that says so, `None` off GitHub
  Unlisted { why: Option<&'a PullRequestAvailability> },
}

impl<'a> Listing<'a> {
  /// Of the head of the listing of the session (`PullRequestsView::head`): none before GitHub's first answer; a listing
  /// stands while GitHub lists them, through a failed refresh after one (`Stale`) and as the cached frame has it
  /// (`Cached`); otherwise GitHub can't list them
  #[must_use]
  pub const fn of(head: &'a Fact<PullRequestAvailability>) -> Self {
    match (&head.value, &head.state) {
      (None, _) => Self::Loading,
      (Some(_), FactState::Stale { .. }) | (Some(PullRequestAvailability::Available { .. }), FactState::Fresh | FactState::Cached) => Self::Listed,
      (Some(PullRequestAvailability::NotGitHub), _) => Self::Unlisted { why: None },
      (Some(availability), _) => Self::Unlisted { why: Some(availability) },
    }
  }

  /// `of`, with what git names before GitHub answers (`LandingRemote::github`): branches no repository on GitHub is
  /// named for are off GitHub at the first view, as the listing answers with no request
  #[must_use]
  pub fn of_remote(head: &'a Fact<PullRequestAvailability>, remote: &LandingRemote) -> Self {
    if head.value.is_none() && remote.github == LocalGitHub::None {
      return Self::Unlisted { why: None };
    }
    Self::of(head)
  }
}

/// What the Safe Push of a branch needs of a branch outside what it lands, as the session computes it
#[derive(Clone, Copy, Debug)]
pub enum Needs<'a> {
  /// Computed for the view the rows read: the step waits for it
  Computing,
  /// The refusals the landing gate would give its start; empty: nothing. Also the answer of the tips before while the
  /// needs of new tips are computed (the state `Stale`): the step keeps it, the start waits for the fresh needs
  /// (`land::decide`)
  Known(&'a [LandingRefusal]),
  /// Not computed (a failed computation, of every branch of a whole stack): the gate of its start checks it
  Unknown,
}

impl<'a> Needs<'a> {
  /// Of what the view has of a branch (`BranchPatronus::landing_needs`; `None` none of it) and how the landing needs of
  /// the view stand (`PatronusPart::landing_needs`): computing while they have no answer for a branch they don't know
  /// yet; a computation that failed waits for nothing (the gate of the start checks), nor a branch they answered none
  /// of, nor the needs of the cached frame (a value), nor the answer of the tips before that stands for a branch while
  /// the needs of new tips are computed (`Stale`: the step of that answer, no patch)
  #[must_use]
  pub fn of(needs: Option<&'a LandingNeeds>, state: &FactState) -> Self {
    match needs {
      Some(LandingNeeds::Known { refusals }) => Self::Known(refusals),
      _ if matches!(state, FactState::Loading | FactState::Stale { .. } | FactState::Unknown) => Self::Computing,
      _ => Self::Unknown,
    }
  }
}

/// The robot of the subject, with what the session learned of it
#[derive(Clone, Copy, Debug)]
pub struct StepRobot<'a> {
  pub robot: &'a PatronusRobot,
  /// It failed for missing approvals: `Some(true)`, not for them `Some(false)`, `None` while Patronus hasn't told why
  pub needs_review: Option<bool>,
  /// Why Patronus didn't give the problems of its failure
  pub problems_failed: Option<&'a str>,
  /// A required check of the running robot failed: it will fail
  pub failing: bool,
  /// It offers a restart (`RepositoryView.patronus.view.restarts`)
  pub restart: bool,
}

/// The pull request of the subject in any state, with where an open one goes as the rules read it
#[derive(Clone, Copy, Debug)]
pub struct StepPullRequest<'a> {
  pub pull_request: &'a PullRequest,
  /// `None` for one that isn't open, or of no known base
  pub base: Option<&'a PullRequestBase>,
}

/// Everything the next step of a subject is decided on: the subject as the table and the robots have it, and the facts
/// of the remote services as the session (or `bd`) holds them
#[derive(Clone, Copy, Debug)]
#[expect(clippy::struct_excessive_bools, reason = "independent facts of the subject, each a row of the table")]
pub struct StepFacts<'a> {
  /// A branch, or the whole stack of a root that forks
  pub subject: &'a Subject,
  /// The route of the repository into master with its gate (`landing_route::route`): a push into the target takes the
  /// table of its route (`push_step`)
  pub route: &'a LandingRoute,
  pub patronus: PatronusAnswer<'a>,
  /// The sync runs on it (of a whole stack: on a branch of it)
  pub syncing: bool,
  /// It failed to sync
  pub sync_failed: bool,
  /// The reason of its stack problem, where the sync says it
  pub problem: Option<&'a str>,
  pub commit_count: usize,
  /// A stacked branch whose parent failed to build
  pub blocked: bool,
  /// Why a Safe Push can't start by the robots (`landing.start` of the view: a block, a robot on its commit), and a Dry
  /// Run
  pub start: Option<&'a Reason>,
  pub dry_run_start: Option<&'a Reason>,
  /// The first running Safe Push of another subject that lands the same commits (`landing.beside` of the view: one that
  /// lands it with more, one that lands an ancestor of it): a Safe Push starts beside it once the user keeps it running,
  /// a push into the target and a merge on GitHub wait for it
  pub beside: Option<&'a Reason>,
  /// A running Safe Push of another branch lands a part of it (an ancestor; of a whole stack a branch of it): the
  /// failure of its robot, of an earlier piece, waits for that robot
  pub landing_part: bool,
  /// A running Safe Push holds its pushes: it runs on it, or lands it
  pub held: bool,
  /// It stays local: its own line or a parked branch it is built on (of a whole stack a parked member, `with`)
  pub parked: Option<&'a Parked>,
  /// What landed it, as the view says (`landedStates`)
  pub landed: Option<&'a Landed>,
  /// The tip of its virtual branch (of the stack branch), and its remote branch as a remote status told it
  pub tip: Option<&'a str>,
  pub remote: Option<RemoteBranch<'a>>,
  pub robot: Option<StepRobot<'a>>,
  /// Its merged robot landed all of it as it is now, by content: a rebuild since gave it new hashes, not new work
  pub own_robot_landed: bool,
  pub listing: Listing<'a>,
  pub pull_request: Option<StepPullRequest<'a>>,
  /// The branch Patronus pushes into, as a pull request names its base ("master")
  pub target: &'a str,
  pub needs: Needs<'a>,
  /// The edges of its known needs (`landing_edges::edges_of`): row 1′ names the first, and is a wait for the landing of
  /// what they need while every one of them waits (`StepKind::AfterLanding`); empty without needs
  pub edges: &'a [LandingEdge],
  /// The readiness of the subject; `None` while nobody asked
  pub readiness: Option<&'a Fact<SubjectReadiness>>,
  /// The open pull request of the whole stack the branch is in
  pub stack_pull_request: Option<&'a StackPullRequest>,
  /// The GitHub repository of the branches is known: a pull request can be created
  pub repository: bool,
  /// The merge methods the repository allows, as the listing of the pull requests named them
  pub merge_methods: Option<MergeMethods>,
  /// The branches a Safe Push of it lands now (1 for a lone branch): it and those it is built on that are not landed
  /// whole; of a whole stack what is left of it
  pub lands: u32,
  /// The pull requests of the branches as GitHub listed them: the layers below the pull request of a layer of a stack
  /// of GitHub, which its merge merges too (`github_stack::layers_below`); `None` before a listing
  pub listed: Option<&'a BTreeMap<String, PullRequest>>,
  /// Of a branch of a stack that forks whose root's row hosts its whole stack: that unit, whose edges the row of its
  /// root shows (`StepKind::LandsWith`); `None` otherwise
  pub unit: Option<StackUnit<'a>>,
  /// The code-owner groups whose approval starts a Safe Push by itself (`branchdeck.autoSafePushGroups`): row 7″
  pub auto_groups: &'a [String],
}

/// The whole stack a branch of it lands inside, one unit of the landing plan whose root's row hosts it
#[derive(Clone, Copy, Debug)]
pub struct StackUnit<'a> {
  pub root: &'a str,
  /// The edges of the whole stack (`landing_edges`, lifted to its root)
  pub edges: &'a [LandingEdge],
}

/// The robot of the row, as its slot shows it, and the Status cell (`row_status`)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Slot {
  /// No robot to show, nothing to start (Patronus doesn't answer, the branch can't be pushed)
  None,
  /// None to show: "Safe Push" starts one (also for a robot of an earlier state of the subject)
  Start,
  /// The live robot: `dry_run` checks it, `failing` a required check failed, `canceling` it stops and merges nothing
  Running { dry_run: bool, failing: bool, canceling: bool },
  /// A finished robot of the subject as it is
  Finished(Chip),
}

/// How a finished robot ended
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Chip {
  Failed,
  /// Failed for missing code-owner approvals
  NeedsReview,
  Canceled,
  Merged,
  /// A Dry Run that passed
  Passed,
  Unknown,
}

/// The slot of the robot of the subject
pub(crate) fn slot(facts: &StepFacts<'_>) -> Slot {
  let answers = matches!(facts.patronus, PatronusAnswer::Answers { .. });
  let offered = answers && !facts.sync_failed && facts.commit_count > 0;
  let Some(robot) = facts.robot else {
    return if offered { Slot::Start } else { Slot::None };
  };
  let it = robot.robot;
  if is_active(it) {
    return Slot::Running {
      dry_run: it.push_mode == PatronusPushMode::DryRun,
      failing: it.status == PatronusRobotStatus::Running && robot.failing,
      canceling: it.status == PatronusRobotStatus::Canceling,
    };
  }
  // a robot of an earlier state of the subject (the same name, other commits: new work) is a past fact, a merged one
  // too: it landed only what it took, so the subject as it is has no robot, and a start lands it anew; where no start
  // is offered (Patronus pending, a failed sync, no commits) there is no robot to show either
  if is_earlier(facts, it) {
    return if offered { Slot::Start } else { Slot::None };
  }
  Slot::Finished(match it.status {
    PatronusRobotStatus::Failure if robot.needs_review == Some(true) => Chip::NeedsReview,
    PatronusRobotStatus::Failure => Chip::Failed,
    PatronusRobotStatus::Success if it.push_mode == PatronusPushMode::DryRun => Chip::Passed,
    PatronusRobotStatus::Success => Chip::Merged,
    PatronusRobotStatus::Canceled => Chip::Canceled,
    PatronusRobotStatus::Running | PatronusRobotStatus::Canceling | PatronusRobotStatus::Unknown => Chip::Unknown,
  })
}

/// `robot`, the robot of the subject, is of an earlier state of it: it took other commits than the subject has now
/// (`is_outdated`), and the view doesn't say by content that it landed all of the subject as it is (`own_robot_landed`)
fn is_earlier(facts: &StepFacts<'_>, robot: &PatronusRobot) -> bool {
  !facts.own_robot_landed && is_outdated(robot, facts.tip, facts.remote)
}

/// The robot took other commits than the subject has: changed locally since (the remote lacks work), or on the remote.
/// While no remote status compared them, a subject at another tip than the robot's commit has the same commits rebuilt
/// on a newer baseline, or new work: of a merged robot it is new work, as a merge landed only what it took (the view
/// says by content when it landed all of the subject as it is, `own_robot_landed`, which `is_earlier` reads first), and
/// so is a merged robot whose commit Patronus didn't name, which proves nothing; of any other robot the slot keeps it
/// until a remote status tells
fn is_outdated(robot: &PatronusRobot, tip: Option<&str>, remote: Option<RemoteBranch<'_>>) -> bool {
  let merged = robot.status == PatronusRobotStatus::Success && is_pushing(robot);
  let Some(source) = robot.source_revision.as_deref() else {
    return merged;
  };
  if tip == Some(source) {
    return false;
  }
  remote.map_or(merged, |remote| !remote.up_to_date || remote.tip != Some(source))
}

/// The next step of the subject of `facts`: the first row of the table that matches (module docs)
#[must_use]
pub fn next_step(facts: &StepFacts<'_>) -> NextStep {
  let slot = slot(facts);
  let landed = landed_whole(facts, slot);
  let general = start_reason(facts, facts.start, landed.as_ref());
  let dry_run = start_reason(facts, facts.dry_run_start, landed.as_ref());
  let patronus = !matches!(facts.patronus, PatronusAnswer::NotPatronus);
  // no robot starts beside a running one on a push into the target or a merge on GitHub: they wait for it
  let waits = || start_reason(facts, facts.start.or(facts.beside), landed.as_ref());
  let mut step = match facts.route {
    LandingRoute::Push { gate, .. } => push_step(facts, slot, gate, waits(), landed.as_ref()),
    LandingRoute::PullRequest { merge } if merges_on_github(facts.route, patronus) => merge_step(facts, slot, merge, waits(), landed.as_ref()),
    LandingRoute::Patronus { .. } | LandingRoute::PullRequest { .. } => decide(facts, slot, general, dry_run, landed.as_ref()),
  };
  step.landed = landed;
  step.lands = facts.lands;
  // the verdict the facts give now, also while Patronus is pending: a view yet to come may still say by content that
  // the robot landed the subject as it is
  step.earlier_robot = facts.robot.map(|robot| robot.robot).filter(|robot| is_earlier(facts, robot)).map(|robot| robot.id.clone());
  step.unlisted = match facts.listing {
    Listing::Unlisted { why } => why.cloned(),
    Listing::Loading | Listing::Listed => None,
  };
  step
}

/// What landed all of the subject: the view's landed state with nothing after it; before the view, its own robot that
/// merged on the subject as it is (`slot`: its tip, or its remote branch at the robot's commit with what it has)
pub(crate) fn landed_whole(facts: &StepFacts<'_>, slot: Slot) -> Option<Landed> {
  if let Some(landed) = facts.landed.filter(|landed| landed.is_whole()) {
    return Some(landed.clone());
  }
  let robot = facts.robot.filter(|_| slot == Slot::Finished(Chip::Merged))?.robot;
  Some(Landed {
    by: LandedBy::Robots {
      by: vec![facts.subject.robot_of(&robot.id)],
      own: true,
      target: robot.target_branch.clone(),
    },
    after: Vec::new(),
  })
}

/// The reason a start says of what landed all of `subject`
fn landed_reason(subject: &Subject, landed: &Landed) -> Reason {
  match &landed.by {
    LandedBy::Baseline { upstream } => Reason::LandedIn { upstream: upstream.clone() },
    LandedBy::PullRequest { number } => Reason::PullRequestMerged { number: *number },
    LandedBy::Robots { by, own, target } => match subject {
      Subject::Branch { name } => Reason::Landed {
        branch: name.clone(),
        by: by.first().cloned().unwrap_or_else(|| subject.robot_of("")),
        own: *own,
        target: target.clone(),
      },
      Subject::WholeStack { root } => Reason::StackLanded {
        root: root.clone(),
        by: by.clone(),
        own: *own,
        target: target.clone(),
      },
    },
  }
}

/// The reason a subject parked stays local with
fn parked_reason(subject: &Subject, parked: &Parked) -> Reason {
  match subject {
    Subject::Branch { name } => Reason::Parked {
      branch: name.clone(),
      with: parked.with.clone(),
      note: parked.note.clone(),
    },
    Subject::WholeStack { root } => Reason::StackParked {
      root: root.clone(),
      member: parked.with.clone().unwrap_or_else(|| root.clone()),
    },
  }
}

/// Why no start is possible now, whatever the approvals: the first of the reasons of the subject; `start` the reason of
/// the robots for the mode
fn start_reason(facts: &StepFacts<'_>, start: Option<&Reason>, landed: Option<&Landed>) -> Option<StepBlocker> {
  if facts.sync_failed {
    return Some(StepBlocker::SyncFailed {
      problem: facts.problem.map(str::to_owned),
    });
  }
  if facts.commit_count == 0 {
    return Some(StepBlocker::NoCommits);
  }
  if facts.syncing {
    return Some(StepBlocker::Syncing);
  }
  let rule = facts
    .parked
    .map(|parked| parked_reason(facts.subject, parked))
    .or_else(|| start.cloned())
    .or_else(|| landed.map(|landed| landed_reason(facts.subject, landed)))?;
  Some(StepBlocker::Rule { reason: rule })
}

/// A step of `row` and `kind` with its blockers, nothing else
const fn step(row: StepRow, kind: StepKind, safe_push: Option<StepBlocker>, dry_run: Option<StepBlocker>) -> NextStep {
  NextStep {
    row,
    wait: kind.is_wait(),
    kind,
    safe_push,
    dry_run,
    needs_readiness: false,
    stale_readiness: false,
    landed: None,
    retarget: None,
    without_review: None,
    lands: 1,
    unlisted: None,
    earlier_robot: None,
  }
}

/// Row 1: nothing to start now, the Status cell says why
const fn settled(general: Option<StepBlocker>, dry_run: Option<StepBlocker>) -> NextStep {
  step(StepRow::One, StepKind::Settled, general, dry_run)
}

/// Row 0: `fact` has no answer yet; every Safe Push says it, a Dry Run only while Patronus hasn't answered
fn pending(fact: StepFact, general: Option<StepBlocker>, dry_run: Option<StepBlocker>) -> NextStep {
  let dry_run = if fact == StepFact::Patronus { dry_run.or(Some(StepBlocker::Step)) } else { dry_run };
  NextStep {
    needs_readiness: fact == StepFact::Readiness,
    ..step(StepRow::Zero, StepKind::Pending { fact }, general.or(Some(StepBlocker::Step)), dry_run)
  }
}

/// Row 0 of a failed read: what helps (a login to copy, a refresh), else the restart of the robot disabled with the
/// failure; while Patronus fails every Dry Run says it too
fn unavailable(facts: &StepFacts<'_>, failure: &StepFailure, general: Option<StepBlocker>, dry_run: Option<StepBlocker>) -> NextStep {
  let help = match failure {
    StepFailure::NotLoggedIn => Some(StepHelp::CopyLoginCommand),
    StepFailure::PatronusError { .. } | StepFailure::ViewFailed { .. } => Some(StepHelp::RefreshPatronus),
    StepFailure::ProblemsFailed { .. } => None,
  };
  let robot_id = facts.robot.filter(|robot| help.is_none() && robot.restart).map(|robot| robot.robot.id.clone());
  let dry_run = if failure.fact() == StepFact::Patronus {
    dry_run.or(Some(StepBlocker::Step))
  } else {
    dry_run
  };
  let kind = StepKind::Unavailable {
    failure: failure.clone(),
    help,
    robot_id,
  };
  step(StepRow::Zero, kind, general.or(Some(StepBlocker::Step)), dry_run)
}

/// The robot of the subject failed and Patronus hasn't told why yet: a restart may fail again for the approvals
pub(crate) fn problems_pending(robot: Option<StepRobot<'_>>) -> bool {
  robot.is_some_and(|robot| robot.robot.status == PatronusRobotStatus::Failure && robot.needs_review.is_none() && robot.problems_failed.is_none())
}

/// Patronus didn't give why the robot of the subject failed
pub(crate) fn problems_failed(robot: Option<StepRobot<'_>>) -> Option<StepFailure> {
  let robot = robot.filter(|robot| robot.robot.status == PatronusRobotStatus::Failure)?;
  Some(StepFailure::ProblemsFailed {
    message: robot.problems_failed?.to_owned(),
  })
}

/// The facts of a subject that only the span hold of a robot a Safe Push starts beside holds (`StepFacts::beside`, one
/// that lands it with more), with that hold lifted; `None` while anything else holds it, or a start is refused
fn kept_hold_only<'a>(facts: &StepFacts<'a>, slot: Slot, landed: Option<&Landed>) -> Option<StepFacts<'a>> {
  let free = StepFacts { held: false, ..*facts };
  let answers = matches!(facts.patronus, PatronusAnswer::Answers { failure: None });
  let kept = matches!(facts.beside, Some(Reason::Descendant { .. }));
  (facts.held && kept && answers && facts.start.is_none() && slot != Slot::None && !holds_still(&free, slot, landed)).then_some(free)
}

/// Row 1: the subject has nothing to start now, and its Status cell says why
const fn is_settled(facts: &StepFacts<'_>, slot: Slot, landed: Option<&Landed>) -> bool {
  !matches!(facts.patronus, PatronusAnswer::Answers { .. }) || matches!(slot, Slot::None) || holds_still(facts, slot, landed)
}

/// Row 1‴: its own Safe Push runs (not a Dry Run, not canceling), and nothing but that robot holds the subject still,
/// while its restart helps, which the robot offers only then (`holds::restart_action`): it took an older commit and the
/// remote lacks the work of the subject (the restart cancels it, pushes, restarts), or a required check of it failed.
/// The Status cell keeps the robot; a running robot on the subject as it is, which lands it, keeps row 1
fn running_restart(facts: &StepFacts<'_>, slot: Slot, landed: Option<&Landed>, general: Option<&StepBlocker>, dry_run: Option<&StepBlocker>) -> Option<NextStep> {
  let Slot::Running {
    dry_run: false, canceling: false, ..
  } = slot
  else {
    return None;
  };
  let robot = facts.robot.filter(|robot| robot.restart)?;
  // its own robot holds it: that hold is the robot the restart replaces
  let still = StepFacts { held: false, ..*facts };
  let only_its_robot = !(still.syncing || still.sync_failed || still.commit_count == 0 || still.blocked || still.parked.is_some() || landed.is_some());
  only_its_robot.then(|| {
    step(
      StepRow::OneTriplePrime,
      StepKind::Restart { robot_id: robot.robot.id.clone() },
      general.cloned(),
      dry_run.cloned(),
    )
  })
}

/// What the Status cell says of a subject that lands nothing now, on every route: a sync, a failure, no commits, a block,
/// a hold, parked, landed, its robot running
const fn holds_still(facts: &StepFacts<'_>, slot: Slot, landed: Option<&Landed>) -> bool {
  facts.syncing || facts.sync_failed || facts.commit_count == 0 || facts.blocked || facts.held || facts.parked.is_some() || landed.is_some() || matches!(slot, Slot::Running { .. })
}

fn decide(facts: &StepFacts<'_>, slot: Slot, general: Option<StepBlocker>, dry_run: Option<StepBlocker>, landed: Option<&Landed>) -> NextStep {
  let failure = match facts.patronus {
    // before the answer of Patronus nobody knows whether it lands the subject, nor what its robots hold and land; what
    // the sync tells and a robot it listed (one that runs, one that merged) still say why nothing starts
    PatronusAnswer::Pending => {
      return if general.is_some() || matches!(slot, Slot::Running { .. } | Slot::Finished(Chip::Merged)) {
        settled(general, dry_run)
      } else if let Some(refusals) = declared_needs(facts) {
        // the order the user declared needs no answer: row 1′ says it before Patronus answers
        needs_step(facts, refusals, general, dry_run, || None)
      } else {
        pending(StepFact::Patronus, general, dry_run)
      };
    }
    // the surfaces offer a start only where Patronus answers: the blockers stay those of the subject
    PatronusAnswer::NotPatronus if slot == Slot::None => return step(StepRow::NoSlot, StepKind::Hidden, general, dry_run),
    PatronusAnswer::NotPatronus => None,
    PatronusAnswer::Answers { failure } => failure,
  };
  if failure.is_none()
    && let Some(restart) = running_restart(facts, slot, landed, general.as_ref(), dry_run.as_ref())
  {
    return restart;
  }
  if is_settled(facts, slot, landed) {
    // held only by the span hold of a robot a Safe Push keeps running beside it: the Status cell says the hold, the
    // Safe Push asks to keep it running, held back by the rows past 1 only (the approvals, a draft, another base)
    if let Some(free) = kept_hold_only(facts, slot, landed) {
      let rows = decide(&free, slot, general.clone(), dry_run.clone(), landed);
      return NextStep {
        safe_push: rows.safe_push,
        needs_readiness: rows.needs_readiness,
        stale_readiness: rows.stale_readiness,
        without_review: rows.without_review,
        ..settled(general, dry_run)
      };
    }
    return settled(general, dry_run);
  }
  // Patronus answers with a failure: its robots are unknown, no start is decided on them
  if let Some(failure) = failure
    && general.is_none()
  {
    return unavailable(facts, failure, general, dry_run);
  }
  let needs = match facts.needs {
    Needs::Known(refusals) if !refusals.is_empty() => Some(refusals),
    _ => None,
  };
  // the rows past 1′ read the pull requests and why a robot failed: a reason of the subject that holds every start
  // back says more than "Checking…"
  if needs.is_none() && general.is_none() {
    let waits = if matches!(facts.listing, Listing::Loading) {
      Some(StepFact::PullRequests)
    } else if matches!(facts.needs, Needs::Computing) {
      Some(StepFact::LandingNeeds)
    } else {
      problems_pending(facts.robot).then_some(StepFact::RobotProblems)
    };
    if let Some(fact) = waits {
      return pending(fact, general, dry_run);
    }
    // why the robot failed is unknown: a restart may fail again for the approvals
    if failure.is_none()
      && let Some(failed) = problems_failed(facts.robot)
    {
      return unavailable(facts, &failed, general, dry_run);
    }
  }
  if let Some(refusals) = needs {
    // row 1′: the Safe Push stays enabled, its popover says why before the start; its own failed robot restarts after
    // the landing it waits for only where the rows past it offer that restart (`offered_restart`)
    let rows = Rows::of(facts, slot, general.clone(), dry_run.clone());
    return needs_step(facts, refusals, general, dry_run, || offered_restart(&rows.decide()).map(str::to_owned));
  }
  // row 1″: the work of someone else on the remote branch comes in before any push drops it; the Safe Push stays
  // enabled, its start asks before a push that drops it
  if let Some(count) = facts.remote.map(|remote| remote.others).filter(|others| *others > 0) {
    return step(StepRow::OneDoublePrime, StepKind::PickRemoteCommits { count }, general, dry_run);
  }
  Rows::of(facts, slot, general, dry_run).decide()
}

/// The step of a repository that lands by a push of the copy into the target (the module's header): row 1 while the
/// Status cell says why nothing lands now, row 0 while the gate of the route has no answer (a reason of the subject
/// outranks it), then the pull requests GitHub lists and the landing needs, 1′ and 1″, then the row `push` with the
/// refusal of the gate as its blocker; a Dry Run is never offered, Patronus runs it
fn push_step(facts: &StepFacts<'_>, slot: Slot, gate: &RouteGate, general: Option<StepBlocker>, landed: Option<&Landed>) -> NextStep {
  let dry_run = Some(StepBlocker::Rule {
    reason: Reason::DryRunNeedsPatronus,
  });
  if holds_still(facts, slot, landed) {
    return settled(general, dry_run);
  }
  // An in-flight landing leaves the gate open so the action queues. BaselineAhead means the target moved outside the
  // session.
  // Row push′: the copy is built on the commit before the new ones of the fetched baseline, the update builds it anew
  if let RouteGate::Refused {
    reason: reason @ Reason::BaselineAhead { upstream },
  } = gate
  {
    let blocker = general.or_else(|| Some(StepBlocker::Rule { reason: reason.clone() }));
    return step(StepRow::PushPrime, StepKind::UpdateProject { upstream: upstream.clone() }, blocker, dry_run);
  }
  let blocker = match gated(facts, gate, general, dry_run.as_ref()) {
    Ok(blocker) => blocker,
    Err(step) => return *step,
  };
  if blocker.is_none() {
    // whether CI passed on the tip, what the build needs: never a push a later answer holds back
    if matches!(facts.listing, Listing::Loading) {
      return pending(StepFact::PullRequests, None, dry_run);
    }
    if matches!(facts.needs, Needs::Computing) {
      return pending(StepFact::LandingNeeds, None, dry_run);
    }
  }
  if let Some(count) = facts.remote.map(|remote| remote.others).filter(|others| *others > 0) {
    return step(StepRow::OneDoublePrime, StepKind::PickRemoteCommits { count }, blocker, dry_run);
  }
  step(StepRow::Push, StepKind::PushToBaseline { target: facts.target.to_owned() }, blocker, dry_run)
}

/// The blocker of the start of a landing without a robot by the gate of its route (its refusal behind `general`, the
/// reason of the subject), or the step before it: row 0 while the gate waits (a reason of the subject outranks it), row 1′
/// while the build of what lands needs a branch outside it (the start stays enabled, its popover says why)
fn gated(facts: &StepFacts<'_>, gate: &RouteGate, general: Option<StepBlocker>, dry_run: Option<&StepBlocker>) -> Result<Option<StepBlocker>, Box<NextStep>> {
  let refused = match gate {
    RouteGate::Refused { reason } => Some(StepBlocker::Rule { reason: reason.clone() }),
    // the order the user declared needs no answer of the gate: row 1′ says it while the gate waits
    RouteGate::Wait { fact, .. } if general.is_none() && declared_needs(facts).is_none() => {
      let fact = match fact {
        RouteFact::Permission => StepFact::Permission,
        RouteFact::TargetRules => StepFact::TargetRules,
      };
      return Err(Box::new(pending(fact, general, dry_run.cloned())));
    }
    RouteGate::Wait { .. } | RouteGate::Open | RouteGate::Confirm { .. } => None,
  };
  let blocker = general.or(refused);
  if let Needs::Known(refusals) = facts.needs
    && !refusals.is_empty()
  {
    return Err(Box::new(needs_step(facts, refusals, blocker, dry_run.cloned(), || None)));
  }
  Ok(blocker)
}

/// Row 1′ of `refusals`, the needs of the subject: a wait for the landing of what they need while every edge of them
/// waits for a running Safe Push (`after_landing`, `restart` the robot whose restart the rows past 1′ offer), else the
/// need, its edges for the words
fn needs_step(
  facts: &StepFacts<'_>,
  refusals: &[LandingRefusal],
  general: Option<StepBlocker>,
  dry_run: Option<StepBlocker>,
  restart: impl FnOnce() -> Option<String>,
) -> NextStep {
  let kind = after_landing(facts, refusals, restart)
    .or_else(|| lands_with(facts, refusals))
    .unwrap_or_else(|| needs_branch(facts, refusals));
  step(StepRow::OnePrime, kind, general, dry_run)
}

/// The need the row names: the edges with their refusals, those of a cycle last. Another subject lands a cycle, and it
/// needs the other branches too, so the first of them is what to do
fn needs_branch(facts: &StepFacts<'_>, refusals: &[LandingRefusal]) -> StepKind {
  let mut refusals = refusals.to_vec();
  refusals.sort_by_key(|refusal| matches!(refusal.fix(), Some(LandingFix::Start { .. })));
  let mut edges = facts.edges.to_vec();
  edges.sort_by_key(|edge| edge.state == EdgeState::Cycle);
  StepKind::NeedsBranch { refusals, edges }
}

/// The subject a branch lands with, whose own row starts it (`StepKind::LandsWith`), so no other row offers that start:
/// - every edge of its needs is a cycle: the subject whose start lands both (`LandingFix::Start`), the whole stack when
///   one of them asks for it, as it lands the others too;
/// - the root's row hosts its whole stack (`StackUnit`), and every other edge is one of the unit, which that row shows
///   once and fixes: the whole stack, which meets a cycle too.
///
/// A need neither has (of the branch alone, a lost binding) is its own
fn lands_with(facts: &StepFacts<'_>, refusals: &[LandingRefusal]) -> Option<StepKind> {
  if refusals.iter().any(|refusal| matches!(refusal, LandingRefusal::LostBinding { .. })) {
    return None;
  }
  let starts = || {
    facts.edges.iter().filter_map(|edge| match &edge.fix {
      Some(LandingFix::Start { subject }) if edge.state == EdgeState::Cycle => Some(subject),
      _ => None,
    })
  };
  let with = if starts().count() == facts.edges.len() {
    starts().find(|subject| matches!(subject, Subject::WholeStack { .. })).or_else(|| starts().next())?.clone()
  } else {
    let unit = facts.unit?;
    let carried = |edge: &LandingEdge| edge.state == EdgeState::Cycle || unit.edges.iter().any(|it| it.needed == edge.needed && it.kind == edge.kind);
    if !facts.edges.iter().all(carried) {
      return None;
    }
    Subject::whole_stack(unit.root)
  };
  Some(StepKind::LandsWith {
    with,
    needed: facts.edges.first()?.needed.clone(),
    edges: facts.edges.to_vec(),
  })
}

/// The wait of a subject whose every need is of an edge that waits for a running Safe Push (`EdgeState::Waits`): it
/// lands after the branch of the first, as a start beside it fails; a lost binding is of no edge and keeps the need.
/// Its own failed robot restarts after it too where its row would offer that restart without the need (`restart`, rows 2
/// and 3: never one that waits for approvals, a hold or a landing ancestor)
pub(crate) fn after_landing(facts: &StepFacts<'_>, refusals: &[LandingRefusal], restart: impl FnOnce() -> Option<String>) -> Option<StepKind> {
  let first = facts.edges.first()?;
  let EdgeState::Waits { robot } = &first.state else {
    return None;
  };
  let waits = facts.edges.iter().all(|edge| matches!(edge.state, EdgeState::Waits { .. }));
  if !waits || refusals.iter().any(|refusal| matches!(refusal, LandingRefusal::LostBinding { .. })) {
    return None;
  }
  Some(StepKind::AfterLanding {
    needed: first.needed.clone(),
    robot: robot.clone(),
    edges: facts.edges.to_vec(),
    restart: restart(),
  })
}

/// The robot whose restart `step` offers: rows 2 and 3 (`StepKind::Restart`) where nothing holds the start back, a
/// stale answer of the readiness aside (its action waits for the new one only). The one decision of "a restart helps
/// now" that the row of a branch, an edge that needs that branch (`EdgeState::NeededFailed`), the landing plan and
/// "Restart after" read alike: a restart one of them offers and the robot's own action refuses is no restart
#[must_use]
pub fn offered_restart(step: &NextStep) -> Option<&str> {
  match (&step.kind, &step.safe_push) {
    (StepKind::Restart { robot_id }, None | Some(StepBlocker::StaleReadiness)) => Some(robot_id),
    _ => None,
  }
}

/// The needs of the subject while one of them is an order the user declared (`LandingRefusal::UnlandedNeed`): every
/// refusal it knows, which row 1′ names. A declaration is read of the repository, so it waits for no answer of Patronus
/// or of the gate of the route (row 0); a reason of the subject (row 1) still outranks it
fn declared_needs<'a>(facts: &StepFacts<'a>) -> Option<&'a [LandingRefusal]> {
  match facts.needs {
    Needs::Known(refusals) if refusals.iter().any(|refusal| matches!(refusal, LandingRefusal::UnlandedNeed { .. })) => Some(refusals),
    _ => None,
  }
}

/// The step of a repository that lands by a merge of the pull request on GitHub (the module's header): rows 1, 0, 1′
/// and 1″ as `push_step`, then what GitHub tells of a merge of the pull request (`land_direct::merge_of`), the refusal
/// of the gate the blocker of the merge
fn merge_step(facts: &StepFacts<'_>, slot: Slot, gate: &RouteGate, general: Option<StepBlocker>, landed: Option<&Landed>) -> NextStep {
  let dry_run = Some(StepBlocker::Rule {
    reason: Reason::DryRunNeedsPatronus,
  });
  if holds_still(facts, slot, landed) {
    return settled(general, dry_run);
  }
  let blocker = match gated(facts, gate, general, dry_run.as_ref()) {
    Ok(blocker) => blocker,
    Err(step) => return *step,
  };
  // which pull request merges, whether CI passed, what the build needs: never a merge a later answer holds back
  if !matches!(facts.listing, Listing::Listed) {
    return pending(StepFact::PullRequests, blocker, dry_run);
  }
  if blocker.is_none() && matches!(facts.needs, Needs::Computing) {
    return pending(StepFact::LandingNeeds, None, dry_run);
  }
  if let Some(count) = facts.remote.map(|remote| remote.others).filter(|others| *others > 0) {
    return step(StepRow::OneDoublePrime, StepKind::PickRemoteCommits { count }, blocker, dry_run);
  }
  let pull_request = facts.pull_request.map(|it| it.pull_request);
  let base = facts.pull_request.and_then(|it| it.base).cloned().unwrap_or(PullRequestBase::Target);
  let target = facts.target;
  let below = pull_request.map_or_default(|pull_request| facts.listed.map_or_default(|listed| layers_below(listed.values(), pull_request)));
  match merge_of(pull_request, |_| base, facts.tip, facts.merge_methods, target, &below) {
    MergeAnswer::NoPullRequest => {
      // its pull request merged into another branch (a parent's) is why the target lacks it
      let reason = pull_request
        .and_then(|pull_request| merged_elsewhere(pull_request, target))
        .unwrap_or_else(|| Reason::NoPullRequestToMerge {
          branch: facts.subject.name().to_owned(),
        });
      step(StepRow::PullRequest, StepKind::OpenPullRequest, blocker.or(Some(StepBlocker::Rule { reason })), dry_run)
    }
    MergeAnswer::OtherBase { pull_request, base } => {
      let number = pull_request.number;
      let retarget = Some(StepRetarget {
        number,
        base: pull_request.base_ref_name.clone(),
        target: target.to_owned(),
      });
      let base_name = pull_request.base_ref_name.clone();
      let reason = Reason::OtherBase {
        number,
        base: base_name.clone(),
        target: target.to_owned(),
      };
      let (row, kind) = match base {
        PullRequestBase::Virtual { .. } => (StepRow::Five, StepKind::Retarget { number, base: base_name }),
        PullRequestBase::Other { .. } | PullRequestBase::Target | PullRequestBase::Layer { .. } => (StepRow::FivePrime, StepKind::OtherBase { number, base: base_name }),
      };
      NextStep {
        retarget,
        ..step(row, kind, blocker.or(Some(StepBlocker::Rule { reason })), dry_run)
      }
    }
    MergeAnswer::Waits { .. } => pending(StepFact::MergeState, blocker, dry_run),
    // a layer outside a stack of GitHub: its link is the step, its merge would land nothing
    MergeAnswer::Held {
      reason: Reason::LayerNotLinked { number, .. },
      ..
    } => step(StepRow::Five, StepKind::LinkStack { number }, blocker, dry_run),
    MergeAnswer::Held { number, reason } => step(
      StepRow::MergeDoublePrime,
      StepKind::MergeHeld { number },
      blocker.or(Some(StepBlocker::Rule { reason })),
      dry_run,
    ),
    MergeAnswer::Merge { number, method, auto, .. } => step(StepRow::Merge, StepKind::MergePullRequest { number, auto, method }, blocker, dry_run),
    MergeAnswer::AutoMerging { number, method } => step(StepRow::MergePrime, StepKind::AutoMerging { number, method }, blocker.or(Some(StepBlocker::Step)), dry_run),
  }
}

/// The readiness of a subject as the step reads it: none while it loads or nobody asked; a failed read is
/// `unavailable`, never a stale answer the start would wait on; `stale` while it is asked again for new inputs and while
/// it is the value of the cached frame
fn readiness_of(fact: Option<&Fact<SubjectReadiness>>) -> Option<(ReviewReadiness, bool)> {
  let fact = fact?;
  let failure = match &fact.state {
    FactState::Loading | FactState::Unknown => return None,
    FactState::Unavailable { reason } | FactState::Stale { reason: Some(reason) } => Some(reason),
    FactState::Fresh | FactState::Stale { reason: None } | FactState::Cached => None,
  };
  if let Some(reason) = failure {
    let unavailable = if reason.code == ErrorCode::NotLoggedIn {
      UnavailableReadinessReason::NotLoggedIn
    } else {
      UnavailableReadinessReason::Error
    };
    return Some((
      ReviewReadiness::Unavailable {
        reason: unavailable,
        message: reason.message.clone(),
      },
      false,
    ));
  }
  let value = fact.value.as_ref()?;
  Some((value.readiness.clone(), fact.state != FactState::Fresh))
}

/// Rows 2 to 11 of a subject that can start; `general` is why a start can't whatever the approvals
struct Rows<'f, 'a> {
  facts: &'f StepFacts<'a>,
  slot: Slot,
  general: Option<StepBlocker>,
  dry_run: Option<StepBlocker>,
  /// The open pull request, while GitHub lists them
  open: Option<StepPullRequest<'a>>,
  /// The readiness, while GitHub lists the pull requests: without them the approvals are unknown
  readiness: Option<ReviewReadiness>,
  /// The answer of the readiness is stale: a new one loads
  stale: bool,
  /// Patronus judges the local commits: a subject on GitHub is asked, pushed or not
  asks: bool,
}

impl<'f, 'a> Rows<'f, 'a> {
  fn of(facts: &'f StepFacts<'a>, slot: Slot, general: Option<StepBlocker>, dry_run: Option<StepBlocker>) -> Self {
    let asks = matches!(facts.listing, Listing::Listed);
    let answer = readiness_of(facts.readiness);
    Self {
      facts,
      slot,
      general,
      dry_run,
      open: facts.pull_request.filter(|it| asks && it.pull_request.state == PullRequestState::Open),
      readiness: answer.as_ref().filter(|_| asks).map(|(readiness, _)| readiness.clone()),
      // an answer the rows don't read holds nothing back: nothing asks it (`wanted` reads `needs_readiness`)
      stale: asks && answer.is_some_and(|(_, stale)| stale),
      asks,
    }
  }

  /// A step of these rows, its blockers the subject's, or the step's own reason behind them
  fn step(&self, row: StepRow, kind: StepKind, own_reason: bool) -> NextStep {
    let safe_push = self.general.clone().or_else(|| own_reason.then_some(StepBlocker::Step));
    step(row, kind, safe_push, self.dry_run.clone())
  }

  /// A step that depends on the readiness: the session asks it; a step of a stale answer stays, its action waits for
  /// the new one
  fn judged(&self, mut step: NextStep) -> NextStep {
    step.needs_readiness = self.asks;
    if self.stale {
      step.stale_readiness = true;
      step.safe_push = step.safe_push.or(Some(StepBlocker::StaleReadiness));
    }
    step
  }

  /// The readiness the rows read has no answer yet: they wait for it; a start waits for it itself
  const fn unanswered(&self) -> bool {
    self.asks && self.readiness.is_none() && self.general.is_none()
  }

  const fn approved(&self) -> bool {
    matches!(self.readiness, Some(ReviewReadiness::Approved { .. } | ReviewReadiness::NotRequired))
  }

  const fn unjudged(&self) -> bool {
    matches!(self.readiness, Some(ReviewReadiness::Unknown { .. } | ReviewReadiness::Unavailable { .. }))
  }

  /// "Safe Push" of row 11 (row 2 where Patronus can't restart, row 3 approved outside the robot's pull request); row 11′
  /// while a running robot lands an ancestor of it (`StepFacts::beside`): it lands after that robot, or starts beside it
  fn safe_push(&self, row: StepRow) -> NextStep {
    match self.facts.beside {
      Some(reason @ Reason::Ancestor { landing, .. }) if row == StepRow::Eleven => self.step(
        StepRow::ElevenPrime,
        StepKind::AfterAncestor {
          robot: landing.clone(),
          reason: reason.clone(),
        },
        false,
      ),
      _ => self.step(row, StepKind::SafePush, false),
    }
  }
}

impl Rows<'_, '_> {
  fn decide(&self) -> NextStep {
    if let (Slot::Finished(chip), Some(robot)) = (self.slot, self.facts.robot) {
      let id = &robot.robot.id;
      match chip {
        // row 2; while a robot of a branch below lands a part of it, the failure waits for that robot: the steps of its
        // pull request stay, the Safe Push says why it waits
        Chip::Failed | Chip::Canceled if !self.facts.landing_part => {
          return if robot.restart {
            self.step(StepRow::Two, StepKind::Restart { robot_id: id.clone() }, false)
          } else {
            self.safe_push(StepRow::Two)
          };
        }
        Chip::NeedsReview => {
          // a review bot asks for a person; else the mark of its pull request starts it again once a new approval of
          // its head arrives
          if let Some(step) = self.person_asked().or_else(|| self.armed()) {
            return step;
          }
          if self.unanswered() {
            return pending(StepFact::Readiness, self.general.clone(), self.dry_run.clone());
          }
          // row 3: the restart keeps the pull request of the robot, it counts the approvals it has by now
          let started_from = robot.robot.pull_request.as_ref().map(|pull_request| pull_request.number);
          let linked = self.open.is_some_and(|open| into_target(open) && started_from == Some(open.pull_request.number));
          if linked && self.approved() && robot.restart {
            return self.judged(self.step(StepRow::Three, StepKind::Restart { robot_id: id.clone() }, false));
          }
          // nobody can tell whether the approvals count: a restart may fail again, the pull request collects them
          if self.readiness.is_none() || self.unjudged() {
            let number = self.open.map(|open| open.pull_request.number);
            return self.judged(if number.is_some() || self.facts.repository {
              self.step(StepRow::Three, StepKind::RobotPullRequest { number }, false)
            } else {
              self.safe_push(StepRow::Three)
            });
          }
        }
        Chip::Failed | Chip::Canceled | Chip::Merged | Chip::Passed | Chip::Unknown => {}
      }
    }
    if let Some(open) = self.open {
      let number = open.pull_request.number;
      // row 5: Patronus merges a pull request into its base, so a start from it would not land in the target
      if !into_target(open) {
        let base = open.pull_request.base_ref_name.clone();
        let retarget = Some(StepRetarget {
          number,
          base: base.clone(),
          target: self.facts.target.to_owned(),
        });
        // a parent's branch: every pull request of a virtual branch goes into the target, a start retargets it first
        // (D11); another base may be meant (a release branch): the step opens it, the retarget is in "⋯"
        let (row, kind, own) = if self.facts.subject.is_whole_stack() || !matches!(open.base, Some(PullRequestBase::Virtual { .. })) {
          (StepRow::FivePrime, StepKind::OtherBase { number, base }, true)
        } else {
          (StepRow::Five, StepKind::Retarget { number, base }, false)
        };
        return NextStep {
          retarget,
          ..self.step(row, kind, own)
        };
      }
      // row 6
      if open.pull_request.is_draft {
        return self.step(StepRow::Six, StepKind::Draft { number }, true);
      }
      // row 10″: marked Safe Push When Approved, the wait for a new approval of its head; changes requested stay the
      // user's fix
      if changes_requested_by(open.pull_request).is_empty()
        && let Some(step) = self.person_asked().or_else(|| self.armed())
      {
        return step;
      }
      // row 7″: Patronus can't judge the approvals, every missing group is the user's, nobody approved the head since
      // the last Safe Push: Safe Push marks the pull request
      if self.unjudged()
        && let Some(step) = self.arms(Some(open.pull_request))
      {
        return step;
      }
      // rows 8′ and 10′: Patronus can't judge the approvals, GitHub tells what the pull request waits for; the start
      // stays possible, it checks them
      if self.unjudged()
        && let Some(step) = self.unjudged_wait(open.pull_request)
      {
        return self.judged(step);
      }
    }
    if self.unanswered() {
      return pending(StepFact::Readiness, self.general.clone(), self.dry_run.clone());
    }
    if let Some(ReviewReadiness::Missing { groups, reason, .. }) = &self.readiness {
      return self.judged(self.missing(groups, *reason));
    }
    // row 11; row 3 for a robot whose approvals arrived, but not in the pull request it was started from. GitHub signed
    // out or failing leaves row 7 possible: the start without review stays the user's choice
    let unlisted = matches!(self.facts.listing, Listing::Unlisted { why: Some(_) });
    NextStep {
      without_review: unlisted.then(|| WithoutReview { blocker: self.general.clone() }),
      ..self.judged(self.safe_push(StepRow::Eleven))
    }
  }

  /// Rows 8′ and 10′: a reviewer requested changes, or GitHub waits for a requested reviewer; `None` without a wait
  fn unjudged_wait(&self, pull_request: &PullRequest) -> Option<NextStep> {
    let number = pull_request.number;
    let by = changes_requested_by(pull_request);
    if !by.is_empty() {
      return Some(self.step(StepRow::EightPrime, StepKind::ChangesRequestedUnjudged { number, by }, false));
    }
    let reviewers: Vec<String> = waiting_reviewers(&pull_request.reviewers).into_iter().cloned().collect();
    (!reviewers.is_empty()).then(|| self.step(StepRow::TenPrime, StepKind::AwaitingUnjudged { number, reviewers }, false))
  }

  /// The groups whose approval is missing as the answer of Patronus names them, of a `missing` answer its groups
  fn missing_names(&self) -> Option<Vec<String>> {
    if let Some(ReviewReadiness::Missing { groups, .. }) = &self.readiness {
      return Some(groups.iter().map(|group| group.name.clone()).collect());
    }
    let requirement = self.facts.readiness.and_then(|fact| fact.value.as_ref()).and_then(|answer| answer.requirement.as_ref());
    missing_groups(requirement)
  }

  /// When the last Safe Push of the subject started, of the robot its row shows
  fn last_safe_push(&self) -> Option<u32> {
    self
      .facts
      .robot
      .map(|robot| robot.robot)
      .filter(|robot| robot.push_mode != PatronusPushMode::DryRun)
      .map(|robot| robot.start_time)
  }

  /// Row 9″: a review bot asks for a person to read the open pull request (`PullRequest::bot_verdict`) while Patronus
  /// doesn't say the approvals are there: Request Review…, the start stays possible (Patronus judges it); `None` without
  /// a verdict
  fn person_asked(&self) -> Option<NextStep> {
    let open = self.open?;
    let verdict = open.pull_request.bot_verdict.as_ref().filter(|_| !self.approved())?;
    let kind = StepKind::PersonAsked {
      number: open.pull_request.number,
      by: verdict.login.clone(),
      url: verdict.url.clone(),
      groups: self.missing_names().unwrap_or_default(),
      armed: open.pull_request.armed.is_some(),
    };
    Some(self.judged(self.step(StepRow::NineDoublePrime, kind, false)))
  }

  /// Row 10″ of a pull request marked Safe Push When Approved, the wait for a new approval of its head; `None` of
  /// one without the mark. The start stays the user's too, the approval starts it by itself
  fn armed(&self) -> Option<NextStep> {
    let open = self.open.filter(|_| !self.approved())?;
    open.pull_request.armed?;
    // the commits the remote lacks: the approval saw the head without them, the push asks for their review
    let state = match (approval_is_new(open.pull_request, self.last_safe_push()), self.facts.remote) {
      (false, _) => ArmWait::Waiting,
      (true, Some(remote)) if !remote.up_to_date => ArmWait::NeedsPush,
      (true, _) => ArmWait::Starting,
    };
    let kind = StepKind::StartsWhenApproved {
      number: open.pull_request.number,
      groups: self.missing_names().unwrap_or_default(),
      state,
    };
    Some(self.judged(self.step(StepRow::TenDoublePrime, kind, false)))
  }

  /// Row 7″: every group whose approval is missing is one the user named, and no approval of the head since the last
  /// Safe Push: Safe Push marks the pull request (`open`, else the one it opens); `None` otherwise
  fn arms(&self, open: Option<&PullRequest>) -> Option<NextStep> {
    let groups = self.missing_names()?;
    if !arms_by_default(Some(&groups), self.facts.auto_groups) || open.is_some_and(|open| approval_is_new(open, self.last_safe_push())) {
      return None;
    }
    let kind = StepKind::SafePushWhenApproved {
      number: open.map(|open| open.number),
      groups,
    };
    Some(self.judged(self.step(StepRow::SevenDoublePrime, kind, false)))
  }

  /// Rows 7 to 10: the approvals that count are missing, where they can come from
  fn missing(&self, groups: &[MissingReviewGroup], reason: MissingApprovalsReason) -> NextStep {
    let no_changes_requested = groups.iter().all(|group| group.changes_requested_by.is_empty());
    if let Some(step) = self.person_asked().filter(|_| no_changes_requested) {
      return step;
    }
    if let Some(step) = self.arms(self.open.map(|open| open.pull_request)).filter(|_| no_changes_requested) {
      return step;
    }
    // rows 7 to 10 offer a Safe Push without review: through the API with a profile that skips the review, beside an
    // open pull request too, whose approvals such a start doesn't count
    let without_review = |step: NextStep| NextStep {
      without_review: Some(WithoutReview { blocker: self.general.clone() }),
      ..step
    };
    let Some(open) = self.open else {
      // row 7: a start through the API counts no approval; the pull request of the whole stack collects the approvals
      // of its own Safe Push only
      let kind = StepKind::CreatePullRequest {
        groups: groups.to_vec(),
        stack: self.facts.stack_pull_request.cloned(),
        repository: self.facts.repository,
      };
      return without_review(self.step(StepRow::Seven, kind, true));
    };
    let number = open.pull_request.number;
    let groups = with_requested_on_pull_request(groups, &waiting_reviewers(&open.pull_request.reviewers));
    // row 8: only the changes requested by a member of a group still short of approvals block, as Patronus decides
    if groups.iter().any(|group| !group.changes_requested_by.is_empty()) {
      return without_review(self.step(StepRow::Eight, StepKind::ChangesRequested { number, groups }, true));
    }
    // row 9: nobody of a group can approve (no request helps), or a group asks fewer people than it needs
    let no_eligible = reason == MissingApprovalsReason::NoEligibleReviewer;
    if no_eligible || groups.iter().any(is_short_of_requests) {
      let short: Vec<MissingReviewGroup> = groups.iter().filter(|group| is_short_of_requests(group)).cloned().collect();
      let groups = if short.is_empty() { groups } else { short };
      return without_review(self.step(StepRow::Nine, StepKind::RequestReview { number, groups, no_eligible }, true));
    }
    // row 10
    without_review(self.step(StepRow::Ten, StepKind::Awaiting { number, groups }, true))
  }
}

/// An open pull request merges into the target, or its base is unknown
fn into_target(open: StepPullRequest<'_>) -> bool {
  open.base.is_none_or(|base| matches!(base, PullRequestBase::Target))
}

/// The reviewers whose latest review requests changes and who weren't asked again since; bots left out
pub(crate) fn changes_requested_by(pull_request: &PullRequest) -> Vec<String> {
  pull_request
    .reviewers
    .iter()
    .filter(|reviewer| reviewer.state == ReviewerState::ChangesRequested && !reviewer.requested && !crate::readiness::is_bot(&reviewer.login))
    .map(|reviewer| reviewer.login.clone())
    .collect()
}

/// A missing group asks fewer people than the approvals it still needs: waiting can't satisfy it, Request Review… can
fn is_short_of_requests(group: &MissingReviewGroup) -> bool {
  u32::try_from(group.requested.len()).unwrap_or(u32::MAX) < group.needed.unwrap_or(1)
}

/// The groups with the review requests the pull request has now: a suggested member GitHub waits for (`waiting`) is
/// requested. Patronus is asked again once the pull request changes, and its kept answer lists the people requested
/// before: right after Request Review… the step is the wait for them, not the request again
fn with_requested_on_pull_request(groups: &[MissingReviewGroup], waiting: &[&String]) -> Vec<MissingReviewGroup> {
  let same = |login: &str, other: Option<&String>| other.is_some_and(|other| other.eq_ignore_ascii_case(login));
  groups
    .iter()
    .map(|group| {
      let asked: Vec<_> = group
        .suggested
        .iter()
        .filter(|person| {
          let login = person.login.as_ref();
          waiting.iter().any(|waits| same(waits, login))
            && !group.requested.iter().any(|it| login.is_some_and(|login| same(login, it.login.as_ref())))
            && !group.approved_by.iter().any(|it| login.is_some_and(|login| same(login, it.login.as_ref())))
        })
        .cloned()
        .collect();
      let mut group = group.clone();
      group.requested.extend(asked);
      group
    })
    .collect()
}
