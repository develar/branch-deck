//! `brd lease park` and `brd series list|drop|archive|import`: isolated commit series under
//! `refs/branch-deck/series/<name>`, with revision history in `refs/branch-deck/series-history/<name>/<rev>` and
//! archives in `refs/branch-deck/archive/<YYYY-MM>/<name>`.

use crate::lease_command::{LeaseContext, LeaseReturnArgs, LeaseReturnOutput, lease_return};
use bd_core::bd_command::{CLI_NAME, in_worktree, shell_word};
use bd_core::error::{CliError, ErrorBody, MessageFormatOutput, MessageSeverity, MessageVerdictOutput};
use bd_core::output::SchemaVersion;
use bd_core::text_input::{message_reason_text, reason_text};
use domain_types::error::ErrorCode;
use git_ops::revs::short_id;
use git_ops::series::{MaterializeOutcome, SeriesLanded};
use lease_pool::check_record::{TreeCheck, newest_repository_record};
use lease_pool::series::{
  LeaseParkParams, SeriesImportParams, SeriesMaterializeParams, SeriesMessageSeverity, SeriesMessageVerdict, SeriesRefusal, lease_park_core, series_archive_core, series_drop_core,
  series_import_core, series_list_core, series_materialize_core, series_materialize_drop_core,
};
use schemars::JsonSchema;
use serde::Serialize;
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use sync_utils::list_cut::kept;

/// `brd series --help` (`after_long_help`)
pub const SERIES_HELP: &str = "\
Subcommands:
  `brd series list` [--base <ref>]           List active series under `refs/branch-deck/series/*` with ahead/behind and landed status (`\"ancestor\"`, `\"patch_equivalent\"`, or `false`). Read only.
  `brd series drop <name>`                   Atomically delete `refs/branch-deck/series/<name>` and its `series-history/<name>/*` refs.
  `brd series archive <name>`                Atomically record `refs/branch-deck/archive/<YYYY-MM>/<name>` and delete active + history refs.
  `brd series import <name> <rev-spec>`      Import an existing commit/tag/ref into `refs/branch-deck/series/<name>` (`--rev <n>`, `--base <ref>`).
  `brd series materialize` --ref <ref> [--base <ref>] [--strip-branch-prefix] [--no-hooks] <series>...
                                             Replay ordered series/SHAs linearly in memory onto `--base` and pin `refs/branch-deck/queue-candidates/...` (exit 1 on conflict).
  `brd series materialize` --drop-ref <ref>  Idempotently delete a candidate ref under `refs/branch-deck/queue-candidates/`.

Parking from a lease:
  `brd lease park <name>` [--return] [--stop-own] [--dry-run] [--allow-unchecked <reason>] [--allow-message-format <reason>]
  Refuses dirty worktrees (`dirty_worktree`), `ahead == 0` relative to baseline (`not_ahead_of_baseline`), unchecked trees (`unchecked_tree`), and rejected commit messages (`message_format`).";

#[derive(Debug, clap::Args)]
pub struct SeriesArgs {
  #[command(subcommand)]
  pub command: SeriesCommand,
}

#[derive(Debug, clap::Subcommand)]
pub enum SeriesCommand {
  /// List active isolated series under `refs/branch-deck/series/*` against a base ref. Read only
  List(SeriesListArgs),
  /// Delete an active series and all of its `series-history/<name>/*` refs
  Drop(SeriesDropArgs),
  /// Archive an active series to `refs/branch-deck/archive/<YYYY-MM>/<name>` and delete its active and history refs
  Archive(SeriesArchiveArgs),
  /// Import an existing commit, tag, or ref into `refs/branch-deck/series/<name>`
  Import(SeriesImportArgs),
  /// Linearly materialize series/SHAs in memory into `refs/branch-deck/queue-candidates/*`, or delete one with `--drop-ref`
  Materialize(SeriesMaterializeArgs),
}

#[derive(Debug, Default, clap::Args)]
pub struct SeriesListArgs {
  /// Base ref or commit to compare each active series against (default: repository baseline)
  #[arg(long, value_name = "REF")]
  pub base: Option<String>,
}

#[derive(Debug, clap::Args)]
pub struct SeriesDropArgs {
  /// Name of the active series under `refs/branch-deck/series/<name>`
  #[arg(value_name = "NAME")]
  pub name: String,
}

