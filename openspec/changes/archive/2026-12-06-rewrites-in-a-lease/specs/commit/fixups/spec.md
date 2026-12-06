## MODIFIED Requirements

### Requirement: Target resolution: A fixup without a matching older commit is an orphan

A fixup without a matching older commit (the target is newer, or outside the range) MUST be an orphan: it is reported
and MUST NOT be squashed. In a lease of the pool the range is the commits its home branch lacks (`brd fold`), so a
target a pick landed on the home branch is outside it.

#### Scenario: The target is newer or outside the range
- **WHEN** no older commit of the range matches the fixup, as the target is newer or outside the range
- **THEN** it is an orphan: reported and not squashed
  [@test] crates/history-rewrite/src/autosquash_test.rs (`orphans_a_fixup_without_an_older_target`)

#### Scenario: The target is on the home branch of a lease
- **WHEN** `brd fold` runs in a lease and the target of a fixup is on its home branch
- **THEN** the fixup is an orphan: reported and not squashed
  [@test] crates/history-rewrite/src/autosquash_test.rs (`a_fold_in_a_lease_moves_its_detached_head`)
