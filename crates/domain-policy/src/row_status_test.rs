use crate::landing_node::{NodeFacts, landing_node};
use crate::next_step::{StepRobot, next_step};
use crate::next_step_test::{Fixture, failed, group, missing, missing_declaration, open, readiness, robot_on_tip};
use crate::row_status::{hosting_row_status, row_status};
use domain_types::conflict::RegenerateFile;
use domain_types::fixtures::robot_of;
use domain_types::landing::{Landed, LandedBy, LandingFix, StackCommit};
use domain_types::next_step::{LandingNode, LandingNodeKind, NextStep, NodeLabel, RowFact, RowStatus, StepKind};
use domain_types::patronus::{MissingApprovalsReason, PatronusPushMode, PatronusRobotStatus, ReviewReadiness, UnknownReadinessReason};
use domain_types::pull_request::PullRequestBase;
use domain_types::repository_view::{LandingNeeds, RobotOf};
use domain_types::session::{BranchStatus, FactState, Parked};
use generated_files::generated_by::GeneratedBy;
use generated_files::names::GeneratedName;
use pretty_assertions::assert_eq;

/// The robot of the row: how it runs or how it ended
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Robot {
  None,
  Running,
  /// A required check failed: it will fail
  Failing,
  Canceling,
  DryRun,
  Failed,
  Merged,
  Canceled,
}

/// The robot of a branch built on it that lands it
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LandsWith {
  None,
  Running,
  Failing,
}

/// What landed all of it
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Landing {
  None,
  Baseline,
  /// A merged Safe Push of a branch built on it
  Other,
}

/// One row of the exhaustive table
#[derive(Clone, Copy, Debug)]
struct Row {
  status: BranchStatus,
  robot: Robot,
  lands_with: LandsWith,
  landed: Landing,
  parked: bool,
  /// Its copy holds a generated file the words merged
  regenerate: bool,
}

const STATUSES: [BranchStatus; 6] = [
  BranchStatus::Unchanged,
  BranchStatus::Updated,
  BranchStatus::Error,
  BranchStatus::MergeConflict,
  BranchStatus::AnalyzingConflict,
  BranchStatus::Blocked,
];
const ROBOTS: [Robot; 8] = [
  Robot::None,
  Robot::Running,
  Robot::Failing,
  Robot::Canceling,
  Robot::DryRun,
  Robot::Failed,
  Robot::Merged,
  Robot::Canceled,
];

impl Row {
  const fn plain() -> Self {
    Self {
      status: BranchStatus::Unchanged,
      robot: Robot::None,
      lands_with: LandsWith::None,
      landed: Landing::None,
      parked: false,
      regenerate: false,
    }
  }

  const fn conflict(self) -> bool {
    matches!(self.status, BranchStatus::Error | BranchStatus::MergeConflict | BranchStatus::AnalyzingConflict)
  }

  const fn runs(self) -> bool {
    matches!(self.robot, Robot::Running | Robot::Failing | Robot::Canceling | Robot::DryRun)
  }

  /// A Safe Push that will land it runs: its own or one of a branch built on it, neither failing nor canceling
  const fn landing(self) -> bool {
    matches!(self.robot, Robot::Running) || matches!(self.lands_with, LandsWith::Running)
  }

  fn fixture(self) -> Fixture {
    Fixture::branch().with(|it| {
      it.sync_failed = self.conflict();
      it.blocked = self.status == BranchStatus::Blocked;
      it.parked = self.parked.then(|| Parked {
        note: "after the release".to_string(),
        with: None,
      });
      it.landed = match self.landed {
        Landing::None => None,
        Landing::Baseline => Some(Landed {
          by: LandedBy::Baseline {
            upstream: "origin/master".to_string(),
          },
          after: Vec::new(),
        }),
        Landing::Other => Some(Landed {
          by: LandedBy::Robots {
            by: vec![robot_of("oauth", "r9")],
            own: false,
            target: "master".to_string(),
          },
          after: Vec::new(),
        }),
      };
      let (status, mode) = match self.robot {
        Robot::None => return,
        Robot::Running | Robot::Failing => (PatronusRobotStatus::Running, PatronusPushMode::RebaseAutosquash),
        Robot::Canceling => (PatronusRobotStatus::Canceling, PatronusPushMode::RebaseAutosquash),
        Robot::DryRun => (PatronusRobotStatus::Running, PatronusPushMode::DryRun),
        Robot::Failed => (PatronusRobotStatus::Failure, PatronusPushMode::RebaseAutosquash),
        Robot::Merged => (PatronusRobotStatus::Success, PatronusPushMode::RebaseAutosquash),
        Robot::Canceled => (PatronusRobotStatus::Canceled, PatronusPushMode::RebaseAutosquash),
      };
      let mut robot = robot_on_tip(status);
      robot.push_mode = mode;
      it.robot = Some((robot, Some(false), None, false));
    })
  }

