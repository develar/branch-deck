## MODIFIED Requirements

### Requirement: Reading robots: The repository is the one origin pushes to, on Space or on GitHub

The repository MUST be the one `origin` pushes to (`git remote get-url --push origin`): SSH, scp-like and HTTPS URLs
of `git.jetbrains.team/<project>/<repository>` and of `github.com/<owner>/<repository>`. Every request of Patronus
MUST name it by its URL, `https://<host>/<owner>/<repository>.git` without the user, the credentials and the port
(`repository`), never by the coordinates of Space: the start, the profiles, the robots and the pre-check.

#### Scenario: SSH, scp-like and HTTPS URLs of Space
- **WHEN** the push URL of `origin` is an SSH, scp-like or HTTPS URL of `git.jetbrains.team/<project>/<repository>`
- **THEN** it names the Space repository of the robots
  [@test] crates/sync-core/src/patronus_test.rs (`parses_space_remote_urls`)

#### Scenario: One URL of the repository on Space or on GitHub
- **WHEN** the push URL of `origin` is any form of a URL of Space or of github.com
- **THEN** the requests name the repository by one URL of it
  [@test] crates/sync-core/src/patronus_test.rs (`names_a_repository_of_space_or_github_by_its_url`)
  [@test] crates/patronus/src/actions_test.rs (`the_profiles_are_asked_by_the_url_of_the_repository`)
  [@test] crates/patronus/src/review_test.rs (`no_merge_request_is_looked_up_when_no_approval_is_needed`)

### Requirement: Reading robots: Another host is off Patronus, without a request

Another host, a local path, no `origin`, or a github.com repository that neither the committed Space settings name as
their mirror nor `branchdeck.landing` names Patronus for MUST be "off Patronus" without a request; the answer MUST be
cached for 10 minutes, so a poll starts no git process.

#### Scenario: A remote off Patronus
- **WHEN** `origin` is on another host or a local path, or there is no `origin`
- **THEN** the repository is "off Patronus" and no request is sent
  [@test] crates/sync-core/src/patronus_test.rs (`rejects_remote_urls_outside_space`)

#### Scenario: A repository of GitHub that Patronus lands
- **WHEN** `origin` is on github.com
- **THEN** Patronus lands it as the mirror of the committed Space settings, or where `branchdeck.landing` names Patronus
- **AND** another repository of GitHub is "off Patronus"
  [@test] crates/sync-core/src/patronus_test.rs (`finds_the_repository_patronus_lands_of_origin`)

#### Scenario: A poll within the cached answer
- **GIVEN** the answer was read less than 10 minutes ago
- **WHEN** a poll runs
- **THEN** it starts no git process

## ADDED Requirements

### Requirement: Code-owner review: Off Space no Space merge request is looked up

Only an `origin` on Space MUST look up a merge request of Space: a branch of a repository on GitHub has none.

#### Scenario: A repository on GitHub whose branch needs approvals
- **GIVEN** `origin` is on github.com and the pre-check needs approvals
- **WHEN** the review of a branch is asked
- **THEN** no merge request of Space is looked up
  [@test] crates/patronus/src/review_test.rs (`no_merge_request_is_looked_up_off_space`)
