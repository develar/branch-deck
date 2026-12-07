use crate::baseline::resolve_baseline_upstream;
use crate::config_snapshot::ConfigSnapshot;
use crate::repo_facts::{RepoFacts, parse_remotes, read_baseline_listing, read_repo_facts};
use branch_integration::common::{ListedBranch, list_branches};
use domain_types::landing_route::{LandingRemote, LandingSetting, LocalGitHub};
use git_executor::git_command_executor::GitCommandExecutor;
use git_ops::revs::with_dirs_of;
use history_rewrite::baseline::{NoBaseline, detect_baseline_branch};
use pretty_assertions::assert_eq;
use std::collections::HashMap;
use test_utils::git_test_utils::{TestRepo, TestWorktree, git_command};
use test_utils::hermetic_git::HermeticGit;

/// The facts of a sync of `test` on the checked out branch, and how many git processes they cost
fn facts(repo: &TestRepo) -> (anyhow::Result<RepoFacts>, u32) {
  let git = GitCommandExecutor::new().with_process_stats("test");
  let branch = repo.current_branch().unwrap();
  let facts = read_repo_facts(&git, repo.path_str(), &branch, "test", None);
  let processes = git.process_stats().unwrap().total();
  (facts, processes)
}

/// The facts are what the separate readers say: the baseline of `detect_baseline_branch`, the upstream of
/// `resolve_baseline_upstream`, the commits of HEAD and the baseline, the branches of `list_branches` and the remote
/// virtual branches; returns the baseline
#[track_caller]
fn assert_facts(repo: &TestRepo, processes: u32) -> String {
  let (read, count) = facts(repo);
  let facts = read.unwrap();
  let git = repo.git_executor();
  let baseline = detect_baseline_branch(git, repo.path_str()).unwrap();
  assert_eq!(facts.baseline, baseline);
  assert_eq!(facts.upstream, resolve_baseline_upstream(git, repo.path_str(), &baseline).unwrap());
  assert_eq!(facts.baseline_commit, repo.rev_parse(&format!("{baseline}^{{commit}}")).unwrap());
  assert_eq!(facts.head, repo.head());
  assert_eq!(facts.branches, list_branches(git, repo.path_str(), "test").unwrap());
  let remote: HashMap<String, String> = repo
    .git(&["for-each-ref", "--format=%(refname:lstrip=3) %(objectname)", "refs/remotes/origin/test/"])
    .lines()
    .filter_map(|line| line.split_once(' ').map(|(name, tip)| (name.to_string(), tip.to_string())))
    .collect();
  assert_eq!(facts.remote_tips, remote);
  assert_eq!(count, processes, "git processes");
  baseline
}

#[test]
fn a_local_baseline() {
  let repo = TestRepo::new();
  repo.create_commit("Initial commit", "README.md", "# Test");
  repo.checkout_new_branch("feature").unwrap();
  repo.create_commit("(auth) Add login", "login.txt", "login");
  assert_eq!(assert_facts(&repo, 3), "master");
}

#[test]
fn the_master_of_the_first_remote_with_the_branches_under_the_prefix() {
  let repo = TestRepo::new();
  let initial = repo.create_commit("Initial commit", "README.md", "# Test");
  let head = repo.create_commit("(auth) Add login", "login.txt", "login");
  repo.git(&["remote", "add", "origin", "."]);
  repo.git(&["update-ref", "refs/remotes/origin/master", &initial]);
  repo.git(&["update-ref", "refs/heads/test/virtual/auth", &head]);
  repo.git(&["update-ref", "refs/heads/test/archived/2026-10-01/old", &initial]);
  repo.git(&["update-ref", "refs/remotes/origin/test/virtual/auth", &initial]);
  // another prefix and other remote branches are not listed
  repo.git(&["update-ref", "refs/heads/other/virtual/auth", &head]);
  repo.git(&["update-ref", "refs/remotes/origin/feature", &head]);
  assert_eq!(assert_facts(&repo, 3), "origin/master");
}