#[derive(Debug, clap::Args)]
pub struct SeriesArchiveArgs {
  /// Name of the active series under `refs/branch-deck/series/<name>`
  #[arg(value_name = "NAME")]
  pub name: String,
}

#[derive(Debug, clap::Args)]
pub struct SeriesImportArgs {
  /// Name of the series to create or update under `refs/branch-deck/series/<name>`
  #[arg(value_name = "NAME")]
  pub name: String,
  /// Commit, tag, or ref to import (peeled to a commit)
  #[arg(value_name = "REV")]
  pub rev_spec: String,
  /// Explicit revision number (>= 1); default: next revision (1 for new, previous + 1 for existing)
  #[arg(long, value_name = "N")]
  pub rev: Option<u32>,
  /// Base ref or commit for computing `Brd-Base` via merge-base (default: repository baseline)
  #[arg(long, value_name = "REF")]
  pub base: Option<String>,
}

#[derive(Debug, Default, clap::Args)]
pub struct SeriesMaterializeArgs {
  /// Base ref or commit to materialize onto (default: repository baseline)
  #[arg(long, value_name = "REF", conflicts_with = "drop_ref")]
  pub base: Option<String>,
  /// Target candidate ref under `refs/branch-deck/queue-candidates/`
  #[arg(long = "ref", value_name = "REF", required_unless_present = "drop_ref", conflicts_with = "drop_ref")]
  pub target_ref: Option<String>,
  /// Strip leading `(<branch>) ` prefix from replayed commit subjects
  #[arg(long, conflicts_with = "drop_ref")]
  pub strip_branch_prefix: bool,
  /// Accepted for CLI compatibility: in-memory replay via `CommitChain` never invokes git hooks
  #[arg(long, conflicts_with = "drop_ref")]
  pub no_hooks: bool,
  /// Idempotently delete a candidate ref under `refs/branch-deck/queue-candidates/`
  #[arg(long, value_name = "REF")]
  pub drop_ref: Option<String>,
  /// Ordered active series names, commit SHAs, or `<from>..<to>` rev ranges to replay onto `--base`
  #[arg(value_name = "SERIES", conflicts_with = "drop_ref")]
  pub series: Vec<String>,
}

#[derive(Debug, Default, clap::Args)]
pub struct LeaseParkArgs {
  /// Name of the isolated series under `refs/branch-deck/series/<name>`
  #[arg(value_name = "NAME")]
  pub name: String,
  /// Return the lease once the series is parked, in the same call
  #[arg(long = "return", conflicts_with = "dry_run")]
  pub return_lease: bool,
  /// With --return: `brd lease return --stop-own`, which ends the commands of your own session in the lease
  #[arg(long, requires = "return_lease")]
  pub stop_own: bool,
  /// Print what the park would write without creating objects, updating refs, or returning the lease
  #[arg(long)]
  pub dry_run: bool,
  /// Park a tree that no green build or test recorded, where `.branchdeck.toml` sets `pick_requires_check`: say why
  #[arg(long, value_name = "REASON", value_parser = reason_text)]
  pub allow_unchecked: Option<String>,
  /// Park commits whose message `[commit] check` of `.branchdeck.toml` rejects as STRICT: say why
  #[arg(long, value_name = "REASON", value_parser = message_reason_text)]
  pub allow_message_format: Option<String>,
}

/// `brd lease park`
#[derive(Debug, Serialize, JsonSchema)]
pub struct LeaseParkOutput {
  pub schema: SchemaVersion,
  pub repository: String,
  pub name: String,
  #[serde(rename = "ref")]
  pub git_ref: String,
  pub rev: u32,
  pub commit_sha: String,
  pub base_sha: String,
  pub ahead: u32,
  pub updated_at: String,
  pub dry_run: bool,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub previous_rev: Option<u32>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub previous_commit_sha: Option<String>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub history_ref: Option<String>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub unchecked: Option<String>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub message_format_allowed: Option<String>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub message_check_skipped: Option<String>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub messages: Vec<MessageVerdictOutput>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub returned: Option<LeaseReturnOutput>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub return_refused: Option<ErrorBody>,
}

impl LeaseParkOutput {
  /// 0 when parked (and returned if `--return` was passed), or the exit code of `return_refused`
  #[must_use]
  pub const fn exit_code(&self) -> i32 {
    match &self.return_refused {
      Some(refused) => refused.code.exit_code(),
      None => 0,
    }
  }
}

