//! Landed commits: the local commits whose change reached the baseline, for example through a Safe Push robot that
//! rebased them onto `master` (openspec/specs/repository/landed-commits/spec.md, docs/design/integration-detection.md, "Landed
//! commits").
//!
//! A rebase upstream (Safe Push, `git rebase`, `cherry-pick`) keeps the author, the author time and the message, and the
//! pushed message is the local one without its `(prefix)`. So a local commit and the baseline commit that carries it
//! share the author email, the author time and the subject without the prefix. Where a replay onto the upstream is
//! known, git dropping a commit as empty is the proof that the upstream has its change, also for fixups folded upstream
//! and for a branch squashed into one commit.
//!
//! The pairing of a local commit with its upstream commit (`CommitKey`, the logs of both sides, the key match of a
//! check that conflicts) is `git_ops::landed_pairing`.
//!
//! The report of what landed lives in `branch-deck/landed.json` in the git directory of the worktree, shared by the app
//! and `bd`: each sync compares the local commits with the ones of the previous sync, so an update made elsewhere (the
//! IDE, `git pull --rebase`) and a push of the branch itself are reported too, but an own commit of no branch that the
//! upstream has as it is (no news: the user pushed it). It is a file of the lease of a slot of a lease pool, written
//! only through `lease_state`: the record of a sync under the guard of the sync (`LeaseGuard`), so a run of the app's
//! session writes nothing into a slot leased again meanwhile; Update Project, its undo and a dismiss are intents of the
//! user on the worktree as it is, which write at any time.

use crate::lease_state::{LEASE_DIR, LeaseGuard, LeasePaths, lock_landed, write_lease_file};
use anyhow::Result;
use domain_types::commit::Commit;
use domain_types::landed::{LandedBranch, LandedCommit};
use domain_types::update_project::UpdateCheck;
use domain_types::upstream_commit::UpstreamCommit;
use git_executor::git_command_executor::GitCommandExecutor;
use git_ops::autosquash_targets::target_of_each_fixup;
use git_ops::landed_by_lines::squashes_of_gone;
use git_ops::landed_by_pull_request::MergedAsk;
use git_ops::landed_pairing::{CommitKey, KeyedCommit, LandedCandidate, LandedDrop, LandedReads, PathSets, by_key, read_keyed, read_local, read_upstream};
use git_ops::revs::{known_dirs, read_head};
use git_ops::update_branch::UpdatePlan;
use history_rewrite::commit_grouper::GroupingInputs;
use history_rewrite::repository_lock::RepositoryLock;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use sync_utils::commit_subject::parse_subject;
use sync_utils::timestamp::unix_now;
use tracing::{debug, info, instrument, warn};

/// What to look for
#[derive(Debug, Clone, Copy)]
pub struct LandedQuery<'a> {
  /// The revisions of the local commits before the update (`HEAD ^upstream ^<excluded>`)
  pub local: &'a [String],
  /// The revisions of the commits that stay local after it; `None` when unknown (the replay conflicts)
  pub remaining: Option<&'a [String]>,
  /// The merge base of the local commits and the upstream
  pub base: &'a str,
  pub upstream_head: &'a str,
  /// A local commit that is gone without a counterpart upstream landed in another form (folded, squashed). True only
  /// after a replay onto `upstream_head`, which drops a commit only if the upstream has its change; elsewhere a commit
  /// can be gone because the user squashed, reworded or dropped it.
  pub gone_is_landed: bool,
  /// The issue groups: a commit belongs to the leaf of its stack prefix or to its issue group
  pub grouping: &'a GroupingInputs,
  /// The local commits a replay left out because the upstream proves it has them, with their upstream commit
  /// (`landed_pairing::LandedDrop`): they landed as that commit, also when the upstream reworded it
  pub proven: &'a [LandedDrop],
  /// The candidates of the check (`landed_pairing::LandedCandidate`): after a replay, a gone commit of one of their units
  /// landed as its upstream commit, also a squash under another identity
  pub candidates: &'a [LandedCandidate],
  /// The local commits of `local` and the upstream commits by their authors, when the check read them for its pairing
  /// (`UpdatePlan::landed_reads`): no `log` of them again
  pub reads: Option<&'a LandedReads>,
  /// The sets of paths that the pairing of the check read (`UpdatePlan::landed_paths`): the search of the squash of the
  /// gone commits reads no paths of them again
  pub paths: Option<&'a PathSets>,
  /// The local commits that are gone for another reason than the upstream: a resolution dropped them (`--drop-empty`).
  /// They did not land, and no squash is looked for with them
  pub not_landed: &'a [String],
}

