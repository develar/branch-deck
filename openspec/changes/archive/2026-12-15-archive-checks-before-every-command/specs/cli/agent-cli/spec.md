## RENAMED Requirements

- FROM: `### Requirement: `brd safe-push`: Its sync checks archives named by metadata`
- TO: `### Requirement: The sync before a command checks archives named by metadata`

## MODIFIED Requirements

### Requirement: The sync before a command checks archives named by metadata

The sync that `brd push`, `brd safe-push`, `brd land`, `brd request-review`, `brd pick`, `brd shown` and a rewrite run
first MUST check only the archived branches that stack, parked or landing metadata names, including their numeric name
suffixes. `brd sync` and the app MUST keep the full archive check.

#### Scenario: An unrelated archive has no cached result
- **WHEN** a command syncs a repository with unrelated cold archives
- **THEN** it builds the branches without checking those archives
- **AND** a full sync checks them
  [@test] crates/sync-core/src/process_budget_test.rs (`the_sync_before_a_command_leaves_unrelated_archives_unchecked`)

#### Scenario: A declared need names an archived branch
- **WHEN** landing metadata names an archived branch with numeric archive versions
- **THEN** the sync checks that branch and its numeric versions
- **AND** unrelated archive checks do not delay the command
  [@test] crates/sync-core/src/process_budget_test.rs (`the_sync_before_a_command_still_checks_archives_needed_for_landing`)
