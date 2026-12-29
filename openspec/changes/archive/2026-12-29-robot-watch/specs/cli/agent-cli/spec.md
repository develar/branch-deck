## MODIFIED Requirements

### Requirement: `brd robot`: `--wait` answers when the robot has ended or can only fail

`--wait` MUST wait for the robot that `brd robot` finds as [Robot Watch](../robot-watch/spec.md) says, and answer once
something happened to it that has to be acted on, at the latest at its end, and at once without a robot. The answer MUST
be the one of `brd robot` with what happened: `events`, `silent`, `message`, and, while the robot runs, `after` and
`next`. A robot started meanwhile MUST NOT take its place. `--full` MUST read the failed builds once, at the end of the
wait.

#### Scenario: The robot ends
- **GIVEN** a running robot, and a newer one of the branch started meanwhile
- **WHEN** the first one ends
- **THEN** `brd robot <branch> --wait` prints the first one
  [@test] crates/bd-remote/src/robot_test.rs (`a_wait_answers_at_the_end_of_the_robot_it_found`)

#### Scenario: A required check failed for good
- **WHEN** Patronus says that the running robot will fail, or the branch has no robot
- **THEN** the wait ends at once, `robot.failing` and `failure` in the first case, `robot: null` in the second
  [@test] crates/bd-remote/src/robot_test.rs (`a_wait_ends_at_the_first_failed_check_and_without_a_robot_at_once`)

## ADDED Requirements

### Requirement: `brd robot`: `--wait` needs no branch for a named robot

With `--robot` and `--wait` the branch MAY be left out. The wait MUST then be for any robot, in any directory, and answer
with `robot` and what happened. `--robot` MUST take the id of a robot or the URL of its page.

#### Scenario: A robot without a branch
- **WHEN** `brd robot --robot <id or URL> --wait` runs outside every repository
- **THEN** it waits for that robot
- **AND** without `--wait`, or for what is no robot, it fails with `invalid_arguments`
  [@test] crates/bd-remote/src/robot_test.rs (`a_wait_needs_no_branch_for_a_robot_by_id_or_url`)
