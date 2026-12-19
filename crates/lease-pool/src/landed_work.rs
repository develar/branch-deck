//! Whether the work of a lease landed (openspec/specs/cli/lease/spec.md, "Return" and "Takeover"; "Lease" in
//! docs/design/git-operations.md): one rule for the return of a lease, the takeover of an idle one by a get and
//! `brd lease reclaim`. The commits it asks about are the candidates: for a return those no branch, tag or remote holds,
//! for a takeover those the home branch lacks, as the lease's own branch holds them. Each candidate lands only by a
//! proof against the tip of the home branch, rung by rung, each for the candidates the one before left:
//!
//! 1. the dry run of a pick onto it (`pick_dry_run`): a commit of its range the pick would not pick;
//! 2. the patch id of a commit of the branch (`present_by_patch_id`): a reword, a cherry-pick;
//! 3. the ladder of `brd update` (`pair_twins`): a commit of the same identity on the branch that is its cherry-pick
//!    (`replayed`) or changes the same lines (`changed_lines`);
//! 4. the twin of `brd update`: a commit of the same identity whose change, with the fixups of the commit, holds every
//!    changed line of the commit (`interdiffs`, `local_only` empty), as a conflict resolution or a robot's autosquash
//!    leaves it; or one that lacks only lines the commit removes and the parent of the twin no longer had, as the
//!    resolution of a commit that removes lines another commit had rewritten or removed already leaves it (the branch
//!    loses nothing: the line is gone);
//! 5. a commit of the same author and subject at another author time (a commit made anew, a rebase that reset the
//!    author), whose change passes the twin check of the rung before: the content decides, the subject only picks it;
//! 6. a folded autosquash commit (`fixup!`, `squash!`, `amend!`, before or after a `(prefix)`): the newest matching
//!    non-autosquash commit on the branch after the source head covers its changed lines (`folded_fixup_diffs`,
//!    relative to the pre-fold target in `HEAD ^tip` when present, else by direct containment and a blob check of
//!    unmatched removals), as `brd fold` leaves it;
//! 7. the mapping note of a sync (`v-commit-v1`): its virtual copy, which a robot rebased and landed, is on the branch
//!    or proven there by the same rungs.
//!
//! No range comes from the reflog of the branch: the fork point a pick starts from can leave commits out, and a commit
//! that no rung proves is unlanded.
//!
//! A return right after a pick of the lease in the same process (`brd lease pick --return`) is given the commits of the
//! pick's range, which the pick landed or found on the branch under the repository lock: each of them is proven by that
//! pick (`Proof::Picked`) before any rung runs, and only a commit outside the range (one made after the pick read the
//! HEAD of the lease, one below its fork point) goes through the rungs.

use anyhow::Result;
use git_executor::git_command_executor::GitCommandExecutor;
use git_ops::autosquash_targets::{FixupTarget, find_folded_target, fixup_targets_by_subject, fixups_by_target, target_of_each_fixup};
use git_ops::commit_utils::get_commits_info;
use git_ops::landed_pairing::{
  CandidateBy, CommitKey, FoldedFixupDiff, LandedCandidate, LandedPairing, LandedProof, LandedReads, PathLines, folded_fixup_diffs, full_interdiffs, interdiffs, pair_by_patch_id,
  pair_twins, present_by_patch_id, read_local, read_upstream,
};
use git_ops::lease_slot::{UnlandedCommit, commits_beyond_branch, commits_since, unlanded_commits};
use git_ops::object_texts::{BlobText, read_texts, read_texts_or_missing};
use git_ops::pick::pick_dry_run;
use git_ops::revs::{is_ancestor, merge_base, ref_exists, resolve_commit};
use std::collections::{BTreeSet, HashMap, HashSet};
use sync_core::baseline::baseline_tracking_ref;
use sync_core::robot_commits::mapped_virtual;
use sync_utils::commit_subject::autosquash_subject;
use tracing::debug;

/// How many candidates a check proves; a lease with more is unlanded without a proof, as no session lands that many
/// commits by hand
const CANDIDATE_LIMIT: usize = 500;
/// How many commits of the branch with the author and the subject of a commit the check by subject tries, newest first
const SUBJECT_TWINS_PER_COMMIT: usize = 3;
/// How many unlanded commits an answer names
pub const UNLANDED_LIMIT: usize = 20;
/// The largest file of the parent of a twin that the check of its removed lines reads; a larger one proves nothing
const REMOVED_BEFORE_MAX_BYTES: usize = 8 << 20;

/// Who asks whether the work of a lease landed
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
  /// The return of the lease by its holder: work that a branch, a tag, a remote branch or an active series
  /// (`refs/branch-deck/series/*`) holds is not lost, so the candidates are the commits none holds
  Return,
  /// The takeover of an idle lease, by a get or `brd lease reclaim`: its work must be in the home branch or parked in
  /// an active series (`refs/branch-deck/series/*`), so the candidates are the commits neither holds, whatever other
  /// branch holds them
  TakeOver,
}

/// How the home branch proves that it has a commit of the lease
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Proof {
  /// A pick onto the branch would not pick it: its dry run, or the pick of `brd lease pick --return` that landed it
  Picked,
  /// A commit of the branch has its patch id
  PatchId,
  /// A commit of the branch of its identity is its cherry-pick
  Replayed,
  /// A commit of the branch of its identity changes the same lines
  ChangedLines,
  /// A commit of the branch of its identity has every line it changes, with its fixups (the twin of `brd update`)
  Twin,
  /// A commit of the branch of its identity has every line it adds, with its fixups; the lines it removes and the twin
  /// does not were gone from the parent of the twin already
  TwinRemovedBefore,
  /// A commit of the branch of the same author and subject, at another author time, passes the twin check
  SubjectTwin,
  /// The newest matching target commit after the lease source head covers the fixup's changed lines
  FoldedFixup { target: String },
  /// Its virtual copy (`v-commit-v1`) landed on the branch
  Note { virtual_commit: String },
}

impl Proof {
  const fn of(proof: LandedProof) -> Self {
    match proof {
      LandedProof::PatchId => Self::PatchId,
      LandedProof::Replayed => Self::Replayed,
      LandedProof::ChangedLines => Self::ChangedLines,
    }
  }
}

/// A commit of the lease that the home branch has
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LandedCommit {
  pub id: String,
  pub subject: String,
  pub proof: Proof,
}

/// Which check decided what is unlanded
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LandedCheck {
  /// No branch, tag or remote branch lacks a commit of HEAD (beyond the leased commit); or, with `reason`, no check by
  /// content could run
  Reachability { reason: Option<String> },
  /// The proofs against the branch of the source: what none proves is unlanded
  Content { branch: String },
}

impl LandedCheck {
  /// The words of a refusal
  pub fn describe(&self) -> String {
    match self {
      Self::Reachability { reason: None } => "no branch, tag or remote branch holds".to_string(),
      Self::Reachability { reason: Some(reason) } => format!("no branch, tag or remote branch holds (no check by content: {reason})"),
      Self::Content { branch } => format!("{branch} lacks by content: no pick, patch id, identity, twin of `brd update`, folded fixup or mapping note of a sync proves them there"),
    }
  }
}

/// What the check of a lease found
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LandedWork {
  /// The candidates the home branch proved to have, newest first
  pub landed: Vec<LandedCommit>,
  /// The candidates no rung proved, newest first, at most `UNLANDED_LIMIT`
  pub unlanded: Vec<UnlandedCommit>,
  pub check: LandedCheck,
}

