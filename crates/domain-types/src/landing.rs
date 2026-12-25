//! What refuses a Safe Push or a Dry Run before anything is pushed, as the landing gate (`trial_check::landing_gate`)
//! builds it for `brd safe-push`, the start of the app and the landing needs of the repository view: typed, so the CLI
//! and the app each name it in their own words, and each refusal carries the fix the user can run (`LandingFix`). And a
//! start of a robot as the contract's `Land` intent names it, with what `domain_policy::land::decide` answers of it
//! (`LandDecision`: blockers, confirmations, waits and effects), one decision of `brd safe-push` and of the app. What
//! landed a subject (`Landed`, `domain_policy::landed::landed_state`), the pull requests a landing closes
//! (`LandedPullRequest`) and what landed them (`LandingKey`, `LandedWith`).

use crate::conflict::RegenerateFile;
use crate::error::ApiError;
use crate::patronus::{LandingAllowances, PatronusProfile, PatronusPushMode, PatronusRobot};
use crate::pull_request::{ArmScope, MergeMethod, PullRequestReviewEvent};
use crate::reason::Reason;
use crate::repository_view::RobotOf;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::ops::{Deref, DerefMut};

/// The owned subject of a landing, the one shape of "a branch, or the whole stack of a root" (`brd safe-push`, the
/// landing gate, the robot of the repository view): a branch with what it is built on, or the whole stack of a root.
/// Struct variants, as an internally tagged enum can't serialize a newtype variant of a string; on the wire
/// `{"kind":"branch","name":…}` and `{"kind":"wholeStack","root":…}` (`landing_test.rs`)
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Subject {
  /// The branch and the branches it is built on: one chain, one robot
  Branch { name: String },
  /// Every branch of the stack of this root, which may fork: the robot of the whole stack
  WholeStack { root: String },
}

impl Subject {
  /// The branch `name` with the branches it is built on
  pub fn branch(name: &str) -> Self {
    Self::Branch { name: name.to_string() }
  }

  /// The whole stack of `root`
  pub fn whole_stack(root: &str) -> Self {
    Self::WholeStack { root: root.to_string() }
  }

  /// The branch it names: the branch, or the root of the whole stack
  pub fn name(&self) -> &str {
    match self {
      Self::Branch { name } => name,
      Self::WholeStack { root } => root,
    }
  }

  /// The key of the subject in the view: the branch, `stack:<root>` the whole stack (`session::stack_readiness_key`)
  pub fn key(&self) -> String {
    match self {
      Self::Branch { name } => name.clone(),
      Self::WholeStack { root } => crate::session::stack_readiness_key(root),
    }
  }

  /// The whole stack of a root, not one branch
  pub const fn is_whole_stack(&self) -> bool {
    matches!(self, Self::WholeStack { .. })
  }

  /// The branch `name` itself, not the whole stack of it: the robot of this subject is the branch's own
  pub fn is_branch(&self, name: &str) -> bool {
    matches!(self, Self::Branch { name: own } if own == name)
  }

  /// "auth", or "the whole auth stack": the subject as a sentence names it, the one wording of `bd` and the app's errors
  pub fn words(&self) -> String {
    match self {
      Self::Branch { name } => name.clone(),
      Self::WholeStack { root } => format!("the whole {root} stack"),
    }
  }

  /// What `robot` tests: the whole stack of its stack branch, else its branch; none of a temporary ref (the IDE, the
  /// CLI), which no subject is
  pub fn of_robot(robot: &PatronusRobot) -> Option<Self> {
    match (&robot.stack_root, &robot.branch_name) {
      (Some(root), _) => Some(Self::whole_stack(root)),
      (None, Some(name)) => Some(Self::branch(name)),
      (None, None) => None,
    }
  }

  /// The robot `robot_id` that ran on this subject, as the repository view names it
  pub fn robot_of(&self, robot_id: &str) -> RobotOf {
    RobotOf {
      branch: self.name().to_string(),
      robot_id: robot_id.to_string(),
      whole_stack: self.is_whole_stack(),
    }
  }
}

/// A commit ahead of the baseline, as `StackIndependence` and the refusals of the landing gate name it
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct StackCommit {
  pub id: String,
  /// The subject without its prefix; an autosquash marker stays
  pub subject: String,
  /// The branch the commit is in
  pub branch: String,
}

/// Why a start is refused
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum LandingRefusal {
  /// A commit of `branch` removes or changes a declaration, or adds one again, that the tree it lands still uses; the
  /// commit outside it that removes the use proves it
  DanglingReference {
    branch: String,
    reference: ReferenceKind,
    identifier: String,
    /// Where the use is
    file: String,
    line: u32,
    removed_by: StackCommit,
    fixed_by: StackCommit,
    /// How the commit that changes the use gets into what lands
    fix: LandingFix,
    /// The running Safe Push that lands the branch of `fixed_by` (`MissingDeclaration::landing_in`)
    #[serde(default)]
    landing_in: Option<RobotOf>,
  },
  /// A commit of `branch` uses a name that a commit outside what lands adds
  MissingDeclaration {
    branch: String,
    identifier: String,
    /// Where the use is
    file: String,
    line: u32,
    used_by: StackCommit,
    declared_by: StackCommit,
    fix: LandingFix,
    /// The running Safe Push that lands the branch of `declared_by` (its own, of a branch built on it, of its whole
    /// stack): the commit it tests lacks this start's commits, so a start beside it fails all the same; the repository
    /// view says it, a start does not ask it
    #[serde(default)]
    landing_in: Option<RobotOf>,
  },
  /// A commit of `branch` removes the import or the private declaration of a name that its file still uses in the tree
  /// that lands (`trial_check::lost_bindings`): git merged the commit cleanly onto a parent that uses the name, and the
  /// build fails. No commit outside fixes it: the commit itself must keep the binding
  LostBinding {
    branch: String,
    identifier: String,
    binding: BindingKind,
    /// Where the use is, in the tree that lands
    file: String,
    line: u32,
    removed_by: StackCommit,
  },
  /// The user declared that `needs` lands before `branch` (`brd need`, `refs/branch-deck/needs`), and it is not in
  /// master yet: a start now lands them out of the order the user asked for. No commit proves it and no build fails;
  /// the declaration alone refuses the start
  UnlandedNeed {
    branch: String,
    /// What lands before it, as it was declared: a branch of this repository, or `<companion>:<branch>`
    needs: String,
    state: NeedState,
    /// The branch of the stack whose need this is, when `branch` only inherits it (it is built on that branch, so
    /// they land in one robot); `None` for a need of its own
    #[serde(default)]
    inherited_from: Option<String>,
    /// `Unstack` for an inherited need; `None` when nothing but the landing of `needs` helps
    #[serde(default)]
    fix: Option<LandingFix>,
    /// The running Safe Push that lands `needs` already (`MissingDeclaration::landing_in`)
    #[serde(default)]
    landing_in: Option<RobotOf>,
  },
}

