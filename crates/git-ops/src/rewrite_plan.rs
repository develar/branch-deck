//! Rewrites of the checked out branch that drop commits or replace them with new ones (squash), without touching the
//! working tree (docs/design/git-operations.md). The kept commits between the changed ones are replayed with
//! `git replay`, which writes only objects. A squash keeps HEAD's tree (`prepare_plan` refuses one that would change
//! it), so its branch moves in one ref transaction and the index stays; a drop changes it, so its history
//! (`RewrittenHistory`) has no move of its own: the branch moves with its files (`unapply`). A replayed commit whose trees stay keeps its mapping note (`notes::PREFIX`), so a sync keeps
//! its virtual copy; a conflict or a loss of changes refuses the rewrite as `RewriteRefused`.

use crate::commit_chain::CommitChain;
use crate::commit_signing::{Signing, sign_range};
use crate::commit_utils::empty_tree;
use crate::commit_writer::{
  NewCommit, NewParent, RawCommit, WrittenCommits, current_committer, discard_temp_refs, read_raw_commits, write_cache_notes, write_commits, write_notes_on_existing,
};
use crate::copy_commit::CopyCommitError;
use crate::history::History;
use crate::merge_memo::MergeOutcome;
use crate::notes::{mapped_source, notes_ref};
use crate::ref_transaction::RefTransaction;
use crate::replay::replay_onto;
use crate::revs::{resolve_tree_id, short_id};
use crate::rewrite_guard::{HeadMoved, IndexUpdate, RewriteTarget};
use anyhow::anyhow;
use domain_types::BranchError;
use domain_types::error::ErrorCode;
use git_executor::git_command_executor::GitCommandExecutor;
use std::collections::{BTreeMap, HashMap};
use tracing::{debug, instrument, warn};

/// A rewrite the history refuses, nothing changed: a squashed commit and the commits in between or after it change the
/// same lines, or the rewrite loses changes. A caller answers it by its `kind` (`bd`: `squash_conflict`,
/// `squash_empty`); it travels in `CopyCommitError::Other`, which a `?` into an `anyhow::Error` keeps for a downcast
/// (`refused_in`)
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub struct RewriteRefused {
  pub kind: RefusalKind,
  /// The commits it names, full ids: the squashed commit and the one it conflicts with, the first and the last commit
  /// of a replay that conflicts
  pub commits: Vec<String>,
  /// The files of a merge that conflicts; empty when `git replay` refused
  pub paths: Vec<String>,
  pub message: String,
}

impl RewriteRefused {
  /// The code of the refusal, the same in `bd` and in the app
  #[must_use]
  pub const fn code(&self) -> ErrorCode {
    match self.kind {
      RefusalKind::Conflict => ErrorCode::SquashConflict,
      RefusalKind::Empty => ErrorCode::SquashEmpty,
    }
  }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefusalKind {
  /// The changes conflict, or the order of the changes decides HEAD's files
  Conflict,
  /// The squashed commit has no changes, or a later commit would become empty
  Empty,
}

/// The `RewriteRefused` of `error`, also under a context or a source
#[must_use]
pub fn refused_in(error: &anyhow::Error) -> Option<&RewriteRefused> {
  error.chain().find_map(|cause| cause.downcast_ref::<RewriteRefused>())
}

/// The new history of a rewrite of the checked out branch: its commits exist (on temporary refs), the branch has not
/// moved. A drop moves it with its files (`unapply`); a rewrite that keeps HEAD's tree through `PreparedRewrite`
#[derive(Debug)]
pub struct RewrittenHistory {
  pub(crate) target: RewriteTarget,
  pub(crate) new_head: String,
  /// The commits written on temporary refs, which keep the new objects reachable until the branch moves
  pub(crate) written: Vec<WrittenCommits>,
  /// `(replaced commit, its replacement)` of every `Replace` step, oldest first
  pub(crate) replacements: Vec<(String, String)>,
  /// The replaced commits of the `Replace` steps that their folded commits cancel (`IfEmpty::Drop`), oldest first: they
  /// left the history with their folded commits
  pub(crate) dropped: Vec<String>,
  /// `(replayed commit, its mapping lines)`: the notes of the commits whose trees the replay kept
  pub(crate) carried_notes: Vec<(String, String)>,
  /// The committer of the new commits, for the notes commit
  pub(crate) committer: String,
}

impl RewrittenHistory {
  /// The tip the branch moves to
  #[must_use]
  pub fn new_head(&self) -> &str {
    &self.new_head
  }

