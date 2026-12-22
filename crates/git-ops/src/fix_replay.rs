//! The fixes of a shown review replayed onto its head (`sync_core::review_head::extend_review`;
//! docs/design/git-operations.md, "Review head"), each the commits of a merged Safe Push past the target, objects only.
//!
//! - **Pre-filtering before replay**: for each fix, walk `<source> ^<target> ^<tip>` (`--reverse`). Commits already on
//!   the review head (`base..onto`, or `onto ^<target>` without `base`) are dropped before running `git replay`, first by
//!   `CommitKey` (catches rebased/signed copies and repeats of conflict-resolved `take_landed` commits whose patch
//!   changed) and then by `patch-id --stable` with default context (`landed_pairing::patch_ids`). If no commit survives,
//!   the fix is skipped without touching `tip`.
//! - **Surviving commits in contiguous runs**: surviving commits are replayed onto `tip` in contiguous runs (`replay_of`
//!   and `first_conflict_in_runs`), never falling back to replaying skipped commits. When a run conflicts, binary search
//!   finds the conflicting commit `c`, its landed commit `u` on `<target> ^<onto>` is looked up lazily by `CommitKey`,
//!   and each path git cannot merge (the stages of `merge-tree` and the paths of its `CONFLICT` messages, the
//!   `<path>~<side>` copies of a file/directory conflict among them) takes `u:<path>` (one `cat-file --batch-check`), or
//!   goes where `u` lacks it: the review shows the file as master has it after the fix, with what master changed in it
//!   since the review. The commit keeps the author and the message of `c` (`write_edited_commit`, unsigned: the caller
//!   signs the range once); one that changes nothing then is dropped, as `git replay` drops one that becomes empty.
//! - **A fix that doesn't apply**: the commit that conflicts has no landed commit of its identity (an autosquash folded
//!   it, a reword renamed it), or a path git cannot merge is not UTF-8: the head stays where the fix found it, and the
//!   next fixes go on from there.
//! - Applied commits are added to the head sets so subsequent fixes in the same call cannot double-apply them.
//! - No temporary ref is left: one `RefTransaction` deletes those of the commits written, also on a failure.

use crate::cat_file_batch::object_ids_and_modes;
use crate::commit_signing::Signing;
use crate::commit_writer::{EditedCommit, TreeEdit, WrittenEdit, current_committer, discard_temp_refs, read_raw_commits, write_edited_commit};
use crate::landed_pairing::{CommitKey, PatchContext, PatchIdMode, WalkedCommit, ids_by_key, patch_ids, walk_commits};
use crate::merge_tree_output::{MergeTreeOutput, parse_merge_tree_output};
use crate::replay::{RunsReplay, first_conflict_in_runs, replay_of};
use anyhow::{Result, anyhow};
use git_executor::git_command_executor::GitCommandExecutor;
use std::collections::{HashMap, HashSet};
use tracing::{debug, instrument};

/// A commit of a fix that conflicted and took the files git cannot merge from the commit that landed it
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TakenFiles {
  /// The commit of the fix
  pub commit: String,
  /// The commit of the target that landed it, whose files it took
  pub landed: String,
  /// The paths it took from `landed`, in git's order; the paths it deleted, which show nothing, are not named
  pub paths: Vec<String>,
}

/// What became of one fix
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FixReplay {
  /// On the head; `taken` names the commits that took files from what landed them (none: it applied as it is)
  Applied { taken: Vec<TakenFiles> },
  /// It doesn't apply on the head (module docs): `commit` is its commit that conflicts
  NotApplied { commit: String },
}

/// The head after the fixes, and what became of each
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FixesReplay {
  pub tip: String,
  /// One per source, in their order
  pub fixes: Vec<FixReplay>,
}

