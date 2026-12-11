## RENAMED Requirements

- FROM: `### Requirement: Load on Patronus: A GET is asked again once after a failure, a POST never`
- TO: `### Requirement: Load on Patronus: A GET is asked again once after a failure`

- FROM: `### Requirement: Starting a Safe Push or a Dry Run: A start is never repeated by itself`
- TO: `### Requirement: Starting a Safe Push or a Dry Run: A start is repeated only while Patronus lacks the pushed branch`

## MODIFIED Requirements

### Requirement: Load on Patronus: A GET is asked again once after a failure

A GET MUST be asked again once after a failure of the server or the connection, never after a timeout, which already
waited its full time (it still backs off); a 4xx MUST NOT be asked again. A POST or a PUT MUST NOT be repeated by
itself, but a start that Patronus refuses because it lacks the pushed branch
([Starting a Safe Push or a Dry Run](#requirement-starting-a-safe-push-or-a-dry-run-a-start-is-repeated-only-while-patronus-lacks-the-pushed-branch)).

#### Scenario: A list timed out
- **WHEN** a list timed out
- **THEN** it is not asked again
- **AND** the background requests still back off
  [@test] crates/patronus/src/service_test.rs (`a_list_that_timed_out_is_not_asked_again_and_backs_off`)

#### Scenario: A client error
- **WHEN** Patronus answers a GET with a 4xx
- **THEN** it is not asked again
  [@test] crates/patronus/src/service_test.rs (`a_client_error_is_not_asked_again`)

#### Scenario: A POST or a PUT failed
- **WHEN** a POST or a PUT fails
- **THEN** it is never repeated by itself, but a start that Patronus refuses because it lacks the pushed branch

### Requirement: Starting a Safe Push or a Dry Run: A start is repeated only while Patronus lacks the pushed branch

A start MUST NOT be repeated by itself after a failure, not even right after the push, but one: Patronus refuses it
because its copy of the pushed branch lags (400, `rev-parse failed: <ref> is not an object`). Nothing started then, so
the same start MUST go again after 2 s, 4 s, 8 s, 16 s and 30 s, and the last refusal is the answer.

#### Scenario: A start fails
- **WHEN** a start fails for another reason
- **THEN** it is not repeated
  [@test] crates/patronus/src/actions_test.rs (`a_failed_start_is_never_repeated`)

#### Scenario: Patronus lacks the pushed branch for a moment
- **WHEN** Patronus refuses the start twice because it lacks the pushed branch
- **THEN** the start goes again, and the third one starts the robot
  [@test] crates/patronus/src/actions_test.rs (`a_start_whose_branch_patronus_lacks_yet_goes_again_until_it_starts`)

#### Scenario: Patronus lacks the pushed branch through every wait
- **WHEN** Patronus refuses every start because it lacks the pushed branch
- **THEN** the start goes six times in all, then it is refused in the words of Patronus
  [@test] crates/patronus/src/actions_test.rs (`a_start_whose_branch_patronus_never_gets_is_refused_after_the_last_wait`)
