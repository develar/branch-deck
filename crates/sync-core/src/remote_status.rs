//! The remote status of a virtual branch: the commits to push and those a push would drop, by content, so the baseline,
//! rebased copies and older versions of commits the branch or the baseline has don't count
//! (docs/design/remote-status.md). A branch whose commits did not move since its last
//! status runs no walk: the status of the same commits is remembered by the process and in the object cache, and the
//! push times of all branches of an operation are one `reflog`.

use crate::commit_homes::CommitHomes;
use anyhow::Result;
use domain_types::landed::LandedBranch;
use domain_types::{DroppedCommit, LandedRemoteCommit, MovedRemoteCommit, ProgressReporter, PushAction, RemoteStatusUpdate, SyncEvent};
use git_executor::concurrency::ProcessPermits;
use git_executor::git_command_executor::GitCommandExecutor;
use git_ops::landed_pairing::{CommitKey, WalkedCommit, ids_by_key, same_changes, walk_commits, walk_commits_with_messages};
use git_ops::patch_equivalents::patch_equivalents;
use git_ops::revs::{is_object_id, ref_tips};
use object_cache::cache::ObjectCache;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::fmt::Write;
use std::sync::{Arc, LazyLock, Mutex, OnceLock};
use sync_utils::list_cut::kept;
use tracing::{debug, instrument};

/// At most this many dropped commits are listed (`RemoteStatusUpdate::dropped_commits`), and as many landed ones
/// (`landed_commits`), all of them when only one more (`list_cut::kept`); the counts cover all of them
pub const DROPPED_COMMITS_LIMIT: usize = 10;

/// The most commits behind a remembered status keeps whole, so `CommitHomes` finds which of them moved to another branch.
/// A remote with more has someone's history, not a few commits the user moved: its commits are listed and none moved
const MATCHED_COMMITS_LIMIT: usize = 200;

/// The entries of a remote-tracking ref's reflog that git's push wrote: `update by push`, a literal git never translates
const PUSH_ENTRY: &str = "--grep-reflog=^update by push$";

/// The entries of a push whose remote-tracking ref git left behind, which the push moved itself
/// (`git_ops::pushed_tracking::PUSH_TRACKING_OPERATION` after `REFLOG_PREFIX`): a push of this clone too; a second
/// `--grep-reflog` adds its entries to those of `PUSH_ENTRY`
const CAUGHT_UP_PUSH_ENTRY: &str = "--grep-reflog=^branch-deck: push tracking ref$";

/// `<ref>@{<time>}`, the selector of a reflog entry with `--date=unix`, as `(ref, time)`, cut at the last `@{`: a ref
/// name may hold a `{`, never an `@{`
fn parse_selector(selector: &str) -> Option<(&str, u32)> {
  let (name, time) = selector.rsplit_once("@{")?;
  Some((name, time.strip_suffix('}')?.parse().ok()?))
}

/// The time of the newest push of the remote-tracking ref `remote_ref` from this clone, 0 without one (no reflog, or
/// only fetches moved it); `-1` stops the walk of the reflog at the newest push entry
fn read_push_time(git_executor: &GitCommandExecutor, repository_path: &str, remote_ref: &str) -> u32 {
  git_executor
    .execute_command(
      &["reflog", "show", "-1", PUSH_ENTRY, CAUGHT_UP_PUSH_ENTRY, "--date=unix", "--format=%gd", remote_ref],
      repository_path,
    )
    .ok()
    .and_then(|selector| parse_selector(&selector).map(|(_, time)| time))
    .unwrap_or(0)
}

/// The newest push time of each of `remote_refs` that has one, from one `reflog` of all of them (`--stdin`, so their
/// number is not bounded by the command line). `%gD` names the full ref; the walk can't stop at the newest push of each
/// ref (`-1` counts the entries of all refs), so it reads them all and keeps the newest. `None` when git fails, as for
/// a ref deleted since its tip was read: one missing ref fails the whole read
fn read_push_times(git_executor: &GitCommandExecutor, repository_path: &str, remote_refs: &[String]) -> Option<HashMap<String, u32>> {
  if remote_refs.is_empty() {
    return Some(HashMap::new());
  }
  let input = remote_refs.iter().fold(String::new(), |mut input, remote_ref| {
    let _ = writeln!(input, "{remote_ref}");
    input
  });
  let selectors = git_executor
    .cmd(
      &["reflog", "show", "--stdin", PUSH_ENTRY, CAUGHT_UP_PUSH_ENTRY, "--date=unix", "--format=%gD"],
      repository_path,
    )
    .stdin(input.as_bytes())
    .lines()
    .inspect_err(|e| debug!(error = %e, "cannot read the push times at once"))
    .ok()?;
  let mut times: HashMap<String, u32> = HashMap::new();
  for (name, time) in selectors.iter().filter_map(|selector| parse_selector(selector)) {
    let newest = times.entry(name.to_string()).or_default();
    *newest = (*newest).max(time);
  }
  Some(times)
}

/// The push times of the remote branches of one operation, read by the first status that needs one, for all of them:
/// one `reflog` per operation instead of one per branch. When that read fails, each status reads its own, as many
/// processes as without the batch plus the failed one
pub struct PushTimes {
  remote_refs: Vec<String>,
  times: OnceLock<Option<HashMap<String, u32>>>,
}

impl PushTimes {
  /// The push times of the remote-tracking refs `remote_refs` (`refs/remotes/<remote>/<name>`)
  pub const fn new(remote_refs: Vec<String>) -> Self {
    Self {
      remote_refs,
      times: OnceLock::new(),
    }
  }

  /// The time of the newest push of `remote_ref` from this clone, 0 without one
  pub fn of(&self, git_executor: &GitCommandExecutor, repository_path: &str, remote_ref: &str) -> u32 {
    if !self.remote_refs.iter().any(|known| known == remote_ref) {
      return read_push_time(git_executor, repository_path, remote_ref);
    }
    match self.times.get_or_init(|| read_push_times(git_executor, repository_path, &self.remote_refs)) {
      Some(times) => times.get(remote_ref).copied().unwrap_or(0),
      None => read_push_time(git_executor, repository_path, remote_ref),
    }
  }
}

/// The branch a stacked branch is built on, for the remote status of the stacked branch
#[derive(Clone, Copy)]
pub struct StackParent<'a> {
  /// What the stacked branch is built on: the parent's new head the sync built it on, or outside the sync the parent's
  /// virtual branch (`{prefix}/virtual/{name}`). The commits up to it are the parent's, not unpushed commits of the
  /// stacked branch
  pub base: &'a str,
  /// The commits of the parent and of the branches it is built on: a remote commit with the identity of one of them is
  /// restacked, an older version of an ancestor's commit
  pub ancestors: AncestorCommits<'a>,
}

