use crate::http_budget_test::TIP;
use crate::land_execute::land_execute_test::{ALPHA, ALPHA_REMOTE, Fixture, fixture};
use crate::land_execute::{Accepted, Planned, PushLease, PushedRef, Steps, run_planned};
use crate::pull_request::{PullRequestFacts, create_planned, pull_request_request, retarget_request, review_planned};
use crate::robot::robot_test::{Sources, running};
use crate::witness::{Witness, read_refs};
use domain_policy::admission::admit;
use domain_types::GroupedBranchInfo;
use domain_types::fixtures::{grouped_branch, missing_approvals, pull_request, stack_held, stack_landed_by_own, stack_robot, whole_stack_view};
use domain_types::landing::{PlannedEffect, Subject};
use domain_types::operation::{Admission, CreatePullRequest, EffectStatus, Fingerprint, Intent, OperationId, OperationResult, Plan, PullRequestField, Resource, RunningMove};
use domain_types::patronus::{PatronusPushMode, PatronusRobot, PatronusRobotStatus, Person, ReviewReadiness, ReviewReadinessBranch};
use domain_types::pull_request::{PullRequest, PullRequestState};
use domain_types::reason::Reason;
use domain_types::repository_view::{PatronusView, RestartAction};
use domain_types::session::{Fact, FactState, GitHubLayer, SubjectReadiness};
use domain_types::stack::{BranchStack, StackBranchState, StackBranchUpdate};
use github::fake_github::{FakeAnswer, FakeGitHub, start_fake_service};
use pretty_assertions::assert_eq;
use repository_model::branch_table::RemoteFact;
use repository_model::derive::ActionPushView;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;
use sync_core::github_repository::GitHubRepository;

const AUTH: &str = "refs/heads/user/virtual/auth";
const AUTH_REMOTE: &str = "refs/remotes/origin/user/virtual/auth";

/// The sources of `auth` at `TIP` whose remote branch is at "older" (`up_to_date`: it has the branch), without robots
fn sources(up_to_date: bool) -> Sources {
  Sources::new(Some("older"), up_to_date, Vec::new(), RestartAction::Restart)
}

/// The push of `branches` the button of auth makes (`derive::action_push_of`)
pub(crate) fn pushes(branches: &[&str], blocker: Option<Reason>) -> ActionPushView {
  ActionPushView {
    branches: branches.iter().map(|branch| (*branch).to_owned()).collect(),
    blocker,
  }
}

pub(crate) fn create(on_github: bool) -> CreatePullRequest {
  CreatePullRequest {
    subject: Subject::branch("auth"),
    title: "Add auth".to_owned(),
    body: "b".to_owned(),
    assign_self: true,
    reviewers: vec!["bob".to_owned()],
    on_github,
  }
}

pub(crate) fn created(sources: &Sources, push: ActionPushView, create: &CreatePullRequest) -> Planned {
  created_landed(sources, push, create, false)
}

/// `created` of a subject that landed all of it, as its next step says, or not (`landed`)
fn created_landed(sources: &Sources, push: ActionPushView, create: &CreatePullRequest, landed: bool) -> Planned {
  sources
    .with(|sources| {
      create_planned(
        &PullRequestFacts {
          sources,
          push,
          rebased: false,
          landed,
        },
        create,
      )
    })
    .unwrap()
}

/// The creation of the pull request of a layer of a stack of GitHub (docs/design/github-stacks.md) opens the pull
/// requests of the layers below it that have none first, bottom first, each into the branch below it, the bottom into the
/// target; its own goes into its parent's branch, and the stack is linked last over the open pull requests of the chain
#[test]
fn the_creation_of_a_layer_opens_the_layers_below_it_its_own_into_its_parent_and_links_the_stack() {
  let mut lagging = sources(false);
  let open = PullRequest {
    head_ref_name: "user/virtual/root".to_owned(),
    ..pull_request("root", 5)
  };
  lagging.pull_requests.pull_requests.insert("root".to_owned(), open.clone());
  let chain = vec!["base".to_owned(), "root".to_owned(), "auth".to_owned()];
  lagging.github_layers.insert(
    "auth".to_owned(),
    GitHubLayer {
      chain: chain.clone(),
      parent: Some("root".to_owned()),
      creates: vec!["base".to_owned()],
    },
  );
  let planned = created(&lagging, pushes(&["auth"], None), &create(false));
  assert_eq!(
    planned.plan.effects[1..],
    [
      PlannedEffect::CreateLayerPullRequest {
        branch: "base".to_owned(),
        base: "master".to_owned(),
      },
      PlannedEffect::CreatePullRequest {
        base: Some("user/virtual/root".to_owned()),
      },
      PlannedEffect::LinkStack { chain, join: false },
    ]
  );
  assert_eq!(planned.stack_pull_requests, BTreeMap::from([("root".to_owned(), open)]));
  // "Continue on GitHub" opens the one form: the push and the wait for the mirror, as of any branch
  let on_github = created(&lagging, pushes(&["auth"], None), &create(true));
  assert!(matches!(on_github.plan.effects[..], [PlannedEffect::Push { .. }, PlannedEffect::WaitForMirror { .. }]));
}

