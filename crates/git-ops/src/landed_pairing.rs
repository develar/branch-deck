//! The pairing of a local commit with the upstream commit that carries its change: by identity (`CommitKey`) and by
//! patch id. The update check and its resolve session, the landed report (`sync_core::landed`), the remote status of a
//! virtual branch (`sync_core::remote_status`), the robot commit map (`sync_core::robot_commits`) and `brd pick`
//! (`pick`) read it (openspec/specs/repository/landed-commits/spec.md, docs/design/integration-detection.md, "Landed commits").
//!
//! - `CommitKey`: the identity of a commit across a rebase and an amend
//! - the walks: one `rev-list` of the commits a caller matches by `CommitKey` (`walk_commits`), of some authors only
//!   (`walk_commits_by_authors`, `ids_by_key`)
//! - the pairing of an update (`pair_before_replay`: the twins of `pair_twins`, then `with_same_patch_by_authors`;
//!   `with_patch_identical` after a conflict; all of them `pair_landed`): a ladder of proofs (`LandedProof`), one to
//!   one, on the logs of the landed report (`LandedReads`); the pairs by identity alone are candidates, after a conflict
//!   also those by changed lines (`landed_by_lines`) and by merged pull request (`landed_by_pull_request`)
//! - the patch ids: `same_changes` of commit pairs without context, `pair_by_patch_id` and `patch_identical` with it
//! - the interdiff of a candidate and its twin (`interdiffs`): what a drop of the candidate loses
//! - the changed lines of a commit as one id (`change_ids`), whatever its parent: the interdiff of a review

use crate::autosquash_targets::fixups_by_target;
use crate::commit_list::parse_single_commit;
use crate::commit_utils::COMMIT_RECORD_FORMAT;
use crate::landed_by_lines::with_candidates_by_changed_lines;
use crate::landed_by_pull_request::{MergedAsk, with_candidates_by_pull_request};
use crate::merge_tree_output::parse_merge_tree_batch;
use crate::resolve_check::MAX_REPORTED_LINES;
use anyhow::{Result, anyhow, bail};
use domain_types::commit::Commit;
use domain_types::pull_request::MergedPullRequests;
use domain_types::upstream_commit::UpstreamCommit;
use git_executor::git_command_executor::GitCommandExecutor;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::fmt::Write as _;
use sync_utils::commit_subject::{stripped_subject, subject_of};
use tracing::debug;

/// The identity of a commit across a rebase and an amend: the author email, the author time and the subject without the
/// `(prefix)`.
///
/// A rebase (Safe Push, `git rebase`, `cherry-pick`) and an amend keep the author and the author time, and a virtual
/// branch commit carries the message of its local commit without the prefix. So a local commit, its copy on a virtual
/// branch, the baseline commit that landed it (`landed`, openspec/specs/repository/landed-commits/spec.md) and an older version
/// of it on the remote branch (`remote_status`: amended or restacked, docs/design/remote-status.md) share the key. Two
/// different commits of one author with the same subject in the same second share it too; both uses accept that.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CommitKey {
  pub email: String,
  pub time: u32,
  /// The subject without the `(prefix)`, as the virtual branch commit was pushed
  pub subject: String,
}

impl CommitKey {
  /// The key of a commit by its full message
  pub fn from_message(email: &str, time: u32, message: &str) -> Self {
    Self::from_subject(email, time, &subject_of(message))
  }

  /// The key of a commit by its subject as git's `%s` prints it
  pub fn from_subject(email: &str, time: u32, subject: &str) -> Self {
    Self {
      email: email.to_string(),
      time,
      subject: stripped_subject(subject).trim().to_string(),
    }
  }
}

/// `\0` between the fields: the mark (`%m`), the commit and its author; the subject is last, it may contain anything else
const WALK_FORMAT: &str = "--format=%m%x00%H%x00%an%x00%ae%x00%at%x00%s";

/// `WALK_FORMAT` and the raw message (`%B`, lines and all) after one more `\0`, each commit ended by `\x01`, which no
/// message holds
const MESSAGE_WALK_FORMAT: &str = "--format=%m%x00%H%x00%an%x00%ae%x00%at%x00%s%x00%B%x01";

/// A commit of a walk
#[derive(Debug, Clone)]
pub struct WalkedCommit {
  /// `%m`: `<` or `>` for the side of `--left-right`, `=` for a commit `--cherry-mark` finds patch-equivalent to one of
  /// the other side; `>` for every commit of a walk without them
  pub mark: char,
  pub id: String,
  /// The author name
  pub author: String,
  /// The author email, the author time and the subject without the `(prefix)`
  pub key: CommitKey,
  /// As `%s` prints it, with the `(prefix)`
  pub subject: String,
}

/// The commits of `rev-list <options> <revs>`, in the order of the walk. The revs follow `--end-of-options` and come
/// before `--`, so neither a rev that starts with `-` nor one that names a file too is read as something else
pub fn walk_commits(git_executor: &GitCommandExecutor, repository_path: &str, options: &[&str], revs: &[&str]) -> Result<Vec<WalkedCommit>> {
  Ok(
    git_executor
      .execute_command_lines(&walk_args(WALK_FORMAT, options, revs), repository_path)?
      .iter()
      .filter_map(|line| parse_line(line))
      .collect(),
  )
}

/// The commits of `rev-list <revs>` by the authors with `emails` (empty ones left out), in one walk with the authors as
/// fixed strings, so a walk of a monorepo baseline stays small; none, and no process, without an email
pub fn walk_commits_by_authors<'a>(
  git_executor: &GitCommandExecutor,
  repository_path: &str,
  emails: impl IntoIterator<Item = &'a str>,
  revs: &[&str],
) -> Result<Vec<WalkedCommit>> {
  let authors: BTreeSet<String> = emails.into_iter().filter(|email| !email.is_empty()).map(|email| format!("--author=<{email}>")).collect();
  if authors.is_empty() {
    return Ok(Vec::new());
  }
  let mut options = vec!["--fixed-strings"];
  options.extend(authors.iter().map(String::as_str));
  walk_commits(git_executor, repository_path, &options, revs)
}

/// The commits of `rev-list <revs>` by the authors with `emails` by their identity (`walk_commits_by_authors`): the
/// newest commit of an identity names it. The commits of the baseline above a remote branch or a robot's source
/// revision, which may carry an older version of a commit there
pub fn ids_by_key<'a>(git_executor: &GitCommandExecutor, repository_path: &str, emails: impl IntoIterator<Item = &'a str>, revs: &[&str]) -> Result<HashMap<CommitKey, String>> {
  let mut by_key = HashMap::new();
  for commit in walk_commits_by_authors(git_executor, repository_path, emails, revs)? {
    // newest first: the newest commit of an identity names it
    by_key.entry(commit.key).or_insert(commit.id);
  }
  Ok(by_key)
}

/// The commits of `rev-list <options> <revs>` as `walk_commits` reads them, each with its raw message: what a rebased copy
/// keeps and a reword changes
pub fn walk_commits_with_messages(git_executor: &GitCommandExecutor, repository_path: &str, options: &[&str], revs: &[&str]) -> Result<Vec<(WalkedCommit, String)>> {
  let output = git_executor.cmd(&walk_args(MESSAGE_WALK_FORMAT, options, revs), repository_path).bytes()?;
  Ok(
    walk_records(&String::from_utf8_lossy(&output))
      .filter_map(|record| {
        let (fields, message) = record.rsplit_once('\0')?;
        Some((parse_line(fields)?, message.to_string()))
      })
      .collect(),
  )
}

/// The records of a walk whose format ends each commit by `\x01`, which no message holds, without the newline rev-list
/// ends each commit's format with
pub(crate) fn walk_records(output: &str) -> impl Iterator<Item = &str> {
  output.split('\x01').map(|record| record.trim_start_matches('\n')).filter(|record| !record.is_empty())
}

/// `rev-list` with `format`: the revs follow `--end-of-options` and come before `--`
pub(crate) fn walk_args<'a>(format: &'a str, options: &[&'a str], revs: &[&'a str]) -> Vec<&'a str> {
  let mut args = vec!["rev-list", "--no-commit-header", format];
  args.extend_from_slice(options);
  args.push("--end-of-options");
  args.extend_from_slice(revs);
  args.push("--");
  args
}

/// A line of `WALK_FORMAT`; an author time git can't print is 0
fn parse_line(line: &str) -> Option<WalkedCommit> {
  let mut fields = line.splitn(6, '\0');
  let (mark, id, author, email, time) = (fields.next()?.chars().next()?, fields.next()?, fields.next()?, fields.next()?, fields.next()?);
  let subject = fields.next().unwrap_or_default();
  Some(WalkedCommit {
    mark,
    id: id.to_string(),
    author: author.to_string(),
    key: CommitKey::from_subject(email, time.parse().unwrap_or(0), subject),
    subject: subject.to_string(),
  })
}

