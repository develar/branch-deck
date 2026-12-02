## MODIFIED Requirements

### Requirement: Starting a Safe Push or a Dry Run: A dangling reference has the same fix

A dangling reference MUST have the same fix: the restack onto the branch of the commit that changes the use, or its
move. A dangling reference whose commit that changes the use lands in the same start (a branch built on the one that
dangles, in the whole stack or the start of a branch above it) MUST NOT refuse it: the tree the robot builds has that
change, and its fix would be the same start.

#### Scenario: A dangling reference
- **WHEN** the gate refuses a dangling reference
- **THEN** the fix is the restack onto the branch of the commit that changes the use, or its move

#### Scenario: A branch above fixes the use
- **WHEN** a branch removes a name a file still uses in its tree, and a branch built on it changes that use
- **THEN** the start of the branch alone is refused with that commit, and the start of the whole stack or of the branch above is not
  [@test] crates/trial-check/src/landing_gate_test.rs (`a_dangling_reference_a_branch_built_on_it_fixes_refuses_only_the_start_without_that_branch`)
