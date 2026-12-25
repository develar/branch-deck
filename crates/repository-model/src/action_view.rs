//! The actions of each subject of the view of a session (`actions_of`): every branch of the table, the whole stack of
//! every root that heads one (`stack:<root>`), every robot of the user (`robot:<id>`), every branch kept outside HEAD
//! (`unapplied:<full name>`, `archived:<full name>`, `domain_policy::kept`) and every start whose answer was lost
//! (`op:<id>`), as `domain_policy::actions`
//! decides them over the table, the next steps the view derived with the same patch, its pushes and decisions of the
//! starts, the open pull requests, what landed each subject, and the facts of the remote services
//! (docs/design/rust-domain-authority.md, s8-policy), with the operations of the session laid over them
//! (`with_operations`: what runs, what a start waits behind, what holds a remote action back). The view derives them
//! with every patch, a sync and a change of the operations included. A table of the cached frame of an earlier run, or
//! robots or pull requests that are values of it, hold the remote actions back (`on_cached_frame`, by what each reads:
//! `reads_cached_frame`, which the engine refuses their intents by too).

use crate::derive::{Holds, landing_route_of, live_hold, row_of_view, stack_push_blocker};
use crate::facts::{FactStore, TableFacts, listed_robots};
use crate::table::TableState;
use domain_policy::actions::{
  BranchFacts, Children, LandedBranchFacts, Of, Problems, RequiredCheckState, RobotFacts, Row, StackFacts, StackShape, branch_actions, landed_actions, on_cached_frame,
  review_blocker, robot_actions, stack_actions, start_actions, with_operations,
};
use domain_policy::github_stack::stack_writes;
use domain_policy::kept::{KeptFacts, KeptKind, kept_actions};
use domain_policy::land::{merges_on_github, patronus_lands};
use domain_policy::move_back::ungroups;
use domain_policy::next_step::{Listing, PatronusAnswer, PatronusStanding};
use domain_policy::pull_request::github_repository_known;
use domain_policy::push_slot::{PushSlotFacts, push_slot};
use domain_policy::shown::{ContentLanding, landed_by_content, landed_head};
use domain_policy::stack::{QuietFacts, is_quiet};
use domain_types::actions::{ActionState, NothingBeyond};
use domain_types::branch_names::{baseline_on_remote, kept_branch_name, to_final_branch_name};
use domain_types::commit::Commit;
use domain_types::landing::{LandDecisions, Landed};
use domain_types::landing_route::LandingRoute;
use domain_types::next_step::{NextStepView, PushSlot};
use domain_types::operation::RunningOperation;
use domain_types::patronus::{PatronusRobot, PatronusRobotStatus};
use domain_types::pull_request::{PullRequestState, PullRequestView};
use domain_types::reason::Reason;
use domain_types::repository_view::{HoldKind, PatronusView, RobotOf};
use domain_types::session::{BranchPush, BranchStatus, BranchView, GitHubLayer, RobotsView, SyncState, WholeStackView, stack_readiness_key};
use std::collections::{BTreeMap, BTreeSet, HashSet};

/// What of the session the remote actions of a subject read, and their intents with them, which the cached frame of an
/// earlier run may hold
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameReads {
  /// The pushes, the starts, the pull requests and their bases, the review requests and the auto-merge of a branch and of
  /// a whole stack: the robots, the pull requests and the Patronus view
  Landing,
  /// The restart and the cancel of a robot, the robot that needs the user: the robots
  Robots,
  /// The review of a pull request to review: the review requests
  Reviews,
}

/// Whether the remote actions that read `reads` of the session read a frame nobody checked yet: its table is the cached
/// frame of an earlier run, or one of the facts they read is a value of it (`on_cached_frame`)
#[must_use]
pub fn reads_cached_frame(state: &TableState, facts: &FactStore, reads: FrameReads) -> bool {
  let robots = &facts.robots.view().head.state;
  match reads {
    FrameReads::Landing => on_cached_frame(state.cached(), [robots, &facts.pull_requests.view().head.state, &facts.patronus.part().state]),
    FrameReads::Robots => on_cached_frame(state.cached(), [robots]),
    FrameReads::Reviews => on_cached_frame(state.cached(), [&facts.review_requests.view().head.state]),
  }
}

