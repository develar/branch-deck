## MODIFIED Requirements

### Requirement: Target resolution: A fixup without a matching older commit is an orphan

A fixup without a matching older commit (the target is newer, or outside the range) MUST be an orphan: it is reported
and MUST NOT be squashed. The range is the commits ahead of the baseline; in a lease of the pool, ahead of its home
branch and of the published refs (its upstream, `master` and `main` of each remote: `brd fold`), so a target a pick
landed or a remote published is outside it.

#### Scenario: The target is newer or outside the range
- **WHEN** no older commit of the range matches the fixup, as the target is newer or outside the range
- **THEN** it is an orphan: reported and not squashed
  [@test] crates/history-rewrite/src/autosquash_test.rs (`orphans_a_fixup_without_an_older_target`)

#### Scenario: The target is on the home branch of a lease
- **WHEN** `brd fold` runs in a lease and the target of a fixup is on its home branch
- **THEN** the fixup is an orphan: reported and not squashed
  [@test] crates/history-rewrite/src/autosquash_test.rs (`a_fold_in_a_lease_moves_its_detached_head`)

#### Scenario: A published fixup outside a lease
- **WHEN** `brd fold` runs on a branch whose upstream has a fixup and its target
- **THEN** neither is in the range: only the fixups ahead of the upstream are folded
  [@test] crates/history-rewrite/src/autosquash_test.rs (`a_fold_outside_a_lease_reads_the_commits_ahead_of_the_upstream`)

### Requirement: Commit: In a lease `brd fixup` fixes the commits its home branch lacks on the detached HEAD

In a lease of the pool, the target MUST be among the commits ahead of its home branch and of the published refs (`brd
fold`), and the commit MUST move the detached HEAD itself (compare-and-swap, `option no-deref`), which stays detached.
A target only a published ref has is `not_ahead_of_baseline`.

#### Scenario: A fixup in the detached lease
- **WHEN** a session runs `brd fixup <its commit> --fold` in its detached lease
- **THEN** the change is folded into its commit, HEAD stays detached, and `brd lease pick` lands the one commit
  [@test] crates/bd-lease/src/lease_test.rs (`a_session_fixes_its_unlanded_commit_with_brd_fixup_in_the_detached_lease`)

#### Scenario: A published target
- **GIVEN** the home branch is behind its upstream, and the lease works on the upstream
- **WHEN** a session runs `brd fixup` of a commit the upstream has and the home branch lacks
- **THEN** it is `not_ahead_of_baseline`, nothing committed
  [@test] crates/bd-lease/src/lease_test.rs (`a_session_on_the_upstream_of_a_home_behind_it_rewrites_only_its_own_commits`)
