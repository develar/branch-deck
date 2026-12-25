//! What a session derives of its table for the view by the rules of `domain-policy` (docs/design/rust-domain-authority.md,
//! s8-policy), so the page and `bd` read one answer and the page decides nothing: `repository` is the input of the rules
//! read from a table (`domain_policy::facts::Repository`), `place` the structure of each branch (its stack by declared
//! parent, its ancestors by effective base, its main line, whether it is parked, its section and where a move back takes
//! each of its commits, `domain_policy::move_back`) and the rows of each section, with the whole stack of each root (`domain_policy::stack::whole_stack_of`, by declared parent). The table
//! places its branches once per grouping (`TableState::apply`), the root of a whole stack again when its stack branch is
//! reported; a patch carries a structure only when it changed. `push_view` is what the pushes of each branch send
//! (`domain_policy::push::branch_push`) over the table, the holds of the Patronus view and the pull requests of the
//! whole stacks: the view derives it with each patch (`state::View::diff`), so a push button, a menu and an island read
//! one order. `open_pull_requests_view` is the open pull request of each subject as the rules read it (where it goes, a
//! draft, the code owners Request Review… offers), derived with each patch too.
//!
//! `action_push_of` is the push an action that needs a branch on the remote makes first (a pull request, a review
//! request), in the order of the push button and with why it can't be made, over the holds of the Patronus view as they
//! stand (what of its chain stops it, `ActionPush::stop`, of the table as it is; the view sends it with each push,
//! `BranchPush::action_blocker`); `alone_push_of` the push of a branch alone (its push button, `operations::push`);
//! `with_pull_request_sources` the sources such an action is planned on, which need no Patronus view. Every reader of a
//! hold the view decided reads it of the table and the robots as they are: of a branch `hold_now`, of a stack branch
//! `stack_hold_now` (`Holds::stack_hold`), of what landed a branch whole `landed_whole_now`.
//!
//! `decide_landing` is what the rules decide over the Patronus facts of a table (`patronus_view`), for the view of the
//! session, the guards of the app and `bd` alike: the hold of each branch (`domain_policy::holds::branch_hold`) and of
//! each stack branch, why a Safe Push or a Dry Run can't start (`domain_policy::land::start_refusal`), the robot a Safe
//! Push start replaces, and the restart each robot offers (`restart_action`, `restart_refusal`). `branch_start` and `stack_start` are the input of a start, which the guards and
//! `bd` read for their own intent (a restart, a dry run that pushes what `bd` pushes); `branch_subject` and
//! `stack_subject` the subject part of the decision of a start (`domain_policy::land::decide`), which `brd safe-push`
//! decides by.
//!
//! `lands_of` is what a Safe Push and a Dry Run of each subject do now and what stands in their way, the decisions of
//! their default intents (`domain_policy::land::decide` over `LandSources`: the table, the Patronus view, the robots,
//! the profiles, the pull requests, the readiness, the rules and the landing needs as the session holds them), which the
//! view derives with each patch but while a sync runs; `land_decision` the decision of any intent (a chosen profile, a
//! start without approvals) with the profiles it offers, over the sources of a session (`with_land_sources`) or of a
//! command, which `operations::land` answers as the plan of the start (`prepare`).
//!
//! `next_steps` is the next step and the node of every row and of every whole stack that forks
//! (`domain_policy::next_step`, `domain_policy::landing_node` over `StepSources`: the table of the last sync, its rows as
//! they are now, the Patronus view, the robots and the facts of the remote services), which the view derives with
//! every patch, a sync of a branch included (row 1), and `brd status` and `brd safe-push --dry-run` over what they read
//! (`grouped_rows`). The root of a stack that forks, which lands as its whole stack, hosts that whole stack in its row
//! while it has work of its own left (`landing_node::hosts_whole_stack`, `NextStepView::hosted`): the node of the whole
//! stack unless its own decides (`landing_node::root_own_node`), and its wait. `wanted_readiness` the shown subjects whose step waits for the readiness, the only ones the
//! session asks it of.
//!
//! `landing_route_of` is the route of the repository into master with its gate (`domain_policy::landing_route::route`)
//! over what its last grouping read of git (`TableHeader::landing`), the facts of GitHub its session holds and the
//! refusal of the server of its last push into the target; the starts and the steps decide by it.
//!
//! `attention_of` is the robot of each subject that needs the user (`domain_policy::attention`: it failed on the subject
//! as its row shows it, and nothing else holds the subject), which the view derives with every patch over the rows as
//! they are, so the landing overview, Attention and the Dock badge list what the view says.
//!
//! `robot_estimates_of` is how long each running robot usually runs (`domain_policy::robot_estimate`), over the robots
//! the session lists and the history of the repository's finished robots, so every window of the session counts the
//! same time left.

use crate::action_view::{FrameReads, reads_cached_frame};
use crate::branch_table::{BranchTable, RemoteFact, RemoteFacts, in_baseline, need_states, remote_fact};
use crate::facts::{FactRecord, FactStore, listed_robots};
use crate::patronus_view::landing_robots;
use crate::table::{TableParts, TableState};
use domain_policy::actions::with_edge_actions;
use domain_policy::attention::{BranchCarriers, RobotOnSubject, StackCarriers, branch_attention, stack_attention};
use domain_policy::declared_needs::declared_refusals;
use domain_policy::facts::{RemoteBranch, Repository, Robots};
use domain_policy::github_stack::chain_of;
use domain_policy::holds::{StackHoldFacts, branch_hold, fix_hold, holds_pushes, is_active, restart_action, stack_branch_hold};
use domain_policy::land::{
  BranchStart, BranchSubject, LandFacts, LandsBranch, StackStart, StackSubject, Start, SubjectFacts, TargetConflictFact, decide, offered_profiles, on_last_commit, patronus_lands,
  restart_refusal, standing, start_beside, start_refusal,
};
use domain_policy::landed::{LandedFacts, LandedSubject, Of, landed_reason, landed_state};
use domain_policy::landing_edges::{edges_of, landing_edges, whole_stack_refusals};
use domain_policy::landing_needs::name_landing_robots;
use domain_policy::landing_node::{NodeFacts, hosts_whole_stack, landing_node_of_step, root_own_node};
use domain_policy::landing_plan::{PlanFacts, UnitFacts, landing_plan, landing_units, together_forks};
use domain_policy::landing_route::{GitHubFacts, RouteFacts, TargetRules, route, rules_target};
use domain_policy::move_back::ways_back;
use domain_policy::next_step::{Listing, Needs, PatronusAnswer, PatronusStanding, StackUnit, StepFacts, StepPullRequest, StepRobot, next_step, offered_restart};
use domain_policy::parked::{parked_state, whole_stack_parked};
use domain_policy::pull_request::{github_repository_known, layer_base_of};
use domain_policy::push::{
  HeadedStack, Kept, PushState, StartAncestor, StartPush, UpToStop, Verdict, action_push, branch_push, kept, rebased_push, stack_branch_along, start_push, up_to_push, verdict,
};
use domain_policy::readiness::wanted;
use domain_policy::reasons::{held, stack_not_built};
use domain_policy::review::candidates;
use domain_policy::robot_estimate::estimates;
use domain_policy::row_status::{hosting_row_status, row_status_of_step};
use domain_policy::stack::{WholeStack, build_ancestors, children, declared_parent, descendants, main_line, whole_stack_members, whole_stack_of, whole_stack_rest};
use domain_types::branch_names::baseline_on_remote;
use domain_types::commit::Commit;
use domain_types::landing::{BaselinePush, Land, LandDecision, LandDecisions, LandFact, LandProfiles, Landed, LandingEdge, LandingFix, LandingRefusal, ProfileChoice, Subject};
use domain_types::landing_plan::LandingPlan;
use domain_types::landing_route::{LandingRemote, LandingRoute};
use domain_types::next_step::{HostedStack, LandingNode, NextStep, NextStepView, PushSlot, RowStatus, StackPullRequest};
use domain_types::operation::{Intent, Resource, RunningOperation};
use domain_types::patronus::{LandingAllowances, PatronusPushMode, PatronusRobot, PatronusRobotProfile, PatronusRobotStatus, PatronusStartOptions, ReviewReadiness, RobotEstimate};
use domain_types::pull_request::{BranchRules, PullRequest, PullRequestState, PullRequestView};
use domain_types::reason::Reason;
use domain_types::repository_view::{
  BranchLanding, BranchPatronus, HoldKind, HoldView, LandedByView, LandingNeeds, PatronusView, RestartAction, RobotOf, RobotRestart, SpanView, StackLanding, WholeStackRest,
};
use domain_types::session::{
  BranchPush, BranchSection, BranchStatus, BranchStructure, BranchView, Demand, Fact, FactState, GitHubLayer, LandedSection, Parked, ParkedMember, PullRequestsView, PushUpTo,
  RobotAttention, RobotsView, StackBranchAlong, SubjectReadiness, TableHeader, WholeStackView, stack_readiness_key,
};
use domain_types::stack::{BranchStack, StackBranchState, StackBranchUpdate};
use domain_types::{GroupedBranchInfo, PushAction, UnappliedBranchInfo};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// The input of the rules over the table of `table`, as its view has it
#[must_use]
pub fn repository(table: &TableState) -> Repository<'_> {
  parts_repository(&table.parts)
}

fn parts_repository(parts: &TableParts) -> Repository<'_> {
  Repository::of_view(&parts.order, &parts.branches, &parts.header.parked)
}

/// The structure of every branch of `parts`, its section included, written into it: the rows of each section are the
/// order split by it, which the view does not send twice
pub(crate) fn place(parts: &mut TableParts) {
  let structures: BTreeMap<String, BranchStructure> = {
    let repo = parts_repository(parts);
    repo.order().map(|name| (name.to_string(), structure_of(&repo, &parts.stacks, name))).collect()
  };
  for (name, mut structure) in structures {
    if let Some(branch) = parts.branches.get_mut(&name) {
      structure.needs = parts.header.needs.get(&name).map_or_default(|line| line.split_whitespace().map(str::to_string).collect());
      structure.ways_back = ways_back(&branch.commits, &parts.header.issue_groups);
      branch.structure = structure;
    }
  }
}

/// The parked member of the stack branch of `root` and its whole stack written into the structure of `root`, once its
/// stack branch is reported
pub(crate) fn place_stack(parts: &mut TableParts, root: &str) {
  let (stack_parked, whole_stack) = {
    let repo = parts_repository(parts);
    (stack_parked(&repo, parts.stacks.get(root)), whole_stack_view(&repo, &parts.stacks, root))
  };
  if let Some(branch) = parts.branches.get_mut(root) {
    branch.structure.stack_parked = stack_parked;
    branch.structure.whole_stack = whole_stack;
  }
}

/// The whole stack of `name` while it heads one (`whole_stack_of`): its stack branch while the stack forks, the last
/// branch of a straight chain of two or more
fn whole_stack_view(repo: &Repository<'_>, stacks: &BTreeMap<String, StackBranchUpdate>, name: &str) -> Option<WholeStackView> {
  let forking = |root: &str| stacks.get(root).is_some_and(|stack| !stack.members.is_empty());
  match whole_stack_of(repo, forking, name)? {
    WholeStack::Forking { root } if root == name => Some(WholeStackView::Forking {
      not_built: stacks.get(root).and_then(stack_not_built),
    }),
    WholeStack::Chain { root, leaf } if root == name && leaf != root => Some(WholeStackView::Chain { leaf: leaf.to_string() }),
    _ => None,
  }
}

fn structure_of(repo: &Repository<'_>, stacks: &BTreeMap<String, StackBranchUpdate>, name: &str) -> BranchStructure {
  let owned = |names: Vec<&str>| names.into_iter().map(str::to_string).collect();
  let parked = parked_state(repo, name);
  let main_line = repo.branch(name).map_or_default(|branch| owned(main_line(repo, branch.name)));
  BranchStructure {
    parent: declared_parent(repo, name).map(str::to_string),
    children: owned(children(repo, name).to_vec()),
    ancestors: owned(build_ancestors(repo, name)),
    descendants: owned(descendants(repo, name)),
    main_line,
    section: if parked.is_some() { BranchSection::Parked } else { BranchSection::Main },
    parked,
    stack_parked: stack_parked(repo, stacks.get(name)),
    // the lines of the store and the ways back of the commits, which `place` writes in
    needs: Vec::new(),
    ways_back: BTreeMap::new(),
    whole_stack: whole_stack_view(repo, stacks, name),
  }
}

fn stack_parked(repo: &Repository<'_>, stack: Option<&StackBranchUpdate>) -> Option<ParkedMember> {
  whole_stack_parked(repo, stack?.members.iter().map(String::as_str))
}

/// What the pushes of each branch of `parts` send (`domain_policy::push::branch_push`), over the holds of the robots in
/// the Patronus view of `facts` and the pull requests of the whole stacks it lists, with Push Up to Here of its commits
/// (`up_to_of`); a branch whose pushes send it alone and whose commits offer no Push Up to Here is not listed. A branch
/// the fetched baseline has whole by the table of the last sync (`BranchTable::in_baseline`, as the decision of a start,
/// the gate of the view and the guards read it, never the landing section a running sync moves) is landed: the update
/// archives it, its push lands nothing
pub(crate) fn push_view(parts: &TableParts, facts: &FactStore) -> BTreeMap<String, BranchPush> {
  with_session_push_facts(parts, facts, |push_facts| push_view_of(parts, facts, push_facts))
}

/// `push_view` over `push_facts`
fn push_view_of(parts: &TableParts, facts: &FactStore, push_facts: &PushFacts<'_>) -> BTreeMap<String, BranchPush> {
  let repo = &parts_repository(parts);
  let pull_requests = facts.pull_requests.view();
  let holds = push_facts.holds;
  let held = |name: &str| push_facts.state(name);
  let rebased = |name: &str| push_facts.rebased_state(name);
  let holds = || holds;
  repo
    .order()
    .filter_map(|name| {
      let stack_hold = parts.stacks.get(name).and_then(|stack| holds().stack_hold(repo, stack, |member| commits_of(parts, member)));
      let stack = parts.stacks.get(name).map(|stack| HeadedStack {
        stack,
        pull_request_open: pull_requests
          .stack_pull_requests
          .get(name)
          .is_some_and(|pull_request| pull_request.state == PullRequestState::Open),
        hold: stack_hold.as_ref(),
      });
      let push = branch_push(repo, held, stack, name);
      let up_to = up_to_of(repo, parts, facts, push_facts, &holds, name).and_then(|up_to| up_to.unless_common(parts, repo, &push, name));
      // the view's push of an action: never the push of a rebuilt branch, so its blocker is of the work of the branch
      let action_blocker = action_push_over(repo, parts, facts, push_facts, name, false).blocker;
      let rebased = rebased_push(repo, held, rebased, name).map(|order| order.into_iter().map(str::to_string).collect());
      let push = BranchPush {
        up_to,
        action_blocker,
        rebased,
        ..push
      };
      (push != BranchPush::default()).then(|| (name.to_string(), push))
    })
    .collect()
}

