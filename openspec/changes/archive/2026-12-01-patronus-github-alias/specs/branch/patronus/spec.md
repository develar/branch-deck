## MODIFIED Requirements

### Requirement: Reading robots: The repository is the one origin pushes to, on Space or on GitHub

The repository MUST be the one `origin` pushes to (`git remote get-url --push origin`), on `git.jetbrains.team` or
on `github.com`. Every request of Patronus MUST name it (`repository`) by its alias, the name of the repository
(`ultimate`): the start of a robot (`ROBOT_WEB_UI`) finds no repository by its URL.

#### Scenario: SSH, scp-like and HTTPS URLs of Space
- **WHEN** the push URL of `origin` is an SSH, scp-like or HTTPS URL of `git.jetbrains.team/<project>/<repository>`
- **THEN** it names the Space repository of the robots
  [@test] crates/sync-core/src/patronus_test.rs (`parses_space_remote_urls`)

#### Scenario: The alias of a repository on Space, the URL of one on GitHub
- **WHEN** the push URL of `origin` is any form of a URL of Space or of github.com
- **THEN** the requests name the repository by its alias, the name of the repository
  [@test] crates/sync-core/src/patronus_test.rs (`names_a_repository_of_space_or_github_by_its_alias`)
  [@test] crates/patronus/src/actions_test.rs (`the_profiles_are_asked_by_the_alias_of_the_repository`)
  [@test] crates/patronus/src/review_test.rs (`no_merge_request_is_looked_up_when_no_approval_is_needed`)
