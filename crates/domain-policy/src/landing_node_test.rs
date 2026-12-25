use crate::landing_node::{NodeFacts, hosts_whole_stack, is_users_move, landing_node, root_own_node};
use crate::next_step::next_step;
use crate::next_step_test::{Fixture, failed, failure, fresh, group, missing, open, readiness, reviewer, robot_on_tip, signed_out};
use domain_types::fixtures::{robot_of, whole_stack_robot_of};
use domain_types::landing::{Landed, LandedBy};
use domain_types::landing_route::{RouteFact, RouteGate};
use domain_types::next_step::{LandingNode, LandingNodeKind, NextStep, NodeLabel, StackPullRequest, StepFact, StepFailure, StepKind};
use domain_types::patronus::{MissingApprovalsReason, PatronusAvailability, PatronusPushMode, PatronusRobotStatus, ReviewReadiness, UnknownReadinessReason};
use domain_types::pull_request::{PullRequestAvailability, PullRequestBase, ReviewerState};
use domain_types::reason::Reason;
use domain_types::repository_view::RobotOf;
use domain_types::session::{BranchStatus, Fact, FactState, Parked, RobotsHead};
use pretty_assertions::assert_eq;

/// The node of `fixture` with the row's `status` and the robot that lands it with more
fn node_of(fixture: &Fixture, status: BranchStatus, lands_with: Option<&RobotOf>) -> LandingNode {
  with_node_facts(fixture, status, lands_with, landing_node)
}

