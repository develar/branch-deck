## RENAMED Requirements

- FROM: `### Requirement: Load on Patronus: The folded progress reads as the one from the builds`
- TO: `### Requirement: Load on Patronus: The folded progress reads against now`

## MODIFIED Requirements

### Requirement: Load on Patronus: The progress of the running checks is asked only with open details

The progress of the running checks of a robot (`GET /robots/progress?robotId=…`, the estimate of the CI for its builds
that Patronus folds, as the robot page of the web UI shows it) MUST be asked only with the details of a running robot,
while they are open: the popover of the robot in the row, the Patronus section of the branch preview, or a running row
of the landing overview.

#### Scenario: The details of a running robot open
- **WHEN** the details of a running robot open
- **THEN** they have the estimate of its running checks
  [@test] crates/patronus/src/actions_test.rs (`the_progress_of_a_running_robot_is_one_request_kept_for_a_minute`)
  [@test] tests/e2e/patronus/patronus.spec.ts (`should read the estimate of the CI only while the details of a running robot are open`)

#### Scenario: Patronus does not answer the progress
- **WHEN** the progress request fails, or answers 404
- **THEN** the details show without the progress
  [@test] crates/patronus/src/actions_test.rs (`the_details_of_a_running_robot_show_without_the_progress_patronus_does_not_answer`)

### Requirement: Load on Patronus: The details are a fact of the session, read once for all windows

The details MUST be a fact of the session of the repository (`facts.robotDetails`): a window demands them while a
surface shows them (`robotDetails` of its demand), the session reads them by its scheduler and drops them once no
window demands them, so two windows ask them once; the backend keeps the progress of each robot for 60 s.

#### Scenario: Two windows show the details
- **WHEN** two windows of the session show the details of one robot
- **THEN** the session asks them once
- **AND** it drops them once no window demands them

### Requirement: Load on Patronus: No progress request comes from the row or a timer of the page

No request SHALL come from the row, the landing indicator, the Dock or a timer of the page. The request MUST go through
the request policy above (the token, the backoff, the user agent, a GET asked once more after a transient failure, the
log line "read the progress of the robots" with its duration).

#### Scenario: The hover and the menu of a row
- **WHEN** the user hovers a row and opens its menu
- **THEN** the session is asked nothing
- **AND** it is told only the details of the robot whose popover opens
  [@test] tests/e2e/patronus/patronus.spec.ts (`should ask the session nothing for the hover and the menu of a row, and tell it only the details of the robot whose popover opens`)

### Requirement: Load on Patronus: The folded progress reads against now

The folded answer MUST give the latest estimated finish over the running checks (`estimatedFinishAt`, the time left or
the overtime against now), the check that ends last and its fraction done, the queued checks (also a running check
whose build waits for an agent or for its next attempt), whether one probably hangs; a robot without a running or
waiting check has no progress. It MUST be kept for 60 s per robot, as Patronus caches the progress of a build.

#### Scenario: The folded progress of a running robot
- **WHEN** Patronus answers the folded progress
- **THEN** it reads as the time left or the overtime, the check that ends last, the queued checks, whether one
  probably hangs
  [@test] crates/patronus/src/actions_test.rs (`the_progress_patronus_folded_reads_against_now`)

#### Scenario: The answer is kept
- **WHEN** the progress of a robot is asked again within 60 s
- **THEN** the kept answer is used
  [@test] crates/patronus/src/actions_test.rs (`the_progress_of_a_running_robot_is_one_request_kept_for_a_minute`)

#### Scenario: A robot whose checks have not run yet
- **WHEN** a robot has no running or waiting check, as before its checks run
- **THEN** it has no progress

## ADDED Requirements

### Requirement: Load on Patronus: One progress request per robot, again once a minute

The progress MUST be asked with one request for the robot, after the details' checks; again once a minute while they
stay open (61 s on the clock of the session, as Patronus caches the progress for a minute: never faster), never after
they closed.

#### Scenario: The details stay open
- **WHEN** the details of a running robot stay open
- **THEN** its progress is asked once a minute, never faster
- **AND** never for a finished robot, never after the details closed
  [@test] crates/patronus/src/actions_test.rs (`the_progress_of_a_running_robot_is_one_request_kept_for_a_minute`)
  [@test] crates/test-server/src/remote_fixtures_test.rs (`the_details_a_window_demands_ask_the_folded_progress_of_a_running_robot`)

## REMOVED Requirements

### Requirement: Load on Patronus: One progress request per running check, again once a minute

**Reason**: Patronus folds the progress of every running check in one request (`robots/progress`), on in production

**Migration**: `Load on Patronus: One progress request per robot, again once a minute`

### Requirement: Load on Patronus: The new Patronus API reads the progress in one request

**Reason**: the one request is the only way the progress is read; the switch is gone

**Migration**: `Load on Patronus: The progress of the running checks is asked only with open details`

### Requirement: Load on Patronus: Without the progress endpoint the builds are asked

**Reason**: the builds are never asked; a 404 leaves the details without the progress

**Migration**: `Load on Patronus: The progress of the running checks is asked only with open details`
