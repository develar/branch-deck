//! The actions a subject offers and whether each can run now, for every surface of the app (openspec/specs/branch/branch-row/spec.md,
//! "Branch menu"; openspec/specs/branch/whole-stack/spec.md; openspec/specs/branch/patronus/spec.md, "Restart and cancel";
//! docs/design/rust-domain-authority.md, s8-policy): `branch_actions`, `stack_actions` and `robot_actions` answer an
//! `ActionState` by stable id for each action the facts offer, disabled with the reason, never hidden for it;
//! `start_actions` those of a start: its cancel before its robot starts, and of one whose answer was lost
//! (openspec/specs/branch/patronus/spec.md, "A start whose answer was lost").
//!
//! - The starts take the reasons of the next step of the subject (`NextStep::safe_push`, `dry_run`, `without_review`):
//!   one rule for the slot, the menu, S and the popover. A repository that lands by a push into the target offers its
//!   push instead (`push-to-baseline`, of a branch and of a whole stack), none of the robot's starts; one that lands by a
//!   merge of the pull request on GitHub its merge (`merge-pull-request`) and, while its auto-merge is enabled, Cancel
//!   Auto-Merge (`cancel-auto-merge`).
//! - The push waits for the facts its button reads: parked, blocked, failed, held, a sync that rebuilds the branch,
//!   nothing to push. Push with Children says what it lacks beyond the branch (`NothingBeyond`).
//! - A rewrite needs commits, and says what it reads of the branch (`Reads`): its original commits, which a merge
//!   conflict leaves as they are (the conflict is a grouping, and a regroup is its fix), or its build (Unapply), which
//!   any failed sync holds back, as it holds back the push and the review; the fixes of a stack problem run while the
//!   problem blocks the rest. A sync holds no rewrite back: the session admits it at once, named on the table its window
//!   showed (`TableWitness`), and decides it on HEAD as it is then (C14).
//! - A robot's restart waits for why it failed and for the approvals its step misses; a fact without an answer is never
//!   "no": `Pending`.
//! - On a frame nobody checked yet (the cached frame of an earlier run, a fact that is a value of it: `on_cached_frame`)
//!   every remote action waits for the first sync and the fresh answers (`ActionBlocker::Cached`), whatever else the
//!   frame says of it; the rewrites and the reads stay as they are, the session runs a rewrite after that sync.
//!
//! What runs lies over them (`with_operations`, docs/design/operations.md, "Items"), from the operations of the session:
//! the item of an intent that runs or waits in this process is `Running` or `Queued` (a start joins it); a rewrite that
//! can run waits behind the newest operation of this process that holds HEAD (`Waits`: its start queues, never refused);
//! a remote action whose resource an operation holds is `Busy`, behind it in this process, refused by the registry of
//! the repository for another process. A menu item names no commits, no files and no message: of a move, an amend and
//! an added issue reference it only waits, their starts with what they name being operations of their own.
//!
//! Offered by the facts only (a lost start by its record): Squash Fixups only of a branch that a fixup of the plan of the
//! table folds into, Ungroup only of one a move back of whose commits moves something (`move_back::ungroups`). The page
//! decides the presence of no item; it only words them by the facts of the view: Ungroup by where its commits go back
//! (`BranchStructure::ways_back`), the hover of Take Out of Stack by the open pull request of the whole stack, which no
//! longer matches it.

use crate::exits::action_exits;
use crate::next_step::{Listing, PatronusAnswer};
use crate::pull_request::creation_blocker;
use domain_types::actions::{ActionBlocker, ActionId, ActionState, Availability, NothingBeyond};
use domain_types::landing::Landed;
use domain_types::landing::Subject;
use domain_types::landing::{EdgeAction, EdgeKind, EdgeState, LandingEdge, LandingFix};
use domain_types::next_step::{NextStep, StepBlocker, StepFact, StepKind};
use domain_types::operation::{Intent, OperationId, OperationStep, Origin, PullRequestField, PushScope, Resource, RunningOperation};
use domain_types::patronus::{PatronusPushMode, PatronusRobot, PatronusRobotStatus};
use domain_types::pull_request::{PullRequest, PullRequestState, PullRequestView, ShownReview};
use domain_types::reason::Reason;
use domain_types::repository_view::{RestartAction, RobotRestart};
use domain_types::rewrite::{AutosquashScope, RewriteIntent};
use domain_types::session::{BranchStatus, ChildrenPush, FactState, Parked, StackBranchAlong};
use domain_types::stack::{StackFix, StackProblemView};
use domain_types::{PushAction, RemoteStatusUpdate};

/// What the row of a branch says of it, as its actions read it
#[derive(Clone, Copy, Debug)]
#[expect(clippy::struct_excessive_bools, reason = "independent facts of the row, each read by its own actions")]
pub struct Row<'a> {
  pub name: &'a str,
  /// The sync rebuilds it: its push waits for the build
  pub syncing: bool,
  pub status: BranchStatus,
  /// The parent a blocked branch waits for
  pub blocked_by: Option<&'a str>,
  pub sync_failed: bool,
  /// Its first stack problem, with the fixes that run while it blocks the rest
  pub problem: Option<&'a StackProblemView>,
  pub commit_count: usize,
  pub parked: Option<&'a Parked>,
  /// What the user declared lands before it (`brd need`)
  pub needs: &'a [String],
  /// The parent it declares (D8)
  pub declared_parent: Option<&'a str>,
  /// The branches that declare it their parent, parked ones too
  pub children: &'a [String],
  pub all_referenced: bool,
  /// A fixup of the plan of the table folds into a commit of it (`TableSections::fixups`): Squash Fixups has something
  /// to squash
  pub has_fixups: bool,
  /// A move back of its commits moves something (`move_back::ungroups`): Ungroup has something to do
  pub ungroups: bool,
}

/// What Push with Children of a branch reads beside its order (`ChildrenPush`)
#[derive(Clone, Debug)]
pub struct Children<'a> {
  pub push: &'a ChildrenPush,
  /// A sync runs and a branch it pushes has no remote status yet: what is left to push is to come
  pub statuses_pending: bool,
  /// Merged Safe Pushes landed the branch and every branch stacked on it whole (`NothingBeyond::Landed`)
  pub landed: Option<NothingBeyond>,
}

/// The facts the actions of a branch are decided on
#[derive(Clone, Debug)]
#[expect(clippy::struct_excessive_bools, reason = "independent facts of the branch, each read by its own actions")]
pub struct BranchFacts<'a> {
  pub row: Row<'a>,
  pub patronus: PatronusAnswer<'a>,
  /// Its next step (`domain_policy::next_step`)
  pub step: &'a NextStep,
  /// What holds its push (`Reason::Held` of a hold whose robot holds, `holds::branch_hold`) and whether a merged robot
  /// landed it (a park and Push with Children wait only for one that runs)
  pub hold: Option<&'a Reason>,
  pub hold_landed: bool,
  pub remote: Option<&'a RemoteStatusUpdate>,
  /// Push with Children; `None` for a branch nothing but parked branches is stacked on
  pub children: Option<Children<'a>>,
  /// Its pull request, any state, and the open one as the rules read it
  pub pull_request: Option<&'a PullRequest>,
  pub open_pull_request: Option<&'a PullRequestView>,
  pub listing: Listing<'a>,
  /// Why the push its pull request's creation and its review request make first can't be made
  /// (`BranchPush::action_blocker`): the engine refuses them by it (`operations::pull_request`); `None` while it can or
  /// the remote has what they need
  pub first_push: Option<&'a Reason>,
  /// It is a layer of a stack of GitHub whose stack is out of line with its chain, an old pull request into the target
  /// joining it (`github_stack::stack_writes` with `join`): Link GitHub Stack has writes to make
  pub links_stack: bool,
  /// The GitHub repository of the branches is known
  pub repository: bool,
  /// The repository lands by a push of the copy into the target (`LandingRoute::Push`): its push is the start
  pub push_route: bool,
  /// The repository lands by a merge of the pull request on GitHub (`land::merges_on_github`): its merge is the start
  pub merge_route: bool,
  /// Its remote actions read a frame nobody checked yet (`on_cached_frame`)
  pub cached: bool,
  /// What its Safe Push lands, root first (`LandDecision::lands` of the view): more than the branch refuses a review
  /// after landing; empty while the view has no decision of it
  pub lands: &'a [String],
  /// Its review after landing, open or a draft (`PullRequestsView::shown_reviews`, its state settled by the robots)
  pub shown: Option<&'a ShownReview>,
}

