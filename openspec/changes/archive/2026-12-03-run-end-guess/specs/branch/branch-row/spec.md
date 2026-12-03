## MODIFIED Requirements

### Requirement: Archived table: A branch without an integration result says Not checked

A branch the run that committed the table reported no integration for (its detection failed) MUST show "Not checked"
with the dashed circle, muted, and the tooltip "Integration could not be checked, see the log", instead of spinning
until the next sync; its commits still expand. The session MUST say it (`ArchivedSection.unchecked`, set as the run
commits), so a reload says it too. A later result replaces it.

#### Scenario: The detection failed
- **WHEN** a sync finished without an integration result for an archived branch
- **THEN** it shows "Not checked" with the dashed circle and its tooltip, and its commits still expand
- **AND** a later result replaces it
  [@test] src/stores/archived-branches.test.ts (`shows the branches the session names unchecked as unknown, the others without a result as placeholders`)
  [@test] crates/repository-model/src/state_test.rs (`the_archived_branches_a_run_reported_no_integration_of_are_unchecked_in_its_table`)

#### Scenario: A reload of a warm window
- **GIVEN** a window that started on the frame of an earlier run saw the first sync end without a result for an archived
  branch
- **WHEN** the window reloads, its page catching up from the same seed
- **THEN** the branch shows "Not checked", not a spinner: the patch of the run, the catch-up and the frame of the warm
  start carry the unchecked names, and a failed run restores the ones before it
  [@test] src/model/store.test.ts (`shows an archived branch whose detection did not report as not checked after a reload that ends no run: the section says it`)
