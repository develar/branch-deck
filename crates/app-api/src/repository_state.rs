use domain_types::issue_navigation::IssueNavigationConfig;
use git_executor::git_command_executor::GitCommandExecutor;
use git_ops::lease_slot::object_cache_dir;
use git_ops::revs::{RepositoryDirs, repository_dirs, with_repository_dirs};
use moka::sync::Cache;
use object_cache::cache::{CacheConfig, ObjectCache};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};
use sync_core::baseline::{BaselineUpstream, resolve_baseline_upstream_with};
use sync_core::github_repository::{GitHubRepository, resolve_github_repository};
use sync_core::issue_navigation::{issue_navigation_config_path, load_issue_navigation_config};
use sync_core::patronus::required_target_of;
use sync_core::repo_facts::{Remotes, read_remotes_now, with_known_remotes};
use sync_core::sync_inputs::file_stamp;
use tracing::{debug, instrument};

/// Per-repository issue navigation config (`.idea/vcs.xml`), kept while the file stays as it was, the git directories
/// and the object cache of each repository, and what its config alone decides, kept while the config stays as it was
/// (`ConfigStamp`): the GitHub repository of its branches, its remotes, the upstream of its baseline.
///
/// Cloning is cheap and shares the underlying cache, so a clone can be moved into `spawn_blocking`.
#[derive(Clone)]
pub struct RepositoryStateCache {
  /// One pointer however many facts it keeps: a reader that holds the cache (`PlanReader`) stays small in its futures
  kept: Arc<KeptFacts>,
}

struct KeptFacts {
  issue_configs: Cache<String, Arc<KnownIssueConfig>>,
  dirs: Cache<String, Arc<RepositoryDirs>>,
  /// None: every repository runs without its object cache (`without_object_caches`)
  object_caches: Option<Cache<String, ObjectCache>>,
  github_repositories: Cache<String, Arc<KnownGitHubRepository>>,
  remotes: Cache<String, Arc<KnownRemotes>>,
  /// The upstream of the baseline asked last of each repository
  upstreams: Cache<String, Arc<KnownUpstream>>,
}

/// The issue navigation config of a repository, and the stamp of `.idea/vcs.xml` it was read with (`file_stamp`, the
/// one the sync fingerprint hashes): an edit of the links in the IDE changes the stamp, starts a sync, and that sync
/// reads the file again
struct KnownIssueConfig {
  config: Arc<Option<IssueNavigationConfig>>,
  stamp: Option<(u64, u128)>,
}

/// The GitHub repository of a repository's branches, and the config files it was resolved with
struct KnownGitHubRepository {
  repository: Option<GitHubRepository>,
  stamp: ConfigStamp,
}

/// The remotes of a repository (`remote -v`), and the config files they were read with
struct KnownRemotes {
  remotes: Remotes,
  stamp: ConfigStamp,
}

/// The upstream of a baseline with the remotes (`resolve_baseline_upstream_with`), and the config files and `HEAD` they
/// were read with: the upstream is that of the branch `HEAD` is on
struct KnownUpstream {
  baseline: String,
  upstream: Option<BaselineUpstream>,
  remotes: Remotes,
  stamp: ConfigStamp,
  head: FileStamp,
}

/// The size and the modification time of a file, `None` without it
type FileStamp = Option<(u64, Option<SystemTime>)>;

fn stamp_of(path: &Path) -> FileStamp {
  std::fs::metadata(path).ok().map(|metadata| (metadata.len(), metadata.modified().ok()))
}

/// The size and the modification time of the repository's `config` and of the worktree's `config.worktree` (`None`
/// without the file): a write of `branchdeck.githubRepository`, of a remote or of the upstream of a branch changes it
#[derive(Debug, Clone, PartialEq, Eq)]
struct ConfigStamp([FileStamp; 2]);

impl ConfigStamp {
  fn of(dirs: &RepositoryDirs) -> Self {
    Self([
      stamp_of(&Path::new(&dirs.git_common_dir).join("config")),
      stamp_of(&Path::new(&dirs.git_dir).join("config.worktree")),
    ])
  }
}

/// How long a fact of the config (the GitHub repository, the remotes, the upstream of a baseline) holds without a change
/// of the repository's config: the global config may change it too (`url.<base>.insteadOf`), and the committed Space
/// settings may name the GitHub repository
const CONFIG_FACT_TTL: Duration = Duration::from_secs(600);

impl RepositoryStateCache {
  pub fn new() -> Self {
    Self::with_object_caches(Some(Cache::new(100)))
  }

  /// The e2e server's: every repository runs without its object cache, which a test would only miss
  /// (docs/design/e2e-testing.md, decision 8)
  pub fn without_object_caches() -> Self {
    Self::with_object_caches(None)
  }

