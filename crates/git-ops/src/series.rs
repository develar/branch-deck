//! Isolated commit series (`refs/branch-deck/series/<name>`): annotated tag objects pointing to a series tip commit,
//! invisible to `git branch` and `git tag`, protected from `git gc`, and peelable by `git merge-base` and
//! `git rev-list`. Previous revisions live in `refs/branch-deck/series-history/<name>/<rev>` while the series is
//! active and are deleted atomically with the active ref on drop or archive (`refs/branch-deck/archive/<YYYY-MM>/<name>`).
//!
//! Every ref write goes through one [`RefTransaction`] with compare-and-swap on the read old values.

use crate::commit_chain::{ChainCommit, CommitChain};
use crate::commit_signing::commit_signing;
use crate::commit_writer::{current_committer, read_raw_commits};
use crate::copy_commit::virtual_message_of;
use crate::merge_memo::MergeOutcome;
use crate::patch_equivalents::patch_equivalents;
use crate::ref_transaction::RefTransaction;
use crate::revs::{is_object_id, merge_base, ref_tips};
use anyhow::{Result, anyhow, bail};
use bstr::ByteSlice;
use git_executor::concurrency::ProcessPermits;
use git_executor::git_command_executor::GitCommandExecutor;
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write as _;
use sync_utils::commit_subject::stripped_subject;

/// Active isolated series refs: `refs/branch-deck/series/<name>`
pub const SERIES_REFS: &str = "refs/branch-deck/series/";
/// Previous revision snapshots of active series: `refs/branch-deck/series-history/<name>/<rev>`
pub const SERIES_HISTORY_REFS: &str = "refs/branch-deck/series-history/";
/// Archived series refs: `refs/branch-deck/archive/<YYYY-MM>/<name>`
pub const SERIES_ARCHIVE_REFS: &str = "refs/branch-deck/archive/";
/// Materialized merge-queue candidate refs: `refs/branch-deck/queue-candidates/<name>`
pub const QUEUE_CANDIDATE_REFS: &str = "refs/branch-deck/queue-candidates/";
/// `git log --not` glob that excludes commits reachable from any active series
pub const SERIES_GLOB: &str = "--glob=refs/branch-deck/series/*";

const PARK_OP: &str = "series-park";
const DROP_OP: &str = "series-drop";
const ARCHIVE_OP: &str = "series-archive";
const IMPORT_OP: &str = "series-import";
const MATERIALIZE_OP: &str = "series-materialize";
const MATERIALIZE_DROP_OP: &str = "series-materialize-drop";
const EMPTY_TREE_SHA1: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";

const FOR_EACH_REF_FORMAT: &str = "--format=%1e%(refname)%00%(objecttype)%00%(objectname)%00%(*objectname)%00%(*subject)%00%(subject)%00%(contents)";

/// Structured refusal of a series git operation
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SeriesError {
  #[error("invalid series name {0:?}: must be a valid git ref component without leading/trailing '/' or '..'")]
  InvalidName(String),
  #[error("no active series named {0:?}")]
  UnknownSeries(String),
  #[error(
    "invalid revision {requested} for active series {name:?} (current rev is {current}): revision must be greater than {current} unless re-importing the same commit at rev {current}"
  )]
  InvalidRevision { name: String, requested: u32, current: u32 },
  #[error("invalid candidate ref {0:?}: must be a valid git ref under \"{QUEUE_CANDIDATE_REFS}\" without leading/trailing '/' or '..'")]
  InvalidCandidateRef(String),
}

/// Full ref of active series `name`
#[must_use]
pub fn series_ref(name: &str) -> String {
  format!("{SERIES_REFS}{name}")
}

/// The series whose active ref `rev` names, in full (`refs/branch-deck/series/<name>`) or as git completes it
/// (`branch-deck/series/<name>`); `None` for any other revision, also one that only starts at the ref (`<ref>~1`)
#[must_use]
pub fn series_of_ref(rev: &str) -> Option<&str> {
  let name = rev.strip_prefix(SERIES_REFS).or_else(|| rev.strip_prefix(SERIES_REFS.strip_prefix("refs/")?))?;
  validate_series_name(name).is_ok().then_some(name)
}

/// Ref prefix of the history entries of series `name`
#[must_use]
pub fn series_history_prefix(name: &str) -> String {
  format!("{SERIES_HISTORY_REFS}{name}/")
}

/// Full ref of historical revision `rev` of series `name`
#[must_use]
pub fn series_history_ref(name: &str, rev: u32) -> String {
  format!("{SERIES_HISTORY_REFS}{name}/{rev}")
}

/// Full ref of archived series `name` in `year_month` (`YYYY-MM`)
#[must_use]
pub fn series_archive_ref(year_month: &str, name: &str) -> String {
  format!("{SERIES_ARCHIVE_REFS}{year_month}/{name}")
}

