//! What refuses the start of a Safe Push or a Dry Run before anything is pushed, one rule for `brd safe-push` and the
//! app (openspec/specs/cli/agent-cli/spec.md, openspec/specs/branch/patronus/spec.md). One trial check of what the robot lands, in one
//! `CheckSession`:
//! - a dangling reference a commit proves (`dangling_references`): the build of the tree it lands fails, unless the
//!   commit that changes the use lands too (a branch above the one that dangles, in a whole stack): its tree has the fix;
//! - a lost binding (`lost_bindings`, `branchdeck.symbols on`): a commit of what lands removes the import or the private
//!   declaration of a name that its file in the tree that lands still uses, which its original ahead of the baseline
//!   doesn't (the branch is built onto a parent that added the use): git merges it and the build fails, as the robot
//!   of 2026-11-20 (1137287182) did;
//! - a missing declaration (`missing_declarations`, `branchdeck.symbols on`): a commit of what lands uses a name that a
//!   commit outside it adds, which no merged Safe Push landed. git merges it and the robot's build fails, as
//!   the robots of 2026-10-17 and 2026-10-21 did. Names, not a compiler, but the edges by symbols held 141 of 141
//!   (docs/design/symbol-dependencies.md), so it refuses the start too, and the user can start anyway.
//!
//! The result is typed (`domain_types::landing`): the CLI and the app each name it in their own words, and each refusal
//! carries the fix the user can run (`LandingFix`).
//!
//! `landing_needs` asks the same of every branch before any start, in one trial check of all of them: what the Safe
//! Push of each branch would be refused for, by the same rule (`refuses`). The session of the repository computes it as
//! a fact after a sync (`landing_needs_of`, through its host), the row says "Needs util" with the fix
//! (openspec/specs/branch/next-step/spec.md), and `brd status` lists it; the start of a branch in the app reuses it, the start of
//! a whole stack in the app checks it in a session of the current grouping (`operations::land_session`).

use crate::check::{CheckReport, CheckSession};
use crate::dangling_references::DanglingKind;
use crate::footprint::landing_footprints;
use crate::lost_bindings::{self, LostBinding};
use crate::missing_declarations::{MissingDeclaration, missing_declarations};
use domain_types::landing::{BindingKind, FoundNeeds, LandingFix, LandingRefusal, ReferenceKind, StackCommit, Subject};
use domain_types::patronus::LandingAllowances;
use git_executor::git_command_executor::GitCommandExecutor;
use history_rewrite::regroup::RegroupError;
use object_cache::cache::ObjectCache;
use std::collections::{BTreeMap, HashSet};
use tracing::instrument;

/// The check of a start: what lands, its trial report and the names it misses
#[derive(Debug, Clone)]
pub struct LandingGate {
  /// Root first; for a whole stack every member
  pub lands: Vec<String>,
  /// The trial check of what lands; for a whole stack of every branch
  pub report: CheckReport,
  /// The uses, by commits of what lands, of names a commit outside it adds that no merged Safe Push landed
  pub missing: Vec<MissingDeclaration>,
  /// The lost bindings of the commits of what lands: (branch, original commit, finding)
  lost: Vec<(String, String, LostBinding)>,
  /// The branch a restack puts on the branch that adds a missing name: the root of the chain or of the whole stack
  root: String,
  /// Each branch of the snapshot and the branches it is declared on, nearest first
  chains: Vec<(String, Vec<String>)>,
}

/// The check of what the start of `subject` lands, in `session`; `landed` holds the commits (original ids) a merged Safe
/// Push landed, whose names the target has
#[instrument(skip(session, landed))]
pub fn check_landing_gate(session: &CheckSession, subject: &Subject, landed: &HashSet<String>) -> Result<LandingGate, RegroupError> {
  let chains = chains_of(session);
  let (report, lands, root) = match subject {
    Subject::Branch { name } => {
      let lands = lands_of(&chains, name);
      let report = session.check_landing(name, &lands)?;
      let root = lands.first().cloned().unwrap_or_default();
      (report, lands, root)
    }
    Subject::WholeStack { root } => {
      let lands: Vec<String> = chains
        .iter()
        .filter(|(branch, chain)| branch == root || chain.iter().any(|parent| parent == root))
        .map(|(branch, _)| branch.clone())
        .collect();
      let report = session.check_with_dangling_of(None, &lands)?;
      (report, lands, root.clone())
    }
  };
  let missing = missing_declarations(session, &report)?
    .into_iter()
    .filter(|missing| refuses(missing, &lands, landed))
    .collect();
  let lost = session.lost_bindings(&report, Some(&lands))?;
  Ok(LandingGate {
    lands,
    report,
    missing,
    lost,
    root,
    chains,
  })
}

