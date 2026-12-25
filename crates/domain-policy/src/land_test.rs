use crate::facts::{RemoteBranch, Robots};
use crate::land::{
  BranchStart, BranchSubject, LandFacts, LandsBranch, StackStart, StackSubject, Start, SubjectFacts, TargetConflictFact, allows_mode, decide, default_profile, offered_profiles,
  on_last_commit, restart_refusal, start_beside, start_or_beside, start_refusal, took_as_is, unaccepted,
};
use domain_types::conflict::RegenerateFile;
use domain_types::error::{ApiError, ErrorCode};
use domain_types::fixtures::{missing_approvals, pull_request, robot, robot_of, stack_commit, stack_robot};
use domain_types::landing::{
  AlwaysFor, ApprovalsSkip, Confirmation, FactWait, Land, LandDecision, LandFact, LandingFix, LandingRefusal, NeedState, PlannedEffect, ProfileChoice, StartRoute, Subject,
};
use domain_types::landing_route::{LandingRoute, RouteGate};
use domain_types::patronus::{
  LandingAllowances, PatronusProfile, PatronusPushMode, PatronusRobot, PatronusRobotProfile, PatronusRobotStatus, PatronusStartOptions, ReviewReadiness, ReviewReadinessBranch,
  UnavailableReadinessReason, UnknownReadinessReason,
};
use domain_types::pull_request::{ArmScope, BranchRules, PullRequest, PullRequestAvailability, Reviewer, ReviewerState};
use domain_types::reason::Reason;
use domain_types::repository_view::{HoldKind, HoldView, RobotOf, SpanView};
use domain_types::session::{Fact, FactState, Parked, PullRequestsView, SubjectReadiness};
use domain_types::stack::{BlockReason, BranchStack, StackBlock, StackBranchState, StackBranchUpdate};
use pretty_assertions::assert_eq;

/// The route of the starts of these tables: the robot of Patronus
const PATRONUS: LandingRoute = LandingRoute::Patronus { gate: RouteGate::Open };

const SAFE_PUSH: PatronusPushMode = PatronusPushMode::RebaseAutosquash;
const DRY_RUN: PatronusPushMode = PatronusPushMode::DryRun;

fn running(id: &str, branch: &str) -> PatronusRobot {
  robot(id, Some(branch), PatronusRobotStatus::Running, 1)
}

/// login, with nothing in its way
fn start<'a>() -> BranchStart<'a> {
  BranchStart {
    name: "login",
    not_built: None,
    stack: None,
    last_commit: None,
    span: None,
    landing_ancestor: None,
    hold: None,
    pushes: true,
  }
}

/// The robot of the commit a branch is at, by its hashes or by its up-to-date remote branch: a running or canceling one
/// refuses a start of the same commits; a finished one, or one on a commit the branch moved past, does not
#[test]
fn a_robot_on_the_last_commit_is_one_that_runs_on_the_branch_as_it_is() {
  let remote = RemoteBranch {
    tip: Some("tip"),
    up_to_date: true,
    older_base: false,
    drops: 0,
    others: 0,
  };
  let up_to_date = Some(remote);
  assert!(took_as_is("tip", Some("tip"), None));
  assert!(took_as_is("tip", Some("rebuilt"), up_to_date));
  assert!(!took_as_is("tip", None, up_to_date));
  assert!(!took_as_is("tip", Some("new"), Some(RemoteBranch { up_to_date: false, ..remote })));

  let at = |status: PatronusRobotStatus| on_last_commit(&robot("r", Some("login"), status, 1), Some("tip"), None);
  assert!(at(PatronusRobotStatus::Running));
  assert!(at(PatronusRobotStatus::Canceling));
  assert!(!at(PatronusRobotStatus::Failure));
  assert!(!at(PatronusRobotStatus::Canceled));
  assert!(!on_last_commit(&running("r", "login"), Some("new"), None));
}

/// A start of a branch, in the order of the refusals: blocked, a robot on the last commit, then for a Safe Push the
/// robot of a branch built on it that lands it, then one that lands an ancestor. The last two refuse no Safe Push: it
/// starts beside them, each once (`start_beside`); a restart, a push into the target and a merge on GitHub wait for
/// them (`start_or_beside`)
#[test]
fn a_safe_push_waits_for_a_block_the_last_commit_a_robot_that_lands_it_then_one_that_lands_an_ancestor() {
  let last = running("last", "login");
  let lands_it = running("s", "session");
  let lands_ancestor = running("a", "auth");
  let robots = Robots::new([&last, &lands_it, &lands_ancestor]);
  let span = SpanView {
    by: robot_of("session", "s"),
    carried: None,
    started_by: None,
  };
  let ancestor = robot_of("auth", "a");
  let stack = BranchStack {
    blocked_by: Some(StackBlock {
      parent: "auth".to_string(),
      reason: BlockReason::Conflict,
    }),
    ..BranchStack::default()
  };
  let all = BranchStart {
    not_built: Some(BlockReason::Blocked),
    stack: Some(&stack),
    last_commit: Some(&last),
    span: Some(&span),
    landing_ancestor: Some(&ancestor),
    ..start()
  };
  let refusal = |start: BranchStart<'_>| start_or_beside(&Start::Branch(start), SAFE_PUSH, &robots);
  let beside = |start: BranchStart<'_>| start_beside(&Start::Branch(start), SAFE_PUSH, &robots);
  assert_eq!(beside(all), Vec::new());
  assert_eq!(
    refusal(all),
    Some(Reason::Blocked {
      branch: "login".to_string(),
      by: Some("auth".to_string())
    })
  );
  let all = BranchStart { not_built: None, ..all };
  assert_eq!(
    refusal(all),
    Some(Reason::LastCommit {
      robot_id: "last".to_string(),
      mode: SAFE_PUSH,
      canceling: false,
    })
  );
  let all = BranchStart { last_commit: None, ..all };
  let lands_it_reason = Reason::Descendant {
    branch: "login".to_string(),
    by: robot_of("session", "s"),
    mode: SAFE_PUSH,
    carried: None,
  };
  assert_eq!(refusal(all), Some(lands_it_reason.clone()));
  assert_eq!(start_refusal(&Start::Branch(all), SAFE_PUSH, &robots), None);
  assert_eq!(
    beside(all),
    vec![
      lands_it_reason,
      Reason::Ancestor {
        landing: ancestor.clone(),
        mode: SAFE_PUSH
      }
    ]
  );
  // the robot of the whole stack lands it and its ancestor: one robot, said once
  let same = robot_of("session", "s");
  assert_eq!(
    beside(BranchStart {
      landing_ancestor: Some(&same),
      ..all
    })
    .len(),
    1
  );
  // a Dry Run lands nothing beside them
  assert_eq!(start_beside(&Start::Branch(all), DRY_RUN, &robots), Vec::new());
  let all = BranchStart { span: None, ..all };
  assert_eq!(
    refusal(all),
    Some(Reason::Ancestor {
      landing: ancestor.clone(),
      mode: SAFE_PUSH
    })
  );
  assert_eq!(refusal(start()), None);
  // an error of the branch is its own step, not a refusal of the start
  assert_eq!(
    refusal(BranchStart {
      not_built: Some(BlockReason::Error),
      ..start()
    }),
    None
  );
  // a fact whose robot the user's robots lack refuses nothing
  assert_eq!(
    start_or_beside(&Start::Branch(BranchStart { span: Some(&span), ..start() }), SAFE_PUSH, &Robots::default()),
    None
  );
}

/// A Dry Run lands nothing: it waits only for a block and the robot on its last commit, and for a Safe Push of a branch
/// built on it while its own push would go into what that Safe Push lands (D15); its own Safe Push on an older commit
/// is the hold of another rule
#[test]
fn a_dry_run_waits_for_the_last_commit_and_for_the_span_hold_of_the_push_it_makes() {
  let lands_it = running("s", "session");
  let robots = Robots::new([&lands_it]);
  let span = SpanView {
    by: robot_of("session", "s"),
    carried: None,
    started_by: None,
  };
  let hold = HoldView {
    kind: HoldKind::Span,
    by: robot_of("session", "s"),
    carried: None,
    started_by: None,
  };
  let held = BranchStart {
    span: Some(&span),
    landing_ancestor: Some(&span.by),
    hold: Some(&hold),
    ..start()
  };
  assert_eq!(
    start_refusal(&Start::Branch(held), DRY_RUN, &robots),
    Some(Reason::Held {
      branch: "login".to_string(),
      hold: hold.clone(),
      mode: SAFE_PUSH,
      target: "master".to_string()
    })
  );
  // nothing to push: the dry run starts from the remote, which the Safe Push doesn't need
  assert_eq!(start_refusal(&Start::Branch(BranchStart { pushes: false, ..held }), DRY_RUN, &robots), None);
  let own = HoldView {
    kind: HoldKind::Own,
    ..hold.clone()
  };
  assert_eq!(start_refusal(&Start::Branch(BranchStart { hold: Some(&own), ..held }), DRY_RUN, &robots), None);
}

/// The stack branch of auth and login in `state`, built at `stack-tip`
fn stack(state: StackBranchState) -> StackBranchUpdate {
  crate::holds_test::stack(state, Some("stack-tip"))
}