/// What the actions of a view are decided on beside the table and the facts: the parts of the view derived with the same
/// patch
pub struct ActionSources<'a> {
  /// The branch prefix of the session: the full names of the virtual branches its pushes write
  pub prefix: &'a str,
  pub steps: &'a BTreeMap<String, NextStepView>,
  pub pushes: &'a BTreeMap<String, BranchPush>,
  pub lands: &'a BTreeMap<String, LandDecisions>,
  pub open_pull_requests: &'a BTreeMap<String, PullRequestView>,
  pub landed: &'a BTreeMap<String, Landed>,
  /// The layers of the stacks of GitHub (`derive::github_layers_of`), by branch
  pub github_layers: &'a BTreeMap<String, GitHubLayer>,
}

/// The actions of every subject of `state` by subject key (`domain_policy::actions`); none before the first sync, whose
/// next steps they read
#[must_use]
pub fn actions_of(state: &TableState, facts: &FactStore, sources: &ActionSources<'_>) -> BTreeMap<String, Vec<ActionState>> {
  actions_over(state, facts, sources, state.operations())
}

/// `actions_of` without the operations of the session laid over them (`state::actions_now`): what the rules decide, for
/// the engine that admits an operation by itself
#[must_use]
pub fn actions_without_operations(state: &TableState, facts: &FactStore, sources: &ActionSources<'_>) -> BTreeMap<String, Vec<ActionState>> {
  actions_over(state, facts, sources, &[])
}

/// Of each branch of `state`, whether it and every branch stacked on it have nothing wrong and nothing for the remote
/// (`domain_policy::stack::is_quiet`), as its row shows it
fn quiet_stacks_of(state: &TableState) -> HashSet<String> {
  let branches = &state.parts.branches;
  let quiet = |name: &str| {
    branches.get(name).is_none_or(|branch| {
      let row = row_of_view(branch);
      is_quiet(&QuietFacts {
        sync_failed: row.sync_failed,
        blocked: row.status == BranchStatus::Blocked,
        commit_count: row.commit_count,
        action: branch.remote.status.as_ref().map(|status| status.action),
      })
    })
  };
  branches
    .iter()
    .filter(|(name, branch)| quiet(name) && branch.structure.descendants.iter().all(|descendant| quiet(descendant)))
    .map(|(name, _)| name.clone())
    .collect()
}

/// Where the page shows the push of each branch of `state` (`domain_policy::push_slot`), over the same facts as its
/// actions: its row, the hold of its next step (`NextStepView::hold`), its remote status, Push with Children of the
/// pushes of the view, how Patronus answers and GitHub lists, its pull request; and whether the side stack it heads is
/// quiet (`quiet_stacks_of`)
#[must_use]
pub fn push_slots_of(state: &TableState, facts: &FactStore, pushes: &BTreeMap<String, BranchPush>, steps: &BTreeMap<String, NextStepView>) -> BTreeMap<String, PushSlot> {
  let quiet = quiet_stacks_of(state);
  let parts = &state.parts;
  let robots = facts.robots.view();
  let pull_requests = facts.pull_requests.view();
  let landing = &parts.header.landing;
  let patronus = PatronusStanding::of_remote(&robots.head, &facts.patronus.part().state, landing);
  let listing = Listing::of_remote(&pull_requests.head, landing);
  parts
    .branches
    .iter()
    .map(|(name, branch)| {
      let row = row_of_view(branch);
      let hold = steps.get(name).and_then(|step| step.hold.as_deref());
      let slot = push_slot(&PushSlotFacts {
        sync_failed: row.sync_failed,
        commit_count: row.commit_count,
        blocked: row.status == BranchStatus::Blocked,
        hold: hold.map(|hold| hold.kind),
        action: branch.remote.status.as_ref().map(|status| status.action),
        children: pushes.get(name).and_then(|push| push.children.as_ref()),
        patronus: patronus.answer(),
        listing,
        pull_request: pull_requests.pull_requests.get(name),
      });
      (
        name.clone(),
        PushSlot {
          quiet: quiet.contains(name),
          ..slot
        },
      )
    })
    .collect()
}

