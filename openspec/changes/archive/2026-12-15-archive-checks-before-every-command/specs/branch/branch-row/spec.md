## MODIFIED Requirements

### Requirement: Archived table: Initial checks limit patch IDs to matching paths

An initial integration check MUST compute patch IDs only for branch commits and baseline commits with the same changed paths.
Commits without usable paths MUST retain the full cherry-mark check.

#### Scenario: An archive has no cached integration result
- **WHEN** a sync checks archived branches for the first time
- **THEN** it finds baseline candidates by path and preserves the branch counts and the newest equivalent
  [@test] crates/branch-integration/src/process_budget_test.rs (`detecting_archived_branches`, `detecting_archived_branches_in_full`)
  [@test] crates/sync-core/src/detection_rebase_test.rs (`matching_by_path_preserves_the_branch_counts_and_the_newest_equivalent`)

#### Scenario: A branch commit has no usable path
- **WHEN** an archive contains an empty commit
- **THEN** the full check preserves its integration result
  [@test] crates/branch-integration/src/process_budget_test.rs (`empty_commits_keep_the_full_check`)

#### Scenario: A path holds control bytes
- **WHEN** an archive or a baseline commit changes a path that holds `0x01`
- **THEN** the lookup by path finds its equivalents, with the result of the full check
  [@test] crates/branch-integration/src/rebase_test.rs (`path_lookup_matches_git_for_unusual_path_bytes`)
  [@test] crates/git-ops/src/patch_equivalents_test.rs (`a_path_with_control_bytes_is_looked_for`)

