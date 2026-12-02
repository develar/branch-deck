## MODIFIED Requirements

### Requirement: The app: The Status cell says "Parked" instead of the push state

The row MUST say it: the Status cell "Parked" or "Parked with auth" instead of the push state, its error or conflict
still shown. Its hover (or click) MUST open a popover with the note, whose links open and whose text can be selected.

#### Scenario: A parked branch and a branch parked with it
- **GIVEN** a parked branch and a branch parked with it
- **WHEN** their rows are shown
- **THEN** the Status cell says "Parked", or "Parked with auth" of the branch parked with it, instead of the push state
- **AND** its hover tells the note in a popover, whose links open the tracker or the address; an error or a conflict is still shown
  [@test] tests/e2e/parked-branches/parked-branches.spec.ts (`should park a branch from its menu with a note, leave it out of every move, and take the park back with Undo`, `should park a stack root with the branches built on it, edit its note and unpark it from the menus`)

### Requirement: The app: The name cell of a parked branch shows its note

The name cell of the parked branch MUST show its note instead of the summary, issue keys and web addresses as links. A
note cut to the width of the row MUST tell itself whole in its hover.

#### Scenario: The note instead of the summary
- **GIVEN** a branch parked with a note
- **WHEN** its row is shown
- **THEN** its name cell shows the note instead of the summary, issue keys and web addresses as links
- **AND** a click on a link opens it, and the row does not toggle
  [@test] tests/e2e/parked-branches/parked-branches.spec.ts (`should park a branch from its menu with a note, leave it out of every move, and take the park back with Undo`, `should park a stack root with the branches built on it, edit its note and unpark it from the menus`)

#### Scenario: A note longer than the row
- **GIVEN** a note longer than the row is wide
- **WHEN** the user hovers the note
- **THEN** a tooltip tells the whole note
  [@test] tests/e2e/parked-branches/parked-branches.spec.ts (`should park a stack root with the branches built on it, edit its note and unpark it from the menus`)
