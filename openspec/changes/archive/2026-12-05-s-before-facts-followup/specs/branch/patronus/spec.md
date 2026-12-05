## MODIFIED Requirements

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
- **THEN** what the plan refuses comes first, then the wait of the step in its words, which its slot says too ("Waits
  for the answer of Patronus"), before the plan's own waits and while the plan is not read yet; never a refusal with it
  [@test] src/presenters/land.test.ts (`waits for the fact the next step waits for in its words after what Rust refuses, before its own waits, never refusing with it`)
  [@test] src/presenters/next-step.test.ts (`is a wait while the step waits for a fact with nothing of the subject over it, a refusal otherwise`)

#### Scenario: S while the step waits for Patronus
- **WHEN** S is pressed on a row whose step waits for the answer of Patronus
- **THEN** the popover takes the focus and says "Waits for the answer of Patronus", its start disabled, Enter starting
  nothing
- **AND** once Patronus answered, its start is enabled in place and takes the focus, and Enter starts it once
  [@test] tests/e2e/next-step/facts-without-answer.spec.ts (`should open the popover of S while the step waits for Patronus, focused and waiting in the words of the step, then focus its start once Patronus answers and start with Enter`)

#### Scenario: The fact ends in a failure
- **WHEN** the answer the popover waits for fails (Patronus unavailable)
- **THEN** the wait ends with the answer of the step: the popover refuses with the failure in place ("Patronus: …"), the
  step offers Refresh Patronus, and "⋯" says the same reason; the popover never stays on its wait
  [@test] tests/e2e/next-step/facts-without-answer.spec.ts (`should end the wait of the popover of S with why Patronus failed once its answer fails, as the step says it, never Checking…`)

## ADDED Requirements

### Requirement: Starting a Safe Push or a Dry Run: Escape or a press elsewhere ends a click that waits

A click that waits for the plan of its start ("Checking…") MUST end on Escape or a press outside every control (another
row, an empty place; `cancelLandAsking`): it starts nothing and says nothing, and a later click is a start of its own. A
press of another control is an action of its own beside it (the start of another branch, the switch of the repository,
which the start says). Once the plan started an operation, it runs as every start does.

#### Scenario: Escape and a press on another row
- **GIVEN** a click on Safe Push of stills-codec that waits for the fresh needs of its new tip
- **WHEN** Escape is pressed, or another row is pressed during a second such click
- **THEN** the button is at rest again, and once the needs come nothing starts; the click after them starts once
  [@test] tests/e2e/next-step/landing-needs.spec.ts (`should start nothing after Escape or a press elsewhere ended a click of the slot that waits for the fresh needs of a new tip, and start once from a click after them`)
  [@test] src/stores/safe-push.test.ts (`shows checking while it waits for its plan, which a cancel ends, never the click after it nor a start the session admits`)
