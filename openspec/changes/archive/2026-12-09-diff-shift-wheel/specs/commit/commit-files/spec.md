## MODIFIED Requirements

### Requirement: Files section: Split scrolls its two sides together

Split MUST scroll its two sides together: a horizontal scroll of one side moves the other to the same place, as
IntelliJ's diff does. Shift with the wheel over the code of a side MUST scroll it sideways, whether the engine sends the
delta vertical (Firefox) or already horizontal (Chromium, JCEF in the IDE, macOS).

#### Scenario: A horizontal scroll of one side
- **WHEN** the user scrolls one side of a Split diff horizontally
- **THEN** the other side moves to the same place
  [@test] tests/e2e/commit-files/commit-files.spec.ts (`Split scrolls both sides together`)

#### Scenario: Shift with the wheel
- **WHEN** the user turns the wheel with Shift held over the code of a side whose long line overflows
- **THEN** the side scrolls sideways and the other side follows, whichever delta the engine sends
  [@test] tests/e2e/commit-files/commit-files.spec.ts (`Shift with the wheel scrolls a long line sideways, whether the engine sends the delta vertical or horizontal`)