  /// The node, the Status cell and the kind of the next step of the row
  fn decide(self) -> (LandingNode, RowStatus, StepKind) {
    let fixture = self.fixture();
    let standing = fixture.standing();
    let mut step = fixture.facts(&standing);
    if self.robot == Robot::Failing {
      step.robot = step.robot.map(|robot| StepRobot { failing: true, ..robot });
    }
    let oauth = robot_of("oauth", "r9");
    let files = if self.regenerate { vec![regenerate_file()] } else { Vec::new() };
    let fix = restack();
    let facts = NodeFacts {
      step,
      status: self.status,
      blocked_by: (self.status == BranchStatus::Blocked).then_some("core"),
      lands_with: (self.lands_with != LandsWith::None).then_some(&oauth),
      lands_failing: self.lands_with == LandsWith::Failing,
      lands_after: None,
      push_pending: false,
      regenerate: &files,
      regenerate_fix: self.regenerate.then_some(&fix),
      shown: None,
    };
    (landing_node(&facts), row_status(&facts), next_step(&step).kind)
  }
}

fn every_row() -> Vec<Row> {
  let mut rows = Vec::new();
  for status in STATUSES {
    for robot in ROBOTS {
      for lands_with in [LandsWith::None, LandsWith::Running, LandsWith::Failing] {
        for landed in [Landing::None, Landing::Baseline, Landing::Other] {
          for parked in [false, true] {
            for regenerate in [false, true] {
              rows.push(Row {
                status,
                robot,
                lands_with,
                landed,
                parked,
                regenerate,
              });
            }
          }
        }
      }
    }
  }
  rows
}

fn says(status: &RowStatus, fact: &RowFact) -> bool {
  status.main.as_ref() == Some(fact) || status.also.contains(fact)
}

const RUNNING: RowFact = RowFact::Robot { running: true, failed: false };

/// The running Safe Push of oauth, built on the branch, lands it
fn lands_with_oauth(failing: bool) -> RowFact {
  RowFact::LandsWith {
    by: robot_of("oauth", "r9"),
    failing,
    after: None,
  }
}

