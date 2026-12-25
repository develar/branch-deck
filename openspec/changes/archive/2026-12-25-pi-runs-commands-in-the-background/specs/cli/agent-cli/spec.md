## ADDED Requirements

### Requirement: `brd robot`: `--wait` answers when the robot has ended or can only fail

`--wait` MUST read the robot that `brd robot` finds once a minute and answer when it has ended or is `failing` (Patronus
says it will fail), and at once without a robot. A robot started meanwhile MUST NOT take its place. A read that may be
retried MUST end the wait only after ten of them in a row. `--full` MUST read the failed builds once, at the end.

#### Scenario: The robot ends
- **GIVEN** a running robot, and a newer one of the branch started meanwhile
- **WHEN** the first one ends
- **THEN** `brd robot <branch> --wait` prints the first one
  [@test] crates/bd-remote/src/robot_test.rs (`a_wait_answers_at_the_end_of_the_robot_it_found`)

#### Scenario: A required check failed for good
- **WHEN** Patronus says that the running robot will fail, or the branch has no robot
- **THEN** the wait ends at once, `robot.failing` and `failure` in the first case, `robot: null` in the second
  [@test] crates/bd-remote/src/robot_test.rs (`a_wait_ends_at_the_first_failed_check_and_without_a_robot_at_once`)

### Requirement: `brd safe-push`: `next` waits for the robot it started

With a started `robot`, `next` MUST be the `brd robot <branch> --wait` of it, with `--whole-stack` as the start.

#### Scenario: A start
- **WHEN** `brd safe-push <branch>` started a robot
- **THEN** `next` is the command that waits for its end
  [@test] crates/bd-remote/src/safe_push_test.rs (`missing_approvals_refuse_the_safe_push_unless_told_to_start_anyway`)

### Requirement: `brd install`: It writes the Pi extension

`brd install` MUST write the [Pi extension](../pi-extension/spec.md) into `extensions/branch-deck/` of `~/.pi/agent` and
of `~/.junie-pi/agent`, each only when that directory exists, and `--uninstall` MUST remove it (`pi_extensions`). A copy
with local edits MUST stay and be named in `pi_extension_errors`, while the rest is installed or removed.

#### Scenario: A Pi with an agent directory
- **GIVEN** `~/.junie-pi/agent` and no `~/.pi`
- **WHEN** `brd install` runs, then `brd install --uninstall`
- **THEN** the first writes `index.ts` with its marker for junie-pi alone, and the second removes both
- **AND** an `index.ts` with local edits stays, and `pi_extension_errors` says so
  [@test] crates/bd-cli/src/install_test.rs (`a_pi_with_an_agent_directory_gets_the_extension_and_keeps_local_edits`)
