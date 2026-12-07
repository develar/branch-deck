//! What a sync reads about the repository once, at its start, for every step that needs it: the baseline with its
//! commit and its upstream, HEAD, and the branches under the prefix (docs/design/git-operations.md, "Virtual branch
//! sync"). Three git processes after the guards, a fourth only when HEAD's branch tracks a branch the listing lacks;
//! none of them reads a commit beyond HEAD and the baseline, so the first rows of a sync never wait for the commits of
//! the archived and the remote branches (on the monorepo 452 refs, 1 to 2 s from a cold pack).

use crate::baseline::{BaselineUpstream, KnownBaseline, TrackedUpstream, baseline_upstream_of, modified_time};
use crate::config_snapshot::ConfigSnapshot;
use crate::conflict_chain::CONFLICT_REFS;
use crate::github_repository::{GitHubRepository, parse_github_repository, read_space_mirror, resolve_github_repository_with};
use crate::lease_state::{LEASE_DIR, LeasePaths};
use crate::patronus::{PatronusOrigin, patronus_origin_of, target_branch_of};
use anyhow::{Result, anyhow, bail};
use branch_integration::common::{LISTED_BRANCH_ATOMS, ListedBranch};
use domain_types::landing_route::{LandingRemote, LandingSetting, LocalGitHub};
use git_executor::git_command_executor::GitCommandExecutor;
use git_ops::commit_list::on_local_baseline;
use git_ops::commit_writer::{STALE_TEMP_REF_AGE, TEMP_REF_PREFIX, is_stale_temp_ref};
use git_ops::revs::{current_branch, known_dirs, resolve_commit};
use history_rewrite::baseline::{NoBaseline, baseline_candidates, no_baseline};
use std::collections::HashMap;
use std::path::PathBuf;
use tracing::instrument;

/// The repository as a sync found it at its start; every step of the sync works from these
#[derive(Debug, Clone)]
pub(crate) struct RepoFacts {
  /// The checked out branch; the guards of the sync passed for it
  pub branch: String,
  /// The configured remotes, as `git remote` lists them
  pub remotes: Vec<String>,
  /// Remote -> the push URL `git remote -v` names first (`url.<base>.pushInsteadOf` applied), as `remote get-url
  /// --push` answers it
  pub push_urls: HashMap<String, String>,
  /// Remote -> the URL `git remote -v` names to fetch from (`Remotes::fetch_urls`)
  pub fetch_urls: HashMap<String, String>,
  /// The baseline as `detect_baseline_branch` names it: `origin/master`, `origin/develop` (the upstream), `master`
  pub baseline: String,
  /// The commit of the baseline: the remote statuses, the placement of stacked branches, the integration detection and
  /// the update check all compare with this one, also when a fetch moves the baseline during the sync
  pub baseline_commit: String,
  /// The remote branch behind the baseline; `None` for a local baseline
  pub upstream: Option<BaselineUpstream>,
  pub head: String,
  /// When the repository was last fetched (the time of `FETCH_HEAD`)
  pub fetched_at: Option<u32>,
  /// The files of the lease of this worktree (the mark of a sync, the landed state), which only `lease_state` writes
  pub(crate) lease: LeasePaths,
  /// The branches under the prefix by name: virtual, archived, unapplied and stack (the archive step orders the archived
  /// ones by their tips, `branch_data_of`)
  pub branches: Vec<ListedBranch>,
  /// Full name -> tip of its remote branch on `origin`, of the branches under the prefix
  pub remote_tips: HashMap<String, String>,
  /// Ref -> tip of the refs that keep the copies of the conflicting branches (`conflict_chain`)
  pub conflict_tips: HashMap<String, String>,
  /// `(ref, tip)` of the temporary refs that processes gone left behind (`is_stale_temp_ref`), which the sync deletes
  pub stale_temp_refs: Vec<(String, String)>,
}

impl RepoFacts {
  /// The branch the robots push into and a pull request goes into (`patronus::target_branch_of`), of the baseline these
  /// facts name and the GitHub repository of the branches `github`: no process
  pub(crate) fn target_branch(&self, github: Option<&GitHubRepository>) -> Option<String> {
    let fetch_url = self.upstream.as_ref().and_then(|upstream| self.fetch_urls.get(&upstream.remote)).map(String::as_str);
    target_branch_of(self.upstream.as_ref(), fetch_url, github)
  }