/// `brd series list`
#[derive(Debug, Serialize, JsonSchema)]
pub struct SeriesListOutput {
  pub schema: SchemaVersion,
  pub repository: String,
  pub base: String,
  pub base_sha: String,
  pub series: Vec<SeriesItemOutput>,
}

/// One active series in `brd series list`
#[derive(Debug, Serialize, JsonSchema)]
pub struct SeriesItemOutput {
  pub name: String,
  #[serde(rename = "ref")]
  pub git_ref: String,
  pub commit_sha: String,
  pub rev: u32,
  pub base_sha: String,
  pub ahead: u32,
  pub behind: u32,
  pub landed: SeriesLanded,
  pub subject: String,
  pub updated_at: String,
  pub history_revs: Vec<u32>,
}

/// `brd series drop`
#[derive(Debug, Serialize, JsonSchema)]
pub struct SeriesDropOutput {
  pub schema: SchemaVersion,
  pub repository: String,
  pub name: String,
  #[serde(rename = "ref")]
  pub git_ref: String,
  pub commit_sha: String,
  pub rev: u32,
  pub dropped_history_revs: Vec<u32>,
}

/// `brd series archive`
#[derive(Debug, Serialize, JsonSchema)]
pub struct SeriesArchiveOutput {
  pub schema: SchemaVersion,
  pub repository: String,
  pub name: String,
  #[serde(rename = "ref")]
  pub git_ref: String,
  pub archive_ref: String,
  pub commit_sha: String,
  pub rev: u32,
  pub dropped_history_revs: Vec<u32>,
}

/// `brd series import`
#[derive(Debug, Serialize, JsonSchema)]
pub struct SeriesImportOutput {
  pub schema: SchemaVersion,
  pub repository: String,
  pub name: String,
  #[serde(rename = "ref")]
  pub git_ref: String,
  pub commit_sha: String,
  pub rev: u32,
  pub base_sha: String,
  pub updated_at: String,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub previous_rev: Option<u32>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub history_ref: Option<String>,
}

/// Status of `brd series materialize`
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SeriesMaterializeStatus {
  Ok,
  Conflict,
}

/// `brd series materialize --ref <ref> ...`
#[derive(Debug, Serialize, JsonSchema)]
pub struct SeriesMaterializeOutput {
  pub schema: SchemaVersion,
  pub repository: String,
  pub status: SeriesMaterializeStatus,
  pub base_sha: String,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub candidate_sha: Option<String>,
  pub candidate_ref: String,
  pub applied_series: Vec<String>,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub failed_series: Option<String>,
  pub conflicts: Vec<String>,
}

/// `brd series materialize --drop-ref <ref>`
#[derive(Debug, Serialize, JsonSchema)]
pub struct SeriesMaterializeDropOutput {
  pub schema: SchemaVersion,
  pub repository: String,
  pub status: SeriesMaterializeStatus,
  pub candidate_ref: String,
  pub deleted: bool,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub previous_sha: Option<String>,
}

/// Output of `brd series materialize` (materialize or `--drop-ref`)
#[derive(Debug, Serialize)]
#[serde(untagged)]
pub enum SeriesMaterializeCommandOutput {
  Materialize(SeriesMaterializeOutput),
  Drop(SeriesMaterializeDropOutput),
}

impl SeriesMaterializeCommandOutput {
  /// 0 on `ok` or `--drop-ref`, 1 on `conflict`
  #[must_use]
  pub const fn exit_code(&self) -> i32 {
    match self {
      Self::Materialize(output) => match output.status {
        SeriesMaterializeStatus::Ok => 0,
        SeriesMaterializeStatus::Conflict => 1,
      },
      Self::Drop(_) => 0,
    }
  }
}