/// Whether the work of the lease in `slot` landed, for `purpose`: `source_head` is the commit it was leased at, whose
/// commits are never its work, and `source_branch` the home branch. A candidate lands only by a proof against the tip of
/// that branch (the module's rungs); without the branch, nothing is proven. `picked` are the commits of the range of a
/// pick of the lease onto that branch that just landed them or found them there (`brd lease pick --return`): they are
/// proven by it, the rest by the rungs
pub fn landed_work(git_executor: &GitCommandExecutor, slot: &str, source_head: &str, source_branch: Option<&str>, purpose: Purpose, picked: &[String]) -> Result<LandedWork> {
  let base = Some(source_head).filter(|head| !head.is_empty());
  let unproven = |candidates: Vec<UnlandedCommit>, check: LandedCheck| LandedWork {
    landed: Vec::new(),
    unlanded: candidates.into_iter().take(UNLANDED_LIMIT).collect(),
    check,
  };
  let reachability = |reason: Option<String>| LandedCheck::Reachability { reason };
  let candidates = match (purpose, source_branch) {
    (Purpose::Return, _) => {
      let candidates = unlanded_commits(git_executor, slot, base, CANDIDATE_LIMIT)?;
      if candidates.is_empty() {
        return Ok(unproven(candidates, reachability(None)));
      }
      candidates
    }
    (Purpose::TakeOver, Some(branch)) if ref_exists(git_executor, slot, &format!("refs/heads/{branch}")) => {
      let candidates = commits_beyond_branch(git_executor, slot, branch, base, CANDIDATE_LIMIT)?;
      if candidates.is_empty() {
        return Ok(unproven(candidates, LandedCheck::Content { branch: branch.to_string() }));
      }
      candidates
    }
    (Purpose::TakeOver, _) => {
      // no home branch to land in: only a lease with no commit of its own is landed, whatever branch holds its commits
      let candidates = commits_since(git_executor, slot, base, CANDIDATE_LIMIT)?;
      return Ok(unproven(candidates, reachability(Some(no_branch_reason(source_branch)))));
    }
  };
  let Some(branch) = source_branch else {
    return Ok(unproven(candidates, reachability(Some(no_branch_reason(None)))));
  };
  if !ref_exists(git_executor, slot, &format!("refs/heads/{branch}")) {
    return Ok(unproven(candidates, reachability(Some(no_branch_reason(Some(branch))))));
  }
  let check = LandedCheck::Content { branch: branch.to_string() };
  if candidates.len() == CANDIDATE_LIMIT {
    debug!(slot = %slot, "too many candidates to prove");
    return Ok(unproven(candidates, check));
  }
  let mut proofs = Proofs::new(&candidates);
  for id in picked {
    proofs.add(id, Proof::Picked);
  }
  if !proofs.is_done() {
    prove(git_executor, slot, branch, base, &mut proofs)?;
  }
  Ok(proofs.finish(check))
}

fn no_branch_reason(branch: Option<&str>) -> String {
  match branch {
    None => "the source had a detached HEAD".to_string(),
    Some(branch) => format!("the branch {branch} is gone"),
  }
}

/// The candidates and the proofs found so far
struct Proofs<'a> {
  candidates: &'a [UnlandedCommit],
  proven: HashMap<String, Proof>,
}

impl<'a> Proofs<'a> {
  fn new(candidates: &'a [UnlandedCommit]) -> Self {
    Self {
      candidates,
      proven: HashMap::new(),
    }
  }

  /// The candidates no rung proved yet, newest first
  fn left(&self) -> Vec<&'a str> {
    self
      .candidates
      .iter()
      .map(|commit| commit.id.as_str())
      .filter(|id| !self.proven.contains_key(*id))
      .collect()
  }

  fn is_done(&self) -> bool {
    self.proven.len() == self.candidates.len()
  }

  /// Record `proof` of `id` when it is a candidate not proven yet
  fn add(&mut self, id: &str, proof: Proof) {
    if self.candidates.iter().any(|commit| commit.id == id) && !self.proven.contains_key(id) {
      self.proven.insert(id.to_string(), proof);
    }
  }

  fn finish(mut self, check: LandedCheck) -> LandedWork {
    let mut landed = Vec::new();
    let mut unlanded = Vec::new();
    for commit in self.candidates {
      match self.proven.remove(&commit.id) {
        Some(proof) => landed.push(LandedCommit {
          id: commit.id.clone(),
          subject: commit.subject.clone(),
          proof,
        }),
        None => unlanded.push(commit.clone()),
      }
    }
    unlanded.truncate(UNLANDED_LIMIT);
    LandedWork { landed, unlanded, check }
  }
}

/// The rungs of the module against the tip of `branch`, each for the candidates the one before left
fn prove(git_executor: &GitCommandExecutor, slot: &str, branch: &str, base: Option<&str>, proofs: &mut Proofs<'_>) -> Result<()> {
  // 1. the dry run of a pick: only a commit of its range that it would not pick
  let upstream = baseline_tracking_ref(git_executor, slot).ok().and_then(|(_, upstream)| upstream);
  match pick_dry_run(git_executor, slot, branch, slot, upstream.as_deref()) {
    Ok(dry_run) => {
      let kept: HashSet<&str> = dry_run.kept.iter().map(|commit| commit.id.as_str()).collect();
      for id in dry_run.range.iter().filter(|id| !kept.contains(id.as_str())) {
        proofs.add(id, Proof::Picked);
      }
    }
    Err(error) => debug!(slot = %slot, error = %format!("{error:#}"), "no dry run of a pick"),
  }
  if proofs.is_done() {
    return Ok(());
  }
  let Some(tip) = resolve_commit(git_executor, slot, &format!("refs/heads/{branch}"))? else {
    return Ok(());
  };
  let head = git_executor.execute_command(&["rev-parse", "HEAD^{commit}"], slot)?;

  // 2. the patch id of a commit of the branch's side
  for drop in present_by_patch_id(git_executor, slot, &tip, &head, &proofs.left())? {
    proofs.add(&drop.commit, Proof::PatchId);
  }
  if proofs.is_done() {
    return Ok(());
  }

  // 3. and 4. the ladder and the twins of `brd update`, over the commits of the lease the branch lacks
  let Some(merge_base) = merge_base(git_executor, slot, &head, &tip)? else {
    return Ok(());
  };
  let mut revs = vec![head.clone(), format!("^{tip}")];
  revs.extend(base.map(|base| format!("^{base}")));
  let local = read_local(git_executor, slot, &revs)?;
  if local.is_empty() {
    return Ok(());
  }
  let upstream = read_upstream(git_executor, slot, &local, &merge_base, &tip)?;
  let reads = LandedReads { local, upstream };
  for (commit, proof) in landed_by_pairing(git_executor, slot, &pair_twins(git_executor, slot, &reads)?)? {
    proofs.add(&commit, proof);
  }
  if proofs.is_done() {
    return Ok(());
  }

  // 5. the same author and subject at another author time
  for (commit, _) in landed_by_pairing(git_executor, slot, &subject_twins(&reads, proofs))? {
    proofs.add(&commit, Proof::SubjectTwin);
  }
  if proofs.is_done() {
    return Ok(());
  }

  // 6. a folded fixup: the newest matching target commit after the lease source head covers its changed lines
  folded_fixups(git_executor, slot, &head, &tip, base, proofs)?;
  if proofs.is_done() {
    return Ok(());
  }

  // 7. the virtual copy of a sync, by its mapping note
  let copies: HashMap<&str, &str> = reads
    .local
    .iter()
    .filter(|commit| proofs.left().contains(&commit.id.as_str()))
    .filter_map(|commit| Some((mapped_virtual(commit)?, commit.id.as_str())))
    .collect();
  if copies.is_empty() {
    return Ok(());
  }
  let note = |copy: &str| Proof::Note { virtual_commit: copy.to_string() };
  let mut left_copies: Vec<&str> = Vec::new();
  for (copy, original) in &copies {
    if is_ancestor(git_executor, slot, copy, &tip).unwrap_or(false) {
      proofs.add(original, note(copy));
    } else {
      left_copies.push(copy);
    }
  }
  if left_copies.is_empty() {
    return Ok(());
  }
  let upstream_ids: Vec<&str> = reads.upstream.iter().map(|commit| commit.upstream.id.as_str()).collect();
  for drop in pair_by_patch_id(git_executor, slot, &left_copies, &upstream_ids)? {
    if let Some(original) = copies.get(drop.commit.as_str()) {
      proofs.add(original, note(&drop.commit));
    }
  }
  let unproven: Vec<&str> = left_copies
    .into_iter()
    .filter(|copy| copies.get(copy).is_some_and(|original| !proofs.proven.contains_key(*original)))
    .collect();
  if unproven.is_empty() {
    return Ok(());
  }
  let commits = get_commits_info(git_executor, slot, &unproven)?;
  let copy_reads = LandedReads {
    local: unproven.iter().filter_map(|copy| commits.get(*copy).cloned()).collect(),
    upstream: reads.upstream,
  };
  for (copy, _) in landed_by_pairing(git_executor, slot, &pair_twins(git_executor, slot, &copy_reads)?)? {
    if let Some(original) = copies.get(copy.as_str()) {
      proofs.add(original, note(&copy));
    }
  }
  Ok(())
}