/// Replay the fixes `sources` (the source revisions of merged Safe Pushes, oldest first) past `target_ref` (the
/// remote-tracking ref of the target) onto `onto`, the head of a shown review (module docs). When `base` is `Some`,
/// `base..onto` is the exact set of commits already on the review head; otherwise `onto ^target_ref` is used. No
/// temporary ref is left
///
/// # Errors
/// The failure of a git process
#[instrument(skip(git_executor))]
pub fn replay_fixes(git_executor: &GitCommandExecutor, repo_path: &str, onto: &str, base: Option<&str>, sources: &[String], target_ref: &str) -> Result<FixesReplay> {
  let mut fixes = FixReplayer {
    git_executor,
    repo_path,
    onto,
    base,
    target_ref,
    head_commits: None,
    committer: None,
    written: Vec::new(),
  };
  let replay = fixes.replay_all(sources);
  if let Some(first) = fixes.written.first() {
    discard_temp_refs(git_executor, repo_path, &first.temp_ref, |transaction| {
      for edit in &fixes.written {
        edit.delete_temp_ref(transaction);
      }
    });
  }
  replay
}

struct HeadCommits {
  keys: HashSet<CommitKey>,
  ids: Vec<String>,
  /// Patch IDs (`PatchContext::Default`, `PatchIdMode::Stable`) of `ids`, lazily computed once if any candidate
  /// survives `CommitKey` filtering
  patch_ids: Option<HashSet<String>>,
}

struct FilteredCandidates {
  surviving: Vec<WalkedCommit>,
  run_starts: Vec<usize>,
  patch_ids: HashMap<String, String>,
}

struct FixReplayer<'a> {
  git_executor: &'a GitCommandExecutor,
  repo_path: &'a str,
  /// The head the fixes go onto, whose fork point on the target is where their landed commits are looked for
  onto: &'a str,
  /// The base of the shown review (`review/<branch>/base`), when the remote has it
  base: Option<&'a str>,
  target_ref: &'a str,
  /// The commits already on the review head, lazily read once
  head_commits: Option<HeadCommits>,
  /// The committer of the commits written, read at the first
  committer: Option<String>,
  /// The commits written, each on a temporary ref
  written: Vec<WrittenEdit>,
}

