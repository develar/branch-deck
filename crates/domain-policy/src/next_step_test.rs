use crate::facts::RemoteBranch;
use crate::landing_edges::edges_of;
use crate::next_step::{Listing, Needs, PatronusStanding, StackUnit, StepFacts, StepPullRequest, StepRobot, next_step, offered_restart};
use domain_types::error::{ApiError, ErrorCode};
use domain_types::fixtures::{missing_approvals, pull_request, robot, robot_of, stack_commit, stack_robot, whole_stack_robot_of};
use domain_types::landing::{Landed, LandedBy, LandingEdge, LandingFix, LandingRefusal, NeedState, Subject};
use domain_types::landing_route::{LandingRoute, RouteFact, RouteGate};
use domain_types::next_step::{ArmWait, NextStep, StackPullRequest, StepBlocker, StepFact, StepFailure, StepHelp, StepKind, StepRetarget, StepRow, WithoutReview};
use domain_types::patronus::{
  MissingApprovalsReason, MissingReviewGroup, PatronusAvailability, PatronusPullRequestLink, PatronusRobot, PatronusRobotStatus, Person, ReviewReadiness, ReviewReadinessBranch,
  UnknownReadinessReason,
};
use domain_types::pull_request::{
  MergeMethod, MergeMethods, MergeStateStatus, PullRequest, PullRequestAvailability, PullRequestBase, PullRequestState, ReviewDecision, Reviewer, ReviewerState,
};
use domain_types::reason::Reason;
use domain_types::repository_view::{LandingNeeds, RobotOf};
use domain_types::session::{Fact, FactState, Parked, RobotsHead, SubjectReadiness};
use pretty_assertions::assert_eq;

/// The facts of a subject as a test sets them, each of the remote as the session holds it
#[derive(Clone)]
#[expect(clippy::struct_excessive_bools, reason = "the facts of the rule, each a bool of its own")]
pub(crate) struct Fixture {
  pub subject: Subject,
  pub robots_head: Fact<RobotsHead>,
  pub view: FactState,
  pub syncing: bool,
  pub sync_failed: bool,
  pub problem: Option<String>,
  pub commit_count: usize,
  pub blocked: bool,
  pub start: Option<Reason>,
  pub dry_run_start: Option<Reason>,
  pub landing_part: bool,
  pub held: bool,
  pub parked: Option<Parked>,
  pub landed: Option<Landed>,
  pub tip: Option<String>,
  /// The remote tip, and whether it has what the subject has
  pub remote: Option<(Option<String>, bool)>,
  /// Of the remote commits a push drops, those of someone else (`others_behind`)
  pub others: u32,
  /// The robot, why it failed (`needs_review`), why Patronus didn't tell, whether it offers a restart
  pub robot: Option<(PatronusRobot, Option<bool>, Option<String>, bool)>,
  pub own_robot_landed: bool,
  pub listing: Fact<PullRequestAvailability>,
  pub pull_request: Option<(PullRequest, Option<PullRequestBase>)>,
  pub needs: Option<LandingNeeds>,
  pub needs_state: FactState,
  pub readiness: Option<Fact<SubjectReadiness>>,
  pub stack_pull_request: Option<StackPullRequest>,
  pub repository: bool,
  /// The branches its Safe Push lands
  pub lands: u32,
  /// The route of the repository into master: Patronus unless a test names another
  pub route: LandingRoute,
  /// The merge methods the repository allows
  pub merge_methods: Option<MergeMethods>,
  /// The edges of `needs`, as the session derives them (`landing_edges::edges_of`): `with` derives them again
  pub edges: Vec<LandingEdge>,
  /// The whole stack it lands inside, whose root's row hosts it: its root and its edges
  pub unit: Option<(String, Vec<LandingEdge>)>,
  /// `branchdeck.autoSafePushGroups`
  pub auto_groups: Vec<String>,
}

pub(crate) fn fresh<T>(value: T) -> Fact<T> {
  Fact {
    value: Some(value),
    state: FactState::Fresh,
    seq: 1,
    observed_at: 1,
  }
}

pub(crate) fn failure(message: &str) -> ApiError {
  ApiError::new(ErrorCode::PatronusError, message)
}

pub(crate) fn available_head() -> Fact<RobotsHead> {
  fresh(RobotsHead {
    availability: PatronusAvailability::Available,
    github_repository: Some("acme/monorepo".to_string()),
  })
}

pub(crate) fn listed() -> Fact<PullRequestAvailability> {
  fresh(PullRequestAvailability::Available {
    owner: "acme".to_string(),
    name: "monorepo".to_string(),
  })
}

pub(crate) fn answered(readiness: ReviewReadiness) -> Fact<SubjectReadiness> {
  fresh(SubjectReadiness {
    ask: ReviewReadinessBranch::starting_from("auth".to_string(), None, "t1".to_string(), None),
    requirement: None,
    readiness,
  })
}

impl Fixture {
  /// The branch auth with one commit, pushed, on Space and GitHub, no pull request, nothing needed, no approval needed:
  /// row 11
  pub(crate) fn branch() -> Self {
    Self {
      subject: Subject::branch("auth"),
      robots_head: available_head(),
      view: FactState::Fresh,
      syncing: false,
      sync_failed: false,
      problem: None,
      commit_count: 1,
      blocked: false,
      start: None,
      dry_run_start: None,
      landing_part: false,
      held: false,
      parked: None,
      landed: None,
      tip: Some("t1".to_string()),
      remote: Some((Some("t1".to_string()), true)),
      others: 0,
      robot: None,
      own_robot_landed: false,
      listing: listed(),
      pull_request: None,
      needs: Some(LandingNeeds::Known { refusals: Vec::new() }),
      needs_state: FactState::Fresh,
      readiness: Some(answered(ReviewReadiness::NotRequired)),
      stack_pull_request: None,
      repository: true,
      lands: 2,
      route: LandingRoute::Patronus { gate: RouteGate::Open },
      merge_methods: None,
      edges: Vec::new(),
      unit: None,
      auto_groups: Vec::new(),
    }
  }

  pub(crate) fn standing(&self) -> PatronusStanding {
    PatronusStanding::of(&self.robots_head, &self.view)
  }

  /// The facts of the rule over `standing` (of `standing()`)
  pub(crate) fn facts<'a>(&'a self, standing: &'a PatronusStanding) -> StepFacts<'a> {
    StepFacts {
      route: &self.route,
      subject: &self.subject,
      patronus: standing.answer(),
      syncing: self.syncing,
      sync_failed: self.sync_failed,
      problem: self.problem.as_deref(),
      commit_count: self.commit_count,
      blocked: self.blocked,
      // a running Safe Push of another subject that lands the same commits is the view's `beside`, as the view splits
      // the reasons of the robots (`land::start_beside`)
      start: self.start.as_ref().filter(|reason| !is_beside(reason)),
      beside: self.start.as_ref().filter(|reason| is_beside(reason)),
      dry_run_start: self.dry_run_start.as_ref(),
      landing_part: self.landing_part,
      held: self.held,
      parked: self.parked.as_ref(),
      landed: self.landed.as_ref(),
      tip: self.tip.as_deref(),
      remote: self.remote.as_ref().map(|(tip, up_to_date)| RemoteBranch {
        older_base: false,
        tip: tip.as_deref(),
        up_to_date: *up_to_date,
        drops: self.others,
        others: self.others,
      }),
      robot: self.robot.as_ref().map(|(robot, needs_review, problems_failed, restart)| StepRobot {
        robot,
        needs_review: *needs_review,
        problems_failed: problems_failed.as_deref(),
        failing: false,
        restart: *restart,
      }),
      own_robot_landed: self.own_robot_landed,
      listing: Listing::of(&self.listing),
      pull_request: self.pull_request.as_ref().map(|(pull_request, base)| StepPullRequest {
        pull_request,
        base: base.as_ref(),
      }),
      target: "master",
      merge_methods: self.merge_methods,
      needs: Needs::of(self.needs.as_ref(), &self.needs_state),
      edges: &self.edges,
      readiness: self.readiness.as_ref(),
      stack_pull_request: self.stack_pull_request.as_ref(),
      repository: self.repository,
      lands: self.lands,
      listed: None,
      unit: self.unit.as_ref().map(|(root, edges)| StackUnit { root, edges }),
      auto_groups: &self.auto_groups,
    }
  }

  pub(crate) fn step(&self) -> NextStep {
    let standing = self.standing();
    next_step(&self.facts(&standing))
  }

  pub(crate) fn with(mut self, change: impl FnOnce(&mut Self)) -> Self {
    change(&mut self);
    self.edges = match &self.needs {
      Some(LandingNeeds::Known { refusals }) => edges_of(self.subject.name(), self.subject.name(), refusals, |_| None),
      _ => Vec::new(),
    };
    self
  }

  /// The branch of a repository that lands by a push into the target of `origin`, behind `gate`
  pub(crate) fn pushing(gate: RouteGate) -> Self {
    Self::branch().with(|it| {
      it.route = LandingRoute::Push {
        gate,
        remote: Some("origin".to_owned()),
      }
    })
  }

  /// The fixture with its pull request changed by `change`
  pub(crate) fn with_pull_request(self, change: impl FnOnce(&mut PullRequest)) -> Self {
    self.with(|it| {
      if let Some((pull_request, _)) = it.pull_request.as_mut() {
        change(pull_request);
      }
    })
  }

  /// auth in a repository off Patronus that lands by a merge of the pull request on GitHub (its gate `merge`), its open
  /// pull request #7 into master on its tip `t1` with GitHub's `mergeStateStatus` `state`, every method and auto-merge
  /// allowed
  pub(crate) fn merging(merge: RouteGate, state: Option<MergeStateStatus>) -> Self {
    Self::branch().with(|it| {
      it.route = LandingRoute::PullRequest { merge };
      it.robots_head = fresh(RobotsHead {
        availability: PatronusAvailability::NotPatronus,
        github_repository: None,
      });
      it.readiness = None;
      it.merge_methods = Some(MergeMethods {
        rebase: true,
        merge: true,
        squash: true,
        auto_merge: true,
      });
      open(PullRequestBase::Target, |pull_request| {
        pull_request.head_ref_oid = "t1".to_string();
        pull_request.merge_state = state;
      })(it);
    })
  }
}

/// A robot of auth on its tip `t1`
pub(crate) fn robot_on_tip(status: PatronusRobotStatus) -> PatronusRobot {
  PatronusRobot {
    source_revision: Some("t1".to_string()),
    ..robot("r1", Some("auth"), status, 1)
  }
}

/// A failed robot of auth: `needs_review` why it failed, as Patronus told it
pub(crate) fn failed(needs_review: Option<bool>, restart: bool) -> impl FnOnce(&mut Fixture) {
  move |fixture| fixture.robot = Some((robot_on_tip(PatronusRobotStatus::Failure), needs_review, None, restart))
}

/// The open pull request 7 of auth into `base` as the rules read it
pub(crate) fn open(base: PullRequestBase, change: impl FnOnce(&mut PullRequest)) -> impl FnOnce(&mut Fixture) {
  move |fixture| {
    let mut pull_request = pull_request("auth", 7);
    change(&mut pull_request);
    fixture.pull_request = Some((pull_request, Some(base)));
  }
}

pub(crate) fn person(login: &str) -> Person {
  Person {
    login: Some(login.to_string()),
    full_name: None,
  }
}

pub(crate) fn reviewer(login: &str, state: ReviewerState, requested: bool) -> Reviewer {
  Reviewer {
    login: login.to_string(),
    state,
    requested,
  }
}

