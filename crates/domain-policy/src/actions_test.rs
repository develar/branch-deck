use crate::actions::{
  BranchFacts, Children, Problems, RequiredCheckState, RobotFacts, Row, StackFacts, StackShape, branch_actions, on_cached_frame, robot_actions, stack_actions, start_actions,
};
use crate::land::{merges_on_github, patronus_lands};
use crate::landing_route::{GitHubFacts, RouteFacts, TargetRules, route};
use crate::next_step::{Listing, PatronusAnswer, PatronusStanding};
use crate::next_step_test::landed_by_oauth;
use crate::pull_request::github_repository_known;
use domain_types::actions::{ActionBlocker, ActionId, ActionState, Availability, NothingBeyond};
use domain_types::fixtures::{pull_request, remote_status, robot, robot_of};
use domain_types::landing_route::{LandingRemote, LandingRoute, LocalGitHub};
use domain_types::next_step::{NextStep, StepBlocker, StepFact, StepKind, StepRetarget, StepRow, WithoutReview};
use domain_types::patronus::{MissingReviewGroup, PatronusAvailability, PatronusPushMode, PatronusRobotStatus};
use domain_types::pull_request::{PullRequest, PullRequestAvailability, PullRequestBase, PullRequestState, PullRequestView, ShownReview, ShownState, ViewerPermission};
use domain_types::reason::Reason;
use domain_types::repository_view::{HoldKind, HoldView, RestartAction, RobotRestart};
use domain_types::session::{BranchStatus, ChildrenPush, Fact, FactState, Parked, PullRequestsView, RobotsHead, RobotsView, StackBranchAlong};
use domain_types::stack::{StackBranchState, StackFix, StackProblem, StackProblemView};
use domain_types::{PushAction, RemoteStatusUpdate};
use pretty_assertions::assert_eq;

use ActionId::{
  AddIssueReference, AddNeed, AmendChanges, CancelAutoMerge, CancelRobot, CancelShownReview, CancelStart, CheckApprovals, CloseShownReview, CloseStackPullRequest,
  CopyRobotFullPrompt, CopyRobotPrompt, CreatePullRequest, DryRun, ForgetStart, MarkShownReview, MergePullRequest, MoveTo, OpenPullRequest, OpenRobot, OpenRobotPullRequest,
  OpenUnknownStart, Park, Push, PushAndRestartRobot, PushToBaseline, PushWithChildren, RemoveNeed, Rename, RequestReview, RequestShownReview, RestartRobot, RetargetPullRequest,
  ReviewChanges, SafePush, SafePushMainLine, SafePushRequestReview, SafePushWithProfile, SafePushWithoutReview, SquashFixups, StackOn, StartRobotInAir, TakeOut, Unapply, Ungroup,
  Unpark, Unstack,
};

/// The actions as the table reads them: the id and why it can't run, `None` when it can
fn table(actions: &[ActionState]) -> Vec<(ActionId, Option<ActionBlocker>)> {
  actions
    .iter()
    .map(|action| {
      let reason = match &action.availability {
        Availability::Enabled => None,
        Availability::Disabled { reason } => Some(reason.clone()),
        operation => panic!("no operation runs, yet {:?} is {operation:?}", action.id),
      };
      (action.id, reason)
    })
    .collect()
}

/// The reason of `id` in `actions`; panics when the action is not offered
fn reason_of(actions: &[ActionState], id: ActionId) -> Option<ActionBlocker> {
  table(actions).into_iter().find(|(it, _)| *it == id).unwrap_or_else(|| panic!("{id:?} is not offered")).1
}

fn ids(actions: &[ActionState]) -> Vec<ActionId> {
  actions.iter().map(|action| action.id).collect()
}