/// A creation of a branch its remote lags pushes it first, on the tips it was planned on, then opens the pull request;
/// with "Continue on GitHub" it waits for GitHub to have the branch instead, and without a push it has nothing to wait
/// for. A push that can't be made for the user refuses it; a pull request of what it pushes into a virtual branch goes
/// into the target first (D3a); a branch that has an open or a merged pull request is refused a second one
#[test]
fn a_creation_pushes_first_what_the_remote_lacks_then_opens_the_pull_request() {
  let lagging = sources(false);
  let planned = created(&lagging, pushes(&["auth"], None), &create(false));
  let push = PlannedEffect::Push {
    branches: vec!["auth".to_owned()],
    force: false,
  };
  assert_eq!(planned.plan.effects, [push.clone(), PlannedEffect::CreatePullRequest { base: None }]);
  assert_eq!(planned.plan.blockers, [] as [Reason; 0]);
  let refs = [(AUTH.to_owned(), Some(TIP.to_owned())), (AUTH_REMOTE.to_owned(), Some("older".to_owned()))];
  assert_eq!(planned.witness.refs, refs.into_iter().collect());
  assert_eq!((planned.source_ref.as_str(), planned.plan.lands.len()), (AUTH, 0));
  let on_github = created(&lagging, pushes(&["auth"], None), &create(true));
  let wait = PlannedEffect::WaitForMirror {
    branch: "user/virtual/auth".to_owned(),
  };
  assert_eq!(on_github.plan.effects, [push, wait]);

  let pushed = sources(true);
  assert_eq!(
    created(&pushed, pushes(&[], None), &create(false)).plan.effects,
    [PlannedEffect::CreatePullRequest { base: None }]
  );
  assert_eq!(created(&pushed, pushes(&[], None), &create(true)).plan.effects, [] as [PlannedEffect; 0]);

  let drops = Reason::DropsRemote {
    subject: Subject::branch("auth"),
    behind: 2,
  };
  assert_eq!(
    created(&lagging, pushes(&["auth"], Some(drops.clone())), &create(false)).plan.blockers,
    std::slice::from_ref(&drops)
  );
  // a branch whose push asks first sends nothing, and refuses the creation: its pull request would show the remote's
  assert_eq!(created(&lagging, pushes(&[], Some(drops.clone())), &create(false)).plan.blockers, [drops]);

  let mut into_parent = lagging;
  let parent = PullRequest {
    base_ref_name: "user/virtual/base".to_owned(),
    ..pull_request("auth", 7)
  };
  into_parent.pull_requests.pull_requests.insert("auth".to_owned(), parent);
  let retargeted = created(&into_parent, pushes(&["auth"], None), &create(false));
  assert_eq!(
    retargeted.plan.effects.first(),
    Some(&PlannedEffect::Retarget {
      branch: "auth".to_owned(),
      number: 7,
      from: "user/virtual/base".to_owned(),
      to: "master".to_owned(),
    })
  );
  assert!(retargeted.witness.pull_requests.contains_key(&7), "the pull request it retargets is of its witness");
  // never a second pull request of a branch whose pull request refuses one (`creation_blocker`), before the push: an
  // open one, a merged one that landed it; one merged into the target with commits after it, one merged into a parent's
  // branch and a closed one leave the way to a new one
  assert_eq!(retargeted.plan.blockers, [Reason::PullRequestOpen { number: 7 }]);
  for (state, base, landed, blockers) in [
    (PullRequestState::Merged, "master", true, vec![Reason::PullRequestMerged { number: 7 }]),
    (PullRequestState::Merged, "master", false, Vec::new()),
    (PullRequestState::Merged, "user/virtual/base", false, Vec::new()),
    (PullRequestState::Closed, "master", false, Vec::new()),
  ] {
    let mut listed = sources(false);
    let pull_request = PullRequest {
      state,
      base_ref_name: base.to_owned(),
      ..pull_request("auth", 7)
    };
    listed.pull_requests.pull_requests.insert("auth".to_owned(), pull_request);
    assert_eq!(
      created_landed(&listed, pushes(&["auth"], None), &create(false), landed).plan.blockers,
      blockers,
      "{state:?} into {base}, landed {landed}"
    );
  }
}

