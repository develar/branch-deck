## ADDED Requirements

### Requirement: The check of the tree: The refusal names the check to run

`unchecked_tree` of a pick from a worktree MUST name how to record a check of its tree. With a record of the worktree,
its `next_steps` MUST be the check of that record run again in the worktree (`cd <dir> && <tool> <command>
<patterns>`), then the same pick. Without one, its message MUST name the newest green record of another worktree of
the repository, the check tool that records a run, with no `next_steps`.

#### Scenario: A record of the worktree
- **GIVEN** the setting, and a green record of the worktree of an older tree
- **WHEN** the pick refuses with `unchecked_tree`
- **THEN** its first next step runs the check of that record again in the worktree, and the second is the pick again
  [@test] crates/bd-lease/src/lease_pick_test.rs (`a_lease_pick_refuses_a_tree_that_no_green_check_recorded`)

#### Scenario: A record of another worktree only
- **GIVEN** the setting, no record of the worktree, and a green record in the main checkout of the repository
- **WHEN** the pick refuses with `unchecked_tree`
- **THEN** its message names the check of that record as the last green run of the check tool in another worktree
- **AND** it has no `next_steps`, as it has none without any record
  [@test] crates/bd-update/src/pick_test.rs (`a_pick_from_a_worktree_lands_only_a_tree_that_a_green_check_recorded`)