/// What a check knows when it asks which local commits the upstream may already have
#[derive(Debug, Clone, Copy)]
pub struct LandedScope<'a> {
  pub head: &'a str,
  pub upstream_head: &'a str,
  pub base: &'a str,
  /// The revisions excluded from the local commits besides the upstream (previous upstream tips)
  pub excluded: &'a [String],
}

impl LandedScope<'_> {
  /// The revisions of the local commits: `HEAD ^upstream ^<excluded>`
  fn local_revs(&self) -> Vec<String> {
    let mut revs = vec![self.head.to_string(), format!("^{}", self.upstream_head)];
    revs.extend(self.excluded.iter().map(|rev| format!("^{rev}")));
    revs
  }
}

/// What the pairing of an update reads, the two `log`s that the landed report reads too
/// (`sync_core::landed::find_landed`): the check reads them once and hands them on
#[derive(Debug, Clone, Default)]
pub struct LandedReads {
  /// The local commits (`read_local`), oldest first
  pub local: Vec<Commit>,
  /// The upstream commits since the merge base by the authors of `local` (`read_upstream`), newest first; none without
  /// local commits
  pub upstream: Vec<KeyedCommit>,
}

/// The local commits of `scope` and the upstream commits by their authors: two `log`, one without local commits
pub fn read_landed(git_executor: &GitCommandExecutor, repo_path: &str, scope: LandedScope<'_>) -> Result<LandedReads> {
  Ok(read_landed_with_paths(git_executor, repo_path, scope)?.0)
}

/// `read_landed` with every path the local commits change (a rename as its two paths), from the same `log` of the local
/// commits: which files of an update the local commits change too, the only ones whose replay can lose a binding
/// (`UpdatePlan::check_lost_bindings`)
pub fn read_landed_with_paths(git_executor: &GitCommandExecutor, repo_path: &str, scope: LandedScope<'_>) -> Result<(LandedReads, HashSet<String>)> {
  let (local, paths) = read_local_with_paths(git_executor, repo_path, &scope.local_revs())?;
  if local.is_empty() {
    return Ok((LandedReads::default(), paths));
  }
  let upstream = read_upstream(git_executor, repo_path, &local, scope.base, scope.upstream_head)?;
  Ok((LandedReads { local, upstream }, paths))
}

/// `read_local` with the paths the commits change, from the same `log` (`--name-only -z --no-renames`): after each
/// record, a line end and the paths, each NUL-terminated, then one NUL between two commits
fn read_local_with_paths(git_executor: &GitCommandExecutor, repo_path: &str, revs: &[String]) -> Result<(Vec<Commit>, HashSet<String>)> {
  let format = format!("--pretty=format:{COMMIT_RECORD_FORMAT}");
  let mut args = vec!["log", "--reverse", "--no-merges", format.as_str(), "--name-only", "-z", "--no-renames", "--end-of-options"];
  args.extend(revs.iter().map(String::as_str));
  args.push("--");
  let output = git_executor.cmd(&args, repo_path).bytes()?;
  parse_local_with_paths(&output)
}

/// The output of `read_local_with_paths`
pub(crate) fn parse_local_with_paths(output: &[u8]) -> Result<(Vec<Commit>, HashSet<String>)> {
  let mut commits = Vec::new();
  let mut paths = HashSet::new();
  let mut rest = output;
  loop {
    // the NUL between two commits
    while let Some(after) = rest.strip_prefix(b"\0") {
      rest = after;
    }
    if rest.is_empty() {
      break;
    }
    let end = rest.iter().position(|&byte| byte == 0x1e).ok_or_else(|| anyhow!("A commit record without its end"))?;
    let record = String::from_utf8_lossy(&rest[..end]);
    let record = record.trim();
    if !record.is_empty() {
      commits.push(parse_single_commit(record)?);
    }
    rest = &rest[end + 1..];
    if let Some(after) = rest.strip_prefix(b"\n") {
      rest = after;
      // the paths of the commit, up to the NUL that ends the commit
      while let Some(nul) = rest.iter().position(|&byte| byte == 0) {
        if nul == 0 {
          break;
        }
        paths.insert(String::from_utf8_lossy(&rest[..nul]).into_owned());
        rest = &rest[nul + 1..];
      }
    }
  }
  Ok((commits, paths))
}

/// A commit of the upstream, or one that stays local
#[derive(Debug, Clone)]
pub struct KeyedCommit {
  pub key: CommitKey,
  /// The subject with the `(prefix)`, which names the branch
  pub subject: String,
  pub upstream: UpstreamCommit,
}

/// `\x01` starts a commit, NUL ends a field; the message is last
const KEYED_FORMAT: &str = "--format=%x01%H%x00%ae%x00%at%x00%an%x00%cn%x00%ct%x00%B";

/// The commits of `log --no-merges <filters> <revs>` with their identity and what the landed report shows of them
pub fn read_keyed(git_executor: &GitCommandExecutor, repo_path: &str, revs: &[String], filters: &[String]) -> Result<Vec<KeyedCommit>> {
  let mut args = vec!["log", "--no-merges", KEYED_FORMAT];
  args.extend(filters.iter().map(String::as_str));
  args.push("--end-of-options");
  args.extend(revs.iter().map(String::as_str));
  args.push("--");
  let output = git_executor.execute_command(&args, repo_path)?;
  Ok(
    output
      .split('\x01')
      .filter(|record| !record.trim().is_empty())
      .filter_map(|record| {
        let mut fields = record.splitn(7, '\0');
        let (id, email, author_time, author, committer, commit_time, message) = (
          fields.next()?,
          fields.next()?,
          fields.next()?,
          fields.next()?,
          fields.next()?,
          fields.next()?,
          fields.next()?,
        );
        let subject = subject_of(message);
        Some(KeyedCommit {
          key: CommitKey::from_message(email, author_time.parse().ok()?, message),
          subject,
          upstream: UpstreamCommit {
            id: id.to_string(),
            author: author.to_string(),
            committer: committer.to_string(),
            time: commit_time.parse().ok()?,
          },
        })
      })
      .collect(),
  )
}

/// The local commits of `revs`, oldest first, as the sync reads them
pub fn read_local(git_executor: &GitCommandExecutor, repo_path: &str, revs: &[String]) -> Result<Vec<Commit>> {
  let format = format!("--pretty=format:{COMMIT_RECORD_FORMAT}");
  let mut args = vec!["log", "--reverse", "--no-merges", format.as_str(), "--end-of-options"];
  args.extend(revs.iter().map(String::as_str));
  args.push("--");
  let output = git_executor.execute_command(&args, repo_path)?;
  output.split('\x1e').map(str::trim).filter(|record| !record.is_empty()).map(parse_single_commit).collect()
}

/// The upstream commits since `base` by the authors of the `local` commits: one `log`, the authors as fixed strings, so a
/// monorepo upstream stays small
pub fn read_upstream(git_executor: &GitCommandExecutor, repo_path: &str, local: &[Commit], base: &str, upstream_head: &str) -> Result<Vec<KeyedCommit>> {
  let emails: BTreeSet<&str> = local.iter().map(|c| c.author_email.as_str()).filter(|email| !email.is_empty()).collect();
  let mut filters = vec!["--fixed-strings".to_string()];
  filters.extend(emails.iter().map(|email| format!("--author=<{email}>")));
  read_keyed(git_executor, repo_path, &[format!("{base}..{upstream_head}")], &filters)
}

/// The upstream commit of each key; the newest when two share one
pub fn by_key(upstream: &[KeyedCommit]) -> HashMap<&CommitKey, &UpstreamCommit> {
  let mut by_key = HashMap::with_capacity(upstream.len());
  for commit in upstream {
    by_key.entry(&commit.key).or_insert(&commit.upstream);
  }
  by_key
}

/// The context of the diffs a patch id is taken of
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PatchContext {
  /// Git's default: as `git rebase` and `rev-list --cherry-mark` compare
  Default,
  /// None (`-U0`): only the changed lines, so a change rebuilt on a changed parent keeps its patch id
  None,
}

/// How `patch-id` hashes a diff
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PatchIdMode {
  /// `--stable`: whitespace ignored
  Stable,
  /// `--verbatim`: every byte of the changed lines
  Verbatim,
}

/// The patch id of each commit (`patch-id` of one `diff-tree --stdin -p` of its diff against its first parent), by
/// commit; a commit without changes has none
pub(crate) fn patch_ids(
  git_executor: &GitCommandExecutor,
  repo_path: &str,
  commits: impl IntoIterator<Item = impl AsRef<str>>,
  context: PatchContext,
  mode: PatchIdMode,
) -> Result<HashMap<String, String>> {
  let mut args = vec!["diff-tree", "--stdin", "-p"];
  if context == PatchContext::None {
    args.push("-U0");
  }
  args.extend(["--no-renames", "--no-ext-diff", "--no-textconv"]);
  let patches = diff_tree_stdin(git_executor, repo_path, &args, commits)?;
  let mode = match mode {
    PatchIdMode::Stable => "--stable",
    PatchIdMode::Verbatim => "--verbatim",
  };
  let ids = git_executor.cmd(&["patch-id", mode], repo_path).stdin(&patches).bytes()?;
  // `<patch id> <commit>` per commit with changes
  Ok(
    String::from_utf8_lossy(&ids)
      .lines()
      .filter_map(|line| line.split_once(' ').map(|(patch, commit)| (commit.to_string(), patch.to_string())))
      .collect(),
  )
}

