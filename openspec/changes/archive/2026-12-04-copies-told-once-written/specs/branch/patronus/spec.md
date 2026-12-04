## ADDED Requirements

### Requirement: Code-owner review: The check reads a tip once its copy is written

The tip the readiness of a branch is asked with MUST be a commit other git processes read: a sync MUST tell a copy
(`CommitSynced`), which the row and its readiness take, only once the writer of its branch ended, and the progress of
the row MUST count each commit as it is copied (`CommitCopied`).

#### Scenario: A Safe Push pressed while a sync rebuilds its branch
- **WHEN** the sync of Update Project rebuilds a branch whose Safe Push waits behind it, and the session asks the review
  check of the tip its row shows
- **THEN** the tip is a copy the writer of the sync already ended, its `git log` reads it, and the start goes on with the
  answer of Patronus, never a "bad object" that asks to confirm
  [@test] crates/sync-core/src/branch_processor_test.rs (`a_copy_is_told_once_another_git_process_reads_it`)
  [@test] crates/repository-model/src/table_test.rs (`the_events_of_a_sync_build_the_rows_of_the_table`)
  [@test] tests/e2e/patronus/patronus-actions.spec.ts (`should start the Safe Push pressed during Update Project once the sync of the update rebuilt the branch: one push of the rebuilt branch, one start`, `should start the Safe Push pressed during the fetch of Update Project once its sync rebuilt the branch: one push of the rebuilt branch, one start`)