/// A start of the whole stack: a stack branch the sync did not build, the robot on its commit, then for a Safe Push the
/// robot of a member that lands a part of it, which it starts beside (`start_beside`); a Dry Run waits for no member
#[test]
fn a_whole_stack_waits_for_its_build_its_last_commit_then_a_member_that_lands_a_part() {
  let whole = stack_robot("w", "auth", PatronusRobotStatus::Running, "stack-tip");
  let member = running("l", "login");
  let robots = Robots::new([&whole, &member]);
  let built = stack(StackBranchState::Built);
  let landing = robot_of("login", "l");
  let start = StackStart {
    stack: &built,
    last_commit: Some(&whole),
    landing_member: Some(&landing),
  };
  let refusal = |start: StackStart<'_>, mode| start_or_beside(&Start::WholeStack(start), mode, &robots);
  let conflict = stack(StackBranchState::Conflict);
  assert!(matches!(
    refusal(StackStart { stack: &conflict, ..start }, SAFE_PUSH),
    Some(Reason::StackNotBuilt {
      state: StackBranchState::Conflict,
      ..
    })
  ));
  assert!(matches!(refusal(start, DRY_RUN), Some(Reason::LastCommit { .. })));
  let start = StackStart { last_commit: None, ..start };
  let member_reason = Reason::Ancestor {
    landing: landing.clone(),
    mode: SAFE_PUSH,
  };
  assert_eq!(refusal(start, SAFE_PUSH), Some(member_reason.clone()));
  assert_eq!(start_refusal(&Start::WholeStack(start), SAFE_PUSH, &robots), None);
  assert_eq!(start_beside(&Start::WholeStack(start), SAFE_PUSH, &robots), vec![member_reason]);
  assert_eq!(refusal(start, DRY_RUN), None);
}

/// A restart is the start of its robot's subject that the robot itself does not refuse and that pushes nothing; a
/// subject landed whole refuses it last
#[test]
fn a_restart_is_refused_by_the_table_first_then_as_a_start_without_its_own_robot_then_by_a_landing() {
  let own = running("own", "login");
  let lands_it = running("s", "session");
  let robots = Robots::new([&own, &lands_it]);
  let hold = HoldView {
    kind: HoldKind::Span,
    by: robot_of("session", "s"),
    carried: None,
    started_by: None,
  };
  let restart = BranchStart {
    last_commit: Some(&own),
    hold: Some(&hold),
    ..start()
  };
  assert_eq!(restart_refusal(&Start::Branch(restart), DRY_RUN, &robots, None, None), None);
  let landed = Reason::Landed {
    branch: "login".to_string(),
    by: robot_of("session", "m"),
    own: false,
    target: "master".to_string(),
  };
  assert_eq!(restart_refusal(&Start::Branch(restart), DRY_RUN, &robots, None, Some(landed.clone())), Some(landed.clone()));
  // a parked subject stays local: a restart would land it
  let parked = Reason::Parked {
    branch: "login".to_string(),
    with: None,
    note: String::new(),
  };
  assert_eq!(restart_refusal(&Start::Branch(restart), DRY_RUN, &robots, Some(parked.clone()), Some(landed)), Some(parked));
  let span = SpanView {
    by: robot_of("session", "s"),
    carried: None,
    started_by: None,
  };
  assert!(matches!(
    restart_refusal(&Start::Branch(BranchStart { span: Some(&span), ..restart }), SAFE_PUSH, &robots, None, None),
    Some(Reason::Descendant { .. })
  ));
}

// ---- part 2: `decide` over the facts of a start, every fact also without an answer ----

/// The facts of one start, owned: `decide` borrows them
#[derive(Clone)]
struct World {
  robots: Vec<PatronusRobot>,
  profiles: Fact<PatronusStartOptions>,
  last_profile: Option<PatronusRobotProfile>,
  pull_requests: PullRequestsView,
  readiness: Option<Fact<SubjectReadiness>>,
  rules: Option<Fact<BranchRules>>,
  landing: Option<Vec<LandingRefusal>>,
  /// The gate has no fresh answer beside the declared needs `landing` holds
  landing_pending: bool,
  /// login on auth: the chain root first, each `(remote, landed whole, held)`: held by a running Safe Push of a branch
  /// built on it, other than the one a start replaces
  chain: Vec<(&'static str, Option<RemoteBranch<'static>>, bool, bool)>,
  hold: Option<HoldView>,
  /// The first running robot that lands login with more
  span: Option<SpanView>,
  replaces: Option<&'static str>,
  /// The robot on the commit login is at (`on_last_commit`)
  on_commit: Option<PatronusRobot>,
  parked: Option<Parked>,
  not_built: Option<BlockReason>,
  conflict: Option<Vec<String>>,
  /// The generated files the words merged that the copy of login holds
  regenerate: Vec<RegenerateFile>,
  /// `branchdeck.autoSafePushGroups`
  auto_groups: Vec<String>,
}

pub(crate) const UNPUSHED: RemoteBranch<'static> = RemoteBranch {
  tip: None,
  up_to_date: false,
  older_base: false,
  drops: 0,
  others: 0,
};
pub(crate) const ON_REMOTE: RemoteBranch<'static> = RemoteBranch {
  tip: Some("tip"),
  up_to_date: true,
  ..UNPUSHED
};

fn fresh<T>(value: T) -> Fact<T> {
  Fact {
    value: Some(value),
    state: FactState::Fresh,
    ..Fact::default()
  }
}

fn failed<T>(message: &str) -> Fact<T> {
  Fact {
    value: None,
    state: FactState::Unavailable {
      reason: ApiError::new(ErrorCode::NetworkError, message),
    },
    ..Fact::default()
  }
}

fn profile(id: &str, skips_review: Option<bool>) -> PatronusProfile {
  PatronusProfile {
    id: id.to_string(),
    name: id.to_uppercase(),
    description: None,
    allowed_push_modes: Vec::new(),
    skips_review,
  }
}

fn options(supported: bool) -> PatronusStartOptions {
  PatronusStartOptions {
    target_branch: "master".to_string(),
    supported,
    profiles: vec![profile("broad", None), profile("fast", Some(false))],
    emergency_profiles: Vec::new(),
  }
}

pub(crate) fn listed(pull_requests: &[(&str, PullRequest)]) -> PullRequestsView {
  PullRequestsView {
    head: fresh(PullRequestAvailability::Available {
      owner: "acme".to_string(),
      name: "monorepo".to_string(),
    }),
    pull_requests: pull_requests.iter().map(|(name, pull_request)| ((*name).to_string(), pull_request.clone())).collect(),
    ..PullRequestsView::default()
  }
}

fn readiness(answer: ReviewReadiness) -> Fact<SubjectReadiness> {
  fresh(SubjectReadiness {
    ask: ReviewReadinessBranch::starting_from("login".to_string(), None, "login-tip".to_string(), None),
    requirement: None,
    readiness: answer,
  })
}

fn approved(mut pull_request: PullRequest) -> PullRequest {
  pull_request.reviewers = vec![Reviewer {
    login: "pshah".to_string(),
    state: ReviewerState::Approved,
    requested: false,
  }];
  pull_request
}

/// login on auth, both unpushed, every fact answered: nothing refuses it, it waits for nothing
fn world() -> World {
  World {
    robots: Vec::new(),
    profiles: fresh(options(true)),
    last_profile: None,
    pull_requests: listed(&[]),
    readiness: Some(readiness(ReviewReadiness::NotRequired)),
    rules: None,
    landing: Some(Vec::new()),
    landing_pending: false,
    chain: vec![("auth", Some(UNPUSHED), false, false), ("login", Some(UNPUSHED), false, false)],
    hold: None,
    span: None,
    replaces: None,
    on_commit: None,
    parked: None,
    not_built: None,
    conflict: None,
    regenerate: Vec::new(),
    auto_groups: Vec::new(),
  }
}

pub(crate) fn land(mode: PatronusPushMode) -> Land {
  Land {
    over_remotes: None,
    subject: Subject::branch("login"),
    mode,
    profile: ProfileChoice::Default,
    without_approvals: false,
    create_pull_request: false,
    allow: LandingAllowances::default(),
    anyway: None,
    request_review: None,
    when_approved: None,
    by_approval: false,
  }
}

impl World {
  fn decide(&self, land: &Land) -> LandDecision {
    let robots = Robots::new(&self.robots);
    let conflict = self.conflict.as_deref();
    let span = HoldView {
      kind: HoldKind::Span,
      by: robot_of("oauth", "oauth-run"),
      carried: None,
      started_by: None,
    };
    let facts = LandFacts {
      route: &PATRONUS,
      patronus: true,
      target: "master",
      prefix: "user",
      github: true,
      robots: &robots,
      subject: SubjectFacts::Branch(BranchSubject {
        start: BranchStart {
          not_built: self.not_built,
          hold: self.hold.as_ref(),
          span: self.span.as_ref(),
          last_commit: self.on_commit.as_ref(),
          ..start()
        },
        parked: self.parked.clone(),
        landed: None,
        chain: self
          .chain
          .iter()
          .map(|(name, remote, landed_whole, held)| LandsBranch {
            tip: Some(match *name {
              "auth" => "auth-tip",
              "login" => "login-tip",
              _ => "tip",
            }),
            name,
            landed_whole: *landed_whole,
            in_baseline: false,
            remote: *remote,
            hold: held.then_some(&span),
            not_built: false,
          })
          .collect(),
        tip: Some("login-tip"),
        replaces: self.replaces,
        whole_stack_pull_request: None,
        regenerate: &self.regenerate,
      }),
      profiles: &self.profiles,
      last_profile: self.last_profile.as_ref(),
      pull_requests: &self.pull_requests,
      readiness: self.readiness.as_ref(),
      rules: self.rules.as_ref(),
      landing: self.landing.as_deref(),
      landing_pending: self.landing_pending,
      target_conflict: conflict.map(|files| TargetConflictFact { commit: "c1", files }),
      auto_groups: &self.auto_groups,
    };
    decide(&facts, land)
  }
}

pub(crate) fn codes(decision: &LandDecision) -> Vec<String> {
  decision
    .blockers
    .iter()
    .map(|reason| serde_json::to_value(reason).unwrap()["code"].as_str().unwrap().to_string())
    .collect()
}

fn start_route(decision: &LandDecision) -> Option<&StartRoute> {
  decision.start_route()
}