  fn with_object_caches(object_caches: Option<Cache<String, ObjectCache>>) -> Self {
    Self {
      kept: Arc::new(KeptFacts {
        // never stale: an entry holds only while `.idea/vcs.xml` has the stamp it was read with
        issue_configs: Cache::new(100),
        // never stale: a repository doesn't move its git directories; an evicted cache closes its environment once no
        // operation holds it (`lmdb_env::Store`)
        dirs: Cache::new(100),
        object_caches,
        github_repositories: Cache::builder().max_capacity(100).time_to_live(CONFIG_FACT_TTL).build(),
        remotes: Cache::builder().max_capacity(100).time_to_live(CONFIG_FACT_TTL).build(),
        upstreams: Cache::builder().max_capacity(100).time_to_live(CONFIG_FACT_TTL).build(),
      }),
    }
  }

  /// Returns the cached config while `.idea/vcs.xml` has the stamp it was read with (one `stat`), else reads the file
  /// again. Reads the file system: call from a blocking context.
  #[instrument(skip(self))]
  pub fn issue_config(&self, repository_path: &str) -> Arc<Option<IssueNavigationConfig>> {
    // before the read: a file written meanwhile is read again by the next call
    let stamp = file_stamp(&issue_navigation_config_path(repository_path));
    if let Some(known) = self.kept.issue_configs.get(repository_path)
      && known.stamp == stamp
    {
      return Arc::clone(&known.config);
    }
    let config = Arc::new(load_issue_navigation_config(repository_path));
    debug!(found = config.is_some(), "Loaded issue navigation config");
    self.kept.issue_configs.insert(
      repository_path.to_string(),
      Arc::new(KnownIssueConfig {
        config: Arc::clone(&config),
        stamp,
      }),
    );
    config
  }

  /// The git directories of the repository; the first call for a path resolves them with one `rev-parse`: call from a
  /// blocking context. `None` outside a working tree, and a failure, are not remembered
  fn dirs(&self, git: &GitCommandExecutor, repository_path: &str) -> Option<Arc<RepositoryDirs>> {
    if let Some(dirs) = self.kept.dirs.get(repository_path) {
      return Some(dirs);
    }
    match repository_dirs(git, repository_path) {
      Ok(Some(dirs)) => {
        let dirs = Arc::new(dirs);
        self.kept.dirs.insert(repository_path.to_string(), Arc::clone(&dirs));
        Some(dirs)
      }
      Ok(None) => None,
      Err(e) => {
        debug!(error = %e, "cannot resolve the git directories");
        None
      }
    }
  }

  /// `$GIT_COMMON_DIR` of the repository, where the repository lock lives (`dirs`: one `rev-parse` on the first call for a
  /// path, then none): call from a blocking context
  pub fn git_common_dir(&self, git: &GitCommandExecutor, repository_path: &str) -> anyhow::Result<PathBuf> {
    let dirs = self
      .dirs(git, repository_path)
      .ok_or_else(|| anyhow::anyhow!("Cannot find the git directory of {repository_path}"))?;
    Ok(PathBuf::from(&dirs.git_common_dir))
  }

  /// The object cache of the repository (`$GIT_COMMON_DIR/branch-deck/cache`), shared with `bd`. The first call for a
  /// path resolves the common git directory (`dirs`): call from a blocking context. Without it, and
  /// `without_object_caches`, the cache is disabled
  #[instrument(skip(self, git))]
  pub fn object_cache(&self, git: &GitCommandExecutor, repository_path: &str) -> ObjectCache {
    let Some(object_caches) = &self.kept.object_caches else {
      return ObjectCache::disabled();
    };
    if let Some(cache) = object_caches.get(repository_path) {
      return cache;
    }
    let Some(dirs) = self.dirs(git, repository_path) else {
      debug!("no git common dir, the object cache is disabled");
      return ObjectCache::disabled();
    };
    let cache = ObjectCache::open_dir(&object_cache_dir(Path::new(&dirs.git_common_dir)), &CacheConfig::default());
    object_caches.insert(repository_path.to_string(), cache.clone());
    cache
  }

  /// The GitHub repository of the branches (`resolve_github_repository`, up to 3 git processes), kept while the
  /// repository's config files stay as they were (`ConfigStamp`, no process), at most `CONFIG_FACT_TTL`: every
  /// pull request command asks for it. Call from a blocking context. An error is not remembered
  #[instrument(skip(self, git))]
  pub fn github_repository(&self, git: &GitCommandExecutor, repository_path: &str) -> anyhow::Result<Option<GitHubRepository>> {
    let Some(dirs) = self.dirs(git, repository_path) else {
      return resolve_github_repository(git, repository_path);
    };
    // before the read: a config written meanwhile is read again by the next call
    let stamp = ConfigStamp::of(&dirs);
    if let Some(known) = self.kept.github_repositories.get(repository_path)
      && known.stamp == stamp
    {
      return Ok(known.repository.clone());
    }
    // the push URL of `origin` from the remotes kept by the same stamp
    let repository = resolve_github_repository(&self.with_kept_facts(git, repository_path), repository_path)?;
    let known = KnownGitHubRepository {
      repository: repository.clone(),
      stamp,
    };
    self.kept.github_repositories.insert(repository_path.to_string(), Arc::new(known));
    Ok(repository)
  }

