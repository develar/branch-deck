## MODIFIED Requirements

### Requirement: Failing: The row of a running robot names its failing checks

A running robot with a failing check MUST name it in `warning` instead of its time left. Its card MUST show each check's
name, failed attempts, attempts left ("retrying" without a limit; "no attempts left" in `destructive` when exhausted),
and link its latest failed build when known (otherwise plain text). Failed tests MUST be below in muted text with package
omitted, but class, method and parameters retained; a title MUST retain full test names.

#### Scenario: A check failed in 2 of 3 attempts
- **WHEN** the check "Air Tests" of the running Safe Push of JIRA-456 failed in attempts 1 and 2 and runs attempt 3
- **THEN** its Status cell says "18m · Air Tests failing", its accessible name "Safe Push: Running, Air Tests failing"
- **AND** its card links "Air Tests" to `https://ci.example/build/air-2`, says "failed 2 of 3 attempts · 1 attempt left", and shows "2 tests failed: RulesTest.one and RulesTest.two" below with the full names in the title
  [@test] tests/e2e/patronus/patronus-actions.spec.ts (`should name the check of a running Safe Push that failed every attempt so far on its row and in its card, and tell it once`)
  [@test] src/lib/failing-checks.test.ts (`names one failing check in the Status cell and counts more`, `splits the attempts left from the failures of the last failed attempt`, `keeps parameters in short test names and distinguishes retries from exhausted attempts`)
  [@test] crates/patronus/src/actions_test.rs (`a_running_robot_retried_check_has_its_last_failed_attempt`)
  [@test] crates/repository-model/src/facts_test.rs (`the_patronus_inputs_change_when_a_running_robot_has_a_failing_check`)

#### Scenario: A Safe Push of another subject lands the branch
- **WHEN** a running Safe Push of oauth lands the branch and its check failed every attempt so far
- **THEN** the cell says "lands with oauth · Air Tests failing", its hover each failing check
  [@test] src/presenters/row-status.test.ts (`says the Safe Push of another subject that lands the branch in place of its push state, what its commit lacks of it, and a failing check`)