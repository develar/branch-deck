//! The target of each `fixup!`, `squash!` and `amend!` commit of a range, with the rules of `git rebase --autosquash`
//! (`todo_list_rearrange_squash`). Pure, no git: the plan of a squash (`history_rewrite::autosquash::plan_autosquash`)
//! and the landed pairing (`landed_pairing`, a fixup landed with its target) read it.

use domain_types::commit::Commit;
use domain_types::stack::leaf_of;
use std::borrow::Borrow;
use std::collections::HashMap;
use sync_utils::commit_subject::{autosquash_subject, first_marker, parse_subject};

/// How a commit of the range resolved, by position
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FixupTarget {
  /// Not a fixup
  Commit,
  /// A fixup of the commit at this position (the final target of a chain)
  Fixup(usize),
  /// A fixup without a target among the older commits
  Orphan,
}

/// The target of each commit of `commits` (oldest first), by position: markers at the start or after a `(prefix)` are
/// stripped, then the target is the oldest older commit with
///   1. exactly that subject;
///   2. an id starting with it, if it is a hash prefix of at least 4 hex digits that matches one commit;
///   3. the same subject without the `(prefix)`, if the prefixes agree when the fixup names one;
///   4. a subject (or, prefixes agreeing, a subject without the `(prefix)`) starting with it.
///
/// A fixup of a fixup (by hash) goes to the final target. A fixup without a target is an orphan. Prefixes agree when
/// they name the same branch, so `fixup! (login) X` and `(login) fixup! X` find `(auth/login) X`.
#[must_use]
pub fn fixup_targets<C: Borrow<Commit>>(commits: &[C]) -> Vec<FixupTarget> {
  let entries: Vec<(&str, &str)> = commits
    .iter()
    .map(Borrow::<Commit>::borrow)
    .map(|commit| (commit.id.as_str(), commit.subject.as_str()))
    .collect();
  fixup_targets_by_subject(&entries)
}

/// `fixup_targets` over `(id, subject)` pairs (oldest first), for callers that read ids and subjects without full
/// `Commit` records (e.g. `HEAD ^tip` in `lease_pool::landed_work`)
#[must_use]
pub fn fixup_targets_by_subject(commits: &[(&str, &str)]) -> Vec<FixupTarget> {
  let mut resolutions: Vec<FixupTarget> = Vec::with_capacity(commits.len());
  // full subject -> oldest position
  let mut by_subject: HashMap<&str, usize> = HashMap::new();
  for (index, &(_, subject)) in commits.iter().enumerate() {
    let resolution = match first_marker(subject) {
      None => FixupTarget::Commit,
      Some(_) => match find_target(commits, &by_subject, index) {
        None => FixupTarget::Orphan,
        Some(target) => match resolutions[target] {
          FixupTarget::Commit => FixupTarget::Fixup(target),
          FixupTarget::Fixup(final_target) => FixupTarget::Fixup(final_target),
          FixupTarget::Orphan => FixupTarget::Orphan,
        },
      },
    };
    resolutions.push(resolution);
    by_subject.entry(subject).or_insert(index);
  }
  resolutions
}

/// The newest non-autosquash commit in `candidates` (newest first, `(id, subject)`) matching `wanted` (a target
/// subject from `autosquash_subject` or a pre-fold target's subject), by the subject rules of `fixup_targets`:
///   1. exact full subject;
///   2. the same subject without the `(prefix)`, if prefixes agree when `wanted` names one;
///   3. a subject (or, prefixes agreeing, a subject without the `(prefix)`) starting with it.
///
/// Commits in `candidates` that are themselves autosquash commits are skipped.
#[must_use]
pub fn find_folded_target<'a>(candidates: &[(&'a str, &'a str)], wanted: &str) -> Option<&'a str> {
  find_subject_match(candidates, wanted, true).map(|position| candidates[position].0)
}

