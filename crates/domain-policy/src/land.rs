//! Whether and how a Safe Push or a Dry Run of a branch or of a whole stack starts, for the app and `bd` alike
//! (docs/design/rust-domain-authority.md, R4, R6, D2, D3b, D11, D12, D14, D15; openspec/specs/branch/patronus/spec.md, "Starting a
//! Safe Push or a Dry Run"; openspec/specs/cli/agent-cli/spec.md, "brd safe-push").
//!
//! Part 1, the refusals of the subject and its robots (`start_refusal`). A start is refused:
//!
//! - for a branch the sync left blocked (its build lacks its parent's state), for a whole stack whose stack branch is no
//!   build of its commits;
//! - while a robot runs on the commit the subject is at, or on its remote branch that has the same commits rebuilt on a
//!   newer baseline (`on_last_commit`): Patronus would refuse it, the robot tests and lands the subject as it is (a
//!   Safe Push with another profile the user chose replaces its own Safe Push there, `reprofiled`: canceled first);
//! - for a Dry Run, while a running Safe Push of a branch built on it lands it and the start pushes (D15): the push
//!   would fail that Safe Push at the end, as it fails any push into what a running Safe Push lands.
//!
//! A running robot of a branch built on it, or of its whole stack, that lands the branch with more (`Descendant`), or
//! one that lands a part of what it would land (`Ancestor`: an ancestor, a side branch built on one, for the whole
//! stack a branch of it), refuses no Safe Push (`start_beside`): two robots land the same commits, and the one that
//! merges second rebases onto the first or fails in Patronus. The start asks to keep each running
//! (`Confirmation::KeepsRobotRunning`, `--keep-running` of `bd`); the span hold of a robot it keeps holds no push of
//! it (only a push into the branch a robot runs on fails it). A start that opens a pull request, a restart, a push into
//! the target and a merge on GitHub start no robot beside it: they wait for it (`start_or_beside`).
//!
//! A restart is a start of the robot's subject in its mode that the robot itself does not refuse and that pushes
//! nothing; a subject merged Safe Pushes landed whole has nothing left to land (`restart_refusal`).
//!
//! Part 2, the decision of a start (`decide`, the contract's `Land` → `LandDecision`) over the facts of the subject and
//! of the remote, each of which may have no answer yet (a wait, never "no"):
//!
//! - blockers, in this order: what the table alone refuses (`table_blocker`: the sync did not build the branch, it stays
//!   local), a target Patronus doesn't protect, merged Safe Pushes that landed it whole, the robots of part 1, a push
//!   that drops commits of a remote branch unless the user said so (D12), a push into a branch a running Safe Push holds
//!   that the start doesn't replace (a Dry Run never replaces one), what the landing gate refuses unless allowed, a
//!   conflict with the newest target, a draft pull request, a pull request into another base when the approvals count
//!   (D3b), missing approvals unless skipped (D2), a push that dismisses the approvals Patronus counts;
//! - confirmations, what the user accepts first: more than the row lands, a profile, the cancel of the Safe Push it
//!   replaces, a running Safe Push of another subject it keeps running beside it, approvals Patronus judges only at the start, a review Patronus couldn't answer (D14), approvals the push
//!   dismisses, rules GitHub didn't answer, a start without approvals, a piece of a stack whose pull request is open, a
//!   force push the user allowed; `unaccepted` names the ones an allowance of `bd` accepts;
//! - effects, in order: the retargets of the pull requests into a virtual branch (D11), the cancel, the push (of a
//!   branch `push::start_push`: Push Stack of it up to the nearest held ancestor, past what landed), the branches of the
//!   review after landing it opens (`Land::request_review`) and of each branch it lands marked for one ahead of time (a
//!   draft: its head at the commit the robot lands), then the start (`StartRoute`: a `/patronus` comment on the pull
//!   request it starts from, with the default checks; else the API with the profile, beside that pull request too for a
//!   profile the user chose or a start without review, whose approvals Patronus doesn't count there:
//!   `Confirmation::BesidePullRequest`, refused by `Reason::ProfileCountsNoApprovals` for a profile known not to skip
//!   the review) or the pull request it opens.
//!
//! The profiles of a mode (`allows_mode`), the default one (`default_profile`: the last robot's while the target offers
//! it) and what a start offers (`offered_profiles`: of a start without approvals the emergency ones too, and as the
//! default only one that skips the review) are read here too.
//!
//! `decide` is the dispatcher of the route of the repository (`LandFacts::route`, `landing_route::route`): the robot of
//! Patronus decides here (a Patronus named for an `origin` neither on Space nor on github.com refused first; on the pull-request route while Patronus lands the
//! repository, or no merge on GitHub lands into its target: `merges_on_github`), a push of the copy into the target and
//! a merge of the pull request on GitHub in `land_direct`. Both read the
//! subject part of here: what lands (`branch_lands`, `stack_lands`), what the table alone refuses (`table_blocker`), the
//! robots of part 1 (`start_refusal`), what the landing gate refuses unless allowed (`gate_blockers`) and a conflict with
//! the newest target (`conflict_blocker`).

use crate::armed;
use crate::facts::{RemoteBranch, Robots};
use crate::holds::is_active;
use crate::pull_request::{RulesAnswer, base_of, dismisses_approvals, start_base, starts_from};
use crate::push::{Kept, StartAncestor, kept, start_push};
use crate::reasons::{ancestor, blocked, descendant, held, last_commit, stack_not_built};
use crate::regenerate;
use crate::review::{ReviewState, review_state, skips_approvals};
use domain_types::conflict::RegenerateFile;
use domain_types::landing::{ApprovalsSkip, Confirmation, FactWait, Land, LandDecision, LandFact, LandProfiles, LandingRefusal, PlannedEffect, ProfileChoice, StartRoute, Subject};
use domain_types::landing_route::{LandingRemote, LandingRoute, RouteGate};
use domain_types::patronus::{
  LandingAllowances, PatronusAvailability, PatronusProfile, PatronusPushMode, PatronusRobot, PatronusRobotProfile, PatronusRobotStatus, PatronusStartOptions, ReviewReadiness,
};
use domain_types::pull_request::{ArmScope, BranchRules, PullRequest, PullRequestBase, PullRequestState, ReviewerState};
use domain_types::reason::Reason;
use domain_types::repository_view::{HoldKind, HoldView, RobotOf, SpanView};
use domain_types::session::{Fact, FactState, Parked, ParkedMember, PullRequestsView, RobotsView, SubjectReadiness};
use domain_types::stack::{BlockReason, BranchStack, StackBranchUpdate};

/// The robot took its subject as it is: its tip, or its remote branch while that has the same commits by content
#[must_use]
pub fn took_as_is(source: &str, tip: Option<&str>, remote: Option<RemoteBranch<'_>>) -> bool {
  tip == Some(source) || (tip.is_some() && remote.is_some_and(|remote| remote.up_to_date && remote.tip == Some(source)))
}

/// A start of the subject waits for `robot`: one still running (a cancel included) that took the subject as it is
/// (`took_as_is`); a finished one blocks nothing, nor one on a commit the subject built new ones on
#[must_use]
pub fn on_last_commit(robot: &PatronusRobot, tip: Option<&str>, remote: Option<RemoteBranch<'_>>) -> bool {
  is_active(robot) && robot.source_revision.as_deref().is_some_and(|source| took_as_is(source, tip, remote))
}

/// What a start of a branch is decided on
#[derive(Clone, Copy, Debug)]
pub struct BranchStart<'a> {
  pub name: &'a str,
  /// Why the last sync did not build it; only a block refuses the start here (an error of the branch is its own step)
  pub not_built: Option<BlockReason>,
  /// Where it sits in its stack: the branch a block names
  pub stack: Option<&'a BranchStack>,
  /// The robot on the commit the branch is at (`on_last_commit`)
  pub last_commit: Option<&'a PatronusRobot>,
  /// The first robot that lands it with more (`BranchPatronus::span`)
  pub span: Option<&'a SpanView>,
  /// The nearest ancestor a robot lands (`BranchPatronus::landing_ancestor`)
  pub landing_ancestor: Option<&'a RobotOf>,
  /// The hold of its push (`holds::branch_hold`)
  pub hold: Option<&'a HoldView>,
  /// The start pushes: the branch, or an ancestor its push takes along, has work for the remote
  pub pushes: bool,
}

