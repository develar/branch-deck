//! What Rust derives of the branch table for the page and for `bd`, so both read one rule (docs/design/git-operations.md,
//! "Session facts"): the Patronus section, which robot is of each branch and what the robots land, landed and hold of
//! the branches as they are now (`repository_model::patronus_view`). The session of a repository derives it and sends
//! it to its windows as a part of its view (`domain_types::session::PatronusPart`); the page reads it by branch.

use crate::commit::Commit;
use crate::landing::{LandingFootprints, LandingRefusal, Subject};
use crate::reason::Reason;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The commits of a branch a running robot's commit has (`BranchSpan`): ids of the checked-out branch, newest first,
/// and those of them it has in an earlier version
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct Carried {
  pub commits: Vec<String>,
  pub amended: Vec<String>,
}

/// A robot of another branch, or of the whole stack of a root, and what it does to a branch
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct RobotOf {
  /// The branch the robot ran on; the root for the robot of the whole stack
  pub branch: String,
  pub robot_id: String,
  /// The robot of the whole stack of the root `branch`
  pub whole_stack: bool,
}

impl RobotOf {
  /// What the robot ran on, as `Subject::robot_of` built it: the wire keeps the flag, the code the enum
  pub fn subject(&self) -> Subject {
    if self.whole_stack {
      Subject::WholeStack { root: self.branch.clone() }
    } else {
      Subject::Branch { name: self.branch.clone() }
    }
  }
}

/// What a merged robot landed of a branch: the robot that left the fewest commits after it, of equals the first merge
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct LandedByView {
  pub by: RobotOf,
  /// The robot ran on this branch itself
  pub own: bool,
  /// The commits of the branch it landed, original ids, newest first
  pub landed: Vec<String>,
  /// The commits added after them, original ids, newest first: the work left; empty when all of it landed
  pub after: Vec<String>,
}

impl LandedByView {
  /// It knows the branch whose commits are now `commits` (original ids): each of them one it landed or names after it.
  /// A view derived for another table (stale while the view of this one is derived) doesn't when the branch changed
  /// since: a new commit, or new ids of the same changes (a reword, a squash or a move of an older commit rewrites the
  /// commits above it, an update its copies): what it says of the branch is of other commits
  #[must_use]
  pub fn knows(&self, commits: &[Commit]) -> bool {
    commits.iter().all(|commit| self.landed.contains(&commit.id) || self.after.contains(&commit.id))
  }

  /// It landed all of the branch whose commits are now `commits`: every commit of the branch one it landed (`left_of`
  /// is empty), the commits it named after it that the branch no longer has included
  #[must_use]
  pub fn is_whole_of(&self, commits: &[Commit]) -> bool {
    self.left_of(commits).is_empty()
  }

  /// The commits of the branch whose commits are now `commits` that it did not land, newest first: `after` as it names
  /// them, of those the branch still has
  #[must_use]
  pub fn left_of(&self, commits: &[Commit]) -> Vec<String> {
    commits.iter().filter(|commit| !self.landed.contains(&commit.id)).map(|commit| commit.id.clone()).collect()
  }
}

/// A running robot of a branch built on this one, or of its whole stack, whose commit has commits of it: it lands them
/// with it
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct SpanView {
  pub by: RobotOf,
  /// The commits of this branch the robot's commit has, as its content told; null when only the stack as it is now
  /// tells (its commit is not in the repository)
  pub carried: Option<Carried>,
  /// Who started the robot when it is not the user (`PatronusRobot::started_by`): the words of the hold name them
  #[serde(default)]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub started_by: Option<String>,
}

/// Why a push of a branch won't land
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum HoldKind {
  /// A merged Safe Push landed all of it: nothing a push sends lands
  Landed,
  /// Its own Safe Push runs: a push moves the branch the robot took its commit from
  Own,
  /// A running Safe Push of a branch built on it, or of its whole stack, lands its commits
  Span,
}

/// The hold of a branch: what refuses its push
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct HoldView {
  pub kind: HoldKind,
  pub by: RobotOf,
  /// `span`: the commits the robot lands, as its content told
  pub carried: Option<Carried>,
  /// Who started the robot when it is not the user (`PatronusRobot::started_by`): the words of the hold name them
  #[serde(default)]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub started_by: Option<String>,
}

