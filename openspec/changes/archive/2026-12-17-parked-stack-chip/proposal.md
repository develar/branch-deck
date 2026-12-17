# Parked Stack Chip

## Why

A stack root whose descendants are partly or wholly parked kept showing a collapse chevron with the total count of active and parked branches (`v N branches`). When every descendant was parked, clicking the chevron did nothing; in a mixed stack the count and collapsed attention badge included branches already moved into the Parked card; and inside the Parked card itself a parked stack root rendered a broken collapse chevron. Clicking a reveal for a parked branch also failed to open a collapsed Parked card and cleared the active branch filter.

## What Changes

- **branch/parked-branches**:
  - When all descendants of a stack root are parked, replace the collapse chevron with a clickable `N parked` badge (`data-stack="parked"`) that opens the Parked card if collapsed and reveals the first parked descendant without clearing an active filter.
  - When a stack has both active and parked descendants, count and collapse only active branches on the chevron (summarizing only hidden active states when collapsed) and render a separate clickable `· N parked` link beside it.
  - Do not render `StackChip` on stack roots inside the Parked card.
  - Expanding a reveal target opens a collapsed Parked card and preserves any active branch filter when the target lives in Parked.