/// What the Safe Push of each branch needs that a branch outside it adds, the refusals `check_landing_gate` would give
/// its start, from one trial check of every branch and one search of the missing declarations in `session`; `landed` as
/// there. Only the branches with a refusal are listed. With them the footprint of every branch (`footprint`), the price
/// of landing two in one robot. The session of the repository computes it as a fact after a sync (`landing_needs_of`),
/// `brd status` with its sync
#[instrument(skip(session, landed))]
pub fn landing_needs(session: &CheckSession, landed: &HashSet<String>) -> Result<FoundNeeds, RegroupError> {
  let chains = chains_of(session);
  let report = session.check(None)?;
  let missing = missing_declarations(session, &report)?;
  let lost = session.lost_bindings(&report, None)?;
  let mut needs = BTreeMap::new();
  for check in &report.branches {
    let lands = lands_of(&chains, &check.name);
    let landing = Landing {
      lands: &lands,
      report: &report,
      missing: missing.iter().filter(|missing| refuses(missing, &lands, landed)).collect(),
      lost: lost.iter().filter(|(branch, _, _)| lands.contains(branch)).collect(),
      root: lands.first().map_or_default(String::as_str),
      chains: &chains,
    };
    let refusals = landing.refusals(session);
    if !refusals.is_empty() {
      needs.insert(check.name.clone(), refusals);
    }
  }
  Ok(FoundNeeds {
    refusals: needs,
    footprints: landing_footprints(session),
  })
}

/// `landing_needs` in a session of the current grouping: the fact of the session of the repository, `brd status`
#[instrument(skip(git_executor, cache, landed))]
pub fn landing_needs_of(
  git_executor: &GitCommandExecutor,
  cache: &ObjectCache,
  repository_path: &str,
  branch_prefix: &str,
  landed: &HashSet<String>,
) -> Result<FoundNeeds, RegroupError> {
  let session = CheckSession::open(git_executor, repository_path, branch_prefix, cache)?;
  landing_needs(&session, landed)
}

/// The one rule of a missing declaration that refuses a start: a commit of what lands (`lands`) uses a name that a commit
/// outside it adds, which no merged Safe Push landed (`landed`)
fn refuses(missing: &MissingDeclaration, lands: &[String], landed: &HashSet<String>) -> bool {
  lands.contains(&missing.branch) && missing.declared_in.as_ref().is_none_or(|declared_in| !lands.contains(declared_in)) && !landed.contains(&missing.declared_by)
}

/// Each branch of the snapshot and the branches it is declared on, nearest first
fn chains_of(session: &CheckSession) -> Vec<(String, Vec<String>)> {
  let forest = &session.snapshot().forest;
  forest
    .order
    .iter()
    .map(|branch| (branch.clone(), forest.chain(branch).into_iter().skip(1).map(str::to_string).collect()))
    .collect()
}

/// What the Safe Push of `name` lands: the branches it is built on, root first, then the branch
fn lands_of(chains: &[(String, Vec<String>)], name: &str) -> Vec<String> {
  let built: Vec<String> = chains
    .iter()
    .find(|(branch, _)| branch == name)
    .map_or_default(|(_, chain)| chain.iter().rev().cloned().collect());
  let mut lands: Vec<String> = built.into_iter().filter(|branch| chains.iter().any(|(other, _)| other == branch)).collect();
  lands.push(name.to_string());
  lands
}

impl LandingGate {
  /// Every refusal of the start, each with what the user can do; empty when nothing refuses it
  pub fn refusals(&self, session: &CheckSession) -> Vec<LandingRefusal> {
    Landing {
      lands: &self.lands,
      report: &self.report,
      missing: self.missing.iter().collect(),
      lost: self.lost.iter().collect(),
      root: &self.root,
      chains: &self.chains,
    }
    .refusals(session)
  }

  /// The refusals that hold the start back after the user's overrides
  pub fn blocking(&self, session: &CheckSession, allow: LandingAllowances) -> Vec<LandingRefusal> {
    self
      .refusals(session)
      .into_iter()
      .filter(|refusal| match refusal {
        // a lost binding is a dangling use the commit itself leaves: the same confirmation lets it start
        LandingRefusal::DanglingReference { .. } | LandingRefusal::LostBinding { .. } => !allow.allow_dangling,
        LandingRefusal::MissingDeclaration { .. } => !allow.allow_missing,
        // the gate never builds one: a declared need is a fact of the session, not of a trial build
        LandingRefusal::UnlandedNeed { .. } => !allow.allow_unlanded,
      })
      .collect()
  }
}