/// The identities (`CommitKey`) of the commits of a stacked branch's ancestors
#[derive(Clone, Copy)]
pub enum AncestorCommits<'a> {
  /// Known to the caller: the sync has the commits of every branch
  Known(&'a HashSet<CommitKey>),
  /// Read from the commits up to `StackParent::base` with one `rev-list`, only when the remote branch lacks a commit of
  /// the branch or of its ancestors by content, or has one the branch lacks
  ReadWhenNeeded,
}

/// The commits of a walk, oldest first, how many of them the user authored, and the commit of each identity
#[derive(Default)]
struct WalkedCommits {
  commits: Vec<String>,
  mine: u32,
  keys: HashMap<CommitKey, String>,
  /// The commits the remote has by content (`=` of `--cherry-mark`), as their versions: not unpushed, but a push
  /// replaces the remote's copy when it is another version (`RemoteCommits::versions`)
  copies: Vec<CommitVersion>,
}

/// What a copy of a commit keeps and a reword or a new author changes: the author, the author time and the raw message.
/// A rebased copy has the same; one with the same changes but another version is not on the remote as it is
#[derive(PartialEq, Eq, Hash)]
struct CommitVersion {
  author: String,
  email: String,
  time: u32,
  message: String,
}

impl CommitVersion {
  fn new(commit: &WalkedCommit, message: String) -> Self {
    Self {
      author: commit.author.clone(),
      email: commit.key.email.clone(),
      time: commit.key.time,
      message,
    }
  }
}

/// The commits of a branch without a remote branch, all of them unpushed
fn walk(git_executor: &GitCommandExecutor, repository_path: &str, revs: &[&str], my_email: Option<&str>) -> Result<WalkedCommits> {
  let commits = walk_commits(git_executor, repository_path, &["--reverse"], revs)?;
  Ok(walked_commits(commits.into_iter().map(|commit| (commit, None)), my_email))
}

fn walked_commits(commits: impl Iterator<Item = (WalkedCommit, Option<String>)>, my_email: Option<&str>) -> WalkedCommits {
  let mut walked = WalkedCommits::default();
  for (commit, message) in commits {
    if commit.mark == '=' {
      walked.copies.extend(message.map(|message| CommitVersion::new(&commit, message)));
      continue;
    }
    if my_email.is_some_and(|my_email| commit.key.email.eq_ignore_ascii_case(my_email)) {
      walked.mine += 1;
    }
    walked.keys.insert(commit.key, commit.id.clone());
    walked.commits.push(commit.id);
  }
  walked
}

/// A remote commit whose content the branch lacks, or has only through the baseline
struct BehindCommit {
  commit: DroppedCommit,
  key: CommitKey,
}

impl BehindCommit {
  fn new(commit: WalkedCommit) -> Self {
    Self {
      commit: DroppedCommit {
        id: commit.id,
        subject: commit.subject,
        author: commit.author,
        author_email: commit.key.email.clone(),
        author_time: commit.key.time,
      },
      key: commit.key,
    }
  }
}

/// The remote side of `<remote>...<local>`: the commits the remote branch has and the branch doesn't
struct RemoteCommits {
  /// The ones whose content the branch lacks, newest first (a child before its parent)
  behind: Vec<BehindCommit>,
  /// The ones the branch has by content (`=`), newest first: its own commits, its ancestors' or the baseline's. Those
  /// the walk of the branch, above the baseline, finds no copy of are copies of baseline commits (`landed_copies`)
  copies: Vec<BehindCommit>,
  /// The versions of the ones the branch has by content (`=`): a copy of the branch with none of them is reworded
  versions: HashSet<CommitVersion>,
  /// The remote tip is the branch's tip or an ancestor of it: the remote side is empty, without even a
  /// patch-equivalent copy of a local commit. A rebased branch is no fast-forward even when nothing is behind: the push
  /// replaces the remote commits with their rebased copies
  fast_forward: bool,
}

/// The remote side of `<remote>...<local>` (`<remote> ^<local>`, newest first by date) with the marks `--cherry-mark`
/// gave it, without the patch ids of every baseline commit above the remote branch, which in a monorepo are a hundred
/// thousand for a branch pushed weeks ago: one `rev-list` of the remote side, the copies the branch and its ancestors
/// have above the baseline from the walk of the branch (`branch_copies`, its `=`), and the copies of the rest in the
/// local history above the remote branch (`local ^<remote>`, the baseline among it) by `patch_equivalents`: one walk
/// limited to their paths, none when every remote commit has a copy in the branch. A copy is marked `=`, so the same
/// walk tells the fast-forward: no remote commit at all, and the version of each copy the branch has by content
fn walk_remote(git_executor: &GitCommandExecutor, repository_path: &str, remote_tip: &str, local: &str, branch_copies: &HashSet<&str>) -> Result<RemoteCommits> {
  let local_exclusion = format!("^{local}");
  let commits = walk_commits_with_messages(git_executor, repository_path, &["--date-order"], &[remote_tip, &local_exclusion])?;
  let fast_forward = commits.is_empty();
  let rest: Vec<&str> = commits.iter().map(|(commit, _)| commit.id.as_str()).filter(|id| !branch_copies.contains(id)).collect();
  let remote_exclusion = format!("^{remote_tip}");
  let in_local = patch_equivalents(git_executor, repository_path, &rest, &[local, &remote_exclusion])?.equivalents;
  let mut versions = HashSet::new();
  let mut behind = Vec::new();
  let mut copies = Vec::new();
  for (commit, message) in commits {
    // the branch has the commit by content
    if branch_copies.contains(commit.id.as_str()) || in_local.contains_key(&commit.id) {
      versions.insert(CommitVersion::new(&commit, message));
      copies.push(BehindCommit::new(commit));
    } else {
      behind.push(BehindCommit::new(commit));
    }
  }
  Ok(RemoteCommits {
    behind,
    copies,
    versions,
    fast_forward,
  })
}

/// The identities of the commits up to `base` above the baseline: the parent's and those of the branches it is built on,
/// which its virtual branch contains
fn read_ancestor_keys(git_executor: &GitCommandExecutor, repository_path: &str, baseline_exclusion: &str, base: &str) -> Result<HashSet<CommitKey>> {
  Ok(
    walk_commits(git_executor, repository_path, &[], &[baseline_exclusion, base])?
      .into_iter()
      .map(|commit| commit.key)
      .collect(),
  )
}

/// The identities of the commits of a stacked branch's ancestors: the ones the caller knows, else read now
fn ancestor_keys<'a>(git_executor: &GitCommandExecutor, repository_path: &str, baseline_exclusion: &str, parent: StackParent<'a>) -> Result<Cow<'a, HashSet<CommitKey>>> {
  Ok(match parent.ancestors {
    AncestorCommits::Known(keys) => Cow::Borrowed(keys),
    AncestorCommits::ReadWhenNeeded => Cow::Owned(read_ancestor_keys(git_executor, repository_path, baseline_exclusion, parent.base)?),
  })
}

