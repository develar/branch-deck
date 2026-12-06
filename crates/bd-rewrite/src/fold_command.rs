//! `brd fold`: fold the `fixup!`, `squash!` and `amend!` commits into their targets, as the app's Squash Fixups does
//! (`history_rewrite::autosquash`, openspec/specs/commit/fixups/spec.md), recorded in the operations registry; its core takes the
//! repository lock after it computed the squash, for the witness of HEAD and the move only, and folds the fixups of HEAD
//! as it finds it there unless `--expect-head` names one. One rewrite that keeps HEAD's tree, so the index and the
//! working tree stay as they are; `brd undo` takes it back. In a lease of the pool, the fixups among the commits its
//! home branch lacks, on its detached HEAD too

use crate::squash_command::{ensure_guards, head_undo_token, squash_error};
use bd_core::context::RepoContext;
use bd_core::error::CliError;
use bd_core::operation_record::{asked_on, recorded_unless};
use bd_core::output::SchemaVersion;
use domain_types::error::ErrorCode;
use domain_types::operation::Intent;
use domain_types::rewrite::{AutosquashScope, RewriteIntent, SquashFixupsResult};
use git_ops::rewrite_guard::HeadMoved;
use history_rewrite::autosquash::{FoldRange, NothingToSquash, SquashFixupsParams, check_fold, squash_fixup_commits_on};
use history_rewrite::repository_lock::{LockWait, RewriteOptions, ensure_expected_head};
use schemars::JsonSchema;
use serde::Serialize;

#[derive(Debug, Default, clap::Args)]
pub struct FoldArgs {
  /// Only the fixups whose target is in this branch
  #[arg(long)]
  pub branch: Option<String>,
  /// Fold only if HEAD is still this commit (the `head` that `brd status` printed, or a revision such as `HEAD`)
  #[arg(long, value_name = "ID")]
  pub expect_head: Option<String>,
  /// Print what would be folded: the fold is built and dropped (`dropped` targets too); no ref moves
  #[arg(long)]
  pub dry_run: bool,
}