/// The open pull request of each subject of a table (a branch `branches` has, the whole stack of a root `stacks` has as
/// `stack:<root>`) as the rules read it, by the pull requests GitHub listed and the review readiness Patronus answered
/// (`readiness`, by subject): where it goes (`domain_policy::pull_request::base_of`, `target` the branch the baseline is
/// on the remote, the virtual branches those of `prefix`), whether it is a draft, and the code owners Request Review…
/// offers (`domain_policy::review::candidates`). A subject without an open pull request is not listed. The view derives
/// it with each patch; `bd`'s scenario facts read it too. `layer_parent` names the branch below a branch in its stack of
/// GitHub (`domain_policy::pull_request::layer_base_of`)
pub fn open_pull_requests_view<'a, 'p>(
  target: &str,
  branches: impl Fn(&str) -> bool,
  stacks: impl Fn(&str) -> bool,
  pull_requests: &PullRequestsView,
  readiness: impl Fn(&str) -> Option<&'a ReviewReadiness>,
  prefix: &str,
  layer_parent: impl Fn(&str) -> Option<&'p str>,
) -> BTreeMap<String, PullRequestView> {
  let view_of = |key: String, pull_request: &PullRequest| {
    let view = PullRequestView {
      number: pull_request.number,
      base: layer_base_of(pull_request, target, prefix, layer_parent(&key)),
      draft: pull_request.is_draft,
      candidates: candidates(readiness(&key), pull_request).candidates,
    };
    (key, view)
  };
  let open = |(_, pull_request): &(&String, &PullRequest)| pull_request.state == PullRequestState::Open;
  let of_branches = pull_requests
    .pull_requests
    .iter()
    .filter(|(name, _)| branches(name))
    .filter(open)
    .map(|(name, pull_request)| view_of(name.clone(), pull_request));
  let of_stacks = pull_requests
    .stack_pull_requests
    .iter()
    .filter(|(root, _)| stacks(root))
    .filter(open)
    .map(|(root, pull_request)| view_of(stack_readiness_key(root), pull_request));
  of_branches.chain(of_stacks).collect()
}

/// The push an action that needs a branch on the remote makes first (Create Pull Request, Request Review, the push a
/// refused start offers), ordered as the push button of the view orders it (`BranchPush::action`)
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ActionPushView {
  /// What it sends, root first: the ancestors with work above the nearest one whose push asks first, then the branch
  /// while it has work (`domain_policy::push::action_push`); empty when the remote has it all
  pub branches: Vec<String>,
  /// Why it can't be made for the user, of the table as it is: the branch stays local, a running Safe Push holds it, the
  /// last sync did not build it, its push drops remote commits (its row asks first), or a branch of its chain up to the
  /// nearest held one the sync did not build or whose push drops remote commits (`ActionPush::stop`); the view sends it
  /// as `BranchPush::action_blocker`
  pub blocker: Option<Reason>,
}

/// The push an action that needs `name` on the remote makes first, over the table of `state` and the holds of the
/// Patronus view of `facts` as they stand (none known before a view: nothing holds it), as `push_view` orders the pushes;
/// a branch with work for the remote that it can't push (its push drops remote commits, it stays local, a Safe Push holds
/// it) has the blocker and no branch to send. With `rebased` (Create Pull Request…) the branches whose remote has them on
/// an older baseline go too (`PushState::rebased`), so the builds of the pull request test the current baseline; only
/// while they go: one of them alone never has a blocker
#[must_use]
pub fn action_push_of(state: &TableState, facts: &FactStore, name: &str, rebased: bool) -> ActionPushView {
  let parts = &state.parts;
  with_session_push_facts(parts, facts, |push_facts| {
    action_push_over(&parts_repository(parts), parts, facts, push_facts, name, rebased)
  })
}

/// `action_push_of` over `push_facts`, `repo` the rules' input of `parts`
fn action_push_over(repo: &Repository<'_>, parts: &TableParts, facts: &FactStore, push_facts: &PushFacts<'_>, name: &str, rebased: bool) -> ActionPushView {
  let holds = push_facts.holds;
  let state = |branch: &str| if rebased { push_facts.rebased_state(branch) } else { push_facts.state(branch) };
  let Some(push) = action_push(repo, state, name) else {
    return ActionPushView::default();
  };
  let mut branches: Vec<String> = push.ancestors.iter().map(|branch| (*branch).to_string()).collect();
  if push.own == Verdict::Goes {
    branches.push(name.to_string());
  }
  // the remote has it all: there is no push to make, nor a reason it can't be made
  let own_work = parts
    .branches
    .get(name)
    .and_then(|branch| branch.remote.status.as_ref())
    .is_some_and(|status| !matches!(status.action, PushAction::UpToDate));
  if branches.is_empty() && !own_work {
    return ActionPushView::default();
  }
  let refusal = |branch: &str, verdict: Verdict| {
    kept_reason(parts, facts, holds, branch, verdict).or_else(|| match verdict {
      Verdict::AsksFirst => parts.branches.get(branch).and_then(|it| it.remote.status.as_ref()).map(|status| Reason::DropsRemote {
        subject: Subject::branch(branch),
        behind: status.commits_behind,
      }),
      _ => None,
    })
  };
  ActionPushView {
    branches,
    blocker: refusal(name, push.own).or_else(|| push.stop.and_then(|(stopped, verdict)| refusal(stopped, verdict))),
  }
}

/// The holds a push is decided over: a Patronus view and the robots it was derived of (the session's, or of a list
/// asked for the push now)
#[derive(Clone, Copy)]
pub struct Holds<'a> {
  pub view: &'a PatronusView,
  pub robots: &'a [PatronusRobot],
}

impl<'a> Holds<'a> {
  /// The hold of `name` now, with its robot (`hold_now`): `commits` the commits of the branch as it is now
  fn hold(self, name: &str, commits: Option<&[Commit]>) -> Option<(&'a HoldView, &'a PatronusRobot)> {
    let robots = self.robots;
    hold_now(self.view.branches.get(name)?, |id| robots.iter().find(|robot| robot.id == id), commits)
  }

  /// The hold of `name` now as a reason (`domain_policy::reasons::held`)
  fn reason(self, name: &str, commits: Option<&[Commit]>) -> Option<Reason> {
    self.hold(name, commits).map(|(hold, robot)| held(name, hold, robot))
  }

  /// What holds the push of the stack branch of `stack` now (`stack_hold_now`), over `repo` and `commits_of`, the table
  /// as it is
  #[must_use]
  pub fn stack_hold<'c>(self, repo: &Repository<'_>, stack: &StackBranchUpdate, commits_of: impl Fn(&str) -> Option<&'c [Commit]>) -> Option<Reason> {
    let robots = self.robots;
    stack_hold_now(self.view, |id| robots.iter().find(|robot| robot.id == id), repo, stack, commits_of)
  }
}

/// Why the push of the stack branch of `stack`, which a pull request of the whole stack (its creation, its review
/// request) makes first, can't be made over `holds`, `repo` and `commits_of`, the table as it is: no build of its
/// commits (no pull request of them, pushed or not); while the remote lacks it, a hold of its push or the remote commits
/// it drops. The engine refuses those writes by it (`operations::pull_request`) and the menus disable them by it
/// (`domain_policy::actions::StackFacts::first_push`)
#[must_use]
pub fn stack_push_blocker<'c>(
  holds: Holds<'_>,
  repo: &Repository<'_>,
  stack: &StackBranchUpdate,
  remote: Option<&RemoteFact>,
  commits_of: impl Fn(&str) -> Option<&'c [Commit]>,
) -> Option<Reason> {
  let not_built = stack_not_built(stack);
  if !stack_pushes(remote) {
    return not_built;
  }
  not_built.or_else(|| holds.stack_hold(repo, stack, commits_of)).or_else(|| {
    remote.filter(|remote| remote.drops > 0).map(|remote| Reason::DropsRemote {
      subject: Subject::whole_stack(&stack.root),
      behind: remote.drops,
    })
  })
}

/// A pull request of the whole stack pushes its stack branch first: the remote lacks it, or its status is not known
#[must_use]
pub fn stack_pushes(remote: Option<&RemoteFact>) -> bool {
  remote.is_none_or(|remote| !remote.known || !remote.up_to_date)
}

/// The hold of the push of a branch now, with its robot: the hold of the view (`BranchLanding::hold`, `facts`) while
/// its robot (`robot_of`) still holds pushes; a hold of what landed while the robot merged and the branch, `commits` as
/// it is now, is what landed (`LandedByView::is_whole_of`: a view derived for another table says nothing of a branch
/// whose commits changed since). It reads the view, which the session makes of the robots, the table and the remote
/// branches as they are (`patronus_view::view_of`), against the branch as its row has it now and the robots of the
/// caller: no rule of its own. The one reader of the holds of a view: the next step, the actions and every push
pub(crate) fn hold_now<'a>(
  facts: &'a BranchPatronus,
  robot_of: impl Fn(&str) -> Option<&'a PatronusRobot>,
  commits: Option<&[Commit]>,
) -> Option<(&'a HoldView, &'a PatronusRobot)> {
  let hold = facts.landing.hold.as_ref()?;
  let robot = robot_of(&hold.by.robot_id)?;
  let holds = match hold.kind {
    HoldKind::Landed => facts.landed_by.as_ref().is_some_and(|landed| landed_whole_now(landed, &robot_of, commits).is_some()),
    HoldKind::Own | HoldKind::Span => holds_pushes(robot),
  };
  holds.then_some((hold, robot))
}

/// The robot of `landed`, what a merged Safe Push landed of a branch as a view says it, while it landed all of the
/// branch now: the robot merged (`robot_of`, the robots as they are) and every commit of the branch, `commits` as it is
/// now, is one it landed (`LandedByView::is_whole_of`: a view derived for another table says nothing of a branch whose
/// commits changed since); of a branch without commits known, while the view names none after what landed. The one rule
/// of what landed a branch whole of every reader of a view: the holds, the stack branch, the starts, the steps
pub(crate) fn landed_whole_now<'a>(landed: &LandedByView, robot_of: impl Fn(&str) -> Option<&'a PatronusRobot>, commits: Option<&[Commit]>) -> Option<&'a PatronusRobot> {
  let robot = robot_of(&landed.by.robot_id).filter(|robot| robot.status == PatronusRobotStatus::Success)?;
  commits.map_or(landed.after.is_empty(), |commits| landed.is_whole_of(commits)).then_some(robot)
}

/// What holds the push of the stack branch of `stack` now (`domain_policy::holds::stack_branch_hold`), decided of the
/// table as it is, never as a view decided it (`StackLanding::hold`, of the table of its derivation): the first of its
/// members parked in `repo`, every member landed whole by merged Safe Pushes (`landed_whole_now`, each of `commits_of`
/// as it is), its own robot (the robot the view names of the whole stack, `robot_of` as it is now) while it holds
/// pushes, a stack branch the last sync did not build. The view gives only what it alone knows: what landed each member,
/// the robot of the whole stack. It is the function the view decides the hold of a stack branch by
/// (`LandingFacts::stack_hold`), over the facts of its caller as they are: the one rule of every reader, the pushes,
/// the steps, the starts
#[must_use]
pub fn stack_hold_now<'a, 'c>(
  view: &'a PatronusView,
  robot_of: impl Fn(&str) -> Option<&'a PatronusRobot>,
  repo: &Repository<'_>,
  stack: &StackBranchUpdate,
  commits_of: impl Fn(&str) -> Option<&'c [Commit]>,
) -> Option<Reason> {
  let parked = whole_stack_parked(repo, stack.members.iter().map(String::as_str));
  let landed = stack
    .members
    .iter()
    .map(|member| {
      let landed = view.branches.get(member)?.landed_by.as_ref()?;
      Some((&landed.by, landed_whole_now(landed, &robot_of, commits_of(member))?))
    })
    .collect();
  let robot = view.stacks.get(&stack.root).and_then(|facts| facts.robot_id.as_deref()).and_then(&robot_of);
  stack_branch_hold(&StackHoldFacts {
    stack,
    parked: parked.as_ref(),
    landed,
    robot,
  })
}

/// The commits of `name` as the rows of `parts` have them now
fn commits_of<'p>(parts: &'p TableParts, name: &str) -> Option<&'p [Commit]> {
  parts.branches.get(name).map(|branch| branch.commits.as_slice())
}

/// Why `name` can't be pushed by its verdict `verdict`: it stays local, a running Safe Push of `holds` holds it, the
/// last sync did not build it; `None` for a verdict that lets it go
fn kept_reason(parts: &TableParts, facts: &FactStore, holds: Holds<'_>, name: &str, verdict: Verdict) -> Option<Reason> {
  match verdict {
    Verdict::Parked => parts.branches.get(name).and_then(|branch| branch.structure.parked.as_ref()).map(|parked| Reason::Parked {
      branch: name.to_string(),
      with: parked.with.clone(),
      note: parked.note.clone(),
    }),
    Verdict::Held => holds.reason(name, commits_of(parts, name)),
    Verdict::NotBuilt => facts.table.value().and_then(|table| table.not_built.get(name)).map(|block| Reason::CantPush {
      branch: name.to_string(),
      block: *block,
    }),
    Verdict::Goes | Verdict::UpToDate | Verdict::AsksFirst | Verdict::Landed => None,
  }
}

/// The push of `name` alone (Push of its row, its preview and its review window), over the table of `state` and the
/// holds of the Patronus view of `facts` as they stand
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlonePushView {
  /// What the branch does in it (`domain_policy::push::verdict`): goes, asks first (it drops remote commits the branch
  /// lacks), is up to date, or is kept out
  pub verdict: Verdict,
  /// Why it can't be made: the branch stays local, a running Safe Push holds it (a merged one landed it whole), the last
  /// sync did not build it
  pub blocker: Option<Reason>,
  /// The commits of the remote branch the push drops (its remote status' `commits_behind`) while it asks first
  pub drops: u32,
}

/// The push of `name` alone (`AlonePushView`) over the table of `state`, the facts of `facts` and the holds of `holds`;
/// the hold of the robot `replaces` (the Safe Push the push cancels first and restarts) keeps nothing out. A branch the
/// fetched baseline has whole still goes: only the update archives it. With `rebased` (Push Rebased Branch) a branch
/// whose remote has it on an older baseline goes too (`PushState::rebased`). `None` for a branch the table lacks
#[must_use]
pub fn alone_push_of(state: &TableState, facts: &FactStore, holds: Holds<'_>, name: &str, replaces: Option<&str>, rebased: bool) -> Option<AlonePushView> {
  let branch = state.parts.branches.get(name)?;
  let hold = holds.hold(name, Some(&branch.commits)).map(|(hold, _)| hold);
  let status = branch.remote.status.as_ref();
  let push_state = PushState {
    action: status.map(|status| status.action),
    rebased: rebased && status.is_some_and(|status| status.older_base),
    kept: kept(
      branch.structure.parked.is_some(),
      false,
      hold,
      replaces,
      branch.sync.status == BranchStatus::Blocked || branch.sync.has_error,
    ),
  };
  let verdict = verdict(&push_state);
  Some(AlonePushView {
    verdict,
    // a merged Safe Push landed it whole: nothing of it is left to push
    blocker: verdict_refusal(&state.parts, facts, holds, name, verdict),
    drops: if verdict == Verdict::AsksFirst {
      status.map_or(0, |status| status.commits_behind)
    } else {
      0
    },
  })
}

/// Why `name` can't be pushed by `verdict` over `holds`: it stays local, a running Safe Push holds it or a merged one
/// landed it whole, the last sync did not build it; `None` for a verdict that lets it go
fn verdict_refusal(parts: &TableParts, facts: &FactStore, holds: Holds<'_>, name: &str, verdict: Verdict) -> Option<Reason> {
  if verdict == Verdict::Landed {
    holds.reason(name, commits_of(parts, name))
  } else {
    kept_reason(parts, facts, holds, name, verdict)
  }
}

/// Push Up to Here of a branch in full (`up_to_of`)
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UpToPushView {
  /// The copies of the commits that offer it, oldest first
  pub commits: Vec<String>,
  /// The branches it pushes first, whole, root first
  pub ancestors: Vec<String>,
  /// Why it can't push
  pub blocker: Option<Reason>,
}

