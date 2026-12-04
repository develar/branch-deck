## MODIFIED Requirements

### Requirement: run: --priority names the priority of a heavy run inside its group

`--priority high|normal|low` MUST name the priority of a run inside its group of the heavy queue, which its `Start`
and `Estimate` MUST carry as `priority`; without it the run keeps the priority of the waiting run it supersedes, else
normal. A low priority MUST also let the run yield to the runs of other groups that join, at most 8 times ("serve: The
heavy queue takes turns between the groups of its runs"). A named priority on an agent without the feature `priority`
MUST refuse with `bad_config` before the start.

#### Scenario: A run of a priority
- **WHEN** a run starts with `--priority high`
- **THEN** its `Start` and its `Estimate` have `"priority": "high"`, and a run without the flag has no `priority`
- **AND** a level other than `high`, `normal` and `low` refuses with `usage`
  [@test] crates/bd-host/src/cli_test.rs (`a_run_takes_its_group_from_the_lease_and_names_its_priority`)
  [@test] crates/host-client/src/run_test.rs (`a_run_of_a_priority_names_it_in_the_start_and_an_agent_before_priorities_refuses_it`)
  [@test] crates/host-link/src/proto_test.rs (`the_priority_of_a_run_is_an_optional_field_of_a_start_and_an_estimate_and_prioritize_a_request`)

#### Scenario: A run of the priority low
- **WHEN** a heavy run starts with `--priority low`
- **THEN** its join says `priority low: the runs of other groups that join go ahead of it, at most 8 times`, and
  `brd-host runs` says `, priority low: yields to the runs of other groups` of it while it waits
  [@test] crates/host-agent/src/turn_test.rs (`the_lines_name_a_priority_and_prioritize_says_where_the_run_moved`)
  [@test] crates/host-agent/tests/serve/heavy.rs (`a_low_heavy_run_yields_to_a_later_run_of_another_group`)

#### Scenario: An agent without the feature priority
- **WHEN** a run of `--priority` starts on an agent whose hello has no feature `priority`
- **THEN** the client refuses with `bad_config` (exit 75) before the start: `the agent on <alias> predates the
  priorities of the heavy queue, so it would queue this run first come first: `brd-host upgrade <alias>` sends this
  build`
  [@test] crates/host-client/src/run_test.rs (`a_run_of_a_priority_names_it_in_the_start_and_an_agent_before_priorities_refuses_it`)

### Requirement: follow, cancel, fetch, forget, runs: prioritize changes the priority of a waiting run

`brd-host prioritize <host> <run> high|normal|low` MUST give a heavy run that waits in the queue of the host that
priority inside its group and order the runs of its group again, as a join does, and say where it moved; a low one
MUST yield from then on to the runs of other groups that join, and say so. A holder MUST
change nothing, and a run that the turn does not name MUST refuse with `unknown_run`.

#### Scenario: A waiting run
- **WHEN** `brd-host prioritize studio <run> high` names a run that waits behind runs of its group
- **THEN** it moves ahead of those of a lower priority, never ahead of the head or of a turn of another group, and the
  command prints `run <run> waits with the priority high in its group: place <n> of the queue, was <m>, ahead of
  <runs>; the runs of other groups keep their turns`; its later looks keep the order
  [@test] crates/lease-pool/src/host_turn_test.rs (`prioritize_moves_a_queued_run_inside_its_group_and_leaves_a_holder_as_it_is`)
  [@test] crates/host-agent/src/turn_test.rs (`the_lines_name_a_priority_and_prioritize_says_where_the_run_moved`)

#### Scenario: A waiting run made low
- **WHEN** `brd-host prioritize studio <run> low` names a run that waits
- **THEN** it moves behind the runs of its group of a higher priority, and the command prints `run <run> waits with the
  priority low in its group: place <n> of the queue, was <m>; it yields to the runs of other groups that join, at most
  8 times`; the runs of other groups that join later go ahead of it, and a run made normal again no longer yields
  [@test] crates/host-agent/src/turn_test.rs (`the_lines_name_a_priority_and_prioritize_says_where_the_run_moved`)

#### Scenario: A holder, an unknown run and an older agent
- **WHEN** the run holds the turn, the turn does not name it, or the agent has no feature `priority`
- **THEN** a holder prints `run <run> holds the heavy turn already: its priority orders nothing`, an unknown run
  refuses with `unknown_run`, and an older agent refuses with `agent_failed` and the upgrade before the request
  [@test] crates/host-agent/src/turn_test.rs (`the_lines_name_a_priority_and_prioritize_says_where_the_run_moved`)
  [@test] crates/host-client/src/run_test.rs (`a_run_of_a_priority_names_it_in_the_start_and_an_agent_before_priorities_refuses_it`)

### Requirement: serve: The heavy queue takes turns between the groups of its runs

A new heavy run MUST NOT pass the head, a run of its own group, or a run that 8 runs of the turns are ahead of, nor,
as a run of the priority low, a run that is not low; behind the last of those it MUST join before the first run with
more runs of its group ahead than its own group has waiting, else last. A run that is not low MUST then step back over
the low runs of other groups that wait directly before that place behind those floors: a low run yields to the runs
of other groups, within the same 8. So the order is first come first inside a group, and exactly first come first with
one waiting run per group and no low run. The turns MUST keep none of the short lane's state.

#### Scenario: A group of many runs and a later run of another group
- **GIVEN** a group of many waiting heavy runs from checkouts of their own, such as the agents of one orchestrating
  session, none of them with 8 runs of the turns ahead of it
- **WHEN** a heavy run of another group, or of a checkout without a group, joins the queue later
- **THEN** it waits behind the first waiting run of that group, not behind all of them, also when a short run waits at
  the end of the queue, and the runs of each group keep their order
- **AND** it passes every run from its place to the end, a short run there too, and the head of the queue alone is
  admitted, as before
  [@test] crates/lease-pool/src/host_turn_test.rs (`the_queue_takes_turns_between_groups_and_each_group_keeps_its_order`, `a_short_run_at_the_end_of_the_queue_keeps_the_turns_of_the_groups`)
  [@test] crates/host-agent/tests/serve/heavy.rs (`the_heavy_queue_takes_turns_between_the_groups_of_its_runs`)

#### Scenario: Runs without a group
- **WHEN** heavy runs of other checkouts join without `--group`, each checkout with at most one run waiting, also a
  checkout whose run took the turn from the head of the queue and that joins again
- **THEN** each is of the group of its checkout, and they wait first come first exactly as before the groups
- **AND** a second waiting run of one checkout waits behind the first waiting runs of the other checkouts
  [@test] crates/lease-pool/src/host_turn_test.rs (`without_groups_the_runs_of_checkouts_with_one_run_waiting_each_are_first_come_first`)

#### Scenario: How often a run is passed
- **WHEN** runs of other groups join while a run waits, any count of groups, while the head can start or not
- **THEN** at most 8 runs of the turns get ahead of it, counting those that wait ahead of it and those that took the
  turn ahead of it; a joining run passes it only when a run whose round is above the count of the joining group's
  waiting runs stands at or ahead of it behind the joining run's barriers, so a run of round 0 behind a run of a later
  round is passed too, within its budget, and a run with no run of a later round ahead of it is passed by none
- **AND** a run of the turns that leaves the queue without the turn (a cancel, a start of `admit_now` refused `busy`,
  the end of its process, a write of the table that failed) counts none: the count is derived from `groups.json`,
  which names the runs that each run went ahead of and whether it took the turn
- **AND** the runs that a low run yields to count in the same 8: a low run passed 8 times is passed by none
- **AND** with the 4 passes of the short lane a run waits at most 12 runs longer than first come first; behind long
  runs that wait goes on while its client is in contact, and only a run that no client follows or waits for ends
  with `abandoned` after 2 h
  [@test] crates/lease-pool/src/host_turn_test.rs (`a_run_is_passed_by_the_turns_at_most_eight_times_whatever_the_count_of_groups`, `a_first_waiting_run_behind_a_run_of_a_later_round_is_passed_within_its_budget`, `a_run_of_the_turns_that_is_gone_or_whose_table_write_failed_counts_no_pass`)
  [@test] crates/lease-pool/src/host_estimate_test.rs (`the_estimate_places_a_run_where_the_join_puts_it_over_generated_queues`)

#### Scenario: The short lane, the head, the supersede and the starts at once
- **WHEN** a short run, an exclusive head, a run that supersedes or a start of `admit_now` meets the turns of the groups
- **THEN** a run of the turns adds no pass of the short lane (`passes.json`), sets no join of its own from another run
  and counts its load bound from its own join; a short run still joins ahead of the runs it may pass, a backlog that
  the turns passed too, and no run of the turns goes ahead of the head (index 0 of the queue)
- **AND** a run that supersedes a run of its group takes its place, the runs it went ahead of, and the passes that runs
  of the turns made of it, so a run that an agent starts again is not passed 8 more times; one of another group takes
  its own turn, and the passes of the run it replaces end with it; an exclusive run, its drain and its pass, and a start
  of `admit_now` keep their rules
  [@test] crates/lease-pool/src/host_turn_test.rs (`the_short_lane_the_head_and_the_supersede_keep_their_rules_beside_the_turns`, `a_run_that_supersedes_a_run_of_another_group_takes_its_own_turn`, `a_run_that_supersedes_a_run_of_its_group_keeps_the_passes_of_its_place`, `a_short_run_goes_ahead_of_the_runs_that_wait_for_more_and_runs_beside_the_holder`, `a_heavy_run_that_fits_starts_past_an_exclusive_run_whose_drain_ended`)
  [@test] crates/host-agent/tests/serve/admit.rs (`of_two_starts_that_admit_at_once_on_a_free_host_one_runs_and_the_other_is_busy`)

#### Scenario: A table that an older build rewrote
- **WHEN** a supervisor of an older build rewrites `turn.json` without `group`, and `passes.json` without the fields it
  does not know, as builds 1.24 to 1.27 do
- **THEN** no turn changes, as the groups and their passes are in `groups.json`, which no older build reads or writes,
  and only the lines lose the group
- **AND** a run that `groups.json` does not name is of the group of its entry, its `--group`, else its affinity, else
  alone: the queue goes on and no run is lost
- **AND** no `groups.json` of any build makes the turn refuse: the file of the first build of the groups (no `schema`,
  a number of `passes` per run), which a host that ran it has and its supervisors write again after an upgrade, keeps
  its groups and the runs each went ahead of, and the passes of the runs that took the turn count no more: as each
  live supervisor of that build rewrites the file in its shape at its leave, the loss repeats through the window of
  the upgrade, until the last of them ends; a
  file of a later schema, after a downgrade, and one that does not parse name no group and no pass, and every waiting
  run gets its whole budget of 8 again; the next join writes the file of this schema; a field of a mark that the build
  does not know is ignored
- **AND** of those two the log of the agent (`~/Library/Logs/brd-host.log`) and the log of the run that read it say
  `<path> has the schema <n> of a later build of brd-host, and this one reads 1: …` or `<path> does not parse (…): …`
  [@test] crates/lease-pool/src/host_turn_test.rs (`a_rewrite_by_an_older_build_changes_no_turn_and_without_the_groups_a_run_is_of_its_checkout`, `the_groups_of_the_queue_name_their_schema_and_a_file_of_a_later_build_or_that_does_not_parse_starts_anew`, `the_groups_of_the_first_build_of_the_groups_keep_their_turns_after_an_upgrade`, `a_mark_of_the_groups_with_a_field_or_a_value_this_build_does_not_read_keeps_its_group_and_passes`)
  [@test] crates/host-agent/src/turn_test.rs (`a_note_of_the_groups_of_the_queue_reaches_the_line_of_the_run_and_the_log_of_the_agent`)
  [@test] crates/host-agent/src/log_test.rs (`a_note_of_the_heavy_queue_reaches_the_log_of_the_agent`)

#### Scenario: A priority inside a group
- **WHEN** a run of `--priority high` joins after runs of its group that wait with `normal`, or `brd-host prioritize`
  changes the priority of a waiting run
- **THEN** after its turn places it, the runs of its group and its class (short, exclusive or neither) are ordered by
  priority over their own places, first come first within one priority, and the join says `by its priority, goes ahead
  of <n> run(s) of its group: <runs>`
- **AND** the head keeps its place, the runs of other groups keep their turns (a low run yields to them as they join,
  below), a long run never takes the place of a short one, no pass of the turns or of the short lane counts, and the run keeps its own join
- **AND** the priority is in `groups.json`; `brd-host runs` says `, priority <level> in its group` of a waiting run whose
  priority is not normal, and an estimate places a run by the same order
  [@test] crates/lease-pool/src/host_turn_test.rs (`a_high_run_goes_ahead_of_the_normal_runs_of_its_group_never_of_another_group_nor_the_head`, `the_priority_never_moves_a_long_run_into_the_place_of_a_short_one`)
  [@test] crates/lease-pool/src/host_estimate_test.rs (`an_estimate_places_a_run_by_its_priority_and_its_commit_as_the_queue_places_it`)
  [@test] crates/host-agent/src/turn_test.rs (`the_lines_name_a_priority_and_prioritize_says_where_the_run_moved`)

#### Scenario: A low run yields to the runs of other groups
- **GIVEN** runs of the priority low (`--priority low`, `brd-host prioritize`) of a group, such as every run of an
  orchestrating session that gives way to the lanes of other sessions
- **WHEN** a run of another group that is not low joins
- **THEN** it goes ahead of the low runs of other groups that wait directly before its place by the turns, and names
  each in `groups.json` as a run it went ahead of: one pass each
- **AND** it never goes ahead of the head, of a run of its own group, of a run passed 8 times, nor of a run that is not
  low behind a low run in the middle of the queue, such as one that a low short run went ahead of
- **AND** a low run that joins goes behind every run that is not low, and the low runs of two groups take turns among
  themselves; with no low run in the queue a run that is not low takes its place as before
- **AND** a run that supersedes a low run of its group takes its place and its passes, and stays low unless it names
  another priority; an estimate places a run of each priority as the join does; the history of a heavy run keeps the
  priority it waited with (`queue.priority`, none for normal)
  [@test] crates/lease-pool/src/host_turn_test.rs (`a_low_run_yields_to_the_runs_of_other_groups_at_most_eight_times`, `the_yield_of_low_runs_keeps_the_turns_and_the_budget_over_generated_queues`)
  [@test] crates/lease-pool/src/host_estimate_test.rs (`the_estimate_places_a_run_where_the_join_puts_it_over_generated_queues`)
  [@test] crates/host-agent/src/history_test.rs (`the_watch_of_a_heavy_run_writes_its_place_and_its_wait_in_the_queue`)
  [@test] crates/host-agent/tests/serve/heavy.rs (`a_low_heavy_run_yields_to_a_later_run_of_another_group`)
