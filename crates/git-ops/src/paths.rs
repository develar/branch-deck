//! Which paths differ between two trees, also since the merge base of two commits, and which commits change some paths:
//! the path facts of an update and its resolve rounds, and of the build config of a lease (`brd workspace`).

use anyhow::{Result, anyhow, bail};
use bstr::ByteSlice;
use domain_types::update_project::UpdateCommit;
use git_executor::git_command_executor::GitCommandExecutor;
use sync_utils::list_cut::kept;

/// The likely conflicting files that get commits attributed, and the ones a check reports (51 when only one more:
/// `list_cut::kept`): each is a pathspec on the command line, and Windows limits it to 32K characters. A check counts
/// the rest (`file_count`)
pub(crate) const MAX_ATTRIBUTED_FILES: usize = 50;

/// `\x01` starts a commit, NUL ends a field; `%s` holds neither
pub(crate) const COMMIT_FORMAT: &str = "--format=%x01%H%x00%an%x00%at%x00%cn%x00%ct%x00%s";

/// The fields of `COMMIT_FORMAT` after an empty one, as `name_only_records` reads them: a path may hold `\x01`
const TOUCHING_FORMAT: &str = "--format=%x00%H%x00%an%x00%at%x00%cn%x00%ct%x00%s";

/// The non-merge commits of `revs` that change any of `files` (the first `MAX_ATTRIBUTED_FILES`, cut as a check cuts
/// them), oldest first, each
/// with the files of the list it changes; the newest `limit` only, if given
pub(crate) fn commits_touching(git_executor: &GitCommandExecutor, repo_path: &str, revs: &[&str], files: &[String], limit: Option<usize>) -> Result<Vec<UpdateCommit>> {
  let max_count = limit.map(|limit| format!("--max-count={limit}"));
  // the paths are names, not globs
  let mut args = vec![
    "--literal-pathspecs",
    "log",
    "--reverse",
    "--no-merges",
    "--no-renames",
    "--name-only",
    "-z",
    TOUCHING_FORMAT,
  ];
  args.extend(max_count.as_deref());
  args.extend_from_slice(revs);
  args.push("--");
  args.extend(files.iter().take(kept(files.len(), MAX_ATTRIBUTED_FILES)).map(String::as_str));
  let output = git_executor.cmd(&args, repo_path).bytes()?;
  let text = |field: &[u8]| String::from_utf8_lossy(field).into_owned();
  Ok(
    name_only_records(&output, 6)
      .into_iter()
      .map(|(fields, files)| UpdateCommit {
        id: text(fields[0]),
        subject: text(fields[5]),
        author: text(fields[1]),
        time: text(fields[2]).parse().unwrap_or_default(),
        committer: text(fields[3]),
        committer_time: text(fields[4]).parse().unwrap_or_default(),
        files: files.into_iter().map(text).collect(),
      })
      .collect(),
  )
}

/// The fields of a commit of `name_only_records` and the paths it changes
pub(crate) type NameOnlyRecord<'a> = (Vec<&'a [u8]>, Vec<&'a [u8]>);

/// The commits of a `log -z --name-only` whose format is `fields` fields, each after `%x00`, newest first as the walk
/// prints them, each with its fields and the paths it changes. Git ends each field and each path with NUL and puts a
/// newline before the first path; a path is never empty, so the empty field before the first one starts a commit, and a
/// path may hold any byte but NUL
pub(crate) fn name_only_records(output: &[u8], fields: usize) -> Vec<NameOnlyRecord<'_>> {
  let mut records: Vec<NameOnlyRecord<'_>> = Vec::new();
  let mut tokens = output.split(|&b| b == 0);
  while let Some(token) = tokens.next() {
    if token.is_empty() {
      // the end of the output reads no field
      let header: Vec<&[u8]> = tokens.by_ref().take(fields).collect();
      if header.len() == fields {
        records.push((header, Vec::new()));
      }
    } else if let Some((_, paths)) = records.last_mut() {
      let path = if paths.is_empty() { token.strip_prefix(b"\n").unwrap_or(token) } else { token };
      if !path.is_empty() {
        paths.push(path);
      }
    }
  }
  records
}

/// `\x01<id>\0<author>\0<author time>\0<committer>\0<committer time>\0<subject>\0` per commit, without paths
pub(crate) fn parse_commits(output: &str) -> Vec<UpdateCommit> {
  output
    .split('\x01')
    .filter(|record| !record.is_empty())
    .map(|record| {
      let mut fields = record.split('\0');
      let mut next = || fields.next().unwrap_or_default().to_string();
      let (id, author, time, committer, committer_time, subject) = (next(), next(), next(), next(), next(), next());
      UpdateCommit {
        id,
        subject,
        author,
        time: time.parse().unwrap_or_default(),
        committer,
        committer_time: committer_time.parse().unwrap_or_default(),
        files: Vec::new(),
      }
    })
    .collect()
}

