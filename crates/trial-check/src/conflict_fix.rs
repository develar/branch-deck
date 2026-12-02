//! The fix of the conflicts of a sync: the regroup after which the conflicting branches apply cleanly, found by trial
//! builds (`check.rs`) and never written (openspec/specs/branch/conflict-fix/spec.md). Branch Deck offers it; the user, or an agent
//! with `brd group`, applies it.
//!
//! - **What a commit needs.** The commits it depends on by their lines (`dependencies.rs`), with their fixups and what
//!   they need in turn, that neither its branch nor the branches it is built on have; by the changed files (the missing
//!   commits) only when the lines name none, as for a modify/delete conflict.
//! - **Candidates**, each a move as `move_plan.rs` plans it (a whole issue by the issue groups, a part by a prefix):
//!   restack its branch on the branch whose stack holds what it needs; pull what it needs into its branch (from a branch
//!   stacked on it, from the unassigned commits, or from a branch where nothing that stays depends on it); move the
//!   commit and the commits of its branch that depend on it to that branch. Tried in this order.
//! - **A dangling reference** that a trial leaves (a name removed, a use left that a commit outside fixes) extends the
//!   candidate by that commit, so a fix needs no second round for it.
//! - **Verified.** A candidate is taken only when its trial build has more branches that apply cleanly and no branch that
//!   applied cleanly before fails. Among them the best by what the user notices: the failing branches, then the emptied
//!   branches, the commits that leave the group the user gave them, the rewritten subjects, the commits whose base
//!   changes (every commit of a branch whose stack changes, of the branches built on it too). A dependency is an order of
//!   landing, which a stack says: a commit leaves its group only where no restack fixes the conflict.
//! - **The direct answer first.** Each conflicting branch is restacked on the branch that holds what it needs, or on a
//!   chain of the branches that do: one trial, by the line dependencies alone, before the symbols are read. A restack
//!   onto a stack with a conflict that the answer leaves is left out, and of a partly verified answer only the restacks
//!   of the branches it fixes stay.
//! - **Conflicts before dangling references.** The trials of the conflicts look for no dangling reference, so a dangling
//!   reference never fails them; the dangling references are searched once the conflicts are done and time is left.
//! - **Bounded.** A number of trials per problem and in all, and a time from the start of the command; a trial cut by the
//!   time is thrown away, and a search cut short says so (`SearchState`) with the best plan so far.

use crate::check::{BranchCheck, CheckOutcome, CheckReport, CheckSession};
use crate::dangling_references::uses_added_declarations;
use crate::missing_commits::{changed_files, missing_commits};
use anyhow::{Result, anyhow};
use code_symbols::language::language_of as symbols_language_of;
use domain_types::rewrite::{AppliedConflictFix, RegroupPlan};
use git_executor::git_command_executor::GitCommandExecutor;
use history_rewrite::move_commits::move_result;
use history_rewrite::move_plan::plan_move;
use history_rewrite::regroup::{RegroupError, RegroupOptions, regroup_planned};
use history_rewrite::repository_lock::LockWait;
use history_rewrite::snapshot::Snapshot;
use history_rewrite::stack::stack_top;
use object_cache::cache::ObjectCache;
use object_cache::commit_lines::FileLines;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tracing::{debug, info, instrument};

/// How much the search may try
#[derive(Debug, Clone, Copy)]
pub struct FixBudget {
  /// Trial builds in all
  pub trials: usize,
  /// Trial builds for one problem, its extensions included
  pub trials_per_problem: usize,
  /// The time of the whole search from `FixRun::started`, the first check and the dependencies included
  pub time: Duration,
  /// Whether the search reads and fixes the dangling references too (`brd check --fix`), or the conflicts only (the
  /// app: its view of a conflict offers the component of its branch, and the landing gate proves a dangling reference)
  pub dangling: bool,
}

impl Default for FixBudget {
  /// The app's: a minute, which its Cancel can cut short, for the conflicts only
  fn default() -> Self {
    Self {
      trials: 24,
      trials_per_problem: 8,
      time: Duration::from_mins(1),
      dangling: false,
    }
  }
}

/// How a search runs: its budget, from when its time counts, what stops it and what it says on the way
pub struct FixRun<'a> {
  pub budget: FixBudget,
  /// The start of the time of the budget: the start of the command
  pub started: Instant,
  /// Stops the search before the next branch build
  pub cancel: &'a AtomicBool,
  /// A line for each phase and each trial (`brd check --fix` prints them on stderr)
  pub progress: &'a (dyn Fn(&str) + Sync),
}

impl FixRun<'_> {
  fn stopped(&self) -> bool {
    self.cancel.load(Ordering::Relaxed) || self.started.elapsed() >= self.budget.time
  }

  /// Why the search stops now
  fn stop_state(&self) -> SearchState {
    if self.cancel.load(Ordering::Relaxed) {
      SearchState::Canceled
    } else {
      SearchState::Budget
    }
  }

  fn say(&self, line: &str) {
    (self.progress)(&format!("{line} ({} s)", self.started.elapsed().as_secs()));
  }
}

