//! The baseline of the checked out branch outside a sync: its upstream, else `master` or `main` of the first remote, or
//! the local one in a repository without remotes (`detect_baseline_branch`, at most three processes); a sync reads it
//! with its other refs (`repo_facts.rs`). In a lease of the pool, the published refs beside its home branch
//! (`published_refs`, at most three processes).

use anyhow::Result;
use git_executor::git_command_executor::GitCommandExecutor;
use std::collections::{BTreeSet, HashSet};
use tracing::instrument;

/// The branches a baseline is looked for under when the checked out branch has no upstream, in priority order
const BASELINE_BRANCHES: [&str; 2] = ["master", "main"];

/// Detect the baseline branch for a repository
///
/// This function attempts to find the appropriate baseline branch using the following strategies:
/// 1. For repositories without remotes: the local `BASELINE_BRANCHES`, master, then main
/// 2. For repositories with remotes:
///    - First tries to get the upstream tracking branch (@{u})
///    - Then the `BASELINE_BRANCHES` of the first remote, `origin/master`, then `origin/main`
///
/// At most three git processes: `remote`, the `@{u}` probe and one `for-each-ref` for all candidates; a fourth one,
/// `rev-parse HEAD`, only when no candidate exists, to tell a repository without commits.
///
/// # Returns
/// The name of the baseline branch (e.g., "master", "origin/master", "upstream/main")
///
/// # Errors
/// A `NoBaseline` error (`downcast_ref` it to tell it from others) if no suitable baseline branch can be found
#[instrument(skip(git_executor))]
pub fn detect_baseline_branch(git_executor: &GitCommandExecutor, repository_path: &str) -> Result<String> {
  // The first remote (usually "origin"), if any
  let remotes_output = git_executor.execute_command(&["remote"], repository_path)?;
  let first_remote = remotes_output.lines().map(str::trim).find(|remote| !remote.is_empty());

  // Try to get the upstream branch for the current branch
  if first_remote.is_some()
    && let Ok((upstream, 0)) = git_executor.execute_command_with_status(&["rev-parse", "--abbrev-ref", "@{u}"], repository_path)
  {
    return Ok(upstream);
  }

  let candidates = baseline_candidates(first_remote);
  let mut args = vec!["for-each-ref", "--format=%(refname)"];
  args.extend(candidates.iter().map(|(full_ref, _)| full_ref.as_str()));
  let existing: HashSet<String> = git_executor.execute_command_lines(&args, repository_path)?.into_iter().collect();

  if let Some((_, name)) = candidates.iter().find(|(full_ref, _)| existing.contains(full_ref)) {
    return Ok(name.clone());
  }
  Err(no_baseline(git_executor, repository_path, first_remote.is_some(), candidates)?)
}

/// The branches a baseline is looked for without an upstream, in priority order: `(full ref, name as it is returned)`;
/// under the first remote, else local
pub fn baseline_candidates(first_remote: Option<&str>) -> Vec<(String, String)> {
  BASELINE_BRANCHES
    .into_iter()
    .map(|branch| match first_remote {
      None => (format!("refs/heads/{branch}"), branch.to_string()),
      Some(remote) => (format!("refs/remotes/{remote}/{branch}"), format!("{remote}/{branch}")),
    })
    .collect()
}

