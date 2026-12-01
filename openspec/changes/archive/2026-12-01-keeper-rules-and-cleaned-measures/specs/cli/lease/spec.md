## MODIFIED Requirements

### Requirement: Disk: The bytes of a slot are kept and refreshed by what changed

The bytes of a slot MUST be kept in `$GIT_COMMON_DIR/branch-deck/disk/`, a file a slot, with its `returned`, its
reclaimed lease, whether it was leased, its mark of the history and the parts of its roots; `pool.json` there keeps the
output bases of the main worktree, the orphans and the trash. On macOS the default refresh MUST ask the history what
changed since that mark and walk only the changed parts. A slot that left the pool leaves `disk/`; the `disk.json` of
brd before 1.20 MUST stay.

#### Scenario: A changed file
- **WHEN** the history names a changed file of a slot
- **THEN** the refresh walks its deepest saved part, and a path no saved part holds selects its root
- **AND** the report streams the cached overview, then each finished slot
  [@test] crates/pool-disk/src/disk_test.rs (`disk_usage_streams_the_saved_report_then_each_finished_slot`, `a_changed_path_selects_the_deepest_saved_part_of_the_deepest_root`)

#### Scenario: A full walk
- **WHEN** the history lost events, the mark is none or of another volume, nothing was saved, or `--fresh` is given
- **THEN** the full slot is walked; a new root alone is walked whole

#### Scenario: A host slot cleaned after its measure
- **WHEN** the keeper cleaned a host slot after its saved measure (`cleaned_at` of the lend table)
- **THEN** the report walks the slot in full before every other walk, whatever the history says, and says `in full,
  first: the keeper cleaned it since its measure`; its saved bytes never show as what it holds
  [@test] crates/pool-disk/src/disk_test.rs (`a_host_slot_cleaned_after_its_measure_is_walked_again_first`)

#### Scenario: Linux, Windows and the output bases of the main worktree
- **WHEN** the report runs on Linux or Windows
- **THEN** a slot keeps its returned/leased cache policy, with 15 minutes for a leased slot, and the output bases of the
  main worktree and the orphans hold for 15 minutes
- **AND** on macOS the history checks the output bases of the main worktree, the orphans and the trash as it checks a
  slot

#### Scenario: The saved slots for a shrink
- **WHEN** a shrink orders the leased slots by the bytes of their build dirs
- **THEN** it reads them from `disk/` without a lock or a walk
  [@test] crates/pool-disk/src/disk_test.rs (`cached_build_bytes_are_the_build_roots_of_the_saved_slots`)

#### Scenario: The bytes of brd before 1.20
- **WHEN** a slot that `disk/` has not saved has bytes in the `disk.json` of brd before 1.20
- **THEN** it shows them with their age until its first walk, which they cannot spare, and the file stays
  [@test] crates/pool-disk/src/disk_test.rs (`the_bytes_of_brd_before_show_until_the_first_walk_of_a_slot`)

### Requirement: Host slots: The keeper relieves the idle host slots used longest ago first

Below the minimum still, the keeper MUST relieve the idle host slots of every pool of the volume (`relieve_across`),
one by one, used longest ago first whatever its repository, a live pin's last and only below half of the minimum: in each,
`cleaning` meanwhile so no run gets it, its clean rules with keep 0 and age 0 as the shrink applies them, then, below
the minimum still, its Bazel output bases, its Bazel servers stopped first, as the trim removes them with a slot.

#### Scenario: The relief of the host slots
- **WHEN** the volume is below the minimum after the steps of the free slots
- **THEN** the keeper relieves the idle host slots, the one used longest ago first, until the volume has its minimum
- **AND** each relief moves the `generation` of the slot
  [@test] crates/bd-lease/src/host_slots_test.rs (`the_keeper_relieves_the_idle_host_slots_used_longest_ago_first_until_the_volume_has_its_minimum`)

#### Scenario: A busy host slot and a server that does not exit
- **WHEN** a host slot is not idle, or a process of a run works in it, or a server of it does not exit
- **THEN** the slot is not touched, and a server that does not exit keeps every base

#### Scenario: The coldest slot of any pool and the slot of a pin
- **WHEN** the volume of several pools is below the minimum
- **THEN** the idle host slot used longest ago goes first, whatever its repository, and the slot of a live pin only
  below half of the minimum, after every other slot
- **AND** the line of the keeper names each slot with the rule that took it: `<repository> <n> <bytes> (the coldest
  idle slot)` or `(pinned, below half of the minimum)`
  [@test] crates/bd-lease/src/host_slots_test.rs (`a_relief_across_the_pools_takes_the_coldest_slot_first_whatever_its_repository`, `a_relief_takes_the_slot_of_a_live_pin_last_and_only_below_half_of_the_minimum`, `a_relief_across_the_pools_takes_a_pinned_slot_last_and_only_below_half_and_names_each_rule`)
  [@test] crates/host-agent/tests/serve/lend.rs (`the_keeper_keeps_the_minimum_free_space_once_per_volume_and_waits_after_a_relief_that_left_it_low`)