/// The remote's copies of commits of the stack ancestors in another version than the ancestors have now: a commit of the
/// parent reworded since the child's push, which the remote has by content (`=`), so it is not behind. The push of the
/// child replaces them, as it replaces an older version of an ancestor's commit (restacked). `ancestor_copies` are the
/// ancestors' commits the remote has by content, from the walk of the branch; a copy counts when an ancestor's commit
/// has its author and author time
fn reworded_ancestor_copies(remote_versions: &HashSet<CommitVersion>, own: &[CommitVersion], ancestor_copies: &[CommitVersion]) -> u32 {
  let own: HashSet<&CommitVersion> = own.iter().collect();
  let identities: HashSet<(&str, u32)> = ancestor_copies.iter().map(|copy| (copy.email.as_str(), copy.time)).collect();
  let versions: HashSet<&CommitVersion> = ancestor_copies.iter().collect();
  count(
    remote_versions
      .iter()
      .filter(|version| !own.contains(version) && identities.contains(&(version.email.as_str(), version.time)) && !versions.contains(version))
      .count(),
  )
}

/// The identities of a stacked branch's ancestors' commits, read at most once per status and only when one is needed
struct LazyAncestorKeys<'a, 'p> {
  git_executor: &'a GitCommandExecutor,
  repository_path: &'a str,
  baseline_exclusion: &'a str,
  parent: Option<StackParent<'p>>,
  keys: std::cell::OnceCell<Cow<'p, HashSet<CommitKey>>>,
}

impl LazyAncestorKeys<'_, '_> {
  /// None for a branch built on the baseline
  fn get(&self) -> Result<Option<&HashSet<CommitKey>>> {
    let Some(parent) = self.parent else { return Ok(None) };
    if let Some(keys) = self.keys.get() {
      return Ok(Some(keys));
    }
    let keys = ancestor_keys(self.git_executor, self.repository_path, self.baseline_exclusion, parent)?;
    Ok(Some(self.keys.get_or_init(|| keys)))
  }
}

/// The commits behind, sorted by what a push does with them
#[derive(Default)]
struct ClassifiedBehind {
  /// Older versions of commits of the branch, with other changes
  amended: u32,
  /// Older versions of commits of its stack ancestors
  restacked: u32,
  /// Older versions of commits of the baseline, newest first, each with the baseline commit of its identity; `None` for
  /// a copy of a baseline commit by content that no baseline commit above the remote branch has the identity of (a
  /// squash merge of one commit)
  landed: Vec<(BehindCommit, Option<String>)>,
  /// The rest, newest first: a push drops them
  dropped: Vec<BehindCommit>,
}

/// Sorts the commits behind. One with the identity of an unpushed commit of the branch is an older version of it (the
/// new version has other content, so it is unpushed): amended when its changes differ, a rebased copy, counted nowhere,
/// when only their context or position does (the commit was rebuilt on a changed parent or baseline). One with the
/// identity of a commit of an ancestor is restacked; one with the identity of a commit the baseline has above the remote
/// branch landed (`baseline_commits_of`); the rest is the remote's own work, dropped. `landed_copies`, the remote
/// commits the branch has by content only through the baseline, landed too: the same read of the baseline names the
/// baseline commit of each, for those of them it has the identity of
#[expect(clippy::too_many_arguments, reason = "the commits of one status and what they are matched against")]
fn classify_behind(
  git_executor: &GitCommandExecutor,
  repository_path: &str,
  baseline: &str,
  remote_tip: &str,
  behind: Vec<BehindCommit>,
  landed_copies: Vec<BehindCommit>,
  own: &HashMap<CommitKey, String>,
  ancestors: &LazyAncestorKeys<'_, '_>,
) -> Result<ClassifiedBehind> {
  let (versions, mut dropped): (Vec<BehindCommit>, Vec<BehindCommit>) = behind.into_iter().partition(|commit| own.contains_key(&commit.key));
  let pairs: Vec<(&str, &str)> = versions.iter().map(|commit| (commit.commit.id.as_str(), own[&commit.key].as_str())).collect();
  let rebased = same_changes(git_executor, repository_path, &pairs)?.into_iter().filter(|same| *same).count();
  let amended = count(versions.len() - rebased);

  let restacked = if !dropped.is_empty()
    && let Some(ancestors) = ancestors.get()?
  {
    let before = dropped.len();
    dropped.retain(|commit| !ancestors.contains(&commit.key));
    count(before - dropped.len())
  } else {
    0
  };

  let landed = if dropped.is_empty() && landed_copies.is_empty() {
    Vec::new()
  } else {
    let in_baseline = baseline_commits_of(git_executor, repository_path, baseline, remote_tip, dropped.iter().chain(&landed_copies))?;
    let (by_identity, rest): (Vec<BehindCommit>, Vec<BehindCommit>) = dropped.into_iter().partition(|commit| in_baseline.contains_key(&commit.key));
    dropped = rest;
    let mut landed: Vec<(BehindCommit, Option<String>)> = by_identity
      .into_iter()
      .chain(landed_copies)
      .map(|commit| {
        let baseline_commit = in_baseline.get(&commit.key).cloned();
        (commit, baseline_commit)
      })
      .collect();
    // both lists are newest first, by the walk of the remote commits
    landed.sort_by_key(|(commit, _)| std::cmp::Reverse(commit.commit.author_time));
    landed
  };
  Ok(ClassifiedBehind {
    amended,
    restacked,
    landed,
    dropped,
  })
}

/// The commits of the baseline above the remote branch (`<baseline> ^<remote_tip>`) by their identity, of the authors of
/// `commits` only: one `rev-list` (`landed_pairing::ids_by_key`). A remote commit with the identity of one is an older
/// version of a commit that landed, by a Safe Push rebuilt on a newer target or by a cherry-pick after a change below
/// it, so its patch is not the baseline's and `--cherry-mark` misses it; or a copy of it by content, whose baseline
/// commit it names
fn baseline_commits_of<'a>(
  git_executor: &GitCommandExecutor,
  repository_path: &str,
  baseline: &str,
  remote_tip: &str,
  commits: impl Iterator<Item = &'a BehindCommit>,
) -> Result<HashMap<CommitKey, String>> {
  let remote_exclusion = format!("^{remote_tip}");
  let emails = commits.map(|commit| commit.key.email.as_str());
  ids_by_key(git_executor, repository_path, emails, &[baseline, remote_exclusion.as_str()])
}

fn count(n: usize) -> u32 {
  u32::try_from(n).unwrap_or(u32::MAX)
}