/// One unproven autosquash candidate paired with its pre-fold target in `HEAD ^tip` (when present) and newest matching
/// folded target in `tip ^base`
struct PairedFixup<'a> {
  commit: &'a str,
  pre_fold: Option<&'a str>,
  target: &'a str,
}

/// Prove each remaining autosquash candidate (`fixup!`, `squash!`, `amend!`, before or after a `(prefix)`) from the
/// newest matching non-autosquash target after the lease source head: relative to its pre-fold target in `HEAD ^tip`
/// when present, else by direct containment and a blob check of unmatched removals on paths the target touched
fn folded_fixups(git_executor: &GitCommandExecutor, slot: &str, head: &str, tip: &str, base: Option<&str>, proofs: &mut Proofs<'_>) -> Result<()> {
  let left: HashSet<&str> = proofs.left().into_iter().collect();
  let fixups: Vec<(&str, String)> = proofs
    .candidates
    .iter()
    .filter(|candidate| left.contains(candidate.id.as_str()))
    .filter_map(|candidate| {
      let parsed = autosquash_subject(&candidate.subject)?;
      (!parsed.after_markers.is_empty()).then(|| (candidate.id.as_str(), parsed.names.into_owned()))
    })
    .collect();
  if fixups.is_empty() {
    return Ok(());
  }

  let exclude_tip = format!("^{tip}");
  let local_commits = log_id_subjects(git_executor, slot, &["--reverse", "--no-merges", "--topo-order", head, &exclude_tip])?;
  let local_refs: Vec<(&str, &str)> = local_commits.iter().map(|(id, subject)| (id.as_str(), subject.as_str())).collect();
  let local_order: HashMap<&str, usize> = local_refs.iter().enumerate().map(|(index, (id, _))| (*id, index)).collect();
  let pre_fold_by_fixup: HashMap<&str, (&str, &str)> = local_refs
    .iter()
    .zip(fixup_targets_by_subject(&local_refs))
    .filter_map(|((id, _), resolution)| match resolution {
      FixupTarget::Fixup(target) => Some((*id, local_refs[target])),
      FixupTarget::Commit | FixupTarget::Orphan => None,
    })
    .collect();

  let exclude_base = base.map(|base| format!("^{base}"));
  let mut home_args = vec!["--no-merges", "--topo-order", tip];
  if let Some(excluded) = exclude_base.as_deref() {
    home_args.push(excluded);
  }
  let home_commits = log_id_subjects(git_executor, slot, &home_args)?;
  let home_refs: Vec<(&str, &str)> = home_commits.iter().map(|(id, subject)| (id.as_str(), subject.as_str())).collect();

  let paired: Vec<PairedFixup<'_>> = fixups
    .iter()
    .filter_map(|(commit, fallback_wanted)| {
      let (pre_fold, wanted) = match pre_fold_by_fixup.get(commit) {
        Some(&(pre_id, pre_subject)) => (Some(pre_id), pre_subject),
        None => (None, fallback_wanted.as_str()),
      };
      let target = find_folded_target(&home_refs, wanted)?;
      Some(PairedFixup { commit, pre_fold, target })
    })
    .collect();
  if paired.is_empty() {
    return Ok(());
  }

  let groups = group_paired_fixups(&paired, &local_order);
  let mut checks: Vec<(Vec<&str>, Option<&str>, &str)> = Vec::with_capacity(paired.len() + groups.len());
  checks.extend(paired.iter().map(|item| (vec![item.commit], item.pre_fold, item.target)));
  checks.extend(groups.iter().map(|(commits, pre_fold, target)| (commits.clone(), *pre_fold, *target)));
  let results = folded_fixup_diffs(git_executor, slot, &checks)?;
  let (individual_results, group_results) = results.split_at(paired.len());

  for (item, diff) in paired.iter().zip(individual_results) {
    if matches!(diff, FoldedFixupDiff::Covered) {
      proofs.add(item.commit, Proof::FoldedFixup { target: item.target.to_string() });
    }
  }

  let blobs = read_removal_blobs(git_executor, slot, &paired, individual_results, &groups, group_results, proofs)?;

  for (item, diff) in paired.iter().zip(individual_results) {
    if !proofs.proven.contains_key(item.commit)
      && let FoldedFixupDiff::UnmatchedRemovals(removals) = diff
      && removals_absent_from_target(item.target, removals, &blobs)
    {
      proofs.add(item.commit, Proof::FoldedFixup { target: item.target.to_string() });
    }
  }

  // group proofs apply only when 2+ members remain unproven individually, so a folded F1 cannot cancel an unfolded F2
  for ((commits, _, target), diff) in groups.iter().zip(group_results) {
    if commits.iter().filter(|commit| !proofs.proven.contains_key(**commit)).count() < 2 {
      continue;
    }
    let proven = match diff {
      FoldedFixupDiff::Covered => true,
      FoldedFixupDiff::UnmatchedRemovals(removals) => removals_absent_from_target(target, removals, &blobs),
      FoldedFixupDiff::Missing => false,
    };
    if proven {
      for commit in commits {
        proofs.add(commit, Proof::FoldedFixup { target: (*target).to_string() });
      }
    }
  }
  Ok(())
}

