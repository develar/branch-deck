//! The fixup commit of a commit ahead of the baseline (`brd fixup`; openspec/specs/commit/fixups/spec.md): what the
//! index stages, committed on HEAD as `(prefix) fixup! <subject>` of its target, the `(prefix)` the target's
//! (`git_ops::index_commit`), so that `brd fold` folds it there and the grouping keeps it in the target's branch. The
//! target and the commit before the repository lock, under it only the witness of HEAD and the compare-and-swap move
//! (`RewriteOptions::lock_prepared`). In a lease of the pool (`lease_home`), of the commits its home branch lacks, on
//! its detached HEAD too.

use crate::commit_ids::resolve_commit_ids;
use crate::repository_lock::RewriteOptions;
use crate::snapshot::CommitsAhead;
use anyhow::Result;
use domain_types::commit::Commit;
use domain_types::error::ErrorCode;
use git_executor::git_command_executor::GitCommandExecutor;
use git_ops::autosquash_targets::{FixupTarget, fixup_targets};
use git_ops::commit_signing::{Signing, commit_signing};
use git_ops::index_commit::{PreparedIndexCommit, prepare_index_commit};
use git_ops::revs::{short_id, with_dirs_of};
use sync_utils::commit_subject::{parse_subject, subject_parts};
use tracing::{info, instrument};

/// A target that no fixup can name: not one commit ahead of the baseline (of the home branch in a lease), or a fixup
/// without a target itself; nothing was written
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FixupRefused {
  #[error("Ambiguous commit id: {0}")]
  Ambiguous(String),
  #[error("Not a commit ahead of the baseline: {0}")]
  NotAhead(String),
  #[error("Commit {0} is a fixup without a target in this range: name the commit it should fold into")]
  OrphanTarget(String),
}

impl FixupRefused {
  /// The code `bd` answers
  #[must_use]
  pub const fn code(&self) -> ErrorCode {
    match self {
      Self::NotAhead(_) => ErrorCode::NotAheadOfBaseline,
      Self::Ambiguous(_) | Self::OrphanTarget(_) => ErrorCode::InvalidArguments,
    }
  }

  /// The commit it names, as it was given
  #[must_use]
  pub fn commit(&self) -> &str {
    match self {
      Self::Ambiguous(commit) | Self::NotAhead(commit) | Self::OrphanTarget(commit) => commit,
    }
  }
}

/// The fixup commit `brd fixup <target>` asks for: its target among the commits ahead and the message that names it
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FixupSelection {
  /// The commit the fixup folds into, full id: the final target when the commit named is a fixup itself
  pub target: String,
  pub target_subject: String,
  /// `(prefix) fixup! <subject>`, or `(prefix) fixup! <id>` when another commit of that subject is older
  pub subject: String,
  /// HEAD as the commits ahead end: the parent of the fixup, unless another commit came on top since
  pub head: String,
}

/// The fixup that `brd fixup <target>` asks for (`target` an id, abbreviated or full): the commits ahead of the
/// baseline (of `lease_home` in a lease, `CommitsAhead::read_for`), one `log`, the target among them and the subject
/// that names it as `brd fold` resolves it (`fixup_targets`). No lock, nothing written
///
/// # Errors
/// `FixupRefused`, and the errors of the read
#[instrument(skip(git_executor))]
pub fn select_fixup(git_executor: &GitCommandExecutor, repo_path: &str, target: &str, lease_home: Option<&str>) -> Result<FixupSelection> {
  let ahead = CommitsAhead::read_for(git_executor, repo_path, lease_home)?.commits;
  let candidates: Vec<&str> = ahead.iter().map(|commit| commit.id.as_str()).collect();
  let resolved = resolve_commit_ids(&[target.to_string()], &candidates);
  if !resolved.ambiguous.is_empty() {
    return Err(FixupRefused::Ambiguous(target.to_string()).into());
  }
  let Some(full) = resolved.full.into_iter().next() else {
    return Err(FixupRefused::NotAhead(target.to_string()).into());
  };
  let resolutions = fixup_targets(&ahead);
  let index = ahead.iter().position(|commit| commit.id == full).expect("resolved among the commits ahead");
  let final_target = match resolutions[index] {
    FixupTarget::Commit => &ahead[index],
    FixupTarget::Fixup(target) => &ahead[target],
    FixupTarget::Orphan => return Err(FixupRefused::OrphanTarget(target.to_string()).into()),
  };
  let subject = fixup_subject(&ahead, final_target);
  Ok(FixupSelection {
    target: final_target.id.clone(),
    target_subject: final_target.subject.clone(),
    subject,
    head: ahead.last().map_or_else(String::new, |commit| commit.id.clone()),
  })
}