/// Over every combination of the facts of a row: no exceptional fact drops from the row (a running robot, a failed
/// sync, a block, what landed it, parked, a failed robot); the node and the cell tell one story (the ring with the
/// running robot first in the cell, a node that needs a fix with the failed sync in the cell, a block only while no
/// Safe Push lands it); a row whose next step is settled says why in its cell
#[test]
fn no_fact_of_a_row_drops_and_the_node_and_the_cell_tell_one_story() {
  for row in every_row() {
    let (node, status, step) = row.decide();
    let context = format!("{row:?}: {node:?} {status:?}");
    if row.runs() {
      assert!(says(&status, &RUNNING), "the running robot shows: {context}");
    }
    if row.conflict() {
      assert!(says(&status, &RowFact::SyncFailed { status: row.status }), "the failed sync shows: {context}");
    }
    if row.status == BranchStatus::Blocked {
      assert!(says(&status, &RowFact::Blocked { by: Some("core".to_string()) }), "the block shows: {context}");
    }
    if row.landed != Landing::None {
      assert!(says(&status, &RowFact::Landed), "what landed it shows: {context}");
    }
    if row.parked {
      assert!(says(&status, &RowFact::Parked), "parked shows: {context}");
    }
    if row.lands_with != LandsWith::None {
      assert!(
        says(&status, &lands_with_oauth(row.lands_with == LandsWith::Failing)),
        "the Safe Push that lands it shows: {context}"
      );
    }
    if row.robot == Robot::Failed && !row.conflict() {
      assert!(says(&status, &RowFact::Robot { running: false, failed: true }), "the failed robot shows: {context}");
    }
    let regenerates = says(&status, &regenerate_fact());
    if row.regenerate && row.landed == Landing::None && row.robot != Robot::Merged && !row.parked {
      assert!(regenerates, "a copy to regenerate shows, beside a running robot too: {context}");
    }
    if !row.regenerate || row.landed != Landing::None || row.parked {
      assert!(!regenerates, "a branch in master or parked lands nothing to regenerate: {context}");
    }
    assert_eq!(node.ring, row.runs(), "the ring is its own robot running: {context}");
    assert_eq!(node.ring, status.main == Some(RUNNING), "a running robot is the first of the cell: {context}");
    if matches!(node.label, NodeLabel::SyncFailed { .. }) {
      assert!(row.conflict() && says(&status, &RowFact::SyncFailed { status: row.status }), "{context}");
    }
    if matches!(node.label, NodeLabel::Blocked { .. }) {
      assert!(!row.landing(), "a Safe Push that lands it is the move, not the block: {context}");
    }
    let in_master = row.landed != Landing::None || row.robot == Robot::Merged;
    if node.kind == LandingNodeKind::InMaster && !row.runs() {
      assert!(
        matches!(status.main, Some(RowFact::Landed | RowFact::Robot { running: false, failed: false })),
        "a branch in master says so first: {context}"
      );
    }
    if row.conflict() && !in_master && !row.parked {
      assert_eq!(node.kind, LandingNodeKind::NeedsFix, "a conflict is the user's fix even while a robot lands it: {context}");
    }
    if step == StepKind::Settled {
      assert!(status.main.is_some(), "a settled row says why: {context}");
    }
  }
}

/// The rows the fix started from: a Safe Push runs on a leaf whose parent conflicts. The leaf is landing, its robot
/// first in its cell with the block beside it; the parent needs its fix, its cell the conflict; a blocked branch a Safe
/// Push of a branch built on it lands is landing with it
#[test]
fn a_safe_push_of_a_blocked_branch_is_landing_and_its_block_stays_beside_the_robot() {
  let leaf = Row {
    status: BranchStatus::Blocked,
    robot: Robot::Running,
    ..Row::plain()
  };
  let (node, status, _) = leaf.decide();
  assert_eq!(
    (node.kind, node.label, node.ring),
    (LandingNodeKind::Landing, NodeLabel::RobotRunning { dry_run: false, failing: false }, true)
  );
  assert_eq!(
    status,
    RowStatus {
      main: Some(RUNNING),
      also: vec![RowFact::Blocked { by: Some("core".to_string()) }],
    }
  );
  let parent = Row {
    status: BranchStatus::MergeConflict,
    lands_with: LandsWith::Running,
    ..Row::plain()
  };
  let (node, status, _) = parent.decide();
  assert_eq!((node.kind, node.ring), (LandingNodeKind::NeedsFix, false));
  assert_eq!(
    status,
    RowStatus {
      main: Some(RowFact::SyncFailed {
        status: BranchStatus::MergeConflict
      }),
      also: vec![lands_with_oauth(false)],
    }
  );
  let member = Row {
    status: BranchStatus::Blocked,
    lands_with: LandsWith::Running,
    ..Row::plain()
  };
  assert_eq!(member.decide().0.label, NodeLabel::LandsWith { by: robot_of("oauth", "r9") });
}

