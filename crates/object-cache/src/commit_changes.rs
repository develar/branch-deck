//! `commit_changes`: (the version of its records, a hash of a worktree and its branch) -> the records of the commits
//! ahead of the baseline the last sync of that worktree saw (`sync_core::commit_changes`): by each commit, its identity,
//! the id of its changed lines and the hash of its message, and when its content last changed. Not keyed by object ids:
//! one value per worktree and branch, which each sync replaces whole, so it holds only the commits ahead now and needs
//! no clean rule. The version is part of each key, and the first write of a process with another version clears the
//! store

use crate::cache::{ObjectCache, Store};
use serde::{Deserialize, Serialize};

/// A commit ahead of the baseline as a sync last saw it
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommitChangeRecord {
  /// The commit id
  pub hash: String,
  /// The author email, the author time and the subject without the `(prefix)` (`git_ops::landed_pairing::CommitKey`)
  pub email: String,
  pub author_time: u32,
  pub subject: String,
  /// The id of its changed lines (`git_ops::landed_pairing::change_ids`); `None` until a later version of the commit
  /// asked for it, or for a commit without changes
  pub change_id: Option<String>,
  /// The hash of its message without the `(prefix)`
  pub message_hash: [u8; 32],
  /// The committer time of the version whose content or message changed last; `None` for a commit that never changed
  /// since a sync first saw it
  pub changed_at: Option<u32>,
}

impl ObjectCache {
  /// The records of the worktree and branch of `key`, saved by `version`
  pub fn get_commit_changes(&self, version: u32, key: &[u8; 32]) -> Option<Vec<CommitChangeRecord>> {
    self.get_hashed(Store::CommitChanges, version, key)
  }

  /// Keep `records` as the records of the worktree and branch of `key`, of `version`, in one transaction
  pub fn put_commit_changes(&self, version: u32, key: &[u8; 32], records: &[CommitChangeRecord]) {
    self.put_hashed(Store::CommitChanges, version, &[(*key, records)]);
  }
}
