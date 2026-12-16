//! The commits ahead of the baseline, oldest first and without merges, with their mapping notes, parsed as one
//! `git log` streams (`COMMIT_RECORD_FORMAT`): what a sync and every read of the grouping start from. A root commit
//! among them refuses the read (`UnrelatedHistory`): the history ahead does not build on the baseline, and a read of it
//! would be the whole history of HEAD.

use crate::commit_utils::COMMIT_RECORD_FORMAT;
use crate::revs::{common_dir_of, current_branch, short_id};
use anyhow::{Result, anyhow};
use domain_types::commit::Commit;
use git_executor::git_command_executor::GitCommandExecutor;
use std::ops::ControlFlow;
use sync_utils::commit_body::has_body;
use sync_utils::commit_subject::subject_parts;
use tracing::{debug, instrument, warn};

/// HEAD reaches a root commit that the baseline lacks, so the commits ahead of the baseline do not build on it: the
/// baseline is a history unrelated to HEAD (a server that served another repository, an orphan branch), an unrelated
/// history was merged in ahead of it, or the parents of a commit ahead are cut (`git replace --graft`, a shallow fetch).
/// Every read of the commits ahead refuses then, at the first root it streams: the range would be the whole history of
/// HEAD (docs/design/git-operations.md, "Virtual branch sync")
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{}", self.describe())]
pub struct UnrelatedHistory {
  /// The baseline of the read, as its caller named it: a name, or the id a sync froze
  pub baseline: String,
  /// The full id of the root commit ahead of the baseline
  pub root: String,
  /// `root` is a boundary of a shallow repository (`$GIT_COMMON_DIR/shallow`): its parents were not fetched
  pub shallow: bool,
}

impl UnrelatedHistory {
  fn describe(&self) -> String {
    let root = short_id(&self.root);
    if self.shallow {
      format!("the history ahead of {} is shallow: the parents of {root} were not fetched", self.baseline)
    } else {
      format!("HEAD has history unrelated to {}: {} lacks {root}, a root commit of HEAD", self.baseline, self.baseline)
    }
  }
}

/// The refusal of a read of the commits ahead of `baseline` that streamed `root`, a commit without parents
pub(crate) fn unrelated_history(git_executor: &GitCommandExecutor, repo_path: &str, baseline: &str, root: &str) -> UnrelatedHistory {
  let refusal = UnrelatedHistory {
    baseline: baseline.to_string(),
    root: root.to_string(),
    shallow: is_shallow_boundary(git_executor, repo_path, root),
  };
  warn!(
    baseline,
    root,
    shallow = refusal.shallow,
    "the history ahead of the baseline reaches a root commit the baseline lacks"
  );
  refusal
}

/// Whether `commit` is a boundary of a shallow repository, whose parents a shallow fetch cut: a line of
/// `$GIT_COMMON_DIR/shallow`. No process when the operation knows its directories (`with_dirs_of`)
fn is_shallow_boundary(git_executor: &GitCommandExecutor, repo_path: &str, commit: &str) -> bool {
  common_dir_of(git_executor, repo_path)
    .ok()
    .and_then(|common_dir| std::fs::read_to_string(common_dir.join("shallow")).ok())
    .is_some_and(|shallow| shallow.lines().any(|line| line.trim() == commit))
}

/// Collects the commits ahead of `baseline_branch` into a Vec (prefer `get_commit_list_with_handler` for large ranges)
pub fn get_commit_list(git_executor: &GitCommandExecutor, repo_path: &str, baseline_branch: &str) -> Result<Vec<Commit>> {
  let mut commits = Vec::new();
  get_commit_list_with_handler(git_executor, repo_path, baseline_branch, |commit| {
    commits.push(commit);
    Ok(())
  })?;
  Ok(commits)
}

/// What the commits of a read are ahead of: the baseline (a name or an id), which names the range in a refusal, and the
/// published refs none of them is reachable from either (full names of existing refs, `published_refs` of
/// history-rewrite: in a lease of the pool, the upstream of its home branch and `master` and `main` of every remote; none
/// elsewhere). Every read of a range of a lease takes both from `CommitsAhead`, so the commits of a lease are one set
#[derive(Debug, Clone, Copy)]
pub struct AheadOf<'a> {
  pub baseline: &'a str,
  pub published: &'a [String],
}

impl<'a> AheadOf<'a> {
  /// Ahead of `baseline` alone, with no published refs: outside a lease
  #[must_use]
  pub const fn baseline(baseline: &'a str) -> Self {
    Self { baseline, published: &[] }
  }
}

