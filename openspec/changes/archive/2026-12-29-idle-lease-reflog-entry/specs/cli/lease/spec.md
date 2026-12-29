## MODIFIED Requirements

### Requirement: Get: A get takes over an idle lease before it adds a slot

After the free slots, before it adds a slot, a get MUST take over an idle lease, the oldest first: `ready`, its holder
process gone, no host slot, a linked worktree of this repository, no process in it but its Bazel servers, and quiet
for an hour, its get and the last move of its HEAD (the last entry of the slot's
`logs/HEAD`).

#### Scenario: An idle lease whose work landed
- **GIVEN** no free slot and an idle lease, quiet for an hour, whose commits landed
- **WHEN** a get runs
- **THEN** it takes the idle lease over instead of adding a slot
  [@test] crates/bd-lease/src/takeover_test.rs (`a_get_takes_over_an_idle_lease_whose_commits_landed`)
  [@test] crates/bd-cli/src/process_budget_test.rs (`a_lease_get_that_takes_over_an_idle_lease`)

#### Scenario: A holder recorded as a wrapper that exits at once
- **GIVEN** a holder recorded as a wrapper that exits at once (`cargo run`)
- **WHEN** a get runs within the hour of the get of that lease or of the last move of its HEAD
- **THEN** it does not take it over, since the agent of the lease just began it
  [@test] crates/bd-lease/src/lease_test.rs (`the_status_tells_whether_the_holder_of_a_lease_is_alive`)

#### Scenario: A `git gc` after the last move of the HEAD of an idle lease
- **GIVEN** an idle lease, quiet for an hour, whose commits landed, and a `git gc` that wrote its reflog again just now
- **WHEN** a get runs
- **THEN** it takes the idle lease over, since the last entry of the reflog is older than an hour
  [@test] crates/bd-lease/src/takeover_test.rs (`a_reflog_that_git_gc_wrote_again_does_not_keep_an_idle_lease_from_a_get`)