/// The branch a declared need names, as the repository that holds it (or a companion of it) left it; `Integrated` is
/// none of them: a sync drops such a need, so it never refuses a start
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum NeedState {
  /// The branch is there, with commits ahead of the baseline
  Active,
  /// The branch is unapplied: it cannot land at all until it is reapplied
  Unapplied,
  /// No branch of that name is there, and no archived one either
  Missing,
  /// The need names a branch of a companion that cannot be read: its path is gone, or it is no git repository
  CompanionUnreadable { companion: String, reason: String },
}

/// What bound the name of a lost binding before the commit removed it
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum BindingKind {
  Import,
  /// A `private` declaration of the file
  Declaration,
}

/// What a branch does to the declaration of a dangling reference
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum ReferenceKind {
  Removed,
  Changed,
  Duplicate,
}

/// How the user gets the missing declaration, or the change of a dangling use, into what lands
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum LandingFix {
  /// Stack `branch`, the root of what lands, on `onto`, the branch of the commit it needs: the start lands it too
  Restack { branch: String, onto: String },
  /// Group the commit it needs, an unassigned one, into `into`, the branch that needs it: no branch lands it otherwise.
  /// The only move a fix offers: a commit of a branch stays in its branch
  MoveCommit { commit: StackCommit, into: String },
  /// Unstack `branch` from `from`, the branch whose declared need it inherits: it lands alone then, without the branch
  /// that is not allowed to land yet
  Unstack { branch: String, from: String },
  /// Start `subject` instead: the branch of the commit it needs is built on what lands, so a restack would close a
  /// cycle; the Safe Push of that branch (when it is built on the branch that needs it) or of the whole stack lands both
  Start { subject: Subject },
}

impl LandingFix {
  /// How what lands from `root` gets `needed`, a commit `into` needs: the group of an unassigned commit into `into`; the
  /// start of `cycle` when the branch of `needed` is built on what lands (`cycle_start`); else a restack of the root
  /// onto the branch of `needed`
  #[must_use]
  pub fn for_need(needed: &StackCommit, into: &str, root: &str, cycle: Option<Subject>) -> Self {
    if needed.branch.is_empty() {
      Self::MoveCommit {
        commit: needed.clone(),
        into: into.to_string(),
      }
    } else if let Some(subject) = cycle {
      Self::Start { subject }
    } else {
      Self::Restack {
        branch: root.to_string(),
        onto: needed.branch.clone(),
      }
    }
  }

  /// The start that lands both when `onto`, the branch a start of `lands` (root first, the branch itself last) needs, is
  /// built on what lands (`onto_ancestors`: the branches it is built on): its own Safe Push when it is built on the
  /// branch itself, else the whole stack of the root; none when it isn't built on what lands
  #[must_use]
  pub fn cycle_start(onto: &str, onto_ancestors: &[&str], lands: &[&str]) -> Option<Subject> {
    if onto.is_empty() || !onto_ancestors.iter().any(|ancestor| lands.contains(ancestor)) {
      return None;
    }
    let (Some(root), Some(last)) = (lands.first(), lands.last()) else {
      return None;
    };
    Some(if onto_ancestors.contains(last) {
      Subject::branch(onto)
    } else {
      Subject::whole_stack(root)
    })
  }
}

/// An edge of the landing plan (`domain_policy::landing_edges`, openspec/specs/branch/landing-plan/spec.md): what lands
/// from `from` needs `needed` in master first. The refusals of one pair merge into it, their names its evidence
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct LandingEdge {
  /// The branch whose landing waits: the root of what lands (of a branch of a stack its root, the edge lifted to it);
  /// of a cycle the branch whose own start it refuses, as the whole stack meets it
  pub from: String,
  /// The branch it needs: of the commit that adds the name or changes the use, or the one the user declared
  /// (`<companion>:<branch>` of a companion); of an unassigned commit the commit's id
  pub needed: String,
  pub kind: EdgeKind,
  pub state: EdgeState,
  /// The names the build needs of it, sorted, each once; none of a declared need
  pub names: Vec<String>,
  /// The files of their uses, each once, in the order of the refusals
  pub files: Vec<String>,
  /// How many refusals merged into it
  pub refusals: u32,
  /// The branches whose start it refuses, in the order they were given
  pub refuses: Vec<String>,
  /// What clears it: the fix of its first refusal of `from` (a restack of the root onto `needed`, the unstack of an
  /// inherited declared need, the group of an unassigned commit, the start of a cycle); none of a declared need of its
  /// own, which only the landing of `needed` clears
  pub fix: Option<LandingFix>,
  /// What the user does of it, the first the primary, in the order every surface shows them (the slot of the row, its
  /// "⋯", the Safe Push popover): one builder (`domain_policy::actions::edge_actions`); none while it waits
  #[serde(default)]
  pub actions: Vec<EdgeAction>,
}

