//! Isolated commit series (`brd lease park`, `brd series list|drop|archive|import`): parks commits from a leased
//! worktree into `refs/branch-deck/series/<name>` without touching the shared checkout, enforcing clean worktree,
//! `ahead > 0` relative to baseline, `pick_requires_check`, and `[commit] check`.

use crate::check_record::{TreeCheck, check_tree};
use crate::lease::{Pool, Slot, lease_rules_dir, ready_slot_at, record_series};
use crate::lease_clean::read_pick_check;
use anyhow::{Result, bail};
use commit_rules::{Severity, load_rules, read_commit_check};
use git_executor::git_command_executor::GitCommandExecutor;
use git_ops::commit_list::read_messages_and_paths;
use git_ops::copy_commit::virtual_message_of;
use git_ops::lease_slot::{SlotDaemon, lease_config, slot_changes};
use git_ops::revs::{RepositoryDirs, is_ancestor, is_object_id, merge_base, read_head, ref_exists, resolve_commit};
use git_ops::rewrite_guard::find_operation_in_progress;
use git_ops::series::{
  ArchivedSeries, DroppedMaterializedRef, DroppedSeries, ListedSeries, MaterializeOutcome, MaterializeSeriesInput, ParkedSeries, SeriesError, archive_series, commits_in_range,
  drop_materialized_ref, drop_series, import_series, linear_unlanded_commits, list_series, materialize_series, next_series_rev, park_series, read_series_refs, series_history_ref,
  series_ref, validate_candidate_ref, validate_series_name,
};
use git_ops::update_resolve::session_ref;
use history_rewrite::baseline::detect_baseline_branch;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::Duration;
use sync_utils::commit_subject::stripped_subject;
use sync_utils::timestamp::{format_utc_timestamp, unix_now, utc_today};

/// Severity of a commit message rule violation on a parked series
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeriesMessageSeverity {
  Warning,
  Strict,
}

/// A commit in a parked series whose message the repository commit rules reject
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeriesMessageVerdict {
  pub commit: String,
  pub subject: String,
  pub severity: SeriesMessageSeverity,
}

/// Structured refusals of `brd lease park` and `brd series`
#[derive(Debug, thiserror::Error)]
pub enum SeriesRefusal {
  #[error("{0}")]
  InvalidName(String),
  #[error("{0}")]
  InvalidCandidateRef(String),
  #[error("No active series named {name:?}: `brd series list` lists the active series")]
  UnknownSeries { name: String },
  #[error("{path} is no leased worktree of the pool: run `brd lease park` in your lease")]
  NoLease { path: String },
  #[error("A resolve session is open in {path}: finish it with `brd update --continue` or close it with `brd update --abort` before parking")]
  ResolveInProgress { path: String },
  #[error("Cannot park while {operation} is in progress in {path}")]
  OperationInProgress { path: String, operation: String },
  #[error("The worktree {path} has uncommitted changes; commit or clean them before parking")]
  DirtyWorktree { path: String, paths: Vec<String> },
  #[error("{reason}")]
  NotAheadOfBaseline { reason: String },
  #[error("Cannot resolve base revision {spec:?}")]
  InvalidBase { spec: String },
  #[error("Cannot resolve commit revision {spec:?}")]
  InvalidRevision { spec: String },
  #[error("Invalid series revision {rev}: must be >= 1")]
  InvalidRev { rev: u32 },
  #[error("{0}")]
  RevConflict(String),
  #[error("{message}")]
  InvalidConfig { message: String },
  #[error("No green build or test recorded the tree of {path}")]
  UncheckedTree { path: String, check: Box<TreeCheck> },
  #[error("The commit rules of the repository reject one or more commit messages")]
  MessageFormat {
    verdicts: Vec<SeriesMessageVerdict>,
    hint: Option<String>,
    documentation: Option<String>,
  },
}