/// A path that differs between two trees, with its side in the old tree
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangedPath {
  /// `A`, `D`, `M` or `T`: renames are a delete and an add
  pub(crate) status: char,
  /// The mode and the blob in the old tree, `000000` and the null id for an added path
  pub(crate) old_mode: String,
  pub(crate) old_id: String,
  /// The mode and the blob in the new tree, `000000` and the null id for a deleted path
  pub(crate) new_mode: String,
  pub(crate) new_id: String,
  /// As git stores it, not necessarily UTF-8: it names the index entry and the file
  pub(crate) path: Vec<u8>,
}

impl ChangedPath {
  /// The path is new in the new tree
  pub(crate) const fn was_added(&self) -> bool {
    self.status == 'A'
  }

  /// The blob in the old tree, the null id for an added path
  pub fn old_id(&self) -> &str {
    &self.old_id
  }

  /// The blob in the new tree, the null id for a deleted path
  pub fn new_id(&self) -> &str {
    &self.new_id
  }

  /// As git stores it, not necessarily UTF-8
  pub fn path(&self) -> &[u8] {
    &self.path
  }
}

/// The paths that differ between two tree-ish (`diff-tree -r -z --name-only --no-renames`), in git's order; `None`
/// when git knows one of them no longer (a tree that `gc` pruned)
pub fn changed_path_names(git_executor: &GitCommandExecutor, repo_path: &str, from: &str, to: &str) -> Result<Option<Vec<String>>> {
  let (output, exit_code) = git_executor.execute_command_with_status(&["diff-tree", "-r", "-z", "--name-only", "--no-renames", "--end-of-options", from, to], repo_path)?;
  Ok((exit_code == 0).then(|| output.split('\0').filter(|path| !path.is_empty()).map(str::to_string).collect()))
}

/// Every path that differs between two tree-ish (`diff-tree -r -z --no-renames`, raw format), the paths as bytes
pub(crate) fn changed_paths(git_executor: &GitCommandExecutor, repo_path: &str, from: &str, to: &str) -> Result<Vec<ChangedPath>> {
  let output = git_executor
    .cmd(&["diff-tree", "-r", "-z", "--no-renames", "--end-of-options", from, to], repo_path)
    .bytes()?;
  parse_changed_paths(&output, |_| true)
}

/// The paths that `to` changed since its merge base with `from` (`diff-tree -r -z --no-renames --merge-base`, raw
/// format), the ones that `keep` takes only, in git's order. Every failure is an error: no merge base, a ref that is
/// not there
pub fn changed_paths_since_fork(git_executor: &GitCommandExecutor, repo_path: &str, from: &str, to: &str, keep: impl FnMut(&[u8]) -> bool) -> Result<Vec<ChangedPath>> {
  let output = git_executor
    .cmd(&["diff-tree", "-r", "-z", "--no-renames", "--merge-base", "--end-of-options", from, to], repo_path)
    .bytes()?;
  parse_changed_paths(&output, keep)
}

/// The raw entries of `diff-tree -r -z` (`:<old mode> <new mode> <old id> <new id> <status>`, then the path), the
/// entries whose path `keep` takes only: an entry it drops is never built
fn parse_changed_paths(output: &[u8], mut keep: impl FnMut(&[u8]) -> bool) -> Result<Vec<ChangedPath>> {
  let mut fields = output.split(|&b| b == 0).filter(|field| !field.is_empty());
  let mut paths = Vec::new();
  while let Some(meta) = fields.next() {
    let path = fields.next().ok_or_else(|| anyhow!("Unexpected diff-tree output: no path after {:?}", meta.as_bstr()))?;
    if !keep(path) {
      continue;
    }
    let mut meta = meta.to_str()?.trim_start_matches(':').split(' ');
    let (Some(old_mode), Some(new_mode), Some(old_id), Some(new_id), Some(status)) = (meta.next(), meta.next(), meta.next(), meta.next(), meta.next()) else {
      bail!("Unexpected diff-tree output: {:?}", output.as_bstr());
    };
    paths.push(ChangedPath {
      status: status.chars().next().unwrap_or('M'),
      old_mode: old_mode.to_string(),
      old_id: old_id.to_string(),
      new_mode: new_mode.to_string(),
      new_id: new_id.to_string(),
      path: path.to_vec(),
    });
  }
  Ok(paths)
}

#[cfg(test)]
#[path = "paths_test.rs"]
mod paths_test;