/// What a start of the whole stack of a root is decided on
#[derive(Clone, Copy, Debug)]
pub struct StackStart<'a> {
  /// Its stack branch, while the stack forks
  pub stack: &'a StackBranchUpdate,
  /// The robot on the commit of its stack branch (`on_last_commit`)
  pub last_commit: Option<&'a PatronusRobot>,
  /// The first member whose robot lands a part of it (`StackPatronus::landing_member`)
  pub landing_member: Option<&'a RobotOf>,
}

/// The subject of a start
#[derive(Clone, Copy, Debug)]
pub enum Start<'a> {
  Branch(BranchStart<'a>),
  WholeStack(StackStart<'a>),
}

/// Why a start of `start` in `mode` is refused (module docs), in this order: a block (of a whole stack a stack branch
/// that is no build of its commits), a robot on the last commit, of a Dry Run the hold of the push it makes; `None`
/// when nothing refuses. The robots a reason names come from `robots`: a fact whose robot the user's robots lack
/// refuses nothing. A running Safe Push of another subject that lands the same commits refuses no Safe Push: it starts
/// beside it once the user keeps it running (`start_beside`)
#[must_use]
pub fn start_refusal(start: &Start<'_>, mode: PatronusPushMode, robots: &Robots<'_>) -> Option<Reason> {
  let dry_run = mode == PatronusPushMode::DryRun;
  match start {
    Start::Branch(branch) => {
      if branch.not_built == Some(BlockReason::Blocked) {
        return Some(blocked(branch.name, branch.stack));
      }
      if let Some(robot) = branch.last_commit {
        return Some(last_commit(robot));
      }
      if !dry_run {
        return None;
      }
      // a Safe Push of a branch built on it lands it: the push of the dry run fails it at the end (D15)
      let hold = branch.hold.filter(|hold| branch.pushes && hold.kind == HoldKind::Span)?;
      robots.get(&hold.by.robot_id).map(|robot| held(branch.name, hold, robot))
    }
    Start::WholeStack(stack) => {
      if let Some(reason) = stack_not_built(stack.stack) {
        return Some(reason);
      }
      stack.last_commit.map(last_commit)
    }
  }
}

/// The running Safe Pushes of other subjects that land the same commits as a Safe Push of `start` (module docs): the
/// robot of a branch built on it, or of its whole stack, that lands it with more (`Descendant`), then the one that
/// lands a part of it (`Ancestor`: an ancestor, a side branch built on one; of a whole stack a branch of it), each
/// robot once. A Safe Push starts beside them once the user keeps them running (`Confirmation::KeepsRobotRunning`); a
/// push into the target or a merge on GitHub waits for them (`start_or_beside`). None for a Dry Run, which lands
/// nothing beside them, nor while `start_refusal` refuses
#[must_use]
pub fn start_beside(start: &Start<'_>, mode: PatronusPushMode, robots: &Robots<'_>) -> Vec<Reason> {
  if mode == PatronusPushMode::DryRun || start_refusal(start, mode, robots).is_some() {
    return Vec::new();
  }
  let found: Vec<Reason> = match start {
    Start::Branch(branch) => {
      let span = branch.span.and_then(|span| Some(descendant(branch.name, span, robots.get(&span.by.robot_id)?)));
      let landing = branch.landing_ancestor.and_then(|landing| Some(ancestor(landing, robots.get(&landing.robot_id)?)));
      span.into_iter().chain(landing).collect()
    }
    Start::WholeStack(stack) => stack
      .landing_member
      .and_then(|landing| Some(ancestor(landing, robots.get(&landing.robot_id)?)))
      .into_iter()
      .collect(),
  };
  let mut beside: Vec<Reason> = Vec::with_capacity(found.len());
  for reason in found {
    if !beside.iter().any(|it| it.robot_id() == reason.robot_id()) {
      beside.push(reason);
    }
  }
  beside
}

/// Why a start of `start` waits where no robot starts beside a running one: what refuses it (`start_refusal`), else the
/// first running Safe Push that lands the same commits (`start_beside`): a restart, a push into the target, a merge on
/// GitHub
#[must_use]
pub fn start_or_beside(start: &Start<'_>, mode: PatronusPushMode, robots: &Robots<'_>) -> Option<Reason> {
  start_refusal(start, mode, robots).or_else(|| start_beside(start, mode, robots).into_iter().next())
}

/// Why a restart of a robot in `mode` is refused: what the table refuses first (`table`: the subject stays local,
/// parked or built on parked, a whole stack with a parked member; a restart that pushes first a branch the sync did not
/// build), then a start of its subject that the robot itself does not refuse (it is the robot on the last commit) and
/// that pushes nothing, a running Safe Push that lands the same commits included (a restart asks nothing, so it waits
/// for it: `start_or_beside`), then `landed`, what tells that merged Safe Pushes landed the subject whole
#[must_use]
pub fn restart_refusal(start: &Start<'_>, mode: PatronusPushMode, robots: &Robots<'_>, table: Option<Reason>, landed: Option<Reason>) -> Option<Reason> {
  if table.is_some() {
    return table;
  }
  let start = match *start {
    Start::Branch(branch) => Start::Branch(BranchStart {
      last_commit: None,
      pushes: false,
      ..branch
    }),
    Start::WholeStack(stack) => Start::WholeStack(StackStart { last_commit: None, ..stack }),
  };
  start_or_beside(&start, mode, robots).or(landed)
}

/// A branch of what a start of a branch lands: one it is built on, or the branch itself
#[derive(Clone, Copy, Debug)]
pub struct LandsBranch<'a> {
  pub name: &'a str,
  /// A merged Safe Push landed all of it: its commits are in the target, the robot lands the rest
  pub landed_whole: bool,
  /// The fetched baseline has every commit of it: nothing of it is left to push, the update archives it
  pub in_baseline: bool,
  /// What is known of its remote branch; `None` before a remote status said it
  pub remote: Option<RemoteBranch<'a>>,
  /// The hold of its push (`holds::branch_hold`): one of a running Safe Push other than the one the start replaces ends
  /// the push of what the start lands below it (`push::start_push`)
  pub hold: Option<&'a HoldView>,
  /// The last sync did not build it
  pub not_built: bool,
  /// The commit it is at, which the robot lands; none until the sync built it
  pub tip: Option<&'a str>,
}

/// What a start of a branch is decided on besides the remote services
#[derive(Clone, Debug)]
pub struct BranchSubject<'a> {
  /// Its robots (part 1); `pushes` is decided here, over `chain`
  pub start: BranchStart<'a>,
  /// Why it stays local: parked, or built on a parked branch (`parked::parked_state`)
  pub parked: Option<Parked>,
  /// What landed it whole (`reasons::landed`)
  pub landed: Option<Reason>,
  /// What it lands, root first: the branches it is built on, then the branch itself
  pub chain: Vec<LandsBranch<'a>>,
  /// The commit it starts from; none until the sync built it
  pub tip: Option<&'a str>,
  /// The robot a Safe Push start replaces: its own, running on an older commit
  pub replaces: Option<&'a str>,
  /// The open pull request of the whole stack the branch is in: its approvals count for the whole stack only
  pub whole_stack_pull_request: Option<u32>,
  /// The generated files the words merged that its copy holds, those of the branches it is built on included
  /// (`regenerate`): the start asks first
  pub regenerate: &'a [RegenerateFile],
}