/// The commits ahead of `ahead_of` (its baseline and its published refs), oldest first, from one `log`: the commits of a
/// lease of the pool, ahead of its home branch and of every published ref
pub fn get_commit_list_ahead_of(git_executor: &GitCommandExecutor, repo_path: &str, ahead_of: AheadOf<'_>) -> Result<Vec<Commit>> {
  let mut commits = Vec::new();
  let on_local_baseline = is_on_local_baseline(git_executor, repo_path, ahead_of.baseline)?;
  walk_commits_ahead(git_executor, repo_path, ahead_of, on_local_baseline, "HEAD", |commit| {
    commits.push(commit);
    Ok(())
  })?;
  Ok(commits)
}

/// The commits ahead of `baseline_branch` up to `head`, an id frozen earlier: what HEAD was then, not what it is now
pub fn get_commit_list_at(git_executor: &GitCommandExecutor, repo_path: &str, baseline_branch: &str, head: &str) -> Result<Vec<Commit>> {
  let mut commits = Vec::new();
  commit_list_at_with_handler(git_executor, repo_path, baseline_branch, head, |commit| {
    commits.push(commit);
    Ok(())
  })?;
  Ok(commits)
}

/// Get list of commits between baseline branch and HEAD with a custom handler
/// This is the most memory efficient approach as it processes commits one by one
#[instrument(skip(git_executor, commit_handler))]
pub fn get_commit_list_with_handler<F>(git_executor: &GitCommandExecutor, repo_path: &str, baseline_branch: &str, commit_handler: F) -> Result<()>
where
  F: FnMut(Commit) -> Result<()>,
{
  commit_list_at_with_handler(git_executor, repo_path, baseline_branch, "HEAD", commit_handler)
}

/// `get_commit_list_with_handler` up to `head` (`HEAD` or an id)
fn commit_list_at_with_handler<F>(git_executor: &GitCommandExecutor, repo_path: &str, baseline_branch: &str, head: &str, commit_handler: F) -> Result<()>
where
  F: FnMut(Commit) -> Result<()>,
{
  let on_local_baseline = is_on_local_baseline(git_executor, repo_path, baseline_branch)?;
  walk_commits_ahead(git_executor, repo_path, AheadOf::baseline(baseline_branch), on_local_baseline, head, commit_handler)
}

/// `get_frozen_commit_list_with_handler`, collected
pub fn get_frozen_commit_list(git_executor: &GitCommandExecutor, repo_path: &str, baseline_commit: &str, head: &str, on_local_baseline: bool) -> Result<Vec<Commit>> {
  let mut commits = Vec::new();
  walk_commits_ahead(git_executor, repo_path, AheadOf::baseline(baseline_commit), on_local_baseline, head, |commit| {
    commits.push(commit);
    Ok(())
  })?;
  Ok(commits)
}

/// The commits of a sync: from `baseline_commit` to `head`, the ids its facts froze at its start, never the names, so a
/// fetch or a commit during the sync changes nothing of what it groups. `on_local_baseline`: HEAD is the local baseline
/// branch itself (`is_on_local_baseline`, which the caller knows from the checked out branch it read), and every commit
/// of `head` but the roots counts
#[instrument(skip(git_executor, commit_handler))]
pub fn get_frozen_commit_list_with_handler<F>(
  git_executor: &GitCommandExecutor,
  repo_path: &str,
  baseline_commit: &str,
  head: &str,
  on_local_baseline: bool,
  commit_handler: F,
) -> Result<()>
where
  F: FnMut(Commit) -> Result<()>,
{
  walk_commits_ahead(git_executor, repo_path, AheadOf::baseline(baseline_commit), on_local_baseline, head, commit_handler)
}