/// Row 11 of the next step: "Safe Push", nothing against either start
fn ready_step() -> NextStep {
  NextStep {
    row: StepRow::Eleven,
    kind: StepKind::SafePush,
    wait: false,
    safe_push: None,
    dry_run: None,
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

fn row(name: &str) -> Row<'_> {
  Row {
    name,
    syncing: false,
    status: BranchStatus::Unchanged,
    blocked_by: None,
    sync_failed: false,
    problem: None,
    commit_count: 2,
    parked: None,
    needs: &[],
    declared_parent: None,
    children: &[],
    all_referenced: false,
    // a fixup of the plan of the table folds into one of its commits
    has_fixups: true,
    // a move back of its commits moves something
    ungroups: true,
  }
}

fn remote(action: PushAction) -> RemoteStatusUpdate {
  RemoteStatusUpdate { action, ..remote_status("auth") }
}

/// A pushed branch with work for the remote, on Space and on GitHub, without a pull request
fn facts<'a>(step: &'a NextStep, remote: &'a RemoteStatusUpdate) -> BranchFacts<'a> {
  BranchFacts {
    row: row("auth"),
    patronus: PatronusAnswer::Answers { failure: None },
    step,
    hold: None,
    hold_landed: false,
    remote: Some(remote),
    children: None,
    pull_request: None,
    open_pull_request: None,
    listing: Listing::Listed,
    first_push: None,
    links_stack: false,
    repository: true,
    push_route: false,
    merge_route: false,
    cached: false,
    lands: &[],
    shown: None,
  }
}

const REWRITES: [ActionId; 8] = [Rename, MoveTo, StackOn, Ungroup, AmendChanges, AddIssueReference, SquashFixups, Unapply];

/// A branch ready to land offers every start, its push, the review, the mark of its review after landing, Create Pull
/// Request…, the rewrites, Add Need… and the park, all enabled, and Request Review… disabled without an open pull request; off Patronus no start of Patronus,
/// before its answer each start waits for what its step waits for
#[test]
fn a_ready_branch_offers_every_action_enabled_and_off_space_no_start_of_patronus() {
  let step = ready_step();
  let status = remote(PushAction::Push);
  let enabled = |ids: &[ActionId]| ids.iter().map(|id| (*id, None)).collect::<Vec<_>>();
  // Request Review… in its place, disabled while GitHub lists no open pull request of the branch
  let mut ready = enabled(&[
    SafePush,
    SafePushWithProfile,
    DryRun,
    CheckApprovals,
    SafePushRequestReview,
    Push,
    ReviewChanges,
    MarkShownReview,
    CreatePullRequest,
    Rename,
    MoveTo,
    StackOn,
    Ungroup,
    AmendChanges,
    AddIssueReference,
    SquashFixups,
    Unapply,
    AddNeed,
    Park,
  ]);
  ready.insert(7, (RequestReview, Some(ActionBlocker::NoOpenPullRequest { unlisted: None })));
  assert_eq!(table(&branch_actions(&facts(&step, &status))), ready);
  let off_space = BranchFacts {
    patronus: PatronusAnswer::NotPatronus,
    ..facts(&step, &status)
  };
  assert_eq!(
    ids(&branch_actions(&off_space)),
    [
      Push,
      ReviewChanges,
      RequestReview,
      CreatePullRequest,
      Rename,
      MoveTo,
      StackOn,
      Ungroup,
      AmendChanges,
      AddIssueReference,
      SquashFixups,
      Unapply,
      AddNeed,
      Park
    ]
  );
  let pending = NextStep {
    row: StepRow::Zero,
    kind: StepKind::Pending { fact: StepFact::Patronus },
    safe_push: Some(StepBlocker::Step),
    dry_run: Some(StepBlocker::Step),
    ..ready_step()
  };
  let waiting = branch_actions(&BranchFacts {
    patronus: PatronusAnswer::Pending,
    ..facts(&pending, &status)
  });
  let step_blocker = Some(ActionBlocker::Step { blocker: StepBlocker::Step });
  assert_eq!(
    table(&waiting)[..4],
    [
      (SafePush, step_blocker.clone()),
      (SafePushWithProfile, step_blocker.clone()),
      (DryRun, step_blocker),
      (CheckApprovals, None)
    ]
  );
}

/// Squash Fixups only of a branch a fixup of the plan of the table folds into: none of one whose fixups have no target
/// in it, nor of one without fixups; the place of every other action stays
#[test]
fn squash_fixups_is_offered_only_where_a_fixup_folds_into_the_branch() {
  offered_only_by(SquashFixups, |row| Row { has_fixups: false, ..row });
}

/// `id` is offered of a ready branch, and not of one whose row `without` changes; the place of every other action stays
fn offered_only_by(id: ActionId, without: fn(Row<'_>) -> Row<'_>) {
  let step = ready_step();
  let status = remote(PushAction::Push);
  let with = ids(&branch_actions(&facts(&step, &status)));
  let lacking = ids(&branch_actions(&BranchFacts {
    row: without(row("auth")),
    ..facts(&step, &status)
  }));
  assert!(with.contains(&id));
  assert_eq!(lacking, with.into_iter().filter(|it| *it != id).collect::<Vec<_>>());
}

/// Ungroup only of a branch a move back of whose commits moves something: none of an issue branch, nor of one whose
/// commits are where their keys group them; the place of every other action stays
#[test]
fn ungroup_is_offered_only_where_a_move_back_moves_something() {
  offered_only_by(Ungroup, |row| Row { ungroups: false, ..row });
}

fn held(kind: HoldKind) -> Reason {
  Reason::Held {
    branch: "auth".to_string(),
    hold: HoldView {
      kind,
      by: robot_of("auth", "r1"),
      carried: None,
      started_by: None,
    },
    mode: PatronusPushMode::RebaseAutosquash,
    target: "master".to_string(),
  }
}

/// The push waits for what its button reads, in this order: parked, blocked, failed, no commits, held, a sync that
/// rebuilds the branch, nothing to push
#[test]
fn the_push_waits_for_parked_blocked_failed_held_a_rebuild_and_nothing_to_push_in_this_order() {
  let step = ready_step();
  let up_to_date = remote(PushAction::UpToDate);
  let base = || facts(&step, &up_to_date);
  let parked = Parked {
    note: String::new(),
    with: Some("core".to_string()),
  };
  let parked_reason = Reason::Parked {
    branch: "auth".to_string(),
    with: Some("core".to_string()),
    note: String::new(),
  };
  let blocked = Row {
    status: BranchStatus::Blocked,
    blocked_by: Some("core"),
    ..row("auth")
  };
  let own = held(HoldKind::Own);
  // only rebuilt on a newer baseline: up to date by content, but Push Rebased Branch goes
  let older_base = RemoteStatusUpdate {
    older_base: true,
    fast_forward: false,
    ..up_to_date.clone()
  };
  let cases: Vec<(&str, BranchFacts<'_>, Option<ActionBlocker>)> = vec![
    ("up to date", base(), Some(ActionBlocker::UpToDate)),
    (
      "up to date on an older baseline",
      BranchFacts {
        remote: Some(&older_base),
        ..base()
      },
      None,
    ),
    (
      "held on an older baseline",
      BranchFacts {
        remote: Some(&older_base),
        hold: Some(&own),
        ..base()
      },
      Some(ActionBlocker::Rule { reason: own.clone() }),
    ),
    (
      "the sync rebuilds it",
      BranchFacts {
        row: Row { syncing: true, ..row("auth") },
        ..base()
      },
      Some(ActionBlocker::Syncing),
    ),
    (
      "held",
      BranchFacts {
        row: Row { syncing: true, ..row("auth") },
        hold: Some(&own),
        ..base()
      },
      Some(ActionBlocker::Rule { reason: own.clone() }),
    ),
    (
      "no commits",
      BranchFacts {
        row: Row { commit_count: 0, ..row("auth") },
        hold: Some(&own),
        ..base()
      },
      Some(ActionBlocker::NoCommits),
    ),
    (
      "failed to sync",
      BranchFacts {
        row: Row { sync_failed: true, ..row("auth") },
        hold: Some(&own),
        ..base()
      },
      Some(ActionBlocker::SyncFailed { problem: None }),
    ),
    (
      "blocked",
      BranchFacts {
        row: Row { sync_failed: true, ..blocked },
        ..base()
      },
      Some(ActionBlocker::Rule {
        reason: Reason::Blocked {
          branch: "auth".to_string(),
          by: Some("core".to_string()),
        },
      }),
    ),
    (
      "parked with its parent",
      BranchFacts {
        row: Row { parked: Some(&parked), ..blocked },
        ..base()
      },
      Some(ActionBlocker::Rule { reason: parked_reason }),
    ),
  ];
  for (case, facts, expected) in cases {
    assert_eq!(reason_of(&branch_actions(&facts), Push), expected, "{case}");
  }
  let created = BranchFacts { remote: None, ..base() };
  assert_eq!(reason_of(&branch_actions(&created), Push), None, "no remote status yet: the push creates the branch");
}

/// Pick Remote Commits is offered only while the remote has commits the branch lacks, enabled unless the branch is
/// parked, blocked or held; a sync that rebuilds it holds the pick back no more than another rewrite
#[test]
fn pick_remote_commits_is_offered_while_the_remote_has_commits_the_branch_lacks() {
  let step = ready_step();
  let pushed = remote(PushAction::Push);
  assert!(!ids(&branch_actions(&facts(&step, &pushed))).contains(&ActionId::PickRemoteCommits), "nothing to take in");
  let theirs = RemoteStatusUpdate {
    commits_behind: 1,
    others_behind: 1,
    ..remote(PushAction::Force { drops: true, replaces: false })
  };
  let base = || facts(&step, &theirs);
  let own = held(HoldKind::Own);
  let cases: Vec<(&str, BranchFacts<'_>, Option<ActionBlocker>)> = vec![
    ("ready", base(), None),
    (
      "the sync rebuilds it",
      BranchFacts {
        row: Row { syncing: true, ..row("auth") },
        ..base()
      },
      None,
    ),
    ("held", BranchFacts { hold: Some(&own), ..base() }, Some(ActionBlocker::Rule { reason: own.clone() })),
  ];
  for (case, facts, expected) in cases {
    assert_eq!(reason_of(&branch_actions(&facts), ActionId::PickRemoteCommits), expected, "{case}");
  }
}

fn problem(fixes: Vec<StackFix>) -> StackProblemView {
  StackProblemView {
    problem: StackProblem::Cycle(vec!["auth".to_string(), "core".to_string()]),
    label: "stack cycle".to_string(),
    reason: "auth is in a stack cycle".to_string(),
    message: String::new(),
    commits: Vec::new(),
    fixes,
  }
}

/// A rewrite needs commits and no error of the last sync, and no sync holds it back (the session admits it at once, C14);
/// the fixes of a stack problem run while the problem blocks the rest; Add Issue Reference says when every commit has
/// one; Unstack only of a stacked branch or where a fix offers it, Take Out of Stack only of a branch others are stacked on
#[test]
fn a_rewrite_needs_commits_and_no_error_of_the_sync_never_a_sync_and_the_fixes_of_a_stack_problem_run_while_it_blocks_the_rest() {
  let step = ready_step();
  let status = remote(PushAction::Push);
  let cycle = problem(vec![StackFix::StackOn("main".to_string()), StackFix::Unstack]);
  let failed = BranchFacts {
    row: Row {
      status: BranchStatus::Error,
      sync_failed: true,
      problem: Some(&cycle),
      ..row("auth")
    },
    ..facts(&step, &status)
  };
  let actions = branch_actions(&failed);
  let failure = Some(ActionBlocker::SyncFailed {
    problem: Some("auth is in a stack cycle".to_string()),
  });
  for id in [Rename, MoveTo, Ungroup, AmendChanges, AddIssueReference, SquashFixups, Unapply] {
    assert_eq!(reason_of(&actions, id), failure, "{id:?}");
  }
  assert_eq!((reason_of(&actions, StackOn), reason_of(&actions, Unstack)), (None, None), "the fixes of the problem run");
  let rebuilt = branch_actions(&BranchFacts {
    row: Row {
      syncing: true,
      status: BranchStatus::Error,
      sync_failed: true,
      problem: Some(&cycle),
      ..row("auth")
    },
    ..facts(&step, &status)
  });
  assert_eq!((reason_of(&rebuilt, StackOn), reason_of(&rebuilt, Rename)), (None, failure));

  let syncing = branch_actions(&BranchFacts {
    row: Row { syncing: true, ..row("auth") },
    ..facts(&step, &status)
  });
  for id in REWRITES {
    assert_eq!(reason_of(&syncing, id), None, "{id:?} goes to the session during the sync that rebuilds the branch");
  }
  assert_eq!(reason_of(&syncing, Push), Some(ActionBlocker::Syncing), "the push waits for the build");
  let empty = branch_actions(&BranchFacts {
    row: Row { commit_count: 0, ..row("auth") },
    ..facts(&step, &status)
  });
  assert_eq!(reason_of(&empty, AmendChanges), Some(ActionBlocker::NoCommits));
  let referenced = branch_actions(&BranchFacts {
    row: Row {
      all_referenced: true,
      declared_parent: Some("core"),
      ..row("auth")
    },
    ..facts(&step, &status)
  });
  assert_eq!(reason_of(&referenced, AddIssueReference), Some(ActionBlocker::AllReferenced));
  assert_eq!(reason_of(&referenced, Unstack), None, "a stacked branch unstacks");
  assert!(!ids(&branch_actions(&facts(&step, &status))).contains(&Unstack), "a root has nothing to unstack from");
  assert!(!ids(&referenced).contains(&TakeOut), "of a leaf Take Out would be Unstack: one action");
  let children = ["oauth".to_string()];
  let root = branch_actions(&BranchFacts {
    row: Row {
      children: &children,
      ..row("auth")
    },
    ..facts(&step, &status)
  });
  assert_eq!(reason_of(&root, TakeOut), None, "a root with branches on it is taken out of its stack");
  assert!(!ids(&root).contains(&Unstack), "a root has nothing to unstack from");
  let middle = branch_actions(&BranchFacts {
    row: Row {
      declared_parent: Some("core"),
      children: &children,
      ..row("auth")
    },
    ..facts(&step, &status)
  });
  assert!(ids(&middle).contains(&Unstack) && ids(&middle).contains(&TakeOut), "a branch in the middle offers both");
  let empty_middle = branch_actions(&BranchFacts {
    row: Row {
      commit_count: 0,
      children: &children,
      ..row("auth")
    },
    ..facts(&step, &status)
  });
  assert_eq!(
    reason_of(&empty_middle, TakeOut),
    reason_of(&empty_middle, StackOn),
    "Take Out is held as every rewrite of the shape"
  );
}

/// A merge conflict is a grouping the copies don't apply in: every rewrite of the original commits runs, a restack onto
/// the branch it needs first of all, and the sync it asks builds the branch again; what reads the build (Unapply, the
/// push, the review) waits for one, as after an error of the sync, which holds back every rewrite
#[test]
fn a_merge_conflict_holds_back_only_what_reads_the_build_and_the_rewrites_of_the_original_commits_run() {
  let step = ready_step();
  let status = remote(PushAction::Push);
  let failed = |status: BranchStatus| Row {
    status,
    sync_failed: true,
    declared_parent: Some("core"),
    ..row("auth")
  };
  let failure = Some(ActionBlocker::SyncFailed { problem: None });
  let originals = [Rename, MoveTo, StackOn, Unstack, Ungroup, AmendChanges, AddIssueReference, SquashFixups];
  let build = [Unapply, Push, ReviewChanges];

  let conflict = branch_actions(&BranchFacts {
    row: failed(BranchStatus::MergeConflict),
    ..facts(&step, &status)
  });
  for id in originals {
    assert_eq!(reason_of(&conflict, id), None, "{id:?} reads the original commits");
  }
  for id in build {
    assert_eq!(reason_of(&conflict, id), failure, "{id:?} reads the build");
  }

  let error = branch_actions(&BranchFacts {
    row: failed(BranchStatus::Error),
    ..facts(&step, &status)
  });
  for id in originals.into_iter().chain(build) {
    assert_eq!(reason_of(&error, id), failure, "{id:?} after an error of the sync");
  }
}

/// Add Need… is a line of a branch that groups commits; Remove Need is offered while the branch declared a need, also
/// without commits, as the store keeps its line
#[test]
fn a_need_is_added_to_a_branch_with_commits_and_removed_while_one_is_declared() {
  let step = ready_step();
  let status = remote(PushAction::Push);
  let plain = branch_actions(&facts(&step, &status));
  assert_eq!((reason_of(&plain, AddNeed), ids(&plain).contains(&RemoveNeed)), (None, false));
  let needs = ["docs".to_string()];
  let without_commits = branch_actions(&BranchFacts {
    row: Row {
      commit_count: 0,
      needs: &needs,
      ..row("auth")
    },
    ..facts(&step, &status)
  });
  assert_eq!(
    (reason_of(&without_commits, AddNeed), reason_of(&without_commits, RemoveNeed)),
    (Some(ActionBlocker::NoCommits), None)
  );
}

/// A park waits for a robot that lands the branch (a merged one landed it: the park goes) and its commits, never for a
/// sync; a parked branch edits its note and unparks, one parked with its parent only unparks the parent
#[test]
fn a_park_waits_for_a_robot_that_lands_the_branch_and_a_parked_branch_unparks() {
  let step = ready_step();
  let status = remote(PushAction::Push);
  let own = held(HoldKind::Own);
  let landed = held(HoldKind::Landed);
  let park = |facts: BranchFacts<'_>| reason_of(&branch_actions(&facts), Park);
  assert_eq!(
    park(BranchFacts {
      hold: Some(&own),
      ..facts(&step, &status)
    }),
    Some(ActionBlocker::ParkHeld { reason: own.clone() })
  );
  assert_eq!(
    park(BranchFacts {
      row: Row { syncing: true, ..row("auth") },
      hold: Some(&landed),
      hold_landed: true,
      ..facts(&step, &status)
    }),
    None
  );
  let note = Parked {
    note: "after the release".to_string(),
    with: None,
  };
  let parked = branch_actions(&BranchFacts {
    row: Row {
      parked: Some(&note),
      ..row("auth")
    },
    ..facts(&step, &status)
  });
  assert_eq!(table(&parked)[table(&parked).len() - 2..], [(Park, None), (Unpark, None)]);
  let with = Parked {
    note: String::new(),
    with: Some("core".to_string()),
  };
  let carried = branch_actions(&BranchFacts {
    row: Row {
      parked: Some(&with),
      syncing: true,
      ..row("auth")
    },
    ..facts(&step, &status)
  });
  assert_eq!(table(&carried).last(), Some(&(Unpark, None)));
  assert!(!ids(&carried).contains(&Park));
}

/// A pull request write pushes first what the remote lacks: Create Pull Request… and Request Review… of a branch and of a
/// whole stack wait for that push while it can't be made, as the engine refuses them by it (an unbuilt branch, a hold);
/// a draft says so first; a push that drops remote commits is the user's decision, which the dialog says at its submit
#[test]
fn a_pull_request_write_waits_for_the_push_it_makes_first_as_the_engine_refuses_it() {
  let step = ready_step();
  let status = remote(PushAction::Push);
  let cant_push = Reason::CantPush {
    branch: "auth".to_string(),
    block: domain_types::stack::BlockReason::Conflict,
  };
  let waits = Some(ActionBlocker::Rule { reason: cant_push.clone() });
  let unbuilt = branch_actions(&BranchFacts {
    first_push: Some(&cant_push),
    ..facts(&step, &status)
  });
  assert_eq!(reason_of(&unbuilt, CreatePullRequest), waits);

  let open = pull_request("auth", 7);
  let ready = view_of(&open, false);
  let requested = branch_actions(&BranchFacts {
    pull_request: Some(&open),
    open_pull_request: Some(&ready),
    first_push: Some(&cant_push),
    ..facts(&step, &status)
  });
  assert_eq!(reason_of(&requested, RequestReview), waits);
  let draft = view_of(&open, true);
  let drafted = branch_actions(&BranchFacts {
    pull_request: Some(&open),
    open_pull_request: Some(&draft),
    first_push: Some(&cant_push),
    ..facts(&step, &status)
  });
  assert_eq!(
    reason_of(&drafted, RequestReview),
    Some(ActionBlocker::Draft { number: 7 }),
    "a draft asks nobody whatever the push"
  );

  let drops = Reason::DropsRemote {
    subject: domain_types::landing::Subject::branch("auth"),
    behind: 2,
  };
  let asks_first = branch_actions(&BranchFacts {
    first_push: Some(&drops),
    ..facts(&step, &status)
  });
  assert_eq!(
    reason_of(&asks_first, CreatePullRequest),
    None,
    "a push that drops remote commits is the user's decision, which the dialog says"
  );

  let stack_held = held(HoldKind::Own);
  let waits = Some(ActionBlocker::Rule { reason: stack_held.clone() });
  let leaf = ready_step();
  let built = || StackShape::Forking {
    not_built: None,
    tip: true,
    main_line: Some(&leaf),
  };
  let stack = stack_actions(&StackFacts {
    first_push: Some(&stack_held),
    ..stack_facts(built(), Some(&step))
  });
  assert_eq!(reason_of(&stack, CreatePullRequest), waits);
  let open_stack_pull_request = pull_request("stack/air", 12);
  let open_stack = view_of(&open_stack_pull_request, false);
  let stack_review = stack_actions(&StackFacts {
    pull_request: Some(&open_stack_pull_request),
    open_pull_request: Some(&open_stack),
    first_push: Some(&stack_held),
    ..stack_facts(built(), Some(&step))
  });
  assert_eq!(reason_of(&stack_review, RequestReview), waits);
}

fn view_of(pull_request: &PullRequest, draft: bool) -> PullRequestView {
  PullRequestView {
    number: pull_request.number,
    base: PullRequestBase::Target,
    draft,
    candidates: Vec::new(),
  }
}

/// The review opens a built branch with commits; Open Pull Request of a branch with one, any state; Request Review… of
/// an open one, waiting for a draft; Create Pull Request… of a branch without a live one on GitHub, waiting for the
/// listing and refused once all of it landed; the retarget the step offers; the profile a start chooses beside the open
/// pull request; the start without review of rows 7 and 11
#[test]
fn the_review_the_pull_request_actions_and_the_rarer_starts_follow_their_facts() {
  let status = remote(PushAction::Push);
  let step = NextStep {
    retarget: Some(StepRetarget {
      number: 7,
      base: "user/virtual/core".to_string(),
      target: "master".to_string(),
    }),
    without_review: Some(WithoutReview {
      blocker: Some(StepBlocker::Syncing),
    }),
    ..ready_step()
  };
  let open = pull_request("auth", 7);
  let draft = view_of(&open, true);
  let actions = branch_actions(&BranchFacts {
    pull_request: Some(&open),
    open_pull_request: Some(&draft),
    ..facts(&step, &status)
  });
  assert_eq!(
    table(&actions)[..12],
    [
      (SafePush, None),
      // a profile the user chooses starts through the API beside the open pull request
      (SafePushWithProfile, None),
      (DryRun, None),
      (CheckApprovals, None),
      (SafePushWithoutReview, Some(ActionBlocker::Step { blocker: StepBlocker::Syncing })),
      // its review after landing follows the one of its pull request: the start goes through its comment
      (SafePushRequestReview, None),
      (Push, None),
      (ReviewChanges, None),
      (OpenPullRequest, None),
      (RequestReview, Some(ActionBlocker::Draft { number: 7 })),
      (MarkShownReview, None),
      (RetargetPullRequest, None),
    ]
  );
  assert!(!ids(&actions).contains(&CreatePullRequest), "a branch with an open pull request gets no second one");

  let ready = ready_step();
  let create = |facts: BranchFacts<'_>| {
    table(&branch_actions(&facts))
      .into_iter()
      .find(|(id, _)| *id == CreatePullRequest)
      .map(|(_, reason)| reason)
  };
  let closed = PullRequest {
    state: PullRequestState::Closed,
    ..pull_request("auth", 3)
  };
  assert_eq!(
    create(BranchFacts {
      pull_request: Some(&closed),
      ..facts(&ready, &status)
    }),
    Some(None),
    "beside a closed one"
  );
  assert_eq!(
    create(BranchFacts {
      listing: Listing::Loading,
      ..facts(&ready, &status)
    }),
    Some(Some(ActionBlocker::Pending { fact: StepFact::PullRequests }))
  );
  let landed = NextStep {
    landed: Some(landed_by_oauth()),
    ..ready_step()
  };
  assert_eq!(create(facts(&landed, &status)), Some(Some(ActionBlocker::Landed { landed: landed_by_oauth() })));
  // a merged one: Open in its place while it landed the branch; beside it where it did not (a follow-up, or merged into
  // a parent's branch), as `creation_blocker` decides it
  let merged = PullRequest {
    state: PullRequestState::Merged,
    ..pull_request("auth", 3)
  };
  assert_eq!(
    create(BranchFacts {
      pull_request: Some(&merged),
      ..facts(&landed, &status)
    }),
    None,
    "a merged one that landed it"
  );
  assert_eq!(
    create(BranchFacts {
      pull_request: Some(&merged),
      ..facts(&ready, &status)
    }),
    Some(None),
    "a merged one that did not land it"
  );
  assert_eq!(
    create(BranchFacts {
      repository: false,
      ..facts(&ready, &status)
    }),
    None,
    "without the GitHub repository of the branches"
  );

  let review = |row: Row<'static>| reason_of(&branch_actions(&BranchFacts { row, ..facts(&ready, &status) }), ReviewChanges);
  assert_eq!(review(Row { commit_count: 0, ..row("auth") }), Some(ActionBlocker::NoCommits));
  assert_eq!(review(Row { sync_failed: true, ..row("auth") }), Some(ActionBlocker::SyncFailed { problem: None }));
}

fn children(push: &ChildrenPush) -> Children<'_> {
  Children {
    push,
    statuses_pending: false,
    landed: None,
  }
}

