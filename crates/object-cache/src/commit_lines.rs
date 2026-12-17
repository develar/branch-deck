//! `commit_lines`: commit id -> the changed lines of the commit against its first parent in the source files whose
//! declarations the dangling-reference check reads (`trial_check::dangling_references`), with `-U0 --no-renames`

use crate::cache::{ObjectCache, Store};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// The lines a commit removes from and adds to one file, in the order of the patch
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileLines {
  pub path: String,
  pub removed: Vec<String>,
  pub added: Vec<String>,
}

impl ObjectCache {
  /// The cached lines of `ids`, by id; missing ids are absent
  pub fn get_commit_lines(&self, ids: &[String]) -> HashMap<String, Vec<FileLines>> {
    self.get_by_ids(Store::CommitLines, ids)
  }

  pub fn put_commit_lines<'a>(&self, lines: impl IntoIterator<Item = (&'a str, &'a Vec<FileLines>)>) {
    self.put_by_ids(Store::CommitLines, lines);
  }
}