/// `brd lease park <name>`
///
/// # Errors
/// Structured [`CliError`] on invalid name, missing lease, dirty tree, `ahead == 0`, unchecked tree, rejected message, or git failure
pub fn lease_park(context: &LeaseContext, args: &LeaseParkArgs) -> Result<LeaseParkOutput, CliError> {
  let params = LeaseParkParams {
    workspace: &context.dirs,
    name: &args.name,
    dry_run: args.dry_run,
    allow_unchecked: args.allow_unchecked.as_deref(),
    allow_message_format: args.allow_message_format.as_deref(),
  };
  let result = lease_park_core(&context.git, &params).map_err(|error| series_error(context, Some(&args.name), error))?;

  if let Some(reason) = &args.allow_unchecked
    && !args.dry_run
  {
    let _ = writeln!(std::io::stderr().lock(), "brd lease park: the tree parks without a check: {reason}");
  }
  if let Some(skipped) = &result.message_check_skipped {
    let _ = writeln!(std::io::stderr().lock(), "brd lease park: the commit rules are not checked: {skipped}");
  }

  let (returned, return_refused) = if args.return_lease && !args.dry_run {
    let return_args = LeaseReturnArgs {
      workspace: Some(PathBuf::from(&context.dirs.top_level)),
      stop_own: args.stop_own,
      ..LeaseReturnArgs::default()
    };
    match lease_return(context, &return_args) {
      Ok(returned) => (Some(returned), None),
      Err(mut error) => {
        error.message = format!("The series was parked, the lease stays: {}", error.message);
        (None, Some(error.to_output().error))
      }
    }
  } else {
    (None, None)
  };

  let messages: Vec<MessageVerdictOutput> = result.messages.iter().map(verdict_output).collect();
  let message_format_allowed = args
    .allow_message_format
    .clone()
    .filter(|_| result.messages.iter().any(|verdict| verdict.severity == SeriesMessageSeverity::Strict));

  Ok(LeaseParkOutput {
    schema: SchemaVersion,
    repository: context.dirs.top_level.clone(),
    name: result.parked.name,
    git_ref: result.parked.git_ref,
    rev: result.parked.rev,
    commit_sha: result.parked.commit_sha,
    base_sha: result.parked.base_sha,
    ahead: result.ahead,
    updated_at: result.parked.updated_at,
    dry_run: result.dry_run,
    previous_rev: result.parked.previous_rev,
    previous_commit_sha: result.parked.previous_commit_sha,
    history_ref: result.parked.history_ref,
    unchecked: args.allow_unchecked.clone().filter(|_| !args.dry_run),
    message_format_allowed,
    message_check_skipped: result.message_check_skipped,
    messages,
    returned,
    return_refused,
  })
}

/// `brd series list [--base <ref>]`
///
/// # Errors
/// Structured [`CliError`] on invalid base, missing baseline, or git failure
pub fn series_list(context: &LeaseContext, args: &SeriesListArgs) -> Result<SeriesListOutput, CliError> {
  let listed = series_list_core(&context.git, &context.dirs.top_level, args.base.as_deref()).map_err(|error| series_error(context, None, error))?;
  Ok(SeriesListOutput {
    schema: SchemaVersion,
    repository: context.dirs.top_level.clone(),
    base: listed.base,
    base_sha: listed.base_sha,
    series: listed
      .series
      .into_iter()
      .map(|item| SeriesItemOutput {
        name: item.name,
        git_ref: item.git_ref,
        commit_sha: item.commit_sha,
        rev: item.rev,
        base_sha: item.base_sha,
        ahead: item.ahead,
        behind: item.behind,
        landed: item.landed,
        subject: item.subject,
        updated_at: item.updated_at,
        history_revs: item.history_revs,
      })
      .collect(),
  })
}

/// `brd series drop <name>`
///
/// # Errors
/// Structured [`CliError`] on invalid or unknown series, or git failure
pub fn series_drop(context: &LeaseContext, args: &SeriesDropArgs) -> Result<SeriesDropOutput, CliError> {
  let dropped = series_drop_core(&context.git, &context.dirs.top_level, &args.name).map_err(|error| series_error(context, Some(&args.name), error))?;
  Ok(SeriesDropOutput {
    schema: SchemaVersion,
    repository: context.dirs.top_level.clone(),
    name: dropped.name,
    git_ref: dropped.git_ref,
    commit_sha: dropped.commit_sha,
    rev: dropped.rev,
    dropped_history_revs: dropped.dropped_history_revs,
  })
}

/// `brd series archive <name>`
///
/// # Errors
/// Structured [`CliError`] on invalid or unknown series, or git failure
pub fn series_archive(context: &LeaseContext, args: &SeriesArchiveArgs) -> Result<SeriesArchiveOutput, CliError> {
  let archived = series_archive_core(&context.git, &context.dirs.top_level, &args.name).map_err(|error| series_error(context, Some(&args.name), error))?;
  Ok(SeriesArchiveOutput {
    schema: SchemaVersion,
    repository: context.dirs.top_level.clone(),
    name: archived.name,
    git_ref: archived.git_ref,
    archive_ref: archived.archive_ref,
    commit_sha: archived.commit_sha,
    rev: archived.rev,
    dropped_history_revs: archived.dropped_history_revs,
  })
}