/// The output of `diff-tree <args>` (`--stdin` among them) for `commits`, one per line of its stdin
fn diff_tree_stdin(git_executor: &GitCommandExecutor, repo_path: &str, args: &[&str], commits: impl IntoIterator<Item = impl AsRef<str>>) -> Result<Vec<u8>> {
  git_executor.cmd(args, repo_path).stdin(lines_of(commits).as_bytes()).bytes()
}

/// One line per item: the stdin of a `--stdin` git
fn lines_of(items: impl IntoIterator<Item = impl AsRef<str>>) -> String {
  items.into_iter().fold(String::new(), |mut input, item| {
    let _ = writeln!(input, "{}", item.as_ref());
    input
  })
}

/// The changed lines of each commit as one id, by commit: `patch-id --verbatim` of its diff without context (`-U0`)
/// against its first parent, so two commits share it when they change the same lines in the same way, whatever their
/// parents and line numbers; a commit without changes has none. What the interdiff of a review (crates/review-plan)
/// pairs a reworded commit by. One `diff-tree --stdin -p` and one `patch-id`, none without commits
pub fn change_ids(git_executor: &GitCommandExecutor, repo_path: &str, commits: &[&str]) -> Result<HashMap<String, String>> {
  if commits.is_empty() {
    return Ok(HashMap::new());
  }
  patch_ids(git_executor, repo_path, commits, PatchContext::None, PatchIdMode::Verbatim)
}

/// Which of the `(older, newer)` pairs make the same changes: the patch ids of their diffs without context (`-U0`; a
/// patch id ignores the line numbers and whitespace) are equal. One `diff-tree --stdin` and one `patch-id`, none
/// without pairs
pub fn same_changes(git_executor: &GitCommandExecutor, repository_path: &str, pairs: &[(&str, &str)]) -> Result<Vec<bool>> {
  same_patch_ids(git_executor, repository_path, pairs, PatchContext::None)
}

/// Which pairs have equal `patch-id --stable` of their diffs with `context`: one `diff-tree --stdin -p` and one
/// `patch-id`, none without pairs
fn same_patch_ids(git_executor: &GitCommandExecutor, repository_path: &str, pairs: &[(&str, &str)], context: PatchContext) -> Result<Vec<bool>> {
  if pairs.is_empty() {
    return Ok(Vec::new());
  }
  let patch_of = patch_ids(
    git_executor,
    repository_path,
    pairs.iter().flat_map(|(one, other)| [one, other]),
    context,
    PatchIdMode::Stable,
  )?;
  Ok(pairs.iter().map(|(one, other)| same_value(&patch_of, one, other)).collect())
}

/// Both have a value, and it is the same
fn same_value<V: PartialEq>(values: &HashMap<String, V>, one: &str, other: &str) -> bool {
  values.get(one).is_some_and(|value| values.get(other) == Some(value))
}

/// How the upstream proves that it has the change of a local commit (openspec/specs/repository/landed-commits/spec.md, "The
/// proof"): only a proven commit is left out of a replay
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LandedProof {
  /// The same patch id with context, as `git rebase` and `rev-list --cherry-mark` compare
  #[default]
  PatchId,
  /// The upstream commit is the local one cherry-picked onto the upstream commit's own parent:
  /// `merge-tree --merge-base L^ T^ L` writes the tree of `T`. Binary files, modes and whitespace included
  Replayed,
  /// The same changed lines (`patch-id --verbatim` of the diffs without context) and the same paths, statuses and
  /// modes, with the same new object of each binary file and gitlink: a change rebuilt where the context lines differ
  /// so much that its cherry-pick conflicts
  ChangedLines,
}

/// A local commit left out of the replay: the upstream has `upstream`, which carries its change by `proof`
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LandedDrop {
  pub commit: String,
  pub upstream: String,
  /// A session of an older brd has only `patch_id` drops, without the field
  #[serde(default)]
  pub proof: LandedProof,
}

/// The local commits (`local`) whose patch id equals that of an upstream commit since the merge base, with that commit:
/// one `rev-list --cherry-mark` marks the commits of both sides that have a counterpart, then one `diff-tree --stdin -p`
/// and one `patch-id --stable` pair them one to one (`pair_by_patch_id`). As `git rebase` does, they are left out of the
/// replay; the patch id is the proof that the upstream has their change. The local and the upstream commits of `proven`,
/// which an earlier proof paired, take no part
pub fn patch_identical(git_executor: &GitCommandExecutor, repo_path: &str, upstream_head: &str, head: &str, local: &[String], proven: &[LandedDrop]) -> Result<Vec<LandedDrop>> {
  let marked = git_executor.execute_command_lines(&["rev-list", "--cherry-mark", "--no-merges", &format!("{upstream_head}...{head}"), "--"], repo_path)?;
  let equivalent: Vec<&str> = marked.iter().filter_map(|line| line.strip_prefix('=')).collect();
  if equivalent.is_empty() {
    return Ok(Vec::new());
  }
  let local_set: HashSet<&str> = local.iter().map(String::as_str).collect();
  let taken: HashSet<&str> = proven.iter().flat_map(|drop| [drop.commit.as_str(), drop.upstream.as_str()]).collect();
  let marked: HashSet<&str> = equivalent.iter().copied().filter(|commit| !taken.contains(commit)).collect();
  // in the order of `local`, so the oldest local commit takes the upstream commit
  let local: Vec<&str> = local.iter().map(String::as_str).filter(|commit| marked.contains(commit)).collect();
  let upstream: Vec<&str> = equivalent.into_iter().filter(|commit| marked.contains(commit) && !local_set.contains(commit)).collect();
  pair_by_patch_id(git_executor, repo_path, &local, &upstream)
}

/// Each commit of `local` with a commit of `upstream` that has its patch id (`patch-id --stable` of one
/// `diff-tree --stdin -p` of both lists), in the order of `local`: one to one, each takes the first commit of `upstream`
/// with its patch id that no earlier one took, so a change made twice locally (A, a revert of A, A again) with one copy
/// upstream pairs once. A commit without one is left out
pub fn pair_by_patch_id(git_executor: &GitCommandExecutor, repo_path: &str, local: &[&str], upstream: &[&str]) -> Result<Vec<LandedDrop>> {
  if local.is_empty() || upstream.is_empty() {
    return Ok(Vec::new());
  }
  let patch_of = patch_ids(git_executor, repo_path, local.iter().chain(upstream), PatchContext::Default, PatchIdMode::Stable)?;
  let local_set: HashSet<&str> = local.iter().copied().collect();
  let mut upstream_by_patch: HashMap<&str, VecDeque<&str>> = HashMap::new();
  for commit in upstream.iter().filter(|commit| !local_set.contains(*commit)) {
    if let Some(patch) = patch_of.get(*commit) {
      upstream_by_patch.entry(patch).or_default().push_back(commit);
    }
  }
  Ok(
    local
      .iter()
      .filter_map(|commit| {
        let upstream = upstream_by_patch.get_mut(patch_of.get(*commit)?.as_str())?.pop_front()?;
        Some(LandedDrop {
          commit: (*commit).to_string(),
          upstream: upstream.to_string(),
          proof: LandedProof::PatchId,
        })
      })
      .collect(),
  )
}

/// The commits of `local` (on the side of `head`) whose patch id equals that of a commit of `upstream_head` above their
/// merge base, each with that commit: one `rev-list --cherry-mark --left-only` marks the commits of the upstream side
/// that have a counterpart, then `pair_by_patch_id` pairs them one to one. Only the upstream side is marked, so a commit
/// of the side of `head` that is no local commit (one below the commit a lease started at) is never taken as the
/// upstream one. None, and one process, when nothing is marked
pub fn present_by_patch_id(git_executor: &GitCommandExecutor, repo_path: &str, upstream_head: &str, head: &str, local: &[&str]) -> Result<Vec<LandedDrop>> {
  if local.is_empty() {
    return Ok(Vec::new());
  }
  let marked = git_executor.execute_command_lines(
    &["rev-list", "--cherry-mark", "--left-only", "--no-merges", &format!("{upstream_head}...{head}"), "--"],
    repo_path,
  )?;
  let equivalent: Vec<&str> = marked.iter().filter_map(|line| line.strip_prefix('=')).collect();
  pair_by_patch_id(git_executor, repo_path, local, &equivalent)
}