/// An action of an edge of the landing plan (`domain_policy::actions::edge_actions`): of a need that nothing lands,
/// landing both in one robot or the one it needs first; of a failed robot of it its restart; of an unassigned commit
/// its group; of a cycle the start that lands both
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum EdgeAction {
  /// Land Together: `branch`, the root of what waits, stacked on `onto`, the branch it needs (`RewriteIntent::Restack`
  /// with the refusal it fixes): one robot lands both; `forks` the stack they make forks, so its whole stack lands them
  /// ("Land Together · Safe Push Whole Stack")
  LandTogether { branch: String, onto: String, forks: bool },
  /// Land acp-load-replay First: the Safe Push of `branch`, the branch it needs, before this one
  LandFirst { branch: String },
  /// Restart acp-load-replay: the failed robot of the branch it needs, first
  Restart { robot: RobotOf },
  /// Group 1a2b3c4d into claude-folds: the unassigned commit it needs into the branch that needs it
  Group { commit: String, into: String },
  /// Unstack `branch` from `from`, whose declared need it inherits: it lands alone then
  Unstack { branch: String, from: String },
  /// The Safe Push of `subject`, which lands both: the branch built on both, or the whole stack
  Start { subject: Subject },
}

/// What kind of need an edge is
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum EdgeKind {
  /// The build of what lands needs a name of it (a missing declaration, a dangling reference): the only kind that may
  /// land in one robot with it
  Build,
  /// The user declared that it lands first (`brd need`): never in one robot with it, as the need is what keeps them apart
  Declared,
  /// A declared need of a branch of a companion repository, whose robots are its own
  Companion,
}

/// Where the branch an edge needs stands, which decides what the user does
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum EdgeState {
  /// It is landing in `robot` (`LandingRefusal::landing_in`): the start waits for it, as a start beside it fails
  Waits { robot: RobotOf },
  /// Its own robot `robot` failed: its restart comes first, never a start in one robot with a failing piece
  NeededFailed { robot: RobotOf },
  /// It is there and nothing lands it: the fix of the edge, or its landing first
  Open,
  /// The commit it needs is in no branch: its group into the branch that needs it is the only move (`LandingFix::MoveCommit`)
  Unassigned,
  /// It is built on what lands: the start of the branch built on both or of the whole stack lands both
  /// (`LandingFix::Start`), never a move
  Cycle,
}

/// The landing needs of the branches of a table as one check of all of them found them (`trial_check::landing_gate::
/// landing_needs`): the refusals of the start of each branch, a branch not listed needs nothing; and what the changes of
/// each touch where it lands (`footprints`), the price of landing two of them in one robot. Derefs to the refusals
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FoundNeeds {
  pub refusals: BTreeMap<String, Vec<LandingRefusal>>,
  #[serde(default)]
  pub footprints: LandingFootprints,
}

impl FoundNeeds {
  #[must_use]
  pub const fn new() -> Self {
    Self {
      refusals: BTreeMap::new(),
      footprints: LandingFootprints {
        checks_unknown: None,
        owners_unknown: None,
        branches: BTreeMap::new(),
      },
    }
  }
}

impl Deref for FoundNeeds {
  type Target = BTreeMap<String, Vec<LandingRefusal>>;

  fn deref(&self) -> &Self::Target {
    &self.refusals
  }
}

impl DerefMut for FoundNeeds {
  fn deref_mut(&mut self) -> &mut Self::Target {
    &mut self.refusals
  }
}

impl From<BTreeMap<String, Vec<LandingRefusal>>> for FoundNeeds {
  fn from(refusals: BTreeMap<String, Vec<LandingRefusal>>) -> Self {
    Self {
      refusals,
      footprints: LandingFootprints::default(),
    }
  }
}

impl<const N: usize> From<[(String, Vec<LandingRefusal>); N]> for FoundNeeds {
  fn from(refusals: [(String, Vec<LandingRefusal>); N]) -> Self {
    BTreeMap::from(refusals).into()
  }
}

impl FromIterator<(String, Vec<LandingRefusal>)> for FoundNeeds {
  fn from_iter<I: IntoIterator<Item = (String, Vec<LandingRefusal>)>>(refusals: I) -> Self {
    refusals.into_iter().collect::<BTreeMap<_, _>>().into()
  }
}

/// What the changes of each branch touch where it lands (`trial_check::footprint`, docs/design/git-operations.md,
/// "Landing footprint"): the required checks of Patronus its paths start and the code owners of its paths, as the tree of
/// the baseline has them. A check runs once a path of what lands starts it, so the checks of a robot that lands two
/// branches are the union of theirs, and so are the owners. Fails open: what can't be read is unknown, with the reason
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LandingFootprints {
  /// Why the checks are unknown: no `.patronus/config.yaml`, or one whose `checks` do not parse; none when known
  #[serde(default)]
  pub checks_unknown: Option<String>,
  /// Why the code owners are unknown: the `OWNERSHIP` files could not be read; none when known
  #[serde(default)]
  pub owners_unknown: Option<String>,
  /// By branch, of the branches with commits
  pub branches: BTreeMap<String, BranchFootprint>,
}

/// What the changes of one branch touch where it lands
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchFootprint {
  /// The names of the required checks its changes start, in the order of the file
  pub checks: Vec<String>,
  /// The code owners of its paths, sorted, each once
  pub owners: Vec<String>,
}

impl LandingRefusal {
  /// The commit outside what lands that the start needs: the one that adds the name, or that changes the dangling use;
  /// none for a declared need, which no commit proves
  pub const fn needed(&self) -> Option<&StackCommit> {
    match self {
      Self::DanglingReference { fixed_by, .. } => Some(fixed_by),
      Self::MissingDeclaration { declared_by, .. } => Some(declared_by),
      Self::LostBinding { .. } | Self::UnlandedNeed { .. } => None,
    }
  }

  /// The branch whose start it refuses
  pub fn branch(&self) -> &str {
    match self {
      Self::DanglingReference { branch, .. } | Self::MissingDeclaration { branch, .. } | Self::LostBinding { branch, .. } | Self::UnlandedNeed { branch, .. } => branch,
    }
  }

  /// How the user gets what the start needs into it; none for a need of its own, which only its landing clears
  pub const fn fix(&self) -> Option<&LandingFix> {
    match self {
      Self::DanglingReference { fix, .. } | Self::MissingDeclaration { fix, .. } => Some(fix),
      Self::UnlandedNeed { fix, .. } => fix.as_ref(),
      Self::LostBinding { .. } => None,
    }
  }