  /// The tip the branch moves from
  #[must_use]
  pub fn old_head(&self) -> &str {
    &self.target.head
  }

  /// The checked out branch it moves
  #[must_use]
  pub fn branch(&self) -> &str {
    &self.target.branch
  }

  /// The id of the commit that replaces `commit_id` (a `Replace` step)
  #[must_use]
  pub fn replacement_of(&self, commit_id: &str) -> Option<&str> {
    self.replacements.iter().find(|(old, _)| old == commit_id).map(|(_, new)| new.as_str())
  }

  /// Whether the folded commits of the `Replace` step of `commit_id` cancel it, so it left the history
  /// (`IfEmpty::Drop`)
  #[must_use]
  pub fn is_dropped(&self, commit_id: &str) -> bool {
    self.dropped.iter().any(|dropped| dropped == commit_id)
  }

  /// The replayed commits that keep the mapping notes of their originals, newest first
  pub fn carried_notes(&self) -> impl Iterator<Item = &str> {
    self.carried_notes.iter().map(|(commit, _)| commit.as_str())
  }

  /// The carried notes in one `fast-import` on the mapping notes ref, which exists: the notes were read from it. Best
  /// effort (`write_cache_notes`): a sync writes a missing note when it copies the commit again
  pub(crate) fn write_carried_notes(&self, git_executor: &GitCommandExecutor, repo_path: &str) {
    if self.carried_notes.is_empty() {
      return;
    }
    let notes_ref = match notes_ref(git_executor, repo_path) {
      Ok(notes_ref) => notes_ref,
      Err(e) => {
        warn!(error = %format!("{e:#}"), "the carried mapping notes are not written: no notes ref");
        return;
      }
    };
    // the committer of the rewrite writes them: git formed it before the commits were written
    let carried = write_cache_notes("carried mapping notes", || {
      write_notes_on_existing(git_executor, repo_path, &notes_ref, &self.committer, &self.carried_notes)
    });
    if let Err(e) = carried {
      warn!(error = %format!("{e:#}"), "the carried mapping notes are not written");
    }
  }

  /// Abandon the rewrite: delete the temporary refs, leaving the unreferenced objects to `git gc`
  pub fn discard(&self, git_executor: &GitCommandExecutor, repo_path: &str) {
    delete_temp_refs(git_executor, repo_path, &self.written);
  }
}

/// A rewrite of the checked out branch that touches no file, whose new commits exist, but whose branch has not moved
/// yet: HEAD keeps its tree (`prepare_plan`), or the index takes the files of an amend (`IndexUpdate`)
#[derive(Debug)]
pub struct PreparedRewrite {
  pub(crate) history: RewrittenHistory,
  pub(crate) index_update: IndexUpdate,
}

impl PreparedRewrite {
  /// The tip the branch moves to
  #[must_use]
  pub fn new_head(&self) -> &str {
    self.history.new_head()
  }

  /// The tip the branch moves from
  #[must_use]
  pub fn old_head(&self) -> &str {
    self.history.old_head()
  }

  /// The checked out branch it moves
  #[must_use]
  pub fn branch(&self) -> &str {
    self.history.branch()
  }

  /// The id of the commit that replaces `commit_id` (a `Replace` step)
  #[must_use]
  pub fn replacement_of(&self, commit_id: &str) -> Option<&str> {
    self.history.replacement_of(commit_id)
  }

  /// Whether the folded commits of the `Replace` step of `commit_id` cancel it (`RewrittenHistory::is_dropped`)
  #[must_use]
  pub fn is_dropped(&self, commit_id: &str) -> bool {
    self.history.is_dropped(commit_id)
  }

