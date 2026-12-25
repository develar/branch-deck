//! The branch table a sync left (or a grouping read without one, `brd status`), what the repository view derives from
//! (docs/design/git-operations.md, "Session facts"): the grouped branches in the order of the table, their virtual
//! tips, the copies the sync wrote, the stack branches, the parked branches, the declared needs and the branches the
//! fetched baseline has whole. The app keeps the one of its last sync per repository; `bd` builds it from the report
//! of its sync.

use domain_policy::declared_needs::NeedFacts;
use domain_policy::facts::{RemoteBranch, Repository};
use domain_policy::regenerate;
use domain_policy::stack::build_ancestors;
use domain_types::branch_names::{to_final_branch_name, to_stack_branch_name};
use domain_types::commit::Commit;
use domain_types::conflict::RegenerateFile;
use domain_types::landed::LandedBranch;
use domain_types::landing::{LandingFix, NeedState, Subject};
use domain_types::repository_view::LandedByView;
use domain_types::stack::{BlockReason, StackBranchUpdate};
use domain_types::{CommitHome, GroupedBranchInfo, RemoteStatusUpdate};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use sync_core::companions::CompanionNeed;
use sync_core::robot_commits::mapped_virtual;
use sync_core::sync::SyncReport;

#[derive(Debug, Clone, Default)]
pub struct BranchTable {
  pub prefix: String,
  /// The baseline as the sync named it (`origin/master`)
  pub baseline: String,
  /// The branch the robots push into and a pull request goes into, as the sync found it (`SyncReport::target_branch`);
  /// `None` for a baseline that is no branch of origin or of the GitHub repository of the branches, which no start
  /// takes
  pub target_branch: Option<String>,
  /// The commit of the baseline the sync built the virtual branches on (`SyncReport::baseline_commit`); empty for a table
  /// no sync built (one rebuilt from a frame, a grouping without a sync): the landing needs of another table never stand
  /// for it (`facts::NeedsBasis`)
  pub baseline_commit: String,
  /// In the order of the table, as `BranchesGrouped` sends them: newest first, each with its commits (newest first) and its
  /// placement
  pub branches: Vec<GroupedBranchInfo>,
  /// Full name (`<prefix>/virtual/<branch>`) -> tip of the virtual branch
  pub tips: HashMap<String, String>,
  /// Branch -> why the sync did not build it (`SyncReport::not_built`): its tip is no build of its commits
  pub not_built: HashMap<String, BlockReason>,
  /// Original id -> the virtual copy this sync wrote of it; a commit not here has the copy its mapping note names
  pub copies: HashMap<String, String>,
  pub stack_branches: Vec<StackBranchUpdate>,
  /// The parked branches, each with the note the user parked it with
  pub parked: BTreeMap<String, String>,
  /// Branch -> what the user declared lands before it (`brd need`, `refs/branch-deck/needs`), as it is written
  /// (`<companion>:<branch>` for a branch of a companion repository)
  pub needs: BTreeMap<String, Vec<String>>,
  /// `<companion>:<branch>` -> the state of each branch of a companion a need names that is not in master yet, as the
  /// last sync of the companion left it (`sync_core::companions`); an integrated one is no line any more
  pub companion_needs: BTreeMap<String, NeedState>,
  /// What the sync knows of the remote branches of the table and of its stack branches (`remote_facts`); a table read
  /// without a sync (`brd status`) has the remote tips only
  pub remote: RemoteFacts,
  /// The branches the fetched baseline has whole, by the landing report the sync sent (`in_baseline`): nothing of them is
  /// left to land, so no push of a start, a row or an action sends them (`domain_policy::push::kept`); a table read
  /// without a sync has none
  pub in_baseline: BTreeSet<String>,
  /// Branch -> the generated files the words merged in the copies its tip holds (`SyncReport::regenerate`, with those
  /// of the branches it is built on): the row says so, and its push and every start of it ask first; a table read
  /// without a sync has none
  pub regenerate: BTreeMap<String, Vec<RegenerateFile>>,
  /// Root -> the same of the stack branch of a stack that forks, which a Safe Push of the whole stack lands
  pub stack_regenerate: BTreeMap<String, Vec<RegenerateFile>>,
}

