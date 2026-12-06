## ADDED Requirements

### Requirement: Commit: `brd fixup` commits the index as the fixup of its target

`brd fixup <target>` MUST commit what the index stages on HEAD as `(prefix) fixup! <subject>` of the target, with the
target's `(prefix)`, so that `brd fold` folds it there and the grouping keeps it in that branch; by the target's id
when an older commit has its subject. The index and the working tree MUST stay as they are: the tree of a copy of the
index, one `fast-import`, the CAS move of HEAD under the repository lock. No hook runs.

#### Scenario: A staged change of an older commit
- **GIVEN** a change staged for an older commit and another one not staged
- **WHEN** `brd fixup <target>` runs
- **THEN** HEAD is a new commit `(prefix) fixup! <subject>` of the staged change on the old HEAD, the change not staged
  stays in the working tree, and the index is as it was
  [@test] crates/history-rewrite/src/fixup_test.rs (`a_fixup_commits_what_the_index_stages_as_the_fixup_of_its_target`)
  [@test] crates/bd-rewrite/src/fixup_test.rs (`fixup_commits_the_staged_change_and_its_dry_run_writes_nothing`)

#### Scenario: A target of a duplicate subject or a fixup
- **WHEN** an older commit has the subject of the target, or the target is a fixup itself
- **THEN** the fixup names the target by its id, or the final target of the fixup
  [@test] crates/history-rewrite/src/fixup_test.rs (`a_fixup_names_its_target_by_id_when_an_older_commit_has_its_subject_and_a_fixup_its_final_target`)

#### Scenario: Its git processes
- **WHEN** `brd fixup` runs
- **THEN** its git processes are the pinned ones
  [@test] crates/bd-cli/src/process_budget_test.rs (`a_fixup`)

### Requirement: Commit: `brd fixup --fold` folds it into its target at once

With `--fold` the fixup MUST be folded into its target right after the commit, as `brd fold` folds that one fixup
(the scope of the fixup, HEAD expected at it), and printed as its `fold`; a fold that conflicts or empties a commit
MUST leave the fixup commit and print the refusal as `after_error` with its exit code. `--dry-run` MUST commit nothing.

#### Scenario: A fixup folded at once
- **WHEN** `brd fixup <target> --fold` runs
- **THEN** the target has the change, HEAD's tree is the tree of the fixup commit, and the `undo_token` of `fold`
  restores the fixup commit
  [@test] crates/bd-rewrite/src/fixup_test.rs (`fixup_fold_folds_the_fixup_into_its_target`)

#### Scenario: A fold that conflicts
- **WHEN** the fold of the fixup conflicts with a commit in between
- **THEN** the fixup commit stays and `after_error` is `squash_conflict`, exit 4
  [@test] crates/bd-rewrite/src/fixup_test.rs (`fixup_fold_folds_the_fixup_into_its_target`)

### Requirement: Commit: `brd fixup` is refused with nothing written

It MUST refuse, with nothing changed: a target not ahead of the baseline (`not_ahead_of_baseline`), an ambiguous id or
an orphan fixup as the target, an index that stages nothing (`invalid_arguments`), another HEAD than `--expect-head`
(`head_moved`), a held lock (`locked`), a rebase, merge, cherry-pick or revert in progress (`operation_in_progress`)
and a detached HEAD outside a lease (`detached_head`).

#### Scenario: What no fixup can be made of
- **WHEN** the target is not ahead of the baseline, nothing is staged, or HEAD is another than `--expect-head`
- **THEN** it is `not_ahead_of_baseline`, `invalid_arguments` or `head_moved`, and HEAD stays
  [@test] crates/bd-rewrite/src/fixup_test.rs (`fixup_refuses_a_target_not_ahead_nothing_staged_and_another_head`)

### Requirement: Commit: In a lease `brd fixup` fixes the commits its home branch lacks on the detached HEAD

In a lease of the pool, the target MUST be among the commits ahead of its home branch, and the commit MUST move the
detached HEAD itself (compare-and-swap, `option no-deref`), which stays detached.

#### Scenario: A fixup in the detached lease
- **WHEN** a session runs `brd fixup <its commit> --fold` in its detached lease
- **THEN** the change is folded into its commit, HEAD stays detached, and `brd lease pick` lands the one commit
  [@test] crates/bd-lease/src/lease_test.rs (`a_session_fixes_its_unlanded_commit_with_brd_fixup_in_the_detached_lease`)