/// master with a commit ahead of `origin/master` and `origin/develop`, tracking `origin/develop`
fn tracking_develop() -> TestRepo {
  let repo = TestRepo::new();
  let initial = repo.create_commit("Initial commit", "README.md", "# Test");
  repo.create_commit("(auth) Add login", "login.txt", "login");
  repo.git(&["remote", "add", "origin", "."]);
  repo.git(&["update-ref", "refs/remotes/origin/master", &initial]);
  repo.git(&["update-ref", "refs/remotes/origin/develop", &initial]);
  repo.git(&["config", "branch.master.remote", "origin"]);
  repo.git(&["config", "branch.master.merge", "refs/heads/develop"]);
  repo
}

#[test]
fn the_upstream_of_the_checked_out_branch() {
  let repo = tracking_develop();
  // the upstream is no candidate: one `rev-parse` more tells that it exists
  assert_eq!(assert_facts(&repo, 4), "origin/develop");

  // the upstream is a candidate: the listing has it
  repo.git(&["config", "branch.master.merge", "refs/heads/master"]);
  assert_eq!(assert_facts(&repo, 3), "origin/master");
}

/// An operation that read its directories (`with_dirs_of`) takes HEAD and the baseline commit from the listing, and
/// `FETCH_HEAD` and the landed state from the git directory: the facts of the `rev-parse`, without it; in a linked
/// worktree, whose `FETCH_HEAD` and landed state are its own, too. An upstream that is no candidate is still resolved
#[test]
fn an_operation_that_knows_its_directories_reads_no_paths_and_no_commits() {
  let repo = tracking_develop();
  let lane = TestWorktree::detached(&repo);
  lane.git(&["checkout", "-q", "-b", "lane"]);
  lane.git(&["fetch", "-q", "origin", "master"]);
  repo.git(&["config", "branch.lane.remote", "origin"]);
  repo.git(&["config", "branch.lane.merge", "refs/heads/master"]);
  for (path, branch, processes) in [(repo.path_str(), "master", 3), (lane.path.as_str(), "lane", 2)] {
    let read = read_repo_facts(&GitCommandExecutor::new(), path, branch, "test", None).unwrap();
    let git = with_dirs_of(&GitCommandExecutor::new(), path).unwrap().with_process_stats("test");
    let known = read_repo_facts(&git, path, branch, "test", None).unwrap();
    assert_eq!(
      (&known.head, &known.baseline, &known.baseline_commit, &known.upstream, &known.remotes),
      (&read.head, &read.baseline, &read.baseline_commit, &read.upstream, &read.remotes)
    );
    assert_eq!((&known.lease, known.fetched_at), (&read.lease, read.fetched_at));
    // only the lane fetched, into a `FETCH_HEAD` of its own
    assert_eq!(known.fetched_at.is_some(), branch == "lane");
    assert_eq!(git.process_stats().unwrap().total(), processes, "remote, for-each-ref and the upstream of master");
  }
}

#[test]
fn a_detached_head_tracks_nothing() {
  let repo = tracking_develop();
  repo.git(&["checkout", "-q", "--detach"]);

  let git = GitCommandExecutor::new().with_process_stats("test");
  let listing = read_baseline_listing(&git, repo.path_str(), None, Some("test"), false, None).unwrap();
  // the upstream of master is not HEAD's: the first candidate, as `detect_baseline_branch` says
  assert_eq!(listing.baseline, detect_baseline_branch(repo.git_executor(), repo.path_str()).unwrap());
  assert_eq!((listing.baseline.as_str(), listing.baseline_ref.as_str()), ("origin/master", "refs/remotes/origin/master"));
  assert_eq!(listing.upstream, resolve_baseline_upstream(repo.git_executor(), repo.path_str(), "origin/master").unwrap());
  let processes = git.process_stats().unwrap().total();
  assert_eq!(processes, 2, "remote and for-each-ref");
}