/// The subject as the branch shows it: without the `(prefix)`, a fixup keeps its marker (`fixup! Add login`)
fn shown_subject(subject: &str) -> String {
  let parsed = parse_subject(subject);
  match parsed.prefix {
    Some(_) => format!("{}{}", parsed.autosquash, parsed.rest),
    None => subject.to_string(),
  }
}

/// The local commits of the query that landed, grouped by branch in the order of their oldest commit. Three `git log`
/// processes: the local commits, the ones that stay, and the upstream commits since the merge base by the authors of
/// the local commits, the first and the last none with the `reads` of the check; one more for the upstream commits of
/// `proven` by other authors. When the replay is known (`gone_is_landed`) and gone commits have no counterpart, the
/// squash their changed lines sum to (`landed_by_lines::squashes_of_gone`): one `diff-tree -p -U0` when an upstream
/// commit of their authors that nothing names has paths they cover, one `diff-tree --name-only` before it without the
/// `paths` of the check, none without such an upstream commit; a failure of it leaves them landed without a name.
#[instrument(skip(git_executor, query), fields(local = ?query.local))]
pub fn find_landed(git_executor: &GitCommandExecutor, repo_path: &str, query: LandedQuery<'_>) -> Result<Vec<LandedBranch>> {
  let read;
  let reads = if let Some(reads) = query.reads {
    reads
  } else {
    let local = read_local(git_executor, repo_path, query.local)?;
    let upstream = if local.is_empty() {
      Vec::new()
    } else {
      read_upstream(git_executor, repo_path, &local, query.base, query.upstream_head)?
    };
    read = LandedReads { local, upstream };
    &read
  };
  let LandedReads { local, upstream } = reads;
  if local.is_empty() {
    return Ok(Vec::new());
  }
  let remaining = query.remaining.map(|revs| read_keyed(git_executor, repo_path, revs, &[])).transpose()?;
  let remaining_keys: Option<HashSet<&CommitKey>> = remaining.as_ref().map(|commits| commits.iter().map(|c| &c.key).collect());

  let by_key = by_key(upstream);
  let proven = upstream_of(
    git_executor,
    repo_path,
    query.proven.iter().map(|drop| (drop.commit.as_str(), drop.upstream.as_str())),
    upstream,
  )?;
  // only a replay tells a gone commit
  let of_candidates = if remaining_keys.is_some() {
    upstream_of(
      git_executor,
      repo_path,
      query
        .candidates
        .iter()
        .flat_map(|candidate| candidate.unit().map(|commit| (commit, candidate.upstream.as_str()))),
      upstream,
    )?
  } else {
    HashMap::new()
  };

  // id -> the upstream commit, `None` when it landed in another form
  let mut landed: HashMap<&str, Option<UpstreamCommit>> = HashMap::new();
  // gone without a counterpart
  let mut unmatched: Vec<&Commit> = Vec::new();
  let mut local_keys: HashSet<CommitKey> = HashSet::new();
  for commit in local {
    if query.not_landed.contains(&commit.id) {
      continue;
    }
    if let Some(upstream) = proven.get(commit.id.as_str()) {
      landed.insert(&commit.id, Some(upstream.clone()));
      continue;
    }
    let key = CommitKey::from_message(&commit.author_email, commit.author_timestamp, &commit.message);
    local_keys.insert(key.clone());
    if remaining_keys.as_ref().is_some_and(|keys| keys.contains(&key)) {
      continue;
    }
    if let Some(upstream) = of_candidates.get(commit.id.as_str()) {
      landed.insert(&commit.id, Some(upstream.clone()));
      continue;
    }
    match by_key.get(&key) {
      Some(upstream) => {
        landed.insert(&commit.id, Some((*upstream).clone()));
      }
      // a commit that stays without a counterpart did not land; with the remaining commits unknown, nothing is gone
      None if remaining_keys.is_some() => unmatched.push(commit),
      None => {}
    }
  }
  if !unmatched.is_empty() {
    // a fixup folded upstream (Safe Push autosquashes) landed with its target
    let target_of = target_of_each_fixup(local);
    let upstream_of_target =
      |landed: &HashMap<&str, Option<UpstreamCommit>>, commit: &Commit| target_of.get(commit.id.as_str()).and_then(|target| landed.get(target.as_str())).cloned().flatten();
    let mut gone: Vec<&Commit> = Vec::new();
    for commit in unmatched {
      match upstream_of_target(&landed, commit) {
        Some(target_upstream) => {
          landed.insert(&commit.id, Some(target_upstream));
        }
        None if query.gone_is_landed => gone.push(commit),
        None => {}
      }
    }
    if !gone.is_empty() {
      // the baseline commits something already names, also the twin of a commit that stays, are no squash of them
      let mut named: HashSet<&str> = upstream
        .iter()
        .filter(|commit| local_keys.contains(&commit.key) || remaining_keys.as_ref().is_some_and(|keys| keys.contains(&commit.key)))
        .map(|commit| commit.upstream.id.as_str())
        .collect();
      named.extend(query.proven.iter().map(|drop| drop.upstream.as_str()));
      named.extend(query.candidates.iter().map(|candidate| candidate.upstream.as_str()));
      let ids: Vec<&str> = gone.iter().map(|commit| commit.id.as_str()).collect();
      // a name is all the search adds: without it they still landed
      let squashes = squashes_of_gone(git_executor, repo_path, reads, &ids, &named, query.paths).unwrap_or_else(|e| {
        warn!(error = %format!("{e:#}"), "can't look for the squash of the gone commits");
        HashMap::new()
      });
      let squashes = upstream_of(
        git_executor,
        repo_path,
        squashes.iter().map(|(commit, squash)| (commit.as_str(), squash.as_str())),
        upstream,
      )?;
      for commit in &gone {
        if let Some(squash) = squashes.get(commit.id.as_str()) {
          landed.insert(&commit.id, Some(squash.clone()));
        }
      }
      // again: a fixup of a target just named takes its squash
      for commit in gone {
        if !landed.contains_key(commit.id.as_str()) {
          let target_upstream = upstream_of_target(&landed, commit);
          landed.insert(&commit.id, target_upstream);
        }
      }
    }
  }
  if landed.is_empty() {
    return Ok(Vec::new());
  }

  let branch_of = |subject: &str| query.grouping.branch_of(subject);
  let now = unix_now();
  let mut branches: IndexMap<Option<String>, LandedBranch> = IndexMap::new();
  for commit in local {
    let name = branch_of(&commit.subject);
    let landed_commit = landed.remove(commit.id.as_str());
    let branch = branches.entry(name.clone()).or_insert_with(|| LandedBranch {
      name,
      commits: Vec::new(),
      remaining: 0,
      landed_at: now,
    });
    match landed_commit {
      // an own commit of no branch that the upstream has as it is: the user pushed it, no news
      Some(Some(upstream)) if branch.name.is_none() && upstream.id == commit.id => {}
      Some(upstream) => branch.commits.push(LandedCommit {
        id: commit.id.clone(),
        subject: shown_subject(&commit.subject),
        upstream,
      }),
      None if remaining.is_none() => branch.remaining += 1,
      None => {}
    }
  }
  if let Some(remaining) = &remaining {
    for commit in remaining {
      if let Some(branch) = branches.get_mut(&branch_of(&commit.subject)) {
        branch.remaining += 1;
      }
    }
  }
  let branches: Vec<LandedBranch> = branches.into_values().filter(|branch| !branch.commits.is_empty()).collect();
  debug!(branches = branches.len(), "landed commits found");
  Ok(branches)
}

