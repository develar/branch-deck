## ADDED Requirements

### Requirement: Pages: Appearance sets the look of every window

Appearance SHALL have "Look", Default · Classic · IDE (`appSettings.look`, Default by default): every window of the app
MUST show the look of the choice at once (`data-look` of the root, `useTheme`, set before the first render too); Default
is the IDE look in the app until the classic look is complete. A view of the IDE MUST show the IDE look whatever the
choice (`shownLook`).

#### Scenario: A choice of the look
- **WHEN** the user chooses Classic or IDE in Appearance
- **THEN** every window of the app shows the look of the choice at once (`data-look` of the root), and the choice is saved
  [@test] tests/e2e/settings/settings.spec.ts (`should set the look of every window from Appearance`)
  [@test] src/lib/theme.test.ts (`shows the chosen look in the app, and the look of the app for Default`)

#### Scenario: A view of the IDE
- **GIVEN** "Look" is Classic
- **WHEN** a view of the IDE shows the page
- **THEN** it shows the IDE look
  [@test] src/lib/theme.test.ts (`shows the IDE look in a view of the IDE whatever the setting`)
  [@test] tests/e2e/air/air-page.spec.ts (`a view of the IDE keeps the IDE look when Appearance → Look is Classic`)