/// The sources of the whole stack of auth (side on it): its stack branch built, on the remote behind its build; side has
/// a commit `s2` since `s1` while `grown`, and is parked while `parked`; the Patronus view `view`, derived for another
/// table, with the robots `robots` as they are now
fn stack_sources(view: PatronusView, robots: Vec<PatronusRobot>, grown: bool, parked: bool) -> Sources {
  let mut stack = Sources::new(Some("older"), false, robots, RestartAction::Restart);
  let side = GroupedBranchInfo {
    stack: Some(BranchStack {
      declared_parent: Some("auth".to_owned()),
      effective_base: Some("auth".to_owned()),
      ..BranchStack::default()
    }),
    ..grouped_branch("side", if grown { &["s2", "s1"] } else { &["s1"] })
  };
  stack.table.branches.insert(0, side);
  stack.table.stack_branches.push(StackBranchUpdate {
    root: "auth".to_owned(),
    branch_name: "user/stack/auth".to_owned(),
    members: vec!["auth".to_owned(), "side".to_owned()],
    commit_count: 2,
    my_email: None,
    state: StackBranchState::Built,
    tip: Some("stack-tip".to_owned()),
    blocked_by: None,
    conflict: None,
    error: None,
    remote: None,
  });
  stack.table.remote.stacks.insert(
    "auth".to_owned(),
    RemoteFact {
      remote_tip: Some("older-stack".to_owned()),
      known: true,
      ..RemoteFact::default()
    },
  );
  if parked {
    stack.table.parked.insert("side".to_owned(), "waits".to_owned());
  }
  stack.view = view;
  stack
}

/// The view of the whole stack of auth of another table: what its robot `whole` landed of auth (`a1`) and side (`s1`)
/// while `landed`, and `hold`, what that view decided holds the stack branch
fn stack_view(landed: bool, hold: Option<Reason>) -> PatronusView {
  let branches = [("auth", vec!["a1".to_owned()]), ("side", vec!["s1".to_owned()])];
  whole_stack_view("auth", "whole", if landed { &branches } else { &[] }, hold)
}

/// The robot `whole` of the whole stack of auth with `status`
fn whole_robot(status: PatronusRobotStatus) -> PatronusRobot {
  PatronusRobot {
    finish_time: (status == PatronusRobotStatus::Success).then_some(20),
    ..stack_robot("whole", "auth", status, "older-stack")
  }
}

/// Why the creation of the pull request of the whole stack of auth can't push its stack branch first, over `sources`
fn stack_creation_blockers(sources: &Sources) -> Vec<Reason> {
  let create = CreatePullRequest {
    subject: Subject::whole_stack("auth"),
    ..create(false)
  };
  created(sources, ActionPushView::default(), &create).plan.blockers
}

/// The push a pull request of a whole stack makes first decides what holds its stack branch of the table and the robots
/// as they are (`Holds::stack_hold`), never as a view of another table decided it: every branch landed, until side has a
/// commit since; side parked since the view; its own robot while it runs, not once it ended
#[test]
fn the_pull_request_of_a_whole_stack_pushes_its_stack_branch_by_the_table_as_it_is() {
  let every_branch_landed = stack_landed_by_own("auth", "whole");
  let merged = |grown| {
    stack_sources(
      stack_view(true, Some(every_branch_landed.clone())),
      vec![whole_robot(PatronusRobotStatus::Success)],
      grown,
      false,
    )
  };
  assert_eq!(
    stack_creation_blockers(&merged(false)),
    std::slice::from_ref(&every_branch_landed),
    "the table the view was derived for"
  );
  assert_eq!(stack_creation_blockers(&merged(true)), [] as [Reason; 0], "side has a commit since the view");

  let before_the_park = stack_sources(stack_view(false, None), Vec::new(), false, true);
  assert_eq!(
    stack_creation_blockers(&before_the_park),
    [Reason::StackParked {
      root: "auth".to_owned(),
      member: "side".to_owned(),
    }]
  );

  let running = stack_held("auth", "whole");
  let held = |status| stack_sources(stack_view(false, Some(running.clone())), vec![whole_robot(status)], false, false);
  assert_eq!(stack_creation_blockers(&held(PatronusRobotStatus::Running)), std::slice::from_ref(&running));
  assert_eq!(
    stack_creation_blockers(&held(PatronusRobotStatus::Failure)),
    [] as [Reason; 0],
    "its robot ended since the view"
  );
}