  /// Every branch it names: the one whose start it refuses, the branches of the commits it names (an unassigned commit
  /// names none), those of its fix and the branch a declared need names or inherits it from
  pub fn named_branches(&self) -> Vec<&str> {
    let mut names = vec![self.branch()];
    match self {
      Self::DanglingReference { removed_by, fixed_by, .. } => names.extend([removed_by.branch.as_str(), fixed_by.branch.as_str()]),
      Self::MissingDeclaration { used_by, declared_by, .. } => names.extend([used_by.branch.as_str(), declared_by.branch.as_str()]),
      Self::LostBinding { removed_by, .. } => names.push(removed_by.branch.as_str()),
      Self::UnlandedNeed { needs, inherited_from, .. } => names.extend(std::iter::once(needs.as_str()).chain(inherited_from.as_deref())),
    }
    match self.fix() {
      Some(LandingFix::Restack { branch, onto }) => names.extend([branch.as_str(), onto.as_str()]),
      Some(LandingFix::MoveCommit { commit, into }) => names.extend([commit.branch.as_str(), into.as_str()]),
      Some(LandingFix::Unstack { branch, from }) => names.extend([branch.as_str(), from.as_str()]),
      Some(LandingFix::Start { subject }) => names.push(subject.name()),
      None => {}
    }
    names.retain(|name| !name.is_empty());
    names.sort_unstable();
    names.dedup();
    names
  }

  /// It refuses the same as `other`: the same need, with the same commits and fix, whatever running Safe Push either
  /// names (`landing_in`, which a robot that starts or ends changes, not the need)
  #[must_use]
  pub fn same_need(&self, other: &Self) -> bool {
    self.without_landing_in() == other.without_landing_in()
  }

  /// Itself without the running Safe Push it names
  fn without_landing_in(&self) -> Self {
    let mut need = self.clone();
    match &mut need {
      Self::DanglingReference { landing_in, .. } | Self::MissingDeclaration { landing_in, .. } | Self::UnlandedNeed { landing_in, .. } => *landing_in = None,
      Self::LostBinding { .. } => {}
    }
    need
  }

  /// The running Safe Push that lands the branch the start needs, as the view named it (`name_landing_robots`)
  pub const fn landing_in(&self) -> Option<&RobotOf> {
    match self {
      Self::DanglingReference { landing_in, .. } | Self::MissingDeclaration { landing_in, .. } | Self::UnlandedNeed { landing_in, .. } => landing_in.as_ref(),
      Self::LostBinding { .. } => None,
    }
  }

  /// In a sentence: what breaks the build of what lands
  pub fn reason(&self) -> String {
    let named = |commit: &StackCommit| {
      if commit.branch.is_empty() {
        format!("\"{}\" (unassigned)", commit.subject)
      } else {
        format!("\"{}\" of {}", commit.subject, commit.branch)
      }
    };
    match self {
      Self::DanglingReference {
        identifier,
        file,
        removed_by,
        fixed_by,
        reference,
        landing_in,
        ..
      } => {
        let change = match reference {
          ReferenceKind::Removed => "removes",
          ReferenceKind::Changed => "changes",
          ReferenceKind::Duplicate => "declares again",
        };
        let landing = landing_words(&fixed_by.branch, landing_in.as_ref());
        format!(
          "{} {change} {identifier}, which {file} still uses; {} changes that use{landing}",
          named(removed_by),
          named(fixed_by)
        )
      }
      Self::MissingDeclaration {
        identifier,
        file,
        used_by,
        declared_by,
        landing_in,
        ..
      } => {
        let landing = landing_words(&declared_by.branch, landing_in.as_ref());
        format!("{} uses {identifier} in {file}, which {} adds{landing}", named(used_by), named(declared_by))
      }
      Self::LostBinding {
        identifier,
        binding,
        file,
        line,
        removed_by,
        ..
      } => {
        let binding = match binding {
          BindingKind::Import => "the import of",
          BindingKind::Declaration => "the declaration of",
        };
        format!("{} removes {binding} {identifier}, which {file}:{line} still uses", named(removed_by))
      }
      Self::UnlandedNeed {
        branch,
        needs,
        state,
        inherited_from,
        landing_in,
        ..
      } => {
        let state = match state {
          NeedState::Active => String::new(),
          NeedState::Unapplied => ", and it is unapplied".to_string(),
          NeedState::Missing => ", and no branch of that name is here".to_string(),
          NeedState::CompanionUnreadable { companion, reason } => format!(", and the companion {companion} is not readable: {reason}"),
        };
        let owner = inherited_from.as_deref().unwrap_or(branch);
        let inherited = inherited_from
          .as_ref()
          .map_or_default(|parent| format!("; {branch} is built on {parent}, so they land in one robot"));
        let landing = landing_words(needs, landing_in.as_ref());
        format!("you declared that {needs} lands before {owner}{state}{inherited}{landing}")
      }
    }
  }
}

/// "; util is landing in its Safe Push, which tests it without this start": the running Safe Push of `branch`, the branch
/// a start needs (`LandingRefusal::landing_in`); empty without one
fn landing_words(branch: &str, landing_in: Option<&RobotOf>) -> String {
  landing_in.map_or_default(|robot| {
    let subject = robot.subject();
    let of = if subject.is_branch(branch) {
      "its Safe Push".to_string()
    } else {
      format!("the Safe Push of {}", subject.words())
    };
    format!("; {branch} is landing in {of}, which tests it without this start")
  })
}

/// The merge profile a start asks for
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ProfileChoice {
  /// The profile of the last robot of the subject while the target offers it for the mode, else the default checks
  #[default]
  Default,
  /// A profile the target offers for the mode
  Id { id: String },
  /// The default checks of the target
  None,
}