/// A missing group `name` with the people its pull request asks (`requested`), those Patronus suggests and those who
/// requested changes
pub(crate) fn group(name: &str, requested: &[&str], suggested: &[&str], changes: &[&str]) -> MissingReviewGroup {
  MissingReviewGroup {
    name: name.to_string(),
    needed: Some(1),
    approved_by: Vec::new(),
    requested: requested.iter().map(|login| person(login)).collect(),
    suggested: suggested.iter().map(|login| person(login)).collect(),
    changes_requested_by: changes.iter().map(|login| person(login)).collect(),
  }
}

pub(crate) fn missing(groups: Vec<MissingReviewGroup>, reason: MissingApprovalsReason) -> ReviewReadiness {
  ReviewReadiness::Missing {
    groups,
    not_counted: Vec::new(),
    reason,
  }
}

/// A listing GitHub can't give: no token
pub(crate) fn signed_out() -> Fact<PullRequestAvailability> {
  Fact {
    state: FactState::Unavailable { reason: failure("signed out") },
    ..fresh(PullRequestAvailability::SignedOut)
  }
}

pub(crate) fn readiness(answer: ReviewReadiness) -> impl FnOnce(&mut Fixture) {
  move |fixture| fixture.readiness = Some(answered(answer))
}

#[expect(clippy::unnecessary_wraps, reason = "the blocker a step expects, which is optional")]
fn rule(reason: Reason) -> Option<StepBlocker> {
  Some(StepBlocker::Rule { reason })
}

/// The row, the kind and the two blockers of a step
fn shape(step: &NextStep) -> (StepRow, StepKind, Option<StepBlocker>, Option<StepBlocker>) {
  (step.row, step.kind.clone(), step.safe_push.clone(), step.dry_run.clone())
}

/// What a merged Safe Push of oauth landed: all of the subject
pub(crate) fn landed_by_oauth() -> Landed {
  Landed {
    by: LandedBy::Robots {
      by: vec![robot_of("oauth", "r9")],
      own: false,
      target: "master".to_string(),
    },
    after: Vec::new(),
  }
}

/// Row 1: a sync, a failure, no commits, a block, a hold, parked, landed, a robot that runs or merged: nothing to start,
/// the Status cell says why; Safe Push and Dry Run say the first reason of the subject, but of a hold by a robot that
/// lands it with more the Safe Push starts beside it
#[test]
fn row_1_offers_nothing_while_the_status_cell_says_why_and_disables_both_starts() {
  let settled = |fixture: Fixture, blocker: Option<StepBlocker>| {
    assert_eq!(shape(&fixture.step()), (StepRow::One, StepKind::Settled, blocker.clone(), blocker));
  };
  settled(Fixture::branch().with(|it| it.syncing = true), Some(StepBlocker::Syncing));
  settled(
    Fixture::branch().with(|it| {
      it.sync_failed = true;
      it.problem = Some("auth declares a parent twice".to_string());
    }),
    Some(StepBlocker::SyncFailed {
      problem: Some("auth declares a parent twice".to_string()),
    }),
  );
  settled(Fixture::branch().with(|it| it.commit_count = 0), Some(StepBlocker::NoCommits));
  let parked = Parked {
    note: "after the release".to_string(),
    with: Some("core".to_string()),
  };
  settled(
    Fixture::branch().with(|it| it.parked = Some(parked.clone())),
    rule(Reason::Parked {
      branch: "auth".to_string(),
      with: Some("core".to_string()),
      note: "after the release".to_string(),
    }),
  );
  let blocked = Reason::Blocked {
    branch: "auth".to_string(),
    by: Some("core".to_string()),
  };
  settled(
    Fixture::branch().with(|it| {
      it.blocked = true;
      it.start = Some(blocked.clone());
      it.dry_run_start = Some(blocked.clone());
    }),
    rule(blocked),
  );
  // held by a Safe Push that lands it with more: the Status cell says the hold, its Dry Run is refused, and its Safe
  // Push starts beside that robot, held back by the rows past 1 only (here the approvals the readiness misses)
  let descendant = Reason::Descendant {
    branch: "auth".to_string(),
    by: robot_of("oauth", "r9"),
    mode: domain_types::patronus::PatronusPushMode::RebaseAutosquash,
    carried: None,
  };
  let held = Fixture::branch().with(|it| {
    it.held = true;
    it.start = Some(descendant.clone());
    it.dry_run_start = Some(descendant.clone());
  });
  assert_eq!(shape(&held.step()), (StepRow::One, StepKind::Settled, None, rule(descendant)));
  let unapproved = held.with(|it| it.readiness = Some(answered(missing_approvals("Code Insight", Some(1)))));
  let step = unapproved.step();
  assert_eq!((step.kind, step.safe_push, step.needs_readiness), (StepKind::Settled, Some(StepBlocker::Step), true));
  // its own robot runs too: the rows past 1 decide nothing
  let running = unapproved.with(|it| it.robot = Some((robot_on_tip(PatronusRobotStatus::Running), None, None, false)));
  let step = running.step();
  assert_eq!((step.kind, step.safe_push, step.needs_readiness), (StepKind::Settled, None, false));
  let landed = Fixture::branch().with(|it| it.landed = Some(landed_by_oauth()));
  let reason = rule(Reason::Landed {
    branch: "auth".to_string(),
    by: robot_of("oauth", "r9"),
    own: false,
    target: "master".to_string(),
  });
  settled(landed.clone(), reason);
  assert_eq!(landed.step().landed, Some(landed_by_oauth()), "the step says what landed it");
  // in the baseline: until the update archives it
  let baseline = Landed {
    by: LandedBy::Baseline {
      upstream: "origin/master".to_string(),
    },
    after: Vec::new(),
  };
  settled(
    Fixture::branch().with(|it| it.landed = Some(baseline)),
    rule(Reason::LandedIn {
      upstream: "origin/master".to_string(),
    }),
  );
  // a robot that runs: the start replaces an older one, the view says one on its commit
  settled(
    Fixture::branch().with(|it| it.robot = Some((robot_on_tip(PatronusRobotStatus::Running), None, None, false))),
    None,
  );
  // its robot merged, before the view says what landed it
  let merged = Fixture::branch().with(|it| it.robot = Some((robot_on_tip(PatronusRobotStatus::Success), None, None, false)));
  let own = Reason::Landed {
    branch: "auth".to_string(),
    by: robot_of("auth", "r1"),
    own: true,
    target: "master".to_string(),
  };
  settled(merged, rule(own));
  // work added after what landed is the only work left: it starts
  let after = Fixture::branch().with(|it| {
    it.landed = Some(Landed {
      after: vec!["c2".to_string()],
      ..landed_by_oauth()
    });
  });
  assert_eq!((after.step().row, after.step().landed), (StepRow::Eleven, None));
}

/// A merged robot of the branch landed only the commits it took: the branch at its commit, its remote branch there with
/// what the branch has (rebuilt on a newer baseline), or all of the branch as it is by content (`own_robot_landed`) is
/// landed, row 1; other commits since are new work under the same name, a past robot (`earlier_robot`, its chip's dot),
/// whose next step is that of new work: also before a remote status said what the remote has (`brd status`), and of a
/// merged robot whose commit Patronus didn't name; while Patronus is pending it waits for Patronus, the robot of an
/// earlier state as the facts there are say, after a failed sync it is row 1 of the failure, neither landed
#[test]
fn a_merged_robot_lands_only_the_commits_it_took_also_before_a_remote_status() {
  let merged = |tip: &str, remote: Option<(&str, bool)>, own_robot_landed: bool| {
    Fixture::branch().with(|it| {
      it.robot = Some((robot_on_tip(PatronusRobotStatus::Success), None, None, false));
      it.tip = Some(tip.to_string());
      it.remote = remote.map(|(tip, up_to_date)| (Some(tip.to_string()), up_to_date));
      it.own_robot_landed = own_robot_landed;
    })
  };
  let own = rule(Reason::Landed {
    branch: "auth".to_string(),
    by: robot_of("auth", "r1"),
    own: true,
    target: "master".to_string(),
  });
  let as_it_is = [
    ("at its commit", merged("t1", None, false)),
    ("rebuilt on a newer baseline", merged("t2", Some(("t1", true)), false)),
    ("landed whole by content", merged("t2", None, true)),
  ];
  for (what, fixture) in as_it_is {
    let step = fixture.step();
    assert_eq!(shape(&step), (StepRow::One, StepKind::Settled, own.clone(), own.clone()), "{what}");
    assert!(step.landed.is_some(), "{what}");
    assert_eq!(step.earlier_robot, None, "{what}");
  }
  let without_source = merged("t2", None, false).with(|it| {
    if let Some((robot, ..)) = &mut it.robot {
      robot.source_revision = None;
    }
  });
  let new_work = [
    ("no remote status yet", merged("t2", None, false)),
    ("its remote lacks the new commits", merged("t2", Some(("t1", false)), false)),
    ("pushed since", merged("t2", Some(("t2", true)), false)),
    ("no commit named", without_source),
  ];
  for (what, fixture) in new_work {
    let step = fixture.step();
    assert_eq!(
      (step.row, step.kind, step.safe_push, step.landed, step.earlier_robot),
      (StepRow::Eleven, StepKind::SafePush, None, None, Some("r1".to_string())),
      "{what}"
    );
  }
  // Patronus pending: it waits for Patronus; the sync failed: row 1 of the failure; neither landed by the robot
  for remote in [None, Some(("t1", false))] {
    let pending = merged("t2", remote, false).with(|it| it.view = FactState::Loading);
    let step = pending.step();
    assert_eq!(
      (step.row, step.kind, step.landed, step.earlier_robot),
      (StepRow::Zero, StepKind::Pending { fact: StepFact::Patronus }, None, Some("r1".to_string())),
      "pending, {remote:?}: the verdict of the facts there are"
    );
    let failed = merged("t2", remote, false).with(|it| it.sync_failed = true);
    let failure = Some(StepBlocker::SyncFailed { problem: None });
    let step = failed.step();
    assert_eq!(shape(&step), (StepRow::One, StepKind::Settled, failure.clone(), failure), "sync failed, {remote:?}");
    assert_eq!(step.landed, None, "sync failed, {remote:?}");
  }
  // a failed robot keeps its slot until a remote status tells that the branch changed since
  let failed = merged("t2", None, false).with(|it| it.robot = Some((robot_on_tip(PatronusRobotStatus::Failure), Some(false), None, true)));
  assert_eq!((failed.step().row, failed.step().earlier_robot), (StepRow::Two, None));
}

/// The whole stack takes the same rule over its stack branch: a merged robot of the whole stack that took an earlier
/// tip of the stack branch lands nothing of it before a remote status said what the remote has, unless the view says by
/// content that it landed every branch of it (`own_robot_landed`, nothing of it left)
#[test]
fn a_merged_robot_of_the_whole_stack_lands_only_the_stack_branch_it_took() {
  let merged = |tip: &str, own_robot_landed: bool| {
    Fixture::branch().with(|it| {
      it.subject = Subject::whole_stack("air");
      it.robot = Some((stack_robot("whole", "air", PatronusRobotStatus::Success, "stack-1"), None, None, false));
      it.tip = Some(tip.to_string());
      it.remote = None;
      it.own_robot_landed = own_robot_landed;
    })
  };
  let landed = rule(Reason::StackLanded {
    root: "air".to_string(),
    by: vec![whole_stack_robot_of("air", "whole")],
    own: true,
    target: "master".to_string(),
  });
  for (what, fixture) in [("at its commit", merged("stack-1", false)), ("landed whole by content", merged("stack-2", true))] {
    let step = fixture.step();
    assert_eq!(shape(&step), (StepRow::One, StepKind::Settled, landed.clone(), landed.clone()), "{what}");
    assert_eq!(step.earlier_robot, None, "{what}");
  }
  let step = merged("stack-2", false).step();
  assert_eq!(
    (step.row, step.kind, step.landed, step.earlier_robot),
    (StepRow::Eleven, StepKind::SafePush, None, Some("whole".to_string())),
    "a rebuilt stack branch with new commits"
  );
}

