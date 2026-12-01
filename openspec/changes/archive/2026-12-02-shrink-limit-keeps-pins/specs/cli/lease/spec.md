## MODIFIED Requirements

### Requirement: Host slots: A fill keeps a slot for each pin and one beside them

A fill MUST keep the live pins and one unpinned slot beside them, at least `branchdeck.hostSlots` and at most
`branchdeck.hostSlotsMax` (unset: none past `branchdeck.hostSlots`), and never past the limit of the last shrink. It
MUST add a slot only while the volume keeps `branchdeck.leaseMinFree` and one `branchdeck.hostSlotReserve` (60 GiB
without it) beside each new slot and one more.

#### Scenario: Two pins of a pool of one slot
- **WHEN** a pool of `branchdeck.hostSlots` 1 and `branchdeck.hostSlotsMax` 3 gets one pin, then two, then three
- **THEN** a fill keeps 2, then 3 slots, and none past 3; a volume without room for a new slot gets none
  [@test] crates/bd-lease/src/host_slots_test.rs (`a_fill_keeps_a_slot_for_each_pin_and_one_beside_them_up_to_the_max_while_the_volume_has_room`)

#### Scenario: Pins under the limit of a shrink
- **WHEN** the same pool has the limit 2 of a shrink and gets one pin, then two
- **THEN** a fill keeps 2 slots for the first pin, and none past 2 for the second
  [@test] crates/bd-lease/src/host_slots_test.rs (`a_fill_under_the_limit_of_a_shrink_keeps_a_slot_for_each_pin_up_to_the_limit`)