impl BranchTable {
  /// The table a sync left, with the remote statuses it emitted (`RemoteStatusUpdate`) and its landing report
  /// (`landing` of `SyncEvent::BaselineStatus`)
  pub fn from_report(prefix: &str, report: &SyncReport, statuses: &[RemoteStatusUpdate], landing: &[LandedBranch]) -> Self {
    Self {
      prefix: prefix.to_string(),
      baseline: report.baseline.clone(),
      target_branch: report.target_branch.clone(),
      baseline_commit: report.baseline_commit.clone(),
      branches: report.branches.clone(),
      tips: report.tips.clone(),
      not_built: report.not_built.clone(),
      copies: report.copies.clone(),
      stack_branches: report.stack_branches.clone(),
      parked: report.grouping.parked.entries.clone(),
      needs: declared_needs(&report.grouping.needs.entries),
      companion_needs: unlanded_companions(&report.companion_needs),
      remote: remote_facts(prefix, report, statuses),
      in_baseline: in_baseline(landing).map(str::to_string).collect(),
      regenerate: report.regenerate.branches.clone(),
      stack_regenerate: report.regenerate.stacks.clone(),
    }
  }

  pub fn branch(&self, name: &str) -> Option<&GroupedBranchInfo> {
    self.branches.iter().find(|branch| branch.name == name)
  }

  /// `landed`, what a merged Safe Push landed of `name` as a view says it, is all of the branch as the table has it now
  /// (`LandedByView::is_whole_of`: every commit of it one it landed); of a branch the table lacks, as the view says it
  #[must_use]
  pub fn landed_whole(&self, name: &str, landed: &LandedByView) -> bool {
    self.branch(name).map_or(landed.after.is_empty(), |branch| landed.is_whole_of(&branch.commits))
  }