fn loading<T>() -> Fact<T> {
  Fact::default()
}

/// Row 0: before Patronus answers (or the view of the robots it listed first), GitHub's listing, the landing needs, why
/// the robot failed or the first answer of the readiness, the step waits: "Checking…", Safe Push disabled, a Dry Run
/// only while Patronus hasn't answered. A reason of the subject outranks it, a known landing need too
#[test]
fn row_0_waits_for_a_fact_no_answer_told_yet_and_a_reason_of_the_subject_outranks_it() {
  let waits = |fixture: Fixture, fact: StepFact, dry_run: Option<StepBlocker>| {
    let step = fixture.step();
    assert_eq!(shape(&step), (StepRow::Zero, StepKind::Pending { fact }, Some(StepBlocker::Step), dry_run));
    assert_eq!(step.needs_readiness, fact == StepFact::Readiness, "the session asks the readiness only for its own wait");
  };
  waits(Fixture::branch().with(|it| it.robots_head = loading()), StepFact::Patronus, Some(StepBlocker::Step));
  waits(Fixture::branch().with(|it| it.view = FactState::Loading), StepFact::Patronus, Some(StepBlocker::Step));
  waits(Fixture::branch().with(|it| it.listing = loading()), StepFact::PullRequests, None);
  waits(
    Fixture::branch().with(|it| {
      it.needs = Some(LandingNeeds::Unknown);
      it.needs_state = FactState::Loading;
    }),
    StepFact::LandingNeeds,
    None,
  );
  waits(Fixture::branch().with(failed(None, true)), StepFact::RobotProblems, None);
  waits(Fixture::branch().with(|it| it.readiness = None), StepFact::Readiness, None);
  waits(Fixture::branch().with(|it| it.readiness = Some(loading())), StepFact::Readiness, None);
  // a reason of the subject says more than "Checking…": a robot on its commit, a sync
  let last = Reason::LastCommit {
    robot_id: "r5".to_string(),
    mode: domain_types::patronus::PatronusPushMode::RebaseAutosquash,
    canceling: false,
  };
  let on_commit = Fixture::branch().with(|it| {
    it.listing = loading();
    it.start = Some(last.clone());
  });
  assert_eq!(shape(&on_commit.step()), (StepRow::Eleven, StepKind::SafePush, rule(last), None), "a dry run may run");
  // a robot that lands an ancestor refuses no Safe Push, which starts beside it: the rows past 1 wait as without it
  let ancestor = Reason::Ancestor {
    landing: robot_of("core", "r5"),
    mode: domain_types::patronus::PatronusPushMode::RebaseAutosquash,
  };
  waits(
    Fixture::branch().with(|it| {
      it.listing = loading();
      it.start = Some(ancestor.clone());
    }),
    StepFact::PullRequests,
    None,
  );
  let syncing = Fixture::branch().with(|it| {
    it.robots_head = loading();
    it.syncing = true;
  });
  assert_eq!(
    shape(&syncing.step()),
    (StepRow::One, StepKind::Settled, Some(StepBlocker::Syncing), Some(StepBlocker::Syncing))
  );
  // a robot Patronus listed says why nothing starts while its view comes
  let running = Fixture::branch().with(|it| {
    it.view = FactState::Loading;
    it.robot = Some((robot_on_tip(PatronusRobotStatus::Running), None, None, false));
  });
  assert_eq!(running.step().row, StepRow::One);
  // a known landing need comes before the listing
  let needs = Fixture::branch().with(|it| {
    it.listing = loading();
    it.needs = Some(LandingNeeds::Known {
      refusals: vec![missing_declaration()],
    });
  });
  assert_eq!(needs.step().row, StepRow::OnePrime);
}

pub(crate) fn missing_declaration() -> LandingRefusal {
  LandingRefusal::MissingDeclaration {
    branch: "auth".to_string(),
    identifier: "Codec".to_string(),
    file: "src/codec.rs".to_string(),
    line: 3,
    used_by: stack_commit("c1", "Use the codec", "auth"),
    declared_by: stack_commit("c9", "Add the codec", "codec"),
    fix: LandingFix::Restack {
      branch: "auth".to_string(),
      onto: "codec".to_string(),
    },
    landing_in: None,
  }
}

/// Row 0 of a failed read: a login to copy, a refresh of Patronus, a restart disabled while why the robot failed is
/// unknown; an error after a list leaves the steps on the robots it listed, a view that failed after one on that view
#[test]
fn row_0_a_read_that_failed_decides_no_start_and_offers_what_helps() {
  let head = |availability: PatronusAvailability, state: FactState| Fact {
    value: Some(RobotsHead {
      availability,
      github_repository: None,
    }),
    state,
    seq: 2,
    observed_at: 2,
  };
  let unavailable = |fixture: Fixture, failure: StepFailure, help: Option<StepHelp>, robot_id: Option<&str>, dry_run: Option<StepBlocker>| {
    let kind = StepKind::Unavailable {
      failure,
      help,
      robot_id: robot_id.map(str::to_string),
    };
    assert_eq!(shape(&fixture.step()), (StepRow::Zero, kind, Some(StepBlocker::Step), dry_run));
  };
  let error = PatronusAvailability::Error {
    message: "502 Bad Gateway".to_string(),
  };
  unavailable(
    Fixture::branch().with(|it| it.robots_head = head(PatronusAvailability::NotLoggedIn, FactState::Unavailable { reason: failure("not logged in") })),
    StepFailure::NotLoggedIn,
    Some(StepHelp::CopyLoginCommand),
    None,
    Some(StepBlocker::Step),
  );
  unavailable(
    Fixture::branch().with(|it| it.robots_head = head(error.clone(), FactState::Unavailable { reason: failure("502") })),
    StepFailure::PatronusError {
      message: "502 Bad Gateway".to_string(),
    },
    Some(StepHelp::RefreshPatronus),
    None,
    Some(StepBlocker::Step),
  );
  let after_list = Fixture::branch().with(|it| it.robots_head = head(error, FactState::Stale { reason: Some(failure("502")) }));
  assert_eq!(after_list.step().row, StepRow::Eleven, "the steps stand on the robots it listed");
  unavailable(
    Fixture::branch().with(|it| it.view = FactState::Unavailable { reason: failure("no view") }),
    StepFailure::ViewFailed { reason: failure("no view") },
    Some(StepHelp::RefreshPatronus),
    None,
    Some(StepBlocker::Step),
  );
  let over_earlier = Fixture::branch().with(|it| it.view = FactState::Stale { reason: Some(failure("no view")) });
  assert_eq!(over_earlier.step().row, StepRow::Eleven, "an earlier view stands");
  // why the robot failed: Patronus didn't give it, the restart waits and says it; a Dry Run is not held back
  let problems = Fixture::branch().with(|it| it.robot = Some((robot_on_tip(PatronusRobotStatus::Failure), None, Some("timeout".to_string()), true)));
  unavailable(problems, StepFailure::ProblemsFailed { message: "timeout".to_string() }, None, Some("r1"), None);
  // a reason of the subject comes first
  let parked = Fixture::branch().with(|it| {
    it.robots_head = head(PatronusAvailability::NotLoggedIn, FactState::Unavailable { reason: failure("not logged in") });
    it.parked = Some(Parked { note: String::new(), with: None });
  });
  assert_eq!(parked.step().row, StepRow::One);
}

/// Row 1′: the build of what the Safe Push lands needs a commit of a branch outside it: the step names it, the Safe
/// Push stays enabled (its popover says why before the start)
#[test]
fn row_1_prime_needs_a_branch_outside_what_the_safe_push_lands_and_keeps_the_start() {
  let needs = Fixture::branch().with(|it| {
    it.needs = Some(LandingNeeds::Known {
      refusals: vec![missing_declaration()],
    });
  });
  let kind = StepKind::NeedsBranch {
    refusals: vec![missing_declaration()],
    edges: edges_of("auth", "auth", &[missing_declaration()], |_| None),
  };
  assert_eq!(shape(&needs.step()), (StepRow::OnePrime, kind, None, None));
}

/// The one decision of "a restart helps now" (`offered_restart`), which the row, an edge that needs the branch and
/// "Restart after" read: a step of rows 2 and 3 where nothing holds the start back, a stale answer of the readiness
/// aside; no other step offers one
#[test]
fn a_restart_is_offered_by_rows_2_and_3_only_where_nothing_holds_the_start_back() {
  let restart = Fixture::branch()
    .with(|it| it.robot = Some((robot_on_tip(PatronusRobotStatus::Failure), Some(false), None, true)))
    .step();
  assert_eq!(restart.kind, StepKind::Restart { robot_id: "r1".to_string() });
  assert_eq!(offered_restart(&restart), Some("r1"));
  let held = |blocker: StepBlocker| NextStep {
    safe_push: Some(blocker),
    ..restart.clone()
  };
  assert_eq!(offered_restart(&held(StepBlocker::StaleReadiness)), Some("r1"), "its action waits for the new answer only");
  assert_eq!(offered_restart(&held(StepBlocker::Step)), None);
  assert_eq!(offered_restart(&held(StepBlocker::Syncing)), None);
  assert_eq!(offered_restart(&Fixture::branch().step()), None, "row 11");
}

/// Row 1′ while every edge of the needs waits for a running Safe Push of what it needs: the start lands after it, a
/// wait whose status says it ("Lands after codec"), the Safe Push enabled (its popover starts anyway from "⋯"); its own
/// failed robot restarts after it too. An edge that doesn't wait, or a lost binding beside, keeps the need
#[test]
fn row_1_prime_waits_while_every_need_is_landing_in_a_running_safe_push() {
  let codec = RobotOf {
    branch: "codec".to_string(),
    robot_id: "robot-codec".to_string(),
    whole_stack: false,
  };
  let landing = |mut refusal: LandingRefusal| {
    if let LandingRefusal::MissingDeclaration { landing_in, .. } = &mut refusal {
      *landing_in = Some(codec.clone());
    }
    refusal
  };
  let refusals = vec![landing(missing_declaration())];
  let waits = Fixture::branch().with(|it| it.needs = Some(LandingNeeds::Known { refusals: refusals.clone() }));
  let after = |restart: Option<&str>| StepKind::AfterLanding {
    needed: "codec".to_string(),
    robot: codec.clone(),
    edges: edges_of("auth", "auth", &refusals, |_| None),
    restart: restart.map(str::to_string),
  };
  let step = waits.step();
  assert_eq!(shape(&step), (StepRow::OnePrime, after(None), None, None));
  assert!(step.wait, "a wait: the status says it, the slot shows none");
  // its own robot failed: the restart waits for that landing too
  let failed = waits
    .clone()
    .with(|it| it.robot = Some((robot_on_tip(PatronusRobotStatus::Failure), Some(false), None, true)));
  assert_eq!(failed.step().kind, after(Some("r1")));
  // a robot that failed for the approvals the branch still lacks restarts after it no more than its row restarts it
  // now: the pull request collects them first
  let approvals = waits.with(|it| {
    it.robot = Some((robot_on_tip(PatronusRobotStatus::Failure), Some(true), None, true));
    it.readiness = Some(answered(missing_approvals("Code Insight", Some(1))));
  });
  assert_eq!(approvals.step().kind, after(None));
  // nor while a reason of the subject holds every start back
  let parked = failed.with(|it| {
    it.start = Some(Reason::Parked {
      branch: "auth".to_string(),
      with: None,
      note: String::new(),
    });
  });
  assert!(!matches!(parked.step().kind, StepKind::AfterLanding { restart: Some(_), .. }), "{:?}", parked.step().kind);
  // a second need nothing lands: the need, not the wait
  let open = Fixture::branch().with(|it| {
    it.needs = Some(LandingNeeds::Known {
      refusals: vec![landing(missing_declaration()), missing_declaration_of("other")],
    });
  });
  assert!(matches!(open.step().kind, StepKind::NeedsBranch { .. }));
}