/// The most actions a branch offers: the vector of them is sized once (every row of every patch of a view derives them)
const BRANCH_ACTIONS: usize = 30;

/// The actions of a branch, in the order of the enum
#[must_use]
pub fn branch_actions(facts: &BranchFacts<'_>) -> Vec<ActionState> {
  let row = &facts.row;
  let step = facts.step;
  let mut actions = Vec::with_capacity(BRANCH_ACTIONS);
  let mut offer = |id: ActionId, reason: Option<ActionBlocker>| actions.push(state(id, reason));
  // the slots stand from the first view, on what git tells (`PatronusStanding::of_remote`, `Listing::of_remote`, the
  // merge gate): an answer only enables one or says why it is disabled. Until Patronus answers the starts of a
  // repository it knows are offered, disabled with what they wait for; never off Patronus, nor where the push into the
  // target or the merge on GitHub lands it
  let patronus = !matches!(facts.patronus, PatronusAnswer::NotPatronus);
  let route = StartRoute::of(facts.push_route, facts.merge_route, patronus);
  offer_starts(&mut offer, step, route, facts.pull_request, facts.repository);
  // a review after landing opens with a Safe Push of Patronus, as a pull request of GitHub
  let shows = route == StartRoute::Patronus && facts.repository;
  if shows {
    offer(ActionId::SafePushRequestReview, show_blocker(facts));
  }
  offer(ActionId::Push, push_blocker(facts));
  if let Some(children) = &facts.children {
    offer(ActionId::PushWithChildren, children_blocker(facts, children));
  }
  // the remote has commits the branch lacks, a push would drop them: they can come in instead
  if facts.remote.is_some_and(|remote| remote.commits_behind > 0) {
    offer(ActionId::PickRemoteCommits, pick_remote_blocker(facts));
  }
  offer(ActionId::ReviewChanges, review_blocker(row));
  if facts.pull_request.is_some() {
    offer(ActionId::OpenPullRequest, None);
  }
  let open_shown = facts.shown.filter(|review| !review.pull_request.is_draft);
  if let Some(open) = facts.open_pull_request {
    offer(ActionId::RequestReview, review_request_blocker(open, facts.first_push));
  } else if open_shown.is_some() {
    // its review is the one after landing: Request Review… asks more reviewers of it, Close Review… ends it
    offer(ActionId::RequestShownReview, None);
    offer(ActionId::CloseShownReview, None);
  } else if facts.repository {
    // its place from the first view where git names the GitHub repository: the review is asked on a pull request
    offer(ActionId::RequestReview, Some(no_open_pull_request(facts.listing)));
  }
  // the review after landing marked ahead of time (a draft): its reviewers picked again, or the mark canceled; of a
  // branch without one, the mark (of a branch that landed, the review opened now)
  match facts.shown {
    Some(review) if review.pull_request.is_draft => {
      offer(ActionId::MarkShownReview, None);
      offer(ActionId::CancelShownReview, None);
    }
    None if shows => offer(ActionId::MarkShownReview, mark_blocker(facts)),
    // an open one is asked and closed above; none where a review after landing never applies
    Some(_) | None => {}
  }
  if step.retarget.is_some() {
    offer(ActionId::RetargetPullRequest, None);
  }
  if facts.links_stack {
    offer(ActionId::LinkGithubStack, None);
  }
  // from the first view where git names the GitHub repository; Open Pull Request #N takes its place while its pull
  // request refuses a new one (`creation_blocker`)
  if facts.repository && creation_blocker(facts.pull_request, step.landed.is_some()).is_none() {
    // the pull request of the branch is not known yet: never a second one of a branch that has one
    let reason = if matches!(facts.listing, Listing::Loading) {
      Some(ActionBlocker::Pending { fact: StepFact::PullRequests })
    } else {
      landed_whole(step.landed.as_ref()).or_else(|| first_push(facts.first_push))
    };
    offer(ActionId::CreatePullRequest, reason);
  }
  let rewrite = rewrite_blocker(row, Reads::Originals);
  // a fix of the stack problem runs while the problem blocks the rest: a regroup keeps a problem it finds
  let fix = |fix: &dyn Fn(&StackFix) -> bool| {
    if row.problem.is_some_and(|problem| problem.fixes.iter().any(fix)) {
      None
    } else {
      rewrite.clone()
    }
  };
  offer(ActionId::Rename, fix(&|fix| *fix == StackFix::Rename));
  offer(ActionId::MoveTo, rewrite.clone());
  offer(ActionId::StackOn, fix(&|fix| matches!(fix, StackFix::StackOn(_))));
  if row.declared_parent.is_some() || row.problem.is_some_and(|problem| problem.fixes.contains(&StackFix::Unstack)) {
    offer(ActionId::Unstack, fix(&|fix| *fix == StackFix::Unstack));
  }
  // of a leaf it would be Unstack: one action, one name
  if !row.children.is_empty() {
    offer(ActionId::TakeOut, rewrite.clone());
  }
  // only where a move back of its commits moves something: no item of an issue branch, nor of one whose commits are
  // where their keys group them
  if row.ungroups {
    offer(ActionId::Ungroup, rewrite.clone());
  }
  offer(ActionId::AmendChanges, rewrite.clone());
  offer(
    ActionId::AddIssueReference,
    rewrite.clone().or_else(|| row.all_referenced.then_some(ActionBlocker::AllReferenced)),
  );
  // only where the plan of the table squashes something: no item of a branch whose fixups have no target in it
  if row.has_fixups {
    offer(ActionId::SquashFixups, rewrite.clone());
  }
  offer(ActionId::Unapply, rewrite_blocker(row, Reads::Build));
  // a need is a line of a branch that groups commits; one declared is taken back also of a branch without them
  offer(ActionId::AddNeed, (row.commit_count == 0).then_some(ActionBlocker::NoCommits));
  if !row.needs.is_empty() {
    offer(ActionId::RemoveNeed, None);
  }
  match row.parked {
    // parked with its parent: only the parent's unpark
    Some(parked) if parked.with.is_some() => offer(ActionId::Unpark, None),
    Some(_) => {
      offer(ActionId::Park, None);
      offer(ActionId::Unpark, None);
    }
    None => {
      // a robot that lands it lands whatever a park says
      let held = facts.hold.filter(|_| !facts.hold_landed).map(|reason| ActionBlocker::ParkHeld { reason: reason.clone() });
      let no_commits = (row.commit_count == 0).then_some(ActionBlocker::NoCommits);
      offer(ActionId::Park, held.or(no_commits));
    }
  }
  checked(actions, facts.cached)
}

/// What a branch that landed and left the table offers, a row of the Landed island (`landed:<name>`)
#[derive(Clone, Copy, Debug)]
#[expect(clippy::struct_excessive_bools, reason = "independent facts of the branch and the repository, each a blocker of its own")]
pub struct LandedBranchFacts<'a> {
  pub name: &'a str,
  /// A robot of Patronus lands the repository (not off Patronus, nor a push into the target or a merge on GitHub)
  pub patronus: bool,
  /// The GitHub repository of the branches is known
  pub repository: bool,
  /// Its review after landing, open or a draft
  pub shown: Option<&'a ShownReview>,
  /// The commit that landed it is known (`domain_policy::shown::landed_head` with no review): the review opens on it
  pub landed: bool,
  /// Its remote actions read a frame nobody checked yet (`on_cached_frame`)
  pub cached: bool,
}