  /// The replayed commits that keep the mapping notes of their originals, newest first
  pub fn carried_notes(&self) -> impl Iterator<Item = &str> {
    self.history.carried_notes()
  }

  /// What the rewrite runs once it is computed, before the repository lock of a core and before `apply`: the carried
  /// mapping notes, written before the branch moves, so a sync that the move wakes finds them. A note of a commit the
  /// branch never reaches harms nothing, a note that is not written only costs a sync the copy, and the notes ref moves
  /// by its own compare-and-swap (`write_cache_notes`), so it needs no lock. A trial that only checks the rewrite does
  /// not run it
  #[instrument(skip(self, git_executor), fields(new_head = %self.history.new_head))]
  #[must_use]
  pub fn ready(self, git_executor: &GitCommandExecutor, repo_path: &str) -> Self {
    self.history.write_carried_notes(git_executor, repo_path);
    self
  }

  /// Move the branch of a rewrite that is `ready` in one transaction with `transaction` (other ref changes of the same
  /// operation), then let the index follow. Nothing changes if the branch moved meanwhile
  #[instrument(skip(self, git_executor, transaction), fields(new_head = %self.history.new_head))]
  pub fn apply(&self, git_executor: &GitCommandExecutor, repo_path: &str, mut transaction: RefTransaction, operation: &str) -> Result<(), CopyCommitError> {
    let history = &self.history;
    // with compare-and-swap; a detached HEAD moves itself and stays detached
    history.target.add_move(&mut transaction, &history.new_head);
    for written in &history.written {
      written.delete_temp_refs(&mut transaction);
    }
    if let Err(e) = transaction.commit(git_executor, repo_path, operation) {
      self.discard(git_executor, repo_path);
      return Err(CopyCommitError::Other(anyhow!(
        "Branch {} changed while rewriting, sync and try again: {e:#}",
        history.target.branch
      )));
    }

    self.index_update.apply(git_executor, repo_path).map_err(CopyCommitError::Other)
  }