/// Commits of `git log --format=%H%x00%s <args>` as `(id, subject)` pairs
fn log_id_subjects(git_executor: &GitCommandExecutor, slot: &str, args: &[&str]) -> Result<Vec<(String, String)>> {
  let mut command = Vec::with_capacity(args.len() + 2);
  command.extend(["log", "--format=%H%x00%s"]);
  command.extend_from_slice(args);
  let output = git_executor.execute_command(&command, slot)?;
  Ok(
    output
      .split_terminator('\n')
      .filter_map(|record| {
        let (id, subject) = record.split_once('\0')?;
        Some((id.to_string(), subject.to_string()))
      })
      .collect(),
  )
}

/// Groups of 2+ paired fixups sharing `(pre_fold, target)`, ordered oldest first
fn group_paired_fixups<'a>(paired: &[PairedFixup<'a>], local_order: &HashMap<&str, usize>) -> Vec<(Vec<&'a str>, Option<&'a str>, &'a str)> {
  let mut order: Vec<(Option<&str>, &str)> = Vec::new();
  let mut by_group: HashMap<(Option<&str>, &str), Vec<&str>> = HashMap::new();
  for item in paired.iter().rev() {
    let key = (item.pre_fold, item.target);
    let commits = by_group.entry(key).or_insert_with(|| {
      order.push(key);
      Vec::new()
    });
    commits.push(item.commit);
  }
  order
    .into_iter()
    .filter_map(|key| {
      let mut commits = by_group.remove(&key)?;
      if commits.len() < 2 {
        return None;
      }
      commits.sort_by_key(|commit| local_order.get(commit).copied().unwrap_or(usize::MAX));
      Some((commits, key.0, key.1))
    })
    .collect()
}

/// Reads deduplicated `<target>^:<path>` and `<target>:<path>` blobs in one `cat-file --batch` for every still-relevant
/// `FoldedFixupDiff::UnmatchedRemovals`
fn read_removal_blobs(
  git_executor: &GitCommandExecutor,
  slot: &str,
  paired: &[PairedFixup<'_>],
  individual_results: &[FoldedFixupDiff],
  groups: &[(Vec<&str>, Option<&str>, &str)],
  group_results: &[FoldedFixupDiff],
  proofs: &Proofs<'_>,
) -> Result<HashMap<String, BlobText>> {
  let mut blob_names: BTreeSet<String> = BTreeSet::new();
  let mut add_paths = |target: &str, removals: &[PathLines]| {
    for path in removals {
      blob_names.insert(format!("{target}^:{}", path.path));
      blob_names.insert(format!("{target}:{}", path.path));
    }
  };
  for (item, diff) in paired.iter().zip(individual_results) {
    if !proofs.proven.contains_key(item.commit)
      && let FoldedFixupDiff::UnmatchedRemovals(removals) = diff
    {
      add_paths(item.target, removals);
    }
  }
  for ((commits, _, target), diff) in groups.iter().zip(group_results) {
    if commits.iter().filter(|commit| !proofs.proven.contains_key(**commit)).count() >= 2
      && let FoldedFixupDiff::UnmatchedRemovals(removals) = diff
    {
      add_paths(target, removals);
    }
  }
  if blob_names.is_empty() {
    return Ok(HashMap::new());
  }
  let names: Vec<String> = blob_names.into_iter().collect();
  let texts = read_texts_or_missing(git_executor, slot, &names, REMOVED_BEFORE_MAX_BYTES)?;
  Ok(names.into_iter().zip(texts).collect())
}

/// Whether every removed text line of `removals` is absent from both `target^:path` (allowed to be missing when
/// `target` created the file) and `target:path` (which must exist as readable text)
fn removals_absent_from_target(target: &str, removals: &[PathLines], blobs: &HashMap<String, BlobText>) -> bool {
  removals.iter().all(|path| {
    let before = blobs.get(&format!("{target}^:{}", path.path));
    let after = blobs.get(&format!("{target}:{}", path.path));
    let (Some(before), Some(BlobText::Text(after))) = (before, after) else {
      return false;
    };
    let before_text = match before {
      BlobText::Text(text) => Some(text.as_str()),
      BlobText::Missing => None,
      BlobText::Unreadable => return false,
    };
    // by `\n` alone (without a spurious trailing empty line): a line of the patch keeps its `\r`
    path.lines.iter().all(|line| {
      line.strip_prefix('-').is_some_and(|removed| {
        !before_text.is_some_and(|text| text.split_terminator('\n').any(|held| held == removed)) && !after.split_terminator('\n').any(|held| held == removed)
      })
    })
  })
}

/// The pairs of each commit no rung proved yet with the commits of the branch of its author and subject at another
/// author time (the newest `SUBJECT_TWINS_PER_COMMIT`), each with the fixups of the commit still unproven: candidates
/// for the twin check (`landed_by_pairing`), which decides by their content alone. A fixup is no commit of its own here
fn subject_twins(reads: &LandedReads, proofs: &Proofs<'_>) -> LandedPairing {
  let left: HashSet<&str> = proofs.left().into_iter().collect();
  let target_of = target_of_each_fixup(&reads.local);
  let fixups = fixups_by_target(&reads.local, |commit| left.contains(commit));
  // newest first, as the upstream is read
  let mut by_subject: HashMap<(&str, &str), Vec<(&str, u32)>> = HashMap::new();
  for commit in &reads.upstream {
    by_subject
      .entry((commit.key.email.as_str(), commit.key.subject.as_str()))
      .or_default()
      .push((commit.upstream.id.as_str(), commit.key.time));
  }
  let mut pairing = LandedPairing::default();
  for commit in reads.local.iter().filter(|commit| left.contains(commit.id.as_str()) && !target_of.contains_key(&commit.id)) {
    let key = CommitKey::from_message(&commit.author_email, commit.author_timestamp, &commit.message);
    let twins = by_subject.get(&(key.email.as_str(), key.subject.as_str())).map_or(&[][..], Vec::as_slice);
    // the same time was the ladder's pair already
    for (upstream, _) in twins.iter().filter(|(_, time)| *time != key.time).take(SUBJECT_TWINS_PER_COMMIT) {
      pairing.candidates.push(LandedCandidate {
        commit: commit.id.clone(),
        upstream: (*upstream).to_string(),
        landed_with: fixups.get(commit.id.as_str()).cloned().unwrap_or_default(),
        by: CandidateBy::Key,
      });
    }
  }
  pairing
}

/// The local commits a pairing proves landed: its drops with their proof, then each candidate whose upstream commit
/// holds every changed line of the candidate and its fixups (`interdiffs`, `local_only` empty), with its fixups: the
/// twin rule of `brd update` (`LandedTwin::is_same` of update-core); then each candidate whose twin lacks only removals
/// that its parent no longer had (`removed_before`)
fn landed_by_pairing(git_executor: &GitCommandExecutor, slot: &str, pairing: &LandedPairing) -> Result<Vec<(String, Proof)>> {
  let mut landed: Vec<(String, Proof)> = pairing.drops.iter().map(|drop| (drop.commit.clone(), Proof::of(drop.proof))).collect();
  let pairs: Vec<(Vec<&str>, &str)> = pairing
    .candidates
    .iter()
    .map(|candidate| (candidate.unit().collect(), candidate.upstream.as_str()))
    .collect();
  let mut removals = Vec::new();
  for (candidate, interdiff) in pairing.candidates.iter().zip(interdiffs(git_executor, slot, &pairs)?) {
    if interdiff.local_only.is_empty() {
      landed.extend(candidate.unit().map(|commit| (commit.to_string(), Proof::Twin)));
    } else if only_removals(&interdiff.local_only) {
      removals.push(candidate);
    }
  }
  for candidate in removed_before(git_executor, slot, &removals)? {
    landed.extend(candidate.unit().map(|commit| (commit.to_string(), Proof::TwinRemovedBefore)));
  }
  Ok(landed)
}

/// Whether every line one side of an interdiff has and the other lacks is a removed line: no added line, no mode, no
/// binary file
fn only_removals(lines: &[PathLines]) -> bool {
  lines.iter().all(|path| path.lines.iter().all(|line| line.starts_with('-')))
}

/// The `candidates` whose twin lacks only lines that the candidate and its fixups remove and that the file of the parent
/// of the twin does not hold at all: the whole interdiff (`full_interdiffs`, no cut), then the files of the parents in
/// one `cat-file --batch`. A file that is gone there, binary or larger than `REMOVED_BEFORE_MAX_BYTES` proves nothing
fn removed_before<'a>(git_executor: &GitCommandExecutor, slot: &str, candidates: &[&'a LandedCandidate]) -> Result<Vec<&'a LandedCandidate>> {
  if candidates.is_empty() {
    return Ok(Vec::new());
  }
  let pairs: Vec<(Vec<&str>, &str)> = candidates.iter().map(|candidate| (candidate.unit().collect(), candidate.upstream.as_str())).collect();
  let interdiffs = full_interdiffs(git_executor, slot, &pairs)?;
  let names: Vec<String> = candidates
    .iter()
    .zip(&interdiffs)
    .flat_map(|(candidate, interdiff)| interdiff.local_only.iter().map(|path| format!("{}^:{}", candidate.upstream, path.path)))
    .collect();
  let mut texts = read_texts(git_executor, slot, &names, REMOVED_BEFORE_MAX_BYTES)?.into_iter();
  let mut proven = Vec::new();
  for (candidate, interdiff) in candidates.iter().zip(&interdiffs) {
    let mut gone = only_removals(&interdiff.local_only);
    for path in &interdiff.local_only {
      let text = texts.next().flatten();
      // by `\n` alone: a line of the patch keeps its `\r`
      gone &= text.is_some_and(|text| path.lines.iter().all(|line| !text.split('\n').any(|held| Some(held) == line.strip_prefix('-'))));
    }
    if gone {
      proven.push(*candidate);
    }
  }
  Ok(proven)
}

