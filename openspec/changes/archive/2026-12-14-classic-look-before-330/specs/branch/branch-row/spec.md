## RENAMED Requirements

- FROM: `### Requirement: Row: An expanded row opens its commits without animation`
- TO: `### Requirement: Row: An expanded row fades its commits in the classic look`
- FROM: `### Requirement: Row: Popups and expanded rows open and close without animation, and reduced motion stops remaining transitions`
- TO: `### Requirement: Row: Popups zoom in the classic look and open at once in the IDE look, and reduced motion stops every animation`

## MODIFIED Requirements

### Requirement: Name cell: The cell shows its parts in a fixed order

The name cell MUST show, in this order: the stack graph (in a table with stacks, [Tree](#tree)), the folder button
that expands the commits, the branch name with its issue keys as links, the count of its commits ("4 commits",
muted), the issue chip of a branch whose issue has no row above it, the fixup count, a mark (the archived "New", the
stack chip of a stack root), then the summary, muted. In the IDE look the folder button is the branch icon of an
IntelliJ tree row, which turns into a chevron under the pointer, on the focus and while the row is expanded (a
structural swap of the look, [UI Theme](../../../../docs/design/ui-theme.md#looks)).

#### Scenario: The structure of a row
- **WHEN** a branch row shows
- **THEN** its name cell has the folder button, the branch name, the count of its commits and then the summary, muted,
  in this order
  [@test] tests/e2e/branch-row-layout/branch-row-layout.spec.ts (`should display correct branch row structure`)

#### Scenario: The toggle of each look
- **WHEN** the user clicks the toggle of a row in the classic look, then in the IDE look
- **THEN** the commits open in both: the classic toggle is the folder, closed then open; the IDE toggle is the branch
  icon, a chevron once the row is expanded
  [@test] tests/e2e/branch-row-layout/branch-row-layout.spec.ts (`should open the commits by the folder button in the classic look and by the branch icon that turns into a chevron in the IDE look`)

#### Scenario: Issue keys in the name
- **WHEN** the branch name holds issue keys
- **THEN** they show as links
  [@test] tests/e2e/issue-navigation/issue-navigation.spec.ts (`should render issue links in branch names`)

#### Scenario: A table with stacks
- **WHEN** the table has stacks
- **THEN** the stack graph comes first, and a stack root has the stack chip as its mark ([Stacked
  Branches](../stacked-branches/spec.md#ui))
  [@test] tests/e2e/stacked-branches/stacked-branches.spec.ts (`should show the branches of a stack under their parents`)

#### Scenario: A branch with fixups
- **WHEN** a branch has fixups
- **THEN** the fixup count is a button that opens the squash of the fixups ([Squash
  Fixups](../../commit/fixups/spec.md#ui))
  [@test] tests/e2e/squash-fixups/squash-fixups.spec.ts (`should mark fixups, squash those of a branch from the fixup badge of its row and undo it`)

### Requirement: Name cell: A branch without commits has no folder button

A branch without commits and without an error MUST have no folder button. In the IDE look the slot of the toggle
holds the branch icon, so its name stands at the names of the other rows.

#### Scenario: A branch without commits
- **WHEN** a branch has no commits and no error
- **THEN** its row has no folder button

### Requirement: Row: An expanded row fades its commits in the classic look

An expanded row MUST fade its commits in, in the classic look (150ms, opacity only); in the IDE look they show at
once.

#### Scenario: A row expands
- **WHEN** the user expands a row in the classic look
- **THEN** its commits fade in (`animationName === "enter"`)
- **AND** in the IDE look they come without a fade (`animationName === "none"`)
  [@test] tests/e2e/branch-row-layout/branch-row-layout.spec.ts (`should zoom the branch menu out as it closes, fade the commits of an expanded row in and show the tooltip as a chip in the classic look, none of it under reduced motion`)
  [@test] tests/e2e/branch-row-layout/branch-row-layout.spec.ts (`should open and close menus, tooltips, and expanded rows without animation in the IDE look`)

### Requirement: Row: Popups zoom in the classic look and open at once in the IDE look, and reduced motion stops every animation

In the classic look menus, tooltips, popovers, selects, comboboxes and dialogs MUST zoom and fade in from the side
they open on and out as they close, and the accordion slides; in the IDE look they open and close at once, as IntelliJ
does (`POPUP_MOTION`, `not-ide:`). A tooltip has the look's tokens (`--bd-tooltip-*`): a chip in the foreground colour
with its arrow (classic), the bordered popover card of IntelliJ without one (IDE). Under reduced motion
(`prefers-reduced-motion: reduce`, `src/index.css`) nothing animates in or out and the remaining transitions stop,
while the progress indicators keep running.

#### Scenario: The motion of the classic look and reduced motion
- **WHEN** the branch menu closes, a tooltip opens and a row expands in the classic look
- **THEN** the menu zooms out (`exit`), the tooltip is the chip with its arrow and no border, zoomed in (`enter`), the
  commits fade in (`enter`)
- **AND** under reduced motion the menu closes without its zoom and the commits come without their fade
  [@test] tests/e2e/branch-row-layout/branch-row-layout.spec.ts (`should zoom the branch menu out as it closes, fade the commits of an expanded row in and show the tooltip as a chip in the classic look, none of it under reduced motion`)

#### Scenario: Menus and expanded rows in the IDE look
- **GIVEN** the IDE look
- **WHEN** the branch context menu, the more-actions dropdown menu or an expanded branch row opens
- **THEN** each opens with `animationName === "none"` (no zoom, slide, or fade)
- **AND** under reduced motion the remaining transitions stop while the progress indicators keep running
  [@test] tests/e2e/branch-row-layout/branch-row-layout.spec.ts (`should open and close menus, tooltips, and expanded rows without animation in the IDE look`)

#### Scenario: A tooltip in the IDE look
- **GIVEN** the IDE look
- **WHEN** a tooltip opens
- **THEN** it is the native popover surface of IntelliJ with a border and no arrow, without animation
  [@test] tests/e2e/branch-row-layout/branch-row-layout.spec.ts (`should style tooltips as the native popover of IntelliJ in the IDE look`)

### Requirement: Row: The folder button carries no accent

The folder button MUST be a ghost `icon-xs` button in `text-muted-foreground`, `text-foreground` while expanded: it repeats
on every row, so it carries no accent. The name is `text-sm font-medium` (13px in the IDE look, `--bd-row-name-text`),
the summary `text-xs text-muted-foreground`, the prefix of a subject `font-mono`, muted as the summary. The branch icon
of the IDE look is muted as the folder; its chevron is in the foreground.

#### Scenario: The folder button, the name and the summary
- **WHEN** a row shows, collapsed and expanded
- **THEN** its folder button is `text-muted-foreground`, `text-foreground` while expanded
- **AND** its name is `text-sm font-medium`, its summary `text-xs text-muted-foreground`, the prefix of a subject `font-mono`
