## ADDED Requirements

### Requirement: Page: A view of the IDE shows the IDE look

The page MUST report that it runs in a view of the IDE before its main runs (`setLookHost` of `startAirPage`), so its
first render and every later one show the IDE look (`data-look="ide"`), whatever Settings → Appearance → Look says.

#### Scenario: Look is Classic
- **GIVEN** Settings → Appearance → Look is Classic
- **WHEN** the user chooses it in the Settings view of the IDE
- **THEN** the Settings view and the tool window keep the IDE look
  [@test] tests/e2e/air/air-page.spec.ts (`a view of the IDE keeps the IDE look when Appearance → Look is Classic`)