/// A local commit with a counterpart upstream that nothing proves (`CandidateBy`), so it is never left out by itself: by
/// its identity (an amend after the push, a robot that folded its fixups in, an independent fix), or after a conflict by
/// the changed lines of the set of commits it starts (the squash of a pull request) or by the merged pull request that
/// pushed its unit. A resolve session keeps it in its state: the round of each commit of its unit offers `--landed`
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LandedCandidate {
  pub commit: String,
  /// The upstream commit with its `CommitKey`, with the changed lines of the unit, or the merge commit of the pull request
  /// that pushed the unit
  pub upstream: String,
  /// The later local commits it landed with, oldest first, that no proof left out: by its identity its fixups
  /// (`autosquash_targets`), as a robot that autosquashes folds them in; by changed lines the other commits of its set; by
  /// pull request the other commits the pull request pushed
  #[serde(default, skip_serializing_if = "Vec::is_empty", alias = "fixups")]
  pub landed_with: Vec<String>,
  #[serde(default, skip_serializing_if = "CandidateBy::is_key")]
  pub by: CandidateBy,
}

/// What pairs a candidate with its upstream commit
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CandidateBy {
  /// The same `CommitKey`
  #[default]
  Key,
  /// After a conflict: the changed lines of its unit, summed in order, equal those of the upstream commit
  /// (`landed_by_lines`), under another key, e.g. a pull request squashed by GitHub
  ChangedLines,
  /// After a conflict: GitHub merged the pull request of this number, which pushed the unit, as the upstream commit
  /// (`landed_by_pull_request`), whatever its lines and its author, e.g. a squash with an edit of the review or under a
  /// noreply address
  PullRequest(u32),
}

impl CandidateBy {
  #[expect(clippy::trivially_copy_pass_by_ref, reason = "the signature of `skip_serializing_if`")]
  const fn is_key(&self) -> bool {
    matches!(self, Self::Key)
  }
}

impl LandedCandidate {
  /// The last commit of its unit: what leaving it out has to keep is the change from its parent to there
  pub fn last(&self) -> &str {
    self.landed_with.last().unwrap_or(&self.commit)
  }

  /// The commit and the commits it landed with, oldest first: the local change that its upstream commit may carry
  pub fn unit(&self) -> impl Iterator<Item = &str> {
    std::iter::once(self.commit.as_str()).chain(self.landed_with.iter().map(String::as_str))
  }

  /// Whether leaving out the commit alone is a set to try: by its identity, a fixup made after the push may be what its
  /// upstream commit lacks; by changed lines or by pull request only the whole unit is it
  fn may_land_alone(&self) -> bool {
    self.by == CandidateBy::Key && !self.landed_with.is_empty()
  }
}

/// The local commits of an update paired with the upstream commits that carry their change
/// (openspec/specs/repository/landed-commits/spec.md, "The proof"): one to one, each upstream commit pairs with at most one local
/// commit, or one set of them, in the order of the local commits; merge commits never pair
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LandedPairing {
  /// The local commits, oldest first
  pub local: Vec<String>,
  /// The proven pairs, in the order of `local`: a replay leaves them out
  pub drops: Vec<LandedDrop>,
  /// The pairs nothing proves (`CandidateBy`), in the order of `local`
  pub candidates: Vec<LandedCandidate>,
}

impl LandedPairing {
  /// No pairs: the local commits as `rev-list` read them, oldest first
  pub const fn unpaired(local: Vec<String>) -> Self {
    Self {
      local,
      drops: Vec::new(),
      candidates: Vec::new(),
    }
  }

  /// The commits of the units of the candidates, in the order of `local`: what the upstream likely has
  pub fn likely_landed(&self) -> Vec<String> {
    let likely: HashSet<&str> = self.candidates.iter().flat_map(LandedCandidate::unit).collect();
    self.local.iter().filter(|commit| likely.contains(commit.as_str())).cloned().collect()
  }

  /// The sets of local commits that a replay which still conflicts without the drops tries to leave out too: the units
  /// of the candidates, then the candidates by identity alone with the units by changed lines. A fixup made after the
  /// push makes the first set lose its change, and the second set is tried
  pub fn candidate_sets(&self) -> Vec<Vec<String>> {
    if self.candidates.is_empty() {
      return Vec::new();
    }
    let all = self.likely_landed();
    if !self.candidates.iter().any(LandedCandidate::may_land_alone) {
      return vec![all];
    }
    let second: HashSet<&str> = self
      .candidates
      .iter()
      .flat_map(|candidate| {
        let whole = if candidate.by == CandidateBy::Key { 0 } else { candidate.landed_with.len() };
        candidate.unit().take(whole + 1)
      })
      .collect();
    let second = self.local.iter().filter(|commit| second.contains(commit.as_str())).cloned().collect();
    vec![all, second]
  }
}

/// Pair the local commits of `scope` with the upstream commits since the merge base (`LandedPairing`): the pairing
/// before the replay (`pair_before_replay`), then the pairing after a conflict (`pair_after_conflict`) without the merged
/// pull requests, the pairing of an update whose replay conflicted.
pub fn pair_landed(git_executor: &GitCommandExecutor, repo_path: &str, scope: LandedScope<'_>) -> Result<LandedPairing> {
  let reads = read_landed(git_executor, repo_path, scope)?;
  let before = pair_before_replay(git_executor, repo_path, &reads)?;
  Ok(pair_after_conflict(git_executor, repo_path, scope, &reads, before.pairing, &before.paths, None)?.pairing)
}

/// The sets of paths that commits change against their first parents (`changed_path_sets`), by commit
pub type PathSets = HashMap<String, BTreeSet<Vec<u8>>>;

/// The pairing before the replay (`pair_before_replay`) with what it read that the pairing after a conflict reads again
#[derive(Debug, Clone, Default)]
pub struct BeforeReplay {
  pub pairing: LandedPairing,
  /// The sets of paths of the local and the upstream commits that no twin took (`with_same_patch_by_authors`); none when
  /// either side had no such commit. The landed report of the check reads them too (`UpdatePlan::landed_paths`)
  pub paths: PathSets,
}

/// The pairing of every check of an update before its replay: the twins (`pair_twins`), then the commits of the same
/// patch under another key by the same authors (`with_same_patch_by_authors`). `git replay` drops a commit only when it
/// becomes empty, and the merge of a commit the upstream has onto other context can add its lines a second time
pub fn pair_before_replay(git_executor: &GitCommandExecutor, repo_path: &str, reads: &LandedReads) -> Result<BeforeReplay> {
  let twins = pair_twins(git_executor, repo_path, reads)?;
  let (pairing, paths) = with_same_patch_by_authors(git_executor, repo_path, reads, twins)?;
  Ok(BeforeReplay { pairing, paths })
}

/// The pairing after a conflict (`pair_after_conflict`) and what it asked of the merged pull requests
#[derive(Debug, Clone)]
pub struct AfterConflict {
  pub pairing: LandedPairing,
  /// `None` when no local commit was left that nothing took: nothing was asked
  pub asked: Option<MergedAsk>,
}

/// The pairing of an update whose replay conflicted, after the pairing before it (`pairing`, with the `paths` it read,
/// `BeforeReplay`): the commits of the same patch by any author (`with_patch_identical`), the candidates by the
/// changed lines of a set of commits (`landed_by_lines::with_candidates_by_changed_lines`), then the candidates by the
/// merged pull requests that `merged` answers (`landed_by_pull_request::with_candidates_by_pull_request`)
pub fn pair_after_conflict(
  git_executor: &GitCommandExecutor,
  repo_path: &str,
  scope: LandedScope<'_>,
  reads: &LandedReads,
  pairing: LandedPairing,
  paths: &PathSets,
  merged: Option<&dyn MergedPullRequests>,
) -> Result<AfterConflict> {
  let pairing = with_patch_identical(git_executor, repo_path, scope, reads, pairing)?;
  let pairing = with_candidates_by_changed_lines(git_executor, repo_path, reads, paths, pairing)?;
  let (pairing, asked) = with_candidates_by_pull_request(git_executor, repo_path, scope, reads, merged, pairing)?;
  Ok(AfterConflict { pairing, asked })
}

