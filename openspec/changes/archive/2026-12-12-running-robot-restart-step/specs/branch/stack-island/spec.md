## MODIFIED Requirements

### Requirement: Header: While a Safe Push runs in the stack the header offers no Safe Push

While a Safe Push runs in the stack (each one lands the root) the header's push MUST be disabled with the reason of the
hold and the header MUST offer no Safe Push, the landing line and the count or the chip of the robot saying why; but
the restart of the robot of the whole stack where it helps (row 1‴ of [Next Step](../next-step/spec.md#the-table)).

#### Scenario: The Safe Push of a branch of the stack runs
- **WHEN** the Safe Push of runtime runs in the stack
- **THEN** the header's push is disabled with the reason of the hold, and its slot offers no Safe Push
- **AND** the landing line and "4 landing" say why
  [@test] tests/e2e/stack-island/stack-island.spec.ts (`should say what the stack holds in the header, each state a way to its first branch`)

#### Scenario: The branches it holds and doesn't land
- **WHEN** a Safe Push runs in the stack and holds branches it doesn't land
- **THEN** the header counts them as waiting, "2 waiting"
  [@test] tests/e2e/stack-island/stack-island.spec.ts (`should say what the stack holds in the header, each state a way to its first branch`)

#### Scenario: The robot of the whole stack runs on an older stack branch
- **GIVEN** the robot of the whole stack runs on a stack branch the sync rebuilt since, its remote behind
- **WHEN** the header shows
- **THEN** its slot offers "Restart Safe Push", which cancels the robot, pushes the stack branch and restarts it
  [@test] tests/e2e/stack-island/whole-stack.spec.ts (`should offer the restart of the running robot of the whole stack in the header's slot once its stack branch changed since, and run it from there`)
