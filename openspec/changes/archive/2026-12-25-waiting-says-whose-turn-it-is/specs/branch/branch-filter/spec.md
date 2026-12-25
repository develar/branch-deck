## ADDED Requirements

### Requirement: State chips: A branch that lands with another one is in the chip of that one

A branch that lands together with another subject MUST be in the chip of that subject, whose step lands both (its whole
stack, a branch it needs); in Waiting while that one lands with yet another. A branch that can't land, has no answer or
nothing to land MUST be in All only.

#### Scenario: The step of the whole stack is the user's
- **GIVEN** branches that land with their whole stack, whose step is the user's
- **WHEN** the user chooses Your Move
- **THEN** they are among its branches
  [@test] src/presenters/landing-node.test.ts (`names the subject a node lands together with, whose kind the filter takes the row by`)

#### Scenario: Waiting for nobody
- **WHEN** a branch can't land, has no answer or nothing to land
- **THEN** it is in All only
  [@test] src/lib/branch-filter.test.ts (`puts what waits for nobody into All only: it can't land, has no answer or nothing to land; what lands with a waiting branch waits`)