/// Pair each local commit of `reads` with the upstream commit of its `CommitKey`, one to one, the oldest local commit of
/// a key with the oldest upstream one, and prove each pair by a ladder, each rung only for the pairs the one before left
/// (`LandedProof`):
/// 1. `patch_id`: one `diff-tree --stdin -p` and one `patch-id --stable` of the pairs;
/// 2. `replayed`: one `merge-tree --stdin` and one `rev-parse` of the upstream trees for all pairs, each pair against its
///    own upstream parent;
/// 3. `changed_lines`: the pairs whose cherry-pick conflicts on its context, one `diff-tree -p -U0` with one
///    `patch-id --verbatim` and one `diff-tree --raw --numstat`.
///
/// The pairs that no rung proves are the candidates. No process without pairs.
pub fn pair_twins(git_executor: &GitCommandExecutor, repo_path: &str, reads: &LandedReads) -> Result<LandedPairing> {
  // oldest first, so the oldest local commit of a key takes the oldest upstream one
  let mut by_key: HashMap<&CommitKey, VecDeque<&str>> = HashMap::new();
  for commit in reads.upstream.iter().rev() {
    by_key.entry(&commit.key).or_default().push_back(commit.upstream.id.as_str());
  }
  let mut pairs: Vec<(&str, &str)> = Vec::new();
  for commit in &reads.local {
    let key = CommitKey::from_message(&commit.author_email, commit.author_timestamp, &commit.message);
    if let Some(upstream) = by_key.get_mut(&key).and_then(VecDeque::pop_front) {
      pairs.push((commit.id.as_str(), upstream));
    }
  }

  let same_patch = same_patch_ids(git_executor, repo_path, &pairs, PatchContext::Default)?;
  let unpatched: Vec<(&str, &str)> = pairs.iter().zip(&same_patch).filter(|(_, same)| !**same).map(|(pair, _)| *pair).collect();
  let replayed = replayed_pairs(git_executor, repo_path, &unpatched)?;
  let conflicting: Vec<(&str, &str)> = unpatched.iter().zip(&replayed).filter(|(_, replayed)| !**replayed).map(|(pair, _)| *pair).collect();
  let changed_lines = same_changed_lines(git_executor, repo_path, &conflicting)?;
  let mut by_replay = unpatched.iter().zip(replayed);
  let mut by_lines = conflicting.iter().zip(changed_lines);
  let mut drops = Vec::new();
  let mut candidates: Vec<(&str, &str)> = Vec::new();
  for (pair, same_patch) in pairs.iter().zip(same_patch) {
    let proof = if same_patch {
      Some(LandedProof::PatchId)
    } else if by_replay.next().is_some_and(|(_, replayed)| replayed) {
      Some(LandedProof::Replayed)
    } else {
      by_lines.next().and_then(|(_, same)| same.then_some(LandedProof::ChangedLines))
    };
    match proof {
      Some(proof) => drops.push(LandedDrop {
        commit: pair.0.to_string(),
        upstream: pair.1.to_string(),
        proof,
      }),
      None => candidates.push(*pair),
    }
  }
  Ok(pairing_of(reads, drops, &candidates))
}

/// The pairing of `twins` (`pair_twins`) with the local commits that no twin proves whose patch id equals that of an
/// upstream commit of `reads` (by the authors of the local commits) that no proof took: the same patch under another
/// key, e.g. a commit the upstream reworded or the squash of a pull request of one commit. They are left out as
/// `patch_id`, as `git rebase` leaves them out; a candidate whose commit or upstream commit they take is a candidate no
/// more. As git compares, the sets of changed paths come first: one `diff-tree --stdin -r -z --name-only` of both sides,
/// none without commits on either side, then the processes of `pair_by_patch_id` only for the commits whose set of paths
/// the other side has. A copy by another author is left to `with_patch_identical`, whose walk of the whole upstream
/// costs seconds in a monorepo
fn with_same_patch_by_authors(git_executor: &GitCommandExecutor, repo_path: &str, reads: &LandedReads, twins: LandedPairing) -> Result<(LandedPairing, PathSets)> {
  let taken: HashSet<&str> = twins.drops.iter().flat_map(|drop| [drop.commit.as_str(), drop.upstream.as_str()]).collect();
  let local: Vec<&str> = twins.local.iter().map(String::as_str).filter(|commit| !taken.contains(commit)).collect();
  let upstream: Vec<&str> = reads
    .upstream
    .iter()
    .map(|commit| commit.upstream.id.as_str())
    .filter(|commit| !taken.contains(commit))
    .collect();
  if local.is_empty() || upstream.is_empty() {
    return Ok((twins, PathSets::new()));
  }
  let paths = changed_path_sets(git_executor, repo_path, local.iter().chain(&upstream))?;
  let local_sets: HashSet<&BTreeSet<Vec<u8>>> = local.iter().filter_map(|commit| paths.get(*commit)).collect();
  let upstream: Vec<&str> = upstream
    .into_iter()
    .filter(|commit| paths.get(*commit).is_some_and(|set| local_sets.contains(set)))
    .collect();
  let upstream_sets: HashSet<&BTreeSet<Vec<u8>>> = upstream.iter().filter_map(|commit| paths.get(*commit)).collect();
  let local: Vec<&str> = local
    .into_iter()
    .filter(|commit| paths.get(*commit).is_some_and(|set| upstream_sets.contains(set)))
    .collect();
  let found = pair_by_patch_id(git_executor, repo_path, &local, &upstream)?;
  Ok((with_found(reads, twins, found), paths))
}

/// The set of paths each commit changes against its first parent, by commit: one `diff-tree --stdin -r -z --name-only
/// --no-renames`, whose output names a commit before its paths; a commit without changes has none
pub(crate) fn changed_path_sets(git_executor: &GitCommandExecutor, repo_path: &str, commits: impl IntoIterator<Item = impl AsRef<str>>) -> Result<PathSets> {
  let commits: Vec<String> = commits.into_iter().map(|commit| commit.as_ref().to_string()).collect();
  let output = diff_tree_stdin(git_executor, repo_path, &["diff-tree", "--stdin", "-r", "-z", "--name-only", "--no-renames"], &commits)?;
  let ids: HashSet<&[u8]> = commits.iter().map(String::as_bytes).collect();
  let mut sets = PathSets::new();
  let mut current: Option<&[u8]> = None;
  for field in output.split(|&b| b == 0).filter(|field| !field.is_empty()) {
    // a commit of the input names the paths after it: no path is the full id of a commit of the input
    if ids.contains(field) {
      current = Some(field);
    } else if let Some(commit) = current {
      sets.entry(String::from_utf8_lossy(commit).into_owned()).or_default().insert(field.to_vec());
    }
  }
  Ok(sets)
}

/// `twins` with the local commits `found` proves: their drops added, a candidate whose commit or upstream commit they
/// take a candidate no more
fn with_found(reads: &LandedReads, twins: LandedPairing, found: Vec<LandedDrop>) -> LandedPairing {
  if found.is_empty() {
    return twins;
  }
  let taken: HashSet<&str> = found.iter().flat_map(|drop| [drop.commit.as_str(), drop.upstream.as_str()]).collect();
  let candidates: Vec<(&str, &str)> = twins
    .candidates
    .iter()
    .filter(|candidate| !taken.contains(candidate.commit.as_str()) && !taken.contains(candidate.upstream.as_str()))
    .map(|candidate| (candidate.commit.as_str(), candidate.upstream.as_str()))
    .collect();
  let drops = twins.drops.iter().cloned().chain(found).collect();
  pairing_of(reads, drops, &candidates)
}

/// The pairing before the replay (`pair_before_replay`) with the rung that only an update whose replay conflicts runs:
/// the local commits that no proof took, whose patch id equals that of an upstream commit since the merge base that no
/// proof took (`patch_identical`, e.g. a copy by another author). They are left out as `patch_id`; a candidate whose commit or
/// upstream commit they take is a candidate no more. One `rev-list --cherry-mark`, the processes of `pair_by_patch_id`
/// only for marked commits
fn with_patch_identical(git_executor: &GitCommandExecutor, repo_path: &str, scope: LandedScope<'_>, reads: &LandedReads, twins: LandedPairing) -> Result<LandedPairing> {
  if twins.local.is_empty() {
    return Ok(twins);
  }
  let found = patch_identical(git_executor, repo_path, scope.upstream_head, scope.head, &twins.local, &twins.drops)?;
  Ok(with_found(reads, twins, found))
}

/// The pairing of the local commits of `reads` with the proven `drops` and the `candidates`: the drops in the order of
/// the local commits, each candidate with its local fixups that are no drop
fn pairing_of(reads: &LandedReads, mut drops: Vec<LandedDrop>, candidates: &[(&str, &str)]) -> LandedPairing {
  let local = &reads.local;
  let mut pairing = LandedPairing::unpaired(local.iter().map(|commit| commit.id.clone()).collect());
  let position: HashMap<&str, usize> = pairing.local.iter().enumerate().map(|(index, id)| (id.as_str(), index)).collect();
  drops.sort_by_key(|drop| position.get(drop.commit.as_str()).copied());

  let dropped: HashSet<&str> = drops.iter().map(|drop| drop.commit.as_str()).collect();
  let mut fixups = fixups_by_target(local, |commit| !dropped.contains(commit));
  pairing.candidates = candidates
    .iter()
    .map(|(commit, upstream)| LandedCandidate {
      commit: (*commit).to_string(),
      upstream: (*upstream).to_string(),
      landed_with: fixups.remove(commit).unwrap_or_default(),
      by: CandidateBy::Key,
    })
    .collect();
  debug!(drops = drops.len(), candidates = pairing.candidates.len(), "landed pairing");
  pairing.drops = drops;
  pairing
}