/// Parameters for [`lease_park_core`]
pub struct LeaseParkParams<'a> {
  pub workspace: &'a RepositoryDirs,
  pub name: &'a str,
  pub dry_run: bool,
  pub allow_unchecked: Option<&'a str>,
  pub allow_message_format: Option<&'a str>,
  /// The wait for the pool lock, to record the series in the slot
  pub lock_timeout: Duration,
}

/// Result of [`lease_park_core`]
#[derive(Debug, Clone)]
pub struct LeaseParked {
  pub slot: Slot,
  pub parked: ParkedSeries,
  pub ahead: u32,
  pub dry_run: bool,
  pub messages: Vec<SeriesMessageVerdict>,
  pub message_check_skipped: Option<String>,
}

/// Result of [`series_list_core`]
#[derive(Debug, Clone)]
pub struct SeriesListResult {
  pub base: String,
  pub base_sha: String,
  pub series: Vec<ListedSeries>,
}

/// Parameters for [`series_import_core`]
pub struct SeriesImportParams<'a> {
  pub repo_path: &'a str,
  pub name: &'a str,
  pub rev_spec: &'a str,
  pub rev: Option<u32>,
  pub base: Option<&'a str>,
}

/// Parameters for [`series_materialize_core`]
pub struct SeriesMaterializeParams<'a> {
  pub repo_path: &'a str,
  pub base: Option<&'a str>,
  pub candidate_ref: &'a str,
  pub series: &'a [String],
  pub strip_branch_prefix: bool,
}

/// Validate `name`, mapping [`SeriesError::InvalidName`] into [`SeriesRefusal::InvalidName`]
fn ensure_valid_name(name: &str) -> Result<()> {
  validate_series_name(name).map_err(|error| {
    if let Some(SeriesError::InvalidName(_)) = error.downcast_ref::<SeriesError>() {
      SeriesRefusal::InvalidName(error.to_string()).into()
    } else {
      error
    }
  })
}

