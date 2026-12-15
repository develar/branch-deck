## RENAMED Requirements

- FROM: `### Requirement: Switching: The landing indicator shows the Overview`
- TO: `### Requirement: Switching: The landing indicator opens Landing at Now`
- FROM: `### Requirement: Landing: Plan and Statistics are its sections, the plan first`
- TO: `### Requirement: Landing: Now, Plan and Statistics are its sections, Now first`

## MODIFIED Requirements

### Requirement: Switching: The switcher in the title bar shows the view

The switcher after the repository in the title bar (Branches · Reviews · Landing, one option set: the stock
`ToggleGroup`) SHALL show the view, the shown one pressed.

#### Scenario: The shown view is pressed
- **WHEN** a view shows
- **THEN** its option of the switcher after the repository in the title bar is pressed
  [@test] tests/e2e/landing/statistics.spec.ts (`should open from the native View menu and the landing indicator, and give the branches back as they were`)

### Requirement: Switching: A click, the keys, the menus and the palette switch the view

A click, ⌘1 to ⌘3 of the native View menu, ☰ View → Branches / Reviews / Landing with Ctrl+1 to Ctrl+3 of a custom
title bar, and the palette's Views SHALL switch the view.

#### Scenario: The native View menu
- **WHEN** the user presses ⌘1, ⌘2 or ⌘3 of the native View menu
- **THEN** the view switches to Branches, Reviews or Landing
  [@test] tests/e2e/landing/statistics.spec.ts (`should open from the native View menu and the landing indicator, and give the branches back as they were`)
  [@test] src/lib/main-menu.test.ts (`maps the accelerators of the native menu to their commands`)

#### Scenario: A custom title bar
- **GIVEN** a custom title bar
- **WHEN** the user presses Ctrl+1 to Ctrl+3, or chooses ☰ View → Branches / Reviews / Landing
- **THEN** the view switches
  [@test] tests/e2e/landing/statistics.spec.ts (`should open from Ctrl+3 and from View → Landing of ☰, and come back by Ctrl+1`)
  [@test] tests/e2e/reviews/reviews.spec.ts (`should open Reviews by its keys of a custom title bar: Ctrl+2`)

#### Scenario: A click and the palette
- **WHEN** the user clicks a view of the switcher, or chooses one of the palette's Views
- **THEN** the view switches
  [@test] tests/e2e/landing/statistics.spec.ts (`should change the view only by the user: a sync keeps it, a reveal of a branch shows the branches`)

### Requirement: Switching: The landing indicator opens Landing at Now

A click on the landing indicator of the header SHALL show Landing in its Now section, even when another Landing section
was selected.

#### Scenario: The landing indicator
- **WHEN** the user clicks the landing indicator of the header
- **THEN** Landing shows in its Now section
  [@test] tests/e2e/landing/statistics.spec.ts (`should open from the native View menu and the landing indicator, and give the branches back as they were`)

### Requirement: Landing: Now, Plan and Statistics are its sections, Now first

Landing MUST have three sections: Now (the work on its way into master), Plan (what goes into master ahead), and
Statistics (how the Safe Pushes went back), switched by the option set after its heading. The first show of Landing in
every window session MUST select Now; only the user changes the section, and another view keeps it.

#### Scenario: The switch of the sections
- **WHEN** the user opens Landing, then selects Plan and Statistics
- **THEN** Now shows first, then the plan, then the statistics
  [@test] tests/e2e/landing/landing-plan.spec.ts (`should show Now first, switch between Plan and Statistics, and keep the section while another view shows`)

#### Scenario: Another view keeps the section
- **GIVEN** the Statistics of Landing show
- **WHEN** another view shows, then Landing
- **THEN** the Statistics of Landing show
  [@test] tests/e2e/landing/landing-plan.spec.ts (`should show Now first, switch between Plan and Statistics, and keep the section while another view shows`)