/// Whether the search tried every candidate
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum SearchState {
  Complete,
  /// It stopped at the trial or time limit: another search may find more
  Budget,
  Canceled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum FixStepKind {
  /// `commits` leave the conflicting branch for `to`, the branch whose stack has what they need
  Move,
  /// `commits`, what the branch `to` needs, come into it from `from`
  PullIn,
  /// The branch `fixes` is stacked on `to`
  Restack,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct FixStep {
  pub kind: FixStepKind,
  /// Oldest first; empty for a restack
  pub commits: Vec<String>,
  /// The branches the commits leave, an unassigned commit leaves none; the old parent of a restack
  pub from: Vec<String>,
  pub to: String,
  /// The branch whose conflict or dangling reference the step is for
  pub fixes: String,
}

impl FixStep {
  /// The branches that hold what the step brings: the one a move or a restack goes to, whose stack has what the commits
  /// need; the ones a pull in takes the commits from (none for unassigned commits, which nothing lands)
  #[must_use]
  pub fn holder(&self) -> &[String] {
    match self.kind {
      FixStepKind::Move | FixStepKind::Restack => std::slice::from_ref(&self.to),
      FixStepKind::PullIn => &self.from,
    }
  }
}

/// Steps that belong together: they share a branch, and their plan alone has the result
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct FixComponent {
  pub steps: Vec<FixStep>,
  pub plan: RegroupPlan,
  /// The branches that conflicted (or had a dangling reference) and apply cleanly afterwards
  pub fixed: Vec<String>,
  /// The branches blocked by a parent before that apply cleanly afterwards
  pub unblocked: Vec<String>,
  /// The branches that have no commits afterwards
  pub emptied: Vec<String>,
  /// The branches stacked on an emptied one: built on its nearest ancestor with commits
  pub orphaned_children: Vec<String>,
  /// The subjects the plan rewrites
  pub rewritten: u32,
  /// The branches that hold what the steps bring (`FixStep::holder`), in the order of the steps: once a Safe Push lands
  /// them, the branches the fix is for have what they need from the baseline, without the fix
  pub holders: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct ConflictFix {
  /// The HEAD the fix is for
  pub head: String,
  /// What the fix was found for: HEAD, the issue groups, the stack parents and the oldest commit ahead of the
  /// baseline (`fingerprint`); an apply refuses another one
  pub fingerprint: String,
  pub components: Vec<FixComponent>,
  /// The branches that still conflict or have a dangling reference afterwards
  pub unresolved: Vec<String>,
  pub search: SearchState,
  pub trials: u32,
}

/// A candidate: where the commits go, and the stack parents it sets
#[derive(Debug, Clone, Default)]
struct Change {
  /// Commit id -> the branch it goes to
  moves: BTreeMap<String, String>,
  /// Child -> parent
  restacks: BTreeMap<String, String>,
  steps: Vec<FixStep>,
}

impl Change {
  /// The move of `commits` to `to`, as one step of `kind` for the problem of `fixes`
  fn moving(kind: FixStepKind, commits: Vec<String>, from: Vec<String>, to: &str, fixes: &str) -> Self {
    let mut change = Self::default();
    change.add_move(kind, commits, from, to, fixes);
    change
  }

  fn add_move(&mut self, kind: FixStepKind, commits: Vec<String>, from: Vec<String>, to: &str, fixes: &str) {
    for id in &commits {
      self.moves.insert(id.clone(), to.to_string());
    }
    self.steps.push(FixStep {
      kind,
      commits,
      from,
      to: to.to_string(),
      fixes: fixes.to_string(),
    });
  }

  fn merged(&self, other: &Self) -> Option<Self> {
    let mut merged = self.clone();
    for (id, target) in &other.moves {
      if merged.moves.insert(id.clone(), target.clone()).is_some_and(|previous| previous != *target) {
        return None;
      }
    }
    for (child, parent) in &other.restacks {
      if merged.restacks.insert(child.clone(), parent.clone()).is_some_and(|previous| previous != *parent) {
        return None;
      }
    }
    // a candidate of a later round carries what an earlier one did (a restack of the chain it builds on, a commit it
    // moves along): a step whose effect the change has already is no step of the fix again
    for step in &other.steps {
      if !self.has_effect_of(step) && !merged.steps.contains(step) {
        merged.steps.push(step.clone());
      }
    }
    Some(merged)
  }

  /// The change already does what `step` does: restacks its branch on the same parent, or moves each of its commits to
  /// the same branch
  fn has_effect_of(&self, step: &FixStep) -> bool {
    match step.kind {
      FixStepKind::Restack => self.restacks.get(&step.fixes) == Some(&step.to),
      FixStepKind::Move | FixStepKind::PullIn => !step.commits.is_empty() && step.commits.iter().all(|id| self.moves.get(id) == Some(&step.to)),
    }
  }
}

/// The line dependencies of the commits ahead of the baseline, by position (oldest first)
struct Graph {
  ids: Vec<String>,
  position: HashMap<String, usize>,
  /// Position -> the older commits it depends on, and its fixup unit
  needs: Vec<Vec<usize>>,
  /// Position -> the newer commits that depend on it, and its fixup unit
  needed_by: Vec<Vec<usize>>,
  /// Position -> the older commits it needs by symbols (`symbol_dependencies`, `branchdeck.symbols on`): a move must
  /// not leave a use without its declaration
  uses: Vec<Vec<usize>>,
  /// Position -> the newer commits that need it by symbols
  used_by: Vec<Vec<usize>>,
  /// The edges by symbols are read: the regular expressions of `uses_added_declarations` decide only the files of the
  /// languages without a grammar
  by_symbols: bool,
  /// Commit id -> the files it changes, old paths of renames included
  files_of: HashMap<String, HashSet<String>>,
}

/// What a report says of the branches
struct Facts<'a> {
  report: &'a CheckReport,
  group_of: HashMap<&'a str, Option<&'a str>>,
  /// Only the conflicts count: the trials of the conflicts look for no dangling reference
  conflicts_only: bool,
}

impl<'a> Facts<'a> {
  fn new(report: &'a CheckReport) -> Self {
    Self {
      report,
      group_of: report.regroup.commits.iter().map(|commit| (commit.id.as_str(), commit.group.as_deref())).collect(),
      conflicts_only: false,
    }
  }

  fn of_conflicts(report: &'a CheckReport) -> Self {
    Self {
      conflicts_only: true,
      ..Self::new(report)
    }
  }

  fn branch(&self, name: &str) -> Option<&'a BranchCheck> {
    self.report.branches.iter().find(|check| check.name == name)
  }

  fn group(&self, id: &str) -> Option<&'a str> {
    self.group_of.get(id).copied().flatten()
  }

  /// The branch and the branches it is built on, nearest first
  fn chain(&self, name: &str) -> Vec<&'a str> {
    let mut chain: Vec<&'a str> = Vec::new();
    let mut current = self.branch(name).map(|check| check.name.as_str());
    while let Some(branch) = current.filter(|branch| !chain.contains(branch)) {
      chain.push(branch);
      current = self.branch(branch).and_then(|check| check.built_on.as_deref());
    }
    chain
  }

  /// Whether `name` is built on `ancestor`, at any depth
  fn is_built_on(&self, name: &str, ancestor: &str) -> bool {
    self.chain(name).iter().skip(1).any(|branch| *branch == ancestor)
  }

  fn is_clean(&self, check: &BranchCheck) -> bool {
    matches!(check.outcome, CheckOutcome::Ok { .. }) && (self.conflicts_only || self.confirmed_dangling(&check.name).is_empty())
  }

  /// `(removed_by, fixed_by)` of the dangling references of `branch` that a commit proves
  fn confirmed_dangling(&self, branch: &str) -> Vec<(&'a str, &'a str)> {
    self
      .report
      .dangling
      .get(branch)
      .into_iter()
      .flatten()
      .filter(|reference| reference.is_confirmed())
      .filter_map(|reference| Some((reference.removed_by.as_str(), reference.fixed_by.as_deref()?)))
      .collect()
  }

  fn bad_count(&self) -> usize {
    self.report.branches.iter().filter(|check| !self.is_clean(check)).count()
  }

  /// The branches with a conflict or a proven dangling reference: the conflicts first (git refuses them, a dangling
  /// reference is a heuristic of a failing build), each in build order
  fn problems(&self) -> Vec<&'a BranchCheck> {
    let conflicts = self.report.branches.iter().filter(|check| matches!(check.outcome, CheckOutcome::Conflict { .. }));
    let dangling = self
      .report
      .branches
      .iter()
      .filter(|check| !self.conflicts_only && matches!(check.outcome, CheckOutcome::Ok { .. }) && !self.confirmed_dangling(&check.name).is_empty());
    conflicts.chain(dangling).collect()
  }

  /// The branches whose build a change can alter: the ones it names and every branch built on them
  fn affected_by(&self, change: &Change) -> Vec<String> {
    let named: BTreeSet<&str> = change
      .moves
      .values()
      .map(String::as_str)
      .chain(change.restacks.iter().flat_map(|(child, parent)| [child.as_str(), parent.as_str()]))
      .chain(change.steps.iter().flat_map(|step| step.from.iter().chain([&step.to, &step.fixes]).map(String::as_str)))
      .chain(change.moves.keys().filter_map(|id| self.group(id)))
      .collect();
    self
      .report
      .branches
      .iter()
      .filter(|check| self.chain(&check.name).iter().any(|branch| named.contains(branch)))
      .map(|check| check.name.clone())
      .collect()
  }
}

