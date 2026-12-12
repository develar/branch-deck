## ADDED Requirements

### Requirement: Load on Patronus: The failing checks of the running robots are read with each answer

After each list and each poll the session answers, the failing checks of its running robots (not a canceling one)
MUST be read in one read of the session, at most every 50 s, a robot the last read did not ask at once
(`robots_failing_read_due`): `GET /robots/{id}/teamcity-checks` of each in parallel, then
`GET /teamcity-checks/attempts/{id}` of each newly failed attempt, once per process, kept by its id.

#### Scenario: The cost of a running robot
- **GIVEN** a robot runs and a window is focused, so the poll runs every minute (every five minutes unfocused while a
  Safe Push runs, nothing once none runs)
- **WHEN** the polls answer
- **THEN** each asks one request for the checks of each running robot, and one for each attempt that newly failed
- **AND** the polls of a cancel every five seconds read them at most every 50 s
  [@test] crates/remote-facts/src/scheduler_test.rs (`each_poll_reads_the_failing_checks_of_the_running_robots_at_most_every_fifty_seconds`)
  [@test] crates/patronus/src/failing_checks_test.rs (`the_failing_checks_of_a_running_robot_ask_each_attempt_once`)

#### Scenario: A robot that finished
- **WHEN** a robot whose failing checks were read finished
- **THEN** its failing checks go, and a failed read keeps those known
  [@test] crates/repository-model/src/facts_test.rs (`the_failing_checks_of_a_running_robot_are_kept_until_it_finishes`)

### Requirement: Failing: The row of a running robot names its failing checks

The Status cell of a running robot with a failing check that will not fail yet MUST name it in `warning` instead of
the time left ("18m · Air Tests failing", "18m · 2 checks failing"), its robot card MUST list each with its attempts
and first failed tests, and a row a running Safe Push of another subject lands MUST say them after "lands with".

#### Scenario: A check failed in 2 of 3 attempts
- **WHEN** the check "Air Tests" of the running Safe Push of JIRA-456 failed in attempts 1 and 2
- **THEN** its Status cell says "18m · Air Tests failing", its accessible name "Safe Push: Running, Air Tests failing"
- **AND** its card says "Air Tests failed 2 of 3 attempts · 2 tests failed: com.example.RulesTest.one and com.example.RulesTest.two"
  [@test] tests/e2e/patronus/patronus-actions.spec.ts (`should name the check of a running Safe Push that failed every attempt so far on its row and in its card, and tell it once`)
  [@test] src/lib/failing-checks.test.ts (`names one failing check in the Status cell and counts more`, `says the attempts and the first failed tests of the last one, else its builds, else the counts`)

#### Scenario: A Safe Push of another subject lands the branch
- **WHEN** a running Safe Push of oauth lands the branch and its check failed every attempt so far
- **THEN** the cell says "lands with oauth · Air Tests failing", its hover each failing check
  [@test] src/presenters/row-status.test.ts (`says the Safe Push of another subject that lands the branch in place of its push state, what its commit lacks of it, and a failing check`)

### Requirement: Failing: Each failing check is told once

Each failing check of a running robot MUST be told once: a `warning` toast "Air Tests of JIRA-456 failed 2 of 3
attempts" / "2 tests failed: … · Patronus retries it" (once no attempt is left: "The Safe Push will fail"), with
"Cancel Safe Push" first and "Open in Patronus", recorded in Activity, an OS notification while no window is focused.

#### Scenario: A check turns failing
- **WHEN** a check of a running robot turns failing
- **THEN** a `warning` toast tells it once with "Cancel Safe Push"
- **AND** a later failed attempt of it tells nothing, another check that turns failing is told
  [@test] src/stores/patronus.test.ts (`tells once per check of a running robot that it failed every attempt so far, with Cancel Safe Push`)
  [@test] src/lib/failing-checks.test.ts (`tells in the toast that Patronus retries it, or that the robot will fail once no attempt is left`)
  [@test] tests/e2e/patronus/patronus-actions.spec.ts (`should name the check of a running Safe Push that failed every attempt so far on its row and in its card, and tell it once`)
