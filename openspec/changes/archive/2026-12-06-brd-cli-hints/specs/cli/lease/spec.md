## MODIFIED Requirements

### Requirement: Return: A lease id returns the slot that holds that lease

`--lease-id` without `--workspace` MUST return the slot that holds that lease when the worktree of `-C` (or of the
current directory) holds no lease or another one, so a coordinator returns the lease of another session from the
shared checkout. When no slot holds that lease, the return MUST be `no_lease` (exit 2) whose message names the lease,
not the checkout it ran in.

#### Scenario: A return by lease id from another checkout
- **WHEN** a coordinator runs `brd lease return --lease-id <id>` in the shared checkout
- **THEN** the slot that holds that lease is returned
  [@test] crates/bd-lease/src/lease_test.rs (`a_return_by_lease_id_from_another_checkout_returns_the_slot_of_the_lease`)

#### Scenario: An id that no slot holds
- **WHEN** no slot holds the lease id: a lease returned already, or an id of no lease
- **THEN** the return is `no_lease`, and its message says that no slot of the pool holds the lease and that it was
  returned already or is no lease of this pool
  [@test] crates/bd-lease/src/lease_test.rs (`a_return_by_lease_id_from_another_checkout_returns_the_slot_of_the_lease`, `a_return_refuses_unlanded_commits_a_dirty_tree_and_a_busy_slot`)

## ADDED Requirements

### Requirement: Status: The brief status is one flat object per slot

`brd lease status --brief` MUST print one flat object per slot (`lease_status_brief`): its `slot`, `state` and `path`
and, for a slot with a lease, the `holder`, `branch`, `lease_id` and `holder_alive` of the lease, small enough to read
whole without a script. `--holder <name>` MUST keep only the slots of the leases of that holder, with and without
`--brief`. `--brief` conflicts with `--processes`.

#### Scenario: The brief status of the pool
- **WHEN** `brd lease status --brief` runs
- **THEN** each slot is one flat object: `slot`, `state`, `path`, and of a lease `holder`, `branch`, `lease_id`,
  `holder_alive`
- **AND** with `--holder <name>` only the slots of that holder, in both forms; a holder of none lists none
  [@test] crates/bd-lease/src/lease_test.rs (`the_brief_status_is_one_flat_object_per_slot_and_holder_keeps_the_slots_of_a_holder`)