/// Validate `name` for use in `refs/branch-deck/{series,series-history,archive}`
///
/// # Errors
/// [`SeriesError::InvalidName`] when `name` is empty or cannot form valid git refs
pub fn validate_series_name(name: &str) -> Result<()> {
  if name.is_empty() || name.starts_with('/') || name.ends_with('/') || name.contains("//") || name.contains("..") || name.bytes().any(|byte| byte <= 0x20 || byte == 0x7f) {
    bail!(SeriesError::InvalidName(name.to_string()));
  }
  for full in [series_ref(name), series_history_ref(name, 1), series_archive_ref("2000-01", name)] {
    if gix_validate::reference::name(full.as_bytes().as_bstr()).is_err() {
      bail!(SeriesError::InvalidName(name.to_string()));
    }
  }
  Ok(())
}

/// Validate `git_ref` for use under `refs/branch-deck/queue-candidates/`
///
/// # Errors
/// [`SeriesError::InvalidCandidateRef`] when `git_ref` is outside [`QUEUE_CANDIDATE_REFS`] or is not a valid git ref
pub fn validate_candidate_ref(git_ref: &str) -> Result<()> {
  let Some(suffix) = git_ref.strip_prefix(QUEUE_CANDIDATE_REFS) else {
    bail!(SeriesError::InvalidCandidateRef(git_ref.to_string()));
  };
  if suffix.is_empty()
    || suffix.starts_with('/')
    || suffix.ends_with('/')
    || suffix.contains("//")
    || suffix.contains("..")
    || suffix.bytes().any(|byte| byte <= 0x20 || byte == 0x7f)
  {
    bail!(SeriesError::InvalidCandidateRef(git_ref.to_string()));
  }
  if gix_validate::reference::name(git_ref.as_bytes().as_bstr()).is_err() {
    bail!(SeriesError::InvalidCandidateRef(git_ref.to_string()));
  }
  Ok(())
}

/// A historical revision ref stored under `refs/branch-deck/series-history/<name>/<rev>`
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeriesHistoryEntry {
  pub rev: u32,
  pub git_ref: String,
  pub oid: String,
}

/// An active series as stored in `refs/branch-deck/series/<name>`
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeriesEntry {
  pub name: String,
  pub git_ref: String,
  /// Object id the ref points to directly (the annotated tag object, or commit if lightweight)
  pub ref_oid: String,
  /// Peeled commit id
  pub commit_sha: String,
  pub rev: u32,
  pub base_sha: String,
  pub updated_at: String,
  pub subject: String,
  /// Historical revisions sorted ascending by `rev`
  pub history: Vec<SeriesHistoryEntry>,
}

/// How an active series relates to the requested `--base` ref
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeriesLanded {
  /// Neither an ancestor nor patch-equivalent to commits on base
  NotLanded,
  /// Every commit of the series is reachable from base (`ahead == 0`)
  Ancestor,
  /// Every commit ahead of base has a patch-equivalent commit on base
  PatchEquivalent,
}

impl Serialize for SeriesLanded {
  fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
    match self {
      Self::NotLanded => serializer.serialize_bool(false),
      Self::Ancestor => serializer.serialize_str("ancestor"),
      Self::PatchEquivalent => serializer.serialize_str("patch_equivalent"),
    }
  }
}

#[cfg(feature = "schemars")]
impl schemars::JsonSchema for SeriesLanded {
  fn schema_name() -> std::borrow::Cow<'static, str> {
    std::borrow::Cow::Borrowed("SeriesLanded")
  }

  fn json_schema(_generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
    schemars::json_schema!({
      "oneOf": [
        { "const": false },
        { "const": "ancestor" },
        { "const": "patch_equivalent" }
      ]
    })
  }
}

/// One active series listed against a base commit (`brd series list`)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedSeries {
  pub name: String,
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

/// Result of parking or importing a series
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParkedSeries {
  pub name: String,
  pub git_ref: String,
  pub rev: u32,
  pub commit_sha: String,
  pub base_sha: String,
  pub updated_at: String,
  pub previous_rev: Option<u32>,
  pub previous_commit_sha: Option<String>,
  pub history_ref: Option<String>,
}

/// Result of dropping an active series
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DroppedSeries {
  pub name: String,
  pub git_ref: String,
  pub commit_sha: String,
  pub rev: u32,
  pub dropped_history_revs: Vec<u32>,
}

/// Result of archiving an active series
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchivedSeries {
  pub name: String,
  pub git_ref: String,
  pub archive_ref: String,
  pub commit_sha: String,
  pub rev: u32,
  pub dropped_history_revs: Vec<u32>,
}

/// Read all active series and their history refs in one `for-each-ref` call, sorted by name
///
/// # Errors
/// When git fails to list the series refs
pub fn read_series_refs(git_executor: &GitCommandExecutor, repo_path: &str) -> Result<Vec<SeriesEntry>> {
  let output = git_executor
    .cmd(&["for-each-ref", FOR_EACH_REF_FORMAT, SERIES_REFS, SERIES_HISTORY_REFS], repo_path)
    .bytes()?;
  Ok(parse_series_listing(&output, None).0)
}