  /// Whether HEAD is the local baseline branch itself (`commit_list::is_on_local_baseline`), from the facts: no process
  pub(crate) fn is_on_local_baseline(&self) -> bool {
    on_local_baseline(&self.baseline, &self.branch)
  }

  /// What the update check of the sync needs; `None` for a local baseline, which has nothing to update from
  pub(crate) fn known_baseline(&self) -> Option<KnownBaseline> {
    Some(KnownBaseline {
      branch: self.branch.clone(),
      head: self.head.clone(),
      upstream: self.upstream.clone()?,
      upstream_head: self.baseline_commit.clone(),
      fetched_at: self.fetched_at,
      lease: self.lease.clone(),
    })
  }

  /// What the route into master and the slots of the landing are decided on of git, from these facts and the config the
  /// sync read (the setting, `branchdeck.githubRepository`): one `cat-file` of the committed Space settings for a Space
  /// `origin` without the GitHub repository configured, whose settings may name its mirror
  /// (`resolve_github_repository_with`), and for a github.com `origin`, which may be that mirror (`origin_of`).
  /// `test_patronus` is the test seam of the E2E server (`SyncOptions::test_patronus`); `None` in production, where
  /// Patronus knows the repositories it lands (`PatronusOrigin::lands`)
  pub(crate) fn landing_remote(&self, git_executor: &GitCommandExecutor, repository_path: &str, config: &ConfigSnapshot, test_patronus: Option<bool>) -> Result<LandingRemote> {
    let origin = origin_of(git_executor, repository_path, &self.push_urls)?;
    let mut remote = landing_remote_of(&self.push_urls, self.upstream.as_ref(), config.landing()?, origin);
    remote.auto_safe_push_groups = config.auto_safe_push_groups();
    if let Some(patronus) = test_patronus {
      remote.patronus = patronus;
    }
    let origin = self.push_urls.get("origin").map(String::as_str);
    remote.github = match resolve_github_repository_with(git_executor, repository_path, config.github_repository(), origin)? {
      Some(repository) => LocalGitHub::Repository { name: repository.full_name() },
      None => LocalGitHub::None,
    };
    Ok(remote)
  }
}

/// Where the push URL of `origin` among `push_urls` is, for the route (`patronus_origin_of`): one `cat-file` of the
/// committed Space settings for a github.com `origin` only, which they may name as their mirror
pub(crate) fn origin_of(git_executor: &GitCommandExecutor, repository_path: &str, push_urls: &HashMap<String, String>) -> Result<PatronusOrigin> {
  push_urls.get("origin").map_or(Ok(PatronusOrigin::Other), |url| {
    patronus_origin_of(url, || read_space_mirror(git_executor, repository_path))
  })
}

/// What the route into master is decided on of git, from the push URLs of a listing of the remotes, the remote branch
/// behind the baseline, `setting` (`ConfigSnapshot::landing`) and where `origin` pushes to (`origin_of`): no process.
/// The remote of the baseline may push to a github.com repository
pub(crate) fn landing_remote_of(
  push_urls: &HashMap<String, String>,
  upstream: Option<&BaselineUpstream>,
  setting: Option<LandingSetting>,
  origin: PatronusOrigin,
) -> LandingRemote {
  let push_url = |remote: &str| push_urls.get(remote).map(String::as_str);
  LandingRemote {
    setting,
    patronus_host: origin.is_patronus_host(),
    patronus_default: origin.is_patronus_default(),
    patronus: origin.lands(setting),
    github: LocalGitHub::Unread,
    push_repository: upstream
      .and_then(|upstream| push_url(&upstream.remote))
      .and_then(parse_github_repository)
      .map(|repository| repository.full_name()),
    target: upstream.and_then(|upstream| upstream.remote_ref.strip_prefix("refs/heads/")).map(str::to_string),
    remote: upstream.map(|upstream| upstream.remote.clone()),
    auto_safe_push_groups: Vec::new(),
  }
}