/// What the hold of a branch means for a fix of a conflict that changes it (`domain_policy::holds::fix_hold`,
/// openspec/specs/branch/conflict-fix/spec.md): the fix is local and never disturbs the robot, which lands the remote copy
/// it took, so no hold disables it; the hold says whether waiting fixes the conflict instead
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum FixHold {
  /// A running Safe Push lands the branch: once it merges and the project updates, the conflict is gone without a
  /// rewrite; the fix now lands the rest of the conflicting branch sooner, the moved commits in a robot after it
  Lands { by: RobotOf },
  /// The running Safe Push that lands the branch will fail (a required check failed): waiting lands nothing, the fix
  /// is the way, the robot's restart or cancel beside it
  Failing { by: RobotOf },
  /// A merged Safe Push landed all of the branch: Update Project brings it, after which the conflict is gone
  Landed { by: RobotOf },
}

/// What the Safe Push of a branch needs before it starts (`trial_check::landing_gate::landing_needs`): the refusals its
/// start would get from the landing gate, a name or a change of a use that a branch outside what it lands adds. A fact
/// of the session computed after a sync (`PatronusPart::landing_needs` says how it stands): unknown until then, never
/// an empty list it did not compute
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "state", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum LandingNeeds {
  #[default]
  Unknown,
  /// Empty: the start lands what its build needs
  Known { refusals: Vec<LandingRefusal> },
}

/// The Patronus facts of one branch; a branch with none is not listed
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct BranchPatronus {
  /// The robot of the branch (`domain_policy::robot_match`: started on it, or of a temporary ref at its local or remote
  /// tip), by id: the robot of its row
  pub robot_id: Option<String>,
  /// Only Rust's, never on the wire to the page (its patches, the mirror of the IDE): the view may be of another table,
  /// stale while the view of this one is derived; Rust reads it against the table as it is, and the page reads what Rust
  /// decides of that (`landedStates`, `NextStepView::hold`). The frame of a session keeps it beside the view
  /// (`warm_start::KeptPatronus`)
  #[serde(skip)]
  pub landed_by: Option<LandedByView>,
  pub span: Option<SpanView>,
  /// The nearest ancestor whose robot runs, or that a running robot of a side branch lands: a Safe Push of the branch
  /// would land its commits a second time
  pub landing_ancestor: Option<RobotOf>,
  /// What its Safe Push needs of a branch outside what it lands; a missing declaration names the running Safe Push of
  /// the branch that adds the name (`landingIn`)
  pub landing_needs: LandingNeeds,
  /// What the rules decide of the branch over these facts
  pub landing: BranchLanding,
}

/// What the rules decide of a branch over its Patronus facts (`domain_policy::holds`, `domain_policy::land`)
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct BranchLanding {
  /// What refuses its push (`holds::branch_hold`), as the view decided it. Only Rust's, never on the wire, as
  /// `BranchPatronus::landed_by`: Rust reads it against the branch as it is (`derive::hold_now`), the page the hold of
  /// the branch as it is now (`NextStepView::hold`)
  #[serde(skip)]
  pub hold: Option<HoldView>,
  /// Why a Safe Push can't start (`land::start_refusal`): a block, a robot on the last commit
  pub start: Option<Reason>,
  /// The first running Safe Push of another subject that lands the same commits (`land::start_beside`): a Safe Push
  /// starts beside it once the user keeps it running (`Confirmation::KeepsRobotRunning`); a push into the target or a
  /// merge on GitHub waits for it
  #[serde(default)]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub beside: Option<Reason>,
  /// Why a Dry Run can't start: a robot on the last commit, else the hold of the push it makes
  pub dry_run: Option<Reason>,
  /// The running robot a Safe Push start replaces, by id: its own, on an older commit, which the push cancels first
  pub replaces: Option<String>,
}

/// The Patronus facts of the whole stack of a root; a stack with none is not listed
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct StackPatronus {
  /// The robot of the whole stack, by id: started on its stack branch, or of a temporary ref at its tip
  pub robot_id: Option<String>,
  /// The first branch of the stack whose robot runs and pushes: it lands a part of the stack
  pub landing_member: Option<RobotOf>,
  /// What the rules decide of the whole stack over these facts
  pub landing: StackLanding,
}

