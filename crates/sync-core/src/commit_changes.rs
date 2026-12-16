//! When the content of a local commit last changed (openspec/specs/commit/commit-row/spec.md, "The row says when the
//! content of a commit changed"): each sync compares the commits ahead of the baseline with the versions of them the
//! last sync of the same worktree and branch saw (`object_cache::commit_changes`), never with their virtual copies,
//! whose diffs change with a resolve or another base. A fixup folded in, an amend, a reword or a squash changes the id
//! of the changed lines or the message, a rebase neither: its commits keep the time they had

use domain_types::commit::Commit;
use git_executor::git_command_executor::GitCommandExecutor;
use git_ops::landed_pairing::change_ids;
use git_ops::revs::known_dirs;
use object_cache::cache::ObjectCache;
use object_cache::commit_changes::CommitChangeRecord;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use tracing::{debug, warn};

/// The version of the records: bump it when what they hold or how a sync computes them changes
pub(crate) const RECORDS_VERSION: u32 = 1;

/// Set `changed_time` of each of `commits` (the commits ahead of the baseline of the worktree `repository_path` on
/// `branch`) from the records of the last sync, and save the records of these commits in their place. No process but
/// when a commit is a new version of one the last sync saw with the same message (an amend, a fixup folded in, a
/// rebase, Update Project): then one `diff-tree --stdin` and one `patch-id` for those pairs. None with a disabled cache,
/// which knows no time. When git fails, such a commit keeps the time of its previous version
pub(crate) fn record_commit_changes(git_executor: &GitCommandExecutor, repository_path: &str, object_cache: &ObjectCache, branch: &str, commits: &mut [Commit]) {
  if !object_cache.is_enabled() || commits.is_empty() {
    return;
  }
  let key = records_key(git_executor, repository_path, branch);
  let old = object_cache.get_commit_changes(RECORDS_VERSION, &key);
  let records = next_records(old.as_deref().unwrap_or_default(), commits, |ids| match change_ids(git_executor, repository_path, ids) {
    Ok(changes) => Some(changes),
    Err(error) => {
      warn!(error = %error, "cannot read the changes of the new versions of commits");
      None
    }
  });
  for (commit, record) in commits.iter_mut().zip(&records) {
    commit.changed_time = record.changed_at;
  }
  if old.as_deref() != Some(records.as_slice()) {
    debug!(count = records.len(), "save the records of the commits ahead");
    object_cache.put_commit_changes(RECORDS_VERSION, &key, &records);
  }
}

