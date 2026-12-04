## MODIFIED Requirements

### Requirement: Opening: The main window comes to the front with the focus in the search

The main window MUST come to the front and open the palette with the focus in its search, also at the first open,
which loads the dialog, a chunk the start of the window does not load.

#### Scenario: The palette opens
- **WHEN** the palette is opened
- **THEN** the main window comes to the front
- **AND** the palette opens with the focus in its search
  [@test] tests/e2e/command-palette/command-palette.spec.ts (`should open from ⌘K of the native menu, list every source and give the focus back on Escape`)
  [@test] tests/e2e/command-palette/command-palette.spec.ts (`should open from Ctrl+K and from View → Command Palette… of ☰, and run Update Project and Check for Updates…`)

#### Scenario: The first open loads the dialog
- **GIVEN** the palette was not opened since the window loaded its page
- **WHEN** the palette is opened
- **THEN** nothing shows and the focus stays where it was until the dialog loaded
- **AND** then the palette opens with the focus in its search and the actions of the branch at hand when it was opened,
  and Escape gives the focus back where it was
  [@test] tests/e2e/command-palette/command-palette.spec.ts (`should load its dialog at the first Ctrl+K, not at the start, and open with the focus in the search, giving it back on Escape`)