/// What a start of the whole stack of a root is decided on besides the remote services
#[derive(Clone, Debug)]
pub struct StackSubject<'a> {
  /// Its robots (part 1)
  pub start: StackStart<'a>,
  /// The member that keeps its stack branch local (`parked::whole_stack_parked`)
  pub parked: Option<ParkedMember>,
  /// What landed every branch of it whole (`reasons::stack_landed`)
  pub landed: Option<Reason>,
  /// Its branches in the order of the stack, each whether a merged Safe Push landed it whole, and the commit it is at
  pub members: Vec<(&'a str, bool, Option<&'a str>)>,
  /// What is known of the remote branch of its stack branch
  pub remote: Option<RemoteBranch<'a>>,
  /// The robot of the whole stack a Safe Push start replaces, running on an older stack branch
  pub replaces: Option<&'a str>,
  /// Its own robot, which holds the pushes of the stack branch
  pub held_by: Option<&'a PatronusRobot>,
  /// The generated files the words merged that its stack branch holds (`regenerate`): the start asks first
  pub regenerate: &'a [RegenerateFile],
}

/// The subject of a decision
#[derive(Clone, Debug)]
pub enum SubjectFacts<'a> {
  Branch(BranchSubject<'a>),
  WholeStack(StackSubject<'a>),
}

/// A conflict of what lands with the newest target, as the check before the start found it
#[derive(Clone, Copy, Debug)]
pub struct TargetConflictFact<'a> {
  /// The copy of the virtual branch that conflicts
  pub commit: &'a str,
  pub files: &'a [String],
}

/// Everything a start is decided on: the subject as the table and the robots have it, and the facts of the remote
/// services, each as the session holds it (`bd` holds its own reads as `Fresh`)
#[derive(Clone, Debug)]
pub struct LandFacts<'a> {
  /// The route of the repository into master with its gate (`landing_route::route`): which tail decides the start
  pub route: &'a LandingRoute,
  /// A robot of Patronus lands the repository: its robots answer for it, or have not answered yet; the pull-request
  /// route merges on GitHub only without one (`merges_on_github`)
  pub patronus: bool,
  /// The branch of origin the robot pushes into
  pub target: &'a str,
  /// The branch prefix of the virtual branches (a pull request into one goes into the target)
  pub prefix: &'a str,
  /// Patronus names the GitHub repository the branches are mirrored to: a robot can start from a pull request
  pub github: bool,
  pub robots: &'a Robots<'a>,
  pub subject: SubjectFacts<'a>,
  /// The merge profiles of the target
  pub profiles: &'a Fact<PatronusStartOptions>,
  /// The profile of the last robot of the subject, when an answer named it (the default)
  pub last_profile: Option<&'a PatronusRobotProfile>,
  /// The pull requests of the branches and of the whole stacks, with how their listing stands
  pub pull_requests: &'a PullRequestsView,
  /// The code-owner review of the subject; `None` while nobody asked
  pub readiness: Option<&'a Fact<SubjectReadiness>>,
  /// The rules of the target, for a push into an approved pull request; `None` while nobody asked
  pub rules: Option<&'a Fact<BranchRules>>,
  /// What the landing gate refuses of what lands, the declared needs first; `None` until either answered
  pub landing: Option<&'a [LandingRefusal]>,
  /// The landing gate has no fresh answer of what lands beside the declared needs `landing` holds (the needs of tips a
  /// sync moved are computed): the start waits for it too, its declared refusals still blockers
  pub landing_pending: bool,
  /// A conflict the check against the newest target found; `None` without one, or when nothing checked
  pub target_conflict: Option<TargetConflictFact<'a>>,
  /// The code-owner groups whose approval starts a Safe Push by itself (`branchdeck.autoSafePushGroups`): a Safe Push
  /// whose every missing group is one of them marks its pull request instead (`domain_policy::armed`)
  pub auto_groups: &'a [String],
}

/// The profile allows the mode: one that lists none allows every mode
#[must_use]
pub fn allows_mode(profile: &PatronusProfile, mode: PatronusPushMode) -> bool {
  profile.allowed_push_modes.is_empty() || profile.allowed_push_modes.contains(&mode)
}

/// The default profile of a start in `mode`: the profile of the last robot (`last`, as the list named it) while the
/// target offers it for the mode, with what the list said of the review when the profiles don't tell; else none, the
/// default checks
#[must_use]
pub fn default_profile(options: &PatronusStartOptions, last: Option<&PatronusRobotProfile>, mode: PatronusPushMode) -> Option<PatronusProfile> {
  let last = last?;
  let id = last.id.as_deref()?;
  let mut profile = options.profiles.iter().find(|profile| profile.id == id && allows_mode(profile, mode))?.clone();
  profile.skips_review = profile.skips_review.or(last.skips_review);
  Some(profile)
}

/// The profiles a start of `land` offers over the options of its target (`LandProfiles`): those the mode allows, the
/// last robot's (`last`) with what its answer said of the review when the options don't tell; of a start without
/// approvals also the emergency profiles the mode allows, and as the default only one known to skip the review (the
/// user chooses otherwise: a profile that checks the review fails such a start at once)
#[must_use]
pub fn offered_profiles(options: &PatronusStartOptions, last: Option<&PatronusRobotProfile>, mode: PatronusPushMode, without_approvals: bool) -> LandProfiles {
  let described = |profile: &PatronusProfile| {
    let mut profile = profile.clone();
    if let Some(last) = last.filter(|last| last.id.as_deref() == Some(profile.id.as_str())) {
      profile.skips_review = profile.skips_review.or(last.skips_review);
    }
    profile
  };
  let allowed = |profiles: &[PatronusProfile]| profiles.iter().filter(|profile| allows_mode(profile, mode)).map(described).collect::<Vec<_>>();
  let default = default_profile(options, last, mode).filter(|profile| !without_approvals || profile.skips_review == Some(true));
  LandProfiles {
    offered: allowed(&options.profiles),
    emergency: if without_approvals { allowed(&options.emergency_profiles) } else { Vec::new() },
    default: default.map(|profile| profile.id),
  }
}

/// The profile a start of `land` through the API runs with (`ProfileChoice`): the default of `offered_profiles`, one of
/// them by id, or none, the default checks
fn chosen_profile(options: &PatronusStartOptions, last: Option<&PatronusRobotProfile>, land: &Land) -> Option<PatronusProfile> {
  let profiles = offered_profiles(options, last, land.mode, land.without_approvals);
  let id = match &land.profile {
    ProfileChoice::None => return None,
    ProfileChoice::Id { id } => id.as_str(),
    ProfileChoice::Default => profiles.default.as_deref()?,
  };
  profiles.offered.iter().chain(&profiles.emergency).find(|profile| profile.id == id).cloned()
}

/// The pull-request route lands by a merge on GitHub (`land_direct::decide_merge`): while no robot of Patronus lands the
/// repository (`patronus`, `patronus_lands`: its robots answer for it, a Space repository that names the pull-request
/// route, or one Patronus knows before its answer), and a merge there lands into the target (the gate refuses neither a mirror nor a repository off GitHub)
#[must_use]
pub const fn merges_on_github(route: &LandingRoute, patronus: bool) -> bool {
  match route {
    LandingRoute::PullRequest { merge } => {
      !patronus
        && !matches!(
          merge,
          RouteGate::Refused {
            reason: Reason::GitHubMirror { .. } | Reason::NotOnGitHub
          }
        )
    }
    LandingRoute::Patronus { .. } | LandingRoute::Push { .. } => false,
  }
}

/// A robot of Patronus lands the repository of `robots`: they answered for it (logged in or not, failing), or have not
/// answered yet for a repository Patronus knows (`LandingRemote::patronus`); not where Patronus said the repository is
/// not its (`NotPatronus`), nor before its answer where it doesn't know it, which needs no request
#[must_use]
pub const fn patronus_lands(robots: &RobotsView, landing: &LandingRemote) -> bool {
  match robots.head.value.as_ref() {
    None => landing.patronus,
    Some(head) => !matches!(head.availability, PatronusAvailability::NotPatronus),
  }
}

