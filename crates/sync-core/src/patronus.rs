//! The git side of Patronus: which repository the virtual branches are pushed to and Patronus lands, on Space
//! (`git.jetbrains.team`) or on GitHub, where Space mirrors it. The HTTP side is the `patronus` crate.

use crate::baseline::{BaselineUpstream, resolve_baseline_upstream_with};
use crate::config_snapshot::ConfigSnapshot;
use crate::github_repository::{GitHubRepository, parse_github_repository, read_space_mirror};
use crate::push::PUSH_REMOTE;
use crate::remote_url::{origin_push_url, parse_remote_url, split_owner_and_name};
use domain_types::landing_route::LandingSetting;
use domain_types::patronus::{PatronusReviewRequirement, ReviewPathsSource};
use git_executor::git_command_executor::GitCommandExecutor;
use git_ops::commit_files::read_commit_files_cached;
use git_ops::ownership::OwnershipRules;
use object_cache::cache::ObjectCache;
use object_cache::commit_files::FileStatus;
use std::collections::{BTreeSet, HashMap, HashSet};

/// The git host of Space
pub const SPACE_GIT_HOST: &str = "git.jetbrains.team";

/// A repository on Space, e.g. `ij/ultimate`
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpaceRepository {
  /// e.g. `ij`
  pub project_key: String,
  /// e.g. `ultimate`; the merge requests of Space are found by it
  pub name: String,
}

/// A repository Patronus lands, as its requests name it
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatronusRepository {
  /// The name Patronus finds the repository by (`repository` of its requests): the alias of the Space repository
  /// (`ultimate`) when `origin` is on Space, else the push URL of `origin` as `https://github.com/<owner>/<name>.git`
  pub name: String,
  /// The Space repository, when `origin` is on Space: only there a branch has a merge request of Space
  pub space: Option<SpaceRepository>,
}

/// Where `origin` pushes to, as the route and Patronus see it (`patronus_origin_of`)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PatronusOrigin {
  /// Neither Space nor github.com: Patronus lands nothing there
  Other,
  /// A repository on github.com that no committed Space settings name as their mirror: Patronus lands it only when
  /// `branchdeck.landing` names it
  GitHub,
  /// A repository on Space, or the github.com repository the committed Space settings name as their mirror: Patronus
  /// lands it unless `branchdeck.landing` names another route
  Patronus,
}

impl PatronusOrigin {
  /// Patronus can land a repository of this host (`LandingRemote::patronus_host`): Space or github.com
  pub const fn is_patronus_host(self) -> bool {
    !matches!(self, Self::Other)
  }

  /// Patronus lands the repository unless the setting names another route (`LandingRemote::patronus_default`)
  pub const fn is_patronus_default(self) -> bool {
    matches!(self, Self::Patronus)
  }

  /// Patronus lands the repository under `setting` (`None`: unset; `LandingSetting::patronus_lands`)
  pub fn lands(self, setting: Option<LandingSetting>) -> bool {
    LandingSetting::patronus_lands(setting, self.is_patronus_host(), self.is_patronus_default())
  }
}

/// Where the push URL `url` of `origin` is, with `mirror`, the GitHub repository the committed Space settings name
/// (`read_space_mirror`; only asked for a github.com `origin`): no process
pub fn patronus_origin_of(url: &str, mirror: impl FnOnce() -> anyhow::Result<Option<GitHubRepository>>) -> anyhow::Result<PatronusOrigin> {
  if parse_space_repository(url).is_some() {
    return Ok(PatronusOrigin::Patronus);
  }
  let Some(repository) = parse_github_repository(url) else {
    return Ok(PatronusOrigin::Other);
  };
  let mirrored = mirror()?.is_some_and(|mirror| mirror.full_name().eq_ignore_ascii_case(&repository.full_name()));
  Ok(if mirrored { PatronusOrigin::Patronus } else { PatronusOrigin::GitHub })
}

/// The Space repository of a remote URL: `ssh://git@git.jetbrains.team/ij/ultimate.git`,
/// `https://git.jetbrains.team/ij/ultimate.git`; None for another host or a local path
pub fn parse_space_repository(url: &str) -> Option<SpaceRepository> {
  let remote = parse_remote_url(url)?;
  if !remote.host.eq_ignore_ascii_case(SPACE_GIT_HOST) {
    return None;
  }
  let (project_key, name) = split_owner_and_name(remote.path)?;
  Some(SpaceRepository {
    project_key: project_key.to_string(),
    name: name.to_string(),
  })
}