/// Create Pull Request… pushes a subject only rebuilt on a newer baseline first, so the builds of the new pull request
/// test the current baseline: its branch by the push the rules order with the consent (`action_push_of` with
/// `rebased`, which only the creation passes, never a review request), a stack branch of a whole stack by its remote fact;
/// with "Continue on GitHub" the push is waited for on GitHub (`WaitForMirror`)
#[test]
fn a_creation_pushes_a_subject_only_rebuilt_on_a_newer_baseline_first_and_a_review_request_does_not() {
  let mut asked = Vec::new();
  let mut plan_of = |intent: &Intent| {
    sources(true).with(|sources| {
      crate::pull_request::planned_of(
        sources,
        |name, rebased| {
          asked.push((name.to_owned(), rebased));
          if rebased { pushes(&["auth"], None) } else { pushes(&[], None) }
        },
        |_| false,
        intent,
      )
    })
  };
  let planned = plan_of(&Intent::CreatePullRequest(create(true))).unwrap();
  assert!(
    matches!(&planned.plan.effects[..], [PlannedEffect::Push { branches, .. }, PlannedEffect::WaitForMirror { .. }] if branches == &["auth"]),
    "{:?}",
    planned.plan.effects
  );
  let review = Intent::RequestReview {
    subject: Subject::branch("auth"),
    reviewers: vec!["bob".to_owned()],
    push_first: false,
  };
  let _ = plan_of(&review);
  assert_eq!(asked, [("auth".to_owned(), true), ("auth".to_owned(), false)]);

  let mut stack = stack_sources(stack_view(false, None), Vec::new(), false, false);
  stack.table.remote.stacks.insert(
    "auth".to_owned(),
    RemoteFact {
      remote_tip: Some("older-stack".to_owned()),
      known: true,
      up_to_date: true,
      older_base: true,
      ..RemoteFact::default()
    },
  );
  let create_stack = CreatePullRequest {
    subject: Subject::whole_stack("auth"),
    ..create(true)
  };
  let planned = stack.with(|sources| {
    create_planned(
      &PullRequestFacts {
        sources,
        push: ActionPushView::default(),
        rebased: true,
        landed: false,
      },
      &create_stack,
    )
  });
  let effects = planned.unwrap().plan.effects;
  assert!(
    matches!(&effects[..], [PlannedEffect::Push { branches, .. }, PlannedEffect::WaitForMirror { .. }] if branches == &["auth"]),
    "{effects:?}"
  );
  let without = stack.with(|sources| {
    create_planned(
      &PullRequestFacts {
        sources,
        push: ActionPushView::default(),
        rebased: false,
        landed: false,
      },
      &create_stack,
    )
  });
  assert_eq!(without.unwrap().plan.effects, [] as [PlannedEffect; 0], "nothing to push or wait for");
}

/// The creation of the pull request of a whole stack follows the one rule of a new pull request (`creation_blocker`) on
/// the pull request of the stack: refused beside an open one and beside a merged one that landed the stack, before its
/// push; a merged one that did not land it and a closed one let a new one repeat it
#[test]
fn the_creation_of_the_pull_request_of_a_whole_stack_is_refused_beside_an_open_one_or_a_merged_one_that_landed_it() {
  let create = CreatePullRequest {
    subject: Subject::whole_stack("auth"),
    ..create(false)
  };
  for (state, landed, blockers) in [
    (PullRequestState::Open, false, vec![Reason::PullRequestOpen { number: 9 }]),
    (PullRequestState::Merged, true, vec![Reason::PullRequestMerged { number: 9 }]),
    (PullRequestState::Merged, false, Vec::new()),
    (PullRequestState::Closed, false, Vec::new()),
  ] {
    let mut stack = stack_sources(stack_view(false, None), Vec::new(), false, false);
    let listed = PullRequest {
      state,
      head_ref_name: "user/stack/auth".to_owned(),
      ..pull_request("auth", 9)
    };
    stack.pull_requests.stack_pull_requests.insert("auth".to_owned(), listed);
    assert_eq!(
      created_landed(&stack, ActionPushView::default(), &create, landed).plan.blockers,
      blockers,
      "{state:?}, landed {landed}"
    );
  }
}

/// The readiness of auth: Code Insight hasn't approved, Patronus suggests `login` (none: no GitHub login)
fn missing_code_owner(login: Option<&str>) -> Fact<SubjectReadiness> {
  let ReviewReadiness::Missing { mut groups, not_counted, reason } = missing_approvals("Code Insight", Some(1)) else {
    unreachable!()
  };
  groups[0].suggested = vec![Person {
    login: login.map(str::to_owned),
    full_name: Some("Priya Shah".to_owned()),
  }];
  Fact {
    value: Some(SubjectReadiness {
      ask: ReviewReadinessBranch::starting_from("auth".to_owned(), None, TIP.to_owned(), None),
      requirement: None,
      readiness: ReviewReadiness::Missing { groups, not_counted, reason },
    }),
    state: FactState::Fresh,
    seq: 1,
    observed_at: 0,
  }
}

/// The sources of auth with its open pull request #7 into the target and the readiness `readiness`
fn reviewed(up_to_date: bool, readiness: Option<Fact<SubjectReadiness>>) -> Sources {
  let mut sources = sources(up_to_date);
  sources.pull_requests.pull_requests.insert("auth".to_owned(), pull_request("auth", 7));
  sources.readiness.extend(readiness.map(|fact| ("auth".to_owned(), fact)));
  sources
}

fn requested(sources: &Sources, push: ActionPushView, reviewers: &[&str], push_first: bool) -> Option<Planned> {
  let reviewers: Vec<String> = reviewers.iter().map(|login| (*login).to_owned()).collect();
  sources.with(|sources| {
    review_planned(
      &PullRequestFacts {
        sources,
        push,
        rebased: false,
        landed: false,
      },
      &Subject::branch("auth"),
      &reviewers,
      push_first,
    )
  })
}

fn ask(reviewers: &[&str]) -> PlannedEffect {
  PlannedEffect::RequestReviewers {
    number: 7,
    reviewers: reviewers.iter().map(|login| (*login).to_owned()).collect(),
  }
}

