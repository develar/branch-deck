## ADDED Requirements

### Requirement: Safe Push When Approved: A marked pull request keeps its session watched without a window

While a session has an open pull request marked Safe Push When Approved, the app MUST keep the session watched
(`operations::armed::keep_watched`): its facts are asked as for a window, and the approval starts the Safe Push with
its window closed. Once no open pull request of it is marked, the session MUST go as a session without windows goes.

#### Scenario: Marked, then unmarked
- **WHEN** the listing has a marked open pull request, then none
- **THEN** the session has one subscriber of no window, then none
  [@test] crates/operations/src/armed_test.rs (`a_marked_pull_request_keeps_its_session_watched_until_it_is_unmarked`)

### Requirement: Safe Push When Approved: The whole stack marks the pull request of its stack branch

The Safe Push of the header of a stack that forks MUST mark the pull request of its stack branch as a branch's marks its
own, for the groups the user named; its menu offers Safe Push When Approved and Cancel Safe Push When Approved.

#### Scenario: From the header
- **GIVEN** the user named the group whose approval the whole air stack misses
- **WHEN** the user presses the Safe Push of its header and starts it from its popover
- **THEN** the pull request of `user-name/stack/air` opens marked, and the header waits for the approval
  [@test] tests/e2e/stack-island/whole-stack.spec.ts (`should open the pull request of the whole stack marked Safe Push When Approved from the header, for the group the user named`)