  /// Abandon the rewrite: delete the temporary refs, leaving the unreferenced objects to `git gc`
  pub fn discard(&self, git_executor: &GitCommandExecutor, repo_path: &str) {
    self.history.discard(git_executor, repo_path);
  }
}

/// Delete the temporary refs of an abandoned rewrite in one transaction; nothing runs without any
fn delete_temp_refs(git_executor: &GitCommandExecutor, repo_path: &str, written: &[WrittenCommits]) {
  let names: Vec<&str> = written.iter().map(|written| written.temp_ref.as_str()).collect();
  discard_temp_refs(git_executor, repo_path, &names.join(" "), |transaction| {
    for written in written {
      written.delete_temp_refs(transaction);
    }
  });
}

/// The guards of a rewrite of the commits of `history` from `oldest_position` up to HEAD (`History::check_rewrite_of`;
/// `detached`: a detached HEAD is the target, in a lease of the pool), and HEAD still the tip the history was read from:
/// another one is `HeadMoved`, kept for a downcast
pub(crate) fn check_target(
  git_executor: &GitCommandExecutor,
  repo_path: &str,
  history: &History,
  oldest_position: usize,
  detached: bool,
) -> Result<RewriteTarget, CopyCommitError> {
  history
    .check_rewrite_of(git_executor, repo_path, oldest_position, detached)
    .map_err(|e| if e.is::<HeadMoved>() { CopyCommitError::Other(e) } else { refusal(format!("{e:#}")) })
}

/// What a rewrite does with one commit; commits without a step are kept and replayed
#[derive(Debug)]
pub enum PlanStep {
  Drop,
  Replace(Replacement),
}

/// The commit is replaced by one with its changes followed by the changes of `folded` (as cherry-picks, oldest
/// first), keeping its author. The folded commits leave the history.
#[derive(Debug)]
pub struct Replacement {
  /// History positions of the folded commits, all newer than the replaced one
  pub folded: Vec<usize>,
  /// The message of the new commit, stored as UTF-8; `None` keeps the message and the encoding of the replaced commit
  /// byte for byte
  pub message: Option<Vec<u8>>,
  /// What a replacement without changes does: the folded commits cancel the replaced one
  pub if_empty: IfEmpty,
}

/// What a replacement whose folded commits cancel the replaced one does
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IfEmpty {
  /// Refuse the rewrite as `RefusalKind::Empty`: a squash the user asked for gives one commit
  Refuse,
  /// Leave the replaced commit out with its folded ones (a fold of fixups that cancel their target): HEAD's tree stays.
  /// The root commit is refused all the same, no history would be left below the later commits
  Drop,
}

/// Steps by History position
#[derive(Debug, Default)]
pub struct RewritePlan {
  pub steps: BTreeMap<usize, PlanStep>,
}

/// What a plan does with the tree of HEAD
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HeadTree {
  /// It stays (a squash): a plan that would change it is refused, so the index has nothing to follow
  Kept,
  /// It changes (a drop): the files and the index follow with the move of the branch
  Changes,
}

#[derive(Clone, Copy)]
enum Role<'a> {
  Drop,
  Replace(&'a Replacement),
  Folded,
}

/// Prepare the rewrite of the checked out branch described by `plan`, with positions in `history`, that keeps HEAD's
/// tree, so neither the files nor the index follow it. The new commits are written and the kept ones replayed, oldest
/// first; the branch is not moved, `PreparedRewrite::apply` does it. A plan whose HEAD would get another tree is
/// refused as `RewriteRefused` of `RefusalKind::Conflict`; a refusal (conflict, empty result, failed check) leaves no
/// temporary refs. With `detached`, a detached HEAD is the target instead of a refusal (a lease of the pool): it moves
/// itself and stays detached
#[instrument(skip(git_executor, history, plan))]
pub fn prepare_plan(
  git_executor: &GitCommandExecutor,
  repo_path: &str,
  history: &History,
  plan: &RewritePlan,
  signing: Signing,
  detached: bool,
) -> Result<PreparedRewrite, CopyCommitError> {
  Ok(PreparedRewrite {
    history: write_plan(git_executor, repo_path, history, plan, (HeadTree::Kept, detached), signing)?,
    index_update: IndexUpdate::Unchanged,
  })
}

/// Write the new history of `plan` (`prepare_plan`), whose HEAD keeps its tree or, with `HeadTree::Changes`, may get
/// another one; `detached` lets a detached HEAD be the target (`check_target`)
fn write_plan(
  git_executor: &GitCommandExecutor,
  repo_path: &str,
  history: &History,
  plan: &RewritePlan,
  (head_tree, detached): (HeadTree, bool),
  signing: Signing,
) -> Result<RewrittenHistory, CopyCommitError> {
  let roles = plan_roles(history, plan)?;
  let Some((&oldest_position, _)) = roles.last_key_value() else {
    return Err(CopyCommitError::Other(anyhow!("Nothing to rewrite")));
  };
  let target = check_target(git_executor, repo_path, history, oldest_position, detached)?;

  let mut writer = PlanWriter {
    git_executor,
    repo_path,
    history,
    target: &target,
    raw_commits: HashMap::new(),
    trees: HashMap::new(),
    merger: CommitChain::new(git_executor, repo_path, signing),
    signing,
    replayed: false,
    committer: String::new(),
    written: Vec::new(),
    replacements: Vec::new(),
    dropped: Vec::new(),
    carried_notes: Vec::new(),
  };
  let outcome = writer.write(&roles, oldest_position, head_tree).and_then(|new_head| {
    let new_head = if writer.replayed {
      match sign_range(git_executor, repo_path, history.parent(oldest_position), &new_head, signing)? {
        Some(signed) => {
          let tip = signed.ids.last().cloned().ok_or_else(|| CopyCommitError::Other(anyhow!("no signed commit was written")))?;
          writer.written.push(signed);
          tip
        }
        None => new_head,
      }
    } else {
      new_head
    };
    Ok(new_head)
  });
  let PlanWriter {
    written,
    replacements,
    dropped,
    merger,
    carried_notes,
    committer,
    ..
  } = writer;
  let finished = merger.finish().map_err(CopyCommitError::Other);
  let new_head = match outcome.and_then(|outcome| finished.map(|()| outcome)) {
    Ok(outcome) => outcome,
    Err(e) => {
      delete_temp_refs(git_executor, repo_path, &written);
      return Err(e);
    }
  };

  debug!(%new_head, "prepared rewrite");
  Ok(RewrittenHistory {
    target,
    new_head,
    written,
    replacements,
    // oldest first, as the replacements
    dropped: dropped.iter().rev().map(|&position| history.id(position).to_string()).collect(),
    carried_notes,
    committer,
  })
}

/// The role of every commit the plan changes, by position; validates the plan
fn plan_roles<'a>(history: &History, plan: &'a RewritePlan) -> Result<BTreeMap<usize, Role<'a>>, CopyCommitError> {
  let mut roles = BTreeMap::new();
  let mut add = |position: usize, role: Role<'a>| {
    let Some(commit) = history.commits().get(position) else {
      return Err(CopyCommitError::Other(anyhow!("Commit position {position} is outside the history of HEAD")));
    };
    if roles.insert(position, role).is_some() {
      return Err(CopyCommitError::Other(anyhow!("Commit {} is rewritten twice", short_id(&commit.id))));
    }
    Ok(())
  };
  for (&position, step) in &plan.steps {
    match step {
      PlanStep::Drop => add(position, Role::Drop)?,
      PlanStep::Replace(replacement) => {
        add(position, Role::Replace(replacement))?;
        for &folded in &replacement.folded {
          if folded >= position {
            return Err(CopyCommitError::Other(anyhow!("A commit can only be squashed into an older commit")));
          }
          add(folded, Role::Folded)?;
        }
      }
    }
  }
  Ok(roles)
}

