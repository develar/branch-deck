//! `brd lease notes`: where the notes of a lease of the pool are, held or returned, and those of a holder without a
//! lease, and their files; read only. `brd notes`: where the notes of the session that runs it go, those of its lease or
//! of `--holder`, made once (openspec/specs/cli/lease/spec.md, "Notes"; the core is `lease_pool::lease_notes`)

use crate::lease_command::{LeaseContext, PreservedOutput, lease_error};
use bd_core::context::Environment;
use bd_core::error::CliError;
use bd_core::output::SchemaVersion;
use domain_types::error::ErrorCode;
use git_ops::lease_slot::{LEASE_NOTES_DIR, lease_config};
use lease_pool::lease::{Pool, canonical_path, ready_slot_at};
use lease_pool::lease_notes::{
  DEFAULT_NOTES_KEEP, LeaseNotes, NotesRoots, config_pool_dir, expires_at, held_leases, is_holder_notes, note_files, notes_keep, now_seconds, open_holder_notes,
};
use schemars::JsonSchema;
use serde::Serialize;
use std::collections::HashSet;
use std::path::Path;
use std::time::Duration;

#[derive(Debug, Default, clap::Args)]
pub struct LeaseNotesArgs {
  /// The notes of this lease, held or returned
  #[arg(long, value_name = "ID", conflicts_with = "holder")]
  pub lease_id: Option<String>,
  /// The notes of every lease of this holder (`--holder` of its get), the one got last first, and the notes of this
  /// holder without a lease (`brd notes --holder`)
  #[arg(long, value_name = "LABEL")]
  pub holder: Option<String>,
  /// Also list the files of each, by path with their bytes
  #[arg(long)]
  pub list: bool,
}

/// `brd lease notes`
#[derive(Debug, Serialize, JsonSchema)]
pub struct LeaseNotesOutput {
  pub schema: SchemaVersion,
  pub repository: String,
  /// The directory of the notes of the leases of the pool, `notes` in its pool directory; the notes a brd before kept in
  /// the common dir stay there, and `path` of each names where it is
  pub root: String,
  /// How long the notes of a returned lease stay, in seconds (`branchdeck.leaseNotesKeep`, 14 days by default); 0: for
  /// ever
  pub keep_seconds: u64,
  /// The notes asked for, the lease got last first; empty when there are none
  pub notes: Vec<NotesOutput>,
  /// The notes of holders without a lease (`brd notes --holder`) asked for, made last first; omitted when there are none
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub holder_notes: Vec<HolderNotesOutput>,
}

/// The notes of a holder without a lease
#[derive(Debug, Serialize, JsonSchema)]
pub struct HolderNotesOutput {
  pub holder: String,
  /// `holder-<holder>`, for `--lease-id`
  pub id: String,
  /// The directory of the notes
  pub path: String,
  /// Unix seconds of their first `brd notes`
  pub made_at: u64,
  /// Unix seconds of their last `brd notes`
  #[serde(skip_serializing_if = "Option::is_none")]
  pub touched_at: Option<u64>,
  /// Unix seconds after which a trim or the keeper of a host deletes them at the earliest: each `brd notes` and each
  /// write in `path` moves it; omitted when kept for ever
  #[serde(skip_serializing_if = "Option::is_none")]
  pub expires_at: Option<u64>,
  /// The bytes on disk of the directory
  pub bytes: u64,
  /// With --list: the files, by path from `path`, the first 1000
  #[serde(skip_serializing_if = "Option::is_none")]
  pub files: Option<Vec<NoteFileOutput>>,
  /// With --list: there are more files than `files` names
  #[serde(default, skip_serializing_if = "std::ops::Not::not")]
  pub files_omitted: bool,
}

#[derive(Debug, Default, clap::Args)]
pub struct NotesArgs {
  /// The notes of this holder, a session without a lease (a lead in the shared checkout, an investigation), made once
  /// in the pool directory and found again by each run; its lanes may write there too. Without it, in a lease: the
  /// notes of the lease
  #[arg(long, value_name = "LABEL")]
  pub holder: Option<String>,
}

/// `brd notes`
#[derive(Debug, Serialize, JsonSchema)]
pub struct NotesCommandOutput {
  pub schema: SchemaVersion,
  pub repository: String,
  /// `--holder`, else the holder of the lease
  pub holder: String,
  /// The lease whose notes these are; omitted for the notes of a holder
  #[serde(skip_serializing_if = "Option::is_none")]
  pub lease_id: Option<String>,
  /// The directory of the notes, outside every checkout and ignored by git: write the notes, logs, patches and briefs
  /// of the session there; in a lease `notes.local` of its worktree links to it
  pub path: String,
  /// This run made the notes; false: they were there
  pub made: bool,
  /// How long the notes stay after their last use (a holder) or the return (a lease), in seconds
  /// (`branchdeck.leaseNotesKeep`, 14 days by default); 0: for ever
  pub keep_seconds: u64,
  /// Unix seconds after which a trim or the keeper of a host deletes them at the earliest: each `brd notes --holder`
  /// and each write in `path` moves it; omitted while the lease is held and when kept for ever
  #[serde(skip_serializing_if = "Option::is_none")]
  pub expires_at: Option<u64>,
}

