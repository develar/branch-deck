## ADDED Requirements

### Requirement: run: pin of [host] pins a slot of the host to the lease

A run in a slot of a lease of a commit whose `[host]` has `pin = true` MUST ask for the pin of its lease
(`RunSpec::pin`, `the lease <holder>`) and note its host beside its records (`<alias>.pin`); `--no-pin`, a checkout of no
lease and a commit without the key MUST ask for none. An agent without the feature `pin` MUST be refused before the start.

#### Scenario: A run of a lease in a repository of pin
- **WHEN** a run of a lease starts in a repository of `pin = true` in `[host]`
- **THEN** its `Start` has `"pin": "the lease <holder>"`, and `<alias>.pin` beside its records names the affinity
- **AND** a commit without the key asks for no pin, and an agent without the feature `pin` refuses with `bad_config`
  (exit 75) before the start, naming the upgrade
  [@test] crates/host-client/src/run_test.rs (`a_run_of_a_lease_pins_its_slot_in_a_repository_of_pin_and_an_agent_before_pins_refuses_it`)
  [@test] crates/host-link/src/config_test.rs (`pin_of_host_pins_the_slots_of_the_leases_and_needs_the_feature`)

### Requirement: follow, cancel, fetch, forget, runs: cancel-unfinished unpins the checkout on the hosts of its pins

`brd-host cancel-unfinished`, which each end of a lease runs, MUST send `Request::Unpin` of the checkout to each host of
its `<alias>.pin` and forget the note once the host took it; a host that does not answer MUST keep its note.

#### Scenario: The end of a lease with pins
- **WHEN** a lease ends whose checkout pinned slots on two hosts, one of which does not answer
- **THEN** the answering host gets the unpin, its note goes, and the other note stays for the next end
  [@test] crates/host-client/src/unfinished_test.rs (`the_end_of_a_lease_unpins_its_slot_on_each_host_of_its_pins`)

### Requirement: serve: A run of a pin waits for its one slot and says why

A run of a pin MUST say at once why it waits for its slot, with the run of its lease that holds it and for how long,
and wait for it as long as a run of its lease holds it, never ending with `slot_timeout` behind its own lease.

#### Scenario: The next run of a lease behind its gate
- **WHEN** the gate of a lease holds its pinned slot and the next run of the lease starts
- **THEN** that run says `waits for slot <n> of <repository>, pinned to this lease, which its run <gate> holds for
  <time>: one series, one warm tree; `--no-pin` runs it in another slot, cold`, a run of another checkout runs in the
  other slot meanwhile, and the waiting run runs in the pinned slot after the gate
- **AND** `brd-host slots` names the pin of a slot while it lives: `pinned to <affinity> (the lease <holder>) for <time>`
  [@test] crates/host-agent/tests/serve.rs (`the_runs_of_a_pin_wait_for_its_one_slot_and_another_checkout_takes_the_other`)
  [@test] crates/lease-pool/src/host_runs_test.rs (`the_queue_line_names_the_wait_the_runs_ahead_the_lent_slots_the_quarantine_and_an_upgrade_of_git`)
  [@test] crates/host-agent/src/table_test.rs (`the_lines_name_the_pin_of_a_slot_while_it_lives`)