const fn refusal(message: String) -> CopyCommitError {
  CopyCommitError::BranchError(BranchError::Generic(message))
}

fn refused(kind: RefusalKind, commits: Vec<String>, paths: Vec<String>, message: String) -> CopyCommitError {
  CopyCommitError::Other(anyhow::Error::new(RewriteRefused { kind, commits, paths, message }))
}

/// Writes the commits of one plan, recording the temporary refs to delete on success or refusal
struct PlanWriter<'a> {
  git_executor: &'a GitCommandExecutor,
  repo_path: &'a str,
  history: &'a History,
  target: &'a RewriteTarget,
  /// The replaced commits: their authors and messages
  raw_commits: HashMap<String, RawCommit>,
  /// The trees of the commits this plan wrote or replayed; the history has the others
  trees: HashMap<String, String>,
  /// One `merge-tree --stdin` for every merge of the plan
  merger: CommitChain,
  signing: Signing,
  replayed: bool,
  committer: String,
  /// The replacements, each on its temporary ref
  written: Vec<WrittenCommits>,
  replacements: Vec<(String, String)>,
  /// The positions of the replaced commits that their folded commits cancel (`IfEmpty::Drop`), newest first
  dropped: Vec<usize>,
  /// The notes the replayed commits keep, found by the listing of the new history
  carried_notes: Vec<(String, String)>,
}