/// The actions of a branch that landed and left the table: Request Review After Landing… (`Intent::MarkShownReview`, the
/// review opened now on what landed), refused without Patronus (`ShowNeedsPatronus`) or GitHub (`NotOnGitHub`), with its
/// review after landing there already (`ShowReviewOpen`), and while nothing tells the commit that landed it
/// (`ShowNothingLanded`)
#[must_use]
pub fn landed_actions(facts: &LandedBranchFacts<'_>) -> Vec<ActionState> {
  let reason = if !facts.patronus {
    Some(Reason::ShowNeedsPatronus)
  } else if !facts.repository {
    Some(Reason::NotOnGitHub)
  } else if let Some(review) = facts.shown {
    Some(Reason::ShowReviewOpen {
      number: review.pull_request.number,
    })
  } else if !facts.landed {
    Some(Reason::ShowNothingLanded { branch: facts.name.to_owned() })
  } else {
    None
  };
  checked(vec![state(ActionId::MarkShownReview, reason.map(|reason| ActionBlocker::Rule { reason }))], facts.cached)
}

/// Why the Safe Push with a review after landing of the branch can't start, as the plan of its start refuses it
/// (`land::show_blockers`, with the reasons of the Safe Push): what refuses a mark of it (`mark_blocker`); else what
/// holds its Safe Push back, of a branch with an open pull request what refuses the start from its comment (a draft,
/// another base). Nobody to ask is the popover's: the user picks the reviewers there
fn show_blocker(facts: &BranchFacts<'_>) -> Option<ActionBlocker> {
  mark_blocker(facts).or_else(|| facts.step.safe_push.as_ref().map(of_step))
}

/// Why a mark of the review after landing of the branch ahead of time (Request Review After Landing…,
/// `Intent::MarkShownReview`) is refused, as its plan refuses it: its review after landing open already, more than the
/// branch to land, approvals the code owners must give before it lands while no pull request of it can hold them (an
/// open one holds its review before landing: the mark is what follows it)
fn mark_blocker(facts: &BranchFacts<'_>) -> Option<ActionBlocker> {
  let rule = |reason| Some(ActionBlocker::Rule { reason });
  if let Some(review) = facts.shown.filter(|review| !review.pull_request.is_draft) {
    return rule(Reason::ShowReviewOpen {
      number: review.pull_request.number,
    });
  }
  if facts.lands.len() > 1 {
    return rule(Reason::ShowLandsStack { lands: facts.lands.to_vec() });
  }
  if let StepKind::CreatePullRequest { groups, .. } = &facts.step.kind
    && facts.open_pull_request.is_none()
  {
    return rule(Reason::ShowNeedsApprovals {
      groups: groups.iter().map(|group| group.name.clone()).collect(),
    });
  }
  None
}

/// Why Request Review… asks nobody while GitHub lists no open pull request of the subject: the listing is to come, or
/// GitHub can't give it (the pull requests are unknown then), or it lists none
fn no_open_pull_request(listing: Listing<'_>) -> ActionBlocker {
  match listing {
    Listing::Loading => ActionBlocker::Pending { fact: StepFact::PullRequests },
    Listing::Unlisted { why } => ActionBlocker::NoOpenPullRequest { unlisted: why.cloned() },
    Listing::Listed => ActionBlocker::NoOpenPullRequest { unlisted: None },
  }
}

fn state(id: ActionId, reason: Option<ActionBlocker>) -> ActionState {
  ActionState {
    id,
    exits: reason.as_ref().map_or_default(action_exits),
    availability: Availability::of(reason),
  }
}

/// Whether the remote actions of a subject read a frame nobody checked yet: the table is the frame an earlier run of the
/// app saved (`RepositoryView::cached`), or one of `facts`, those the actions read, is a value of it
/// (`FactState::Cached`)
#[must_use]
pub fn on_cached_frame<'a>(table: bool, facts: impl IntoIterator<Item = &'a FactState>) -> bool {
  table || facts.into_iter().any(|fact| *fact == FactState::Cached)
}

/// The actions that write the remote: a push, a start (a robot's, a push into the target, a merge of the pull request
/// and its auto-merge), a restart or a cancel of a robot, a pull request, its base and its close, a review request, a
/// review
const REMOTE: [ActionId; 29] = [
  ActionId::SafePush,
  ActionId::SafePushWithProfile,
  ActionId::DryRun,
  ActionId::SafePushWithoutReview,
  ActionId::SafePushRequestReview,
  ActionId::Push,
  ActionId::PushWithChildren,
  ActionId::PushToBaseline,
  ActionId::MergePullRequest,
  ActionId::CancelAutoMerge,
  ActionId::SafePushWhenApproved,
  ActionId::CancelSafePushWhenApproved,
  ActionId::RequestReview,
  ActionId::RetargetPullRequest,
  ActionId::CreatePullRequest,
  ActionId::RequestShownReview,
  ActionId::CloseShownReview,
  ActionId::MarkShownReview,
  ActionId::CancelShownReview,
  ActionId::SafePushMainLine,
  ActionId::CloseStackPullRequest,
  ActionId::RestartRobot,
  ActionId::PushAndRestartRobot,
  ActionId::CancelRobot,
  ActionId::Approve,
  ActionId::FormalApprove,
  ActionId::SafePushPullRequest,
  ActionId::RequestChanges,
  ActionId::ApproveStack,
];

/// `actions` as a frame nobody checked offers them (`cached`): every remote action waits for the first sync and the
/// fresh answers, whatever the frame says of it; the rest as they are
fn checked(actions: Vec<ActionState>, cached: bool) -> Vec<ActionState> {
  if !cached {
    return actions;
  }
  let wait = |action: ActionState| {
    if REMOTE.contains(&action.id) {
      state(action.id, Some(ActionBlocker::Cached))
    } else {
      action
    }
  };
  actions.into_iter().map(wait).collect()
}

/// A reason of the next step of the subject, which the step words
/// The step refuses "Safe Push" only by the Safe Push of the subject running on its commit (not being canceled), which a
/// start with a profile the user chose replaces
const fn runs_on_commit(blocker: &StepBlocker) -> bool {
  matches!(
    blocker,
    StepBlocker::Rule {
      reason: Reason::LastCommit {
        mode: PatronusPushMode::RebaseAutosquash,
        canceling: false,
        ..
      }
    }
  )
}

fn of_step(blocker: &StepBlocker) -> ActionBlocker {
  ActionBlocker::Step { blocker: blocker.clone() }
}

/// Why Request Review… of the open pull request `open` can't ask anybody now: a draft asks nobody, else the push it makes
/// first can't be made
fn review_request_blocker(open: &PullRequestView, first: Option<&Reason>) -> Option<ActionBlocker> {
  open.draft.then_some(ActionBlocker::Draft { number: open.number }).or_else(|| first_push(first))
}

/// Why the push a pull request write makes first can't be made, as the engine refuses the write by it: no build, a hold
/// of a running Safe Push. A push that drops remote commits is the user's decision, not a reason the write can't be: the
/// dialog of the write says it at its submit and stays (openspec/specs/branch/pull-requests/spec.md, "A push the user
/// decides is never made for them"), as the next step offers the write
fn first_push(reason: Option<&Reason>) -> Option<ActionBlocker> {
  reason
    .filter(|reason| !matches!(reason, Reason::DropsRemote { .. }))
    .map(|reason| ActionBlocker::Rule { reason: reason.clone() })
}

/// What landed all of the subject; `None` while work is left after it
fn landed_whole(landed: Option<&Landed>) -> Option<ActionBlocker> {
  landed.filter(|landed| landed.is_whole()).map(|landed| ActionBlocker::Landed { landed: landed.clone() })
}

/// Why the push of the branch can't run: parked, blocked, failed to sync, no commits, held, rebuilt by a sync, up to
/// date. A sync that only runs is no reason: the push waits for it. A branch whose remote has it on an older baseline
/// is up to date by content, but its push goes (Push Rebased Branch, `push::rebased_push`)
fn push_blocker(facts: &BranchFacts<'_>) -> Option<ActionBlocker> {
  let row = &facts.row;
  if let Some(aside) = set_aside(row) {
    return Some(aside);
  }
  // the last sync did not build it: its virtual branch is an older build, which no push takes
  if let Some(failed) = failed_sync(row, Reads::Build) {
    return Some(failed);
  }
  if row.commit_count == 0 {
    return Some(ActionBlocker::NoCommits);
  }
  if let Some(hold) = facts.hold {
    return Some(ActionBlocker::Rule { reason: hold.clone() });
  }
  if row.syncing {
    return Some(ActionBlocker::Syncing);
  }
  facts
    .remote
    .is_some_and(|remote| remote.action == PushAction::UpToDate && !remote.older_base)
    .then_some(ActionBlocker::UpToDate)
}