/// The upstream commit of each `(local, upstream)` pair, by the local commit: from `upstream` (the commits by the local
/// authors), else from one `log --no-walk` of the rest
fn upstream_of<'a>(
  git_executor: &GitCommandExecutor,
  repo_path: &str,
  pairs: impl IntoIterator<Item = (&'a str, &'a str)>,
  upstream: &[KeyedCommit],
) -> Result<HashMap<&'a str, UpstreamCommit>> {
  let pairs: Vec<(&str, &str)> = pairs.into_iter().collect();
  let mut by_id: HashMap<String, UpstreamCommit> = upstream.iter().map(|commit| (commit.upstream.id.clone(), commit.upstream.clone())).collect();
  let missing: Vec<String> = pairs
    .iter()
    .filter(|(_, upstream)| !by_id.contains_key(*upstream))
    .map(|(_, upstream)| (*upstream).to_string())
    .collect();
  if !missing.is_empty() {
    for commit in read_keyed(git_executor, repo_path, &missing, &["--no-walk=unsorted".to_string()])? {
      by_id.insert(commit.upstream.id.clone(), commit.upstream);
    }
  }
  Ok(pairs.into_iter().filter_map(|(local, upstream)| Some((local, by_id.get(upstream)?.clone()))).collect())
}

/// The revisions of the local commits of a check: `HEAD ^upstream ^<excluded>`
pub fn local_revs(check: &UpdateCheck, excluded: &[String]) -> Vec<String> {
  let mut revs = vec![check.head.clone(), format!("^{}", check.upstream_head)];
  revs.extend(excluded.iter().map(|rev| format!("^{rev}")));
  revs
}

