## MODIFIED Requirements

### Requirement: UI: Nothing closes the confirmation while the squash runs

Nothing MUST close the confirmation while the squash runs (as the squash dialog): it closes when the squash is done or
failed. A wait for the repository lock that Stop Waiting stopped changed nothing: the confirmation MUST stay, with the
plan of the table, Squash focused for the next press.

#### Scenario: The squash runs
- **WHEN** the squash runs
- **THEN** nothing closes the confirmation
- **AND** it closes when the squash is done or failed

#### Scenario: Stop Waiting keeps it
- **GIVEN** the squash waits for another holder of the repository lock
- **WHEN** the user stops the wait with Stop Waiting
- **THEN** the confirmation stays, with the plan of the table, and Squash has the focus
- **AND** Enter squashes once the holder let go
  [@test] tests/e2e/repository/repository-lock.spec.ts (`should say whom a squash of fixups waits for on the line of its buttons, Squash under the pointer, stop it, and squash on the next press`)
