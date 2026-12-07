use crate::baseline::BaselineUpstream;
use crate::github_repository::GitHubRepository;
use crate::patronus::{
  PatronusOrigin, SpaceRepository, find_patronus_repository, no_target_message, parse_patronus_repository, parse_space_repository, patronus_origin_of, patronus_repository_of,
  required_target_branch, target_branch_of,
};
use domain_types::landing_route::LandingSetting;
use git_executor::git_command_executor::GitCommandExecutor;
use test_utils::git_test_utils::TestRepo;

#[test]
fn parses_space_remote_urls() {
  let atlas = Some(SpaceRepository {
    project_key: "proj".to_string(),
    name: "atlas".to_string(),
  });
  for url in [
    "ssh://git@git.jetbrains.team/proj/atlas.git",
    "git@git.jetbrains.team:proj/atlas.git",
    "https://git.jetbrains.team/proj/atlas.git",
    "https://user:token@git.jetbrains.team/proj/atlas",
    "ssh://git@Git.JetBrains.Team:22/proj/atlas.git\n",
  ] {
    assert_eq!(parse_space_repository(url), atlas, "{url}");
  }
}

#[test]
fn rejects_remote_urls_outside_space() {
  for url in [
    "git@github.com:Northwind/community.git",
    "https://jetbrains.team/p/proj/repositories/atlas",
    "ssh://git@git.jetbrains.team/atlas.git",
    "/Users/me/atlas",
    "",
  ] {
    assert_eq!(parse_space_repository(url), None, "{url}");
  }
}

/// Patronus finds a repository of Space and one of GitHub by its alias, the name of the repository, whatever the remote
/// writes, and none for another host or a local path. The start of a robot finds a URL `not found`
#[test]
fn names_a_repository_of_space_or_github_by_its_alias() {
  for url in [
    "ssh://git@git.jetbrains.team/proj/atlas.git",
    "git@git.jetbrains.team:proj/atlas",
    "https://user:token@Git.JetBrains.Team/proj/atlas.git",
  ] {
    let repository = parse_patronus_repository(url).expect(url);
    assert_eq!(repository.name, "atlas", "{url}");
    assert_eq!(repository.space.map(|space| space.name).as_deref(), Some("atlas"), "{url}");
  }
  for url in [
    "git@github.com:Northwind/atlas.git",
    "https://x-access-token:secret@github.com/Northwind/atlas",
    "ssh://git@ssh.github.com:443/Northwind/atlas.git",
  ] {
    let repository = parse_patronus_repository(url).expect(url);
    assert_eq!(repository.name, "atlas", "{url}");
    assert_eq!(repository.space, None, "{url}");
  }
  for url in ["https://gitlab.example.com/acme/app.git", "/Users/me/atlas", ""] {
    assert_eq!(parse_patronus_repository(url), None, "{url}");
  }
}

/// Patronus lands a repository on Space, and the github.com repository the committed Space settings name as their
/// mirror, unless the setting names no route of it; another one of github.com only where the setting names Patronus;
/// none elsewhere. The Space settings are read only for a github.com `origin` without the setting of Patronus
#[test]
fn patronus_lands_space_and_its_github_mirror_and_github_only_by_the_setting() {
  let mirror = || Ok(Some(GitHubRepository::new("northwind", "Atlas")));
  let unread = || -> anyhow::Result<Option<GitHubRepository>> { panic!("the Space settings are not read") };
  let url = |repository: Option<crate::patronus::PatronusRepository>| repository.map(|repository| repository.name);
  let github = "git@github.com:Northwind/atlas.git";
  let space = "ssh://git@git.jetbrains.team/proj/atlas.git";
  assert_eq!(patronus_origin_of(space, unread).unwrap(), PatronusOrigin::Patronus);
  assert_eq!(patronus_origin_of(github, mirror).unwrap(), PatronusOrigin::Patronus);
  assert_eq!(patronus_origin_of(github, || Ok(None)).unwrap(), PatronusOrigin::GitHub);
  assert_eq!(
    patronus_origin_of(github, || Ok(Some(GitHubRepository::new("Northwind", "community")))).unwrap(),
    PatronusOrigin::GitHub
  );
  assert_eq!(patronus_origin_of("https://gitlab.example.com/acme/app.git", unread).unwrap(), PatronusOrigin::Other);

  let on_github = Some("atlas".to_string());
  assert_eq!(url(patronus_repository_of(space, None, unread).unwrap()), Some("atlas".to_string()));
  assert_eq!(url(patronus_repository_of(github, None, mirror).unwrap()), on_github);
  assert_eq!(url(patronus_repository_of(github, Some(LandingSetting::PullRequest), mirror).unwrap()), on_github);
  assert_eq!(url(patronus_repository_of(github, None, || Ok(None)).unwrap()), None);
  assert_eq!(url(patronus_repository_of(github, Some(LandingSetting::Patronus), unread).unwrap()), on_github);
  assert_eq!(
    url(patronus_repository_of("https://gitlab.example.com/acme/app.git", Some(LandingSetting::Patronus), unread).unwrap()),
    None
  );
}