/// Push with Children pushes what Rust orders while it pushes more than the branch; else it says what it lacks: the
/// children that ask first, only the branch's own commits, landed whole, the stack branch that stays, all on the remote;
/// parked and a running Safe Push refuse it, a merged one leaves the children to push; a running sync's statuses are to
/// come
#[test]
fn push_with_children_pushes_more_than_the_branch_or_says_what_it_lacks() {
  let step = ready_step();
  let status = remote(PushAction::UpToDate);
  let own = held(HoldKind::Own);
  let landed = held(HoldKind::Landed);
  let with = |push| BranchFacts {
    children: Some(children(push)),
    ..facts(&step, &status)
  };
  let reason = |facts: BranchFacts<'_>| reason_of(&branch_actions(&facts), PushWithChildren);
  let offers = ChildrenPush {
    offers: true,
    ..ChildrenPush::default()
  };
  assert_eq!(reason(with(&offers)), None);
  assert_eq!(
    reason(BranchFacts {
      hold: Some(&own),
      ..with(&offers)
    }),
    Some(ActionBlocker::Rule { reason: own.clone() })
  );
  assert_eq!(
    reason(BranchFacts {
      hold: Some(&landed),
      hold_landed: true,
      ..with(&offers)
    }),
    None
  );
  let nothing = |why: NothingBeyond| Some(ActionBlocker::NothingBeyond { why });
  let ask_first = ChildrenPush {
    ask_first: vec!["login".to_string()],
    order: Some(vec!["auth".to_string()]),
    ..ChildrenPush::default()
  };
  assert_eq!(reason(with(&ask_first)), nothing(NothingBeyond::AskFirst { names: vec!["login".to_string()] }));
  let only = ChildrenPush {
    order: Some(vec!["auth".to_string()]),
    ..ChildrenPush::default()
  };
  assert_eq!(reason(with(&only)), nothing(NothingBeyond::OnlyBranch));
  let on_remote = ChildrenPush {
    order: Some(Vec::new()),
    ..ChildrenPush::default()
  };
  assert_eq!(reason(with(&on_remote)), nothing(NothingBeyond::OnRemote));
  let unpublished = ChildrenPush {
    stack_branch: Some(StackBranchAlong::Unpublished),
    ..on_remote.clone()
  };
  assert_eq!(
    reason(with(&unpublished)),
    nothing(NothingBeyond::StackBranch {
      along: StackBranchAlong::Unpublished
    })
  );
  let landed_whole = NothingBeyond::Landed {
    by: vec![robot_of("oauth", "r9")],
    own: false,
    target: "master".to_string(),
  };
  let landed_children = || BranchFacts {
    children: Some(Children {
      landed: Some(landed_whole.clone()),
      ..children(&on_remote)
    }),
    ..facts(&step, &status)
  };
  assert_eq!(reason_of(&branch_actions(&landed_children()), PushWithChildren), nothing(landed_whole.clone()));
  let pending = BranchFacts {
    children: Some(Children {
      statuses_pending: true,
      ..children(&on_remote)
    }),
    ..facts(&step, &status)
  };
  assert_eq!(reason_of(&branch_actions(&pending), PushWithChildren), Some(ActionBlocker::Syncing));
  let note = Parked { note: String::new(), with: None };
  let parked = BranchFacts {
    row: Row {
      parked: Some(&note),
      ..row("auth")
    },
    ..landed_children()
  };
  assert!(matches!(
    reason_of(&branch_actions(&parked), PushWithChildren),
    Some(ActionBlocker::Rule { reason: Reason::Parked { .. } })
  ));
}

fn stack_facts<'a>(shape: StackShape<'a>, step: Option<&'a NextStep>) -> StackFacts<'a> {
  StackFacts {
    remote_drops: 0,
    root: "air",
    patronus: PatronusAnswer::Answers { failure: None },
    shape,
    step,
    pull_request: None,
    open_pull_request: None,
    listing: Listing::Listed,
    first_push: None,
    repository: true,
    landed: None,
    root_landed: None,
    push_route: false,
    merge_route: false,
    cached: false,
  }
}

/// The whole stack starts as its step says; while the sync didn't build its stack branch it lands in pieces (the Safe
/// Push of its main line) and neither its pull request nor its review can be made; a chain reviews its last branch
/// from the root, a stack of one branch has no whole review; the pull request of the stack opens while it is not closed,
/// and closes while it is open and no longer matches the stack (the stack no longer forks, or a landing took its root);
/// none is created while its root landed
#[test]
fn the_whole_stack_starts_as_its_step_says_and_lands_in_pieces_while_its_stack_branch_is_not_built() {
  let step = ready_step();
  let leaf = NextStep {
    safe_push: Some(StepBlocker::Syncing),
    ..ready_step()
  };
  let not_built = Reason::StackNotBuilt {
    root: "air".to_string(),
    state: StackBranchState::Blocked,
    blocked_by: Some("deploy".to_string()),
    conflict: None,
    error: None,
  };
  let forking = StackShape::Forking {
    not_built: Some(&not_built),
    tip: false,
    main_line: Some(&leaf),
  };
  let rule = Some(ActionBlocker::Rule { reason: not_built.clone() });
  assert_eq!(
    table(&stack_actions(&stack_facts(forking, Some(&step)))),
    [
      (SafePush, None),
      (SafePushWithProfile, None),
      (DryRun, None),
      (CheckApprovals, None),
      (ReviewChanges, rule.clone()),
      (RequestReview, Some(ActionBlocker::NoOpenPullRequest { unlisted: None })),
      (CreatePullRequest, rule),
      (SafePushMainLine, Some(ActionBlocker::Step { blocker: StepBlocker::Syncing })),
    ]
  );
  let built = StackShape::Forking {
    not_built: None,
    tip: true,
    main_line: Some(&leaf),
  };
  let merged = PullRequest {
    state: PullRequestState::Merged,
    ..pull_request("stack/air", 12)
  };
  let open = view_of(&merged, false);
  let with_pull_request = StackFacts {
    pull_request: Some(&merged),
    open_pull_request: Some(&open),
    patronus: PatronusAnswer::NotPatronus,
    ..stack_facts(built, Some(&step))
  };
  // a merged one that did not land the stack (its step says nothing landed it) lets a new one repeat it beside it
  assert_eq!(
    table(&stack_actions(&with_pull_request)),
    [(ReviewChanges, None), (OpenPullRequest, None), (RequestReview, None), (CreatePullRequest, None)]
  );
  // an open one that matches the stack (it forks, its stack branch built, nothing landed its root) is not closed
  let open_pull_request = pull_request("stack/air", 12);
  let open_view = view_of(&open_pull_request, false);
  let with_open_pull_request = StackFacts {
    pull_request: Some(&open_pull_request),
    open_pull_request: Some(&open_view),
    ..with_pull_request
  };
  assert_eq!(
    table(&stack_actions(&with_open_pull_request)),
    [(ReviewChanges, None), (OpenPullRequest, None), (RequestReview, None)]
  );
  // a landing took its root (a Safe Push of a piece), or the stack no longer forks: it no longer matches, and closes
  let landed = landed_by_oauth();
  let root_landed = StackFacts {
    root_landed: Some(&landed),
    ..with_open_pull_request.clone()
  };
  assert_eq!(
    table(&stack_actions(&root_landed)),
    [(ReviewChanges, None), (OpenPullRequest, None), (RequestReview, None), (CloseStackPullRequest, None)]
  );
  let no_longer_forks = StackFacts {
    shape: StackShape::Chain { length: 1, review: None },
    ..with_open_pull_request
  };
  assert_eq!(
    table(&stack_actions(&no_longer_forks)),
    [(OpenPullRequest, None), (RequestReview, None), (CloseStackPullRequest, None)]
  );
  let landed_stack = StackFacts {
    landed: Some(&landed),
    ..stack_facts(built, None)
  };
  assert_eq!(
    reason_of(&stack_actions(&landed_stack), CreatePullRequest),
    Some(ActionBlocker::Landed { landed: landed.clone() })
  );
  // GitHub has not listed the pull requests yet: the pull request of its stack branch may exist, none is created
  let listing = StackFacts {
    listing: Listing::Loading,
    ..stack_facts(built, None)
  };
  assert_eq!(
    table(&stack_actions(&listing))[1..],
    [
      (RequestReview, Some(ActionBlocker::Pending { fact: StepFact::PullRequests })),
      (CreatePullRequest, Some(ActionBlocker::Pending { fact: StepFact::PullRequests }))
    ]
  );
  // its root landed: a new pull request of it would show a stack that is no more from its start
  let root_landed_stack = StackFacts {
    root_landed: Some(&landed),
    ..stack_facts(built, None)
  };
  assert_eq!(
    reason_of(&stack_actions(&root_landed_stack), CreatePullRequest),
    Some(ActionBlocker::Landed { landed: landed.clone() })
  );
  let unsynced = StackShape::Forking {
    not_built: None,
    tip: false,
    main_line: None,
  };
  assert!(matches!(
    reason_of(&stack_actions(&stack_facts(unsynced, None)), ReviewChanges),
    Some(ActionBlocker::Rule {
      reason: Reason::StackNotBuilt {
        state: StackBranchState::Built,
        ..
      }
    })
  ));
  let blocked = ActionBlocker::NoCommits;
  let chain = StackShape::Chain {
    length: 2,
    review: Some(&blocked),
  };
  let of_chain = stack_actions(&stack_facts(chain, Some(&leaf)));
  // the robot of a chain starts from its last branch, whose pull request is that branch's
  assert_eq!(ids(&of_chain), [SafePush, SafePushWithProfile, DryRun, CheckApprovals, ReviewChanges]);
  assert_eq!(reason_of(&of_chain, ReviewChanges), Some(blocked.clone()));
  let lone = StackShape::Chain { length: 1, review: None };
  assert!(!ids(&stack_actions(&stack_facts(lone, None))).contains(&ReviewChanges));
}