/// A start of a robot on a subject (the contract's `Land`; docs/design/rust-domain-authority.md, "Контракты")
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct Land {
  pub subject: Subject,
  /// A Safe Push (`RebaseAutosquash`) or a Dry Run
  pub mode: PatronusPushMode,
  pub profile: ProfileChoice,
  /// Start although the code owners haven't approved (`--without-approvals`, the app's Safe Push without review)
  #[serde(default)]
  pub without_approvals: bool,
  /// Push and open the pull request of the subject (or take the open one) instead of a start, where the code owners
  /// approve (`brd safe-push --create-pull-request`)
  #[serde(default)]
  pub create_pull_request: bool,
  #[serde(default)]
  pub allow: LandingAllowances,
  /// The refusals of the landing gate the user started anyway (Start Anyway of the app): `allow` lifts these only, so a
  /// refusal of newer landing needs the user didn't see refuses the start, which asks again; `None`: `allow` lifts every
  /// refusal of its kinds (the flags of `brd safe-push`)
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub anyway: Option<Vec<LandingRefusal>>,
  /// The tips of the remote branches whose commits the user saw and chose to replace (Replace and Safe Push of the app):
  /// `allow_force` lifts the drop of these only, so a remote that moved since refuses the start, which shows its commits;
  /// `None`: it lifts every one (`brd safe-push --force`)
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub over_remotes: Option<Vec<String>>,
  /// A shown review of the branch (`brd safe-push --request-review`, docs/design/landing.md, "Show: a review after
  /// landing"): its draft is opened before the start, and its reviewers are asked once the robot merged
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub request_review: Option<ShowRequest>,
  /// Safe Push When Approved: instead of the start, the work is pushed, the pull request of the subject opened (or the
  /// open one taken) and marked with `scope`, so the app starts the Safe Push once a new approval of its head arrives
  /// (`domain_policy::armed`); approved already, it starts now
  #[serde(default, skip_serializing_if = "Option::is_none")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub when_approved: Option<ArmScope>,
  /// The start of an armed Safe Push by the approval of its pull request (`operations::armed`): it lands the pull
  /// request as it was approved, so no push of a remote branch that is on an older baseline (a push dismisses the
  /// approval, and the robot rebases anyway)
  #[serde(default, skip_serializing_if = "std::ops::Not::not")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub by_approval: bool,
}

/// The shown review a Safe Push opens (`Land::request_review`)
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct ShowRequest {
  /// The GitHub logins asked once the branch landed: `--reviewer`, else one available member of each owner group of
  /// the changed paths (`domain_policy::shown::show_candidates`); none refuses the start (`Reason::NoReviewer`)
  pub reviewers: Vec<String>,
}

/// Why the approvals don't hold a Safe Push back (`domain_policy::review::skips_approvals`)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum ApprovalsSkip {
  /// A start through the API with a merge profile known to skip the code-owner review (its options say it), as the
  /// app's Safe Push without review starts; a `/patronus` comment has no profile
  Profile,
  /// The user said to start without them (`--without-approvals`, the app's Start Without Review)
  WithoutApprovals,
}

/// What a start does and what stands in its way, as `domain_policy::land::decide` answers it over the facts it has
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct LandDecision {
  /// What refuses it, in order; no confirmation lifts one (an allowance of the intent may keep one from being raised)
  pub blockers: Vec<Reason>,
  /// What the user accepts before it starts: a line of the app's popover each, a flag of `bd` for some
  /// (`domain_policy::land::unaccepted`)
  pub confirmations: Vec<Confirmation>,
  /// The facts it waits for, which nobody answered yet (or whose read failed): never read as "no"
  pub waits: Vec<FactWait>,
  /// What it does once nothing refuses it, in order: retarget, cancel, push, then the start or the pull request
  pub effects: Vec<PlannedEffect>,
  /// What the robot lands, root first: the branches it is built on that merged Safe Pushes didn't land whole, then the
  /// branch itself; of a whole stack every branch of it they didn't land whole
  pub lands: Vec<String>,
  /// The open pull request it starts from with a `/patronus` comment, or the one `create_pull_request` takes
  pub pull_request: Option<u32>,
  /// Why the approvals don't hold it back
  pub approvals_skipped_by: Option<ApprovalsSkip>,
}

impl LandDecision {
  /// How the robot starts: through the API with the profile, or from a pull request; none when the start opens the pull
  /// request instead
  #[must_use]
  pub fn start_route(&self) -> Option<&StartRoute> {
    PlannedEffect::start_route_in(&self.effects)
  }
}

/// The decisions of the two starts of a subject the view of the session offers, its default intents
/// (`repository_model::derive::lands_of`): a Safe Push with the default profile, and a Dry Run
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct LandDecisions {
  pub safe_push: LandDecision,
  pub dry_run: LandDecision,
}

/// The merge profiles a start offers (`domain_policy::land::offered_profiles`), as its popover lists them
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct LandProfiles {
  /// The profiles of the target the mode allows, with what the options of the last robot said of the review of its own
  pub offered: Vec<PatronusProfile>,
  /// The emergency profiles the mode allows, offered only to a start without approvals: they skip every check
  pub emergency: Vec<PatronusProfile>,
  /// The profile a start runs with unless another is chosen: the last robot's while offered, else the default of the
  /// target; of a start without approvals only one known to skip the review. `None`: the default checks (or the user
  /// chooses)
  pub default: Option<String>,
}