impl FixReplayer<'_> {
  fn replay_all(&mut self, sources: &[String]) -> Result<FixesReplay> {
    let exclusion = format!("^{}", self.target_ref);
    let mut tip = self.onto.to_owned();
    let mut fixes = Vec::with_capacity(sources.len());
    for source in sources {
      let tip_exclusion = format!("^{tip}");
      let candidates = walk_commits(
        self.git_executor,
        self.repo_path,
        &["--reverse"],
        &[source.as_str(), exclusion.as_str(), tip_exclusion.as_str()],
      )?;
      if candidates.is_empty() {
        fixes.push(FixReplay::Applied { taken: Vec::new() });
        continue;
      }
      let filtered = self.filter_candidates(candidates, &exclusion)?;
      if filtered.surviving.is_empty() {
        fixes.push(FixReplay::Applied { taken: Vec::new() });
        continue;
      }
      let (fix, replayed) = self.replay_surviving(source, &filtered.surviving, &filtered.run_starts, &tip)?;
      if let Some(replayed) = replayed {
        tip = replayed;
        self.record_applied(&filtered.surviving, &filtered.patch_ids);
      }
      fixes.push(fix);
    }
    Ok(FixesReplay { tip, fixes })
  }

  /// Lazily reads the commits already on `base..onto` (or `onto ^target_ref` without `base`)
  fn head_commits(&mut self, exclusion: &str) -> Result<&mut HeadCommits> {
    if self.head_commits.is_none() {
      let base_exclusion = self.base.map(|base| format!("^{base}"));
      let revs = match base_exclusion.as_deref() {
        Some(base_exclusion) => [self.onto, base_exclusion],
        None => [self.onto, exclusion],
      };
      let walked = walk_commits(self.git_executor, self.repo_path, &[], &revs)?;
      let mut keys = HashSet::with_capacity(walked.len());
      let mut ids = Vec::with_capacity(walked.len());
      for commit in walked {
        keys.insert(commit.key);
        ids.push(commit.id);
      }
      self.head_commits = Some(HeadCommits { keys, ids, patch_ids: None });
    }
    Ok(self.head_commits.as_mut().expect("head_commits just initialized"))
  }

  /// Drops candidates whose `CommitKey` or patch id is already on the review head; returns the surviving commits, the
  /// starts of their contiguous runs within `candidates`, and any candidate patch ids computed
  fn filter_candidates(&mut self, candidates: Vec<WalkedCommit>, exclusion: &str) -> Result<FilteredCandidates> {
    let (git, repo_path) = (self.git_executor, self.repo_path);
    let head = self.head_commits(exclusion)?;
    let by_key: Vec<(usize, WalkedCommit)> = candidates.into_iter().enumerate().filter(|(_, commit)| !head.keys.contains(&commit.key)).collect();
    if by_key.is_empty() {
      return Ok(FilteredCandidates {
        surviving: Vec::new(),
        run_starts: Vec::new(),
        patch_ids: HashMap::new(),
      });
    }
    let mut candidate_patch_ids = HashMap::new();
    let surviving_indexed: Vec<(usize, WalkedCommit)> = if head.ids.is_empty() {
      by_key
    } else {
      if head.patch_ids.is_none() {
        let all = patch_ids(
          git,
          repo_path,
          head.ids.iter().chain(by_key.iter().map(|(_, commit)| &commit.id)),
          PatchContext::Default,
          PatchIdMode::Stable,
        )?;
        let head_patches: HashSet<String> = head.ids.iter().filter_map(|id| all.get(id).cloned()).collect();
        head.patch_ids = Some(head_patches);
        candidate_patch_ids = all;
      } else {
        candidate_patch_ids = patch_ids(git, repo_path, by_key.iter().map(|(_, commit)| &commit.id), PatchContext::Default, PatchIdMode::Stable)?;
      }
      let head_patches = head.patch_ids.as_ref().expect("head patch_ids just initialized");
      by_key
        .into_iter()
        .filter(|(_, commit)| candidate_patch_ids.get(&commit.id).is_none_or(|patch_id| !head_patches.contains(patch_id)))
        .collect()
    };
    let mut run_starts = Vec::new();
    for i in 1..surviving_indexed.len() {
      if surviving_indexed[i].0 != surviving_indexed[i - 1].0 + 1 {
        run_starts.push(i);
      }
    }
    let surviving = surviving_indexed.into_iter().map(|(_, commit)| commit).collect();
    Ok(FilteredCandidates {
      surviving,
      run_starts,
      patch_ids: candidate_patch_ids,
    })
  }

  /// Records applied commits into the head sets so subsequent sources in the same call cannot double-apply them
  fn record_applied(&mut self, applied: &[WalkedCommit], candidate_patch_ids: &HashMap<String, String>) {
    let Some(head) = self.head_commits.as_mut() else {
      return;
    };
    for commit in applied {
      head.keys.insert(commit.key.clone());
      head.ids.push(commit.id.clone());
      if let Some(head_patches) = head.patch_ids.as_mut()
        && let Some(patch_id) = candidate_patch_ids.get(&commit.id)
      {
        head_patches.insert(patch_id.clone());
      }
    }
  }

  /// Replays the surviving commits of `source` onto `tip` in contiguous runs; on conflict, takes unmerged paths from the
  /// landed commit on `target_ref ^onto` (lazily read once on the first conflict)
  fn replay_surviving(&mut self, source: &str, surviving: &[WalkedCommit], run_starts: &[usize], tip: &str) -> Result<(FixReplay, Option<String>)> {
    let (git, repo_path) = (self.git_executor, self.repo_path);
    let ids: Vec<String> = surviving.iter().map(|commit| commit.id.clone()).collect();
    let mut landed: Option<HashMap<CommitKey, String>> = None;
    let mut taken = Vec::new();
    let mut current_tip = tip.to_owned();
    let mut next = 0;
    while next < ids.len() {
      let mut replay = replay_of(git, repo_path, &ids, &[]);
      match first_conflict_in_runs(run_starts, next, ids.len(), current_tip, false, &mut replay)? {
        RunsReplay::Clean(replayed) => {
          return Ok((FixReplay::Applied { taken }, Some(replayed)));
        }
        RunsReplay::Conflict { index, tip: clean } => {
          let commit = &surviving[index];
          let landed_map = if let Some(map) = &landed {
            map
          } else {
            let since_fork = format!("^{}", self.onto);
            let map = ids_by_key(git, repo_path, surviving[index..].iter().map(|c| c.key.email.as_str()), &[self.target_ref, &since_fork])?;
            landed.insert(map)
          };
          let Some(landed_id) = landed_map.get(&commit.key) else {
            debug!(commit = %commit.id, source, "a commit of a fix conflicts and the target has no commit of its identity");
            return Ok((FixReplay::NotApplied { commit: commit.id.clone() }, None));
          };
          let Some((written, paths)) = self.take_landed(&commit.id, &clean, landed_id)? else {
            return Ok((FixReplay::NotApplied { commit: commit.id.clone() }, None));
          };
          current_tip = if written.tree == written.parent_tree { clean } else { written.commit.clone() };
          self.written.push(written);
          if !paths.is_empty() {
            taken.push(TakenFiles {
              commit: commit.id.clone(),
              landed: landed_id.clone(),
              paths,
            });
          }
          next = index + 1;
        }
      }
    }
    Ok((FixReplay::Applied { taken }, Some(current_tip)))
  }

  /// The cherry-pick of `commit` onto `onto` with every path git cannot merge as `landed` has it (module docs), written on
  /// a temporary ref, and the paths it took; `None` when a path is not UTF-8
  fn take_landed(&mut self, commit: &str, onto: &str, landed: &str) -> Result<Option<(WrittenEdit, Vec<String>)>> {
    let (git, repo_path) = (self.git_executor, self.repo_path);
    let parent = format!("{commit}^");
    let output = git
      .cmd(&["merge-tree", "--write-tree", "-z", "--merge-base", &parent, onto, commit], repo_path)
      .accept(&[1])
      .output()?;
    let merge = parse_merge_tree_output(&output.stdout)?;
    let Some(paths) = unmerged_paths(&merge) else {
      debug!(commit, "a path git cannot merge is not UTF-8: the fix doesn't apply");
      return Ok(None);
    };
    let names: Vec<String> = paths.iter().map(|path| format!("{landed}:{path}")).collect();
    let entries = object_ids_and_modes(git, repo_path, &names)?;
    // the deletes first: a path that `landed` has under one that goes stays
    let mut edits: Vec<TreeEdit<'_>> = paths
      .iter()
      .zip(&entries)
      .filter(|(_, entry)| entry.is_none())
      .map(|(path, _)| TreeEdit::Delete { path })
      .collect();
    edits.extend(
      paths
        .iter()
        .zip(&entries)
        .filter_map(|(path, entry)| entry.as_ref().map(|(id, mode)| TreeEdit::Blob { path, mode, id })),
    );
    let raw = read_raw_commits(git, repo_path, &[commit])?.remove(commit).ok_or_else(|| anyhow!("no commit {commit}"))?;
    let committer = match &self.committer {
      Some(committer) => committer.clone(),
      None => self.committer.insert(current_committer(git, repo_path)?).clone(),
    };
    let written = write_edited_commit(
      git,
      repo_path,
      &EditedCommit {
        tree: &merge.tree,
        edits: &edits,
        parent: onto,
        author: &raw.author,
        committer: &committer,
        encoding: raw.encoding.as_deref(),
        message: &raw.message,
      },
      Signing::Off,
    )?;
    let taken = paths.iter().zip(&entries).filter(|(_, entry)| entry.is_some()).map(|(path, _)| path.clone()).collect();
    debug!(commit, landed, "a commit of a fix took the files it conflicts in from the commit that landed it");
    Ok(Some((written, taken)))
  }
}

/// The paths git cannot merge (module docs), each once, the stages first in git's order; `None` when one is not UTF-8
fn unmerged_paths(merge: &MergeTreeOutput) -> Option<Vec<String>> {
  let conflicts = merge.messages.iter().filter(|message| message.kind.starts_with("CONFLICT"));
  let mut paths: Vec<String> = Vec::new();
  for path in merge
    .conflicted_paths()
    .into_iter()
    .chain(conflicts.flat_map(|message| message.paths.iter().map(Vec::as_slice)))
  {
    let path = std::str::from_utf8(path).ok()?;
    if !paths.iter().any(|known| known == path) {
      paths.push(path.to_owned());
    }
  }
  Some(paths)
}