impl UpToPushView {
  /// What the view sends of it (`BranchPush::up_to`): only what differs from the common answer, every commit the remote
  /// lacks offering it after the branches of Push Stack (`push.stack`, else every branch `name` is built on), nothing
  /// stopping it; `None` for that answer
  fn unless_common(self, parts: &TableParts, repo: &Repository<'_>, push: &BranchPush, name: &str) -> Option<PushUpTo> {
    let unpushed = parts
      .branches
      .get(name)
      .and_then(|branch| branch.remote.status.as_ref())
      .map(|status| &status.unpushed_commits);
    let stack = push.stack.clone().unwrap_or_else(|| build_ancestors(repo, name).into_iter().map(str::to_string).collect());
    let up_to = PushUpTo {
      commits: (unpushed != Some(&self.commits)).then_some(self.commits),
      ancestors: (self.ancestors != stack).then_some(self.ancestors),
      blocker: self.blocker,
    };
    (up_to != PushUpTo::default()).then_some(up_to)
  }
}

/// Push Up to Here of `name` (`domain_policy::push::up_to_push`) over `push_facts`: the commits that offer it, the
/// branches it pushes first and why it can't push, in reasons over the holds `holds` gives; `None` while the remote
/// status of the branch is not known yet
fn up_to_of<'h>(repo: &Repository<'_>, parts: &TableParts, facts: &FactStore, push_facts: &PushFacts<'_>, holds: &dyn Fn() -> Holds<'h>, name: &str) -> Option<UpToPushView> {
  let branch = parts.branches.get(name)?;
  let status = branch.remote.status.as_ref()?;
  // what landed it, while the view knows the branch as it is (a view of another table says nothing of it)
  let landed = push_facts
    .holds
    .view
    .branches
    .get(name)
    .and_then(|facts| facts.landed_by.as_ref())
    .filter(|landed| landed.knows(&branch.commits));
  // the commits of a merged Safe Push are in the target as commits the remote has: only those added after them offer it
  let commits: Vec<String> = status
    .unpushed_commits
    .iter()
    .filter(|copy| {
      landed.is_none_or(|landed| {
        let original = branch
          .copies
          .iter()
          .position(|it| it.hash.as_deref() == Some(copy.as_str()))
          .and_then(|at| branch.commits.get(at));
        original.is_some_and(|commit| landed.after.contains(&commit.id))
      })
    })
    .cloned()
    .collect();
  let push = up_to_push(repo, |it| push_facts.state(it), name, status.remote_exists && !status.fast_forward);
  let blocker = match push.stop {
    None => None,
    Some(UpToStop::Rewritten) => Some(Reason::RewrittenSincePush { branch: name.to_string() }),
    Some(UpToStop::Branch {
      name: stopped,
      verdict: Verdict::AsksFirst,
    }) => Some(Reason::DropsRemote {
      subject: Subject::branch(stopped),
      behind: parts.branches.get(stopped).and_then(|it| it.remote.status.as_ref()).map_or(0, |it| it.commits_behind),
    }),
    Some(UpToStop::Branch { name: stopped, verdict }) => verdict_refusal(parts, facts, holds(), stopped, verdict),
  };
  Some(UpToPushView {
    commits,
    ancestors: push.ancestors.iter().map(|it| (*it).to_string()).collect(),
    blocker,
  })
}

/// Push Up to Here of `name` over the table of `state` and the holds of `holds` (`up_to_of`), in full: the plan of a push
/// up to a commit reads it as the view does
#[must_use]
pub fn up_to_push_of(state: &TableState, facts: &FactStore, holds: Holds<'_>, name: &str) -> Option<UpToPushView> {
  let parts = &state.parts;
  let push_facts = PushFacts {
    parts,
    holds,
    in_baseline: facts.table.value().map(|table| &table.in_baseline),
  };
  up_to_of(&parts_repository(parts), parts, facts, &push_facts, &|| holds, name)
}

/// `decide` over the rules of a push of the table of `state`: its branches, the state of each for a push over the holds
/// of `holds` (`PushState`, as the view orders the pushes) and why a verdict keeps one out (`verdict_refusal`)
pub fn with_push_states<T>(state: &TableState, facts: &FactStore, holds: Holds<'_>, decide: impl FnOnce(&PushRules<'_>) -> T) -> T {
  let parts = &state.parts;
  let push_facts = PushFacts {
    parts,
    holds,
    in_baseline: facts.table.value().map(|table| &table.in_baseline),
  };
  let rules = PushRules {
    repo: parts_repository(parts),
    parts,
    facts,
    push_facts,
    holds,
  };
  decide(&rules)
}

/// What the plan of a push reads of a table (`with_push_states`)
pub struct PushRules<'a> {
  pub repo: Repository<'a>,
  parts: &'a TableParts,
  facts: &'a FactStore,
  push_facts: PushFacts<'a>,
  holds: Holds<'a>,
}

impl PushRules<'_> {
  /// What `name` is to a push (`PushState`)
  #[must_use]
  pub fn state(&self, name: &str) -> PushState {
    self.push_facts.state(name)
  }

  /// What `name` is to Push Rebased Branch (`PushFacts::rebased_state`)
  #[must_use]
  pub fn rebased_state(&self, name: &str) -> PushState {
    self.push_facts.rebased_state(name)
  }

  /// Why `verdict` keeps `name` out of a push; `None` for one that lets it go
  #[must_use]
  pub fn refusal(&self, name: &str, verdict: Verdict) -> Option<Reason> {
    verdict_refusal(self.parts, self.facts, self.holds, name, verdict)
  }

  /// The commits of the remote branch of `name` a push drops (its remote status' `commits_behind`)
  #[must_use]
  pub fn drops(&self, name: &str) -> u32 {
    self
      .parts
      .branches
      .get(name)
      .and_then(|branch| branch.remote.status.as_ref())
      .map_or(0, |status| status.commits_behind)
  }
  /// What Push with Children of `root` does with the stack branch of its whole stack (`push::stack_branch_along`), over
  /// the holds and the pull requests of the session; `None` for a stack that does not fork
  #[must_use]
  pub fn stack_branch_along(&self, root: &str) -> Option<StackBranchAlong> {
    let stack = self.parts.stacks.get(root)?;
    let pull_requests = self.facts.pull_requests.view();
    let open = pull_requests
      .stack_pull_requests
      .get(root)
      .is_some_and(|pull_request| pull_request.state == PullRequestState::Open);
    let hold = self.holds.stack_hold(&self.repo, stack, |member| commits_of(self.parts, member));
    stack_branch_along(stack, open, hold.as_ref())
  }
}

/// `decide` over the push facts of `parts`, with the holds of the Patronus view and of the robots of the session `facts`
fn with_session_push_facts<T>(parts: &TableParts, facts: &FactStore, decide: impl FnOnce(&PushFacts<'_>) -> T) -> T {
  let robots = listed_robots(facts.robots.view());
  let push_facts = PushFacts {
    parts,
    holds: Holds {
      view: &facts.patronus.part().view,
      robots: &robots,
    },
    in_baseline: facts.table.value().map(|table| &table.in_baseline),
  };
  decide(&push_facts)
}

/// What `push_view` reads of a branch
struct PushFacts<'a> {
  parts: &'a TableParts,
  /// The holds of the robots, read of the branches as they are now (`Holds::hold`)
  holds: Holds<'a>,
  /// The branches the fetched baseline has whole, of the table of the last sync; none before its first
  in_baseline: Option<&'a BTreeSet<String>>,
}

impl PushFacts<'_> {
  /// The state of `name` for a push, with the hold of every running robot
  fn state(&self, name: &str) -> PushState {
    let Some(branch) = self.parts.branches.get(name) else {
      return PushState::default();
    };
    let hold = self.holds.hold(name, Some(&branch.commits)).map(|(hold, _)| hold);
    PushState {
      action: branch.remote.status.as_ref().map(|status| status.action),
      kept: kept(
        branch.structure.parked.is_some(),
        self.in_baseline.is_some_and(|landed| landed.contains(name)),
        hold,
        None,
        branch.sync.status == BranchStatus::Blocked || branch.sync.has_error,
      ),
      rebased: false,
    }
  }

  /// The state of `name` for Push Rebased Branch: as `state`, the push sending it also while its remote has it on an
  /// older baseline (`PushState::rebased`), which only a push the user asks for does
  fn rebased_state(&self, name: &str) -> PushState {
    let older_base = self
      .parts
      .branches
      .get(name)
      .and_then(|branch| branch.remote.status.as_ref())
      .is_some_and(|status| status.older_base);
    PushState {
      rebased: older_base,
      ..self.state(name)
    }
  }
}

/// What the rules read of a table and its Patronus facts: the robots by id, the holds of the branches
pub struct LandingFacts<'a> {
  table: &'a BranchTable,
  remote: &'a RemoteFacts,
  view: &'a PatronusView,
  pub robots: Robots<'a>,
  repo: Repository<'a>,
  holds: HashMap<&'a str, HoldView>,
  /// The copies the pushes of the session into the target landed, by subject key (`BaselinePushes::landed`)
  pushed: Option<&'a BTreeMap<String, BaselinePush>>,
}

impl<'a> LandingFacts<'a> {
  /// These facts with the copies the pushes of the session into the target landed, which landed their subjects until a
  /// fetch shows them in the baseline
  #[must_use]
  pub const fn with_pushed(mut self, pushed: Option<&'a BTreeMap<String, BaselinePush>>) -> Self {
    self.pushed = pushed;
    self
  }

  /// The facts of `table` with `view`, its Patronus facts, the remote branches `remote` and the user's `robots`;
  /// `running_spans`, by branch, the first running robot that lands it (`patronus_view`), with which the holds are
  /// decided: landed only by what landed the branch as `table` has it (`BranchTable::landed_whole`; the latest answer of
  /// a robot may be of the branch as it was). A view whose holds are decided already (`decide_landing`) passes none: its
  /// holds are read from it as every reader reads them, of the branches of `table` and the robots as they are
  /// (`hold_now`)
  pub fn new(table: &'a BranchTable, remote: &'a RemoteFacts, view: &'a PatronusView, robots: &'a [PatronusRobot], running_spans: Option<&HashMap<String, SpanView>>) -> Self {
    let robots = Robots::new(robots);
    let holds = table
      .branches
      .iter()
      .filter_map(|branch| {
        let name = branch.name.as_str();
        let facts = view.branches.get(name);
        let hold = match running_spans {
          Some(spans) => {
            let robot = facts.and_then(|facts| facts.robot_id.as_deref()).and_then(|id| robots.get(id));
            let landed = facts.and_then(|facts| facts.landed_by.as_ref()).filter(|landed| table.landed_whole(name, landed));
            branch_hold(name, landed, robot, spans.get(name))
          }
          None => facts
            .and_then(|facts| hold_now(facts, |id| robots.get(id), Some(&branch.commits)))
            .map(|(hold, _)| hold.clone()),
        }?;
        Some((name, hold))
      })
      .collect();
    Self {
      table,
      remote,
      view,
      robots,
      repo: table.repository(),
      holds,
      pushed: None,
    }
  }