/// What the user accepts before a start (the contract's `Confirmation`)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Confirmation {
  /// It lands `count` branches it is built on with the branch, more than its row; of a whole stack the branches of it
  /// besides its root
  LandsMoreThanRow { count: u32 },
  /// It starts with a profile, not the default checks: the last robot's or one chosen
  NonDefaultProfile { id: String },
  /// It cancels the running Safe Push of an older commit it replaces (`LandingAllowances::cancel_running` in `bd`)
  CancelsRobot { robot_id: String },
  /// It starts beside a running Safe Push of another subject that lands the same commits (`reason`: a
  /// `Reason::Descendant`, a robot of a branch built on it or of its whole stack lands it with more, or a
  /// `Reason::Ancestor`, a robot lands a part of it) and keeps that one running: the robot that merges second rebases
  /// onto the first or fails (`LandingAllowances::keep_running` in `bd`)
  KeepsRobotRunning { reason: Reason },
  /// Patronus judges the approvals only when the robot starts: it doesn't evaluate the pull request, or GitHub didn't
  /// list the pull requests, so the start is not known
  ApprovalsJudgedAtStart,
  /// Patronus couldn't answer the code-owner review (`message`, its pre-check failed): the robot checks the approvals
  /// when it starts (`LandingAllowances::allow_unknown_review` in `bd`, D14)
  ReviewUnknown { message: String },
  /// The push dismisses the approvals of pull request `number`, none of which Patronus counts
  DismissesApprovals { number: u32 },
  /// GitHub didn't answer the rules of the target: whether the push keeps the approvals of pull request `number` is not
  /// known (`LandingAllowances::allow_unknown_rules` in `bd`)
  RulesUnknown { number: u32 },
  /// It starts without the approvals the code owners haven't given (a Safe Push without review)
  WithoutApprovals,
  /// It lands a piece of a stack whose pull request `number` is open: those approvals count for the whole stack only
  StackPullRequestApprovalsDontCount { number: u32 },
  /// It starts through the API beside the open pull request `number` (a profile the user chose, a start without
  /// review), which gets no `/patronus` comment and is closed once the robot merged; `approvals_dont_count`: Patronus
  /// counts none of its approvals for such a start and the start doesn't skip them, so a profile that doesn't skip the
  /// code-owner review fails at once
  BesidePullRequest { number: u32, approvals_dont_count: bool },
  /// Its push replaces `commits` commits of the remote branch of `branch` (`Subject::key`: `stack:<root>` the stack branch
  /// of a whole stack) the branch lacks, someone's work (allowed by
  /// `LandingAllowances::allow_force`, D12)
  ForcePushDrops { branch: String, commits: u32 },
  /// A push of the copy into the target runs no CI: the checks did not pass on the commit it lands (`why`;
  /// `LandingAllowances::allow_without_checks` in `bd`)
  Unchecked { why: Unchecked },
  /// `by` requested changes on its open pull request `number` (GitHub's decision when `by` is empty), which a push into
  /// the target lands past (`LandingAllowances::allow_without_checks` in `bd`)
  ChangesRequested { number: u32, by: Vec<String> },
  /// What the gate of the route asks (`domain_policy::landing_route`): a rule of the target the user may bypass, the
  /// status checks a push lands without, a refusal of the server before (`LandingAllowances::bypass_rules` in `bd`)
  RouteRule { reason: Reason },
  /// Checks of the open pull request `number` that the rules of its base don't require fail or still run
  /// (`mergeStateStatus` `UNSTABLE`): GitHub merges it all the same (`LandingAllowances::allow_without_checks` in `bd`)
  ChecksNotRequired { number: u32 },
  /// The repository allows only squash merges: the commit GitHub writes pairs with no original, so the update after it
  /// may stop on a conflict of the originals
  SquashOnly { number: u32 },
  /// The copy of `subject` it pushes or lands holds generated files the words merged in a conflict of its sync, not
  /// written by their generator (`domain_policy::regenerate`; `LandingAllowances::allow_generated_merged_by_words` in
  /// `bd`)
  Regenerate { subject: Subject, files: Vec<RegenerateFile> },
}

/// Why the checks of CI did not pass on the commit a push into the target lands
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Unchecked {
  /// No open pull request of it: no CI ran on it
  NoPullRequest,
  /// GitHub doesn't list the pull requests (off GitHub, signed out): what ran on it is not known
  Unlisted,
  /// The open pull request `number` shows another commit than the one it lands: its checks ran on that one
  OtherHead { number: u32 },
  /// The checks of the open pull request `number` fail
  Failing { number: u32 },
  /// The checks of the open pull request `number` still run
  Running { number: u32 },
}

/// A fact a start waits for: no answer yet, or `failed` with why the read failed; never read as "no"
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct FactWait {
  pub fact: LandFact,
  pub failed: Option<ApiError>,
}

/// The facts of a start
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum LandFact {
  /// The tip of the subject and the remote status of what its push takes
  Remote,
  /// The merge profiles of the target
  Profiles,
  /// The open pull requests of the branches
  PullRequests,
  /// The code-owner review Patronus answers for the subject
  Readiness,
  /// The rules of the target for a push into the approved pull request `number`
  Rules { number: u32 },
  /// What what lands needs of the branches outside it (the landing gate)
  LandingNeeds,
  /// What the token may do in the repository a push into the target goes to (the gate of the route)
  Permission,
  /// The rules of the target a push goes into (the gate of the route)
  TargetRules,
  /// Whether GitHub can merge the open pull request `number` now (`mergeStateStatus`), which it computes lazily
  MergeState { number: u32 },
}