/// The revisions of the commits that stay local after a replay to `new_head`
pub fn remaining_revs(new_head: &str, upstream_head: &str) -> Vec<String> {
  vec![new_head.to_string(), format!("^{upstream_head}")]
}

/// Identifies a preview: the same commits on both sides give the same landing, with the same answer of the merged pull
/// requests the pairing of the check asked (`UpdatePlan::landed_asked`), whose candidates name what a gone commit
/// landed as
#[derive(Debug, Clone, PartialEq, Eq)]
struct LandingKey {
  head: String,
  upstream_head: String,
  replayed_head: Option<String>,
  grouping: GroupingInputs,
  asked: Option<MergedAsk>,
}

/// Per repository, the landing of the last preview
type LandingCache = Mutex<HashMap<String, (LandingKey, Vec<LandedBranch>)>>;

/// A sync on every window focus checks the same state again and again
fn landing_cache() -> &'static LandingCache {
  static CACHE: OnceLock<LandingCache> = OnceLock::new();
  CACHE.get_or_init(Mutex::default)
}

/// The local commits that the fetched upstream already has, for the check `plan` inside a sync: an update drops them.
/// HEAD after its replay (`UpdatePlan::replayed_head`, `None` when it conflicts) tells what stays; the commits the replay
/// left out (`UpdatePlan::landed_drops`) landed by their proof; what its pairing read (`UpdatePlan::landed_reads`) is not
/// read again.
pub fn find_landing(git_executor: &GitCommandExecutor, repo_path: &str, plan: &UpdatePlan, grouping: &GroupingInputs) -> Result<Vec<LandedBranch>> {
  let check = &plan.check;
  let replayed_head = plan.replayed_head();
  if check.head == check.base || check.upstream_head == check.base {
    // a fast-forward: no local commits; up to date: no upstream commit since the merge base can carry one
    return Ok(Vec::new());
  }
  let key = LandingKey {
    head: check.head.clone(),
    upstream_head: check.upstream_head.clone(),
    replayed_head: replayed_head.map(str::to_string),
    grouping: grouping.clone(),
    asked: plan.landed_asked(),
  };
  {
    let cache = landing_cache().lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some((cached_key, landing)) = cache.get(repo_path)
      && *cached_key == key
    {
      return Ok(landing.clone());
    }
  }
  let local = local_revs(check, plan.excluded());
  let remaining = replayed_head.map(|new_head| remaining_revs(new_head, &check.upstream_head));
  let landing = find_landed(
    git_executor,
    repo_path,
    LandedQuery {
      local: &local,
      remaining: remaining.as_deref(),
      base: &check.base,
      upstream_head: &check.upstream_head,
      gone_is_landed: remaining.is_some(),
      grouping,
      proven: plan.landed_drops(),
      candidates: plan.landed_candidates(),
      reads: plan.landed_reads(),
      paths: plan.landed_paths(),
      not_landed: &[],
    },
  )?;
  let mut cache = landing_cache().lock().unwrap_or_else(std::sync::PoisonError::into_inner);
  cache.insert(repo_path.to_string(), (key, landing.clone()));
  Ok(landing)
}