/// A conflict under its own running robot is the user's fix with the ring; a Dry Run, a robot that will fail and one
/// that cancels land nothing, so a block stays the node; all of it in master is in master, a conflict of it moot
#[test]
fn only_a_safe_push_that_lands_it_outranks_a_block_and_nothing_outranks_a_fix_but_master() {
  let conflict = Row {
    status: BranchStatus::MergeConflict,
    robot: Robot::Running,
    ..Row::plain()
  };
  let (node, status, _) = conflict.decide();
  assert_eq!((node.kind, node.ring), (LandingNodeKind::NeedsFix, true));
  assert_eq!(
    status.also,
    vec![RowFact::SyncFailed {
      status: BranchStatus::MergeConflict
    }]
  );
  for robot in [Robot::DryRun, Robot::Failing, Robot::Canceling] {
    let blocked = Row {
      status: BranchStatus::Blocked,
      robot,
      ..Row::plain()
    };
    let (node, status, _) = blocked.decide();
    assert_eq!((node.kind, node.ring), (LandingNodeKind::Waiting, true), "{robot:?}");
    assert_eq!(status.main, Some(RUNNING), "{robot:?}");
  }
  let failing_with = Row {
    status: BranchStatus::Blocked,
    lands_with: LandsWith::Failing,
    ..Row::plain()
  };
  assert!(matches!(failing_with.decide().0.label, NodeLabel::Blocked { .. }));
  let landed = Row {
    status: BranchStatus::MergeConflict,
    landed: Landing::Baseline,
    ..Row::plain()
  };
  let (node, status, _) = landed.decide();
  assert_eq!(node.kind, LandingNodeKind::InMaster);
  assert_eq!(
    status,
    RowStatus {
      main: Some(RowFact::Landed),
      also: vec![RowFact::SyncFailed {
        status: BranchStatus::MergeConflict
      }],
    }
  );
}

/// The cell without an exceptional fact is the page's (the sync or the push state); a finished robot of the branch as
/// it is shows unless another fact does, and stays beside it only when it failed
#[test]
fn a_finished_robot_shows_alone_and_beside_another_fact_only_when_it_failed() {
  assert_eq!(Row::plain().decide().1, RowStatus::default());
  let merged = Row {
    robot: Robot::Merged,
    ..Row::plain()
  };
  assert_eq!(merged.decide().1.main, Some(RowFact::Robot { running: false, failed: false }));
  let parked = |robot| Row {
    robot,
    parked: true,
    ..Row::plain()
  };
  assert_eq!(parked(Robot::Canceled).decide().1.also, Vec::new());
  assert_eq!(parked(Robot::Failed).decide().1.also, vec![RowFact::Robot { running: false, failed: true }]);
}

/// A robot of an earlier state of the branch (fixed since, the remote lacking the fix) gives way to the push state of
/// the branch as it is, a merged one too (the same name, new work); a running one stays, as it still runs
#[test]
fn a_robot_of_an_earlier_state_of_the_branch_gives_way_to_its_push_state_unless_it_runs() {
  for robot in [Robot::Failed, Robot::Merged, Robot::Running] {
    let fixture = Row { robot, ..Row::plain() }.fixture().with(|it| {
      it.tip = Some("t2".to_string());
      it.remote = Some((Some("t1".to_string()), false));
    });
    let standing = fixture.standing();
    let status = row_status(&NodeFacts {
      step: fixture.facts(&standing),
      status: BranchStatus::Unchanged,
      blocked_by: None,
      lands_with: None,
      lands_failing: false,
      lands_after: None,
      push_pending: true,
      regenerate: &[],
      regenerate_fix: None,
      shown: None,
    });
    let expected = if robot == Robot::Running {
      RowStatus {
        main: Some(RUNNING),
        also: Vec::new(),
      }
    } else {
      RowStatus::default()
    };
    assert_eq!(status, expected, "{robot:?}");
  }
  // a merged robot landed only what it took: at another tip it is of an earlier state before any remote status (brd
  // status), unless the view says by content that it landed the branch as it is; its node is no landing either
  for (own_robot_landed, merged) in [(false, false), (true, true)] {
    let fixture = Row {
      robot: Robot::Merged,
      ..Row::plain()
    }
    .fixture()
    .with(|it| {
      it.tip = Some("t2".to_string());
      it.remote = None;
      it.own_robot_landed = own_robot_landed;
    });
    let (status, kind) = with_cell_facts(&fixture, |node| (row_status(node), landing_node(node).kind));
    let expected = if merged {
      RowStatus {
        main: Some(RowFact::Robot { running: false, failed: false }),
        also: Vec::new(),
      }
    } else {
      RowStatus::default()
    };
    assert_eq!(status, expected, "landed by content: {own_robot_landed}");
    assert_eq!(kind == LandingNodeKind::InMaster, merged, "landed by content: {own_robot_landed}");
  }
}