/// A review request asks whom it is told, else the code owner Request Review… preselects; one of a branch its remote
/// lags pushes first only when told to (D5), else `NeedsPush` refuses it; a draft, a choice of nobody, a branch without
/// an open pull request have no request to make
#[test]
fn a_review_request_pushes_first_only_when_told_to_and_asks_the_preselected_code_owner() {
  let pushed = reviewed(true, Some(missing_code_owner(Some("pshah"))));
  let planned = requested(&pushed, pushes(&[], None), &[], false).unwrap();
  assert_eq!((planned.plan.effects.as_slice(), planned.plan.pull_request), (&[ask(&["pshah"])][..], Some(7)));
  assert_eq!(planned.plan.blockers, [] as [Reason; 0]);
  let told = requested(&pushed, pushes(&[], None), &["alice", " Alice ", "bob"], false).unwrap();
  assert_eq!(told.plan.effects, [ask(&["alice", "bob"])]);

  let lagging = reviewed(false, Some(missing_code_owner(Some("pshah"))));
  let refused = requested(&lagging, pushes(&["auth"], None), &[], false).unwrap();
  assert_eq!(refused.plan.blockers, [Reason::NeedsPush { branch: "auth".to_owned() }]);
  let first = requested(&lagging, pushes(&["auth"], None), &[], true).unwrap();
  let push = PlannedEffect::Push {
    branches: vec!["auth".to_owned()],
    force: false,
  };
  assert_eq!((first.plan.effects, first.plan.blockers), (vec![push, ask(&["pshah"])], Vec::new()));

  let no_login = reviewed(true, Some(missing_code_owner(None)));
  let groups = vec!["Code Insight".to_owned()];
  assert_eq!(requested(&no_login, pushes(&[], None), &[], false).unwrap().plan.blockers, [Reason::NoReviewer { groups }]);
  let mut draft = reviewed(true, None);
  draft.pull_requests.pull_requests.get_mut("auth").unwrap().is_draft = true;
  assert_eq!(
    requested(&draft, pushes(&[], None), &["alice"], false).unwrap().plan.blockers,
    [Reason::Draft { number: 7 }]
  );
  assert!(requested(&sources(true), pushes(&[], None), &["alice"], false).is_none(), "no open pull request");
}

/// A review request holds the reviewers of its pull request: a retarget of it runs beside, unless its push retargets the
/// pull request too, which holds its base and waits for the retarget to be decided again over what it left. A creation
/// holds the head of its subject: the same click again joins it, another text waits for it
#[test]
fn a_review_request_waits_for_a_retarget_of_its_pull_request_only_when_its_push_retargets_it() {
  let retarget = retarget_request(7);
  let runs = [running("retarget", &retarget)];
  let plain = requested(&reviewed(true, None), pushes(&[], None), &["alice"], false).unwrap();
  let request = pull_request_request(&plain.plan.intent, Some(&plain));
  let reviewers = Resource::PullRequest {
    number: 7,
    field: PullRequestField::Reviewers,
  };
  assert_eq!(request.resources, [reviewers]);
  assert_eq!(
    request.moves,
    [RunningMove::RequestingReview {
      subject: "auth".to_owned(),
      number: 7
    }]
  );
  assert_eq!(admit(&runs, &request.intent, &request.resources), Admission::Run);

  let mut into_parent = reviewed(false, None);
  into_parent.pull_requests.pull_requests.get_mut("auth").unwrap().base_ref_name = "user/virtual/base".to_owned();
  let retargets = requested(&into_parent, pushes(&["auth"], None), &["alice"], true).unwrap();
  assert!(
    matches!(retargets.plan.effects[0], PlannedEffect::Retarget { number: 7, .. }),
    "{:?}",
    retargets.plan.effects
  );
  let request = pull_request_request(&retargets.plan.intent, Some(&retargets));
  let base = Resource::PullRequest {
    number: 7,
    field: PullRequestField::Base,
  };
  assert!(request.resources.contains(&base), "{:?}", request.resources);
  let queued = Admission::Queue {
    op: OperationId("retarget".to_owned()),
  };
  assert_eq!(admit(&runs, &request.intent, &request.resources), queued);

  let creation = created(&sources(false), pushes(&["auth"], None), &create(false));
  let request = pull_request_request(&creation.plan.intent, Some(&creation));
  assert_eq!(
    request.resources,
    [Resource::Ref {
      name: "user/virtual/auth".to_owned()
    }]
  );
  assert_eq!(request.moves, [RunningMove::CreatingPullRequest { subject: "auth".to_owned() }]);
  let runs = [running("create", &request)];
  let joined = Admission::Join {
    op: OperationId("create".to_owned()),
  };
  assert_eq!(admit(&runs, &request.intent, &request.resources), joined);
  let other = Intent::CreatePullRequest(CreatePullRequest {
    title: "Add the auth".to_owned(),
    ..create(false)
  });
  let queued = Admission::Queue {
    op: OperationId("create".to_owned()),
  };
  assert_eq!(admit(&runs, &other, &request.resources), queued);
}