/// Fixup id -> the id of its target (`fixup_targets`)
#[must_use]
pub fn target_of_each_fixup(commits: &[Commit]) -> HashMap<String, String> {
  commits
    .iter()
    .zip(fixup_targets(commits))
    .filter_map(|(commit, resolution)| match resolution {
      FixupTarget::Fixup(target) => Some((commit.id.clone(), commits[target].id.clone())),
      FixupTarget::Commit | FixupTarget::Orphan => None,
    })
    .collect()
}

/// The fixups of each target among `local` (`target_of_each_fixup`), oldest first, of the fixups that `keep` takes
#[must_use]
pub fn fixups_by_target<'a>(local: &'a [Commit], keep: impl Fn(&str) -> bool) -> HashMap<&'a str, Vec<String>> {
  let mut fixups: HashMap<&'a str, Vec<String>> = HashMap::new();
  for (commit, resolution) in local.iter().zip(fixup_targets(local)) {
    if let FixupTarget::Fixup(target) = resolution
      && keep(&commit.id)
    {
      fixups.entry(local[target].id.as_str()).or_default().push(commit.id.clone());
    }
  }
  fixups
}

/// Whether `candidate`'s `(prefix)` agrees with `wanted`'s: any candidate agrees when `wanted` names no prefix, else
/// both must name prefixes with the same leaf branch (`leaf_of`)
fn prefixes_agree(wanted: Option<&str>, candidate: Option<&str>) -> bool {
  wanted.is_none_or(|prefix| candidate.is_some_and(|candidate| leaf_of(prefix).is_some_and(|leaf| leaf_of(candidate).as_ref() == Some(&leaf))))
}

/// The first non-autosquash commit in `candidates` matching `wanted` by subject: exact full subject (when `check_exact`
/// is true), then same subject without `(prefix)` with agreeing prefixes, then prefix match
fn find_subject_match(candidates: &[(&str, &str)], wanted: &str, check_exact: bool) -> Option<usize> {
  if wanted.is_empty() {
    return None;
  }
  let parsed = parse_subject(wanted);
  // fixups are not targets of a subject match, whether their marker is before or after the prefix
  let non_fixups = || candidates.iter().enumerate().filter(|(_, (_, subject))| autosquash_subject(subject).is_none());
  if check_exact && let Some((position, _)) = non_fixups().find(|(_, (_, subject))| *subject == wanted) {
    return Some(position);
  }
  if let Some((position, _)) = non_fixups().find(|(_, (_, subject))| {
    let candidate = parse_subject(subject);
    candidate.rest == parsed.rest && prefixes_agree(parsed.prefix, candidate.prefix)
  }) {
    return Some(position);
  }
  if parsed.rest.is_empty() {
    return None;
  }
  non_fixups()
    .find(|(_, (_, subject))| {
      let candidate = parse_subject(subject);
      subject.starts_with(wanted) || (prefixes_agree(parsed.prefix, candidate.prefix) && candidate.rest.starts_with(parsed.rest))
    })
    .map(|(position, _)| position)
}

/// The position of the target of the fixup at `index`, among the older commits
fn find_target(commits: &[(&str, &str)], by_subject: &HashMap<&str, usize>, index: usize) -> Option<usize> {
  let fixup = autosquash_subject(commits[index].1)?;
  let wanted = fixup.names.as_ref();
  if wanted.is_empty() {
    return None;
  }
  if let Some(&target) = by_subject.get(wanted) {
    return Some(target);
  }

  let older = &commits[..index];
  if fixup.after_markers.len() >= 4 && fixup.after_markers.bytes().all(|b| b.is_ascii_hexdigit()) {
    let wanted_id = fixup.after_markers.to_ascii_lowercase();
    let mut matches = older.iter().enumerate().filter(|(_, (id, _))| id.starts_with(&wanted_id));
    if let (Some((target, _)), None) = (matches.next(), matches.next()) {
      return Some(target);
    }
  }

  find_subject_match(older, wanted, false)
}

#[cfg(test)]
#[path = "autosquash_targets_test.rs"]
mod autosquash_targets_test;