/// Row 1′ of a branch of a stack that forks whose root's row hosts its whole stack: a need the unit carries (an edge of
/// the whole stack) is a state on the branch, "Lands with whole stack", which the root's row shows once and fixes; a need
/// the unit lacks is its own row 1′, and a need that is landing stays the wait it is
#[test]
fn row_1_prime_of_a_branch_of_a_hosted_whole_stack_is_a_state_while_the_unit_carries_its_need() {
  let needs = Fixture::branch().with(|it| {
    it.needs = Some(LandingNeeds::Known {
      refusals: vec![missing_declaration()],
    });
  });
  let unit_edges = edges_of("lane", "lane", &[missing_declaration()], |_| None);
  let carried = needs.clone().with(|it| it.unit = Some(("lane".to_string(), unit_edges.clone())));
  let step = carried.step();
  assert_eq!(
    shape(&step),
    (
      StepRow::OnePrime,
      StepKind::LandsWith {
        with: Subject::whole_stack("lane"),
        needed: "codec".to_string(),
        edges: edges_of("auth", "auth", &[missing_declaration()], |_| None),
      },
      None,
      None
    )
  );
  assert!(step.wait, "a state: the status says it, the slot shows none");
  // the unit needs another branch: the need is the branch's own
  let other = needs.with(|it| it.unit = Some(("lane".to_string(), edges_of("lane", "lane", &[missing_declaration_of("other")], |_| None))));
  assert!(matches!(other.step().kind, StepKind::NeedsBranch { .. }));
}

/// Row 1′ of a branch whose every need is a cycle, a branch built on what lands: it lands with that branch, whose own row
/// starts it, so its row offers no start that branch may refuse; the whole stack where one of the cycles asks for it. A
/// need of another branch beside a cycle is what to do, so the step names it, never the cycle; carried by the unit the
/// root's row hosts, both land with the whole stack
#[test]
fn row_1_prime_of_a_cycle_lands_with_the_branch_built_on_both_and_never_offers_its_start() {
  let cycle = |needed: &str, subject: Subject| {
    let mut refusal = missing_declaration_of(needed);
    if let LandingRefusal::MissingDeclaration { fix, .. } = &mut refusal {
      *fix = LandingFix::Start { subject };
    }
    refusal
  };
  let needs = |refusals: Vec<LandingRefusal>| Fixture::branch().with(|it| it.needs = Some(LandingNeeds::Known { refusals }));
  let lands_with = |step: &NextStep| match &step.kind {
    StepKind::LandsWith { with, needed, .. } => (with.clone(), needed.clone()),
    other => panic!("{other:?}"),
  };
  let ui = || cycle("ui", Subject::branch("ui"));
  let step = needs(vec![ui()]).step();
  assert_eq!((step.row, lands_with(&step)), (StepRow::OnePrime, (Subject::branch("ui"), "ui".to_string())));
  assert!(step.wait, "a state: the status says it, the slot shows none");
  assert_eq!(step.safe_push, None, "its own Safe Push starts anyway from its popover");
  // a sibling's name too: only the whole stack lands all three
  let whole = needs(vec![ui(), cycle("docs", Subject::whole_stack("auth"))]).step();
  assert_eq!(lands_with(&whole).0, Subject::whole_stack("auth"));
  // a need of a branch outside the stack, which ui needs too: the step names it, whatever the order of the refusals
  let both = needs(vec![ui(), missing_declaration()]);
  match both.step().kind {
    StepKind::NeedsBranch { refusals, edges } => {
      let needed: Vec<&str> = edges.iter().map(|edge| edge.needed.as_str()).collect();
      assert_eq!(needed, ["codec", "ui"]);
      assert_eq!(refusals, vec![missing_declaration(), ui()]);
    }
    other => panic!("{other:?}"),
  }
  let unit = edges_of("auth", "auth", &[missing_declaration()], |_| None);
  let hosted = both.with(|it| it.unit = Some(("auth".to_string(), unit))).step();
  assert_eq!(lands_with(&hosted).0, Subject::whole_stack("auth"));
}

fn missing_declaration_of(branch: &str) -> LandingRefusal {
  let mut refusal = missing_declaration();
  if let LandingRefusal::MissingDeclaration { declared_by, fix, .. } = &mut refusal {
    *declared_by = stack_commit("c8", "Add the other", branch);
    *fix = LandingFix::Restack {
      branch: "auth".to_string(),
      onto: branch.to_string(),
    };
  }
  refusal
}

/// The needs of tips that moved on the same baseline (`FactState::Stale` without a reason): the answer before stands for
/// each branch it still answers, so its step is the very step of that answer (row 1′ with its fix, row 11 of a branch
/// that needs nothing), no patch while the new ones are computed; a branch it doesn't answer (new, built on others now,
/// a need of a branch gone) waits for them as for the first answer ("Checking…", row 0)
#[test]
fn the_needs_of_tips_that_moved_keep_the_step_of_the_answer_before_and_a_branch_it_does_not_answer_waits() {
  let stale = |fixture: Fixture| fixture.with(|it| it.needs_state = FactState::Stale { reason: None });
  let needs = Fixture::branch().with(|it| {
    it.needs = Some(LandingNeeds::Known {
      refusals: vec![missing_declaration()],
    });
  });
  assert_eq!(stale(needs.clone()).step(), needs.step(), "row 1′ and its fix stay");
  assert_eq!(stale(Fixture::branch()).step(), Fixture::branch().step(), "row 11 stays");
  let unanswered = stale(Fixture::branch().with(|it| it.needs = Some(LandingNeeds::Unknown)));
  assert_eq!(
    shape(&unanswered.step()),
    (StepRow::Zero, StepKind::Pending { fact: StepFact::LandingNeeds }, Some(StepBlocker::Step), None)
  );
}

/// Row 1′ of an order the user declared (`brd need`): a declaration is read of the repository, so the row names it
/// before Patronus answers and while the gate of a route without a robot waits (row 0); a reason of the subject (row 1)
/// still outranks it
#[test]
fn row_1_prime_names_a_declared_need_before_any_answer_and_after_a_reason_of_the_subject() {
  let declared = LandingRefusal::UnlandedNeed {
    branch: "auth".to_string(),
    needs: "docs".to_string(),
    state: NeedState::Active,
    inherited_from: None,
    fix: None,
    landing_in: None,
  };
  let kind = StepKind::NeedsBranch {
    refusals: vec![declared.clone()],
    edges: edges_of("auth", "auth", std::slice::from_ref(&declared), |_| None),
  };
  let with_need = |it: &mut Fixture| it.needs = Some(LandingNeeds::Known { refusals: vec![declared.clone()] });

  let before_patronus = Fixture::branch().with(with_need).with(|it| it.robots_head = Fact::default());
  assert_eq!(shape(&before_patronus.step()), (StepRow::OnePrime, kind.clone(), None, None));
  let no_dry_run = Some(StepBlocker::Rule {
    reason: Reason::DryRunNeedsPatronus,
  });
  let gate_waits = Fixture::pushing(RouteGate::Wait {
    fact: RouteFact::Permission,
    failed: None,
  })
  .with(with_need);
  assert_eq!(shape(&gate_waits.step()), (StepRow::OnePrime, kind, None, no_dry_run));
  // a found need waits for the gate as before
  let found = Fixture::pushing(RouteGate::Wait {
    fact: RouteFact::Permission,
    failed: None,
  })
  .with(|it| {
    it.needs = Some(LandingNeeds::Known {
      refusals: vec![missing_declaration()],
    });
  });
  assert_eq!(found.step().kind, StepKind::Pending { fact: StepFact::Permission });
  let syncing = before_patronus.with(|it| it.syncing = true);
  assert_eq!((syncing.step().row, syncing.step().kind), (StepRow::One, StepKind::Settled));
}

/// Row 1″: someone else pushed to the remote branch commits the branch lacks: they come in first, before a restart or a
/// Safe Push, whose push would drop them; the Safe Push stays enabled (its start asks before that push)
#[test]
fn row_1_double_prime_takes_in_the_commits_of_others_on_the_remote_before_a_start() {
  let theirs = Fixture::branch().with(|it| {
    it.remote = Some((Some("theirs".to_string()), false));
    it.others = 1;
  });
  assert_eq!(shape(&theirs.step()), (StepRow::OneDoublePrime, StepKind::PickRemoteCommits { count: 1 }, None, None));
  let failed_too = theirs.with(failed(Some(false), true));
  assert_eq!(failed_too.step().kind, StepKind::PickRemoteCommits { count: 1 }, "before the restart, which pushes first");
  let parked = Fixture::branch().with(|it| {
    it.others = 1;
    it.parked = Some(Parked { note: String::new(), with: None });
  });
  assert_eq!(parked.step().row, StepRow::One, "a parked branch starts nothing");
}

/// Rows 2 and 3: a robot that failed (or was canceled) not for the approvals restarts, or offers Safe Push where Patronus
/// can't restart it; while a robot of a branch below lands a part of it, the failure waits for that robot and the steps
/// of the pull request stay. One that failed for the approvals restarts only from the pull request they now count in,
/// approved; while nobody can tell whether they count, the step is the pull request (to create, or open)
#[test]
fn rows_2_and_3_restart_a_failed_robot_or_keep_the_pull_request_while_nobody_can_tell() {
  let restart = StepKind::Restart { robot_id: "r1".to_string() };
  let row2 = Fixture::branch().with(failed(Some(false), true));
  assert_eq!((row2.step().row, row2.step().kind, row2.step().needs_readiness), (StepRow::Two, restart.clone(), false));
  let canceled = Fixture::branch().with(|it| it.robot = Some((robot_on_tip(PatronusRobotStatus::Canceled), None, None, true)));
  assert_eq!(canceled.step().kind, restart);
  let cannot = Fixture::branch().with(failed(Some(false), false));
  assert_eq!((cannot.step().row, cannot.step().kind), (StepRow::Two, StepKind::SafePush));
  // the robot of a branch below lands a part of it: no restart, it lands after that robot (row 11′), or its Safe Push
  // starts beside it
  let ancestor = Reason::Ancestor {
    landing: robot_of("core", "r5"),
    mode: domain_types::patronus::PatronusPushMode::RebaseAutosquash,
  };
  let below = Fixture::branch().with(failed(Some(false), true)).with(|it| {
    it.landing_part = true;
    it.start = Some(ancestor.clone());
  });
  let after = StepKind::AfterAncestor {
    robot: robot_of("core", "r5"),
    reason: ancestor.clone(),
  };
  assert_eq!(shape(&below.step()), (StepRow::ElevenPrime, after, None, None));
  assert!(below.step().wait, "a wait: its status says it");
  // a push into the target lands nothing beside it: it waits for that robot
  let pushes = Fixture::pushing(RouteGate::Open).with(|it| {
    it.landing_part = true;
    it.start = Some(ancestor.clone());
  });
  assert_eq!((pushes.step().row, pushes.step().safe_push), (StepRow::Push, rule(ancestor)));

  // row 3: started from #7 into the target, approved since: the restart counts the approvals
  let from_seven = |fixture: &mut Fixture| {
    fixture.robot = Some((
      PatronusRobot {
        pull_request: Some(PatronusPullRequestLink {
          number: 7,
          url: "https://github.com/acme/monorepo/pull/7".to_string(),
        }),
        ..robot_on_tip(PatronusRobotStatus::Failure)
      },
      Some(true),
      None,
      true,
    ));
  };
  let approved = ReviewReadiness::Approved { groups: Vec::new() };
  let row3 = Fixture::branch()
    .with(from_seven)
    .with(open(PullRequestBase::Target, |_| {}))
    .with(readiness(approved.clone()));
  assert_eq!((row3.step().row, row3.step().kind, row3.step().needs_readiness), (StepRow::Three, restart, true));
  // approved, but the robot started through the API: a new start from the pull request counts them
  let api = Fixture::branch()
    .with(failed(Some(true), true))
    .with(open(PullRequestBase::Target, |_| {}))
    .with(readiness(approved));
  assert_eq!((api.step().row, api.step().kind), (StepRow::Eleven, StepKind::SafePush));
  // nobody can tell whether they count: the pull request, to open or to create; without the GitHub repository Safe Push
  let unknown = ReviewReadiness::Unknown {
    reason: UnknownReadinessReason::ApprovalsNotEvaluated,
  };
  let opened = Fixture::branch()
    .with(from_seven)
    .with(open(PullRequestBase::Target, |_| {}))
    .with(readiness(unknown.clone()));
  assert_eq!((opened.step().row, opened.step().kind), (StepRow::Three, StepKind::RobotPullRequest { number: Some(7) }));
  let to_create = Fixture::branch().with(failed(Some(true), true)).with(readiness(unknown.clone()));
  assert_eq!(to_create.step().kind, StepKind::RobotPullRequest { number: None });
  let no_repository = Fixture::branch().with(failed(Some(true), true)).with(readiness(unknown)).with(|it| it.repository = false);
  assert_eq!((no_repository.step().row, no_repository.step().kind), (StepRow::Three, StepKind::SafePush));
  // before the first answer: it waits
  let first = Fixture::branch().with(failed(Some(true), true)).with(|it| it.readiness = None);
  assert_eq!(first.step().kind, StepKind::Pending { fact: StepFact::Readiness });
}

