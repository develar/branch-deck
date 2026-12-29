use crate::install::InstallOutput;
use crate::lease_pick::LeasePickOutput;
use crate::unattended::UnattendedOutput;
use bd_agents::agents_command::{
  ImportOutput as AgentsImportOutput, ListOutput as AgentsListOutput, ResultOutput as AgentsResultOutput, ResumeOutput as AgentsResumeOutput, SpawnOutput as AgentsSpawnOutput,
  StatusOutput as AgentsStatusOutput, StopOutput as AgentsStopOutput, WaitOutput as AgentsWaitOutput,
};
use bd_core::error::CliError;
use bd_core::error::ErrorOutput;
use bd_core::output::SchemaVersion;
use bd_core::sync_command::SyncOutput;
use bd_core::version::VersionOutput;
use bd_lease::disk_command::LeaseDiskOutput;
use bd_lease::lease_command::{LeaseAdoptOutput, LeaseCleanOutput, LeaseGetOutput, LeaseReclaimOutput, LeaseReturnOutput, LeaseStatusBrief, LeaseStatusOutput};
use bd_lease::notes_command::{LeaseNotesOutput, NotesCommandOutput};
use bd_lease::series_command::{
  LeaseParkOutput, SeriesArchiveOutput, SeriesDropOutput, SeriesImportOutput, SeriesListOutput, SeriesMaterializeDropOutput, SeriesMaterializeOutput,
};
use bd_lease::trim_command::LeaseTrimOutput;
use bd_lease::workspace_command::WorkspaceOutput;
use bd_remote::land_command::LandOutput;
use bd_remote::operation_command::OperationForgetOutput;
use bd_remote::plan::PlanOutput;
use bd_remote::push_command::PushOutput;
use bd_remote::request_review_command::RequestReviewOutput;
use bd_remote::robot_command::{RobotOutput, RobotWaitOutput};
use bd_remote::robot_stats_command::RobotStatsOutput;
use bd_remote::safe_push_command::SafePushOutput;
use bd_remote::shown_command::CloseReviewOutput;
use bd_remote::status::{StatusBrief, StatusOutput};
use bd_rewrite::check_command::CheckOutput;
use bd_rewrite::commits::{CommitsBrief, CommitsOutput};
use bd_rewrite::companion_command::CompanionOutput;
use bd_rewrite::describe::DescribeOutput;
use bd_rewrite::fixup_command::FixupOutput;
use bd_rewrite::fold_command::FoldOutput;
use bd_rewrite::mark_reviewed_command::MarkReviewedOutput;
use bd_rewrite::move_hunk_command::MoveHunkOutput;
use bd_rewrite::need_command::NeedOutput;
use bd_rewrite::park_command::ParkOutput;
use bd_rewrite::review_plan_command::ReviewPlanOutput;
use bd_rewrite::rewrite::RewriteOutput;
use bd_rewrite::squash_command::SquashOutput;
use bd_rewrite::suggest::SuggestOutput;
use bd_update::drop_command::DropOutput;
use bd_update::pick_command::PickOutput;
use bd_update::unapply_command::{ReapplyOutput, UnapplyOutput};
use bd_update::undo_command::UndoOutput;
use bd_update::update_command::{UpdateAbortOutput, UpdateOutput, UpdateStatusOutput};
use domain_types::error::ErrorCode;
use schemars::{Schema, schema_for};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// The outputs of each command, by their names in `brd schema --all`: `rewrite` is the output of group, rename, restack,
/// unstack, take-out, stack-together and reword, `commits_brief`, `status_brief` and `lease_status_brief` the outputs of `--brief`, `update_status` and `update_abort`
/// those of `brd update --status` and `--abort`, `lease_get` … `lease_reclaim` those of `brd lease <command>`. `error` is
/// what any command prints when it fails
pub const COMMAND_OUTPUTS: &[(&str, &[&str])] = &[
  (
    "agents",
    &[
      "agents_spawn",
      "agents_resume",
      "agents_wait",
      "agents_result",
      "agents_list",
      "agents_status",
      "agents_stop",
      "agents_import",
    ],
  ),
  ("check", &["check"]),
  ("commits", &["commits", "commits_brief"]),
  ("describe", &["describe"]),
  ("drop", &["drop"]),
  ("fixup", &["fixup"]),
  ("fold", &["fold"]),
  ("group", &["rewrite"]),
  ("install", &["install"]),
  (
    "lease",
    &[
      "lease_get",
      "lease_pick",
      "lease_park",
      "lease_follow",
      "lease_return",
      "lease_status",
      "lease_status_brief",
      "lease_adopt",
      "lease_clean",
      "lease_reclaim",
      "lease_trim",
      "lease_disk",
      "lease_notes",
    ],
  ),
  ("move-hunk", &["move_hunk"]),
  ("operation", &["operation_forget"]),
  ("land", &["land"]),
  ("mark-reviewed", &["mark_reviewed"]),
  ("need", &["need"]),
  ("notes", &["notes"]),
  ("companion", &["companion"]),
  ("park", &["park"]),
  ("pick", &["pick"]),
  ("push", &["push"]),
  ("reapply", &["reapply"]),
  ("rename", &["rewrite"]),
  ("request-review", &["request_review"]),
  ("close-review", &["close_review"]),
  ("restack", &["rewrite"]),
  ("review-plan", &["review_plan"]),
  ("reword", &["rewrite"]),
  ("robot", &["robot", "robot_wait"]),
  ("robot-stats", &["robot_stats"]),
  ("safe-push", &["safe_push"]),
  (
    "series",
    &[
      "series_list",
      "series_drop",
      "series_archive",
      "series_import",
      "series_materialize",
      "series_materialize_drop",
    ],
  ),
  ("squash", &["squash"]),
  ("stack-together", &["rewrite"]),
  ("take-out", &["rewrite"]),
  ("plan", &["plan"]),
  ("status", &["status", "status_brief"]),
  ("suggest", &["suggest"]),
  ("sync", &["sync"]),
  ("unapply", &["unapply"]),
  ("unattended", &["unattended"]),
  ("undo", &["undo"]),
  ("unpark", &["park"]),
  ("unstack", &["rewrite"]),
  ("update", &["update", "update_status", "update_abort"]),
  ("version", &["version"]),
  ("workspace", &["workspace"]),
];