#[cfg(test)]
mod folded_fixup_tests {
  use super::{Proof, Proofs, folded_fixups};
  use git_ops::lease_slot::UnlandedCommit;
  use std::collections::HashMap;
  use test_utils::git_test_utils::TestRepo;
  use test_utils::history::HistoryCommit;
  use test_utils::process_budget::{assert_processes, counting};

  fn proof_at(repo: &TestRepo, source: &str, target: &str, subject: &str, fixup_content: &str) -> Option<Proof> {
    repo.git(&["checkout", "-q", "--detach", source]);
    std::fs::write(repo.path().join("folded.txt"), fixup_content).unwrap();
    repo.git(&["add", "folded.txt"]);
    repo.git(&["commit", "-q", "-m", subject]);
    let candidate = repo.git(&["rev-parse", "HEAD"]);
    let commits = vec![UnlandedCommit {
      id: candidate.clone(),
      subject: subject.to_string(),
    }];
    let mut proofs = Proofs::new(&commits);
    folded_fixups(repo.git_executor(), repo.path_str(), &candidate, target, Some(source), &mut proofs).unwrap();
    proofs.proven.remove(&candidate)
  }

  fn proof(target_content: &str, fixup_content: &str) -> (String, Option<Proof>) {
    let repo = TestRepo::new();
    let source = repo.create_commit("base", "base.txt", "base\n");
    repo.create_commit("(lane) X", "folded.txt", target_content);
    let target = repo.git(&["rev-parse", "HEAD"]);
    (target.clone(), proof_at(&repo, &source, &target, "fixup! (lane) X", fixup_content))
  }

  fn run_folded(repo: &TestRepo, head: &str, tip: &str, base: Option<&str>, candidates: &[(&str, &str)]) -> HashMap<String, Proof> {
    let commits: Vec<UnlandedCommit> = candidates
      .iter()
      .map(|(id, subject)| UnlandedCommit {
        id: (*id).to_string(),
        subject: (*subject).to_string(),
      })
      .collect();
    let mut proofs = Proofs::new(&commits);
    folded_fixups(repo.git_executor(), repo.path_str(), head, tip, base, &mut proofs).unwrap();
    proofs.proven
  }

  #[test]
  fn newest_target_that_holds_every_changed_line_proves_a_folded_fixup() {
    let (target, proof) = proof("first\ntarget-only\n", "first\n");
    assert_eq!(proof, Some(Proof::FoldedFixup { target }));
  }

  #[test]
  fn a_target_missing_a_changed_line_does_not_prove_a_folded_fixup() {
    let (_, proof) = proof("first\ntarget-only\n", "first\nmissing\n");
    assert_eq!(proof, None);
  }

  #[test]
  fn an_older_target_with_the_fixup_line_does_not_override_a_newer_target() {
    let repo = TestRepo::new();
    let source = repo.create_commit("base", "base.txt", "base\n");
    repo.create_commit("(lane) X", "folded.txt", "first\n");
    let older = repo.git(&["rev-parse", "HEAD"]);
    repo.create_commit("(lane) X", "folded.txt", "newest\n");
    let newest = repo.git(&["rev-parse", "HEAD"]);
    let proof = proof_at(&repo, &source, &newest, "fixup! (lane) X", "first\n");
    assert_ne!(older, newest);
    assert!(proof.is_none());
  }

  #[test]
  fn prefixed_and_stacked_fixups_match_their_folded_target() {
    let repo = TestRepo::new();
    let source = repo.create_commit("base", "base.txt", "base\n");
    repo.git(&["branch", "home", &source]);
    let target = repo.commit_history("refs/heads/home", &[HistoryCommit::new("(b) Add login", &[("a.txt", "one\ntwo\nthree\nfour\n")])])[0].clone();

    repo.git(&["branch", "lease", &source]);
    let local = repo.commit_history(
      "refs/heads/lease",
      &[
        HistoryCommit::new("(b) fixup! Add login", &[("a.txt", "one\n")]),
        HistoryCommit::new("fixup! (b) Add login", &[("a.txt", "one\ntwo\n")]),
        HistoryCommit::new("(auth/b) fixup! Add login", &[("a.txt", "one\ntwo\nthree\n")]),
        HistoryCommit::new("(other) fixup! Add login", &[("a.txt", "one\ntwo\nthree\nfour\n")]),
      ],
    );
    let proven = run_folded(
      &repo,
      &local[3],
      &target,
      Some(&source),
      &[
        (&local[3], "(other) fixup! Add login"),
        (&local[2], "(auth/b) fixup! Add login"),
        (&local[1], "fixup! (b) Add login"),
        (&local[0], "(b) fixup! Add login"),
      ],
    );
    let expected = Proof::FoldedFixup { target };
    assert_eq!(proven.get(&local[0]), Some(&expected));
    assert_eq!(proven.get(&local[1]), Some(&expected));
    assert_eq!(proven.get(&local[2]), Some(&expected));
    assert_eq!(proven.get(&local[3]), None);
  }

