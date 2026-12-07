## ADDED Requirements

### Requirement: Get: A get below the minimum waits for a sweeper on its volume

A get below the minimum free space after the trash MUST wait while a sweeper holds the lock of a trash of a pool on its
volume (`waiting for the sweeper of the trash`), once, never under the clones lock, up to 2 minutes or until the volume
has the minimum, before it reclaims, trims, shrinks or evicts. The keeper MUST end its relief and its prune ahead there.

#### Scenario: A sweeper frees the volume
- **GIVEN** a sweeper deletes the trash of a return on the volume of the pool
- **WHEN** a get finds the volume below the minimum free space
- **THEN** it waits for the sweeper, gets the slot once the volume has the minimum, and reclaims, trims, shrinks and
  evicts nothing
  [@test] crates/bd-lease/src/lease_clean_test.rs (`a_get_below_the_minimum_waits_for_the_sweeper_before_any_other_relief`)

### Requirement: Clean rules: A return leaves its trash to a sweeper

A return of `brd` MUST leave its trash and that of the gone runs to `brd sweep-trash`, a process it does not wait for,
at the lowest priority, its disk I/O throttled on macOS until the volume has less free space than 1.5 times
`branchdeck.leaseMinFree`, and name its pid (`trash_sweeper`). One sweeper per trash, by a lock beside it. A sweep MUST
claim a directory by a rename before it deletes it. A sweeper that cannot start leaves the delete to the return.

#### Scenario: The return answers before the delete
- **WHEN** a return applies its rules and its sweeper starts
- **THEN** it answers with the pid of the sweeper, its trash is a `left-…` directory, and only what its rules defer in
  the slot went before the answer
  [@test] crates/bd-lease/src/lease_clean_test.rs (`a_return_leaves_its_trash_to_a_sweeper_and_answers_before_the_delete`)
  [@test] crates/lease-pool/src/trash_sweep_test.rs (`a_return_leaves_its_trash_to_the_sweeper_and_deletes_only_what_its_rules_defer`)

#### Scenario: The sweep
- **WHEN** the sweeper runs
- **THEN** it deletes the trash that runs left and that of the gone runs, keeps the trash of a run that lives, and exits
  [@test] crates/lease-pool/src/trash_sweep_test.rs (`a_sweeper_deletes_the_left_and_the_gone_trash_and_keeps_a_live_one`)
  [@test] crates/bd-cli/tests/sweep_trash.rs (`the_sweeper_deletes_the_gone_and_the_left_trash_and_exits`)

#### Scenario: A second sweeper
- **WHEN** a sweeper starts while another holds the lock of the trash
- **THEN** it deletes nothing and exits
  [@test] crates/lease-pool/src/trash_sweep_test.rs (`a_second_sweeper_does_not_start_while_one_runs`)

#### Scenario: A sweeper that cannot start
- **WHEN** the sweeper of a return cannot start
- **THEN** the return deletes its trash and that of the gone runs before it answers, with their bytes
  [@test] crates/lease-pool/src/trash_sweep_test.rs (`a_sweeper_that_cannot_start_leaves_the_delete_to_the_return`)

#### Scenario: A sweep that stops
- **WHEN** a sweep that stops at the minimum free space claimed a directory
- **THEN** the rest of it goes back to the sweep of any run as a `left-…` directory
  [@test] crates/lease-pool/src/trash_sweep_test.rs (`a_stopped_sweep_gives_back_what_it_claimed`)

#### Scenario: The disk I/O of the sweeper
- **WHEN** the sweeper starts on macOS
- **THEN** its disk I/O is throttled (`IOPOL_THROTTLE`); elsewhere its niceness lowers its I/O
  [@test] crates/lease-pool/src/trash_sweep_test.rs (`the_sweeper_throttles_its_disk_io_on_macos`)

#### Scenario: The sweeper on a volume low on space
- **WHEN** the volume of the trash has less free space than 1.5 times `branchdeck.leaseMinFree`
- **THEN** the sweeper ends its throttle at its next look, once every 256 entries
  [@test] crates/lease-pool/src/trash_sweep_test.rs (`the_sweeper_takes_its_full_io_below_one_and_a_half_of_the_minimum`)

## MODIFIED Requirements

### Requirement: Clean rules: The trash is deleted once the slots are free

Once the slot is free the return, `brd lease clean` once every slot it marked is free again, and `brd lease reclaim`
once every slot it reclaimed is free, MUST delete their trash, counting `freed_bytes` in the same walk, and the trash of
a run whose process is gone; a path that can't be deleted stays and is named in `trash_left`. A return with a sweeper
leaves both to it. `freed_bytes` MUST count what each unlink frees, never more than the volume gains.

#### Scenario: The trash of a gone run
- **WHEN** the trash of a run whose process is gone is in the pool
- **THEN** the return deletes it with its own
  [@test] crates/bd-lease/src/lease_clean_test.rs (`a_return_deletes_through_the_trash_and_what_a_gone_run_left_there`)

#### Scenario: The bytes freed
- **WHEN** the trash is deleted
- **THEN** an unlink counts nothing while another hard link keeps the file, else on macOS the private size of the file
  (`ATTR_CMNEXT_PRIVATESIZE`, read once a directory by `getattrlistbulk` before its deletes), else its blocks
- **AND** `brd lease clean` also prints `volume_freed_bytes`, what the volume gained (`statfs` before and after)
  [@test] crates/lease-pool/src/lease_clean_test.rs (`a_clone_frees_only_the_blocks_it_shares_with_no_other_file`, `a_hard_link_frees_nothing_while_another_link_keeps_the_file`)
