## MODIFIED Requirements

### Requirement: Push Up to Here: It says why it can't, with a link to the branch in the way

It MUST say why it can't, in the words of the reason Rust gives, with a link that shows the branch in the way; the
menu item is disabled with the reason.

#### Scenario: An ancestor blocked or failed to sync
- **WHEN** an ancestor is blocked or failed to sync
- **THEN** it says "auth can't be pushed: blocked by core", with a link that shows the branch in the way
  [@test] crates/domain-policy/src/push_test.rs (`push_up_to_here_pushes_the_ancestors_whole_and_stops_at_what_cant_go`)

#### Scenario: An ancestor whose push drops remote commits
- **WHEN** the push of an ancestor drops remote commits
- **THEN** it says "The remote branch of auth has 2 commits that auth lacks: a push drops them": it
  asks first in its own row
  [@test] crates/domain-policy/src/push_test.rs (`push_up_to_here_pushes_the_ancestors_whole_and_stops_at_what_cant_go`)

#### Scenario: A branch a running Safe Push lands
- **WHEN** a running Safe Push lands a branch of the push
- **THEN** it says why, and the menu item is disabled with the reason

#### Scenario: A parked branch or one built on it
- **WHEN** the branch is parked or built on a parked branch
- **THEN** it says so in the words of its push button ("Parked: Unpark it to push", "Built on parked core: Unpark core
  to push", [Parked Branches](../parked-branches/spec.md#the-app)), and the menu item is disabled with the reason
  [@test] tests/e2e/parked-branches/parked-branches.spec.ts (`should park a branch from its menu with a note, leave it out of every move, and take the park back with Undo`, `should park a stack root with the branches built on it, edit its note and unpark it from the menus`)