  /// `landed`, what a merged Safe Push landed of `name` as a view says it, while the view knows the branch as the table
  /// has it now (`LandedByView::knows`): a view derived for another table (stale while the view of this one is derived)
  /// says nothing of a branch whose commits changed since; of a branch the table lacks, the answer as it is
  #[must_use]
  pub fn known_landed<'v>(&self, name: &str, landed: Option<&'v LandedByView>) -> Option<&'v LandedByView> {
    landed.filter(|landed| self.branch(name).is_none_or(|branch| landed.knows(&branch.commits)))
  }

  /// The view whose answer of `name` is `landed` knows the branch as the table has it now: it names no answer of it, or
  /// one of its commits as they are (`known_landed`)
  #[must_use]
  pub fn view_knows(&self, name: &str, landed: Option<&LandedByView>) -> bool {
    landed.is_none() || self.known_landed(name, landed).is_some()
  }

  /// The commits of `name` left after what `landed` landed (`known_landed`), as the table has it now; all of it without
  /// an answer the view knows
  #[must_use]
  pub fn left_after(&self, name: &str, landed: Option<&LandedByView>) -> u32 {
    let left = match (self.known_landed(name, landed), self.branch(name)) {
      (Some(landed), Some(branch)) => landed.left_of(&branch.commits).len(),
      (Some(landed), None) => landed.after.len(),
      (None, branch) => branch.map_or(0, |branch| branch.commits.len()),
    };
    u32::try_from(left).unwrap_or(u32::MAX)
  }

  /// The baseline a status of the table's branches walks against: the commit the sync built them on, so a fetch since
  /// changes nothing of it (a forced update of the baseline to a history unrelated to them would make the walk of a
  /// branch its whole history); the name for a table no sync built
  #[must_use]
  pub fn status_baseline(&self) -> &str {
    if self.baseline_commit.is_empty() { &self.baseline } else { &self.baseline_commit }
  }

  /// The tip of the virtual branch of `name`, the build of its commits: `None` for a branch the sync did not build,
  /// whose ref is a build of commits it may no longer have
  pub fn tip_of(&self, name: &str) -> Option<&str> {
    if self.not_built.contains_key(name) {
      return None;
    }
    to_final_branch_name(&self.prefix, name)
      .ok()
      .and_then(|full_name| self.tips.get(&full_name))
      .map(String::as_str)
  }

  /// The virtual copy of a commit of the table: the one this sync wrote, else the one its mapping note names
  pub fn copy_of<'a>(&'a self, commit: &'a Commit) -> Option<&'a str> {
    self.copies.get(&commit.id).map(String::as_str).or_else(|| mapped_virtual(commit))
  }

  /// The input of the rules over this table, read from its grouped branches
  #[must_use]
  pub fn repository(&self) -> Repository<'_> {
    Repository::of_grouping(&self.branches, &self.parked)
  }

  /// How what lands from `name` gives its copy the commit it lacks, of the generated files the words merged that the copy
  /// holds (`domain_policy::regenerate::fix_of`): from the root of its chain, or of the whole stack of `root`
  #[must_use]
  pub fn regenerate_fix(&self, name: &str) -> Option<LandingFix> {
    let files = self.regenerate.get(name)?;
    let repo = self.repository();
    let lands: Vec<&str> = build_ancestors(&repo, name).into_iter().chain([name]).collect();
    regenerate::fix_of(files, lands[0], &lands, |branch| build_ancestors(&repo, branch))
  }

  /// `regenerate_fix` of the stack branch of the whole stack of `root`, which lands its members
  #[must_use]
  pub fn stack_regenerate_fix(&self, root: &str) -> Option<LandingFix> {
    let files = self.stack_regenerate.get(root)?;
    let stack = self.stack_branches.iter().find(|stack| stack.root == root)?;
    let repo = self.repository();
    let lands: Vec<&str> = stack.members.iter().map(String::as_str).collect();
    regenerate::fix_of(files, root, &lands, |branch| build_ancestors(&repo, branch))
  }

  /// The branches `name` is built on, root first (`domain_policy::stack::build_ancestors`)
  pub fn ancestors_of(&self, name: &str) -> Vec<String> {
    build_ancestors(&self.repository(), name).into_iter().map(str::to_string).collect()
  }

  /// Every branch of the table with the branches it is built on, nearest first: what a declared need is inherited
  /// along (`domain_policy::declared_needs`)
  #[must_use]
  pub fn chains(&self) -> Vec<(String, Vec<String>)> {
    let repository = self.repository();
    self
      .branches
      .iter()
      .map(|branch| {
        let chain = build_ancestors(&repository, &branch.name).into_iter().rev().map(str::to_string).collect();
        (branch.name.clone(), chain)
      })
      .collect()
  }

  /// The stack branch of the stack of `root`, while the stack forks (it has members)
  pub fn stack(&self, root: &str) -> Option<&StackBranchUpdate> {
    self.stack_branches.iter().find(|stack| stack.root == root && !stack.members.is_empty())
  }

  /// The branches of the stack of `name`: the ones it is built on, it, and the ones built on it
  pub fn stack_of(&self, name: &str) -> Vec<String> {
    let base = |branch: &str| self.branch(branch).and_then(|info| info.stack.as_ref()).and_then(|stack| stack.effective_base.clone());
    let mut stack = vec![name.to_string()];
    let mut below = base(name);
    while let Some(branch) = below.filter(|branch| !stack.contains(branch)) {
      below = base(&branch);
      stack.push(branch);
    }
    loop {
      let above: Vec<String> = self
        .branches
        .iter()
        .filter(|info| !stack.contains(&info.name) && base(&info.name).is_some_and(|parent| stack.contains(&parent)))
        .map(|info| info.name.clone())
        .collect();
      if above.is_empty() {
        return stack;
      }
      stack.extend(above);
    }
  }

  /// The pushed source branches whose robots count whoever started them (a reviewer's Safe Merge from the merge request):
  /// each virtual branch and stack branch the remote has, `{prefix}/virtual/<name>` and `{prefix}/stack/<root>`, but a
  /// branch the baseline has whole, which nothing is left to land of
  #[must_use]
  pub fn robot_sources(&self) -> Vec<String> {
    self.robot_sources_with(std::iter::empty())
  }

  /// `robot_sources` with the virtual branches of `marked`, the branches whose review after landing is a draft (a mark
  /// ahead of time, `domain_policy::shown::landed_head`), whatever the baseline and the remote have of them: a safe-merge
  /// someone started of one that landed opens its review by its robot
  #[must_use]
  pub fn robot_sources_with<'a>(&self, marked: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let branches = self.branches.iter().map(|branch| branch.name.as_str());
    let stacks = self.stack_branches.iter().map(|stack| stack.root.as_str());
    let mut sources = self.pushed_sources(&self.remote, branches, stacks);
    sources.extend(marked.into_iter().filter_map(|name| to_final_branch_name(&self.prefix, name).ok()));
    sources.sort();
    sources.dedup();
    sources
  }

  /// Of `robot_sources` by `remote` (the session's, which a push moved since the sync), those whose robot may hold a
  /// push or a start of `subject`: the branches of its stack and the stack branches of the stacks they are members of
  #[must_use]
  pub fn robot_sources_of(&self, subject: &Subject, remote: &RemoteFacts) -> Vec<String> {
    let branches = self.stack_of(subject.name());
    let stacks: Vec<&str> = self
      .stack_branches
      .iter()
      .filter(|stack| stack.root == subject.name() || stack.members.iter().any(|member| branches.contains(member)))
      .map(|stack| stack.root.as_str())
      .collect();
    self.pushed_sources(remote, branches.iter().map(String::as_str), stacks)
  }

  fn pushed_sources<'a>(&self, remote: &RemoteFacts, branches: impl IntoIterator<Item = &'a str>, stacks: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let pushed = |fact: Option<&RemoteFact>| fact.is_some_and(|fact| fact.remote_tip.is_some());
    let branches = branches
      .into_iter()
      .filter(|name| !self.in_baseline.contains(*name) && pushed(remote.branches.get(*name)))
      .filter_map(|name| to_final_branch_name(&self.prefix, name).ok());
    let stacks = stacks
      .into_iter()
      .filter(|root| pushed(remote.stacks.get(*root)))
      .filter_map(|root| to_stack_branch_name(&self.prefix, root).ok());
    let mut sources: Vec<String> = branches.chain(stacks).collect();
    sources.sort();
    sources.dedup();
    sources
  }
}