/// Compute remote status for a single local virtual branch against its remote-tracking branch of `remote` (the sync and
/// the app compare with `origin`, `brd push --remote` with its remote).
/// `local_ref` must be in the form "{prefix}/virtual/{name}" (no refs/heads/ prefix). `parent` is the branch a stacked
/// branch is built on: its commits are the parent's, not unpushed commits of this branch; those the remote branch lacks
/// are `ancestor_commits_ahead`, since a Safe Push of the remote branch lands the whole piece.
///
/// The sync rebuilds a virtual branch on the latest baseline, so its hashes change while its work stays the same.
/// The status compares content, not hashes: the baseline commits are on the remote already, and a rebased copy of a
/// pushed commit is patch-equivalent to it. Only the commits whose content the remote lacks are unpushed.
///
/// A remote commit whose content the branch lacks is an older version of a commit the branch has when their identities
/// (`CommitKey`) match: amended when the commit is the branch's and its changes differ (a rebased copy when only their
/// context moved), restacked when it is a stack ancestor's (the child's remote branch has the parent's commits as they
/// were), landed when the baseline has a commit with its identity above the remote branch (a Safe Push landed it, also
/// with other changes). A push replaces those; only the rest is dropped work. A remote commit the branch has by content
/// only through a baseline commit, no commit of the branch or its ancestors above the baseline, is landed too: an older
/// copy of a commit that landed as another commit (a rebase merge of the parent of a stack), which a pull request from
/// the remote branch would show again.
#[instrument(
  skip(git_executor, parent),
  fields(
    remote = %remote,
    branch_name = %branch_name,
    local_ref = %local_ref,
    parent = parent.map(|parent| parent.base)
  )
)]
#[expect(clippy::too_many_arguments, reason = "the refs and names of one branch status")]
pub fn compute_remote_status_for_branch(
  git_executor: &GitCommandExecutor,
  repository_path: &str,
  remote: &str,
  local_ref: &str,
  branch_name: &str,
  my_email: Option<&str>,
  baseline_branch: &str,
  parent: Option<StackParent<'_>>,
) -> Result<RemoteStatusUpdate> {
  let branch = StatusBranch {
    local_ref,
    branch_name,
    parent,
    my_email,
  };
  let mut statuses = compute_remote_statuses(git_executor, repository_path, remote, &[branch], baseline_branch)?;
  Ok(statuses.remove(0))
}

/// A branch of `compute_remote_statuses`: its ref (`{prefix}/virtual/{name}`), its name, the branch it is built on, and
/// its author
#[derive(Clone, Copy)]
pub struct StatusBranch<'a> {
  pub local_ref: &'a str,
  pub branch_name: &'a str,
  pub parent: Option<StackParent<'a>>,
  /// The author whose commits are the user's (`GroupedBranchInfo::my_email`, the branch's): the status counts them as
  /// the user's (`my_unpushed_count`); `None` counts none
  pub my_email: Option<&'a str>,
}

/// `compute_remote_status_for_branch` of the branches of one operation (a push of a stack, its rejection), in their
/// order: one `for-each-ref` reads the local and the remote tips of all of them, and one `reflog` the push times of
/// several (`PushTimes`). The walks run per branch, none for a branch whose remote branch is at its tip, as after its push
#[instrument(skip(git_executor, branches), fields(remote = %remote, branches = branches.len()))]
pub fn compute_remote_statuses(
  git_executor: &GitCommandExecutor,
  repository_path: &str,
  remote: &str,
  branches: &[StatusBranch<'_>],
  baseline_branch: &str,
) -> Result<Vec<RemoteStatusUpdate>> {
  // one process for the tips of all: whether each remote branch exists, its commit and the branch's. The walks below
  // use these commits, not the ref names, so a fetch or a sync meanwhile can't make the counts disagree with
  // `remote_tip`. A ref name holds no glob character, so each pattern matches its ref only
  let remote_refs: Vec<String> = branches.iter().map(|branch| format!("refs/remotes/{remote}/{}", branch.local_ref)).collect();
  let branch_refs: Vec<String> = branches.iter().map(|branch| format!("refs/heads/{}", branch.local_ref)).collect();
  let mut args = vec!["for-each-ref", "--format=%(objectname) %(refname)"];
  args.extend(remote_refs.iter().chain(&branch_refs).map(String::as_str));
  let tips = git_executor.execute_command_lines(&args, repository_path)?;
  let tip_of = |name: &str| tips.iter().find_map(|line| line.split_once(' ').filter(|(_, refname)| *refname == name).map(|(id, _)| id));
  // the push times of several remote branches are one `reflog`; of one, the newest entry of its own. Only the remote
  // branches that exist: a missing one, as after a first push the remote refused, fails the read of all
  let pushed_refs: Vec<String> = remote_refs.iter().filter(|remote_ref| tip_of(remote_ref).is_some()).cloned().collect();
  let push_times = (pushed_refs.len() > 1).then(|| PushTimes::new(pushed_refs));
  let homes = branches.first().map(|branch| CommitHomes::beside(branch.local_ref, baseline_branch));
  branches
    .iter()
    .zip(remote_refs.iter().zip(&branch_refs))
    .map(|(branch, (remote_ref, branch_ref))| {
      let commits = BranchCommits {
        // without the branch the walks name it, and fail
        local: tip_of(branch_ref).unwrap_or(branch.local_ref),
        baseline: baseline_branch,
        remote_tip: tip_of(remote_ref),
      };
      let status = compute(git_executor, repository_path, &commits, branch.my_email, branch.parent)?;
      let last_push_time = match (&status.remote_tip, &push_times) {
        (None, _) => 0,
        (Some(_), Some(push_times)) => push_times.of(git_executor, repository_path, remote_ref),
        (Some(_), None) => read_push_time(git_executor, repository_path, remote_ref),
      };
      let homes = homes.as_ref().map(|homes| HomesOf {
        homes,
        git_executor,
        repository_path,
        full_name: branch.local_ref,
        my_email: branch.my_email,
      });
      Ok(status.into_update(branch.branch_name, last_push_time, homes))
    })
    .collect()
}

/// What a status is a function of: the commits and the email. A status computed for them holds as long as they are the
/// same; its push time too, but for a push of the same commit again after the remote branch was elsewhere (push X,
/// fetch Y, push X), which the process then shows with the time of the first push
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct StatusKey {
  repository_path: String,
  remote: String,
  local: String,
  remote_tip: Option<String>,
  baseline: String,
  parent_base: Option<String>,
  my_email: Option<String>,
}

/// Statuses of this process and their push times; an unchanged branch is answered without git, but for the branches its
/// dropped commits moved to, which the key does not name (`CommitHomes`). Cleared when full
static STATUS_CACHE: LazyLock<Mutex<HashMap<StatusKey, (CachedStatus, u32)>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
const STATUS_CACHE_LIMIT: usize = 4096;

/// The version of `CachedStatus` in the object cache, the most dropped commits it lists in the low half (one more than
/// the limit, `list_cut::kept`; up to `MATCHED_COMMITS_LIMIT` it keeps them all). Bump the high half when the status of the same commits changes: its fields, the options
/// of its walks, `CommitKey`, `same_changes`
fn cached_status_version() -> u32 {
  (9 << 16) | count(DROPPED_COMMITS_LIMIT + 1)
}

/// A dropped commit in the object cache (`DroppedCommit`)
#[derive(Debug, Clone, Serialize, Deserialize)]
struct CachedDroppedCommit {
  id: String,
  subject: String,
  author: String,
  author_email: String,
  author_time: u32,
}

impl CachedDroppedCommit {
  fn into_dropped(self) -> DroppedCommit {
    DroppedCommit {
      id: self.id,
      subject: self.subject,
      author: self.author,
      author_email: self.author_email,
      author_time: self.author_time,
    }
  }
}

/// A landed commit in the object cache (`LandedRemoteCommit`)
#[derive(Debug, Clone, Serialize, Deserialize)]
struct CachedLandedCommit {
  id: String,
  subject: String,
  baseline_commit: String,
}

/// The status of a branch without its name and its push time: what the walks of its commits find, the value of the
/// object cache (`object_cache::remote_status`)
#[derive(Debug, Clone, Serialize, Deserialize)]
struct CachedStatus {
  /// `None` when the remote branch does not exist
  remote_tip: Option<String>,
  unpushed_commits: Vec<String>,
  my_unpushed_count: u32,
  /// Of these the ones another local branch has are told after the cache (`into_update`): they depend on that branch
  commits_behind: u32,
  others_behind: u32,
  /// All of them up to `MATCHED_COMMITS_LIMIT`, else as many as a status lists
  dropped_commits: Vec<CachedDroppedCommit>,
  commits_amended: u32,
  commits_restacked: u32,
  commits_landed: u32,
  landed_commits: Vec<CachedLandedCommit>,
  commits_reworded: u32,
  ancestor_commits_ahead: u32,
  fast_forward: bool,
  /// The bases of the two sides of the walk differ, the branch's the baseline tip (`RemoteStatusUpdate::older_base_of`)
  other_base: bool,
}

/// The commits a sync built for a branch above what it is built on (the base of the sync, or its parent's new head),
/// oldest first, and how many of them the user authored (`StatusBranch::my_email`): the unpushed commits of a branch
/// without a remote branch (`RemoteStatusMemo::status_of_built`)
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BuiltCommits {
  pub ids: Vec<String>,
  pub mine: u32,
}

impl BuiltCommits {
  /// The status of the branch without a remote branch: all of them unpushed, whether the sync built them or
  /// `compute_listing` walked them
  fn unpushed(&self) -> CachedStatus {
    CachedStatus {
      remote_tip: None,
      unpushed_commits: self.ids.clone(),
      my_unpushed_count: self.mine,
      commits_behind: 0,
      others_behind: 0,
      dropped_commits: Vec::new(),
      commits_amended: 0,
      commits_restacked: 0,
      commits_landed: 0,
      landed_commits: Vec::new(),
      commits_reworded: 0,
      ancestor_commits_ahead: 0,
      fast_forward: true,
      other_base: false,
    }
  }
}

/// What tells the commits behind of one branch that moved to another local branch (`CommitHomes::split`)
#[derive(Clone, Copy)]
struct HomesOf<'a> {
  homes: &'a CommitHomes,
  git_executor: &'a GitCommandExecutor,
  repository_path: &'a str,
  /// `{prefix}/virtual/{name}` or `{prefix}/stack/{root}`
  full_name: &'a str,
  my_email: Option<&'a str>,
}