/// The records of `commits`, in their order: a commit the last sync saw keeps its record; a new one takes the time of
/// the record it is a new version of, or its committer time when its message or its changes (`read_changes` of the ids,
/// by commit; `None` when git failed) differ from that record's; a commit that is no version of a record has none
fn next_records(old: &[CommitChangeRecord], commits: &[Commit], read_changes: impl FnOnce(&[&str]) -> Option<HashMap<String, String>>) -> Vec<CommitChangeRecord> {
  let by_hash: HashMap<&str, &CommitChangeRecord> = old.iter().map(|record| (record.hash.as_str(), record)).collect();
  let current: HashSet<&str> = commits.iter().map(|commit| commit.id.as_str()).collect();
  // the records whose commit is gone: the previous versions of the new commits are among them
  let gone: Vec<&CommitChangeRecord> = old.iter().filter(|record| !current.contains(record.hash.as_str())).collect();
  let fresh: Vec<CommitChangeRecord> = commits
    .iter()
    .map(|commit| match by_hash.get(commit.id.as_str()) {
      Some(record) => (*record).clone(),
      None => record_of(commit),
    })
    .collect();
  let new: Vec<usize> = commits
    .iter()
    .enumerate()
    .filter(|(_, commit)| !by_hash.contains_key(commit.id.as_str()))
    .map(|(index, _)| index)
    .collect();

  // first by the whole identity, then (a reword) by the author and the time alone; only a pair alone on both sides
  // matches, as an agent makes several commits in one second
  let mut previous: HashMap<usize, &CommitChangeRecord> = HashMap::new();
  let mut taken: HashSet<&str> = HashSet::new();
  for identity in [full_identity as fn(&str, u32, &str) -> String, author_identity] {
    let open_new: Vec<usize> = new.iter().copied().filter(|index| !previous.contains_key(index)).collect();
    let open_gone: Vec<&CommitChangeRecord> = gone.iter().copied().filter(|record| !taken.contains(record.hash.as_str())).collect();
    let new_by: HashMap<String, Vec<usize>> = group_by(open_new, |index| {
      let record = &fresh[*index];
      identity(&record.email, record.author_time, &record.subject)
    });
    let gone_by: HashMap<String, Vec<&CommitChangeRecord>> = group_by(open_gone, |record| identity(&record.email, record.author_time, &record.subject));
    for (key, indexes) in new_by {
      if let ([index], Some([record])) = (indexes.as_slice(), gone_by.get(&key).map(Vec::as_slice)) {
        previous.insert(*index, record);
        taken.insert(record.hash.as_str());
      }
    }
  }

  // a new message is a change whatever the lines; the same one asks for the changed lines of both versions, the
  // previous one's only when no sync read them yet
  let mut records = fresh;
  let same_message: Vec<(usize, &CommitChangeRecord)> = previous
    .iter()
    .filter(|(index, before)| records[**index].message_hash == before.message_hash)
    .map(|(index, before)| (*index, *before))
    .collect();
  let mut ids: Vec<&str> = Vec::new();
  for (index, before) in &same_message {
    ids.push(&commits[*index].id);
    if before.change_id.is_none() {
      ids.push(&before.hash);
    }
  }
  let changes = if ids.is_empty() { Some(HashMap::new()) } else { read_changes(&ids) };
  for (index, before) in previous {
    let changed = if records[index].message_hash == before.message_hash {
      let Some(changes) = &changes else {
        // git failed: the lines are unknown, nothing is marked
        records[index].changed_at = before.changed_at;
        continue;
      };
      let change_id = changes.get(&commits[index].id).cloned();
      let before_id = before.change_id.clone().or_else(|| changes.get(&before.hash).cloned());
      let changed = change_id != before_id;
      records[index].change_id = change_id;
      changed
    } else {
      true
    };
    records[index].changed_at = if changed { Some(commits[index].committer_timestamp) } else { before.changed_at };
  }
  records
}

/// The record of a commit no sync saw: it never changed, and its changed lines are read only when a new version of it
/// comes
fn record_of(commit: &Commit) -> CommitChangeRecord {
  let parts = &commit.subject_parts;
  let subject = format!("{}{}", parts.autosquash, parts.rest);
  let body = commit.message.split_once('\n').map_or("", |(_, body)| body);
  let mut hasher = Sha256::new();
  hasher.update(subject.as_bytes());
  hasher.update(b"\n");
  hasher.update(body.as_bytes());
  CommitChangeRecord {
    hash: commit.id.clone(),
    email: commit.author_email.clone(),
    author_time: commit.author_timestamp,
    subject,
    change_id: None,
    message_hash: hasher.finalize().into(),
    changed_at: None,
  }
}

fn full_identity(email: &str, time: u32, subject: &str) -> String {
  format!("{email}\0{time}\0{subject}")
}

fn author_identity(email: &str, time: u32, _subject: &str) -> String {
  format!("{email}\0{time}")
}

fn group_by<T>(items: Vec<T>, key: impl Fn(&T) -> String) -> HashMap<String, Vec<T>> {
  let mut groups: HashMap<String, Vec<T>> = HashMap::new();
  for item in items {
    groups.entry(key(&item)).or_default().push(item);
  }
  groups
}

/// The key of the records of a worktree on a branch: its own git directory (a lease starts with the commits of the main
/// checkout, in other versions) and the branch (a slot leased again under a new branch starts clean)
pub(crate) fn records_key(git_executor: &GitCommandExecutor, repository_path: &str, branch: &str) -> [u8; 32] {
  let git_dir = known_dirs(git_executor, repository_path).map_or(repository_path, |dirs| dirs.git_dir.as_str());
  let mut hasher = Sha256::new();
  hasher.update(git_dir.as_bytes());
  hasher.update(b"\0");
  hasher.update(branch.as_bytes());
  hasher.finalize().into()
}

#[cfg(test)]
#[path = "commit_changes_test.rs"]
mod tests;