/// The lines of the needs store as the rules read them: branch -> the names it declared, each a branch of this
/// repository or `<companion>:<branch>`; a line of a branch that declared nothing is none
#[must_use]
pub fn declared_needs(entries: &BTreeMap<String, String>) -> BTreeMap<String, Vec<String>> {
  entries
    .iter()
    .filter_map(|(branch, value)| {
      let needs: Vec<String> = value.split_whitespace().map(str::to_string).collect();
      (!needs.is_empty()).then(|| (branch.clone(), needs))
    })
    .collect()
}

/// The state of every branch a need of `table` names that is not in master: of this repository `Active` while it groups
/// a commit, `Unapplied` while an unapply keeps it, else `Missing`; of a companion as the companion left it
/// (`companion_needs`). A branch of a companion it does not name is integrated, and refuses nothing
#[must_use]
pub fn need_states(table: &BranchTable, unapplied: impl Fn(&str) -> bool) -> BTreeMap<String, NeedFacts> {
  table
    .needs
    .values()
    .flatten()
    .filter_map(|need| {
      let state = if need.contains(':') {
        table.companion_needs.get(need)?.clone()
      } else if table.branch(need).is_some() {
        NeedState::Active
      } else if unapplied(need) {
        NeedState::Unapplied
      } else {
        NeedState::Missing
      };
      Some((need.clone(), NeedFacts::of(state)))
    })
    .collect()
}

/// The branches of companions of `read` that are not in master, with their states (`BranchTable::companion_needs`)
#[must_use]
pub fn unlanded_companions(read: &BTreeMap<String, CompanionNeed>) -> BTreeMap<String, NeedState> {
  read
    .iter()
    .filter_map(|(need, state)| match state {
      CompanionNeed::Unlanded(state) => Some((need.clone(), state.clone())),
      CompanionNeed::Integrated => None,
    })
    .collect()
}

