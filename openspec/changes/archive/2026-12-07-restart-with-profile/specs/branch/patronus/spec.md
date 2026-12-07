## ADDED Requirements

### Requirement: Starting a Safe Push or a Dry Run: Another profile restarts the Safe Push running on the last commit

A Safe Push with a profile the user chose, other than the one its own Safe Push runs with on the last commit, MUST
replace that robot, as a restart with the profile: the plan cancels it first (`CancelsRobot`), then starts through the
API. "Safe Push With Profile…" MUST stay offered while that robot runs ("Restarts the running Safe Push with another
merge profile: cancels it first"). Anything else is refused by the robot.

#### Scenario: Another profile chosen while the Safe Push runs on the commit
- **GIVEN** the Safe Push of JIRA-456 runs on the commit it is at
- **WHEN** the user opens "Safe Push With Profile…" and chooses Broad Change
- **THEN** the popover says it cancels the running Safe Push, and its start cancels it, then starts with Broad Change
  [@test] tests/e2e/patronus/patronus-actions.spec.ts (`should restart the Safe Push running on the commit with the profile chosen in Safe Push With Profile…, canceling it first`)
  [@test] crates/domain-policy/src/actions_test.rs (`safe_push_with_profile_replaces_the_safe_push_running_on_the_commit`)

#### Scenario: What it never replaces
- **WHEN** the profile is the one the robot runs with, the default, a Dry Run, or the robot is a Dry Run's or cancels
- **THEN** the start is refused by the robot
  [@test] crates/domain-policy/src/land_test.rs (`a_profile_the_user_chose_replaces_the_safe_push_running_on_the_commit`)

## MODIFIED Requirements

### Requirement: Starting a Safe Push or a Dry Run: No start while a robot runs on the last commit

A start MUST NOT be possible while a robot runs on the commit the branch is at, nor on the remote branch with the same
commits only rebuilt on a newer baseline (`domain_policy::land::on_last_commit`): a start would test and land them
again; [another profile](#starting-a-safe-push-or-a-dry-run-another-profile-restarts-the-safe-push-running-on-the-last-commit)
replaces it. A robot that cancels still runs until Patronus stopped its checks: the refusal MUST say it still cancels.

#### Scenario: A robot runs on the commit the branch is at
- **WHEN** a robot runs on the commit the branch is at
- **THEN** a start is not possible: Patronus would refuse it: "A Safe Push of the last commit is running"
  [@test] crates/domain-policy/src/land_test.rs (`a_robot_on_the_last_commit_is_one_that_runs_on_the_branch_as_it_is`)
  [@test] crates/repository-model/src/patronus_view_test.rs (`a_finished_robot_on_the_last_commit_blocks_no_start_a_canceling_one_still_does`, `the_tip_of_a_branch_the_sync_did_not_build_is_no_build_of_its_commits`)

#### Scenario: A robot runs on the remote branch rebuilt since on a newer baseline
- **WHEN** a robot runs on the remote branch that has the same commits by content, only rebuilt since on a newer
  baseline
- **THEN** a start is not possible, in the same words
  [@test] crates/domain-policy/src/land_test.rs (`a_robot_on_the_last_commit_is_one_that_runs_on_the_branch_as_it_is`)
  [@test] crates/repository-model/src/patronus_view_test.rs (`a_robot_on_an_up_to_date_remote_branch_took_the_branch_as_it_is`)

#### Scenario: The robot on the commit the branch is at cancels
- **WHEN** the robot on the commit the branch is at cancels
- **THEN** a start is not possible: "A Safe Push of the last commit is still canceling"
  [@test] crates/repository-model/src/patronus_view_test.rs (`a_finished_robot_on_the_last_commit_blocks_no_start_a_canceling_one_still_does`)
  [@test] src/presenters/reasons.test.ts (`words every reason of the catalog Rust writes as the page says it`)