/// The commits of `baseline..head` (`baseline` a name or an id) that none of `published` (existing refs) reaches, or on
/// the local baseline of every commit of `head` but the roots, streamed into `commit_handler`. Off the local baseline a
/// root commit among them is `UnrelatedHistory`, before the handler sees it: git lists the range oldest first, so the
/// root of an unrelated history usually comes first, but every record is checked, as a skewed commit date can put
/// another before it. The error stops git
fn walk_commits_ahead<F>(
  git_executor: &GitCommandExecutor,
  repo_path: &str,
  AheadOf { baseline, published }: AheadOf<'_>,
  on_local_baseline: bool,
  head: &str,
  mut commit_handler: F,
) -> Result<()>
where
  F: FnMut(Commit) -> Result<()>,
{
  // On the local baseline branch itself, every commit but the roots: a history that joined an unrelated one has more
  // than one
  let range: Vec<String> = if on_local_baseline {
    let roots = git_executor.execute_command_lines(&["rev-list", "--max-parents=0", head], repo_path)?;
    std::iter::once(head.to_string()).chain(roots.iter().map(|root| format!("^{root}"))).collect()
  } else {
    std::iter::once(format!("{baseline}..{head}"))
      .chain(published.iter().map(|published| format!("^{published}")))
      .collect()
  };

  let pretty_format = format!("--pretty=format:{COMMIT_RECORD_FORMAT}");
  // the baseline comes from the user: `--output=x..HEAD` would be an option
  let mut args = vec!["log", "--reverse", "--no-merges", pretty_format.as_str(), "--end-of-options"];
  args.extend(range.iter().map(String::as_str));
  args.push("--");

  // Buffer to accumulate partial records
  let mut buffer = Vec::new();
  let mut commit_count = 0;
  let mut handle_record = |record: &[u8]| -> Result<()> {
    if let Ok(record) = std::str::from_utf8(record)
      && !record.trim().is_empty()
    {
      match parse_single_commit(record) {
        Ok(commit) if !on_local_baseline && commit.parent_id.is_none() => {
          return Err(unrelated_history(git_executor, repo_path, baseline, &commit.id).into());
        }
        Ok(commit) => {
          commit_count += 1;
          commit_handler(commit)?;
        }
        Err(e) => {
          tracing::warn!(error = %e, "Failed to parse commit record");
        }
      }
    }
    Ok(())
  };

  git_executor.cmd(&args, repo_path).stream(|chunk| {
    // Search only the new bytes: earlier bytes in the buffer are known to hold no separator
    let search_from = buffer.len();
    buffer.extend_from_slice(chunk);

    // Parse complete records in place, then drop them from the buffer at once
    let mut record_start = 0;
    for separator_pos in memchr::memchr_iter(RECORD_SEPARATOR, &buffer[search_from..]).map(|pos| pos + search_from) {
      handle_record(&buffer[record_start..separator_pos])?;
      record_start = separator_pos + 1;
    }
    buffer.drain(..record_start);
    Ok(ControlFlow::Continue(()))
  })?;

  // Process any remaining data in buffer
  handle_record(&buffer)?;

  debug!(commits_count = commit_count, baseline = %baseline, range = %range.join(" "), "streamed commits ahead of baseline");
  Ok(())
}

/// Whether HEAD is the baseline branch itself and that is a local branch (no remote prefix), as in a repository
/// without remotes: then every commit counts as ahead of the baseline
pub fn is_on_local_baseline(git_executor: &GitCommandExecutor, repo_path: &str, baseline_branch: &str) -> Result<bool> {
  if baseline_branch.contains('/') {
    return Ok(false);
  }
  Ok(current_branch(git_executor, repo_path)?.is_some_and(|branch| on_local_baseline(baseline_branch, &branch)))
}

/// `is_on_local_baseline` of the checked out `branch` a caller read already: no process
pub fn on_local_baseline(baseline_branch: &str, branch: &str) -> bool {
  !baseline_branch.contains('/') && branch == baseline_branch
}

/// Separator between commit records in the `git log` output (`%x1e`)
const RECORD_SEPARATOR: u8 = 0x1e;