/// `brd fold`
#[derive(Debug, Serialize, JsonSchema)]
pub struct FoldOutput {
  pub schema: SchemaVersion,
  pub repository: String,
  pub prefix: String,
  pub dry_run: bool,
  pub previous_head: String,
  /// HEAD afterwards; `previous_head` for a dry run or when nothing was folded
  pub new_head: String,
  /// Per target, oldest first: the fixups folded into it
  pub folded: Vec<FoldedTarget>,
  /// Fixups without a target among the older commits ahead of the baseline: left as they are
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub orphans: Vec<String>,
  /// `<previous_head>..<new_head>`: `brd undo` restores `previous_head`; omitted for a dry run or when nothing was folded
  #[serde(skip_serializing_if = "Option::is_none")]
  pub undo_token: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct FoldedTarget {
  /// The target before the fold
  pub commit: String,
  pub subject: String,
  /// The target after the fold; omitted for a dry run and for a target its fixups cancel
  #[serde(skip_serializing_if = "Option::is_none")]
  pub new_id: Option<String>,
  /// The fixups cancel the target: it leaves the history with them, HEAD's tree stays (a dry run says it too)
  #[serde(default, skip_serializing_if = "std::ops::Not::not")]
  pub dropped: bool,
  /// The fixups folded into it, oldest first
  pub fixups: Vec<String>,
}

/// `brd fold`; `lease_home` in a lease of the pool (`bd_lease::lease_command::lease_home_ref`): the fixups among the
/// commits ahead of that branch, on a detached HEAD too
pub fn fold(context: &RepoContext, args: &FoldArgs, lease_home: Option<&str>) -> Result<FoldOutput, CliError> {
  // a revision names the HEAD it names now, in the record too
  let expect_head = args.expect_head.as_deref().map(|head| context.commit_id(head)).transpose()?;
  let intent = RewriteIntent::SquashFixups {
    scope: args.branch.clone().map_or(AutosquashScope::All, AutosquashScope::Branch),
    witness: asked_on(expect_head.as_deref()),
  };
  recorded_unless(context, args.dry_run, &Intent::Rewrite(Box::new(intent)), || folded(context, args, expect_head, lease_home))
}

/// `fold`, recorded unless a dry run. The plan of the command answers a dry run and nothing to fold; a fold hands the
/// range it read to its core and prints what the core folded, on HEAD as the core found it
fn folded(context: &RepoContext, args: &FoldArgs, expect_head: Option<String>, lease_home: Option<&str>) -> Result<FoldOutput, CliError> {
  let current_branch = ensure_guards(context, lease_home.is_some())?;
  let range = FoldRange::read_for(&context.git, &context.repository, lease_home)?;
  let plan = range.plan();
  let head = range.head().to_string();
  if let Some(branch) = args.branch.as_ref().filter(|branch| !range.branches().contains(*branch)) {
    return Err(CliError::new(
      ErrorCode::UnknownBranch,
      format!("No branch named {branch:?} among the commits ahead of the baseline"),
    ));
  }
  // also a dry run is refused on another HEAD; the core checks it again, and once more under the lock when HEAD moved
  // before it took the lock
  ensure_expected_head(expect_head.as_deref(), &head, || current_branch).map_err(|moved| head_moved(&moved))?;
  let in_scope = |branch: &Option<String>| args.branch.as_ref().is_none_or(|name| branch.as_ref() == Some(name));
  let groups: Vec<Folded<'_>> = plan
    .groups
    .iter()
    .filter(|group| in_scope(&group.branch))
    .map(|group| Folded {
      target: &group.target,
      subject: &group.target_subject,
      new_id: None,
      dropped: false,
      fixups: group.folded.iter().map(|fixup| fixup.commit_id.as_str()).collect(),
    })
    .collect();
  let orphans: Vec<&str> = plan
    .orphans
    .iter()
    .filter(|orphan| in_scope(&orphan.branch))
    .map(|orphan| orphan.commit_id.as_str())
    .collect();
  if groups.is_empty() {
    return Ok(fold_output(context, args.dry_run, (&head, &head), &groups, &orphans));
  }

  let params = SquashFixupsParams {
    repository_path: context.repository.clone(),
    scope: args.branch.clone().map_or(AutosquashScope::All, AutosquashScope::Branch),
  };
  let options = RewriteOptions {
    expect_head,
    lock_wait: LockWait::Bounded(context.lock_timeout),
    held_lock: None,
  };
  if args.dry_run {
    // the fold built and dropped: it says which targets their fixups cancel
    let dropped = check_fold(&context.git, &params, &options, Some(range), lease_home).map_err(squash_error)?;
    let groups: Vec<Folded<'_>> = groups
      .into_iter()
      .map(|group| Folded {
        dropped: dropped.iter().any(|target| target == group.target),
        ..group
      })
      .collect();
    return Ok(fold_output(context, true, (&head, &head), &groups, &orphans));
  }
  let result = match squash_fixup_commits_on(&context.git, &params, &options, Some(range), lease_home) {
    Ok(result) => result,
    // another process folded them on the HEAD the core read: nothing to fold there, no rewrite
    Err(error) => {
      let Some(nothing) = error.downcast_ref::<NothingToSquash>() else {
        return Err(squash_error(error));
      };
      let orphans: Vec<&str> = nothing.orphans.iter().map(|orphan| orphan.commit_id.as_str()).collect();
      return Ok(fold_output(context, false, (&nothing.head, &nothing.head), &[], &orphans));
    }
  };
  Ok(folded_output(context, &result))
}

/// The output of a fold that its core answered (`squash_fixup_commits_on`): what it folded on HEAD as it found it
pub(crate) fn folded_output(context: &RepoContext, result: &SquashFixupsResult) -> FoldOutput {
  let folded: Vec<Folded<'_>> = result
    .squashed
    .iter()
    .map(|squashed| Folded {
      target: &squashed.target,
      subject: &squashed.subject,
      new_id: squashed.new_id.as_deref(),
      dropped: squashed.new_id.is_none(),
      fixups: squashed.fixups.iter().map(String::as_str).collect(),
    })
    .collect();
  let orphans: Vec<&str> = result.orphans.iter().map(|orphan| orphan.commit_id.as_str()).collect();
  fold_output(context, false, (&result.previous_head, &result.new_head), &folded, &orphans)
}

/// A target and the fixups folded into it, oldest first, as the plan of the command or the core names them; `new_id`
/// once folded, `dropped` when its fixups cancel it
struct Folded<'a> {
  target: &'a str,
  subject: &'a str,
  new_id: Option<&'a str>,
  dropped: bool,
  fixups: Vec<&'a str>,
}

fn head_moved(moved: &HeadMoved) -> CliError {
  CliError::new(ErrorCode::HeadMoved, moved.to_string())
}

fn fold_output(context: &RepoContext, dry_run: bool, (previous_head, new_head): (&str, &str), folded: &[Folded<'_>], orphans: &[&str]) -> FoldOutput {
  let ids = folded
    .iter()
    .flat_map(|group| std::iter::once(group.target).chain(group.new_id).chain(group.fixups.iter().copied()))
    .chain(orphans.iter().copied())
    .chain([previous_head, new_head]);
  let short = context.short_ids(ids);
  let undo_token = head_undo_token(previous_head, new_head);
  FoldOutput {
    schema: SchemaVersion,
    repository: context.repository.clone(),
    prefix: context.prefix.clone(),
    dry_run,
    previous_head: short.get(previous_head).to_string(),
    new_head: short.get(new_head).to_string(),
    folded: folded
      .iter()
      .map(|group| FoldedTarget {
        commit: short.get(group.target).to_string(),
        subject: group.subject.to_string(),
        new_id: group.new_id.map(|id| short.get(id).to_string()),
        dropped: group.dropped,
        fixups: group.fixups.iter().map(|fixup| short.get(fixup).to_string()).collect(),
      })
      .collect(),
    orphans: orphans.iter().map(|id| short.get(id).to_string()).collect(),
    undo_token,
  }
}