/// Read one active series `name` and its history refs in one `for-each-ref` call
///
/// # Errors
/// [`SeriesError::InvalidName`] or a git failure
pub fn read_series_entry(git_executor: &GitCommandExecutor, repo_path: &str, name: &str) -> Result<Option<SeriesEntry>> {
  validate_series_name(name)?;
  let active = series_ref(name);
  let history = series_history_prefix(name);
  let output = git_executor.cmd(&["for-each-ref", FOR_EACH_REF_FORMAT, &active, &history], repo_path).bytes()?;
  Ok(parse_series_listing(&output, None).0.into_iter().find(|entry| entry.name == name))
}

/// Parse the output of `for-each-ref` with [`FOR_EACH_REF_FORMAT`], optionally capturing the raw unpeeled object id
/// of one exact ref `extra_ref` in the same pass
fn parse_series_listing(output: &[u8], extra_ref: Option<&str>) -> (Vec<SeriesEntry>, Option<String>) {
  let mut entries: BTreeMap<String, SeriesEntry> = BTreeMap::new();
  let mut histories: HashMap<String, Vec<SeriesHistoryEntry>> = HashMap::new();
  let mut extra_oid = None;
  for raw_record in output.split(|&byte| byte == 0x1e) {
    if raw_record.is_empty() {
      continue;
    }
    let record = raw_record.strip_suffix(b"\r\n").or_else(|| raw_record.strip_suffix(b"\n")).unwrap_or(raw_record);
    let mut fields = record.splitn(7, |&byte| byte == 0);
    let (Some(refname), Some(objecttype), Some(objectname), Some(peeled_oid), Some(peeled_subject), Some(subject), Some(contents)) =
      (fields.next(), fields.next(), fields.next(), fields.next(), fields.next(), fields.next(), fields.next())
    else {
      continue;
    };
    let refname = String::from_utf8_lossy(refname);
    if extra_ref == Some(refname.as_ref()) {
      extra_oid = Some(String::from_utf8_lossy(objectname).into_owned());
    }
    if let Some(name) = refname.strip_prefix(SERIES_REFS) {
      let objecttype = String::from_utf8_lossy(objecttype);
      let ref_oid = String::from_utf8_lossy(objectname).into_owned();
      let peeled_oid = String::from_utf8_lossy(peeled_oid);
      let commit_sha = if objecttype == "tag" && !peeled_oid.is_empty() {
        peeled_oid.into_owned()
      } else {
        ref_oid.clone()
      };
      let commit_subject = if objecttype == "tag" {
        String::from_utf8_lossy(peeled_subject).into_owned()
      } else {
        String::from_utf8_lossy(subject).into_owned()
      };
      let contents = String::from_utf8_lossy(contents);
      let trailers = parse_trailers(&contents);
      entries.insert(
        name.to_string(),
        SeriesEntry {
          name: name.to_string(),
          git_ref: refname.into_owned(),
          ref_oid,
          commit_sha,
          rev: trailers.rev.unwrap_or(1),
          base_sha: trailers.base_sha,
          updated_at: trailers.updated_at,
          subject: commit_subject,
          history: Vec::new(),
        },
      );
    } else if let Some(rest) = refname.strip_prefix(SERIES_HISTORY_REFS)
      && let Some((name, rev_str)) = rest.rsplit_once('/')
      && let Ok(rev) = rev_str.parse::<u32>()
    {
      histories.entry(name.to_string()).or_default().push(SeriesHistoryEntry {
        rev,
        git_ref: refname.into_owned(),
        oid: String::from_utf8_lossy(objectname).into_owned(),
      });
    }
  }
  for (name, entry) in &mut entries {
    if let Some(mut history) = histories.remove(name) {
      history.sort_unstable_by_key(|item| item.rev);
      entry.history = history;
    }
  }
  (entries.into_values().collect(), extra_oid)
}

#[derive(Default)]
struct ParsedTrailers {
  rev: Option<u32>,
  base_sha: String,
  updated_at: String,
}

fn parse_trailers(contents: &str) -> ParsedTrailers {
  let mut parsed = ParsedTrailers::default();
  for line in contents.lines() {
    let line = line.trim();
    if let Some(value) = line.strip_prefix("Brd-Rev:") {
      parsed.rev = value.trim().parse::<u32>().ok();
    } else if let Some(value) = line.strip_prefix("Brd-Base:") {
      parsed.base_sha = value.trim().to_string();
    } else if let Some(value) = line.strip_prefix("Brd-Updated-At:") {
      parsed.updated_at = value.trim().to_string();
    }
  }
  parsed
}