/// With every fact answered and nothing in its way, a Safe Push of a stacked branch lands its parent with it, pushes
/// both, root first, and starts through the API with the default checks; it confirms only that it lands more than its
/// row. A Dry Run checks no review
#[test]
fn a_start_with_nothing_in_its_way_pushes_what_it_lands_root_first_then_starts() {
  let decision = world().decide(&land(SAFE_PUSH));
  assert_eq!(
    decision,
    LandDecision {
      blockers: Vec::new(),
      confirmations: vec![Confirmation::LandsMoreThanRow { count: 1 }],
      waits: Vec::new(),
      effects: vec![
        PlannedEffect::Push {
          branches: vec!["auth".to_string(), "login".to_string()],
          force: false,
        },
        PlannedEffect::StartRobot {
          route: StartRoute::Api { profile: None }
        },
      ],
      lands: vec!["auth".to_string(), "login".to_string()],
      pull_request: None,
      approvals_skipped_by: None,
    }
  );
  let world = World { readiness: None, ..world() };
  assert_eq!((world.decide(&land(DRY_RUN)).waits, world.decide(&land(SAFE_PUSH)).waits.len()), (Vec::new(), 1));
}

/// Every fact without an answer is a wait, never "no": the remote of a branch, the profiles, the pull requests, the
/// review, the rules of a push into an approved pull request and the landing gate; a failed read of the profiles says
/// why. A failed listing of the pull requests and a review Patronus couldn't answer are confirmations instead (D14),
/// the rules GitHub didn't answer too; each waits or confirms, none refuses
#[test]
fn every_fact_without_an_answer_waits_or_confirms_and_never_refuses() {
  let wait = |fact: LandFact| FactWait { fact, failed: None };
  let unknown_remote = World {
    chain: vec![("auth", None, false, false), ("login", Some(UNPUSHED), false, false)],
    ..world()
  };
  assert_eq!(unknown_remote.decide(&land(SAFE_PUSH)).waits, vec![wait(LandFact::Remote)]);
  for loading in [
    Fact::default(),
    Fact {
      state: FactState::Unknown,
      ..Fact::default()
    },
  ] {
    let profiles = World { profiles: loading, ..world() }.decide(&land(SAFE_PUSH));
    assert_eq!((profiles.waits.clone(), codes(&profiles)), (vec![wait(LandFact::Profiles)], Vec::<String>::new()));
  }
  let failed_profiles = World {
    profiles: failed("Patronus is down"),
    ..world()
  }
  .decide(&land(SAFE_PUSH));
  assert_eq!(failed_profiles.waits[0].failed.as_ref().map(|error| error.message.as_str()), Some("Patronus is down"));
  let stale_profiles = World {
    profiles: Fact {
      state: FactState::Stale { reason: None },
      ..fresh(options(true))
    },
    ..world()
  };
  assert_eq!(stale_profiles.decide(&land(SAFE_PUSH)).waits, vec![wait(LandFact::Profiles)]);
  // a value of the cached frame of an earlier run: the start waits for the fresh answer as while the fact loads
  let cached_profiles = World {
    profiles: Fact {
      state: FactState::Cached,
      ..fresh(options(true))
    },
    ..world()
  };
  assert_eq!(cached_profiles.decide(&land(SAFE_PUSH)).waits, vec![wait(LandFact::Profiles)]);

  let mut loading_listing = world();
  loading_listing.pull_requests.head = Fact::default();
  assert_eq!(loading_listing.decide(&land(DRY_RUN)).waits, vec![wait(LandFact::PullRequests)]);
  let mut cached_listing = world();
  cached_listing.pull_requests.head.state = FactState::Cached;
  assert_eq!(cached_listing.decide(&land(DRY_RUN)).waits, vec![wait(LandFact::PullRequests)]);
  let mut failed_listing = world();
  failed_listing.pull_requests.head = failed("GitHub is down");
  let decision = failed_listing.decide(&land(SAFE_PUSH));
  assert_eq!(
    (decision.waits.clone(), decision.confirmations.last().cloned(), start_route(&decision).cloned()),
    (Vec::new(), Some(Confirmation::ApprovalsJudgedAtStart), Some(StartRoute::Api { profile: None }))
  );

  for readiness in [
    None,
    Some(Fact::default()),
    Some(Fact {
      state: FactState::Stale { reason: None },
      ..readiness(ReviewReadiness::NotRequired)
    }),
    Some(Fact {
      state: FactState::Cached,
      ..readiness(ReviewReadiness::NotRequired)
    }),
  ] {
    let decision = World { readiness, ..world() }.decide(&land(SAFE_PUSH));
    assert_eq!((decision.waits.clone(), codes(&decision)), (vec![wait(LandFact::Readiness)], Vec::<String>::new()));
  }
  for unanswered in [
    failed("pre-check failed"),
    readiness(ReviewReadiness::Unavailable {
      reason: UnavailableReadinessReason::Error,
      message: "pre-check failed".to_string(),
    }),
  ] {
    let decision = World {
      readiness: Some(unanswered),
      ..world()
    }
    .decide(&land(SAFE_PUSH));
    assert_eq!(
      (codes(&decision), decision.confirmations.last().cloned()),
      (
        Vec::<String>::new(),
        Some(Confirmation::ReviewUnknown {
          message: "pre-check failed".to_string()
        })
      )
    );
  }
  let landing = World { landing: None, ..world() }.decide(&land(DRY_RUN));
  assert_eq!(landing.waits, vec![wait(LandFact::LandingNeeds)]);
}

/// What the table alone refuses comes first: the sync did not build the branch, then it stays local; then a target
/// Patronus doesn't protect; a push that drops commits of someone else refuses unless the user allowed it (D12), which
/// makes it a confirmation and the push a force push
#[test]
fn the_table_refuses_first_then_the_target_then_a_push_that_drops_remote_commits_unless_allowed() {
  let parked = Parked {
    note: "IJPL-1".to_string(),
    with: Some("auth".to_string()),
  };
  let not_built = World {
    not_built: Some(BlockReason::Conflict),
    parked: Some(parked.clone()),
    ..world()
  };
  assert_eq!(
    not_built.decide(&land(SAFE_PUSH)).blockers[0],
    Reason::CantPush {
      branch: "login".to_string(),
      block: BlockReason::Conflict,
    }
  );
  let decision = World { parked: Some(parked), ..world() }.decide(&land(DRY_RUN));
  assert_eq!(
    decision.blockers,
    vec![Reason::Parked {
      branch: "login".to_string(),
      with: Some("auth".to_string()),
      note: "IJPL-1".to_string(),
    }]
  );
  let unprotected = World {
    profiles: fresh(options(false)),
    ..world()
  };
  assert_eq!(codes(&unprotected.decide(&land(DRY_RUN))), ["unprotected"]);

  let behind = RemoteBranch {
    drops: 2,
    tip: Some("theirs"),
    ..UNPUSHED
  };
  let dropping = World {
    chain: vec![("auth", Some(ON_REMOTE), false, false), ("login", Some(behind), false, false)],
    ..world()
  };
  let refused = dropping.decide(&land(SAFE_PUSH));
  assert_eq!(
    refused.blockers,
    vec![Reason::DropsRemote {
      subject: Subject::branch("login"),
      behind: 2,
    }]
  );
  let mut forced = land(SAFE_PUSH);
  forced.allow.allow_force = true;
  let decision = dropping.decide(&forced);
  assert_eq!(
    (codes(&decision), decision.confirmations.last().cloned(), decision.effects[0].clone()),
    (
      Vec::<String>::new(),
      Some(Confirmation::ForcePushDrops {
        branch: "login".to_string(),
        commits: 2
      }),
      PlannedEffect::Push {
        branches: vec!["login".to_string()],
        force: true
      }
    )
  );
  // Replace and Safe Push of the app: only over the head whose commits the user saw
  forced.over_remotes = Some(vec!["theirs".to_string()]);
  assert_eq!(dropping.decide(&forced).confirmations, decision.confirmations);
  forced.over_remotes = Some(vec!["before".to_string()]);
  assert_eq!(dropping.decide(&forced).blockers, refused.blockers);
}

/// A Safe Push with a profile the user chose replaces the Safe Push running on the commit the branch is at, as a restart
/// with that profile: it confirms the cancel, which goes before the start through the API. The profile it runs with, the
/// default (the last robot's), a Dry Run, and a robot of a Dry Run or being canceled are refused by the robot
#[test]
fn a_profile_the_user_chose_replaces_the_safe_push_running_on_the_commit() {
  let running = robot("run", Some("login"), PatronusRobotStatus::Running, 1);
  let on_commit = |robot: PatronusRobot, runs_with: Option<&str>| World {
    robots: vec![robot.clone()],
    chain: vec![("auth", Some(ON_REMOTE), false, false), ("login", Some(ON_REMOTE), false, false)],
    hold: Some(HoldView {
      kind: HoldKind::Own,
      by: robot_of("login", &robot.id),
      carried: None,
      started_by: None,
    }),
    on_commit: Some(robot),
    last_profile: runs_with.map(|id| PatronusRobotProfile {
      id: Some(id.to_string()),
      name: None,
      skips_review: None,
    }),
    ..world()
  };
  let with = |id: &str| Land {
    profile: ProfileChoice::Id { id: id.to_string() },
    ..land(SAFE_PUSH)
  };
  let decision = on_commit(running.clone(), Some("fast")).decide(&with("broad"));
  assert_eq!(
    (codes(&decision), decision.effects.clone()),
    (
      Vec::<String>::new(),
      vec![
        PlannedEffect::CancelRobot { robot_id: "run".to_string() },
        PlannedEffect::StartRobot {
          route: StartRoute::Api {
            profile: Some(profile("broad", None))
          }
        },
      ]
    )
  );
  assert!(decision.confirmations.contains(&Confirmation::CancelsRobot { robot_id: "run".to_string() }));
  // the profile of the running robot unknown: the choice of the user replaces it too
  assert_eq!(codes(&on_commit(running.clone(), None).decide(&with("broad"))), Vec::<String>::new());

  let refused = |world: &World, land: &Land| codes(&world.decide(land));
  let last_commit = vec!["lastCommit".to_string()];
  assert_eq!(refused(&on_commit(running.clone(), Some("broad")), &with("broad")), last_commit, "the profile it runs with");
  assert_eq!(refused(&on_commit(running.clone(), Some("fast")), &land(SAFE_PUSH)), last_commit, "the default");
  let dry_run = Land { mode: DRY_RUN, ..with("broad") };
  assert_eq!(refused(&on_commit(running.clone(), Some("fast")), &dry_run), last_commit, "a Dry Run");
  let checks = PatronusRobot { push_mode: DRY_RUN, ..running };
  assert_eq!(refused(&on_commit(checks, Some("fast")), &with("broad")), last_commit, "a robot of a Dry Run");
  let canceling = robot("run", Some("login"), PatronusRobotStatus::Canceling, 1);
  assert_eq!(refused(&on_commit(canceling, Some("fast")), &with("broad")), last_commit, "a robot being canceled");
}

