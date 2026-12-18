## MODIFIED Requirements

### Requirement: Return: The proofs of the unlanded check

Each proof MUST run for the commits the one before left, in this order: the dry run of the pick, the patch id, the
same identity, the twin of `brd update`, the same author and subject, the folded fixup, the mapping note of a sync.

#### Scenario: The dry run of the pick
- **WHEN** a commit is of the range of a dry run of the pick (the fork point in the reflog of the branch, `git replay`
  onto its tip) that it would not pick
- **THEN** it is landed
  [@test] crates/git-ops/src/pick_test.rs (`a_dry_run_names_its_range_and_the_commits_it_would_pick`)
  [@test] crates/bd-lease/src/lease_pick_test.rs (`a_lease_pick_that_conflicts_opens_a_resolve_session_in_the_lease_and_lands_after_it`)

#### Scenario: A commit outside the range of the pick
- **WHEN** a fast-forward that a reset took back leaves the commit as its own fork point
- **THEN** the commit is outside the range of the pick and no commit the pick proved
  [@test] crates/bd-lease/src/lease_test.rs (`a_return_after_a_pick_that_rolled_back_refuses_the_commit`, `a_lease_whose_home_was_reset_past_its_commits_is_not_landed`)

#### Scenario: The patch id
- **WHEN** a commit of the branch's side has the patch id of the commit
- **THEN** it is landed
  [@test] crates/bd-lease/src/lease_test.rs (`a_session_rewords_its_landed_commit_from_its_lease`, `a_pick_without_follow_finds_the_reworded_commit_present_by_patch_id`)

#### Scenario: The same identity
- **WHEN** a commit of the branch of the same identity (author, author time, subject without the prefix) is its
  cherry-pick or changes the same lines
- **THEN** it is landed
  [@test] crates/git-ops/src/landed_pairing_test.rs (`interdiffs_compare_multiple_local_commits_to_the_same_upstream`)

#### Scenario: The twin of brd update
- **WHEN** a commit of the branch of the same identity has every changed line of the commit with its fixups (a
  conflict resolution, an autosquash), or every line it adds while the lines it removes and the twin does not are in no
  line of the file of the twin's parent (a removal of lines that another commit had rewritten or removed already:
  nothing is lost)
- **THEN** it is the twin of `brd update`, and the commit is landed
- **AND** a file there that is gone, binary or over 8 MiB proves nothing
  [@test] crates/bd-lease/src/lease_test.rs (`a_return_finds_a_commit_that_landed_with_a_conflict_resolution`)
  [@test] crates/bd-lease/src/lease_test.rs (`a_return_finds_a_commit_whose_twin_lacks_only_a_removal_master_made_before`)

#### Scenario: The same author and subject at another author time
- **WHEN** a commit of the branch of the same author and subject at another author time (made anew, a rebase that
  reset the author; the three newest) has a change that passes that twin check
- **THEN** it is landed, the subject only picking it
  [@test] crates/bd-lease/src/lease_test.rs (`a_return_finds_a_commit_made_anew_by_its_author_and_subject`)

#### Scenario: A folded fixup
- **WHEN** a remaining autosquash commit (`fixup!`, `squash!`, or `amend!`, before or after a `(prefix)`, including
  chained markers, stacked prefixes whose leaf agrees, subject prefixes, and hash-prefix fixups whose pre-fold target is
  in `HEAD ^tip`) has a newest matching non-autosquash target on the branch after the lease source head
- **AND** that target covers every changed line of the fixup (or of a group of 2+ unproven fixups targeting it, none
  empty and requiring exact counts on lines touched in both directions or reverted modes) relative to its pre-fold
  target in `HEAD ^tip` when present, or by direct containment with unmatched removals on paths the target touched
  absent from both the target and its parent (when readable text up to 8 MiB, the parent allowed missing for a new file)
- **THEN** it is landed as `folded_fixup`, as `brd fold` leaves it
- **AND** an unfolded fixup that edits or deletes lines of its target, or an older target with the line when a newer
  matching target lacks it, stays unlanded; when no remaining commit is an autosquash commit the check runs no git
  process
  [@test] crates/bd-lease/src/lease_test.rs (`a_return_counts_two_folded_fixups_as_landed_without_confirmation`, `a_folded_fixup_stays_unlanded_when_its_target_lacks_a_changed_line`, `a_folded_fixup_proof_is_named_in_the_return_output`, `a_return_counts_a_prefixed_fixup_picked_and_folded_into_its_target_as_landed`, `a_return_refuses_an_unfolded_prefixed_fixup_that_deletes_a_target_line`)
  [@test] crates/lease-pool/src/landed_work.rs (`newest_target_that_holds_every_changed_line_proves_a_folded_fixup`, `a_target_missing_a_changed_line_does_not_prove_a_folded_fixup`, `an_older_target_with_the_fixup_line_does_not_override_a_newer_target`, `prefixed_and_stacked_fixups_match_their_folded_target`, `hash_prefix_chained_squash_and_amend_fixups_resolve_and_prove`, `folded_fixup_editing_or_deleting_target_lines_and_shared_lines_is_proven`, `unfolded_deletion_or_edit_of_target_lines_stays_unlanded`, `partial_multi_fixup_folding_proves_only_the_folded_fixup`, `combined_multi_fixup_proves_when_second_fixup_edits_first_fixups_lines`, `multi_fixup_group_rejects_unfolded_cancellations_reverted_mode_and_empty_fixups`, `no_pre_fold_target_proves_removal_absent_from_target_and_parent`, `non_fixup_candidates_run_no_git_processes`)
  [@test] crates/git-ops/src/autosquash_targets_test.rs (`fixup_targets_by_subject_resolves_markers_prefixes_hashes_and_chains`, `fixup_targets_by_subject_requires_unique_four_digit_hash_prefix`, `find_folded_target_prefers_newest_matching_priority_and_skips_autosquash_commits`)
  [@test] crates/git-ops/src/landed_pairing_test.rs (`folded_fixup_diffs_with_pre_fold_target_handles_edits_deletions_shared_lines_and_groups`, `folded_fixup_diffs_without_pre_fold_distinguishes_covered_unmatched_removals_and_missing`, `folded_fixup_diffs_handles_mode_binary_and_empty_commits_conservatively`, `folded_fixup_diffs_handles_edge_cases_for_t_old`, `folded_fixup_diffs_rejects_multi_fixup_cancellations_reverted_modes_and_empty_piggybacks`)
  [@test] crates/git-ops/src/object_texts_test.rs (`blobs_by_id_or_by_path_and_only_text_ones`)
  [@test] crates/bd-cli/src/process_budget_test.rs (`a_lease_return_whose_prefixed_fixup_was_folded`)

#### Scenario: The mapping note of a sync
- **WHEN** the mapping note of a sync names a virtual copy of the commit on the branch, or one proven there so
- **THEN** it is landed
  [@test] crates/bd-lease/src/lease_test.rs (`a_return_finds_a_commit_that_landed_by_its_virtual_copy`)