/// Why the commits of the remote branch can't come into the branch: parked, blocked, held by a running Safe Push; a sync
/// holds it back no more than another rewrite (the pick names the remote tip the row showed)
fn pick_remote_blocker(facts: &BranchFacts<'_>) -> Option<ActionBlocker> {
  set_aside(&facts.row).or_else(|| facts.hold.map(|hold| ActionBlocker::Rule { reason: hold.clone() }))
}

/// The branch is set aside: parked (or built on a parked branch), or blocked by the branch it is built on
fn set_aside(row: &Row<'_>) -> Option<ActionBlocker> {
  row.parked.map(|parked| parked_reason(row.name, parked)).or_else(|| blocked(row))
}

fn parked_reason(name: &str, parked: &Parked) -> ActionBlocker {
  ActionBlocker::Rule {
    reason: Reason::Parked {
      branch: name.to_string(),
      with: parked.with.clone(),
      note: parked.note.clone(),
    },
  }
}

fn blocked(row: &Row<'_>) -> Option<ActionBlocker> {
  (row.status == BranchStatus::Blocked).then(|| ActionBlocker::Rule {
    reason: Reason::Blocked {
      branch: row.name.to_string(),
      by: row.blocked_by.map(str::to_string),
    },
  })
}

/// Why Push with Children can't run: parked, a running Safe Push holds the branch (a merged one leaves its children to
/// push), the statuses a running sync computes are to come, or nothing beyond the branch is left to push
fn children_blocker(facts: &BranchFacts<'_>, children: &Children<'_>) -> Option<ActionBlocker> {
  let row = &facts.row;
  if let Some(parked) = row.parked {
    return Some(parked_reason(row.name, parked));
  }
  if let Some(hold) = facts.hold.filter(|_| !facts.hold_landed) {
    return Some(ActionBlocker::Rule { reason: hold.clone() });
  }
  let push = children.push;
  if push.offers {
    return None;
  }
  if children.statuses_pending {
    return Some(ActionBlocker::Syncing);
  }
  let why = if !push.ask_first.is_empty() {
    NothingBeyond::AskFirst { names: push.ask_first.clone() }
  } else if push.order.as_ref().is_some_and(|order| order.iter().any(|name| name == row.name)) {
    NothingBeyond::OnlyBranch
  } else if let Some(landed) = &children.landed {
    landed.clone()
  } else {
    match &push.stack_branch {
      Some(along @ (StackBranchAlong::Unpublished | StackBranchAlong::NotBuilt { .. } | StackBranchAlong::Held { .. } | StackBranchAlong::DropsRemote)) => {
        NothingBeyond::StackBranch { along: along.clone() }
      }
      Some(StackBranchAlong::Along | StackBranchAlong::UpToDate) | None => NothingBeyond::OnRemote,
    }
  };
  Some(ActionBlocker::NothingBeyond { why })
}

/// Why the review of the branch can't open: no commits, its build blocked or failed (its virtual branch must be built
/// on its parents)
#[must_use]
pub fn review_blocker(row: &Row<'_>) -> Option<ActionBlocker> {
  if row.commit_count == 0 {
    return Some(ActionBlocker::NoCommits);
  }
  blocked(row).or_else(|| failed_sync(row, Reads::Build))
}

/// What an action reads of the branch, so what a failed sync holds back of it
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reads {
  /// Its original commits and the stores: a merge conflict leaves them as they are (the conflict is a grouping the
  /// copies don't apply in, a regroup is its fix, and the sync it asks builds the branch again); an error of the sync
  /// leaves them unknown
  Originals,
  /// Its build, the virtual branch: any failed sync left an older one
  Build,
}

/// Why a failed sync holds back an action that reads `reads` of the branch
fn failed_sync(row: &Row<'_>, reads: Reads) -> Option<ActionBlocker> {
  let conflict = row.status == BranchStatus::MergeConflict;
  (row.sync_failed && !(conflict && reads == Reads::Originals)).then(|| ActionBlocker::SyncFailed {
    problem: row.problem.map(|problem| problem.reason.clone()),
  })
}

/// Why a rewrite of the branch can't run: no commits, a failed sync holds back what it reads (only the fixes of its stack
/// problem run); a sync that rebuilds it is no reason (C14)
fn rewrite_blocker(row: &Row<'_>, reads: Reads) -> Option<ActionBlocker> {
  if row.commit_count == 0 {
    return Some(ActionBlocker::NoCommits);
  }
  failed_sync(row, reads)
}

/// What the whole stack of a root is, as its actions read it
#[derive(Clone, Copy, Debug)]
pub enum StackShape<'a> {
  /// The stack forks: its stack branch; `not_built` why the sync did not build it, `tip` whether it has one; `main_line`
  /// the last branch of the main line with its next step, which lands the stack in pieces while the stack branch is not
  /// built
  Forking {
    not_built: Option<&'a Reason>,
    tip: bool,
    main_line: Option<&'a NextStep>,
  },
  /// A straight chain: its last branch from the root, with how many branches it has and why its review can't open
  Chain { length: usize, review: Option<&'a ActionBlocker> },
}

/// The facts the actions of the whole stack of a root are decided on
#[derive(Clone, Debug)]
#[expect(clippy::struct_excessive_bools, reason = "independent facts of the stack, each read by its own actions")]
pub struct StackFacts<'a> {
  pub root: &'a str,
  pub patronus: PatronusAnswer<'a>,
  pub shape: StackShape<'a>,
  /// The next step of its start: of its stack branch (a stack that forks), of its last branch (a chain)
  pub step: Option<&'a NextStep>,
  /// The pull request of its stack branch, any state, and the open one as the rules read it
  pub pull_request: Option<&'a PullRequest>,
  pub open_pull_request: Option<&'a PullRequestView>,
  /// The listing of the pull requests: the pull request of its stack branch is not known before it
  pub listing: Listing<'a>,
  /// Why the push of its stack branch, which its pull request's creation and its review request make first, can't be
  /// made (`repository_model::derive::stack_push_blocker`, which the engine refuses them by); `None` while it can or the
  /// remote has it
  pub first_push: Option<&'a Reason>,
  /// How many commits of its remote branch the push of its stack branch drops (`RemoteBranch::drops`)
  pub remote_drops: u32,
  pub repository: bool,
  /// What landed all of it
  pub landed: Option<&'a Landed>,
  /// What landed its root (merged Safe Pushes of a piece, the fetched baseline, the merged pull request of the root): the
  /// pull request of its stack branch shows a stack that is no more, and a new one would too
  pub root_landed: Option<&'a Landed>,
  /// The repository lands by a push of the copy into the target (`LandingRoute::Push`): the push of its stack branch is
  /// its start
  pub push_route: bool,
  /// The repository lands by a merge of the pull request on GitHub: the merge of the pull request of its stack branch is
  /// its start
  pub merge_route: bool,
  /// Its remote actions read a frame nobody checked yet (`on_cached_frame`)
  pub cached: bool,
}

/// What starts the landing of a subject in its repository
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StartRoute {
  /// A push of the copy into the target (`LandingRoute::Push`)
  Push,
  /// The merge of its pull request on GitHub (`land::merges_on_github`)
  Merge,
  /// A robot of Patronus
  Patronus,
  /// Nothing here
  None,
}

impl StartRoute {
  const fn of(push: bool, merge: bool, patronus: bool) -> Self {
    if push {
      Self::Push
    } else if merge {
      Self::Merge
    } else if patronus {
      Self::Patronus
    } else {
      Self::None
    }
  }
}