/// The ref atoms of the listing: the name, the upstream of a local branch (`TrackedUpstream`, and its short name as
/// `rev-parse --abbrev-ref @{u}` prints it), then the atoms of a `ListedBranch`
const FORMAT_PREFIX: &str = "%(refname)%00%(upstream)%00%(upstream:remotename)%00%(upstream:remoteref)%00%(upstream:short)%00";

/// The configured remotes with their push URLs, from one `remote -v` (`read_remotes`): what a command and its sync read
/// of the remotes once, the push URL of `origin` (the Space and the GitHub repository) included
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Remotes {
  /// The configured remotes, as `git remote` lists them
  pub names: Vec<String>,
  /// Remote -> the push URL `git remote -v` names first (`url.<base>.pushInsteadOf` applied), as `remote get-url
  /// --push` answers it
  pub push_urls: HashMap<String, String>,
  /// Remote -> the URL `git remote -v` names to fetch from (`url.<base>.insteadOf` applied): what its remote-tracking
  /// refs are copies of, which tells the remote of the GitHub repository of the branches (`patronus::target_branch_of`)
  pub fetch_urls: HashMap<String, String>,
}

impl Remotes {
  /// The push URL of `remote`; `None` without that remote
  #[must_use]
  pub fn push_url(&self, remote: &str) -> Option<&str> {
    self.push_urls.get(remote).map(String::as_str)
  }

  /// The URL `remote` fetches from; `None` without that remote
  #[must_use]
  pub fn fetch_url(&self, remote: &str) -> Option<&str> {
    self.fetch_urls.get(remote).map(String::as_str)
  }
}

/// The remotes of the repository and their push URLs: one `remote -v`, none when the executor knows them
/// (`with_known_remotes`)
///
/// # Errors
/// git failing
pub fn read_remotes(git_executor: &GitCommandExecutor, repo_path: &str) -> Result<Remotes> {
  if let Some(remotes) = known_remotes(git_executor, repo_path) {
    return Ok(remotes.clone());
  }
  read_remotes_now(git_executor, repo_path)
}

/// `read_remotes` by one `remote -v` now, whatever the executor knows: the read of a host that keeps them
///
/// # Errors
/// git failing
pub fn read_remotes_now(git_executor: &GitCommandExecutor, repo_path: &str) -> Result<Remotes> {
  Ok(parse_remotes(&git_executor.execute_command_lines(&["remote", "-v"], repo_path)?))
}

/// The remotes of the repository paths whose host keeps them while their config stays as it is
/// (`with_known_remotes`): `(path, remotes)`
#[derive(Clone, Default)]
struct KnownRemotes(Vec<(String, Remotes)>);

/// `git_executor` for the operations of a host that keeps the remotes of `repo_path` (the app's
/// `RepositoryStateCache::with_kept_facts`, by the stamp of the config): `read_remotes` and `origin_push_url` of that path
/// take them from the executor, where each would start a process. The remotes of the other paths it knows stay
#[must_use]
pub fn with_known_remotes(git_executor: &GitCommandExecutor, repo_path: &str, remotes: Remotes) -> GitCommandExecutor {
  let mut known = git_executor.fact::<KnownRemotes>().cloned().unwrap_or_default();
  known.0.retain(|(path, _)| path != repo_path);
  known.0.push((repo_path.to_string(), remotes));
  git_executor.with_fact(known)
}

/// The remotes of `repo_path` the executor knows (`with_known_remotes`)
#[must_use]
pub fn known_remotes<'a>(git_executor: &'a GitCommandExecutor, repo_path: &str) -> Option<&'a Remotes> {
  git_executor
    .fact::<KnownRemotes>()
    .and_then(|known| known.0.iter().find(|(path, _)| path == repo_path))
    .map(|(_, remotes)| remotes)
}

/// What a command read of the repository before its sync, which the sync takes instead of reading it again
/// (`SyncOptions::facts`): the branch HEAD is on (`None` for a detached HEAD) and the remotes. A command forgets them
/// after a wait for the repository lock, when another process may have changed them (`RepoContext::forget_facts`)
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CommandFacts {
  pub branch: Option<String>,
  pub remotes: Remotes,
}

