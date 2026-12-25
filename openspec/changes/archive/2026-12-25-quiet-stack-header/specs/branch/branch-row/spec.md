## ADDED Requirements

### Requirement: Actions cell: Review Changes shows on hover and focus

The Review Changes button of a row, before "⋯", MUST show only while the row is hovered, holds the focus, is active or
selected, and always where nothing hovers (a touch screen): the same icon on every row says nothing. Its room MUST stay,
so no button moves. It does what D does.

#### Scenario: A row at rest, hovered, focused
- **WHEN** the pointer comes to a row, or the focus is in it
- **THEN** its Review Changes shows, the one of every other row stays hidden, and "⋯" stays where it was
  [@test] tests/e2e/stack-island/stack-island.spec.ts (`should show Review Changes of a row and of the header only on hover and focus, its room kept, and review the whole stack from the header`)
