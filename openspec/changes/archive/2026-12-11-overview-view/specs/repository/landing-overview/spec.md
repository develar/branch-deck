## ADDED Requirements

### Requirement: Overview: A click opens the overview as a tab

A click on the button MUST show the Overview view, a tab with the room of the window, not a popup; a hover SHALL show
the counts of the button in words as its tooltip. The overview MUST stay while the work it shows changes, and
SHALL show the new counts.

#### Scenario: A click on the button
- **WHEN** the user clicks the button
- **THEN** the Overview view shows, Overview pressed in the switcher of the views
  [@test] tests/e2e/landing/landing-overview.spec.ts (`should count the user's moves, put the most urgent node in the header and group the work by where it is`)

#### Scenario: The pointer rests on the button
- **WHEN** the pointer rests on the button
- **THEN** its tooltip says its counts in words: "On the way to master: 5 moves are yours · 1 landing · 1 in master"

#### Scenario: The work changes while the overview shows
- **GIVEN** the overview shows
- **WHEN** a robot fails, so the count and the bar of the button change
- **THEN** the overview stays, with the new counts as its title
  [@test] tests/e2e/landing/landing-overview.spec.ts (`should keep the overview while the work it shows changes, and say the new counts`)

## MODIFIED Requirements

### Requirement: Overview: Show in Activity opens Activity at its Robots

"Show in Activity" MUST open Activity at its Robots (its side panel beside the overview, or its window where the panel
has no room), the history of the robots the app told about.

#### Scenario: Show in Activity
- **WHEN** the user clicks "Show in Activity" on the line of the last day
- **THEN** Activity opens at its Robots, its side panel beside the overview where it has room
  [@test] tests/e2e/landing/landing-overview.spec.ts (`should count the user's moves, put the most urgent node in the header and group the work by where it is`)

#### Scenario: The panel has no room
- **WHEN** the user clicks "Show in Activity" and the side panel has no room
- **THEN** the window of Activity opens at its Robots

### Requirement: Overview: The hover of a row's reason is the hover of its node

On hover the reason of a row MUST show the hover of its node itself, `LandingNodeHover` of
[Branch Row](../../branch/branch-row/spec.md#tree): the issue keys as links, "Show auth" of a parent it names, which
shows the branches, the robot whose state it tells.

#### Scenario: Hovering the reason
- **WHEN** the user hovers the reason of a row
- **THEN** the hover of its node shows, the state in full
  [@test] tests/e2e/landing/landing-overview.spec.ts (`should count the user's moves, put the most urgent node in the header and group the work by where it is`)

#### Scenario: Show the parent from the hover
- **GIVEN** the hover of a node names a parent
- **WHEN** the user clicks "Show auth" in it
- **THEN** the branches show the row of auth

### Requirement: Overview: A click on the name of a unit shows its row

A click on the name of a unit, or on the branch of a robot row that has a row, MUST show the branches with that row; the
name of a stack's unit shows it expanded.

#### Scenario: The branch of a robot row
- **GIVEN** a running Safe Push of JIRA-456, listed in Landing by its robot row
- **WHEN** the user clicks JIRA-456 in that row
- **THEN** the branches show, with the row of JIRA-456 open
  [@test] tests/e2e/landing/landing-overview.spec.ts (`should count the user's moves, put the most urgent node in the header and group the work by where it is`)

#### Scenario: A row the filter hides
- **GIVEN** a filter that hides the row of a unit
- **WHEN** the user clicks the name of the unit in the overview
- **THEN** the row shows
  [@test] tests/e2e/branch-filter/branch-filter.spec.ts (`should show every branch again for a reveal of a hidden one`)

#### Scenario: A collapsed stack
- **GIVEN** a collapsed stack
- **WHEN** the user clicks the name of its unit, its root's
- **THEN** the row of the root shows, the stack expanded
  [@test] tests/e2e/branch-filter/branch-filter.spec.ts (`should show a match deep in a collapsed stack, and expand the stack for a reveal`)

### Requirement: Overview: A click on the step runs it at the row of its owner

A click on the step MUST show the branches with the row of its owner (`requestReveal`: a collapsed stack expands, a
filter that hides it clears) and run the step there, so its popovers open at the slot of the row: the start of a Safe
Push (at once when it has nothing to ask), Create Pull Request…, Request Review… (its popover at the slot), Retarget,
Restart Safe Push.

#### Scenario: A Safe Push with nothing to ask
- **GIVEN** a ready branch whose Safe Push has nothing to ask
- **WHEN** the user clicks its step in the overview
- **THEN** the branches show the row, and the Safe Push starts at once
  [@test] tests/e2e/landing/landing-overview.spec.ts (`should run the next step of a move from the overview at its row: a Safe Push, a pull request`)

#### Scenario: A step with a popover
- **GIVEN** a stack whose step is Create Pull Request…
- **WHEN** the user clicks its step in the overview
- **THEN** its popover opens at the slot of the row
  [@test] tests/e2e/landing/landing-overview.spec.ts (`should run the next step of a move from the overview at its row: a Safe Push, a pull request`)

#### Scenario: The other steps
- **WHEN** the user clicks Request Review…, Retarget or Restart Safe Push in the overview
- **THEN** the step runs at the row of its owner, Request Review… with its popover at the slot

### Requirement: Overview: Safe Push All presses the Safe Push of each unit that waits for the user's groups

While two or more answered units of **Your move** have the step Safe Push When Approved (row 7″: every group whose
approval Patronus names missing is one the user named), the title of Your move MUST offer "Safe Push All (N)". Its press
MUST run the Safe Push of each of them, one after another as the press of its row does, and one
toast MUST name the pull requests it marked ("Safe Push When Approved of 2 pull requests"), in place of a toast per mark.

#### Scenario: Two branches wait for the user's group
- **GIVEN** the user named Code Insight, and two branches miss only its approval
- **WHEN** the user presses Safe Push All (2) in Your move
- **THEN** both pull requests open marked, nothing starts, one toast names both, and both rows wait for the approval
  [@test] tests/e2e/patronus/safe-push-when-approved.spec.ts (`should mark the pull request of every unit of Your move whose step is Safe Push When Approved by Safe Push All of the overview, told in one toast`)
  [@test] src/lib/landing-overview.test.ts (`offers Safe Push All of the answered units of Your move whose step is Safe Push When Approved, in its order`)

## REMOVED Requirements

### Requirement: Overview: Hovering or a click opens the overview

**Reason**: The overview is the Overview view of the main window: a click shows it, a hover shows the tooltip of the button.
**Migration**: "Overview: A click opens the overview as a tab".

### Requirement: Overview: Show Statistics opens the Landing view

**Reason**: Landing is the tab beside the Overview in the switcher of the views: one click shows it.
**Migration**: none.
