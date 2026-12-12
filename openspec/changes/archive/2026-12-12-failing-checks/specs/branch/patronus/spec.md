## ADDED Requirements

### Requirement: Failing: A check of a running robot whose finished attempts all failed is a failing check

Patronus retries a failed check, so a robot runs on after a check failed in every attempt so far. A check of a running
robot that has a finished attempt, all of them failed, MUST be a failing check, told with its name, the failed attempts,
the attempt limit, whether another attempt runs or waits, the build of the last failed attempt, and the first 5 failed
tests and failed builds of that attempt with their counts.

#### Scenario: A check failed in both of its attempts and is retried
- **GIVEN** a running robot whose check "Air Tests" failed in attempts 1 and 2 and runs attempt 3
- **WHEN** its checks are read
- **THEN** "Air Tests" is a failing check: 2 failed attempts, retrying, the build of attempt 2, its failed tests
  [@test] crates/patronus/src/failing_checks_test.rs (`a_check_whose_finished_attempts_all_failed_is_failing`)

#### Scenario: A check that passed or was canceled in an attempt
- **WHEN** a check has a finished attempt that did not fail, or no finished attempt yet
- **THEN** it is not a failing check
  [@test] crates/patronus/src/failing_checks_test.rs (`a_check_whose_finished_attempts_all_failed_is_failing`)

#### Scenario: Many failed tests
- **WHEN** the last failed attempt failed 12 tests in 7 builds
- **THEN** the failing check names the first 5 tests and 5 builds and counts 12 and 7, the ignored failures left out
  [@test] crates/patronus/src/failing_checks_test.rs (`the_failures_of_an_attempt_name_the_first_tests_and_builds_with_their_counts`)

#### Scenario: The failures of an attempt are asked once
- **WHEN** the failing checks of a running robot are read twice
- **THEN** its checks are asked each time, the failures of each failed attempt once (by its id)
- **AND** an attempt whose failures Patronus does not answer gives the counts of the checks, and is asked again
  [@test] crates/patronus/src/failing_checks_test.rs (`the_failing_checks_of_a_running_robot_ask_each_attempt_once`)