/// The baseline and the branches under the prefix, as `detect_baseline_branch` and `list_branches` would read them, from
/// `remote -v` and one `for-each-ref` (`read_baseline_listing`)
#[derive(Debug, Clone)]
pub(crate) struct BaselineListing {
  /// The configured remotes with their first push URLs, as `git remote -v` names them
  pub remotes: Remotes,
  /// The baseline as `detect_baseline_branch` names it: `origin/master`, `origin/develop` (the upstream), `master`
  pub baseline: String,
  /// The full ref of the baseline: `refs/remotes/origin/master`, `refs/heads/master`
  pub baseline_ref: String,
  /// The remote branch behind the baseline; `None` for a local baseline
  pub upstream: Option<BaselineUpstream>,
  /// The branches under the prefix by name: virtual, archived, unapplied and stack (the archive step orders the archived
  /// ones by their tips, `branch_data_of`)
  pub branches: Vec<ListedBranch>,
  /// Full name -> tip of its remote branch on `origin`, of the branches under the prefix
  pub remote_tips: HashMap<String, String>,
  /// Ref -> tip of the refs that keep the copies of the conflicting branches, when asked for (`conflict_chain`)
  pub conflict_tips: HashMap<String, String>,
  /// `(ref, tip)` of the stale temporary refs, when asked for (`is_stale_temp_ref`)
  pub stale_temp_refs: Vec<(String, String)>,
  /// The commit of the checked out branch, as the listing found it; `None` for a detached HEAD or a branch without commits
  pub head_tip: Option<String>,
  /// The commit of the baseline, as the listing (or the `rev-parse` of an upstream that is no candidate) found it
  pub baseline_tip: Option<String>,
}