/// Row 5: an open pull request into a virtual branch is retargeted into the target, the Safe Push enabled (its start
/// retargets first, D11); 5′: one into another base, which may be meant, opens, the Safe Push disabled with why; "⋯"
/// offers the retarget of both. The pull request of a whole stack is never retargeted
#[test]
fn row_5_retargets_a_pull_request_into_a_virtual_branch_and_5_prime_opens_one_into_another_base() {
  let virtual_base = PullRequestBase::Virtual {
    from: "core".to_string(),
    retarget: "master".to_string(),
  };
  let into_core = |pull_request: &mut PullRequest| pull_request.base_ref_name = "user/virtual/core".to_string();
  let retarget = Some(StepRetarget {
    number: 7,
    base: "user/virtual/core".to_string(),
    target: "master".to_string(),
  });
  let row5 = Fixture::branch().with(open(virtual_base.clone(), into_core));
  let kind = StepKind::Retarget {
    number: 7,
    base: "user/virtual/core".to_string(),
  };
  assert_eq!((shape(&row5.step()), row5.step().retarget), ((StepRow::Five, kind, None, None), retarget));
  let release = PullRequestBase::Other { base: "release-252".to_string() };
  let row5_prime = Fixture::branch().with(open(release, |it| it.base_ref_name = "release-252".to_string()));
  let kind = StepKind::OtherBase {
    number: 7,
    base: "release-252".to_string(),
  };
  assert_eq!(shape(&row5_prime.step()), (StepRow::FivePrime, kind, Some(StepBlocker::Step), None));
  assert!(row5_prime.step().retarget.is_some(), "the retarget stays in the menu");
  let stack = Fixture::branch().with(open(virtual_base, into_core)).with(|it| it.subject = Subject::whole_stack("auth"));
  assert_eq!(stack.step().row, StepRow::FivePrime);
}

/// Row 6: Patronus merges no draft: the step opens it, the Safe Push says so, a Dry Run runs
#[test]
fn row_6_a_draft_is_a_step_that_opens_it_the_safe_push_waits_a_dry_run_runs() {
  let draft = Fixture::branch().with(open(PullRequestBase::Target, |it| it.is_draft = true));
  assert_eq!(shape(&draft.step()), (StepRow::Six, StepKind::Draft { number: 7 }, Some(StepBlocker::Step), None));
}

/// Rows 7 to 10: the approvals that count are missing, each with a Safe Push without review beside it (through the API).
/// Without an open pull request it is to create, or the pull request of the whole stack the branch is in; with one, changes requested by a
/// member of a missing group, a group that asks fewer people than it needs (nobody can approve: no request helps), or
/// the wait; right after Request Review… a suggested member the pull request asks counts as requested
#[test]
fn rows_7_to_10_the_missing_approvals_and_where_they_can_come_from() {
  let groups = |requested: &[&str], suggested: &[&str], changes: &[&str]| vec![group("Code Insight", requested, suggested, changes)];
  let approvals = |groups| missing(groups, MissingApprovalsReason::ApprovalsMissing);
  let row7 = Fixture::branch().with(readiness(approvals(groups(&[], &["pshah"], &[]))));
  let kind = StepKind::CreatePullRequest {
    groups: groups(&[], &["pshah"], &[]),
    stack: None,
    repository: true,
  };
  let step = row7.step();
  assert_eq!(shape(&step), (StepRow::Seven, kind, Some(StepBlocker::Step), None));
  assert_eq!((step.needs_readiness, step.without_review), (true, Some(WithoutReview { blocker: None })));
  let stack = StackPullRequest {
    number: 12,
    root: "air".to_string(),
  };
  let in_stack = Fixture::branch()
    .with(readiness(missing_approvals("Code Insight", Some(1))))
    .with(|it| it.stack_pull_request = Some(stack.clone()));
  assert!(matches!(in_stack.step().kind, StepKind::CreatePullRequest { stack: Some(found), .. } if found == stack));

  let with_open = |answer| Fixture::branch().with(open(PullRequestBase::Target, |_| {})).with(readiness(answer));
  let row8 = with_open(approvals(groups(&["pshah"], &[], &["pshah"])));
  let kind = StepKind::ChangesRequested {
    number: 7,
    groups: groups(&["pshah"], &[], &["pshah"]),
  };
  assert_eq!(shape(&row8.step()), (StepRow::Eight, kind, Some(StepBlocker::Step), None));
  // a profile that skips the review starts through the API beside the open pull request
  assert_eq!(row8.step().without_review, Some(WithoutReview { blocker: None }));
  let row9 = with_open(approvals(groups(&[], &["pshah"], &[])));
  let kind = StepKind::RequestReview {
    number: 7,
    groups: groups(&[], &["pshah"], &[]),
    no_eligible: false,
  };
  assert_eq!(shape(&row9.step()), (StepRow::Nine, kind, Some(StepBlocker::Step), None));
  // a profile that skips the review starts through the API beside the open pull request
  assert_eq!(row9.step().without_review, Some(WithoutReview { blocker: None }));
  // a group that needs two approvals and asks one still needs a request
  let mut two = group("Editor Platform", &["alice"], &[], &[]);
  two.needed = Some(2);
  assert_eq!(with_open(approvals(vec![two])).step().row, StepRow::Nine);
  let nobody = with_open(missing(groups(&["pshah"], &[], &[]), MissingApprovalsReason::NoEligibleReviewer));
  assert!(matches!(nobody.step().kind, StepKind::RequestReview { no_eligible: true, .. }));
  let row10 = with_open(approvals(groups(&["pshah"], &[], &[])));
  let kind = StepKind::Awaiting {
    number: 7,
    groups: groups(&["pshah"], &[], &[]),
  };
  assert_eq!(shape(&row10.step()), (StepRow::Ten, kind, Some(StepBlocker::Step), None));
  // a profile that skips the review starts through the API beside the open pull request
  assert_eq!(row10.step().without_review, Some(WithoutReview { blocker: None }));
  // right after Request Review…: Patronus answers again with the people requested before, the pull request asks him
  let asked = Fixture::branch()
    .with(open(PullRequestBase::Target, |it| {
      it.reviewers = vec![reviewer("PShah", ReviewerState::Requested, true)];
    }))
    .with(readiness(approvals(groups(&[], &["pshah"], &[]))));
  let kind = StepKind::Awaiting {
    number: 7,
    groups: groups(&["pshah"], &["pshah"], &[]),
  };
  assert_eq!((asked.step().row, asked.step().kind), (StepRow::Ten, kind));
}

/// Rows 8′ and 10′: while Patronus can't judge the approvals, the wait GitHub tells (bots left out), the Safe Push
/// still enabled: its start checks them
#[test]
fn rows_8_prime_and_10_prime_tell_the_wait_github_tells_while_patronus_cannot_judge() {
  let unknown = ReviewReadiness::Unknown {
    reason: UnknownReadinessReason::ApprovalsNotEvaluated,
  };
  let unavailable = ReviewReadiness::Unavailable {
    reason: domain_types::patronus::UnavailableReadinessReason::Error,
    message: "502".to_string(),
  };
  let reviewers = |list: Vec<Reviewer>| open(PullRequestBase::Target, move |it| it.reviewers = list);
  let changes = Fixture::branch()
    .with(reviewers(vec![
      reviewer("pshah", ReviewerState::ChangesRequested, false),
      reviewer("copilot", ReviewerState::ChangesRequested, false),
    ]))
    .with(readiness(unknown.clone()));
  let kind = StepKind::ChangesRequestedUnjudged {
    number: 7,
    by: vec!["pshah".to_string()],
  };
  assert_eq!(shape(&changes.step()), (StepRow::EightPrime, kind, None, None));
  let waits = Fixture::branch()
    .with(reviewers(vec![
      reviewer("pshah", ReviewerState::Requested, true),
      reviewer("bot[bot]", ReviewerState::Requested, true),
    ]))
    .with(readiness(unavailable));
  let kind = StepKind::AwaitingUnjudged {
    number: 7,
    reviewers: vec!["pshah".to_string()],
  };
  assert_eq!(shape(&waits.step()), (StepRow::TenPrime, kind, None, None));
  assert!(waits.step().needs_readiness);
  // asked again after the changes: a wait, not changes
  let again = Fixture::branch()
    .with(reviewers(vec![reviewer("pshah", ReviewerState::ChangesRequested, true)]))
    .with(readiness(unknown.clone()));
  assert_eq!(again.step().row, StepRow::TenPrime);
  let no_wait = Fixture::branch().with(reviewers(Vec::new())).with(readiness(unknown));
  assert_eq!(no_wait.step().row, StepRow::Eleven);
}

/// Row 11: approved, not required, or Patronus can't judge and GitHub tells no wait. While GitHub can't list the pull
/// requests, rows 5 to 10 don't apply, the readiness isn't asked, and a Safe Push without review is offered beside
/// (row 7 may apply); off GitHub none is
#[test]
fn row_11_safe_push_and_the_start_without_review_while_github_is_signed_out() {
  let approved = Fixture::branch().with(readiness(ReviewReadiness::Approved { groups: Vec::new() }));
  let step = approved.step();
  assert_eq!((shape(&step), step.needs_readiness), ((StepRow::Eleven, StepKind::SafePush, None, None), true));
  let signed_out = Fixture::branch().with(|it| {
    it.listing = signed_out();
    it.readiness = None;
    it.pull_request = Some((pull_request("auth", 7), Some(PullRequestBase::Target)));
  });
  let step = signed_out.step();
  assert_eq!(
    (step.row, step.needs_readiness, step.without_review),
    (StepRow::Eleven, false, Some(WithoutReview { blocker: None }))
  );
  let off_github = Fixture::branch().with(|it| {
    it.listing = fresh(PullRequestAvailability::NotGitHub);
    it.readiness = None;
  });
  assert_eq!((off_github.step().row, off_github.step().without_review), (StepRow::Eleven, None));
}

