## RENAMED Requirements

- FROM: `### Requirement: Overview: A click opens the overview as a tab`
- TO: `### Requirement: Overview: A click opens the overview in Landing`

## MODIFIED Requirements

### Requirement: Overview: A click opens the overview in Landing

A click on the button MUST show the overview card in the Now section of Landing, in the room of the view, not a popup;
a hover SHALL show the counts of the button in words as its tooltip. The overview MUST stay while the work it shows
changes, and SHALL show the new counts.

#### Scenario: A click on the button
- **WHEN** the user clicks the button
- **THEN** Landing shows in its Now section, with the overview card visible
  [@test] tests/e2e/landing/landing-overview.spec.ts (`should count the user's moves, put the most urgent node in the header and group the work by where it is`)

#### Scenario: The pointer rests on the button
- **WHEN** the pointer rests on the button
- **THEN** its tooltip says its counts in words: "On the way to master: 5 moves are yours · 1 landing · 1 in master"

#### Scenario: The work changes while the overview shows
- **GIVEN** the Now section shows
- **WHEN** a robot fails, so the count and the bar of the button change
- **THEN** the overview stays, with the new counts as its title
  [@test] tests/e2e/landing/landing-overview.spec.ts (`should keep the overview while the work it shows changes, and say the new counts`)