/// The commands without a JSON output of their own: `brd schema` prints these schemas or the index, `brd help` text,
/// `brd mcp` the messages of its protocol with an IDE, `brd hook` the answer of a hook of Claude Code, `brd sweep-trash`
/// nothing
pub const WITHOUT_OUTPUT: &[&str] = &["help", "schema", "mcp", "hook", "sweep-trash"];

#[derive(Debug, clap::Args)]
pub struct SchemaArgs {
  /// Commands (`status`, `safe-push`) or outputs (`rewrite`, `status_brief`, `error`) to print the schema of; none: the
  /// index of the commands and their outputs
  pub names: Vec<String>,
  /// The schema of every output, about 350 KB
  #[arg(long, conflicts_with = "names")]
  pub all: bool,
}

/// `brd schema`: the index of the commands and the names of their outputs, a few KB, rather than every schema
#[derive(Debug, Serialize)]
pub struct SchemaIndex {
  pub schema: SchemaVersion,
  /// Per command the outputs it prints; `brd schema <command>` prints their schemas, `brd schema error` that of the
  /// error any command prints
  pub commands: BTreeMap<&'static str, &'static [&'static str]>,
}

/// `brd schema <name>...` and `brd schema --all`: the JSON Schema of the outputs asked for, by output name
#[derive(Debug, Serialize)]
pub struct SchemaOutput {
  pub schema: SchemaVersion,
  pub outputs: BTreeMap<String, Schema>,
}

#[derive(Debug, Serialize)]
#[serde(untagged)]
pub enum SchemaAnswer {
  Index(SchemaIndex),
  Outputs(SchemaOutput),
}

pub fn schema(args: &SchemaArgs) -> Result<SchemaAnswer, CliError> {
  if !args.all && args.names.is_empty() {
    return Ok(SchemaAnswer::Index(SchemaIndex {
      schema: SchemaVersion,
      commands: COMMAND_OUTPUTS.iter().copied().collect(),
    }));
  }
  let mut outputs = every_output();
  if !args.all {
    let mut wanted = Vec::new();
    for name in &args.names {
      let keys = COMMAND_OUTPUTS
        .iter()
        .find(|(command, _)| command == name)
        .map(|(_, keys)| keys.to_vec())
        .or_else(|| outputs.contains_key(name.as_str()).then(|| vec![name.as_str()]))
        .ok_or_else(|| {
          let commands: Vec<&str> = COMMAND_OUTPUTS.iter().map(|(command, _)| *command).collect();
          let names: Vec<&str> = outputs.keys().map(String::as_str).collect();
          CliError::new(
            ErrorCode::InvalidArguments,
            format!("No command or output {name:?}. Commands: {}. Outputs: {}", commands.join(", "), names.join(", ")),
          )
        })?;
      wanted.extend(keys.into_iter().map(str::to_string));
    }
    outputs.retain(|key, _| wanted.contains(key));
  }
  Ok(SchemaAnswer::Outputs(SchemaOutput { schema: SchemaVersion, outputs }))
}

/// The JSON Schema of every output, by output name, each with the `operation_id` that `bd` prints after its fields
pub fn every_output() -> BTreeMap<String, Schema> {
  let outputs = BTreeMap::from([
    ("agents_spawn".to_string(), schema_for!(AgentsSpawnOutput)),
    ("agents_result".to_string(), schema_for!(AgentsResultOutput)),
    ("agents_list".to_string(), schema_for!(AgentsListOutput)),
    ("agents_wait".to_string(), schema_for!(AgentsWaitOutput)),
    ("agents_resume".to_string(), schema_for!(AgentsResumeOutput)),
    ("agents_status".to_string(), schema_for!(AgentsStatusOutput)),
    ("agents_stop".to_string(), schema_for!(AgentsStopOutput)),
    ("agents_import".to_string(), schema_for!(AgentsImportOutput)),
    ("check".to_string(), schema_for!(CheckOutput)),
    ("commits".to_string(), schema_for!(CommitsOutput)),
    ("commits_brief".to_string(), schema_for!(CommitsBrief)),
    ("describe".to_string(), schema_for!(DescribeOutput)),
    ("error".to_string(), schema_for!(ErrorOutput)),
    ("fixup".to_string(), schema_for!(FixupOutput)),
    ("fold".to_string(), schema_for!(FoldOutput)),
    ("install".to_string(), schema_for!(InstallOutput)),
    ("lease_adopt".to_string(), schema_for!(LeaseAdoptOutput)),
    ("lease_clean".to_string(), schema_for!(LeaseCleanOutput)),
    ("lease_reclaim".to_string(), schema_for!(LeaseReclaimOutput)),
    ("lease_trim".to_string(), schema_for!(LeaseTrimOutput)),
    ("lease_disk".to_string(), schema_for!(LeaseDiskOutput)),
    ("lease_notes".to_string(), schema_for!(LeaseNotesOutput)),
    ("notes".to_string(), schema_for!(NotesCommandOutput)),
    ("lease_get".to_string(), schema_for!(LeaseGetOutput)),
    ("lease_pick".to_string(), schema_for!(LeasePickOutput)),
    ("lease_park".to_string(), schema_for!(LeaseParkOutput)),
    ("lease_follow".to_string(), schema_for!(UpdateOutput)),
    ("lease_return".to_string(), schema_for!(LeaseReturnOutput)),
    ("lease_status".to_string(), schema_for!(LeaseStatusOutput)),
    ("lease_status_brief".to_string(), schema_for!(LeaseStatusBrief)),
    ("move_hunk".to_string(), schema_for!(MoveHunkOutput)),
    ("land".to_string(), schema_for!(LandOutput)),
    ("mark_reviewed".to_string(), schema_for!(MarkReviewedOutput)),
    ("need".to_string(), schema_for!(NeedOutput)),
    ("companion".to_string(), schema_for!(CompanionOutput)),
    ("park".to_string(), schema_for!(ParkOutput)),
    ("operation_forget".to_string(), schema_for!(OperationForgetOutput)),
    ("pick".to_string(), schema_for!(PickOutput)),
    ("review_plan".to_string(), schema_for!(ReviewPlanOutput)),
    ("push".to_string(), schema_for!(PushOutput)),
    ("reapply".to_string(), schema_for!(ReapplyOutput)),
    ("drop".to_string(), schema_for!(DropOutput)),
    ("rewrite".to_string(), schema_for!(RewriteOutput)),
    ("robot_stats".to_string(), schema_for!(RobotStatsOutput)),
    ("request_review".to_string(), schema_for!(RequestReviewOutput)),
    ("close_review".to_string(), schema_for!(CloseReviewOutput)),
    ("robot".to_string(), schema_for!(RobotOutput)),
    ("robot_wait".to_string(), schema_for!(RobotWaitOutput)),
    ("safe_push".to_string(), schema_for!(SafePushOutput)),
    ("series_list".to_string(), schema_for!(SeriesListOutput)),
    ("series_drop".to_string(), schema_for!(SeriesDropOutput)),
    ("series_archive".to_string(), schema_for!(SeriesArchiveOutput)),
    ("series_import".to_string(), schema_for!(SeriesImportOutput)),
    ("series_materialize".to_string(), schema_for!(SeriesMaterializeOutput)),
    ("series_materialize_drop".to_string(), schema_for!(SeriesMaterializeDropOutput)),
    ("squash".to_string(), schema_for!(SquashOutput)),
    ("plan".to_string(), schema_for!(PlanOutput)),
    ("status".to_string(), schema_for!(StatusOutput)),
    ("status_brief".to_string(), schema_for!(StatusBrief)),
    ("suggest".to_string(), schema_for!(SuggestOutput)),
    ("sync".to_string(), schema_for!(SyncOutput)),
    ("unapply".to_string(), schema_for!(UnapplyOutput)),
    ("unattended".to_string(), schema_for!(UnattendedOutput)),
    ("undo".to_string(), schema_for!(UndoOutput)),
    ("update".to_string(), schema_for!(UpdateOutput)),
    ("update_abort".to_string(), schema_for!(UpdateAbortOutput)),
    ("update_status".to_string(), schema_for!(UpdateStatusOutput)),
    ("version".to_string(), schema_for!(VersionOutput)),
    ("workspace".to_string(), schema_for!(WorkspaceOutput)),
  ]);
  outputs.into_iter().map(|(name, schema)| (name, with_operation_id(schema))).collect()
}

/// `schema`, of an output object, with the `operation_id` property every output carries (`bd-cli::print`), required
fn with_operation_id(mut schema: Schema) -> Schema {
  if let Some(object) = schema.as_object_mut() {
    if let Some(Value::Object(properties)) = object.get_mut("properties") {
      properties.insert(
        "operation_id".to_string(),
        json!({
          "type": "string",
          "description": "The operation of the run (a ULID): the `operation_id` of its log lines (`brd -v`), of its record in the operations registry and of its entry in the journal of the operations of the repository"
        }),
      );
    }
    match object.get_mut("required") {
      Some(Value::Array(required)) => required.push(json!("operation_id")),
      _ => drop(object.insert("required".to_string(), json!(["operation_id"]))),
    }
  }
  schema
}