/// A report of what landed is kept this long
const REPORT_RETENTION_SECONDS: u32 = 7 * 24 * 60 * 60;

/// The state in `branch-deck/landed.json`: where the branch was at the last sync, and the undismissed report
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LandedState {
  branch: String,
  upstream: String,
  head: String,
  upstream_head: String,
  base: String,
  landed: Vec<LandedBranch>,
  /// The state before the update that left the branch at `head`, for its undo (`restore_before_update`); dropped when
  /// a sync finds the branch elsewhere
  #[serde(default, skip_serializing_if = "Option::is_none")]
  previous: Option<Box<Self>>,
}

/// The files of the lease of this worktree, with its state file (`LeasePaths::landed`), in its git directory as
/// `rev-parse --git-path` names it: another worktree has its own HEAD. A sync reads them with the other facts
/// (`RepoFacts`)
fn lease_paths(git_executor: &GitCommandExecutor, repo_path: &str) -> Result<LeasePaths> {
  if let Some(dirs) = known_dirs(git_executor, repo_path) {
    return Ok(LeasePaths::in_dir(dirs.git_path(LEASE_DIR)));
  }
  let dir = git_executor.execute_command(&["rev-parse", "--path-format=absolute", "--git-path", LEASE_DIR], repo_path)?;
  Ok(LeasePaths::in_dir(PathBuf::from(dir)))
}

fn load_state(path: &Path) -> Option<LandedState> {
  let content = std::fs::read(path).ok()?;
  serde_json::from_slice(&content)
    .inspect_err(|e| warn!(error = %e, path = %path.display(), "unreadable landed state, starting over"))
    .ok()
}

/// Write through a temporary file and a rename (`lease_state::write_lease_file`) while `guard` holds: the app and `bd`
/// may read it at any time. Answers whether it wrote
fn save_state(guard: &LeaseGuard, paths: &LeasePaths, state: &LandedState) -> Result<bool> {
  Ok(write_lease_file(guard, paths, &paths.landed(), &serde_json::to_vec(state)?)?)
}

/// Add `found` to `report`: a branch already there gets the new commits and the new count of the commits that stay
fn merge_report(report: &mut Vec<LandedBranch>, found: Vec<LandedBranch>) {
  for branch in found {
    match report.iter_mut().find(|known| known.name == branch.name) {
      Some(known) => {
        let ids: HashSet<String> = known.commits.iter().map(|c| c.id.clone()).collect();
        known.commits.extend(branch.commits.into_iter().filter(|c| !ids.contains(&c.id)));
        known.remaining = branch.remaining;
        known.landed_at = known.landed_at.max(branch.landed_at);
      }
      None => report.push(branch),
    }
  }
}

fn expire(report: &mut Vec<LandedBranch>, now: u32) {
  report.retain(|branch| branch.landed_at.saturating_add(REPORT_RETENTION_SECONDS) > now);
}