const PULLS: &str = "/repos/acme/monorepo/pulls";

/// The fixture of a start (`alpha` not on the bare origin yet) with the fake GitHub of `acme/monorepo`, which knows the
/// user `me`
async fn on_github() -> (Fixture, Arc<FakeGitHub>) {
  let mut fixture = fixture().await;
  let (fake, github) = start_fake_service("t").await;
  fake.answer("GET", "/user", FakeAnswer::ok(json!({"login": "me"})));
  let repository = GitHubRepository {
    owner: "acme".to_owned(),
    name: "monorepo".to_owned(),
  };
  fixture.services.github = Some((Arc::new(github), repository));
  (fixture, fake)
}

/// The plan of `intent` of alpha with `effects`, planned on the tips of alpha and its remote branch read now; its push
/// sends alpha
fn alpha_planned(fixture: &Fixture, intent: Intent, effects: Vec<PlannedEffect>) -> Planned {
  let pushes = effects.iter().any(|effect| matches!(effect, PlannedEffect::Push { .. }));
  let names = [ALPHA.to_owned(), ALPHA_REMOTE.to_owned()];
  let refs = if pushes {
    read_refs(&fixture.services.git, &fixture.services.repository_path, &names).unwrap()
  } else {
    BTreeMap::new()
  };
  let number = matches!(intent, Intent::RequestReview { .. }).then_some(7);
  Planned {
    plan: Plan {
      exits: Vec::new(),
      intent,
      fingerprint: Fingerprint("planned".to_owned()),
      lands: Vec::new(),
      effects,
      confirmations: Vec::new(),
      blockers: Vec::new(),
      waits: Vec::new(),
      alternatives: None,
      pull_request: number,
      approvals_skipped_by: None,
    },
    witness: Witness::of(refs, &[], &[]),
    pushes: pushes
      .then(|| PushedRef {
        homes: Vec::new(),
        name: "alpha".to_owned(),
        full_name: "test/virtual/alpha".to_owned(),
        parent_ref: None,
        whole_stack: false,
        unapplied: false,
        up_to: None,
        lease: PushLease::Frozen,
        my_email: None,
      })
      .into_iter()
      .collect(),
    source_ref: ALPHA.to_owned(),
    merge_request: None,
    notes: Vec::new(),
    subject: Subject::branch("alpha"),
    mode: PatronusPushMode::RebaseAutosquash,
    stack_pull_requests: BTreeMap::new(),
  }
}

/// Runs `planned` on the host of the fixture, accepted as planned: how it went, and what it told the host
async fn run(fixture: &Fixture, planned: Planned) -> (crate::land_execute::Started, Vec<String>) {
  let host = Fixture::host(planned.clone());
  let accepted = Accepted {
    fingerprint: Fingerprint("planned".to_owned()),
    confirmations: Vec::new(),
  };
  let started = run_planned(&host, &fixture.services, &Steps::none(), OperationId("op".to_owned()), planned, &accepted, false)
    .await
    .unwrap();
  (started, host.told())
}

/// The writes of the fake GitHub, in their order: `METHOD path`
fn writes(fake: &FakeGitHub) -> Vec<String> {
  fake
    .requests()
    .iter()
    .filter(|request| request.method != "GET")
    .map(|request| format!("{} {}", request.method, request.path))
    .collect()
}

fn alpha_creation(on_github: bool) -> Intent {
  Intent::CreatePullRequest(CreatePullRequest {
    subject: Subject::branch("alpha"),
    on_github,
    ..create(false)
  })
}

/// The pull request #12 of alpha, as GitHub's REST answers it
fn alpha_pull_request() -> Value {
  json!({"number": 12, "title": "Add auth", "html_url": "https://github.com/acme/monorepo/pull/12", "state": "open", "draft": false,
    "head": {"ref": "test/virtual/alpha", "sha": "1111"}, "base": {"ref": "master"}, "updated_at": "2026-10-14T09:30:00Z",
    "user": {"login": "me"}, "requested_reviewers": []})
}

/// A creation again while GitHub's search doesn't list the pull request yet (a retry after a timeout, the app and `bd`
/// at once): GitHub refuses a second one of the head, and the REST list of the head finds the first, `created: false`,
/// which goes into the session
#[tokio::test(flavor = "multi_thread")]
async fn a_creation_again_finds_the_pull_request_the_search_does_not_list_yet() {
  let (fixture, fake) = on_github().await;
  let exists = json!({"resource": "PullRequest", "code": "custom", "message": "A pull request already exists for acme:test/virtual/alpha."});
  fake.answer("POST", PULLS, FakeAnswer::status(422, json!({"message": "Validation Failed", "errors": [exists]})));
  fake.answer("GET", PULLS, FakeAnswer::ok(json!([alpha_pull_request()])));
  let planned = alpha_planned(&fixture, alpha_creation(false), vec![PlannedEffect::CreatePullRequest { base: None }]);
  let (started, told) = run(&fixture, planned).await;
  assert_eq!(started.outcome.effects[0].status, EffectStatus::Done);
  let OperationResult::PullRequest(created) = &started.outcome.result else {
    panic!("{:?}", started.outcome.result)
  };
  assert_eq!((created.created, created.pull_request.number), (false, 12));
  assert_eq!(writes(&fake), [format!("POST {PULLS}")], "nothing is assigned or asked of the one it found");
  assert!(told.iter().any(|told| told.starts_with("pull request Created")), "{told:?}");
  assert_eq!(started.outcome.news_key, None);
}

