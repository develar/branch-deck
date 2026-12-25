## MODIFIED Requirements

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
- **WHEN** the branches of the stack are on the remote, and its stack branch stays: the sync did not build it, its push is held, or its push would drop remote commits, which "Review Remote Commits…" shows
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