/// The baseline of the checked out `branch` (`None` for a detached HEAD, which tracks nothing) and the branches under
/// `branch_prefix`, local and on `origin`: `remote -v` (the remotes with their URLs, in the one process `remote`
/// would cost; none when the caller read them, `known_remotes`) and one `for-each-ref` of the branch, the baseline
/// candidates and the two namespaces, and with `sync_refs` the refs of the conflicting branches and the temporary refs.
/// An upstream the listing lacks (not a candidate) costs one `rev-parse` more. The listing reads refs only, no commit
/// (`LISTED_BRANCH_ATOMS`)
pub(crate) fn read_baseline_listing(
  git_executor: &GitCommandExecutor,
  repo_path: &str,
  branch: Option<&str>,
  branch_prefix: Option<&str>,
  sync_refs: bool,
  known_remotes: Option<Remotes>,
) -> Result<BaselineListing> {
  let remotes = match known_remotes {
    Some(remotes) => remotes,
    None => read_remotes(git_executor, repo_path)?,
  };
  let first_remote = remotes.names.first().map(String::as_str);
  let candidates = baseline_candidates(first_remote);

  let current_ref = branch.map(|branch| format!("refs/heads/{branch}"));
  // without a prefix no branch of it is listed: an empty prefix matches no ref
  let (local_prefix, remote_prefix, review_prefix) = branch_prefix.map_or_default(|prefix| {
    let prefix = prefix.trim_end_matches('/');
    (
      format!("refs/heads/{prefix}/"),
      format!("refs/remotes/origin/{prefix}/"),
      // the branches of the shown reviews are no branch of a sync (`BranchKind::Review`)
      format!("--exclude=refs/remotes/origin/{prefix}/review/"),
    )
  });
  let format = format!("--format={FORMAT_PREFIX}{LISTED_BRANCH_ATOMS}");
  let mut args = vec!["for-each-ref", format.as_str()];
  if branch_prefix.is_some() {
    args.push(review_prefix.as_str());
  }
  args.extend(current_ref.as_deref());
  if branch_prefix.is_some() {
    args.extend([local_prefix.as_str(), remote_prefix.as_str()]);
  }
  args.extend(candidates.iter().map(|(full_ref, _)| full_ref.as_str()));
  if sync_refs {
    args.extend([CONFLICT_REFS, TEMP_REF_PREFIX]);
  }
  let lines = git_executor.execute_command_lines(&args, repo_path)?;

  let mut listed: HashMap<&str, &str> = HashMap::with_capacity(lines.len());
  let mut tracked = None;
  let mut tracked_short = "";
  let mut branches = Vec::new();
  let mut remote_tips = HashMap::new();
  let mut conflict_tips = HashMap::new();
  let mut stale_temp_refs = Vec::new();
  for line in &lines {
    let mut fields = line.splitn(6, '\0');
    let (Some(name), Some(upstream), Some(remote), Some(remote_ref), Some(upstream_short), Some(rest)) =
      (fields.next(), fields.next(), fields.next(), fields.next(), fields.next(), fields.next())
    else {
      continue;
    };
    let tip = rest.split('\0').next().unwrap_or_default();
    listed.insert(name, tip);
    if current_ref.as_deref() == Some(name) {
      tracked = Some(TrackedUpstream { upstream, remote, remote_ref });
      tracked_short = upstream_short;
    }
    if branch_prefix.is_some() && name.starts_with(&local_prefix) {
      branches.extend(ListedBranch::parse(&format!("{name}\0{rest}")));
    } else if let Some(full_name) = name.strip_prefix("refs/remotes/origin/")
      && branch_prefix.is_some()
      && name.starts_with(&remote_prefix)
    {
      remote_tips.insert(full_name.to_string(), tip.to_string());
    } else if name.starts_with(CONFLICT_REFS) {
      conflict_tips.insert(name.to_string(), tip.to_string());
    } else if is_stale_temp_ref(name, STALE_TEMP_REF_AGE) {
      stale_temp_refs.push((name.to_string(), tip.to_string()));
    }
  }

  // `@{u}` first, as `detect_baseline_branch` takes it: the upstream if it exists, else the first candidate that does
  let mut resolved_upstream = None;
  let mut upstream_exists = |upstream: &str| -> Result<bool> {
    if listed.contains_key(upstream) {
      return Ok(true);
    }
    resolved_upstream = resolve_commit(git_executor, repo_path, upstream)?;
    Ok(resolved_upstream.is_some())
  };
  let tracked_upstream = tracked.map(|tracked| tracked.upstream).filter(|upstream| !upstream.is_empty());
  let (baseline_ref, baseline) = match tracked_upstream {
    Some(upstream) if first_remote.is_some() && !tracked_short.is_empty() && upstream_exists(upstream)? => (upstream.to_string(), tracked_short.to_string()),
    _ => match candidates.iter().find(|(full_ref, _)| listed.contains_key(full_ref.as_str())) {
      Some((full_ref, name)) => (full_ref.clone(), name.clone()),
      None => return Err(no_baseline(git_executor, repo_path, first_remote.is_some(), candidates)?),
    },
  };
  let head_tip = current_ref.as_deref().and_then(|name| listed.get(name)).map(|tip| (*tip).to_string());
  let baseline_tip = listed.get(baseline_ref.as_str()).map(|tip| (*tip).to_string()).or(resolved_upstream);
  Ok(BaselineListing {
    upstream: baseline_upstream_of(&remotes.names, &baseline, tracked),
    remotes,
    baseline,
    baseline_ref,
    branches,
    remote_tips,
    conflict_tips,
    stale_temp_refs,
    head_tip,
    baseline_tip,
  })
}

/// The remotes of `git remote -v` in its order (that of `git remote`), each with its fetch URL and its first push URL:
/// a line `<name>\t<url> (fetch)` or `<name>\t<url> (push)` per URL. A remote without a URL has no line, and nothing to
/// fetch or push either
pub(crate) fn parse_remotes(lines: &[String]) -> Remotes {
  let mut remotes: Vec<String> = Vec::new();
  let mut push_urls = HashMap::new();
  let mut fetch_urls = HashMap::new();
  for line in lines {
    let Some((name, rest)) = line.split_once('\t') else {
      continue;
    };
    if !remotes.iter().any(|remote| remote == name) {
      remotes.push(name.to_string());
    }
    if let Some(url) = rest.strip_suffix(" (push)") {
      push_urls.entry(name.to_string()).or_insert_with(|| url.to_string());
    } else if let Some(url) = rest.strip_suffix(" (fetch)") {
      fetch_urls.entry(name.to_string()).or_insert_with(|| url.to_string());
    }
  }
  Remotes {
    names: remotes,
    push_urls,
    fetch_urls,
  }
}

