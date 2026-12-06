//! A commit of what the user's index stages, on HEAD, without `git commit` and without a write of the index or the
//! working tree (`brd fixup`; docs/design/git-operations.md, "Fixup commits"): the tree of a copy of the index (one
//! `write-tree`), the author and the committer as git forms them (`var`), one `fast-import` of the commit on a
//! temporary ref, then the move of HEAD with compare-and-swap (`RewriteTarget::add_move`). The index stays as it is:
//! what it stages is in HEAD now, so it matches HEAD there. No hook runs, as for every commit Branch Deck writes.

use crate::commit_signing::Signing;
use crate::commit_writer::{EditedCommit, WrittenEdit, complete_line, current_committer, discard_temp_refs, write_edited_commit};
use crate::ref_transaction::RefTransaction;
use crate::revs::{checked_out_target, known_dirs};
use crate::rewrite_guard::{RewriteTarget, ensure_no_operation_in_progress};
use crate::worktree_snapshot::IndexCopy;
use anyhow::{Result, anyhow};
use git_executor::git_command_executor::GitCommandExecutor;
use std::path::Path;
use tracing::instrument;

/// The index stages nothing: its tree is the tree of HEAD. Nothing was written
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("Nothing is staged: the index has the files of HEAD. Stage the change with `git add` first")]
pub struct NothingStaged;

/// The commit of the index, written on a temporary ref: HEAD has not moved. `apply` moves it, `discard` abandons it
#[derive(Debug)]
pub struct PreparedIndexCommit {
  target: RewriteTarget,
  written: WrittenEdit,
}

impl PreparedIndexCommit {
  /// HEAD the commit is made on, its parent
  #[must_use]
  pub fn old_head(&self) -> &str {
    &self.target.head
  }

  /// The branch HEAD is on; [`DETACHED`](crate::revs::DETACHED) for a detached HEAD of a lease
  #[must_use]
  pub fn branch(&self) -> &str {
    &self.target.branch
  }

  /// The new commit, HEAD once it moved
  #[must_use]
  pub fn new_head(&self) -> &str {
    &self.written.commit
  }

  /// Move HEAD onto the commit in one transaction with compare-and-swap, its temporary ref deleted, `operation` the
  /// reflog message; HEAD that moved meanwhile changes nothing
  pub fn apply(&self, git_executor: &GitCommandExecutor, repo_path: &str, operation: &str) -> Result<()> {
    let mut transaction = RefTransaction::new();
    self.target.add_move(&mut transaction, &self.written.commit);
    self.written.delete_temp_ref(&mut transaction);
    transaction.commit(git_executor, repo_path, operation).map_err(|e| {
      self.discard(git_executor, repo_path);
      anyhow!("{} changed while committing, try again: {e:#}", self.target.branch)
    })
  }

  /// Delete the temporary ref, leaving the commit to `git gc`
  pub fn discard(&self, git_executor: &GitCommandExecutor, repo_path: &str) {
    discard_temp_refs(git_executor, repo_path, &self.written.temp_ref, |transaction| self.written.delete_temp_ref(transaction));
  }
}

/// Write the commit of what the index of the worktree at `repo_path` stages on HEAD with `message` (a final newline
/// added), signed as `signing` says, on a temporary ref: HEAD does not move. The guards: no rebase, merge, cherry-pick
/// or revert in progress, HEAD on a branch (or, with `detached`, a detached HEAD: a lease of the pool). An index that
/// stages nothing is `NothingStaged`, one with a conflict an error of `write-tree`; its directories come from
/// `with_dirs_of`
#[instrument(skip(git_executor, message))]
pub fn prepare_index_commit(git_executor: &GitCommandExecutor, repo_path: &str, message: &str, signing: Signing, detached: bool) -> Result<PreparedIndexCommit> {
  ensure_no_operation_in_progress(git_executor, repo_path)?;
  let (branch, head) = checked_out_target(git_executor, repo_path, detached)?;
  let tree = index_tree(git_executor, repo_path)?;
  let author = git_executor.execute_command(&["var", "GIT_AUTHOR_IDENT"], repo_path)?;
  let committer = current_committer(git_executor, repo_path)?;
  let message = complete_line(message);
  let written = write_edited_commit(
    git_executor,
    repo_path,
    &EditedCommit {
      tree: &tree,
      edits: &[],
      parent: &head,
      author: &author,
      committer: &committer,
      encoding: None,
      message: &message,
    },
    signing,
  )?;
  let prepared = PreparedIndexCommit {
    target: RewriteTarget { branch, head },
    written,
  };
  if prepared.written.tree == prepared.written.parent_tree {
    prepared.discard(git_executor, repo_path);
    return Err(NothingStaged.into());
  }
  Ok(prepared)
}

/// The tree of the index of the worktree at `repo_path`, from one `write-tree` on a copy of it: `write-tree` writes the
/// cache tree into the index it reads, and the user's index is not written here
fn index_tree(git_executor: &GitCommandExecutor, repo_path: &str) -> Result<String> {
  let dirs = known_dirs(git_executor, repo_path).ok_or_else(|| anyhow!("The directories of {repo_path} are not read (`with_dirs_of`)"))?;
  let git_dir = Path::new(&dirs.git_dir);
  let index = git_dir.join("index");
  // without an index git reads an empty one: its tree would delete every file of HEAD
  if !index.exists() {
    return Err(NothingStaged.into());
  }
  let copy = IndexCopy::of(git_dir, &index)?;
  let copy_path = copy.env_path()?;
  git_executor.cmd(&["write-tree"], repo_path).env(&[("GIT_INDEX_FILE", copy_path.as_str())]).text()
}
