## ADDED Requirements

### Requirement: Host slots: A pin keeps one slot for the runs of its lease

A lend that asks for a pin (`LendRequest::pin`) MUST take the slot pinned to its checkout and wait for it while it is
lent, else take an idle slot that no live pin holds and pin it; a lend of another checkout MUST never take a pinned
slot. A run that waits for its pinned slot MUST wait for nobody's slot and the runs behind it not for it.

#### Scenario: The gate of a lease and its next run
- **WHEN** the gate of a lease holds its pinned slot and the next run of the lease asks for a slot
- **THEN** that run waits for the pinned slot alone (`Queued::pinned` names the slot and the run of the lease that
  holds it), a run of another checkout takes another slot, and the idle pinned slot is no slot for it
- **AND** at the give-back of the gate the waiting run gets the pinned slot, ahead of runs that waited longer
  [@test] crates/bd-lease/src/host_slots_test.rs (`a_pin_keeps_one_slot_for_the_runs_of_its_lease_and_no_other_checkout_takes_it`)

### Requirement: Host slots: A pin lives 6 hours after its last run or until its lease ends

A pin MUST live while its slot is lent and for 6 hours after its last run gave the slot back; a lend MUST take a pin
past its life away, and an unpin of its checkout (`unpin`) MUST take it at once.

#### Scenario: A lapsed pin and an unpin
- **WHEN** a pin waited 6 hours since its last run, or the end of its lease unpins its checkout
- **THEN** any run takes its slot, and a second unpin finds none
  [@test] crates/bd-lease/src/host_slots_test.rs (`a_pin_lapses_six_hours_after_its_last_run_and_the_end_of_its_lease_unpins_it`)

### Requirement: Host slots: A fill keeps a slot for each pin and one beside them

A fill MUST keep the live pins and one unpinned slot beside them, at least `branchdeck.hostSlots` and at most
`branchdeck.hostSlotsMax` (unset: none past `branchdeck.hostSlots`), and add a slot only while the volume keeps
`branchdeck.leaseMinFree` and one `branchdeck.hostSlotReserve` (60 GiB without it) beside each new slot and one more.

#### Scenario: Two pins of a pool of one slot
- **WHEN** a pool of `branchdeck.hostSlots` 1 and `branchdeck.hostSlotsMax` 3 gets one pin, then two, then three
- **THEN** a fill keeps 2, then 3 slots, and none past 3; a volume without room for a new slot gets none
  [@test] crates/bd-lease/src/host_slots_test.rs (`a_fill_keeps_a_slot_for_each_pin_and_one_beside_them_up_to_the_max_while_the_volume_has_room`)

## MODIFIED Requirements

### Requirement: Host slots: An idle host slot is cleaned once it waited after its last run

The keeper MUST apply the clean rules of the slot's own `.branchdeck.toml` to an idle host slot that waited
`branchdeck.hostSlotIdleClean` (6 hours without it; `0` never) since its last run gave it back, when no clean came after
that run; a slot never lent, one that is not idle, one with a process of a run in it and the slot of a live pin stay
as they are.

#### Scenario: A slot idle after its run
- **WHEN** a host slot waited idle the time of `branchdeck.hostSlotIdleClean` since its last run, or 6 hours without it
- **THEN** its clean rules run once, not sooner, and never with `0`
  [@test] crates/bd-lease/src/host_slots_test.rs (`an_idle_host_slot_is_cleaned_once_it_waited_after_its_last_run`)

#### Scenario: The slot of a live pin
- **WHEN** an idle host slot is pinned to the checkout of a lease whose pin lives
- **THEN** the idle clean leaves it as it is, whatever `branchdeck.hostSlotIdleClean`, and cleans it once the pin lapsed
  [@test] crates/bd-lease/src/host_slots_test.rs (`the_idle_clean_keeps_the_slot_of_a_live_pin_hot`)

### Requirement: Host slots: The keeper relieves the idle host slots used longest ago first

Below the minimum still, the keeper MUST relieve the idle host slots of every pool of the volume (`relieve_across`),
one by one, the one used longest ago first whatever its repository, the slots of live pins last and only below half
of the minimum, until the volume has the minimum: in each,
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
  [@test] crates/bd-lease/src/host_slots_test.rs (`a_relief_across_the_pools_takes_the_coldest_slot_first_whatever_its_repository`, `a_relief_takes_the_slot_of_a_live_pin_last_and_only_below_half_of_the_minimum`)
  [@test] crates/host-agent/tests/serve/lend.rs (`the_keeper_keeps_the_minimum_free_space_once_per_volume_and_waits_after_a_relief_that_left_it_low`)