/// What the table alone refuses of a start, before any fact of the remote: the sync did not build the branch, the
/// branch stays local (parked, or built on parked), the stack branch of a whole stack holds a parked member
#[must_use]
pub fn table_blocker(subject: &SubjectFacts<'_>) -> Option<Reason> {
  match subject {
    SubjectFacts::Branch(branch) => {
      let name = branch.start.name.to_string();
      match (branch.start.not_built, &branch.parked) {
        (Some(block), _) => Some(Reason::CantPush { branch: name, block }),
        (None, Some(parked)) => Some(Reason::Parked {
          branch: name,
          with: parked.with.clone(),
          note: parked.note.clone(),
        }),
        (None, None) => None,
      }
    }
    SubjectFacts::WholeStack(stack) => stack.parked.as_ref().map(|parked| Reason::StackParked {
      root: stack.start.stack.root.clone(),
      member: parked.parked.with.clone().unwrap_or_else(|| parked.member.clone()),
    }),
  }
}

/// The confirmations of `confirmations` that `allow` doesn't accept, of those an allowance accepts in `bd` (a flag): the
/// cancel of the robot the start replaces, a running Safe Push of another subject it keeps running, a review Patronus couldn't answer, rules GitHub didn't answer; of a push into
/// the target the checks that did not pass and the changes requested (`allow_without_checks`), of a merge the checks
/// its base doesn't require that fail (`allow_without_checks`), what the gate of the route asks (`bypass_rules`). The others the start says and `bd` prints; the app's popover asks every one
#[must_use]
pub fn unaccepted<'c>(confirmations: &'c [Confirmation], allow: &LandingAllowances) -> Vec<&'c Confirmation> {
  confirmations
    .iter()
    .filter(|confirmation| match confirmation {
      Confirmation::CancelsRobot { .. } => !allow.cancel_running,
      Confirmation::KeepsRobotRunning { .. } => !allow.keep_running,
      Confirmation::ReviewUnknown { .. } => !allow.allow_unknown_review,
      Confirmation::RulesUnknown { .. } => !allow.allow_unknown_rules,
      Confirmation::Unchecked { .. } | Confirmation::ChangesRequested { .. } | Confirmation::ChecksNotRequired { .. } => !allow.allow_without_checks,
      Confirmation::RouteRule { .. } => !allow.bypass_rules,
      Confirmation::Regenerate { .. } => !allow.allow_generated_merged_by_words,
      _ => false,
    })
    .collect()
}

/// What the subject part of a decision found: what lands and the push, the pull request it starts from or one into
/// another base, and whether Patronus can review it
struct SubjectPart<'a> {
  lands: Vec<String>,
  /// The branches the push takes, root first (of a whole stack its root)
  push: Vec<String>,
  force: bool,
  /// The open pull request of the subject, where it goes
  own: Option<(&'a PullRequest, PullRequestBase)>,
  retargets: Vec<PlannedEffect>,
  /// The robot it replaces, once the start replaces one
  cancels: Option<&'a str>,
  /// The running Safe Pushes of other subjects that land the same commits, which the start keeps running beside it
  /// (`start_beside`): each a confirmation
  kept: Vec<Reason>,
  forced: Vec<Confirmation>,
  /// A whole stack whose stack branch is no build of its commits has no commits to review
  reviewable: bool,
  lands_more: u32,
  whole_stack_pull_request: Option<u32>,
}

/// What a start of `land` does and what stands in its way over `facts` (module docs), by the route of the repository:
/// a push of the copy into the target (`land_direct::decide_push`), else the robot of Patronus. Every fact without an
/// answer is a wait; the effects say what the start does once nothing refuses it and the user accepted its confirmations
#[must_use]
pub fn decide(facts: &LandFacts<'_>, land: &Land) -> LandDecision {
  let (mut decision, robot) = match facts.route {
    LandingRoute::Push { gate, remote } => (crate::land_direct::decide_push(facts, land, gate, remote.as_deref()), false),
    LandingRoute::Patronus { gate } => (decide_robot(facts, land, Some(gate)), true),
    LandingRoute::PullRequest { merge } if merges_on_github(facts.route, facts.patronus) => (crate::land_direct::decide_merge(facts, land, merge), false),
    // Patronus lands the repository, or no merge on GitHub lands into its target (a mirror, off GitHub): the robot's
    LandingRoute::PullRequest { .. } => (decide_robot(facts, land, None), true),
  };
  // a review after landing opens with the Safe Push of a robot of Patronus, which lands the branch
  if land.request_review.is_some() && !robot {
    decision.blockers.push(Reason::ShowNeedsPatronus);
  }
  // every route pushes or lands the copy: one that holds a generated file the words merged asks first
  let (subject, files) = match &facts.subject {
    SubjectFacts::Branch(branch) => (branch.chain.last().map(|own| Subject::branch(own.name)), branch.regenerate),
    SubjectFacts::WholeStack(stack) => (Some(Subject::whole_stack(stack.start.stack.root.as_str())), stack.regenerate),
  };
  decision.confirmations.extend(subject.and_then(|subject| regenerate::confirmation(&subject, files)));
  decision
}

