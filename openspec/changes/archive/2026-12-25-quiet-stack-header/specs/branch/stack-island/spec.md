## ADDED Requirements

### Requirement: Header: The header has no push while it would push nothing beyond the root

The header MUST show no push while it would push nothing beyond the root (`PushSlot.headerNone`), as a row up to date with
its remote has none; "Push with Children" of "⋯" stays, disabled with the reason. A push that empties it MUST hand its
focus to the header.

#### Scenario: The stack and its stack branch are on the remote
- **WHEN** the stack is on the remote and its stack branch has nothing to push either
- **THEN** the header has no push, and "Push with Children" says "Nothing to push: the stack is on the remote"
  [@test] tests/e2e/stack-island/stack-island.spec.ts (`should act on the whole stack with the keys of a row on the focused header: D, O, P and ⌘C, and D on the row under the pointer`)
  [@test] crates/domain-policy/src/push_slot_test.rs (`the_header_of_an_island_shows_no_push_that_can_not_run`)

#### Scenario: The branches are on the remote, the stack branch is not published
- **WHEN** the header's push put the branches of the stack on the remote, and its stack branch is neither there nor in an open pull request
- **THEN** the push leaves, the header has the focus, and "Push with Children" says "The branches of the stack are on the remote. Its stack branch goes there with the pull request or the Safe Push of the whole stack"
  [@test] tests/e2e/stack-island/stack-island.spec.ts (`should push the whole stack from the header in one push, parents first`)

#### Scenario: The branches are on the remote, the stack branch stays
- **WHEN** the branches of the stack are on the remote, and its stack branch stays: the sync did not build it, its push is held, or its push would drop remote commits it lacks
- **THEN** "Push with Children" says "The branches of the stack are on the remote." and then why the stack branch stays
  [@test] src/presenters/actions.test.ts (`says why Push with Children leaves the stack branch of the whole stack as it is, and names the children that ask first`)

#### Scenario: Only the root has commits to push
- **WHEN** only the root has commits to push
- **THEN** "Push with Children" says "Only air has commits to push: its own push sends them"

#### Scenario: The branches beyond the root ask first
- **WHEN** the only branches beyond the root with work for the remote are ones whose push drops remote commits, which ask first in their rows (`NothingBeyond::AskFirst`), whether the root has commits of its own or not
- **THEN** "Push with Children" names the branches that ask first: "login and oauth ask first in their rows: the push drops remote commits"
  [@test] src/presenters/actions.test.ts (`says why Push with Children leaves the stack branch of the whole stack as it is, and names the children that ask first`)
  [@test] crates/domain-policy/src/actions_test.rs (`push_with_children_pushes_more_than_the_branch_or_says_what_it_lacks`)

#### Scenario: Merged Safe Pushes landed every branch of the stack
- **WHEN** merged Safe Pushes landed every branch of the stack, its stack branch held too
- **THEN** the header has no push, and "Push with Children" says "Landed in master with deploy and side-test: nothing of air and its children is left to push"
  [@test] tests/e2e/stack-island/stack-island.spec.ts (`should hold the push of the whole stack branch once every branch of the stack landed, and push what is left without the landed ones`)

### Requirement: Header: The header has no push while a Safe Push runs in the stack

The header MUST show no push while a Safe Push runs in the stack; "Push with Children" of "⋯" is disabled with the reason
of the hold.

#### Scenario: The Safe Push of runtime runs
- **WHEN** the Safe Push of runtime runs in the stack
- **THEN** the header has no push, and "Push with Children" says "A Safe Push of runtime is running: it lands 2 commits of air with it"
  [@test] tests/e2e/stack-island/stack-island.spec.ts (`should say what the stack holds in the header, each state a way to its first branch`)

### Requirement: Header: The keys of a row work on the focused header