/// The branches of the landing report `landing` the fetched baseline has whole: none of their commits stays local
pub fn in_baseline(landing: &[LandedBranch]) -> impl Iterator<Item = &str> {
  landing.iter().filter(|branch| branch.remaining == 0).filter_map(|branch| branch.name.as_deref())
}

/// What a remote branch is now, as the deriver of the Patronus view knows it: the session from its table, which a push
/// moves without a sync (`facts::session_remote`), `bd` from its sync
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct RemoteFact {
  /// The tip of the remote branch; `None` without one
  pub remote_tip: Option<String>,
  /// The remote branch has what the branch has by content: nothing to push (a remote rebuilt on an older baseline
  /// included)
  pub up_to_date: bool,
  /// Up to date, on an older baseline (`RemoteStatusUpdate::older_base`)
  #[serde(default)]
  pub older_base: bool,
  /// A remote status said it: without one only the tip the sync read is known
  pub known: bool,
  /// The commits of the remote the branch lacks that a push drops (`commits_behind`)
  pub drops: u32,
  /// Of `drops`, the ones another author made (`others_behind`)
  pub others: u32,
  /// The local branches the commits of the user a push replaces moved to (`moved_commits`): they must exist as the push
  /// runs, or it would drop those commits
  #[serde(default)]
  pub homes: Vec<CommitHome>,
}

impl RemoteFact {
  /// What the rules read of it (`domain_policy::facts::RemoteBranch`); `None` before a remote status said it
  #[must_use]
  pub fn branch(&self) -> Option<RemoteBranch<'_>> {
    self.known.then_some(RemoteBranch {
      tip: self.remote_tip.as_deref(),
      up_to_date: self.up_to_date,
      older_base: self.older_base,
      drops: self.drops,
      others: self.others,
    })
  }
}

/// The remote facts of the branches and of the stack branches (by root)
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct RemoteFacts {
  pub branches: BTreeMap<String, RemoteFact>,
  pub stacks: BTreeMap<String, RemoteFact>,
}

/// What a sync knows of the remote branches, for the app and `bd` alike: of each branch of the table the remote tip
/// the sync read (`SyncReport::remote_tips`) and whether the remote has the branch by content (its `RemoteStatusUpdate`
/// exists with no work for the remote; the last one of a branch counts); of each stack branch its remote status
pub fn remote_facts(prefix: &str, report: &SyncReport, statuses: &[RemoteStatusUpdate]) -> RemoteFacts {
  let status_of: HashMap<&str, &RemoteStatusUpdate> = statuses.iter().map(|status| (status.branch_name.as_str(), status)).collect();
  RemoteFacts {
    branches: report
      .branches
      .iter()
      .map(|branch| {
        let remote_tip = to_final_branch_name(prefix, &branch.name)
          .ok()
          .and_then(|full_name| report.remote_tips.get(&full_name))
          .cloned();
        let fact = match status_of.get(branch.name.as_str()) {
          Some(status) => RemoteFact {
            remote_tip,
            ..remote_fact(status)
          },
          None => RemoteFact {
            remote_tip,
            ..RemoteFact::default()
          },
        };
        (branch.name.clone(), fact)
      })
      .collect(),
    stacks: report
      .stack_branches
      .iter()
      .filter_map(|stack| {
        let remote = stack.remote.as_ref()?;
        Some((stack.root.clone(), remote_fact(remote)))
      })
      .collect(),
  }
}

/// What a remote status says of the remote branch: its tip, whether it has the branch by content, what a push drops
pub fn remote_fact(remote: &RemoteStatusUpdate) -> RemoteFact {
  RemoteFact {
    remote_tip: remote.remote_tip.clone(),
    up_to_date: !remote.needs_push(),
    older_base: remote.older_base,
    known: true,
    drops: remote.commits_behind,
    others: remote.others_behind,
    homes: remote.moved_commits.iter().map(|moved| moved.home.clone()).collect::<BTreeSet<_>>().into_iter().collect(),
  }
}

#[cfg(test)]
#[path = "branch_table_test.rs"]
pub(crate) mod branch_table_test;