#[test]
fn an_upstream_not_fetched_falls_back_to_the_candidates() {
  let repo = TestRepo::new();
  let initial = repo.create_commit("Initial commit", "README.md", "# Test");
  repo.git(&["remote", "add", "origin", "."]);
  repo.git(&["update-ref", "refs/remotes/origin/main", &initial]);
  repo.git(&["config", "branch.master.remote", "origin"]);
  repo.git(&["config", "branch.master.merge", "refs/heads/develop"]);
  assert_eq!(assert_facts(&repo, 4), "origin/main");
}

#[test]
fn no_baseline_and_no_commits() {
  let repo = TestRepo::new();
  repo.create_commit("Initial commit", "README.md", "# Test");
  repo.git(&["remote", "add", "origin", "."]);
  let (facts, _) = facts(&repo);
  let error = facts.unwrap_err();
  assert_eq!(
    error.downcast_ref::<NoBaseline>(),
    Some(&NoBaseline::NoRemoteBranch {
      tried: vec!["origin/master".to_string(), "origin/main".to_string()],
    })
  );

  let empty = TestRepo::new_empty();
  empty.git(&["init", "-q", "-b", "master"]);
  let git = GitCommandExecutor::new();
  let error = read_repo_facts(&git, empty.path_str(), "master", "test", None).unwrap_err();
  assert_eq!(error.downcast_ref::<NoBaseline>(), Some(&NoBaseline::NoCommits));
  // a remote baseline that exists does not hide the missing commits
  empty.git(&["remote", "add", "origin", "."]);
  repo.git(&["update-ref", "refs/remotes/origin/master", &repo.head()]);
  empty.git(&["fetch", "-q", repo.path_str(), "+refs/heads/master:refs/remotes/origin/master"]);
  let error = read_repo_facts(&git, empty.path_str(), "master", "test", None).unwrap_err();
  assert_eq!(error.downcast_ref::<NoBaseline>(), Some(&NoBaseline::NoCommits));
}

/// The listing reads refs, no commit: a `for-each-ref` of their subjects or by their dates (`--sort=-committerdate`)
/// reads the commit of every listed ref (on the monorepo 452, 1 to 2 s from a cold pack before the first rows of a sync)
/// and fails on one whose commit is gone; the listing of a sync lists it with its tip
#[test]
fn the_listing_reads_no_commit_of_the_branches_it_lists() {
  let repo = TestRepo::new();
  let initial = repo.create_commit("Initial commit", "README.md", "# Test");
  repo.git(&["remote", "add", "origin", "."]);
  repo.git(&["update-ref", "refs/remotes/origin/master", &initial]);
  let tree = repo.git(&["rev-parse", "HEAD^{tree}"]);
  let gone = repo.git(&["commit-tree", "-m", "(old) Gone", tree.trim()]).trim().to_string();
  repo.git(&["update-ref", "refs/heads/test/archived/2026-10-01/old", &gone]);
  repo.git(&["update-ref", "refs/remotes/origin/test/virtual/old", &gone]);
  std::fs::remove_file(repo.path().join(".git/objects").join(&gone[..2]).join(&gone[2..])).unwrap();
  let by_date = git_command()
    .args(["for-each-ref", "--sort=-committerdate", "refs/heads/test/"])
    .current_dir(repo.path())
    .output()
    .unwrap();
  assert!(!by_date.status.success(), "the commit is gone");

  let (facts, processes) = facts(&repo);
  let facts = facts.unwrap();
  let archived = ListedBranch {
    name: "test/archived/2026-10-01/old".to_string(),
    tip: gone.clone(),
    checked_out: false,
  };
  assert_eq!(facts.branches, [archived]);
  assert_eq!(facts.remote_tips, HashMap::from([("test/virtual/old".to_string(), gone)]));
  assert_eq!(processes, 3, "git processes");
}

