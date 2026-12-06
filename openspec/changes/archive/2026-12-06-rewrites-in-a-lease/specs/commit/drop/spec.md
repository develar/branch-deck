## MODIFIED Requirements

### Requirement: Refusals: The drop is refused where it cannot take the commits out

The drop MUST be refused, and change nothing, no temporary ref left, for an id that names no commit ahead of the
baseline, an ambiguous one or none, a later commit that depends on a dropped one or would become empty, the root
commit, a local change on a path the drop writes, a rebase, merge, cherry-pick or revert in progress, a detached HEAD
(but in a lease of the pool, `brd drop` below), a merge in the range, and another HEAD than the request was made for.

#### Scenario: An id that names no commit ahead of the baseline
- **WHEN** an id names no commit ahead of the baseline
- **THEN** the drop is refused with `not_ahead_of_baseline`, with `commits`, and nothing changes
  [@test] crates/history-rewrite/src/drop_commits_test.rs (`a_drop_refuses_commits_that_are_not_ahead_and_another_head`)
  [@test] crates/bd-update/src/drop_test.rs (`drop_refuses_what_is_not_ahead_a_dependent_later_commit_local_changes_and_another_head`)

#### Scenario: An ambiguous id or none
- **WHEN** an id is ambiguous, or no id is given
- **THEN** the drop is refused with `invalid_arguments`, and nothing changes
  [@test] crates/history-rewrite/src/drop_commits_test.rs (`a_drop_refuses_commits_that_are_not_ahead_and_another_head`)

#### Scenario: A later commit depends on a dropped one, would become empty, or the root
- **WHEN** a later commit depends on a dropped one (a conflict), or holds only changes of the dropped commits and would become empty ("drop it too"), or the root commit is named
- **THEN** the drop is refused with `drop_conflict`, and nothing changes
  [@test] crates/git-ops/src/unapply_test.rs (`a_drop_is_refused_by_a_later_commit_that_depends_on_it_would_become_empty_or_by_the_root`)
  [@test] crates/bd-update/src/drop_test.rs (`drop_refuses_what_is_not_ahead_a_dependent_later_commit_local_changes_and_another_head`)

#### Scenario: A local change on a path the drop writes
- **GIVEN** a local change, staged or not, on a path the drop writes
- **WHEN** the drop runs
- **THEN** it is refused with `uncommitted_overlap`, with `paths`, nothing changes and no temporary ref is left
  [@test] crates/git-ops/src/unapply_test.rs (`a_drop_under_a_staged_change_names_the_path`)
  [@test] crates/bd-update/src/drop_test.rs (`drop_refuses_what_is_not_ahead_a_dependent_later_commit_local_changes_and_another_head`)

#### Scenario: An operation in progress, a detached HEAD, a merge in the range
- **WHEN** a rebase, merge, cherry-pick or revert is in progress, HEAD is detached outside a lease, or the range holds a
  merge
- **THEN** the drop is refused and nothing changes
  [@test] crates/git-ops/src/unapply_test.rs (`a_drop_is_refused_during_a_merge`)
  [@test] crates/bd-update/src/drop_test.rs (`drop_on_a_detached_head_outside_a_lease_is_refused`)

#### Scenario: Another HEAD than the request was made for
- **WHEN** HEAD is another than the request was made for
- **THEN** the drop is refused with `head_moved`, and nothing changes
  [@test] crates/history-rewrite/src/drop_commits_test.rs (`a_drop_refuses_commits_that_are_not_ahead_and_another_head`)
  [@test] crates/bd-update/src/drop_test.rs (`drop_refuses_what_is_not_ahead_a_dependent_later_commit_local_changes_and_another_head`)

## ADDED Requirements

### Requirement: `brd drop`: In a lease it drops the commits its home branch lacks on the detached HEAD

In a lease of the pool, the commits ahead of its home branch (`refs/heads/<home>`, one `log`, no baseline to look for)
MUST take the place of the commits ahead of the baseline (a commit the home branch has stays `drop_in_home`, above).
The drop MUST move the detached HEAD of the lease itself with its files, through the guarded move (`option no-deref`,
compare-and-swap), and leave it detached; `brd undo drop:` moves it and the files back, HEAD detached.

#### Scenario: An unlanded commit of a lease
- **WHEN** a session drops a commit of its detached lease that the home branch lacks
- **THEN** the commit and its file leave the lease, HEAD stays detached, the home branch does not move
- **AND** `brd undo` of its token brings them back on the detached HEAD, and `brd lease pick` lands what is left
  [@test] crates/history-rewrite/src/drop_commits_test.rs (`a_drop_in_a_lease_moves_its_detached_head_with_its_files`)
  [@test] crates/bd-lease/src/lease_test.rs (`a_session_squashes_and_drops_its_unlanded_commits_in_the_detached_lease`)

#### Scenario: Its git processes in a lease
- **WHEN** a drop runs in a lease
- **THEN** its git processes are the pinned ones, with no baseline to look for
  [@test] crates/bd-cli/src/process_budget_test.rs (`a_drop_in_a_lease`)