/// Park commits from the current leased worktree into `refs/branch-deck/series/<name>`
///
/// Enforces: active ready lease, no resolve/git operation in progress, clean worktree, `ahead > 0` relative to
/// baseline, `pick_requires_check` (unless `allow_unchecked`), and `[commit] check` (unless `allow_message_format`).
///
/// # Errors
/// [`SeriesRefusal`], [`git_ops::commit_writer::NoIdentity`], or a git error
pub fn lease_park_core(git_executor: &GitCommandExecutor, params: &LeaseParkParams<'_>) -> Result<LeaseParked> {
  ensure_valid_name(params.name)?;
  let top_level = &params.workspace.top_level;
  let slot = ready_slot_at(Path::new(&params.workspace.git_common_dir), top_level)?.ok_or_else(|| SeriesRefusal::NoLease { path: top_level.clone() })?;
  let lease = slot.lease.as_ref().ok_or_else(|| SeriesRefusal::NoLease { path: top_level.clone() })?;

  if ref_exists(git_executor, top_level, &session_ref(&slot.name)) {
    bail!(SeriesRefusal::ResolveInProgress { path: top_level.clone() });
  }
  if let Some(operation) = find_operation_in_progress(git_executor, top_level)? {
    bail!(SeriesRefusal::OperationInProgress {
      path: top_level.clone(),
      operation: operation.to_string(),
    });
  }

  let config = lease_config(git_executor, top_level)?;
  let changes = slot_changes(git_executor, top_level, config.untracked, SlotDaemon::Repository)?;
  if !changes.is_empty() {
    bail!(SeriesRefusal::DirtyWorktree {
      path: top_level.clone(),
      paths: changes,
    });
  }

  let Some((head_sha, _)) = read_head(git_executor, top_level)? else {
    bail!(SeriesRefusal::NotAheadOfBaseline {
      reason: "HEAD has no commits yet (ahead == 0)".to_string(),
    });
  };

  let (base_sha, commits) = resolve_park_range(git_executor, top_level, &lease.source_head, lease.source_branch.as_deref(), &head_sha)?;
  let ahead = u32::try_from(commits.len()).unwrap_or(u32::MAX);

  let rules_dir = lease_rules_dir(lease, top_level);
  let pick_settings = read_pick_check(rules_dir).map_err(|error| SeriesRefusal::InvalidConfig { message: format!("{error:#}") })?;
  let gated = !params.dry_run && params.allow_unchecked.is_none() && pick_settings.required;
  if gated {
    let carry_base = pick_settings.carries_over.then(|| base_sha.clone());
    let tree_check = check_tree(git_executor, top_level, || Ok(carry_base))?;
    if !tree_check.state.passes() {
      bail!(SeriesRefusal::UncheckedTree {
        path: top_level.clone(),
        check: Box::new(tree_check),
      });
    }
  }

  let (messages, message_check_skipped) = check_commit_messages(git_executor, top_level, rules_dir, &commits, params.dry_run, params.allow_message_format.is_some())?;

  let updated_at = format_utc_timestamp(unix_now());
  let parked = if params.dry_run {
    let (rev, existing) = next_series_rev(git_executor, top_level, params.name)?;
    let (previous_rev, previous_commit_sha, history_ref) = match existing {
      Some(old) => {
        let hist = (!old.history.iter().any(|item| item.rev == old.rev)).then(|| series_history_ref(params.name, old.rev));
        (Some(old.rev), Some(old.commit_sha), hist)
      }
      None => (None, None, None),
    };
    ParkedSeries {
      name: params.name.to_string(),
      git_ref: series_ref(params.name),
      rev,
      commit_sha: head_sha,
      base_sha,
      updated_at,
      previous_rev,
      previous_commit_sha,
      history_ref,
    }
  } else {
    let parked = park_series(git_executor, top_level, params.name, &head_sha, &base_sha, &updated_at)?;
    // the next round of the series takes the slot back, warm (`slot_choice`)
    record_series(
      &Pool::new(Path::new(&params.workspace.git_common_dir)),
      params.lock_timeout,
      (&slot.path, &lease.id),
      params.name,
    );
    parked
  };

  Ok(LeaseParked {
    slot,
    parked,
    ahead,
    dry_run: params.dry_run,
    messages,
    message_check_skipped,
  })
}