/// `actions_of` with `operations` laid over the actions
fn actions_over(state: &TableState, facts: &FactStore, sources: &ActionSources<'_>, operations: &[RunningOperation]) -> BTreeMap<String, Vec<ActionState>> {
  let parts = &state.parts;
  let part = facts.patronus.part();
  let robots = facts.robots.view();
  let pull_requests = facts.pull_requests.view();
  let landing = &parts.header.landing;
  let standing = PatronusStanding::of_remote(&robots.head, &part.state, landing);
  let patronus = standing.answer();
  let listing = Listing::of_remote(&pull_requests.head, landing);
  let repository = github_repository_known(pull_requests, robots, landing);
  let sync_running = matches!(state.sync, SyncState::Running { .. });
  let route = landing_route_of(&parts.header, &parts.sections.landed, facts, state.operations());
  let push_route = matches!(route, LandingRoute::Push { .. });
  let merge_route = merges_on_github(&route, patronus_lands(facts.robots.view(), landing));
  // what the pushes, the starts and the pull requests read; a restart and a cancel only the robots
  let cached = reads_cached_frame(state, facts, FrameReads::Landing);
  let robots_cached = reads_cached_frame(state, facts, FrameReads::Robots);
  // the branches that declare each branch their parent, parked ones too: what Take Out of Stack restacks
  let mut declared_children: BTreeMap<&str, Vec<String>> = BTreeMap::new();
  for (name, branch) in &parts.branches {
    if let Some(parent) = branch.head.stack.as_ref().and_then(|stack| stack.declared_parent.as_deref()) {
      declared_children.entry(parent).or_default().push(name.clone());
    }
  }
  // the branches a fixup of the plan of the table folds into, once per derive
  let squashed: BTreeSet<&str> = parts.sections.fixups.groups.iter().filter_map(|group| group.branch.as_deref()).collect();
  let mut actions = BTreeMap::new();
  for (name, branch) in &parts.branches {
    let Some(step) = sources.steps.get(name) else {
      continue;
    };
    let row = row_of_view(branch);
    let hold = part.view.branches.get(name).and_then(|facts| live_hold(facts, robots, Some(&branch.commits)));
    let hold_reason = hold.map(|(hold, robot)| Reason::Held {
      branch: name.clone(),
      hold: hold.clone(),
      mode: robot.push_mode,
      target: robot.target_branch.clone(),
    });
    let children = sources.pushes.get(name).and_then(|push| push.children.as_ref()).map(|push| Children {
      push,
      statuses_pending: sync_running && !push.offers && unparked_line(parts, name, branch).any(|it| parts.branches.get(it).is_none_or(|it| it.remote.status.is_none())),
      landed: landed_with_children(
        &part.view,
        robots,
        |name| parts.branches.get(name).map(|it| it.commits.as_slice()),
        name,
        &branch.structure.descendants,
      ),
    });
    let facts = BranchFacts {
      row: Row {
        name,
        syncing: row.syncing,
        status: row.status,
        blocked_by: row.blocked_by.as_deref(),
        sync_failed: row.sync_failed,
        problem: branch.head.stack.as_ref().and_then(|stack| stack.problems.first()),
        commit_count: row.commit_count,
        parked: branch.structure.parked.as_ref(),
        needs: &branch.structure.needs,
        declared_parent: branch.head.stack.as_ref().and_then(|stack| stack.declared_parent.as_deref()),
        children: declared_children.get(name.as_str()).map_or(&[][..], Vec::as_slice),
        all_referenced: branch.head.all_commits_have_issue_references,
        has_fixups: squashed.contains(name.as_str()),
        ungroups: ungroups(branch.head.origin, &branch.commits, &parts.header.issue_groups),
      },
      patronus,
      step: &step.step,
      hold: hold_reason.as_ref(),
      hold_landed: hold.is_some_and(|(hold, _)| hold.kind == HoldKind::Landed),
      remote: branch.remote.status.as_ref(),
      children,
      pull_request: pull_requests.pull_requests.get(name),
      open_pull_request: sources.open_pull_requests.get(name),
      listing,
      first_push: sources.pushes.get(name).and_then(|push| push.action_blocker.as_ref()),
      links_stack: sources.github_layers.get(name).is_some_and(|layer| {
        let chain: Vec<&str> = layer.chain.iter().map(String::as_str).collect();
        let open = |name: &str| pull_requests.pull_requests.get(name).filter(|pull_request| pull_request.state == PullRequestState::Open);
        !stack_writes(&chain, open, baseline_on_remote(&parts.header.baseline_branch), sources.prefix, true).is_empty()
      }),
      repository,
      push_route,
      merge_route,
      cached,
      lands: sources.lands.get(name).map_or(&[][..], |lands| lands.safe_push.lands.as_slice()),
      shown: pull_requests.shown_reviews.get(name),
    };
    // what a push of it writes, read only while an operation may hold it
    let pushes = (!operations.is_empty()).then(|| to_final_branch_name(sources.prefix, name).ok()).flatten();
    let of = Of::Branch {
      name,
      pushes: pushes.as_deref(),
      unparks: branch.structure.parked.as_ref().and_then(|parked| parked.with.as_deref()).unwrap_or(name),
      pull_request: sources.open_pull_requests.get(name).map(|open| open.number),
    };
    actions.insert(name.clone(), with_operations(branch_actions(&facts), of, operations));
  }
  // the push of a stack branch is decided over the table and the robots as they are, as the engine decides it
  // read once, and only for a stack that forks
  let mut table: Option<Option<TableFacts>> = None;
  let mut listed: Option<Vec<PatronusRobot>> = None;
  for (root, branch) in &parts.branches {
    let stack_pull_request = pull_requests.stack_pull_requests.get(root);
    // a root no branch is built on any more, whose stack branch still has an open pull request, is a chain of one: the
    // close of that pull request
    let open = stack_pull_request.is_some_and(|pull_request| pull_request.state == PullRequestState::Open);
    if branch.structure.whole_stack.is_none() && !open {
      continue;
    }
    let key = stack_readiness_key(root);
    let main_line = &branch.structure.main_line;
    let leaf = main_line.last();
    let leaf_step = leaf.and_then(|leaf| sources.steps.get(leaf)).map(|view| &view.step);
    let leaf_review = leaf.and_then(|leaf| parts.branches.get(leaf)).and_then(|leaf| {
      let row = row_of_view(leaf);
      review_blocker(&Row {
        name: &leaf.head.name,
        syncing: row.syncing,
        status: row.status,
        blocked_by: row.blocked_by.as_deref(),
        sync_failed: row.sync_failed,
        problem: leaf.head.stack.as_ref().and_then(|stack| stack.problems.first()),
        commit_count: row.commit_count,
        parked: None,
        needs: &[],
        declared_parent: None,
        children: &[],
        all_referenced: false,
        has_fixups: false,
        ungroups: false,
      })
    });
    let (shape, step) = match &branch.structure.whole_stack {
      Some(WholeStackView::Forking { not_built }) => (
        StackShape::Forking {
          not_built: not_built.as_ref(),
          tip: parts.stacks.get(root).is_some_and(|stack| stack.tip.is_some()),
          main_line: leaf_step,
        },
        sources.steps.get(&key).map(|view| &view.step),
      ),
      Some(WholeStackView::Chain { .. }) | None => (
        StackShape::Chain {
          length: main_line.len() + 1,
          review: leaf_review.as_ref(),
        },
        leaf_step,
      ),
    };
    let table = matches!(shape, StackShape::Forking { .. })
      .then(|| table.get_or_insert_with(|| facts.table_facts(state)).as_ref())
      .flatten();
    let first_push = match table {
      Some(table) => table.table.stack(root).and_then(|stack| {
        let holds = Holds {
          view: &part.view,
          robots: listed.get_or_insert_with(|| listed_robots(robots)),
        };
        stack_push_blocker(holds, &table.table.repository(), stack, table.remote.stacks.get(root), |member| {
          table.table.branch(member).map(|branch| branch.commits.as_slice())
        })
      }),
      None => None,
    };
    let facts = StackFacts {
      root,
      patronus,
      shape,
      step,
      pull_request: stack_pull_request,
      open_pull_request: sources.open_pull_requests.get(&key),
      listing,
      first_push: first_push.as_ref(),
      remote_drops: table.and_then(|table| table.remote.stacks.get(root)).map_or(0, |remote| remote.drops),
      repository,
      landed: sources.landed.get(&key),
      root_landed: sources.landed.get(root),
      push_route,
      merge_route,
      cached,
    };
    let of = Of::WholeStack {
      root,
      main_line: leaf.map(String::as_str),
      // of a stack that no longer forks its pull request as GitHub lists it, which no rule reads where it goes
      pull_request: sources
        .open_pull_requests
        .get(&key)
        .map(|view| view.number)
        .or_else(|| stack_pull_request.filter(|_| open).map(|pull_request| pull_request.number)),
    };
    let offered = with_operations(stack_actions(&facts), of, operations);
    actions.insert(key, offered);
  }
  let table_robots = table_robots(&part.view);
  for robot in robots.robots.values() {
    let of_table = table_robots.contains(robot.id.as_str());
    let offered = with_operations(
      actions_of_robot(state, facts, robot, of_table, sources.steps, robots_cached),
      Of::Robot { id: &robot.id },
      operations,
    );
    actions.insert(format!("robot:{}", robot.id), offered);
  }
  // the branches kept outside HEAD (`unapplied:<full name>`, `archived:<full name>`)
  for unapplied in &parts.sections.unapplied {
    let facts = KeptFacts {
      kind: KeptKind::Unapplied,
      branch: &unapplied.branch,
      checked_out: unapplied.checked_out,
      remote: unapplied.remote.as_ref(),
      cached,
    };
    let of = Of::Kept {
      name: &unapplied.name,
      branch: &unapplied.branch,
    };
    actions.insert(format!("unapplied:{}", unapplied.name), with_operations(kept_actions(&facts), of, operations));
  }
  for name in &parts.sections.archived.names {
    let branch = kept_branch_name(name, sources.prefix).unwrap_or(name);
    let facts = KeptFacts {
      kind: KeptKind::Archived,
      branch,
      checked_out: false,
      remote: None,
      cached,
    };
    actions.insert(format!("archived:{name}"), with_operations(kept_actions(&facts), Of::Kept { name, branch }, operations));
  }
  // the branches that landed and left the table, a row of the Landed island each (`landed:<name>`): their review after
  // landing opens now, on what landed
  let robot_lands = !push_route && !merge_route && !matches!(patronus, PatronusAnswer::NotPatronus);
  let target = baseline_on_remote(&parts.header.baseline_branch);
  let content = landed_by_content(&parts.sections.landed);
  let landed = parts
    .sections
    .landed
    .landed
    .iter()
    .filter_map(|landed| landed.name.as_deref())
    .filter(|name| !parts.branches.contains_key(*name));
  for name in landed {
    let landing = content.get(name).map(|at| ContentLanding { landed_at: *at, tip: None });
    let head = landed_head(None, name, robots.robots.values(), pull_requests.pull_requests.get(name), target, landing).and_then(|landed| landed.head);
    let facts = LandedBranchFacts {
      name,
      patronus: robot_lands,
      repository,
      shown: pull_requests.shown_reviews.get(name),
      landed: head.is_some(),
      cached,
    };
    actions.insert(format!("landed:{name}"), landed_actions(&facts));
  }
  // a start whose answer was lost, of any process (`op:<id>`)
  for operation in operations {
    let offered = start_actions(operation);
    if !offered.is_empty() {
      actions.insert(format!("op:{}", operation.id), with_operations(offered, Of::Start { op: &operation.id }, operations));
    }
  }
  actions
}