/// The repository Patronus lands of `origin`: one push URL for Space, then for github.com the config and the Space
/// settings, which only the setting of Patronus spares
#[test]
fn finds_the_repository_patronus_lands_of_origin() {
  let repo = TestRepo::new();
  repo.create_commit("Initial commit", "README.md", "# Test");
  let find = || {
    let git = GitCommandExecutor::new().with_process_stats("test");
    let found = find_patronus_repository(&git, repo.path_str()).unwrap().map(|repository| repository.name);
    (found, git.process_stats().unwrap().total())
  };
  assert_eq!(find(), (None, 1));
  repo.git(&["remote", "add", "origin", "ssh://git@git.jetbrains.team/proj/atlas.git"]);
  assert_eq!(find(), (Some("atlas".to_string()), 1));
  repo.git(&["remote", "set-url", "origin", "git@github.com:Northwind/atlas.git"]);
  assert_eq!(find(), (None, 3));
  repo.create_commit("Settings", ".space/repository-settings.json", r#"{"mirror":{"url":"git@github.com:Northwind/atlas.git"}}"#);
  assert_eq!(find(), (Some("atlas".to_string()), 3));
  repo.git(&["config", "branchdeck.landing", "pull-request"]);
  assert_eq!(find(), (Some("atlas".to_string()), 3));
  repo.git(&["config", "branchdeck.landing", "patronus"]);
  repo.git(&["rm", "-q", ".space/repository-settings.json"]);
  repo.git(&["commit", "-q", "-m", "No Space"]);
  assert_eq!(find(), (Some("atlas".to_string()), 2));
  repo.git(&["remote", "set-url", "origin", "https://gitlab.example.com/acme/app.git"]);
  assert_eq!(find(), (None, 1));
}

fn upstream(remote: &str, branch: &str) -> BaselineUpstream {
  BaselineUpstream {
    remote: remote.to_string(),
    remote_ref: format!("refs/heads/{branch}"),
    tracking_ref: format!("refs/remotes/{remote}/{branch}"),
    name: format!("{remote}/{branch}"),
  }
}

#[test]
fn the_target_is_the_branch_of_origin_or_of_the_github_repository_of_the_branches() {
  let github = GitHubRepository::new("Northwind", "atlas");
  let master = Some("master".to_string());
  // origin, wherever it is
  let origin = upstream("origin", "master");
  assert_eq!(target_branch_of(Some(&origin), Some("ssh://git@git.jetbrains.team/proj/atlas.git"), Some(&github)), master);
  assert_eq!(target_branch_of(Some(&origin), None, None), master);
  // the remote that fetches from the GitHub repository of the branches, which GitHub names in any case
  let on_github = upstream("github", "master");
  for url in ["https://github.com/Northwind/atlas", "git@github.com:northwind/Atlas.git"] {
    assert_eq!(target_branch_of(Some(&on_github), Some(url), Some(&github)), master, "{url}");
  }
  // a fork, a remote of GitHub while no repository of the branches is known, a local baseline
  assert_eq!(
    target_branch_of(Some(&upstream("fork", "master")), Some("https://github.com/someone/atlas"), Some(&github)),
    None
  );
  assert_eq!(target_branch_of(Some(&on_github), Some("https://github.com/Northwind/atlas"), None), None);
  assert_eq!(target_branch_of(None, None, Some(&github)), None);
}

#[test]
fn an_action_reads_the_target_with_the_urls_of_the_remotes() {
  let upstream = TestRepo::new();
  upstream.create_commit("Initial", "file.txt", "content");
  let clone = TestRepo::new_empty();
  clone.clone_from(upstream.path()).unwrap();
  let path = clone.path().to_str().unwrap();
  let git = clone.git_executor();
  let default_branch = git.execute_command(&["rev-parse", "--abbrev-ref", "HEAD"], path).unwrap();
  let github = GitHubRepository::new("owner", "repository");
  clone.add_remote("github", "https://github.com/owner/repository").unwrap();
  clone.add_remote("fork", "https://github.com/someone/repository").unwrap();

  assert_eq!(required_target_branch(git, path, &format!("origin/{default_branch}"), None).unwrap(), default_branch);
  assert_eq!(
    required_target_branch(git, path, &format!("github/{default_branch}"), Some(&github)).unwrap(),
    default_branch
  );
  for baseline in [default_branch.clone(), format!("fork/{default_branch}")] {
    let refused = required_target_branch(git, path, &baseline, Some(&github)).unwrap_err();
    assert_eq!(refused.to_string(), no_target_message(&baseline, Some(&github)));
  }
  assert_eq!(
    no_target_message("fork/master", Some(&github)),
    "The baseline fork/master is not a branch of origin or of owner/repository: a robot pushes into a branch of origin, and a pull request goes into it"
  );
}