/// The starts of a subject by its next step, alike of a branch and of a whole stack: the one of its route; on Patronus
/// beside the Safe Push its rarer forms (a profile, the Dry Run, the approvals asked again), the Safe Push without review
/// while the approvals are missing, and Safe Push When Approved, whose mark its open pull request `pull_request` holds
fn offer_starts(offer: &mut impl FnMut(ActionId, Option<ActionBlocker>), step: &NextStep, route: StartRoute, pull_request: Option<&PullRequest>, repository: bool) {
  match route {
    StartRoute::Push => offer(ActionId::PushToBaseline, step.safe_push.as_ref().map(of_step)),
    StartRoute::Merge => offer_merge(offer, step),
    StartRoute::Patronus => {
      offer(ActionId::SafePush, step.safe_push.as_ref().map(of_step));
      // a profile the user chooses starts through the API, beside the open pull request too; it replaces the Safe Push
      // running on the commit, as a restart with that profile (`land::decide` cancels it first)
      let profile = step.safe_push.as_ref().filter(|blocker| !runs_on_commit(blocker)).map(of_step);
      offer(ActionId::SafePushWithProfile, profile);
      offer(ActionId::DryRun, step.dry_run.as_ref().map(of_step));
      offer(ActionId::CheckApprovals, None);
    }
    StartRoute::None => {}
  }
  if let Some(without_review) = step.without_review.as_ref().filter(|_| route != StartRoute::Push) {
    offer(ActionId::SafePushWithoutReview, without_review.blocker.as_ref().map(of_step));
  }
  // the opt-in of another team's approval where the step waits for it, and its cancel
  if route == StartRoute::Patronus {
    offer_when_approved(offer, step, pull_request, repository);
  }
}

/// Safe Push When Approved of the pull request of a subject where `step` waits for approvals another team gives (the
/// opt-in), disabled by what holds every start back; Cancel Safe Push When Approved of a marked open one
fn offer_when_approved(offer: &mut impl FnMut(ActionId, Option<ActionBlocker>), step: &NextStep, pull_request: Option<&PullRequest>, repository: bool) {
  let armed = pull_request.is_some_and(|pull_request| pull_request.state == PullRequestState::Open && pull_request.armed.is_some());
  if repository && !armed && arms_on_request(&step.kind) {
    offer(
      ActionId::SafePushWhenApproved,
      step.safe_push.as_ref().filter(|blocker| !matches!(blocker, StepBlocker::Step)).map(of_step),
    );
  }
  if armed {
    offer(ActionId::CancelSafePushWhenApproved, None);
  }
}

/// A step that waits for approvals another team gives, which Safe Push When Approved may wait for instead of the user
/// (the opt-in of "⋯"): no pull request yet, the requests of the reviewers, the wait for them
const fn arms_on_request(kind: &StepKind) -> bool {
  matches!(
    kind,
    StepKind::CreatePullRequest { stack: None, .. } | StepKind::RequestReview { .. } | StepKind::Awaiting { .. } | StepKind::AwaitingUnjudged { .. }
  )
}

/// The merge of the pull request of a subject on the merge route, and Cancel Auto-Merge while its auto-merge is enabled
fn offer_merge(offer: &mut impl FnMut(ActionId, Option<ActionBlocker>), step: &NextStep) {
  if matches!(step.kind, StepKind::AutoMerging { .. }) {
    offer(ActionId::CancelAutoMerge, None);
  } else {
    offer(ActionId::MergePullRequest, step.safe_push.as_ref().map(of_step));
  }
}

/// The actions of the whole stack of a root, in the order of the enum; the robot of the whole stack has its own
/// (`robot_actions`), Push with Children is the root's
#[must_use]
pub fn stack_actions(facts: &StackFacts<'_>) -> Vec<ActionState> {
  let mut actions = Vec::new();
  let mut offer = |id: ActionId, reason: Option<ActionBlocker>| actions.push(state(id, reason));
  let forks = matches!(facts.shape, StackShape::Forking { .. });
  let route = StartRoute::of(facts.push_route, facts.merge_route, !matches!(facts.patronus, PatronusAnswer::NotPatronus));
  // a push into the target, a merge and the mark of a pull request are of its stack branch: a stack that forks. The robot
  // of a straight chain starts from its last branch, whose own row has the rest
  if let Some(step) = facts.step.filter(|step| step.kind != StepKind::Hidden && (forks || route == StartRoute::Patronus)) {
    offer_starts(&mut offer, step, route, facts.pull_request, forks && facts.repository);
  }
  match facts.shape {
    StackShape::Forking { not_built, tip, .. } => {
      let reason = (!tip).then(|| ActionBlocker::Rule {
        reason: not_built.cloned().unwrap_or_else(|| not_built_yet(facts.root)),
      });
      offer(ActionId::ReviewChanges, reason);
    }
    StackShape::Chain { length, review } if length >= 2 => offer(ActionId::ReviewChanges, review.cloned()),
    StackShape::Chain { .. } => {}
  }
  if forks && facts.remote_drops > 0 {
    offer(ActionId::ReviewRemoteCommits, None);
  }
  let pull_request = facts.pull_request.filter(|pull_request| pull_request.state != PullRequestState::Closed);
  if pull_request.is_some() {
    offer(ActionId::OpenPullRequest, None);
  }
  if let Some(open) = facts.open_pull_request {
    offer(ActionId::RequestReview, review_request_blocker(open, facts.first_push));
  } else if matches!(facts.shape, StackShape::Forking { .. }) && facts.repository && pull_request.is_none() {
    // in its place beside Create Pull Request… from the first view, as of a branch
    offer(ActionId::RequestReview, Some(no_open_pull_request(facts.listing)));
  }
  if let StackShape::Forking { not_built, .. } = facts.shape
    && facts.repository
    && creation_blocker(facts.pull_request, facts.step.is_some_and(|step| step.landed.is_some())).is_none()
  {
    // the pull request of its stack branch is not known yet: never a second one of a stack that has one
    let listing = matches!(facts.listing, Listing::Loading).then_some(ActionBlocker::Pending { fact: StepFact::PullRequests });
    // a stack branch that is no build of its commits is no pull request of them, pushed or not; else its push first
    let reason = not_built
      .map(|reason| ActionBlocker::Rule { reason: reason.clone() })
      .or_else(|| first_push(facts.first_push));
    let landed = landed_whole(facts.landed).or_else(|| facts.root_landed.map(|landed| ActionBlocker::Landed { landed: landed.clone() }));
    offer(ActionId::CreatePullRequest, listing.or(reason).or(landed));
  }
  // while the sync didn't build its stack branch, the stack lands in pieces, its main line first
  if let StackShape::Forking {
    not_built: Some(_),
    main_line: Some(leaf),
    ..
  } = facts.shape
    && route == StartRoute::Patronus
  {
    offer(ActionId::SafePushMainLine, leaf.safe_push.as_ref().map(of_step));
  }
  // its open pull request no longer matches the stack: a landing took its root, or the stack no longer forks (its stack
  // branch stays for its remote branch); the user closes it, nothing closes it by itself
  let no_longer_forks = !matches!(facts.shape, StackShape::Forking { .. });
  if pull_request.is_some_and(|pull_request| pull_request.state == PullRequestState::Open) && (no_longer_forks || facts.root_landed.is_some()) {
    offer(ActionId::CloseStackPullRequest, None);
  }
  checked(actions, facts.cached)
}

/// A stack branch the sync built without a tip yet: "sync first"
fn not_built_yet(root: &str) -> Reason {
  Reason::StackNotBuilt {
    root: root.to_string(),
    state: domain_types::stack::StackBranchState::Built,
    blocked_by: None,
    conflict: None,
    error: None,
  }
}

/// Why Patronus failed the robot, as the session knows it
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problems<'a> {
  /// It didn't fail, the problems came, or it is no robot of the table (nobody asks)
  Known,
  /// Still to come
  Pending,
  /// Patronus didn't give them
  Failed(&'a str),
}

/// Whether any required check of a running robot failed
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RequiredCheckState {
  /// No required check failed
  Clear,
  /// A required check failed
  Failed,
}

