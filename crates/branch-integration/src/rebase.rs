use crate::common::{UPSTREAM_COMMIT_FORMAT, oldest_logged_commit, parse_upstream_commit};
use crate::detection_notes::Recheck;
use anyhow::Result;
use domain_types::branch_integration::{BranchIntegrationStatus, IntegrationConfidence};
use domain_types::upstream_commit::UpstreamCommit;
use git_executor::git_command_executor::GitCommandExecutor;
use git_ops::landed_pairing::walk_commits;
use git_ops::patch_equivalents::patch_equivalents;
use std::collections::{BTreeSet, HashMap, HashSet};
use tracing::info;

/// The revision arguments of the symmetric difference of `baseline` and the branch tip, without the commits below the
/// stack base of a stacked branch (its parent's) and, for a recheck, without the baseline commits up to `since`: the
/// branch side stays the same, the baseline side shrinks to the commits since the last check.
fn symmetric_range(baseline: &str, tip: &str, stack_base: Option<&str>, since: Option<&str>) -> Vec<String> {
  let mut range = vec![format!("{baseline}...{tip}")];
  range.extend(stack_base.map(|base| format!("^{base}")));
  range.extend(since.map(|since| format!("^{since}")));
  range
}

/// The commits of the branch side, by their cherry-mark
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RightSideMarks {
  pub total: u32,
  /// Without an equivalent in the baseline, newest first
  pub orphaned: Vec<String>,
  /// With an equivalent in the baseline
  pub integrated: u32,
}

/// Both sides of the symmetric difference by their cherry-mark
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CherryMarks {
  /// The branch side
  pub right: RightSideMarks,
  /// The newest baseline commit equivalent to a commit of the branch (cherry-pick detection)
  pub integration_commit: Option<UpstreamCommit>,
}

/// Read the branch side, then find its equivalents among baseline commits that change the same paths.
/// Only those candidates need patch ids. Empty commits and paths the lookup format cannot carry use the full scan.
pub fn scan_cherry_marks(git: &GitCommandExecutor, repo: &str, baseline: &str, tip: &str, stack_base: Option<&str>, since: Option<&str>) -> Result<CherryMarks> {
  let range = symmetric_range(baseline, tip, stack_base, since);
  let revs: Vec<&str> = range.iter().map(String::as_str).collect();
  let branch = walk_commits(git, repo, &["--no-merges", "--right-only"], &revs)?;
  let commits: Vec<&str> = branch.iter().map(|commit| commit.id.as_str()).collect();
  let mut upstream = vec![baseline.to_string(), format!("^{tip}")];
  upstream.extend(stack_base.map(|base| format!("^{base}")));
  upstream.extend(since.map(|since| format!("^{since}")));
  let upstream: Vec<&str> = upstream.iter().map(String::as_str).collect();
  let found = patch_equivalents(git, repo, &commits, &upstream)?;
  if !found.unchecked.is_empty() {
    return scan_cherry_marks_in_full(git, repo, tip, &range);
  }
  let newest: BTreeSet<&str> = found.newest_equivalent.iter().map(String::as_str).collect();
  let integration_commit = read_upstream_commits(git, repo, &newest)?.into_values().next();
  let orphaned: Vec<String> = branch
    .iter()
    .filter(|commit| !found.equivalents.contains_key(&commit.id))
    .map(|commit| commit.id.clone())
    .collect();
  let total = u32::try_from(branch.len()).unwrap_or(u32::MAX);
  let integrated = total.saturating_sub(u32::try_from(orphaned.len()).unwrap_or(u32::MAX));
  Ok(CherryMarks {
    right: RightSideMarks { total, orphaned, integrated },
    integration_commit,
  })
}

/// The full cherry-mark scan for commits the path-limited lookup cannot check.
fn scan_cherry_marks_in_full(git: &GitCommandExecutor, repo: &str, tip: &str, range: &[String]) -> Result<CherryMarks> {
  let format = format!("--format=%m%x00%S%x00{UPSTREAM_COMMIT_FORMAT}");
  let mut args = vec!["log", "--no-merges", "--left-right", "--cherry-mark", "--source", &format, "--end-of-options"];
  args.extend(range.iter().map(String::as_str));
  let lines = git.execute_command_lines(&args, repo)?;

  let mut total: u32 = 0;
  let mut orphaned = Vec::new();
  let mut integration_commit = None;
  for line in &lines {
    let mut fields = line.splitn(3, '\0');
    let (Some(mark), Some(source), Some(commit)) = (fields.next(), fields.next(), fields.next()) else {
      continue;
    };
    match mark {
      ">" => {
        total += 1;
        orphaned.extend(commit.split('\0').next().map(str::to_string));
      }
      "=" if source == tip => total += 1,
      // newest first
      "=" if integration_commit.is_none() => integration_commit = parse_upstream_commit(commit),
      _ => {}
    }
  }

  let integrated = total.saturating_sub(u32::try_from(orphaned.len()).unwrap_or(u32::MAX));
  Ok(CherryMarks {
    right: RightSideMarks { total, orphaned, integrated },
    integration_commit,
  })
}

