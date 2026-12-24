## ADDED Requirements

### Requirement: Get: A get ends with a status where the fsmonitor does not vouch for the index

Where the gits of the slot ask an fsmonitor (the daemon the pool keeps, once it watches, or a `core.fsmonitor` that is
no false), a get MUST ask it after the checkout and the seed whether it vouches for the index (one `ls-files -f` of the
top-level files), and when it does not, run one `status` that writes the index (`WarmIndex`). Elsewhere it MUST start no
process for this. A failure of either MUST NOT fail the get.

#### Scenario: The daemon drops its tokens during the checkout
- **WHEN** git's fsmonitor daemon loses events as the get checks out the slot, and gives a new token
- **THEN** the last step of the get is the `status` that writes the index, also where the slot was at the commit already
- **AND** the daemon vouches for the index of the lease, so a `status` that may not write it stats only what changed
  [@test] crates/bd-lease/src/lease_test.rs (`a_get_whose_checkout_outdates_the_fsmonitor_token_writes_a_status_into_the_index`)
  [@test] crates/git-ops/src/lease_slot_test.rs (`the_fsmonitor_vouches_for_the_index_until_the_daemon_gives_a_new_token`)

#### Scenario: A token that died since the return
- **GIVEN** the proof of the return holds
- **WHEN** the daemon dropped its tokens since the return, or stopped, and the check of the get starts another
- **THEN** the get runs one `status`, after the checkout, and none before it
- **AND** the next get, whose daemon knows the token, runs none
  [@test] crates/bd-lease/src/clean_proof_test.rs (`a_token_the_fsmonitor_daemon_forgot_since_the_return_costs_a_proven_slot_one_status`)

#### Scenario: A daemon that knows the token
- **WHEN** the daemon vouches for one top-level file of the slot
- **THEN** the get runs the one `ls-files` and no `status` for it
  [@test] crates/bd-cli/src/process_budget_test.rs (`a_lease_return_and_get_beside_the_fsmonitor_daemon_of_the_slot`)

#### Scenario: No top-level file is tracked
- **WHEN** no top-level file of the slot is tracked, so none can tell
- **THEN** the index counts as one the fsmonitor does not vouch for
  [@test] crates/git-ops/src/lease_slot_test.rs (`an_index_without_a_top_level_file_is_not_vouched_for`)

#### Scenario: A slot without an fsmonitor
- **WHEN** the repository sets no `core.fsmonitor` or a false one, and no daemon of the pool watches the slot
- **THEN** the get runs no `ls-files`
  [@test] crates/git-ops/src/lease_slot_test.rs (`the_gits_of_a_slot_ask_an_fsmonitor_by_the_config`)
  [@test] crates/bd-cli/src/process_budget_test.rs (`a_lease_get_and_return`)

## REMOVED Requirements

### Requirement: Get: A proof holds only while the fsmonitor daemon of its return runs

**Reason**: the socket of the daemon tells of a daemon that started anew, not of one that dropped its tokens and runs on.
The end of the get asks the daemon itself, whatever the proof says.

**Migration**: "Get: A get ends with a status where the fsmonitor does not vouch for the index".
