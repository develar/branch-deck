## MODIFIED Requirements

### Requirement: slots: --shrink gives the slots past a limit back in its own process

`--shrink <n>` MUST give the host slots past `n` back to the pool in its own process
(`lease_pool::host_slots::shrink`), also without a running `serve`, and keep `n` as the limit of later fills, with
the time it set it. The table MUST say that the host lends at most that many slots of the repository, with the age of
its shrink and the command that raises it; `limit` stays the word of the slot limit of the pool
(`branchdeck.leaseMaxSlots`, `brd-host disk`).

#### Scenario: A shrink without the agent
- **WHEN** `brd-host slots --local --shrink <n>` runs, also without a running `serve`
- **THEN** the host slots past `n` go back to the pool
- **AND** `n` stays the limit of later fills
  [@test] crates/bd-host/tests/cli.rs (`slots_shows_the_lend_table_and_shrinks_it_without_the_agent`)

#### Scenario: The line of the limit
- **WHEN** `brd-host slots` shows a table with the limit of a shrink
- **THEN** its first line says `the host lends at most <n> of them (kept by the shrink of <age> ago; `brd-host slots
  --local -C <repo> --shrink N` on the host raises it)`, and `kept by a shrink` for a limit of a build before, which
  kept no time
  [@test] crates/host-agent/src/table_test.rs (`the_limit_of_a_shrink_says_when_the_shrink_set_it_and_how_to_raise_it`, `the_lines_of_a_table_name_the_limit_the_queue_and_each_slot`)


### Requirement: serve: A run of a pin waits for its one slot and says why

A run of a pin MUST say at once why it waits for its slot, with the run of its lease that holds it and for how long,
and wait for it as long as a run of its lease holds it, never ending with `slot_timeout` behind its own lease. A run
that waits for a slot of the pool MUST name the idle pinned slots it cannot take and why, and a run that takes the idle
slot of the pin of another lease MUST say whose.

#### Scenario: The next run of a lease behind its gate
- **WHEN** the gate of a lease holds its pinned slot and the next run of the lease starts
- **THEN** that run says `waits for slot <n> of <repository>, pinned to this lease, which its run <gate> holds for
  <time>: one series, one warm tree; `--no-pin` runs it in another slot, cold`, a run of another checkout runs in the
  other slot meanwhile, and the waiting run runs in the pinned slot after the gate
- **AND** `brd-host slots` names the pin of a slot while it lives: `pinned to <affinity> (the lease <holder>) for <time>`
  [@test] crates/host-agent/tests/serve.rs (`the_runs_of_a_pin_wait_for_its_one_slot_and_another_checkout_takes_the_other`)
  [@test] crates/lease-pool/src/host_runs_test.rs (`the_queue_line_names_the_wait_the_runs_ahead_the_lent_slots_the_quarantine_an_upgrade_of_git_and_the_pins_it_cannot_take`)
  [@test] crates/host-agent/src/table_test.rs (`the_lines_name_the_pin_of_a_slot_while_it_lives`)

#### Scenario: A run that takes the idle slot of a pin
- **WHEN** the only slot is idle under the pin of a lease whose run ended, and a run of another checkout starts
- **THEN** it runs in that slot and its log says `the idle slot of the pin of the lease <holder> (<affinity>), idle
  <n> min: no idle slot without a pin was left`; `brd-host runs` names its slot with the choice `yielded` and the time
  the pin was idle, and the pin is gone
  [@test] crates/host-agent/tests/serve.rs (`a_run_of_another_checkout_takes_the_idle_slot_of_a_pin_and_says_so`)

#### Scenario: The idle pinned slots a waiting run cannot take
- **WHEN** a run that waits for a slot of the pool finds idle pinned slots it cannot take
- **THEN** its wait line and its `slot_timeout` end with `; idle but pinned: slot <n> to the lease <holder>, whose
  queued run <run> waits for it` and `slot <n> to the lease of this run, which asked for no pin`
  [@test] crates/lease-pool/src/host_runs_test.rs (`the_queue_line_names_the_wait_the_runs_ahead_the_lent_slots_the_quarantine_an_upgrade_of_git_and_the_pins_it_cannot_take`)

### Requirement: stats: A run writes its slot and how its lend chose it

