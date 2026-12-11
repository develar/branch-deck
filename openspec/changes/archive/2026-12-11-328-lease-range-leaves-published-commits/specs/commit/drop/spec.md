## MODIFIED Requirements

### Requirement: `brd drop`: In a lease it drops the commits its home branch lacks on the detached HEAD

In a lease of the pool, the commits ahead of its home branch and of the published refs (its upstream, `master` and
`main` of each remote) MUST take the place of the commits ahead of the baseline: a commit the
home branch has stays `drop_in_home` (above), one only a published ref has is `not_ahead_of_baseline`. The drop MUST
move the detached HEAD of the lease itself with its files (guarded move, `option no-deref`, compare-and-swap) and leave
it detached; `brd undo drop:` moves both back.

#### Scenario: An unlanded commit of a lease
- **WHEN** a session drops a commit of its detached lease that the home branch lacks
- **THEN** the commit and its file leave the lease, HEAD stays detached, the home branch does not move
- **AND** `brd undo` of its token brings them back on the detached HEAD, and `brd lease pick` lands what is left
  [@test] crates/history-rewrite/src/drop_commits_test.rs (`a_drop_in_a_lease_moves_its_detached_head_with_its_files`)
  [@test] crates/bd-lease/src/lease_test.rs (`a_session_squashes_and_drops_its_unlanded_commits_in_the_detached_lease`)

#### Scenario: A commit the upstream of a home branch behind it has
- **GIVEN** the home branch is behind its upstream, and the lease works on the upstream
- **WHEN** a session drops a commit the upstream has and the home branch lacks
- **THEN** it is `not_ahead_of_baseline`, nothing changed
  [@test] crates/bd-lease/src/lease_test.rs (`a_session_on_the_upstream_of_a_home_behind_it_rewrites_only_its_own_commits`)

#### Scenario: Its git processes in a lease
- **WHEN** a drop runs in a lease
- **THEN** its git processes are the pinned ones, with no baseline to look for
  [@test] crates/bd-cli/src/process_budget_test.rs (`a_drop_in_a_lease`)
