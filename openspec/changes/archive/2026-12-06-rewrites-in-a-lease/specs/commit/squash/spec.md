## MODIFIED Requirements

### Requirement: Rewrite: The squash is refused where it cannot rewrite, changing nothing

The squash MUST be refused, with no ref, index entry or file changed and no temporary ref left, for a selection or a
message it cannot take, a commit off the first-parent line of HEAD, a conflict with a commit in between, a result
without changes or a later commit that would become empty, a repository in a state no rewrite runs in, and a branch
that moved meanwhile.

#### Scenario: A selection or a message it cannot take
- **WHEN** fewer than two commits are given, a commit is given twice, or the message has no subject line
- **THEN** the squash is refused and nothing changes
  [@test] crates/git-ops/src/squash_commits_test.rs (`validates_the_groups`)
  [@test] crates/history-rewrite/src/squash_test.rs (`refuses_fewer_than_two_commits_a_duplicate_or_a_blank_subject`)

#### Scenario: A commit off the first-parent line of HEAD
- **WHEN** a commit is not on the first-parent line of HEAD
- **THEN** the squash is refused and nothing changes
  [@test] crates/git-ops/src/squash_commits_test.rs (`validates_the_groups`)
  [@test] crates/history-rewrite/src/squash_test.rs (`refuses_fewer_than_two_commits_a_duplicate_or_a_blank_subject`)

#### Scenario: A conflict with a commit in between
- **WHEN** a squashed commit conflicts with a commit in between
- **THEN** the squash is refused, nothing changes and no temporary ref is left
  [@test] crates/git-ops/src/rewrite_plan_test.rs (`squash_conflicting_with_commit_in_between_changes_nothing`, `refusal_after_writing_a_commit_leaves_no_temp_refs`)

#### Scenario: A result without changes
- **WHEN** the result has no changes, as the commits cancel each other
- **THEN** the squash is refused and nothing changes: a squash gives one commit, so the refusal says to drop them
  instead ("drop them instead")
  [@test] crates/git-ops/src/rewrite_plan_test.rs (`squash_refuses_empty_result`)

#### Scenario: A later commit would become empty
- **WHEN** a later commit would become empty
- **THEN** the squash is refused and nothing changes
  [@test] crates/git-ops/src/rewrite_plan_test.rs (`squash_refuses_kept_commit_that_becomes_empty`)

#### Scenario: A state no rewrite runs in
- **WHEN** a rebase, merge, cherry-pick or revert is in progress, HEAD is detached (but for `brd squash` in a lease of
  the pool, [Agent CLI](../../cli/agent-cli/spec.md)), or the range contains a merge commit
- **THEN** the squash is refused and nothing changes
  [@test] crates/git-ops/src/squash_commits_test.rs (`refuses_a_range_with_merges`)
  [@test] crates/history-rewrite/src/squash_test.rs (`a_squash_in_a_lease_moves_its_detached_head`)

#### Scenario: The branch moved meanwhile
- **WHEN** the branch moved meanwhile
- **THEN** the squash is refused and nothing changes
  [@test] crates/git-ops/src/squash_commits_test.rs (`branch_moved_after_prepare_changes_nothing`)
