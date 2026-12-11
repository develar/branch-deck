## MODIFIED Requirements

### Requirement: `brd reword`: In a lease the commits ahead of its home branch are reworded

In a lease of the pool, the commits ahead of its home branch (`refs/heads/<home>`) and of the published refs (the
upstream of the home branch, `master` and `main` of every remote) MUST take the place of the commits ahead of the
baseline: a commit that the home branch has (a pick landed it) or that a published ref has is `not_ahead_of_baseline`.

#### Scenario: An unlanded commit of a lease
- **WHEN** a session rewords a commit of its lease that the home branch lacks
- **THEN** it is reworded
  [@test] crates/bd-lease/src/lease_test.rs (`a_session_rewords_its_unlanded_commit_in_the_detached_lease`)

#### Scenario: A commit the home branch has
- **WHEN** it names a commit that a pick landed on the home branch
- **THEN** it is `not_ahead_of_baseline`

#### Scenario: A commit the upstream of a home branch behind it has
- **GIVEN** the home branch is behind its upstream, and the lease works on the upstream
- **WHEN** it names a commit the upstream has and the home branch lacks
- **THEN** it is `not_ahead_of_baseline`, nothing changed
  [@test] crates/bd-lease/src/lease_test.rs (`a_session_on_the_upstream_of_a_home_behind_it_rewrites_only_its_own_commits`)

### Requirement: `brd fold`: In a lease it folds the fixups its home branch lacks on the detached HEAD

In a lease of the pool, the commits ahead of its home branch (`refs/heads/<home>`) and of the published refs (its
upstream, `master` and `main` of each remote) MUST take the place of the commits ahead of the baseline, also in a lease
on a branch (`-b`): a fixup of a commit either has is an orphan, a published fixup stays. The fold MUST move the
detached HEAD of the lease itself (compare-and-swap, `option no-deref`) and leave it detached; `brd undo` of its token
moves it back.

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

#### Scenario: A published fixup and its target
- **GIVEN** the home branch is behind its upstream, which has a fixup and its target, and the lease works on the
  upstream (`git switch --detach origin/main`)
- **WHEN** `brd fold` runs in the lease, or its dry run
- **THEN** only the lease's own fixups are folded; the published ones and their targets stay as they are
  [@test] crates/history-rewrite/src/autosquash_test.rs (`a_fold_in_a_lease_leaves_the_fixups_the_upstream_of_its_home_has`)
  [@test] crates/bd-lease/src/lease_test.rs (`a_session_on_the_upstream_of_a_home_behind_it_rewrites_only_its_own_commits`)

#### Scenario: A lease on the main branch of a remote
- **GIVEN** the home branch has no upstream, and the lease works on `origin/main`, which has a fixup and its target
- **WHEN** `brd fold` runs in the lease
- **THEN** only the lease's own fixups are folded, also when a virtual branch pushed under the remote has them
  [@test] crates/history-rewrite/src/autosquash_test.rs (`a_fold_in_a_lease_on_the_main_of_a_remote_leaves_its_fixups`)

#### Scenario: A remote named with a slash
- **GIVEN** the home branch has no upstream, and the lease works on `main` of a remote named `my/fork`
- **WHEN** `brd fold` runs in the lease
- **THEN** only the lease's own fixups are folded: the remotes are the names `git remote` lists
  [@test] crates/history-rewrite/src/autosquash_test.rs (`a_fold_in_a_lease_on_the_main_of_a_remote_named_with_a_slash_leaves_its_fixups`)

#### Scenario: An upstream whose ref is gone or not fetched yet
- **GIVEN** the upstream of the home branch is configured but its ref does not exist: its remote branch was deleted and
  pruned, or the repository is a clone of an empty one, committed to before its first push
- **WHEN** `brd fold` runs in the lease
- **THEN** the upstream publishes nothing and no read of the range names a missing ref: the fold folds the lease's own
  fixups, and `main` of a remote still publishes its commits
  [@test] crates/history-rewrite/src/autosquash_test.rs (`a_fold_in_a_lease_of_a_home_whose_upstream_is_gone_reads_no_missing_ref`)
  [@test] crates/history-rewrite/src/autosquash_test.rs (`a_fold_in_a_lease_of_a_clone_of_an_empty_repository_reads_what_the_home_lacks`)

#### Scenario: A home branch ahead of its upstream
- **GIVEN** the home branch has a commit its upstream lacks, not pushed yet
- **WHEN** `brd fold` runs in the lease
- **THEN** the range is what the home branch lacks: that commit is no target, a fixup of it in the lease an orphan
  [@test] crates/history-rewrite/src/autosquash_test.rs (`a_fold_in_a_lease_of_a_home_ahead_of_its_upstream_reads_what_the_home_lacks`)

#### Scenario: Its git processes in a lease
- **WHEN** a fold runs in a lease
- **THEN** its git processes are the pinned ones, with no baseline to look for
  [@test] crates/bd-cli/src/process_budget_test.rs (`a_fold_in_a_lease`)

### Requirement: `brd squash`: In a lease it squashes the commits its home branch lacks on the detached HEAD

In a lease of the pool, the commits ahead of its home branch and of the published refs (`brd fold`) MUST take the
place of the commits ahead of the baseline, also in a lease on a branch (`-b`): a commit either has is
`not_ahead_of_baseline`. The squash MUST move the detached HEAD of the lease itself (compare-and-swap, `option
no-deref`) and leave it detached; `brd undo` of its token moves it back. `--sync` there is `detached_head` before
anything is written (`brd reword` above).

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

#### Scenario: A commit the upstream of a home branch behind it has
- **WHEN** it names commits the upstream has and the home branch lacks
- **THEN** it is `not_ahead_of_baseline`, nothing changed
  [@test] crates/bd-lease/src/lease_test.rs (`a_session_on_the_upstream_of_a_home_behind_it_rewrites_only_its_own_commits`)

#### Scenario: Its git processes in a lease
- **WHEN** a squash runs in a lease
- **THEN** its git processes are the pinned ones, with no baseline to look for
  [@test] crates/bd-cli/src/process_budget_test.rs (`a_squash_in_a_lease`)