/// A Safe Push of a branch whose own Safe Push runs on an older commit replaces it: it confirms the cancel, which goes
/// before the push (also without a push, unless it only opens the pull request). A Dry Run replaces none: its push into
/// the held branch is refused, and without a push it starts beside the Safe Push. A held ancestor ends the push below it,
/// an ancestor a merged Safe Push landed whole is neither pushed nor landed
#[test]
fn a_safe_push_replaces_its_own_older_robot_a_dry_run_is_refused_its_push_and_the_push_stops_at_a_held_ancestor() {
  let own = robot("old", Some("login"), PatronusRobotStatus::Running, 1);
  let replaced = World {
    robots: vec![own],
    hold: Some(HoldView {
      kind: HoldKind::Own,
      by: robot_of("login", "old"),
      carried: None,
      started_by: None,
    }),
    replaces: Some("old"),
    ..world()
  };
  let decision = replaced.decide(&land(SAFE_PUSH));
  assert_eq!(
    (codes(&decision), decision.confirmations.clone(), decision.effects[0].clone()),
    (
      Vec::<String>::new(),
      vec![Confirmation::LandsMoreThanRow { count: 1 }, Confirmation::CancelsRobot { robot_id: "old".to_string() }],
      PlannedEffect::CancelRobot { robot_id: "old".to_string() }
    )
  );
  assert_eq!(codes(&replaced.decide(&land(DRY_RUN))), ["held"]);
  let on_remote = World {
    chain: vec![("auth", Some(ON_REMOTE), false, false), ("login", Some(ON_REMOTE), false, false)],
    ..replaced
  };
  let mut opens = land(SAFE_PUSH);
  opens.create_pull_request = true;
  assert_eq!(
    (
      codes(&on_remote.decide(&land(DRY_RUN))),
      on_remote.decide(&opens).confirmations,
      on_remote.decide(&land(SAFE_PUSH)).confirmations.len()
    ),
    (Vec::<String>::new(), vec![Confirmation::LandsMoreThanRow { count: 1 }], 2)
  );

  let held_ancestor = World {
    chain: vec![("auth", Some(UNPUSHED), false, true), ("login", Some(UNPUSHED), false, false)],
    ..world()
  };
  assert_eq!(
    held_ancestor.decide(&land(DRY_RUN)).effects[0],
    PlannedEffect::Push {
      branches: vec!["login".to_string()],
      force: false,
    }
  );
  let landed_ancestor = World {
    chain: vec![("auth", Some(UNPUSHED), true, false), ("login", Some(ON_REMOTE), false, false)],
    ..world()
  };
  let decision = landed_ancestor.decide(&land(SAFE_PUSH));
  assert_eq!((decision.lands, decision.confirmations, decision.effects.len()), (vec!["login".to_string()], Vec::new(), 1));
  // one that landed whole is left as it is, someone's commits on its remote too, and the push goes on below it, as Push
  // Stack of the row does (`push::start_push`); a held one ends it
  let behind = RemoteBranch { drops: 2, ..UNPUSHED };
  let below_landed = World {
    chain: vec![
      ("base", Some(UNPUSHED), false, false),
      ("auth", Some(behind), true, false),
      ("login", Some(UNPUSHED), false, false),
    ],
    ..world()
  };
  let decision = below_landed.decide(&land(SAFE_PUSH));
  assert_eq!(
    (codes(&decision), decision.effects[0].clone()),
    (
      Vec::<String>::new(),
      PlannedEffect::Push {
        branches: vec!["base".to_string(), "login".to_string()],
        force: false,
      }
    )
  );
  let above_held = World {
    chain: vec![
      ("base", Some(UNPUSHED), false, true),
      ("auth", Some(UNPUSHED), true, false),
      ("login", Some(ON_REMOTE), false, false),
    ],
    ..world()
  };
  assert_eq!(above_held.decide(&land(DRY_RUN)).effects.len(), 1, "nothing to push: a StartRobot only");
}

/// A Safe Push beside a running robot that lands login with more asks to keep that robot running
/// (`Confirmation::KeepsRobotRunning`): it refuses nothing, nothing is canceled, and the push takes the branches that
/// robot holds by its span, as a push of them fails no robot; `bd` accepts it by `keep_running` only. A start that opens
/// a pull request starts no robot beside it, so the robot refuses it; a Dry Run keeps no robot running, and its push
/// into what that robot holds is refused (D15)
#[test]
fn a_safe_push_beside_a_robot_that_lands_it_with_more_asks_to_keep_it_running_and_pushes_what_that_robot_holds_by_its_span() {
  let by = robot_of("oauth", "oauth-run");
  let beside = World {
    robots: vec![running("oauth-run", "oauth")],
    span: Some(SpanView {
      by: by.clone(),
      carried: None,
      started_by: None,
    }),
    hold: Some(HoldView {
      kind: HoldKind::Span,
      by: by.clone(),
      carried: None,
      started_by: None,
    }),
    chain: vec![("auth", Some(UNPUSHED), false, true), ("login", Some(UNPUSHED), false, false)],
    ..world()
  };
  let lands_it = Reason::Descendant {
    branch: "login".to_string(),
    by,
    mode: SAFE_PUSH,
    carried: None,
  };
  let kept = Confirmation::KeepsRobotRunning { reason: lands_it };
  // the push and the start of a start with nothing in its way, and the robot it keeps running asked
  let decision = beside.decide(&land(SAFE_PUSH));
  let free = world().decide(&land(SAFE_PUSH));
  assert_eq!((codes(&decision), &decision.effects), (Vec::<String>::new(), &free.effects));
  assert!(decision.confirmations.contains(&kept), "{:?}", decision.confirmations);
  assert!(!free.confirmations.contains(&kept));
  // `bd` accepts it only by its flag
  assert_eq!(unaccepted(&decision.confirmations, &LandingAllowances::default()), [&kept]);
  let keep = LandingAllowances {
    keep_running: true,
    ..LandingAllowances::default()
  };
  assert_eq!(unaccepted(&decision.confirmations, &keep), Vec::<&Confirmation>::new());
  assert_eq!(beside.decide(&Land { allow: keep, ..land(SAFE_PUSH) }), decision);
  // a pull request it opens starts no robot beside it
  let opens = Land {
    create_pull_request: true,
    ..land(SAFE_PUSH)
  };
  assert_eq!(codes(&beside.decide(&opens)), ["descendant"]);
  assert_eq!(codes(&beside.decide(&land(DRY_RUN))), ["held"]);
}

/// The landing gate refuses what would not build unless allowed, kind by kind; a conflict with the newest target refuses
/// it after them
#[test]
fn the_landing_gate_refuses_unless_allowed_then_a_conflict_with_the_target() {
  let missing = LandingRefusal::MissingDeclaration {
    branch: "login".to_string(),
    identifier: "parse".to_string(),
    file: "a.kt".to_string(),
    line: 1,
    used_by: stack_commit("c0", "", ""),
    declared_by: stack_commit("c0", "", ""),
    fix: LandingFix::Restack {
      branch: "auth".to_string(),
      onto: "util".to_string(),
    },
    landing_in: None,
  };
  let gated = World {
    landing: Some(vec![missing.clone()]),
    conflict: Some(vec!["a.kt".to_string()]),
    ..world()
  };
  assert_eq!(
    gated.decide(&land(DRY_RUN)).blockers,
    vec![
      Reason::LandingRefused { refusal: Box::new(missing) },
      Reason::TargetConflict {
        commit: "c1".to_string(),
        files: vec!["a.kt".to_string()],
      },
    ]
  );
  let mut allowed = land(DRY_RUN);
  allowed.allow.allow_missing = true;
  assert_eq!(codes(&gated.decide(&allowed)), ["targetConflict"]);
  allowed.allow = LandingAllowances {
    allow_dangling: true,
    ..LandingAllowances::default()
  };
  assert_eq!(codes(&gated.decide(&allowed)), ["landingRefused", "targetConflict"]);
}

/// A declared need refuses a start at once, and while the gate has no fresh answer beside it (the needs of tips a
/// sync moved are computed) the start waits for that answer too: Start Anyway of the declared need starts no robot with
/// no gate of what it lands
#[test]
fn a_declared_need_refuses_at_once_and_the_start_waits_for_the_gate_beside_it() {
  let declared = LandingRefusal::UnlandedNeed {
    branch: "login".to_string(),
    needs: "docs".to_string(),
    state: NeedState::Active,
    inherited_from: None,
    fix: None,
    landing_in: None,
  };
  let pending = World {
    landing: Some(vec![declared.clone()]),
    landing_pending: true,
    ..world()
  };
  let decided = pending.decide(&land(SAFE_PUSH));
  assert_eq!(
    decided.blockers,
    vec![Reason::LandingRefused {
      refusal: Box::new(declared.clone())
    }]
  );
  let waits_for_the_gate = FactWait {
    fact: LandFact::LandingNeeds,
    failed: None,
  };
  assert_eq!(decided.waits, vec![waits_for_the_gate.clone()]);
  let mut anyway = land(SAFE_PUSH);
  anyway.allow.allow_unlanded = true;
  anyway.anyway = Some(vec![declared]);
  let lifted = pending.decide(&anyway);
  assert_eq!(
    (lifted.blockers, lifted.waits),
    (Vec::new(), vec![waits_for_the_gate]),
    "lifted, it still waits for the gate"
  );
}