  fn remote_of(&self, name: &str) -> Option<RemoteBranch<'a>> {
    self.remote.branches.get(name).and_then(RemoteFact::branch)
  }

  fn robot_of(&self, name: &str) -> Option<&'a PatronusRobot> {
    self.view.branches.get(name)?.robot_id.as_deref().and_then(|id| self.robots.get(id))
  }

  /// The hold of the push of `name`
  #[must_use]
  pub fn hold(&self, name: &str) -> Option<&HoldView> {
    self.holds.get(name)
  }

  /// The robot of `name` on the commit it is at (`on_last_commit`)
  fn last_commit(&self, name: &str) -> Option<&'a PatronusRobot> {
    self.robot_of(name).filter(|robot| on_last_commit(robot, self.table.tip_of(name), self.remote_of(name)))
  }

  /// The robot a Safe Push start of `name` replaces: its own, holding it from an older commit, which the push cancels
  #[must_use]
  pub fn replaces(&self, name: &str) -> Option<&str> {
    let hold = self.holds.get(name).filter(|hold| hold.kind == HoldKind::Own)?;
    self.last_commit(name).is_none().then_some(hold.by.robot_id.as_str())
  }

  /// The branches `name` is built on, the nearest first
  fn ancestors_nearest_first(&self, name: &str) -> Vec<&'a str> {
    let mut ancestors = build_ancestors(&self.repo, name);
    ancestors.reverse();
    ancestors
  }

  /// What keeps `name` out of the push of a start (`push::kept`): `replaces` the robot the start cancels; landed, what
  /// a merged Safe Push landed whole and what the fetched baseline has whole (`BranchTable::in_baseline`)
  fn kept_from_start(&self, name: &str, replaces: Option<&str>) -> Option<Kept> {
    kept(
      false,
      self.landed_whole(name).is_some() || self.table.in_baseline.contains(name),
      self.holds.get(name),
      replaces,
      self.table.not_built.contains_key(name),
    )
  }

  /// What a start of `name` pushes (`push::start_push`), over the holds of every robot but `replaces`, the robot the
  /// start cancels
  fn start_push(&self, name: &'a str, replaces: Option<&str>) -> StartPush<'a> {
    start_push(
      name,
      self.remote_of(name),
      kept(false, false, self.holds.get(name), replaces, false) == Some(Kept::Held),
      self.ancestors_nearest_first(name).into_iter().map(|ancestor| StartAncestor {
        name: ancestor,
        kept: self.kept_from_start(ancestor, replaces),
        remote: self.remote_of(ancestor),
      }),
    )
  }

  /// Whether a start of `name` pushes (`push::start_push`, past what landed as `decide` passes it) over the holds of
  /// every robot: only the refusal of a Dry Run reads it (D15), and a Dry Run replaces none. A remote not compared yet
  /// pushes nothing known
  #[must_use]
  pub fn start_pushes(&self, name: &str) -> bool {
    self.table.branch(name).is_some_and(|branch| !self.start_push(&branch.name, None).branches.is_empty())
  }

  /// The input of a start of `name`; `pushes` whether it pushes (`start_pushes`, or what `bd` pushes)
  #[must_use]
  pub fn branch_start(&self, name: &'a str, pushes: bool) -> BranchStart<'_> {
    let facts = self.view.branches.get(name);
    BranchStart {
      name,
      not_built: self.table.not_built.get(name).copied(),
      stack: self.repo.stack(name),
      last_commit: self.last_commit(name),
      span: facts.and_then(|facts| facts.span.as_ref()),
      landing_ancestor: facts.and_then(|facts| facts.landing_ancestor.as_ref()),
      hold: self.holds.get(name),
      pushes,
    }
  }

  /// The robot of the whole stack of the root of `stack`
  fn stack_robot(&self, stack: &StackBranchUpdate) -> Option<&'a PatronusRobot> {
    self.view.stacks.get(&stack.root)?.robot_id.as_deref().and_then(|id| self.robots.get(id))
  }

  fn stack_last_commit(&self, stack: &StackBranchUpdate) -> Option<&'a PatronusRobot> {
    let remote = self.remote.stacks.get(&stack.root).and_then(RemoteFact::branch);
    self.stack_robot(stack).filter(|robot| on_last_commit(robot, stack.tip.as_deref(), remote))
  }

  /// The input of a start of the whole stack of `stack`
  #[must_use]
  pub fn stack_start<'s>(&'s self, stack: &'s StackBranchUpdate) -> StackStart<'s> {
    StackStart {
      stack,
      last_commit: self.stack_last_commit(stack),
      landing_member: self.view.stacks.get(&stack.root).and_then(|facts| facts.landing_member.as_ref()),
    }
  }

  /// What landed `name` whole, with its robot (`landed_whole_now`, of the branch as the table has it)
  fn landed_whole(&self, name: &str) -> Option<(&'a RobotOf, &'a PatronusRobot)> {
    let landed = self.view.branches.get(name)?.landed_by.as_ref()?;
    let robot = landed_whole_now(landed, |id| self.robots.get(id), self.commits_of(name))?;
    Some((&landed.by, robot))
  }

  /// The commits of `name` as the table has it
  fn commits_of(&self, name: &str) -> Option<&'a [Commit]> {
    self.table.branch(name).map(|branch| branch.commits.as_slice())
  }

  /// What `domain_policy::landed` reads of these facts with the landing report `baseline`
  fn landed_facts<'s>(&'s self, baseline: &'s LandedSection) -> LandedFacts<'s> {
    LandedFacts {
      baseline,
      view: Some(self.view),
      robots: &self.robots,
      pushed: self.pushed,
      branches: Some(&self.table.branches),
    }
  }

  /// The hold of the push of the stack branch of `stack` (`stack_hold_now`, of the table and the robots of these facts)
  #[must_use]
  pub fn stack_hold(&self, stack: &StackBranchUpdate) -> Option<Reason> {
    stack_hold_now(self.view, |id| self.robots.get(id), &self.repo, stack, |member| self.commits_of(member))
  }

  fn branch_landing(&self, name: &'a str) -> BranchLanding {
    let start = Start::Branch(self.branch_start(name, self.start_pushes(name)));
    BranchLanding {
      hold: self.holds.get(name).cloned(),
      start: start_refusal(&start, PatronusPushMode::RebaseAutosquash, &self.robots),
      beside: start_beside(&start, PatronusPushMode::RebaseAutosquash, &self.robots).into_iter().next(),
      dry_run: start_refusal(&start, PatronusPushMode::DryRun, &self.robots),
      replaces: self.replaces(name).map(str::to_string),
    }
  }

  fn stack_landing(&self, stack: &StackBranchUpdate) -> StackLanding {
    let start = Start::WholeStack(self.stack_start(stack));
    let replaces = self.stack_replaces(stack).map(str::to_string);
    let rest = stack_rest(self.table, self.view, &self.repo, stack);
    StackLanding {
      hold: self.stack_hold(stack),
      start: start_refusal(&start, PatronusPushMode::RebaseAutosquash, &self.robots),
      beside: start_beside(&start, PatronusPushMode::RebaseAutosquash, &self.robots).into_iter().next(),
      dry_run: start_refusal(&start, PatronusPushMode::DryRun, &self.robots),
      replaces,
      rest,
    }
  }

  /// The subject part of the decision of a start of `name` (`domain_policy::land::decide`): its robots, what landed it,
  /// why it stays local, what it lands with the remote and the hold of each branch, the robot a Safe Push replaces, and
  /// the open pull request of the whole stack it is a branch of (of `pull_requests`, the listing of the session or of
  /// `bd`); what landed it by the landing report `baseline`, what lands past what the table has landed whole
  /// (`BranchTable::in_baseline`, as the view's pushes read it). `None` for a branch the table lacks
  #[must_use]
  pub fn branch_subject(&self, name: &str, pull_requests: Option<&PullRequestsView>, baseline: &LandedSection) -> Option<BranchSubject<'_>> {
    let name = self.repo.branch(name)?.name;
    let replaces = self.replaces(name);
    let chain = build_ancestors(&self.repo, name)
      .into_iter()
      .chain(std::iter::once(name))
      .map(|branch| LandsBranch {
        name: branch,
        landed_whole: self.landed_whole(branch).is_some(),
        in_baseline: self.table.in_baseline.contains(branch),
        remote: self.remote_of(branch),
        hold: self.holds.get(branch),
        not_built: self.table.not_built.contains_key(branch),
        tip: self.table.tip_of(branch),
      })
      .collect();
    let whole_stack_pull_request = self
      .table
      .stack_branches
      .iter()
      .find(|stack| stack.members.iter().any(|member| member == name))
      .and_then(|stack| pull_requests?.stack_pull_requests.get(&stack.root))
      .filter(|pull_request| pull_request.state == PullRequestState::Open)
      .map(|pull_request| pull_request.number);
    Some(BranchSubject {
      start: self.branch_start(name, false),
      parked: parked_state(&self.repo, name),
      landed: landed_reason(&self.landed_facts(baseline), &landed_subject(self.table, self.remote, Of::Branch(name), pull_requests)),
      chain,
      tip: self.table.tip_of(name),
      replaces,
      whole_stack_pull_request,
      regenerate: self.table.regenerate.get(name).map_or(&[][..], Vec::as_slice),
    })
  }

  /// The subject part of the decision of a start of the whole stack of `stack` (`domain_policy::land::decide`): its
  /// robots, the parked member, what landed every branch of it, its branches in the order of the stack branch, the
  /// remote of its stack branch, the robot of the whole stack a Safe Push replaces and the one that holds its pushes
  #[must_use]
  pub fn stack_subject<'s>(&'s self, stack: &'s StackBranchUpdate, pull_requests: Option<&PullRequestsView>, baseline: &LandedSection) -> StackSubject<'s> {
    let root = stack.root.as_str();
    let of = Of::WholeStack { root, members: &stack.members };
    StackSubject {
      replaces: self.stack_replaces(stack),
      start: self.stack_start(stack),
      parked: whole_stack_parked(&self.repo, stack.members.iter().map(String::as_str)),
      landed: landed_reason(&self.landed_facts(baseline), &landed_subject(self.table, self.remote, of, pull_requests)),
      members: stack
        .members
        .iter()
        .map(|member| (member.as_str(), self.landed_whole(member).is_some(), self.table.tip_of(member)))
        .collect(),
      remote: self.remote.stacks.get(root).and_then(RemoteFact::branch),
      held_by: self.stack_holder(stack),
      regenerate: self.table.stack_regenerate.get(root).map_or(&[][..], Vec::as_slice),
    }
  }

  /// The robot of the whole stack of `stack` that holds the pushes of its stack branch: it runs on it as a Safe Push
  fn stack_holder(&self, stack: &StackBranchUpdate) -> Option<&'a PatronusRobot> {
    self
      .stack_robot(stack)
      .filter(|robot| holds_pushes(robot) && robot.stack_root.as_deref() == Some(stack.root.as_str()))
  }

  /// The robot of the whole stack a Safe Push start of it replaces: the one that holds its stack branch from an older
  /// commit
  fn stack_replaces(&self, stack: &StackBranchUpdate) -> Option<&'a str> {
    self.stack_holder(stack).filter(|_| self.stack_last_commit(stack).is_none()).map(|robot| robot.id.as_str())
  }

  /// The restart `robot` offers (`restart_action`) and why it can't start now (`restart_refusal`): of its branch, while
  /// the branch has a row; of its whole stack, the stack branch as the sync left it, none for a stack without one. What
  /// the table refuses comes first: a subject that stays local (parked, built on parked, a whole stack with a parked
  /// member), and a branch the sync did not build for a restart that pushes it first
  fn restart(&self, robot: &PatronusRobot, needs_review: bool, failing: bool) -> Option<RobotRestart> {
    let mode = robot.push_mode;
    let (action, refusal) = match (&robot.branch_name, &robot.stack_root) {
      (Some(name), _) => {
        let action = restart_action(robot, self.table.tip_of(name), self.remote_of(name), needs_review, failing)?;
        let refusal = self.table.branch(name).and_then(|branch| {
          // what merged Safe Pushes landed: the view derives without the landing report and the pull requests
          let landed = landed_reason(&self.landed_facts(&NO_LANDING), &landed_subject(self.table, self.remote, Of::Branch(&branch.name), None));
          let start = self.branch_start(&branch.name, false);
          let not_built = start.not_built.filter(|_| action == RestartAction::PushAndRestart).map(|block| Reason::CantPush {
            branch: branch.name.clone(),
            block,
          });
          let table = parked_state(&self.repo, &branch.name)
            .map(|parked| Reason::Parked {
              branch: branch.name.clone(),
              with: parked.with,
              note: parked.note,
            })
            .or(not_built);
          restart_refusal(&Start::Branch(start), mode, &self.robots, table, landed)
        });
        (action, refusal)
      }
      (None, Some(root)) => {
        let stack = self.table.stack_branches.iter().find(|stack| stack.root == *root);
        let remote = self.remote.stacks.get(root).and_then(RemoteFact::branch);
        let action = restart_action(robot, stack.and_then(|stack| stack.tip.as_deref()), remote, needs_review, failing)?;
        let refusal = match stack {
          None => Some(Reason::NoStackBranch { root: root.clone() }),
          Some(stack) => {
            let of = Of::WholeStack { root, members: &stack.members };
            let landed = landed_reason(&self.landed_facts(&NO_LANDING), &landed_subject(self.table, self.remote, of, None));
            let table = whole_stack_parked(&self.repo, stack.members.iter().map(String::as_str)).map(|parked| Reason::StackParked {
              root: root.clone(),
              member: parked.parked.with.clone().unwrap_or_else(|| parked.member.clone()),
            });
            restart_refusal(&Start::WholeStack(self.stack_start(stack)), mode, &self.robots, table, landed)
          }
        };
        (action, refusal)
      }
      (None, None) => return None,
    };
    Some(RobotRestart { action, refusal })
  }
}

/// No landing report: what the Patronus view decides alone (the restarts) reads no fetched baseline
const NO_LANDING: LandedSection = LandedSection {
  baseline: None,
  landing: Vec::new(),
  landed: Vec::new(),
};

/// The subject `of` of `table` as `domain_policy::landed` reads it: the tip of its virtual branch (of the stack branch of
/// a whole stack), its remote branch as `remote` knows it, its pull request in `pull_requests` in any state
#[must_use]
pub fn landed_subject<'a>(table: &'a BranchTable, remote: &'a RemoteFacts, of: Of<'a>, pull_requests: Option<&'a PullRequestsView>) -> LandedSubject<'a> {
  match of {
    Of::Branch(name) => LandedSubject {
      of,
      tip: table.tip_of(name),
      remote: remote.branches.get(name).and_then(RemoteFact::branch),
      pull_request: pull_requests.and_then(|listing| listing.pull_requests.get(name)),
      target: baseline_on_remote(&table.baseline),
    },
    Of::WholeStack { root, .. } => LandedSubject {
      of,
      tip: table.stack(root).and_then(|stack| stack.tip.as_deref()),
      remote: remote.stacks.get(root).and_then(RemoteFact::branch),
      pull_request: pull_requests.and_then(|listing| listing.stack_pull_requests.get(root)),
      target: baseline_on_remote(&table.baseline),
    },
  }
}

/// What landed each subject of `state` (`domain_policy::landed::landed_state`), by subject key: every branch and every
/// whole stack that forks, over the landing report of the table, the Patronus view while it stands (what merged Safe
/// Pushes landed; also as the cached frame of an earlier run has it) and the listing of the pull requests; none before
/// the first sync
#[must_use]
pub fn landed_states_of(state: &TableState, facts: &FactStore) -> BTreeMap<String, Landed> {
  let Some(table) = facts.table_facts(state) else {
    return BTreeMap::new();
  };
  let part = facts.patronus.part();
  let robots = listed_robots(facts.robots.view());
  let robots = Robots::new(&robots);
  let landed = LandedFacts {
    baseline: &state.parts.sections.landed,
    view: matches!(part.state, FactState::Fresh | FactState::Stale { .. } | FactState::Cached).then_some(&part.view),
    robots: &robots,
    pushed: Some(&facts.baseline_pushes.landed),
    branches: Some(&table.table.branches),
  };
  landed_states(&table.table, &table.remote, &landed, facts.pull_requests.view())
}

/// The route of the repository of `header` into master with its gate (`domain_policy::landing_route::route`): what its
/// last grouping read of git (the setting, where the remotes push, the target), the check of the update of its last
/// sync (`landed`: the fork point the copies are built on, the fetched baseline), the facts of GitHub of `facts` (the listing of
/// the pull requests with the permission of the token, the rules of the target), the refusal of the server of its last
/// push into the target (`BaselinePushes::refused`) and operations holding the target ref
#[must_use]
pub fn landing_route_of(header: &TableHeader, landed: &LandedSection, facts: &FactStore, operations: &[RunningOperation]) -> LandingRoute {
  let remote = &header.landing;
  let rules = rules_target(remote).and_then(|target| facts.rules.get(target)).map(FactRecord::fact);
  route(&RouteFacts {
    remote,
    baseline: &header.baseline_branch,
    github: GitHubFacts::of_remote(facts.pull_requests.view(), remote),
    rules: TargetRules::of(rules),
    refused: facts.baseline_pushes.refused.as_ref().map(|refused| refused.message.as_str()),
    update: landed.baseline.as_ref().and_then(|baseline| baseline.update.as_ref()),
    landing_in_flight: landing_in_flight(remote, operations),
  })
}

/// Whether one of this session's operations holds the remote-tracking ref that its landing would move
fn landing_in_flight(remote: &LandingRemote, operations: &[RunningOperation]) -> bool {
  let Some(target_ref) = remote
    .remote
    .as_deref()
    .zip(remote.target.as_deref())
    .map(|(remote, target)| format!("refs/remotes/{remote}/{target}"))
  else {
    return false;
  };
  operations
    .iter()
    .any(|operation| operation.resources.iter().any(|resource| matches!(resource, Resource::Ref { name } if name == &target_ref)))
}

/// The layers of the stacks of GitHub of `state` (`domain_policy::github_stack::chain_of`), by branch: on a route without
/// Patronus, where GitHub's schema has stacks (the listing that stands says so), each branch of a straight chain of two or
/// more above the branches that landed whole (`landed`, `landed_states_of`); none before the first sync
#[must_use]
pub fn github_layers_of(state: &TableState, facts: &FactStore, route: &LandingRoute, landed: &BTreeMap<String, Landed>) -> BTreeMap<String, GitHubLayer> {
  let pull_requests = facts.pull_requests.view();
  if matches!(route, LandingRoute::Patronus { .. }) || !pull_requests.github_stacks {
    return BTreeMap::new();
  }
  let Some(table) = facts.table_facts(state) else {
    return BTreeMap::new();
  };
  github_layers(
    &table.table,
    |branch| landed.get(branch).is_some_and(Landed::is_whole),
    |branch| has_open(pull_requests, branch),
  )
}

/// The layers of the stacks of GitHub of `table` on `route` (`github_layers_of`) over the landed facts `landed`, for a
/// side without the derived parts of a session (`bd`)
#[must_use]
pub fn github_layers_over(
  route: &LandingRoute,
  table: &BranchTable,
  remote: &RemoteFacts,
  landed: &LandedFacts<'_>,
  pull_requests: &PullRequestsView,
) -> BTreeMap<String, GitHubLayer> {
  if matches!(route, LandingRoute::Patronus { .. }) || !pull_requests.github_stacks {
    return BTreeMap::new();
  }
  let landed = |branch: &str| landed_state(landed, &landed_subject(table, remote, Of::Branch(branch), Some(pull_requests))).is_some_and(|landed| landed.is_whole());
  github_layers(table, landed, |branch| has_open(pull_requests, branch))
}

/// Whether `branch` has an open pull request in the listing `pull_requests`
fn has_open(pull_requests: &PullRequestsView, branch: &str) -> bool {
  pull_requests
    .pull_requests
    .get(branch)
    .is_some_and(|pull_request| pull_request.state == PullRequestState::Open)
}

/// The layers of the stacks of GitHub of `table`, by branch, `landed` naming a branch that landed whole, `open` one with
/// an open pull request
pub fn github_layers(table: &BranchTable, landed: impl Fn(&str) -> bool, open: impl Fn(&str) -> bool) -> BTreeMap<String, GitHubLayer> {
  let repo = Repository::of_grouping(&table.branches, &table.parked);
  let forks = |root: &str| table.stack_branches.iter().any(|stack| stack.root == root && !stack.members.is_empty());
  let mut layers = BTreeMap::new();
  for branch in &table.branches {
    if layers.contains_key(&branch.name) {
      continue;
    }
    let Some(chain) = chain_of(&repo, forks, &landed, &branch.name) else {
      continue;
    };
    let names: Vec<String> = chain.iter().map(|name| (*name).to_owned()).collect();
    for (at, name) in chain.iter().enumerate() {
      let parent = at.checked_sub(1).map(|below| chain[below].to_owned());
      let creates = chain[..at].iter().filter(|below| !open(below)).map(|below| (*below).to_owned()).collect();
      layers.insert(
        (*name).to_owned(),
        GitHubLayer {
          chain: names.clone(),
          parent,
          creates,
        },
      );
    }
  }
  layers
}

