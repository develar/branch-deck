## MODIFIED Requirements

### Requirement: Trim: Past the limit the free slots a get would take last go first

Past the limit, the free slots of a pool MUST go one by one, the ones a get would take last first: the ones whose add
never finished in reverse order of joining, then the ones returned longest ago. A leased slot, a host slot and a slot
with a lease of any state MUST count and stay, and so MUST a free slot marked dirty, whose changes made without a lease
may be their only copy, and a named one never returned, such as a worktree that `brd lease adopt` kept where it was,
as the eviction keeps them.

#### Scenario: A pool past its limit
- **WHEN** a pool has more slots than its limit
- **THEN** its free slots past the limit go, the ones returned longest ago first, with their output bases
  [@test] crates/bd-lease/src/trim_test.rs (`a_trim_deletes_the_free_slots_past_the_limit_returned_longest_ago_first_with_their_output_bases`)

#### Scenario: A reclaimed slot past the limit
- **GIVEN** a reclaimed slot and two free slots returned after its lease went quiet
- **WHEN** a trim keeps two slots
- **THEN** the reclaimed slot goes, and the two free slots stay
  [@test] crates/bd-lease/src/takeover_test.rs (`the_trim_deletes_a_reclaimed_slot_before_the_free_slots_returned_after_its_lease_went_quiet`)

#### Scenario: A dirty slot and one never returned
- **WHEN** a trim comes to a free slot marked dirty, or a named one never returned
- **THEN** it stays, and the pool stays past its limit
  [@test] crates/bd-lease/src/trim_test.rs (`a_trim_keeps_a_dirty_free_slot_and_one_never_returned`)

## ADDED Requirements

### Requirement: Trim: Only a directory of the pool's repository goes

The removal of a slot (the trim, the eviction, the removal of the slots whose add never finished) MUST move only a
directory of the pool's repository: a linked worktree of it, its `.git` and its admin directory naming each other, or,
for a slot whose add never finished, a directory with no `.git`. Another directory at the path of a slot, such as a
worktree of another repository or a checkout a person made there, MUST stay as it is.

#### Scenario: A directory that is no worktree of the repository
- **WHEN** the `.git` of a free slot names no admin directory of the pool's repository
- **THEN** the slot stays as it is, with what is in it, and the next one goes instead
  [@test] crates/bd-lease/src/trim_test.rs (`a_free_slot_that_is_no_worktree_of_its_repository_stays`)
