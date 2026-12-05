## MODIFIED Requirements

### Requirement: Update: The preview of a sync decides as the update does

The preview of every sync and the update MUST make the same decision, so the header shows such an update as clean. A
cached check that asked the merged pull requests MUST hold only while they answer alike, and a listing with other ones
MUST sync again when the last check asked them. A run whose check has not asked them yet MUST pair with those of the
last listing, also of one that came while it ran.

#### Scenario: An update clean by leaving out landed commits
- **WHEN** an update is clean only by leaving out the proven commits or the candidates
- **THEN** the preview of the sync makes the same decision and the header shows the update as clean

#### Scenario: Other merged pull requests
- **WHEN** the merged pull requests a cached check asked answer otherwise, or a listing brings others after a check
  that asked them
- **THEN** the check runs again, and the session syncs again once; a check that asked nothing syncs nothing
  [@test] crates/git-ops/src/landed_by_pull_request_test.rs (`a_cached_preview_that_asked_is_checked_again_with_other_facts`)
  [@test] crates/repository-model/src/session_test.rs (`a_listing_with_other_merged_pull_requests_syncs_again_when_the_last_check_asked_them`)

#### Scenario: A listing during a run before its check asked
- **WHEN** a listing with other merged pull requests comes while a sync runs, before its update check asked them (the
  first sync of a session, which starts before the first listing)
- **THEN** the check pairs with those of that listing, and the session syncs no more for it
  [@test] crates/repository-model/src/session_test.rs (`a_listing_during_a_run_before_its_check_asked_is_the_one_its_check_pairs_with`)
