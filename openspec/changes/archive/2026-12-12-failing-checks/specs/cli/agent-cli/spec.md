## ADDED Requirements

### Requirement: `brd status`: A running robot of a branch or whole stack names its failing checks

On Space, with the Safe Push CLI logged in, each branch and whole stack whose robot runs (not one that cancels) MUST
show `failing_checks`, the failing checks of that robot ([Patronus](../../branch/patronus/spec.md#failing)), `[]`
when none, also with `--brief`; it MUST be omitted without a running robot or when its checks can't be read.

#### Scenario: A running Safe Push whose check failed every attempt so far
- **GIVEN** Space, with the Safe Push CLI logged in
- **WHEN** the running Safe Push of a branch has a check that failed in each of its 2 attempts so far
- **THEN** the branch shows `failing_checks`: the `name`, `failed_attempts` 2, `attempt_limit`, `retrying`, the `url`
  of the build, the first `failed_tests` with `failed_test_count`, and the `failed_builds` with `failed_build_count`
- **AND** `--brief` shows the same `failing_checks`
  [@test] crates/bd-remote/src/landed_test.rs (`status_names_the_failing_checks_of_a_running_safe_push`)

#### Scenario: A running robot without a failing check
- **WHEN** no check of the running robot failed every attempt so far
- **THEN** `failing_checks` is `[]`
  [@test] crates/bd-remote/src/landed_test.rs (`status_names_the_failing_checks_of_a_running_safe_push`)

### Requirement: `brd status`: The checks of a running robot are kept a minute, the failures of an attempt for good

The checks of a running robot MUST be kept in the object cache for a minute (the poll interval of the app), the
failures of a failed attempt for good, by its id: a status asks Patronus for the checks of a robot at most once a
minute and for the failures of an attempt once.

#### Scenario: Two statuses within a minute
- **WHEN** `brd status` runs again within a minute
- **THEN** it asks Patronus for no check
- **AND** after the minute it asks the checks again, but not the failures of an attempt it read
  [@test] crates/bd-remote/src/robot_list_test.rs (`the_failing_checks_are_kept_a_minute_and_the_failures_of_an_attempt_for_good`)

## MODIFIED Requirements

### Requirement: `brd status`: `--brief` prints the short status

`--brief` MUST print per branch only the name, the commit count, the issue key when it is not the name, and the newest
subject, the parent, `blocked_by`, `pr_base_changed`, the problems, `failing_checks`, the forest and the `stacks`, then
the unassigned commits; it MUST NOT go with `--branch` or `--stats`.

#### Scenario: A brief status
- **WHEN** `brd status --brief` runs
- **THEN** it prints the short fields of each branch, the forest and the `stacks` with their state, then the
  unassigned commits
  [@test] crates/bd-remote/src/status_test.rs (`brief_status`, `brief_status_keeps_the_stack_state`)

#### Scenario: Brief with a filter or stats
- **WHEN** `--brief` is given with `--branch` or `--stats`
- **THEN** the command is refused
