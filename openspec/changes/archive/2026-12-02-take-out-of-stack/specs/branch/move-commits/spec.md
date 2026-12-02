## MODIFIED Requirements

### Requirement: Drag and drop: The unstack zone makes a stacked branch a root

The stack-off zone of the drag bar MUST take one dragged branch out of its stack as its menu offers it
([Stack Parents](../stack-parents/spec.md#app)): Take Out of Stack of a branch others are stacked on, the root of a
stack included, else Unstack of a stacked branch; no zone for a lone root.

#### Scenario: A stacked branch dropped on the stack-off zone
- **WHEN** the user drops a stacked branch on the stack-off zone
- **THEN** it becomes a root; the branches stacked on it stay in the stack, on its parent
  [@test] src/lib/branch-drop.test.ts (`takes one dragged branch others are stacked on out of its stack, root too, unstacks a stacked leaf, and shows no zone for a lone root`)

### Requirement: Drag and drop: A target that can't take the drag says why

A target that can't take the drag now MUST show and say why instead of its label, with the reason of the menu; the
pointer shows no drop there (`data-drop-target="refused"`), and a row or a card that refuses is not highlighted.

#### Scenario: A branch that can't be parked now
- **WHEN** a dragged branch can't be parked now
- **THEN** the park target says why instead of its label ("Cannot park docs: A Safe Push of docs is running…")
- **AND** the pointer shows no drop there (`data-drop-target="refused"`), and a row or a card that refuses is not highlighted
  [@test] tests/e2e/parked-branches/parked-branches.spec.ts (`should park a branch dragged onto the header of the Parked card, and unpark a stack by its root, never by a branch parked with it`)

#### Scenario: A stack that would be a cycle
- **WHEN** a dragged branch would be stacked on a branch stacked on it
- **THEN** the chip says why ("Cannot stack auth on oauth: oauth is stacked on it")
  [@test] tests/e2e/stacked-branches/stacked-branches.spec.ts (`should stack a dragged branch dropped on the Stack on chip of a row, refuse a cycle there, and unstack it on the stack-off zone`)