/// `brd series import <name> <rev-spec> [--rev <n>] [--base <ref>]`
///
/// # Errors
/// Structured [`CliError`] on invalid name/rev/base or git failure
pub fn series_import(context: &LeaseContext, args: &SeriesImportArgs) -> Result<SeriesImportOutput, CliError> {
  let params = SeriesImportParams {
    repo_path: &context.dirs.top_level,
    name: &args.name,
    rev_spec: &args.rev_spec,
    rev: args.rev,
    base: args.base.as_deref(),
  };
  let imported = series_import_core(&context.git, &params).map_err(|error| series_error(context, Some(&args.name), error))?;
  Ok(SeriesImportOutput {
    schema: SchemaVersion,
    repository: context.dirs.top_level.clone(),
    name: imported.name,
    git_ref: imported.git_ref,
    commit_sha: imported.commit_sha,
    rev: imported.rev,
    base_sha: imported.base_sha,
    updated_at: imported.updated_at,
    previous_rev: imported.previous_rev,
    history_ref: imported.history_ref,
  })
}

/// `brd series materialize`
///
/// # Errors
/// Structured [`CliError`] on invalid ref/base/series or git failure; conflicts return `Ok` with
/// `status: "conflict"` and `exit_code() == 1`
pub fn series_materialize(context: &LeaseContext, args: &SeriesMaterializeArgs) -> Result<SeriesMaterializeCommandOutput, CliError> {
  if let Some(drop_ref) = args.drop_ref.as_deref() {
    let dropped = series_materialize_drop_core(&context.git, &context.dirs.top_level, drop_ref).map_err(|error| series_error(context, None, error))?;
    return Ok(SeriesMaterializeCommandOutput::Drop(SeriesMaterializeDropOutput {
      schema: SchemaVersion,
      repository: context.dirs.top_level.clone(),
      status: SeriesMaterializeStatus::Ok,
      candidate_ref: dropped.candidate_ref,
      deleted: dropped.deleted,
      previous_sha: dropped.previous_sha,
    }));
  }

  let candidate_ref = args
    .target_ref
    .as_deref()
    .ok_or_else(|| CliError::new(ErrorCode::InvalidArguments, "`brd series materialize` requires either `--ref <ref>` or `--drop-ref <ref>`"))?;
  let params = SeriesMaterializeParams {
    repo_path: &context.dirs.top_level,
    base: args.base.as_deref(),
    candidate_ref,
    series: &args.series,
    strip_branch_prefix: args.strip_branch_prefix,
  };
  let outcome = series_materialize_core(&context.git, &params).map_err(|error| series_error(context, None, error))?;
  let output = match outcome {
    MaterializeOutcome::Ok {
      base_sha,
      candidate_sha,
      candidate_ref,
      applied_series,
    } => SeriesMaterializeOutput {
      schema: SchemaVersion,
      repository: context.dirs.top_level.clone(),
      status: SeriesMaterializeStatus::Ok,
      base_sha,
      candidate_sha: Some(candidate_sha),
      candidate_ref,
      applied_series,
      failed_series: None,
      conflicts: Vec::new(),
    },
    MaterializeOutcome::Conflict {
      base_sha,
      candidate_ref,
      applied_series,
      failed_series,
      conflicts,
    } => SeriesMaterializeOutput {
      schema: SchemaVersion,
      repository: context.dirs.top_level.clone(),
      status: SeriesMaterializeStatus::Conflict,
      base_sha,
      candidate_sha: None,
      candidate_ref,
      applied_series,
      failed_series: Some(failed_series),
      conflicts,
    },
  };
  Ok(SeriesMaterializeCommandOutput::Materialize(output))
}

fn verdict_output(verdict: &SeriesMessageVerdict) -> MessageVerdictOutput {
  MessageVerdictOutput {
    commit: short_id(&verdict.commit).to_string(),
    subject: verdict.subject.clone(),
    severity: match verdict.severity {
      SeriesMessageSeverity::Strict => MessageSeverity::Strict,
      SeriesMessageSeverity::Warning => MessageSeverity::Warning,
    },
  }
}

fn series_error(context: &LeaseContext, series_name: Option<&str>, error: anyhow::Error) -> CliError {
  if let Some(refusal) = error.downcast_ref::<SeriesRefusal>() {
    return refusal_to_cli_error(context, series_name, refusal);
  }
  CliError::from(error)
}