/// The start of the robot of Patronus (module docs); `gate` the gate of a route that names Patronus, whose refusal comes
/// first (Patronus named for an `origin` neither on Space nor on github.com)
fn decide_robot(facts: &LandFacts<'_>, land: &Land, gate: Option<&RouteGate>) -> LandDecision {
  let mut decision = LandDecision::default();
  let safe_push = land.mode != PatronusPushMode::DryRun;
  // Safe Push When Approved: unless Patronus says the approvals are there, the start opens the pull request (or takes
  // the open one) and marks it instead, as `create_pull_request` opens it (`domain_policy::armed`)
  let arming = land
    .when_approved
    .or_else(|| arms_by_default_now(facts, land))
    .filter(|_| safe_push && !approved_now(facts));
  let marked;
  let land = if arming.is_some() {
    marked = Land {
      create_pull_request: true,
      ..land.clone()
    };
    &marked
  } else {
    land
  };
  if let Some(RouteGate::Refused { reason }) = gate {
    decision.blockers.push(reason.clone());
  }
  decision.blockers.extend(table_blocker(&facts.subject));
  let options = standing(facts.profiles);
  match options {
    Some(options) if !options.supported => decision.blockers.push(Reason::Unprotected {
      target: options.target_branch.clone(),
    }),
    Some(_) => {}
    None => decision.waits.push(wait(LandFact::Profiles, facts.profiles)),
  }
  let listed = standing(&facts.pull_requests.head).map(|_| facts.pull_requests);
  if listed.is_none() && !matches!(facts.pull_requests.head.state, FactState::Unavailable { .. }) {
    decision.waits.push(wait(LandFact::PullRequests, &facts.pull_requests.head));
  }
  let part = match &facts.subject {
    SubjectFacts::Branch(branch) => branch_part(facts, land, branch, listed, &mut decision),
    SubjectFacts::WholeStack(stack) => stack_part(facts, land, stack, listed, &mut decision),
  };
  gate_blockers(facts, land, &mut decision);
  conflict_blocker(facts, &mut decision);

  // a robot starts from the open pull request of the subject into the target, of a branch also from one into a virtual
  // branch once it is retargeted (D11), by a `/patronus` comment, which takes no profile and runs the default checks; a
  // profile the user chose, or a start without review, goes through the API beside it (`beside`): Patronus counts none
  // of its approvals there, and the merge closes it (`landed::pull_requests_to_close`)
  let open = part
    .own
    .as_ref()
    .filter(|(_, base)| facts.github && starts_from(base))
    .map(|(pull_request, _)| *pull_request);
  let explicit = !land.create_pull_request && (matches!(land.profile, ProfileChoice::Id { .. }) || land.without_approvals);
  let (start_pull_request, beside) = if explicit { (None, open) } else { (open, None) };
  let profile = match (start_pull_request, options) {
    (Some(_), _) | (None, None) => None,
    (None, Some(options)) => chosen_profile(options, facts.last_profile, land),
  };
  let skipped = skips_approvals(land.mode, land.create_pull_request, land.without_approvals, start_pull_request.is_some(), profile.as_ref());
  decision.approvals_skipped_by = skipped;
  if let Some(pull_request) = start_pull_request.filter(|pull_request| pull_request.is_draft && safe_push) {
    decision.blockers.push(Reason::Draft { number: pull_request.number });
  }
  // D3b: Patronus merges a pull request into its base, so the approvals of one into another base count for no Safe Push
  // into the target; it may be meant, so it is never retargeted silently. A start through the API counts none anyway
  if let Some((pull_request, PullRequestBase::Other { base })) = &part.own
    && safe_push
    && skipped.is_none()
    && !explicit
  {
    decision.blockers.push(Reason::OtherBase {
      number: pull_request.number,
      base: base.clone(),
      target: facts.target.to_string(),
    });
  }
  let (review, missing) = review_part(facts, land, &part, start_pull_request, skipped, &mut decision);
  let beside = beside
    .filter(|_| safe_push)
    .map(|pull_request| beside_pull_request(facts, pull_request, profile.as_ref(), skipped, &mut decision));
  let show = land.request_review.as_ref().filter(|_| safe_push);
  if let Some(show) = show {
    show_blockers(facts, &part, show.reviewers.is_empty(), &mut decision);
  }

  let mut confirmations = Vec::new();
  if part.lands_more > 0 {
    confirmations.push(Confirmation::LandsMoreThanRow { count: part.lands_more });
  }
  if let Some(profile) = &profile {
    confirmations.push(Confirmation::NonDefaultProfile { id: profile.id.clone() });
  }
  if let Some(robot_id) = part.cancels {
    confirmations.push(Confirmation::CancelsRobot { robot_id: robot_id.to_string() });
  }
  confirmations.extend(part.kept.iter().map(|reason| Confirmation::KeepsRobotRunning { reason: reason.clone() }));
  // a mark starts nothing: the approvals Patronus judges at a start are judged at the start the approval makes
  confirmations.extend(
    review
      .into_iter()
      .filter(|confirmation| arming.is_none() || !matches!(confirmation, Confirmation::ApprovalsJudgedAtStart | Confirmation::ReviewUnknown { .. })),
  );
  confirmations.extend(rules_part(facts, land, &part, start_pull_request, &mut decision));
  if missing && skipped == Some(ApprovalsSkip::WithoutApprovals) {
    confirmations.push(Confirmation::WithoutApprovals);
  }
  confirmations.extend(beside);
  if let Some(number) = part.whole_stack_pull_request.filter(|_| safe_push) {
    confirmations.push(Confirmation::StackPullRequestApprovalsDontCount { number });
  }
  confirmations.extend(part.forced.iter().cloned());
  decision.confirmations = confirmations;

  decision.effects.extend(part.retargets.iter().cloned());
  if let Some(robot_id) = part.cancels {
    decision.effects.push(PlannedEffect::CancelRobot { robot_id: robot_id.to_string() });
  }
  if !part.push.is_empty() {
    decision.effects.push(PlannedEffect::Push {
      branches: part.push.clone(),
      force: part.force,
    });
  }
  // the draft of the shown review before the start: its branches pushed at the commit the robot takes, its pull request
  // opened (one open of its head taken), nobody asked until the robot merged; its reviewers recorded again where the
  // draft of a mark records others
  let shown_draft = |name: &str| facts.pull_requests.shown_reviews.get(name).filter(|review| review.pull_request.is_draft);
  let subject_show = match (show, &facts.subject) {
    (Some(show), SubjectFacts::Branch(branch)) => branch.tip.map(|tip| (show, branch.start.name, tip)),
    _ => None,
  };
  if let Some((show, name, tip)) = subject_show {
    decision.effects.push(PlannedEffect::PushReview {
      branch: name.to_string(),
      tip: tip.to_string(),
    });
    decision.effects.push(PlannedEffect::CreateShownReview {
      branch: name.to_string(),
      reviewers: show.reviewers.clone(),
      draft: true,
    });
    if let Some(review) = shown_draft(name).filter(|review| !same_logins(&review.reviewers, &show.reviewers)) {
      decision.effects.push(PlannedEffect::RecordShown {
        number: review.pull_request.number,
        reviewers: show.reviewers.clone(),
        landed: review.landed.clone(),
        reviewed_in: None,
      });
    }
  }
  // every branch it lands marked for a review after landing (a draft): its head goes to the commit the robot lands, so
  // the review shows what landed
  if safe_push {
    for (name, tip) in lands_tips(&facts.subject, &part.lands) {
      if subject_show.is_none_or(|(_, subject, _)| subject != name) && shown_draft(name).is_some() {
        decision.effects.push(PlannedEffect::PushReview {
          branch: name.to_string(),
          tip: tip.to_string(),
        });
      }
    }
  }
  let found = part.own.as_ref().filter(|(_, base)| starts_from(base)).map(|(pull_request, _)| *pull_request);
  if land.create_pull_request {
    decision.pull_request = found.map(|pull_request| pull_request.number);
    if found.is_none() {
      decision.effects.push(PlannedEffect::CreatePullRequest { base: None });
    }
    if let Some(scope) = arming {
      decision.effects.push(PlannedEffect::ArmPullRequest {
        number: decision.pull_request,
        scope,
        always_for: armed::always_for(scope, missing_now(facts).as_deref(), facts.auto_groups),
      });
    }
  } else {
    decision.pull_request = start_pull_request.map(|pull_request| pull_request.number);
    let route = match start_pull_request {
      Some(pull_request) => StartRoute::Comment { number: pull_request.number },
      None => StartRoute::Api { profile },
    };
    decision.effects.push(PlannedEffect::StartRobot { route });
  }
  decision.lands = part.lands;
  decision
}

/// A Safe Push through the API beside the open pull request `pull_request` (a profile the user chose, a start without
/// review): Patronus counts none of its approvals there, which matters unless the start skips them or the change needs
/// none; refused when the profile is known not to skip the review (the last robot ran with it), as the robot would fail
/// at once
fn beside_pull_request(
  facts: &LandFacts<'_>,
  pull_request: &PullRequest,
  profile: Option<&PatronusProfile>,
  skipped: Option<ApprovalsSkip>,
  decision: &mut LandDecision,
) -> Confirmation {
  let number = pull_request.number;
  let readiness = facts
    .readiness
    .and_then(|fact| fact.value.as_ref().filter(|_| fact.state == FactState::Fresh))
    .map(|answer| &answer.readiness);
  let approvals_dont_count = skipped.is_none() && !matches!(readiness, Some(ReviewReadiness::NotRequired));
  if let Some(profile) = profile.filter(|profile| approvals_dont_count && profile.skips_review == Some(false))
    && matches!(readiness, Some(ReviewReadiness::Approved { .. }))
  {
    decision.blockers.push(Reason::ProfileCountsNoApprovals {
      number,
      profile: profile.name.clone(),
    });
  }
  Confirmation::BesidePullRequest { number, approvals_dont_count }
}

/// The groups whose approval is missing now as Patronus names them: of a `missing` answer its groups, else those its
/// requirement names short of approval (`armed::missing_groups`); `None` while it names none
fn missing_now(facts: &LandFacts<'_>) -> Option<Vec<String>> {
  let answer = facts.readiness.and_then(|fact| fact.value.as_ref())?;
  match &answer.readiness {
    ReviewReadiness::Missing { groups, .. } => Some(groups.iter().map(|group| group.name.clone()).collect()),
    _ => armed::missing_groups(answer.requirement.as_ref()),
  }
}

