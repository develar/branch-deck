## ADDED Requirements

### Requirement: serve: A heavy run of the lane of the host goes ahead of the other heavy runs

A heavy run whose class of measures `branchdeck.hostLaneClasses` (global config) matches MUST join ahead of every
waiting run that is not of the lane, the head too, behind the runs of the lane, an exclusive head whose drain began,
and a run passed 8 times; each run it goes ahead of MUST count a pass. It MUST fit up to `branchdeck.hostLaneCores`
(below the cores of the host) past the host beside the holders, never beside a holder of the whole host.

#### Scenario: A landing beside a gate
- **GIVEN** a host of 20 cores with `branchdeck.hostLaneCores` 8, a gate that holds 16 and two runs that wait
- **WHEN** a run of the lane that needs 12 joins
- **THEN** it takes the turn at once, where a run of no lane that needs 12 waits
- **AND** a second run of the lane waits ahead of the two runs, a third behind it, and a later run of another group
  behind the lane
- **AND** a look of a run of the lane puts its lane back on its entry after a rewrite of an older build dropped it
  [@test] crates/lease-pool/src/host_turn_test.rs (`a_run_of_the_lane_joins_ahead_of_the_queue_and_fits_up_to_its_cores_past_the_host`)
  [@test] crates/host-link/src/heavy_test.rs (`a_class_is_of_the_lane_that_a_pattern_of_the_host_names`)
  [@test] crates/host-agent/src/turn_test.rs (`the_lines_name_a_priority_and_prioritize_says_where_the_run_moved`)

#### Scenario: A stream of landings
- **GIVEN** a gate that waits behind a holder
- **WHEN** 9 runs of the lane join one after another
- **THEN** the first 8 wait ahead of the gate and the ninth behind it
  [@test] crates/lease-pool/src/host_turn_test.rs (`a_stream_of_lane_runs_passes_a_waiting_run_at_most_8_times`)

#### Scenario: A holder of the whole host
- **WHEN** a run of the lane joins while a run without a measure or an exclusive run holds the turn
- **THEN** it waits for that holder, whatever `branchdeck.hostLaneCores`
  [@test] crates/lease-pool/src/host_turn_test.rs (`a_run_of_the_lane_waits_for_a_holder_of_the_whole_host_and_for_an_exclusive_one`)

#### Scenario: The keys of the lane
- **WHEN** `branchdeck.hostLaneCores` names more than the cores of the host, or a repository's own config names
  `branchdeck.hostLaneClasses` or `branchdeck.hostLaneCores`
- **THEN** the cores past the host are one core fewer than the host, and the keys of the repository are not read
  [@test] crates/host-agent/src/supervise_test.rs (`the_cores_of_the_lane_stay_below_the_host`)
  [@test] crates/git-ops/src/lease_slot_test.rs (`the_keys_of_the_machine_come_from_the_global_config_alone`)