D, O, P and ⌘C (Ctrl+C elsewhere) on the focused header MUST run on the whole stack what they run on a focused row:
"Review Whole Stack", "Open Pull Request #12", "Push with Children", "Copy Full Branch Name" of its stack branch. A
disabled one says why in a toast. D reviews the row under the pointer instead, as everywhere.

#### Scenario: The keys on the header
- **GIVEN** the header has the focus, and the whole stack has the open pull request #12
- **WHEN** the user presses ⌘C, O, D and P
- **THEN** `user-name/stack/air` is copied, #12 opens, the review of the whole stack opens, and the stack is pushed
- **AND** D with the pointer on the row of bazel reviews bazel
  [@test] tests/e2e/stack-island/stack-island.spec.ts (`should act on the whole stack with the keys of a row on the focused header: D, O, P and ⌘C, and D on the row under the pointer`)

### Requirement: Header: Review Changes reviews the whole stack

The header MUST have the Review Changes button of a row, which opens the review of the whole stack, shown on hover and focus
as [in a row](../branch-row/spec.md#requirement-actions-cell-review-changes-shows-on-hover-and-focus).

#### Scenario: Review Changes of the header
- **WHEN** the user points at the header and presses Review Changes
- **THEN** the review of the whole stack opens, and the island stays as it is
  [@test] tests/e2e/stack-island/stack-island.spec.ts (`should show Review Changes of a row and of the header only on hover and focus, its room kept, and review the whole stack from the header`)

## MODIFIED Requirements

### Requirement: Header: The header ends with the Actions cell of a branch row

The header MUST end with the Actions cell of a branch row, for the whole stack, its push, Safe Push slot, Review Changes
and "⋯" in the columns of the rows' ([Branch columns](../../../../docs/design/ui-theme.md#branch-columns)), also while
its push or its slot is empty.

#### Scenario: The header's slot is empty
- **GIVEN** a Safe Push runs in the stack, so the header's slot is empty
- **WHEN** the table and the island show
- **THEN** the Safe Push slot, Review Changes and "⋯" of the header stand in the columns of the rows' Actions cells
  [@test] tests/e2e/stack-island/stack-island.spec.ts (`should line up the columns of the table, the island and its header, whatever each card shows`)

### Requirement: Header: While a Safe Push runs in the stack the header offers no Safe Push

While a Safe Push runs in the stack (each one lands the root) the header MUST offer no push and no Safe Push, the landing
line and the count or the chip of the robot saying why; but
the restart of the robot of the whole stack where it helps (row 1‴ of [Next Step](../next-step/spec.md#the-table)).

#### Scenario: The Safe Push of a branch of the stack runs
- **WHEN** the Safe Push of runtime runs in the stack
- **THEN** the header has no push, and its slot offers no Safe Push
- **AND** the landing line and "4 landing" say why
  [@test] tests/e2e/stack-island/stack-island.spec.ts (`should say what the stack holds in the header, each state a way to its first branch`)

#### Scenario: The branches it holds and doesn't land
- **WHEN** a Safe Push runs in the stack and holds branches it doesn't land
- **THEN** the header counts them as waiting, "2 waiting"
  [@test] tests/e2e/stack-island/stack-island.spec.ts (`should say what the stack holds in the header, each state a way to its first branch`)

#### Scenario: The robot of the whole stack runs on an older stack branch
- **GIVEN** the robot of the whole stack runs on an older commit of the stack branch, the remote lacking its newest one
- **WHEN** the header shows
- **THEN** its slot offers "Restart Safe Push", which cancels the robot, pushes the stack branch and restarts it
  [@test] tests/e2e/stack-island/whole-stack.spec.ts (`should offer the restart of the running robot of the whole stack in the header's slot once its stack branch changed since, and run it from there`)

## REMOVED Requirements

### Requirement: Header: The push stays disabled while it would push nothing beyond the root

**Reason**: replaced by the requirements of this change.

### Requirement: Header: The push stays disabled while a Safe Push runs in the stack

**Reason**: replaced by the requirements of this change.
