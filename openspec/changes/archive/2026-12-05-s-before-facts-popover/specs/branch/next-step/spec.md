## MODIFIED Requirements

### Requirement: Facts without an answer: S and the node of the row wait too

While the step waits for a fact, S MUST open the popover of the start, which waits in the words of the step ("Waits
for GitHub to list the pull requests") and starts once the answer allows it, and the node of the row MUST wait too, the
header counting no move of it ([Landing Overview](../../repository/landing-overview/spec.md#indicator)).

#### Scenario: S on a row that waits for GitHub
- **WHEN** the user presses S on a row whose step waits for GitHub to list the pull requests
- **THEN** the popover opens, waiting in the words of the step ("Waits for GitHub to list the pull requests"), its start
  disabled, its Dry Run enabled (a Dry Run waits only for Patronus), and nothing starts
- **AND** the node of the row waits, and the header counts no move of it
  [@test] tests/e2e/next-step/facts-without-answer.spec.ts (`should wait with Checking… for the pull requests and the approvals, the menu saying why and S opening the popover that waits, then start the Safe Push they allow`)