/// The baseline of the checked out branch, as `detect_baseline_branch` names it, and the remote branch behind it, as
/// `resolve_baseline_upstream` finds it (`None` for a local baseline)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Baseline {
  pub name: String,
  pub upstream: Option<BaselineUpstream>,
  /// The branch HEAD is on, as the read found it; `None` for a detached HEAD
  pub branch: Option<String>,
  /// The commit of the upstream's remote-tracking ref, as the listing found it; `None` without an upstream
  pub upstream_tip: Option<String>,
}

/// The baseline of the checked out branch and its upstream from one read: `symbolic-ref`, `remote` and one
/// `for-each-ref` (`read_baseline_listing`), a `rev-parse` more when HEAD's branch tracks a branch that is no candidate.
/// `detect_baseline_branch` and `resolve_baseline_upstream` one after the other read the remotes twice, the branch, its
/// upstream and the candidates in six processes
///
/// # Errors
/// A `NoBaseline` error when no baseline exists, as `detect_baseline_branch`'s
#[instrument(skip(git_executor))]
pub fn read_baseline(git_executor: &GitCommandExecutor, repo_path: &str) -> Result<Baseline> {
  let branch = current_branch(git_executor, repo_path)?;
  let remotes = read_remotes(git_executor, repo_path)?;
  read_baseline_of(git_executor, repo_path, &CommandFacts { branch, remotes })
}

/// `read_baseline` of the branch and the remotes the caller read (`CommandFacts`): one `for-each-ref`, a `rev-parse`
/// more when the branch tracks a branch that is no candidate
///
/// # Errors
/// A `NoBaseline` error when no baseline exists, as `detect_baseline_branch`'s
#[instrument(skip(git_executor, facts))]
pub fn read_baseline_of(git_executor: &GitCommandExecutor, repo_path: &str, facts: &CommandFacts) -> Result<Baseline> {
  let listing = read_baseline_listing(git_executor, repo_path, facts.branch.as_deref(), None, false, Some(facts.remotes.clone()))?;
  let upstream_tip = listing
    .upstream
    .as_ref()
    .filter(|upstream| upstream.tracking_ref == listing.baseline_ref)
    .and(listing.baseline_tip);
  Ok(Baseline {
    name: listing.baseline,
    upstream: listing.upstream,
    branch: facts.branch.clone(),
    upstream_tip,
  })
}

/// The baseline of the checked out branch with its commit, the tip of the branch, and the branches under the prefix:
/// what a trial session and `brd move-hunk` walk the commits ahead from and compare with (`CheckSession::open`)
#[derive(Debug, Clone)]
pub struct ListedBaseline {
  /// As `detect_baseline_branch` names it, e.g. `origin/master`
  pub name: String,
  /// The commit of the baseline, as the listing found it
  pub commit: String,
  /// The tip of the checked out branch; `None` for a branch without commits
  pub head: Option<String>,
  /// Full name (without `refs/heads/`) -> tip, of the branches under the prefix (`grouping::branch_tips`); empty
  /// without a prefix
  pub tips: HashMap<String, String>,
}

/// The baseline of the checked out `branch` with its commit, the tip of the branch and the tips of the branches under
/// `branch_prefix`, from one read: `remote` and one `for-each-ref` (`read_baseline_listing`), a `rev-parse` more when
/// the branch tracks a branch that is no candidate. `detect_baseline_branch`, a `rev-parse` of HEAD or of the baseline
/// and `branch_tips` read them in four or five
///
/// # Errors
/// A `NoBaseline` error when no baseline exists, as `detect_baseline_branch`'s
#[instrument(skip(git_executor))]
pub fn read_listed_baseline(git_executor: &GitCommandExecutor, repo_path: &str, branch: &str, branch_prefix: Option<&str>) -> Result<ListedBaseline> {
  let BaselineListing {
    baseline,
    baseline_tip,
    head_tip,
    branches,
    ..
  } = read_baseline_listing(git_executor, repo_path, Some(branch), branch_prefix, false, None)?;
  let commit = baseline_tip.ok_or_else(|| anyhow!("Cannot resolve the baseline {baseline}"))?;
  Ok(ListedBaseline {
    name: baseline,
    commit,
    head: head_tip,
    tips: branches.into_iter().map(|branch| (branch.name, branch.tip)).collect(),
  })
}