/// What landed each subject of `table` (`domain_policy::landed::landed_state`) over `landed` and the listing
/// `pull_requests`, by subject key: every branch and every whole stack that forks
#[must_use]
pub fn landed_states(table: &BranchTable, remote: &RemoteFacts, landed: &LandedFacts<'_>, pull_requests: &PullRequestsView) -> BTreeMap<String, Landed> {
  let pull_requests = Some(pull_requests);
  let branches = table.branches.iter().map(|branch| (branch.name.clone(), Of::Branch(&branch.name)));
  let stacks = table.stack_branches.iter().filter(|stack| !stack.members.is_empty()).map(|stack| {
    (
      stack_readiness_key(&stack.root),
      Of::WholeStack {
        root: &stack.root,
        members: &stack.members,
      },
    )
  });
  branches
    .chain(stacks)
    .filter_map(|(key, of)| Some((key, landed_state(landed, &landed_subject(table, remote, of, pull_requests))?)))
    .collect()
}

/// What the starts of a table are decided on (`lands_of`, `land_decision`): the table of the last sync with the remote
/// branches as the deciding side knows them, its Patronus view and the user's robots, and the facts of the remote
/// services as the session holds them (the scenario facts of `bd` hold their reads so)
pub struct LandSources<'a> {
  /// The route of the repository into master with its gate (`landing_route_of`)
  pub route: &'a LandingRoute,
  /// A robot of Patronus lands the repository: its robots answered for it, or have not answered yet
  /// (`land::merges_on_github`)
  pub patronus: bool,
  /// The copies the pushes of the session into the target landed (`BaselinePushes::landed`); `None` for `bd`
  pub pushed: Option<&'a BTreeMap<String, BaselinePush>>,
  /// The head of the table as its grouping read it: the checked out branch with HEAD (which holds the originals of the
  /// copies), the baseline
  pub header: &'a TableHeader,
  pub table: &'a BranchTable,
  pub remote: &'a RemoteFacts,
  pub view: &'a PatronusView,
  pub robots: &'a [PatronusRobot],
  /// The branch of origin the robots push into ("master")
  pub target: &'a str,
  /// The branch prefix: the virtual branches a pull request may go into
  pub prefix: &'a str,
  /// Patronus names the GitHub repository the branches are mirrored to
  pub github: bool,
  pub profiles: &'a Fact<PatronusStartOptions>,
  pub pull_requests: &'a PullRequestsView,
  /// The review readiness of a subject (`stack:<root>` the whole stack); `None` while nobody asked
  pub readiness: &'a dyn Fn(&str) -> Option<&'a Fact<SubjectReadiness>>,
  /// The rules of the target, for a push into an approved pull request
  pub rules: Option<&'a Fact<BranchRules>>,
  /// How the landing needs of `view` stand: a start reads them only fresh (needs computed again for tips that moved, a
  /// value of the cached frame: a wait), a failed computation waits for nothing (the gate of the start checks)
  pub landing_needs: &'a FactState,
  /// The landing report of the table: a subject the fetched baseline has whole has nothing left to land
  pub baseline: &'a LandedSection,
  /// What the landing gate the deciding side ran of this start refuses (`bd`'s, of a whole stack too), in place of the
  /// landing needs of the view; `None`: the view's (a session runs the gate at the start)
  pub gate: Option<&'a [LandingRefusal]>,
  /// The refusals of the order of landing the user declared (`domain_policy::declared_needs`), by branch: known right
  /// after the sync, on every route and before Patronus answers, and refused beside what the gate refuses
  pub declared: &'a BTreeMap<String, Vec<LandingRefusal>>,
  /// A conflict the check of the deciding side against the newest target found; `None` without one, or when nothing
  /// checked (a session checks at the start)
  pub target_conflict: Option<TargetConflictFact<'a>>,
  /// The branches that are layers of a stack of GitHub (`github_layers_of`), by name
  pub github_layers: &'a BTreeMap<String, GitHubLayer>,
}

/// The decisions of the default intents of every subject of `state` (`LandDecisions`: a Safe Push with the default
/// profile, a Dry Run), by subject key; none before the Patronus view of the session (`land_sources`)
#[must_use]
pub fn lands_of(state: &TableState, facts: &FactStore, prefix: &str) -> BTreeMap<String, LandDecisions> {
  with_land_sources(state, facts, prefix, decide_lands).unwrap_or_default()
}

