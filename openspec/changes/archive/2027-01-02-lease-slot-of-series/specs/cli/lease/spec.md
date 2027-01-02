## ADDED Requirements

### Requirement: Get: A get of a series takes the slot of that series

The state MUST record the series each slot worked on last (`series`): the one the get was placed at, `--at
refs/branch-deck/series/<name>`, then the last one its lease parked; none for a lease of no series. Among the clean free
slots a get placed at a series MUST take a slot of that series first, the one returned last first, whoever holds the
lease: the name of a holder says nothing of its work.

#### Scenario: The next round of a series
- **GIVEN** free slots that a series parked from, and slots of others returned later
- **WHEN** a get runs with `--at refs/branch-deck/series/<name>` under any holder
- **THEN** it takes the slot of that series returned last, then the next one of the series
- **AND** once all of them are leased it takes a slot as a get of another series does
  [@test] crates/bd-lease/src/series_test.rs (`the_next_round_of_a_series_takes_its_own_slot_back`)
  [@test] crates/lease-pool/src/slot_choice_test.rs (`a_get_takes_the_slot_of_its_series_then_the_slot_that_costs_the_least`)
  [@test] crates/git-ops/src/series_test.rs (`only_the_active_ref_of_a_series_names_it`)

#### Scenario: The slot of the series is gone
- **WHEN** the directory of the slot of the series was deleted
- **THEN** the get takes another free slot
  [@test] crates/bd-lease/src/series_test.rs (`a_round_whose_slot_is_gone_takes_another`)

#### Scenario: Two gets of a series at once
- **WHEN** two gets of one series run at once and one slot of it is free
- **THEN** one takes that slot, and the other takes another free slot
  [@test] crates/bd-lease/src/series_test.rs (`two_gets_of_a_series_at_once_share_no_slot`)

#### Scenario: The series a slot records
- **WHEN** a lease placed at a series is returned without a park, or parks another series
- **THEN** the slot names the series of its get, or the one it parked last; a park with `--dry-run` records nothing
  [@test] crates/bd-lease/src/series_test.rs (`a_slot_names_the_series_of_its_get_then_the_one_it_parked_last`)

### Requirement: Get: A get leaves the slot of another series for last

A get MUST take a slot that another series worked in last only when no other clean slot is free, and then the one
returned longest ago: the series that parked a moment ago is the most likely to come back. A pool without series keeps
the order of its returns.

#### Scenario: A get of no series
- **GIVEN** free slots of series, and one that no series worked in
- **WHEN** gets of no series run
- **THEN** the first takes the slot no series worked in, the next one the slot of the series parked longest ago
- **AND** the series that parked last finds its slot
  [@test] crates/bd-lease/src/series_test.rs (`a_get_of_no_series_leaves_the_slot_parked_last_to_its_series`)

## MODIFIED Requirements

### Requirement: Get: The clean free slot returned last is leased first

Among the clean free slots that no series worked in last (`Slot::series` below) a get MUST take the one returned last
first (by its number in the pool, `returned`, never by the clock), then the ones never returned in the order they joined
the pool: the slot returned last has the warmest index and caches and the commit closest to the source.

#### Scenario: Several clean free slots
- **WHEN** a get chooses among clean free slots that no series worked in
- **THEN** it takes the one returned last first, also when a step back of the clock gave it an earlier time
  [@test] crates/bd-lease/src/lease_test.rs (`the_free_slot_returned_last_is_leased_first`)

#### Scenario: A reclaimed slot
- **GIVEN** a reclaimed slot and two free slots returned after its lease went quiet
- **WHEN** three gets choose among them
- **THEN** they take the free slot returned last, then the other, then the reclaimed slot
  [@test] crates/bd-lease/src/takeover_test.rs (`the_gets_take_a_reclaimed_slot_after_the_free_slots_returned_after_its_lease_went_quiet`)

### Requirement: Get: The shrink takes the free slots returned longest ago first

The shrink MUST take the free slots of every pool, the ones returned longest ago first (`returned_at`; a slot never
returned, then one returned before that field, first of all), and the slot each pool keeps for its next get only
after every other: clean before dirty, the slot of the series of the get, else the one returned last of those no series
worked in, else the one returned last.

#### Scenario: Free slots of several pools
- **GIVEN** free slots of several pools, returned at different times
- **WHEN** a get shrinks them
- **THEN** it takes them in the order of `returned_at` across pools, and each pool's next slot last
  [@test] crates/lease-pool/src/shrink_test.rs (`the_shrink_takes_the_free_slots_returned_longest_ago_across_pools_and_each_pools_next_one_last`, `the_next_slot_of_a_pool_is_the_one_its_get_would_take`)

#### Scenario: The slot of the series of the get
- **GIVEN** a get of a series below the minimum, whose slot was returned before the others
- **WHEN** the get shrinks the free slots
- **THEN** it takes the slot of the series last
  [@test] crates/lease-pool/src/shrink_test.rs (`the_shrink_of_a_get_of_a_series_takes_the_slot_of_the_series_last`)
  [@test] crates/lease-pool/src/slot_choice_test.rs (`the_slot_kept_for_the_next_get_is_the_one_of_its_series_else_the_warmest`)

### Requirement: Get: The eviction keeps leased, busy and three kinds of free slots

Only the slots on the volume the get measures MUST be candidates, as for the shrink. A slot with a lease of any state
(a host slot too) and one with a process in it but its Bazel servers MUST stay, and so MUST three free slots: the one
its own pool keeps for the get, as the shrink takes it last, one marked dirty, and one never returned.

#### Scenario: The next slot of the pool
- **WHEN** the eviction comes to the free slot its own pool keeps for the get
- **THEN** it stays, as the get reuses it warm where an eviction would make it clone the same worktree again

#### Scenario: A dirty slot and one never returned
- **WHEN** the eviction comes to a free slot marked dirty, whose changes made without a lease may be their only copy,
  or one never returned, such as a worktree that `brd lease adopt` kept where it was
- **THEN** it stays
  [@test] crates/bd-lease/src/lease_test.rs (`the_eviction_keeps_dirty_and_never_returned_free_slots`)

#### Scenario: A leased or busy slot
- **WHEN** a slot has a lease of any state (a host slot too), or a process in it but its Bazel servers
- **THEN** it stays
