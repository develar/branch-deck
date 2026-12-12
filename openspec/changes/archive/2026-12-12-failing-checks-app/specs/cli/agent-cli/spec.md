## MODIFIED Requirements

### Requirement: `brd status`: A running robot of a branch or whole stack names its failing checks

On Space, with the Safe Push CLI logged in, each branch and whole stack whose robot runs (not one that cancels), and
a branch a running Safe Push of another subject lands (`lands_with`), MUST show `failing_checks` of that robot
([Patronus](../../branch/patronus/spec.md#failing)), `[]` when none, also with `--brief`; omitted without one.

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

#### Scenario: A Safe Push of a branch built on it lands the branch
- **WHEN** a running Safe Push of login, built on auth, has a failing check
- **THEN** auth, which it lands (`lands_with`), shows the `failing_checks` of that robot
  [@test] crates/bd-remote/src/landed_test.rs (`status_names_the_failing_checks_of_the_safe_push_that_lands_a_branch`)