/// Commits in `base_oid..head_oid`, oldest first (`rev-list --reverse`)
///
/// # Errors
/// When `base_oid` or `head_oid` is not a full commit id or git fails
pub fn commits_in_range(git_executor: &GitCommandExecutor, repo_path: &str, base_oid: &str, head_oid: &str) -> Result<Vec<String>> {
  if !is_object_id(base_oid) || !is_object_id(head_oid) {
    bail!("commits_in_range expects full object ids, got {base_oid:?}..{head_oid:?}");
  }
  let range = format!("{base_oid}..{head_oid}");
  git_executor.execute_command_lines(&["rev-list", "--reverse", &range], repo_path)
}

/// Linear non-merge commits reachable from `tip_oid` that are neither in `base_oid` nor patch-equivalent to a commit in
/// `base_oid`, oldest first (`rev-list --reverse --no-merges --cherry-pick --right-only <base>...<tip>`). When
/// `exclude_oid` is provided (from an explicit `<from>..<to>` range), commits reachable from `exclude_oid` are also
/// excluded.
///
/// # Errors
/// When any object id is not a full commit id or git fails
pub fn linear_unlanded_commits(git_executor: &GitCommandExecutor, repo_path: &str, base_oid: &str, tip_oid: &str, exclude_oid: Option<&str>) -> Result<Vec<String>> {
  if !is_object_id(base_oid) || !is_object_id(tip_oid) || exclude_oid.is_some_and(|oid| !is_object_id(oid)) {
    bail!("linear_unlanded_commits expects full object ids, got base={base_oid:?}, tip={tip_oid:?}, exclude={exclude_oid:?}");
  }
  let range = format!("{base_oid}...{tip_oid}");
  let exclude = exclude_oid.filter(|oid| *oid != base_oid).map(|oid| format!("^{oid}"));
  let mut args = vec!["rev-list", "--reverse", "--no-merges", "--cherry-pick", "--right-only", &range];
  if let Some(exclude) = exclude.as_deref() {
    args.push(exclude);
  }
  git_executor.execute_command_lines(&args, repo_path)
}

/// `(behind, ahead)` of `head_oid` relative to `base_oid` (`rev-list --left-right --count <base>...<head>`)
fn left_right_count(git_executor: &GitCommandExecutor, repo_path: &str, base_oid: &str, head_oid: &str) -> Result<(u32, u32)> {
  let range = format!("{base_oid}...{head_oid}");
  let output = git_executor.execute_command(&["rev-list", "--left-right", "--count", &range], repo_path)?;
  let mut parts = output.split_whitespace();
  let (Some(behind), Some(ahead), None) = (parts.next(), parts.next(), parts.next()) else {
    bail!("unexpected rev-list --left-right --count output: {output:?}");
  };
  Ok((behind.parse()?, ahead.parse()?))
}

/// Where the tip of a series stands against the base
struct SeriesPlace {
  ahead: u32,
  behind: u32,
  /// The merge base and the commits of `base..tip`, for a series and a base that both have commits of their own
  unmatched: Option<(String, Vec<String>)>,
}

fn series_place(git_executor: &GitCommandExecutor, repo_path: &str, base_oid: &str, tip: &str) -> Result<SeriesPlace> {
  let (behind, ahead) = left_right_count(git_executor, repo_path, base_oid, tip)?;
  let mut unmatched = None;
  if ahead > 0
    && behind > 0
    && let Some(merge_base) = merge_base(git_executor, repo_path, base_oid, tip)?
  {
    let commits = commits_in_range(git_executor, repo_path, base_oid, tip)?;
    if !commits.is_empty() {
      unmatched = Some((merge_base, commits));
    }
  }
  Ok(SeriesPlace { ahead, behind, unmatched })
}