/// What landed since `state`, the record of the previous sync or update, by the facts of `check`: the commits that were
/// local then and that the upstream has now. Only a moved merge base brings any: an update (here or elsewhere) brings
/// the branch onto a newer upstream, a push of the branch itself brings the upstream onto the branch (HEAD stays).
/// Amend, reword and squash keep the merge base, so they cost nothing and report nothing. A failure is logged: the
/// previous HEAD may be gone (gc), and the record starts over from here
fn landed_since(git_executor: &GitCommandExecutor, repo_path: &str, state: &LandedState, check: &UpdateCheck, grouping: &GroupingInputs) -> Vec<LandedBranch> {
  let same_branch = state.branch == check.branch && state.upstream == check.upstream && !state.head.is_empty();
  if !same_branch || state.base == check.base {
    return Vec::new();
  }
  let local = vec![state.head.clone(), format!("^{}", state.upstream_head)];
  let remaining = remaining_revs(&check.head, &check.upstream_head);
  let query = LandedQuery {
    local: &local,
    remaining: Some(&remaining),
    base: &state.base,
    upstream_head: &check.upstream_head,
    gone_is_landed: false,
    grouping,
    proven: &[],
    candidates: &[],
    reads: None,
    paths: None,
    not_landed: &[],
  };
  match find_landed(git_executor, repo_path, query) {
    Ok(found) => {
      if !found.is_empty() {
        info!(branches = found.len(), "commits landed since the previous record");
      }
      found
    }
    Err(e) => {
      warn!(error = %format!("{e:#}"), "can't compare with the previous record");
      Vec::new()
    }
  }
}

/// For the sync: if the merge base moved since the previous sync (an update here or elsewhere, a push of the branch
/// itself), add the commits that landed to the report (`landed_since`); remember where the branch is, while `guard`
/// holds (`SyncOptions::lease`). `paths` are the files of the lease of the worktree (`LeasePaths::landed`). Returns the
/// undismissed report.
#[instrument(skip(git_executor, check, grouping), fields(branch = %check.branch))]
pub fn record_sync(
  git_executor: &GitCommandExecutor,
  repo_path: &str,
  paths: &LeasePaths,
  check: &UpdateCheck,
  grouping: &GroupingInputs,
  guard: &LeaseGuard,
) -> Result<Vec<LandedBranch>> {
  let previous = load_state(&paths.landed());
  let mut state = previous.clone().unwrap_or_default();
  let since = landed_since(git_executor, repo_path, &state, check, grouping);
  merge_report(&mut state.landed, since);
  if state.head != check.head {
    // the branch moved since the update: it can't be undone any more
    state.previous = None;
  }
  check.branch.clone_into(&mut state.branch);
  check.upstream.clone_into(&mut state.upstream);
  check.head.clone_into(&mut state.head);
  check.upstream_head.clone_into(&mut state.upstream_head);
  check.base.clone_into(&mut state.base);
  expire(&mut state.landed, unix_now());
  if previous.as_ref() != Some(&state) {
    save_state(guard, paths, &state)?;
  }
  Ok(state.landed)
}

/// Whether two states name the same place of the branch: a comparison made from one holds for the other
fn same_record(a: &LandedState, b: &LandedState) -> bool {
  a.branch == b.branch && a.upstream == b.upstream && a.head == b.head && a.upstream_head == b.upstream_head && a.base == b.base
}

/// How long a record waits for another: the other one only reads and writes the state file
const STATE_LOCK_TIMEOUT: Duration = Duration::from_secs(10);

/// The lock of a read-modify-write of the state file by an update, its undo and a dismiss, beside it (`landed.lock`): an
/// update records after the repository lock (`record_landed_update`), so two of them, or an update and the undo of the
/// next one, would write over each other. A lock of its own, so a record never waits for a rewrite. The sync's record
/// takes none: it compares with the previous sync in between, which is slow
fn lock_state(paths: &LeasePaths) -> Result<RepositoryLock> {
  lock_landed(paths, STATE_LOCK_TIMEOUT)
}

