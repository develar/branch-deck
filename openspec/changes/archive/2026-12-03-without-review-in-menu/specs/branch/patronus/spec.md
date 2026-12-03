## ADDED Requirements

### Requirement: Safe Push without review: Patronus › of the menu has it below Safe Push With Profile…

"Patronus ›" of the branch menu MUST offer "Safe Push Without Review…" wherever the pull request dialog does (row 7, and
row 11 while GitHub lists no pull request), below "Safe Push With Profile…", which keeps its own state (at row 7
disabled with the missing approvals): the same item, the same hover, the same popover at the row's slot.

#### Scenario: The menu of row 7
- **GIVEN** the approvals of a branch are missing and it has no open pull request
- **WHEN** the user opens "Patronus ›" of its menu and chooses "Safe Push Without Review…"
- **THEN** "Safe Push With Profile…" above it is disabled with "Code owners must approve in a pull request: IJPL Code
  Platform", and the popover of the Safe Push without review opens at the row's slot, the Emergency profile among its
  choices
  [@test] tests/e2e/next-step/next-step.spec.ts (`should start with the emergency profile from Safe Push Without Review… of Patronus › in the menu`)