/// The robots the Patronus view names for a branch or a whole stack of the table
fn table_robots(view: &PatronusView) -> HashSet<&str> {
  view
    .branches
    .values()
    .filter_map(|facts| facts.robot_id.as_deref())
    .chain(view.stacks.values().filter_map(|facts| facts.robot_id.as_deref()))
    .collect()
}

/// The actions of `robot` (`robot:<id>`) over the next steps of the rows (`steps`), as the rules decide them, without the
/// operations of the session; `of_table`: the Patronus view names it for a subject of the table; `cached`: the robots
/// are of the cached frame of an earlier run (`FrameReads::Robots`)
fn actions_of_robot(state: &TableState, facts: &FactStore, robot: &PatronusRobot, of_table: bool, steps: &BTreeMap<String, NextStepView>, cached: bool) -> Vec<ActionState> {
  let parts = &state.parts;
  let part = facts.patronus.part();
  let robots = facts.robots.view();
  let row = robot.branch_name.as_deref().filter(|name| parts.branches.contains_key(*name));
  let of_table = row.is_some() || of_table;
  let problems = if robot.status != PatronusRobotStatus::Failure || !of_table {
    Problems::Known
  } else if let Some(message) = robots.problems_failed.get(&robot.id) {
    Problems::Failed(message)
  } else if robots.needs_review.contains_key(&robot.id) {
    Problems::Known
  } else {
    Problems::Pending
  };
  let robot_facts = RobotFacts {
    robot,
    restart: part.view.restarts.get(&robot.id),
    pushes: row.is_some() || (robot.branch_name.is_none() && robot.stack_root.is_some()),
    needs_review: robots.needs_review.get(&robot.id).copied(),
    required_check: if robots.failing.contains(&robot.id) {
      RequiredCheckState::Failed
    } else {
      RequiredCheckState::Clear
    },
    failing_checks: robots.failing_checks.get(&robot.id).is_some_and(|checks| !checks.is_empty()),
    problems,
    step: row.and_then(|name| steps.get(name)).map(|view| &view.step),
    cached,
  };
  robot_actions(&robot_facts)
}