/// Whose menu an action is of
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ActionOwner {
  /// Of a branch and of a whole stack
  Both,
  /// Of a branch, with why a whole stack can't have it
  Branch(&'static str),
  /// Of a whole stack alone
  Stack,
  /// Of another subject: a robot, a kept branch, a pull request to review, a start
  Other,
}

/// Whose the action `id` is: a whole stack has every action of a branch unless a reason here says why it can't (the match
/// fails to compile on a new id until it is decided), so none is forgotten for it. The catalog carries it to the page,
/// whose menus are tested to show each (`src/hooks/subjectActions.test.ts`)
pub(crate) const fn owner_of(id: ActionId) -> ActionOwner {
  use ActionId::{
    Approve, ApproveStack, CancelSafePushWhenApproved, DeleteKeptBranch, FormalApprove, LinkGithubStack, PickRemoteCommits, Reapply, RemoveFromReviews, RequestChanges, Review,
    ReviewRemoteCommits, SafePushPullRequest, SafePushWhenApproved, ShowBranch,
  };
  match id {
    SafePush
    | SafePushWithProfile
    | DryRun
    | CheckApprovals
    | SafePushWithoutReview
    | PushToBaseline
    | MergePullRequest
    | CancelAutoMerge
    | SafePushWhenApproved
    | CancelSafePushWhenApproved
    | ReviewChanges
    | OpenPullRequest
    | RequestReview
    | CreatePullRequest => ActionOwner::Both,
    SafePushRequestReview | RequestShownReview | CloseShownReview | MarkShownReview | CancelShownReview => {
      ActionOwner::Branch("a review after landing is of one branch (`Reason::ShowLandsStack`)")
    }
    Push | PushWithChildren => ActionOwner::Branch("its push is Push with Children of its root, which takes the stack branch along"),
    PickRemoteCommits => ActionOwner::Branch("nobody commits to a stack branch: the sync builds it, so its commits are shown and replaced (`ReviewRemoteCommits`)"),
    RetargetPullRequest => ActionOwner::Branch("the pull request of a stack branch goes into the target by construction"),
    LinkGithubStack => ActionOwner::Branch("a stack of GitHub is of the pull requests of a chain"),
    Rename | MoveTo | StackOn | Unstack | TakeOut | Ungroup | AmendChanges | AddIssueReference | SquashFixups | Unapply | Park | Unpark | AddNeed | RemoveNeed => {
      ActionOwner::Branch("a rewrite, a park and a need are of the commits of one branch")
    }
    SafePushMainLine | CloseStackPullRequest | ReviewRemoteCommits => ActionOwner::Stack,
    Reapply | DeleteKeptBranch | RestartRobot | PushAndRestartRobot | CancelRobot | CopyRobotPrompt | CopyRobotFullPrompt | StartRobotInAir | OpenRobot | OpenRobotPullRequest
    | Review | Approve | FormalApprove | SafePushPullRequest | RequestChanges | ApproveStack | ShowBranch | RemoveFromReviews | OpenUnknownStart | ForgetStart | CancelStart => {
      ActionOwner::Other
    }
  }
}

/// Every action a whole stack can have as a branch does is offered to it under the same id in the state where the branch
/// has it, enabled and refused alike; the rest has its reason in `owner_of`
#[test]
fn a_whole_stack_offers_every_action_of_a_branch_that_applies_to_it_in_the_same_state() {
  use domain_types::pull_request::{ArmScope, MergeMethod};
  let status = remote(PushAction::Push);
  let kind = |kind: StepKind| NextStep { kind, ..ready_step() };
  let needs_review = NextStep {
    without_review: Some(WithoutReview { blocker: None }),
    safe_push: Some(StepBlocker::Step),
    ..kind(StepKind::CreatePullRequest {
      groups: Vec::new(),
      stack: None,
      repository: true,
    })
  };
  let merge = kind(StepKind::MergePullRequest {
    number: 12,
    auto: false,
    method: MergeMethod::Rebase,
  });
  let auto = NextStep {
    safe_push: Some(StepBlocker::Step),
    ..kind(StepKind::AutoMerging {
      number: 12,
      method: MergeMethod::Rebase,
    })
  };
  let push = kind(StepKind::PushToBaseline { target: "master".to_string() });
  let open = pull_request("air", 12);
  let armed = PullRequest {
    armed: Some(ArmScope::Any),
    ..open.clone()
  };
  let mut seen = Vec::new();
  for (step, pull_request, push_route, merge_route) in [
    (&needs_review, None, false, false),
    (&ready_step(), Some(&armed), false, false),
    (&merge, Some(&open), false, true),
    (&auto, Some(&open), false, true),
    (&push, None, true, false),
  ] {
    let view = pull_request.map(|pull_request| view_of(pull_request, false));
    let of_branch = branch_actions(&BranchFacts {
      pull_request,
      open_pull_request: view.as_ref(),
      push_route,
      merge_route,
      ..facts(step, &status)
    });
    let built = StackShape::Forking {
      not_built: None,
      tip: true,
      main_line: None,
    };
    let of_stack = stack_actions(&StackFacts {
      pull_request,
      open_pull_request: view.as_ref(),
      push_route,
      merge_route,
      ..stack_facts(built, Some(step))
    });
    let shared = |actions: &[ActionState]| table(actions).into_iter().filter(|(id, _)| owner_of(*id) == ActionOwner::Both).collect::<Vec<_>>();
    assert_eq!(shared(&of_stack), shared(&of_branch), "{:?}", step.kind);
    seen.extend(ids(&of_stack));
  }
  for id in ActionId::ALL {
    if owner_of(id) == ActionOwner::Both {
      assert!(seen.contains(&id), "no state here offers {id:?}");
    }
  }
}

fn restart(action: RestartAction, refusal: Option<Reason>) -> RobotRestart {
  RobotRestart { action, refusal }
}

fn robot_facts<'a>(robot: &'a domain_types::patronus::PatronusRobot, restart: Option<&'a RobotRestart>) -> RobotFacts<'a> {
  RobotFacts {
    robot,
    restart,
    pushes: true,
    needs_review: Some(false),
    required_check: RequiredCheckState::Clear,
    failing_checks: false,
    problems: Problems::Known,
    step: None,
    cached: false,
  }
}

/// A failed robot restarts and copies its prompt once Patronus tells why it failed (a failed answer says so); its
/// restart waits for the approvals its step still misses, then for what refuses a start; a running one cancels, and
/// offers the prompt and its restart while a required check fails; a push and restart needs a subject to push
#[test]
fn a_robot_restarts_once_patronus_tells_why_it_failed_and_its_approvals_count() {
  let failed = robot("r1", Some("auth"), PatronusRobotStatus::Failure, 1);
  let again = restart(RestartAction::Restart, None);
  assert_eq!(
    table(&robot_actions(&robot_facts(&failed, Some(&again)))),
    [
      (RestartRobot, None),
      (StartRobotInAir, None),
      (CopyRobotPrompt, None),
      (CopyRobotFullPrompt, None),
      (OpenRobot, None)
    ]
  );
  let pending = Some(ActionBlocker::Pending { fact: StepFact::RobotProblems });
  assert_eq!(
    table(&robot_actions(&RobotFacts {
      problems: Problems::Pending,
      needs_review: None,
      ..robot_facts(&failed, Some(&again))
    })),
    [
      (RestartRobot, pending.clone()),
      (StartRobotInAir, pending.clone()),
      (CopyRobotPrompt, pending.clone()),
      (CopyRobotFullPrompt, pending),
      (OpenRobot, None)
    ]
  );
  let unknown = Some(ActionBlocker::ProblemsFailed { message: "502".to_string() });
  assert_eq!(
    reason_of(
      &robot_actions(&RobotFacts {
        problems: Problems::Failed("502"),
        ..robot_facts(&failed, Some(&again))
      }),
      RestartRobot
    ),
    unknown
  );
  let awaiting = NextStep {
    row: StepRow::Ten,
    kind: StepKind::Awaiting { number: 7, groups: Vec::new() },
    safe_push: Some(StepBlocker::Step),
    ..ready_step()
  };
  let needs_review = robot_actions(&RobotFacts {
    needs_review: Some(true),
    step: Some(&awaiting),
    ..robot_facts(&failed, Some(&again))
  });
  assert_eq!(
    table(&needs_review),
    [(RestartRobot, Some(ActionBlocker::Step { blocker: StepBlocker::Step })), (OpenRobot, None)]
  );
  let refused = restart(RestartAction::Restart, Some(held(HoldKind::Landed)));
  assert_eq!(
    reason_of(&robot_actions(&robot_facts(&failed, Some(&refused))), RestartRobot),
    Some(ActionBlocker::Rule { reason: held(HoldKind::Landed) })
  );

  let running = domain_types::patronus::PatronusRobot {
    pull_request: Some(domain_types::patronus::PatronusPullRequestLink {
      number: 7,
      url: "https://github.com/acme/monorepo/pull/7".to_string(),
    }),
    ..robot("r2", Some("auth"), PatronusRobotStatus::Running, 1)
  };
  let push_and_restart = restart(RestartAction::PushAndRestart, None);
  assert_eq!(
    ids(&robot_actions(&RobotFacts {
      required_check: RequiredCheckState::Failed,
      ..robot_facts(&running, Some(&push_and_restart))
    })),
    [
      PushAndRestartRobot,
      CancelRobot,
      StartRobotInAir,
      CopyRobotPrompt,
      CopyRobotFullPrompt,
      OpenRobot,
      OpenRobotPullRequest
    ]
  );
  // a failed required check dooms it on the commit the remote has: its restart (which cancels it first) comes first
  let again_running = restart(RestartAction::Restart, None);
  assert_eq!(
    table(&robot_actions(&RobotFacts {
      required_check: RequiredCheckState::Failed,
      ..robot_facts(&running, Some(&again_running))
    })),
    [
      (RestartRobot, None),
      (CancelRobot, None),
      (StartRobotInAir, None),
      (CopyRobotPrompt, None),
      (CopyRobotFullPrompt, None),
      (OpenRobot, None),
      (OpenRobotPullRequest, None)
    ]
  );
  assert_eq!(
    ids(&robot_actions(&RobotFacts {
      pushes: false,
      ..robot_facts(&running, Some(&push_and_restart))
    })),
    [CancelRobot, OpenRobot, OpenRobotPullRequest]
  );
}

#[test]
fn a_running_robot_with_a_failing_check_offers_the_prompts() {
  let running = robot("r", Some("auth"), PatronusRobotStatus::Running, 1);
  assert_eq!(
    ids(&robot_actions(&RobotFacts {
      failing_checks: true,
      ..robot_facts(&running, None)
    })),
    [CancelRobot, StartRobotInAir, CopyRobotPrompt, CopyRobotFullPrompt, OpenRobot]
  );
}

/// A pull request of someone else into master, not approved, Patronus pushing into master
fn pull_request_to_review() -> crate::actions::PullRequestFacts<'static> {
  crate::actions::PullRequestFacts {
    number: 101,
    head: "head",
    base: "master",
    own: false,
    linked: false,
    branch: None,
    approved: None,
    target: crate::actions::Target::Branch("master"),
    cached: false,
    state: PullRequestState::Open,
  }
}

#[test]
fn a_merged_or_closed_pull_request_is_read_only_its_decisions_and_its_safe_push_disabled_for_it() {
  use crate::actions::{PullRequestFacts, review_actions};
  use ActionId::{Approve, FormalApprove, RemoveFromReviews, RequestChanges, Review, SafePushPullRequest};
  let facts = pull_request_to_review();
  let merged = ActionBlocker::PullRequestClosed { number: 101, merged: true };
  assert_eq!(
    table(&review_actions(&PullRequestFacts {
      state: PullRequestState::Merged,
      ..facts
    })),
    vec![
      (Review, None),
      (Approve, Some(merged.clone())),
      (FormalApprove, Some(merged.clone())),
      (SafePushPullRequest, Some(merged.clone())),
      (RequestChanges, Some(merged)),
      (OpenPullRequest, None)
    ]
  );
  // closed says it before own, and a closed link still goes from Reviews
  let closed = review_actions(&PullRequestFacts {
    state: PullRequestState::Closed,
    own: true,
    linked: true,
    ..facts
  });
  assert_eq!(reason_of(&closed, Approve), Some(ActionBlocker::PullRequestClosed { number: 101, merged: false }));
  assert_eq!(ids(&closed).last(), Some(&RemoveFromReviews));
}

