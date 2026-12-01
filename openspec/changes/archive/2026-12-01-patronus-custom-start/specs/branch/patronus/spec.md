## MODIFIED Requirements

### Requirement: Reading robots: The repository is the one origin pushes to, on Space or on GitHub

The repository MUST be the one `origin` pushes to (`git remote get-url --push origin`), on `git.jetbrains.team` or
on `github.com`. Every request of Patronus MUST name it (`repository`) by its alias, the name of the repository
(`ultimate`).

#### Scenario: SSH, scp-like and HTTPS URLs of Space
- **WHEN** the push URL of `origin` is an SSH, scp-like or HTTPS URL of `git.jetbrains.team/<project>/<repository>`
- **THEN** it names the Space repository of the robots
  [@test] crates/sync-core/src/patronus_test.rs (`parses_space_remote_urls`)

#### Scenario: One alias of the repository on Space or on GitHub
- **WHEN** the push URL of `origin` is any form of a URL of Space or of github.com
- **THEN** the requests name the repository by its alias, the name of the repository
  [@test] crates/sync-core/src/patronus_test.rs (`names_a_repository_of_space_or_github_by_its_alias`)
  [@test] crates/patronus/src/actions_test.rs (`the_profiles_are_asked_by_the_alias_of_the_repository`)
  [@test] crates/patronus/src/review_test.rs (`no_merge_request_is_looked_up_when_no_approval_is_needed`)

### Requirement: Starting a Safe Push or a Dry Run: `POST /robots` starts the robot on the pushed branch

Then `POST /robots` MUST start the robot on the pushed virtual branch as a client of Patronus (`CUSTOM`, the source
branch `refs/heads/{prefix}/virtual/{name}`, kept: delete policy `NEVER`), so a restart takes the newest commit of the
branch. The robot MUST be named as the web UI names its own, by the source branch without `refs/heads/`
(`robotName`). The robot MUST go into the session at once and be polled.

#### Scenario: The request of a start
- **WHEN** the robot is started
- **THEN** the request names the robot by its branch (`robotName`), the profile chosen (`mergeProfileId`, null for the
  default checks), the mode (`REBASE_AUTOSQUASH`, `DRY_RUN`) and the Space merge request whose approvals count
  (`spaceReview`)
  [@test] crates/patronus/src/actions_test.rs (`starts_a_robot_on_the_pushed_branch_and_keeps_the_branch`)
  [@test] tests/e2e/patronus/patronus-actions.spec.ts (`should start a Safe Push from the branch menu, pushing the branch first`, `should start a Safe Push with the profile chosen in the popover of S and of Safe Push With Profile…`)
  [@test] tests/e2e/patronus/patronus-actions.spec.ts (`should not check the review of a dry run`, `should name the approvals a Safe Push needs on Space, and start with the merge request found open`)
  [@test] crates/test-server/src/remote_fixtures_test.rs (`a_start_restart_and_cancel_run_the_real_service_against_the_fake`)