/// `decide` over the sources of the session: its table, its Patronus view while it stands, its facts; `None` before
/// its Patronus view
pub fn with_land_sources<T>(state: &TableState, facts: &FactStore, prefix: &str, decide: impl FnOnce(&LandSources<'_>) -> T) -> Option<T> {
  with_checked_land_sources(state, facts, prefix, &StartChecks::default(), decide)
}

/// What a start checked itself besides the facts of its session: the refusals of the landing gate it ran on the refs of
/// the last sync (`None`: the landing needs of the view decide), and the commit that conflicts with the newest target
#[derive(Debug, Clone, Default)]
pub struct StartChecks {
  pub gate: Option<Vec<LandingRefusal>>,
  /// The commit (a copy of the virtual branch) and its files
  pub target_conflict: Option<(String, Vec<String>)>,
}

/// `with_land_sources` with what the start checked itself (`StartChecks`)
pub fn with_checked_land_sources<T>(state: &TableState, facts: &FactStore, prefix: &str, checks: &StartChecks, decide: impl FnOnce(&LandSources<'_>) -> T) -> Option<T> {
  let part = facts.patronus.part();
  if !matches!(part.state, FactState::Fresh | FactState::Stale { .. }) {
    return None;
  }
  sources_of(state, facts, prefix, checks, decide)
}

/// The sources of the session as they stand, its Patronus view as it is (none known before the first: no robot holds
/// or lands anything): what a pull request or a review request is planned on, which needs no robot of its own; `None`
/// before the first table
pub fn with_pull_request_sources<T>(state: &TableState, facts: &FactStore, prefix: &str, decide: impl FnOnce(&LandSources<'_>) -> T) -> Option<T> {
  sources_of(state, facts, prefix, &StartChecks::default(), decide)
}

/// `decide` over the sources of the session of `state` and `facts`; `None` before the first table
fn sources_of<T>(state: &TableState, facts: &FactStore, prefix: &str, checks: &StartChecks, decide: impl FnOnce(&LandSources<'_>) -> T) -> Option<T> {
  let part = facts.patronus.part();
  let table = facts.table_facts(state)?;
  let robots = listed_robots(facts.robots.view());
  let target = baseline_on_remote(&state.parts.header.baseline_branch);
  let readiness = |key: &str| facts.readiness.fact(key);
  let route = landing_route_of(&state.parts.header, &state.parts.sections.landed, facts, state.operations());
  let github_layers = github_layers_of(state, facts, &route, &landed_states_of(state, facts));
  let declared = declared_needs_of(&table.table, |need| is_unapplied(&state.parts.sections.unapplied, need), &part.view);
  let sources = LandSources {
    route: &route,
    patronus: patronus_lands(facts.robots.view(), &state.parts.header.landing),
    pushed: Some(&facts.baseline_pushes.landed),
    header: &state.parts.header,
    table: &table.table,
    remote: &table.remote,
    view: &part.view,
    robots: &robots,
    target,
    prefix,
    github: facts.robots.view().head.value.as_ref().is_some_and(|head| head.github_repository.is_some()),
    profiles: facts.profiles.fact(),
    pull_requests: facts.pull_requests.view(),
    readiness: &readiness,
    rules: facts.rules.get(target).map(FactRecord::fact),
    landing_needs: &part.landing_needs,
    baseline: &state.parts.sections.landed,
    gate: checks.gate.as_deref(),
    declared: &declared,
    target_conflict: checks.target_conflict.as_ref().map(|(commit, files)| TargetConflictFact { commit, files }),
    github_layers: &github_layers,
  };
  Some(decide(&sources))
}

/// The refusals of the order the user declared of a table (`domain_policy::declared_needs`), with the running Safe
/// Push of each needed branch named (`name_landing_robots`, as a missing declaration names it). A need of a branch of
/// a companion refuses nothing here: only the companion says how its branch stands
#[must_use]
pub fn declared_needs_of(table: &BranchTable, unapplied: impl Fn(&str) -> bool, view: &PatronusView) -> BTreeMap<String, Vec<LandingRefusal>> {
  if table.needs.is_empty() {
    return BTreeMap::new();
  }
  let mut refusals = declared_refusals(&table.needs, &need_states(table, unapplied), &table.chains());
  let landing = landing_robots(view);
  for branch in refusals.values_mut() {
    name_landing_robots(branch, |needed| landing.get(needed).cloned());
  }
  refusals
}

/// Whether `refusal`, which a fix of row 1′ fixes (`RewriteIntent::fixes`), still asks for that fix in the session: a
/// refusal with the same fix (`LandingRefusal::fix`; the same need on another line, of another commit, asks for it all
/// the same), of the declared needs of the table now for a declared need, of the fresh landing needs of the view for a
/// refusal of the gate; `None` while those needs are not fresh (the needs of tips a sync moved are computed), which the
/// fix waits for. A computation that failed tells nothing, and a session without a table or without a view of its robots
/// (derived, or of the frame of an earlier run) computes no needs, as a start reads them (`facts_answered` of the engine):
/// the fix runs
#[must_use]
pub fn landing_refusal_stands(state: &TableState, facts: &FactStore, refusal: &LandingRefusal) -> Option<bool> {
  let Some(table) = facts.table_facts(state) else {
    return Some(true);
  };
  let part = facts.patronus.part();
  let Some(fix) = refusal.fix() else {
    return Some(true);
  };
  let has = |refusals: &[LandingRefusal]| refusals.iter().any(|it| it.fix() == Some(fix));
  if matches!(refusal, LandingRefusal::UnlandedNeed { .. }) {
    let declared = declared_needs_of(&table.table, |need| is_unapplied(&state.parts.sections.unapplied, need), &part.view);
    return Some(declared.values().any(|refusals| has(refusals)));
  }
  // a view of the frame of an earlier run is a view too: its needs are computed, stale at the first sync that moves a tip
  if !matches!(part.state, FactState::Fresh | FactState::Stale { .. } | FactState::Cached) {
    return Some(true);
  }
  match part.landing_needs {
    FactState::Fresh => Some(part.view.branches.values().any(|facts| match &facts.landing_needs {
      LandingNeeds::Known { refusals } => has(refusals),
      LandingNeeds::Unknown => false,
    })),
    FactState::Unavailable { .. } => Some(true),
    _ => None,
  }
}

/// An unapply keeps a branch of this name (`UnappliedBranchInfo::branch`)
#[must_use]
pub fn is_unapplied(unapplied: &[UnappliedBranchInfo], name: &str) -> bool {
  unapplied.iter().any(|branch| branch.branch == name)
}

/// The decisions of the default intents of every branch and of every whole stack that forks: both of a subject over
/// the one reading of its facts
#[must_use]
pub fn decide_lands(sources: &LandSources<'_>) -> BTreeMap<String, LandDecisions> {
  let landing = LandingFacts::new(sources.table, sources.remote, sources.view, sources.robots, None).with_pushed(sources.pushed);
  let branches = sources.table.branches.iter().map(|branch| Subject::branch(&branch.name));
  let stacks = sources
    .table
    .stack_branches
    .iter()
    .filter(|stack| !stack.members.is_empty())
    .map(|stack| Subject::whole_stack(&stack.root));
  branches
    .chain(stacks)
    .filter_map(|subject| {
      let key = subject.key();
      let decisions = with_land_facts(sources, &landing, &subject, &key, |facts, _| {
        let mut land = default_land(subject.clone(), PatronusPushMode::RebaseAutosquash);
        let safe_push = decide(facts, &land);
        land.mode = PatronusPushMode::DryRun;
        LandDecisions {
          safe_push,
          dry_run: decide(facts, &land),
        }
      })?;
      Some((key, decisions))
    })
    .collect()
}

/// The decision of `land` with the profiles it offers; `None` for a subject the table lacks, or a whole stack that
/// doesn't fork
#[must_use]
pub fn land_decision(sources: &LandSources<'_>, land: &Land) -> Option<(LandDecision, LandProfiles)> {
  let landing = LandingFacts::new(sources.table, sources.remote, sources.view, sources.robots, None).with_pushed(sources.pushed);
  let (decision, last) = with_land_facts(sources, &landing, &land.subject, &land.subject.key(), |facts, last| (decide(facts, land), last))?;
  let profiles = standing(sources.profiles).map_or_default(|options| offered_profiles(options, last, land.mode, land.without_approvals));
  Some((decision, profiles))
}

/// A start of `subject` in `mode` with the default profile, nothing allowed
fn default_land(subject: Subject, mode: PatronusPushMode) -> Land {
  Land {
    over_remotes: None,
    subject,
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

/// `decide` over the facts of a start of `subject` (its key `key`) in `sources`, with the profile of the last robot of
/// the subject (the default); `None` for a subject the table lacks, or a whole stack that doesn't fork
fn with_land_facts<'s, T>(
  sources: &LandSources<'s>,
  landing: &LandingFacts<'s>,
  subject: &Subject,
  key: &str,
  decide: impl FnOnce(&LandFacts<'_>, Option<&'s PatronusRobotProfile>) -> T,
) -> Option<T> {
  let (subject, robot, needs, pending) = match subject {
    Subject::Branch { name } => {
      // a start reads only fresh needs: those an earlier table left standing while the ones of this table are computed
      // keep the step, never the start (openspec/specs/branch/next-step/spec.md, "A start reads only fresh answers")
      let needs = match (sources.landing_needs, sources.view.branches.get(name.as_str()).map(|facts| &facts.landing_needs)) {
        (FactState::Fresh, Some(LandingNeeds::Known { refusals })) => Some(refusals.as_slice()),
        (FactState::Unavailable { .. }, _) => Some(&[][..]),
        _ => None,
      };
      let found = sources.gate.or(needs);
      (
        SubjectFacts::Branch(landing.branch_subject(name, Some(sources.pull_requests), sources.baseline)?),
        landing.robot_of(name),
        with_declared(sources.declared.get(name.as_str()), found),
        // a declared need refuses at once, and the start still waits for the gate beside it
        found.is_none(),
      )
    }
    Subject::WholeStack { root } => {
      let stack = sources.table.stack_branches.iter().find(|stack| stack.root == *root && !stack.members.is_empty())?;
      // its declared needs are those of every branch it lands: one robot lands them together; the needs of the build
      // those of its branches outside it, as the view found them fresh (`whole_stack_found`), else the gate of the start
      // checks it
      let declared = whole_stack_declared(sources.declared, stack);
      let found = sources
        .gate
        .map(<[LandingRefusal]>::to_vec)
        .or_else(|| whole_stack_found(sources.view, sources.landing_needs, stack));
      (
        SubjectFacts::WholeStack(landing.stack_subject(stack, Some(sources.pull_requests), sources.baseline)),
        landing.stack_robot(stack),
        with_declared(Some(&declared), Some(found.as_deref().unwrap_or_default())),
        false,
      )
    }
  };
  let needs = needs.as_deref();
  let last = robot.and_then(|robot| robot.profile.as_ref());
  let facts = LandFacts {
    route: sources.route,
    patronus: sources.patronus,
    target: sources.target,
    prefix: sources.prefix,
    github: sources.github,
    robots: &landing.robots,
    subject,
    profiles: sources.profiles,
    last_profile: last,
    pull_requests: sources.pull_requests,
    readiness: (sources.readiness)(key),
    rules: sources.rules,
    landing: needs,
    landing_pending: pending,
    target_conflict: sources.target_conflict,
    auto_groups: &sources.header.landing.auto_safe_push_groups,
  };
  Some(decide(&facts, last))
}

/// What the Safe Push of the whole stack of `stack` lands of `table` as it is now (`whole_stack_rest`), by what `view`
/// says merged Safe Pushes landed of each branch of it while it knows the branch as it is (`BranchTable::known_landed`):
/// the view the session shows may be of another table, stale while the view of this one is derived
pub(crate) fn stack_rest(table: &BranchTable, view: &PatronusView, repo: &Repository<'_>, stack: &StackBranchUpdate) -> WholeStackRest {
  let members = whole_stack_members(repo, &stack.root, &stack.members);
  whole_stack_rest(&stack.root, &members, stack.commit_count, |name| {
    let landed = view.branches.get(name).and_then(|facts| facts.landed_by.as_ref());
    (table.known_landed(name, landed), table.left_after(name, landed))
  })
}

/// The view knows `name` as the table has it now, and `ancestors`, every branch it is built on
/// (`BranchTable::view_knows`): what the view says of the branch reads what it says of them (what landed below it, what
/// holds them)
fn view_knows_with_ancestors(table: &BranchTable, view: &PatronusView, name: &str, ancestors: &[&str]) -> bool {
  let knows = |branch: &str| table.view_knows(branch, view.branches.get(branch).and_then(|facts| facts.landed_by.as_ref()));
  knows(name) && ancestors.iter().all(|ancestor| knows(ancestor))
}

/// The branches the whole stack of `stack` lands, its root first, each once
fn stack_members(stack: &StackBranchUpdate) -> Vec<&str> {
  let mut members = vec![stack.root.as_str()];
  members.extend(stack.members.iter().map(String::as_str).filter(|member| *member != stack.root));
  members
}

/// The landing needs a start of the whole stack of `stack` breaks as the view found them of its branches
/// (`whole_stack_refusals`): only while it knows every branch of it fresh, as a start reads only fresh needs; `None`
/// otherwise, and the gate of the start checks it
fn whole_stack_found(view: &PatronusView, state: &FactState, stack: &StackBranchUpdate) -> Option<Vec<LandingRefusal>> {
  if !matches!(state, FactState::Fresh) {
    return None;
  }
  let members = stack_members(stack);
  let found: Vec<&[LandingRefusal]> = members
    .iter()
    .map(|member| match view.branches.get(*member).map(|facts| &facts.landing_needs) {
      Some(LandingNeeds::Known { refusals }) => Some(refusals.as_slice()),
      _ => None,
    })
    .collect::<Option<_>>()?;
  Some(whole_stack_refusals(&members, found.into_iter().flatten()))
}

/// The declared needs a start of the whole stack of `stack` breaks: those of every branch it lands, each once, by the
/// branch that declared it (a need one of them inherits from another one of them is that one's own)
fn whole_stack_declared(declared: &BTreeMap<String, Vec<LandingRefusal>>, stack: &StackBranchUpdate) -> Vec<LandingRefusal> {
  let lands = |name: &str| name == stack.root || stack.members.iter().any(|member| member == name);
  stack
    .members
    .iter()
    .chain(std::iter::once(&stack.root))
    .filter_map(|name| declared.get(name))
    .flatten()
    .filter(|refusal| !matches!(refusal, LandingRefusal::UnlandedNeed { inherited_from: Some(from), .. } if lands(from)))
    .cloned()
    .collect()
}

/// What refuses a start: the declared needs of its subject first, then what the gate refuses of it; `None` while
/// neither is known. A declared need refuses although the gate did not run or has not answered: it is no build
fn with_declared(declared: Option<&Vec<LandingRefusal>>, found: Option<&[LandingRefusal]>) -> Option<Vec<LandingRefusal>> {
  match (declared.filter(|declared| !declared.is_empty()), found) {
    (None, found) => found.map(<[LandingRefusal]>::to_vec),
    (Some(declared), found) => Some(declared.iter().chain(found.unwrap_or_default()).cloned().collect()),
  }
}

/// What a row of the table says of its subject for its next step and its node: the sync of it, its failure, its
/// commits, its block and whether it stays local. A session reads it of its rows (`row_of_view`), `brd status` of the
/// grouping it read without a sync (`grouped_rows`)
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowFacts {
  pub syncing: bool,
  pub status: BranchStatus,
  pub sync_failed: bool,
  /// The reason of its stack problem, where the sync says it
  pub problem: Option<String>,
  pub commit_count: usize,
  /// The parent of a blocked branch (`blocking_parent`)
  pub blocked_by: Option<String>,
  pub parked: Option<Parked>,
  /// Of a root: the parked member its stack branch holds, with the branch it is parked with
  pub stack_parked: Option<Parked>,
}

/// The row facts of a branch of a session
#[must_use]
pub fn row_of_view(branch: &BranchView) -> RowFacts {
  let stack = branch.head.stack.as_ref();
  RowFacts {
    syncing: branch.sync.status == BranchStatus::Syncing,
    status: branch.sync.status,
    sync_failed: branch.sync.has_error,
    problem: stack.and_then(|stack| stack.problems.first()).map(|problem| problem.reason.clone()),
    commit_count: branch.commits.len(),
    blocked_by: blocking_parent(branch.sync.status, stack),
    parked: branch.structure.parked.clone(),
    stack_parked: branch.structure.stack_parked.as_ref().map(member_parked),
  }
}

/// The parent a blocked branch waits for: the one its block names, else the branch it is built on, else its declared
/// parent; none for a branch that is not blocked
pub(crate) fn blocking_parent(status: BranchStatus, stack: Option<&BranchStack>) -> Option<String> {
  if status != BranchStatus::Blocked {
    return None;
  }
  let stack = stack?;
  stack
    .blocked_by
    .as_ref()
    .map(|block| block.parent.clone())
    .or_else(|| stack.effective_base.clone())
    .or_else(|| stack.declared_parent.clone())
}

/// The rows of `table` as a grouping read without a sync has them (`brd status`, `brd safe-push --dry-run` over the table of
/// its sync), in its order
#[must_use]
pub fn grouped_rows(table: &BranchTable) -> Vec<(String, RowFacts)> {
  let repo = Repository::of_grouping(&table.branches, &table.parked);
  table
    .branches
    .iter()
    .map(|branch| (branch.name.clone(), row_of_grouped(&repo, branch, table.stack(&branch.name))))
    .collect()
}

/// The row facts of a grouped branch of `repo`: nothing syncs, a failure is not known; `stack` the stack branch of a
/// root
fn row_of_grouped(repo: &Repository<'_>, branch: &GroupedBranchInfo, stack: Option<&StackBranchUpdate>) -> RowFacts {
  let placed = branch.stack.as_ref();
  let blocked_by = placed.and_then(|placed| placed.blocked_by.as_ref()).map(|block| block.parent.clone());
  RowFacts {
    syncing: false,
    status: if blocked_by.is_some() { BranchStatus::Blocked } else { BranchStatus::Unchanged },
    sync_failed: false,
    problem: placed.and_then(|placed| placed.problems.first()).map(|problem| problem.reason.clone()),
    commit_count: branch.commits.len(),
    blocked_by,
    parked: parked_state(repo, &branch.name),
    stack_parked: stack_parked(repo, stack).as_ref().map(member_parked),
  }
}

/// The parked member a stack branch holds, as the step of the whole stack names it: the branch it is parked with
fn member_parked(member: &ParkedMember) -> Parked {
  Parked {
    note: member.parked.note.clone(),
    with: Some(member.parked.with.clone().unwrap_or_else(|| member.member.clone())),
  }
}

/// What the next steps and the nodes of a table are decided on (`next_steps`): the table of the last sync with the
/// remote branches as the deciding side knows them, its rows as they are now, the Patronus view and the robots, and the
/// facts of the remote services as the session holds them (`bd` holds its own reads, those it didn't read unknown)
pub struct StepSources<'a> {
  /// The route of the repository into master with its gate (`landing_route_of`)
  pub route: &'a LandingRoute,
  /// What the route and the slots of the landing are decided on of git (`TableHeader::landing`): what is known at the
  /// first view, before Patronus and GitHub answer
  pub landing: &'a LandingRemote,
  pub table: &'a BranchTable,
  pub remote: &'a RemoteFacts,
  /// The rows, in the order of the table, by branch
  pub rows: &'a [(String, RowFacts)],
  pub view: &'a PatronusView,
  pub robots: &'a RobotsView,
  /// How Patronus stands for the repository (`PatronusStanding::of` its head and the state of the view)
  pub patronus: &'a PatronusStanding,
  /// How the landing needs of `view` stand
  pub landing_needs: &'a FactState,
  pub pull_requests: &'a PullRequestsView,
  /// Where each open pull request goes (`open_pull_requests_view`), by subject key
  pub open_pull_requests: &'a BTreeMap<String, PullRequestView>,
  /// What landed each subject (`landed_states`), by subject key
  pub landed: &'a BTreeMap<String, Landed>,
  /// The review readiness of a subject (`stack:<root>` the whole stack); `None` while nobody asked
  pub readiness: &'a dyn Fn(&str) -> Option<&'a Fact<SubjectReadiness>>,
  /// The branch of origin the robots push into ("master")
  pub target: &'a str,
  /// The stack branches as the view of a session has them, by root, whose tips its rows show (`TableState::stack`);
  /// `None`: those of `table`
  pub view_stacks: Option<&'a BTreeMap<String, StackBranchUpdate>>,
  /// How `view` stands (`PatronusPart::state`): of a subject it doesn't know as it is, a derivation of this table that
  /// failed after it (`PatronusStanding::of_unknown`)
  pub view_state: &'a FactState,
  /// The refusals of the order of landing the user declared (`domain_policy::declared_needs`), by branch: the row
  /// names them right after the sync, on every route and before Patronus answers
  pub declared: &'a BTreeMap<String, Vec<LandingRefusal>>,
}

impl StepSources<'_> {
  fn robot(&self, id: Option<&str>) -> Option<&PatronusRobot> {
    self.robots.robots.get(id?)
  }

  /// The failed Safe Push of `branch` itself, as the view names its robot, whose restart the view offers with nothing
  /// refusing it: the only robot an edge that needs the branch may restart (`needed_restart`), before the row of the
  /// branch says whether it offers that restart. A Dry Run lands nothing, so no edge restarts one
  fn restart_candidate(&self, branch: &str) -> Option<&PatronusRobot> {
    let id = self.view.branches.get(branch)?.robot_id.as_deref()?;
    let offered = self.view.restarts.get(id).is_some_and(|restart| restart.refusal.is_none());
    self
      .robot(Some(id))
      .filter(|robot| offered && robot.status == PatronusRobotStatus::Failure && robot.push_mode == PatronusPushMode::RebaseAutosquash)
  }

  /// The failed Safe Push of `branch` that an edge needing the branch restarts first (`EdgeState::NeededFailed`): the
  /// restart the row of the branch offers itself (`offered_restart` of `step`, its next step), of its candidate
  /// (`restart_candidate`). One its row offers no restart of (a branch the sync did not build, a robot that failed for
  /// the approvals the branch still lacks, an ancestor that lands) leaves the edge open: the start of that branch says
  /// what holds it
  fn needed_restart(&self, branch: &str, step: &NextStep) -> Option<RobotOf> {
    let robot = self.restart_candidate(branch)?;
    (offered_restart(step) == Some(robot.id.as_str())).then(|| Subject::branch(branch).robot_of(&robot.id))
  }

  /// The robot of a subject with what the session learned of it; `restart` whether its restart is offered
  fn step_robot(&self, id: Option<&str>, restart: impl Fn(&PatronusRobot) -> bool) -> Option<StepRobot<'_>> {
    let robot = self.robot(id)?;
    let offered = self
      .view
      .restarts
      .get(&robot.id)
      .is_some_and(|offered| offered.action == RestartAction::Restart || restart(robot));
    Some(StepRobot {
      robot,
      needs_review: self.robots.needs_review.get(&robot.id).copied(),
      problems_failed: self.robots.problems_failed.get(&robot.id).map(String::as_str),
      failing: self.robots.failing.contains(&robot.id),
      restart: offered,
    })
  }

  /// The open pull request of the whole stack `name` is a branch of
  fn stack_pull_request_of(&self, name: &str) -> Option<StackPullRequest> {
    let stack = self.table.stack_branches.iter().find(|stack| stack.members.iter().any(|member| member == name))?;
    let pull_request = self.pull_requests.stack_pull_requests.get(&stack.root).filter(|it| it.state == PullRequestState::Open)?;
    Some(StackPullRequest {
      number: pull_request.number,
      root: stack.root.clone(),
    })
  }

  /// The GitHub repository of the branches is known
  fn repository(&self) -> bool {
    github_repository_known(self.pull_requests, self.robots, self.landing)
  }
}

/// What holds the push of a branch now, with its robot: a hold of the view (`BranchLanding::hold`) whose robot holds
/// pushes, or merged for a hold of what landed
pub(crate) fn live_hold<'a>(facts: &'a BranchPatronus, robots: &'a RobotsView, commits: Option<&[Commit]>) -> Option<(&'a HoldView, &'a PatronusRobot)> {
  hold_now(facts, |id| robots.robots.get(id), commits)
}

/// The next step and the node of every branch of the rows of `sources` and of every whole stack that forks, by subject
/// key (`domain_policy::next_step`, `domain_policy::landing_node`)
#[must_use]
pub fn next_steps(sources: &StepSources<'_>) -> BTreeMap<String, NextStepView> {
  let repo = Repository::of_grouping(&sources.table.branches, &sources.table.parked);
  // a declared need refuses the start before the landing needs of the view are computed, and where nothing computes
  // them: the row says it as soon as the sync read the store
  let merged_needs: BTreeMap<&str, Vec<LandingRefusal>> = sources
    .declared
    .iter()
    .filter(|(_, declared)| !declared.is_empty())
    .map(|(branch, declared)| {
      let found = match sources.view.branches.get(branch).map(|facts| &facts.landing_needs) {
        Some(LandingNeeds::Known { refusals }) => refusals.as_slice(),
        _ => &[],
      };
      (branch.as_str(), declared.iter().chain(found).cloned().collect())
    })
    .collect();
  let repository = sources.repository();
  let patronus = sources.patronus.answer();
  // of a subject the view doesn't know as it is: pending while the view of this table is derived, or its failure
  let unknown = sources.patronus.of_unknown(sources.view_state);
  let listing = Listing::of_remote(&sources.pull_requests.head, sources.landing);
  let rows: HashMap<&str, &RowFacts> = sources.rows.iter().map(|(name, row)| (name.as_str(), row)).collect();
  let context = RowContext {
    sources,
    repo: &repo,
    merged_needs: &merged_needs,
    repository,
    patronus,
    unknown: &unknown,
    listing,
  };
  // the restart the row of each branch offers itself, which an edge that needs the branch restarts first: only of a
  // failed robot whose restart the view offers (`restart_candidate`), decided as its row decides it with no edge
  // restarting anything, which a step of rows 2 and 3 never reads (any need is row 1′)
  let own_restarts: HashMap<&str, RobotOf> = sources
    .rows
    .iter()
    .filter(|(name, _)| sources.restart_candidate(name).is_some())
    .filter_map(|(name, row)| {
      let inputs = context.inputs(name, row, &|_| None);
      let step = next_step(&context.facts(&inputs, None));
      Some((name.as_str(), sources.needed_restart(name, &step)?))
    })
    .collect();
  let restart_of = |branch: &str| own_restarts.get(branch).cloned();
  // in the order of the stacks, then of the rows: collected into the map at once
  let mut steps = Vec::with_capacity(sources.rows.len() + sources.table.stack_branches.len());
  // the whole stacks first, by root, their node and their step: the row of the root of each may host it
  let mut hosted: HashMap<String, (LandingNode, NextStep, Vec<LandingEdge>)> = HashMap::new();
  for stack in sources.table.stack_branches.iter().filter(|stack| !stack.members.is_empty()) {
    let key = stack_readiness_key(&stack.root);
    let facts = sources.view.stacks.get(&stack.root);
    let landing = facts.map(|facts| &facts.landing);
    // of the table as it is now: the view the session shows may be of another one
    let rest = stack_rest(sources.table, sources.view, &repo, stack);
    let known = stack.members.iter().all(|member| {
      let landed = sources.view.branches.get(member).and_then(|facts| facts.landed_by.as_ref());
      sources.table.view_knows(member, landed)
    });
    let robot = sources.step_robot(facts.and_then(|facts| facts.robot_id.as_deref()), |robot| {
      robot.branch_name.is_none() && robot.stack_root.is_some()
    });
    let subject = Subject::whole_stack(&stack.root);
    let root_row = rows.get(stack.root.as_str());
    // of the table and the robots as they are: the view may be of another table
    let hold = stack_hold_now(
      sources.view,
      |id| sources.robot(Some(id)),
      &repo,
      stack,
      |member| sources.table.branch(member).map(|branch| branch.commits.as_slice()),
    );
    // its own robot holds it: what the page names of the hold of its push
    let own_robot = match hold {
      Some(Reason::StackHeld { robot_id, .. }) => Some(HoldView {
        kind: HoldKind::Own,
        started_by: sources.robot(Some(&robot_id)).and_then(|robot| robot.started_by.clone()),
        by: RobotOf {
          branch: stack.root.clone(),
          robot_id,
          whole_stack: true,
        },
        carried: None,
      }),
      _ => None,
    };
    // before the view names what is left of it, every branch of its stack branch
    // none landed: every branch of it, as `whole_stack_rest` leaves them
    let lands = rest.members.len();
    // the needs of what it lands outside it, as its unit in the landing plan has them: those the starts of its branches
    // found and declared, lifted to its root (`whole_stack_refusals`, `landing_edges`)
    let members = stack_members(stack);
    let member_needs: Vec<(&str, Needs<'_>)> = members
      .iter()
      .map(|member| {
        let needs = match merged_needs.get(member) {
          Some(refusals) => Needs::Known(refusals),
          None => Needs::of(sources.view.branches.get(*member).map(|facts| &facts.landing_needs), sources.landing_needs),
        };
        (*member, needs)
      })
      .collect();
    let found: Vec<(&str, &[LandingRefusal])> = member_needs
      .iter()
      .filter_map(|(member, needs)| match needs {
        Needs::Known(refusals) => Some((*member, *refusals)),
        Needs::Computing | Needs::Unknown => None,
      })
      .collect();
    let refusals = whole_stack_refusals(&members, found.iter().flat_map(|(_, refusals)| refusals.iter()));
    let edges = stack_edges(&repo, &stack.root, &members, &found, &restart_of);
    let computing = member_needs.iter().any(|(_, needs)| matches!(needs, Needs::Computing));
    let needs = if !refusals.is_empty() || (!computing && !found.is_empty()) {
      Needs::Known(&refusals)
    } else if computing {
      Needs::Computing
    } else {
      Needs::Unknown
    };
    let (start, beside, dry_run_start) = landing.map_or((None, None, None), |landing| (landing.start.as_ref(), landing.beside.as_ref(), landing.dry_run.as_ref()));
    let step = StepFacts {
      subject: &subject,
      route: sources.route,
      patronus: if known { patronus } else { unknown.answer() },
      syncing: stack.members.iter().any(|member| rows.get(member.as_str()).is_some_and(|row| row.syncing)),
      sync_failed: false,
      problem: None,
      commit_count: usize::try_from(stack.commit_count).unwrap_or(usize::MAX),
      blocked: false,
      start,
      beside,
      dry_run_start,
      landing_part: facts
        .and_then(|facts| facts.landing_member.as_ref())
        .is_some_and(|member| sources.robot(Some(&member.robot_id)).is_some_and(is_active)),
      held: own_robot.is_some(),
      parked: root_row.and_then(|row| row.stack_parked.as_ref()),
      landed: sources.landed.get(&key),
      // the tip of its stack branch as the view shows it, as the remote status is the view's (`session_remote`)
      tip: sources
        .view_stacks
        .and_then(|stacks| stacks.get(&stack.root))
        .map_or(stack.tip.as_deref(), |view| view.tip.as_deref()),
      remote: sources.remote.stacks.get(&stack.root).and_then(RemoteFact::branch),
      robot,
      own_robot_landed: rest.by_own_robot && rest.members.is_empty(),
      listing,
      pull_request: sources.pull_requests.stack_pull_requests.get(&stack.root).map(|pull_request| StepPullRequest {
        pull_request,
        base: sources.open_pull_requests.get(&key).map(|open| &open.base),
      }),
      target: sources.target,
      needs,
      edges: &edges,
      readiness: (sources.readiness)(&key),
      stack_pull_request: None,
      repository,
      merge_methods: sources.pull_requests.merge_methods,
      lands: u32::try_from(lands).unwrap_or(u32::MAX),
      listed: Some(&sources.pull_requests.pull_requests),
      unit: None,
      auto_groups: &sources.landing.auto_safe_push_groups,
    };
    // a whole stack has no Status cell: its start asks of the generated files of its stack branch
    let node = NodeFacts {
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
    };
    let decided = next_step(&step);
    let view = NextStepView {
      node: landing_node_of_step(&node, &decided),
      step: decided,
      status: RowStatus::default(),
      rest: Some(Box::new(rest)),
      hold: own_robot.map(Box::new),
      fix_hold: None,
      push: PushSlot::default(),
      hosted: None,
    };
    // the row of its root may host it: its slot, S, its node and its Status cell show it (`hosts_whole_stack`)
    hosted.insert(stack.root.clone(), (view.node.clone(), view.step.clone(), edges.clone()));
    steps.push((key, view));
  }
  // the roots that host their whole stack, decided first: a branch of such a stack says a need of the unit as a state,
  // which the row of its root shows once and fixes (`StepKind::LandsWith`)
  let mut hosting_roots: HashSet<&str> = HashSet::with_capacity(hosted.len());
  let roots_first = sources
    .rows
    .iter()
    .filter(|(name, _)| hosted.contains_key(name))
    .chain(sources.rows.iter().filter(|(name, _)| !hosted.contains_key(name)));
  for (name, row) in roots_first {
    let inputs = context.inputs(name, row, &restart_of);
    let unit = inputs
      .ancestors
      .first()
      .filter(|root| hosting_roots.contains(**root))
      .and_then(|root| hosted.get(*root))
      .map(|(_, _, edges)| StackUnit { root: inputs.ancestors[0], edges });
    let step = context.facts(&inputs, unit);
    let (facts, hold, remote) = (inputs.facts, inputs.hold, inputs.remote);
    // a canceling Safe Push lands nothing
    let lands_span = facts
      .and_then(|facts| facts.span.as_ref())
      .filter(|span| sources.robot(Some(&span.by.robot_id)).is_some_and(holds_pushes));
    let lands_with = lands_span.map(|span| &span.by);
    // the commits of the branch its commit lacks, as its content told
    let lands_after = lands_span
      .and_then(|span| span.carried.as_ref())
      .map(|carried| u32::try_from(step.commit_count.saturating_sub(carried.commits.len())).unwrap_or(u32::MAX));
    // the generated files the words merged that its copy holds, and how what lands from its root gets the commit the copy
    // lacks
    let regenerate = sources.table.regenerate.get(name.as_str()).map_or(&[][..], Vec::as_slice);
    let regenerate_fix = sources.table.regenerate_fix(name);
    let node = NodeFacts {
      step,
      status: row.status,
      blocked_by: row.blocked_by.as_deref(),
      lands_with,
      lands_failing: lands_with.is_some_and(|by| sources.robots.failing.contains(&by.robot_id)),
      lands_after,
      push_pending: remote.is_some_and(|remote| !remote.up_to_date),
      regenerate,
      regenerate_fix: regenerate_fix.as_ref(),
      shown: sources.pull_requests.shown_reviews.get(name.as_str()),
    };
    // the root of a stack that lands as its whole stack hosts it: the node and the Status cell its row shows say what its
    // slot shows
    let hosting = hosted
      .get(name.as_str())
      .filter(|(stack_node, stack_step, _)| hosts_whole_stack(&node, stack_node, stack_step));
    if hosting.is_some() {
      hosting_roots.insert(name.as_str());
    }
    let decided = next_step(&step);
    let view = NextStepView {
      status: row_status_of_step(&node, &decided),
      node: landing_node_of_step(&node, &decided),
      step: decided,
      rest: None,
      hold: hold.map(|(hold, _)| Box::new(hold.clone())),
      fix_hold: hold.map(|(hold, _)| Box::new(fix_hold(hold, sources.robots.failing.contains(&hold.by.robot_id)))),
      push: PushSlot::default(),
      hosted: hosting.map(|(stack_node, stack_step, _)| {
        Box::new(HostedStack {
          node: root_own_node(&node).unwrap_or_else(|| stack_node.clone()),
          status: hosting_row_status(&node, stack_step),
        })
      }),
    };
    steps.push((name.clone(), view));
  }
  steps.into_iter().collect()
}

/// What the steps of the rows of a table are decided on beside `sources`, read once by `next_steps`
struct RowContext<'s, 'a> {
  sources: &'s StepSources<'a>,
  repo: &'s Repository<'a>,
  /// The order the user declared with the needs the check found, by branch
  merged_needs: &'s BTreeMap<&'a str, Vec<LandingRefusal>>,
  repository: bool,
  patronus: PatronusAnswer<'a>,
  /// How Patronus stands for a subject the view doesn't know as it is
  unknown: &'s PatronusStanding,
  listing: Listing<'a>,
}

/// The inputs of the step of the row of a branch that its `StepFacts` borrow (`RowContext::facts`)
struct RowInputs<'s> {
  name: &'s str,
  row: &'s RowFacts,
  facts: Option<&'s BranchPatronus>,
  robot: Option<StepRobot<'s>>,
  /// Its ancestors, the root first
  ancestors: Vec<&'s str>,
  known: bool,
  own_robot_landed: bool,
  hold: Option<(&'s HoldView, &'s PatronusRobot)>,
  subject: Subject,
  stack_pull_request: Option<StackPullRequest>,
  remote: Option<RemoteBranch<'s>>,
  needs: Needs<'s>,
  edges: Vec<LandingEdge>,
}

impl<'s, 'a: 's> RowContext<'s, 'a> {
  /// The inputs of the step of the row `name`; `restart_of` the restart of a branch it needs (`needed_restart`)
  fn inputs(&self, name: &'s str, row: &'s RowFacts, restart_of: &dyn Fn(&str) -> Option<RobotOf>) -> RowInputs<'s> {
    let sources = self.sources;
    let facts = sources.view.branches.get(name);
    let robot = sources.step_robot(facts.and_then(|facts| facts.robot_id.as_deref()), |_| true);
    let landed_by = facts.and_then(|facts| facts.landed_by.as_ref());
    let ancestors = build_ancestors(self.repo, name);
    let known = view_knows_with_ancestors(sources.table, sources.view, name, &ancestors);
    // all of the branch as the table has it now: every commit of it one the robot landed
    let own_robot_landed = landed_by
      .zip(robot)
      .is_some_and(|(landed, robot)| landed.own && sources.table.landed_whole(name, landed) && landed.by.robot_id == robot.robot.id);
    let commits = sources.table.branch(name).map(|branch| branch.commits.as_slice());
    let needs = match self.merged_needs.get(name) {
      Some(refusals) => Needs::Known(refusals),
      None => Needs::of(facts.map(|facts| &facts.landing_needs), sources.landing_needs),
    };
    let edges = match needs {
      Needs::Known(refusals) if !refusals.is_empty() => branch_edges(self.repo, name, ancestors.first().copied().unwrap_or(name), refusals, restart_of),
      _ => Vec::new(),
    };
    RowInputs {
      name,
      row,
      facts,
      robot,
      known,
      own_robot_landed,
      hold: facts.and_then(|facts| live_hold(facts, sources.robots, commits)),
      subject: Subject::branch(name),
      stack_pull_request: sources.stack_pull_request_of(name),
      remote: sources.remote.branches.get(name).and_then(RemoteFact::branch),
      needs,
      edges,
      ancestors,
    }
  }

  /// The facts the step of the row of `inputs` is decided on; `unit` the whole stack its root's row hosts
  fn facts<'b>(&'b self, inputs: &'b RowInputs<'s>, unit: Option<StackUnit<'b>>) -> StepFacts<'b> {
    let sources = self.sources;
    let (name, row, facts) = (inputs.name, inputs.row, inputs.facts);
    let landing = facts.map(|facts| &facts.landing);
    let landed_whole = |ancestor: &&str| {
      let landed = sources.view.branches.get(*ancestor).and_then(|facts| facts.landed_by.as_ref());
      let commits = sources.table.branch(ancestor).map(|branch| branch.commits.as_slice());
      landed.is_some_and(|landed| landed_whole_now(landed, |id| sources.robot(Some(id)), commits).is_some())
    };
    let (start, beside, dry_run_start) = landing.map_or((None, None, None), |landing| (landing.start.as_ref(), landing.beside.as_ref(), landing.dry_run.as_ref()));
    StepFacts {
      subject: &inputs.subject,
      route: sources.route,
      patronus: if inputs.known { self.patronus } else { self.unknown.answer() },
      syncing: row.syncing,
      sync_failed: row.sync_failed,
      problem: row.problem.as_deref(),
      commit_count: row.commit_count,
      blocked: row.status == BranchStatus::Blocked,
      start,
      beside,
      dry_run_start,
      landing_part: facts
        .and_then(|facts| facts.landing_ancestor.as_ref())
        .is_some_and(|ancestor| sources.robot(Some(&ancestor.robot_id)).is_some_and(is_active)),
      held: inputs.hold.is_some(),
      parked: row.parked.as_ref(),
      landed: sources.landed.get(name),
      tip: sources.table.tip_of(name),
      remote: inputs.remote,
      robot: inputs.robot,
      own_robot_landed: inputs.own_robot_landed,
      listing: self.listing,
      pull_request: sources.pull_requests.pull_requests.get(name).map(|pull_request| StepPullRequest {
        pull_request,
        base: sources.open_pull_requests.get(name).map(|open| &open.base),
      }),
      target: sources.target,
      needs: inputs.needs,
      edges: &inputs.edges,
      readiness: (sources.readiness)(name),
      stack_pull_request: inputs.stack_pull_request.as_ref(),
      repository: self.repository,
      merge_methods: sources.pull_requests.merge_methods,
      lands: u32::try_from(inputs.ancestors.iter().filter(|ancestor| !landed_whole(ancestor)).count() + 1).unwrap_or(u32::MAX),
      listed: Some(&sources.pull_requests.pull_requests),
      unit,
      auto_groups: &sources.landing.auto_safe_push_groups,
    }
  }
}