/// Start Anyway of the app is bound to the refusals it showed (`Land::anyway`): the allowance lifts those only, a
/// running Safe Push either names aside, so a refusal of newer landing needs the user didn't see refuses the start, which
/// asks again; without the refusals (the flags of `brd safe-push`) it lifts every refusal of its kind
#[test]
fn start_anyway_lifts_only_the_refusals_it_showed_and_newer_needs_ask_again() {
  let refusal = |identifier: &str, landing_in: Option<RobotOf>| LandingRefusal::MissingDeclaration {
    branch: "login".to_string(),
    identifier: identifier.to_string(),
    file: "a.kt".to_string(),
    line: 1,
    used_by: stack_commit("c1", "Use it", "login"),
    declared_by: stack_commit("c9", "Add it", "util"),
    fix: LandingFix::Restack {
      branch: "login".to_string(),
      onto: "util".to_string(),
    },
    landing_in,
  };
  let gated = World {
    landing: Some(vec![refusal("parse", None), refusal("format", None)]),
    ..world()
  };
  let anyway = |shown: Vec<LandingRefusal>| {
    let mut land = land(SAFE_PUSH);
    land.allow.allow_missing = true;
    land.anyway = Some(shown);
    land
  };
  // it showed both: both lifted, a robot that started meanwhile on util named or not
  let robot = Some(RobotOf {
    branch: "util".to_string(),
    robot_id: "r1".to_string(),
    whole_stack: false,
  });
  assert_eq!(codes(&gated.decide(&anyway(vec![refusal("parse", robot), refusal("format", None)]))), Vec::<String>::new());
  // it showed parse only: format, of newer needs, refuses the start
  assert_eq!(
    gated.decide(&anyway(vec![refusal("parse", None)])).blockers,
    vec![Reason::LandingRefused {
      refusal: Box::new(refusal("format", None))
    }]
  );
  // the flags of `bd` lift the kind
  let mut flags = land(SAFE_PUSH);
  flags.allow.allow_missing = true;
  assert_eq!(codes(&gated.decide(&flags)), Vec::<String>::new());
}

/// The pull request of the branch decides the route: one into the target, or into a virtual branch once it is
/// retargeted first (D11), takes a `/patronus` comment, which runs the default checks; a profile the user chose goes
/// through the API beside it (the remembered one is no choice); a draft refuses a Safe Push from it. One
/// into another base starts nothing from it and refuses only a Safe Push whose approvals count (D3b): a Dry Run, a start
/// without approvals and a profile that skips the review go through the API
#[test]
fn the_pull_request_decides_the_route_a_draft_refuses_and_another_base_refuses_only_counted_approvals() {
  let into = |base: &str, draft: bool| {
    let mut pull_request = pull_request("login", 7);
    pull_request.base_ref_name = base.to_string();
    pull_request.is_draft = draft;
    World {
      pull_requests: listed(&[("login", pull_request)]),
      ..world()
    }
  };
  let comment = into("master", false).decide(&land(SAFE_PUSH));
  assert_eq!((start_route(&comment).cloned(), comment.pull_request), (Some(StartRoute::Comment { number: 7 }), Some(7)));
  let mut chosen = land(SAFE_PUSH);
  chosen.profile = ProfileChoice::Id { id: "broad".to_string() };
  let beside = into("master", false).decide(&chosen);
  assert_eq!(
    (start_route(&beside).cloned(), beside.pull_request, codes(&beside)),
    (
      Some(StartRoute::Api {
        profile: Some(profile("broad", None))
      }),
      None,
      Vec::<String>::new()
    )
  );
  assert_eq!(
    beside.confirmations,
    vec![
      Confirmation::LandsMoreThanRow { count: 1 },
      Confirmation::NonDefaultProfile { id: "broad".to_string() },
      // the change needs no approval here
      Confirmation::BesidePullRequest {
        number: 7,
        approvals_dont_count: false,
      },
    ]
  );
  // a draft holds back no start through the API
  let draft = into("master", true).decide(&chosen);
  assert_eq!(
    (codes(&draft), start_route(&draft).is_some_and(|route| matches!(route, StartRoute::Api { .. }))),
    (Vec::new(), true)
  );
  // the default profile, and the one the last robot ran with, are no choice of the user: the comment starts it
  let remembered = World {
    last_profile: Some(PatronusRobotProfile {
      id: Some("broad".to_string()),
      name: None,
      skips_review: None,
    }),
    ..into("master", false)
  };
  assert_eq!(codes(&remembered.decide(&land(SAFE_PUSH))), Vec::<String>::new());
  let virtual_base = into("user/virtual/auth", false).decide(&land(SAFE_PUSH));
  assert_eq!(
    &virtual_base.effects[..1],
    [PlannedEffect::Retarget {
      branch: "login".to_string(),
      number: 7,
      from: "user/virtual/auth".to_string(),
      to: "master".to_string(),
    }]
  );
  assert_eq!(start_route(&virtual_base), Some(&StartRoute::Comment { number: 7 }));
  assert_eq!(
    (codes(&into("master", true).decide(&land(SAFE_PUSH))), codes(&into("master", true).decide(&land(DRY_RUN)))),
    (vec!["draft".to_string()], Vec::new())
  );

  let other = into("release/253", false);
  assert_eq!(
    other.decide(&land(SAFE_PUSH)).blockers,
    vec![Reason::OtherBase {
      number: 7,
      base: "release/253".to_string(),
      target: "master".to_string(),
    }]
  );
  let mut without = land(SAFE_PUSH);
  without.without_approvals = true;
  let skipping = World {
    last_profile: Some(PatronusRobotProfile {
      id: Some("broad".to_string()),
      name: None,
      skips_review: Some(true),
    }),
    ..into("release/253", false)
  };
  for decision in [other.decide(&land(DRY_RUN)), other.decide(&without), skipping.decide(&land(SAFE_PUSH))] {
    assert_eq!(
      (
        codes(&decision),
        decision.pull_request,
        start_route(&decision).is_some_and(|route| matches!(route, StartRoute::Api { .. }))
      ),
      (Vec::new(), None, true)
    );
  }
}

/// A start through the API beside the open pull request counts none of its approvals: approved there, a profile that
/// may not skip the review is a confirmation, one the last robot ran with without skipping it refuses (the robot would
/// fail at once), one that skips it and a start without approvals say nothing of them; missing approvals refuse it as
/// a branch without a pull request; Safe Push When Approved never marks a start with a chosen profile
#[test]
fn a_profile_beside_an_approved_pull_request_counts_none_of_its_approvals() {
  let approved_beside = |last: Option<bool>| World {
    readiness: Some(readiness(ReviewReadiness::Approved { groups: Vec::new() })),
    last_profile: last.map(|skips_review| PatronusRobotProfile {
      id: Some("broad".to_string()),
      name: None,
      skips_review: Some(skips_review),
    }),
    pull_requests: listed(&[("login", approved(pull_request("login", 7)))]),
    ..world()
  };
  let with = |id: &str| Land {
    profile: ProfileChoice::Id { id: id.to_string() },
    ..land(SAFE_PUSH)
  };
  let beside = |decision: &LandDecision| {
    decision.confirmations.iter().find_map(|confirmation| match confirmation {
      Confirmation::BesidePullRequest { approvals_dont_count, .. } => Some(*approvals_dont_count),
      _ => None,
    })
  };
  let unknown = approved_beside(None).decide(&with("broad"));
  assert_eq!((codes(&unknown), beside(&unknown)), (Vec::<String>::new(), Some(true)));
  let fast = approved_beside(None).decide(&with("fast"));
  assert_eq!(
    (fast.blockers.clone(), beside(&fast)),
    (
      vec![Reason::ProfileCountsNoApprovals {
        number: 7,
        profile: "FAST".to_string(),
      }],
      Some(true)
    )
  );
  let skipping = approved_beside(Some(true)).decide(&with("broad"));
  assert_eq!(
    (codes(&skipping), beside(&skipping), skipping.approvals_skipped_by),
    (Vec::<String>::new(), Some(false), Some(ApprovalsSkip::Profile))
  );
  let without = approved_beside(None).decide(&Land {
    without_approvals: true,
    ..land(SAFE_PUSH)
  });
  assert_eq!(
    (
      codes(&without),
      beside(&without),
      start_route(&without).is_some_and(|route| matches!(route, StartRoute::Api { .. }))
    ),
    (Vec::<String>::new(), Some(false), true)
  );
  // the comment start beside nothing: the default checks count the approvals of #7
  let comment = approved_beside(None).decide(&land(SAFE_PUSH));
  assert_eq!((beside(&comment), start_route(&comment).cloned()), (None, Some(StartRoute::Comment { number: 7 })));

  let missing = World {
    readiness: Some(readiness(missing_approvals("Air", None))),
    pull_requests: listed(&[("login", pull_request("login", 7))]),
    ..world()
  };
  assert_eq!(codes(&missing.decide(&with("broad"))), vec!["approvalsMissing".to_string()]);
}

/// Missing approvals refuse a Safe Push unless a start without them or a profile that skips the review skips them (D2),
/// or the start opens the pull request where they count; Patronus judging them only at the start is a confirmation
#[test]
fn missing_approvals_refuse_unless_skipped_and_approvals_judged_at_the_start_confirm() {
  let missing = World {
    readiness: Some(readiness(missing_approvals("Air", None))),
    ..world()
  };
  assert_eq!(
    missing.decide(&land(SAFE_PUSH)).blockers,
    vec![Reason::ApprovalsMissing { groups: vec!["Air".to_string()] }]
  );
  let mut without = land(SAFE_PUSH);
  without.without_approvals = true;
  let decision = missing.decide(&without);
  assert_eq!(
    (codes(&decision), decision.approvals_skipped_by, decision.confirmations.last().cloned()),
    (Vec::<String>::new(), Some(ApprovalsSkip::WithoutApprovals), Some(Confirmation::WithoutApprovals))
  );
  let mut opens = land(SAFE_PUSH);
  opens.create_pull_request = true;
  let decision = missing.decide(&opens);
  assert_eq!(
    (codes(&decision), decision.effects.last().cloned()),
    (Vec::<String>::new(), Some(PlannedEffect::CreatePullRequest { base: None }))
  );
  let skipping = World {
    last_profile: Some(PatronusRobotProfile {
      id: Some("broad".to_string()),
      name: None,
      skips_review: Some(true),
    }),
    ..missing
  };
  let decision = skipping.decide(&land(SAFE_PUSH));
  assert_eq!((codes(&decision), decision.approvals_skipped_by), (Vec::<String>::new(), Some(ApprovalsSkip::Profile)));
  let unknown = World {
    readiness: Some(readiness(ReviewReadiness::Unknown {
      reason: UnknownReadinessReason::ApprovalsNotEvaluated,
    })),
    ..world()
  };
  assert_eq!(unknown.decide(&land(SAFE_PUSH)).confirmations.last(), Some(&Confirmation::ApprovalsJudgedAtStart));
}