/// The pool, its keep, the leases it holds, the pool directory of its config and the places of its notes
struct NotesPlaces {
  git_common_dir: String,
  keep: Duration,
  held: HashSet<String>,
  pool_dir: Option<std::path::PathBuf>,
  roots: NotesRoots,
}

impl NotesPlaces {
  fn of(context: &LeaseContext, environment: &Environment) -> Result<Self, CliError> {
    let git_common_dir = canonical_path(Path::new(&context.dirs.git_common_dir));
    let pool = Pool::new(Path::new(&git_common_dir));
    let config = lease_config(&context.git, &context.dirs.top_level).ok();
    let keep = config.as_ref().map_or(DEFAULT_NOTES_KEEP, |config| notes_keep(config).0);
    let held = held_leases(&pool.read().map_err(lease_error)?);
    let pool_dir = config
      .as_ref()
      .and_then(|config| config_pool_dir(config, Path::new(&git_common_dir), environment.home.as_deref()).ok());
    let roots = pool.notes_roots(pool_dir.as_deref(), environment.home.as_deref());
    Ok(Self {
      git_common_dir,
      keep,
      held,
      pool_dir,
      roots,
    })
  }

  /// The lease of the worktree of -C, when it is a leased slot
  fn own_lease(&self, context: &LeaseContext) -> Result<Option<lease_pool::lease::Lease>, CliError> {
    Ok(
      ready_slot_at(Path::new(&self.git_common_dir), &context.dirs.top_level)
        .map_err(lease_error)?
        .and_then(|slot| slot.lease),
    )
  }
}