/// The refs that publish commits besides `home_ref`, the full ref of the branch a lease of the pool lands on
/// (`CommitsAhead::read_for`): the upstream of that branch when it is a remote-tracking branch
/// (`refs/remotes/origin/main`), and `master` and `main` of every remote that `git remote` names (a name with a slash
/// too), the remote-tracking branches a lease is cut from or switched onto. A commit one of them reaches is published, so
/// it is no commit of the lease, whatever the home branch lacks: a home branch behind its upstream does not make the
/// commits of the upstream the lease's. The other remote-tracking branches are not among them: Branch Deck pushes the
/// copies of the virtual branches there, which keep author and committer and may be the very commits of the lease,
/// rewritten and pushed again by design.
///
/// Only refs that exist come back: the last `for-each-ref` lists every candidate by its exact name, and the answer is
/// what it listed. An upstream whose ref is gone (its remote branch deleted and pruned) or not fetched yet (a clone of an
/// empty repository, committed to before its first push) publishes nothing, so no read of the range meets a missing ref.
/// Full names, sorted, without duplicates. Three processes: `git remote`, the `for-each-ref` of the upstream and the one
/// of the candidates, which a repository without remotes and upstream skips
#[instrument(skip(git_executor))]
pub fn published_refs(git_executor: &GitCommandExecutor, repository_path: &str, home_ref: &str) -> Result<Vec<String>> {
  let remotes = git_executor.execute_command_lines(&["remote"], repository_path)?;
  let mut candidates: BTreeSet<String> = remotes
    .iter()
    .map(|remote| remote.trim())
    .filter(|remote| !remote.is_empty())
    .flat_map(|remote| BASELINE_BRANCHES.iter().map(move |branch| format!("{REMOTES}{remote}/{branch}")))
    .collect();
  // the upstream as the config names it, whether or not its ref exists; a pattern matches the refs under it too
  let upstream = git_executor
    .execute_command_lines(&["for-each-ref", "--format=%(refname)%00%(upstream)", home_ref], repository_path)?
    .into_iter()
    .find_map(|line| line.split_once('\0').filter(|(name, _)| *name == home_ref).map(|(_, upstream)| upstream.to_string()))
    .filter(|upstream| upstream.starts_with(REMOTES));
  candidates.extend(upstream);
  if candidates.is_empty() {
    return Ok(Vec::new());
  }
  let mut args = vec!["for-each-ref", "--format=%(refname)"];
  args.extend(candidates.iter().map(String::as_str));
  // only the exact names count, and of them only those that exist are listed
  let existing: BTreeSet<String> = git_executor
    .execute_command_lines(&args, repository_path)?
    .into_iter()
    .filter(|name| candidates.contains(name))
    .collect();
  Ok(existing.into_iter().collect())
}

const REMOTES: &str = "refs/remotes/";

/// Why no baseline was found among `candidates`: `NoCommits` when HEAD doesn't resolve (one `rev-parse`), else no
/// local or no remote branch of them
pub fn no_baseline(git_executor: &GitCommandExecutor, repository_path: &str, has_remote: bool, candidates: Vec<(String, String)>) -> Result<anyhow::Error> {
  let (_, head_exit_code) = git_executor.execute_command_with_status(&["rev-parse", "--verify", "--quiet", "HEAD"], repository_path)?;
  let names = candidates.into_iter().map(|(_, name)| name).collect();
  Ok(anyhow::Error::new(if head_exit_code != 0 {
    NoBaseline::NoCommits
  } else if has_remote {
    NoBaseline::NoRemoteBranch { tried: names }
  } else {
    NoBaseline::NoLocalBranch { tried: names }
  }))
}

/// Why `detect_baseline_branch` found no baseline
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum NoBaseline {
  /// HEAD has no commit yet
  #[error("The repository has no commits yet: commit to the main branch, then sync")]
  NoCommits,
  /// The repository has no remote, and none of the `tried` local branches
  #[error("Cannot find the baseline branch: the repository has no remote and no {} branch", either(.tried))]
  NoLocalBranch { tried: Vec<String> },
  /// The current branch has no upstream, and the first remote none of the `tried` branches
  #[error("Cannot find the baseline branch: no {}, and no upstream", either(.tried))]
  NoRemoteBranch { tried: Vec<String> },
}

/// "a", "a or b", "a, b or c"
fn either(names: &[String]) -> String {
  match names.split_last() {
    None => String::new(),
    Some((last, [])) => last.clone(),
    Some((last, rest)) => format!("{} or {last}", rest.join(", ")),
  }
}