  /// `git` for the operations of a session of `repository_path` (its syncs, the inputs of its syncs, its landing needs):
  /// it carries the git directories (`with_repository_dirs`) and the remotes (`with_known_remotes`) the process keeps,
  /// so its steps start no `rev-parse` of the directories and no `remote -v`. The remotes are read with `git` (one
  /// `remote -v`) when the config changed since (`ConfigStamp`, two `stat`s), at most `CONFIG_FACT_TTL` after the read.
  /// Without the directories `git` as it is: call from a blocking context
  #[instrument(skip(self, git))]
  pub fn with_kept_facts(&self, git: &GitCommandExecutor, repository_path: &str) -> GitCommandExecutor {
    let Some(dirs) = self.dirs(git, repository_path) else {
      return git.clone();
    };
    let remotes = self.remotes_of(git, repository_path, &dirs);
    let git = with_repository_dirs(git, repository_path, (*dirs).clone());
    match remotes {
      Some(remotes) => with_known_remotes(&git, repository_path, remotes),
      None => git,
    }
  }

  /// The remotes of the repository kept while its config stays as it was; a failed read is not remembered
  fn remotes_of(&self, git: &GitCommandExecutor, repository_path: &str, dirs: &RepositoryDirs) -> Option<Remotes> {
    // before the read: a config written meanwhile is read again by the next call
    let stamp = ConfigStamp::of(dirs);
    if let Some(known) = self.kept.remotes.get(repository_path)
      && known.stamp == stamp
    {
      return Some(known.remotes.clone());
    }
    let remotes = read_remotes_now(git, repository_path).inspect_err(|e| debug!(error = %e, "cannot read the remotes")).ok()?;
    let known = KnownRemotes { remotes: remotes.clone(), stamp };
    self.kept.remotes.insert(repository_path.to_string(), Arc::new(known));
    Some(remotes)
  }

  /// The branch the robots push into and a pull request goes into for `baseline` (`required_target_branch`), of the
  /// upstream and the remotes kept while the config and `HEAD` stay as they were (two `stat`s more), at most
  /// `CONFIG_FACT_TTL`; else read now with the remotes `with_kept_facts` keeps (`symbolic-ref` and `for-each-ref`): every
  /// read of the Safe Push profiles and of the review readiness asks for it. Call from a blocking context. An error is
  /// not remembered
  #[instrument(skip(self, git, github))]
  pub fn target_branch(&self, git: &GitCommandExecutor, repository_path: &str, baseline: &str, github: Option<&GitHubRepository>) -> anyhow::Result<String> {
    let Some(dirs) = self.dirs(git, repository_path) else {
      let (upstream, remotes) = resolve_baseline_upstream_with(git, repository_path, baseline)?;
      return required_target_of(upstream.as_ref(), &remotes, baseline, github);
    };
    // before the read: a config or a checkout written meanwhile is read again by the next call
    let (stamp, head) = (ConfigStamp::of(&dirs), stamp_of(&dirs.git_path("HEAD")));
    if let Some(known) = self.kept.upstreams.get(repository_path)
      && known.baseline == baseline
      && known.stamp == stamp
      && known.head == head
    {
      return required_target_of(known.upstream.as_ref(), &known.remotes, baseline, github);
    }
    let (upstream, remotes) = resolve_baseline_upstream_with(&self.with_kept_facts(git, repository_path), repository_path, baseline)?;
    let target = required_target_of(upstream.as_ref(), &remotes, baseline, github);
    let known = KnownUpstream {
      baseline: baseline.to_string(),
      upstream,
      remotes,
      stamp,
      head,
    };
    self.kept.upstreams.insert(repository_path.to_string(), Arc::new(known));
    target
  }

  /// Forgets what is kept for `repository_path`, its object cache closed once no operation holds it: the e2e server
  /// forgets the repository of a test before it deletes its files
  pub fn forget(&self, repository_path: &str) {
    self.kept.issue_configs.invalidate(repository_path);
    self.kept.dirs.invalidate(repository_path);
    self.kept.github_repositories.invalidate(repository_path);
    self.kept.remotes.invalidate(repository_path);
    self.kept.upstreams.invalidate(repository_path);
    if let Some(object_caches) = &self.kept.object_caches {
      object_caches.invalidate(repository_path);
      // the evicted cache drops now, not at the next maintenance of the map
      object_caches.run_pending_tasks();
    }
  }
}

impl Default for RepositoryStateCache {
  fn default() -> Self {
    Self::new()
  }
}