/// A failed or canceled robot of an earlier state of the branch (its remote moved past the robot's commit) gives way
/// also where no start is offered: after a failed sync the Status cell names the failure alone, never the robot beside
/// it; while Patronus is pending and of a branch without commits it names no robot either
#[test]
fn a_finished_robot_of_an_earlier_state_gives_way_where_no_start_is_offered() {
  let decide = |row: Row, change: &dyn Fn(&mut Fixture)| {
    let fixture = row.fixture().with(|it| {
      it.tip = Some("t2".to_string());
      it.remote = Some((Some("t2".to_string()), true));
      change(it);
    });
    let standing = fixture.standing();
    row_status(&NodeFacts {
      step: fixture.facts(&standing),
      status: row.status,
      blocked_by: None,
      lands_with: None,
      lands_failing: false,
      lands_after: None,
      push_pending: false,
      regenerate: &[],
      regenerate_fix: None,
      shown: None,
    })
  };
  for robot in [Robot::Failed, Robot::Canceled] {
    let conflict = Row {
      status: BranchStatus::MergeConflict,
      robot,
      ..Row::plain()
    };
    let failure = RowStatus {
      main: Some(RowFact::SyncFailed {
        status: BranchStatus::MergeConflict,
      }),
      also: Vec::new(),
    };
    assert_eq!(decide(conflict, &|_| {}), failure, "{robot:?}: sync failed");
    let plain = Row { robot, ..Row::plain() };
    assert_eq!(decide(plain, &|it| it.view = FactState::Loading), RowStatus::default(), "{robot:?}: pending");
    assert_eq!(decide(plain, &|it| it.commit_count = 0), RowStatus::default(), "{robot:?}: no commits");
  }
}

/// The Status cell and the next step of the branch of `fixture`, nothing else of the row
fn cell_of(fixture: &Fixture) -> (RowStatus, NextStep) {
  with_cell_facts(fixture, |facts| (row_status(facts), next_step(&facts.step)))
}