/// How good a verified candidate is, the least first: the failing branches, the emptied branches, the commits that leave
/// the group the user gave them, the rewritten subjects, the commits whose base changes (every commit of a restacked
/// branch and of the branches built on it, and the unassigned commits a branch takes)
type Score = (usize, usize, usize, usize, usize);

// the search of a fix lives in its own module: it only runs the trial builds of the session (`check.rs`)
impl CheckSession {
  /// The regroup after which the branches that conflict now (or have a proven dangling reference) apply cleanly, as far
  /// as the budget of `run` lets the search go; on top of `base_plan` when given, whose check `base_report` is when the
  /// caller has it. Trial builds only: writes commit objects and the object cache
  #[instrument(skip_all)]
  pub fn find_conflict_fix(&self, base_plan: Option<&RegroupPlan>, base_report: Option<CheckReport>, run: &FixRun<'_>) -> Result<ConflictFix, RegroupError> {
    let base_plan = base_plan.cloned().unwrap_or_default();
    let base_report = match base_report {
      Some(report) => report,
      // the conflicts only: no dangling reference of any branch is read
      None if !run.budget.dangling => self.check_only(Some(&base_plan), None, Some(&[]))?,
      None => self.check_only(Some(&base_plan), None, None)?,
    };
    let mut search = Search {
      session: self,
      base_plan: &base_plan,
      run,
      lines: self.changed_lines()?,
      graph: None,
      change: Change::default(),
      report: base_report.clone(),
      trials: 0,
      state: SearchState::Complete,
      tried: HashSet::new(),
    };
    let base_facts = Facts::new(&base_report);
    if base_facts.problems().is_empty() {
      return Ok(search.finish(&base_report, Vec::new()));
    }
    run.say(&format!("base check: {}", describe_problems(&base_facts)));
    search.direct()?;
    search.rounds(true)?;
    if run.budget.dangling {
      search.dangling()?;
    }
    let components = self.components(&base_plan, &base_report, &search.report, &search.change, &mut search.trials, run)?;
    Ok(search.finish(&base_report, components))
  }

  /// The dependencies of the commits ahead of the baseline by their lines, and with `symbols` by the names they declare
  /// and use (`branchdeck.symbols on`, read once per session)
  fn dependency_graph(&self, symbols: bool) -> Result<Graph, RegroupError> {
    let commits = &self.snapshot().commits;
    let ids: Vec<String> = commits.iter().map(|commit| commit.id.clone()).collect();
    let position: HashMap<String, usize> = ids.iter().enumerate().map(|(index, id)| (id.clone(), index)).collect();
    let line = self.line_graph()?;
    let mut needs = line.needs.clone();
    let mut needed_by: Vec<Vec<usize>> = vec![Vec::new(); ids.len()];
    for (from, older) in line.needs.iter().enumerate() {
      for &to in older {
        needed_by[to].push(from);
      }
    }
    // a fixup unit moves whole: its members need each other
    for (member, others) in line.unit.iter().enumerate() {
      needs[member].extend(others);
      needed_by[member].extend(others);
    }
    let mut uses: Vec<Vec<usize>> = vec![Vec::new(); ids.len()];
    let mut used_by: Vec<Vec<usize>> = vec![Vec::new(); ids.len()];
    let symbols = if symbols { self.symbol_graph()? } else { None };
    for edge in symbols.iter().flat_map(|graph| &graph.edges).filter(|edge| edge.from < ids.len() && edge.to < ids.len()) {
      uses[edge.from].push(edge.to);
      used_by[edge.to].push(edge.from);
    }
    Ok(Graph {
      ids,
      position,
      needs,
      needed_by,
      uses,
      used_by,
      by_symbols: symbols.is_some(),
      files_of: changed_files(self.commit_diffs()?),
    })
  }

  /// The regroup of `change` on top of `base_plan`: each target's commits as `plan_move` moves them, and the stack
  /// parents it sets
  fn plan_of(&self, base_plan: &RegroupPlan, change: &Change) -> Result<RegroupPlan, RegroupError> {
    let mut plan = base_plan.clone();
    let mut by_target: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for (id, target) in &change.moves {
      by_target.entry(target.as_str()).or_default().push(id.clone());
    }
    for (target, ids) in by_target {
      // a restacked target keeps its new parent in the path
      let path = change.restacks.get(target).map_or_else(|| target.to_string(), |parent| format!("{parent}/{target}"));
      merge_plan(&mut plan, plan_move(self.snapshot(), &ids, Some(&path))?);
    }
    for (child, parent) in &change.restacks {
      // the restack replaces a parent that the base plan gave the child, or its unstack: its commits go to the new path
      plan.unstack.retain(|branch| branch != child);
      let new_path = format!("{parent}/{child}");
      let replaced: Vec<String> = plan
        .branches
        .keys()
        .filter(|path| **path != new_path && path.rsplit('/').next() == Some(child.as_str()) && path.contains('/'))
        .cloned()
        .collect();
      let mut ids: Vec<String> = replaced.iter().filter_map(|path| plan.branches.remove(path)).flatten().collect();
      let entry = plan.branches.entry(new_path).or_default();
      ids.retain(|id| !entry.contains(id));
      entry.extend(ids);
    }
    Ok(plan)
  }

  /// The steps grouped into components by the branches they touch; each component's plan alone is checked when there
  /// are several and the budget has room for their trials, and the components merge into one when one alone doesn't keep
  /// its result
  fn components(
    &self,
    base_plan: &RegroupPlan,
    base: &CheckReport,
    report: &CheckReport,
    change: &Change,
    trials: &mut u32,
    run: &FixRun<'_>,
  ) -> Result<Vec<FixComponent>, RegroupError> {
    if change.steps.is_empty() {
      return Ok(Vec::new());
    }
    let mut groups: Vec<Vec<FixStep>> = Vec::new();
    for step in &change.steps {
      let touches = |other: &FixStep| {
        let names = |step: &FixStep| -> BTreeSet<String> { step.from.iter().chain([&step.to, &step.fixes]).cloned().collect() };
        !names(step).is_disjoint(&names(other)) || step.commits.iter().any(|id| other.commits.contains(id))
      };
      let joined: Vec<usize> = groups.iter().enumerate().filter(|(_, group)| group.iter().any(touches)).map(|(index, _)| index).collect();
      let mut group = vec![step.clone()];
      for index in joined.into_iter().rev() {
        let mut other = groups.remove(index);
        other.append(&mut group);
        group = other;
      }
      groups.push(group);
    }
    let whole = |steps: Vec<FixStep>| -> Result<FixComponent, RegroupError> {
      let plan = self.plan_of(base_plan, &change_of(&steps, change))?;
      Ok(component(base, report, steps, plan))
    };
    if groups.len() == 1 {
      return Ok(vec![whole(groups.remove(0))?]);
    }
    // out of budget: the whole change is one component, unverified in parts
    if run.stopped() || *trials as usize + groups.len() > run.budget.trials {
      return Ok(vec![whole(change.steps.clone())?]);
    }
    let fixed_by_all = component(base, report, Vec::new(), RegroupPlan::default()).fixed;
    let mut components = Vec::with_capacity(groups.len());
    // a search of the conflicts only reads no dangling reference of a part either
    let dangling_of: Option<&[String]> = if run.budget.dangling { None } else { Some(&[]) };
    for steps in groups {
      let plan = self.plan_of(base_plan, &change_of(&steps, change))?;
      *trials += 1;
      let Some(alone) = self.check_until(Some(&plan), None, dangling_of, &|| run.stopped())? else {
        return Ok(vec![whole(change.steps.clone())?]);
      };
      let part = component(base, &alone, steps, plan);
      // a part that alone doesn't fix what it fixes with the others is no part
      let lost = part.steps.iter().any(|step| fixed_by_all.contains(&step.fixes) && !part.fixed.contains(&step.fixes));
      if lost {
        return Ok(vec![whole(change.steps.clone())?]);
      }
      components.push(part);
    }
    Ok(components)
  }
}