#[test]
fn a_pull_request_to_review_offers_the_review_the_decisions_and_its_safe_push_into_the_target() {
  use crate::actions::{Target, review_actions};
  use ActionId::{Approve, FormalApprove, RemoveFromReviews, RequestChanges, Review, SafePushPullRequest, ShowBranch};
  let facts = pull_request_to_review();
  assert_eq!(
    table(&review_actions(&facts)),
    vec![
      (Review, None),
      (Approve, None),
      (FormalApprove, None),
      (SafePushPullRequest, None),
      (RequestChanges, None),
      (OpenPullRequest, None)
    ]
  );
  // a link can be removed; an own pull request of the table shows its branch
  let linked = review_actions(&crate::actions::PullRequestFacts { linked: true, ..facts });
  assert_eq!(ids(&linked).last(), Some(&RemoveFromReviews));
  let own = review_actions(&crate::actions::PullRequestFacts {
    own: true,
    branch: Some("auth"),
    ..facts
  });
  assert_eq!(
    table(&own),
    vec![
      (Review, None),
      (Approve, Some(ActionBlocker::OwnPullRequest)),
      (FormalApprove, Some(ActionBlocker::OwnPullRequest)),
      (SafePushPullRequest, Some(ActionBlocker::OwnPullRequest)),
      (RequestChanges, Some(ActionBlocker::OwnPullRequest)),
      (OpenPullRequest, None),
      (ShowBranch, None),
    ]
  );
  // where Patronus doesn't merge, no Safe Push
  let off_patronus = review_actions(&crate::actions::PullRequestFacts {
    target: Target::NoPatronus,
    ..facts
  });
  assert!(!ids(&off_patronus).contains(&SafePushPullRequest));
}

#[test]
fn an_approval_of_the_head_is_done_and_the_safe_push_waits_for_the_target_patronus_pushes_into() {
  use crate::actions::{PullRequestFacts, Target, review_actions};
  use ActionId::{Approve, FormalApprove, SafePushPullRequest};
  let facts = pull_request_to_review();
  let approved = review_actions(&PullRequestFacts { approved: Some("head"), ..facts });
  assert_eq!(reason_of(&approved, Approve), Some(ActionBlocker::Approved { commit: "head".to_owned() }));
  assert_eq!(reason_of(&approved, FormalApprove), Some(ActionBlocker::Approved { commit: "head".to_owned() }));
  assert_eq!(reason_of(&approved, SafePushPullRequest), None);
  // an approval of an older commit approves nothing of the head
  let older = review_actions(&PullRequestFacts { approved: Some("older"), ..facts });
  assert_eq!(reason_of(&older, Approve), None);
  assert_eq!(reason_of(&older, FormalApprove), None);
  let safe_push = |target| reason_of(&review_actions(&PullRequestFacts { target, ..facts }), SafePushPullRequest);
  // Patronus knows the repository and hasn't answered: the Safe Push stands, waiting for it
  assert_eq!(safe_push(Target::Pending), Some(ActionBlocker::Pending { fact: StepFact::Patronus }));
  assert_eq!(safe_push(Target::Unread), Some(ActionBlocker::TargetUnread));
  assert_eq!(safe_push(Target::None), Some(ActionBlocker::NoTarget));
  assert_eq!(
    safe_push(Target::Branch("release/253")),
    Some(ActionBlocker::OtherBase {
      number: 101,
      base: "master".to_owned(),
      target: "release/253".to_owned(),
    })
  );
}

/// openspec/specs/repository/review-requests/spec.md, "Safe Push of a reviewed pull request: Rust decides it on the branch
/// Patronus pushes into": a layer of a stack, into the branch of the one below, is offered no Safe Push where Patronus
/// merges into master (it refuses the base before the start), while its Approve stays and counts once the layer goes
/// into master, as `approval_landing` says of it; its bottom, into master, has both
#[test]
fn a_layer_into_the_branch_below_is_offered_no_safe_push_and_its_approval_counts_once_it_goes_into_the_target() {
  use crate::actions::{PullRequestFacts, Target, review_actions};
  use crate::approval_landing::approval_landing;
  use ActionId::{Approve, RequestChanges, SafePushPullRequest};
  use domain_types::session::ApprovalLanding;
  // (number, base): what the Safe Push, Approve and Request Changes of each say, and what its approval counts for
  let rows = [(301, "master"), (302, "user-name/virtual/auth")].map(|(number, base)| {
    let facts = PullRequestFacts {
      number,
      base,
      ..pull_request_to_review()
    };
    let actions = review_actions(&facts);
    (
      number,
      reason_of(&actions, SafePushPullRequest),
      reason_of(&actions, Approve),
      reason_of(&actions, RequestChanges),
      approval_landing(Target::Branch("master"), base, false),
    )
  });
  assert_eq!(
    rows,
    [
      (301, None, None, None, Some(ApprovalLanding::OwnSafePush)),
      (
        302,
        Some(ActionBlocker::OtherBase {
          number: 302,
          base: "user-name/virtual/auth".to_owned(),
          target: "master".to_owned(),
        }),
        None,
        None,
        Some(ApprovalLanding::OnceIntoTarget {
          base: "user-name/virtual/auth".to_owned(),
          target: "master".to_owned(),
        }),
      ),
    ]
  );
}

/// A start whose answer was lost offers Open in Patronus where its robot would be, and Forget This Start, both enabled;
/// without a place to look, only the forget; an operation that runs offers neither
#[test]
fn a_start_whose_answer_was_lost_offers_open_in_patronus_and_forget_this_start() {
  use domain_types::operation::{OperationId, OperationStep, Origin, RunningOperation};
  let operation = |step: OperationStep| RunningOperation {
    id: OperationId("lost".to_string()),
    intent: domain_types::fixtures::land_intent("auth", PatronusPushMode::RebaseAutosquash),
    resources: Vec::new(),
    step,
    origin: Origin::OtherProcess {
      tool: domain_types::error::HolderTool::Bd,
      pid: 4242,
    },
    moves: Vec::new(),
    joined: 0,
  };
  let unknown = |url: Option<&str>| {
    operation(OperationStep::StartUnknown {
      sent_at: 1_800_000_000,
      url: url.map(ToString::to_string),
      pull_request: None,
    })
  };
  assert_eq!(
    table(&start_actions(&unknown(Some("https://patronus.example")))),
    [(OpenUnknownStart, None), (ForgetStart, None)]
  );
  assert_eq!(table(&start_actions(&unknown(None))), [(ForgetStart, None)]);
  assert_eq!(table(&start_actions(&operation(OperationStep::Starting))), []);
}

/// A start of this process offers Cancel while a stop leaves it sound: while it waits, checks or pushes; not while it
/// retargets, cancels the robot it replaces or starts its robot, nor a start of another process nor another operation
#[test]
fn a_start_of_this_process_offers_cancel_until_it_retargets_cancels_or_starts() {
  use domain_types::operation::{OperationId, OperationStep, Origin};
  let land = domain_types::fixtures::land_intent("auth", PatronusPushMode::RebaseAutosquash);
  let offered = |step: OperationStep| table(&start_actions(&operation("start", land.clone(), Vec::new(), step)));
  let cancel = [(CancelStart, None)];
  assert_eq!(
    offered(OperationStep::Queued {
      behind: OperationId("update".to_string())
    }),
    cancel
  );
  assert_eq!(offered(OperationStep::WaitingForSync), cancel);
  assert_eq!(offered(OperationStep::WaitingForLock { holder: None }), cancel);
  assert_eq!(offered(OperationStep::Checking), cancel);
  assert_eq!(offered(OperationStep::Pushing), cancel);
  assert_eq!(offered(OperationStep::Retargeting), []);
  assert_eq!(offered(OperationStep::CancelingRobot), []);
  assert_eq!(offered(OperationStep::Starting), []);
  assert_eq!(offered(OperationStep::Writing), []);
  let mut elsewhere = operation("start", land, Vec::new(), OperationStep::Checking);
  elsewhere.origin = Origin::OtherProcess {
    tool: domain_types::error::HolderTool::Bd,
    pid: 4242,
  };
  assert_eq!(table(&start_actions(&elsewhere)), []);
  let restart = domain_types::operation::Intent::RestartRobot {
    over_remote: None,
    robot_id: "r1".to_string(),
  };
  assert_eq!(table(&start_actions(&operation("restart", restart, Vec::new(), OperationStep::Pushing))), []);
}

/// An operation of the session as the view has it
fn operation(
  id: &str,
  intent: domain_types::operation::Intent,
  resources: Vec<domain_types::operation::Resource>,
  step: domain_types::operation::OperationStep,
) -> domain_types::operation::RunningOperation {
  domain_types::operation::RunningOperation {
    id: domain_types::operation::OperationId(id.to_string()),
    intent,
    resources,
    step,
    origin: domain_types::operation::Origin::ThisProcess,
    moves: Vec::new(),
    joined: 0,
  }
}

/// The rewrite `rewrite` of the engine, holding HEAD
fn rewrite_operation(id: &str, rewrite: domain_types::rewrite::RewriteIntent, step: domain_types::operation::OperationStep) -> domain_types::operation::RunningOperation {
  operation(
    id,
    domain_types::operation::Intent::Rewrite(Box::new(rewrite)),
    vec![domain_types::operation::Resource::Head],
    step,
  )
}

fn op(id: &str) -> domain_types::operation::OperationId {
  domain_types::operation::OperationId(id.to_string())
}

/// The operations of the session lie over the actions of a branch: the item of its own intent runs (or waits in the queue
/// behind the one its step names), every other rewrite that can run waits behind the newest operation that holds HEAD
/// (its start queues, never refused), a push whose ref an operation holds is busy, and an item disabled for its own
/// reason keeps it; a menu item of a move names no commits, so it only waits
#[test]
fn the_operations_of_the_session_lie_over_the_actions_its_own_runs_a_rewrite_waits_a_push_behind_its_ref_is_busy() {
  use crate::actions::{Of, with_operations};
  use domain_types::operation::{OperationStep, Origin, Resource};
  use domain_types::rewrite::{RewriteIntent, TableWitness};
  let step = ready_step();
  let status = remote(PushAction::Push);
  let offered = || {
    branch_actions(&BranchFacts {
      row: Row {
        declared_parent: Some("core"),
        ..row("auth")
      },
      ..facts(&step, &status)
    })
  };
  let auth = Of::Branch {
    name: "auth",
    pushes: Some("user/virtual/auth"),
    unparks: "auth",
    pull_request: Some(7),
  };
  let unstack = |branch: &str| RewriteIntent::Unstack {
    branch_name: branch.to_string(),
    witness: TableWitness::default(),
    fixes: None,
  };
  let availability = |actions: &[ActionState], id: ActionId| {
    actions
      .iter()
      .find(|action| action.id == id)
      .unwrap_or_else(|| panic!("{id:?} is not offered"))
      .availability
      .clone()
  };

  assert_eq!(with_operations(offered(), auth, &[]), offered(), "nothing runs: as the facts offer them");

  let running = [rewrite_operation("u1", unstack("auth"), OperationStep::Rewriting)];
  let actions = with_operations(offered(), auth, &running);
  assert_eq!(
    availability(&actions, Unstack),
    Availability::Running { op: op("u1") },
    "its own intent runs: a start joins it"
  );
  for id in [Rename, MoveTo, StackOn, Ungroup, AmendChanges, AddIssueReference, SquashFixups, Unapply, Park] {
    assert_eq!(availability(&actions, id), Availability::Waits { op: op("u1") }, "{id:?} queues behind the unstack");
  }
  for id in [SafePush, DryRun, Push, ReviewChanges, CreatePullRequest] {
    assert_eq!(availability(&actions, id), Availability::Enabled, "{id:?} runs beside a rewrite");
  }

  let stack_together = RewriteIntent::StackTogether {
    branch_names: vec!["auth".to_owned(), "login".to_owned()],
    witness: TableWitness::default(),
  };
  let running = [rewrite_operation("t1", stack_together, OperationStep::Rewriting)];
  assert_eq!(
    availability(&with_operations(offered(), auth, &running), StackOn),
    Availability::Running { op: op("t1") },
    "Stack Together is its own Stack On rewrite for the lower branch"
  );
  let login = Of::Branch {
    name: "login",
    pushes: Some("user/virtual/login"),
    unparks: "login",
    pull_request: Some(8),
  };
  let login_offered = || {
    branch_actions(&BranchFacts {
      row: Row {
        declared_parent: Some("auth"),
        ..row("login")
      },
      ..facts(&step, &status)
    })
  };
  assert_eq!(
    availability(&with_operations(login_offered(), login, &running), StackOn),
    Availability::Running { op: op("t1") },
    "Stack Together is its own Stack On rewrite for the upper branch"
  );

  // a second rewrite queued behind the first: its own item waits in the queue, the others behind the newest
  let queued = [
    rewrite_operation("u1", unstack("login"), OperationStep::Rewriting),
    rewrite_operation("u2", unstack("auth"), OperationStep::Queued { behind: op("u1") }),
  ];
  let actions = with_operations(offered(), auth, &queued);
  assert_eq!(availability(&actions, Unstack), Availability::Queued { op: op("u2"), behind: op("u1") });
  assert_eq!(availability(&actions, Rename), Availability::Waits { op: op("u2") });

  // a push of a stack that sends auth holds its ref: the push of auth waits for it, busy; its own push runs
  let stack_push = [operation(
    "p1",
    domain_types::fixtures::push_intent("login"),
    vec![
      Resource::Ref {
        name: "user/virtual/auth".to_string(),
      },
      Resource::Ref {
        name: "user/virtual/login".to_string(),
      },
    ],
    OperationStep::Pushing,
  )];
  let actions = with_operations(offered(), auth, &stack_push);
  assert_eq!(
    availability(&actions, Push),
    Availability::Disabled {
      reason: ActionBlocker::Busy { op: op("p1") }
    }
  );
  assert_eq!(availability(&actions, Rename), Availability::Enabled, "a rewrite runs beside a push");
  let own_push = [operation(
    "p2",
    domain_types::fixtures::push_intent("auth"),
    vec![Resource::Ref {
      name: "user/virtual/auth".to_string(),
    }],
    OperationStep::Pushing,
  )];
  assert_eq!(availability(&with_operations(offered(), auth, &own_push), Push), Availability::Running { op: op("p2") });

  // a review request that pushes first holds the base of the pull request too: the retarget waits for it
  let review = [operation(
    "r1",
    domain_types::operation::Intent::RequestReview {
      subject: domain_types::landing::Subject::branch("auth"),
      reviewers: Vec::new(),
      push_first: true,
    },
    vec![Resource::PullRequest {
      number: 7,
      field: domain_types::operation::PullRequestField::Reviewers,
    }],
    OperationStep::Writing,
  )];
  let retarget = NextStep {
    retarget: Some(StepRetarget {
      number: 7,
      base: "user/virtual/core".to_string(),
      target: "master".to_string(),
    }),
    ..ready_step()
  };
  let with_review = BranchFacts {
    step: &retarget,
    ..facts(&step, &status)
  };
  let actions = with_operations(branch_actions(&with_review), auth, &review);
  assert_eq!(availability(&actions, RetargetPullRequest), Availability::Enabled, "another field of the pull request");

  // a push of another process holds the ref: busy, never joined; an item disabled for its own reason keeps it
  let foreign = [domain_types::operation::RunningOperation {
    origin: Origin::OtherProcess {
      tool: domain_types::error::HolderTool::Bd,
      pid: 4242,
    },
    ..own_push[0].clone()
  }];
  assert_eq!(
    availability(&with_operations(offered(), auth, &foreign), Push),
    Availability::Disabled {
      reason: ActionBlocker::Busy { op: op("p2") }
    }
  );
  let empty = branch_actions(&BranchFacts {
    row: Row { commit_count: 0, ..row("auth") },
    ..facts(&step, &status)
  });
  assert_eq!(
    availability(&with_operations(empty, auth, &running), Rename),
    Availability::Disabled { reason: ActionBlocker::NoCommits }
  );
}

