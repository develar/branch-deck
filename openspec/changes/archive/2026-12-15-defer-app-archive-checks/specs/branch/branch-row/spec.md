## ADDED Requirements

### Requirement: Archived table: App Sync defers unrelated checks

App Sync MUST finish without waiting for unrelated archive checks. It MUST check archives required by stack, parked, or landing metadata first.
Background checks MUST use the baseline read by that Sync and update the archive table without starting another Sync.

#### Scenario: An unrelated archive has no cached result
- **WHEN** the app syncs a repository with unrelated archives
- **THEN** Sync finishes before those archive checks run
- **AND** their later results update the archive table while Sync stays idle
  [@test] crates/sync-core/src/deferred_archives_test.rs (`app_sync_defers_unrelated_archives_without_scanning_them`)
  [@test] crates/repository-model/src/session_test/archive_test.rs (`archive_results_update_the_table_after_sync_has_finished`)

#### Scenario: Metadata requires an archive check
- **WHEN** landing metadata names an archived branch
- **THEN** Sync checks that archive before it finishes and defers unrelated checks
  [@test] crates/sync-core/src/deferred_archives_test.rs (`app_sync_checks_required_archives_before_deferring_the_rest`)

#### Scenario: A new Sync starts or the session closes
- **WHEN** a new Sync starts or the session closes
- **THEN** the previous background reporter stops accepting results
  [@test] crates/repository-model/src/session_test/archive_test.rs (`a_new_sync_cancels_the_previous_archive_reporter`, `closing_the_session_cancels_its_archive_reporter`)

#### Scenario: The user deletes an archive during its check
- **WHEN** a result arrives after the user deleted its archive
- **THEN** the result does not restore that archive
  [@test] crates/repository-model/src/session_test/archive_test.rs (`a_background_result_never_restores_a_deleted_archive`)

### Requirement: Archived table: Completed checks survive interruption

The detector MUST save every completed check when its reporter interrupts the scan, and MUST save the checks of a long
scan as it goes, a fixed number at a time, with one write for a short scan. It MUST serialize writes.
A later scan MUST reuse those saved results when they remain valid.

#### Scenario: The session stops accepting results
- **WHEN** a reporter interrupts detection after a completed check
- **THEN** that check has a detection note once the detection returns the error
- **AND** a later scan reports it without another history check
  [@test] crates/branch-integration/src/detection_checkpoint_test.rs (`a_completed_detection_stays_cached_when_its_reporter_interrupts_the_scan`)

#### Scenario: A long scan
- **WHEN** a scan checks one archive more than a checkpoint holds
- **THEN** it writes the detection notes twice, and every check has its note
  [@test] crates/branch-integration/src/detection_checkpoint_test.rs (`a_long_detection_writes_its_results_every_checkpoint`)

## MODIFIED Requirements

### Requirement: Archived table: A branch without an integration result says Not checked

After its checks finish, an archive without an integration result MUST show "Not checked" with the dashed circle and its tooltip.
The session MUST keep these names in `ArchivedSection.unchecked`, so a reload shows the same status.
Pending background checks MUST keep their loading state. A later result replaces that state.

#### Scenario: The detection failed
- **WHEN** a sync and its background checks finish without an integration result for an archived branch
- **THEN** it shows "Not checked" with the dashed circle and its tooltip, and its commits still expand
- **AND** a later result replaces it
  [@test] src/stores/archived-branches.test.ts (`shows the branches the session names unchecked as unknown, the others without a result as placeholders`)
  [@test] crates/repository-model/src/state_test.rs (`the_archived_branches_a_run_reported_no_integration_of_are_unchecked_in_its_table`)

#### Scenario: A background scan ends without a result
- **WHEN** a background scan ends without reporting a pending archive
- **THEN** that archive changes from its loading state to Not checked
  [@test] crates/repository-model/src/session_test/archive_test.rs (`an_unfinished_background_check_becomes_unchecked_when_the_scan_ends`)

#### Scenario: A reload of a warm window
- **GIVEN** a window that started on the frame of an earlier run saw the first sync end without a result for an archived
  branch
- **WHEN** the window reloads, its page catching up from the same seed
- **THEN** the branch shows "Not checked", not a spinner: the patch of the run, the catch-up and the frame of the warm
  start carry the unchecked names, and a failed run restores the ones before it
  [@test] src/model/store.test.ts (`shows an archived branch whose detection did not report as not checked after a reload that ends no run: the section says it`)