/// A stale answer of the readiness keeps its step while the new one loads, so the row doesn't flicker; its action
/// waits for the new answer, as does every Safe Push
#[test]
fn a_stale_readiness_keeps_its_step_and_its_action_waits_for_the_new_answer() {
  let stale = |answer: ReviewReadiness| {
    Fixture::branch().with(open(PullRequestBase::Target, |_| {})).with(|it| {
      it.readiness = Some(Fact {
        state: FactState::Stale { reason: None },
        ..answered(answer)
      });
    })
  };
  let approved = stale(ReviewReadiness::Approved { groups: Vec::new() }).step();
  assert_eq!(
    (approved.row, approved.stale_readiness, approved.safe_push),
    (StepRow::Eleven, true, Some(StepBlocker::StaleReadiness))
  );
  let awaiting = stale(missing(vec![group("Code Insight", &["pshah"], &[], &[])], MissingApprovalsReason::ApprovalsMissing)).step();
  assert_eq!((awaiting.row, awaiting.stale_readiness, awaiting.safe_push), (StepRow::Ten, true, Some(StepBlocker::Step)));
  // a read that failed after an answer is no stale answer the start would wait on: it is unavailable
  let failed = Fixture::branch().with(|it| {
    it.readiness = Some(Fact {
      state: FactState::Stale { reason: Some(failure("502")) },
      ..answered(ReviewReadiness::Approved { groups: Vec::new() })
    });
  });
  assert_eq!((failed.step().row, failed.step().stale_readiness), (StepRow::Eleven, false));
  // a stale answer the rows don't read (GitHub signed out: nothing asks it) holds nothing back
  let unread = stale(ReviewReadiness::Approved { groups: Vec::new() }).with(|it| it.listing = signed_out());
  let step = unread.step();
  assert_eq!(
    (step.row, step.needs_readiness, step.stale_readiness, step.safe_push),
    (StepRow::Eleven, false, false, None)
  );
}

/// A repository off Patronus has no slot, and keeps the reasons of the subject for every surface
#[test]
fn a_repository_not_patronus_has_no_slot_and_keeps_the_reasons_of_the_subject() {
  let off_space = Fixture::branch().with(|it| {
    it.robots_head = fresh(RobotsHead {
      availability: PatronusAvailability::NotPatronus,
      github_repository: None,
    });
    it.syncing = true;
  });
  assert_eq!(
    shape(&off_space.step()),
    (StepRow::NoSlot, StepKind::Hidden, Some(StepBlocker::Syncing), Some(StepBlocker::Syncing))
  );
}

/// The whole stack takes the same table over its stack branch: a parked member holds it local, what landed every
/// branch of it says it, its own pull request into a virtual branch is no retarget
#[test]
fn the_whole_stack_takes_the_rows_of_its_stack_branch() {
  let stack = || Fixture::branch().with(|it| it.subject = Subject::whole_stack("air"));
  let parked = stack().with(|it| {
    it.parked = Some(Parked {
      note: String::new(),
      with: Some("bazel".to_string()),
    });
  });
  let reason = rule(Reason::StackParked {
    root: "air".to_string(),
    member: "bazel".to_string(),
  });
  assert_eq!(shape(&parked.step()), (StepRow::One, StepKind::Settled, reason.clone(), reason));
  let landed = stack().with(|it| it.landed = Some(landed_by_oauth()));
  let reason = rule(Reason::StackLanded {
    root: "air".to_string(),
    by: vec![robot_of("oauth", "r9")],
    own: false,
    target: "master".to_string(),
  });
  assert_eq!(landed.step().safe_push, reason);
  assert_eq!(stack().step().row, StepRow::Eleven);
}

/// A family of the facts of the remote the step reads
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Family {
  Patronus,
  PatronusView,
  PullRequests,
  LandingNeeds,
  RobotProblems,
  Readiness,
}

/// A fact without a fresh answer
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Without {
  Loading,
  Stale,
  Unavailable,
  Unknown,
}

impl Without {
  fn state(self) -> FactState {
    match self {
      Self::Loading => FactState::Loading,
      Self::Stale => FactState::Stale {
        reason: Some(failure("a refresh failed")),
      },
      Self::Unavailable => FactState::Unavailable {
        reason: failure("the read failed"),
      },
      Self::Unknown => FactState::Unknown,
    }
  }
}

/// `fixture` with `family` as it stands `without` a fresh answer: no value while it loads or nobody asks, the earlier
/// answer while it is stale, the failure of a read before any answer
fn degraded(fixture: &Fixture, family: Family, without: Without) -> Fixture {
  let state = without.state();
  let answered_before = matches!(without, Without::Stale | Without::Unavailable);
  fixture.clone().with(|it| match family {
    Family::Patronus => {
      it.robots_head = Fact {
        state,
        value: answered_before.then(|| RobotsHead {
          availability: PatronusAvailability::Error { message: "502".to_string() },
          github_repository: None,
        }),
        ..Fact::default()
      }
    }
    Family::PatronusView => it.view = state,
    Family::PullRequests => {
      it.listing = Fact {
        state,
        value: answered_before.then(|| PullRequestAvailability::Error { message: "offline".to_string() }),
        ..Fact::default()
      }
    }
    Family::LandingNeeds => {
      // stale: the needs of the tips before stand while the needs of new tips are computed (`FactState::Stale` without a
      // reason, the answer kept); the needs of no other failure is stale
      if without == Without::Stale {
        it.needs_state = FactState::Stale { reason: None };
      } else {
        it.needs = Some(LandingNeeds::Unknown);
        it.needs_state = state;
      }
    }
    Family::RobotProblems => {
      if let Some((robot, needs_review, problems, _)) = &mut it.robot
        && robot.status == PatronusRobotStatus::Failure
      {
        match without {
          Without::Loading | Without::Unknown => *needs_review = None,
          Without::Stale => {}
          Without::Unavailable => {
            *needs_review = None;
            *problems = Some("the read failed".to_string());
          }
        }
      }
    }
    Family::Readiness => {
      it.readiness = Some(match without {
        Without::Stale => Fact {
          state: FactState::Stale { reason: None },
          ..it.readiness.clone().unwrap_or_else(|| answered(ReviewReadiness::NotRequired))
        },
        _ => Fact { state, ..Fact::default() },
      });
    }
  })
}

/// A fresh fixture of each row past 1, by name
fn rows() -> Vec<(&'static str, Fixture)> {
  let from_seven = |fixture: &mut Fixture| {
    let robot = PatronusRobot {
      pull_request: Some(PatronusPullRequestLink { number: 7, url: String::new() }),
      ..robot_on_tip(PatronusRobotStatus::Failure)
    };
    fixture.robot = Some((robot, Some(true), None, true));
  };
  let target = || open(PullRequestBase::Target, |_| {});
  let unknown = ReviewReadiness::Unknown {
    reason: UnknownReadinessReason::ApprovalsNotEvaluated,
  };
  let groups = |requested: &[&str], changes: &[&str]| missing(vec![group("Code Insight", requested, &["pshah"], changes)], MissingApprovalsReason::ApprovalsMissing);
  let reviewers = |list: Vec<Reviewer>| open(PullRequestBase::Target, move |it| it.reviewers = list);
  vec![
    (
      "1′",
      Fixture::branch().with(|it| {
        it.needs = Some(LandingNeeds::Known {
          refusals: vec![missing_declaration()],
        });
      }),
    ),
    ("2", Fixture::branch().with(failed(Some(false), true))),
    ("3", Fixture::branch().with(from_seven).with(target()).with(readiness(ReviewReadiness::NotRequired))),
    ("3 unknown", Fixture::branch().with(from_seven).with(target()).with(readiness(unknown.clone()))),
    (
      "5",
      Fixture::branch().with(open(
        PullRequestBase::Virtual {
          from: "core".to_string(),
          retarget: "master".to_string(),
        },
        |_| {},
      )),
    ),
    ("5′", Fixture::branch().with(open(PullRequestBase::Other { base: "release".to_string() }, |_| {}))),
    ("6", Fixture::branch().with(open(PullRequestBase::Target, |it| it.is_draft = true))),
    ("7", Fixture::branch().with(readiness(groups(&[], &[])))),
    ("8", Fixture::branch().with(target()).with(readiness(groups(&["pshah"], &["pshah"])))),
    ("9", Fixture::branch().with(target()).with(readiness(groups(&[], &[])))),
    ("10", Fixture::branch().with(target()).with(readiness(groups(&["pshah"], &[])))),
    (
      "8′",
      Fixture::branch()
        .with(reviewers(vec![reviewer("pshah", ReviewerState::ChangesRequested, false)]))
        .with(readiness(unknown.clone())),
    ),
    (
      "10′",
      Fixture::branch()
        .with(reviewers(vec![reviewer("pshah", ReviewerState::Requested, true)]))
        .with(readiness(unknown)),
    ),
    ("11", Fixture::branch()),
  ]
}

/// Rows 7 to 10: the approvals are missing, a "no" only an answer of the readiness gives
const fn says_missing(row: StepRow) -> bool {
  matches!(row, StepRow::Seven | StepRow::Eight | StepRow::Nine | StepRow::Ten)
}

/// Every row with every fact it reads without a fresh answer: one that loads or that nobody asks waits (row 0, every
/// Safe Push disabled), never a step a later answer turns into another; a stale one keeps the step of the answer before
/// (a stale readiness holds its action; the needs of the tips before stand while those of new tips are computed: the
/// very step, so no patch, its start waiting in its decision, `land::decide`); a read that failed is an answer that says
/// so: Patronus offers what helps, a listing or a readiness that failed never says the approvals are missing (the start
/// checks them, its popover says it), a computation of the landing needs that failed leaves them to the gate of the start
#[test]
fn every_row_with_every_fact_without_a_fresh_answer_never_answers_an_action_the_fresh_one_would_replace() {
  let families = [
    Family::Patronus,
    Family::PatronusView,
    Family::PullRequests,
    Family::LandingNeeds,
    Family::RobotProblems,
    Family::Readiness,
  ];
  let states = [Without::Loading, Without::Stale, Without::Unavailable, Without::Unknown];
  let mut failures = Vec::new();
  for (name, fixture) in rows() {
    let fresh = fixture.step();
    assert!(fresh.row != StepRow::Zero && fresh.row != StepRow::One, "row {name} decides a step: {fresh:?}");
    for family in families {
      for without in states {
        let step = degraded(&fixture, family, without).step();
        let same = step.row == fresh.row && step.kind == fresh.kind;
        let waits = step.row == StepRow::Zero && step.safe_push.is_some();
        let ok = match without {
          Without::Loading | Without::Unknown => same || waits,
          Without::Stale if family == Family::Readiness && fresh.needs_readiness => same && step.stale_readiness && step.safe_push.is_some(),
          Without::Stale if family == Family::LandingNeeds => step == fresh,
          Without::Stale => same,
          Without::Unavailable => match family {
            Family::Patronus | Family::PatronusView | Family::RobotProblems => same || (waits && matches!(step.kind, StepKind::Unavailable { .. })),
            Family::PullRequests | Family::Readiness | Family::LandingNeeds => {
              same
                || (!says_missing(step.row)
                  && matches!(
                    step.kind,
                    StepKind::SafePush
                      | StepKind::Restart { .. }
                      | StepKind::RobotPullRequest { .. }
                      | StepKind::ChangesRequestedUnjudged { .. }
                      | StepKind::AwaitingUnjudged { .. }
                  ))
            }
          },
        };
        if !ok {
          failures.push(format!(
            "row {name}, {family:?} {without:?}: {:?} {:?} {:?} instead of {:?} {:?}",
            step.row, step.kind, step.safe_push, fresh.row, fresh.kind
          ));
        }
      }
    }
  }
  assert_eq!(failures, Vec::<String>::new());
}

