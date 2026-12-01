## MODIFIED Requirements

### Requirement: Reading robots: The repository is the one origin pushes to, on Space or on GitHub

The repository MUST be the one `origin` pushes to (`git remote get-url --push origin`): SSH, scp-like and HTTPS URLs
of `git.jetbrains.team/<project>/<repository>` and of `github.com/<owner>/<repository>`. Every request of Patronus
MUST name it (`repository`): the start, the profiles, the robots and the pre-check. A repository on Space MUST be named
by its alias (`ultimate`): the start of a robot finds a URL of Space `not found`. A repository on github.com MUST be
named by its URL, `https://github.com/<owner>/<repository>.git` without the user, the credentials and the port.

#### Scenario: SSH, scp-like and HTTPS URLs of Space
- **WHEN** the push URL of `origin` is an SSH, scp-like or HTTPS URL of `git.jetbrains.team/<project>/<repository>`
- **THEN** it names the Space repository of the robots
  [@test] crates/sync-core/src/patronus_test.rs (`parses_space_remote_urls`)

#### Scenario: One URL of the repository on Space or on GitHub
- **WHEN** the push URL of `origin` is any form of a URL of Space or of github.com
- **THEN** the requests name a repository on Space by its alias and one on GitHub by one URL of it
  [@test] crates/sync-core/src/patronus_test.rs (`names_a_repository_of_space_by_its_alias_and_one_of_github_by_its_url`)
  [@test] crates/patronus/src/actions_test.rs (`the_profiles_are_asked_by_the_url_of_the_repository`)
  [@test] crates/patronus/src/review_test.rs (`no_merge_request_is_looked_up_when_no_approval_is_needed`)
