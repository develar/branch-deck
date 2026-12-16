## ADDED Requirements

### Requirement: Row anatomy: The meta line says when the content of a commit changed

A commit whose message or changed lines a sync saw change MUST say "changed <time>" after its author time on the meta
line ("Yesterday 6:46 PM · changed today 9:20 AM"), and the popover of the time MUST list Authored, Changed and
Committed. Rust MUST decide it (`sync_core::commit_changes`): each sync compares the commits ahead of the baseline with
the versions of them the last sync of the same worktree and branch saw, never with their virtual copies. A new version
is the one of the same author, author time and subject without the `(prefix)`, else, for a reword, of the same author
and author time when exactly one commit on each side has them. The time is the committer time of the new version: the
time of the amend or fixup, or a later one (the newest of a `brd lease pick` range, an Update Project before the sync
saw the change), so the change happened at or before it. A rebase changes neither the message nor the lines and keeps
the time; the committer date alone never marks a commit, as the replay of Update Project writes it into every commit.

#### Scenario: A fixup folded in
- **GIVEN** a commit a sync saw
- **WHEN** a fixup of it is folded in, or it is amended, and the next sync runs
- **THEN** its meta line says "changed" with the committer time of the new version
  [@test] crates/sync-core/src/commit_changes_test.rs (`a_fixup_folded_in_marks_the_commit_and_a_rebase_keeps_the_time`)

#### Scenario: Update Project keeps the time
- **GIVEN** a commit that says "changed" with a time
- **WHEN** Update Project replays it onto a newer baseline
- **THEN** it says "changed" with the same time
  [@test] crates/sync-core/src/commit_changes_test.rs (`a_fixup_folded_in_marks_the_commit_and_a_rebase_keeps_the_time`)

#### Scenario: A reword
- **WHEN** the message of a commit a sync saw changes, its subject without the prefix too
- **THEN** it says "changed" with the committer time of the new version
- **AND** a commit whose `(prefix)` alone changed, moved to another branch, says nothing
  [@test] crates/sync-core/src/commit_changes_test.rs (`a_reword_marks_the_commit_and_a_move_to_another_group_does_not`)

#### Scenario: A lease amends a commit of the main checkout
- **GIVEN** a lease that starts with the commits of the main checkout and amends one of them
- **WHEN** the syncs of both worktrees run, one after the other, again and again
- **THEN** each compares with its own previous versions: the lease's commit says "changed", the main checkout's says
  nothing, and neither mark flips; once `brd lease pick` brings the new version in, the main checkout says "changed"
  at or before its committer time
  [@test] crates/sync-core/src/commit_changes_test.rs (`two_worktrees_with_different_versions_of_a_commit_keep_their_own_marks`)

#### Scenario: A change while the app was closed
- **GIVEN** a commit amended while no sync ran
- **WHEN** the next sync runs
- **THEN** it says "changed": the previous version is the one the last sync saw, whenever that ran
  [@test] crates/sync-core/src/commit_changes_test.rs (`a_fixup_folded_in_marks_the_commit_and_a_rebase_keeps_the_time`)

#### Scenario: A new commit, and the first sync
- **WHEN** a commit is new, or no sync of the worktree and branch saw the commits yet
- **THEN** it says nothing
  [@test] crates/sync-core/src/commit_changes_test.rs (`a_new_commit_and_a_disabled_cache_mark_nothing`)

#### Scenario: Two commits of one second, both reworded
- **GIVEN** two commits of the same author and author time
- **WHEN** both are reworded
- **THEN** neither says "changed": the match is ambiguous
  [@test] crates/sync-core/src/commit_changes_test.rs (`a_reword_of_two_commits_of_one_second_marks_neither`)

#### Scenario: The cost of the step
- **WHEN** a sync sees no new version of a commit
- **THEN** the step runs no process; with new versions of the same message it runs one `diff-tree --stdin` and one
  `patch-id`
  [@test] crates/sync-core/src/process_budget_test.rs (`a_sync_after_a_fold_reads_the_changed_lines_of_the_new_versions_once`)

#### Scenario: The words of the time
- **WHEN** the meta line says when a commit changed
- **THEN** it says "changed today 9:20 AM", lowercase after the word
  [@test] src/lib/time.test.ts (`lowercases today and yesterday after a word, "changed today 9:20 AM", and keeps a date as it is`)