/// The restart and the cancel of a robot run in the session: the item of the one that runs is running, the other waits
/// for it, busy; Forget This Start runs while its forget does
#[test]
fn the_restart_and_the_cancel_of_a_robot_run_once_and_hold_each_other_back() {
  use crate::actions::{Of, with_operations};
  use domain_types::operation::{Intent, OperationStep, Resource};
  let failed = robot("r1", Some("auth"), PatronusRobotStatus::Running, 1);
  let restart = restart(RestartAction::Restart, None);
  let offered = robot_actions(&robot_facts(&failed, Some(&restart)));
  let restarting = [operation(
    "o1",
    Intent::RestartRobot {
      over_remote: None,
      robot_id: "r1".to_string(),
    },
    vec![Resource::Robot { id: "r1".to_string() }],
    OperationStep::Starting,
  )];
  let actions = with_operations(offered, Of::Robot { id: "r1" }, &restarting);
  let of = |id: ActionId| actions.iter().find(|action| action.id == id).map(|action| action.availability.clone());
  assert_eq!(of(RestartRobot), Some(Availability::Running { op: op("o1") }));
  assert_eq!(
    of(CancelRobot),
    Some(Availability::Disabled {
      reason: ActionBlocker::Busy { op: op("o1") }
    })
  );
  assert_eq!(of(OpenRobot), Some(Availability::Enabled));
}

/// The close of the pull request of a whole stack runs in the session: its item is running while its close does, and an
/// operation of another process that holds the state of that pull request keeps it busy, never joined
#[test]
fn the_close_of_the_pull_request_of_a_whole_stack_runs_once_and_waits_for_what_holds_its_state() {
  use crate::actions::{Of, with_operations};
  use domain_types::operation::{Intent, OperationStep, Origin, PullRequestField, Resource, RunningOperation};
  let open = pull_request("stack/air", 12);
  let view = view_of(&open, false);
  let built = StackShape::Forking {
    not_built: None,
    tip: true,
    main_line: None,
  };
  // it no longer matches the stack: a Safe Push of a piece landed the root
  let landed = landed_by_oauth();
  let stack = StackFacts {
    pull_request: Some(&open),
    open_pull_request: Some(&view),
    root_landed: Some(&landed),
    ..stack_facts(built, None)
  };
  let of = Of::WholeStack {
    root: "air",
    main_line: None,
    pull_request: Some(12),
  };
  let close = |operations: &[RunningOperation]| {
    let actions = with_operations(stack_actions(&stack), of, operations);
    actions.into_iter().find(|action| action.id == CloseStackPullRequest).map(|action| action.availability)
  };
  let closing = [operation(
    "c1",
    Intent::ClosePullRequest {
      number: 12,
      comment: "Closed in Branch Deck: #12 no longer matches the air stack.".to_string(),
    },
    vec![Resource::PullRequest {
      number: 12,
      field: PullRequestField::State,
    }],
    OperationStep::Starting,
  )];
  assert_eq!(close(&[]), Some(Availability::Enabled));
  assert_eq!(close(&closing), Some(Availability::Running { op: op("c1") }));
  let elsewhere = [RunningOperation {
    origin: Origin::OtherProcess {
      tool: domain_types::error::HolderTool::Bd,
      pid: 4242,
    },
    ..closing[0].clone()
  }];
  assert_eq!(
    close(&elsewhere),
    Some(Availability::Disabled {
      reason: ActionBlocker::Busy { op: op("c1") }
    })
  );
}

/// A repository that lands by a push into the target offers its push, of a branch and of a whole stack that forks, with
/// the reason of its step, and none of the starts of the robot: on Space neither
#[test]
fn a_push_into_the_target_offers_its_push_with_the_reason_of_its_step_and_no_start_of_the_robot() {
  let step = NextStep {
    row: StepRow::Push,
    kind: StepKind::PushToBaseline { target: "master".to_string() },
    without_review: Some(WithoutReview { blocker: None }),
    ..ready_step()
  };
  let status = remote(PushAction::Push);
  let push_route = |patronus| BranchFacts {
    patronus,
    push_route: true,
    ..facts(&step, &status)
  };
  for patronus in [PatronusAnswer::NotPatronus, PatronusAnswer::Answers { failure: None }] {
    let actions = branch_actions(&push_route(patronus));
    assert_eq!(ids(&actions)[..3], [PushToBaseline, Push, ReviewChanges]);
    assert_eq!(reason_of(&actions, PushToBaseline), None);
  }
  let no_access = Reason::NoWriteAccess {
    repository: "acme/monorepo".to_string(),
    target: "master".to_string(),
  };
  let refused = NextStep {
    safe_push: Some(StepBlocker::Rule { reason: no_access.clone() }),
    ..step.clone()
  };
  let refused_facts = BranchFacts {
    push_route: true,
    ..facts(&refused, &status)
  };
  assert_eq!(
    reason_of(&branch_actions(&refused_facts), PushToBaseline),
    Some(ActionBlocker::Step {
      blocker: StepBlocker::Rule { reason: no_access }
    })
  );

  let built = StackShape::Forking {
    not_built: None,
    tip: true,
    main_line: None,
  };
  let stack = StackFacts {
    push_route: true,
    ..stack_facts(built, Some(&step))
  };
  assert_eq!(
    table(&stack_actions(&stack)),
    [
      (PushToBaseline, None),
      (ReviewChanges, None),
      (RequestReview, Some(ActionBlocker::NoOpenPullRequest { unlisted: None })),
      (CreatePullRequest, None)
    ]
  );
  let chain = StackFacts {
    push_route: true,
    ..stack_facts(StackShape::Chain { length: 2, review: None }, Some(&step))
  };
  assert_eq!(ids(&stack_actions(&chain)), [ReviewChanges]);
}

/// A merge of the pull request on GitHub offers its merge with the reason of its step, none of the robot's starts; while
/// its auto-merge is enabled, Cancel Auto-Merge instead; of a whole stack that forks the merge of its stack branch's
#[test]
fn a_merge_of_the_pull_request_offers_its_merge_and_cancel_auto_merge_while_github_merges_it() {
  use domain_types::pull_request::MergeMethod;
  let step = NextStep {
    row: StepRow::Merge,
    kind: StepKind::MergePullRequest {
      number: 7,
      auto: false,
      method: MergeMethod::Rebase,
    },
    ..ready_step()
  };
  let status = remote(PushAction::Push);
  let merge_route = |step: &NextStep| {
    let facts = BranchFacts {
      patronus: PatronusAnswer::NotPatronus,
      merge_route: true,
      ..facts(step, &status)
    };
    branch_actions(&facts)
  };
  let actions = merge_route(&step);
  assert_eq!(ids(&actions)[..3], [MergePullRequest, Push, ReviewChanges]);
  assert_eq!(reason_of(&actions, MergePullRequest), None);
  let approvals = NextStep {
    row: StepRow::MergeDoublePrime,
    kind: StepKind::MergeHeld { number: 7 },
    safe_push: Some(StepBlocker::Rule {
      reason: Reason::MergeNeedsApprovals { number: 7 },
    }),
    ..step.clone()
  };
  assert_eq!(
    reason_of(&merge_route(&approvals), MergePullRequest),
    Some(ActionBlocker::Step {
      blocker: StepBlocker::Rule {
        reason: Reason::MergeNeedsApprovals { number: 7 }
      }
    })
  );
  let auto_merging = NextStep {
    row: StepRow::MergePrime,
    kind: StepKind::AutoMerging {
      number: 7,
      method: MergeMethod::Rebase,
    },
    safe_push: Some(StepBlocker::Step),
    ..step.clone()
  };
  let actions = merge_route(&auto_merging);
  assert_eq!(ids(&actions)[..2], [CancelAutoMerge, Push]);
  assert_eq!(reason_of(&actions, CancelAutoMerge), None);

  let built = StackShape::Forking {
    not_built: None,
    tip: true,
    main_line: None,
  };
  let stack = StackFacts {
    patronus: PatronusAnswer::NotPatronus,
    merge_route: true,
    ..stack_facts(built, Some(&step))
  };
  assert_eq!(ids(&stack_actions(&stack))[..1], [MergePullRequest]);
}

/// The start of a whole stack on a route without a robot, in the header of its island and in Whole Stack › of the menu
/// of its root (both read `stack_actions`): of a stack that forks the push of its stack branch into the target, or the
/// merge of the pull request of its stack branch, with the reason of its step; while GitHub merges it Cancel Auto-Merge;
/// never a start of the robot, also on Space, nor the Safe Push of the main line of a stack branch the sync did not
/// build; a chain lands by its last branch, so its header offers no start of its own
#[test]
fn a_whole_stack_off_the_robot_offers_the_push_or_the_merge_of_its_stack_branch_with_the_reason_of_its_step() {
  use domain_types::pull_request::MergeMethod;
  let built = StackShape::Forking {
    not_built: None,
    tip: true,
    main_line: None,
  };
  let leaf = ready_step();
  let not_built = Reason::StackNotBuilt {
    root: "air".to_string(),
    state: StackBranchState::Blocked,
    blocked_by: Some("deploy".to_string()),
    conflict: None,
    error: None,
  };
  let blocked = StackShape::Forking {
    not_built: Some(&not_built),
    tip: false,
    main_line: Some(&leaf),
  };
  let chain = StackShape::Chain { length: 2, review: None };
  let no_access = Reason::NoWriteAccess {
    repository: "acme/monorepo".to_string(),
    target: "master".to_string(),
  };
  let refused = |step: &NextStep| NextStep {
    safe_push: Some(StepBlocker::Rule { reason: no_access.clone() }),
    ..step.clone()
  };
  let starts = |actions: &[ActionState]| {
    actions
      .iter()
      .filter(|action| {
        matches!(
          action.id,
          PushToBaseline | MergePullRequest | CancelAutoMerge | SafePush | SafePushWithProfile | DryRun | SafePushMainLine
        )
      })
      .map(|action| (action.id, reason_of(actions, action.id)))
      .collect::<Vec<_>>()
  };

  let push = NextStep {
    row: StepRow::Push,
    kind: StepKind::PushToBaseline { target: "master".to_string() },
    ..ready_step()
  };
  let push_route = |shape, step, patronus| StackFacts {
    patronus,
    push_route: true,
    ..stack_facts(shape, Some(step))
  };
  for patronus in [PatronusAnswer::NotPatronus, PatronusAnswer::Answers { failure: None }] {
    assert_eq!(starts(&stack_actions(&push_route(built, &push, patronus))), [(PushToBaseline, None)]);
  }
  let push_refused = refused(&push);
  assert_eq!(
    starts(&stack_actions(&push_route(built, &push_refused, PatronusAnswer::NotPatronus))),
    [(
      PushToBaseline,
      Some(ActionBlocker::Step {
        blocker: StepBlocker::Rule { reason: no_access.clone() }
      })
    )]
  );
  assert_eq!(starts(&stack_actions(&push_route(blocked, &push, PatronusAnswer::NotPatronus))), [(PushToBaseline, None)]);
  assert_eq!(starts(&stack_actions(&push_route(chain, &push, PatronusAnswer::NotPatronus))), []);

  let merge = NextStep {
    row: StepRow::Merge,
    kind: StepKind::MergePullRequest {
      number: 12,
      auto: false,
      method: MergeMethod::Rebase,
    },
    ..ready_step()
  };
  let merge_route = |shape, step, patronus| StackFacts {
    patronus,
    merge_route: true,
    ..stack_facts(shape, Some(step))
  };
  for patronus in [PatronusAnswer::NotPatronus, PatronusAnswer::Answers { failure: None }] {
    assert_eq!(starts(&stack_actions(&merge_route(built, &merge, patronus))), [(MergePullRequest, None)]);
  }
  let approvals = NextStep {
    row: StepRow::MergeDoublePrime,
    kind: StepKind::MergeHeld { number: 12 },
    safe_push: Some(StepBlocker::Rule {
      reason: Reason::MergeNeedsApprovals { number: 12 },
    }),
    ..merge.clone()
  };
  assert_eq!(
    starts(&stack_actions(&merge_route(built, &approvals, PatronusAnswer::NotPatronus))),
    [(
      MergePullRequest,
      Some(ActionBlocker::Step {
        blocker: StepBlocker::Rule {
          reason: Reason::MergeNeedsApprovals { number: 12 }
        }
      })
    )]
  );
  let auto_merging = NextStep {
    row: StepRow::MergePrime,
    kind: StepKind::AutoMerging {
      number: 12,
      method: MergeMethod::Rebase,
    },
    safe_push: Some(StepBlocker::Step),
    ..merge.clone()
  };
  assert_eq!(
    starts(&stack_actions(&merge_route(built, &auto_merging, PatronusAnswer::NotPatronus))),
    [(CancelAutoMerge, None)]
  );
  assert_eq!(
    starts(&stack_actions(&merge_route(blocked, &merge, PatronusAnswer::NotPatronus))),
    [(MergePullRequest, None)]
  );
  assert_eq!(starts(&stack_actions(&merge_route(chain, &merge, PatronusAnswer::NotPatronus))), []);
}

