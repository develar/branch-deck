//! `brd fixup <target>`: what the index stages, committed on HEAD as the fixup of a commit ahead of the baseline,
//! `(prefix) fixup! <subject>` with the `(prefix)` of the target (`history_rewrite::fixup`,
//! openspec/specs/commit/fixups/spec.md), so an agent never needs `git commit --fixup`, `commit --amend` or
//! `rebase --autosquash`; with `--fold`, folded into its target at once, as `brd fold` folds one fixup. The index and
//! the working tree stay as they are. In a lease of the pool, of the commits its home branch lacks, on its detached HEAD
//! too

use crate::fold_command::{FoldOutput, folded_output};
use crate::rewrite::after_rewrite_exit_code;
use crate::squash_command::{ensure_guards, squash_error};
use bd_core::context::RepoContext;
use bd_core::error::{CliError, ErrorBody};
use bd_core::operation_record::{asked_on, recorded};
use bd_core::output::SchemaVersion;
use domain_types::error::ErrorCode;
use domain_types::operation::Intent;
use domain_types::rewrite::{AutosquashScope, RewriteIntent};
use git_ops::index_commit::NothingStaged;
use history_rewrite::autosquash::{SquashFixupsParams, squash_fixup_commits_on};
use history_rewrite::fixup::{FixupRefused, FixupSelection, check_fixup_commit, fixup_commit_core, select_fixup};
use history_rewrite::repository_lock::{LockWait, RewriteOptions, ensure_expected_head};
use schemars::JsonSchema;
use serde::Serialize;

#[derive(Debug, Default, clap::Args)]
pub struct FixupArgs {
  /// The commit the staged change fixes: an id `brd status` printed (abbreviated or full) or a revision (`HEAD~1`),
  /// ahead of the baseline; in a lease, a commit its home branch lacks
  pub target: String,
  /// Then fold the fixup into its target, as `brd fold` folds it; its `undo_token` takes the fold back
  #[arg(long, conflicts_with = "dry_run")]
  pub fold: bool,
  /// Commit only if HEAD is still this commit (the `head` that `brd status` printed, or a revision)
  #[arg(long, value_name = "ID")]
  pub expect_head: Option<String>,
  /// Print the fixup it would commit: nothing is written but git objects
  #[arg(long)]
  pub dry_run: bool,
}

/// `brd fixup`
#[derive(Debug, Serialize, JsonSchema)]
pub struct FixupOutput {
  pub schema: SchemaVersion,
  pub repository: String,
  pub prefix: String,
  pub dry_run: bool,
  /// The fixup commit; omitted for a dry run
  #[serde(skip_serializing_if = "Option::is_none")]
  pub commit: Option<String>,
  /// Its subject: `(prefix) fixup! <subject of the target>`
  pub subject: String,
  /// The commit it folds into
  pub target: String,
  pub target_subject: String,
  pub previous_head: String,
  /// HEAD afterwards: the fixup commit, or the fold of it with --fold; `previous_head` for a dry run
  pub new_head: String,
  /// With --fold: the fold of the fixup, as `brd fold` prints it; its `undo_token` restores the fixup commit
  #[serde(skip_serializing_if = "Option::is_none")]
  pub fold: Option<FoldOutput>,
  /// The fold after the commit failed (`squash_conflict`, `squash_empty`): the fixup commit stays, `brd fold` folds it
  /// later
  #[serde(skip_serializing_if = "Option::is_none")]
  pub after_error: Option<ErrorBody>,
}

impl FixupOutput {
  /// 0, or the exit code of `after_error`
  #[must_use]
  pub fn exit_code(&self) -> i32 {
    after_rewrite_exit_code(self.after_error.as_ref(), None)
  }
}