/// The tip of a branch whose branch side is empty: the tip itself is reachable from the baseline (the branch was
/// fast-forwarded or merged in), so it is the baseline commit that brought the branch in
fn tip_commit(git: &GitCommandExecutor, repo: &str, tip: &str) -> Option<UpstreamCommit> {
  oldest_logged_commit(git, repo, &["-1", "--end-of-options", tip])
}

/// Detect integration via rebase/cherry-pick from the marks of one walk (`scan_cherry_marks`); `tip` is the tip of
/// `branch_name`
pub fn detect_rebase_status_with_marks(git: &GitCommandExecutor, repo: &str, branch_name: &str, tip: &str, marks: &CherryMarks) -> Result<BranchIntegrationStatus> {
  let total_right = marks.right.total;
  let orphaned_right = u32::try_from(marks.right.orphaned.len()).unwrap_or(u32::MAX);
  let integrated_right = marks.right.integrated;
  if total_right == 0 || (orphaned_right == 0 && integrated_right > 0) {
    let commit_count = total_right;
    let commit = if integrated_right > 0 {
      marks.integration_commit.clone()
    } else {
      tip_commit(git, repo, tip)
    };
    info!(name = %branch_name, method = "cherry-pick", "Branch fully integrated");
    return Ok(BranchIntegrationStatus::Integrated {
      integrated_at: commit.as_ref().map(|commit| commit.time),
      confidence: IntegrationConfidence::High,
      commit_count,
      commit,
    });
  }

  let total_count = total_right;
  let orphaned_count = orphaned_right;
  let integrated_count = integrated_right;

  if orphaned_count > 0 || total_count > 0 {
    let integrated_at = if integrated_count > 0 {
      marks.integration_commit.as_ref().map(|commit| commit.time)
    } else {
      None
    };
    info!(name = %branch_name, total = total_count, integrated = integrated_count, orphaned = orphaned_count, "Branch partially orphaned - some commits integrated, some not");
    return Ok(BranchIntegrationStatus::NotIntegrated {
      total_commit_count: total_count,
      integrated_count,
      orphaned_count,
      integrated_at,
    });
  }

  // This should never be reached given the logic above
  unreachable!("All cases should be handled by the conditions above")
}

/// Checks a `NotIntegrated` result again, against the baseline commits since `check.baseline` only (an ancestor of
/// `baseline`): a commit still orphaned is one of `check.orphaned` without an equivalent among them. Other commits of
/// the branch side (integrated before, or a parent's once the stack base is gone) are left alone. Returns the status
/// and the commits still orphaned, newest first. `tip` is the tip of `branch_name`. One cherry-mark walk of its own;
/// the rechecks of a detection share one walk instead (`RecheckMatches`, `recheck_rebase_status_with`)
#[expect(clippy::too_many_arguments, reason = "the inputs of one recheck")]
pub fn recheck_rebase_status(
  git: &GitCommandExecutor,
  repo: &str,
  branch_name: &str,
  tip: &str,
  baseline: &str,
  stack_base: Option<&str>,
  previous: &BranchIntegrationStatus,
  check: &Recheck,
) -> Result<(BranchIntegrationStatus, Vec<String>)> {
  let since = Some(check.baseline.as_str());
  let marks = scan_cherry_marks(git, repo, baseline, tip, stack_base, since)?;
  // a commit that left the branch side is reachable from the baseline now (merged): integrated
  let unmatched: HashSet<&str> = marks.right.orphaned.iter().map(String::as_str).collect();
  let orphaned: Vec<String> = check.orphaned.iter().filter(|id| unmatched.contains(id.as_str())).cloned().collect();
  rechecked_status(git, repo, branch_name, tip, previous, orphaned, marks.integration_commit)
}

/// What the one walk of the rechecks against one baseline found of their orphaned commits among the baseline commits
/// since then (`patch_equivalents` of `<baseline> ^<since>`, limited to their paths): the newest baseline commit with
/// the patch of each, and those the baseline has now itself (merged). The rechecks of a detection share it, one walk
/// for all instead of a cherry-mark walk each, whose patch ids of the same new baseline commits cost seconds per branch
/// in a monorepo
#[derive(Debug, Default)]
pub struct RecheckMatches {
  /// By orphaned commit, the newest baseline commit since then with its patch
  equivalents: HashMap<String, UpstreamCommit>,
  /// The orphaned commits the baseline has now
  merged: HashSet<String>,
  /// The orphaned commits the walk could not look for (no path, `PatchEquivalents::unchecked`): their recheck scans
  unchecked: HashSet<String>,
}