/// The edges of the start of the whole stack of `root` (`members`, its root first), of the needs its branches have
/// (`needs`), lifted to its root as its unit in the landing plan has them (`landing_edges`), but of a branch of it, with
/// their actions; `restart_of` the restart of a needed branch (`needed_restart`)
fn stack_edges(repo: &Repository<'_>, root: &str, members: &[&str], needs: &[(&str, &[LandingRefusal])], restart_of: &dyn Fn(&str) -> Option<RobotOf>) -> Vec<LandingEdge> {
  let mut edges = landing_edges(
    needs.iter().map(|(branch, refusals)| (*branch, root, *refusals)),
    |name| members.contains(&name).then_some(root),
    restart_of,
  );
  edges.retain(|edge| !members.contains(&edge.needed.as_str()));
  with_edge_actions(&mut edges, |edge| restack_forks(repo, edge));
  edges
}

/// The edges of the start of `branch` (root of what lands `root`) of `refusals`, with their actions
/// (`edges_of`, `with_edge_actions`); `restart_of` the restart of a needed branch (`needed_restart`)
fn branch_edges(repo: &Repository<'_>, branch: &str, root: &str, refusals: &[LandingRefusal], restart_of: &dyn Fn(&str) -> Option<RobotOf>) -> Vec<LandingEdge> {
  let mut edges = edges_of(branch, root, refusals, restart_of);
  with_edge_actions(&mut edges, |edge| restack_forks(repo, edge));
  edges
}

