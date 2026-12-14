## ADDED Requirements

### Requirement: `brd safe-push`: Its sync checks archives named by metadata

The Safe Push sync MUST check only archives named by stack, parked, or landing metadata, including their numeric name suffixes.
Explicit Sync and the app MUST retain the full archive check.

#### Scenario: An unrelated archive has no cached result
- **WHEN** Safe Push syncs a repository with unrelated cold archives
- **THEN** it rebuilds active branches without checking those archives
  [@test] crates/sync-core/src/process_budget_test.rs (`safe_push_sync_leaves_unrelated_archives_unchecked`)

#### Scenario: A declared need names an archived branch
- **WHEN** landing metadata names an archived branch with numeric archive versions
- **THEN** the sync checks that branch and its numeric versions
- **AND** unrelated archive checks do not delay the start
  [@test] crates/sync-core/src/process_budget_test.rs (`safe_push_sync_still_checks_archives_needed_for_landing`)
