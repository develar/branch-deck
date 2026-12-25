## ADDED Requirements

### Requirement: The Safe Push of the whole stack in the app: Commits that left the stack do not hold it

Commits of the user that left the stack for another branch of theirs MUST NOT refuse its Safe Push, although its remote
branch still has them. The popover MUST say where they are: "2 commits moved to signing: the push takes them off the
remote branch, nothing is lost."

#### Scenario: Commits taken out of a pushed stack
- **GIVEN** the remote branch of the whole stack with two commits that are now the branch signing
- **WHEN** the user starts the Safe Push of the whole stack
- **THEN** the popover says that they moved to signing, and the start pushes the stack branch and starts the robot
  [@test] tests/e2e/stack-island/stack-remote-commits.spec.ts (`should start the Safe Push of a whole stack whose commits moved to another branch, saying where they are`)
  [@test] crates/sync-core/src/commit_homes_test.rs (`commits_that_left_a_stack_moved_to_their_branch`)
