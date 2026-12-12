## MODIFIED Requirements

### Requirement: Every platform: The switcher of the views follows the repository

After the repository the row MUST hold the switcher of the views, Branches · Reviews · Landing · Overview
([Main Views](../main-views/spec.md)): where the user is, as the left side of the row says; its names MUST give way to
the icons on a narrow window.

#### Scenario: The view the user is in
- **WHEN** the user switches the view, from the switcher or the native View menu
- **THEN** the switcher after the repository says the view the user is in
  [@test] tests/e2e/landing/statistics.spec.ts (`should open from the native View menu and the landing indicator, and give the branches back as they were`)

#### Scenario: A narrow window
- **WHEN** the window is narrow
- **THEN** the names of the views give way to their icons