/// The press of Safe Push marks the pull request of its subject by itself (`ArmScope::Own`, row 7″): every group whose
/// approval Patronus names missing is one the user named, its open pull request is not marked already (a press then
/// starts now) and has no approval of its head since the last Safe Push of the subject (it starts now, Patronus
/// judges it); never a start without approvals, one that opens the pull request or asks a review after landing
fn arms_by_default_now(facts: &LandFacts<'_>, land: &Land) -> Option<ArmScope> {
  // a profile the user chose starts now through the API: a mark would wait for approvals that start without it
  let chosen = matches!(land.profile, ProfileChoice::Id { .. });
  if land.by_approval || land.without_approvals || land.create_pull_request || land.request_review.is_some() || chosen {
    return None;
  }
  if !armed::arms_by_default(missing_now(facts).as_deref(), facts.auto_groups) {
    return None;
  }
  let (name, robots): (&str, Vec<&PatronusRobot>) = match &facts.subject {
    SubjectFacts::Branch(branch) => (
      branch.start.name,
      facts.robots.all().filter(|robot| robot.branch_name.as_deref() == Some(branch.start.name)).collect(),
    ),
    SubjectFacts::WholeStack(stack) => {
      let root = stack.start.stack.root.as_str();
      (root, facts.robots.all().filter(|robot| robot.stack_root.as_deref() == Some(root)).collect())
    }
  };
  let open = match &facts.subject {
    SubjectFacts::Branch(_) => facts.pull_requests.pull_requests.get(name),
    SubjectFacts::WholeStack(_) => facts.pull_requests.stack_pull_requests.get(name),
  }
  .filter(|pull_request| pull_request.state == PullRequestState::Open);
  let last = armed::last_safe_push(robots);
  if open.is_some_and(|pull_request| pull_request.armed.is_some() || armed::approval_is_new(pull_request, last)) {
    return None;
  }
  Some(ArmScope::Own)
}

/// Patronus said the approvals of the subject are there, or that it needs none: a Safe Push When Approved starts now
fn approved_now(facts: &LandFacts<'_>) -> bool {
  facts
    .readiness
    .and_then(|fact| fact.value.as_ref().filter(|_| fact.state == FactState::Fresh))
    .is_some_and(|answer| matches!(answer.readiness, ReviewReadiness::Approved { .. } | ReviewReadiness::NotRequired))
}

/// The branches of `lands` with the commit each is at, as `subject` has them, in their order; one without a tip is left out
fn lands_tips<'a>(subject: &SubjectFacts<'a>, lands: &'a [String]) -> Vec<(&'a str, &'a str)> {
  lands
    .iter()
    .filter_map(|name| {
      let tip = match subject {
        SubjectFacts::Branch(branch) => branch.chain.iter().find(|step| step.name == name).and_then(|step| step.tip),
        SubjectFacts::WholeStack(stack) => stack.members.iter().find(|(member, _, _)| member == name).and_then(|(_, _, tip)| *tip),
      }?;
      Some((name.as_str(), tip))
    })
    .collect()
}

/// The same GitHub logins in any order and case
fn same_logins(left: &[String], right: &[String]) -> bool {
  left.len() == right.len() && left.iter().all(|login| right.iter().any(|it| it.eq_ignore_ascii_case(login)))
}

/// What refuses a Safe Push with a review after landing (show, `Land::request_review`), and a mark of one ahead of time
/// (`Intent::MarkShownReview`, the same reasons): a whole stack, or more than the branch to land (a review after landing
/// reviews one branch, and a fix of a branch it is built on would land outside it), its review after landing open
/// already (a fix lands by its own Safe Push and goes into it), nobody to ask. An open pull request of the branch
/// refuses nothing: the start goes through its comment (its review before landing is there, the one after landing
/// follows), refused as any start from it is (a draft, another base)
fn show_blockers(facts: &LandFacts<'_>, part: &SubjectPart<'_>, nobody: bool, decision: &mut LandDecision) {
  if matches!(facts.subject, SubjectFacts::WholeStack(_)) || part.lands.len() > 1 {
    decision.blockers.push(Reason::ShowLandsStack { lands: part.lands.clone() });
  }
  // a draft is taken again and moved (its robot failed or was canceled); an open one takes a fix of its own Safe Push
  if let SubjectFacts::Branch(branch) = &facts.subject
    && let Some(review) = facts.pull_requests.shown_reviews.get(branch.start.name).filter(|review| !review.pull_request.is_draft)
  {
    decision.blockers.push(Reason::ShowReviewOpen {
      number: review.pull_request.number,
    });
  }
  if nobody {
    decision.blockers.push(Reason::NoReviewer { groups: Vec::new() });
  }
}

/// What the landing gate refuses of what lands, each a blocker unless Start Anyway lifts it (`lifted`); a wait until it
/// answered for what lands as it is (the landing needs of the view while they are computed again included: a start reads
/// only fresh needs)
pub(crate) fn gate_blockers(facts: &LandFacts<'_>, land: &Land, decision: &mut LandDecision) {
  if facts.landing.is_none() || facts.landing_pending {
    decision.waits.push(FactWait {
      fact: LandFact::LandingNeeds,
      failed: None,
    });
  }
  decision.blockers.extend(
    facts
      .landing
      .unwrap_or_default()
      .iter()
      .filter(|refusal| !lifted(refusal, land))
      .map(|refusal| Reason::LandingRefused {
        refusal: Box::new(refusal.clone()),
      }),
  );
}

/// Start Anyway lifts `refusal`: the allowance of its kind, and of the app only a refusal among those it showed
/// (`Land::anyway`), so newer needs the user didn't see refuse the start, which asks again
fn lifted(refusal: &LandingRefusal, land: &Land) -> bool {
  let allowed = match refusal {
    // a lost binding is a dangling use the commit itself leaves, as `trial_check::landing_gate` lets it start
    LandingRefusal::DanglingReference { .. } | LandingRefusal::LostBinding { .. } => land.allow.allow_dangling,
    LandingRefusal::MissingDeclaration { .. } => land.allow.allow_missing,
    LandingRefusal::UnlandedNeed { .. } => land.allow.allow_unlanded,
  };
  allowed && land.anyway.as_ref().is_none_or(|shown| shown.iter().any(|it| it.same_need(refusal)))
}

/// A conflict of what lands with the newest target, as the check before the start found it
pub(crate) fn conflict_blocker(facts: &LandFacts<'_>, decision: &mut LandDecision) {
  if let Some(conflict) = facts.target_conflict {
    decision.blockers.push(Reason::TargetConflict {
      commit: conflict.commit.to_string(),
      files: conflict.files.to_vec(),
    });
  }
}

/// What a start of `branch` lands, root first: the branches it is built on that merged Safe Pushes didn't land whole,
/// then the branch itself
pub(crate) fn branch_lands(branch: &BranchSubject<'_>) -> Vec<String> {
  branch
    .chain
    .iter()
    .filter(|step| step.name == branch.start.name || !step.landed_whole)
    .map(|step| step.name.to_string())
    .collect()
}

/// What a start of the whole stack `stack` lands: every branch of it merged Safe Pushes didn't land whole, in the order
/// of the stack
pub(crate) fn stack_lands(stack: &StackSubject<'_>) -> Vec<String> {
  stack.members.iter().filter(|(_, landed, _)| !landed).map(|(name, _, _)| (*name).to_string()).collect()
}

/// How many more branches than its row `lands` names: a lone branch lands 0 more
pub(crate) fn more_than_row(lands: usize) -> u32 {
  u32::try_from(lands.saturating_sub(1)).unwrap_or(u32::MAX)
}