/// List all active series with `ahead`, `behind`, and `landed` classified against `base_oid`
///
/// # Errors
/// When `base_oid` is invalid or git fails
pub fn list_series(git_executor: &GitCommandExecutor, repo_path: &str, base_oid: &str) -> Result<Vec<ListedSeries>> {
  if !is_object_id(base_oid) {
    bail!("list_series expects a full commit id for base, got {base_oid:?}");
  }
  let entries = read_series_refs(git_executor, repo_path)?;
  if entries.is_empty() {
    return Ok(Vec::new());
  }

  // each series asks git for itself, so their questions run side by side
  let permits = ProcessPermits::for_operation();
  let places = permits.map(&entries, |entry| {
    let _permit = permits.acquire();
    series_place(git_executor, repo_path, base_oid, &entry.commit_sha)
  });

  let mut listed = Vec::with_capacity(entries.len());
  // non-ancestor series grouped by their merge-base with `base_oid`: `(index in listed, commits in base_oid..tip)`
  let mut by_merge_base: BTreeMap<String, Vec<(usize, Vec<String>)>> = BTreeMap::new();
  for (entry, place) in entries.into_iter().zip(places) {
    let SeriesPlace { ahead, behind, unmatched } = place?;
    // if base hasn't moved past the merge base, there are no commits on it to match against
    if let Some((merge_base, commits)) = unmatched
      && merge_base != base_oid
    {
      by_merge_base.entry(merge_base).or_default().push((listed.len(), commits));
    }
    listed.push(ListedSeries {
      name: entry.name,
      git_ref: entry.git_ref,
      commit_sha: entry.commit_sha,
      rev: entry.rev,
      base_sha: entry.base_sha,
      ahead,
      behind,
      landed: if ahead == 0 { SeriesLanded::Ancestor } else { SeriesLanded::NotLanded },
      subject: entry.subject,
      updated_at: entry.updated_at,
      history_revs: entry.history.into_iter().map(|item| item.rev).collect(),
    });
  }

  let groups: Vec<_> = by_merge_base.into_iter().collect();
  let found = permits.map(&groups, |(merge_base, group)| {
    let _permit = permits.acquire();
    let commits: Vec<&str> = group.iter().flat_map(|(_, commits)| commits.iter().map(String::as_str)).collect();
    patch_equivalents(git_executor, repo_path, &commits, &[base_oid, &format!("^{merge_base}")])
  });
  for ((_, group), found) in groups.into_iter().zip(found) {
    let found = found?;
    for (index, commits) in group {
      if commits.iter().all(|commit| found.equivalents.contains_key(commit)) {
        listed[index].landed = SeriesLanded::PatchEquivalent;
      }
    }
  }

  Ok(listed)
}

/// Write an annotated tag object pointing to `commit_sha` with the series metadata trailers (`git mktag`)
fn create_series_tag(git_executor: &GitCommandExecutor, repo_path: &str, name: &str, commit_sha: &str, rev: u32, base_sha: &str, updated_at: &str) -> Result<String> {
  let tagger = current_committer(git_executor, repo_path)?;
  let mut payload = String::with_capacity(256);
  let _ = writeln!(payload, "object {commit_sha}");
  let _ = writeln!(payload, "type commit");
  let _ = writeln!(payload, "tag {name}");
  let _ = writeln!(payload, "tagger {tagger}");
  let _ = writeln!(payload);
  let _ = writeln!(payload, "series {name} rev {rev}");
  let _ = writeln!(payload);
  let _ = writeln!(payload, "Brd-Series: {name}");
  let _ = writeln!(payload, "Brd-Rev: {rev}");
  if !base_sha.is_empty() {
    let _ = writeln!(payload, "Brd-Base: {base_sha}");
  }
  let _ = writeln!(payload, "Brd-Updated-At: {updated_at}");

  let tag_oid = git_executor.cmd(&["mktag"], repo_path).stdin(payload.as_bytes()).text()?;
  let tag_oid = tag_oid.trim().to_string();
  if !is_object_id(&tag_oid) {
    bail!("git mktag returned an unexpected object id: {tag_oid:?}");
  }
  Ok(tag_oid)
}

/// Atomically park `commit_sha` into `refs/branch-deck/series/<name>`, saving the previous revision (if any) into
/// `refs/branch-deck/series-history/<name>/<prev_rev>`
///
/// # Errors
/// [`SeriesError::InvalidName`], [`crate::commit_writer::NoIdentity`], or a CAS/git error
pub fn park_series(git_executor: &GitCommandExecutor, repo_path: &str, name: &str, commit_sha: &str, base_sha: &str, updated_at: &str) -> Result<ParkedSeries> {
  write_series(git_executor, repo_path, name, commit_sha, base_sha, None, updated_at, PARK_OP)
}

/// Atomically import `commit_sha` into `refs/branch-deck/series/<name>` with an optional explicit revision number
///
/// # Errors
/// [`SeriesError::InvalidName`], [`crate::commit_writer::NoIdentity`], or a CAS/git error
pub fn import_series(
  git_executor: &GitCommandExecutor,
  repo_path: &str,
  name: &str,
  commit_sha: &str,
  base_sha: &str,
  rev_override: Option<u32>,
  updated_at: &str,
) -> Result<ParkedSeries> {
  write_series(git_executor, repo_path, name, commit_sha, base_sha, rev_override, updated_at, IMPORT_OP)
}

/// Next revision number that `park_series` would assign to `name` (read-only helper for `--dry-run`)
///
/// # Errors
/// [`SeriesError::InvalidName`] or a git failure
pub fn next_series_rev(git_executor: &GitCommandExecutor, repo_path: &str, name: &str) -> Result<(u32, Option<SeriesEntry>)> {
  let existing = read_series_entry(git_executor, repo_path, name)?;
  let rev = match &existing {
    Some(entry) => next_rev_after(entry),
    None => 1,
  };
  Ok((rev, existing))
}

fn next_rev_after(entry: &SeriesEntry) -> u32 {
  let max_history = entry.history.iter().map(|item| item.rev).max().unwrap_or(0);
  entry.rev.max(max_history).saturating_add(1)
}