impl CachedStatus {
  /// The commits behind, split into the ones that moved to another local branch (`homes`; none without it) and the rest,
  /// newest first
  fn split_behind(&mut self, homes: Option<HomesOf<'_>>) -> (Vec<MovedRemoteCommit>, Vec<DroppedCommit>) {
    let behind: Vec<DroppedCommit> = std::mem::take(&mut self.dropped_commits).into_iter().map(CachedDroppedCommit::into_dropped).collect();
    match homes {
      // a list that was cut names no moved commit: the ones it leaves out would still be dropped
      Some(of) if count(behind.len()) == self.commits_behind => of.homes.split(of.git_executor, of.repository_path, of.full_name, of.my_email, behind),
      _ => (Vec::new(), behind),
    }
  }

  fn into_update(mut self, branch_name: &str, last_push_time: u32, homes: Option<HomesOf<'_>>) -> RemoteStatusUpdate {
    let (moved_commits, mut dropped_commits) = self.split_behind(homes);
    if !moved_commits.is_empty() {
      debug!(branch_name = %branch_name, moved = moved_commits.len(), "commits behind live in other local branches");
    }
    dropped_commits.truncate(kept(dropped_commits.len(), DROPPED_COMMITS_LIMIT));
    let mut status = RemoteStatusUpdate {
      branch_name: branch_name.to_string(),
      remote_exists: self.remote_tip.is_some(),
      remote_tip: self.remote_tip,
      unpushed_commits: self.unpushed_commits,
      commits_behind: self.commits_behind.saturating_sub(count(moved_commits.len())),
      others_behind: self.others_behind,
      dropped_commits,
      commits_amended: self.commits_amended,
      commits_restacked: self.commits_restacked,
      commits_landed: self.commits_landed,
      landed_commits: self
        .landed_commits
        .into_iter()
        .map(|commit| LandedRemoteCommit {
          id: commit.id,
          subject: commit.subject,
          baseline_commit: commit.baseline_commit,
        })
        .collect(),
      moved_commits,
      commits_reworded: self.commits_reworded,
      ancestor_commits_ahead: self.ancestor_commits_ahead,
      my_unpushed_count: self.my_unpushed_count,
      fast_forward: self.fast_forward,
      older_base: false,
      last_push_time,
      action: PushAction::UpToDate,
    };
    status.action = status.push_action();
    status.older_base = status.older_base_of(self.other_base);
    status
  }
}

/// The key of a status in the object cache: a hash of the commits (full ids only: a ref name moves) and of the email,
/// and of where the commits of a stacked branch's ancestors come from (the sync knows them, a push outside it reads
/// them), so the two never share an entry. `None` for a ref name among the commits: such a status is only remembered by
/// the process
fn cached_status_key(branch: &BranchCommits<'_>, my_email: Option<&str>, parent: Option<StackParent<'_>>) -> Option<[u8; 32]> {
  let commits = [Some(branch.local), Some(branch.baseline), branch.remote_tip, parent.map(|parent| parent.base)];
  if !commits.iter().flatten().all(|id| is_object_id(id)) {
    return None;
  }
  let mut hasher = Sha256::new();
  let mut field = |value: Option<&str>| {
    // a marker, so a missing value differs from an empty one
    match value {
      Some(value) => {
        hasher.update([1]);
        hasher.update(value.as_bytes());
      }
      None => hasher.update([0]),
    }
    hasher.update([0]);
  };
  field(Some("remote_status"));
  for commit in commits {
    field(commit);
  }
  field(parent.map(|parent| match parent.ancestors {
    AncestorCommits::Known(_) => "known",
    AncestorCommits::ReadWhenNeeded => "read",
  }));
  field(my_email);
  Some(hasher.finalize().into())
}