/// The repository Patronus would know by the remote URL `url`: one on Space, named by its alias, or one on github.com,
/// named as `https://github.com/<owner>/<name>.git` (`PatronusRepository::name`); None for another host or a local
/// path. Whether Patronus lands it is `PatronusOrigin::lands`. The start of a robot (`ROBOT_WEB_UI`) finds a Space
/// repository only by its alias: its URL is `not found`
pub fn parse_patronus_repository(url: &str) -> Option<PatronusRepository> {
  let space = parse_space_repository(url);
  let name = match (&space, parse_github_repository(url)) {
    (Some(space), _) => space.name.clone(),
    (None, Some(github)) => format!("https://github.com/{}/{}.git", github.owner, github.name),
    (None, None) => return None,
  };
  Some(PatronusRepository { name, space })
}

/// The repository Patronus lands of `origin` (the virtual branches are pushed to origin): one on Space, or one on
/// github.com that the committed Space settings name as their mirror or `setting` names Patronus for; None for another.
/// No process: `url` is the push URL of `origin`, `mirror` reads the Space settings for a github.com `origin` only
pub fn patronus_repository_of(
  url: &str,
  setting: Option<LandingSetting>,
  mirror: impl FnOnce() -> anyhow::Result<Option<GitHubRepository>>,
) -> anyhow::Result<Option<PatronusRepository>> {
  let lands = match setting {
    // the setting names Patronus: the mirror tells nothing more
    Some(LandingSetting::Patronus) => patronus_origin_of(url, || Ok(None))?.lands(setting),
    setting => patronus_origin_of(url, mirror)?.lands(setting),
  };
  Ok(if lands { parse_patronus_repository(url) } else { None })
}

/// The repository Patronus lands of `origin` (`patronus_repository_of`): one `remote get-url --push`, and for a
/// github.com `origin` one `git config` and, without `branchdeck.landing`, one `cat-file` of the Space settings
pub fn find_patronus_repository(git_executor: &GitCommandExecutor, repository_path: &str) -> anyhow::Result<Option<PatronusRepository>> {
  let Some(url) = origin_push_url(git_executor, repository_path)? else {
    return Ok(None);
  };
  if parse_space_repository(&url).is_some() {
    return Ok(parse_patronus_repository(&url));
  }
  if parse_github_repository(&url).is_none() {
    return Ok(None);
  }
  let setting = ConfigSnapshot::read(git_executor, repository_path)?.landing()?;
  patronus_repository_of(&url, setting, || read_space_mirror(git_executor, repository_path))
}

/// The branch the robots push into and a pull request goes into, for an action: `target_branch_of` the upstream of
/// `baseline_branch`, read with the remotes (`resolve_baseline_upstream_with`: three processes) and the GitHub
/// repository of the branches the caller knows (`resolve_github_repository`); a baseline without one is an error
/// (`no_target_message`)
pub fn required_target_branch(git_executor: &GitCommandExecutor, repository_path: &str, baseline_branch: &str, github: Option<&GitHubRepository>) -> anyhow::Result<String> {
  let (upstream, remotes) = resolve_baseline_upstream_with(git_executor, repository_path, baseline_branch)?;
  let fetch_url = upstream.as_ref().and_then(|upstream| remotes.fetch_url(&upstream.remote));
  target_branch_of(upstream.as_ref(), fetch_url, github).ok_or_else(|| anyhow::anyhow!(no_target_message(baseline_branch, github)))
}

/// The branch the robots push into and a pull request goes into: the branch the baseline tracks on `origin`, or on the
/// remote that fetches from the GitHub repository of the branches, where the pull requests go and which holds the
/// branches of origin under their names (`github/master` → `master`). None for a local baseline or a branch of another
/// remote (a fork, whose branch origin may lack). `fetch_url` is the URL the baseline's remote fetches from
/// (`Remotes::fetch_url`), `github` the repository of the branches (`SyncReport::github`): no process
pub fn target_branch_of(upstream: Option<&BaselineUpstream>, fetch_url: Option<&str>, github: Option<&GitHubRepository>) -> Option<String> {
  let upstream = upstream?;
  if upstream.remote != PUSH_REMOTE && !fetches_from(fetch_url, github) {
    return None;
  }
  upstream.remote_ref.strip_prefix("refs/heads/").map(str::to_string)
}

/// Whether `fetch_url` is a URL of `github`; GitHub names a repository in any case
fn fetches_from(fetch_url: Option<&str>, github: Option<&GitHubRepository>) -> bool {
  match (fetch_url.and_then(parse_github_repository), github) {
    (Some(fetched), Some(github)) => fetched.full_name().eq_ignore_ascii_case(&github.full_name()),
    _ => false,
  }
}