#[expect(clippy::too_many_arguments, reason = "shared core for park_series and import_series")]
fn write_series(
  git_executor: &GitCommandExecutor,
  repo_path: &str,
  name: &str,
  commit_sha: &str,
  base_sha: &str,
  rev_override: Option<u32>,
  updated_at: &str,
  operation: &str,
) -> Result<ParkedSeries> {
  validate_series_name(name)?;
  if !is_object_id(commit_sha) {
    bail!("series target must be a full commit id, got {commit_sha:?}");
  }
  let existing = read_series_entry(git_executor, repo_path, name)?;
  let rev = match rev_override {
    Some(0) => bail!("series revision must be >= 1"),
    Some(explicit) => explicit,
    None => existing.as_ref().map_or(1, next_rev_after),
  };
  let git_ref = series_ref(name);

  if let Some(old) = &existing {
    if rev == old.rev && old.commit_sha == commit_sha {
      // Idempotent re-import of the exact active revision: never write a colliding series-history/<name>/<rev>
      if base_sha.is_empty() || old.base_sha == base_sha {
        return Ok(ParkedSeries {
          name: old.name.clone(),
          git_ref,
          rev: old.rev,
          commit_sha: old.commit_sha.clone(),
          base_sha: old.base_sha.clone(),
          updated_at: old.updated_at.clone(),
          previous_rev: None,
          previous_commit_sha: None,
          history_ref: None,
        });
      }
      let tag_oid = create_series_tag(git_executor, repo_path, name, commit_sha, rev, base_sha, updated_at)?;
      let mut tx = RefTransaction::new();
      tx.update(&git_ref, &tag_oid, Some(&old.ref_oid));
      tx.commit(git_executor, repo_path, operation)?;
      return Ok(ParkedSeries {
        name: name.to_string(),
        git_ref,
        rev,
        commit_sha: commit_sha.to_string(),
        base_sha: base_sha.to_string(),
        updated_at: updated_at.to_string(),
        previous_rev: None,
        previous_commit_sha: None,
        history_ref: None,
      });
    }
    if rev <= old.rev || old.history.iter().any(|item| item.rev == rev) {
      bail!(SeriesError::InvalidRevision {
        name: name.to_string(),
        requested: rev,
        current: old.rev,
      });
    }
  }

  let tag_oid = create_series_tag(git_executor, repo_path, name, commit_sha, rev, base_sha, updated_at)?;

  let mut tx = RefTransaction::new();
  let mut previous_rev = None;
  let mut previous_commit_sha = None;
  let mut history_ref = None;

  if let Some(old) = existing {
    tx.update(&git_ref, &tag_oid, Some(&old.ref_oid));
    let hist = series_history_ref(name, old.rev);
    let already_recorded = old.history.iter().any(|item| item.rev == old.rev);
    if !already_recorded {
      tx.create(&hist, &old.commit_sha);
      history_ref = Some(hist);
    }
    previous_rev = Some(old.rev);
    previous_commit_sha = Some(old.commit_sha);
  } else {
    tx.create(&git_ref, &tag_oid);
  }
  tx.commit(git_executor, repo_path, operation)?;

  Ok(ParkedSeries {
    name: name.to_string(),
    git_ref,
    rev,
    commit_sha: commit_sha.to_string(),
    base_sha: base_sha.to_string(),
    updated_at: updated_at.to_string(),
    previous_rev,
    previous_commit_sha,
    history_ref,
  })
}

fn delete_active_and_history(tx: &mut RefTransaction, entry: &SeriesEntry) -> Vec<u32> {
  tx.delete(&entry.git_ref, Some(&entry.ref_oid));
  let mut dropped = Vec::with_capacity(entry.history.len());
  for item in &entry.history {
    tx.delete(&item.git_ref, Some(&item.oid));
    dropped.push(item.rev);
  }
  dropped
}

/// Atomically delete `refs/branch-deck/series/<name>` and all `refs/branch-deck/series-history/<name>/*`
///
/// # Errors
/// [`SeriesError::InvalidName`], [`SeriesError::UnknownSeries`], or a CAS/git error
pub fn drop_series(git_executor: &GitCommandExecutor, repo_path: &str, name: &str) -> Result<DroppedSeries> {
  validate_series_name(name)?;
  let entry = read_series_entry(git_executor, repo_path, name)?.ok_or_else(|| anyhow!(SeriesError::UnknownSeries(name.to_string())))?;

  let mut tx = RefTransaction::new();
  let dropped_history_revs = delete_active_and_history(&mut tx, &entry);
  tx.commit(git_executor, repo_path, DROP_OP)?;

  Ok(DroppedSeries {
    name: entry.name,
    git_ref: entry.git_ref,
    commit_sha: entry.commit_sha,
    rev: entry.rev,
    dropped_history_revs,
  })
}

