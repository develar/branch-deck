## ADDED Requirements

### Requirement: App: The search of the app fixes the conflicts only

The search of the app MUST fix the conflicts only: it MUST read no dangling reference, in the check of the grouping,
after the conflicts or in a check of a component, and fix none. Its view of a conflict offers the component of its
branch, and the landing gate proves a dangling reference before a Safe Push; `brd check --fix` fixes the dangling
references too. Each line of its progress MUST be in the log at `info`.

#### Scenario: A conflict and a dangling reference of another branch
- **GIVEN** a branch that conflicts, and a dangling reference that a move of another branch's commit fixes
- **WHEN** the app looks for the fix
- **THEN** the fix fixes the conflict and has no step for the dangling reference, and the search is complete
- **AND** its git reads neither the changes of the built branches nor their blobs for dangling references
  [@test] crates/trial-check/src/conflict_fix_test.rs (`the_search_of_the_app_fixes_the_conflicts_only_and_reads_no_dangling_reference`)

## MODIFIED Requirements

### Requirement: Verification and choice: The conflicts are fixed before the dangling references

The search of `brd check --fix` MUST fix the conflicts before the dangling references, each in build order (parents
first); a fix builds on the fixes before it.

#### Scenario: Conflicts and dangling references
- **GIVEN** conflicts and dangling references
- **WHEN** the search of `brd check --fix` runs
- **THEN** it fixes the conflicts first, each in build order, parents first, each fix built on the fixes before it
- **AND** then the dangling references
  [@test] crates/trial-check/src/conflict_fix_test.rs (`a_dangling_reference_moves_the_removal_to_the_branch_that_fixes_the_use`)

### Requirement: Verification and choice: A trial of a conflict looks for no dangling reference

A trial of a conflict MUST look for no dangling reference, so a dangling reference never fails it; in the search of
`brd check --fix` the dangling references of the plan so far are read once the conflicts are done and time is left
(no build again), then searched.

#### Scenario: The dangling references after the conflicts
- **WHEN** the conflicts of the search of `brd check --fix` are done and time is left
- **THEN** the dangling references of the plan so far are read without a build again, then searched
- **AND** no trial of a conflict failed on a dangling reference
  [@test] crates/trial-check/src/conflict_fix_test.rs (`a_dangling_reference_moves_the_removal_to_the_branch_that_fixes_the_use`)