/// Whether the change of the unit of each of `candidates`, from the parent of its commit to its last commit
/// (`LandedCandidate::last`), is already in each of `tips`: its merge into the tip is clean and writes the tip's tree. By
/// candidate, then by tip. One `merge-tree --stdin` of every pair and one `rev-parse` of the trees of the tips, none
/// without candidates or tips
pub fn units_already_in(git_executor: &GitCommandExecutor, repo_path: &str, candidates: &[&LandedCandidate], tips: &[&str]) -> Result<Vec<Vec<bool>>> {
  if candidates.is_empty() || tips.is_empty() {
    return Ok(vec![vec![false; tips.len()]; candidates.len()]);
  }
  let input = lines_of(
    candidates
      .iter()
      .flat_map(|candidate| tips.iter().map(move |tip| format!("{}^ -- {tip} {}", candidate.commit, candidate.last()))),
  );
  let output = git_executor
    .cmd(&["merge-tree", "--write-tree", "--stdin", "-z", "--no-messages"], repo_path)
    .stdin(input.as_bytes())
    .bytes()?;
  let merges = parse_merge_tree_batch(&output, candidates.len() * tips.len())?;
  let mut args = vec!["rev-parse".to_string()];
  args.extend(tips.iter().map(|tip| format!("{tip}^{{tree}}")));
  let args: Vec<&str> = args.iter().map(String::as_str).collect();
  let trees = git_executor.execute_command_lines(&args, repo_path)?;
  if trees.len() != tips.len() {
    bail!("rev-parse printed {} trees for {} commits", trees.len(), tips.len());
  }
  Ok(
    merges
      .chunks(tips.len())
      .map(|merges| merges.iter().zip(&trees).map(|(merge, tree)| merge.clean && merge.output.tree == *tree).collect())
      .collect(),
  )
}

/// Which `(local, upstream)` pairs are a cherry-pick: the merge of the local commit's change onto the upstream commit's
/// parent (`merge-tree --merge-base L^ T^ L`) writes the upstream commit's tree. One `merge-tree --stdin` for all pairs
/// and one `rev-parse` of the upstream trees, none without pairs
fn replayed_pairs(git_executor: &GitCommandExecutor, repo_path: &str, pairs: &[(&str, &str)]) -> Result<Vec<bool>> {
  if pairs.is_empty() {
    return Ok(Vec::new());
  }
  let input = lines_of(pairs.iter().map(|(local, upstream)| format!("{local}^ -- {upstream}^ {local}")));
  let output = git_executor
    .cmd(&["merge-tree", "--write-tree", "--stdin", "-z", "--no-messages"], repo_path)
    .stdin(input.as_bytes())
    .bytes()?;
  let merges = parse_merge_tree_batch(&output, pairs.len())?;
  let mut args = vec!["rev-parse".to_string()];
  args.extend(pairs.iter().map(|(_, upstream)| format!("{upstream}^{{tree}}")));
  let args: Vec<&str> = args.iter().map(String::as_str).collect();
  let trees = git_executor.execute_command_lines(&args, repo_path)?;
  if trees.len() != pairs.len() {
    bail!("rev-parse printed {} trees for {} commits", trees.len(), pairs.len());
  }
  // a conflicted merge writes markers into its tree: the tree alone tells
  Ok(merges.iter().zip(&trees).map(|(merge, tree)| merge.output.tree == *tree).collect())
}

/// Which `(local, upstream)` pairs change the same lines in the same way: equal `patch-id --verbatim` of the diffs
/// without context, and equal `raw_changes`. Three processes, none without pairs
fn same_changed_lines(git_executor: &GitCommandExecutor, repo_path: &str, pairs: &[(&str, &str)]) -> Result<Vec<bool>> {
  if pairs.is_empty() {
    return Ok(Vec::new());
  }
  let commits = || pairs.iter().flat_map(|(local, upstream)| [local, upstream]);
  let patch_of = patch_ids(git_executor, repo_path, commits(), PatchContext::None, PatchIdMode::Verbatim)?;
  let raw_of = raw_changes(git_executor, repo_path, commits())?;
  Ok(
    pairs
      .iter()
      .map(|(local, upstream)| same_value(&patch_of, local, upstream) && raw_of.get(*local) == raw_of.get(*upstream))
      .collect(),
  )
}

/// The lines of one path that one side of a twin changes and the other does not: `+<line>` added, `-<line>` removed,
/// `mode <old> <new>` and `binary <blob>` for what no line shows; at most `MAX_REPORTED_LINES`
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[cfg_attr(feature = "schemars", derive(schemars::JsonSchema))]
pub struct PathLines {
  pub path: String,
  pub lines: Vec<String>,
}

/// How a local commit (with its fixups) and its upstream twin differ, by their changed lines (`interdiffs`)
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Interdiff {
  /// What the local side changes and the twin does not: what a drop of the local commit loses
  pub local_only: Vec<PathLines>,
  /// What the twin changes and the local side does not: the upstream's own change, e.g. a fixup folded in upstream
  pub upstream_only: Vec<PathLines>,
}

/// The paths an `Interdiff` lists per side, each with at most `MAX_REPORTED_LINES` lines
const MAX_INTERDIFF_PATHS: usize = 20;

/// The net changed lines of one side of a twin, by path (`net_of`)
pub(crate) type NetLines = BTreeMap<String, PathNet>;

/// The net changed lines of one path: each line with its count, `+<line>` with a negative count for a removed line, in
/// the order of their first change; the last `binary <blob>` and the composed `mode <old> <new>`, which no count sums
#[derive(Debug, Clone, Default)]
pub(crate) struct PathNet {
  order: Vec<String>,
  counts: HashMap<String, i64>,
}

impl PathNet {
  /// Adds a changed line (`changed_lines`): `+x` after `-x` (or the reverse) cancels, as a later commit that takes back
  /// what an earlier one did; a later binary file replaces the earlier one, and a later mode change composes with the
  /// earlier one (none when it is back to the old mode)
  fn add(&mut self, line: &str) {
    if line.starts_with("binary ") {
      self.remove_where(|key| key.starts_with("binary "));
      self.insert(line.to_string(), 1);
      return;
    }
    if let Some(change) = line.strip_prefix("mode ") {
      let (old, new) = change.split_once(' ').unwrap_or((change, ""));
      let earlier = self
        .order
        .iter()
        .find(|key| self.counts.get(*key).is_some_and(|count| *count != 0) && key.starts_with("mode "))
        .cloned();
      let old = match &earlier {
        Some(key) => {
          self.counts.insert(key.clone(), 0);
          key
            .strip_prefix("mode ")
            .and_then(|change| change.split_once(' '))
            .map_or(old, |(first, _)| first)
            .to_string()
        }
        None => old.to_string(),
      };
      if old != new {
        self.insert(format!("mode {old} {new}"), 1);
      }
      return;
    }
    match line.strip_prefix('-') {
      Some(text) => self.insert(format!("+{text}"), -1),
      None => self.insert(line.to_string(), 1),
    }
  }

  fn insert(&mut self, key: String, count: i64) {
    if let Some(net) = self.counts.get_mut(&key) {
      *net += count;
    } else {
      self.order.push(key.clone());
      self.counts.insert(key, count);
    }
  }

  fn remove_where(&mut self, matches: impl Fn(&str) -> bool) {
    for (key, count) in &mut self.counts {
      if matches(key) {
        *count = 0;
      }
    }
  }

  /// The count of a line, 0 for one it lacks
  fn count(&self, key: &str) -> i64 {
    self.counts.get(key).copied().unwrap_or_default()
  }

  /// The lines with a count, in the order of their first change
  pub(crate) fn lines(&self) -> impl Iterator<Item = (&str, i64)> {
    self.order.iter().map(|key| (key.as_str(), self.count(key))).filter(|(_, count)| *count != 0)
  }

  /// The composed mode change (`mode <old> <new>`), if any
  fn mode(&self) -> Option<&str> {
    self.lines().find_map(|(key, _)| key.starts_with("mode ").then_some(key))
  }
}

/// Whether two sides change the same lines: every path with the same counts
pub(crate) fn same_net(one: &NetLines, other: &NetLines) -> bool {
  let covers = |one: &NetLines, other: &NetLines| {
    one
      .iter()
      .all(|(path, entries)| entries.lines().all(|(key, count)| other.get(path).map_or(0, |theirs| theirs.count(key)) == count))
  };
  covers(one, other) && covers(other, one)
}

/// The interdiff of each `(local commits, upstream commit)` pair: the changed lines of the diffs without context
/// (`-U0`) of each side, the local commits summed in order (a line that one adds and a later one removes cancels), then
/// compared as multisets per path. No `log -S`: only the two patches. One `diff-tree --stdin -p -U0`, none without pairs
pub fn interdiffs(git_executor: &GitCommandExecutor, repo_path: &str, pairs: &[(Vec<&str>, &str)]) -> Result<Vec<Interdiff>> {
  interdiffs_cut(git_executor, repo_path, pairs, (MAX_INTERDIFF_PATHS, MAX_REPORTED_LINES))
}