/// `read` of the facts of the node of the branch of `fixture`, nothing else of the row
fn with_cell_facts<T>(fixture: &Fixture, read: impl FnOnce(&NodeFacts<'_>) -> T) -> T {
  let standing = fixture.standing();
  read(&NodeFacts {
    step: fixture.facts(&standing),
    status: BranchStatus::Unchanged,
    blocked_by: None,
    lands_with: None,
    lands_failing: false,
    lands_after: None,
    push_pending: false,
    regenerate: &[],
    regenerate_fix: None,
    shown: None,
  })
}

/// A wait is a state: the cell says it where nothing of the branch's own says more (a finished robot that covers nothing
/// gives way to it), the step is no action of the slot; a failed robot, parked or a block keep the cell, and the wait is
/// never a fact beside another
#[test]
fn a_wait_is_the_state_of_the_cell_where_nothing_of_its_own_says_more() {
  let wait = RowStatus {
    main: Some(RowFact::Wait),
    also: Vec::new(),
  };
  let awaiting = || {
    Fixture::branch().with(open(PullRequestBase::Target, |_| {})).with(readiness(missing(
      vec![group("Code Insight", &["pshah"], &[], &[])],
      MissingApprovalsReason::ApprovalsMissing,
    )))
  };
  let (status, step) = cell_of(&awaiting());
  assert!(matches!(step.kind, StepKind::Awaiting { .. }) && step.wait);
  assert_eq!(status, wait);
  let draft = Fixture::branch().with(open(PullRequestBase::Target, |it| it.is_draft = true));
  let (status, step) = cell_of(&draft);
  assert!(matches!(step.kind, StepKind::Draft { .. }) && step.wait);
  assert_eq!(status, wait);
  // a Dry Run passed on the branch as it is: it covers nothing, the wait says more
  let dry_run = awaiting().with(|it| {
    let mut robot = robot_on_tip(PatronusRobotStatus::Success);
    robot.push_mode = PatronusPushMode::DryRun;
    it.robot = Some((robot, Some(false), None, false));
  });
  assert_eq!(cell_of(&dry_run).0, wait);
  // parked: the cell says it, the wait is no fact beside it
  let parked = awaiting().with(|it| {
    it.parked = Some(Parked {
      note: "after the release".to_string(),
      with: None,
    });
  });
  assert_eq!(cell_of(&parked).0.main, Some(RowFact::Parked));
  assert!(!cell_of(&parked).0.also.contains(&RowFact::Wait));
  // a robot failed and nobody can tell whether the approvals count: the robot is the state, its pull request no action
  let unjudged = Fixture::branch()
    .with(failed(Some(true), true))
    .with(open(PullRequestBase::Target, |_| {}))
    .with(readiness(ReviewReadiness::Unknown {
      reason: UnknownReadinessReason::ApprovalsNotEvaluated,
    }));
  let (status, step) = cell_of(&unjudged);
  assert!(step.wait, "{:?}", step.kind);
  assert_eq!(status.main, Some(RowFact::Robot { running: false, failed: true }));
  assert!(!status.also.contains(&RowFact::Wait));
  // a step of an action is no wait: the cell says the push state
  let (status, step) = cell_of(&Fixture::branch());
  assert!(!step.wait);
  assert_eq!(status, RowStatus::default());
}

/// The row of the root of a stack that forks hosts its whole stack: its cell says the state of the step its slot shows,
/// the whole stack's, never a state of its own step, which its slot doesn't show; its own facts stay
#[test]
fn the_cell_of_the_root_that_hosts_its_whole_stack_says_the_wait_of_the_whole_stack() {
  let wait = RowStatus {
    main: Some(RowFact::Wait),
    also: Vec::new(),
  };
  let hosting = |fixture: &Fixture, whole_stack: &Fixture| {
    let stack_standing = whole_stack.standing();
    let stack_step = next_step(&whole_stack.facts(&stack_standing));
    with_cell_facts(fixture, |facts| hosting_row_status(facts, &stack_step))
  };
  let draft = Fixture::branch().with(open(PullRequestBase::Target, |it| it.is_draft = true));
  assert_eq!(cell_of(&draft).0, wait, "a branch says the draft its step waits in");
  assert_eq!(
    hosting(&draft, &Fixture::branch()),
    RowStatus::default(),
    "the slot of the root shows the start of the whole stack"
  );
  assert_eq!(hosting(&Fixture::branch(), &draft), wait, "the whole stack waits in its draft");
  let parked = draft.clone().with(|it| {
    it.parked = Some(Parked {
      note: "after the release".to_string(),
      with: None,
    });
  });
  assert_eq!(hosting(&parked, &draft).main, Some(RowFact::Parked), "its own facts say more");
}

/// The start lands after the running Safe Push of what it needs (`StepKind::AfterLanding`): the cell says the wait, also
/// before its own failed robot, whose restart waits for that landing too, the robot beside it; the node waits, nothing is
/// the user's move
#[test]
fn a_start_that_lands_after_what_it_needs_waits_in_the_cell_and_the_node_before_its_failed_robot() {
  let mut refusal = missing_declaration();
  if let domain_types::landing::LandingRefusal::MissingDeclaration { landing_in, .. } = &mut refusal {
    *landing_in = Some(RobotOf {
      branch: "codec".to_string(),
      robot_id: "robot-codec".to_string(),
      whole_stack: false,
    });
  }
  let waits = Fixture::branch().with(|it| it.needs = Some(LandingNeeds::Known { refusals: vec![refusal] }));
  let (status, step) = cell_of(&waits);
  assert!(matches!(step.kind, StepKind::AfterLanding { restart: None, .. }) && step.wait);
  assert_eq!(
    status,
    RowStatus {
      main: Some(RowFact::Wait),
      also: Vec::new()
    }
  );
  assert_eq!(node_of(&waits).kind, LandingNodeKind::Waiting);
  let failed_robot = waits.with(failed(Some(false), true));
  let (status, step) = cell_of(&failed_robot);
  assert!(matches!(step.kind, StepKind::AfterLanding { restart: Some(_), .. }));
  assert_eq!(
    status,
    RowStatus {
      main: Some(RowFact::Wait),
      also: vec![RowFact::Robot { running: false, failed: true }],
    }
  );
  assert_eq!(node_of(&failed_robot).kind, LandingNodeKind::Waiting);
}

fn node_of(fixture: &Fixture) -> LandingNode {
  let standing = fixture.standing();
  let step = fixture.facts(&standing);
  landing_node(&NodeFacts {
    step,
    status: BranchStatus::Unchanged,
    blocked_by: None,
    lands_with: None,
    lands_failing: false,
    lands_after: None,
    push_pending: false,
    regenerate: &[],
    regenerate_fix: None,
    shown: None,
  })
}

fn regenerate_file() -> RegenerateFile {
  RegenerateFile {
    commit: StackCommit {
      id: "b1".to_string(),
      subject: "Add a dependency".to_string(),
      branch: "feature".to_string(),
    },
    path: "Cargo.lock".to_string(),
    generated_by: GeneratedBy::Name { name: GeneratedName::LockFile },
    lacks: Some(StackCommit {
      id: "a1".to_string(),
      subject: "Add another dependency".to_string(),
      branch: "core".to_string(),
    }),
  }
}

fn restack() -> LandingFix {
  LandingFix::Restack {
    branch: "feature".to_string(),
    onto: "core".to_string(),
  }
}

fn regenerate_fact() -> RowFact {
  RowFact::Regenerate {
    files: vec![regenerate_file()],
    fix: Some(restack()),
  }
}

/// A copy that holds a generated file the words merged says Regenerate in the cell with the file and the fix, after the
/// block and before a finished robot; nothing for a branch in master
#[test]
fn a_copy_to_regenerate_is_said_in_the_cell_unless_it_landed() {
  let row = Row { regenerate: true, ..Row::plain() };
  assert_eq!(
    row.decide().1,
    RowStatus {
      main: Some(regenerate_fact()),
      also: Vec::new(),
    }
  );
  let blocked = Row {
    status: BranchStatus::Blocked,
    robot: Robot::Failed,
    ..row
  };
  assert_eq!(
    blocked.decide().1,
    RowStatus {
      main: Some(RowFact::Blocked { by: Some("core".to_string()) }),
      also: vec![regenerate_fact(), RowFact::Robot { running: false, failed: true }],
    }
  );
  let landed = Row { landed: Landing::Baseline, ..row };
  assert_eq!(landed.decide().1.main, Some(RowFact::Landed));
  assert!(!says(&landed.decide().1, &regenerate_fact()));
}

/// openspec/specs/branch/shown-reviews/spec.md, "Row": the review after landing of a branch is the last mark of its cell:
/// beside the facts of its landing, the main one of a row with nothing else to say
#[test]
fn a_shown_review_is_marked_beside_the_landing_never_in_its_place() {
  let review = domain_policy_shown_review();
  let fixture = Row::plain().fixture();
  let standing = fixture.standing();
  let landed = row_status(&NodeFacts {
    step: fixture.facts(&standing),
    status: BranchStatus::Blocked,
    blocked_by: Some("core"),
    lands_with: None,
    lands_failing: false,
    lands_after: None,
    push_pending: false,
    regenerate: &[],
    regenerate_fix: None,
    shown: Some(&review),
  });
  let shown = RowFact::Shown {
    number: 12,
    state: review.state,
    reviewers: vec!["alice".to_owned()],
  };
  assert_eq!(landed.main, Some(RowFact::Blocked { by: Some("core".to_owned()) }));
  assert_eq!(landed.also.last(), Some(&shown));
}

/// The shown review #12 of the branch, waiting for alice
fn domain_policy_shown_review() -> domain_types::pull_request::ShownReview {
  let pull_request = domain_types::pull_request::PullRequest {
    head_ref_name: "user/review/auth/head".to_owned(),
    base_ref_name: "user/review/auth/base".to_owned(),
    ..domain_types::fixtures::pull_request("auth", 12)
  };
  crate::shown::shown_review(pull_request, &crate::shown::reviewers_record(&["alice".to_owned()]))
}
