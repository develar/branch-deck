//! `brd robot-stats`: the Safe Push statistics of the repository (`openspec/specs/repository/safe-push-statistics/spec.md`), the
//! numbers of the app's Landing view from the same core (`remote_facts::robot_stats`): the user's robots into the target
//! of a period against everyone else's, where the time went, why they failed and the hours they ran fastest.
//! Read only: no lock, no sync; what Patronus answered is kept in the object cache (none with --no-cache).

use crate::push_command::github_repository_of;
use crate::safe_push_command::patronus_error;
use bd_core::context::{Environment, RepoContext};
use bd_core::error::CliError;
use bd_core::output::SchemaVersion;
use bd_core::services::patronus_service;
use clap::builder::{PossibleValuesParser, TypedValueParser};
use domain_types::calendar::Calendar;
use domain_types::error::ErrorCode;
use domain_types::patronus::PatronusAvailability;
use domain_types::robot_stats::{RobotStats, StatsPeriod};
use remote_facts::robot_stats::{RobotStatsSource, robot_stats_core};
use schemars::JsonSchema;
use serde::Serialize;
use sync_core::patronus::{no_target_message, target_branch_of};
use sync_core::push::PUSH_REMOTE;
use sync_utils::timestamp::unix_now;

#[derive(Debug, Default, clap::Args)]
pub struct RobotStatsArgs {
  /// The days before now that count: 14d, 30d, 10w or 6m; the failure causes are of the last 14 days in every one
  #[arg(long, value_name = "PERIOD", default_value = "30d", value_parser = period_parser())]
  pub period: StatsPeriod,
  /// List the weeks that have not settled again, whatever the age of their list (the app's Refresh)
  #[arg(long)]
  pub refresh: bool,
}

fn period_parser() -> impl TypedValueParser<Value = StatsPeriod> {
  PossibleValuesParser::new(StatsPeriod::ALL.map(StatsPeriod::id)).map(|id| StatsPeriod::from_id(&id).unwrap_or_default())
}

/// `brd robot-stats`
#[derive(Debug, Serialize, JsonSchema)]
pub struct RobotStatsOutput {
  pub schema: SchemaVersion,
  pub repository: String,
  /// Patronus failed: the numbers are of what was kept, `warning` says why
  pub stale: bool,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub warning: Option<String>,
  /// Unix seconds: when the newest week was listed
  pub fetched_at: Option<u32>,
  #[serde(flatten)]
  pub stats: RobotStats,
}

pub fn robot_stats(context: &RepoContext, args: &RobotStatsArgs, environment: &Environment) -> Result<RobotStatsOutput, CliError> {
  let service = patronus_service(environment)?;
  let space = context
    .patronus_repository()?
    .ok_or_else(|| CliError::new(ErrorCode::NotPatronus, "Patronus does not land the repository: it has no robots of it"))?;
  // the baseline and its upstream from the remotes the Space repository was read with: one `symbolic-ref` and one
  // `for-each-ref` more; the GitHub repository of the branches only for a baseline of another remote than origin
  let baseline = context.baseline()?;
  let remotes = context.remotes()?;
  let upstream = baseline.upstream.as_ref();
  let github = match upstream {
    Some(upstream) if upstream.remote != PUSH_REMOTE => github_repository_of(context, &context.config()?)?,
    _ => None,
  };
  let fetch_url = upstream.and_then(|upstream| remotes.fetch_url(&upstream.remote));
  let target = target_branch_of(upstream, fetch_url, github.as_ref()).ok_or_else(|| CliError::new(ErrorCode::NoBaseline, no_target_message(&baseline.name, github.as_ref())))?;
  let cache = context.cache();
  let source = RobotStatsSource {
    service: &service,
    cache: &cache,
    repository: &space.name,
    target: &target,
    branch_prefix: &context.prefix,
    reads: None,
  };
  let calendar = Calendar::from_zone(jiff::tz::TimeZone::system());
  let result = context
    .runtime()?
    .block_on(robot_stats_core(&source, &calendar, unix_now(), args.period, args.refresh, &|_| {}));
  let warning = match &result.availability {
    PatronusAvailability::Available => None,
    PatronusAvailability::Error { message } => Some(message.clone()),
    PatronusAvailability::NotLoggedIn => Some("Patronus rejected the Space token: run ./safePush.cmd once to log in again".to_string()),
    PatronusAvailability::NotPatronus => Some("Patronus does not land the repository".to_string()),
  };
  let Some(stats) = result.stats else {
    return Err(match result.availability {
      PatronusAvailability::NotLoggedIn => CliError::new(ErrorCode::NotLoggedIn, warning.unwrap_or_default()),
      _ => patronus_error(warning.unwrap_or_else(|| "Patronus listed no robot".to_string())),
    });
  };
  Ok(RobotStatsOutput {
    schema: SchemaVersion,
    repository: context.repository.clone(),
    stale: result.stale,
    warning,
    fetched_at: result.fetched_at,
    stats,
  })
}