/// The notes of `--holder`, made once in `notes` of the pool directory of the config, else of the lease of the worktree
/// of -C; `invalid_arguments` outside a lease without `--holder`, for a holder that is no plain name, for notes of that
/// name of another repository, and where the pool directory is unknown
pub fn notes(context: &LeaseContext, environment: &Environment, args: &NotesArgs) -> Result<NotesCommandOutput, CliError> {
  let places = NotesPlaces::of(context, environment)?;
  let (notes, made) = if let Some(holder) = &args.holder {
    let pool_dir = places.pool_dir.as_deref().ok_or_else(|| {
      CliError::new(
        ErrorCode::InvalidArguments,
        "The pool directory of this repository is unknown (no home, no `branchdeck.leasePool`): no place for the notes of a holder",
      )
    })?;
    open_holder_notes(&places.roots, &pool_dir.join(LEASE_NOTES_DIR), Path::new(&places.git_common_dir), holder, now_seconds()).map_err(lease_error)?
  } else {
    let not_found = || {
      CliError::new(
        ErrorCode::InvalidArguments,
        "No notes of a lease here: outside a lease (or in one without notes) name your own with `brd notes --holder <your name>`",
      )
    };
    let lease = places.own_lease(context)?.ok_or_else(not_found)?;
    (places.roots.find(&lease.id).ok_or_else(not_found)?, false)
  };
  let record = &notes.record;
  Ok(NotesCommandOutput {
    schema: SchemaVersion,
    repository: context.dirs.top_level.clone(),
    holder: record.holder.clone(),
    lease_id: (!is_holder_notes(record)).then(|| record.lease_id.clone()),
    path: notes.dir.to_string_lossy().into_owned(),
    made,
    keep_seconds: places.keep.as_secs(),
    expires_at: expires_at(record, &places.held, places.keep),
  })
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct NotesOutput {
  pub lease_id: String,
  pub holder: String,
  /// The worktree the lease held
  pub slot: String,
  #[serde(skip_serializing_if = "Option::is_none")]
  pub branch: Option<String>,
  /// The directory of the notes: `notes.local` of the worktree links to it while the lease is held
  pub path: String,
  /// Unix seconds
  pub leased_at: u64,
  /// Unix seconds of the return; omitted while the lease is held
  #[serde(skip_serializing_if = "Option::is_none")]
  pub returned_at: Option<u64>,
  /// The pool holds the lease: its notes never expire
  pub held: bool,
  /// Unix seconds after which a trim or the keeper of a host deletes them; omitted while held and when kept for ever
  #[serde(skip_serializing_if = "Option::is_none")]
  pub expires_at: Option<u64>,
  /// The bytes on disk of the directory
  pub bytes: u64,
  /// The local changes of the idle lease that a get or a reclaim preserved here as patches before it took the slot
  #[serde(skip_serializing_if = "Option::is_none")]
  pub preserved: Option<PreservedOutput>,
  /// Unix seconds of that preserve: the notes expire `keep_seconds` after it at the earliest
  #[serde(skip_serializing_if = "Option::is_none")]
  pub preserved_at: Option<u64>,
  /// With --list: the files, by path from `path`, the first 1000
  #[serde(skip_serializing_if = "Option::is_none")]
  pub files: Option<Vec<NoteFileOutput>>,
  /// With --list: there are more files than `files` names
  #[serde(default, skip_serializing_if = "std::ops::Not::not")]
  pub files_omitted: bool,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct NoteFileOutput {
  pub path: String,
  pub bytes: u64,
}

/// The notes of `--lease-id`, of `--holder`, without either of the lease of the worktree of -C (when it is a leased slot),
/// else of every lease of the pool
pub fn lease_notes(context: &LeaseContext, environment: &Environment, args: &LeaseNotesArgs) -> Result<LeaseNotesOutput, CliError> {
  let places = NotesPlaces::of(context, environment)?;
  let own = if args.lease_id.is_none() && args.holder.is_none() {
    places.own_lease(context)?.map(|lease| lease.id)
  } else {
    None
  };
  let NotesPlaces { keep, held, pool_dir, roots, .. } = places;
  let found: Vec<LeaseNotes> = match (args.lease_id.as_deref().or(own.as_deref()), &args.holder) {
    (Some(lease_id), _) => roots.find(lease_id).into_iter().collect(),
    (None, Some(holder)) => roots.all().into_iter().filter(|notes| notes.record.holder == *holder).collect(),
    (None, None) => roots.all(),
  };
  // the notes of a holder have no slot: an array of their own keeps `slot` and `held` of each lease
  let (holders, leases): (Vec<LeaseNotes>, Vec<LeaseNotes>) = found.into_iter().partition(|notes| is_holder_notes(&notes.record));
  Ok(LeaseNotesOutput {
    schema: SchemaVersion,
    repository: context.dirs.top_level.clone(),
    root: pool_dir
      .map(|dir| dir.join(LEASE_NOTES_DIR))
      .or_else(|| roots.places().next().map(Path::to_path_buf))
      .unwrap_or_default()
      .to_string_lossy()
      .into_owned(),
    keep_seconds: keep.as_secs(),
    notes: leases.iter().map(|notes| notes_output(notes, &held, keep, args.list)).collect(),
    holder_notes: holders.iter().map(|notes| holder_notes_output(notes, &held, keep, args.list)).collect(),
  })
}

/// With `list`, the files of `dir` (`note_files`) and whether there are more
fn listed_files(dir: &Path, list: bool) -> (Option<Vec<NoteFileOutput>>, bool) {
  if !list {
    return (None, false);
  }
  let (files, more) = note_files(dir);
  (
    Some(
      files
        .into_iter()
        .map(|file| NoteFileOutput {
          path: file.path,
          bytes: file.bytes,
        })
        .collect(),
    ),
    more,
  )
}

fn holder_notes_output(notes: &LeaseNotes, held: &HashSet<String>, keep: Duration, list: bool) -> HolderNotesOutput {
  let record = &notes.record;
  let (files, files_omitted) = listed_files(&notes.dir, list);
  HolderNotesOutput {
    holder: record.holder.clone(),
    id: record.lease_id.clone(),
    path: notes.dir.to_string_lossy().into_owned(),
    made_at: record.leased_at,
    touched_at: record.touched_at,
    expires_at: expires_at(record, held, keep),
    bytes: notes.bytes(),
    files,
    files_omitted,
  }
}

fn notes_output(notes: &LeaseNotes, held: &HashSet<String>, keep: Duration, list: bool) -> NotesOutput {
  let record = &notes.record;
  let (files, files_omitted) = listed_files(&notes.dir, list);
  NotesOutput {
    lease_id: record.lease_id.clone(),
    holder: record.holder.clone(),
    slot: record.slot.clone(),
    branch: record.branch.clone(),
    path: notes.dir.to_string_lossy().into_owned(),
    leased_at: record.leased_at,
    returned_at: record.returned_at,
    held: held.contains(&record.lease_id),
    expires_at: expires_at(record, held, keep),
    bytes: notes.bytes(),
    preserved: record.preserved.as_ref().map(|preserved| PreservedOutput {
      // the expiry of the notes as it is now
      expires_at: expires_at(record, held, keep),
      ..PreservedOutput::of(preserved)
    }),
    preserved_at: record.preserved_at,
    files,
    files_omitted,
  }
}
