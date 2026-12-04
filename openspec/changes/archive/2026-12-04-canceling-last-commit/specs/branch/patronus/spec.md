## MODIFIED Requirements

### Requirement: Starting a Safe Push or a Dry Run: No start while a robot runs on the last commit

A start MUST NOT be possible while a robot runs on the commit the branch is at, nor while it runs on the remote branch
that has the same commits by content, only rebuilt since on a newer baseline (`domain_policy::land::on_last_commit`,
the remote branch up to date by content): a start would test and land them again. A robot that cancels still runs
until Patronus stopped its checks: the refusal MUST say it still cancels.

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