/// Determine `(base_sha, commits_ahead)` for `head_sha` in a leased worktree, refusing when `ahead == 0` relative to
/// the lease's `source_head`, its `source_branch`, or the repository baseline
fn resolve_park_range(
  git_executor: &GitCommandExecutor,
  top_level: &str,
  lease_source_head: &str,
  lease_source_branch: Option<&str>,
  head_sha: &str,
) -> Result<(String, Vec<String>)> {
  let source_head = if is_object_id(lease_source_head) {
    resolve_commit(git_executor, top_level, lease_source_head)?
  } else {
    None
  };
  if let Some(src) = source_head.as_deref()
    && commits_in_range(git_executor, top_level, src, head_sha)?.is_empty()
  {
    bail!(SeriesRefusal::NotAheadOfBaseline {
      reason: format!("HEAD has no commits ahead of lease baseline {src} (ahead == 0)"),
    });
  }

  let mut live_baselines: Vec<(String, String)> = Vec::new();
  if let Ok(name) = detect_baseline_branch(git_executor, top_level)
    && let Some(oid) = resolve_commit(git_executor, top_level, &name)?
  {
    live_baselines.push((name, oid));
  }
  if let Some(branch) = lease_source_branch {
    let full_ref = format!("refs/heads/{branch}");
    if let Some(oid) = resolve_commit(git_executor, top_level, &full_ref)?
      && !live_baselines.iter().any(|(_, existing)| existing == &oid)
    {
      live_baselines.push((branch.to_string(), oid));
    }
  }

  for (baseline_name, baseline_oid) in &live_baselines {
    if is_ancestor(git_executor, top_level, head_sha, baseline_oid)? {
      bail!(SeriesRefusal::NotAheadOfBaseline {
        reason: format!("HEAD is already an ancestor of baseline {baseline_name} (ahead == 0)"),
      });
    }
  }

  // Pick the most recent merge-base between `head_sha` and {source_head, baseline, source_branch} so rebasing onto
  // a newer baseline commit M2 (even after baseline moves further to M3) yields base_sha = M2.
  let mut candidates: Vec<&str> = Vec::with_capacity(1 + live_baselines.len());
  if let Some(src) = source_head.as_deref() {
    candidates.push(src);
  }
  for (_, oid) in &live_baselines {
    if !candidates.contains(&oid.as_str()) {
      candidates.push(oid.as_str());
    }
  }

  let mut best_mb: Option<String> = None;
  for candidate in &candidates {
    if let Some(mb) = merge_base(git_executor, top_level, candidate, head_sha)? {
      match &best_mb {
        None => best_mb = Some(mb),
        Some(current) if current != &mb && is_ancestor(git_executor, top_level, current, &mb)? => {
          best_mb = Some(mb);
        }
        Some(_) => {}
      }
    }
  }

  let base_sha = match best_mb {
    Some(mb) => mb,
    None => match candidates.first() {
      Some(first) => (*first).to_string(),
      None => bail!(SeriesRefusal::NotAheadOfBaseline {
        reason: "Cannot determine lease baseline to verify ahead > 0".to_string(),
      }),
    },
  };

  let commits = commits_in_range(git_executor, top_level, &base_sha, head_sha)?;
  if commits.is_empty() {
    bail!(SeriesRefusal::NotAheadOfBaseline {
      reason: format!("HEAD has no commits ahead of baseline {base_sha} (ahead == 0)"),
    });
  }
  Ok((base_sha, commits))
}

fn check_commit_messages(
  git_executor: &GitCommandExecutor,
  top_level: &str,
  rules_dir: &Path,
  commits: &[String],
  dry_run: bool,
  allow_message_format: bool,
) -> Result<(Vec<SeriesMessageVerdict>, Option<String>)> {
  let Some(commit_check) = read_commit_check(rules_dir).map_err(|error| SeriesRefusal::InvalidConfig { message: format!("{error:#}") })? else {
    return Ok((Vec::new(), None));
  };
  let rules = match load_rules(rules_dir, &commit_check) {
    Ok(rules) => rules,
    Err(skipped) => return Ok((Vec::new(), Some(skipped))),
  };
  let ids: Vec<&str> = commits.iter().map(String::as_str).collect();
  let read = read_messages_and_paths(git_executor, top_level, &ids)?;
  let verdicts: Vec<SeriesMessageVerdict> = read
    .iter()
    .filter_map(|commit| {
      let subject = commit.message.lines().next().unwrap_or_default();
      let message = virtual_message_of(&stripped_subject(subject), &commit.message);
      let severity = match rules.check(&message, &commit.paths)? {
        Severity::Strict => SeriesMessageSeverity::Strict,
        Severity::Warning => SeriesMessageSeverity::Warning,
        Severity::Ignore => return None,
      };
      Some(SeriesMessageVerdict {
        commit: commit.id.clone(),
        subject: subject.to_string(),
        severity,
      })
    })
    .collect();
  if !dry_run && !allow_message_format && verdicts.iter().any(|verdict| verdict.severity == SeriesMessageSeverity::Strict) {
    bail!(SeriesRefusal::MessageFormat {
      verdicts,
      hint: rules.hint,
      documentation: rules.documentation,
    });
  }
  Ok((verdicts, None))
}

