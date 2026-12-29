---
name: Robot Watch
description: Requirements for the wait of brd robot --wait and patronus-watch - it ends at the first failure that the change caused while the Patronus robot still runs, sorts out flaky and foreign failures by the history of each test, and goes on after each event without telling anything twice. In Pi the tool patronus_wait wakes the session.
style: plain-1
targets:
  - crates/robot-watch/src/watch.rs
  - crates/robot-watch/src/failed_tests.rs
  - crates/robot-watch/src/failed_builds.rs
  - crates/robot-watch/src/queued_builds.rs
  - crates/robot-watch/src/state.rs
  - crates/robot-watch/src/event.rs
  - crates/robot-watch/src/source.rs
  - crates/robot-watch/src/target.rs
  - crates/robot-watch/src/main.rs
  - crates/domain-policy/src/failure_triage.rs
  - crates/domain-policy/src/no_agent.rs
  - crates/patronus/src/teamcity_failures.rs
  - crates/bd-cli/pi/patronus-wait.ts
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
names. The message MUST then ask to find out first whether the change caused it. A sign-in during the wait MUST count
from the next reading on.

#### Scenario: No CLI
- **WHEN** a check fails and there is no `teamcity` CLI
- **THEN** the wait ends with the check and says that it is not checked
  [@test] crates/robot-watch/src/watch_test.rs (`without_teamcity_every_failed_check_wakes_once`)

#### Scenario: A sign-in while the wait runs
- **WHEN** the user signs in after the note, and tests fail later
- **THEN** the wait sorts them by their history
  [@test] crates/robot-watch/src/watch_test.rs (`a_sign_in_during_the_wait_is_seen`)

### Requirement: Every decision is logged with its numbers

The wait MUST append each decision to `~/.branch-deck/robot-watch/decisions.jsonl` with the robot, the test, its builds and why,
and print it on stderr. With `--progress` stderr MUST have a JSON line for every reading and every decision.

#### Scenario: Two decisions
- **WHEN** a wait decides twice
- **THEN** the log has a line for each
  [@test] crates/robot-watch/src/state_test.rs (`the_decisions_are_logged_one_per_line`)

### Requirement: A robot is named by its id or its URL

The wait MUST take the id of a robot or the URL of its page, and refuse anything else. The `next` of `patronus-watch` MUST
start with `$PATRONUS_WATCH_COMMAND`, by which a wrapper that downloads the binary names itself.

#### Scenario: The same robot
- **WHEN** the id or a URL with the id is given
- **THEN** the wait is for the same robot
  [@test] crates/robot-watch/src/target_test.rs (`a_robot_is_named_by_its_id_or_by_the_url_of_its_page`)

#### Scenario: A wrapper
- **WHEN** a wrapper names itself in `PATRONUS_WATCH_COMMAND`
- **THEN** `next` runs the wrapper
  [@test] crates/robot-watch/src/target_test.rs (`the_next_wait_runs_the_command_of_the_wrapper`)

### Requirement: In Pi the tool `patronus_wait` wakes the session at each event

The extension MUST give Pi the tool `patronus_wait` with the `target`, an id or a URL, and an optional `note`. The call
MUST return once the robot was read, or after a minute, and fail when the robot cannot be read. Each event MUST come to
the session as one message with the note, between two calls of a turn that goes on, and MUST start a turn when there is
none. The extension MUST then wait on by itself.

#### Scenario: A failure and the end
- **WHEN** a test that the change broke fails, and the robot ends later
- **THEN** the session wakes for both, each with the note
  [@test] scripts/pi-patronus-wait.test.mjs (`a failure wakes the session, and the wait goes on from what it told`)

#### Scenario: A robot that cannot be read
- **WHEN** the target is no robot, the sign-in is missing or the command cannot start
- **THEN** the call fails with why
  [@test] scripts/pi-patronus-wait.test.mjs (`a robot that cannot be read is an error of the call`)
- **AND** a slow answer is no failure
  [@test] scripts/pi-patronus-wait.test.mjs (`a slow first reading does not hold the call`)

#### Scenario: What the wait lacks
- **WHEN** the `teamcity` CLI is not signed in
- **THEN** the answer of the call says so, with the command that signs in
  [@test] scripts/pi-patronus-wait.test.mjs (`what the wait lacks is in the answer of the call`)

### Requirement: The wait of a Pi session ends only with a message, unless the user or a newer robot ends it

A wait that breaks MUST wake the session once and say so. A session that opens again MUST go on from the last event it
stored, and tell again one that it did not store. A robot that was cancelled MUST end silently when the session waits
for a newer one. `/patronus-wait` MUST show each robot with its last reading and the failures kept silent with why, and
`/patronus-wait off` MUST leave them all.

#### Scenario: The command breaks
- **WHEN** the command ends without an answer after the first reading
- **THEN** the session wakes once and learns that nothing wakes it for the robot now
  [@test] scripts/pi-patronus-wait.test.mjs (`a wait that breaks later wakes the session once`)

#### Scenario: A restart of Pi
- **WHEN** Pi ends and the session opens again
- **THEN** the wait goes on, and a message that got lost comes again
  [@test] scripts/pi-patronus-wait.test.mjs (`a session opened again goes on from the last event, and tells a lost message again`)

#### Scenario: A replaced robot
- **WHEN** a robot is cancelled and the session waits for a newer one
- **THEN** nothing is told
  [@test] scripts/pi-patronus-wait.test.mjs (`a cancelled robot ends silently when the session waits for a newer one`)

#### Scenario: The command of the user
- **WHEN** the user runs `/patronus-wait`, then `/patronus-wait off`
- **THEN** the first one shows the robots, the second one leaves them
  [@test] scripts/pi-patronus-wait.test.mjs (`the command shows what stays silent, and off leaves every robot`)

### Requirement: One file serves `brd install` and a checkout with its own tool

The extension MUST run `tools/patronus-watch.cmd` of the checkout it lies in, in `.pi/extensions/`, and `brd` without
one. The second copy that loads MUST register nothing, nor a session without a person.

#### Scenario: Two copies
- **WHEN** the extension of the user and the one of the checkout both load
- **THEN** there is one tool `patronus_wait`
  [@test] scripts/pi-patronus-wait.test.mjs (`a second copy, and a session without a person, register nothing`)

#### Scenario: A checkout with the tool
- **WHEN** the file lies in a checkout with `tools/patronus-watch.cmd`
- **THEN** it runs that one, on Windows through `cmd.exe`
  [@test] scripts/pi-patronus-wait.test.mjs (`a checkout with its own tool runs that one`)

### Requirement: A build that no agent can run ends the wait

The wait MUST end when a queued build of the robot has had neither a compatible agent nor a compatible cloud image for
10 minutes, counted from the first reading that saw it. A count that TeamCity leaves out MUST count as unknown, not as
zero, and a busy agent is a compatible one. The build MUST be told once, and the time MUST start anew when it found an
agent in between.

#### Scenario: No agent for 10 minutes
- **WHEN** TeamCity counts no agent and no cloud image for a queued build in every reading of 10 minutes
- **THEN** the wait ends with the build and its URL, once
  [@test] crates/robot-watch/src/watch_test.rs (`a_build_without_an_agent_is_told_after_ten_minutes`)

#### Scenario: A missing count
- **WHEN** one of the two counts is missing or not zero
- **THEN** the build is not told
  [@test] crates/domain-policy/src/no_agent_test.rs (`a_build_has_no_agent_only_when_both_counts_are_zero`)