/// What a start or a restart does, in the order of its effects (the contract's `PlannedEffect`)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum PlannedEffect {
  /// The open pull request `number` of `branch` goes from the virtual branch `from` into the target `to` (D11)
  Retarget { branch: String, number: u32, from: String, to: String },
  /// The running Safe Push of an older commit it replaces is canceled
  CancelRobot { robot_id: String },
  /// The branches with work for the remote are pushed, root first: the branch and the ancestors its push takes; of a
  /// whole stack its root, whose stack branch is the only one pushed. `force`: it replaces commits the remote has
  Push { branches: Vec<String>, force: bool },
  /// The robot starts
  StartRobot { route: StartRoute },
  /// The pull request of the subject is opened, where the code owners approve (none is open): into `base`, the branch of
  /// the layer below it in a stack of GitHub, else (`None`) into the target
  CreatePullRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "specta", specta(optional))]
    base: Option<String>,
  },
  /// The pull request of `branch`, a branch below the subject in its stack of GitHub that has none, is opened into `base`
  /// (the branch of the layer below it, the target for the bottom), its text of its own commits: a stack of GitHub has a
  /// pull request on every layer
  CreateLayerPullRequest { branch: String, base: String },
  /// The stack of GitHub of `chain` (its branches, bottom first) is brought in line with it
  /// (`domain_policy::github_stack::stack_writes` over its open pull requests as the run left them): the unstacks, the
  /// retargets, then the create or the add; `join`: a pull request into the target above the bottom joins the stack too
  /// (Link GitHub Stack), which a push leaves as it is
  LinkStack {
    chain: Vec<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[cfg_attr(feature = "specta", specta(optional))]
    join: bool,
  },
  /// The robot is restarted (`Intent::RestartRobot`): Patronus starts it again on the newest commit of its remote branch
  RestartRobot { robot_id: String },
  /// GitHub has the pushed branch `branch` (without `refs/heads/`): a mirror copies it a moment after the push, and
  /// GitHub's form of a new pull request shows nothing of a branch it doesn't have ("Continue on GitHub")
  WaitForMirror { branch: String },
  /// `reviewers` (logins) are asked to review the open pull request `number` (`Intent::RequestReview`)
  RequestReviewers { number: u32, reviewers: Vec<String> },
  /// The open pull request `number` of `branch` (a virtual branch, or the root of a whole stack) is closed with
  /// `comment`, which says why (`Intent::ClosePullRequest`, `Intent::CloseLandedPullRequests`)
  ClosePullRequest { branch: String, number: u32, comment: String },
  /// The review `verdict` of the user on the commit `commit` of the pull request `number` of someone else
  /// (`Intent::SubmitReview`)
  SubmitReview { number: u32, verdict: PullRequestReviewEvent, commit: String },
  /// The state field of the YouTrack issue `key` goes to `state` (`Intent::SetIssueState`)
  SetIssueState { key: String, state: String },
  /// The record of the start `op` whose answer was lost leaves the operations registry (`Intent::ForgetStart`)
  ForgetStart { op: crate::operation::OperationId },
  /// The core of a rewrite rewrites (`Intent::Rewrite`): the commits it names as the table has them when it runs, and
  /// the branches it names; under the repository lock, refused when HEAD is no longer the one it was planned on
  Rewrite { commits: Vec<String>, branches: Vec<String> },
  /// The sync that shows what the operation changed (`SyncReason::AfterRewrite`): the operation ends once it is asked
  Sync,
  /// The remote branch of the baseline `upstream` (`origin/master`) is fetched into its tracking ref
  /// (`Intent::FetchBaseline`, the fetch of `Intent::UpdateProject`)
  Fetch { upstream: String },
  /// The checked out branch is checked against the fetched baseline and, when the check is clean, moved onto it, the
  /// files following (`Intent::UpdateProject`); a conflict or a block moves nothing
  Update,
  /// The report of what landed with an update is cleared (`Intent::DismissLanded`)
  DismissLanded,
  /// The commits of the pull request `number` are fetched into its review refs, unless both are local
  /// (`Intent::FetchReview`)
  FetchReview { number: u32 },
  /// The copy of `subject` (the tip of its virtual branch, of a whole stack its stack branch), `tip`, is pushed into the
  /// branch of the baseline on its remote `remote` ("origin"), `target` ("master"): a fast-forward the server takes or
  /// refuses whole (`Intent::Land` of a repository that lands by a push, `domain_policy::land_direct`)
  PushBaseline { subject: Subject, tip: String, remote: String, target: String },
  /// GitHub merges the open pull request `number` of `subject` into `target` ("master") by `method`, while its head is
  /// `head`, the commit the user saw (`expectedHeadOid`: a moved head refuses it); `Intent::Land` of a repository that
  /// lands by a merge of the pull request (`domain_policy::land_direct`)
  MergePullRequest {
    subject: Subject,
    number: u32,
    method: MergeMethod,
    head: String,
    target: String,
  },
  /// GitHub merges the open pull request `number` of `subject`, a layer of a stack of GitHub, into `target` by `method`
  /// with the layers below it (`layers`, bottom first), in one asynchronous merge while its head is `head`
  /// (`merge-async`, which the legacy merge can't do for a stack); its result is asked until GitHub merged it, queued it
  /// or refused it
  MergeStack {
    subject: Subject,
    number: u32,
    method: MergeMethod,
    head: String,
    target: String,
    layers: Vec<u32>,
  },
  /// GitHub merges the open pull request `number` of `subject` into `target` by `method` once its checks pass
  /// (auto-merge), while its head is `head`: after the push before it, which restarts the checks, or while they still run
  EnableAutoMerge {
    subject: Subject,
    number: u32,
    method: MergeMethod,
    head: String,
    target: String,
  },
  /// The auto-merge of the open pull request `number` is disabled (`Intent::DisableAutoMerge`)
  DisableAutoMerge { number: u32 },
  /// The pull request of the subject (`number`, else the one `CreatePullRequest` opened) is marked Safe Push When
  /// Approved with `scope` (`Land::when_approved`): the mark of its body (`domain_policy::armed::with_arm`)
  ArmPullRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "specta", specta(optional))]
    number: Option<u32>,
    scope: ArmScope,
    /// Of an opt-in mark (`ArmScope::Any`): the missing groups the user didn't name, which "Always for" of its toast
    /// names, so the next Safe Push of their changes marks by itself; `None` when the user named every one
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "specta", specta(optional))]
    always_for: Option<AlwaysFor>,
  },
  /// The mark Safe Push When Approved leaves the body of the open pull request `number` (`Intent::DisarmPullRequest`)
  DisarmPullRequest { number: u32 },
  /// The branches of the shown review of `branch` go to `tip` and to its fork point on the target in one atomic push
  /// (`{prefix}/review/<branch>/head` and `/base`), each leased on what the remote has (`sync_core::review_head`)
  PushReview { branch: String, tip: String },
  /// The pull request of the shown review of `branch` is opened from its head into its base, unless one of its head is
  /// open: its text records `reviewers`. A `draft` before its Safe Push (`Land::request_review`), whose open asks them
  /// once the robot merged; else ready, `reviewers` asked at once (`brd request-review --after-landing` of a branch that
  /// landed without one)
  CreateShownReview { branch: String, reviewers: Vec<String>, draft: bool },
  /// The draft pull request `number` is marked ready for review (`Intent::OpenShownReview`)
  MarkReady { number: u32 },
  /// The branches of the shown review of `branch` are deleted, those the remote has, each leased on what it has
  /// (`Intent::CloseShownReview`)
  DeleteReview { branch: String },
  /// The branches of the shown review of `branch` closed elsewhere are deleted where the remote still has them at `head`
  /// and `base`, the tips of its pull request (`None`: that branch stays), each leased on that tip
  /// (`sync_core::review_head::delete_review_at`, `Intent::DeleteClosedShownReview`)
  DeleteReviewAt { branch: String, head: Option<String>, base: Option<String> },
  /// The fixes of `branch` that landed after its shown review `number` opened, by the source revisions of their merged
  /// Safe Pushes (`fixes`, oldest first), are replayed onto the head of the review and pushed, leased on the head the
  /// remote has (`sync_core::review_head::extend_review`); a fix that doesn't apply on its commits leaves the head as
  /// it is, and a comment names it once (`Intent::ExtendShownReview`)
  ExtendReview { branch: String, number: u32, fixes: Vec<LandedFix> },
  /// The record of the body of the shown review `number` names `reviewers` and the fixes it took (`landed`), the rest of
  /// its text kept (`Intent::ExtendShownReview`, a reviewer added to an open, the reviewers of a mark picked again, the
  /// open of one whose title lacks the prefix); at its open by the merged pull request `reviewed_in` of the branch, its
  /// text says the branch was reviewed there before it landed ("Reviewed before landing in #7"), once. Its title gets
  /// `SHOWN_TITLE_PREFIX` in the same write where it lacks it
  RecordShown {
    number: u32,
    reviewers: Vec<String>,
    landed: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "specta", specta(optional))]
    reviewed_in: Option<u32>,
  },
}

