## MODIFIED Requirements

### Requirement: Integration detection: An archived child is detected by the commits after its base

Detection of an archived child MUST look only at the commits after that base: `^<base>` in the cherry-mark walk of a
full detection and the merge count, the base as the merge base of the squash check; a recheck compares only the
commits its note lists, which that walk found.

#### Scenario: A merged stacked branch
- **GIVEN** an archived child merged into the baseline
- **WHEN** it is detected
- **THEN** the merge count counts only its own commits, after its base
  [@test] crates/sync-core/src/detection_merge_test.rs (`a_merged_stacked_branch_counts_only_its_own_commits`)

#### Scenario: A rebased or squashed stacked branch
- **WHEN** an archived child is detected by the cherry-mark walk or the squash check
- **THEN** the walk excludes `^<base>` and the squash check takes the base as its merge base

### Requirement: Integration detection: The result of a stacked child is cached like any other

The result of a stacked child MUST be cached like any other: a `NotIntegrated` note records the baseline it was
checked against and the commits without an equivalent, and is checked again against the baseline commits since then
when the baseline moves; the rechecks of a detection MUST share one walk of those commits, limited to the paths of the
commits the notes list ([Integration Detection](../../../../docs/design/integration-detection.md)).

#### Scenario: A stacked child not integrated yet
- **WHEN** an archived child is detected as not integrated
- **THEN** it counts only its own commits
- **AND** its `NotIntegrated` note records the baseline it was checked against and the commits without an equivalent
  [@test] crates/sync-core/src/detection_stack_test.rs (`an_archived_child_counts_only_its_own_commits_and_is_cached_with_its_orphaned_commits`)
  [@test] crates/branch-integration/src/detection_notes_test.rs (`a_not_integrated_note_records_its_baseline_and_orphaned_commits`, `a_final_result_records_no_baseline`, `a_version_1_note_has_no_check_data`)

#### Scenario: The baseline moves
- **GIVEN** a `NotIntegrated` note
- **WHEN** the baseline moves
- **THEN** the note is checked again against the baseline commits since then, as the note of any other branch is
  [@test] crates/sync-core/src/detection_recheck_test.rs (`a_not_integrated_note_is_rechecked_when_the_baseline_moves`, `partial_integration_is_tracked_incrementally`, `a_recheck_compares_only_the_baseline_commits_since_the_note`, `two_archived_names_with_one_tip_are_rechecked_once`, `a_fast_forwarded_branch_names_its_tip_as_the_integration_commit`)

#### Scenario: The rechecks of a detection share one walk
- **GIVEN** archived branches with `NotIntegrated` notes checked against one baseline
- **WHEN** the baseline moves and they are detected
- **THEN** one walk of the baseline commits since then, limited to the paths of their orphaned commits, and the patch ids of the commits of it with the same paths answer all of them, no cherry-mark walk per branch
- **AND** a branch that gets an equivalent names the newest one as its integration commit
  [@test] crates/branch-integration/src/process_budget_test.rs (`rechecking_archived_branches`)