/// `interdiffs` with every path and every line of each side: what a check reads line by line, not what a person reads
pub fn full_interdiffs(git_executor: &GitCommandExecutor, repo_path: &str, pairs: &[(Vec<&str>, &str)]) -> Result<Vec<Interdiff>> {
  interdiffs_cut(git_executor, repo_path, pairs, (usize::MAX, usize::MAX))
}

/// Whether a folded target commit covers the net changed lines of one or more fixups (`folded_fixup_diffs`)
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FoldedFixupDiff {
  /// Every net change of the fixups is covered by the folded target
  Covered,
  /// Only when no pre-fold target is given: every addition, mode and binary change is covered, and the only uncovered
  /// changes are removed text lines (`-<line>`) on paths the folded target touched. All paths and lines are listed
  /// without truncation so the caller can verify each line is absent from the folded target and its parent
  UnmatchedRemovals(Vec<PathLines>),
  /// At least one change of the fixups is not covered, or the fixups have no net change
  Missing,
}

/// Checks each `(fixups, pre_fold, folded)` entry in one `diff-tree --stdin -p -U0 --full-index` (none without checks):
/// whether `folded` covers the net changed lines of `fixups` (summed in order, oldest first).
///
/// Every commit in `fixups` must have at least one non-zero net change, and the combined net must have at least one
/// non-zero change, or `FoldedFixupDiff::Missing` is returned. With `pre_fold` (`T_old`), each `(path, key)` expects
/// `net(T_old, key) + net_f`; without `pre_fold`, it expects `net_f`. Keys touched in only one direction across
/// `fixups` use one-sided bounds (`net(folded) >= expected` for additions, modes and binaries; `net(folded) <= expected`
/// for removals, falling back to `FoldedFixupDiff::UnmatchedRemovals` for text removals on paths `folded` touched when
/// `pre_fold` is `None`). Keys touched in both directions across `fixups` (cancelled to 0 or partially cancelled,
/// including reverted mode changes) require exact equality (`net(folded) == expected`) so an unfolded fixup cannot hide
/// behind cancellation
pub fn folded_fixup_diffs(git_executor: &GitCommandExecutor, repo_path: &str, checks: &[(Vec<&str>, Option<&str>, &str)]) -> Result<Vec<FoldedFixupDiff>> {
  if checks.is_empty() {
    return Ok(Vec::new());
  }
  let mut seen = HashSet::new();
  let commits: Vec<&str> = checks
    .iter()
    .flat_map(|(fixups, pre_fold, folded)| fixups.iter().copied().chain(*pre_fold).chain([*folded]))
    .filter(|commit| seen.insert(*commit))
    .collect();
  let changes = read_changed_lines(git_executor, repo_path, &commits)?;
  Ok(
    checks
      .iter()
      .map(|(fixups, pre_fold, folded)| {
        let Some(fixup_net) = fixup_net_of(&changes, fixups) else {
          return FoldedFixupDiff::Missing;
        };
        let target_net = net_of(&changes, &[folded]);
        let pre_net = pre_fold.map(|commit| net_of(&changes, &[commit]));
        check_folded_fixup(&fixup_net, pre_net.as_ref(), &target_net)
      })
      .collect(),
  )
}

/// Per-key net count and contribution directions across the commits of one `folded_fixup_diffs` check
#[derive(Debug, Clone, Copy, Default)]
struct FixupLine {
  net: i64,
  added: bool,
  removed: bool,
}

/// Summed changes of one path across a `folded_fixup_diffs` fixup slice, keeping bidirectional and reverted changes
#[derive(Debug, Clone, Default)]
struct FixupPathNet {
  order: Vec<String>,
  lines: HashMap<String, FixupLine>,
  mode: Option<(String, String)>,
  mode_reverted: bool,
  binary: Option<String>,
}

impl FixupPathNet {
  fn add_commit(&mut self, commit: &PathNet) {
    for (key, count) in commit.lines() {
      if key.starts_with("binary ") {
        self.binary = Some(key.to_string());
      } else if let Some(change) = key.strip_prefix("mode ") {
        let (old, new) = change.split_once(' ').unwrap_or((change, ""));
        let first_old = match self.mode.take() {
          Some((first, _)) => first,
          None => old.to_string(),
        };
        if first_old == new {
          self.mode_reverted = true;
        } else {
          self.mode = Some((first_old, new.to_string()));
          self.mode_reverted = false;
        }
      } else {
        let entry = if let Some(entry) = self.lines.get_mut(key) {
          entry
        } else {
          self.order.push(key.to_string());
          self.lines.entry(key.to_string()).or_default()
        };
        entry.net += count;
        if count > 0 {
          entry.added = true;
        } else {
          entry.removed = true;
        }
      }
    }
  }
}

/// Sums each commit's net diff in order; returns `None` when `fixups` is empty or any commit has no non-zero net diff
/// (so an empty or net-zero commit cannot piggyback on a multi-fixup group)
fn fixup_net_of(changes: &ChangedLines, fixups: &[&str]) -> Option<BTreeMap<String, FixupPathNet>> {
  if fixups.is_empty() {
    return None;
  }
  let mut net: BTreeMap<String, FixupPathNet> = BTreeMap::new();
  for commit in fixups {
    let commit_net = net_of(changes, &[commit]);
    if !commit_net.values().any(|entries| entries.lines().next().is_some()) {
      return None;
    }
    for (path, entries) in &commit_net {
      net.entry(path.clone()).or_default().add_commit(entries);
    }
  }
  Some(net)
}

/// Evaluates one `folded_fixup_diffs` check over already-summed nets
fn check_folded_fixup(fixup_net: &BTreeMap<String, FixupPathNet>, pre_net: Option<&NetLines>, target_net: &NetLines) -> FoldedFixupDiff {
  let mut has_nonzero_net = false;
  let mut unmatched_removals = Vec::new();
  for (path, entries) in fixup_net {
    let target_entries = target_net.get(path);
    let pre_entries = pre_net.and_then(|net| net.get(path));
    let net_t_of = |key: &str| target_entries.map_or(0, |entries| entries.count(key));
    let net_old_of = |key: &str| pre_entries.map_or(0, |entries| entries.count(key));

    if let Some(binary) = &entries.binary {
      has_nonzero_net = true;
      if net_t_of(binary) < net_old_of(binary) + 1 {
        return FoldedFixupDiff::Missing;
      }
    }
    if let Some((old, new)) = &entries.mode {
      has_nonzero_net = true;
      let key = format!("mode {old} {new}");
      if net_t_of(&key) < net_old_of(&key) + 1 {
        return FoldedFixupDiff::Missing;
      }
    } else if entries.mode_reverted && target_entries.and_then(PathNet::mode) != pre_entries.and_then(PathNet::mode) {
      return FoldedFixupDiff::Missing;
    }

    let mut path_removals = Vec::new();
    for key in &entries.order {
      let Some(&entry) = entries.lines.get(key) else {
        continue;
      };
      let net_f = entry.net;
      if net_f != 0 {
        has_nonzero_net = true;
      }
      let net_t = net_t_of(key);
      let expected = net_old_of(key) + net_f;
      if entry.added && entry.removed {
        if net_t != expected {
          return FoldedFixupDiff::Missing;
        }
      } else if pre_net.is_some() {
        let covered = if net_f > 0 { net_t >= expected } else { net_t <= expected };
        if !covered {
          return FoldedFixupDiff::Missing;
        }
      } else if net_f > 0 {
        if net_t < net_f {
          return FoldedFixupDiff::Missing;
        }
      } else if net_t > net_f {
        if target_entries.is_some()
          && let Some(text) = key.strip_prefix('+')
        {
          path_removals.push(format!("-{text}"));
        } else {
          return FoldedFixupDiff::Missing;
        }
      }
    }
    if !path_removals.is_empty() {
      unmatched_removals.push(PathLines {
        path: path.clone(),
        lines: path_removals,
      });
    }
  }
  if !has_nonzero_net {
    return FoldedFixupDiff::Missing;
  }
  if unmatched_removals.is_empty() {
    FoldedFixupDiff::Covered
  } else {
    FoldedFixupDiff::UnmatchedRemovals(unmatched_removals)
  }
}

/// `interdiffs` with at most `limits` (paths, lines of a path) per side
fn interdiffs_cut(git_executor: &GitCommandExecutor, repo_path: &str, pairs: &[(Vec<&str>, &str)], limits: (usize, usize)) -> Result<Vec<Interdiff>> {
  if pairs.is_empty() {
    return Ok(Vec::new());
  }
  let mut seen = HashSet::new();
  let commits: Vec<&str> = pairs
    .iter()
    .flat_map(|(local, upstream)| local.iter().copied().chain([*upstream]))
    .filter(|commit| seen.insert(*commit))
    .collect();
  let changes = read_changed_lines(git_executor, repo_path, &commits)?;
  Ok(
    pairs
      .iter()
      .map(|(local, upstream)| {
        let (local, upstream) = (net_of(&changes, local), net_of(&changes, &[upstream]));
        Interdiff {
          local_only: only_in(&local, &upstream, limits),
          upstream_only: only_in(&upstream, &local, limits),
        }
      })
      .collect(),
  )
}