/// The facts the actions of a robot are decided on
#[derive(Clone, Debug)]
pub struct RobotFacts<'a> {
  pub robot: &'a PatronusRobot,
  /// The restart it offers (`holds::restart_action`, `land::restart_refusal`)
  pub restart: Option<&'a RobotRestart>,
  /// Its push has a subject to push: the row of its branch, or the stack branch of its whole stack
  pub pushes: bool,
  /// It failed for missing approvals; `None` while Patronus didn't tell
  pub needs_review: Option<bool>,
  /// A required check of the running robot failed
  pub required_check: RequiredCheckState,
  /// A check of the running robot failed every attempt so far and is retried
  pub failing_checks: bool,
  pub problems: Problems<'a>,
  /// The next step of the row of its branch: a restart of a robot that failed for the approvals its step still misses
  /// fails again
  pub step: Option<&'a NextStep>,
  /// Its restart and its cancel read a frame nobody checked yet (`on_cached_frame`)
  pub cached: bool,
}

/// The actions of a robot, one list for every surface that shows it: its restart (it pushes first while the branch has
/// work the remote lacks, also for a running robot, which it cancels first) and its cancel first, then "Start in Air"
/// (it opens the New Session tab in the IDE to fix the failure, the primary proposal), "Copy Prompt for Agent" and "Copy Prompt
/// with CI Details" for a failed or failing robot (for a user who copies them into an agent elsewhere), and "Open in
/// Patronus"; "Open Pull Request #12" for a robot of a pull request
#[must_use]
pub fn robot_actions(facts: &RobotFacts<'_>) -> Vec<ActionState> {
  let robot = facts.robot;
  let mut actions = Vec::new();
  let problems = match facts.problems {
    Problems::Known => None,
    Problems::Pending => Some(ActionBlocker::Pending { fact: StepFact::RobotProblems }),
    Problems::Failed(message) => Some(ActionBlocker::ProblemsFailed { message: message.to_string() }),
  };
  let restart_id = match facts.restart.map(|restart| restart.action) {
    Some(RestartAction::Restart) => Some(ActionId::RestartRobot),
    Some(RestartAction::PushAndRestart) if facts.pushes => Some(ActionId::PushAndRestartRobot),
    Some(RestartAction::PushAndRestart) | None => None,
  };
  if let (Some(id), Some(restart)) = (restart_id, facts.restart) {
    let approvals = facts
      .step
      .filter(|step| waits_for_approvals(&step.kind))
      .and_then(|step| step.safe_push.as_ref().map(of_step));
    let refusal = restart.refusal.clone().map(|reason| ActionBlocker::Rule { reason });
    actions.push(state(id, problems.clone().or(approvals).or(refusal)));
  }
  if robot.status == PatronusRobotStatus::Running {
    actions.push(state(ActionId::CancelRobot, None));
  }
  let prompt = if robot.status == PatronusRobotStatus::Failure {
    facts.needs_review != Some(true)
  } else {
    (facts.required_check == RequiredCheckState::Failed || facts.failing_checks) && robot.status == PatronusRobotStatus::Running
  };
  if prompt {
    // "Start in Air" first: it opens the New Session tab in the IDE to fix the failure (the primary proposal), the prompts
    // second for a user who copies them into an agent elsewhere
    actions.push(state(ActionId::StartRobotInAir, problems.clone()));
    actions.push(state(ActionId::CopyRobotPrompt, problems.clone()));
    actions.push(state(ActionId::CopyRobotFullPrompt, problems));
  }
  actions.push(state(ActionId::OpenRobot, None));
  if robot.pull_request.is_some() {
    actions.push(state(ActionId::OpenRobotPullRequest, None));
  }
  checked(actions, facts.cached)
}

/// The actions of a start (`Intent::Land`), beside its slot: one of this process offers Cancel Safe Push until its
/// effects pass the point a stop leaves sound, while it waits (the queue, the sync, the repository lock), checks or
/// pushes (the push goes to its end; no robot starts after it); not while it retargets or cancels the robot it replaces,
/// whose stop would leave the new base or no robot, nor once it starts its robot, which its own cancel stops then. A
/// start whose answer was lost (`OperationStep::StartUnknown`), of any process: Open in Patronus where its robot would
/// be (the robots of Patronus, the pull request of its comment), and Forget This Start, which frees what it holds
/// (Patronus may still run it)
#[must_use]
pub fn start_actions(operation: &RunningOperation) -> Vec<ActionState> {
  match &operation.step {
    OperationStep::StartUnknown { url, .. } => {
      let open = url.as_ref().map(|_| state(ActionId::OpenUnknownStart, None));
      open.into_iter().chain([state(ActionId::ForgetStart, None)]).collect()
    }
    OperationStep::Queued { .. } | OperationStep::WaitingForSync | OperationStep::WaitingForLock { .. } | OperationStep::Checking | OperationStep::Pushing
      if operation.origin == Origin::ThisProcess && matches!(operation.intent, Intent::Land(_)) =>
    {
      vec![state(ActionId::CancelStart, None)]
    }
    _ => Vec::new(),
  }
}

/// The next steps that wait for approvals: a restart of a robot that failed for them would fail again
const fn waits_for_approvals(kind: &StepKind) -> bool {
  matches!(
    kind,
    StepKind::CreatePullRequest { .. }
      | StepKind::ChangesRequested { .. }
      | StepKind::RequestReview { .. }
      | StepKind::Awaiting { .. }
      | StepKind::ChangesRequestedUnjudged { .. }
      | StepKind::AwaitingUnjudged { .. }
  )
}

/// What is known of the branch Patronus pushes into for the baseline, which merges a reviewed pull request
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target<'a> {
  /// Patronus doesn't merge in the repository: no Safe Push
  NoPatronus,
  /// Patronus knows the repository (`LandingRemote::patronus`) and hasn't answered yet: the Safe Push stands, disabled
  /// with the wait for it, so a menu opened now has it in its place
  Pending,
  /// Before the first sync
  Unread,
  /// The baseline has no target: no branch of origin or of the GitHub repository of the branches
  None,
  Branch(&'a str),
}

/// The facts the actions of a pull request to review are decided on (Your Turn, Reviews, the review window)
#[derive(Clone, Copy, Debug)]
pub struct PullRequestFacts<'a> {
  pub number: u32,
  /// The commit it shows
  pub head: &'a str,
  /// The branch it goes into
  pub base: &'a str,
  /// The user's own
  pub own: bool,
  /// The user added it by its link
  pub linked: bool,
  /// The branch of the table an own pull request is of
  pub branch: Option<&'a str>,
  /// The commit the user approved last: the session's review, else GitHub's latest review of the user
  pub approved: Option<&'a str>,
  pub target: Target<'a>,
  /// Its reviews read a frame nobody checked yet (`on_cached_frame`): the commit it shows may be another
  pub cached: bool,
  /// Open, merged or closed: of a merged or closed one nothing is decided any more
  pub state: PullRequestState,
}

