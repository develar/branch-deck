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
- **THEN** the popover takes the focus and says "Waits for the answer of Patronus", its start and its Dry Run disabled
  (Patronus runs a Dry Run too), Enter starting nothing
- **AND** once Patronus answered, its start and its Dry Run are enabled in place, the start takes the focus, and Enter
  starts it once
  [@test] tests/e2e/next-step/facts-without-answer.spec.ts (`should open the popover of S while the step waits for Patronus, focused and waiting in the words of the step, then focus its start once Patronus answers and start with Enter`)

#### Scenario: The fact ends in a failure
- **WHEN** the answer the popover waits for fails (Patronus unavailable)
- **THEN** the wait ends with the answer of the step, a refusal (row 0, a read that failed): the popover says the failure
  in place ("Patronus: …") with its way out, Refresh Patronus as the slot offers it, and no line of how the start would
  go; the popover never stays on its wait, and follows the answer of the refresh
  [@test] tests/e2e/next-step/facts-without-answer.spec.ts (`should end the wait of the popover of S with why Patronus failed once its answer fails, as the step says it alone with its Refresh Patronus, never Checking…`)
  [@test] src/presenters/next-step.test.ts (`offers the help of a read that failed beside the refusal of a start, nothing of another step`)

### Requirement: Starting a Safe Push or a Dry Run: The footer of the popover and its start

The footer MUST say what it waits for or why it can't start on a line of its own, then, in one row below it, "Dry Run"
(a Safe Push only: the start of a dry run instead, disabled with its reason while the step holds a Dry Run back too),
Cancel and the start ("Safe Push", "Dry Run", "Safe Push Without Review"), which MUST take the focus once it can run, so
Enter starts.

#### Scenario: The start takes the focus once it can run
- **WHEN** the popover can start
- **THEN** its start takes the focus, and Enter starts
  [@test] tests/e2e/stacked-branches/stacked-branches.spec.ts (`should give the focus to the start of the popover once it can start`)
  [@test] tests/e2e/stacked-branches/stacked-branches.spec.ts (`should land a stacked branch with what it is built on in one Safe Push, Enter starts it`)

#### Scenario: Dry Run of the popover of a Safe Push
- **WHEN** the user presses "Dry Run" in the popover of a Safe Push
- **THEN** a dry run starts instead
  [@test] tests/e2e/patronus/patronus-actions.spec.ts (`should not check the review of a dry run`)

#### Scenario: The status above one row of buttons
- **WHEN** the popover waits, or refuses with a reason of any length
- **THEN** the status is a line of its own above the buttons, and Dry Run, Cancel and the start stand in one row
  [@test] tests/e2e/next-step/facts-without-answer.spec.ts (`should open the popover of S while the step waits for Patronus, focused and waiting in the words of the step, then focus its start once Patronus answers and start with Enter`, `should end the wait of the popover of S with why Patronus failed once its answer fails, as the step says it alone with its Refresh Patronus, never Checking…`)

### Requirement: Code-owner review: The popover says the readiness in one line

The popover, when it opens, MUST say the readiness in one line. A line that confirms a start (`unknown`,
`unavailable`: "the robot checks the approvals when it starts") MUST NOT show while the step refuses the start: the
popover says the refusal alone.

#### Scenario: Not required
- **WHEN** the readiness is `notRequired`
- **THEN** the line is "No code-owner review needed."
  [@test] tests/e2e/next-step/next-step.spec.ts (`should start the Safe Push of a branch that needs no review with a click, and offer Create Pull Request… in its menu`)

#### Scenario: Approved
- **WHEN** the readiness is `approved`
- **THEN** the line is a `success` line "Approved by Ilya Korennoy for IJPL
  Code Platform."
  [@test] tests/e2e/next-step/next-step.spec.ts (`should offer Safe Push once the code owner approved, name whose approval counts, and start it from the pull request with a click`)

#### Scenario: Unknown or unavailable
- **WHEN** the readiness is `unknown` or `unavailable`, which confirm first
- **THEN** the line is an `info` line naming the approvals nobody but Patronus can judge
  yet: "Patronus doesn't tell yet whose approvals count: Branch Deck can't check junie-jetbrains's approval.", or
  "Patronus didn't answer the review check (…): the robot checks the approvals when it starts."
  [@test] tests/e2e/next-step/next-step.spec.ts (`should say in the popover that Patronus doesn't tell whose approvals count, and refuse the start once they are missing`, `should keep Safe Push while Patronus doesn't tell whose approvals count, and say so before it starts`)

#### Scenario: The step refuses the start
- **WHEN** the step refuses the start (Patronus failed: "Refresh Patronus") and the review check has no answer
- **THEN** no line of the readiness says how the start would go; the refusal and its Refresh Patronus are all
  [@test] tests/e2e/next-step/facts-without-answer.spec.ts (`should end the wait of the popover of S with why Patronus failed once its answer fails, as the step says it alone with its Refresh Patronus, never Checking…`)

#### Scenario: Missing with a profile that skips the review
- **WHEN** the readiness is `missing` with a profile known to skip the review or [without review](#safe-push-without-review)
- **THEN** the line is a `warning`
  "Starts without the approvals of IJPL Code Platform: Large Scale Change skips the code-owner review." with "Review
  Changes"

#### Scenario: GitHub doesn't list the pull requests
- **WHEN** GitHub doesn't list the pull requests
- **THEN** the line is "GitHub doesn't list the pull requests of the repository: Patronus checks
  the approvals when the robot starts."