/// The remotes in the order of `git remote`, each with its fetch URL and its first push URL; a fetch URL alone is the
/// push URL too, as `git remote -v` names it
#[test]
fn the_remotes_come_with_their_push_urls() {
  let lines: Vec<String> = [
    "origin\tgit@github.com:acme/app.git (fetch)",
    "origin\tssh://git@git.jetbrains.team/proj/app.git (push)",
    "origin\tgit@github.com:acme/second.git (push)",
    "fork\thttps://github.com/jane/app (fetch)",
    "fork\thttps://github.com/jane/app (push)",
  ]
  .map(str::to_string)
  .to_vec();
  let remotes = parse_remotes(&lines);
  assert_eq!(remotes.names, ["origin", "fork"]);
  assert_eq!(remotes.push_url("origin"), Some("ssh://git@git.jetbrains.team/proj/app.git"));
  assert_eq!(remotes.push_url("fork"), Some("https://github.com/jane/app"));
  assert_eq!(remotes.push_url("upstream"), None);
  assert_eq!(remotes.fetch_url("origin"), Some("git@github.com:acme/app.git"));
  assert_eq!(remotes.fetch_url("fork"), Some("https://github.com/jane/app"));
  assert_eq!(remotes.fetch_url("upstream"), None);
}

/// The landing remote of a sync of `repo` with the config it has now and the test seam of the E2E server
/// (`test_patronus`), and how many git processes it cost beside the facts. Without the seam, as in production, Patronus
/// knows exactly the repositories it lands (`LandingSetting::patronus_lands`)
fn landing_of(repo: &TestRepo, test_patronus: Option<bool>) -> (LandingRemote, u32) {
  let facts = read_repo_facts(repo.git_executor(), repo.path_str(), "master", "test", None).unwrap();
  let config = ConfigSnapshot::read(repo.git_executor(), repo.path_str()).unwrap();
  let git = GitCommandExecutor::new().with_process_stats("test");
  let landing = facts.landing_remote(&git, repo.path_str(), &config, test_patronus).unwrap();
  if test_patronus.is_none() {
    let lands = LandingSetting::patronus_lands(landing.setting, landing.patronus_host, landing.patronus_default);
    assert_eq!(landing.patronus, lands, "in production Patronus knows the repositories it lands: {landing:?}");
  }
  (landing, git.process_stats().unwrap().total())
}

