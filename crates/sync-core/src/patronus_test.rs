use crate::baseline::BaselineUpstream;
use crate::github_repository::GitHubRepository;
use crate::patronus::{
  PatronusOrigin, SpaceRepository, attribute_paths_by_ownership, find_patronus_repository, needs_ownership_paths, no_target_message, parse_patronus_repository,
  parse_space_repository, patronus_origin_of, patronus_repository_of, required_target_branch, target_branch_of,
};
use domain_types::landing_route::LandingSetting;
use domain_types::patronus::{PatronusReviewRequirement, PatronusReviewerGroup, ReviewPathsSource};
use git_executor::git_command_executor::GitCommandExecutor;
use git_ops::ownership::OwnershipRules;
use test_utils::git_test_utils::TestRepo;

#[test]
fn parses_space_remote_urls() {
  let ultimate = Some(SpaceRepository {
    project_key: "ij".to_string(),
    name: "ultimate".to_string(),
  });
  for url in [
    "ssh://git@git.jetbrains.team/ij/ultimate.git",
    "git@git.jetbrains.team:ij/ultimate.git",
    "https://git.jetbrains.team/ij/ultimate.git",
    "https://user:token@git.jetbrains.team/ij/ultimate",
    "ssh://git@Git.JetBrains.Team:22/ij/ultimate.git\n",
  ] {
    assert_eq!(parse_space_repository(url), ultimate, "{url}");
  }
}

#[test]
fn rejects_remote_urls_outside_space() {
  for url in [
    "git@github.com:JetBrains/intellij-community.git",
    "https://jetbrains.team/p/ij/repositories/ultimate",
    "ssh://git@git.jetbrains.team/ultimate.git",
    "/Users/me/ultimate",
    "",
  ] {
    assert_eq!(parse_space_repository(url), None, "{url}");
  }
}

/// Patronus finds a repository by its URL on Space and on GitHub: one form of it, whatever the remote writes, and none
/// for another host or a local path
#[test]
fn names_a_repository_of_space_or_github_by_its_url() {
  for url in [
    "ssh://git@git.jetbrains.team/ij/ultimate.git",
    "git@git.jetbrains.team:ij/ultimate",
    "https://user:token@Git.JetBrains.Team/ij/ultimate.git",
  ] {
    let repository = parse_patronus_repository(url).expect(url);
    assert_eq!(repository.url, "https://git.jetbrains.team/ij/ultimate.git", "{url}");
    assert_eq!(repository.space.map(|space| space.name).as_deref(), Some("ultimate"), "{url}");
  }
  for url in [
    "git@github.com:JetBrains/ultimate.git",
    "https://x-access-token:secret@github.com/JetBrains/ultimate",
    "ssh://git@ssh.github.com:443/JetBrains/ultimate.git",
  ] {
    let repository = parse_patronus_repository(url).expect(url);
    assert_eq!(repository.url, "https://github.com/JetBrains/ultimate.git", "{url}");
    assert_eq!(repository.space, None, "{url}");
  }
  for url in ["https://gitlab.example.com/acme/app.git", "/Users/me/ultimate", ""] {
    assert_eq!(parse_patronus_repository(url), None, "{url}");
  }
}