/// Read the facts of a sync of `branch_prefix` on the checked out `branch`: the baseline and the branches of
/// `read_baseline_listing` (with the remotes the command read, `known_remotes`); HEAD and the baseline are the commits
/// it listed, `FETCH_HEAD` and the landed state paths of the directories the operation read (`known_dirs`). Without
/// them, one `rev-parse` of HEAD, the baseline, `FETCH_HEAD` and the landed state
#[instrument(skip(git_executor, known_remotes))]
pub(crate) fn read_repo_facts(git_executor: &GitCommandExecutor, repo_path: &str, branch: &str, branch_prefix: &str, known_remotes: Option<Remotes>) -> Result<RepoFacts> {
  let BaselineListing {
    remotes: Remotes {
      names: remotes,
      push_urls,
      fetch_urls,
    },
    baseline,
    baseline_ref,
    upstream,
    branches,
    remote_tips,
    conflict_tips,
    stale_temp_refs,
    head_tip,
    baseline_tip,
  } = read_baseline_listing(git_executor, repo_path, Some(branch), Some(branch_prefix), true, known_remotes)?;
  let (fetch_head, lease, head, baseline_commit) = match (known_dirs(git_executor, repo_path), head_tip, baseline_tip) {
    (Some(dirs), Some(head), Some(baseline_commit)) => (dirs.git_path("FETCH_HEAD"), LeasePaths::in_dir(dirs.git_path(LEASE_DIR)), head, baseline_commit),
    _ => read_head_and_baseline(git_executor, repo_path, &baseline, &baseline_ref)?,
  };

  Ok(RepoFacts {
    branch: branch.to_string(),
    upstream,
    remotes,
    push_urls,
    fetch_urls,
    baseline,
    baseline_commit,
    head,
    fetched_at: modified_time(&fetch_head),
    lease,
    branches,
    remote_tips,
    conflict_tips,
    stale_temp_refs,
  })
}

/// `FETCH_HEAD`, the landed state, HEAD and the baseline from one `rev-parse`: `NoBaseline::NoCommits` for a
/// repository without commits
fn read_head_and_baseline(git_executor: &GitCommandExecutor, repo_path: &str, baseline: &str, baseline_ref: &str) -> Result<(PathBuf, LeasePaths, String, String)> {
  let baseline_rev = format!("{baseline_ref}^{{commit}}");
  let (output, exit_code) = git_executor.execute_command_with_status(
    &[
      "rev-parse",
      "--path-format=absolute",
      "--git-path",
      "FETCH_HEAD",
      "--git-path",
      LEASE_DIR,
      "HEAD^{commit}",
      &baseline_rev,
    ],
    repo_path,
  )?;
  let mut lines = output.lines();
  let (Some(fetch_head), Some(lease), Some(head), Some(baseline_commit), 0) = (lines.next(), lines.next(), lines.next(), lines.next(), exit_code) else {
    // HEAD of a repository without commits doesn't resolve
    let (_, head_exit_code) = git_executor.execute_command_with_status(&["rev-parse", "--verify", "--quiet", "HEAD"], repo_path)?;
    if head_exit_code != 0 {
      return Err(NoBaseline::NoCommits.into());
    }
    bail!("Cannot resolve HEAD and {baseline}: {}", output.trim());
  };
  Ok((
    PathBuf::from(fetch_head),
    LeasePaths::in_dir(PathBuf::from(lease)),
    head.to_string(),
    baseline_commit.to_string(),
  ))
}

#[cfg(test)]
#[path = "repo_facts_test.rs"]
mod repo_facts_test;