/// A Safe Push that pushes new commits into the approved pull request it starts from: rules that dismiss the approvals
/// Patronus counts refuse it, other dismissed approvals are a confirmation, rules GitHub didn't answer too, rules not
/// read yet a wait; no rules are asked for a Dry Run, a start without a push or the pull request it opens
#[test]
fn the_rules_of_a_push_into_an_approved_pull_request_refuse_confirm_or_wait() {
  let into = |rules: Option<Fact<BranchRules>>, readiness_answer: ReviewReadiness| World {
    pull_requests: listed(&[("login", approved(pull_request("login", 7)))]),
    rules,
    readiness: Some(readiness(readiness_answer)),
    ..world()
  };
  let dismiss = Some(fresh(BranchRules {
    dismiss_stale_reviews_on_push: true,
    ..BranchRules::default()
  }));
  let counted = ReviewReadiness::Approved { groups: Vec::new() };
  assert_eq!(
    into(dismiss.clone(), counted.clone()).decide(&land(SAFE_PUSH)).blockers,
    vec![Reason::DismissesApprovals {
      number: 7,
      target: "master".to_string(),
    }]
  );
  let confirmation = |world: World| world.decide(&land(SAFE_PUSH)).confirmations.last().cloned();
  assert_eq!(
    confirmation(into(dismiss, ReviewReadiness::NotRequired)),
    Some(Confirmation::DismissesApprovals { number: 7 })
  );
  assert_eq!(
    confirmation(into(Some(failed("no token")), counted.clone())),
    Some(Confirmation::RulesUnknown { number: 7 })
  );
  let loading = into(None, counted.clone()).decide(&land(SAFE_PUSH));
  assert_eq!(
    loading.waits,
    vec![FactWait {
      fact: LandFact::Rules { number: 7 },
      failed: None,
    }]
  );
  assert_eq!(into(None, counted.clone()).decide(&land(DRY_RUN)).waits, Vec::new());
  let mut on_remote = into(None, counted);
  on_remote.chain = vec![("auth", Some(ON_REMOTE), false, false), ("login", Some(ON_REMOTE), false, false)];
  assert_eq!(on_remote.decide(&land(SAFE_PUSH)).waits, Vec::new());
}

/// The default profile is the last robot's while the target offers it for the mode, with what the robot said of the
/// review; a chosen one is taken by id, `None` is the default checks; a profile is a confirmation. A profile that lists
/// its modes allows only those
#[test]
fn the_default_profile_is_the_last_robots_while_offered_and_a_profile_is_confirmed() {
  let last = PatronusRobotProfile {
    id: Some("broad".to_string()),
    name: None,
    skips_review: Some(true),
  };
  let mut offered = options(true);
  assert_eq!(default_profile(&offered, Some(&last), SAFE_PUSH), Some(profile("broad", Some(true))));
  assert_eq!(default_profile(&offered, None, SAFE_PUSH), None);
  offered.profiles[0].allowed_push_modes = vec![DRY_RUN];
  assert!(!allows_mode(&offered.profiles[0], SAFE_PUSH) && allows_mode(&offered.profiles[0], DRY_RUN));
  assert_eq!(default_profile(&offered, Some(&last), SAFE_PUSH), None, "not offered for the mode: the default checks");
  assert_eq!(default_profile(&offered, Some(&last), DRY_RUN).map(|profile| profile.id), Some("broad".to_string()));

  let world = World {
    last_profile: Some(last),
    ..world()
  };
  let profile_of = |choice: ProfileChoice| {
    let mut land = land(SAFE_PUSH);
    land.profile = choice;
    let decision = world.decide(&land);
    let route = start_route(&decision).cloned();
    (
      route,
      decision
        .confirmations
        .iter()
        .any(|confirmation| matches!(confirmation, Confirmation::NonDefaultProfile { .. })),
    )
  };
  let api = |id: Option<&str>| {
    Some(StartRoute::Api {
      profile: id.map(|id| if id == "broad" { profile(id, Some(true)) } else { profile(id, Some(false)) }),
    })
  };
  assert_eq!(profile_of(ProfileChoice::Default), (api(Some("broad")), true));
  assert_eq!(profile_of(ProfileChoice::Id { id: "fast".to_string() }), (api(Some("fast")), true));
  assert_eq!(profile_of(ProfileChoice::None), (api(None), false));
}

/// A start offers the profiles its mode allows, the last robot's described by what its answer said of the review; a
/// start without approvals also the emergency ones, and as its default only a profile known to skip the review (the
/// user chooses otherwise); an emergency profile is taken by id only there
#[test]
fn a_start_offers_the_profiles_of_its_mode_and_without_approvals_the_emergency_ones_and_a_skipping_default() {
  let last = PatronusRobotProfile {
    id: Some("broad".to_string()),
    name: None,
    skips_review: Some(true),
  };
  let mut target = options(true);
  target.emergency_profiles = vec![profile("panic", None)];
  target.profiles.push(PatronusProfile {
    allowed_push_modes: vec![DRY_RUN],
    ..profile("check", None)
  });
  let ids = |profiles: &[PatronusProfile]| profiles.iter().map(|profile| profile.id.clone()).collect::<Vec<_>>();
  let with = offered_profiles(&target, Some(&last), SAFE_PUSH, false);
  assert_eq!(
    (ids(&with.offered), ids(&with.emergency), with.default.as_deref()),
    (names(&["broad", "fast"]), Vec::new(), Some("broad"))
  );
  assert_eq!(with.offered[0].skips_review, Some(true));
  let without = offered_profiles(&target, Some(&last), SAFE_PUSH, true);
  assert_eq!((ids(&without.emergency), without.default.as_deref()), (names(&["panic"]), Some("broad")));
  // the last robot's profile checks the review: a start without approvals has no default, the usual start keeps it
  let checking = PatronusRobotProfile {
    skips_review: Some(false),
    ..last
  };
  assert_eq!(offered_profiles(&target, Some(&checking), SAFE_PUSH, true).default, None);
  assert_eq!(offered_profiles(&target, Some(&checking), SAFE_PUSH, false).default.as_deref(), Some("broad"));
  assert_eq!(ids(&offered_profiles(&target, None, DRY_RUN, false).offered), names(&["broad", "fast", "check"]));

  let world = World {
    profiles: fresh(target),
    last_profile: Some(checking),
    readiness: Some(readiness(missing_approvals("Air", None))),
    ..world()
  };
  let mut land = land(SAFE_PUSH);
  land.without_approvals = true;
  let api = |profile| Some(StartRoute::Api { profile });
  assert_eq!(start_route(&world.decide(&land)).cloned(), api(None));
  land.profile = ProfileChoice::Id { id: "panic".to_string() };
  assert_eq!(start_route(&world.decide(&land)).cloned(), api(Some(profile("panic", None))));
  // the usual start takes no emergency profile: the default checks
  land.without_approvals = false;
  assert_eq!(start_route(&world.decide(&land)).cloned(), api(None));
}

fn names(names: &[&str]) -> Vec<String> {
  names.iter().map(ToString::to_string).collect()
}

/// Of the confirmations, `bd` accepts by a flag only the cancel of the robot it replaces, a review Patronus couldn't
/// answer and rules GitHub didn't answer; the others it says
#[test]
fn bd_accepts_by_an_allowance_only_the_cancel_an_unknown_review_and_unknown_rules() {
  let confirmations = [
    Confirmation::LandsMoreThanRow { count: 1 },
    Confirmation::CancelsRobot { robot_id: "old".to_string() },
    Confirmation::ReviewUnknown { message: "down".to_string() },
    Confirmation::RulesUnknown { number: 7 },
    Confirmation::ApprovalsJudgedAtStart,
  ];
  assert_eq!(unaccepted(&confirmations, &LandingAllowances::default()), confirmations[1..4].iter().collect::<Vec<_>>());
  let allow = LandingAllowances {
    cancel_running: true,
    allow_unknown_review: true,
    allow_unknown_rules: true,
    ..LandingAllowances::default()
  };
  assert_eq!(unaccepted(&confirmations, &allow), [] as [&Confirmation; 0]);
}