/// A fix of a branch with a shown review, landed by the merged Safe Push `robot` of its source revision `source`
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct LandedFix {
  pub robot: String,
  pub source: String,
  /// The robot page in the Patronus web UI, which a comment of a fix that doesn't apply links
  pub url: String,
}

impl PlannedEffect {
  /// The route of the start among `effects`; none when they start no robot
  #[must_use]
  pub fn start_route_in(effects: &[Self]) -> Option<&StartRoute> {
    effects.iter().find_map(|effect| match effect {
      Self::StartRobot { route } => Some(route),
      _ => None,
    })
  }
}

/// How a robot starts
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum StartRoute {
  /// Through the API, with `profile` (`None` the default checks)
  Api { profile: Option<PatronusProfile> },
  /// A `/patronus` comment on the open pull request `number`, which runs the default checks of the target
  Comment { number: u32 },
}

/// What landed a subject (`domain_policy::landed::landed_state`): the fetched baseline, merged Safe Pushes, or GitHub
/// merging its pull request; nothing of it is left to land while `after` is empty
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct Landed {
  pub by: LandedBy,
  /// The commits added after the landed ones, original ids, newest first: the work left; empty when all of it landed
  pub after: Vec<String>,
}

impl Landed {
  /// All of it landed: nothing is left to push or land until the update archives it
  #[must_use]
  pub const fn is_whole(&self) -> bool {
    self.after.is_empty()
  }
}

/// What landed a subject
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum LandedBy {
  /// The fetched baseline (`upstream`, "origin/master") has every commit of it, until the update archives it
  Baseline { upstream: String },
  /// Merged Safe Pushes: of a branch the one that left the fewest commits after it (its own, of a branch built on it,
  /// of the whole stack); of a whole stack what landed each branch of it, each robot once in the order they merged.
  /// `own`: the robot of the subject itself landed all of it; `target` the branch the first one pushed into
  Robots { by: Vec<RobotOf>, own: bool, target: String },
  /// GitHub merged its pull request `number` into the target with the commits the subject has (D13)
  PullRequest { number: u32 },
}

/// The copy a push into the target landed in this session, until a fetch shows it in the baseline: what landed the
/// subject at this tip (`domain_policy::landed::landed_state`), so a second click pushes nothing again
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct BaselinePush {
  /// The commit pushed
  pub tip: String,
  /// The baseline it went into, as it is shown (`origin/master`)
  pub upstream: String,
}

/// An open pull request that holds nothing more than what landed: of a branch a merged Safe Push landed whole besides
/// its own, of a branch a push into the target landed, of a branch the fetched baseline or a merged pull request has.
/// The app closes it (`domain_policy::landed::pull_requests_to_close`), `brd robot` and `brd land` list it
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct LandedPullRequest {
  pub branch: String,
  pub number: u32,
}

/// The landing whose open pull requests a close of landed pull requests closes (`Intent::CloseLandedPullRequests`)
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "by", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum LandingKey {
  /// The merged robot `robot_id`: the pull requests the merge closes, as its news names them
  Robot { robot_id: String },
  /// A landing without a robot the session told (`NewsEvent::Landed`, `id` as it named it): a push of this session into
  /// the target, the fetched baseline, a merged pull request
  Told { id: String },
}

/// What landed the branches of a landing without a robot, which the comment of each close names
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LandedWith {
  /// A push of this session put the copy of `subject` (a branch, `stack:<root>`) into `upstream` (`origin/master`) as
  /// `tip`
  Push { subject: String, tip: String, upstream: String },
  /// The fetched baseline `upstream` has every commit of the branches
  Baseline { upstream: String },
  /// GitHub merged pull request `number` of `subject` (a branch, `stack:<root>`) into `target`, with the commits the
  /// branches have
  PullRequest { number: u32, subject: String, target: String },
}

/// "Always for" of a mark the user opted in for (`PlannedEffect::ArmPullRequest`): the groups it adds to those whose
/// approval starts a Safe Push by itself (`branchdeck.autoSafePushGroups`), and the line the setting then holds
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct AlwaysFor {
  /// The missing groups the user didn't name, as Patronus names them
  pub groups: Vec<String>,
  /// The groups the user named, then these, comma-separated: the value to write
  pub value: String,
}

#[cfg(test)]
#[path = "landing_test.rs"]
mod landing_test;