/// Atomically record `refs/branch-deck/archive/<year_month>/<name>` at the series commit SHA and delete
/// `refs/branch-deck/series/<name>` plus all `refs/branch-deck/series-history/<name>/*`
///
/// # Errors
/// [`SeriesError::InvalidName`], [`SeriesError::UnknownSeries`], or a CAS/git error
pub fn archive_series(git_executor: &GitCommandExecutor, repo_path: &str, name: &str, year_month: &str) -> Result<ArchivedSeries> {
  validate_series_name(name)?;
  let active = series_ref(name);
  let history = series_history_prefix(name);
  let archive_ref = series_archive_ref(year_month, name);
  let output = git_executor
    .cmd(&["for-each-ref", FOR_EACH_REF_FORMAT, &active, &history, &archive_ref], repo_path)
    .bytes()?;
  let (entries, existing_archive) = parse_series_listing(&output, Some(&archive_ref));
  let entry = entries
    .into_iter()
    .find(|entry| entry.name == name)
    .ok_or_else(|| anyhow!(SeriesError::UnknownSeries(name.to_string())))?;

  let mut tx = RefTransaction::new();
  match existing_archive {
    Some(old_oid) => {
      tx.update(&archive_ref, &entry.commit_sha, Some(&old_oid));
    }
    None => {
      tx.create(&archive_ref, &entry.commit_sha);
    }
  }
  let dropped_history_revs = delete_active_and_history(&mut tx, &entry);
  tx.commit(git_executor, repo_path, ARCHIVE_OP)?;

  Ok(ArchivedSeries {
    name: entry.name,
    git_ref: entry.git_ref,
    archive_ref,
    commit_sha: entry.commit_sha,
    rev: entry.rev,
    dropped_history_revs,
  })
}

/// One ordered series (or rev range) to replay onto a candidate base in [`materialize_series`]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MaterializeSeriesInput {
  /// Caller-provided label (series name, SHA, or rev range) echoed in `applied_series` / `failed_series`
  pub label: String,
  /// Linear non-merge commit SHAs to replay, oldest first
  pub commits: Vec<String>,
}

/// Outcome of [`materialize_series`]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MaterializeOutcome {
  Ok {
    base_sha: String,
    candidate_sha: String,
    candidate_ref: String,
    applied_series: Vec<String>,
  },
  Conflict {
    base_sha: String,
    candidate_ref: String,
    applied_series: Vec<String>,
    failed_series: String,
    conflicts: Vec<String>,
  },
}

/// Result of [`drop_materialized_ref`]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DroppedMaterializedRef {
  pub candidate_ref: String,
  /// Whether the ref existed and was deleted (`false` when already absent)
  pub deleted: bool,
  pub previous_sha: Option<String>,
}

fn write_candidate_ref(git_executor: &GitCommandExecutor, repo_path: &str, candidate_ref: &str, target_oid: &str, existing_oid: Option<&str>) -> Result<()> {
  let mut tx = RefTransaction::new();
  match existing_oid {
    Some(old) => {
      tx.update(candidate_ref, target_oid, Some(old));
    }
    None => {
      tx.create(candidate_ref, target_oid);
    }
  }
  tx.commit(git_executor, repo_path, MATERIALIZE_OP)
}

fn read_ref_oid(git_executor: &GitCommandExecutor, repo_path: &str, git_ref: &str) -> Result<Option<String>> {
  Ok(ref_tips(git_executor, repo_path, &[git_ref])?.remove(git_ref))
}

fn parse_ident(raw: &str) -> Result<(&str, &str, u32, &str)> {
  let (name, rest) = raw.split_once(" <").ok_or_else(|| anyhow!("malformed git ident (missing '<'): {raw:?}"))?;
  let (email, rest) = rest.split_once("> ").ok_or_else(|| anyhow!("malformed git ident (missing '>'): {raw:?}"))?;
  let mut parts = rest.split_whitespace();
  let timestamp = parts
    .next()
    .ok_or_else(|| anyhow!("malformed git ident (missing timestamp): {raw:?}"))?
    .parse::<u32>()
    .map_err(|error| anyhow!("malformed git ident timestamp in {raw:?}: {error}"))?;
  let timezone = parts.next().unwrap_or("+0000");
  Ok((name, email, timestamp, timezone))
}