impl RecheckMatches {
  /// The matches of `orphaned` among the commits of `baseline` since `since`: the processes of `patch_equivalents`
  /// (at most four), and one `log --no-walk` of the newest equivalents, none without one
  pub fn read(git: &GitCommandExecutor, repo: &str, baseline: &str, since: &str, orphaned: &[&str]) -> Result<Self> {
    let since_exclusion = format!("^{since}");
    let found = patch_equivalents(git, repo, orphaned, &[baseline, &since_exclusion])?;
    // newest first: the first of each is its newest equivalent
    let newest: BTreeSet<&str> = found.equivalents.values().filter_map(|ids| ids.first()).map(String::as_str).collect();
    let commits = read_upstream_commits(git, repo, &newest)?;
    let equivalents = found
      .equivalents
      .iter()
      .filter_map(|(commit, ids)| Some((commit.clone(), commits.get(ids.first()?.as_str())?.clone())))
      .collect();
    Ok(Self {
      equivalents,
      merged: found.in_range,
      unchecked: found.unchecked,
    })
  }

  /// The walk looked for every orphaned commit of `check`
  pub fn covers(&self, check: &Recheck) -> bool {
    check.orphaned.iter().all(|commit| !self.unchecked.contains(commit))
  }
}

/// The `UpstreamCommit` of each of `ids`: one `log --no-walk`, none without ids
fn read_upstream_commits(git: &GitCommandExecutor, repo: &str, ids: &BTreeSet<&str>) -> Result<HashMap<String, UpstreamCommit>> {
  if ids.is_empty() {
    return Ok(HashMap::new());
  }
  let format = format!("--format={UPSTREAM_COMMIT_FORMAT}");
  let mut args = vec!["log", "--no-walk", format.as_str(), "--end-of-options"];
  args.extend(ids.iter().copied());
  args.push("--");
  let lines = git.execute_command_lines(&args, repo)?;
  Ok(
    lines
      .iter()
      .filter_map(|line| parse_upstream_commit(line))
      .map(|commit| (commit.id.clone(), commit))
      .collect(),
  )
}

/// `recheck_rebase_status` from the matches of the shared walk (`RecheckMatches::covers` holds for `check`): a commit
/// still orphaned is one of `check.orphaned` that neither has an equivalent nor is merged; the integration commit, when
/// one more commit is integrated, the newest equivalent of an orphaned commit, else the tip once none is left
pub fn recheck_rebase_status_with(
  git: &GitCommandExecutor,
  repo: &str,
  branch_name: &str,
  tip: &str,
  previous: &BranchIntegrationStatus,
  check: &Recheck,
  matches: &RecheckMatches,
) -> Result<(BranchIntegrationStatus, Vec<String>)> {
  let orphaned: Vec<String> = check
    .orphaned
    .iter()
    .filter(|id| !matches.merged.contains(*id) && !matches.equivalents.contains_key(*id))
    .cloned()
    .collect();
  let integration_commit = check.orphaned.iter().filter_map(|id| matches.equivalents.get(id)).max_by_key(|commit| commit.time).cloned();
  rechecked_status(git, repo, branch_name, tip, previous, orphaned, integration_commit)
}

/// The status of a recheck of the `NotIntegrated` result `previous` whose commits still orphaned are `orphaned`;
/// `integration_commit` is the newest baseline commit since the last check equivalent to a commit of the branch
fn rechecked_status(
  git: &GitCommandExecutor,
  repo: &str,
  branch_name: &str,
  tip: &str,
  previous: &BranchIntegrationStatus,
  orphaned: Vec<String>,
  integration_commit: Option<UpstreamCommit>,
) -> Result<(BranchIntegrationStatus, Vec<String>)> {
  let (previous_total, previous_orphaned, previous_integrated_at) = match previous {
    BranchIntegrationStatus::NotIntegrated {
      total_commit_count,
      orphaned_count,
      integrated_at,
      ..
    } => (*total_commit_count, *orphaned_count, *integrated_at),
    _ => return Err(anyhow::anyhow!("only a NotIntegrated result is rechecked")),
  };
  let orphaned_count = u32::try_from(orphaned.len()).unwrap_or(u32::MAX);
  let total = previous_total.max(orphaned_count);
  let newly_integrated = orphaned_count < previous_orphaned;
  // the newest equivalent since the last check; without one, the commits left the branch side: the tip is in the baseline
  let commit = if newly_integrated {
    integration_commit.or_else(|| orphaned.is_empty().then(|| tip_commit(git, repo, tip)).flatten())
  } else {
    None
  };

  if orphaned.is_empty() {
    info!(name = %branch_name, method = "cherry-pick", "Branch fully integrated since the last check");
    let status = BranchIntegrationStatus::Integrated {
      integrated_at: commit.as_ref().map(|commit| commit.time).or(previous_integrated_at),
      confidence: IntegrationConfidence::High,
      commit_count: total,
      commit,
    };
    return Ok((status, orphaned));
  }

  let integrated_at = match (previous_integrated_at, commit.map(|commit| commit.time)) {
    (Some(before), Some(now)) => Some(before.max(now)),
    (before, now) => before.or(now),
  };
  info!(name = %branch_name, total, orphaned = orphaned_count, "Branch still partially orphaned since the last check");
  let status = BranchIntegrationStatus::NotIntegrated {
    total_commit_count: total,
    integrated_count: total - orphaned_count,
    orphaned_count,
    integrated_at,
  };
  Ok((status, orphaned))
}

#[cfg(test)]
#[path = "rebase_test.rs"]
mod rebase_test;