/// The actions of a pull request to review, one list for its row, its menu and the header of its review window:
/// Review, Approve and Formal Approve (both done once the user approved its head), the Safe Push Patronus makes of it into the target, Request
/// Changes, Open Pull Request, then Show Branch of an own one of the table and Remove from Reviews of a linked one. GitHub
/// takes no review of the author. A pull request into another base (a layer of a stack) is offered no Safe Push: Patronus
/// refuses a base no protected group names before the start; its Approve stays and counts once it goes into the target
/// (`approval_landing`). A merged or closed one is read only: its decisions and its Safe Push are disabled for it. A shown
/// review (`shown::is_shown`) is offered no Safe Push either: what it shows is in master already. The window's own state
/// (the commit it shows, a write that runs) lies over them in the page
#[must_use]
pub fn review_actions(facts: &PullRequestFacts<'_>) -> Vec<ActionState> {
  let closed = match facts.state {
    PullRequestState::Open => None,
    PullRequestState::Merged => Some(ActionBlocker::PullRequestClosed {
      number: facts.number,
      merged: true,
    }),
    PullRequestState::Closed => Some(ActionBlocker::PullRequestClosed {
      number: facts.number,
      merged: false,
    }),
  };
  let own = closed.or_else(|| facts.own.then_some(ActionBlocker::OwnPullRequest));
  let approved = facts
    .approved
    .filter(|commit| *commit == facts.head)
    .map(|commit| ActionBlocker::Approved { commit: commit.to_owned() });
  // Formal Approve is an approval too: refused as Approve is
  let approve = own.clone().or(approved);
  let mut actions = vec![
    state(ActionId::Review, None),
    state(ActionId::Approve, approve.clone()),
    state(ActionId::FormalApprove, approve),
  ];
  let safe_push = match facts.target {
    Target::NoPatronus => None,
    Target::Pending => Some(Some(ActionBlocker::Pending { fact: StepFact::Patronus })),
    Target::Unread => Some(Some(ActionBlocker::TargetUnread)),
    Target::None => Some(Some(ActionBlocker::NoTarget)),
    // a shown review goes into the fork point of what landed: in master already, its review gates nothing
    Target::Branch(_) if crate::shown::is_shown(facts.base) => Some(Some(ActionBlocker::Shown { number: facts.number })),
    Target::Branch(target) if target != facts.base => Some(Some(ActionBlocker::OtherBase {
      number: facts.number,
      base: facts.base.to_owned(),
      target: target.to_owned(),
    })),
    Target::Branch(_) => Some(None),
  };
  if let Some(blocker) = safe_push {
    actions.push(state(ActionId::SafePushPullRequest, own.clone().or(blocker)));
  }
  actions.push(state(ActionId::RequestChanges, own));
  actions.push(state(ActionId::OpenPullRequest, None));
  if facts.branch.is_some() {
    actions.push(state(ActionId::ShowBranch, None));
  }
  if facts.linked {
    actions.push(state(ActionId::RemoveFromReviews, None));
  }
  checked(actions, facts.cached)
}

/// The subject whose actions the operations of the session lie over (`with_operations`), as the operations name it
#[derive(Clone, Copy, Debug)]
pub enum Of<'a> {
  /// A branch: `pushes` the full name of its virtual branch, which its push writes; `unparks` the branch its Unpark
  /// unparks (the parent of a branch parked with it, else itself); `pull_request` the number of its open pull request
  Branch {
    name: &'a str,
    pushes: Option<&'a str>,
    unparks: &'a str,
    pull_request: Option<u32>,
  },
  /// The whole stack of `root`: `main_line` the last branch of its main line, whose Safe Push lands the stack in pieces;
  /// `pull_request` the number of the open pull request of its stack branch
  WholeStack {
    root: &'a str,
    main_line: Option<&'a str>,
    pull_request: Option<u32>,
  },
  Robot {
    id: &'a str,
  },
  /// A branch kept outside HEAD (`crate::kept`): `name` its full name, which its push writes and its delete drops;
  /// `branch` the branch it was, which its push and its reapply name
  Kept {
    name: &'a str,
    branch: &'a str,
  },
  /// A start whose answer was lost, the operation `op`
  Start {
    op: &'a OperationId,
  },
}

/// The actions of the subject `of` with the operations of its session laid over them, `operations` in the order they
/// were admitted (the module's header): its own intent of this process runs (`Running`) or waits in the queue (`Queued`);
/// an action that can run otherwise keeps its availability but a rewrite, which waits behind the newest operation of
/// this process that holds HEAD (`Waits`), and a remote action whose resource an operation holds, or whose intent another
/// process runs (`Busy`); an action disabled for its own reason keeps it
#[must_use]
pub fn with_operations(actions: Vec<ActionState>, of: Of<'_>, operations: &[RunningOperation]) -> Vec<ActionState> {
  if operations.is_empty() {
    return actions;
  }
  actions.into_iter().map(|action| overlay(action, of, operations)).collect()
}

fn overlay(action: ActionState, of: Of<'_>, operations: &[RunningOperation]) -> ActionState {
  let id = action.id;
  let this_process = || operations.iter().filter(|operation| operation.origin == Origin::ThisProcess);
  if let Some(own) = this_process().find(|operation| is_own(id, of, &operation.intent)) {
    let op = own.id.clone();
    let availability = match &own.step {
      OperationStep::Queued { behind } => Availability::Queued { op, behind: behind.clone() },
      _ => Availability::Running { op },
    };
    return ActionState {
      exits: Vec::new(),
      id,
      availability,
    };
  }
  if action.availability != Availability::Enabled {
    return action;
  }
  let availability = if is_rewrite(id) {
    this_process()
      .rfind(|operation| operation.resources.contains(&Resource::Head))
      .map(|holder| Availability::Waits { op: holder.id.clone() })
  } else {
    let needs = needs(id, of);
    operations
      .iter()
      .rfind(|operation| (operation.origin != Origin::ThisProcess && is_own(id, of, &operation.intent)) || operation.resources.iter().any(|held| needs.contains(held)))
      .map(|holder| Availability::Disabled {
        reason: ActionBlocker::Busy { op: holder.id.clone() },
      })
  };
  availability.map_or(action, |availability| ActionState {
    id,
    availability,
    exits: Vec::new(),
  })
}

/// The actions that rewrite HEAD or the refs of Branch Deck: their starts queue behind each other in the session
const REWRITES: [ActionId; 16] = [
  ActionId::Rename,
  ActionId::MoveTo,
  ActionId::StackOn,
  ActionId::Unstack,
  ActionId::TakeOut,
  ActionId::Ungroup,
  ActionId::AmendChanges,
  ActionId::AddIssueReference,
  ActionId::SquashFixups,
  ActionId::Unapply,
  ActionId::Park,
  ActionId::Unpark,
  ActionId::AddNeed,
  ActionId::RemoveNeed,
  ActionId::PickRemoteCommits,
  ActionId::Reapply,
];

fn is_rewrite(id: ActionId) -> bool {
  REWRITES.contains(&id)
}

/// What a remote action of `of` holds while it runs, which an operation that holds it first keeps it waiting for: the
/// ref a push writes, the field of the pull request it writes, the robot it restarts or cancels
fn needs(id: ActionId, of: Of<'_>) -> Vec<Resource> {
  let field = |number: Option<u32>, field: PullRequestField| number.map(|number| Resource::PullRequest { number, field }).into_iter().collect();
  match (of, id) {
    (Of::Branch { pushes, .. }, ActionId::Push | ActionId::PushWithChildren) => pushes.map(|name| Resource::Ref { name: name.to_owned() }).into_iter().collect(),
    (Of::Branch { pull_request, .. }, ActionId::RetargetPullRequest) => field(pull_request, PullRequestField::Base),
    (Of::Branch { pull_request, .. } | Of::WholeStack { pull_request, .. }, ActionId::CancelAutoMerge) => field(pull_request, PullRequestField::AutoMerge),
    (Of::Branch { pull_request, .. } | Of::WholeStack { pull_request, .. }, ActionId::CancelSafePushWhenApproved) => field(pull_request, PullRequestField::Mark),
    (Of::Branch { pull_request, .. } | Of::WholeStack { pull_request, .. }, ActionId::RequestReview) => field(pull_request, PullRequestField::Reviewers),
    (Of::WholeStack { pull_request, .. }, ActionId::CloseStackPullRequest) => field(pull_request, PullRequestField::State),
    (Of::Robot { id: robot }, ActionId::RestartRobot | ActionId::PushAndRestartRobot | ActionId::CancelRobot) => vec![Resource::Robot { id: robot.to_owned() }],
    (Of::Kept { name, .. }, ActionId::Push) => vec![Resource::Ref { name: name.to_owned() }],
    _ => Vec::new(),
  }
}