/// Whether landing `edge` together (the restack of its fix) makes a stack that forks (`together_forks`)
fn restack_forks(repo: &Repository<'_>, edge: &LandingEdge) -> bool {
  match &edge.fix {
    Some(LandingFix::Restack { branch, onto }) => together_forks(repo, branch, onto),
    _ => false,
  }
}

/// The landing plan of the table of `sources` over its next steps and nodes (`next_steps`), for the app and `brd plan`
/// (`domain_policy::landing_plan`): the units, the edges of the landing needs of every row with the order the user
/// declared, the waves, the parked branches and the offers to land together with their price
#[must_use]
pub fn landing_plan_of(sources: &StepSources<'_>, steps: &BTreeMap<String, NextStepView>) -> LandingPlan {
  let repo = Repository::of_grouping(&sources.table.branches, &sources.table.parked);
  let table_stacks: BTreeMap<String, StackBranchUpdate>;
  let stacks = if let Some(stacks) = sources.view_stacks {
    stacks
  } else {
    table_stacks = sources.table.stack_branches.iter().map(|stack| (stack.root.clone(), stack.clone())).collect();
    &table_stacks
  };
  let whole_stack_key = |root: &str| match whole_stack_view(&repo, stacks, root)? {
    WholeStackView::Forking { .. } => Some(stack_readiness_key(root)),
    WholeStackView::Chain { leaf } => Some(leaf),
  };
  let node_kind = |key: &str| steps.get(key).map(|view| view.node.kind);
  let rows: HashMap<&str, &RowFacts> = sources.rows.iter().map(|(name, row)| (name.as_str(), row)).collect();
  let commit_count = |name: &str| rows.get(name).map_or(0, |row| u32::try_from(row.commit_count).unwrap_or(u32::MAX));
  let footprints = &sources.view.footprints;
  let units = landing_units(&UnitFacts {
    repo: &repo,
    whole_stack_key: &whole_stack_key,
    node_kind: &node_kind,
    commit_count: &commit_count,
    footprints,
  });
  // the needs as the rows read them: the order the user declared with what the check found, else the found ones
  let merged: Vec<(&str, Vec<LandingRefusal>)> = sources
    .rows
    .iter()
    .filter_map(|(name, _)| {
      let found = match sources.view.branches.get(name).map(|facts| &facts.landing_needs) {
        Some(LandingNeeds::Known { refusals }) => refusals.as_slice(),
        _ => &[],
      };
      let declared = sources.declared.get(name).map_or(&[][..], Vec::as_slice);
      let refusals: Vec<LandingRefusal> = declared.iter().chain(found).cloned().collect();
      (!refusals.is_empty()).then_some((name.as_str(), refusals))
    })
    .collect();
  let open_pull_request = |key: &str| match key.strip_prefix("stack:") {
    Some(root) => sources
      .pull_requests
      .stack_pull_requests
      .get(root)
      .filter(|it| it.state == PullRequestState::Open)
      .map(|it| it.number),
    None => sources
      .pull_requests
      .pull_requests
      .get(key)
      .filter(|it| it.state == PullRequestState::Open)
      .map(|it| it.number),
  };
  // the restart an edge restarts first is the one the row of the needed branch offers (`needed_restart`)
  let restart_of = |branch: &str| steps.get(branch).and_then(|view| sources.needed_restart(branch, &view.step));
  landing_plan(PlanFacts {
    repo: &repo,
    units,
    needs: merged.iter().map(|(name, refusals)| (*name, refusals.as_slice())).collect(),
    stale: !matches!(sources.landing_needs, FactState::Fresh),
    restart_of: &restart_of,
    footprints,
    github: !matches!(sources.route, LandingRoute::Patronus { .. }),
    open_pull_request: &open_pull_request,
  })
}

/// The open pull request of each subject of `state` as the rules read it (`open_pull_requests_view`), over the pull
/// requests and the readiness of the session of `prefix`
#[must_use]
pub fn session_open_pull_requests(state: &TableState, facts: &FactStore, prefix: &str) -> BTreeMap<String, PullRequestView> {
  open_pull_requests_of(state, facts, prefix, &session_github_layers(state, facts))
}

/// The layers of the stacks of GitHub of `state` over its route and what landed (`github_layers_of`), for a caller
/// without the derived parts of the view: `bd`, a read of the session
#[must_use]
pub fn session_github_layers(state: &TableState, facts: &FactStore) -> BTreeMap<String, GitHubLayer> {
  let route = landing_route_of(&state.parts.header, &state.parts.sections.landed, facts, state.operations());
  github_layers_of(state, facts, &route, &landed_states_of(state, facts))
}

/// `session_open_pull_requests` over the layers of the stacks of GitHub the caller derived (`github_layers_of`)
#[must_use]
pub fn open_pull_requests_of(state: &TableState, facts: &FactStore, prefix: &str, layers: &BTreeMap<String, GitHubLayer>) -> BTreeMap<String, PullRequestView> {
  let parts = &state.parts;
  let readiness = |key: &str| facts.readiness.fact(key)?.value.as_ref().map(|subject| &subject.readiness);
  open_pull_requests_view(
    baseline_on_remote(&parts.header.baseline_branch),
    |name| parts.branches.contains_key(name),
    |root| parts.stacks.contains_key(root),
    facts.pull_requests.view(),
    readiness,
    prefix,
    |name| layers.get(name).and_then(|layer| layer.parent.as_deref()),
  )
}

/// The next step and the node of every row of `state` and of every whole stack that forks (`next_steps`), over the
/// facts of the session: where each open pull request goes (`open`, `open_pull_requests_view`) and what landed each
/// subject (`landed`, `landed_states_of`); none before the first sync
#[must_use]
pub fn next_steps_of(state: &TableState, facts: &FactStore, open: &BTreeMap<String, PullRequestView>, landed: &BTreeMap<String, Landed>) -> BTreeMap<String, NextStepView> {
  with_step_sources(state, facts, open, landed, next_steps).unwrap_or_default()
}

/// `next_steps_of` with the landing plan over them (`landing_plan_of`); an empty plan before the first sync
#[must_use]
pub fn steps_and_plan_of(
  state: &TableState,
  facts: &FactStore,
  open: &BTreeMap<String, PullRequestView>,
  landed: &BTreeMap<String, Landed>,
) -> (BTreeMap<String, NextStepView>, LandingPlan) {
  with_step_sources(state, facts, open, landed, |sources| {
    let steps = next_steps(sources);
    let plan = landing_plan_of(sources, &steps);
    (steps, plan)
  })
  .unwrap_or_default()
}

/// What `decide` makes of the step sources of `state` over the facts of the session (`next_steps_of`); none before the
/// first sync
fn with_step_sources<T>(
  state: &TableState,
  facts: &FactStore,
  open: &BTreeMap<String, PullRequestView>,
  landed: &BTreeMap<String, Landed>,
  decide: impl FnOnce(&StepSources<'_>) -> T,
) -> Option<T> {
  let table = facts.table_facts(state)?;
  let parts = &state.parts;
  let rows: Vec<(String, RowFacts)> = parts.order.iter().filter_map(|name| Some((name.clone(), row_of_view(parts.branches.get(name)?)))).collect();
  let part = facts.patronus.part();
  let robots = facts.robots.view();
  let patronus = PatronusStanding::of_remote(&robots.head, &part.state, &parts.header.landing);
  let readiness = |key: &str| facts.readiness.fact(key);
  let route = landing_route_of(&parts.header, &parts.sections.landed, facts, state.operations());
  let sources = StepSources {
    route: &route,
    landing: &parts.header.landing,
    table: &table.table,
    remote: &table.remote,
    rows: &rows,
    view: &part.view,
    robots,
    patronus: &patronus,
    landing_needs: &part.landing_needs,
    pull_requests: facts.pull_requests.view(),
    open_pull_requests: open,
    landed,
    readiness: &readiness,
    target: baseline_on_remote(&parts.header.baseline_branch),
    view_stacks: Some(&parts.stacks),
    view_state: &part.state,
    declared: &declared_needs_of(&table.table, |need| is_unapplied(&parts.sections.unapplied, need), &part.view),
  };
  Some(decide(&sources))
}

/// How long each running robot of the session usually runs, by robot id (`domain_policy::robot_estimate::estimates`):
/// over the finished robots it lists and the history of the repository's finished robots (`RobotsFact::history`)
#[must_use]
pub fn robot_estimates_of(facts: &FactStore) -> BTreeMap<String, RobotEstimate> {
  estimates(&facts.robots.view().robots, facts.robots.history())
}

/// The subjects of `state` whose robot needs the user (`domain_policy::attention`), by subject key: each branch of the
/// rows and each stack branch over its tip and its remote status as its row shows them (the parts of the view, a sync
/// included), its robot of the Patronus view and what else holds it there (a hold whose robot still holds, a running
/// robot of a branch it is built on or of a branch of the stack), the landing section (all of it in the fetched
/// baseline) and its structure (parked); none before the first sync, nor of the cached frame of an earlier run (its
/// table or its robots)
#[must_use]
pub fn attention_of(state: &TableState, facts: &FactStore) -> BTreeMap<String, RobotAttention> {
  let parts = &state.parts;
  let view = &facts.patronus.part().view;
  let robots = facts.robots.view();
  let cached = reads_cached_frame(state, facts, FrameReads::Robots);
  let robot_of = |id: Option<&String>| robots.robots.get(id?.as_str());
  let active = |of: Option<&RobotOf>| of.and_then(|of| robots.robots.get(&of.robot_id)).is_some_and(is_active);
  let attention = |robot: &PatronusRobot| RobotAttention { robot_id: robot.id.clone() };
  let landed: HashSet<&str> = in_baseline(&parts.sections.landed.landing).collect();
  let mut needs = BTreeMap::new();
  for (name, branch) in &parts.branches {
    let Some(patronus) = view.branches.get(name) else {
      continue;
    };
    let Some(robot) = robot_of(patronus.robot_id.as_ref()) else {
      continue;
    };
    let remote = branch.remote.status.as_ref().map(remote_fact);
    let on = RobotOnSubject {
      robot,
      tip: shown_tip(branch.copies.first().and_then(|copy| copy.hash.as_deref())),
      remote: remote.as_ref().and_then(RemoteFact::branch),
      cached,
    };
    let carriers = BranchCarriers {
      parked: branch.structure.parked.is_some(),
      held: live_hold(patronus, robots, Some(&branch.commits)).is_some(),
      in_baseline: landed.contains(name.as_str()),
      landing_part: active(patronus.landing_ancestor.as_ref()),
    };
    if branch_attention(&on, carriers) {
      needs.insert(name.clone(), attention(robot));
    }
  }
  for (root, stack) in &parts.stacks {
    let Some(patronus) = view.stacks.get(root) else {
      continue;
    };
    let Some(robot) = robot_of(patronus.robot_id.as_ref()) else {
      continue;
    };
    let remote = stack.remote.as_ref().map(remote_fact);
    let on = RobotOnSubject {
      robot,
      tip: shown_tip(stack.tip.as_deref()),
      remote: remote.as_ref().and_then(RemoteFact::branch),
      cached,
    };
    let carriers = StackCarriers {
      built: stack.state == StackBranchState::Built,
      landing_part: active(patronus.landing_member.as_ref()),
    };
    if stack_attention(&on, carriers) {
      needs.insert(stack_readiness_key(root), attention(robot));
    }
  }
  needs
}

/// A tip a row shows; an empty one is none
fn shown_tip(tip: Option<&str>) -> Option<&str> {
  tip.filter(|tip| !tip.is_empty())
}

/// The subjects a window shows (`Demand::visible_branches`, `visible_stacks` by root) whose next step waits for the
/// readiness (`domain_policy::readiness::wanted`), and the subject of each start that runs in the session whose decision
/// waits for it: the session asks only those of them, by subject key. A start decided again after the sync that rebuilt
/// its branch waits for the review of its new commits (`land_session::SessionStart::answered_before`), whatever its row
/// shows meanwhile
#[must_use]
pub fn wanted_readiness(state: &TableState, facts: &FactStore, prefix: &str, demand: &Demand) -> HashSet<String> {
  let open = session_open_pull_requests(state, facts, prefix);
  let steps = next_steps_of(state, facts, &open, &landed_states_of(state, facts));
  let stacks: Vec<String> = demand.visible_stacks.iter().map(|root| stack_readiness_key(root)).collect();
  let shown = demand.visible_branches.iter().chain(&stacks).map(String::as_str);
  // of a start whose decision waits for the review: never a Dry Run or a start without approvals, which read none
  let starting = state.operations().iter().filter_map(|operation| match &operation.intent {
    Intent::Land(land) => with_land_sources(state, facts, prefix, |sources| land_decision(sources, land))
      .flatten()
      .is_some_and(|(decision, _)| decision.waits.iter().any(|wait| wait.fact == LandFact::Readiness))
      .then(|| land.subject.key()),
    _ => None,
  });
  wanted(shown, |key| steps.get(key).map(|view| &view.step))
    .into_iter()
    .map(str::to_owned)
    .chain(starting)
    .collect()
}

/// What the rules decide of `table` over the Patronus facts of `view` (module docs), written into it. `running_spans`:
/// by branch, the first running robot that lands it; `needs_review`: by robot id, the robots that failed for missing
/// approvals; `failing`: the running robots a failed required check dooms
pub(crate) fn decide_landing(
  view: &mut PatronusView,
  table: &BranchTable,
  remote: &RemoteFacts,
  robots: &[PatronusRobot],
  running_spans: &HashMap<String, SpanView>,
  needs_review: &BTreeMap<String, bool>,
  failing: &[String],
) {
  let (branches, stacks, restarts) = {
    let facts = LandingFacts::new(table, remote, view, robots, Some(running_spans));
    let branches: Vec<(String, BranchLanding)> = table.branches.iter().map(|branch| (branch.name.clone(), facts.branch_landing(&branch.name))).collect();
    let stacks: Vec<(String, StackLanding)> = table
      .stack_branches
      .iter()
      .filter(|stack| !stack.members.is_empty())
      .map(|stack| (stack.root.clone(), facts.stack_landing(stack)))
      .collect();
    let restarts: BTreeMap<String, RobotRestart> = robots
      .iter()
      .filter_map(|robot| {
        let needs_review = needs_review.get(&robot.id).copied().unwrap_or(false);
        Some((robot.id.clone(), facts.restart(robot, needs_review, failing.contains(&robot.id))?))
      })
      .collect();
    (branches, stacks, restarts)
  };
  for (name, landing) in branches {
    if landing != BranchLanding::default() {
      view.branches.entry(name).or_default().landing = landing;
    }
  }
  for (root, landing) in stacks {
    if landing != StackLanding::default() {
      view.stacks.entry(root).or_default().landing = landing;
    }
  }
  view.restarts = restarts;
}

#[cfg(test)]
#[path = "derive_test.rs"]
mod derive_test;

#[cfg(test)]
#[path = "derive_budget_test.rs"]
pub(crate) mod derive_budget_test;
