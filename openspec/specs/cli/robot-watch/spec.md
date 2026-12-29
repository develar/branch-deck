---
name: Robot Watch
description: Requirements for the wait of brd robot --wait and patronus-watch - it ends at the first failure that the change caused while the Patronus robot still runs, sorts out flaky and foreign failures by the history of each test, and goes on after each event without telling anything twice.
style: plain-1
targets:
  - crates/robot-watch/src/watch.rs
  - crates/robot-watch/src/failed_tests.rs
  - crates/robot-watch/src/failed_builds.rs
  - crates/robot-watch/src/state.rs
  - crates/robot-watch/src/event.rs
  - crates/robot-watch/src/source.rs
  - crates/robot-watch/src/target.rs
  - crates/robot-watch/src/main.rs
  - crates/domain-policy/src/failure_triage.rs
  - crates/patronus/src/teamcity_failures.rs
---

# Robot Watch

Status: Implemented
Date: 2026-12-29

## Purpose

A Safe Push runs for 3 to 5 hours. A test that the change broke often fails in the first hour, but Patronus retries it
for hours. The wait tells the agent of that failure while the robot runs, and stays silent for the tests that are flaky
or broken by others. Code decides it, without a model, so a wait of hours costs nothing.

## Goals

- The agent starts the fix within minutes of the failure.
- It does not wake for what is not its own.
- A silence means that nothing happened, never that the wait broke.

## Non-goals

- A write to TeamCity or Patronus. The agent proposes a new robot, and the user decides.
- The proof that a failure is of the change: the history of a test says how likely it is.

## Requirements

### Requirement: The wait ends at a failure of the change while the robot runs

The wait MUST read the robot, and the failed tests and builds of its checks in TeamCity, once a minute. It MUST end at a
failure that the rule below counts as one of the change, whatever the status of its check. Failures of the next two
minutes MUST come in the same event. The event MUST name the test or the build, why it counts, the first lines of its
error and the URL of its build.

#### Scenario: A test that fails nowhere else
- **WHEN** a test fails in a running check, and in none of its runs on the branches of others
- **THEN** the wait ends within minutes with that test, while the robot runs
  [@test] crates/robot-watch/src/watch_test.rs (`a_test_that_fails_nowhere_else_ends_the_wait_while_the_robot_runs`)

#### Scenario: Many tests at once
- **WHEN** one change breaks 45 tests within a minute
- **THEN** one event has all of them, and its message has at most 20 lines
  [@test] crates/robot-watch/src/watch_test.rs (`many_failures_come_as_one_short_message`)

### Requirement: A failure that others have too waits for the retry

A failed test MUST wake at once when it failed on no other branch. The event MUST say that it is not checked when it has
under 5 runs there or its history has no answer. A test that failed in master or on another
branch, and one whose error is of the machine, the network or the time, MUST wake only once the retry of Patronus fails
too, and never while it fails elsewhere and its last run in master failed. A test that passed in a newer build of the
robot MUST stay silent.

#### Scenario: The table of the rule
- **WHEN** a test fails with a history, an error and a retry
- **THEN** it wakes or stays silent as the table says
  [@test] crates/domain-policy/src/failure_triage_test.rs (`a_failed_test_wakes_when_only_this_branch_can_have_broken_it`)
- **AND** its error counts by its first lines, not by the output below them
  [@test] crates/domain-policy/src/failure_triage_test.rs (`an_error_of_the_machine_is_told_by_its_first_lines`)

#### Scenario: The retry fails too
- **GIVEN** a test that also failed on another branch, and one whose last run in master failed
- **WHEN** both fail again on the retry
- **THEN** the first one wakes and the second one stays silent
  [@test] crates/robot-watch/src/watch_test.rs (`a_test_that_fails_elsewhere_wakes_only_on_the_retry`)

#### Scenario: A wait that starts after the retry
- **WHEN** the first reading finds a failed test and its retry that passed
- **THEN** the test stays silent
  [@test] crates/robot-watch/src/watch_test.rs (`a_test_that_passed_on_the_retry_before_the_wait_is_not_told`)

#### Scenario: An error of the machine
- **WHEN** a test fails only on a download that timed out
- **THEN** it stays silent, and the event of the end lists it in `silent` with why
  [@test] crates/robot-watch/src/watch_test.rs (`an_error_of_the_machine_stays_silent_until_the_robot_ends`)

#### Scenario: No history
- **WHEN** TeamCity does not give the history of a failed test, or no other branch ran it
- **THEN** it wakes, and the event says that it is not checked
  [@test] crates/robot-watch/src/watch_test.rs (`a_test_without_a_history_wakes_and_says_so`)

### Requirement: The robots of the same owner and the ignored tests do not count

The branches of the robots of the same owner MUST NOT count as others: the second robot of one broken change would else
find its own failure elsewhere. A test that is muted, or that TeamCity or Patronus ignores, MUST NOT be told.