/// Whether `intent` is what the action `id` of `of` runs: a start of the action joins it
fn is_own(id: ActionId, of: Of<'_>, intent: &Intent) -> bool {
  match of {
    Of::Branch { name, unparks, pull_request, .. } => match (id, intent) {
      (ActionId::Push, Intent::Push(push)) => is_branch(&push.subject, name) && matches!(push.scope, PushScope::Alone | PushScope::WithAncestors | PushScope::UpTo { .. }),
      (ActionId::PushWithChildren, Intent::Push(push)) => is_branch(&push.subject, name) && push.scope == PushScope::WithChildren,
      (ActionId::RetargetPullRequest, Intent::Retarget { number }) => pull_request == Some(*number),
      (ActionId::LinkGithubStack, Intent::LinkStack { branch }) => branch == name,
      (_, Intent::Rewrite(rewrite)) => is_own_rewrite(id, name, unparks, rewrite),
      _ => is_own_landing(id, |subject| is_branch(subject, name), pull_request, intent),
    },
    Of::WholeStack { root, main_line, pull_request } => match (id, intent) {
      (ActionId::CloseStackPullRequest, Intent::ClosePullRequest { number, .. }) => pull_request == Some(*number),
      (ActionId::SafePushMainLine, Intent::Land(land)) => land.mode != PatronusPushMode::DryRun && main_line.is_some_and(|leaf| is_branch(&land.subject, leaf)),
      _ => is_own_landing(id, |subject| is_stack(subject, root), pull_request, intent),
    },
    Of::Robot { id: robot } => match (id, intent) {
      (ActionId::RestartRobot | ActionId::PushAndRestartRobot, Intent::RestartRobot { robot_id, .. }) | (ActionId::CancelRobot, Intent::CancelRobot { robot_id }) => {
        robot_id == robot
      }
      _ => false,
    },
    Of::Kept { name, branch } => match (id, intent) {
      (ActionId::Push, Intent::Push(push)) => push.scope == PushScope::Unapplied && is_branch(&push.subject, branch),
      (ActionId::Reapply, Intent::Rewrite(rewrite)) => matches!(&**rewrite, RewriteIntent::Reapply { branch_name, .. } if branch_name == branch),
      (ActionId::DeleteKeptBranch, Intent::Rewrite(rewrite)) => {
        matches!(&**rewrite, RewriteIntent::DeleteUnapplied { branch_name, .. } | RewriteIntent::DeleteArchived { branch_name, .. } if branch_name == name)
      }
      _ => false,
    },
    Of::Start { op } => matches!(intent, Intent::ForgetStart { op: forgotten } if id == ActionId::ForgetStart && forgotten == op),
  }
}

/// Whether `intent` is what the landing or the pull request action `id` runs of a subject, a branch and a whole stack
/// alike: `is` whether a subject is it, `pull_request` the number of its open pull request
fn is_own_landing(id: ActionId, is: impl Fn(&Subject) -> bool, pull_request: Option<u32>, intent: &Intent) -> bool {
  match (id, intent) {
    // the push into the target is the start of its route: the same intent
    (ActionId::SafePush | ActionId::SafePushWithProfile | ActionId::SafePushWithoutReview | ActionId::PushToBaseline | ActionId::MergePullRequest, Intent::Land(land)) => {
      land.mode != PatronusPushMode::DryRun && is(&land.subject)
    }
    (ActionId::DryRun, Intent::Land(land)) => land.mode == PatronusPushMode::DryRun && is(&land.subject),
    (ActionId::CancelAutoMerge, Intent::DisableAutoMerge { number }) | (ActionId::CancelSafePushWhenApproved, Intent::DisarmPullRequest { number }) => {
      pull_request == Some(*number)
    }
    (ActionId::SafePushWhenApproved, Intent::Land(land)) => land.when_approved.is_some() && is(&land.subject),
    (ActionId::RequestReview, Intent::RequestReview { subject, .. }) => is(subject),
    (ActionId::CreatePullRequest, Intent::CreatePullRequest(create)) => is(&create.subject),
    _ => false,
  }
}

/// Whether `rewrite` is what the rewrite `id` of the branch `name` runs: the item names the branch and nothing else (a
/// move, an amend, an added issue reference name what the item doesn't: their starts are operations of their own)
fn is_own_rewrite(id: ActionId, name: &str, unparks: &str, rewrite: &RewriteIntent) -> bool {
  match (id, rewrite) {
    (ActionId::Rename, RewriteIntent::Rename { branch_name, .. })
    | (ActionId::StackOn, RewriteIntent::Restack { branch_name, .. })
    | (ActionId::Unstack, RewriteIntent::Unstack { branch_name, .. })
    | (ActionId::TakeOut, RewriteIntent::TakeOut { branch_name, .. })
    | (ActionId::Ungroup, RewriteIntent::Ungroup { branch_name, .. })
    | (ActionId::Unapply, RewriteIntent::Unapply { branch_name, .. })
    | (ActionId::PickRemoteCommits, RewriteIntent::PickRemote { branch_name, .. })
    | (ActionId::AddNeed, RewriteIntent::Need { branch_name, .. })
    | (ActionId::RemoveNeed, RewriteIntent::Unneed { branch_name, .. })
    | (
      ActionId::SquashFixups,
      RewriteIntent::SquashFixups {
        scope: AutosquashScope::Branch(branch_name),
        ..
      },
    ) => branch_name == name,
    (ActionId::StackOn, RewriteIntent::StackTogether { branch_names, .. }) => branch_names.iter().any(|branch_name| branch_name == name),
    (ActionId::Park, RewriteIntent::Park { branches, .. }) => matches!(branches.as_slice(), [line] if line.branch_name == name),
    (ActionId::Unpark, RewriteIntent::Unpark { branch_names, .. }) => matches!(branch_names.as_slice(), [only] if only == unparks),
    _ => false,
  }
}

/// What the user does of an edge of the landing plan, the primary first, for every surface (the slot of the row, its
/// "⋯", the Safe Push popover, the plan): none while it waits for the robot that lands what it needs, whose start
/// beside it fails; of a failed robot of the branch it needs its restart; of an unassigned commit its group; of a cycle
/// the start that lands both; of a need of the build that nothing lands, landing both in one robot (the restack of its
/// fix, `forks` when the stack they make forks) or the branch it needs first; of a declared need its unstack when it is
/// inherited, and the branch it needs first, never in one robot with it; of a companion nothing, its robots its own
#[must_use]
pub fn edge_actions(edge: &LandingEdge, forks: bool) -> Vec<EdgeAction> {
  let land_first = || EdgeAction::LandFirst { branch: edge.needed.clone() };
  match (&edge.state, &edge.fix) {
    (EdgeState::NeededFailed { robot }, _) => vec![EdgeAction::Restart { robot: robot.clone() }],
    (EdgeState::Unassigned, Some(LandingFix::MoveCommit { commit, into })) => vec![EdgeAction::Group {
      commit: commit.id.clone(),
      into: into.clone(),
    }],
    (EdgeState::Cycle, Some(LandingFix::Start { subject })) => vec![EdgeAction::Start { subject: subject.clone() }],
    (EdgeState::Open, fix) => match (edge.kind, fix) {
      (EdgeKind::Companion, _) => Vec::new(),
      (EdgeKind::Build, Some(LandingFix::Restack { branch, onto })) => vec![
        EdgeAction::LandTogether {
          branch: branch.clone(),
          onto: onto.clone(),
          forks,
        },
        land_first(),
      ],
      (_, Some(LandingFix::Unstack { branch, from })) => vec![
        EdgeAction::Unstack {
          branch: branch.clone(),
          from: from.clone(),
        },
        land_first(),
      ],
      _ => vec![land_first()],
    },
    // a wait: its start lands after the robot of what it needs; an unassigned commit or a cycle without its fix
    _ => Vec::new(),
  }
}

/// `edges` with their actions (`edge_actions`); `forks` whether landing an edge together makes a stack that forks
pub fn with_edge_actions(edges: &mut [LandingEdge], forks: impl Fn(&LandingEdge) -> bool) {
  for edge in edges {
    edge.actions = edge_actions(edge, forks(edge));
  }
}

fn is_branch(subject: &Subject, name: &str) -> bool {
  matches!(subject, Subject::Branch { name: it } if it == name)
}

fn is_stack(subject: &Subject, root: &str) -> bool {
  matches!(subject, Subject::WholeStack { root: it } if it == root)
}