/// What a trial gave
enum Trial {
  Report(Box<CheckReport>),
  /// The candidate has no plan, or a trial built its change already: not tried
  Unplanned,
  /// The check failed: tried, and no answer
  Failed,
  /// The time or a cancel cut it; the search stops
  Stopped,
}

/// A search in progress: the change so far, the report of its last taken trial, the trials it ran
struct Search<'s> {
  session: &'s CheckSession,
  base_plan: &'s RegroupPlan,
  run: &'s FixRun<'s>,
  lines: &'s HashMap<String, Vec<FileLines>>,
  /// The dependencies with the symbols, read when the direct answer is not enough
  graph: Option<Graph>,
  change: Change,
  report: CheckReport,
  trials: u32,
  state: SearchState,
  /// The changes tried so far, with what their trial looked for: a candidate of a later round that comes to a change a
  /// trial already built (the direct answer's restack of the branch, a candidate of two problems) is not built again
  tried: HashSet<String>,
}

/// The facts of `report` as the phase counts them
fn facts_of(report: &CheckReport, conflicts_only: bool) -> Facts<'_> {
  if conflicts_only { Facts::of_conflicts(report) } else { Facts::new(report) }
}

impl Search<'_> {
  /// The trial build of `merged`; a trial of the conflicts looks for no dangling reference, one of the dangling
  /// references only in `affected`. The dangling references it doesn't look for stay as the current report has them
  fn trial(&mut self, merged: &Change, conflicts_only: bool, affected: &[String]) -> Trial {
    if self.run.stopped() {
      return Trial::Stopped;
    }
    let Ok(plan) = self.session.plan_of(self.base_plan, merged) else {
      return Trial::Unplanned;
    };
    if !self.tried.insert(format!("{conflicts_only} {:?} {:?} {affected:?}", merged.moves, merged.restacks)) {
      return Trial::Unplanned;
    }
    let dangling_of: &[String] = if conflicts_only { &[] } else { affected };
    let run = self.run;
    match self.session.check_until(Some(&plan), None, Some(dangling_of), &|| run.stopped()) {
      Ok(Some(mut trial)) => {
        for (branch, references) in &self.report.dangling {
          if conflicts_only || !affected.contains(branch) {
            trial.dangling.insert(branch.clone(), references.clone());
          }
        }
        Trial::Report(Box::new(trial))
      }
      Ok(None) => Trial::Stopped,
      Err(_) => Trial::Failed,
    }
  }

  /// The line of a trial of `candidate` for the problem of `branch`
  fn say_trial(&self, branch: &str, candidate: &Change, current: &Facts, trial: Option<&Facts>, verified: bool) {
    let outcome = match trial {
      None => "failed".to_string(),
      Some(_) if verified => "verified".to_string(),
      Some(trial) => match trial.branch(branch).map(|check| &check.outcome) {
        Some(CheckOutcome::Conflict { files, .. }) => format!("{branch} conflicts in {} {}", files.len(), plural(files.len(), "file", "files")),
        _ => current
          .report
          .branches
          .iter()
          .find(|check| current.is_clean(check) && trial.branch(&check.name).is_some_and(|after| !trial.is_clean(after)))
          .map_or_else(|| "no better".to_string(), |broken| format!("breaks {}", broken.name)),
      },
    };
    self
      .run
      .say(&format!("trial {}/{}: {} … {outcome}", self.trials, self.run.budget.trials, describe_change(candidate)));
  }

  /// The direct answer: each conflicting branch restacked on the branch that holds the commits it needs (or on a chain
  /// of them), by the line dependencies alone, in one trial. A restack onto a stack with a conflict that the answer
  /// leaves is left out; of an answer that fixes only some of the branches, the restacks of those are tried again
  /// alone, so the rounds search the others on the base they have
  fn direct(&mut self) -> Result<(), RegroupError> {
    let graph = self.session.dependency_graph(false)?;
    let report = self.report.clone();
    let facts = Facts::of_conflicts(&report);
    let mut restacks: Vec<(String, Change)> = Vec::new();
    for problem in facts.problems() {
      let CheckOutcome::Conflict { commit, files } = &problem.outcome else { continue };
      if let Some(restack) = restack_on_needs(&facts, problem, commit, files, &graph) {
        restacks.push((problem.name.clone(), restack));
      }
    }
    loop {
      let restacked: HashSet<String> = restacks.iter().map(|(name, _)| name.clone()).collect();
      let count = restacks.len();
      restacks.retain(|(_, change)| !builds_on_a_conflict(&facts, change, &restacked));
      if restacks.len() == count {
        break;
      }
    }
    let mut best: Option<(Change, CheckReport)> = None;
    while !restacks.is_empty() {
      let mut direct = Change::default();
      for (_, restack) in &restacks {
        if let Some(merged) = direct.merged(restack) {
          direct = merged;
        }
      }
      let first = restacks[0].0.clone();
      if self.trials as usize >= self.run.budget.trials {
        self.state = SearchState::Budget;
        break;
      }
      let affected = facts.affected_by(&direct);
      let trial = match self.trial(&direct, true, &affected) {
        Trial::Report(trial) => *trial,
        Trial::Unplanned => break,
        Trial::Failed => {
          self.trials += 1;
          self.say_trial(&first, &direct, &facts, None, false);
          break;
        }
        Trial::Stopped => {
          self.state = self.run.stop_state();
          break;
        }
      };
      self.trials += 1;
      let trial_facts = Facts::of_conflicts(&trial);
      let verified = score_of(&facts, &trial_facts, &direct).is_some();
      self.say_trial(&first, &direct, &facts, Some(&trial_facts), verified);
      let count = restacks.len();
      restacks.retain(|(name, _)| trial_facts.branch(name).is_none_or(|check| trial_facts.is_clean(check)));
      if verified {
        debug!(fixed = restacks.len(), of = count, "verified the direct answer");
        best = Some((direct, trial));
      }
      if restacks.len() == count {
        break;
      }
    }
    if let Some((direct, trial)) = best {
      self.change = direct;
      self.report = trial;
    }
    Ok(())
  }

  /// The search of the problems the direct answer left: of the conflicts, or of the dangling references
  fn rounds(&mut self, conflicts_only: bool) -> Result<(), RegroupError> {
    if self.state != SearchState::Complete || facts_of(&self.report, conflicts_only).problems().is_empty() {
      return Ok(());
    }
    let graph = match self.graph.take() {
      Some(graph) => graph,
      None => self.session.dependency_graph(true)?,
    };
    self.rounds_with(&graph, conflicts_only);
    self.graph = Some(graph);
    Ok(())
  }

  fn rounds_with(&mut self, graph: &Graph, conflicts_only: bool) {
    let budget = self.run.budget;
    // the problems no candidate fixed, by branch and commit: not tried again while the report keeps them
    let mut given_up: HashSet<(String, String)> = HashSet::new();
    'rounds: loop {
      let report = self.report.clone();
      let facts = facts_of(&report, conflicts_only);
      let problem = facts
        .problems()
        .into_iter()
        .find(|check| !given_up.contains(&(check.name.clone(), problem_commit(&facts, check))));
      let Some(problem) = problem else { break };
      let key = (problem.name.clone(), problem_commit(&facts, problem));
      let mut best: Option<(Score, Change, CheckReport)> = None;
      let mut problem_trials = 0;
      let mut pending: Vec<Change> = candidates(&facts, problem, graph, self.lines, &self.change);
      while let Some(candidate) = pending.pop() {
        if self.trials as usize >= budget.trials {
          self.state = SearchState::Budget;
          break 'rounds;
        }
        if problem_trials >= budget.trials_per_problem {
          self.state = SearchState::Budget;
          break;
        }
        let Some(merged) = self.change.merged(&candidate) else { continue };
        let affected = facts.affected_by(&merged);
        let trial = match self.trial(&merged, conflicts_only, &affected) {
          Trial::Report(trial) => *trial,
          Trial::Unplanned => continue,
          Trial::Failed => {
            self.trials += 1;
            problem_trials += 1;
            self.say_trial(&problem.name, &candidate, &facts, None, false);
            continue;
          }
          Trial::Stopped => {
            self.state = self.run.stop_state();
            break 'rounds;
          }
        };
        self.trials += 1;
        problem_trials += 1;
        let trial_facts = facts_of(&trial, conflicts_only);
        // what the branch it fills still needs, a dangling reference's fix or a new conflict's commits: take it along
        if let Some(extension) = extension(&trial_facts, &candidate, &merged, graph) {
          pending.push(extension);
        }
        let score = score_of(&facts, &trial_facts, &merged);
        self.say_trial(&problem.name, &candidate, &facts, Some(&trial_facts), score.is_some());
        let Some(score) = score else { continue };
        debug!(branch = %problem.name, ?score, steps = merged.steps.len(), elapsed = ?self.run.started.elapsed(), "verified a candidate");
        if best.as_ref().is_none_or(|(best_score, _, _)| score < *best_score) {
          best = Some((score, merged, trial));
        }
      }
      match best {
        Some((_, merged, trial)) => {
          self.change = merged;
          self.report = trial;
        }
        None => {
          given_up.insert(key);
        }
      }
    }
  }

  /// The dangling references, once the conflicts are done and time is left: the trials of the conflicts did not look
  /// for them, so the report of the change so far gets them (no build again), then their rounds
  fn dangling(&mut self) -> Result<(), RegroupError> {
    if self.state != SearchState::Complete {
      return Ok(());
    }
    if !self.change.steps.is_empty() {
      if self.run.stopped() {
        self.state = self.run.stop_state();
        return Ok(());
      }
      self.report.dangling = self.session.dangling_of_report(&self.report)?;
    }
    let facts = Facts::new(&self.report);
    if facts.problems().iter().any(|check| matches!(check.outcome, CheckOutcome::Ok { .. })) {
      self.run.say(&format!("dangling references: {}", describe_problems(&facts)));
    }
    self.rounds(false)
  }

  fn finish(self, base: &CheckReport, components: Vec<FixComponent>) -> ConflictFix {
    let facts = Facts::new(&self.report);
    ConflictFix {
      head: base.head.clone(),
      fingerprint: fingerprint(self.session.snapshot()),
      components,
      unresolved: facts.problems().iter().map(|check| check.name.clone()).collect(),
      search: self.state,
      trials: self.trials,
    }
  }
}

