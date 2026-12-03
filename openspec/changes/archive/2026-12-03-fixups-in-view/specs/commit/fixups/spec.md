## MODIFIED Requirements

### Requirement: UI: A branch with fixups shows the "N fixups" badge

The plan of the fixups MUST come with the table of every sync (`TableSections.fixups`, `SyncEvent::Fixups`): the patch
of that sync, the catch-up of a window that reloads and the frame of the warm start carry it, a failed sync restores
it with the table, and a sync without fixups clears it. A fixup MUST count whether its marker is before or after its
`(prefix)`. A branch with fixups MUST show a muted "N fixups" badge next to its name. Orphans MUST NOT be counted.

#### Scenario: The badge of a branch
- **WHEN** a sync found fixup commits
- **THEN** the plan comes with its table and a branch with fixups shows a muted "N fixups" badge next to its name
- **AND** orphans are not counted
  [@test] src/lib/autosquash.test.ts (`takes the groups by the branch of their target and the orphans by their own branch`)
  [@test] tests/e2e/squash-fixups/squash-fixups.spec.ts (`should mark fixups, squash those of a branch from the fixup badge of its row and undo it`)

#### Scenario: One plan of the sync and of the squash
- **WHEN** a sync walks the commits ahead of the baseline
- **THEN** it plans their fixups as the squash plans them, across the lists (an unassigned `squash!` counts for the
  branch of its target), right after the grouping, and plans nothing of a range without a marker
  [@test] crates/sync-core/src/sync_test.rs (`a_sync_plans_the_fixups_as_a_squash_plans_them`)
  [@test] crates/repository-model/src/state_test.rs (`the_plan_of_the_fixups_comes_with_the_table_of_each_sync_and_its_frame`)

#### Scenario: A reload of a warm window
- **GIVEN** a window that started on the frame of an earlier run saw the first sync end
- **WHEN** the window reloads, its page catching up from the same seed, and when the app starts again on the frame
- **THEN** the badge, "Squash 1 Fixup…" of the unassigned card and of the branch menu are there, the rows of the
  frame showing them before the first sync
  [@test] tests/e2e/squash-fixups/squash-fixups.spec.ts (`should keep the fixup badge and Squash 1 Fixup… after a reload of a warm window`)
  [@test] src/model/store.test.ts (`keeps the plan of the fixups of the table after a reload that ends no run: it comes with the catch-up from the seed`)

#### Scenario: A fixup whose marker follows the prefix
- **WHEN** the only fixup of the range is `(test-branch) fixup! foo 2`
- **THEN** the branch shows "1 fixup", and the squash from its badge folds it into `foo 2`
  [@test] tests/e2e/squash-fixups/squash-fixups.spec.ts (`should count a fixup whose marker follows the prefix and show its marker apart`)

### Requirement: UI: A fixup commit row shows its marker

A fixup commit row MUST show its marker apart from its subject, before or after the `(prefix)` alike
(`SubjectParts.autosquash`), muted (warning colour for an orphan), with a tooltip "Squashes into “X”" or "No target in
this range".

#### Scenario: A fixup with a target
- **WHEN** the user hovers the marker of a fixup with a target
- **THEN** the marker is muted and its tooltip says "Squashes into “X”"
  [@test] src/lib/autosquash.test.ts (`names the target of a fixup, or none for an orphan`)
  [@test] tests/e2e/squash-fixups/squash-fixups.spec.ts (`should mark fixups, squash those of a branch from the fixup badge of its row and undo it`)

#### Scenario: An orphan
- **WHEN** the user hovers the marker of an orphan
- **THEN** the marker has the warning colour and its tooltip says "No target in this range"
  [@test] src/lib/autosquash.test.ts (`names the target of a fixup, or none for an orphan`)
  [@test] tests/e2e/squash-fixups/squash-fixups.spec.ts (`should mark fixups, squash those of a branch from the fixup badge of its row and undo it`)

#### Scenario: The marker after the prefix
- **WHEN** the row of `(test-branch) fixup! foo 2` shows
- **THEN** its marker is apart from the subject `foo 2`, and its tooltip says "Squashes into “foo 2”"
  [@test] crates/sync-utils/src/commit_subject.rs (`the_parts_of_a_subject_are_its_markers_its_prefix_its_rest_and_the_key_a_row_shows_it_led_by`)
  [@test] tests/e2e/squash-fixups/squash-fixups.spec.ts (`should count a fixup whose marker follows the prefix and show its marker apart`)

### Requirement: UI: The branch menu offers the squash in a "History" group

The branch menu MUST have the same item, named alike, in a "History" group, which opens the confirmation at the badge of
the row and leaves its commits as they are. Rust MUST offer it only of a branch that a fixup of the plan of the table
folds into (`Row.has_fixups`), so the menu has it exactly where the badge is.

#### Scenario: The squash from the branch menu
- **WHEN** the user chooses "Squash N Fixups…" in the "History" group of the branch menu
- **THEN** the confirmation opens at the badge of the row and its commits are left as they are
  [@test] src/lib/autosquash.test.ts (`names the squash of the fixups alike on the button and in the branch menu, which open the confirmation`)
  [@test] tests/e2e/squash-fixups/squash-fixups.spec.ts (`should squash from the branch menu and one fixup from the commit menu`)

#### Scenario: A branch no fixup folds into
- **WHEN** no fixup of the plan of the table folds into a commit of the branch (it has none, or only fixups whose target
  is elsewhere)
- **THEN** its menu has no Squash Fixups, every other action in its place
  [@test] crates/domain-policy/src/actions_test.rs (`squash_fixups_is_offered_only_where_a_fixup_folds_into_the_branch`)
  [@test] src/hooks/useBranchContextActions.test.ts (`lists Squash N Fixups… after the rewrites of the commits where Rust offers it, counted by the plan of the table`)

### Requirement: UI: The confirmation lists each target with its fixups, then the orphans

The confirmation popover MUST list each target with its fixups, then the orphans under "Won't be squashed: no target
in this range", as the plan of the table the window shows has them; it reads nothing, and keeps what the press
confirmed while the squash runs.

#### Scenario: The confirmation opens
- **WHEN** the confirmation opens
- **THEN** it lists each target with its fixups of the plan of the table
- **AND** the orphans follow under "Won't be squashed: no target in this range"
  [@test] tests/e2e/squash-fixups/squash-fixups.spec.ts (`should mark fixups, squash those of a branch from the fixup badge of its row and undo it`)

## ADDED Requirements

### Requirement: UI: The plan of the fixups costs the sync no git process

The sync MUST plan the fixups of what its walk read, by reference, with no git process more and no copy of the range,
and compute nothing for a range without a marker.

#### Scenario: A range with fixups
- **WHEN** a sync groups a range with fixups before and after the prefix and an unassigned one
- **THEN** it runs the git processes of the same range without markers
  [@test] crates/sync-core/src/process_budget_test.rs (`a_sync_of_fixups_plans_them_without_a_process`)