/// The route and the slots of the landing are decided on what the listing and the config read: the setting, where
/// `origin` pushes to, the github.com repository the remote of the baseline pushes to and its branch, and the GitHub
/// repository the branches end up in, from the first view: a local remote, a repository on GitHub, the GitHub mirror of
/// the committed Space settings, a mirror named in the config, Space with and without the mirror its committed settings
/// name (one `cat-file`, only for Space and github.com), the word of the host
#[test]
fn the_landing_remote_is_read_with_the_facts_of_a_sync() {
  // the whole remote is compared: no `branchdeck.*` of the machine's global config (the groups of Safe Push When
  // Approved) may reach it
  let _hermetic = HermeticGit::new();
  let repo = TestRepo::new();
  repo.create_commit("Initial commit", "README.md", "# Test");
  repo.git(&["remote", "add", "origin", "."]);
  repo.git(&["fetch", "-q", "origin"]);
  repo.git(&["config", "branch.master.remote", "origin"]);
  repo.git(&["config", "branch.master.merge", "refs/heads/master"]);

  // a local remote: off Patronus, off GitHub, no process
  let (local, processes) = landing_of(&repo, None);
  assert_eq!((local.patronus, local.github, local.push_repository, processes), (false, LocalGitHub::None, None, 0));

  repo.git(&["config", "remote.origin.pushurl", "git@github.com:acme/app.git"]);
  let (facts, processes) = facts(&repo);
  // the URLs come with the listing of the remotes: no process of their own
  assert_eq!(processes, 3, "remote -v, for-each-ref and rev-parse");
  repo.git(&["config", "branchdeck.landing", "push"]);
  let config = ConfigSnapshot::read(repo.git_executor(), repo.path_str()).unwrap();
  assert_eq!(
    facts.unwrap().landing_remote(repo.git_executor(), repo.path_str(), &config, None).unwrap(),
    LandingRemote {
      setting: Some(LandingSetting::Push),
      patronus_host: true,
      patronus_default: false,
      patronus: false,
      github: LocalGitHub::Repository { name: "acme/app".to_string() },
      push_repository: Some("acme/app".to_string()),
      target: Some("master".to_string()),
      remote: Some("origin".to_string()),
      auto_safe_push_groups: Vec::new(),
    }
  );
  repo.git(&["config", "--unset", "branchdeck.landing"]);
  // github.com without Space settings: one `cat-file` that found none, the pull request by default; Patronus lands it
  // only where the setting names it
  let (github, processes) = landing_of(&repo, None);
  assert_eq!((github.patronus_host, github.patronus_default, github.patronus, processes), (true, false, false, 1));
  repo.git(&["config", "branchdeck.landing", "patronus"]);
  let (named, _) = landing_of(&repo, None);
  assert_eq!((named.patronus_default, named.patronus), (false, true));
  repo.git(&["config", "--unset", "branchdeck.landing"]);

  // a host that is no github.com, nothing configured: off GitHub, no process (GitHub is github.com, `crates/github`)
  repo.git(&["config", "remote.origin.pushurl", "https://gitlab.example.com/acme/app.git"]);
  let (elsewhere, processes) = landing_of(&repo, None);
  assert_eq!((elsewhere.github, elsewhere.push_repository, processes), (LocalGitHub::None, None, 0));

  // a mirror the config names: the branches are on GitHub, the remote of the baseline pushes elsewhere
  repo.git(&["config", "branchdeck.githubRepository", "acme/app"]);
  let (mirror, processes) = landing_of(&repo, None);
  assert_eq!(
    (mirror.github, mirror.push_repository, processes),
    (LocalGitHub::Repository { name: "acme/app".to_string() }, None, 0)
  );
  repo.git(&["config", "--unset", "branchdeck.githubRepository"]);

  // Space without a mirror in its committed settings: off GitHub, one `cat-file` that found none; Patronus knows it
  repo.git(&["config", "remote.origin.pushurl", "https://git.jetbrains.team/proj/app.git"]);
  let (space, processes) = landing_of(&repo, None);
  assert_eq!(
    (space.patronus_host, space.patronus, space.github, space.push_repository, processes),
    (true, true, LocalGitHub::None, None, 1)
  );
  // with the mirror its settings name
  repo.create_commit("Settings", ".space/repository-settings.json", r#"{"mirror":{"url":"https://github.com/acme/app.git"}}"#);
  let (space, processes) = landing_of(&repo, None);
  assert_eq!((space.github, processes), (LocalGitHub::Repository { name: "acme/app".to_string() }, 1));
  // the GitHub mirror those settings name: Patronus lands it by default, as the Space repository; another repository of
  // GitHub is no mirror of them
  repo.git(&["config", "remote.origin.pushurl", "https://github.com/Acme/App.git"]);
  let (mirror, processes) = landing_of(&repo, None);
  assert_eq!(
    (mirror.patronus_host, mirror.patronus_default, mirror.patronus, mirror.github, processes),
    (true, true, true, LocalGitHub::Repository { name: "Acme/App".to_string() }, 1)
  );
  repo.git(&["config", "remote.origin.pushurl", "https://github.com/acme/other.git"]);
  let (other, _) = landing_of(&repo, None);
  assert_eq!((other.patronus_default, other.patronus), (false, false));

  // the test seam of the E2E server (its fake Patronus): its word on Patronus, the route of `origin` unchanged
  repo.git(&["config", "remote.origin.pushurl", "."]);
  let (faked, _) = landing_of(&repo, Some(true));
  assert_eq!((faked.patronus_host, faked.patronus), (false, true));
}