const fn plural<'a>(count: usize, one: &'a str, many: &'a str) -> &'a str {
  if count == 1 { one } else { many }
}

/// "2 conflicting branches, 1 with a dangling reference"
fn describe_problems(facts: &Facts) -> String {
  let problems = facts.problems();
  let conflicts = problems.iter().filter(|check| matches!(check.outcome, CheckOutcome::Conflict { .. })).count();
  let dangling = problems.len() - conflicts;
  let mut parts = Vec::new();
  if conflicts > 0 {
    parts.push(format!("{conflicts} conflicting {}", plural(conflicts, "branch", "branches")));
  }
  if dangling > 0 {
    parts.push(format!("{dangling} {} a dangling reference", plural(dangling, "branch with", "branches with")));
  }
  parts.join(", ")
}

/// "restack live-lane on lane-run-on-teamcity, move 2 commits of other to feature"
fn describe_change(change: &Change) -> String {
  let commits = |count: usize| format!("{count} {}", plural(count, "commit", "commits"));
  change
    .steps
    .iter()
    .map(|step| match step.kind {
      FixStepKind::Restack => format!("restack {} on {}", step.fixes, step.to),
      FixStepKind::Move => format!("move {} of {} to {}", commits(step.commits.len()), step.from.join(", "), step.to),
      FixStepKind::PullIn => format!("pull {} into {}", commits(step.commits.len()), step.to),
    })
    .collect::<Vec<_>>()
    .join(", ")
}

/// The restack of `branch` on the branch that holds every owner of what it needs (`stack_top`), or else on a chain of
/// the owners: each stacked on the one with the older commits, when it stays in its stack, and `branch` on the last.
/// A branch stacked on a parent of its own (not on the stack of the top) keeps it: the ancestor that leaves the top's
/// stack is restacked instead (`fork_child`), so the branch gets what it needs and keeps what its parents give it
fn restack_on_owners(facts: &Facts, graph: &Graph, branch: &BranchCheck, owners: &BTreeSet<&str>) -> Option<Change> {
  let restack = |change: &mut Change, child: &str, parent: &str, from: Option<&String>| {
    change.restacks.insert(child.to_string(), parent.to_string());
    change.steps.push(FixStep {
      kind: FixStepKind::Restack,
      commits: Vec::new(),
      from: from.into_iter().cloned().collect(),
      to: parent.to_string(),
      fixes: child.to_string(),
    });
  };
  if owners.is_empty() || owners.contains(branch.name.as_str()) || owners.iter().any(|owner| facts.is_built_on(owner, &branch.name)) {
    return None;
  }
  let mut change = Change::default();
  if let Some(top) = stack_top(owners, |owner| facts.chain(owner)) {
    let moved = fork_child(facts, branch, top)?;
    restack(&mut change, &moved.name, top, moved.built_on.as_ref());
    return Some(change);
  }
  // the owners in the order of their oldest commits
  let oldest = |owner: &str| {
    facts
      .branch(owner)
      .and_then(|check| check.commits.iter().filter_map(|id| graph.position.get(id)).min().copied())
      .unwrap_or(usize::MAX)
  };
  let mut chain: Vec<&str> = owners.iter().copied().collect();
  chain.sort_by_key(|owner| oldest(owner));
  for pair in chain.windows(2) {
    let (parent, child) = (pair[0], pair[1]);
    if facts.is_built_on(child, parent) {
      continue;
    }
    let child_check = facts.branch(child)?;
    // the child stays in its stack: what it is built on is below the parent
    let stays = child_check.built_on.as_deref().is_none_or(|old| facts.chain(parent).contains(&old));
    if !stays || facts.is_built_on(parent, child) {
      return None;
    }
    restack(&mut change, child, parent, child_check.built_on.as_ref());
  }
  let last = chain.last()?;
  let moved = fork_child(facts, branch, last)?;
  restack(&mut change, &moved.name, last, moved.built_on.as_ref());
  Some(change)
}

