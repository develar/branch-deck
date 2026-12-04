## MODIFIED Requirements

### Requirement: Host slots: A pin keeps one slot for the runs of its lease

A lend that asks for a pin (`LendRequest::pin`) MUST take the slot pinned to its checkout and wait for it while it is
lent, else take an idle slot and pin it. A lend without a pin of its own MUST take an idle unpinned slot first, else
the idle pinned slot whose pin was used longest ago that no queued run of the pin waits for and that is not the pin of
its checkout, and take that pin away. A run that waits for its pinned slot MUST wait for nobody's slot, until the
pin goes.

#### Scenario: The gate of a lease and its next run
- **WHEN** the gate of a lease holds its pinned slot and the next run of the lease asks for a slot
- **THEN** that run waits for the pinned slot alone (`Queued::pinned` names the slot and the run of the lease that
  holds it), a run of another checkout takes another slot, and the idle pinned slot that the run of the pin waits for
  is no slot for it: its `Queued::held` names the slot and the waiting run
- **AND** at the give-back of the gate the waiting run gets the pinned slot, ahead of runs that waited longer
  [@test] crates/bd-lease/src/host_slots_test.rs (`a_pin_keeps_one_slot_for_the_runs_of_its_lease_that_wait_for_it`)

#### Scenario: Every idle slot pinned
- **WHEN** every idle slot is pinned to other leases and a run of another checkout asks for a slot
- **THEN** it takes the slot whose pin was used longest ago and says `SlotChoice::Yielded` with the pin it took; a
  pinning run pins it to its own lease, a run that pins nothing leaves it unpinned and its give-back refreshes no pin
- **AND** an idle unpinned slot goes first, and the next run of the lease that lost its pin takes another slot, cold,
  and pins it
  [@test] crates/bd-lease/src/host_slots_test.rs (`a_run_of_another_checkout_takes_the_idle_pin_used_longest_ago_once_no_unpinned_slot_is_idle`, `a_pin_lapses_six_hours_after_its_last_run_and_the_end_of_its_lease_unpins_it`)

#### Scenario: A pin that does not yield
- **WHEN** a pinned slot is lent, or a run that asked for no pin finds only the idle pin of its own lease
- **THEN** neither yields: the run waits, `Queued::held` names the pin of its own lease, and a run behind it waits
  until a slot is given back, as `position` counts the run ahead as one that could take the same slots
- **AND** two runs that wait take two idle pins in the order of the queue, as each comes free
  [@test] crates/bd-lease/src/host_slots_test.rs (`a_pinned_slot_yields_to_no_run_while_lent_or_to_a_run_of_its_own_lease`)

#### Scenario: A pin that went while its run waited
- **WHEN** a run waits for the slot of its pin and the pin is gone at its next ask (its lease ended)
- **THEN** it leaves its wait (`pin_waits`): `Queued::pinned` is none, and it counts as a run ahead of the runs behind it
- **AND** the slot given back goes to it first, and it pins it anew
  [@test] crates/bd-lease/src/host_slots_test.rs (`a_run_whose_pin_went_while_it_waited_leaves_its_wait_and_counts_as_a_run_ahead`)