/// Replay `series` linearly in memory onto `base_sha` using [`CommitChain`] (`merge-tree --stdin` + `fast-import`, zero
/// working tree writes, zero git hooks) and pin the resulting commit to `candidate_ref` under
/// `refs/branch-deck/queue-candidates/` in one CAS [`RefTransaction`].
///
/// On the first conflicting commit, returns [`MaterializeOutcome::Conflict`] with the series applied before it, the
/// failing series label, and the conflicting paths, without writing `candidate_ref`.
///
/// # Errors
/// [`SeriesError::InvalidCandidateRef`], invalid object id, signing error, or a CAS/git error
pub fn materialize_series(
  git_executor: &GitCommandExecutor,
  repo_path: &str,
  base_sha: &str,
  candidate_ref: &str,
  series: &[MaterializeSeriesInput],
  strip_branch_prefix: bool,
) -> Result<MaterializeOutcome> {
  validate_candidate_ref(candidate_ref)?;
  if !is_object_id(base_sha) {
    bail!("materialize_series expects a full commit id for base, got {base_sha:?}");
  }

  let existing_oid = read_ref_oid(git_executor, repo_path, candidate_ref)?;

  let mut unique_ids: Vec<&str> = Vec::new();
  let mut seen: HashSet<&str> = HashSet::new();
  seen.insert(base_sha);
  unique_ids.push(base_sha);
  for item in series {
    for sha in &item.commits {
      if !is_object_id(sha) {
        bail!("materialize_series expects full commit ids, got {sha:?}");
      }
      if seen.insert(sha.as_str()) {
        unique_ids.push(sha.as_str());
      }
    }
  }

  // No commits to replay: point candidate_ref directly at base_sha without starting merge-tree or fast-import
  if unique_ids.len() == 1 {
    write_candidate_ref(git_executor, repo_path, candidate_ref, base_sha, existing_oid.as_deref())?;
    return Ok(MaterializeOutcome::Ok {
      base_sha: base_sha.to_string(),
      candidate_sha: base_sha.to_string(),
      candidate_ref: candidate_ref.to_string(),
      applied_series: series.iter().map(|item| item.label.clone()).collect(),
    });
  }

  let raw_commits = read_raw_commits(git_executor, repo_path, &unique_ids)?;
  let signing = commit_signing(git_executor, repo_path)?;

  let mut current_head = base_sha.to_string();
  let mut current_tree = raw_commits[base_sha].tree.clone();
  let mut applied_series = Vec::with_capacity(series.len());
  let mut chain = CommitChain::new(git_executor, repo_path, signing);

  for item in series {
    for sha in &item.commits {
      let raw = &raw_commits[sha.as_str()];
      let parent_base = raw.parents.first().map_or(EMPTY_TREE_SHA1, String::as_str);
      let tree = match chain.merge(parent_base, &current_tree, &raw.tree)? {
        MergeOutcome::Clean { tree } => tree,
        MergeOutcome::Conflict { files } => {
          chain.finish()?;
          return Ok(MaterializeOutcome::Conflict {
            base_sha: base_sha.to_string(),
            candidate_ref: candidate_ref.to_string(),
            applied_series,
            failed_series: item.label.clone(),
            conflicts: files,
          });
        }
      };

      let (author_name, author_email, author_timestamp, author_timezone) = parse_ident(&raw.author)?;
      let (committer_name, committer_email, committer_timestamp, committer_timezone) = parse_ident(&raw.committer)?;
      let raw_message = String::from_utf8_lossy(&raw.message);
      let message = if strip_branch_prefix {
        let subject = raw_message.lines().next().unwrap_or_default();
        virtual_message_of(&stripped_subject(subject), &raw_message)
      } else {
        raw_message.into_owned()
      };

      let new_head = chain.write_commit(&ChainCommit {
        tree: &tree,
        parent: &current_head,
        author_name,
        author_email,
        author_timestamp,
        author_timezone,
        committer_name,
        committer_email,
        committer_timestamp,
        committer_timezone,
        message: &message,
        resolution: None,
      })?;
      current_head = new_head;
      current_tree = tree;
    }
    applied_series.push(item.label.clone());
  }

  chain.finish()?;

  write_candidate_ref(git_executor, repo_path, candidate_ref, &current_head, existing_oid.as_deref())?;

  Ok(MaterializeOutcome::Ok {
    base_sha: base_sha.to_string(),
    candidate_sha: current_head,
    candidate_ref: candidate_ref.to_string(),
    applied_series,
  })
}

/// Idempotently delete a materialized candidate ref under `refs/branch-deck/queue-candidates/` via CAS
/// [`RefTransaction`]. When the ref does not exist, succeeds with `deleted: false`.
///
/// # Errors
/// [`SeriesError::InvalidCandidateRef`] or a CAS/git error
pub fn drop_materialized_ref(git_executor: &GitCommandExecutor, repo_path: &str, candidate_ref: &str) -> Result<DroppedMaterializedRef> {
  validate_candidate_ref(candidate_ref)?;
  let Some(old_oid) = read_ref_oid(git_executor, repo_path, candidate_ref)? else {
    return Ok(DroppedMaterializedRef {
      candidate_ref: candidate_ref.to_string(),
      deleted: false,
      previous_sha: None,
    });
  };
  let mut tx = RefTransaction::new();
  tx.delete(candidate_ref, Some(&old_oid));
  tx.commit(git_executor, repo_path, MATERIALIZE_DROP_OP)?;
  Ok(DroppedMaterializedRef {
    candidate_ref: candidate_ref.to_string(),
    deleted: true,
    previous_sha: Some(old_oid),
  })
}