/// A review request of a branch its remote lags retargets its pull request into the target first, then pushes, then
/// asks whom its plan names: the PATCH of the base before the request of the reviewers, whom GitHub asked into the
/// session
#[tokio::test(flavor = "multi_thread")]
async fn a_review_request_retargets_and_pushes_first_then_asks_whom_its_plan_names() {
  let (fixture, fake) = on_github().await;
  fake.answer("PATCH", &format!("{PULLS}/7"), FakeAnswer::ok(json!({})));
  fake.answer(
    "POST",
    &format!("{PULLS}/7/requested_reviewers"),
    FakeAnswer::status(201, json!({"number": 7, "requested_reviewers": [{"login": "bob"}]})),
  );
  let intent = Intent::RequestReview {
    subject: Subject::branch("alpha"),
    reviewers: vec!["bob".to_owned()],
    push_first: true,
  };
  let effects = vec![
    PlannedEffect::Retarget {
      branch: "alpha".to_owned(),
      number: 7,
      from: "test/virtual/base".to_owned(),
      to: "master".to_owned(),
    },
    PlannedEffect::Push {
      branches: vec!["alpha".to_owned()],
      force: false,
    },
    PlannedEffect::RequestReviewers {
      number: 7,
      reviewers: vec!["bob".to_owned()],
    },
  ];
  let (started, told) = run(&fixture, alpha_planned(&fixture, intent, effects)).await;
  let statuses: Vec<&EffectStatus> = started.outcome.effects.iter().map(|record| &record.status).collect();
  assert_eq!(statuses, [&EffectStatus::Done; 3]);
  assert_eq!(writes(&fake), [format!("PATCH {PULLS}/7"), format!("POST {PULLS}/7/requested_reviewers")]);
  assert!(fixture.remote_alpha().is_some(), "the push went before the request");
  let OperationResult::Reviewers(requested) = &started.outcome.result else {
    panic!("{:?}", started.outcome.result)
  };
  assert_eq!(requested.requested, ["bob"]);
  assert!(told.iter().any(|told| told.starts_with("pull request ReviewersRequested")), "{told:?}");
}

/// "Continue on GitHub" pushes what the pull request needs and waits until GitHub has the branch, whose form the page
/// opens then; nothing is written to GitHub
#[tokio::test(flavor = "multi_thread")]
async fn continue_on_github_pushes_and_waits_until_github_has_the_branch() {
  let (fixture, fake) = on_github().await;
  fake.answer(
    "GET",
    "/repos/acme/monorepo/branches/test/virtual/alpha",
    FakeAnswer::ok(json!({"name": "test/virtual/alpha"})),
  );
  let effects = vec![
    PlannedEffect::Push {
      branches: vec!["alpha".to_owned()],
      force: false,
    },
    PlannedEffect::WaitForMirror {
      branch: "test/virtual/alpha".to_owned(),
    },
  ];
  let (started, _) = run(&fixture, alpha_planned(&fixture, alpha_creation(true), effects)).await;
  let statuses: Vec<&EffectStatus> = started.outcome.effects.iter().map(|record| &record.status).collect();
  assert_eq!(statuses, [&EffectStatus::Done; 2]);
  assert!(fixture.remote_alpha().is_some());
  assert_eq!(writes(&fake), [] as [String; 0]);
  assert_eq!(started.outcome.result, OperationResult::None);
}

/// The link of a stack of GitHub after the creation of its layers makes the stack of their pull requests, bottom first
/// (`POST stacks`); GitHub's refusal of it fails the effect and leaves the pull requests as they are
#[tokio::test(flavor = "multi_thread")]
async fn the_link_of_a_stack_makes_the_stack_of_its_layers() {
  let (fixture, fake) = on_github().await;
  let stacks = "/repos/acme/monorepo/stacks";
  fake.answer(
    "POST",
    stacks,
    FakeAnswer::status(
      201,
      json!({"number": 13, "open": true, "base": {"ref": "master"}, "pull_requests": [{"number": 11}, {"number": 12}]}),
    ),
  );
  let layer = |branch: &str, number: u32, base: &str| PullRequest {
    head_ref_name: format!("test/virtual/{branch}"),
    base_ref_name: base.to_owned(),
    ..pull_request(branch, number)
  };
  let mut planned = alpha_planned(
    &fixture,
    alpha_creation(false),
    vec![PlannedEffect::LinkStack {
      chain: vec!["root".to_owned(), "alpha".to_owned()],
      join: false,
    }],
  );
  planned.stack_pull_requests = BTreeMap::from([
    ("root".to_owned(), layer("root", 11, "master")),
    ("alpha".to_owned(), layer("alpha", 12, "test/virtual/root")),
  ]);
  let (started, _) = run(&fixture, planned.clone()).await;
  assert_eq!(started.outcome.effects[0].status, EffectStatus::Done);
  assert_eq!(writes(&fake), [format!("POST {stacks}")]);
  let body = fake.requests_to("POST", stacks)[0].json();
  assert_eq!(body, json!({"pull_requests": [11, 12]}));

  let (fixture, fake) = on_github().await;
  fake.answer("POST", stacks, FakeAnswer::status(422, json!({"message": "Pull request #12 is already part of a stack"})));
  let (started, _) = run(&fixture, planned).await;
  assert!(matches!(started.outcome.effects[0].status, EffectStatus::Failed { .. }), "{:?}", started.outcome.effects);
}