/// The remote statuses of one operation (a sync, `brd push --remote`) against `remote`, on the commits it read once: the
/// remote tips of its branches and the baseline. The status of the same commits is answered without git from the
/// memory of the process, else from the object cache; a computed one goes to both, and the object cache gets the new
/// ones in one write when the memo is dropped (one transaction, not one per branch). The push times of all branches are
/// one `reflog` (`PushTimes`), read only when a status needs one
pub struct RemoteStatusMemo {
  git_executor: GitCommandExecutor,
  repository_path: String,
  cache: ObjectCache,
  remote: String,
  baseline: String,
  /// Full name of the virtual branch -> the tip of its remote branch
  remote_tips: HashMap<String, String>,
  push_times: PushTimes,
  homes: CommitHomes,
  pending: Mutex<Vec<([u8; 32], CachedStatus)>>,
}

impl RemoteStatusMemo {
  /// The statuses against `remote`, whose remote-tracking tips under the prefix are `remote_tips` (by the full name of
  /// the virtual branch), on the baseline commit `baseline`; `homes` tells the commits that moved to another branch
  pub fn new(
    git_executor: GitCommandExecutor,
    repository_path: &str,
    cache: ObjectCache,
    remote: &str,
    baseline: String,
    remote_tips: HashMap<String, String>,
    homes: CommitHomes,
  ) -> Self {
    let remote_refs = remote_tips.keys().map(|full_name| format!("refs/remotes/{remote}/{full_name}")).collect();
    Self {
      git_executor,
      repository_path: repository_path.to_string(),
      cache,
      remote: remote.to_string(),
      baseline,
      remote_tips,
      push_times: PushTimes::new(remote_refs),
      homes,
      pending: Mutex::default(),
    }
  }

  /// Whether `local_ref` has a remote branch, as the sync read the remote tips
  pub fn has_remote(&self, local_ref: &str) -> bool {
    self.remote_tips.contains_key(local_ref)
  }

  /// `status` of a branch the sync just built at `built`: without a remote branch its unpushed commits are the commits
  /// the sync built, so no walk runs (the walk of `^<baseline> ^<parent> <tip>` finds the same commits in the same order:
  /// the copies of one chain, none reachable from the baseline); with one, the walks of `status`
  pub fn status_of_built(
    &self,
    local_ref: &str,
    branch_name: &str,
    local: &str,
    my_email: Option<&str>,
    built: &BuiltCommits,
    parent: Option<StackParent<'_>>,
  ) -> Result<RemoteStatusUpdate> {
    if self.remote_tips.contains_key(local_ref) || built.ids.last().map(String::as_str) != Some(local) {
      return self.status(local_ref, branch_name, local, my_email, parent);
    }
    debug!(branch_name = %branch_name, "remote status of a branch without a remote branch, of the commits the sync built");
    Ok(built.unpushed().into_update(branch_name, 0, None))
  }

  /// `compute_remote_status_for_branch` of the branch `local_ref` (`{prefix}/virtual/{name}`) at the commit `local`:
  /// the walks run on the commits, not on the refs, and the status of the same commits runs none
  pub fn status(&self, local_ref: &str, branch_name: &str, local: &str, my_email: Option<&str>, parent: Option<StackParent<'_>>) -> Result<RemoteStatusUpdate> {
    self.status_in(None, (local_ref, branch_name), local, my_email, parent)
  }

  /// `status` of a branch that is built on no other, for a caller without a slot of `permits`: only the walks take one
  pub(crate) fn status_in_slot(&self, permits: &ProcessPermits, full_name: &str, local: &str, my_email: Option<&str>) -> Result<RemoteStatusUpdate> {
    self.status_in(Some(permits), (full_name, full_name), local, my_email, None)
  }

  #[instrument(name = "status", skip_all, fields(local_ref = %local_ref, branch_name = %branch_name, local = %local))]
  fn status_in(
    &self,
    permits: Option<&ProcessPermits>,
    (local_ref, branch_name): (&str, &str),
    local: &str,
    my_email: Option<&str>,
    parent: Option<StackParent<'_>>,
  ) -> Result<RemoteStatusUpdate> {
    let branch = BranchCommits {
      local,
      baseline: &self.baseline,
      remote_tip: self.remote_tips.get(local_ref).map(String::as_str),
    };
    let key = StatusKey {
      repository_path: self.repository_path.clone(),
      remote: self.remote.clone(),
      local: local.to_string(),
      remote_tip: branch.remote_tip.map(str::to_string),
      baseline: self.baseline.clone(),
      parent_base: parent.map(|parent| parent.base.to_string()),
      my_email: my_email.map(str::to_string),
    };
    let remembered = STATUS_CACHE.lock().unwrap_or_else(std::sync::PoisonError::into_inner).get(&key).cloned();
    let homes = Some(HomesOf {
      homes: &self.homes,
      git_executor: &self.git_executor,
      repository_path: &self.repository_path,
      full_name: local_ref,
      my_email,
    });
    if let Some((status, last_push_time)) = remembered {
      debug!("remote status of the same commits");
      return Ok(status.into_update(branch_name, last_push_time, homes));
    }

    let cache_key = cached_status_key(&branch, my_email, parent);
    let version = cached_status_version();
    let cached = cache_key.and_then(|cache_key| self.cache.get_remote_status::<CachedStatus>(version, &cache_key));
    let walked = if let Some(cached) = cached {
      debug!("remote status of the same commits from the object cache");
      cached
    } else {
      let permit = permits.map(ProcessPermits::acquire);
      let walked = compute(&self.git_executor, &self.repository_path, &branch, my_email, parent)?;
      drop(permit);
      // a remote branch at the tip ran no walk: nothing to keep
      if let Some(cache_key) = cache_key
        && branch.remote_tip != Some(local)
      {
        self.pending.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push((cache_key, walked.clone()));
      }
      walked
    };
    let last_push_time = match branch.remote_tip {
      Some(_) => self
        .push_times
        .of(&self.git_executor, &self.repository_path, &format!("refs/remotes/{}/{local_ref}", self.remote)),
      None => 0,
    };
    let mut remembered = STATUS_CACHE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if remembered.len() >= STATUS_CACHE_LIMIT {
      remembered.clear();
    }
    remembered.insert(key, (walked.clone(), last_push_time));
    drop(remembered);
    Ok(walked.into_update(branch_name, last_push_time, homes))
  }
}

