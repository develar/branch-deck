## ADDED Requirements

### Requirement: The app: A stack chip with only parked descendants links to Parked

When every descendant of a stack root is parked, its row MUST replace the collapse chevron with a clickable `N parked`
badge (`data-stack="parked"`) without `aria-expanded` or a collapse tooltip; clicking it opens the Parked card if
collapsed and reveals the first parked descendant without clearing an active filter.

#### Scenario: Stack root with all descendants parked
- **GIVEN** a stack root in the main table whose descendants are all parked
- **WHEN** the user views and clicks its stack chip while the Parked card is collapsed
- **THEN** the chip shows `N parked` without a collapse chevron or `aria-expanded` and its tooltip ends with `Show in Parked`
- **AND** clicking it opens the Parked card, reveals the first parked descendant, and keeps any active filter
  [@test] tests/e2e/parked-branches/parked-branches.spec.ts (`should show a parked link without a collapse chevron when all descendants are parked, and omit the stack chip inside Parked`)

### Requirement: The app: A mixed stack chip counts active branches and links parked ones

When a stack has both active and parked descendants, the collapse chip MUST count and collapse only active branches (and
summarize only hidden active states while collapsed), with a separate clickable `· N parked` link beside it that opens
Parked and reveals the first parked descendant without toggling the collapse or clearing an active filter.

#### Scenario: Mixed stack chip collapses active branches and links parked ones
- **GIVEN** a stack with both active and parked descendants
- **WHEN** the user collapses the stack, collapses Parked, and clicks `· N parked` (also under a filter)
- **THEN** the chevron counts only active branches and its collapsed attention indicator summarizes only hidden active branches
- **AND** clicking `· N parked` opens Parked and reveals the parked descendant without toggling the stack collapse or clearing the filter
  [@test] tests/e2e/parked-branches/parked-branches.spec.ts (`should show only active branches on the stack chip of a mixed stack, link parked descendants without collapsing or clearing a filter`)

### Requirement: The app: Parked stack roots inside the Parked card show no stack chip

Stack roots rendered inside the Parked card MUST NOT render a `StackChip`, since parked stacks do not collapse.

#### Scenario: Parked stack root in Parked card
- **GIVEN** a parked stack with a parked descendant inside the Parked card
- **WHEN** the Parked card is open
- **THEN** the parked root row renders no `stack-chip`
  [@test] tests/e2e/parked-branches/parked-branches.spec.ts (`should show a parked link without a collapse chevron when all descendants are parked, and omit the stack chip inside Parked`)
