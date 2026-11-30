## MODIFIED Requirements

### Requirement: Update: A move killed between its files and its index is finished

A move killed after it wrote files and before its index followed MUST be finished by the next update, pick or undo:
a file that has the new content already, or a deleted file whose place a directory of the new tree took, counts as
followed and merges no more (the small index has its new entry), the rest is written, and the index follows. A local
change on a path the move did not write MUST move the branch back (`FilesBlocked`), the change kept.

#### Scenario: Killed between the files and the index
- **GIVEN** the mark of a move, the files of its new commit and the index of its old one
- **WHEN** the next move finishes it
- **THEN** the index follows, the branch stays, the mark goes, and the state is that of the move on the whole index
  [@test] crates/git-ops/src/worktree_update_test.rs (`a_move_killed_between_its_files_and_its_index_is_finished_by_the_next_one`)

#### Scenario: Killed where git compares names by case
- **GIVEN** the same, where git compares names by case (`core.ignoreCase=false`, as on Linux), and a file of the move
  in the place of a directory
- **WHEN** the next move finishes it
- **THEN** it finishes as where git ignores the case
  [@test] crates/git-ops/src/worktree_update_test.rs (`a_move_killed_between_its_files_and_its_index_is_finished_where_git_compares_names_by_case`)

#### Scenario: Killed in the middle of its files
- **GIVEN** the mark of a move and only some of its files written
- **WHEN** the next move finishes it
- **THEN** the rest is written and the index follows
  [@test] crates/git-ops/src/worktree_update_test.rs (`a_move_killed_in_the_middle_of_its_files_is_finished_by_the_next_one`)

#### Scenario: A local change on a path the killed move did not write
- **GIVEN** the mark of a move and a local change on a path it did not write
- **WHEN** the next move finishes it
- **THEN** the branch moves back as `FilesBlocked` with that path, the mark goes and the change stays
  [@test] crates/git-ops/src/worktree_update_test.rs (`a_killed_move_with_a_local_change_on_a_path_it_did_not_write_moves_the_branch_back`)
