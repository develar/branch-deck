## ADDED Requirements

### Requirement: Check: A rename upstream that changes only the case of a name does not block

A rename upstream that changes only the case of a name, of a file or of a directory of it, MUST NOT block on a file
system that ignores the case, where the lookup of the new name finds the tracked file the update deletes. A local file
at the new name MUST still block: the change of the tracked file where the case is ignored, the untracked file
elsewhere.

#### Scenario: A rename in case only
- **GIVEN** the upstream renames `dir/Foo.kt` to `dir/foo.kt`, or `Module/` to `module/`, and the working tree is clean
- **WHEN** the check runs and the update applies
- **THEN** it is not in the way, and the files take the new names
  [@test] crates/update-core/src/update_project_test.rs (`a_rename_that_changes_only_the_case_of_a_name_is_not_in_the_way`)
  [@test] crates/git-ops/src/worktree_update_test.rs (`a_rename_in_the_case_of_a_name_alone_follows_in_both_indexes`)

#### Scenario: A local file at the new name of a rename in case only
- **GIVEN** the upstream renames `dir/Foo.kt` to `dir/foo.kt`, and a local `dir/foo.kt` differs from the tracked file
- **WHEN** the check runs
- **THEN** it is blocked: by `dir/Foo.kt` where the case is ignored, by `dir/foo.kt` elsewhere
  [@test] crates/update-core/src/update_project_test.rs (`a_local_file_of_the_new_name_is_in_the_way_of_a_case_rename`)