/// The subject of a fixup of `target` among `ahead` (oldest first): `(prefix) fixup! <rest>` with the `(prefix)` of
/// the target, or `fixup! <subject>` without one; by the id of the target when its subject would name another commit
/// (an older one of the same subject)
fn fixup_subject(ahead: &[Commit], target: &Commit) -> String {
  let parsed = parse_subject(&target.subject);
  let named = |text: &str| parsed.prefix.map_or_else(|| format!("fixup! {text}"), |prefix| format!("({prefix}) fixup! {text}"));
  let by_subject = named(parsed.rest);
  if folds_into(ahead, &by_subject, &target.id) {
    return by_subject;
  }
  named(short_id(&target.id))
}

/// Whether a fixup with `subject` after `ahead` folds into `target`, as `brd fold` resolves it
fn folds_into(ahead: &[Commit], subject: &str, target: &str) -> bool {
  let Some(last) = ahead.last() else { return false };
  let mut probe = last.clone();
  probe.id = String::new();
  probe.subject = subject.to_string();
  probe.message = format!("{subject}\n");
  probe.subject_parts = subject_parts(subject);
  let mut commits: Vec<&Commit> = ahead.iter().collect();
  commits.push(&probe);
  matches!(fixup_targets(&commits).last(), Some(FixupTarget::Fixup(at)) if ahead[*at].id == target)
}

/// What `fixup_commit_core` committed
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FixupCommitted {
  /// The fixup commit, HEAD now
  pub commit: String,
  pub previous_head: String,
}

/// Commit what the index stages on HEAD as the fixup of `selection` (`select_fixup`): the commit before the repository
/// lock (`prepare_index_commit`), under it only the witness of HEAD and its compare-and-swap move, the index and the
/// working tree untouched, on HEAD as it is then (a commit added on top since the selection is the parent); another HEAD
/// than `options` expects is `HeadMoved`. With `lease_home`, a detached HEAD moves itself and stays detached. Refused,
/// with nothing changed: `NothingStaged`, a conflict in the index, a rebase in progress, a detached HEAD outside a lease
#[instrument(skip(git_executor, options, selection), fields(target = %selection.target))]
pub fn fixup_commit_core(
  git_executor: &GitCommandExecutor,
  repo_path: &str,
  selection: &FixupSelection,
  options: &RewriteOptions,
  lease_home: Option<&str>,
) -> Result<FixupCommitted> {
  // the guards and the lock take the directories read here
  let git_executor = &with_dirs_of(git_executor, repo_path)?;
  let signing = commit_signing(git_executor, repo_path)?;
  let prepare = || prepare_fixup(git_executor, repo_path, selection, options, (signing, lease_home.is_some()));
  let (prepared, _lock) = options.lock_prepared(git_executor, repo_path, prepare(), prepare)?;
  prepared.apply(git_executor, repo_path, "fixup")?;
  info!(commit = %prepared.new_head(), "committed the fixup");
  Ok(FixupCommitted {
    commit: prepared.new_head().to_string(),
    previous_head: prepared.old_head().to_string(),
  })
}

/// The trial of `fixup_commit_core`: the same commit written and dropped, no lock and no move; refused as the commit
/// would be (`NothingStaged`, `HeadMoved` on another HEAD than `options` expects). Answers the HEAD it was made on
#[instrument(skip(git_executor, options, selection), fields(target = %selection.target))]
pub fn check_fixup_commit(git_executor: &GitCommandExecutor, repo_path: &str, selection: &FixupSelection, options: &RewriteOptions, lease_home: Option<&str>) -> Result<String> {
  let git_executor = &with_dirs_of(git_executor, repo_path)?;
  let prepared = prepare_fixup(git_executor, repo_path, selection, options, (Signing::Off, lease_home.is_some()))?;
  prepared.discard(git_executor, repo_path);
  Ok(prepared.old_head().to_string())
}

/// The fixup commit of `selection` written on a temporary ref, on HEAD as it is, the one `options` expects
fn prepare_fixup(
  git_executor: &GitCommandExecutor,
  repo_path: &str,
  selection: &FixupSelection,
  options: &RewriteOptions,
  (signing, detached): (Signing, bool),
) -> Result<PreparedIndexCommit> {
  let prepared = prepare_index_commit(git_executor, repo_path, &selection.subject, signing, detached)?;
  if let Err(moved) = options.ensure_head(git_executor, repo_path, prepared.old_head()) {
    prepared.discard(git_executor, repo_path);
    return Err(moved.into());
  }
  Ok(prepared)
}

#[cfg(test)]
#[path = "fixup_test.rs"]
mod fixup_test;