/// What the start of a branch lands and pushes, and what refuses it of the table and the robots
fn branch_part<'a>(facts: &LandFacts<'a>, land: &Land, branch: &BranchSubject<'a>, listed: Option<&'a PullRequestsView>, decision: &mut LandDecision) -> SubjectPart<'a> {
  let name = branch.start.name;
  let safe_push = land.mode != PatronusPushMode::DryRun;
  // the push takes the branch and the ancestors with work up to the nearest one a running Safe Push holds (one the start
  // replaces holds nothing: a Dry Run replaces none), past one that landed (`push::start_push`)
  let reprofiles = reprofiled(land, facts.last_profile, branch.start.last_commit);
  let replaces = branch.replaces.or(reprofiles).filter(|_| safe_push);
  let beside = start_beside(&Start::Branch(BranchStart { pushes: false, ..branch.start }), land.mode, facts.robots);
  let (kept_running, waits_for) = kept_beside(beside, land);
  // a robot kept running beside the start that lands a branch with more holds no push of it: the start lands what it
  // pushes, and only a push into the branch a robot runs on fails that robot
  let hold_of =
    |hold: Option<&'a HoldView>| hold.filter(|hold| !(hold.kind == HoldKind::Span && kept_running.iter().any(|reason| reason.robot_id() == Some(hold.by.robot_id.as_str()))));
  let (own, ancestors) = branch.chain.split_last().map_or((None, &[][..]), |(own, ancestors)| (Some(own), ancestors));
  let started = start_push(
    name,
    own.and_then(|own| own.remote),
    // the start of an armed Safe Push lands the pull request as it was approved: no push for an older baseline alone
    land.by_approval || kept(false, false, hold_of(branch.start.hold), replaces, false) == Some(Kept::Held),
    ancestors.iter().rev().map(|step| StartAncestor {
      name: step.name,
      kept: kept(false, step.landed_whole || step.in_baseline, hold_of(step.hold), replaces, step.not_built),
      remote: step.remote,
    }),
  );
  let push: Vec<&LandsBranch<'a>> = started.branches.iter().filter_map(|pushed| branch.chain.iter().find(|step| step.name == *pushed)).collect();
  if branch.tip.is_none() || started.unknown {
    decision.waits.push(FactWait {
      fact: LandFact::Remote,
      failed: None,
    });
  }
  let pushes = !push.is_empty();
  decision.blockers.extend(branch.landed.clone());
  // the robot a profile the user chose replaces refuses nothing: the start cancels it first
  let last_commit = branch.start.last_commit.filter(|_| reprofiles.is_none());
  let robot = start_refusal(
    &Start::Branch(BranchStart {
      last_commit,
      pushes,
      ..branch.start
    }),
    land.mode,
    facts.robots,
  );
  let robot = robot.or(waits_for);
  let robot_refuses = robot.is_some();
  decision.blockers.extend(robot);
  let forced = drops(push.iter().map(|step| (Subject::branch(step.name), step.remote)), land, decision);
  // a push into the branch while a running Safe Push the start doesn't replace holds it (a Dry Run replaces none)
  // fails that Safe Push at the end
  if !robot_refuses
    && branch.landed.is_none()
    && pushes
    && let Some(hold) = hold_of(branch.start.hold).filter(|_| replaces.is_none())
    && let Some(robot) = facts.robots.get(&hold.by.robot_id)
  {
    decision.blockers.push(held(name, hold, robot));
  }
  let open = |name: &str| {
    listed
      .and_then(|listed| listed.pull_requests.get(name))
      .filter(|pull_request| pull_request.state == PullRequestState::Open)
  };
  // the pull requests of what the push takes along and of the branch go into the target first, where every pull request
  // of a virtual branch goes (D11)
  let retargets = push
    .iter()
    .map(|step| step.name)
    .filter(|step| *step != name)
    .chain(std::iter::once(name))
    .filter_map(|of| {
      let pull_request = open(of)?;
      matches!(base_of(pull_request, facts.target, facts.prefix), PullRequestBase::Virtual { .. }).then(|| PlannedEffect::Retarget {
        branch: of.to_string(),
        number: pull_request.number,
        from: pull_request.base_ref_name.clone(),
        to: facts.target.to_string(),
      })
    })
    .collect();
  let lands = branch_lands(branch);
  SubjectPart {
    lands_more: more_than_row(lands.len()),
    lands,
    push: push.iter().map(|step| step.name.to_string()).collect(),
    force: !forced.is_empty(),
    own: open(name).map(|pull_request| (pull_request, start_base(pull_request, facts.target, facts.prefix, false))),
    retargets,
    cancels: branch.replaces.filter(|_| safe_push && (pushes || !land.create_pull_request)).or(reprofiles),
    kept: kept_running,
    forced,
    reviewable: true,
    whole_stack_pull_request: branch.whole_stack_pull_request,
  }
}

/// What the start of a whole stack lands and pushes (its stack branch), and what refuses it of the table and the robots
fn stack_part<'a>(facts: &LandFacts<'a>, land: &Land, stack: &StackSubject<'a>, listed: Option<&'a PullRequestsView>, decision: &mut LandDecision) -> SubjectPart<'a> {
  let root = stack.start.stack.root.as_str();
  let safe_push = land.mode != PatronusPushMode::DryRun;
  decision.blockers.extend(stack.landed.clone());
  let (kept_running, waits_for) = kept_beside(start_beside(&Start::WholeStack(stack.start), land.mode, facts.robots), land);
  // a profile the user chose replaces the Safe Push of the whole stack on its stack branch as it is: cancels it first
  let reprofiles = reprofiled(land, facts.last_profile, stack.start.last_commit);
  let start = StackStart {
    last_commit: stack.start.last_commit.filter(|_| reprofiles.is_none()),
    ..stack.start
  };
  let robot = start_refusal(&Start::WholeStack(start), land.mode, facts.robots).or(waits_for);
  // a stack branch that is no build of its commits is said first: nothing of it is reviewed or pushed as it should be
  let not_built = matches!(robot, Some(Reason::StackNotBuilt { .. }));
  let (not_built_refusal, robot) = if not_built { (robot, None) } else { (None, robot) };
  decision.blockers.extend(not_built_refusal);
  // its own robot holds the stack branch, unless the start replaces it (a Dry Run replaces none)
  let held_by = stack.held_by.filter(|_| !safe_push || (stack.replaces.is_none() && reprofiles.is_none()));
  let pushes = match stack.remote {
    None => {
      decision.waits.push(FactWait {
        fact: LandFact::Remote,
        failed: None,
      });
      false
    }
    // a stack branch only rebuilt on a newer baseline goes too, so the robot tests it on the current one, unless its own
    // robot holds it: that push would fail the robot, and the start goes without it as it did (`push::start_push`)
    Some(remote) => !remote.up_to_date || (remote.older_base && held_by.is_none()),
  };
  let forced = if pushes {
    drops(std::iter::once((Subject::whole_stack(root), stack.remote)), land, decision)
  } else {
    Vec::new()
  };
  let robot_refuses = robot.is_some();
  decision.blockers.extend(robot);
  if !robot_refuses
    && !not_built
    && stack.landed.is_none()
    && pushes
    && let Some(robot) = held_by
  {
    decision.blockers.push(Reason::StackHeld {
      root: root.to_string(),
      robot_id: robot.id.clone(),
      mode: robot.push_mode,
    });
  }
  // the whole stack's pull request is the one of its stack branch, which no retarget touches: one into a virtual branch
  // is another base for it
  let own = listed
    .and_then(|listed| listed.stack_pull_requests.get(root))
    .filter(|pull_request| pull_request.state == PullRequestState::Open)
    .map(|pull_request| (pull_request, start_base(pull_request, facts.target, facts.prefix, true)));
  SubjectPart {
    lands: stack_lands(stack),
    push: if pushes { vec![root.to_string()] } else { Vec::new() },
    force: !forced.is_empty(),
    own,
    retargets: Vec::new(),
    cancels: stack.replaces.filter(|_| safe_push && (pushes || !land.create_pull_request)).or(reprofiles),
    kept: kept_running,
    forced,
    reviewable: !not_built,
    // the whole stack lands every branch of it with its root, always more than the root's row
    lands_more: more_than_row(stack.members.len()),
    whole_stack_pull_request: None,
  }
}

