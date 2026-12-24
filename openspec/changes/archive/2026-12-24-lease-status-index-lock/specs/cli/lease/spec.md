## MODIFIED Requirements

### Requirement: Get: An index lock no process owns is removed

An `index.lock` that no process owns (a git killed in the slot) MUST be removed before each `status` of the pool, which
would write no index beside it, and by a get, also where the slot is at the commit already. The checkout MUST wait for
the lock of a live process; a `status` MUST wait for it at most 3 s and go on.

#### Scenario: A killed git left the index lock
- **WHEN** a git killed in the slot left its `index.lock`
- **THEN** the get removes it and moves the slot
  [@test] crates/bd-lease/src/lease_test.rs (`a_get_removes_the_index_lock_a_killed_git_left_in_the_slot`)

#### Scenario: A killed git left the index lock where nothing moves
- **WHEN** a git killed in the slot left its `index.lock`, and the slot is returned, or leased at the commit it is at
- **THEN** the return and the get remove it, so their `status` and the gits of the holder can write the index
  [@test] crates/bd-lease/src/lease_test.rs (`a_return_and_a_get_that_moves_nothing_remove_the_index_lock_a_killed_git_left`)

#### Scenario: The index lock of a live process
- **WHEN** a live process holds the `index.lock` of the slot
- **THEN** the get waits for it

#### Scenario: A return beside the index lock of a live process
- **WHEN** a live process holds the `index.lock` of the slot for the whole return
- **THEN** the return goes on, and the lock stays
  [@test] crates/bd-lease/src/lease_test.rs (`a_return_leaves_the_index_lock_of_a_live_process_in_place`)
