## ADDED Requirements

### Requirement: The whole stack in the app: Review Remote Commits… lists what a push of the stack branch would drop

The stack branch has no row whose push button asks. While its push would drop commits of its remote branch, the menus of
the whole stack MUST offer "Review Remote Commits…": a dialog with the commits, their review, and "Replace Remote
Commits", the push of the stack branch alone over the head whose commits it lists. A refusal of the stack branch MUST
name the whole stack, never a row.

#### Scenario: Replace Remote Commits
- **GIVEN** a commit of someone else on the remote branch of the whole stack
- **WHEN** the user opens "Review Remote Commits…" and chooses "Replace Remote Commits"
- **THEN** the stack branch replaces the remote one, and the item leaves the menu
  [@test] tests/e2e/stack-island/stack-remote-commits.spec.ts (`should review the remote commits of the whole stack from its menu, and replace them with a push of its stack branch alone`)

#### Scenario: The step of the header
- **WHEN** the commits are of someone else
- **THEN** the slot (row 1″ of [Next Step](../next-step/spec.md)) is "Review Remote Commits…", never "Pick Remote
  Commits": nobody commits to a stack branch
  [@test] src/presenters/next-step.test.ts (`row 1″: takes in the commits someone else pushed to the remote branch, which a push would drop`)