fn refusal_to_cli_error(context: &LeaseContext, series_name: Option<&str>, refusal: &SeriesRefusal) -> CliError {
  match refusal {
    SeriesRefusal::InvalidName(_)
    | SeriesRefusal::InvalidCandidateRef(_)
    | SeriesRefusal::UnknownSeries { .. }
    | SeriesRefusal::InvalidBase { .. }
    | SeriesRefusal::InvalidRevision { .. }
    | SeriesRefusal::InvalidRev { .. }
    | SeriesRefusal::RevConflict(_)
    | SeriesRefusal::InvalidConfig { .. } => CliError::new(ErrorCode::InvalidArguments, refusal.to_string()),
    SeriesRefusal::NoLease { .. } => CliError::new(ErrorCode::NoLease, refusal.to_string()),
    SeriesRefusal::ResolveInProgress { .. } => CliError::new(ErrorCode::ResolveInProgress, refusal.to_string()),
    SeriesRefusal::OperationInProgress { .. } => CliError::new(ErrorCode::OperationInProgress, refusal.to_string()),
    SeriesRefusal::DirtyWorktree { paths, .. } => CliError {
      paths: paths[..kept(paths.len(), lease_pool::lease::PATH_LIMIT)].to_vec(),
      ..CliError::new(ErrorCode::DirtyWorktree, refusal.to_string())
    },
    SeriesRefusal::NotAheadOfBaseline { .. } => CliError::new(ErrorCode::NotAheadOfBaseline, refusal.to_string()),
    SeriesRefusal::UncheckedTree { path, check } => unchecked_tree_error(context, path, series_name, check),
    SeriesRefusal::MessageFormat { verdicts, hint, documentation } => message_format_error(context, series_name, verdicts, hint.as_deref(), documentation.as_deref()),
  }
}

fn unchecked_tree_error(context: &LeaseContext, dir: &str, series_name: Option<&str>, check: &TreeCheck) -> CliError {
  let lease = in_worktree(CLI_NAME, dir, &context.flags);
  let name = series_name.map_or_else(|| "<name>".to_string(), shell_word);
  let again = format!("{lease} lease park {name}");
  let mut message = format!(
    "brd lease park: no green build or test ran on the tree of {dir} (tree {}, HEAD {}).",
    short_id(&check.tree),
    short_id(&check.head)
  );
  if let Some(stale) = check.describe_stale_record() {
    let _ = write!(message, " {stale}");
  } else if let Some(other) = newest_repository_record(Path::new(&context.dirs.git_common_dir)) {
    let _ = write!(
      message,
      " No check ran in this worktree; the last green run in another worktree of this repository was `{}`.",
      other.describe()
    );
  }
  let _ = write!(
    message,
    " Run the build and the tests on this tree, then `{again}` again. To park without a check: `{again} --allow-unchecked '<reason>'`."
  );
  CliError::new(ErrorCode::UncheckedTree, message)
}

fn message_format_error(context: &LeaseContext, series_name: Option<&str>, verdicts: &[SeriesMessageVerdict], hint: Option<&str>, documentation: Option<&str>) -> CliError {
  let lease = in_worktree(CLI_NAME, &context.dirs.top_level, &context.flags);
  let name = series_name.map_or_else(|| "<name>".to_string(), shell_word);
  let again = format!("{lease} lease park {name}");
  let strict: Vec<&SeriesMessageVerdict> = verdicts.iter().filter(|verdict| verdict.severity == SeriesMessageSeverity::Strict).collect();
  let named = strict
    .iter()
    .map(|verdict| format!("{} ({})", short_id(&verdict.commit), verdict.subject))
    .collect::<Vec<_>>()
    .join(", ");
  let message = format!(
    "brd lease park: the commit rules of the repository (`[commit] check` of .branchdeck.toml) reject the message of {named}; nothing parked. \
     Reword the commit(s) and run `{again}` again, or pass `{again} --allow-message-format '<reason>'`."
  );
  let mut error = CliError::new(ErrorCode::MessageFormat, message);
  error.commits = strict.iter().map(|verdict| short_id(&verdict.commit).to_string()).collect();
  error.extra.get_or_insert_default().message_format = Some(MessageFormatOutput {
    commits: verdicts.iter().map(verdict_output).collect(),
    hint: hint.map(str::to_string),
    documentation: documentation.map(str::to_string),
  });
  error
}