  #[test]
  fn hash_prefix_chained_squash_and_amend_fixups_resolve_and_prove() {
    let repo = TestRepo::new();
    let base = repo.create_commit("base", "base.txt", "base\n");
    repo.git(&["branch", "lease", &base]);
    let t_old = repo.commit_history("refs/heads/lease", &[HistoryCommit::new("(b) Add login", &[("login.rs", "old\n")])])[0].clone();
    let hash_subject = format!("(b) fixup! {}", &t_old[..8]);
    let fixups = repo.commit_history(
      "refs/heads/lease",
      &[
        HistoryCommit::new(&hash_subject, &[("login.rs", "old\nhash\n")]),
        HistoryCommit::new("fixup! fixup! (b) Add login", &[("login.rs", "old\nhash\nchained\n")]),
        HistoryCommit::new("(b) squash! Add login", &[("login.rs", "old\nhash\nchained\nsquashed\n")]),
        HistoryCommit::new("(b) amend! Add login", &[("login.rs", "old\nhash\nchained\nsquashed\namended\n")]),
      ],
    );

    repo.git(&["branch", "home", &base]);
    let target = repo.commit_history(
      "refs/heads/home",
      &[HistoryCommit::new("(b) Add login", &[("login.rs", "old\nhash\nchained\nsquashed\namended\n")])],
    )[0]
      .clone();

    let proven = run_folded(
      &repo,
      &fixups[3],
      &target,
      Some(&t_old),
      &[
        (&fixups[3], "(b) amend! Add login"),
        (&fixups[2], "(b) squash! Add login"),
        (&fixups[1], "fixup! fixup! (b) Add login"),
        (&fixups[0], &hash_subject),
      ],
    );
    let expected = Proof::FoldedFixup { target };
    for id in &fixups {
      assert_eq!(proven.get(id), Some(&expected), "fixup {id} should be proven");
    }
  }

  #[test]
  fn folded_fixup_editing_or_deleting_target_lines_and_shared_lines_is_proven() {
    let repo = TestRepo::new();
    let base = repo.create_commit("base", "base.txt", "base\n");
    repo.git(&["branch", "lease", &base]);
    let lease = repo.commit_history(
      "refs/heads/lease",
      &[
        HistoryCommit::new("(b) Add login", &[("login.rs", "fn login() {\n  old();\n  drop_me();\n\n}\n")]),
        HistoryCommit::new("(b) fixup! Add login", &[("login.rs", "fn login() {\n  new();\n  drop_me();\n\n}\n\nfn helper() {\n}\n")]),
        HistoryCommit::new("(b) fixup! Add login", &[("login.rs", "fn login() {\n  new();\n\n}\n\nfn helper() {\n}\n")]),
      ],
    );
    let (t_old, f_edit, f_delete) = (&lease[0], &lease[1], &lease[2]);

    repo.git(&["branch", "home", &base]);
    let target = repo.commit_history(
      "refs/heads/home",
      &[HistoryCommit::new("(b) Add login", &[("login.rs", "fn login() {\n  new();\n\n}\n\nfn helper() {\n}\n")])],
    )[0]
      .clone();

    let git = counting();
    let commits = vec![
      UnlandedCommit {
        id: f_delete.clone(),
        subject: "(b) fixup! Add login".to_string(),
      },
      UnlandedCommit {
        id: f_edit.clone(),
        subject: "(b) fixup! Add login".to_string(),
      },
    ];
    let mut proofs = Proofs::new(&commits);
    folded_fixups(&git, repo.path_str(), f_delete, &target, Some(t_old), &mut proofs).unwrap();
    let expected = Proof::FoldedFixup { target };
    assert_eq!(proofs.proven.get(f_edit), Some(&expected));
    assert_eq!(proofs.proven.get(f_delete), Some(&expected));
    // two `log` walks + one batched `diff-tree`, no `cat-file` needed when `T_old` is present
    assert_processes(&git, &[("diff-tree", 1), ("log", 2)]);
  }

  #[test]
  fn unfolded_deletion_or_edit_of_target_lines_stays_unlanded() {
    let repo = TestRepo::new();
    let base = repo.create_commit("base", "base.txt", "base\n");
    repo.git(&["branch", "lease", &base]);
    let lease = repo.commit_history(
      "refs/heads/lease",
      &[
        HistoryCommit::new("(b) Add login", &[("login.rs", "fn login() {\n  dbg!(user);\n\n}\n")]),
        HistoryCommit::new("(b) fixup! Add login", &[("login.rs", "fn login() {\n\n}\n")]),
        HistoryCommit::new("(b) fixup! Add login", &[("login.rs", "fn login() {\n\n\n}\n")]),
      ],
    );
    let (t_old, f_del, f_blank) = (&lease[0], &lease[1], &lease[2]);

    // `T_old` was amended on home with an unrelated line, without folding either fixup
    repo.git(&["branch", "home", &base]);
    let target = repo.commit_history(
      "refs/heads/home",
      &[HistoryCommit::new(
        "(b) Add login",
        &[("login.rs", "fn login() {\n  dbg!(user);\n\n}\n"), ("other.txt", "ok\n")],
      )],
    )[0]
      .clone();

    let proven = run_folded(&repo, f_blank, &target, Some(t_old), &[(f_blank, "(b) fixup! Add login"), (f_del, "(b) fixup! Add login")]);
    assert!(proven.is_empty(), "neither unfolded fixup should be proven: {proven:?}");
  }

  #[test]
  fn partial_multi_fixup_folding_proves_only_the_folded_fixup() {
    let repo = TestRepo::new();
    let base = repo.create_commit("base", "base.txt", "base\n");

    // Case 1: F1 folded, F2 adds unpicked line
    repo.git(&["branch", "lease1", &base]);
    let l1 = repo.commit_history(
      "refs/heads/lease1",
      &[
        HistoryCommit::new("(b) Feature", &[("f.txt", "base\n")]),
        HistoryCommit::new("(b) fixup! Feature", &[("f.txt", "base\na\nb\n")]),
        HistoryCommit::new("(b) fixup! Feature", &[("f.txt", "base\na\nb\nc\n")]),
      ],
    );
    repo.git(&["branch", "home1", &base]);
    let t1 = repo.commit_history("refs/heads/home1", &[HistoryCommit::new("(b) Feature", &[("f.txt", "base\na\nb\n")])])[0].clone();
    let p1 = run_folded(&repo, &l1[2], &t1, Some(&l1[0]), &[(&l1[2], "(b) fixup! Feature"), (&l1[1], "(b) fixup! Feature")]);
    assert_eq!(p1.get(&l1[1]), Some(&Proof::FoldedFixup { target: t1 }));
    assert_eq!(p1.get(&l1[2]), None);

    // Case 2: F1 adds a+b (folded), F2 deletes b (NOT folded): F1 must not cancel F2 via the group check
    repo.git(&["branch", "lease2", &base]);
    let l2 = repo.commit_history(
      "refs/heads/lease2",
      &[
        HistoryCommit::new("(b) Feature", &[("f.txt", "base\n")]),
        HistoryCommit::new("(b) fixup! Feature", &[("f.txt", "base\na\nb\n")]),
        HistoryCommit::new("(b) fixup! Feature", &[("f.txt", "base\na\n")]),
      ],
    );
    repo.git(&["branch", "home2", &base]);
    let t2 = repo.commit_history("refs/heads/home2", &[HistoryCommit::new("(b) Feature", &[("f.txt", "base\na\nb\n")])])[0].clone();
    let p2 = run_folded(&repo, &l2[2], &t2, Some(&l2[0]), &[(&l2[2], "(b) fixup! Feature"), (&l2[1], "(b) fixup! Feature")]);
    assert_eq!(p2.get(&l2[1]), Some(&Proof::FoldedFixup { target: t2 }));
    assert_eq!(p2.get(&l2[2]), None, "unfolded deletion F2 must not be proven via cancellation with folded F1");
  }