/// The values of the cached frame of an earlier run (`FactState::Cached`) are values: every row over them decides the
/// step the fresh answers decide, so the frame shows its steps; of the readiness such a value is a stale answer, whose
/// step stays while its start waits for the fresh one
#[test]
fn every_row_over_the_values_of_the_cached_frame_decides_the_step_of_the_fresh_answers() {
  let families = [Family::Patronus, Family::PatronusView, Family::PullRequests, Family::LandingNeeds, Family::Readiness];
  let mut failures = Vec::new();
  for (name, fixture) in rows() {
    let fresh = fixture.step();
    for family in families {
      let step = fixture
        .clone()
        .with(|it| match family {
          Family::Patronus => it.robots_head.state = FactState::Cached,
          Family::PatronusView => it.view = FactState::Cached,
          Family::PullRequests => it.listing.state = FactState::Cached,
          Family::LandingNeeds => it.needs_state = FactState::Cached,
          Family::Readiness => {
            if let Some(readiness) = &mut it.readiness {
              readiness.state = FactState::Cached;
            }
          }
          Family::RobotProblems => {}
        })
        .step();
      let ok = if family == Family::Readiness && fresh.needs_readiness {
        step.row == fresh.row && step.kind == fresh.kind && step.stale_readiness && step.safe_push.is_some()
      } else {
        step == fresh
      };
      if !ok {
        failures.push(format!("row {name}, {family:?} cached: {step:?} instead of {fresh:?}"));
      }
    }
  }
  assert_eq!(failures, Vec::<String>::new());
}

/// A repository that lands by a push into the target takes the table of its route, on Space or off it: row 1 while the
/// Status cell says why, row 0 while the gate of the route or the pull requests have no answer, 1′ before the push,
/// then "Push to master", disabled with the refusal of the gate; a Dry Run is a robot of Patronus, never offered
#[test]
fn a_push_into_the_target_is_the_step_of_its_route_and_its_gate_holds_it_back() {
  let push = Fixture::pushing;
  let no_dry_run = rule(Reason::DryRunNeedsPatronus);
  let push_step = StepKind::PushToBaseline { target: "master".to_string() };
  assert_eq!(shape(&push(RouteGate::Open).step()), (StepRow::Push, push_step.clone(), None, no_dry_run.clone()));
  assert_eq!(push(RouteGate::Open).step().lands, 2);
  let off_space = push(RouteGate::Open).with(|it| {
    it.robots_head = fresh(RobotsHead {
      availability: PatronusAvailability::NotPatronus,
      github_repository: None,
    });
  });
  assert_eq!(shape(&off_space.step()), (StepRow::Push, push_step.clone(), None, no_dry_run.clone()));

  let no_access = Reason::NoWriteAccess {
    repository: "acme/monorepo".to_string(),
    target: "master".to_string(),
  };
  let refused = push(RouteGate::Refused { reason: no_access.clone() });
  assert_eq!(shape(&refused.step()), (StepRow::Push, push_step, rule(no_access), no_dry_run.clone()));
  let confirm = push(RouteGate::Confirm {
    confirmations: vec![Reason::BaselineRequiresStatusChecks { target: "master".to_string() }],
  });
  assert_eq!(confirm.step().safe_push, None);

  let waits = push(RouteGate::Wait {
    fact: RouteFact::Permission,
    failed: None,
  });
  assert_eq!(
    shape(&waits.step()),
    (StepRow::Zero, StepKind::Pending { fact: StepFact::Permission }, Some(StepBlocker::Step), no_dry_run.clone())
  );
  // a reason of the subject outranks the wait
  let syncing = push(RouteGate::Wait {
    fact: RouteFact::TargetRules,
    failed: None,
  })
  .with(|it| it.syncing = true);
  assert_eq!(shape(&syncing.step()), (StepRow::One, StepKind::Settled, Some(StepBlocker::Syncing), no_dry_run));
  let listing = push(RouteGate::Open).with(|it| it.listing = Fact::default());
  assert_eq!(listing.step().kind, StepKind::Pending { fact: StepFact::PullRequests });
  let needs = push(RouteGate::Open).with(|it| {
    it.needs = Some(LandingNeeds::Known {
      refusals: vec![missing_declaration()],
    });
  });
  assert_eq!(needs.step().row, StepRow::OnePrime);
}

/// Row push′: while the fetched baseline has commits the copy is not built on, the step is Update Project, which builds
/// it anew on them, and Push to master is disabled with why
#[test]
fn a_fetched_baseline_ahead_of_the_copy_offers_update_project_before_the_push() {
  let ahead = Reason::BaselineAhead {
    upstream: "origin/master".to_string(),
  };
  let step = Fixture::pushing(RouteGate::Refused { reason: ahead.clone() }).step();
  assert_eq!(
    shape(&step),
    (
      StepRow::PushPrime,
      StepKind::UpdateProject {
        upstream: "origin/master".to_string()
      },
      rule(ahead),
      rule(Reason::DryRunNeedsPatronus)
    )
  );
}

/// A landing in flight keeps the Push to master action as the next step so another click can queue
#[test]
fn a_push_to_master_stays_the_next_step_while_another_landing_is_in_flight() {
  let step = Fixture::pushing(RouteGate::Open).step();
  assert_eq!(step.kind, StepKind::PushToBaseline { target: "master".to_owned() });
}

/// A repository off Patronus that lands by a merge of the pull request on GitHub takes the table of its route: no pull
/// request is Create Pull Request… (`pr`), also one GitHub merged into another branch than the target (a parent's, which
/// master lacks), with why, a mergeable one "Merge #7" (`merge`), required checks still running
/// "Auto-Merge #7", an enabled auto-merge its wait (`merge′`, Cancel Auto-Merge), what holds the merge back its reason
/// (`merge″`); GitHub not knowing whether it can merge waits (row 0), and so does the gate; a refusal of the gate
/// disables the merge
#[test]
fn a_merge_of_the_pull_request_is_the_step_of_its_route_by_what_github_tells() {
  let merging = Fixture::merging;
  let open_gate = RouteGate::Open;
  let no_dry_run = rule(Reason::DryRunNeedsPatronus);
  let merge = |auto| StepKind::MergePullRequest {
    number: 7,
    auto,
    method: MergeMethod::Rebase,
  };
  assert_eq!(
    shape(&merging(open_gate.clone(), Some(MergeStateStatus::Clean)).step()),
    (StepRow::Merge, merge(false), None, no_dry_run.clone())
  );
  let mut running = merging(open_gate.clone(), Some(MergeStateStatus::Blocked));
  if let Some((pull_request, _)) = running.pull_request.as_mut() {
    pull_request.checks = Some(domain_types::pull_request::ChecksSummary {
      state: domain_types::pull_request::ChecksState::Pending,
      passed: 1,
      failed: 0,
      pending: 1,
      failed_names: Vec::new(),
    });
  }
  assert_eq!(shape(&running.step()), (StepRow::Merge, merge(true), None, no_dry_run.clone()));
  let approvals = merging(open_gate.clone(), Some(MergeStateStatus::Blocked)).with_pull_request(|pull_request| pull_request.review_decision = Some(ReviewDecision::ReviewRequired));
  assert_eq!(
    shape(&approvals.step()),
    (
      StepRow::MergeDoublePrime,
      StepKind::MergeHeld { number: 7 },
      rule(Reason::MergeNeedsApprovals { number: 7 }),
      no_dry_run.clone()
    )
  );
  let auto_merging = merging(open_gate.clone(), Some(MergeStateStatus::Blocked)).with_pull_request(|pull_request| pull_request.auto_merge = Some(MergeMethod::Rebase));
  assert_eq!(
    shape(&auto_merging.step()),
    (
      StepRow::MergePrime,
      StepKind::AutoMerging {
        number: 7,
        method: MergeMethod::Rebase
      },
      Some(StepBlocker::Step),
      no_dry_run.clone()
    )
  );
  let none = merging(open_gate.clone(), None).with(|it| it.pull_request = None);
  assert_eq!(
    shape(&none.step()),
    (
      StepRow::PullRequest,
      StepKind::OpenPullRequest,
      rule(Reason::NoPullRequestToMerge { branch: "auth".to_string() }),
      no_dry_run.clone()
    )
  );
  let into_parent = merging(open_gate.clone(), None).with(|it| {
    let mut pull_request = pull_request("auth", 7);
    pull_request.state = PullRequestState::Merged;
    pull_request.base_ref_name = "user/virtual/core".to_string();
    it.pull_request = Some((pull_request, None));
  });
  assert_eq!(
    shape(&into_parent.step()),
    (
      StepRow::PullRequest,
      StepKind::OpenPullRequest,
      rule(Reason::MergedIntoBranch {
        number: 7,
        base: "user/virtual/core".to_string(),
        target: "master".to_string()
      }),
      no_dry_run.clone()
    )
  );
  // GitHub computes it lazily: asked again, it answers; never "it can't"
  assert_eq!(
    merging(open_gate.clone(), Some(MergeStateStatus::Unknown)).step().kind,
    StepKind::Pending { fact: StepFact::MergeState }
  );
  assert_eq!(merging(open_gate.clone(), None).step().kind, StepKind::Pending { fact: StepFact::MergeState });
  let waits = merging(
    RouteGate::Wait {
      fact: RouteFact::Permission,
      failed: None,
    },
    Some(MergeStateStatus::Clean),
  );
  assert_eq!(waits.step().kind, StepKind::Pending { fact: StepFact::Permission });
  let no_access = Reason::NoWriteAccess {
    repository: "acme/monorepo".to_string(),
    target: "master".to_string(),
  };
  assert_eq!(
    shape(&merging(RouteGate::Refused { reason: no_access.clone() }, Some(MergeStateStatus::Clean)).step()),
    (StepRow::Merge, merge(false), rule(no_access), no_dry_run)
  );
  // while Patronus lands the repository, its robot is the start, as before
  let patronus = merging(open_gate, Some(MergeStateStatus::Clean)).with(|it| {
    it.robots_head = available_head();
    it.readiness = Some(answered(ReviewReadiness::NotRequired));
  });
  assert_eq!(patronus.step().kind, StepKind::SafePush);
}

/// A layer of a stack of GitHub into the branch below it that GitHub lists in no stack: row 5 links the stack, as its
/// merge would land nothing; one GitHub lists in its stack merges with the layers below it (docs/design/github-stacks.md)
#[test]
fn row_5_links_the_stack_of_a_layer_github_lists_in_none() {
  let outside = Fixture::merging(RouteGate::Open, Some(MergeStateStatus::Clean)).with(|it| {
    if let Some((pull_request, base)) = it.pull_request.as_mut() {
      pull_request.base_ref_name = "user/virtual/root".to_string();
      *base = Some(PullRequestBase::Layer { parent: "root".to_string() });
    }
  });
  let (row, kind, blocker, _) = shape(&outside.step());
  assert_eq!((row, kind, blocker), (StepRow::Five, StepKind::LinkStack { number: 7 }, None));
  let stacked = outside.with_pull_request(|pull_request| {
    pull_request.stack = Some(domain_types::pull_request::PullRequestStackEntry {
      number: 4,
      base_ref_name: "master".to_string(),
      size: 1,
      position: 1,
    });
  });
  assert!(matches!(stacked.step().kind, StepKind::MergePullRequest { number: 7, .. }), "{:?}", stacked.step().kind);
}

