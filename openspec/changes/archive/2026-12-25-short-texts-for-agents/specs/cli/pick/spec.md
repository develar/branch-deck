## ADDED Requirements

### Requirement: `brd lease pick --dry-run`: A conflict names the pick that opens it

`conflict.next` of a dry run MUST say that no conflict is open and name the `brd lease pick` that opens it, never a
`brd update --continue`.

#### Scenario: A dry run finds a conflict
- **WHEN** `brd lease pick --dry-run` finds a conflict
- **THEN** `conflict.next` names `brd lease pick` without --dry-run, and no `--continue`
  [@test] crates/bd-lease/src/lease_pick_test.rs (`a_dry_run_of_a_conflicting_lease_pick_names_the_pick_that_opens_the_conflict`)