A lend MUST say how it chose the slot (`affinity`, `idle` with why it missed the slot of its affinity, `yielded` for
the idle slot of a pin of another lease), whether it waited in the queue of the slots, whether a clean came since the
last run of the slot, and whether the run got or kept a pin; the supervisor MUST write it to `slot.json`, and the line
of the run MUST carry it as `slot`.

#### Scenario: Each kind of choice
- **WHEN** a run gets the slot that no run used, a run of the same affinity waits for it and gets it as it comes
  free, the next run of that affinity gets it at once, and a run of another affinity waits for it and gets it
- **THEN** their lends say `idle`, `affinity` after a wait, `affinity`, and `idle` after a wait; a repeat of a lend
  that the run holds already says no choice, which no supervisor asks for
- **AND** the line of the run has `"slot": {"n": <n>, "choice": "<choice>", "waited": true}`, `waited` only after a
  wait; a line of a supervisor of a build before it has no `slot`, and a choice of a later build reads as `other`
  [@test] crates/bd-lease/src/host_slots_test.rs (`a_lend_says_whether_it_got_the_slot_of_its_affinity_and_whether_it_waited`)
  [@test] crates/host-agent/src/history_test.rs (`a_run_leaves_its_line_in_the_month_of_its_end_as_its_directory_goes`)
  [@test] crates/lease-pool/src/host_history_test.rs (`the_summary_counts_per_repository_the_runs_that_got_the_slot_of_their_affinity`)

#### Scenario: Two idle slots
- **WHEN** two slots are idle, one of them used last by the affinity of the run and the other idle longer
- **THEN** the lend takes the slot of the affinity and says `affinity`; a run of an affinity that neither had takes
  the slot idle longest and says `idle`, though another affinity used the other one later
  [@test] crates/bd-lease/src/host_slots_test.rs (`a_lend_names_the_slot_of_its_affinity_over_one_idle_longer_and_else_the_one_idle_longest`)

#### Scenario: A clean since the last run of the slot
- **WHEN** the slot of an affinity is cleaned after the give-back of its run, by hand, by the clean after a run once
  one is due, by the idle clean, or by a relief, and the next run of that affinity gets it
- **THEN** its lend says `affinity` and `cleaned`, and the line has `"cleaned": true`; the run after a give-back with
  no clean says no `cleaned`; a table whose give-back wrote no `returned` (a build before it) counts the clean of the
  second of the last lend or later
- **AND** a last run of the affinity that ended before its checkout (a refusal while it waited for its pack, a cancel)
  leaves the files of the checkout before it, and the next lend says `affinity` without `cleaned`: the table does not
  tell it
  [@test] crates/bd-lease/src/host_slots_test.rs (`a_lend_of_the_slot_of_its_affinity_says_whether_a_clean_came_since_its_last_run`)
  [@test] crates/lease-pool/src/host_history_test.rs (`the_summary_counts_per_repository_the_runs_that_got_the_slot_of_their_affinity`)

#### Scenario: A lend that took the slot of a pin
- **WHEN** no idle slot without a pin is left and a run of another checkout takes the idle slot of a pin
- **THEN** its lend says `yielded`, why it missed the slot of its affinity, whether it pinned the slot, and how long the
  pin it took was idle; the line has `"choice": "yielded"`, `"pinned": true` for a run that pinned it and
  `"yielded_idle_ms"`
- **AND** the summary counts the yields of a repository and the median time the pins they took were idle: `; <n> took
  the idle slot of a pin of another lease, idle p50 <time>` in the line of its slots
  [@test] crates/bd-lease/src/host_slots_test.rs (`a_run_of_another_checkout_takes_the_idle_pin_used_longest_ago_once_no_unpinned_slot_is_idle`)
  [@test] crates/lease-pool/src/host_history_test.rs (`the_summary_counts_the_runs_that_took_the_idle_slot_of_a_pin`)

#### Scenario: Why a lend missed the slot of its affinity
- **WHEN** a lend of `idle` or `yielded` finds no idle slot whose last lend had the affinity of the run
- **THEN** it says `missed`: `lent` when a slot of the affinity is lent to another run of the same checkout,
  `unavailable` when one is not ready for a run (its give-back, clean, shrink or fill, a quarantine, a lease not
  `ready`), else `no_slot`; a repeat says none
  [@test] crates/bd-lease/src/host_slots_test.rs (`a_lend_that_misses_the_slot_of_its_affinity_says_why`)