/// `branch`, or the ancestor of it whose parent is in the stack of `target` (none: the root of its stack): the branch
/// a restack on `target` moves, so that `branch` keeps the parents it has above that stack; `None` when that ancestor is
/// `target` itself or built on it
fn fork_child<'a>(facts: &Facts<'a>, branch: &'a BranchCheck, target: &str) -> Option<&'a BranchCheck> {
  let below_target: HashSet<&str> = facts.chain(target).into_iter().collect();
  let moved = facts
    .chain(&branch.name)
    .into_iter()
    .filter_map(|name| facts.branch(name))
    .find(|check| check.built_on.as_deref().is_none_or(|parent| below_target.contains(parent)))
    .unwrap_or(branch);
  (moved.name != target && !facts.is_built_on(&moved.name, target)).then_some(moved)
}

/// The direct answer for the conflict of `branch` at `commit`: the branch restacked on what holds the commits it needs,
/// when an owner holds each of them; its other commits stay in it, as the user grouped them
fn restack_on_needs(facts: &Facts, branch: &BranchCheck, commit: &str, files: &[String], graph: &Graph) -> Option<Change> {
  let present: HashSet<&str> = facts.chain(&branch.name).into_iter().collect();
  let mut needed = needed_commits(facts, graph, commit, &present);
  if needed.is_empty() {
    needed = missing_commits(facts.report, branch, commit, files, &graph.files_of);
  }
  if needed.is_empty() || needed.iter().any(|id| facts.group(id).is_none()) {
    return None;
  }
  let owners: BTreeSet<&str> = needed.iter().filter_map(|id| facts.group(id)).collect();
  restack_on_owners(facts, graph, branch, &owners)
}

/// Whether `change` restacks a branch onto a stack with a conflict of a branch that `restacked` (the branches the
/// direct answer restacks) leaves as it is: that restack would build on the conflict
fn builds_on_a_conflict(facts: &Facts, change: &Change, restacked: &HashSet<String>) -> bool {
  change.restacks.values().any(|parent| {
    facts
      .chain(parent)
      .into_iter()
      .any(|name| !restacked.contains(name) && facts.branch(name).is_some_and(|check| matches!(check.outcome, CheckOutcome::Conflict { .. })))
  })
}

/// The commit a problem is about: the conflicting commit, or the first commit a dangling reference names
fn problem_commit(facts: &Facts, check: &BranchCheck) -> String {
  match &check.outcome {
    CheckOutcome::Conflict { commit, .. } => commit.clone(),
    _ => facts
      .confirmed_dangling(&check.name)
      .first()
      .map_or_else(String::new, |(removed_by, _)| (*removed_by).to_string()),
  }
}

/// The changed lines of `id` that `uses_added_declarations` reads: with the edges by symbols, only the files of the
/// languages without a grammar
fn regex_lines<'a>(graph: &Graph, lines: &'a HashMap<String, Vec<FileLines>>, id: &str) -> impl Iterator<Item = &'a FileLines> + Clone {
  let by_symbols = graph.by_symbols;
  lines
    .get(id)
    .into_iter()
    .flatten()
    .filter(move |file| !by_symbols || symbols_language_of(&file.path).is_none())
}

/// The commit `commit` of `branch` and the commits of the branch that depend on it, by their lines or by the names it
/// declares, oldest first
fn dependents_in(graph: &Graph, lines: &HashMap<String, Vec<FileLines>>, branch: &BranchCheck, commit: &str) -> Vec<String> {
  let own: HashSet<&str> = branch.commits.iter().map(String::as_str).collect();
  let mut moved: BTreeSet<usize> = BTreeSet::new();
  let mut pending: Vec<usize> = graph.position.get(commit).copied().into_iter().collect();
  while let Some(position) = pending.pop() {
    if moved.insert(position) {
      // by lines, and by the names it adds
      let dependents = graph.needed_by[position].iter().chain(&graph.used_by[position]);
      pending.extend(dependents.copied().filter(|other| own.contains(graph.ids[*other].as_str())));
    }
  }
  // a commit that stays and uses a name the moved ones add would lose its declaration: by the lines, for the
  // languages the edges by symbols don't read
  loop {
    let moved_lines = moved.iter().flat_map(|position| regex_lines(graph, lines, &graph.ids[*position]));

    let users: Vec<usize> = branch
      .commits
      .iter()
      .filter_map(|id| graph.position.get(id).copied())
      .filter(|position| !moved.contains(position))
      .filter(|position| uses_added_declarations(moved_lines.clone(), regex_lines(graph, lines, &graph.ids[*position])))
      .collect();
    if users.is_empty() {
      break;
    }
    moved.extend(users);
  }
  moved.into_iter().map(|position| graph.ids[position].clone()).collect()
}

/// Whether `needed` can leave its branches for `target`: no commit left in them, or in a branch built on them other
/// than `target` and the branches built on it, depends on one of them by its lines or by a name it declares
fn movable(facts: &Facts, graph: &Graph, lines: &HashMap<String, Vec<FileLines>>, needed: &[String], target: &str) -> bool {
  let needed_positions: HashSet<usize> = needed.iter().filter_map(|id| graph.position.get(id).copied()).collect();
  let owners: BTreeSet<&str> = needed.iter().filter_map(|id| facts.group(id)).collect();
  let holds = |group: &str| group != target && !facts.is_built_on(group, target) && owners.iter().any(|owner| group == *owner || facts.is_built_on(group, owner));
  let staying: Vec<usize> = (0..graph.ids.len())
    .filter(|position| !needed_positions.contains(position))
    .filter(|position| facts.group(&graph.ids[*position]).is_some_and(holds))
    .collect();
  let depends = staying
    .iter()
    .any(|position| graph.needs[*position].iter().chain(&graph.uses[*position]).any(|to| needed_positions.contains(to)));
  if depends {
    return false;
  }
  let moved_lines = needed.iter().flat_map(|id| regex_lines(graph, lines, id));
  !uses_added_declarations(moved_lines, staying.iter().flat_map(|position| regex_lines(graph, lines, &graph.ids[*position])))
}