/// The branch and the branches stacked on it that aren't parked: what Push with Children reads the statuses of
fn unparked_line<'a>(parts: &'a crate::table::TableParts, name: &'a str, branch: &'a BranchView) -> impl Iterator<Item = &'a str> {
  std::iter::once(name).chain(
    branch
      .structure
      .descendants
      .iter()
      .map(String::as_str)
      .filter(|it| parts.branches.get(*it).is_none_or(|it| it.structure.parked.is_none())),
  )
}

/// Merged Safe Pushes landed `name` and every branch stacked on it whole: each robot once, in the order they merged;
/// `own` when the robot of the whole stack of `name` landed them all. `None` for a branch without descendants, or while
/// one of them is left
fn landed_with_children<'c>(
  view: &PatronusView,
  robots: &RobotsView,
  commits_of: impl Fn(&str) -> Option<&'c [Commit]>,
  name: &str,
  descendants: &[String],
) -> Option<NothingBeyond> {
  if descendants.is_empty() {
    return None;
  }
  let mut by: Vec<(&RobotOf, u32, &str)> = Vec::new();
  for branch in std::iter::once(name).chain(descendants.iter().map(String::as_str)) {
    // all of it as the table has it now: every commit of it one the robot landed
    let commits = commits_of(branch);
    let landed = view
      .branches
      .get(branch)?
      .landed_by
      .as_ref()
      .filter(|landed| commits.map_or(landed.after.is_empty(), |commits| landed.is_whole_of(commits)))?;
    let robot = robots.robots.get(&landed.by.robot_id).filter(|robot| robot.status == PatronusRobotStatus::Success)?;
    if !by.iter().any(|(of, _, _)| of.robot_id == landed.by.robot_id) {
      by.push((&landed.by, robot.finish_time.unwrap_or(0), &robot.target_branch));
    }
  }
  by.sort_by_key(|(_, finish, _)| *finish);
  let own = by.iter().all(|(of, _, _)| of.whole_stack && of.branch == name);
  let target = by.first().map(|(_, _, target)| (*target).to_string())?;
  Some(NothingBeyond::Landed {
    by: by.into_iter().map(|(of, _, _)| of.clone()).collect(),
    own,
    target,
  })
}

#[cfg(test)]
#[path = "action_view_test.rs"]
mod action_view_test;
