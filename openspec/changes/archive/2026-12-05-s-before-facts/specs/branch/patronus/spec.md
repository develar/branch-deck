## ADDED Requirements

### Requirement: Starting a Safe Push or a Dry Run: A start pressed before its facts goes to the plan

A start MUST never be dropped for a fact still to come: the next step is only its fast path, the plan Rust decides
(`prepare`, `presentLand`) its authority. A start with no step yet, with a step that waits for a fact (`startStepHold`),
or before Patronus answered MUST go to the plan: S opens the popover, which waits, a click waits with its button busy. A
refusal of the step MUST be told as before.

#### Scenario: S on the island header before the sync built its stack branch
- **GIVEN** a sync that has not reported the stack branch of the air stack yet
- **WHEN** S is pressed on the island header
- **THEN** the start waits for the sync to report it (`placeOnceReported`), then the popover of the Safe Push of the
  whole stack opens at the header, and its start starts the whole stack
  [@test] tests/e2e/stack-island/stack-island.spec.ts (`should open the popover of S pressed on the island's header before the sync built its stack branch, and start the whole stack from it`)

#### Scenario: S on a row before the first sync gave its step
- **GIVEN** the first sync of the repository, which has not given the step of docs yet
- **WHEN** S is pressed on the row of docs
- **THEN** the popover "Safe Push of docs" opens at its slot, and Enter starts its Safe Push
  [@test] tests/e2e/stack-island/stack-island.spec.ts (`should open the popover of S pressed on a row before the first sync gave its step, and start its Safe Push from it`)

#### Scenario: The step waits for a fact
- **WHEN** a start is asked while its step waits for a fact with nothing of the subject over it
- **THEN** the plan decides it: what Rust refuses or waits for comes first, then the wait of the step in its words,
  never a refusal with it
  [@test] src/presenters/land.test.ts (`waits for the fact the next step waits for after what Rust refuses or waits for, never refusing with it`)
  [@test] src/presenters/next-step.test.ts (`is a wait while the step waits for a fact with nothing of the subject over it, a refusal otherwise`)