/// List all active series classified against `base` (or the repository baseline when `base` is `None`)
///
/// # Errors
/// [`SeriesRefusal::InvalidBase`], [`history_rewrite::baseline::NoBaseline`], or a git error
pub fn series_list_core(git_executor: &GitCommandExecutor, repo_path: &str, base: Option<&str>) -> Result<SeriesListResult> {
  let (base_name, base_sha) = if let Some(spec) = base {
    let sha = resolve_commit(git_executor, repo_path, spec)?.ok_or_else(|| SeriesRefusal::InvalidBase { spec: spec.to_string() })?;
    (spec.to_string(), sha)
  } else {
    let name = detect_baseline_branch(git_executor, repo_path)?;
    let sha = resolve_commit(git_executor, repo_path, &name)?.ok_or_else(|| SeriesRefusal::InvalidBase { spec: name.clone() })?;
    (name, sha)
  };
  let series = list_series(git_executor, repo_path, &base_sha)?;
  Ok(SeriesListResult {
    base: base_name,
    base_sha,
    series,
  })
}

/// Drop an active series and its history refs
///
/// # Errors
/// [`SeriesRefusal::InvalidName`], [`SeriesRefusal::UnknownSeries`], or a git error
pub fn series_drop_core(git_executor: &GitCommandExecutor, repo_path: &str, name: &str) -> Result<DroppedSeries> {
  ensure_valid_name(name)?;
  drop_series(git_executor, repo_path, name).map_err(map_series_error)
}

/// Archive an active series under `refs/branch-deck/archive/<YYYY-MM>/<name>` and drop its active + history refs
///
/// # Errors
/// [`SeriesRefusal::InvalidName`], [`SeriesRefusal::UnknownSeries`], or a git error
pub fn series_archive_core(git_executor: &GitCommandExecutor, repo_path: &str, name: &str) -> Result<ArchivedSeries> {
  ensure_valid_name(name)?;
  let today = utc_today();
  let year_month = today.get(..7).unwrap_or("1970-01");
  archive_series(git_executor, repo_path, name, year_month).map_err(map_series_error)
}

/// Import an existing commit/tag/ref into `refs/branch-deck/series/<name>`
///
/// # Errors
/// [`SeriesRefusal`] or a git error
pub fn series_import_core(git_executor: &GitCommandExecutor, params: &SeriesImportParams<'_>) -> Result<ParkedSeries> {
  ensure_valid_name(params.name)?;
  if params.rev == Some(0) {
    bail!(SeriesRefusal::InvalidRev { rev: 0 });
  }
  let commit_sha = resolve_commit(git_executor, params.repo_path, params.rev_spec)?.ok_or_else(|| SeriesRefusal::InvalidRevision {
    spec: params.rev_spec.to_string(),
  })?;
  let base_sha = if let Some(spec) = params.base {
    let base_oid = resolve_commit(git_executor, params.repo_path, spec)?.ok_or_else(|| SeriesRefusal::InvalidBase { spec: spec.to_string() })?;
    merge_base(git_executor, params.repo_path, &base_oid, &commit_sha)?.unwrap_or(base_oid)
  } else if let Some(baseline_oid) = detect_baseline_branch(git_executor, params.repo_path)
    .ok()
    .and_then(|name| resolve_commit(git_executor, params.repo_path, &name).ok().flatten())
  {
    merge_base(git_executor, params.repo_path, &baseline_oid, &commit_sha)?.unwrap_or(baseline_oid)
  } else {
    resolve_commit(git_executor, params.repo_path, &format!("{commit_sha}^"))?.unwrap_or_default()
  };
  let updated_at = format_utc_timestamp(unix_now());
  import_series(git_executor, params.repo_path, params.name, &commit_sha, &base_sha, params.rev, &updated_at).map_err(map_series_error)
}