/// On a frame nobody checked yet (the cached frame of an earlier run, or a fact of it the actions read) every remote
/// action of a branch, a whole stack, a robot and a pull request to review waits for the first sync and the fresh
/// answers, whatever else the frame says of it (a push it holds back for its own reason too; on the merge route the
/// merge of a pull request the frame shows green, and Cancel Auto-Merge); the rewrites, the park, the reviews and the
/// links stay as they are
#[test]
fn on_a_frame_nobody_checked_every_remote_action_waits_for_the_first_sync_and_the_rest_stays() {
  use crate::actions::review_actions;
  use ActionId::{Approve, FormalApprove, RequestChanges, Review, SafePushPullRequest};
  use domain_types::pull_request::MergeMethod;
  let cached = Some(ActionBlocker::Cached);
  let writes = [
    SafePush,
    SafePushWithProfile,
    DryRun,
    SafePushRequestReview,
    RequestShownReview,
    CloseShownReview,
    MarkShownReview,
    CancelShownReview,
    Push,
    PushWithChildren,
    PushToBaseline,
    MergePullRequest,
    CancelAutoMerge,
    RequestReview,
    RetargetPullRequest,
    CreatePullRequest,
    SafePushMainLine,
    CloseStackPullRequest,
    RestartRobot,
    PushAndRestartRobot,
    CancelRobot,
    Approve,
    FormalApprove,
    SafePushPullRequest,
    RequestChanges,
  ];
  let assert_waits = |of: &str, fresh: Vec<ActionState>, frame: Vec<ActionState>| {
    assert_eq!(ids(&frame), ids(&fresh), "{of}: the frame offers what the facts offer");
    for ((id, reason), (_, fresh)) in table(&frame).into_iter().zip(table(&fresh)) {
      let expected = if writes.contains(&id) { cached.clone() } else { fresh };
      assert_eq!(reason, expected, "{of}: {id:?}");
    }
  };

  let step = ready_step();
  let status = remote(PushAction::UpToDate);
  let branch = facts(&step, &status);
  let frame = branch_actions(&BranchFacts { cached: true, ..branch.clone() });
  assert_eq!(reason_of(&frame, Push), cached, "up to date as the frame says: the push waits for the sync all the same");
  assert_eq!((reason_of(&frame, Rename), reason_of(&frame, Park), reason_of(&frame, CheckApprovals)), (None, None, None));
  assert_waits("a branch", branch_actions(&branch), frame);

  // its pull request open, its root landed: Close Pull Request #12… writes GitHub as well
  let stack_pull_request = pull_request("stack/air", 12);
  let stack_pull_request_view = view_of(&stack_pull_request, false);
  let root_landed = landed_by_oauth();
  let stack = StackFacts {
    pull_request: Some(&stack_pull_request),
    open_pull_request: Some(&stack_pull_request_view),
    root_landed: Some(&root_landed),
    ..stack_facts(
      StackShape::Forking {
        not_built: None,
        tip: true,
        main_line: None,
      },
      Some(&step),
    )
  };
  let frame = stack_actions(&StackFacts { cached: true, ..stack.clone() });
  assert_eq!(reason_of(&frame, CloseStackPullRequest), cached, "the close of its pull request waits for the first sync");
  assert_waits("a whole stack", stack_actions(&stack), frame);

  // the merge route: a merge the frame shows as ready, and the cancel of an auto-merge, write GitHub as well
  let merge = NextStep {
    row: StepRow::Merge,
    kind: StepKind::MergePullRequest {
      number: 7,
      auto: false,
      method: MergeMethod::Rebase,
    },
    ..ready_step()
  };
  let auto_merging = NextStep {
    row: StepRow::MergePrime,
    kind: StepKind::AutoMerging {
      number: 7,
      method: MergeMethod::Rebase,
    },
    safe_push: Some(StepBlocker::Step),
    ..merge.clone()
  };
  for (step, write) in [(&merge, MergePullRequest), (&auto_merging, CancelAutoMerge)] {
    let on_route = BranchFacts {
      patronus: PatronusAnswer::NotPatronus,
      merge_route: true,
      ..facts(step, &status)
    };
    let fresh = branch_actions(&on_route);
    assert_eq!(reason_of(&fresh, write), None, "{write:?} runs on facts of this process");
    let frame = branch_actions(&BranchFacts { cached: true, ..on_route });
    assert_eq!(reason_of(&frame, write), cached, "{write:?} waits for the first sync");
    assert_waits("a branch on the merge route", fresh, frame);
    let stack_on_route = StackFacts {
      patronus: PatronusAnswer::NotPatronus,
      merge_route: true,
      ..stack_facts(
        StackShape::Forking {
          not_built: None,
          tip: true,
          main_line: None,
        },
        Some(step),
      )
    };
    assert_waits(
      "a whole stack on the merge route",
      stack_actions(&stack_on_route),
      stack_actions(&StackFacts {
        cached: true,
        ..stack_on_route.clone()
      }),
    );
  }

  let failed = robot("r1", Some("auth"), PatronusRobotStatus::Failure, 1);
  let restart = restart(RestartAction::Restart, None);
  let of_robot = robot_facts(&failed, Some(&restart));
  assert_waits("a failed robot", robot_actions(&of_robot), robot_actions(&RobotFacts { cached: true, ..of_robot.clone() }));
  let running = robot("r2", Some("auth"), PatronusRobotStatus::Running, 1);
  let of_running = robot_facts(&running, None);
  assert_waits(
    "a running robot",
    robot_actions(&of_running),
    robot_actions(&RobotFacts {
      cached: true,
      ..of_running.clone()
    }),
  );

  let to_review = pull_request_to_review();
  let frame = review_actions(&crate::actions::PullRequestFacts { cached: true, ..to_review });
  assert_eq!(reason_of(&frame, Review), None, "the review opens: it reads the pull request as GitHub has it");
  assert_waits("a pull request to review", review_actions(&to_review), frame);
}

/// The remote actions read a frame nobody checked while the table is the cached frame of an earlier run, or one of the
/// facts they read is a value of it; facts of this process, however they stand, check it
#[test]
fn a_frame_is_unchecked_while_its_table_or_a_fact_the_actions_read_is_the_cached_one() {
  let fresh = FactState::Fresh;
  let stale = FactState::Stale { reason: None };
  assert!(on_cached_frame(true, [&fresh]));
  assert!(on_cached_frame(false, [&fresh, &FactState::Cached]));
  assert!(!on_cached_frame(false, [&fresh, &stale, &FactState::Loading, &FactState::Unknown]));
  assert!(!on_cached_frame(false, []));
}

/// A layer of a stack of GitHub whose stack is out of line with its chain offers Link GitHub Stack, enabled; one in line
/// offers none (docs/design/github-stacks.md)
#[test]
fn a_layer_whose_stack_is_out_of_line_offers_link_github_stack() {
  let (step, remote) = (ready_step(), remote(PushAction::Push));
  let links = BranchFacts {
    links_stack: true,
    ..facts(&step, &remote)
  };
  let actions = branch_actions(&links);
  let link = actions.iter().find(|action| action.id == ActionId::LinkGithubStack).expect("offered");
  assert_eq!(link.availability, Availability::Enabled);
  assert!(!branch_actions(&facts(&step, &remote)).iter().any(|action| action.id == ActionId::LinkGithubStack));
}

/// The remote of a branch as the sync reads it of git (`LandingRemote`), for the repository `acme/monorepo`
fn remote_of(patronus_host: bool, github: LocalGitHub, push_repository: Option<&str>) -> LandingRemote {
  LandingRemote {
    setting: None,
    patronus_host,
    patronus_default: patronus_host,
    patronus: patronus_host,
    github,
    push_repository: push_repository.map(str::to_owned),
    target: Some("master".to_owned()),
    remote: Some("origin".to_owned()),
    auto_safe_push_groups: Vec::new(),
  }
}

/// The start slots and the pull request slot of a branch of `remote` while Patronus and GitHub stand as `robots` and
/// `pull_requests` say, with the step `step`: the route, how Patronus stands, the listing and the repository each of
/// its own rule, as the session derives them
fn slots(remote: &LandingRemote, robots: &RobotsView, pull_requests: &PullRequestsView, step: &NextStep) -> Vec<(ActionId, Option<ActionBlocker>)> {
  let routed = route(&RouteFacts {
    remote,
    baseline: "origin/master",
    github: GitHubFacts::of_remote(pull_requests, remote),
    rules: TargetRules::Pending,
    refused: None,
    update: None,
    landing_in_flight: false,
  });
  let answered = if robots.head.value.is_some() { FactState::Fresh } else { FactState::Loading };
  let standing = PatronusStanding::of_remote(&robots.head, &answered, remote);
  let status = remote_status("auth");
  let facts = BranchFacts {
    patronus: standing.answer(),
    listing: Listing::of_remote(&pull_requests.head, remote),
    repository: github_repository_known(pull_requests, robots, remote),
    push_route: matches!(routed, LandingRoute::Push { .. }),
    merge_route: merges_on_github(&routed, patronus_lands(robots, remote)),
    remote: Some(&status),
    ..facts(step, &status)
  };
  let slots = [
    SafePush,
    SafePushWithProfile,
    DryRun,
    CheckApprovals,
    PushToBaseline,
    MergePullRequest,
    RequestReview,
    CreatePullRequest,
  ];
  table(&branch_actions(&facts)).into_iter().filter(|(id, _)| slots.contains(id)).collect()
}

/// What Patronus answers of the repository: its robots for a repository on Space, else that the repository is not its
fn robots_answer(patronus_host: bool) -> RobotsView {
  let availability = if patronus_host {
    PatronusAvailability::Available
  } else {
    PatronusAvailability::NotPatronus
  };
  RobotsView {
    head: Fact {
      value: Some(RobotsHead {
        availability,
        github_repository: patronus_host.then(|| "acme/monorepo".to_owned()),
      }),
      state: FactState::Fresh,
      ..Fact::default()
    },
    ..RobotsView::default()
  }
}

/// What GitHub answers: no pull request of acme/monorepo, which the token may write, or that the branches are not on
/// GitHub (the listing answers it with no request)
fn listing_answer(on_github: bool) -> PullRequestsView {
  let availability = if on_github {
    PullRequestAvailability::Available {
      owner: "acme".to_owned(),
      name: "monorepo".to_owned(),
    }
  } else {
    PullRequestAvailability::NotGitHub
  };
  PullRequestsView {
    head: Fact {
      value: Some(availability),
      state: FactState::Fresh,
      ..Fact::default()
    },
    repository: on_github.then(|| "acme/monorepo".to_owned()),
    viewer_permission: on_github.then_some(ViewerPermission::Write),
    ..PullRequestsView::default()
  }
}