  #[test]
  fn combined_multi_fixup_proves_when_second_fixup_edits_first_fixups_lines() {
    let repo = TestRepo::new();
    let base = repo.create_commit("base", "base.txt", "base\n");
    repo.git(&["branch", "lease", &base]);
    let lease = repo.commit_history(
      "refs/heads/lease",
      &[
        HistoryCommit::new("(b) Feature", &[("f.txt", "base\n")]),
        HistoryCommit::new("(b) fixup! Feature", &[("f.txt", "base\nv1\n")]),
        HistoryCommit::new("(b) fixup! Feature", &[("f.txt", "base\nv2\n")]),
      ],
    );
    repo.git(&["branch", "home", &base]);
    let target = repo.commit_history("refs/heads/home", &[HistoryCommit::new("(b) Feature", &[("f.txt", "base\nv2\n")])])[0].clone();

    let proven = run_folded(
      &repo,
      &lease[2],
      &target,
      Some(&lease[0]),
      &[(&lease[2], "(b) fixup! Feature"), (&lease[1], "(b) fixup! Feature")],
    );
    let expected = Proof::FoldedFixup { target };
    assert_eq!(proven.get(&lease[1]), Some(&expected));
    assert_eq!(proven.get(&lease[2]), Some(&expected));
  }

  #[test]
  fn multi_fixup_group_rejects_unfolded_cancellations_reverted_mode_and_empty_fixups() {
    let repo = TestRepo::new();
    let base = repo.create_commit("base", "base.txt", "base\n");

    // 1. 3 fixups: F1 folded (a, b, c), F2 & F3 unfolded deletions (a, b) -> only F1 proven
    repo.git(&["branch", "l1", &base]);
    let l1 = repo.commit_history(
      "refs/heads/l1",
      &[
        HistoryCommit::new("(b) Feature", &[("f.txt", "base\n")]),
        HistoryCommit::new("(b) fixup! Feature", &[("f.txt", "base\na\nb\nc\n")]),
        HistoryCommit::new("(b) fixup! Feature", &[("f.txt", "base\nb\nc\n")]),
        HistoryCommit::new("(b) fixup! Feature", &[("f.txt", "base\nc\n")]),
      ],
    );
    repo.git(&["branch", "h1", &base]);
    let t1 = repo.commit_history("refs/heads/h1", &[HistoryCommit::new("(b) Feature", &[("f.txt", "base\na\nb\nc\n")])])[0].clone();
    let p1 = run_folded(
      &repo,
      &l1[3],
      &t1,
      Some(&l1[0]),
      &[(&l1[3], "(b) fixup! Feature"), (&l1[2], "(b) fixup! Feature"), (&l1[1], "(b) fixup! Feature")],
    );
    assert_eq!(p1.get(&l1[1]), Some(&Proof::FoldedFixup { target: t1 }));
    assert_eq!(p1.get(&l1[2]), None);
    assert_eq!(p1.get(&l1[3]), None);

    // 2. 3 fixups: F1 & F2 folded (edit x -> y), F3 unfolded deletion of a -> F3 stays unlanded
    repo.git(&["branch", "l2", &base]);
    let l2 = repo.commit_history(
      "refs/heads/l2",
      &[
        HistoryCommit::new("(b) Feature", &[("f.txt", "base\n")]),
        HistoryCommit::new("(b) fixup! Feature", &[("f.txt", "base\na\nx\n")]),
        HistoryCommit::new("(b) fixup! Feature", &[("f.txt", "base\na\ny\n")]),
        HistoryCommit::new("(b) fixup! Feature", &[("f.txt", "base\ny\n")]),
      ],
    );
    repo.git(&["branch", "h2", &base]);
    let t2 = repo.commit_history("refs/heads/h2", &[HistoryCommit::new("(b) Feature", &[("f.txt", "base\na\ny\n")])])[0].clone();
    let p2 = run_folded(
      &repo,
      &l2[3],
      &t2,
      Some(&l2[0]),
      &[(&l2[3], "(b) fixup! Feature"), (&l2[2], "(b) fixup! Feature"), (&l2[1], "(b) fixup! Feature")],
    );
    assert_eq!(p2.get(&l2[3]), None);

    // 3. Symmetric re-addition: T_old has a; F1 deletes a & adds x, F2 edits x -> y (folded); F3 re-adds a (unfolded)
    repo.git(&["branch", "l3", &base]);
    let l3 = repo.commit_history(
      "refs/heads/l3",
      &[
        HistoryCommit::new("(b) Feature", &[("f.txt", "base\na\n")]),
        HistoryCommit::new("(b) fixup! Feature", &[("f.txt", "base\nx\n")]),
        HistoryCommit::new("(b) fixup! Feature", &[("f.txt", "base\ny\n")]),
        HistoryCommit::new("(b) fixup! Feature", &[("f.txt", "base\na\ny\n")]),
      ],
    );
    repo.git(&["branch", "h3", &base]);
    let t3 = repo.commit_history("refs/heads/h3", &[HistoryCommit::new("(b) Feature", &[("f.txt", "base\ny\n")])])[0].clone();
    let p3 = run_folded(
      &repo,
      &l3[3],
      &t3,
      Some(&l3[0]),
      &[(&l3[3], "(b) fixup! Feature"), (&l3[2], "(b) fixup! Feature"), (&l3[1], "(b) fixup! Feature")],
    );
    assert_eq!(p3.get(&l3[3]), None);

    // 4. Partial cancellation (+2 - 1): F1 adds a, a, x; F2 edits x -> y (folded); F3 deletes one a (unfolded)
    repo.git(&["branch", "l4", &base]);
    let l4 = repo.commit_history(
      "refs/heads/l4",
      &[
        HistoryCommit::new("(b) Feature", &[("f.txt", "base\n")]),
        HistoryCommit::new("(b) fixup! Feature", &[("f.txt", "base\na\na\nx\n")]),
        HistoryCommit::new("(b) fixup! Feature", &[("f.txt", "base\na\na\ny\n")]),
        HistoryCommit::new("(b) fixup! Feature", &[("f.txt", "base\na\ny\n")]),
      ],
    );
    repo.git(&["branch", "h4", &base]);
    let t4 = repo.commit_history("refs/heads/h4", &[HistoryCommit::new("(b) Feature", &[("f.txt", "base\na\na\ny\n")])])[0].clone();
    let p4 = run_folded(
      &repo,
      &l4[3],
      &t4,
      Some(&l4[0]),
      &[(&l4[3], "(b) fixup! Feature"), (&l4[2], "(b) fixup! Feature"), (&l4[1], "(b) fixup! Feature")],
    );
    assert_eq!(p4.get(&l4[3]), None);

    // 5. Reverted mode change: F1 sets +x & edits text (folded), F2 reverts -x (unfolded), T' still has +x
    repo.git(&["checkout", "-q", "-f", &base]);
    let m_base = repo.create_commit("mode-base", "m.txt", "init\n");
    let m_t_old = repo.create_commit("(b) Mode", "m.txt", "init\nbase\n");
    std::fs::write(repo.path().join("m.txt"), "init\nbase\nadded\n").unwrap();
    repo.git(&["add", "m.txt"]);
    repo.git(&["update-index", "--chmod=+x", "m.txt"]);
    let m_f1 = repo.commit_with(&["-m", "(b) fixup! Mode"], &[]);
    repo.git(&["update-index", "--chmod=-x", "m.txt"]);
    let m_f2 = repo.commit_with(&["-m", "(b) fixup! Mode"], &[]);
    repo.git(&["checkout", "-q", "-f", &m_base]);
    std::fs::write(repo.path().join("m.txt"), "init\nbase\nadded\n").unwrap();
    repo.git(&["add", "m.txt"]);
    repo.git(&["update-index", "--chmod=+x", "m.txt"]);
    let m_t_prime = repo.commit_with(&["-m", "(b) Mode"], &[]);
    let p_mode = run_folded(&repo, &m_f2, &m_t_prime, Some(&m_t_old), &[(&m_f2, "(b) fixup! Mode"), (&m_f1, "(b) fixup! Mode")]);
    assert_eq!(p_mode.get(&m_f1), Some(&Proof::FoldedFixup { target: m_t_prime }));
    assert_eq!(p_mode.get(&m_f2), None);

    // 6. Empty fixup (--allow-empty) cannot piggyback on folded [F1, F2] editing x -> y
    repo.git(&["branch", "l6", &base]);
    let l6 = repo.commit_history(
      "refs/heads/l6",
      &[
        HistoryCommit::new("(b) Feature", &[("f.txt", "base\n")]),
        HistoryCommit::new("(b) fixup! Feature", &[("f.txt", "base\nx\n")]),
        HistoryCommit::new("(b) fixup! Feature", &[("f.txt", "base\ny\n")]),
      ],
    );
    repo.git(&["checkout", "-q", "-f", "l6"]);
    let f_empty = repo.commit_with(&["--allow-empty", "-m", "(b) squash! Feature"], &[]);
    repo.git(&["branch", "h6", &base]);
    let t6 = repo.commit_history("refs/heads/h6", &[HistoryCommit::new("(b) Feature", &[("f.txt", "base\ny\n")])])[0].clone();
    let p6 = run_folded(
      &repo,
      &f_empty,
      &t6,
      Some(&l6[0]),
      &[(&f_empty, "(b) squash! Feature"), (&l6[2], "(b) fixup! Feature"), (&l6[1], "(b) fixup! Feature")],
    );
    assert_eq!(p6.get(&f_empty), None, "empty fixup must never piggyback on a multi-fixup group");
  }