/// Linearly materialize `params.series` (active series names, commit SHAs, or `<from>..<to>` ranges) onto
/// `params.base` (or repository baseline) in memory and pin the resulting commit to `params.candidate_ref` under
/// `refs/branch-deck/queue-candidates/`.
///
/// # Errors
/// [`SeriesRefusal`] or a git error
pub fn series_materialize_core(git_executor: &GitCommandExecutor, params: &SeriesMaterializeParams<'_>) -> Result<MaterializeOutcome> {
  validate_candidate_ref(params.candidate_ref).map_err(map_series_error)?;

  let base_sha = if let Some(spec) = params.base {
    resolve_commit(git_executor, params.repo_path, spec)?.ok_or_else(|| SeriesRefusal::InvalidBase { spec: spec.to_string() })?
  } else {
    let name = detect_baseline_branch(git_executor, params.repo_path)?;
    resolve_commit(git_executor, params.repo_path, &name)?.ok_or(SeriesRefusal::InvalidBase { spec: name })?
  };

  let needs_active_series = params.series.iter().any(|spec| !spec.contains("..") && !is_object_id(spec));
  let active_series: HashMap<String, String> = if needs_active_series {
    read_series_refs(git_executor, params.repo_path)?
      .into_iter()
      .map(|entry| (entry.name, entry.commit_sha))
      .collect()
  } else {
    HashMap::new()
  };

  let mut inputs = Vec::with_capacity(params.series.len());
  let mut seen_commits: HashSet<String> = HashSet::new();

  for spec in params.series {
    let (tip_sha, exclude_sha) = if let Some((left, right)) = spec.split_once("...").or_else(|| spec.split_once("..")) {
      if left.is_empty() || right.is_empty() {
        bail!(SeriesRefusal::InvalidRevision { spec: spec.clone() });
      }
      let from_sha = resolve_commit(git_executor, params.repo_path, left)?.ok_or_else(|| SeriesRefusal::InvalidRevision { spec: spec.clone() })?;
      let to_sha = resolve_commit(git_executor, params.repo_path, right)?.ok_or_else(|| SeriesRefusal::InvalidRevision { spec: spec.clone() })?;
      (to_sha, Some(from_sha))
    } else if let Some(commit_sha) = active_series.get(spec) {
      (commit_sha.clone(), None)
    } else {
      let sha = resolve_commit(git_executor, params.repo_path, spec)?.ok_or_else(|| SeriesRefusal::InvalidRevision { spec: spec.clone() })?;
      (sha, None)
    };

    let raw_commits = linear_unlanded_commits(git_executor, params.repo_path, &base_sha, &tip_sha, exclude_sha.as_deref())?;
    let commits: Vec<String> = raw_commits.into_iter().filter(|sha| seen_commits.insert(sha.clone())).collect();
    inputs.push(MaterializeSeriesInput { label: spec.clone(), commits });
  }

  materialize_series(git_executor, params.repo_path, &base_sha, params.candidate_ref, &inputs, params.strip_branch_prefix).map_err(map_series_error)
}

/// Idempotently delete a materialized candidate ref under `refs/branch-deck/queue-candidates/`
///
/// # Errors
/// [`SeriesRefusal::InvalidCandidateRef`] or a git error
pub fn series_materialize_drop_core(git_executor: &GitCommandExecutor, repo_path: &str, candidate_ref: &str) -> Result<DroppedMaterializedRef> {
  drop_materialized_ref(git_executor, repo_path, candidate_ref).map_err(map_series_error)
}

fn map_series_error(error: anyhow::Error) -> anyhow::Error {
  match error.downcast_ref::<SeriesError>() {
    Some(SeriesError::InvalidName(_)) => SeriesRefusal::InvalidName(error.to_string()).into(),
    Some(SeriesError::InvalidCandidateRef(_)) => SeriesRefusal::InvalidCandidateRef(error.to_string()).into(),
    Some(SeriesError::UnknownSeries(name)) => SeriesRefusal::UnknownSeries { name: name.clone() }.into(),
    Some(SeriesError::InvalidRevision { .. }) => SeriesRefusal::RevConflict(error.to_string()).into(),
    None => error,
  }
}