/// For Update Project: add what this update landed to the report and remember the branch after it, so the next sync
/// doesn't report it again. What landed since the previous record that no sync saw (a push of the branch itself or an
/// update elsewhere, then this update before a sync) is added first: compared before the lock of the state (the
/// comparison is slow), kept only while the state still names where it compared from. The state before is kept as
/// `previous` for the undo of the update; an undo restores it without what landed before the update, which the next
/// update finds again. The update records after the repository lock: when HEAD is no longer at `new_head` (a later
/// update moved the branch, and it records where the branch is and its undo), this one only adds what it landed to the
/// report. Written while `guard` holds: the lease the update began under (`UpdateProjectParams::lease`)
pub fn record_update(
  git_executor: &GitCommandExecutor,
  repo_path: &str,
  check: &UpdateCheck,
  new_head: &str,
  found: Vec<LandedBranch>,
  grouping: &GroupingInputs,
  guard: &LeaseGuard,
) -> Result<()> {
  let paths = lease_paths(git_executor, repo_path)?;
  let compared = load_state(&paths.landed()).unwrap_or_default();
  let since = landed_since(git_executor, repo_path, &compared, check, grouping);
  let _lock = lock_state(&paths)?;
  let mut state = load_state(&paths.landed()).unwrap_or_default();
  if !since.is_empty() && same_record(&compared, &state) {
    merge_report(&mut state.landed, since);
  }
  let head = read_head(git_executor, repo_path)?.map(|(id, _)| id);
  if head.as_deref() != Some(new_head) {
    if !state.branch.is_empty() && (state.branch != check.branch || state.upstream != check.upstream) {
      info!(?head, new_head, "the branch moved on to another upstream since the update: its report is dropped");
      return Ok(());
    }
    info!(?head, new_head, "the branch moved on since the update: only its report is recorded");
    check.branch.clone_into(&mut state.branch);
    check.upstream.clone_into(&mut state.upstream);
    let mut found = found;
    // a later update's count of the commits that stay is the current one
    for branch in &mut found {
      if let Some(known) = state.landed.iter().find(|known| known.name == branch.name) {
        branch.remaining = known.remaining;
      }
    }
    merge_report(&mut state.landed, found);
    expire(&mut state.landed, unix_now());
    return save_state(guard, &paths, &state).map(|_| ());
  }
  let mut before = state.clone();
  before.previous = None;
  state.previous = Some(Box::new(before));
  if state.branch != check.branch || state.upstream != check.upstream {
    state.landed.clear();
  }
  merge_report(&mut state.landed, found);
  expire(&mut state.landed, unix_now());
  check.branch.clone_into(&mut state.branch);
  check.upstream.clone_into(&mut state.upstream);
  new_head.clone_into(&mut state.head);
  check.upstream_head.clone_into(&mut state.upstream_head);
  // HEAD is on the upstream now
  check.upstream_head.clone_into(&mut state.base);
  save_state(guard, &paths, &state).map(|_| ())
}

/// For the undo of an update that left `branch` at `new_head`: the state as it was before that update, when the state
/// still names it. Returns whether it was restored; without a record of the update (another
/// update or a sync since, or no state at all) the state stays, and the next sync compares from there. Written while
/// `guard` holds: the lease the undo began under
#[instrument(skip(git_executor))]
pub fn restore_before_update(git_executor: &GitCommandExecutor, repo_path: &str, branch: &str, new_head: &str, guard: &LeaseGuard) -> Result<bool> {
  let paths = lease_paths(git_executor, repo_path)?;
  let _lock = lock_state(&paths)?;
  let Some(state) = load_state(&paths.landed()) else { return Ok(false) };
  let Some(previous) = state.previous.filter(|_| state.branch == branch && state.head == new_head) else {
    return Ok(false);
  };
  save_state(guard, &paths, &previous)
}

/// The undismissed report, for `bd`
pub fn read_report(git_executor: &GitCommandExecutor, repo_path: &str) -> Result<Vec<LandedBranch>> {
  let mut report = load_state(&lease_paths(git_executor, repo_path)?.landed()).map_or_else(Vec::new, |state| state.landed);
  expire(&mut report, unix_now());
  Ok(report)
}

/// The user has seen the report: clear it, keep where the branch is, while `guard` holds: the lease of the view the
/// user saw it in
#[instrument(skip(git_executor))]
pub fn dismiss_landed(git_executor: &GitCommandExecutor, repo_path: &str, guard: &LeaseGuard) -> Result<()> {
  let paths = lease_paths(git_executor, repo_path)?;
  let _lock = lock_state(&paths)?;
  let Some(mut state) = load_state(&paths.landed()) else { return Ok(()) };
  if state.landed.is_empty() {
    return Ok(());
  }
  state.landed.clear();
  save_state(guard, &paths, &state).map(|_| ())
}
