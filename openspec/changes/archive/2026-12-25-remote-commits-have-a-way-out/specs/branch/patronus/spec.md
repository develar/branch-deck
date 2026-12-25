## ADDED Requirements

### Requirement: Restart and cancel: A restart whose push drops remote commits shows them

A restart that pushes first over commits of the remote branch the subject lacks MUST push nothing and open the dialog
that lists them, with "Replace and Restart": the push over the head it lists (`RestartRobot.over_remote`), then the
restart. Over another head it MUST be refused again.

#### Scenario: Replace and Restart
- **WHEN** the restart of the robot of the whole stack would drop a commit of its remote branch
- **THEN** the dialog lists the commit, and "Replace and Restart" pushes the stack branch and restarts the robot
  [@test] tests/e2e/stack-island/stack-remote-commits.spec.ts (`should show the remote commits when the restart of the robot of the whole stack would drop them, and replace and restart from there`)
  [@test] crates/operations/src/robot_test.rs (`a_restart_restarts_alone_while_the_remote_has_the_branch_and_pushes_first_a_branch_that_changed`)

## MODIFIED Requirements

### Requirement: Starting a Safe Push or a Dry Run: What Patronus would refuse or fail is a refusal

What Patronus would refuse or fail MUST be a refusal with the reason: a target Patronus does not push into, a draft,
missing approvals (also for a repository only on Space whose merge request misses them), a hold of the push, a
push that would drop commits of the remote branch the branch lacks.

#### Scenario: The refusals of a start
- **WHEN** Patronus would refuse or fail the start
- **THEN** it is refused with the reason: "Patronus does not push into master", "#7 is a draft: Patronus merges it once
  it is ready for review", "Patronus checks the approvals when the robot starts and fails without them", "The remote
  branch of auth has a commit that auth lacks: a push drops it"
  [@test] crates/domain-policy/src/land_test.rs (`the_table_refuses_first_then_the_target_then_a_push_that_drops_remote_commits_unless_allowed`, `missing_approvals_refuse_unless_skipped_and_approvals_judged_at_the_start_confirm`, `the_pull_request_decides_the_route_a_draft_refuses_and_another_base_refuses_only_counted_approvals`)
  [@test] src/presenters/land.test.ts (`refuses with the words of the first blocker, offering the push or the object it names: an unprotected target, a draft, missing approvals, a push that dismisses the counted ones`)

### Requirement: Starting a Safe Push or a Dry Run: The push of a start never drops remote commits

The push MUST be the push core of every push (`operations::push::send`): the commits and the leases frozen under the
lock, the network push after it, once more over a remote that moved without commits the branch lacks. It MUST NOT drop
someone's remote commits for the user: the popover lists them, with "Replace and Safe Push".

#### Scenario: The remote branch has commits the branch lacks
- **WHEN** a branch, or an ancestor it pushes, has a remote branch with commits the branch lacks
- **THEN** the start is refused before the push: "The remote branch of auth has 2 commits that auth lacks: a push drops
  them"
  [@test] src/presenters/land.test.ts (`offers the replace of the remote commits its push drops when nothing else refuses it, each remote branch named, and says first what a replace would not lift`)

#### Scenario: Replace and Safe Push
- **GIVEN** nothing but the remote commits refuses the start (beside a refusal of the landing gate the button is "Replace
  and Start Anyway")
- **WHEN** the user chooses "Replace and Safe Push"
- **THEN** the push replaces the remote head whose commits it listed (`Land.over_remotes`), and the robot starts
  [@test] tests/e2e/stack-island/stack-remote-commits.spec.ts (`should list the commits nobody else has in the popover of the Safe Push, and replace them only over the head it showed`)

#### Scenario: The remote branch moved after the popover showed it
- **WHEN** the remote branch has another head than the one the popover showed
- **THEN** the start is refused as before the choice
  [@test] crates/domain-policy/src/land_test.rs (`the_table_refuses_first_then_the_target_then_a_push_that_drops_remote_commits_unless_allowed`)