/// The slots of the menu of a branch are decided on what git tells at the first view, before Patronus and GitHub
/// answer (`LandingRemote::patronus`, `LandingRemote::github`): their answers only enable a slot or say why it is
/// disabled, and a slot shown never leaves. A local path and a host that is no github.com (nothing configured) have no
/// start and no pull request; Space the starts of Patronus; GitHub the merge of the pull request; a mirror `origin`
/// doesn't push to no merge ever; each repository on GitHub Request Review… and Create Pull Request…, waiting for the
/// listing. There is no host whose GitHub only an answer tells: GitHub is github.com (`crates/github`), and a repository
/// elsewhere is on GitHub only by `branchdeck.githubRepository`, a mirror. Only a remote `brd`'s grouping did not read
/// (no menu shows it) waits for GitHub to name the repository
#[test]
fn the_slots_of_a_branch_are_decided_on_its_remote_before_any_answer_and_never_leave() {
  let monorepo = || LocalGitHub::Repository { name: "acme/monorepo".to_owned() };
  let pending_step = NextStep {
    kind: StepKind::Pending { fact: StepFact::PullRequests },
    safe_push: Some(StepBlocker::Step),
    dry_run: Some(StepBlocker::Step),
    ..ready_step()
  };
  let ready = ready_step();
  let waits = Some(ActionBlocker::Step { blocker: StepBlocker::Step });
  let listing = Some(ActionBlocker::Pending { fact: StepFact::PullRequests });
  let no_open = Some(ActionBlocker::NoOpenPullRequest { unlisted: None });
  // the pull request of the branch: Request Review… and Create Pull Request…, which waits for the listing, then is enabled
  let pull_request_before = || vec![(RequestReview, listing.clone()), (CreatePullRequest, listing.clone())];
  let pull_request_after = || vec![(RequestReview, no_open.clone()), (CreatePullRequest, None)];
  let cases = [
    ("a local path", remote_of(false, LocalGitHub::None, None), vec![], vec![]),
    ("a host that is no github.com", remote_of(false, LocalGitHub::None, None), vec![], vec![]),
    (
      "Space, mirrored to GitHub",
      remote_of(true, monorepo(), None),
      [
        vec![
          (SafePush, waits.clone()),
          (SafePushWithProfile, waits.clone()),
          (DryRun, waits.clone()),
          (CheckApprovals, None),
        ],
        pull_request_before(),
      ]
      .concat(),
      [
        vec![(SafePush, None), (SafePushWithProfile, None), (DryRun, None), (CheckApprovals, None)],
        pull_request_after(),
      ]
      .concat(),
    ),
    (
      "GitHub",
      remote_of(false, monorepo(), Some("acme/monorepo")),
      [vec![(MergePullRequest, waits.clone())], pull_request_before()].concat(),
      [vec![(MergePullRequest, None)], pull_request_after()].concat(),
    ),
    (
      "a GitHub mirror origin doesn't push to",
      remote_of(false, monorepo(), None),
      pull_request_before(),
      pull_request_after(),
    ),
    (
      "a remote brd's grouping did not read",
      remote_of(false, LocalGitHub::Unread, Some("acme/monorepo")),
      vec![(MergePullRequest, waits)],
      [vec![(MergePullRequest, None)], pull_request_after()].concat(),
    ),
  ];
  for (case, remote, before, after) in cases {
    let on_github = remote.github != LocalGitHub::None;
    assert_eq!(
      slots(&remote, &RobotsView::default(), &PullRequestsView::default(), &pending_step),
      before,
      "{case}: before any answer"
    );
    assert_eq!(
      slots(&remote, &robots_answer(remote.patronus_host), &listing_answer(on_github), &ready),
      after,
      "{case}: after the answers"
    );
  }
}

/// openspec/specs/branch/shown-reviews/spec.md, "Reviewer": a shown review of someone else, into the fork point of what
/// landed, is offered no Safe Push (what it shows is in master already), while its Approve and Request Changes stay
#[test]
fn a_shown_review_is_offered_no_safe_push_and_its_review_stays() {
  use crate::actions::{PullRequestFacts, review_actions};
  use ActionId::{Approve, RequestChanges, SafePushPullRequest};
  let actions = review_actions(&PullRequestFacts {
    base: "alice/review/auth/base",
    ..pull_request_to_review()
  });
  assert_eq!(
    (reason_of(&actions, SafePushPullRequest), reason_of(&actions, Approve), reason_of(&actions, RequestChanges)),
    (Some(ActionBlocker::Shown { number: 101 }), None, None)
  );
}

/// The shown review of auth: #12, a draft or open, waiting for alice
fn shown_review(draft: bool) -> ShownReview {
  ShownReview {
    created_at: 0,
    pull_request: PullRequest {
      is_draft: draft,
      base_ref_name: "user/review/auth/base".to_string(),
      ..pull_request("auth", 12)
    },
    reviewers: vec!["alice".to_string()],
    landed: Vec::new(),
    state: if draft {
      ShownState::Draft { landing: false }
    } else {
      ShownState::InReview {
        waiting: vec!["alice".to_string()],
      }
    },
    base_missing: false,
    prefix_missing: false,
  }
}

/// Safe Push and Request Review… and Request Review After Landing… (the mark ahead of time) are offered where a Safe Push
/// of Patronus lands into a GitHub repository, refused as its start would refuse it (a review after landing open
/// already, more than the branch, approvals before landing while no pull request of it holds them; the Safe Push also by
/// what holds it back) and never for nobody to ask, which their pickers ask; a branch whose review is the one after
/// landing offers Request Review… and Close Review… of it instead of the request of a pull request; one marked (a draft)
/// Request Review After Landing… again and Cancel Review After Landing…, beside the request of its own pull request
#[test]
fn a_review_after_landing_is_offered_as_its_start_refuses_it_and_its_open_review_is_asked_and_closed_from_the_row() {
  let status = remote(PushAction::Push);
  let ready = ready_step();
  let reason_of = |facts: BranchFacts<'_>, id: ActionId| table(&branch_actions(&facts)).into_iter().find(|(it, _)| *it == id).map(|(_, reason)| reason);
  let rule = |reason: Reason| Some(Some(ActionBlocker::Rule { reason }));
  assert_eq!(reason_of(facts(&ready, &status), SafePushRequestReview), Some(None), "a ready branch");
  assert_eq!(reason_of(facts(&ready, &status), MarkShownReview), Some(None), "a ready branch is marked ahead of time");
  assert_eq!(reason_of(facts(&ready, &status), CancelShownReview), None, "nothing to cancel");

  let open = shown_review(false);
  let with_review = BranchFacts {
    shown: Some(&open),
    ..facts(&ready, &status)
  };
  assert_eq!(reason_of(with_review.clone(), SafePushRequestReview), rule(Reason::ShowReviewOpen { number: 12 }));
  assert_eq!(
    ids(&branch_actions(&with_review))
      .into_iter()
      .filter(|id| matches!(id, RequestReview | RequestShownReview | CloseShownReview | MarkShownReview | CancelShownReview))
      .collect::<Vec<_>>(),
    [RequestShownReview, CloseShownReview],
    "the review after landing in place of the request of a pull request"
  );
  let draft = shown_review(true);
  let with_draft = BranchFacts {
    shown: Some(&draft),
    ..facts(&ready, &status)
  };
  assert_eq!(reason_of(with_draft.clone(), SafePushRequestReview), Some(None), "a draft whose robot failed starts again");
  assert_eq!(
    (
      reason_of(with_draft.clone(), RequestShownReview),
      reason_of(with_draft.clone(), CloseShownReview),
      reason_of(with_draft.clone(), MarkShownReview),
      reason_of(with_draft, CancelShownReview)
    ),
    (None, None, Some(None), Some(None)),
    "a mark: its reviewers picked again, or canceled"
  );
  // its own pull request beside it: Request Review… is of the pull request, the mark stays
  let pull = pull_request("auth", 7);
  let open_pull = view_of(&pull, false);
  let with_both = BranchFacts {
    shown: Some(&draft),
    pull_request: Some(&pull),
    open_pull_request: Some(&open_pull),
    ..facts(&ready, &status)
  };
  assert_eq!(
    ids(&branch_actions(&with_both))
      .into_iter()
      .filter(|id| matches!(id, RequestReview | RequestShownReview | CloseShownReview | MarkShownReview | CancelShownReview))
      .collect::<Vec<_>>(),
    [RequestReview, MarkShownReview, CancelShownReview]
  );
  assert_eq!(reason_of(with_both, SafePushRequestReview), Some(None), "it starts from the comment of its pull request");

  let lands = ["core".to_string(), "auth".to_string()];
  assert_eq!(
    reason_of(
      BranchFacts {
        lands: &lands,
        ..facts(&ready, &status)
      },
      SafePushRequestReview
    ),
    rule(Reason::ShowLandsStack { lands: lands.to_vec() })
  );
  let group = MissingReviewGroup {
    name: "Code Insight".to_string(),
    needed: Some(1),
    approved_by: Vec::new(),
    requested: Vec::new(),
    suggested: Vec::new(),
    changes_requested_by: Vec::new(),
  };
  let approvals = NextStep {
    row: StepRow::Seven,
    kind: StepKind::CreatePullRequest {
      groups: vec![group],
      stack: None,
      repository: true,
    },
    safe_push: Some(StepBlocker::Step),
    ..ready_step()
  };
  assert_eq!(
    reason_of(facts(&approvals, &status), SafePushRequestReview),
    rule(Reason::ShowNeedsApprovals {
      groups: vec!["Code Insight".to_string()]
    })
  );
  assert_eq!(
    reason_of(facts(&approvals, &status), MarkShownReview),
    rule(Reason::ShowNeedsApprovals {
      groups: vec!["Code Insight".to_string()]
    })
  );
  let syncing = NextStep {
    safe_push: Some(StepBlocker::Syncing),
    ..ready_step()
  };
  assert_eq!(
    reason_of(facts(&syncing, &status), SafePushRequestReview),
    Some(Some(ActionBlocker::Step { blocker: StepBlocker::Syncing }))
  );
  // the mark waits for no robot: it starts nothing
  assert_eq!(reason_of(facts(&syncing, &status), MarkShownReview), Some(None));
  // where it never applies: no GitHub repository, off Patronus, a push into the target
  for (of, facts) in [
    (
      "no GitHub repository",
      BranchFacts {
        repository: false,
        ..facts(&ready, &status)
      },
    ),
    (
      "off Patronus",
      BranchFacts {
        patronus: PatronusAnswer::NotPatronus,
        ..facts(&ready, &status)
      },
    ),
    (
      "a push into the target",
      BranchFacts {
        push_route: true,
        ..facts(&ready, &status)
      },
    ),
  ] {
    assert_eq!(reason_of(facts.clone(), SafePushRequestReview), None, "{of}");
    assert_eq!(reason_of(facts, MarkShownReview), None, "{of}");
  }
}

/// A branch that landed and left the table (a row of the Landed island) offers Request Review After Landing…, refused
/// without Patronus or GitHub, with its review after landing there already, and while nothing tells the commit that
/// landed it; on a frame nobody checked it waits for the first sync
#[test]
fn a_branch_that_landed_and_left_the_table_offers_its_review_after_landing_refused_without_what_it_opens_on() {
  use crate::actions::{LandedBranchFacts, landed_actions};
  let facts = LandedBranchFacts {
    name: "auth",
    patronus: true,
    repository: true,
    shown: None,
    landed: true,
    cached: false,
  };
  assert_eq!(table(&landed_actions(&facts)), [(MarkShownReview, None)]);
  let review = shown_review(false);
  let rule = |reason: Reason| Some(ActionBlocker::Rule { reason });
  for (facts, reason) in [
    (LandedBranchFacts { patronus: false, ..facts }, Reason::ShowNeedsPatronus),
    (LandedBranchFacts { repository: false, ..facts }, Reason::NotOnGitHub),
    (LandedBranchFacts { shown: Some(&review), ..facts }, Reason::ShowReviewOpen { number: 12 }),
    (LandedBranchFacts { landed: false, ..facts }, Reason::ShowNothingLanded { branch: "auth".to_owned() }),
  ] {
    assert_eq!(table(&landed_actions(&facts)), [(MarkShownReview, rule(reason))]);
  }
  assert_eq!(
    table(&landed_actions(&LandedBranchFacts { cached: true, ..facts })),
    [(MarkShownReview, Some(ActionBlocker::Cached))]
  );
}

/// "Safe Push With Profile…" stays offered while the Safe Push of the branch runs on its commit: a profile the user
/// chose replaces it, as a restart with that profile; "Safe Push" and "Dry Run" stay refused by it, and a robot of a
/// Dry Run or one being canceled refuses the profile too
#[test]
fn safe_push_with_profile_replaces_the_safe_push_running_on_the_commit() {
  let status = remote(PushAction::Push);
  let running = |mode: PatronusPushMode, canceling: bool| {
    let blocker = StepBlocker::Rule {
      reason: Reason::LastCommit {
        robot_id: "run".to_string(),
        mode,
        canceling,
      },
    };
    NextStep {
      safe_push: Some(blocker.clone()),
      dry_run: Some(blocker),
      ..ready_step()
    }
  };
  let step = running(PatronusPushMode::RebaseAutosquash, false);
  let actions = branch_actions(&facts(&step, &status));
  assert_eq!(reason_of(&actions, SafePushWithProfile), None);
  assert!(reason_of(&actions, SafePush).is_some() && reason_of(&actions, DryRun).is_some());
  for step in [running(PatronusPushMode::DryRun, false), running(PatronusPushMode::RebaseAutosquash, true)] {
    assert!(reason_of(&branch_actions(&facts(&step, &status)), SafePushWithProfile).is_some());
  }
}
