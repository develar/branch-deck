## MODIFIED Requirements

### Requirement: `brd group`, `rename`, `restack`, `unstack`, `stack-together`: A rewrite is refused during a rebase or on a detached HEAD

A rebase, merge, cherry-pick or revert in progress MUST be `operation_in_progress`, also for `--dry-run`, and a
detached HEAD `detached_head` (exit 4), but for `brd reword`, `brd fold`, `brd squash` and `brd drop` in a lease (below).

#### Scenario: A rebase or a cherry-pick in progress
- **WHEN** a rebase, merge, cherry-pick or revert is in progress
- **THEN** the rewrite and its dry run are `operation_in_progress`
  [@test] crates/sync-core/src/regroup_test.rs (`refuses_while_a_rebase_is_in_progress`)
  [@test] crates/bd-rewrite/src/rewrite_test.rs (`group_and_its_dry_run_are_refused_during_a_cherry_pick`)

#### Scenario: A detached HEAD
- **WHEN** HEAD is detached, outside `brd reword`, `fold`, `squash` and `drop` in a lease
- **THEN** the rewrite is `detached_head` (exit 4)
  [@test] crates/bd-rewrite/src/rewrite_test.rs (`group_errors_and_exit_codes`)
  [@test] crates/bd-rewrite/src/fold_test.rs (`fold_on_a_detached_head_outside_a_lease_is_refused`)
  [@test] crates/bd-rewrite/src/squash_test.rs (`squash_on_a_detached_head_outside_a_lease_is_refused`)
  [@test] crates/bd-update/src/drop_test.rs (`drop_on_a_detached_head_outside_a_lease_is_refused`)

### Requirement: `brd reword`: The reword moves the detached HEAD of the lease

The reword MUST move the detached HEAD of the lease itself, with compare-and-swap and `option no-deref`, and leave it
detached; its undo moves it back. `brd fold`, `squash` and `drop` MUST move it the same way (below), every other
rewrite MUST stay `detached_head` there, and `--sync` there MUST be `detached_head` before anything is written, with
the next step `brd lease pick`: a sync needs HEAD on a branch.

#### Scenario: The detached HEAD of a lease
- **WHEN** a reword runs in a lease
- **THEN** it moves the detached HEAD with compare-and-swap and `option no-deref`, leaves it detached, and its undo
  moves it back
  [@test] crates/sync-core/src/reword_test.rs (`a_reword_in_a_lease_moves_its_detached_head`)
  [@test] crates/bd-lease/src/lease_test.rs (`a_session_rewords_its_unlanded_commit_in_the_detached_lease`)

#### Scenario: Its git processes in a lease
- **WHEN** a reword runs in a lease
- **THEN** its git processes are the pinned ones
  [@test] crates/bd-cli/src/process_budget_test.rs (`a_reword_in_a_lease`)

#### Scenario: Another rewrite in a lease
- **WHEN** a rewrite but `brd reword`, `fold`, `squash` and `drop` runs on the detached HEAD of a lease
- **THEN** it is `detached_head`

#### Scenario: `--sync` on the detached HEAD of a lease
- **WHEN** `brd reword --sync` or `brd squash --sync` runs on the detached HEAD of a lease
- **THEN** it is `detached_head` with the next step `brd lease pick`, and nothing is written
  [@test] crates/bd-lease/src/lease_test.rs (`a_session_squashes_and_drops_its_unlanded_commits_in_the_detached_lease`)

## ADDED Requirements

### Requirement: `brd fold`: In a lease it folds the fixups its home branch lacks on the detached HEAD

In a lease of the pool, the commits ahead of its home branch (`refs/heads/<home>`, one `log`, no baseline to look for)
MUST take the place of the commits ahead of the baseline, also in a lease on a branch (`-b`): a fixup whose target the
home branch has is an orphan. The fold MUST move the detached HEAD of the lease itself, with compare-and-swap and
`option no-deref`, and leave it detached; `brd undo` of its token moves it back.

#### Scenario: An unlanded fixup of a lease
- **WHEN** a session folds its fixup in its detached lease
- **THEN** the fixup is folded, HEAD stays detached and its tree stays, the home branch does not move
- **AND** `brd undo` of its token moves the detached HEAD back, and `brd lease pick` lands the folded commit
  [@test] crates/history-rewrite/src/autosquash_test.rs (`a_fold_in_a_lease_moves_its_detached_head`)
  [@test] crates/bd-lease/src/lease_test.rs (`a_session_folds_its_unlanded_fixup_in_the_detached_lease`)

#### Scenario: A fixup of a commit the home branch has
- **WHEN** the target of a fixup is a commit that a pick landed on the home branch
- **THEN** the fixup is an orphan, left as it is
  [@test] crates/history-rewrite/src/autosquash_test.rs (`a_fold_in_a_lease_moves_its_detached_head`)

#### Scenario: Its git processes in a lease
- **WHEN** a fold runs in a lease
- **THEN** its git processes are the pinned ones, with no baseline to look for
  [@test] crates/bd-cli/src/process_budget_test.rs (`a_fold_in_a_lease`)

### Requirement: `brd squash`: In a lease it squashes the commits its home branch lacks on the detached HEAD

In a lease of the pool, the commits ahead of its home branch MUST take the place of the commits ahead of the baseline,
also in a lease on a branch (`-b`): a commit the home branch has is `not_ahead_of_baseline`. The squash MUST move the
detached HEAD of the lease itself, with compare-and-swap and `option no-deref`, and leave it detached; `brd undo` of
its token moves it back. `--sync` there is `detached_head` before anything is written (`brd reword` above).

#### Scenario: Unlanded commits of a lease
- **WHEN** a session squashes commits of its detached lease that the home branch lacks
- **THEN** they are squashed, HEAD stays detached, the home branch does not move, and `brd lease pick` lands the
  squashed commit
  [@test] crates/history-rewrite/src/squash_test.rs (`a_squash_in_a_lease_moves_its_detached_head`)
  [@test] crates/bd-lease/src/lease_test.rs (`a_session_squashes_and_drops_its_unlanded_commits_in_the_detached_lease`)

#### Scenario: A commit the home branch has
- **WHEN** it names a commit that a pick landed on the home branch
- **THEN** it is `not_ahead_of_baseline`, nothing changed
  [@test] crates/bd-lease/src/lease_test.rs (`a_session_squashes_and_drops_its_unlanded_commits_in_the_detached_lease`)

#### Scenario: Its git processes in a lease
- **WHEN** a squash runs in a lease
- **THEN** its git processes are the pinned ones, with no baseline to look for
  [@test] crates/bd-cli/src/process_budget_test.rs (`a_squash_in_a_lease`)