/// The Safe Push of the subject running on the commit it is at (`last_commit`) that a Safe Push with a profile the user
/// chose replaces, as a restart with that profile: canceled first, its
/// confirmation `CancelsRobot` (`--cancel-running` of `bd`). Never with the profile it runs with, nor for a Dry Run, a
/// robot being canceled, a start that opens or marks a pull request, or one an approval starts
fn reprofiled<'r>(land: &Land, last: Option<&PatronusRobotProfile>, last_commit: Option<&'r PatronusRobot>) -> Option<&'r str> {
  let ProfileChoice::Id { id } = &land.profile else {
    return None;
  };
  let robot = last_commit?;
  let runs_with = last.and_then(|profile| profile.id.as_deref());
  let replaceable = land.mode == PatronusPushMode::RebaseAutosquash
    && robot.push_mode == PatronusPushMode::RebaseAutosquash
    && robot.status != PatronusRobotStatus::Canceling
    && !land.create_pull_request
    && !land.by_approval
    && runs_with != Some(id.as_str());
  replaceable.then_some(robot.id.as_str())
}

/// Of `beside`, the running Safe Pushes of other subjects that land the same commits as the start (`start_beside`): the
/// ones a Safe Push keeps running beside it once the user accepts each (`Confirmation::KeepsRobotRunning`,
/// `--keep-running` of `bd`), and the first, the reason of the robots, of a start that opens a pull request, which
/// starts no robot beside them
fn kept_beside(beside: Vec<Reason>, land: &Land) -> (Vec<Reason>, Option<Reason>) {
  if land.create_pull_request {
    return (Vec::new(), beside.into_iter().next());
  }
  (beside, None)
}

/// The remote branches of `pushed` whose push drops commits the branch lacks (someone's work): each refuses the start
/// unless the user allowed it (D12), of the tip they saw (`Land::over_remotes`), which makes it a confirmation
pub(crate) fn drops<'a>(pushed: impl Iterator<Item = (Subject, Option<RemoteBranch<'a>>)>, land: &Land, decision: &mut LandDecision) -> Vec<Confirmation> {
  let mut forced = Vec::new();
  for (subject, remote) in pushed {
    let Some(remote) = remote.filter(|remote| remote.drops > 0) else {
      continue;
    };
    let seen = land.over_remotes.as_ref().is_none_or(|tips| remote.tip.is_some_and(|tip| tips.iter().any(|it| it == tip)));
    if land.allow.allow_force && seen {
      forced.push(Confirmation::ForcePushDrops {
        branch: subject.key(),
        commits: remote.drops,
      });
    } else {
      decision.blockers.push(Reason::DropsRemote { subject, behind: remote.drops });
    }
  }
  forced
}

/// The code-owner review of a Safe Push (never a Dry Run, nor a whole stack whose stack branch is no build of its
/// commits): missing approvals refuse it unless skipped (or the start opens the pull request where they count),
/// approvals Patronus judges only at the start and a review it couldn't answer are confirmations; with whether the
/// approvals are missing
fn review_part(
  facts: &LandFacts<'_>,
  land: &Land,
  part: &SubjectPart<'_>,
  start_pull_request: Option<&PullRequest>,
  skipped: Option<ApprovalsSkip>,
  decision: &mut LandDecision,
) -> (Vec<Confirmation>, bool) {
  let mut confirmations = Vec::new();
  if land.mode == PatronusPushMode::DryRun || !part.reviewable {
    return (confirmations, false);
  }
  // GitHub didn't list the pull requests: the pull request a robot would start from, and so where the approvals count, is
  // not known
  if matches!(facts.pull_requests.head.state, FactState::Unavailable { .. }) {
    confirmations.push(Confirmation::ApprovalsJudgedAtStart);
  }
  let answer = match facts.readiness {
    None => {
      decision.waits.push(FactWait {
        fact: LandFact::Readiness,
        failed: None,
      });
      return (confirmations, false);
    }
    Some(Fact {
      state: FactState::Unavailable { reason },
      ..
    }) => {
      confirmations.push(Confirmation::ReviewUnknown { message: reason.message.clone() });
      return (confirmations, false);
    }
    Some(Fact {
      state: FactState::Fresh,
      value: Some(answer),
      ..
    }) => answer,
    // an earlier answer of other inputs, or none yet: the review of the subject as it is is not known
    Some(fact) => {
      decision.waits.push(wait(LandFact::Readiness, fact));
      return (confirmations, false);
    }
  };
  let mut missing = false;
  match review_state(Some(&answer.readiness), answer.requirement.as_ref(), facts.github, start_pull_request) {
    ReviewState::Missing { groups, .. } if land.request_review.is_some() && skipped.is_none() => {
      // a review after landing can't take the place of the approvals the change needs before it lands
      missing = true;
      decision.blockers.push(Reason::ShowNeedsApprovals {
        groups: groups.iter().map(|group| group.name.clone()).collect(),
      });
    }
    ReviewState::Missing { groups, .. } => {
      missing = true;
      if skipped.is_none() && !land.create_pull_request {
        decision.blockers.push(Reason::ApprovalsMissing {
          groups: groups.iter().map(|group| group.name.clone()).collect(),
        });
      }
    }
    ReviewState::Unknown => {
      if !confirmations.contains(&Confirmation::ApprovalsJudgedAtStart) {
        confirmations.push(Confirmation::ApprovalsJudgedAtStart);
      }
    }
    ReviewState::Unavailable { message } => confirmations.push(Confirmation::ReviewUnknown { message: message.to_string() }),
    ReviewState::Pending | ReviewState::NotRequired | ReviewState::Approved => {}
  }
  (confirmations, missing)
}

/// What a Safe Push that pushes new commits into the pull request it starts from, which someone approved, does to the
/// approvals by the rules of the target: the approvals Patronus counts dismissed refuse it, others dismissed are said,
/// rules GitHub didn't answer are a confirmation (never "keeps them"), rules not read yet a wait
fn rules_part(facts: &LandFacts<'_>, land: &Land, part: &SubjectPart<'_>, start_pull_request: Option<&PullRequest>, decision: &mut LandDecision) -> Option<Confirmation> {
  if land.mode == PatronusPushMode::DryRun || part.push.is_empty() || land.create_pull_request {
    return None;
  }
  let pull_request = start_pull_request.filter(|pull_request| pull_request.reviewers.iter().any(|reviewer| reviewer.state == ReviewerState::Approved))?;
  let number = pull_request.number;
  let counted = facts
    .readiness
    .and_then(|fact| fact.value.as_ref().filter(|_| fact.state == FactState::Fresh))
    .is_some_and(|answer| matches!(answer.readiness, ReviewReadiness::Approved { .. }));
  match dismisses_approvals(facts.rules, pull_request) {
    RulesAnswer::Keep => None,
    RulesAnswer::Dismiss if counted => {
      decision.blockers.push(Reason::DismissesApprovals {
        number,
        target: facts.target.to_string(),
      });
      None
    }
    RulesAnswer::Dismiss => Some(Confirmation::DismissesApprovals { number }),
    RulesAnswer::Unknown { .. } => Some(Confirmation::RulesUnknown { number }),
    RulesAnswer::Loading => {
      decision.waits.push(FactWait {
        fact: LandFact::Rules { number },
        failed: None,
      });
      None
    }
  }
}

/// The answer of `fact` that stands: the newest, or an earlier one after a read that failed; none while it is read for
/// the first time or again for other inputs, nor the value of the cached frame of an earlier run (`Cached`): a start
/// waits for the fresh answer as it waits while the fact loads
#[must_use]
pub const fn standing<T>(fact: &Fact<T>) -> Option<&T> {
  match fact.state {
    FactState::Fresh | FactState::Stale { reason: Some(_) } => fact.value.as_ref(),
    _ => None,
  }
}

/// A wait for `fact`, with why its read failed when it did
fn wait<T>(of: LandFact, fact: &Fact<T>) -> FactWait {
  FactWait {
    fact: of,
    failed: match &fact.state {
      FactState::Unavailable { reason } => Some(reason.clone()),
      _ => None,
    },
  }
}