/// The candidates for the problem of `branch`, the one to try first last
fn candidates(facts: &Facts, branch: &BranchCheck, graph: &Graph, lines: &HashMap<String, Vec<FileLines>>, done: &Change) -> Vec<Change> {
  let present: HashSet<&str> = facts.chain(&branch.name).into_iter().collect();
  let mut candidates: Vec<Change> = Vec::new();
  match &branch.outcome {
    CheckOutcome::Conflict { commit, files } => {
      let mut needed = needed_commits(facts, graph, commit, &present);
      if needed.is_empty() {
        needed = missing_commits(facts.report, branch, commit, files, &graph.files_of);
      }
      if needed.is_empty() {
        return candidates;
      }
      let owners: BTreeSet<&str> = needed.iter().filter_map(|id| facts.group(id)).collect();
      let unassigned: Vec<String> = needed.iter().filter(|id| facts.group(id).is_none()).cloned().collect();
      let top = stack_top(&owners, |owner| facts.chain(owner));

      // move the commit, and what of its branch depends on it, to that branch, the unassigned commits it needs too
      if let Some(top) = top.filter(|top| *top != branch.name) {
        let moved = dependents_in(graph, lines, branch, commit);
        if moved.len() < branch.commits.len() {
          let mut change = Change::default();
          if !unassigned.is_empty() {
            change.add_move(FixStepKind::PullIn, unassigned.clone(), Vec::new(), top, &branch.name);
          }
          change.add_move(FixStepKind::Move, moved, vec![branch.name.clone()], top, &branch.name);
          candidates.push(change);
        }
      }

      // pull what it needs into the branch, when nothing left behind depends on it
      if needed.len() <= 6 && movable(facts, graph, lines, &needed, &branch.name) {
        let from = owners.iter().map(|owner| (*owner).to_string()).collect();
        candidates.push(Change::moving(FixStepKind::PullIn, needed.clone(), from, &branch.name, &branch.name));
      }

      // restack the branch on the branch that has what it needs, or on a chain of the branches that do: its commits stay
      // in the group the user gave them, only the base of its pull request changes
      if unassigned.is_empty()
        && let Some(change) = restack_on_owners(facts, graph, branch, &owners)
      {
        candidates.push(change);
      }
    }
    CheckOutcome::Ok { .. } => {
      let references = facts.confirmed_dangling(&branch.name);
      // the commit that fixes the use comes into the branch
      let fixes: Vec<&str> = references.iter().map(|(_, fixed_by)| *fixed_by).collect();
      if let Some(change) = pull_in_change(facts, graph, &fixes, &branch.name, done) {
        candidates.push(change);
      }
      // or the commits that remove the declarations go to the branch whose stack has the fixes
      let owners: BTreeSet<&str> = fixes.iter().filter_map(|id| facts.group(id)).collect();
      if fixes.iter().all(|id| facts.group(id).is_some())
        && let Some(top) = stack_top(&owners, |owner| facts.chain(owner)).filter(|top| *top != branch.name)
      {
        let mut moved: BTreeSet<String> = BTreeSet::new();
        for (removed_by, _) in &references {
          moved.extend(dependents_in(graph, lines, branch, removed_by));
        }
        if moved.len() < branch.commits.len() {
          let moved: Vec<String> = graph.ids.iter().filter(|id| moved.contains(*id)).cloned().collect();
          candidates.push(Change::moving(FixStepKind::Move, moved, vec![branch.name.clone()], top, &branch.name));
        }
      }
    }
    _ => {}
  }
  // tried last to first: of a conflict the restack first, then the pull, then the move
  candidates
}

/// The commits `commit` needs by its lines that `present` (its branch and the branches it is built on) lacks, and what
/// those need in turn, oldest first
fn needed_commits(facts: &Facts, graph: &Graph, commit: &str, present: &HashSet<&str>) -> Vec<String> {
  let Some(&start) = graph.position.get(commit) else { return Vec::new() };
  let has = |position: usize| facts.group(&graph.ids[position]).is_some_and(|group| present.contains(group));
  let mut needed: BTreeSet<usize> = BTreeSet::new();
  let mut pending = vec![start];
  while let Some(position) = pending.pop() {
    for &to in &graph.needs[position] {
      if to != start && !has(to) && needed.insert(to) {
        pending.push(to);
      }
    }
  }
  needed.into_iter().map(|position| graph.ids[position].clone()).collect()
}

/// The fixing commits of the dangling references that are not in `branch` or moving already, pulled into it
fn pull_in_change(facts: &Facts, graph: &Graph, fixes: &[&str], branch: &str, done: &Change) -> Option<Change> {
  let present: HashSet<&str> = facts.chain(branch).into_iter().collect();
  let mut commits: BTreeSet<usize> = BTreeSet::new();
  for id in fixes {
    if done.moves.get(*id).is_some_and(|target| target == branch) || facts.group(id).is_some_and(|group| present.contains(group)) {
      continue;
    }
    if let Some(&position) = graph.position.get(*id) {
      commits.insert(position);
    }
  }
  if commits.is_empty() {
    return None;
  }
  let ids: Vec<String> = commits.into_iter().map(|position| graph.ids[position].clone()).collect();
  let from: BTreeSet<String> = ids.iter().filter_map(|id| facts.group(id)).map(str::to_string).collect();
  Some(Change::moving(FixStepKind::PullIn, ids, from.into_iter().collect(), branch, branch))
}

/// The candidate extended by what its trial says the branches it moves commits into still need: the commits that fix
/// their dangling references, and the commits a new conflict of theirs needs (at most 6); `None` when there are none
fn extension(trial: &Facts, candidate: &Change, merged: &Change, graph: &Graph) -> Option<Change> {
  let targets: BTreeSet<&str> = candidate
    .moves
    .values()
    .map(String::as_str)
    .chain(candidate.steps.iter().map(|step| step.fixes.as_str()))
    .collect();
  let mut extended = candidate.clone();
  let mut any = false;
  for target in targets {
    let mut wanted: Vec<String> = trial.confirmed_dangling(target).into_iter().map(|(_, fixed_by)| fixed_by.to_string()).collect();
    if let Some(check) = trial.branch(target)
      && let CheckOutcome::Conflict { commit, files } = &check.outcome
    {
      let present: HashSet<&str> = trial.chain(target).into_iter().collect();
      let mut needed = needed_commits(trial, graph, commit, &present);
      if needed.is_empty() {
        needed = missing_commits(trial.report, check, commit, files, &graph.files_of);
      }
      if needed.len() <= 6 {
        wanted.extend(needed);
      }
    }
    let wanted: Vec<&str> = wanted.iter().map(String::as_str).collect();
    if let Some(pull) = pull_in_change(trial, graph, &wanted, target, merged) {
      extended = extended.merged(&pull)?;
      any = true;
    }
  }
  any.then_some(extended)
}

/// The score of a trial against the current report; `None` when it breaks a clean branch or fixes nothing
fn score_of(current: &Facts, trial: &Facts, change: &Change) -> Option<Score> {
  for check in &current.report.branches {
    if current.is_clean(check)
      && let Some(after) = trial.branch(&check.name)
      && !trial.is_clean(after)
    {
      return None;
    }
  }
  let bad = trial.bad_count();
  if bad >= current.bad_count() {
    return None;
  }
  let emptied = current.report.branches.iter().filter(|check| trial.branch(&check.name).is_none()).count();
  // a commit the user grouped that goes to another branch leaves its group; an unassigned one only gets a base
  let (regrouped, taken): (Vec<_>, Vec<_>) = change.moves.iter().partition(|(id, _)| current.group(id).is_some());
  let regrouped = regrouped.into_iter().filter(|(id, target)| current.group(id) != Some(target.as_str())).count();
  // a restack changes the base of every commit of the branch and of the branches built on it
  let rebased: usize = current
    .report
    .branches
    .iter()
    .filter(|check| current.chain(&check.name).iter().any(|branch| change.restacks.contains_key(*branch)))
    .map(|check| check.commits.len())
    .sum();
  Some((bad, emptied, regrouped, trial.report.regroup.changed_count(), rebased + taken.len()))
}