/// Patronus lands a repository on Space, and the github.com repository the committed Space settings name as their
/// mirror, unless the setting names no route of it; another one of github.com only where the setting names Patronus;
/// none elsewhere. The Space settings are read only for a github.com `origin` without the setting of Patronus
#[test]
fn patronus_lands_space_and_its_github_mirror_and_github_only_by_the_setting() {
  let mirror = || Ok(Some(GitHubRepository::new("jetbrains", "Ultimate")));
  let unread = || -> anyhow::Result<Option<GitHubRepository>> { panic!("the Space settings are not read") };
  let url = |repository: Option<crate::patronus::PatronusRepository>| repository.map(|repository| repository.url);
  let github = "git@github.com:JetBrains/ultimate.git";
  let space = "ssh://git@git.jetbrains.team/ij/ultimate.git";
  assert_eq!(patronus_origin_of(space, unread).unwrap(), PatronusOrigin::Patronus);
  assert_eq!(patronus_origin_of(github, mirror).unwrap(), PatronusOrigin::Patronus);
  assert_eq!(patronus_origin_of(github, || Ok(None)).unwrap(), PatronusOrigin::GitHub);
  assert_eq!(
    patronus_origin_of(github, || Ok(Some(GitHubRepository::new("JetBrains", "intellij-community")))).unwrap(),
    PatronusOrigin::GitHub
  );
  assert_eq!(patronus_origin_of("https://gitlab.example.com/acme/app.git", unread).unwrap(), PatronusOrigin::Other);

  let on_github = Some("https://github.com/JetBrains/ultimate.git".to_string());
  assert_eq!(
    url(patronus_repository_of(space, None, unread).unwrap()),
    Some("https://git.jetbrains.team/ij/ultimate.git".to_string())
  );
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
    let found = find_patronus_repository(&git, repo.path_str()).unwrap().map(|repository| repository.url);
    (found, git.process_stats().unwrap().total())
  };
  assert_eq!(find(), (None, 1));
  repo.git(&["remote", "add", "origin", "ssh://git@git.jetbrains.team/ij/ultimate.git"]);
  assert_eq!(find(), (Some("https://git.jetbrains.team/ij/ultimate.git".to_string()), 1));
  repo.git(&["remote", "set-url", "origin", "git@github.com:JetBrains/ultimate.git"]);
  assert_eq!(find(), (None, 3));
  repo.create_commit(
    "Settings",
    ".space/repository-settings.json",
    r#"{"mirror":{"url":"git@github.com:JetBrains/ultimate.git"}}"#,
  );
  assert_eq!(find(), (Some("https://github.com/JetBrains/ultimate.git".to_string()), 3));
  repo.git(&["config", "branchdeck.landing", "pull-request"]);
  assert_eq!(find(), (Some("https://github.com/JetBrains/ultimate.git".to_string()), 3));
  repo.git(&["config", "branchdeck.landing", "patronus"]);
  repo.git(&["rm", "-q", ".space/repository-settings.json"]);
  repo.git(&["commit", "-q", "-m", "No Space"]);
  assert_eq!(find(), (Some("https://github.com/JetBrains/ultimate.git".to_string()), 2));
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
  let github = GitHubRepository::new("JetBrains", "ultimate");
  let master = Some("master".to_string());
  // origin, wherever it is
  let origin = upstream("origin", "master");
  assert_eq!(target_branch_of(Some(&origin), Some("ssh://git@git.jetbrains.team/ij/ultimate.git"), Some(&github)), master);
  assert_eq!(target_branch_of(Some(&origin), None, None), master);
  // the remote that fetches from the GitHub repository of the branches, which GitHub names in any case
  let on_github = upstream("github", "master");
  for url in ["https://github.com/JetBrains/ultimate", "git@github.com:jetbrains/Ultimate.git"] {
    assert_eq!(target_branch_of(Some(&on_github), Some(url), Some(&github)), master, "{url}");
  }
  // a fork, a remote of GitHub while no repository of the branches is known, a local baseline
  assert_eq!(
    target_branch_of(Some(&upstream("fork", "master")), Some("https://github.com/someone/ultimate"), Some(&github)),
    None
  );
  assert_eq!(target_branch_of(Some(&on_github), Some("https://github.com/JetBrains/ultimate"), None), None);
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

fn group(name: &str, paths: &[&str], paths_source: ReviewPathsSource) -> PatronusReviewerGroup {
  PatronusReviewerGroup {
    name: name.to_string(),
    reviewers: Vec::new(),
    paths: paths.iter().map(ToString::to_string).collect(),
    branch_wide: false,
    paths_source,
    required_approvals: None,
    collected_approvals: None,
    approved: None,
    self_approval_allowed: None,
  }
}

#[test]
fn the_ownership_files_give_the_paths_to_the_groups_patronus_sent_without_them() {
  let rules = OwnershipRules::from_files([
    ("OWNERSHIP", "owner 'Monorepo'\n"),
    ("plugins/air/OWNERSHIP", "owner 'Air Plugin'\n"),
    ("build/OWNERSHIP", "owner 'IJ Build Scripts Maintainers'\n"),
  ]);
  let paths = ["build/a.kts", "plugins/air/A.kt", "plugins/air/B.kt", "README.md"].map(str::to_string);
  let mut requirement = PatronusReviewRequirement {
    required: true,
    merge_request: None,
    groups: vec![
      group(" air plugin", &[], ReviewPathsSource::Unknown),
      group("IJ Build Scripts Maintainers", &["build/a.kts"], ReviewPathsSource::Patronus),
      group("Kotlin Build Tools & Kotlin IntelliJ Plugin", &[], ReviewPathsSource::Unknown),
    ],
    skipped: false,
  };
  assert!(needs_ownership_paths(&requirement));
  attribute_paths_by_ownership(&mut requirement, &rules, &paths);
  assert_eq!(
    requirement.groups,
    vec![
      group(" air plugin", &["plugins/air/A.kt", "plugins/air/B.kt"], ReviewPathsSource::Ownership),
      group("IJ Build Scripts Maintainers", &["build/a.kts"], ReviewPathsSource::Patronus),
      // a reviewer group of another owner: only Patronus knows its paths
      group("Kotlin Build Tools & Kotlin IntelliJ Plugin", &[], ReviewPathsSource::Unknown),
    ]
  );
}
