//! The git side of the code-owner review check before a Safe Push, shared by the app and `brd safe-push`: the commits of
//! the branches as the pre-check reads them (one `git log` of all of them, their paths from the object cache), blocking;
//! the check itself is `review_readiness`. The files of each reviewer group are the ones Patronus names.

use domain_types::patronus::PatronusReviewRequirement;
use git_executor::git_command_executor::GitCommandExecutor;
use object_cache::cache::ObjectCache;
use patronus::client::PreMergeCommitDto;
use std::collections::{BTreeSet, HashMap};
use sync_core::patronus::{ReviewCommit, fill_changed_paths, read_review_commits, review_paths};
use sync_utils::timestamp::{format_utc_timestamp, parse_rfc3339_timestamp};
use tracing::instrument;

/// The commits of a branch for the pre-check and every path they change
pub struct ReviewInput {
  /// Newest first
  pub commits: Vec<PreMergeCommitDto>,
  /// Sorted, distinct: what Patronus decides on
  pub paths: Vec<String>,
}

impl ReviewInput {
  /// The oldest commit: with the tip it names the commits checked
  pub fn base(&self) -> &str {
    self.commits.last().map_or("", |commit| commit.hash.as_str())
  }
}

/// The commits of each of `tips` that `baseline_branch` lacks, in the order of `tips`: one `git log` for all, and one
/// `diff-tree --stdin` for the commits whose paths the object cache misses. None for a branch too long to check, which
/// is not checked (`skipped_review`)
#[instrument(skip(git_executor, cache, tips), fields(tips = tips.len()))]
pub fn read_review_inputs(
  git_executor: &GitCommandExecutor,
  repository_path: &str,
  cache: &ObjectCache,
  baseline_branch: &str,
  tips: &[String],
) -> anyhow::Result<Vec<Option<ReviewInput>>> {
  let mut branches = read_review_commits(git_executor, repository_path, baseline_branch, tips)?;
  // the paths of every distinct commit at once: stacked branches share their parents' commits
  let mut seen = BTreeSet::new();
  let mut distinct: Vec<ReviewCommit> = branches.iter().flatten().flatten().filter(|commit| seen.insert(commit.hash.clone())).cloned().collect();
  fill_changed_paths(git_executor, repository_path, cache, &mut distinct)?;
  let paths: HashMap<String, Vec<String>> = distinct.into_iter().map(|commit| (commit.hash, commit.changed_paths)).collect();
  for commit in branches.iter_mut().flatten().flatten() {
    commit.changed_paths = paths.get(&commit.hash).cloned().unwrap_or_default();
  }
  Ok(
    branches
      .into_iter()
      .map(|commits| {
        commits.map(|commits| ReviewInput {
          paths: review_paths(&commits),
          commits: commits.into_iter().map(to_pre_merge_commit).collect(),
        })
      })
      .collect(),
  )
}

/// The requirement of a branch with too many commits to check, as the IDE skips it
pub const fn skipped_review() -> PatronusReviewRequirement {
  PatronusReviewRequirement {
    required: false,
    merge_request: None,
    groups: Vec::new(),
    skipped: true,
  }
}

/// The commit as the pre-check reads it: the dates in UTC
fn to_pre_merge_commit(commit: ReviewCommit) -> PreMergeCommitDto {
  let utc = |date: &str| parse_rfc3339_timestamp(date).map_or_else(|| date.to_string(), format_utc_timestamp);
  PreMergeCommitDto {
    author_date: utc(&commit.author_date),
    committer_date: utc(&commit.committer_date),
    is_merge_commit: commit.is_merge(),
    hash: commit.hash,
    message: commit.message,
    author_name: commit.author_name,
    author_email: commit.author_email,
    commiter_name: commit.committer_name,
    commiter_email: commit.committer_email,
    changed_paths: commit.changed_paths,
  }
}