impl Drop for RemoteStatusMemo {
  fn drop(&mut self) {
    let pending = std::mem::take(&mut *self.pending.lock().unwrap_or_else(std::sync::PoisonError::into_inner));
    self.cache.put_remote_statuses(cached_status_version(), &pending);
  }
}

/// The commits one status is computed from
struct BranchCommits<'a> {
  /// The branch's tip: its commit, or its ref when it has none
  local: &'a str,
  /// The baseline: its ref or its commit
  baseline: &'a str,
  /// `None` when the remote branch does not exist
  remote_tip: Option<&'a str>,
}

/// The status of `branch` without its name and its push time
fn compute(git_executor: &GitCommandExecutor, repository_path: &str, branch: &BranchCommits<'_>, my_email: Option<&str>, parent: Option<StackParent<'_>>) -> Result<CachedStatus> {
  compute_listing(git_executor, repository_path, branch, my_email, parent, MATCHED_COMMITS_LIMIT)
}

/// The commits of a remote branch a push of the branch would drop (`commits_behind`), all of them
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteDropped {
  /// The tip of the remote-tracking ref they were read against; `None` without one
  pub remote_tip: Option<String>,
  /// Oldest first, a parent before its child
  pub commits: Vec<DroppedCommit>,
}

/// The commits the remote branch of `branch` has that the branch lacks and a push would drop, by the walks of its
/// status (amended, restacked, reworded and landed ones are not among them, nor those another local branch has), all of
/// them: what `brd pick --remote` takes in. One `for-each-ref` of the tips, then the walks of `compute`
pub fn dropped_commits(git_executor: &GitCommandExecutor, repository_path: &str, remote: &str, branch: StatusBranch<'_>, baseline_branch: &str) -> Result<RemoteDropped> {
  let remote_ref = format!("refs/remotes/{remote}/{}", branch.local_ref);
  let branch_ref = format!("refs/heads/{}", branch.local_ref);
  let tips = ref_tips(git_executor, repository_path, &[remote_ref.as_str(), branch_ref.as_str()])?;
  let commits = BranchCommits {
    local: tips.get(&branch_ref).map_or(branch.local_ref, String::as_str),
    baseline: baseline_branch,
    remote_tip: tips.get(&remote_ref).map(String::as_str),
  };
  let mut status = compute_listing(git_executor, repository_path, &commits, branch.my_email, branch.parent, usize::MAX)?;
  let homes = CommitHomes::beside(branch.local_ref, baseline_branch);
  let (_, mut dropped) = status.split_behind(Some(HomesOf {
    homes: &homes,
    git_executor,
    repository_path,
    full_name: branch.local_ref,
    my_email: branch.my_email,
  }));
  dropped.reverse();
  Ok(RemoteDropped {
    remote_tip: status.remote_tip,
    commits: dropped,
  })
}

