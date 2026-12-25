## ADDED Requirements

### Requirement: Overview: Units that wait for nobody have sections of their own

A unit that lands together with another one, that the repository refuses, or whose service gave no answer MUST be in
"Lands together", "Can't land" or "No answer" after Waiting, and in the title of the header button. A unit with nothing
to land MUST be in none, nor in the bar.

#### Scenario: An outage and a missing right
- **WHEN** Patronus gives no answer of one unit, and the user has no write access for another
- **THEN** each is in its section, and Waiting has neither
  [@test] src/lib/landing-overview.test.ts (`lists apart what is no move and waits for nobody, and nowhere a unit with nothing to land`)