/// Why a baseline has no target (`target_branch_of`), as every action that needs one refuses it
pub fn no_target_message(baseline_branch: &str, github: Option<&GitHubRepository>) -> String {
  let of = github.map_or_else(|| "origin".to_string(), |github| format!("origin or of {}", github.full_name()));
  format!("The baseline {baseline_branch} is not a branch of {of}: a robot pushes into a branch of origin, and a pull request goes into it")
}

/// A commit of a virtual branch as the code-owner review check of Patronus reads it: who changed which paths
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewCommit {
  pub hash: String,
  pub parents: Vec<String>,
  pub message: String,
  pub author_name: String,
  pub author_email: String,
  /// RFC 3339, as git prints it (`%aI`)
  pub author_date: String,
  pub committer_name: String,
  pub committer_email: String,
  pub committer_date: String,
  /// Every path the commit touches, a deleted one too: the robot checks the owners of all of them. A merge has none,
  /// as `git log --name-only` lists none for it
  pub changed_paths: Vec<String>,
}

impl ReviewCommit {
  pub const fn is_merge(&self) -> bool {
    self.parents.len() > 1
  }
}

/// The IDE does not check branches with this many commits either: the request would be huge
pub const MAX_REVIEW_COMMITS: usize = 500;

/// The format of one commit: a record separator, then NUL-separated fields, the message last
const REVIEW_COMMIT_FORMAT: &str = "--format=%x1e%H%x00%P%x00%an%x00%ae%x00%aI%x00%cn%x00%ce%x00%cI%x00%B";

/// The commits of each of `tips` (commit ids, or one revision) that `baseline_branch` lacks, newest first, in one
/// `git log` of all of them; None for a tip with more than `MAX_REVIEW_COMMITS`. The paths come from the object cache (`fill_changed_paths`). A log cut by
/// its limit (several long branches) can't tell which tips it covers whole: then one `git log` per tip.
pub fn read_review_commits(git_executor: &GitCommandExecutor, repository_path: &str, baseline_branch: &str, tips: &[String]) -> anyhow::Result<Vec<Option<Vec<ReviewCommit>>>> {
  if tips.is_empty() {
    return Ok(Vec::new());
  }
  let limit = (MAX_REVIEW_COMMITS + 1) * tips.len();
  let commits = read_review_log(git_executor, repository_path, baseline_branch, tips, limit)?;
  if commits.len() < limit {
    return Ok(tips.iter().map(|tip| commits_of_tip(&commits, tips, tip)).collect());
  }
  tips
    .iter()
    .map(|tip| {
      let tips = std::slice::from_ref(tip);
      let commits = read_review_log(git_executor, repository_path, baseline_branch, tips, MAX_REVIEW_COMMITS + 1)?;
      Ok(commits_of_tip(&commits, tips, tip))
    })
    .collect()
}

/// `git log` of the commits of `tips` without `baseline_branch`, at most `limit`, children before their parents (equal
/// commit times of several tips leave the date order to chance)
fn read_review_log(git_executor: &GitCommandExecutor, repository_path: &str, baseline_branch: &str, tips: &[String], limit: usize) -> anyhow::Result<Vec<ReviewCommit>> {
  let max_count = format!("--max-count={limit}");
  let exclusion = format!("^{baseline_branch}");
  let mut args = vec!["log", "-z", "--topo-order", &max_count, REVIEW_COMMIT_FORMAT, "--end-of-options", &exclusion];
  args.extend(tips.iter().map(String::as_str));
  args.push("--");
  let output = git_executor.cmd(&args, repository_path).bytes()?;
  Ok(parse_review_commits(&String::from_utf8_lossy(&output)))
}

/// The commits of `commits` (a log of `tips`) that `tip` reaches, in the order of the log; None for too many. With
/// several tips each is a commit id; a tip the log doesn't list (merged into the baseline) has none.
fn commits_of_tip(commits: &[ReviewCommit], tips: &[String], tip: &str) -> Option<Vec<ReviewCommit>> {
  if tips.len() == 1 {
    return (commits.len() <= MAX_REVIEW_COMMITS).then(|| commits.to_vec());
  }
  let by_hash: HashMap<&str, &ReviewCommit> = commits.iter().map(|commit| (commit.hash.as_str(), commit)).collect();
  let mut reached: HashSet<&str> = HashSet::new();
  let mut pending: Vec<&str> = by_hash.get_key_value(tip).map(|(hash, _)| *hash).into_iter().collect();
  while let Some(hash) = pending.pop() {
    if reached.insert(hash)
      && let Some(commit) = by_hash.get(hash)
    {
      pending.extend(commit.parents.iter().map(String::as_str).filter(|parent| by_hash.contains_key(parent)));
    }
  }
  (reached.len() <= MAX_REVIEW_COMMITS).then(|| commits.iter().filter(|commit| reached.contains(commit.hash.as_str())).cloned().collect())
}