/// Of a subject the view doesn't know as it is (a view of another table), Patronus is pending while the view of this
/// table is derived; once that derivation failed after the view (`Stale` with its reason) the failure of the view
/// shows; a failure Patronus answered with stays, and so does a standing that is no answer
#[test]
fn a_subject_the_view_does_not_know_waits_for_the_view_or_shows_its_failure() {
  let failure = failure("no view");
  let answers = PatronusStanding::Answers(None);
  assert_eq!(answers.of_unknown(&FactState::Stale { reason: None }), PatronusStanding::Pending);
  assert_eq!(
    answers.of_unknown(&FactState::Stale { reason: Some(failure.clone()) }),
    PatronusStanding::Answers(Some(StepFailure::ViewFailed { reason: failure }))
  );
  assert_eq!(answers.of_unknown(&FactState::Fresh), PatronusStanding::Pending);
  let logged_out = PatronusStanding::Answers(Some(StepFailure::NotLoggedIn));
  assert_eq!(logged_out.of_unknown(&FactState::Fresh), logged_out);
  assert_eq!(PatronusStanding::NotPatronus.of_unknown(&FactState::Fresh), PatronusStanding::NotPatronus);
}

/// A reason of a running Safe Push of another subject that lands the same commits (`land::start_beside`)
const fn is_beside(reason: &Reason) -> bool {
  matches!(reason, Reason::Descendant { .. } | Reason::Ancestor { .. })
}

/// The answer of Patronus about the pull request of auth that it can't judge: approvals of `groups` are required
fn unjudged_requiring(groups: &[&str]) -> Fact<SubjectReadiness> {
  fresh(SubjectReadiness {
    ask: ReviewReadinessBranch::starting_from("auth".to_string(), None, "t1".to_string(), None),
    requirement: Some(domain_types::patronus::PatronusReviewRequirement {
      required: true,
      merge_request: None,
      groups: groups
        .iter()
        .map(|name| domain_types::patronus::PatronusReviewerGroup {
          name: (*name).to_string(),
          reviewers: Vec::new(),
          paths: Vec::new(),
          branch_wide: false,
          required_approvals: None,
          collected_approvals: None,
          approved: None,
          self_approval_allowed: None,
        })
        .collect(),
      skipped: false,
    }),
    readiness: ReviewReadiness::Unknown {
      reason: UnknownReadinessReason::ApprovalsNotEvaluated,
    },
  })
}

/// Row 7″: where every missing group is one the user named (`branchdeck.autoSafePushGroups`), Safe Push marks the pull
/// request (the one it opens, or the open one Patronus can't judge) instead of row 7 or 10′; a group the user didn't name,
/// none named, or a new approval of the head since the last Safe Push leaves the rows as they were
#[test]
fn row_7_double_prime_safe_push_when_approved_for_the_groups_the_user_named() {
  let air = || vec!["Editor Core".to_string()];
  let missing = Fixture::branch().with(|it| {
    it.readiness = Some(answered(missing_approvals("Editor Core", Some(1))));
    it.auto_groups = air();
  });
  let step = missing.step();
  assert_eq!(
    (step.row, step.kind, step.safe_push, step.wait),
    (
      StepRow::SevenDoublePrime,
      StepKind::SafePushWhenApproved {
        number: None,
        groups: vec!["Editor Core".to_string()]
      },
      None,
      false
    )
  );
  // another team's approval is the user's call: row 7
  assert_eq!(missing.clone().with(|it| it.auto_groups = Vec::new()).step().row, StepRow::Seven);
  assert_eq!(
    missing.with(|it| it.readiness = Some(answered(missing_approvals("Code Insight", Some(1))))).step().row,
    StepRow::Seven
  );
  // the open pull request Patronus can't judge is marked
  let open = Fixture::branch().with(|it| {
    it.pull_request = Some((pull_request("auth", 7), Some(PullRequestBase::Target)));
    it.readiness = Some(unjudged_requiring(&["Editor Core"]));
    it.auto_groups = air();
  });
  assert_eq!(
    open.step().kind,
    StepKind::SafePushWhenApproved {
      number: Some(7),
      groups: vec!["Editor Core".to_string()]
    }
  );
  // approved since the last Safe Push: the Safe Push starts now
  let approved = open.clone().with(|it| {
    if let Some((pull_request, _)) = &mut it.pull_request {
      pull_request.approved_at = Some(5);
    }
  });
  assert_eq!(approved.step().row, StepRow::Eleven);
  // Patronus requires another group too: rows as before
  assert_ne!(
    open.with(|it| it.readiness = Some(unjudged_requiring(&["Editor Core", "Code Insight"]))).step().row,
    StepRow::SevenDoublePrime
  );
}

/// Row 10″: a pull request marked Safe Push When Approved waits for a new approval of its head, a state of the Status
/// cell; a robot that failed for approvals waits for it too; changes requested stay the user's fix; the start stays
/// possible
#[test]
fn row_10_double_prime_a_marked_pull_request_waits_for_a_new_approval_of_its_head() {
  let mut marked = pull_request("auth", 7);
  marked.armed = Some(domain_types::pull_request::ArmScope::Own);
  let armed = Fixture::branch().with(|it| {
    it.pull_request = Some((marked.clone(), Some(PullRequestBase::Target)));
    it.readiness = Some(unjudged_requiring(&["Editor Core"]));
  });
  let step = armed.step();
  assert_eq!(
    (step.row, step.kind.clone(), step.safe_push, step.wait),
    (
      StepRow::TenDoublePrime,
      StepKind::StartsWhenApproved {
        number: 7,
        groups: vec!["Editor Core".to_string()],
        state: ArmWait::Waiting
      },
      None,
      true
    )
  );
  // a robot that failed for approvals Patronus didn't count waits for the next approval
  let failed_for_review = armed.clone().with(failed(Some(true), true));
  assert_eq!(failed_for_review.step().row, StepRow::TenDoublePrime);
  let approved_again = failed_for_review.with(|it| {
    if let Some((pull_request, _)) = &mut it.pull_request {
      pull_request.approved_at = Some(5);
    }
  });
  assert!(matches!(approved_again.step().kind, StepKind::StartsWhenApproved { state: ArmWait::Starting, .. }));
  // commits the remote lacks: the approval didn't see them, the push is the user's move
  let unpushed = approved_again.with(|it| it.remote = Some((Some("t0".to_string()), false)));
  let step = unpushed.step();
  assert_eq!((step.row, step.wait), (StepRow::TenDoublePrime, false));
  assert!(matches!(step.kind, StepKind::StartsWhenApproved { state: ArmWait::NeedsPush, .. }));
  // changes requested: the fix is the user's
  let changes = armed.with(changes_requested);
  assert_eq!(changes.step().row, StepRow::EightPrime);
}

/// Row 9″: a review bot asks for a person to read the open pull request: Request Review…, the user's move, the mark
/// kept and the start possible; changes requested stay row 8′, an approval Patronus counts row 11
#[test]
fn row_9_double_prime_a_review_bot_asks_for_a_person() {
  let verdict = domain_types::pull_request::BotVerdict {
    login: "air-bot".to_string(),
    url: "https://github.com/acme/monorepo/pull/7#c1".to_string(),
    at: 5,
  };
  let mut asked = pull_request("auth", 7);
  asked.armed = Some(domain_types::pull_request::ArmScope::Own);
  asked.bot_verdict = Some(verdict.clone());
  let fixture = Fixture::branch().with(|it| {
    it.pull_request = Some((asked.clone(), Some(PullRequestBase::Target)));
    it.readiness = Some(unjudged_requiring(&["Editor Core"]));
  });
  let step = fixture.step();
  assert_eq!(
    (step.row, step.kind.clone(), step.safe_push, step.wait),
    (
      StepRow::NineDoublePrime,
      StepKind::PersonAsked {
        number: 7,
        by: "air-bot".to_string(),
        url: verdict.url,
        groups: vec!["Editor Core".to_string()],
        armed: true
      },
      None,
      false
    )
  );
  // Patronus says approved: the Safe Push
  let approved = fixture.clone().with(|it| it.readiness = Some(answered(ReviewReadiness::NotRequired)));
  assert_eq!(approved.step().row, StepRow::Eleven);
  // missing approvals of an evaluated answer: still the person the bot asks for
  let missing = fixture.clone().with(|it| it.readiness = Some(answered(missing_approvals("Editor Core", Some(1)))));
  assert_eq!(missing.step().row, StepRow::NineDoublePrime);
  // changes requested: the fix is the user's
  let changes = fixture.with(changes_requested);
  assert_eq!(changes.step().row, StepRow::EightPrime);
}

/// Its open pull request: the lead requested changes
fn changes_requested(it: &mut Fixture) {
  if let Some((pull_request, _)) = &mut it.pull_request {
    pull_request.reviewers = vec![Reviewer {
      login: "lead".to_string(),
      state: ReviewerState::ChangesRequested,
      requested: false,
    }];
  }
}

/// Row 1‴ (`running_restart`): the restart of its own running Safe Push is the step where the robot offers it, which it
/// does only while the restart helps (`holds::restart_action`: it took an older commit the remote lacks the work of, or
/// it will fail); a robot on the subject as it is, a Dry Run, a canceling one and a subject something else holds still
/// keep row 1, the Status cell saying why
#[test]
fn a_running_safe_push_restarts_as_the_step_where_its_restart_helps() {
  let decide = |fixture: &Fixture, failing: bool| {
    let standing = fixture.standing();
    let mut facts = fixture.facts(&standing);
    facts.robot = facts.robot.map(|robot| StepRobot { failing, ..robot });
    let step = next_step(&facts);
    (step.row, step.kind)
  };
  let running = |status: PatronusRobotStatus, mode: domain_types::patronus::PatronusPushMode, restart: bool| {
    Fixture::branch().with(|it| {
      let mut robot = robot_on_tip(status);
      robot.push_mode = mode;
      it.robot = Some((robot, None, None, restart));
      // its own robot holds the push of the branch
      it.held = true;
    })
  };
  let restart = (StepRow::OneTriplePrime, StepKind::Restart { robot_id: "r1".to_string() });
  let settled = (StepRow::One, StepKind::Settled);
  let safe_push = running(PatronusRobotStatus::Running, domain_types::patronus::PatronusPushMode::RebaseAutosquash, true);
  assert_eq!(decide(&safe_push, false), restart, "it took an older commit: the restart pushes and restarts");
  assert_eq!(decide(&safe_push, true), restart, "it will fail");
  let lands = running(PatronusRobotStatus::Running, domain_types::patronus::PatronusPushMode::RebaseAutosquash, false);
  assert_eq!(decide(&lands, false), settled, "it lands the subject as it is: no restart helps");
  assert_eq!(
    decide(&running(PatronusRobotStatus::Running, domain_types::patronus::PatronusPushMode::DryRun, true), true),
    settled,
    "a Dry Run lands nothing"
  );
  assert_eq!(
    decide(
      &running(PatronusRobotStatus::Canceling, domain_types::patronus::PatronusPushMode::RebaseAutosquash, true),
      false
    ),
    settled,
    "it stops already"
  );
  for still in [
    safe_push.clone().with(|it| it.blocked = true),
    safe_push.clone().with(|it| it.syncing = true),
    safe_push.with(|it| it.parked = Some(Parked { note: String::new(), with: None })),
  ] {
    assert_eq!(decide(&still, true), settled, "something else holds it still");
  }
}
