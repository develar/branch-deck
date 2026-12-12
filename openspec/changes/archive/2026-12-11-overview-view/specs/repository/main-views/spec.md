## ADDED Requirements

### Requirement: Switching: The landing indicator shows the Overview

A click on the landing indicator of the header SHALL show the Overview view.

#### Scenario: The landing indicator
- **WHEN** the user clicks the landing indicator of the header
- **THEN** the Overview view shows, Overview pressed in the switcher
  [@test] tests/e2e/landing/statistics.spec.ts (`should open from the native View menu and the landing indicator, and give the branches back as they were`)

## MODIFIED Requirements

### Requirement: Switching: The switcher in the title bar shows the view

The switcher after the repository in the title bar (Branches · Reviews · Landing · Overview, one option set: the stock
`ToggleGroup`) SHALL show the view, the shown one pressed.

#### Scenario: The shown view is pressed
- **WHEN** a view shows
- **THEN** its option of the switcher after the repository in the title bar is pressed
  [@test] tests/e2e/landing/statistics.spec.ts (`should open from the native View menu and the landing indicator, and give the branches back as they were`)

### Requirement: Switching: A click, the keys, the menus and the palette switch the view

A click, ⌘1 to ⌘4 of the native View menu, ☰ View → Branches / Reviews / Landing / Overview with Ctrl+1 to Ctrl+4 of
a custom title bar, and the palette's Views SHALL switch the view.

#### Scenario: The native View menu
- **WHEN** the user presses ⌘1, ⌘2, ⌘3 or ⌘4 of the native View menu
- **THEN** the view switches to Branches, Reviews, Landing or Overview
  [@test] tests/e2e/landing/statistics.spec.ts (`should open from the native View menu and the landing indicator, and give the branches back as they were`)
  [@test] src/lib/main-menu.test.ts (`maps the accelerators of the native menu to their commands`)

#### Scenario: A custom title bar
- **GIVEN** a custom title bar
- **WHEN** the user presses Ctrl+1 to Ctrl+4, or chooses ☰ View → Branches / Reviews / Landing / Overview
- **THEN** the view switches
  [@test] tests/e2e/landing/statistics.spec.ts (`should open from Ctrl+3 and from View → Landing of ☰, and come back by Ctrl+1`)
  [@test] tests/e2e/reviews/reviews.spec.ts (`should open Reviews by its keys of a custom title bar: Ctrl+2`)

#### Scenario: A click and the palette
- **WHEN** the user clicks a view of the switcher, or chooses one of the palette's Views
- **THEN** the view switches
  [@test] tests/e2e/landing/statistics.spec.ts (`should change the view only by the user: a sync keeps it, a reveal of a branch shows the branches`)

### Requirement: Landing: Plan and Statistics are its sections, the plan first

Landing MUST have two sections, Plan (the plan of what goes into master ahead,
[Landing Plan](../../branch/landing-plan/spec.md)) and Statistics (how the Safe Pushes went back), switched by the
option set after its heading; every start of the window shows Plan first, and only the user changes the section (the
switch, a Status cell that opens an edge of the plan). Another view keeps the section.

#### Scenario: The switch of the sections
- **WHEN** the user opens Landing, presses Statistics, then Plan
- **THEN** the plan shows first, then the statistics, then the plan
  [@test] tests/e2e/landing/landing-plan.spec.ts (`should switch between Plan and Statistics, and keep the section while another view shows`)

#### Scenario: Another view keeps the section
- **GIVEN** the Statistics of Landing show
- **WHEN** the user shows the Overview, then Landing
- **THEN** the Statistics of Landing show
  [@test] tests/e2e/landing/landing-plan.spec.ts (`should switch between Plan and Statistics, and keep the section while another view shows`)

## REMOVED Requirements

### Requirement: Switching: Show Statistics of the landing overview shows Landing

**Reason**: The overview is a view of its own, beside Landing in the switcher; it has no Show Plan and no Show Statistics.
**Migration**: "Switching: The landing indicator shows the Overview".