/// The merge of a piece of a stack of GitHub is the asynchronous merge of its top layer, its result asked until GitHub
/// merged it: the layer and the layers below it go into the session as merged
#[tokio::test(flavor = "multi_thread")]
async fn the_merge_of_a_piece_of_a_stack_asks_its_result_until_github_merged_it() {
  let (fixture, fake) = on_github().await;
  let merge = "/repos/acme/monorepo/pulls/12/merge-async";
  fake.answer(
    "PUT",
    merge,
    FakeAnswer::status(202, json!({"status": "pending", "details": {"uuid": "u1", "message": "Merge request enqueued."}})),
  );
  fake.answer(
    "GET",
    &format!("{merge}/u1"),
    FakeAnswer::ok(json!({"status": "merged", "details": {"message": "Pull request was merged.", "sha": "8c0930eb85dd1bb3ee7f19bd69db65f215afe72e"}})),
  );
  let head = "1".repeat(40);
  let planned = alpha_planned(
    &fixture,
    alpha_creation(false),
    vec![PlannedEffect::MergeStack {
      subject: Subject::branch("alpha"),
      number: 12,
      method: domain_types::pull_request::MergeMethod::Rebase,
      head: head.clone(),
      target: "master".to_owned(),
      layers: vec![11],
    }],
  );
  let (started, told) = run(&fixture, planned).await;
  assert_eq!(started.outcome.effects[0].status, EffectStatus::Done);
  assert_eq!(fake.requests_to("PUT", merge)[0].json(), json!({"sha": head, "merge_method": "rebase"}));
  assert_eq!(told.iter().filter(|told| told.starts_with("pull request Merged")).count(), 2, "{told:?}");
}

/// Link GitHub Stack of a layer whose old pull request goes into master links its stack with `join`: the run retargets
/// it into the branch below it and makes the stack; a stack in line has nothing to link, and a branch of no stack of
/// GitHub no plan
#[test]
fn link_github_stack_joins_an_old_pull_request_and_has_nothing_to_link_in_line() {
  use crate::pull_request::{PullRequestFacts, link_planned};
  let mut pushed = sources(true);
  let pull_request = |branch: &str, number: u32, base: &str| PullRequest {
    head_ref_name: format!("user/virtual/{branch}"),
    base_ref_name: base.to_owned(),
    ..pull_request(branch, number)
  };
  pushed.pull_requests.pull_requests.insert("root".to_owned(), pull_request("root", 5, "master"));
  pushed.pull_requests.pull_requests.insert("auth".to_owned(), pull_request("auth", 7, "master"));
  let chain = vec!["root".to_owned(), "auth".to_owned()];
  pushed.github_layers.insert(
    "auth".to_owned(),
    GitHubLayer {
      chain: chain.clone(),
      parent: Some("root".to_owned()),
      creates: Vec::new(),
    },
  );
  let linked = |sources: &Sources| {
    sources.with(|sources| {
      link_planned(
        &PullRequestFacts {
          sources,
          push: pushes(&[], None),
          rebased: false,
          landed: false,
        },
        "auth",
      )
    })
  };
  let planned = linked(&pushed).unwrap();
  assert_eq!(planned.plan.intent, Intent::LinkStack { branch: "auth".to_owned() });
  assert_eq!(planned.plan.effects, [PlannedEffect::LinkStack { chain, join: true }]);
  assert_eq!(planned.stack_pull_requests.len(), 2);

  let entry = |position| domain_types::pull_request::PullRequestStackEntry {
    number: 4,
    base_ref_name: "master".to_owned(),
    size: 2,
    position,
  };
  pushed.pull_requests.pull_requests.get_mut("root").unwrap().stack = Some(entry(1));
  let auth = pushed.pull_requests.pull_requests.get_mut("auth").unwrap();
  auth.base_ref_name = "user/virtual/root".to_owned();
  auth.stack = Some(entry(2));
  assert_eq!(linked(&pushed).unwrap().plan.effects, []);
  pushed.github_layers.clear();
  assert!(linked(&pushed).is_none());
}