/// What the rules decide of the whole stack of a root over its Patronus facts
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct StackLanding {
  /// What refuses the push of its stack branch (`holds::stack_branch_hold`) as the view decided it: a parked member,
  /// every branch landed, its own robot, a stack branch the sync did not build. Only Rust's, never on the wire, as
  /// `BranchPatronus::landed_by`: every push and step decides it again of the table as it is (`derive::stack_hold_now`)
  #[serde(skip)]
  pub hold: Option<Reason>,
  /// Why a Safe Push of the whole stack can't start (`land::start_refusal`)
  pub start: Option<Reason>,
  /// The first running Safe Push of a branch of it (`land::start_beside`), which a Safe Push starts beside once the user
  /// keeps it running
  #[serde(default)]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub beside: Option<Reason>,
  pub dry_run: Option<Reason>,
  /// The running robot of the whole stack a Safe Push start replaces, by id: on an older commit of its stack branch
  pub replaces: Option<String>,
  /// What its Safe Push lands now (`domain_policy::stack::whole_stack_rest`): every branch of it, less those merged Safe
  /// Pushes landed whole. Only Rust's, never on the wire, as `BranchPatronus::landed_by`: the page reads the rest of the
  /// table as it is (`NextStepView::rest`)
  #[serde(skip)]
  pub rest: WholeStackRest,
}

/// What the Safe Push of a whole stack lands: every branch of it, less those merged Safe Pushes of pieces of it, or of
/// the whole stack, landed whole: its stack branch still carries their commits (Patronus finds them in the target and
/// lands the rest), so its start names, counts and says only the rest
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct WholeStackRest {
  /// The branches left, as a sentence names them: the main line of the root first, then the side branches, which only
  /// the whole stack lands
  pub members: Vec<String>,
  /// Their commits: of the stack branch while none landed, else of each branch, of one landed with commits after it
  /// those only
  pub commit_count: u32,
  /// The branches landed whole, in the same order; empty while none did
  pub landed: Vec<String>,
  /// What landed them, each robot once, in the order of the branches
  pub by: Vec<RobotOf>,
  /// The robot of the whole stack itself landed every branch of it: nothing is left, and a rebuild gives new hashes,
  /// not new work
  pub by_own_robot: bool,
}

/// What a restart of a robot does (`holds::restart_action`): Patronus restarts it on the newest commit of its remote
/// branch, or a push sends the branch first, so the robot tests it as it is
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum RestartAction {
  Restart,
  PushAndRestart,
}

/// The restart a robot offers, with why it can't start now (`land::restart_refusal`)
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct RobotRestart {
  pub action: RestartAction,
  pub refusal: Option<Reason>,
}

/// A branch a merged robot landed, whichever robot the branch's `landedBy` names (`closeLandedPullRequests`)
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct RobotLandedBranch {
  pub branch: String,
  pub own: bool,
  pub after: Vec<String>,
}

/// What the robots land, landed and hold of the branches as they are now
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct PatronusView {
  pub branches: BTreeMap<String, BranchPatronus>,
  pub stacks: BTreeMap<String, StackPatronus>,
  /// By merged robot id, every branch it landed, root first. Only Rust's, never on the wire, as
  /// `BranchPatronus::landed_by`: the news of a merge names what it landed of the table as it is
  /// (`NewsEvent::RobotMerged::landed`)
  #[serde(skip)]
  pub landed_by_robot: BTreeMap<String, Vec<RobotLandedBranch>>,
  /// By robot id, the restart a robot of the user offers; a robot without one is not listed
  pub restarts: BTreeMap<String, RobotRestart>,
  /// What the changes of each branch touch where it lands, as the landing needs found it with them
  /// (`FoundNeeds::footprints`): the price of the landing plan. Only Rust's, never on the wire, as `landed_by_robot`
  #[serde(skip)]
  pub footprints: LandingFootprints,
}

#[cfg(test)]
#[path = "repository_view_test.rs"]
mod repository_view_test;