/// The whole stack: a stack branch that is no build of its commits is said first and asks no review, then a push that
/// drops remote commits; (of a built one) a robot that lands a part of it asks to keep it running; its own robot on an older stack branch is replaced by a
/// Safe Push and holds the push of a Dry Run; its pull request into a virtual branch is another base, never retargeted
#[test]
fn the_whole_stack_says_its_build_first_and_its_own_robot_holds_or_is_replaced() {
  let world = world();
  let built = stack(StackBranchState::Built);
  let own = stack_robot("w", "auth", PatronusRobotStatus::Running, "0000");
  let member = running("m", "login");
  let robots_list = vec![own.clone(), member];
  let decide_stack =
    |stack: &StackBranchUpdate, remote: RemoteBranch<'static>, landing_member: Option<&RobotOf>, held_by: Option<&PatronusRobot>, mode, pull_requests: &PullRequestsView| {
      let robots = Robots::new(&robots_list);
      let facts = LandFacts {
        route: &PATRONUS,
        patronus: true,
        target: "master",
        prefix: "user",
        github: true,
        robots: &robots,
        subject: SubjectFacts::WholeStack(StackSubject {
          start: StackStart {
            stack,
            last_commit: None,
            landing_member,
          },
          parked: None,
          landed: None,
          members: vec![("auth", false, Some("auth-tip")), ("login", false, Some("login-tip"))],
          remote: Some(remote),
          replaces: held_by.map(|robot| robot.id.as_str()),
          held_by,
          regenerate: &[],
        }),
        profiles: &world.profiles,
        last_profile: None,
        pull_requests,
        readiness: None,
        rules: None,
        landing: Some(&[]),
        landing_pending: false,
        target_conflict: None,
        auto_groups: &[],
      };
      let mut land = land(mode);
      land.subject = Subject::whole_stack("auth");
      decide(&facts, &land)
    };
  let behind = RemoteBranch { drops: 1, ..UNPUSHED };
  let landing = robot_of("login", "m");
  let not_built = decide_stack(&stack(StackBranchState::Conflict), behind, Some(&landing), None, SAFE_PUSH, &listed(&[]));
  assert_eq!(
    (codes(&not_built), not_built.waits),
    (vec!["stackNotBuilt".to_string(), "dropsRemote".to_string()], Vec::new())
  );
  // the robot of a member lands a part of it: the start keeps it running beside it, once the user accepts it
  let landing_member = decide_stack(&built, behind, Some(&landing), None, SAFE_PUSH, &listed(&[]));
  assert_eq!(codes(&landing_member), ["dropsRemote"]);
  assert!(landing_member.confirmations.contains(&Confirmation::KeepsRobotRunning {
    reason: Reason::Ancestor { landing, mode: SAFE_PUSH }
  }));
  let replaced = decide_stack(&built, UNPUSHED, None, Some(&own), SAFE_PUSH, &listed(&[]));
  assert_eq!(
    (replaced.lands, replaced.effects[..2].to_vec()),
    (
      vec!["auth".to_string(), "login".to_string()],
      vec![
        PlannedEffect::CancelRobot { robot_id: "w".to_string() },
        PlannedEffect::Push {
          branches: vec!["auth".to_string()],
          force: false
        }
      ]
    )
  );
  assert_eq!(codes(&decide_stack(&built, UNPUSHED, None, Some(&own), DRY_RUN, &listed(&[]))), ["stackHeld"]);
  let mut pull_requests = listed(&[]);
  let mut stack_pull_request = pull_request("auth", 12);
  stack_pull_request.base_ref_name = "user/virtual/auth".to_string();
  pull_requests.stack_pull_requests.insert("auth".to_string(), stack_pull_request);
  let other = decide_stack(&built, ON_REMOTE, None, None, SAFE_PUSH, &pull_requests);
  assert_eq!(
    (codes(&other), other.effects.iter().any(|effect| matches!(effect, PlannedEffect::Retarget { .. }))),
    (vec!["otherBase".to_string()], false)
  );

  // a stack branch only rebuilt on a newer baseline: the start pushes it first, the robot tests the current baseline; a
  // Dry Run its own robot holds goes without that push, unrefused
  let older = RemoteBranch { older_base: true, ..ON_REMOTE };
  let pushes = |decision: &LandDecision| {
    decision
      .effects
      .iter()
      .find_map(|effect| match effect {
        PlannedEffect::Push { branches, .. } => Some(branches.clone()),
        _ => None,
      })
      .unwrap_or_default()
  };
  for mode in [SAFE_PUSH, DRY_RUN] {
    let rebuilt = decide_stack(&built, older, None, None, mode, &listed(&[]));
    assert_eq!((codes(&rebuilt), pushes(&rebuilt)), (Vec::<String>::new(), vec!["auth".to_string()]));
  }
  let held = decide_stack(&built, older, None, Some(&own), DRY_RUN, &listed(&[]));
  assert_eq!((codes(&held), pushes(&held)), (Vec::<String>::new(), Vec::<String>::new()));
}

/// A start of a copy that holds a generated file the words merged, its own or one of a branch it is built on, asks first
/// in every mode (a Dry Run builds that copy too), naming the file; `bd` passes it only by its flag
#[test]
fn a_start_whose_copy_holds_a_generated_file_the_words_merged_confirms_first() {
  let file = RegenerateFile {
    commit: stack_commit("a1", "Add a dependency", "auth"),
    path: "Cargo.lock".to_string(),
    generated_by: generated_files::generated_by::GeneratedBy::Name {
      name: generated_files::names::GeneratedName::LockFile,
    },
    lacks: Some(stack_commit("c1", "Add another dependency", "core")),
  };
  let holding = World {
    regenerate: vec![file.clone()],
    ..world()
  };
  let expected = Confirmation::Regenerate {
    subject: Subject::branch("login"),
    files: vec![file],
  };
  for mode in [PatronusPushMode::RebaseAutosquash, PatronusPushMode::DryRun] {
    let decision = holding.decide(&land(mode));
    assert!(decision.blockers.is_empty(), "{:?}", decision.blockers);
    assert!(decision.confirmations.contains(&expected), "{mode:?}: {:?}", decision.confirmations);
  }
  let decision = holding.decide(&land(PatronusPushMode::RebaseAutosquash));
  assert_eq!(unaccepted(&decision.confirmations, &LandingAllowances::default()), [&expected]);
  let allow = LandingAllowances {
    allow_generated_merged_by_words: true,
    ..LandingAllowances::default()
  };
  assert_eq!(unaccepted(&decision.confirmations, &allow), [] as [&Confirmation; 0]);
  assert!(
    !world()
      .decide(&land(PatronusPushMode::RebaseAutosquash))
      .confirmations
      .iter()
      .any(|it| matches!(it, Confirmation::Regenerate { .. }))
  );
}

/// A Safe Push of login with a review after landing that asks `reviewers`
fn show(reviewers: &[&str]) -> Land {
  Land {
    request_review: Some(domain_types::landing::ShowRequest {
      reviewers: reviewers.iter().map(|login| (*login).to_owned()).collect(),
    }),
    ..land(SAFE_PUSH)
  }
}

/// A Safe Push with a review after landing (show): a lone branch pushes, pushes the branches of its shown review at its
/// tip, opens the draft, then starts through the API; what lands more than the branch, its open pull request, approvals
/// the change needs and nobody to ask refuse it; a Dry Run opens none
#[test]
fn a_safe_push_with_a_review_after_landing_opens_its_draft_before_the_start_and_lands_only_the_branch() {
  let lone = || World {
    chain: vec![("login", Some(UNPUSHED), false, false)],
    ..world()
  };
  let decision = lone().decide(&show(&["alice"]));
  assert_eq!(codes(&decision), Vec::<String>::new());
  assert_eq!(
    decision.effects,
    [
      PlannedEffect::Push {
        branches: vec!["login".to_owned()],
        force: false
      },
      PlannedEffect::PushReview {
        branch: "login".to_owned(),
        tip: "login-tip".to_owned()
      },
      PlannedEffect::CreateShownReview {
        branch: "login".to_owned(),
        reviewers: vec!["alice".to_owned()],
        draft: true
      },
      PlannedEffect::StartRobot {
        route: StartRoute::Api { profile: None }
      },
    ]
  );
  // a Dry Run opens no review
  let dry = Land {
    mode: DRY_RUN,
    ..show(&["alice"])
  };
  assert!(!lone().decide(&dry).effects.iter().any(|effect| matches!(effect, PlannedEffect::CreateShownReview { .. })));
  // it would land auth too: a fix of auth would land outside the review
  assert_eq!(
    world().decide(&show(&["alice"])).blockers,
    [Reason::ShowLandsStack {
      lands: vec!["auth".to_owned(), "login".to_owned()]
    }]
  );
  // with its open pull request (its review before landing is there) it starts from its comment, the review after
  // landing follows; refused as any start from it is, a draft
  let open = World {
    pull_requests: listed(&[("login", pull_request("login", 7))]),
    ..lone()
  };
  let decision = open.decide(&show(&["alice"]));
  assert_eq!(codes(&decision), Vec::<String>::new());
  assert_eq!(
    decision
      .effects
      .iter()
      .filter(|effect| matches!(effect, PlannedEffect::PushReview { .. } | PlannedEffect::CreateShownReview { .. }))
      .count(),
    2
  );
  assert_eq!(decision.start_route(), Some(&StartRoute::Comment { number: 7 }));
  let draft = World {
    pull_requests: listed(&[(
      "login",
      PullRequest {
        is_draft: true,
        ..pull_request("login", 7)
      },
    )]),
    ..lone()
  };
  assert_eq!(codes(&draft.decide(&show(&["alice"]))), ["draft"]);
  // the code owners must approve it before it lands: ask, not show
  let missing = World {
    readiness: Some(readiness(missing_approvals("Air", None))),
    ..lone()
  };
  assert_eq!(missing.decide(&show(&["alice"])).blockers, [Reason::ShowNeedsApprovals { groups: vec!["Air".to_owned()] }]);
  // nobody to ask
  assert_eq!(lone().decide(&show(&[])).blockers, [Reason::NoReviewer { groups: Vec::new() }]);
  // its review after landing is open: a fix lands by its own Safe Push and goes into it; a draft (its robot failed) is
  // taken again
  let shown = |draft: bool| World {
    pull_requests: PullRequestsView {
      shown_reviews: [(
        "login".to_owned(),
        domain_types::pull_request::ShownReview {
          pull_request: PullRequest {
            is_draft: draft,
            ..pull_request("login", 12)
          },
          reviewers: vec!["alice".to_owned()],
          landed: Vec::new(),
          state: domain_types::pull_request::ShownState::Draft { landing: false },
          created_at: 0,
          base_missing: false,
          prefix_missing: false,
        },
      )]
      .into(),
      ..listed(&[])
    },
    ..lone()
  };
  assert_eq!(shown(false).decide(&show(&["alice"])).blockers, [Reason::ShowReviewOpen { number: 12 }]);
  assert_eq!(codes(&shown(true).decide(&show(&["alice"]))), Vec::<String>::new());
}

