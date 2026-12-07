//! The repository before its commits: is it one, the prefix of its branches, its `branchdeck.*` config and the
//! code-owner groups its open sessions know

use crate::context::AppContext;
use crate::operation::{operation, run_blocking};
use domain_policy::armed::not_named;
use domain_types::error::ApiError;
use domain_types::landing_route::auto_safe_push_groups;
use domain_types::settings::ResolvedBranchPrefix;
use serde::Deserialize;
use sync_core::branch_prefix::get_branch_prefix_from_git_config_sync;
use sync_core::repository_config::{RepositoryConfig, read_repository_config};
use tracing::instrument;

#[derive(Debug, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct ValidateRepositoryPathParams {
  pub path: String,
}

#[derive(Debug, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct GetBranchPrefixParams {
  pub repository_path: String,
}

#[derive(Debug, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct GetRepositoryConfigParams {
  pub repository_path: String,
}

/// The problem of the folder at `params.path`, empty for a repository with a working tree
#[instrument(skip(_ctx))]
pub async fn validate_repository_path(_ctx: &AppContext, params: ValidateRepositoryPathParams) -> Result<String, ApiError> {
  run_blocking(move || {
    let message = match sync_core::repository_validation::validate_path(&params.path) {
      Ok(()) => String::new(),
      Err(e) => e.to_string(),
    };
    Ok::<_, ApiError>(message)
  })
  .await
}

/// The git prefix read now, kept in the memo for the later commands of the repository (`BranchPrefixes::refresh`)
#[instrument(skip(ctx))]
pub async fn resolve_branch_prefix(ctx: &AppContext, params: GetBranchPrefixParams) -> Result<ResolvedBranchPrefix, ApiError> {
  let (git, settings, prefixes) = (ctx.git.clone(), ctx.settings.app(), ctx.prefixes.clone());
  run_blocking(move || {
    let git_prefix = get_branch_prefix_from_git_config_sync(&git, &params.repository_path)?;
    Ok::<_, anyhow::Error>(prefixes.refresh(&settings, &params.repository_path, git_prefix))
  })
  .await
}

/// One `config --get-regexp` of the keys with their scopes, and the GitHub repository (`read_repository_config`), with
/// the push URL of `origin` of the remotes the process keeps (`RepositoryStateCache::with_kept_facts`)
#[instrument(skip(ctx))]
pub async fn get_repository_config(ctx: &AppContext, params: GetRepositoryConfigParams) -> Result<RepositoryConfig, ApiError> {
  let (git, repository_state) = (ctx.git.clone(), ctx.repository_state.clone());
  run_blocking(move || {
    let git = if params.repository_path.is_empty() {
      git
    } else {
      repository_state.with_kept_facts(&git, &params.repository_path)
    };
    read_repository_config(&git, &params.repository_path)
  })
  .await
}

#[derive(Debug, Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct GetReviewGroupsParams {
  pub repository_path: String,
  /// The groups the field names now, comma-separated as `branchdeck.autoSafePushGroups` holds them: left out
  pub named: String,
}

/// `Sessions::review_groups` of the repository, but those the field names (`domain_policy::armed::not_named`): what the
/// answers of Patronus name in its open sessions, nothing read anew
#[instrument(skip(ctx))]
pub async fn get_review_groups(ctx: &AppContext, params: GetReviewGroupsParams) -> Result<Vec<String>, ApiError> {
  operation(async move {
    let groups = ctx.sessions.review_groups(&params.repository_path).await;
    Ok(not_named(groups, &auto_safe_push_groups(&params.named)))
  })
  .await
}