/// What one start lands, borrowed from a gate or from the check of every branch (`landing_needs`)
struct Landing<'a> {
  lands: &'a [String],
  report: &'a CheckReport,
  /// The missing declarations that refuse it (`refuses`)
  missing: Vec<&'a MissingDeclaration>,
  /// The lost bindings of the commits of what lands: (branch, original commit, finding)
  lost: Vec<&'a (String, String, LostBinding)>,
  /// The branch a restack puts on the branch the start needs: the root of the chain or of the whole stack
  root: &'a str,
  chains: &'a [(String, Vec<String>)],
}

impl Landing<'_> {
  /// The refusals of the start: the proven dangling references of what lands, its lost bindings, then the missing
  /// declarations
  fn refusals(&self, session: &CheckSession) -> Vec<LandingRefusal> {
    let commit = |id: &str| {
      session.stack_commit_of(id).unwrap_or_else(|| StackCommit {
        id: id.to_string(),
        subject: String::new(),
        branch: String::new(),
      })
    };
    let dangling = self
      .lands
      .iter()
      .filter_map(|branch| self.report.dangling.get(branch).map(|references| (branch, references)))
      .flat_map(|(branch, references)| references.iter().map(move |reference| (branch, reference)))
      .filter(|(_, reference)| reference.is_confirmed())
      .filter_map(|(branch, reference)| {
        let fixed_by = commit(reference.fixed_by.as_deref()?);
        // the commit that changes the use lands too: the tree the robot builds has it (a branch built on the one that
        // dangles, in a whole stack or a branch above), so the build passes, and its fix would be this same start
        if self.lands.contains(&fixed_by.branch) {
          return None;
        }
        Some(LandingRefusal::DanglingReference {
          branch: branch.clone(),
          reference: match reference.kind {
            DanglingKind::Removed => ReferenceKind::Removed,
            DanglingKind::Changed => ReferenceKind::Changed,
            DanglingKind::Duplicate => ReferenceKind::Duplicate,
          },
          identifier: reference.identifier.clone(),
          file: reference.file.clone(),
          line: reference.line,
          removed_by: commit(&reference.removed_by),
          fix: self.fix_of(&fixed_by, branch),
          fixed_by,
          landing_in: None,
        })
      });
    let missing = self.missing.iter().map(|missing| {
      let declared_by = commit(&missing.declared_by);
      LandingRefusal::MissingDeclaration {
        branch: missing.branch.clone(),
        identifier: missing.identifier.clone(),
        file: missing.file.clone(),
        line: missing.line,
        used_by: commit(&missing.used_by),
        fix: self.fix_of(&declared_by, &missing.branch),
        declared_by,
        landing_in: None,
      }
    });
    let dangling: Vec<LandingRefusal> = dangling.collect();
    // a dangling reference of the name in the file says it already, with the commit that fixes it
    let told = |file: &str, name: &str| {
      dangling
        .iter()
        .any(|refusal| matches!(refusal, LandingRefusal::DanglingReference { identifier, file: of, .. } if identifier == name && of == file))
    };
    let lost: Vec<LandingRefusal> = self
      .lost
      .iter()
      .filter(|(_, _, lost)| !told(&lost.file, &lost.name))
      .map(|(branch, original, lost)| LandingRefusal::LostBinding {
        branch: branch.clone(),
        identifier: lost.name.clone(),
        binding: match lost.kind {
          lost_bindings::BindingKind::Import => BindingKind::Import,
          lost_bindings::BindingKind::Declaration => BindingKind::Declaration,
        },
        file: lost.file.clone(),
        line: lost.use_line,
        removed_by: commit(original),
      })
      .collect();
    dangling.into_iter().chain(lost).chain(missing).collect()
  }

  /// A restack of the root onto the branch of `needed`, the commit the start needs, unless that branch is built on
  /// what lands (a cycle: the start of that branch or of the whole stack, `LandingFix::cycle_start`) or the commit is
  /// unassigned (its group into `into`, the branch that needs it)
  fn fix_of(&self, needed: &StackCommit, into: &str) -> LandingFix {
    let onto = needed.branch.as_str();
    let ancestors: Vec<&str> = self
      .chains
      .iter()
      .find(|(name, _)| name == onto)
      .map_or_default(|(_, chain)| chain.iter().map(String::as_str).collect());
    let lands: Vec<&str> = self.lands.iter().map(String::as_str).collect();
    LandingFix::for_need(needed, into, self.root, LandingFix::cycle_start(onto, &ancestors, &lands))
  }
}

#[cfg(test)]
#[path = "landing_gate_test.rs"]
pub(crate) mod landing_gate_test;