#### Scenario: The second robot of one change
- **WHEN** a test failed only in an earlier robot of the same owner
- **THEN** it counts as a failure of the change
  [@test] crates/domain-policy/src/failure_triage_test.rs (`the_history_leaves_out_the_robots_of_the_owner`)

#### Scenario: A test that Patronus ignores
- **WHEN** an attempt that ended has a failed test that Patronus does not count
- **THEN** it is not told
  [@test] crates/robot-watch/src/watch_test.rs (`a_test_that_patronus_ignores_is_not_told`)

### Requirement: A compilation wakes at once, another problem of a build on the retry

A failed compilation MUST wake at once, unless its configuration does not compile on 10 or more other branches. Another
problem of a build MUST wake once the retry has it too. A failed checkout, a failed build that it needs, and a problem that a failed test
of the build explains MUST NOT wake.

#### Scenario: The table of the problems
- **WHEN** a build fails with a problem
- **THEN** it wakes or stays silent as the table says
  [@test] crates/domain-policy/src/failure_triage_test.rs (`a_failed_build_wakes_for_a_compilation_and_for_a_problem_that_stays`)

#### Scenario: A compilation and an exit code
- **WHEN** a build does not compile, and another one ends with an exit code twice
- **THEN** the first one wakes at once, the second one on the retry
  [@test] crates/robot-watch/src/watch_test.rs (`a_failed_compilation_wakes_and_another_problem_on_the_retry`)

### Requirement: Nothing is told twice, and nothing gets lost

An event of a running robot MUST name in `after` a new file with what was told, and in `next` the command that waits on
from it. A wait from that file MUST NOT tell the same again. A wait from an earlier file MUST tell it again. A told
failure that passes on the retry, or that Patronus ignores, MUST wake once more and say so. That the robot cannot
succeed any more MUST be told once, and its end MUST end the wait without `next`.

#### Scenario: A told test passes on the retry
- **WHEN** a wait goes on after a told test, and the test passes on the retry
- **THEN** it ends with that, and the next one only at the end of the robot
  [@test] crates/robot-watch/src/watch_test.rs (`a_failure_is_told_once_and_that_it_passed_on_the_retry_too`)

#### Scenario: A robot that cannot succeed
- **WHEN** a required check failed for good while the robot runs
- **THEN** that is told once, and then the end
  [@test] crates/robot-watch/src/watch_test.rs (`a_robot_that_cannot_succeed_is_told_once`)

#### Scenario: The files
- **WHEN** a wait writes its state
- **THEN** it is a new file, and those of a week ago are removed
  [@test] crates/robot-watch/src/state_test.rs (`every_state_is_a_new_file_and_the_old_ones_go`)

### Requirement: A wait that cannot read ends with an error

A reading that fails MUST be asked again, and the eleventh failure in a row MUST end the wait with an error. One that
asking again cannot fix MUST end it at once: no such robot, no sign-in to Patronus, a sign-in that TeamCity refuses. The
end of the robot MUST be told also when TeamCity does not answer.

#### Scenario: Patronus or TeamCity breaks
- **WHEN** TeamCity does not answer, refuses the sign-in, or Patronus refuses the token or knows no such robot
- **THEN** the wait ends with an error, in the first case after ten more readings
  [@test] crates/robot-watch/src/watch_test.rs (`a_wait_that_cannot_read_ends_with_an_error`)

### Requirement: Without the `teamcity` CLI every failed check wakes

When the `teamcity` CLI is missing or not signed in to the server of the builds, the wait MUST say so at its start with
the command that signs in, and end at each check with a failed attempt, once per check, with the tests that Patronus
names.

#### Scenario: No CLI
- **WHEN** a check fails and there is no `teamcity` CLI
- **THEN** the wait ends with the check and says that it is not checked
  [@test] crates/robot-watch/src/watch_test.rs (`without_teamcity_every_failed_check_wakes_once`)

### Requirement: Every decision is logged with its numbers

The wait MUST append each decision to `~/.branch-deck/robot-watch/decisions.jsonl` with the robot, the test, its builds and why,
and print it on stderr. With `--progress` stderr MUST have a JSON line for every reading and every decision.

#### Scenario: Two decisions
- **WHEN** a wait decides twice
- **THEN** the log has a line for each
  [@test] crates/robot-watch/src/state_test.rs (`the_decisions_are_logged_one_per_line`)

### Requirement: A robot is named by its id or its URL

The wait MUST take the id of a robot or the URL of its page, and refuse anything else.

#### Scenario: The same robot
- **WHEN** the id or a URL with the id is given
- **THEN** the wait is for the same robot
  [@test] crates/robot-watch/src/target_test.rs (`a_robot_is_named_by_its_id_or_by_the_url_of_its_page`)