/// The changed lines of each commit, by commit and path (`changed_lines`)
pub(crate) type ChangedLines = HashMap<String, BTreeMap<String, Vec<String>>>;

/// The changed lines of `commits` against their first parents (`changed_lines`): one
/// `diff-tree --stdin -p -U0 --full-index`, none without commits
pub(crate) fn read_changed_lines(git_executor: &GitCommandExecutor, repo_path: &str, commits: &[&str]) -> Result<ChangedLines> {
  if commits.is_empty() {
    return Ok(HashMap::new());
  }
  let patches = diff_tree_stdin(
    git_executor,
    repo_path,
    &["diff-tree", "--stdin", "-p", "-U0", "--full-index", "--no-renames", "--no-ext-diff", "--no-textconv"],
    commits,
  )?;
  Ok(changed_lines(&patches))
}

/// The net changed lines of `commits` summed in order (`PathNet::add`): a line that one adds and a later one removes
/// cancels
pub(crate) fn net_of(changes: &ChangedLines, commits: &[&str]) -> NetLines {
  let mut net = NetLines::new();
  for (path, lines) in commits.iter().filter_map(|commit| changes.get(*commit)).flatten() {
    let entries = net.entry(path.clone()).or_default();
    for line in lines {
      entries.add(line);
    }
  }
  net
}

/// The net lines of `one` that `other` lacks, as `+<line>` and `-<line>`: the first `max_paths` paths, each with its
/// first `max_lines` lines
fn only_in(one: &NetLines, other: &NetLines, (max_paths, max_lines): (usize, usize)) -> Vec<PathLines> {
  let mut paths = Vec::new();
  for (path, entries) in one {
    let count_in = |key: &str| other.get(path).map_or(0, |theirs| theirs.count(key));
    let lines: Vec<String> = entries
      .lines()
      .filter(|(key, net)| *net != count_in(key))
      .map(|(key, net)| match key.strip_prefix('+') {
        Some(text) if net < 0 => format!("-{text}"),
        _ => key.to_string(),
      })
      .take(max_lines)
      .collect();
    if !lines.is_empty() {
      paths.push(PathLines { path: path.clone(), lines });
    }
    if paths.len() == max_paths {
      break;
    }
  }
  paths
}

/// The changed lines of each commit of a `diff-tree --stdin -p -U0 --full-index` output, by commit and path: `+<line>`
/// and `-<line>` of the hunks, `mode <old> <new>` of a mode change and `binary <blob>` of a binary file (its new blob,
/// zeros for a delete)
fn changed_lines(patches: &[u8]) -> ChangedLines {
  let mut by_commit = ChangedLines::new();
  let (mut commit, mut path, mut old_mode, mut new_blob) = (String::new(), String::new(), String::new(), String::new());
  let mut in_hunk = false;
  for line in patches.split(|&b| b == b'\n') {
    let text = String::from_utf8_lossy(line);
    let change = if let Some(rest) = text.strip_prefix("diff --git ") {
      path = diff_git_path(rest);
      in_hunk = false;
      None
    } else if in_hunk && (text.starts_with('+') || text.starts_with('-')) {
      Some(text.into_owned())
    } else if text.starts_with("@@ ") {
      in_hunk = true;
      None
    } else if is_commit_line(&text) {
      commit = text.into_owned();
      in_hunk = false;
      None
    } else if let Some(mode) = text.strip_prefix("old mode ") {
      mode.clone_into(&mut old_mode);
      None
    } else if let Some(mode) = text.strip_prefix("new mode ") {
      Some(format!("mode {old_mode} {mode}"))
    } else if let Some(ids) = text.strip_prefix("index ") {
      new_blob = ids.split_once("..").and_then(|(_, new)| new.split(' ').next()).unwrap_or_default().to_string();
      None
    } else {
      text.starts_with("Binary files ").then(|| format!("binary {new_blob}"))
    };
    if let Some(change) = change {
      by_commit.entry(commit.clone()).or_default().entry(path.clone()).or_default().push(change);
    }
  }
  by_commit
}

/// The line of `diff-tree --stdin` that names the commit whose patch follows: its full id, SHA-1 or SHA-256
fn is_commit_line(text: &str) -> bool {
  matches!(text.len(), 40 | 64) && text.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The path of a `diff --git a/<path> b/<path>` line without renames, both paths the same; quoted (`"a/<path>"
/// "b/<path>"`) when git quotes it
fn diff_git_path(rest: &str) -> String {
  if let Some(quoted) = rest.strip_prefix("\"a/") {
    // `"a/` + path + `" "b/` + path + `"`
    let length = quoted.len().saturating_sub(6) / 2;
    return unquoted(quoted.get(..length).unwrap_or(quoted));
  }
  let length = rest.len().saturating_sub(5) / 2;
  rest.get(2..2 + length).unwrap_or(rest).to_string()
}

/// A path as git quotes it with `core.quotePath=false`: only `"`, `\` and the control characters are escaped
fn unquoted(text: &str) -> String {
  let mut path = String::with_capacity(text.len());
  let mut chars = text.chars();
  while let Some(c) = chars.next() {
    if c != '\\' {
      path.push(c);
      continue;
    }
    match chars.next() {
      Some('t') => path.push('\t'),
      Some('n') => path.push('\n'),
      Some(other) => path.push(other),
      None => {}
    }
  }
  path
}

/// A path that a commit changes as `diff-tree --raw` shows it, without what the patch of its lines shows
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct RawChange {
  path: Vec<u8>,
  status: String,
  old_mode: String,
  new_mode: String,
  /// The new object of a binary file or a gitlink, which no text diff shows; `None` for a text file, whose blob ids
  /// differ with the context
  object: Option<String>,
}

/// The mode of a gitlink
const GITLINK_MODE: &str = "160000";

/// The `RawChange`s of each commit against its first parent, sorted by path: one
/// `diff-tree --stdin -r -z --raw --numstat`, whose numstat tells a binary file (`-` for the counts)
fn raw_changes(git_executor: &GitCommandExecutor, repo_path: &str, commits: impl IntoIterator<Item = impl AsRef<str>>) -> Result<HashMap<String, Vec<RawChange>>> {
  let output = diff_tree_stdin(
    git_executor,
    repo_path,
    &["diff-tree", "--stdin", "-r", "-z", "--no-renames", "--raw", "--numstat", "--no-ext-diff", "--no-textconv"],
    commits,
  )?;
  // per commit: `<commit>\0`, then `:<old mode> <new mode> <old id> <new id> <status>\0<path>\0` per path, then
  // `<added>\t<deleted>\t<path>\0` per path, `-` for the counts of a binary file
  let mut entries: HashMap<String, Vec<(RawChange, String)>> = HashMap::new();
  let mut binary: HashSet<(String, Vec<u8>)> = HashSet::new();
  let mut commit = String::new();
  let mut fields = output.split(|&b| b == 0).filter(|field| !field.is_empty());
  while let Some(field) = fields.next() {
    if let Some(header) = field.strip_prefix(b":") {
      let header = String::from_utf8_lossy(header);
      let parts: Vec<&str> = header.split(' ').collect();
      let ([old_mode, new_mode, _, new_id, status], Some(path)) = (parts.as_slice(), fields.next()) else {
        bail!("Unexpected diff-tree --raw entry {header:?}");
      };
      let object = (*old_mode == GITLINK_MODE || *new_mode == GITLINK_MODE).then(|| (*new_id).to_string());
      let change = RawChange {
        path: path.to_vec(),
        status: (*status).to_string(),
        old_mode: (*old_mode).to_string(),
        new_mode: (*new_mode).to_string(),
        object,
      };
      entries.entry(commit.clone()).or_default().push((change, (*new_id).to_string()));
      continue;
    }
    let mut numstat = field.splitn(3, |&b| b == b'\t');
    if let (Some(added), Some(_), Some(path)) = (numstat.next(), numstat.next(), numstat.next()) {
      if added == b"-" {
        binary.insert((commit.clone(), path.to_vec()));
      }
      continue;
    }
    commit = String::from_utf8_lossy(field).into_owned();
  }
  Ok(
    entries
      .into_iter()
      .map(|(commit, list)| {
        let mut changes: Vec<RawChange> = list
          .into_iter()
          .map(|(mut change, new_id)| {
            if binary.contains(&(commit.clone(), change.path.clone())) {
              change.object = Some(new_id);
            }
            change
          })
          .collect();
        changes.sort();
        (commit, changes)
      })
      .collect(),
  )
}

#[cfg(test)]
#[path = "landed_pairing_test.rs"]
pub(crate) mod landed_pairing_test;