impl PlanWriter<'_> {
  /// Write the new history; returns the new HEAD
  fn write(&mut self, roles: &BTreeMap<usize, Role<'_>>, oldest_position: usize, head_tree: HeadTree) -> Result<String, CopyCommitError> {
    if roles.values().any(|role| matches!(role, Role::Replace(_))) {
      self.read_replaced_commits(roles)?;
      self.committer = current_committer(self.git_executor, self.repo_path)?;
    }

    let mut new_tip = self.history.parent(oldest_position).map(str::to_string);
    // the previous changed commit, older than the current one
    let mut previous: Option<(usize, Role<'_>)> = None;
    for (&position, &role) in roles.iter().rev() {
      if let Some(previous) = previous
        && previous.0 > position + 1
      {
        new_tip = Some(self.replay_segment(new_tip.as_deref(), previous, position + 1)?);
      }
      match role {
        Role::Drop if new_tip.is_none() => {
          return Err(refusal(format!("Cannot drop the root commit {}", short_id(self.history.id(position)))));
        }
        Role::Drop | Role::Folded => {}
        Role::Replace(replacement) => {
          // a replacement its folded commits cancel leaves the tip where it is
          if let Some(new_id) = self.write_replacement(new_tip.as_deref(), position, replacement)? {
            new_tip = Some(new_id);
          }
        }
      }
      previous = Some((position, role));
    }

    let new_head = match previous {
      Some(previous) if previous.0 > 0 => self.replay_segment(new_tip.as_deref(), previous, 0)?,
      // HEAD itself changed; only a dropped root would leave no commit, and that is refused above
      _ => new_tip.ok_or_else(|| CopyCommitError::Other(anyhow!("The rewrite leaves no commits")))?,
    };

    let base = self.history.parent(oldest_position);
    // the listing of the new history gives the tree of the new HEAD too
    let chain = self.list_chain(&new_head, base)?;
    // `check_target` saw HEAD at the history's head
    if head_tree == HeadTree::Kept && self.tree(&new_head)? != self.history.commit(0).tree {
      return Err(refused(
        RefusalKind::Conflict,
        Vec::new(),
        Vec::new(),
        format!(
          "The rewrite would change the files of {}: later commits depend on the order of the changes",
          self.target.branch
        ),
      ));
    }
    let removed = roles.values().filter(|role| !matches!(role, Role::Replace(_))).count() + self.dropped.len();
    let expected = oldest_position + 1 - removed;
    if chain.len() != expected {
      return Err(refused(
        RefusalKind::Empty,
        Vec::new(),
        Vec::new(),
        format!(
          "The rewrite would leave {} later commits of {} empty: their changes are already in the squashed commit",
          expected.abs_diff(chain.len()),
          self.target.branch
        ),
      ));
    }
    let base_tree = match base {
      Some(base) => self.tree(base)?,
      None => self.empty_tree(),
    };
    self.carried_notes = self.notes_to_carry(roles, oldest_position, &chain, &base_tree);
    // a plan that only drops wrote no commit: the notes commit needs the committer all the same
    if !self.carried_notes.is_empty() && self.committer.is_empty() {
      self.committer = current_committer(self.git_executor, self.repo_path)?;
    }
    Ok(new_head)
  }

  /// The mapping notes the replayed commits of `chain` (the new history, newest first, as `list_chain` read it) keep:
  /// a kept commit whose new tree and parent tree are the source its note records, so a sync reuses its virtual copy.
  /// The replacements and the commits whose trees changed (between a target and its folded commits) keep none
  fn notes_to_carry(&self, roles: &BTreeMap<usize, Role<'_>>, oldest_position: usize, chain: &[(String, String)], base_tree: &str) -> Vec<(String, String)> {
    let kept = (0..=oldest_position).filter(|position| !matches!(roles.get(position), Some(Role::Drop | Role::Folded)) && !self.dropped.contains(position));
    kept
      .zip(chain.iter().enumerate())
      .filter(|(position, _)| !roles.contains_key(position))
      .filter_map(|(position, (index, (id, tree)))| {
        let note = self.history.commit(position).note.as_ref()?;
        let source = mapped_source(note)?;
        let parent_tree = chain.get(index + 1).map_or(base_tree, |(_, tree)| tree.as_str());
        (source.tree == *tree && source.parent_tree == parent_tree).then(|| (id.clone(), note.clone()))
      })
      .collect()
  }

  /// Replay the kept commits between the changed commit `previous` and `end_position` (inclusive) onto `new_tip`
  fn replay_segment(&mut self, new_tip: Option<&str>, (previous_position, previous_role): (usize, Role<'_>), end_position: usize) -> Result<String, CopyCommitError> {
    let previous_id = self.history.id(previous_position);
    let end = self.history.id(end_position);
    let new_tip = new_tip.ok_or_else(|| CopyCommitError::Other(anyhow!("No commit to replay {} onto", short_id(end))))?;
    self.replayed = true;
    replay_onto(self.git_executor, self.repo_path, new_tip, previous_id, end)?.ok_or_else(|| {
      if matches!(previous_role, Role::Drop) {
        return refusal(format!(
          "Removing commit {} conflicts with later commits on {}: they depend on its changes",
          short_id(previous_id),
          self.target.branch
        ));
      }
      let start = self.history.id(previous_position - 1);
      let segment = if start == end {
        format!("commit {}", short_id(end))
      } else {
        format!("commits {} to {}", short_id(start), short_id(end))
      };
      let commits = if start == end {
        vec![end.to_string()]
      } else {
        vec![start.to_string(), end.to_string()]
      };
      refused(
        RefusalKind::Conflict,
        commits,
        Vec::new(),
        format!(
          "Squashing conflicts with {segment} on {}: they change the same lines as the squashed commits",
          self.target.branch
        ),
      )
    })
  }

  /// Read every replaced commit with one `cat-file --batch`: its author and message; the trees come from the history
  fn read_replaced_commits(&mut self, roles: &BTreeMap<usize, Role<'_>>) -> Result<(), CopyCommitError> {
    let ids: Vec<&str> = roles
      .iter()
      .filter(|(_, role)| matches!(role, Role::Replace(_)))
      .map(|(&position, _)| self.history.id(position))
      .collect();
    self.raw_commits = read_raw_commits(self.git_executor, self.repo_path, &ids)?;
    Ok(())
  }

  /// Write the replacement of the commit at `position` onto `new_tip`; returns its id, or `None` when its folded commits
  /// cancel it and it leaves the history (`IfEmpty::Drop`)
  fn write_replacement(&mut self, new_tip: Option<&str>, position: usize, replacement: &Replacement) -> Result<Option<String>, CopyCommitError> {
    let (history, target) = (self.history, self.target);
    let commit_id = history.id(position);
    let base_tree = match new_tip {
      Some(tip) => self.tree(tip)?,
      None => self.empty_tree(),
    };

    // the commit's own changes, as a cherry-pick onto the rewritten history
    let own_tree = &history.commit(position).tree;
    let mut tree = if new_tip == history.parent(position) {
      own_tree.clone()
    } else {
      let parent_tree = self.parent_tree(position)?;
      self.merge(&parent_tree, &base_tree, own_tree, &[commit_id], || {
        format!("Commit {} conflicts with the commits rewritten before it on {}", short_id(commit_id), target.branch)
      })?
    };

    let mut folded = replacement.folded.clone();
    // oldest first
    folded.sort_unstable_by(|a, b| b.cmp(a));
    for folded_position in folded {
      let folded_id = history.id(folded_position);
      // a folded commit is newer than the replaced one, so its parent is in the history
      let parent_tree = self.parent_tree(folded_position)?;
      tree = self.merge(&parent_tree, &tree, &history.commit(folded_position).tree, &[folded_id, commit_id], || {
        format!(
          "Squashing commit {} into {} conflicts: the commits in between change the same lines",
          short_id(folded_id),
          short_id(commit_id)
        )
      })?;
    }
    if tree == base_tree {
      if replacement.if_empty == IfEmpty::Drop && new_tip.is_some() {
        debug!(commit = %commit_id, "its folded commits cancel it: it leaves the history");
        self.dropped.push(position);
        return Ok(None);
      }
      return Err(refused(
        RefusalKind::Empty,
        vec![commit_id.to_string()],
        Vec::new(),
        format!(
          "Squashing into commit {} leaves no changes: the commits cancel each other, drop them instead",
          short_id(commit_id)
        ),
      ));
    }

    let replaced = self
      .raw_commits
      .get(commit_id)
      .ok_or_else(|| CopyCommitError::Other(anyhow!("Commit {commit_id} not found")))?;
    let (message, encoding) = match &replacement.message {
      Some(message) => (message.as_slice(), None),
      None => (replaced.message.as_slice(), replaced.encoding.as_deref()),
    };
    let written = write_commits(
      self.git_executor,
      self.repo_path,
      &[NewCommit {
        tree: &tree,
        parent: new_tip.map(NewParent::Existing),
        author: &replaced.author,
        committer: &self.committer,
        encoding,
        message,
      }],
      self.signing,
    )?;
    let new_id = written.ids.first().cloned().ok_or_else(|| CopyCommitError::Other(anyhow!("no commit was written")))?;
    self.written.push(written);
    self.replacements.push((commit_id.to_string(), new_id.clone()));
    self.trees.insert(new_id.clone(), tree);
    Ok(Some(new_id))
  }

  /// A merge of the plan's `merge-tree --stdin`, refused with `conflict_message` on a conflict
  fn merge(&mut self, base: &str, ours: &str, theirs: &str, commits: &[&str], conflict_message: impl FnOnce() -> String) -> Result<String, CopyCommitError> {
    match self.merger.merge(base, ours, theirs)? {
      MergeOutcome::Clean { tree } => Ok(tree),
      MergeOutcome::Conflict { files } => Err(refused(
        RefusalKind::Conflict,
        commits.iter().map(|commit| (*commit).to_string()).collect(),
        files,
        conflict_message(),
      )),
    }
  }

  /// The tree of a commit of the history or of this plan; one `rev-parse` for a replayed commit
  fn tree(&mut self, id: &str) -> Result<String, CopyCommitError> {
    if let Some(tree) = self.history.tree_of(id).or_else(|| self.trees.get(id).map(String::as_str)) {
      return Ok(tree.to_string());
    }
    let tree = resolve_tree_id(self.git_executor, self.repo_path, id)?;
    self.trees.insert(id.to_string(), tree.clone());
    Ok(tree)
  }

  /// The tree of the first parent of the commit at `position`; the empty tree for the root commit
  fn parent_tree(&mut self, position: usize) -> Result<String, CopyCommitError> {
    match self.history.parent(position) {
      Some(parent) => self.tree(parent),
      None => Ok(self.empty_tree()),
    }
  }

  /// The empty tree, in the hash algorithm of the repository; no process
  fn empty_tree(&self) -> String {
    empty_tree(&self.target.head).to_string()
  }

  /// The first-parent commits from `tip` down to, not including, `base` (all of them without a base), newest first,
  /// each with its tree, which go into the trees of the plan: one `git log`
  fn list_chain(&mut self, tip: &str, base: Option<&str>) -> Result<Vec<(String, String)>, CopyCommitError> {
    let exclude = base.map(|base| format!("^{base}"));
    let mut args = vec!["log", "--first-parent", "--format=%H %T", tip];
    args.extend(exclude.as_deref());
    let lines = self.git_executor.execute_command_lines(&args, self.repo_path)?;
    let chain = lines
      .iter()
      .map(|line| {
        line
          .split_once(' ')
          .map(|(id, tree)| (id.to_string(), tree.to_string()))
          .ok_or_else(|| CopyCommitError::Other(anyhow!("Unexpected git log line {line:?}")))
      })
      .collect::<Result<Vec<_>, _>>()?;
    for (id, tree) in &chain {
      self.trees.insert(id.clone(), tree.clone());
    }
    Ok(chain)
  }
}

/// Prepare dropping `commit_ids_to_drop` from the checked out branch: their descendants are replayed onto the
/// remaining history, the ones whose trees stay keeping their mapping notes. A later commit that would become empty
/// (`git replay` leaves it out) refuses it as `RewriteRefused` of `RefusalKind::Empty`. The branch is not moved: the
/// guarded move of `unapply` does it, the files following. `detached`: a detached HEAD is the target, as for
/// `prepare_plan`
#[instrument(skip(git_executor))]
pub fn prepare_drop_commits(
  git_executor: &GitCommandExecutor,
  repo_path: &str,
  commit_ids_to_drop: &[String],
  signing: Signing,
  detached: bool,
) -> Result<RewrittenHistory, CopyCommitError> {
  if commit_ids_to_drop.is_empty() {
    return Err(CopyCommitError::Other(anyhow!("No commits specified to drop")));
  }

  let ids: Vec<&str> = commit_ids_to_drop.iter().map(String::as_str).collect();
  let history = History::read_to_with_notes(git_executor, repo_path, &ids)?;
  let mut plan = RewritePlan::default();
  for id in commit_ids_to_drop {
    plan.steps.insert(history.position(id)?, PlanStep::Drop);
  }
  write_plan(git_executor, repo_path, &history, &plan, (HeadTree::Changes, detached), signing)
}
