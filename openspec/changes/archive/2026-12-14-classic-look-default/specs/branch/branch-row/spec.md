## MODIFIED Requirements

### Requirement: Tree: The divider runs full width only between top-level units

In the classic look the divider above a row MUST run full width only between the top-level units of the table: a
stack, a lone branch, an issue family. Inside a unit it starts at the folder buttons, so a stack reads as one block and
its lanes run on past the dividers (`branchRowDivider`, `data-divider`, `bd-branch-rows`): where a long stack ends
shows as a full-width line. The IDE look draws no dividers: its rows are the tree of IntelliJ, the hovered and the
active one a rounded highlight.

#### Scenario: The dividers of a unit
- **WHEN** rows of the same unit follow each other
- **THEN** the divider starts at the folder buttons (`--bd-tree-x`) above a member of an issue family or a stack root in it
- **AND** one `--bd-family-step` further above a branch stacked on another in a family
- **AND** at the folder buttons above the other rows of a stack and the rows below a branch row (its form, its amend conflict, its commits)
  [@test] src/stores/branch-table-rows.test.ts (`runs the divider full width above each top-level unit, from the tree inside a stack or an issue family`)

#### Scenario: Between top-level units
- **WHEN** a row starts a stack, a lone branch or an issue family
- **THEN** the divider above it runs full width
  [@test] src/stores/branch-table-rows.test.ts (`runs the divider full width above each top-level unit, from the tree inside a stack or an issue family`)

### Requirement: Tree: A branch of an issue family is indented one step

A branch under the branch of its issue or under its issue row MUST be indented one step (`--bd-family-step`, 1.25rem),
with a guide over the whole row height under the icon of the row above; the lanes of a stack on it stay in the lane
column.

#### Scenario: A member of an issue family
- **WHEN** a branch is under the branch of its issue, wherever that is in the order
- **THEN** it is indented one step with a guide under the icon of the row above
- **AND** a stack on it is indented with it, its lanes inside the lane column
  [@test] src/stores/branch-sync.test.ts (`nests the branches of an issue under the issue branch, wherever it is in the order`)
  [@test] src/stores/branch-table-rows.test.ts (`indents a family member and the stack on it one level, with the lanes of the stack inside`)

### Requirement: Tree: An issue row heads the branches of an issue without a branch

An issue row without a branch of its own MUST head its branches with the issue key and their size, the members and the
stacks on them, muted: "3 branches · 12 commits"; its icon box has the size of the folder button and sits where the
folder buttons are, so the guide of its branches sits under the icon.

#### Scenario: An issue without a branch of its own
- **WHEN** the branches of an issue have no issue branch among them
- **THEN** an issue row heads them with the issue key and "3 branches · 12 commits", muted
  [@test] src/stores/branch-sync.test.ts (`heads the branches of an issue without a branch of its own with an issue row`)
  [@test] src/lib/branch.test.ts (`formats the branches and their commits in one summary`)

#### Scenario: The names line up in both looks
- **WHEN** an issue row and an issue branch head their families, in the classic or the IDE look
- **THEN** the name of the issue row stands at the names of the top-level branches, and the name of a member one
  `--bd-family-step` further in, under the issue row as under the issue branch
  [@test] tests/e2e/branch-row-layout/branch-row-layout.spec.ts (`should line the name of an issue row up with the branch names, its members one step in, in the classic look`)
  [@test] tests/e2e/branch-row-layout/branch-row-layout.spec.ts (`should line the name of an issue row up with the branch names, its members one step in, in the ide look`)

### Requirement: Row: The cells have the vertical padding of a dense list

Every cell MUST have the vertical padding `--bd-cell-y`, a token of the look: 6px in the classic look, so a row is 36px
around the 24px controls of a row (`--bd-row-control-h`); 2px in the IDE look, so a row is the 26px tree row of
IntelliJ around 22px controls.

#### Scenario: The height of a row
- **WHEN** a branch row shows
- **THEN** its cells have the padding `--bd-cell-y`, and the row is 36px in the classic look, 26px in the IDE look

### Requirement: Row: Popups and expanded rows open and close without animation, and reduced motion stops remaining transitions

Menus, tooltips, popovers, selects, comboboxes, dialogs, and expanded rows MUST open and close without animation even
under normal motion. A tooltip has the look's tokens (`--bd-tooltip-*`): a chip in the foreground colour with its
arrow (classic), the bordered popover card of IntelliJ without one (IDE). Under reduced motion
(`prefers-reduced-motion: reduce`, `src/index.css`) any remaining enter/exit animations and transitions stop while the
progress indicators keep running.

#### Scenario: Menus, tooltips, and expanded rows have no animation and reduced motion stops remaining transitions
- **WHEN** the branch context menu, more-actions dropdown menu, tooltip, or expanded branch row opens and closes under normal motion
- **THEN** each opens and closes with `animationName === "none"` (no zoom, slide, or fade)
- **AND** the tooltip is the chip of the classic look, with its arrow and no border
- **AND** under reduced motion, remaining transitions stop while progress indicators keep running
  [@test] tests/e2e/branch-row-layout/branch-row-layout.spec.ts (`should open and close menus, tooltips, and expanded rows without animation, a tooltip the chip of the classic look`)

#### Scenario: A tooltip in the IDE look
- **GIVEN** the IDE look
- **WHEN** a tooltip opens
- **THEN** it is the native popover surface of IntelliJ with a border and no arrow, without animation
  [@test] tests/e2e/branch-row-layout/branch-row-layout.spec.ts (`should style tooltips as the native popover of IntelliJ in the IDE look`)