/// Parse a single commit record
pub fn parse_single_commit(record: &str) -> Result<Commit> {
  // Use iterator instead of collecting into Vec
  let mut fields = record.split('\x1f');

  // Get fields sequentially
  let id_field = fields.next().ok_or_else(|| anyhow!("Missing commit ID field"))?;
  let message_field = fields.next().ok_or_else(|| anyhow!("Missing message field"))?;
  let author_name_field = fields.next().ok_or_else(|| anyhow!("Missing author name field"))?;
  let author_email_field = fields.next().ok_or_else(|| anyhow!("Missing author email field"))?;
  let author_timestamp_field = fields.next().ok_or_else(|| anyhow!("Missing author timestamp field"))?;
  let committer_timestamp_field = fields.next().ok_or_else(|| anyhow!("Missing committer timestamp field"))?;
  let parents_field = fields.next().ok_or_else(|| anyhow!("Missing parents field"))?;
  let tree_id_field = fields.next().ok_or_else(|| anyhow!("Missing tree ID field"))?;
  let author_date_field = fields.next().ok_or_else(|| anyhow!("Missing author date field"))?;
  let committer_date_field = fields.next().ok_or_else(|| anyhow!("Missing committer date field"))?;
  let note_field = fields.next(); // Optional field

  // Parse fields
  let id = id_field.trim().to_string();
  let subject = message_field.lines().next().unwrap_or("").to_string();
  let message = message_field.trim().to_string();

  // Parse timestamps
  let author_timestamp = author_timestamp_field
    .parse::<u32>()
    .map_err(|e| anyhow!("Failed to parse author timestamp '{author_timestamp_field}': {e}"))?;
  let committer_timestamp = committer_timestamp_field
    .parse::<u32>()
    .map_err(|e| anyhow!("Failed to parse committer timestamp '{committer_timestamp_field}': {e}"))?;

  // Parse parent ID
  let parent_id = if parents_field.is_empty() {
    None
  } else {
    parents_field.split_whitespace().next().map(ToString::to_string)
  };

  // Parse note and extract mapped commit ID
  let note = note_field.map(str::trim).filter(|note| !note.is_empty());
  let mapped_commit_id = note.and_then(crate::notes::mapped_commit_id).map(str::to_string);
  let mapped_source = note.and_then(crate::notes::mapped_source);
  let mapped_resolution = note.and_then(crate::notes::mapped_resolution);
  let mapped_signed = note.is_some_and(crate::notes::mapped_signed);
  let note = note.map(str::to_string);

  Ok(Commit {
    id,
    subject: subject.clone(),
    stripped_subject: subject.clone(), // Will be updated by commit grouper if needed
    has_body: has_body(&message),
    message,
    author_name: author_name_field.to_string(),
    author_email: author_email_field.to_string(),
    author_timestamp,
    committer_timestamp,
    author_timezone: timezone_of(author_date_field),
    committer_timezone: timezone_of(committer_date_field),
    parent_id,
    tree_id: tree_id_field.to_string(),
    note,
    mapped_commit_id,
    mapped_source,
    mapped_resolution,
    mapped_signed,
    subject_parts: subject_parts(&subject),
    // the sync sets it (`sync_core::commit_changes`)
    changed_time: None,
  })
}

/// The offset of a strict ISO 8601 date (`%aI`, `2024-01-01T10:00:00+02:00`) as git stores it (`+0200`)
fn timezone_of(iso_date: &str) -> String {
  match iso_date.len().checked_sub(6).and_then(|start| iso_date.get(start..)) {
    Some(offset) if offset.starts_with(['+', '-']) && offset.as_bytes()[3] == b':' => format!("{}{}", &offset[..3], &offset[4..]),
    _ if iso_date.ends_with('Z') => "+0000".to_string(),
    _ => String::new(),
  }
}

/// The full message of a commit and the paths it changes against its first parent
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitMessage {
  pub id: String,
  /// As `%B` gives it, the trailing newline cut
  pub message: String,
  /// Relative to the root, as git stores them (lossy UTF-8); a rename is a delete and an add
  pub paths: Vec<String>,
}

/// The messages and the changed paths of `commits` (full ids), in their order: one `log --no-walk=unsorted --stdin -z
/// --name-only --no-renames`, whatever their number. A root commit names every path of its tree, a commit without
/// changes none
pub fn read_messages_and_paths(git_executor: &GitCommandExecutor, repo_path: &str, commits: &[&str]) -> Result<Vec<CommitMessage>> {
  if commits.is_empty() {
    return Ok(Vec::new());
  }
  let mut input = commits.join("\n");
  input.push('\n');
  let output = git_executor
    .cmd(
      &["log", "--no-walk=unsorted", "--stdin", "-z", "--name-only", "--no-renames", "--format=%x01%H%x00%B"],
      repo_path,
    )
    .stdin(input.as_bytes())
    .bytes()?;
  let output = String::from_utf8_lossy(&output);
  // `\x01<id>`, `<message>`, then `\n<path>` and `<path>` per path, each field ended by NUL: a field that is `\x01` and
  // an id of the input starts a commit, so a message with `\x01` in it stays whole
  let mut read: Vec<CommitMessage> = Vec::with_capacity(commits.len());
  let mut fields = output.split('\0');
  while let Some(field) = fields.next() {
    if let Some(id) = field.strip_prefix('\x01').filter(|id| commits.contains(id)) {
      let message = fields.next().unwrap_or_default().trim_end_matches('\n').to_string();
      read.push(CommitMessage {
        id: id.to_string(),
        message,
        paths: Vec::new(),
      });
    } else if let Some(commit) = read.last_mut() {
      let path = field.trim_start_matches('\n');
      if !path.is_empty() {
        commit.paths.push(path.to_string());
      }
    }
  }
  if let Some(missing) = commits.iter().find(|id| !read.iter().any(|commit| commit.id == **id)) {
    return Err(anyhow!("git log did not read commit {missing}"));
  }
  debug!(count = read.len(), "read the messages and the paths of commits");
  Ok(read)
}

#[cfg(test)]
#[path = "commit_list_test.rs"]
mod tests;
