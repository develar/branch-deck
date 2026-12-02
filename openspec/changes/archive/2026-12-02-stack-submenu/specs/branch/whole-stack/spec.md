## MODIFIED Requirements

### Requirement: The whole stack in the app: One builder lists the actions of the whole stack

One builder MUST list the actions of the whole stack (`getWholeStackMenuItems`), which the "⋯" of the stack island
renders, the menu of every branch of the stack in the section "Whole Stack" of "Stack ›", the root's whole stack (so
their previews too), and the title bar and "⋯" of the review of the whole stack ([Branch Review](../branch-review/spec.md#title-bar-footer-and-actions)):
every branch is a piece of it, for a small stack without an island as for an island.

#### Scenario: Whole Stack › on every branch of the stack
- **WHEN** the menu of a branch of a stack opens
- **THEN** its "Stack ›" holds the root's whole stack in the section "Whole Stack", and a branch of no stack has no "Stack ›"
  [@test] src/hooks/useBranchContextActions.test.ts (`has the section of the root's whole stack on every branch of the stack, none on a branch of no stack`)

#### Scenario: The surfaces of the whole stack
- **WHEN** the user opens the "⋯" of the island, the root's menu, or the menu of a branch of the stack
- **THEN** each lists the same actions of the whole stack, such as "Review Whole Stack", which opens the review of its stack branch
  [@test] tests/e2e/stack-island/whole-stack.spec.ts (`should review the whole stack in the window of its stack branch, from the island's menu, the root's menu and the menu of a branch of it`)