  #[test]
  fn no_pre_fold_target_proves_removal_absent_from_target_and_parent() {
    let repo = TestRepo::new();
    let source = repo.create_commit_with_files("base", &[("existing.txt", "keep\n"), ("other.txt", "gone\n")]);

    // T' created `created.txt` after `source`, without `T_old` in `HEAD ^tip`
    repo.git(&["branch", "home", &source]);
    let target = repo.commit_history("refs/heads/home", &[HistoryCommit::new("(b) Add login", &[("created.txt", "new_line\nstill_here\n")])])[0].clone();

    // Positive: F removes `old_line` (absent from T'^ and T') and adds `new_line` (present in T')
    repo.git(&["branch", "lease-ok", &source]);
    let ok = repo.commit_history(
      "refs/heads/lease-ok",
      &[
        HistoryCommit::new("setup", &[("created.txt", "old_line\n")]),
        HistoryCommit::new("(b) fixup! Add login", &[("created.txt", "new_line\n")]),
      ],
    );
    let git = counting();
    let commits = vec![UnlandedCommit {
      id: ok[1].clone(),
      subject: "(b) fixup! Add login".to_string(),
    }];
    let mut proofs = Proofs::new(&commits);
    folded_fixups(&git, repo.path_str(), &ok[1], &target, Some(&source), &mut proofs).unwrap();
    assert_eq!(proofs.proven.get(&ok[1]), Some(&Proof::FoldedFixup { target: target.clone() }));
    assert_processes(&git, &[("cat-file", 1), ("diff-tree", 1), ("log", 2)]);

    // Negative 1: F removes `still_here`, which T' still holds
    repo.git(&["branch", "lease-kept", &source]);
    let kept = repo.commit_history(
      "refs/heads/lease-kept",
      &[
        HistoryCommit::new("setup", &[("created.txt", "still_here\n")]),
        HistoryCommit::new("(b) fixup! Add login", &[("created.txt", "new_line\n")]),
      ],
    );
    let proven_kept = run_folded(&repo, &kept[1], &target, Some(&source), &[(&kept[1], "(b) fixup! Add login")]);
    assert!(proven_kept.is_empty());

    // Negative 2: F deletes a line from `other.txt`, which T' did not touch
    repo.git(&["branch", "lease-untouched", &source]);
    let untouched = repo.commit_history("refs/heads/lease-untouched", &[HistoryCommit::new("(b) fixup! Add login", &[("other.txt", "")])]);
    let proven_untouched = run_folded(&repo, &untouched[0], &target, Some(&source), &[(&untouched[0], "(b) fixup! Add login")]);
    assert!(proven_untouched.is_empty());

    // Negative 3: T' deleted `other.txt` (`T':other.txt` is Missing) while F removes a line not in `T'^:other.txt`
    repo.git(&["branch", "home-del", &source]);
    let del_target = repo.commit_history("refs/heads/home-del", &[HistoryCommit::new("(b) Delete other", &[]).deleting(&["other.txt"])])[0].clone();
    repo.git(&["branch", "lease-del", &source]);
    let del_fixup = repo.commit_history(
      "refs/heads/lease-del",
      &[
        HistoryCommit::new("setup", &[("other.txt", "gone\nextra\n")]),
        HistoryCommit::new("(b) fixup! Delete other", &[("other.txt", "gone\n")]),
      ],
    );
    let proven_del = run_folded(&repo, &del_fixup[1], &del_target, Some(&source), &[(&del_fixup[1], "(b) fixup! Delete other")]);
    assert!(proven_del.is_empty());
  }

  #[test]
  fn non_fixup_candidates_run_no_git_processes() {
    let repo = TestRepo::new();
    let source = repo.create_commit("base", "base.txt", "base\n");
    let commit = repo.create_commit("(b) Regular commit", "a.txt", "a\n");
    let empty_marker = repo.create_commit("(b) fixup! ", "b.txt", "b\n");

    let git = counting();
    let commits = vec![
      UnlandedCommit {
        id: empty_marker,
        subject: "(b) fixup! ".to_string(),
      },
      UnlandedCommit {
        id: commit,
        subject: "(b) Regular commit".to_string(),
      },
    ];
    let mut proofs = Proofs::new(&commits);
    folded_fixups(&git, repo.path_str(), &commits[0].id, &source, Some(&source), &mut proofs).unwrap();
    assert!(proofs.proven.is_empty());
    assert_processes(&git, &[]);
  }
}