/// The part of `change` that `steps` make
fn change_of(steps: &[FixStep], change: &Change) -> Change {
  let mut part = Change {
    steps: steps.to_vec(),
    ..Change::default()
  };
  for step in steps {
    match step.kind {
      FixStepKind::Restack => {
        if let Some(parent) = change.restacks.get(&step.fixes) {
          part.restacks.insert(step.fixes.clone(), parent.clone());
        }
      }
      FixStepKind::Move | FixStepKind::PullIn => {
        for id in &step.commits {
          if let Some(target) = change.moves.get(id) {
            part.moves.insert(id.clone(), target.clone());
          }
        }
        // a move into a restacked branch keeps its parent
        if let Some(parent) = change.restacks.get(&step.to) {
          part.restacks.insert(step.to.clone(), parent.clone());
        }
      }
    }
  }
  part
}

/// The result of `plan` (checked as `after`) against `base`
fn component(base: &CheckReport, after: &CheckReport, steps: Vec<FixStep>, plan: RegroupPlan) -> FixComponent {
  let (base_facts, after_facts) = (Facts::new(base), Facts::new(after));
  let clean_after = |name: &str| after_facts.branch(name).is_some_and(|check| after_facts.is_clean(check));
  let fixed = base_facts.problems().iter().map(|check| check.name.clone()).filter(|name| clean_after(name)).collect();
  let unblocked = base
    .branches
    .iter()
    .filter(|check| matches!(check.outcome, CheckOutcome::Blocked { .. }))
    .map(|check| check.name.clone())
    .filter(|name| clean_after(name))
    .collect();
  let emptied = base
    .branches
    .iter()
    .map(|check| check.name.clone())
    .filter(|name| after_facts.branch(name).is_none())
    .collect();
  let mut holders: Vec<String> = Vec::new();
  for holder in steps.iter().flat_map(FixStep::holder) {
    if !holders.contains(holder) {
      holders.push(holder.clone());
    }
  }
  FixComponent {
    holders,
    steps,
    plan,
    fixed,
    unblocked,
    emptied,
    orphaned_children: after.regroup.orphaned_children.clone(),
    rewritten: u32::try_from(after.regroup.changed_count()).unwrap_or(u32::MAX),
  }
}

/// `other` added to `plan`
fn merge_plan(plan: &mut RegroupPlan, other: RegroupPlan) {
  for (path, ids) in other.branches {
    let entry = plan.branches.entry(path).or_default();
    for id in ids {
      if !entry.contains(&id) {
        entry.push(id);
      }
    }
  }
  for (name, keys) in other.issue_groups {
    let entry = plan.issue_groups.entry(name).or_default();
    for key in keys {
      if !entry.contains(&key) {
        entry.push(key);
      }
    }
  }
  for (list, items) in [
    (&mut plan.unassign, other.unassign),
    (&mut plan.ungroup_issues, other.ungroup_issues),
    (&mut plan.unstack, other.unstack),
  ] {
    for item in items {
      if !list.contains(&item) {
        list.push(item);
      }
    }
  }
}

/// HEAD, the issue groups, the stack parents and the oldest commit ahead of the baseline (it changes when the baseline
/// moves past it): a fix found for another one may mean something else
fn fingerprint(snapshot: &Snapshot) -> String {
  let grouping = &snapshot.grouping;
  [
    Some(snapshot.head.as_str()),
    grouping.issue_groups.commit.as_deref(),
    grouping.stack_parents.commit.as_deref(),
    snapshot.commits.first().map(|commit| commit.id.as_str()),
  ]
  .iter()
  .map(|part| part.unwrap_or("-"))
  .collect::<Vec<_>>()
  .join(" ")
}

#[derive(Debug, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct FindConflictFixParams {
  pub repository_path: String,
}

/// The fix of the conflicts of the current grouping (`find_conflict_fix`) of the branches named with `branch_prefix`,
/// which the caller resolved: trial builds only, without the repository lock; `cancel` stops it before the next branch
/// build
#[instrument(skip(git_executor, cache, cancel))]
pub fn find_conflict_fix_core(
  git_executor: &GitCommandExecutor,
  cache: &ObjectCache,
  params: &FindConflictFixParams,
  branch_prefix: &str,
  cancel: &AtomicBool,
) -> Result<ConflictFix> {
  let run = FixRun {
    budget: FixBudget::default(),
    started: Instant::now(),
    cancel,
    progress: &|line| info!(line, "conflict fix"),
  };
  let session = CheckSession::open(git_executor, &params.repository_path, branch_prefix, cache)?;
  Ok(session.find_conflict_fix(None, None, &run)?)
}

#[derive(Debug, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct ApplyConflictFixParams {
  pub repository_path: String,
  /// `ConflictFix::fingerprint`
  pub fingerprint: String,
  /// The plan of a component of the fix
  pub plan: RegroupPlan,
}

/// The fix marker of a regroup refused for another fingerprint
#[derive(Debug, thiserror::Error)]
#[error("The repository changed since the fix was found")]
struct FixStale;

/// Applies the plan of a fix as one regroup under the repository lock (message-only rewrite, issue groups and stack
/// parents in one ref transaction), after checking under the lock that the repository is as the fix found it; the lock
/// is waited for as `lock_wait` says
#[instrument(skip(git_executor, params), fields(fingerprint = %params.fingerprint))]
pub fn apply_conflict_fix_core(git_executor: &GitCommandExecutor, params: &ApplyConflictFixParams, lock_wait: LockWait) -> Result<AppliedConflictFix> {
  let options = RegroupOptions {
    lock_wait,
    ..RegroupOptions::default()
  };
  let outcome = regroup_planned(git_executor, &params.repository_path, &options, |snapshot| {
    if fingerprint(snapshot) == params.fingerprint {
      Ok(params.plan.clone())
    } else {
      Err(RegroupError::Other(anyhow!(FixStale)))
    }
  });
  let outcome = match outcome {
    Ok(outcome) => outcome,
    Err(RegroupError::HeadMoved(_) | RegroupError::GroupsMoved(_) | RegroupError::StacksMoved(_) | RegroupError::ParkedMoved(_)) => return Ok(AppliedConflictFix::Stale),
    Err(RegroupError::Other(error)) if error.is::<FixStale>() => return Ok(AppliedConflictFix::Stale),
    Err(error) => return Err(error.into()),
  };
  let requested: Vec<String> = params.plan.branches.values().flatten().chain(&params.plan.unassign).cloned().collect();
  Ok(AppliedConflictFix::Applied {
    result: move_result(&outcome, &requested, None),
  })
}

#[cfg(test)]
#[path = "conflict_fix_test.rs"]
mod conflict_fix_test;
