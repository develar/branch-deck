## MODIFIED Requirements

### Requirement: In a lease: An update onto the baseline is `lease_follows_home`

In a lease of the pool `brd update` onto the baseline MUST be refused as `lease_follows_home` (exit 4), the message
naming `brd lease follow`, `brd lease pick` and the owner of the shared checkout: the lease follows the branch it was
cut from, and an update onto a newer baseline would make its pick refuse it (`source_on_newer_baseline`). Its
`next_steps` MUST be `brd -C <lease> lease follow`, the update onto that branch without landing.

#### Scenario: `brd update` in a lease
- **GIVEN** a worktree leased from the pool
- **WHEN** `brd update` runs there
- **THEN** it is `lease_follows_home` (exit 4), the message naming `brd lease follow`, `brd lease pick` and the owner of
  the shared checkout
- **AND** `next_steps` is `brd -C <lease> lease follow`, with the global options of the command line
  [@test] crates/bd-lease/src/lease_pick_test.rs (`an_update_in_a_lease_is_refused_and_its_session_is_closed_with_abort`)