/// `git log -z` with `REVIEW_COMMIT_FORMAT`: `\x1e` + 9 NUL-separated fields, the message last
fn parse_review_commits(output: &str) -> Vec<ReviewCommit> {
  output
    .split('\x1e')
    .filter(|record| !record.is_empty())
    .filter_map(|record| {
      let mut fields = record.split('\0');
      let mut next = || fields.next().map(str::to_string);
      Some(ReviewCommit {
        hash: next()?,
        parents: next()?.split_whitespace().map(str::to_string).collect(),
        author_name: next()?,
        author_email: next()?,
        author_date: next()?,
        committer_name: next()?,
        committer_email: next()?,
        committer_date: next()?,
        message: next()?.trim_end().to_string(),
        changed_paths: Vec::new(),
      })
    })
    .collect()
}

/// Give each commit the paths it changes against its first parent, as `git log --no-renames --name-only` lists them: a
/// rename is a delete and an add, whose owners both review it; a merge has none. From the `commit_files` store of the
/// object cache, with one `diff-tree --stdin` for the commits it misses (`read_commit_files_cached`).
pub fn fill_changed_paths(git_executor: &GitCommandExecutor, repository_path: &str, cache: &ObjectCache, commits: &mut [ReviewCommit]) -> anyhow::Result<()> {
  let ids: Vec<String> = commits.iter().filter(|commit| !commit.is_merge()).map(|commit| commit.hash.clone()).collect();
  let files: HashMap<String, Vec<String>> = read_commit_files_cached(git_executor, repository_path, cache, &ids)?
    .into_iter()
    .map(|files| {
      let mut paths: Vec<String> = files
        .files
        .into_iter()
        .flat_map(|file| match (file.status, file.old_path) {
          (FileStatus::Renamed, Some(old_path)) => vec![old_path, file.path],
          _ => vec![file.path],
        })
        .collect();
      paths.sort_unstable();
      paths.dedup();
      (files.commit_id, paths)
    })
    .collect();
  for commit in commits.iter_mut() {
    commit.changed_paths = files.get(&commit.hash).cloned().unwrap_or_default();
  }
  Ok(())
}

/// Every path the commits change, sorted and distinct: what the code owners of a branch review
pub fn review_paths(commits: &[ReviewCommit]) -> Vec<String> {
  let paths: BTreeSet<&str> = commits.iter().flat_map(|commit| commit.changed_paths.iter().map(String::as_str)).collect();
  paths.into_iter().map(str::to_string).collect()
}

/// Whether some group of the requirement lacks the paths it owes, so the `OWNERSHIP` files are worth reading
pub fn needs_ownership_paths(requirement: &PatronusReviewRequirement) -> bool {
  requirement.groups.iter().any(|group| group.paths_source == ReviewPathsSource::Unknown)
}

/// Give each group Patronus sent without paths the changed paths whose owner by the `OWNERSHIP` files has its name
/// (trimmed, case-insensitive, as Patronus resolves an owner to a group). A group that owns none by name stays
/// `Unknown`: Patronus delegated its review, or `review-rules.yaml` names it as the reviewer of another owner.
pub fn attribute_paths_by_ownership(requirement: &mut PatronusReviewRequirement, rules: &OwnershipRules, paths: &[String]) {
  let owners: Vec<(String, &str)> = paths
    .iter()
    .filter_map(|path| rules.owner_of(path).map(|owner| (owner.owner.trim().to_lowercase(), path.as_str())))
    .collect();
  for group in requirement.groups.iter_mut().filter(|group| group.paths_source == ReviewPathsSource::Unknown) {
    let name = group.name.trim().to_lowercase();
    let owned: Vec<String> = owners.iter().filter(|(owner, _)| *owner == name).map(|(_, path)| (*path).to_string()).collect();
    if !owned.is_empty() {
      group.paths = owned;
      group.paths_source = ReviewPathsSource::Ownership;
    }
  }
}