/// `compute`, listing all the dropped commits up to `whole_limit`, of more only as many as a status lists
fn compute_listing(
  git_executor: &GitCommandExecutor,
  repository_path: &str,
  branch: &BranchCommits<'_>,
  my_email: Option<&str>,
  parent: Option<StackParent<'_>>,
  whole_limit: usize,
) -> Result<CachedStatus> {
  let BranchCommits {
    local,
    baseline: baseline_branch,
    remote_tip,
  } = *branch;
  let baseline_exclusion = format!("^{baseline_branch}");
  let parent_exclusion = parent.map(|parent| format!("^{}", parent.base));

  let Some(remote_tip) = remote_tip else {
    let mut revs = vec![baseline_exclusion.as_str()];
    revs.extend(parent_exclusion.as_deref());
    revs.push(local);
    let walked = walk(git_executor, repository_path, &revs, my_email)?;
    return Ok(
      BuiltCommits {
        ids: walked.commits,
        mine: walked.mine,
      }
      .unpushed(),
    );
  };

  let ancestors = LazyAncestorKeys {
    git_executor,
    repository_path,
    baseline_exclusion: &baseline_exclusion,
    parent,
    keys: std::cell::OnceCell::new(),
  };
  let (
    unpushed,
    ClassifiedBehind {
      amended,
      restacked,
      landed,
      dropped,
    },
    reworded,
    ancestor_commits_ahead,
    fast_forward,
    other_base,
  ) = if remote_tip == local {
    // the remote branch is at the branch's tip, as after its push: nothing to push and nothing behind, without a walk
    (WalkedCommits::default(), ClassifiedBehind::default(), 0, 0, true, false)
  } else {
    // the local commits whose content the remote lacks: patch-equivalent (rebased) copies and the baseline are left out.
    // The ancestors' commits are in the walk too: a Safe Push of the remote branch lands them, so the ones the remote
    // lacks make it an older piece (`ancestor_commits_ahead`); the rest of the status is of the branch's own commits
    //
    // The walk takes the remote side too (`--left-right`): above the baseline, a remote commit not marked `=` (`<`) has
    // no copy among the commits of the branch and its ancestors. One the walk of the remote commits below marks `=`
    // all the same is a copy of a baseline commit only: an older copy of a commit that landed by another commit (a
    // rebase merge, a cherry-pick, the parent of a stack that landed). The remote branch is no state of the branch
    // then: a pull request from it shows the landed changes again, so it is landed (`landed_copies`). `%m` marks a copy
    // `=` on either side; the remote side's are told by the ids of the walk of the remote commits, the same commits
    //
    // `--boundary` lists the excluded parents of the walked commits too, marked `-`: the bases of the two sides. Two of
    // them, the baseline tip among them, are a branch rebuilt on the baseline tip with the remote on another base
    // (`other_base`, docs/design/remote-status.md, Decision 11); the set does not depend on the order of the walk
    let range = format!("{remote_tip}...{local}");
    let walked = walk_commits_with_messages(
      git_executor,
      repository_path,
      &["--reverse", "--cherry-mark", "--left-right", "--boundary"],
      &[baseline_exclusion.as_str(), &range],
    )?;
    let (boundary, walked): (Vec<_>, Vec<_>) = walked.into_iter().partition(|(commit, _)| commit.mark == '-');
    let bases: HashSet<&str> = boundary.iter().map(|(commit, _)| commit.id.as_str()).collect();
    // the baseline by its commit only: a status against a baseline by name (the refetch after a refused push) tells none
    let other_base = bases.len() > 1 && is_object_id(baseline_branch) && bases.contains(baseline_branch);
    // the remote commits whose content the branch lacks. The baseline counts here, so a remote commit that reached
    // the baseline as a copy (cherry-pick, squash merge) is matched by that copy. `%m` is `=` on both sides: the remote
    // side's copies are the ids the walk of the remote side lists
    let branch_copies: HashSet<&str> = walked.iter().filter(|(commit, _)| commit.mark == '=').map(|(commit, _)| commit.id.as_str()).collect();
    let RemoteCommits {
      behind,
      copies,
      versions,
      fast_forward,
    } = walk_remote(git_executor, repository_path, remote_tip, local, &branch_copies)?;
    let remote_ids: HashSet<&str> = behind.iter().chain(&copies).map(|commit| commit.commit.id.as_str()).collect();
    let (remote_side, walked): (Vec<_>, Vec<_>) = walked.into_iter().partition(|(commit, _)| commit.mark == '<' || remote_ids.contains(commit.id.as_str()));
    let without_branch_copy: HashSet<&str> = remote_side.iter().filter(|(commit, _)| commit.mark != '=').map(|(commit, _)| commit.id.as_str()).collect();
    let landed_copies: Vec<BehindCommit> = copies.into_iter().filter(|copy| without_branch_copy.contains(copy.commit.id.as_str())).collect();
    let ancestor_keys = if walked.is_empty() { None } else { ancestors.get()? };
    let (ancestor_side, own_side): (Vec<_>, Vec<_>) = walked.into_iter().partition(|(commit, _)| ancestor_keys.is_some_and(|keys| keys.contains(&commit.key)));
    let unpushed = walked_commits(own_side.into_iter().map(|(commit, message)| (commit, Some(message))), my_email);

    // a copy the remote has by content but in no version of the branch's: its message or author changed here
    let reworded = count(unpushed.copies.iter().filter(|copy| !versions.contains(copy)).count());
    // an ancestor's commit the remote lacks: new, or a newer version of a remote commit, which is restacked below
    let behind_keys: HashSet<&CommitKey> = behind.iter().map(|commit| &commit.key).collect();
    let ancestor_commits_ahead = count(ancestor_side.iter().filter(|(commit, _)| commit.mark != '=' && !behind_keys.contains(&commit.key)).count());
    let ancestor_copies: Vec<CommitVersion> = ancestor_side
      .into_iter()
      .filter(|(commit, _)| commit.mark == '=')
      .map(|(commit, message)| CommitVersion::new(&commit, message))
      .collect();
    let mut classified = classify_behind(
      git_executor,
      repository_path,
      baseline_branch,
      remote_tip,
      behind,
      landed_copies,
      &unpushed.keys,
      &ancestors,
    )?;
    classified.restacked += reworded_ancestor_copies(&versions, &unpushed.copies, &ancestor_copies);
    debug!(
      amended = classified.amended,
      restacked = classified.restacked,
      landed = classified.landed.len(),
      dropped = classified.dropped.len(),
      reworded,
      ancestor_commits_ahead,
      fast_forward,
      other_base,
      "commits behind"
    );
    (unpushed, classified, reworded, ancestor_commits_ahead, fast_forward, other_base)
  };

  let dropped_count = dropped.len();
  let others_behind = count(
    dropped
      .iter()
      .filter(|behind| !my_email.is_some_and(|my_email| behind.key.email.eq_ignore_ascii_case(my_email)))
      .count(),
  );
  let landed_count = landed.len();
  // a copy of a baseline commit by content whose baseline commit has another identity is counted, not listed
  let listed_landed: Vec<(BehindCommit, String)> = landed.into_iter().filter_map(|(commit, baseline_commit)| Some((commit, baseline_commit?))).collect();
  let listed_count = listed_landed.len();
  Ok(CachedStatus {
    remote_tip: Some(remote_tip.to_string()),
    my_unpushed_count: unpushed.mine,
    unpushed_commits: unpushed.commits,
    commits_behind: count(dropped.len()),
    others_behind,
    dropped_commits: dropped
      .into_iter()
      .take(if dropped_count <= whole_limit {
        dropped_count
      } else {
        kept(dropped_count, DROPPED_COMMITS_LIMIT)
      })
      .map(|behind| CachedDroppedCommit {
        id: behind.commit.id,
        subject: behind.commit.subject,
        author: behind.commit.author,
        author_email: behind.commit.author_email,
        author_time: behind.commit.author_time,
      })
      .collect(),
    commits_amended: amended,
    commits_restacked: restacked,
    commits_landed: count(landed_count),
    landed_commits: listed_landed
      .into_iter()
      .take(kept(listed_count, DROPPED_COMMITS_LIMIT))
      .map(|(behind, baseline_commit)| CachedLandedCommit {
        id: behind.commit.id,
        subject: behind.commit.subject,
        baseline_commit,
      })
      .collect(),
    commits_reworded: reworded,
    ancestor_commits_ahead,
    fast_forward,
    other_base,
  })
}

/// A reporter that forwards every event of a sync to `inner` and keeps the remote statuses and the landing report it
/// emitted, so the caller that keeps the branch table of the sync (the session's run, in the app and the test server)
/// has the remote facts of its branches and the branches the fetched baseline has whole (`BranchTable::from_report`) as
/// `bd` has them from its events
#[derive(Clone)]
pub struct RemoteStatusCollector<P> {
  inner: P,
  statuses: Arc<Mutex<Vec<RemoteStatusUpdate>>>,
  landing: Arc<Mutex<Vec<LandedBranch>>>,
}

impl<P> RemoteStatusCollector<P> {
  pub fn new(inner: P) -> Self {
    Self {
      inner,
      statuses: Arc::default(),
      landing: Arc::default(),
    }
  }

  /// The remote statuses sent so far: of each branch in the order the sync sent them, between branches in no set order
  /// (the statuses of the branches come from parallel tasks, and the page may get them in another order than this list)
  pub fn take_statuses(&self) -> Vec<RemoteStatusUpdate> {
    std::mem::take(&mut *self.statuses.lock().unwrap_or_else(std::sync::PoisonError::into_inner))
  }

  /// The landing report of the sync (`landing` of `SyncEvent::BaselineStatus`): the local commits the fetched baseline
  /// has, by branch; empty before the event
  pub fn take_landing(&self) -> Vec<LandedBranch> {
    std::mem::take(&mut *self.landing.lock().unwrap_or_else(std::sync::PoisonError::into_inner))
  }
}

impl<P: ProgressReporter> ProgressReporter for RemoteStatusCollector<P> {
  fn send(&self, event: SyncEvent) -> Result<()> {
    match &event {
      SyncEvent::RemoteStatusUpdate(status) => self.statuses.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push(status.clone()),
      SyncEvent::BaselineStatus { landing, .. } => landing.clone_into(&mut self.landing.lock().unwrap_or_else(std::sync::PoisonError::into_inner)),
      _ => {}
    }
    self.inner.send(event)
  }
}

/// Forgets the statuses of this process, as a new process starts without them
#[cfg(test)]
pub(crate) fn forget_statuses() {
  STATUS_CACHE.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clear();
}
