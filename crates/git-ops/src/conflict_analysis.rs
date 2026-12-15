//! The analysis of a conflict view (`merge_conflict.rs`): the commits of the source that the target lacks and that
//! change a conflicting file, where the two diverged, and the contents of files at revisions, each read in one
//! process, the paths as literal pathspecs.

use crate::commit_files::MAX_BLOB_BYTES;
use crate::object_texts::read_texts;
use crate::paths::name_only_records;
use crate::revs::merge_base;
use anyhow::{Result, anyhow};
use domain_types::conflict::{DivergenceSummary, MissingCommit};
use git_executor::git_command_executor::GitCommandExecutor;
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use sync_utils::commit_body::has_body;
use sync_utils::commit_subject::subject_parts;
use tracing::{debug, instrument};

/// Six fields, each after an empty one (`name_only_records`): a message and a path may hold anything but NUL
const MISSING_COMMIT_FORMAT: &str = "--format=%x00%H%x00%at%x00%ct%x00%an%x00%s%x00%B";

/// The commits of `source` that `target` lacks and that change one of `conflicting_files`, newest first, from one
/// `log -z --name-only`: the paths verbatim and the whole message of each. Their diffs are not read: the views read them
/// with `get_file_diffs`
#[instrument(skip(git_executor, conflicting_files))]
pub(crate) fn list_missing_commits(git_executor: &GitCommandExecutor, repo_path: &str, source: &str, target: &str, conflicting_files: &[String]) -> Result<Vec<MissingCommit>> {
  if conflicting_files.is_empty() {
    return Ok(Vec::new());
  }
  let exclude_target = format!("^{target}");
  // the paths are names, never globs (`a*.txt`, `[x].md`) or magic (`:name`)
  let mut args = vec![
    "--literal-pathspecs",
    "log",
    "-z",
    "--name-only",
    "--no-renames",
    "--no-merges",
    MISSING_COMMIT_FORMAT,
    source,
    &exclude_target,
    "--",
  ];
  args.extend(conflicting_files.iter().map(String::as_str));
  let output = git_executor.cmd(&args, repo_path).bytes()?;
  let conflicting: HashSet<&str> = conflicting_files.iter().map(String::as_str).collect();
  let listed = parse_missing_commits(&output, &conflicting);
  for commit in &listed {
    debug!(commit_hash = %commit.hash, files_touched = ?commit.files_touched, "found missing commit that touches conflicting files");
  }
  Ok(listed)
}

/// The commits of `log -z --name-only` with `MISSING_COMMIT_FORMAT` that change a `conflicting` path, without their
/// diffs
fn parse_missing_commits(output: &[u8], conflicting: &HashSet<&str>) -> Vec<MissingCommit> {
  name_only_records(output, 6)
    .into_iter()
    .filter_map(|(fields, paths)| {
      let [hash, author_time, committer_time, author, subject, message] = std::array::from_fn(|index| String::from_utf8_lossy(fields[index]));
      let files_touched: Vec<String> = paths
        .into_iter()
        .map(String::from_utf8_lossy)
        .filter(|path| conflicting.contains(path.as_ref()))
        .map(Cow::into_owned)
        .collect();
      (!files_touched.is_empty()).then(|| MissingCommit {
        hash: hash.into_owned(),
        subject: subject.to_string(),
        message: message.trim().to_string(),
        has_body: has_body(&message),
        author_time: author_time.parse().unwrap_or(0),
        committer_time: committer_time.parse().unwrap_or(0),
        author: author.into_owned(),
        files_touched,
        branch: None,
        subject_parts: subject_parts(&subject),
      })
    })
    .collect()
}

/// Where two commits diverged: their merge base, and the commits each has that the other lacks
#[derive(Debug, Clone)]
pub(crate) struct Divergence {
  pub merge_base: String,
  pub summary: DivergenceSummary,
}

/// The merge base and the divergence of `source` and `target` from one `rev-list --left-right --boundary
/// <source>...<target>`: the commits of each side are counted, and the boundary, the commits outside both sides that a
/// commit of a side has as a parent, holds every merge base (the child of a merge base on the way to a side is on that
/// side), so a boundary of one commit is the merge base. Any other boundary (criss-cross merges, a side that merged the
/// other, unrelated histories) leaves the merge base to one `merge-base`; `None` without one
#[instrument(skip(git_executor))]
pub(crate) fn find_divergence(git_executor: &GitCommandExecutor, repo_path: &str, source: &str, target: &str) -> Result<Option<Divergence>> {
  let range = format!("{source}...{target}");
  let output = git_executor.execute_command(&["rev-list", "--left-right", "--boundary", "--end-of-options", &range, "--"], repo_path)?;
  let (mut ahead_in_source, mut ahead_in_target) = (0u32, 0u32);
  let mut boundary = Vec::new();
  for line in output.lines() {
    match line.as_bytes().first() {
      Some(b'<') => ahead_in_source += 1,
      Some(b'>') => ahead_in_target += 1,
      Some(b'-') => boundary.push(&line[1..]),
      _ => return Err(anyhow!("Unexpected rev-list line: {line}")),
    }
  }
  let base = match boundary.as_slice() {
    [base] => (*base).to_string(),
    _ => match merge_base(git_executor, repo_path, source, target)? {
      Some(base) => base,
      None => return Ok(None),
    },
  };
  Ok(Some(Divergence {
    merge_base: base,
    summary: DivergenceSummary {
      commits_ahead_in_source: ahead_in_source,
      commits_ahead_in_target: ahead_in_target,
      common_ancestor_distance: ahead_in_source.min(ahead_in_target),
    },
  }))
}

/// Content of files at several revisions with one `git cat-file --batch` reading `<rev>:<path>` names, keyed by
/// revision and path (`read_texts`). A file that is absent at a revision, is not a blob, is binary or is larger than the
/// diff view shows (`MAX_BLOB_BYTES`, its bytes skipped unread) has empty content.
#[instrument(skip(git_executor, requests), fields(revisions = requests.len()))]
pub(crate) fn get_files_content_at_revisions(
  git_executor: &GitCommandExecutor,
  repo_path: &str,
  requests: &[(&str, &[String])],
) -> Result<HashMap<String, HashMap<String, String>>> {
  let mut result: HashMap<String, HashMap<String, String>> = HashMap::with_capacity(requests.len());
  let mut names = Vec::new();
  let mut keys = Vec::new();
  for (rev, file_paths) in requests {
    let contents = result.entry((*rev).to_string()).or_default();
    for file_path in *file_paths {
      // absent files keep this empty content; a file asked for twice at a revision is read once
      if contents.insert(file_path.clone(), String::new()).is_none() {
        names.push(format!("{rev}:{file_path}"));
        keys.push((*rev, file_path.as_str()));
      }
    }
  }
  let texts = read_texts(git_executor, repo_path, &names, MAX_BLOB_BYTES).map_err(|e| anyhow!("Failed to cat-file batch: {e}"))?;
  for ((rev, file_path), text) in keys.into_iter().zip(texts) {
    if let Some(text) = text
      && let Some(contents) = result.get_mut(rev)
    {
      contents.insert(file_path.to_string(), text);
    }
  }
  Ok(result)
}