/// `read` of the facts of the node of `fixture` with the row's `status` and the robot that lands it with more
fn with_node_facts<T>(fixture: &Fixture, status: BranchStatus, lands_with: Option<&RobotOf>, read: impl FnOnce(&NodeFacts<'_>) -> T) -> T {
  let standing = fixture.standing();
  read(&NodeFacts {
    step: fixture.facts(&standing),
    status,
    blocked_by: (status == BranchStatus::Blocked).then_some("core"),
    lands_with,
    lands_failing: false,
    lands_after: None,
    push_pending: false,
    regenerate: &[],
    regenerate_fix: None,
    shown: None,
  })
}

fn node(fixture: &Fixture) -> LandingNode {
  node_of(fixture, BranchStatus::Unchanged, None)
}

fn kind_and_label(node: &LandingNode) -> (LandingNodeKind, NodeLabel) {
  (node.kind, node.label.clone())
}

/// What the subject is itself (parked, a failure, landed, blocked, its own robot running) stays through a running move
/// of the row; a parked branch a Safe Push lands already is landing; a sync of the row passes
#[test]
fn the_node_of_the_subject_itself_parked_failing_landed_blocked_or_its_robot_running_stays_through_a_move() {
  let parked = Parked {
    note: "after the release".to_string(),
    with: None,
  };
  let local = Fixture::branch().with(|it| it.parked = Some(parked.clone()));
  let kept = node(&local);
  assert_eq!((kept.kind, kept.move_shows), (LandingNodeKind::Parked, true), "a move of a parked branch is made");
  let conflict = node_of(&local, BranchStatus::MergeConflict, None);
  assert_eq!((conflict.label, conflict.move_shows), (NodeLabel::Parked { parked, conflict: true }, false));
  let failed_sync = node_of(&Fixture::branch(), BranchStatus::Error, None);
  assert_eq!(
    kind_and_label(&failed_sync),
    (
      LandingNodeKind::NeedsFix,
      NodeLabel::SyncFailed {
        status: BranchStatus::Error,
        problem: None
      }
    )
  );
  let landed = Landed {
    by: LandedBy::Baseline {
      upstream: "origin/master".to_string(),
    },
    after: Vec::new(),
  };
  let in_master = node(&Fixture::branch().with(|it| it.landed = Some(landed.clone())));
  assert_eq!(
    (in_master.kind, in_master.label, in_master.move_shows),
    (LandingNodeKind::InMaster, NodeLabel::Landed { landed }, false)
  );
  let blocked = node_of(&Fixture::branch().with(|it| it.blocked = true), BranchStatus::Blocked, None);
  assert_eq!((blocked.kind, blocked.shows.as_deref()), (LandingNodeKind::Waiting, Some("core")));
  let syncing = node(&Fixture::branch().with(|it| it.syncing = true));
  assert_eq!(syncing.kind, LandingNodeKind::Ready, "a sync passes: the node keeps the state it started from");
  let running = node(&Fixture::branch().with(|it| it.robot = Some((robot_on_tip(PatronusRobotStatus::Running), None, None, false))));
  assert_eq!((running.kind, running.robot, running.move_shows), (LandingNodeKind::Landing, true, false));
  let dry = Fixture::branch().with(|it| {
    let mut robot = robot_on_tip(PatronusRobotStatus::Running);
    robot.push_mode = PatronusPushMode::DryRun;
    it.robot = Some((robot, None, None, false));
  });
  assert_eq!(node(&dry).kind, LandingNodeKind::Waiting, "a dry run lands nothing");
  let oauth = robot_of("oauth", "r9");
  let with = node_of(&local, BranchStatus::Unchanged, Some(&oauth));
  assert_eq!(kind_and_label(&with), (LandingNodeKind::Landing, NodeLabel::LandsWith { by: oauth }));
}

/// Ready once Patronus judged the approvals; otherwise the start is the user's step, and Patronus checks them then. A
/// robot that lands an ancestor holds it: it waits, offering to show that branch (not the whole stack's)
#[test]
fn is_ready_to_land_once_patronus_judged_the_approvals_else_the_start_is_the_users_step() {
  assert_eq!(kind_and_label(&node(&Fixture::branch())), (LandingNodeKind::Ready, NodeLabel::Ready { lands: 2 }));
  let unknown = Fixture::branch().with(readiness(ReviewReadiness::Unknown {
    reason: UnknownReadinessReason::Skipped,
  }));
  assert_eq!(
    kind_and_label(&node(&unknown)),
    (LandingNodeKind::YourStep, NodeLabel::AtStart { lands: 2, unlisted: None })
  );
  let signed_out = Fixture::branch().with(|it| it.listing = signed_out());
  let unlisted = NodeLabel::AtStart {
    lands: 2,
    unlisted: Some(PullRequestAvailability::SignedOut),
  };
  assert_eq!(kind_and_label(&node(&signed_out)), (LandingNodeKind::YourStep, unlisted));
  let ancestor = |landing: RobotOf| {
    Fixture::branch().with(|it| {
      it.start = Some(Reason::Ancestor {
        landing,
        mode: PatronusPushMode::RebaseAutosquash,
      });
    })
  };
  let below = node(&ancestor(robot_of("core", "r5")));
  assert_eq!((below.kind, below.shows.as_deref()), (LandingNodeKind::Waiting, Some("core")));
  assert_eq!(node(&ancestor(whole_stack_robot_of("air", "r6"))).shows, None);
}

/// The other steps: the user's (a retarget, a draft, a pull request, a review), a fix (changes requested, a failed
/// robot), a wait (the reviewers, a base that may be meant, the pull request of the whole stack)
#[test]
fn waits_for_others_the_reviewers_a_base_that_may_be_meant_and_is_the_users_step_otherwise() {
  let kind = |fixture: Fixture| node(&fixture).kind;
  let virtual_base = PullRequestBase::Virtual {
    from: "core".to_string(),
    retarget: "master".to_string(),
  };
  assert_eq!(kind(Fixture::branch().with(open(virtual_base, |_| {}))), LandingNodeKind::YourStep);
  assert_eq!(
    kind(Fixture::branch().with(open(PullRequestBase::Other { base: "release".to_string() }, |_| {}))),
    LandingNodeKind::Waiting
  );
  assert_eq!(
    kind(Fixture::branch().with(open(PullRequestBase::Target, |it| it.is_draft = true))),
    LandingNodeKind::YourStep
  );
  let groups = |requested: &[&str], changes: &[&str]| missing(vec![group("Code Insight", requested, &[], changes)], MissingApprovalsReason::ApprovalsMissing);
  assert_eq!(kind(Fixture::branch().with(readiness(groups(&[], &[])))), LandingNodeKind::YourStep);
  let in_stack = Fixture::branch().with(readiness(groups(&[], &[]))).with(|it| {
    it.stack_pull_request = Some(StackPullRequest {
      number: 12,
      root: "air".to_string(),
    });
  });
  assert_eq!(kind(in_stack), LandingNodeKind::LandsTogether, "its approvals count in the pull request of its whole stack");
  let with_open = |answer| Fixture::branch().with(open(PullRequestBase::Target, |_| {})).with(readiness(answer));
  assert_eq!(kind(with_open(groups(&["pshah"], &["pshah"]))), LandingNodeKind::NeedsFix);
  assert_eq!(kind(with_open(groups(&[], &[]))), LandingNodeKind::YourStep);
  let awaiting = node(&with_open(groups(&["pshah"], &[])));
  assert!(matches!(&awaiting.label, NodeLabel::Step { step } if matches!(step.kind, StepKind::Awaiting { .. })));
  assert_eq!(awaiting.kind, LandingNodeKind::Waiting);
  let failed_robot = node(&Fixture::branch().with(failed(Some(false), true)));
  assert_eq!((failed_robot.kind, failed_robot.robot), (LandingNodeKind::NeedsFix, true));
}

/// Before the first answers the node waits as the step does, and the header counts no move of it; a failed read of
/// Patronus says it, a login being the user's step; why a robot failed decides whether a restart helps
#[test]
fn waits_for_the_first_answers_as_the_step_does_and_says_a_read_that_failed() {
  let pending = node(&Fixture::branch().with(|it| it.robots_head = Fact::default()));
  assert_eq!(
    (pending.kind, pending.pending, pending.label),
    (LandingNodeKind::Waiting, true, NodeLabel::Waits { fact: StepFact::Patronus })
  );
  let not_logged_in = Fixture::branch().with(|it| {
    it.robots_head = Fact {
      state: FactState::Unavailable { reason: failure("not logged in") },
      ..fresh(RobotsHead {
        availability: PatronusAvailability::NotLoggedIn,
        github_repository: None,
      })
    }
  });
  let login = node(&not_logged_in);
  assert_eq!(
    kind_and_label(&login),
    (
      LandingNodeKind::YourStep,
      NodeLabel::Unavailable {
        failure: StepFailure::NotLoggedIn
      }
    )
  );
  let outage = node(&Fixture::branch().with(|it| {
    it.robots_head = Fact {
      state: FactState::Unavailable {
        reason: failure("502 Bad Gateway"),
      },
      ..fresh(RobotsHead {
        availability: PatronusAvailability::Error {
          message: "502 Bad Gateway".to_string(),
        },
        github_repository: None,
      })
    };
  }));
  assert_eq!(outage.kind, LandingNodeKind::Unavailable, "nobody waits for a service that failed");
  let empty = node(&Fixture::branch().with(|it| it.commit_count = 0));
  assert_eq!(kind_and_label(&empty), (LandingNodeKind::Nothing, NodeLabel::NoCommits));
  let problems = node(&Fixture::branch().with(failed(None, true)));
  assert_eq!((problems.pending, problems.label), (true, NodeLabel::Waits { fact: StepFact::RobotProblems }));
  let not_given = Fixture::branch().with(|it| it.robot = Some((robot_on_tip(PatronusRobotStatus::Failure), None, Some("timeout".to_string()), true)));
  let given = node(&not_given);
  assert_eq!(
    (given.kind, given.label),
    (
      LandingNodeKind::NeedsFix,
      NodeLabel::RobotFailed {
        problems: Some("timeout".to_string())
      }
    )
  );
  let readiness = node(&Fixture::branch().with(|it| it.readiness = None));
  assert!(readiness.pending && matches!(&readiness.label, NodeLabel::Step { step } if step.kind == StepKind::Pending { fact: StepFact::Readiness }));
}

/// Off Patronus a branch lands through its pull request: the node says what it waits for, or the push it needs first
#[test]
fn off_space_a_branch_lands_through_its_pull_request() {
  let off_space = |change: fn(&mut Fixture)| {
    Fixture::branch().with(|it| {
      it.robots_head = fresh(RobotsHead {
        availability: PatronusAvailability::NotPatronus,
        github_repository: None,
      });
      change(it);
    })
  };
  let label = |fixture: Fixture| node(&fixture).label;
  assert_eq!(label(off_space(|it| it.listing = Fact::default())), NodeLabel::Waits { fact: StepFact::PullRequests });
  assert_eq!(label(off_space(|it| it.listing = fresh(PullRequestAvailability::NotGitHub))), NodeLabel::Pushed);
  assert_eq!(label(off_space(|_| {})), NodeLabel::NoPullRequest);
  assert_eq!(
    label(off_space(|it| open(PullRequestBase::Target, |pr| pr.is_draft = true)(it))),
    NodeLabel::Draft { number: 7 }
  );
  let changes = off_space(|it| {
    open(PullRequestBase::Target, |pr| {
      pr.reviewers = vec![reviewer("pshah", ReviewerState::ChangesRequested, false)];
    })(it);
  });
  let by = vec!["pshah".to_string()];
  assert_eq!(label(changes), NodeLabel::ChangesRequestedBy { number: 7, by: by.clone() });
  let waits = off_space(|it| open(PullRequestBase::Target, |pr| pr.reviewers = vec![reviewer("pshah", ReviewerState::Requested, true)])(it));
  assert_eq!(label(waits), NodeLabel::WaitsFor { number: 7, reviewers: by });
  assert_eq!(label(off_space(|it| open(PullRequestBase::Target, |_| {})(it))), NodeLabel::LandsThrough { number: 7 });
}

#[test]
fn a_filled_node_is_the_users_move() {
  let moves: Vec<LandingNodeKind> = [
    LandingNodeKind::Ready,
    LandingNodeKind::YourStep,
    LandingNodeKind::NeedsFix,
    LandingNodeKind::Landing,
    LandingNodeKind::Waiting,
    LandingNodeKind::Parked,
    LandingNodeKind::InMaster,
  ]
  .into_iter()
  .filter(|kind| is_users_move(*kind))
  .collect();
  assert_eq!(moves, vec![LandingNodeKind::Ready, LandingNodeKind::YourStep, LandingNodeKind::NeedsFix]);
}

/// A repository that lands by a push into the target is ready once the push can land it, on Space or off it, whatever
/// the readiness: the user's move; a refusal of the gate of the route is a wait for others, a fact of the gate without
/// an answer a wait that nobody counts yet, a running Safe Push that holds the branch a wait
#[test]
fn a_push_into_the_target_is_ready_and_a_refusal_of_its_gate_can_t_land() {
  let push = Fixture::pushing;
  let ready = node(&push(RouteGate::Open).with(|it| it.readiness = None));
  assert!(matches!(
    (ready.kind, &ready.label),
    (LandingNodeKind::Ready, NodeLabel::Step { step }) if matches!(step.kind, StepKind::PushToBaseline { .. })
  ));
  assert!(is_users_move(ready.kind));
  let off_space = push(RouteGate::Open).with(|it| {
    it.robots_head = fresh(RobotsHead {
      availability: PatronusAvailability::NotPatronus,
      github_repository: None,
    });
  });
  assert_eq!(node(&off_space).kind, LandingNodeKind::Ready);

  let no_access = Reason::NoWriteAccess {
    repository: "acme/monorepo".to_string(),
    target: "master".to_string(),
  };
  assert_eq!(
    kind_and_label(&node(&push(RouteGate::Refused { reason: no_access.clone() }))),
    (LandingNodeKind::CannotLand, NodeLabel::StartWaits { reason: no_access, beside: false })
  );
  let waits = node(&push(RouteGate::Wait {
    fact: RouteFact::TargetRules,
    failed: None,
  }));
  assert_eq!((waits.kind, waits.pending), (LandingNodeKind::Waiting, true));
  assert_eq!(
    kind_and_label(&node(&push(RouteGate::Open).with(|it| it.held = true))),
    (LandingNodeKind::Waiting, NodeLabel::Held)
  );
}

/// The fetched baseline has commits the copy is not built on (row push′): Update Project is the user's step
#[test]
fn a_fetched_baseline_ahead_of_the_copy_makes_the_update_the_users_step() {
  let ahead = node(&Fixture::pushing(RouteGate::Refused {
    reason: Reason::BaselineAhead {
      upstream: "origin/master".to_string(),
    },
  }));
  assert!(matches!(
    (ahead.kind, &ahead.label),
    (LandingNodeKind::YourStep, NodeLabel::Step { step }) if matches!(step.kind, StepKind::UpdateProject { .. })
  ));
}

/// A merge of the pull request on GitHub: ready when GitHub can merge it, landing while its auto-merge is enabled, a fix
/// for a conflict or failing required checks, the user's step for a head behind its base, a wait for approvals; a refusal
/// of the gate waits
#[test]
fn a_merge_of_the_pull_request_is_ready_landing_a_fix_or_a_wait_by_what_holds_it_back() {
  use domain_types::pull_request::{MergeMethod, MergeStateStatus, ReviewDecision};
  let merging = Fixture::merging;
  let kind = |fixture: &Fixture| node(fixture).kind;
  assert_eq!(kind(&merging(RouteGate::Open, Some(MergeStateStatus::Clean))), LandingNodeKind::Ready);
  let auto = merging(RouteGate::Open, Some(MergeStateStatus::Blocked)).with_pull_request(|pull_request| pull_request.auto_merge = Some(MergeMethod::Rebase));
  assert_eq!(kind(&auto), LandingNodeKind::Landing);
  assert_eq!(kind(&merging(RouteGate::Open, Some(MergeStateStatus::Dirty))), LandingNodeKind::NeedsFix);
  assert_eq!(kind(&merging(RouteGate::Open, Some(MergeStateStatus::Behind))), LandingNodeKind::YourStep);
  let approvals = merging(RouteGate::Open, Some(MergeStateStatus::Blocked)).with_pull_request(|pull_request| pull_request.review_decision = Some(ReviewDecision::ReviewRequired));
  assert_eq!(kind(&approvals), LandingNodeKind::Waiting);
  assert_eq!(kind(&merging(RouteGate::Open, None).with(|it| it.pull_request = None)), LandingNodeKind::YourStep);
  let no_access = Reason::NoWriteAccess {
    repository: "acme/monorepo".to_string(),
    target: "master".to_string(),
  };
  assert_eq!(
    kind_and_label(&node(&merging(RouteGate::Refused { reason: no_access.clone() }, Some(MergeStateStatus::Clean)))),
    (LandingNodeKind::CannotLand, NodeLabel::StartWaits { reason: no_access, beside: false })
  );
  let unknown = node(&merging(RouteGate::Open, Some(MergeStateStatus::Unknown)));
  assert_eq!((unknown.kind, unknown.pending), (LandingNodeKind::Waiting, true));
}

/// The row of the root of a stack that forks hosts its whole stack: it takes the node of the whole stack, whose step its
/// slot shows, unless something of the root itself decides it, as for any branch (a failure, all of it in master, a
/// block, its own robot running or failed, a Safe Push that lands it); its own step decides nothing then
#[test]
fn the_root_that_hosts_its_whole_stack_keeps_its_own_node_only_while_its_own_facts_decide_it() {
  let own = |fixture: &Fixture, status: BranchStatus, lands_with: Option<&RobotOf>| with_node_facts(fixture, status, lands_with, root_own_node);
  assert_eq!(own(&Fixture::branch(), BranchStatus::Unchanged, None), None, "ready to land: the node of its whole stack");
  let draft = Fixture::branch().with(open(PullRequestBase::Target, |it| it.is_draft = true));
  assert_eq!(
    own(&draft, BranchStatus::Unchanged, None),
    None,
    "a step of its own pull request: the node of its whole stack"
  );
  let conflict = own(&Fixture::branch(), BranchStatus::MergeConflict, None).map(|node| node.kind);
  assert_eq!(conflict, Some(LandingNodeKind::NeedsFix), "its failure stays its fix");
  let running = own(
    &Fixture::branch().with(|it| it.robot = Some((robot_on_tip(PatronusRobotStatus::Running), None, None, false))),
    BranchStatus::Unchanged,
    None,
  );
  assert_eq!(running.map(|node| (node.kind, node.ring)), Some((LandingNodeKind::Landing, true)), "its own robot runs");
  let failed = own(&Fixture::branch().with(failed(Some(false), true)), BranchStatus::Unchanged, None);
  assert_eq!(failed.map(|node| (node.kind, node.robot)), Some((LandingNodeKind::NeedsFix, true)), "its own robot failed");
  let whole = whole_stack_robot_of("auth", "r9");
  let lands = own(&Fixture::branch(), BranchStatus::Unchanged, Some(&whole)).map(|node| node.label);
  assert_eq!(lands, Some(NodeLabel::LandsWith { by: whole }), "the robot of its whole stack lands it");
}

/// The row of the root of a stack that forks hosts its whole stack while the stack lands as one unit and the root has
/// work of its own left: not while the whole stack holds a parked branch (it lands in pieces), nor once all of the root
/// is in master, whose row offers no start as of every landed branch, nor off Patronus, where the slot shows no step
#[test]
fn the_root_hosts_its_whole_stack_while_it_lands_as_one_unit_and_has_work_left() {
  let whole = |kind: LandingNodeKind| LandingNode { kind, ..node(&Fixture::branch()) };
  let safe_push = next_step(&Fixture::branch().facts(&Fixture::branch().standing()));
  let hosts = |fixture: &Fixture, stack: &LandingNode| with_node_facts(fixture, BranchStatus::Unchanged, None, |facts| hosts_whole_stack(facts, stack, &safe_push));
  assert!(hosts(&Fixture::branch(), &whole(LandingNodeKind::Ready)));
  assert!(hosts(&Fixture::branch(), &whole(LandingNodeKind::Waiting)), "a whole stack that waits is still the unit");
  assert!(!hosts(&Fixture::branch(), &whole(LandingNodeKind::Parked)), "a parked branch lands the stack in pieces");
  let landed = Fixture::branch().with(|it| {
    it.landed = Some(Landed {
      by: LandedBy::Baseline {
        upstream: "origin/master".to_string(),
      },
      after: Vec::new(),
    });
  });
  assert!(!hosts(&landed, &whole(LandingNodeKind::Ready)), "all of the root is in master: its row is its own");
  let hidden = NextStep {
    kind: StepKind::Hidden,
    ..safe_push.clone()
  };
  let off_space = with_node_facts(&Fixture::branch(), BranchStatus::Unchanged, None, |facts| {
    hosts_whole_stack(facts, &whole(LandingNodeKind::Ready), &hidden)
  });
  assert!(!off_space, "off Patronus the slot shows no step to host");
}