/// `brd fixup`; `lease_home` in a lease of the pool (`bd_lease::lease_command::lease_home_ref`): the target among the
/// commits ahead of that branch, on a detached HEAD too
pub fn fixup(context: &RepoContext, args: &FixupArgs, lease_home: Option<&str>) -> Result<FixupOutput, CliError> {
  let branch = ensure_guards(context, lease_home.is_some())?;
  let target = context.commit_id(&args.target)?;
  let expect_head = args.expect_head.as_deref().map(|head| context.commit_id(head)).transpose()?;
  let selection = select_fixup(&context.git, &context.repository, &target, lease_home).map_err(fixup_error)?;
  ensure_expected_head(expect_head.as_deref(), &selection.head, || branch).map_err(|moved| CliError::new(ErrorCode::HeadMoved, moved.to_string()))?;
  let options = RewriteOptions {
    expect_head,
    lock_wait: LockWait::Bounded(context.lock_timeout),
    held_lock: None,
  };
  if args.dry_run {
    let head = check_fixup_commit(&context.git, &context.repository, &selection, &options, lease_home).map_err(fixup_error)?;
    return Ok(fixup_output(context, &selection, (&head, &head), None));
  }
  let committed = fixup_commit_core(&context.git, &context.repository, &selection, &options, lease_home).map_err(fixup_error)?;
  let mut output = fixup_output(context, &selection, (&committed.previous_head, &committed.commit), Some(&committed.commit));
  if args.fold {
    match fold_fixup(context, &committed.commit, lease_home) {
      Ok(fold) => {
        output.new_head.clone_from(&fold.new_head);
        output.fold = Some(fold);
      }
      Err(error) => output.after_error = Some(error.to_output().error),
    }
  }
  Ok(output)
}

/// The fold of the fixup `commit` alone, HEAD expected at it, recorded as `brd fold` records its fold
fn fold_fixup(context: &RepoContext, commit: &str, lease_home: Option<&str>) -> Result<FoldOutput, CliError> {
  let scope = AutosquashScope::Fixup(commit.to_string());
  let intent = RewriteIntent::SquashFixups {
    scope: scope.clone(),
    witness: asked_on(Some(commit)),
  };
  let params = SquashFixupsParams {
    repository_path: context.repository.clone(),
    scope,
  };
  let options = RewriteOptions {
    expect_head: Some(commit.to_string()),
    lock_wait: LockWait::Bounded(context.lock_timeout),
    held_lock: None,
  };
  recorded(context, &Intent::Rewrite(Box::new(intent)), || {
    let result = squash_fixup_commits_on(&context.git, &params, &options, None, lease_home).map_err(squash_error)?;
    Ok(folded_output(context, &result))
  })
}

/// The code of a refused fixup: a target that is none, nothing staged, else as for a squash (a HEAD that moved, the lock)
fn fixup_error(error: anyhow::Error) -> CliError {
  if let Some(refused) = error.downcast_ref::<FixupRefused>() {
    return CliError {
      commits: vec![refused.commit().to_string()],
      ..CliError::new(refused.code(), refused.to_string())
    };
  }
  if let Some(nothing) = error.downcast_ref::<NothingStaged>() {
    return CliError::new(ErrorCode::InvalidArguments, nothing.to_string());
  }
  squash_error(error)
}

fn fixup_output(context: &RepoContext, selection: &FixupSelection, (previous_head, new_head): (&str, &str), commit: Option<&str>) -> FixupOutput {
  let short = context.short_ids([selection.target.as_str(), previous_head, new_head].into_iter().chain(commit));
  FixupOutput {
    schema: SchemaVersion,
    repository: context.repository.clone(),
    prefix: context.prefix.clone(),
    dry_run: commit.is_none(),
    commit: commit.map(|id| short.get(id).to_string()),
    subject: selection.subject.clone(),
    target: short.get(&selection.target).to_string(),
    target_subject: selection.target_subject.clone(),
    previous_head: short.get(previous_head).to_string(),
    new_head: short.get(new_head).to_string(),
    fold: None,
    after_error: None,
  }
}
