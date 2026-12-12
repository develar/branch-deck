## MODIFIED Requirements

### Requirement: Sources: The list shows the views and every command without a scroll

The list MUST be as high as the window lets it below the search, at most 38rem and 4rem short of the 80% of the window
under the top of the palette: in the window of the start (1024×900, and down to 720 px high) the views, Activity and
every command show without a scroll, the actions of the branch and the branches below them; a lower window scrolls the
rest. A list cut above them hides them: the scroll bars of macOS show only while a list scrolls.

#### Scenario: The window of the start
- **GIVEN** the window of the start, 1024×900, and down to 720 px high
- **WHEN** the palette opens
- **THEN** the views, Activity and every command show without a scroll, the actions of the branch and the branches
  below them
  [@test] tests/e2e/command-palette/command-palette.spec.ts (`should show the views, Activity and every command of the app without a scroll in the window of the start`)

#### Scenario: A lower window
- **WHEN** the window is lower
- **THEN** the list scrolls the rest
