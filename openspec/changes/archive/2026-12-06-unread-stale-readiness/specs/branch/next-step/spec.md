## MODIFIED Requirements

### Requirement: Facts without an answer: A stale readiness keeps its step, its action waits

A stale answer of the readiness (the branch moved on: a new tip, a new review, Check Approvals Again) MUST keep its
step while the new one loads, so the row doesn't flicker, but its action MUST wait for the new answer, which may decide
another step. A stale answer the rows don't read (GitHub can't list the pull requests, so nothing asks it) MUST hold
nothing back.

#### Scenario: A new tip while the step is Safe Push
- **WHEN** the readiness of the branch is stale
- **THEN** Safe Push, Restart, Create Pull Request… and Request Review… are disabled with "Waits for Patronus to check the approvals again", S says it
- **AND** a wait only opens the pull request and stays
  [@test] crates/domain-policy/src/next_step_test.rs (`a_stale_readiness_keeps_its_step_and_its_action_waits_for_the_new_answer`)
  [@test] src/presenters/next-step.test.ts (`keeps a stale answer, its action waiting for the new one, and a start reads only a fresh one`)

#### Scenario: A stale answer nothing asks
- **WHEN** the readiness of the branch is stale while GitHub is signed out
- **THEN** Safe Push is not disabled by "Waits for Patronus to check the approvals again"
  [@test] crates/domain-policy/src/next_step_test.rs (`a_stale_readiness_keeps_its_step_and_its_action_waits_for_the_new_answer`)