/// A branch marked for a review after landing ahead of time (a draft of `branch` recording `reviewers`)
fn marked(branch: &str, reviewers: &[&str]) -> (String, domain_types::pull_request::ShownReview) {
  (
    branch.to_owned(),
    domain_types::pull_request::ShownReview {
      pull_request: PullRequest {
        is_draft: true,
        ..pull_request(branch, 12)
      },
      reviewers: reviewers.iter().map(|login| (*login).to_owned()).collect(),
      landed: Vec::new(),
      state: domain_types::pull_request::ShownState::Draft { landing: false },
      created_at: 0,
      base_missing: false,
      prefix_missing: false,
    },
  )
}

/// Every Safe Push that lands a branch marked for a review after landing moves the head of that review to the commit the
/// robot lands, of the branch itself, of one it is built on, of a whole stack; a Dry Run moves none. A Safe Push and
/// Request Review… of a branch marked with other reviewers records them
#[test]
fn a_safe_push_that_lands_a_marked_branch_moves_the_head_of_its_review_to_what_it_lands() {
  let push_reviews = |decision: &LandDecision| -> Vec<(String, String)> {
    decision
      .effects
      .iter()
      .filter_map(|effect| match effect {
        PlannedEffect::PushReview { branch, tip } => Some((branch.clone(), tip.clone())),
        _ => None,
      })
      .collect()
  };
  // login is built on auth, which is marked: the Safe Push of login lands auth too
  let stacked = World {
    pull_requests: PullRequestsView {
      shown_reviews: [marked("auth", &["alice"])].into(),
      ..listed(&[])
    },
    ..world()
  };
  let decision = stacked.decide(&land(SAFE_PUSH));
  assert_eq!(codes(&decision), Vec::<String>::new());
  assert_eq!(push_reviews(&decision), [("auth".to_owned(), "auth-tip".to_owned())]);
  // before the start
  let start = decision.effects.iter().position(|effect| matches!(effect, PlannedEffect::StartRobot { .. }));
  let push = decision.effects.iter().position(|effect| matches!(effect, PlannedEffect::PushReview { .. }));
  assert!(push < start, "{:?}", decision.effects);
  assert_eq!(push_reviews(&stacked.decide(&land(DRY_RUN))), []);

  // its own Safe Push and Request Review… with others than the mark records: the draft is taken, its record written
  let lone = World {
    chain: vec![("login", Some(UNPUSHED), false, false)],
    pull_requests: PullRequestsView {
      shown_reviews: [marked("login", &["alice"])].into(),
      ..listed(&[])
    },
    ..world()
  };
  let recorded = |decision: &LandDecision| {
    decision.effects.iter().find_map(|effect| match effect {
      PlannedEffect::RecordShown { number, reviewers, .. } => Some((*number, reviewers.clone())),
      _ => None,
    })
  };
  let decision = lone.decide(&show(&["bob"]));
  assert_eq!(push_reviews(&decision), [("login".to_owned(), "login-tip".to_owned())]);
  assert_eq!(recorded(&decision), Some((12, vec!["bob".to_owned()])));
  assert_eq!(recorded(&lone.decide(&show(&["Alice"]))), None);
  // its plain Safe Push moves the head of its mark
  assert_eq!(push_reviews(&lone.decide(&land(SAFE_PUSH))), [("login".to_owned(), "login-tip".to_owned())]);
}

/// Safe Push When Approved: while the approvals are missing or Patronus can't judge them, the start pushes, opens the
/// pull request (or takes the open one) and marks it instead of a robot; approved, it starts now; a Dry Run ignores it.
/// The opt-in names the missing groups the user didn't name for "Always for"
#[test]
fn a_safe_push_when_approved_marks_the_pull_request_until_patronus_says_approved() {
  let when = |scope| Land {
    when_approved: Some(scope),
    ..land(SAFE_PUSH)
  };
  let missing = World {
    readiness: Some(readiness(missing_approvals("Air", None))),
    ..world()
  };
  let opens = missing.decide(&when(ArmScope::Own));
  assert_eq!(codes(&opens), Vec::<String>::new(), "missing approvals refuse no arm");
  assert_eq!(
    opens.effects,
    vec![
      PlannedEffect::Push {
        branches: vec!["auth".to_string(), "login".to_string()],
        force: false,
      },
      PlannedEffect::CreatePullRequest { base: None },
      PlannedEffect::ArmPullRequest {
        number: None,
        scope: ArmScope::Own,
        always_for: None,
      },
    ]
  );
  // the opt-in of another team's approval: "Always for" names the missing groups the user didn't name, after theirs
  let always = |world: &World| match world.decide(&when(ArmScope::Any)).effects.last() {
    Some(PlannedEffect::ArmPullRequest { always_for, .. }) => always_for.clone(),
    other => panic!("no mark: {other:?}"),
  };
  assert_eq!(
    always(&missing),
    Some(AlwaysFor {
      groups: vec!["Air".to_string()],
      value: "Air".to_string()
    })
  );
  let ijpl = World {
    auto_groups: vec!["IJPL".to_string()],
    ..missing.clone()
  };
  assert_eq!(
    always(&ijpl),
    Some(AlwaysFor {
      groups: vec!["Air".to_string()],
      value: "IJPL, Air".to_string()
    })
  );
  let named = World {
    auto_groups: vec!["air".to_string()],
    ..missing.clone()
  };
  assert_eq!(always(&named), None, "named already, in any case");
  // the open pull request is taken and marked
  let open = World {
    pull_requests: listed(&[("login", pull_request("login", 7))]),
    readiness: Some(readiness(ReviewReadiness::Unknown {
      reason: UnknownReadinessReason::ApprovalsNotEvaluated,
    })),
    chain: vec![("auth", Some(ON_REMOTE), false, false), ("login", Some(ON_REMOTE), false, false)],
    ..world()
  };
  let marks = open.decide(&when(ArmScope::Any));
  assert_eq!(
    marks.confirmations,
    vec![Confirmation::LandsMoreThanRow { count: 1 }],
    "the approvals are judged at the start the approval makes"
  );
  assert_eq!(
    (marks.pull_request, marks.effects),
    (
      Some(7),
      vec![PlannedEffect::ArmPullRequest {
        number: Some(7),
        scope: ArmScope::Any,
        always_for: None,
      }]
    )
  );
  // approved: the robot starts now, from its comment
  let approved = World {
    readiness: Some(readiness(ReviewReadiness::NotRequired)),
    ..open
  };
  assert_eq!(start_route(&approved.decide(&when(ArmScope::Own))), Some(&StartRoute::Comment { number: 7 }));
  // a Dry Run marks nothing
  let mut dry_run = when(ArmScope::Own);
  dry_run.mode = DRY_RUN;
  assert!(start_route(&missing.decide(&dry_run)).is_some());
}

/// The start of an armed Safe Push by its approval pushes no remote branch that is only on an older baseline: the push
/// would dismiss the approval it starts on; new commits the remote lacks still go, which the armed start leaves to the
/// user
#[test]
fn the_start_by_an_approval_pushes_no_branch_for_an_older_baseline_alone() {
  let older = RemoteBranch { older_base: true, ..ON_REMOTE };
  let rebuilt = World {
    pull_requests: listed(&[("login", pull_request("login", 7))]),
    chain: vec![("auth", Some(ON_REMOTE), false, false), ("login", Some(older), false, false)],
    ..world()
  };
  let pushes = |decision: &LandDecision| decision.effects.iter().any(|effect| matches!(effect, PlannedEffect::Push { .. }));
  assert!(pushes(&rebuilt.decide(&land(SAFE_PUSH))), "a click tests it on the current baseline");
  let by_approval = Land {
    by_approval: true,
    ..land(SAFE_PUSH)
  };
  assert!(!pushes(&rebuilt.decide(&by_approval)));
  let ahead = World {
    chain: vec![("auth", Some(ON_REMOTE), false, false), ("login", Some(UNPUSHED), false, false)],
    ..rebuilt
  };
  assert!(pushes(&ahead.decide(&by_approval)), "new commits still go");
}

/// A plain Safe Push marks the pull request by itself where every missing group is one the user named, takes the open
/// one, and starts now once it is marked already or an approval of its head is new since the last Safe Push
#[test]
fn a_safe_push_marks_the_pull_request_by_itself_for_the_groups_the_user_named() {
  let air = World {
    readiness: Some(readiness(missing_approvals("Air", None))),
    auto_groups: vec!["Air".to_string()],
    ..world()
  };
  let arms = air.decide(&land(SAFE_PUSH));
  assert_eq!(
    arms.effects.last(),
    Some(&PlannedEffect::ArmPullRequest {
      number: None,
      scope: ArmScope::Own,
      always_for: None,
    })
  );
  assert_eq!(codes(&arms), Vec::<String>::new());
  // another group: refused as before
  let other = World {
    auto_groups: vec!["IJPL".to_string()],
    ..air.clone()
  };
  assert_eq!(codes(&other.decide(&land(SAFE_PUSH))), ["approvalsMissing"]);
  // marked already: the press starts now from its comment, Patronus judges it
  let mut marked = pull_request("login", 7);
  marked.armed = Some(ArmScope::Own);
  let on_remote = vec![("auth", Some(ON_REMOTE), false, false), ("login", Some(ON_REMOTE), false, false)];
  let started = World {
    pull_requests: listed(&[("login", marked)]),
    chain: on_remote.clone(),
    readiness: Some(readiness(ReviewReadiness::Unknown {
      reason: UnknownReadinessReason::ApprovalsNotEvaluated,
    })),
    ..air.clone()
  };
  assert_eq!(
    start_route(&started.decide(&land(SAFE_PUSH))),
    Some(&StartRoute::Comment { number: 7 }),
    "marked already: the press starts now"
  );
  // a start without approvals never marks
  let mut without = land(SAFE_PUSH);
  without.without_approvals = true;
  assert!(!air.decide(&without).effects.iter().any(|effect| matches!(effect, PlannedEffect::ArmPullRequest { .. })));
}
