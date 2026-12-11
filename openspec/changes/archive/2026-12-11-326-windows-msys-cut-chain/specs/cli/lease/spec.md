## MODIFIED Requirements

### Requirement: Get: A get records the process it runs for

A get MUST record the process it runs for, the nearest ancestor that is no shell or wrapper (the coding agent, the
terminal), with its start time (`holder_pid`, `holder_started`): the `pid` of a lease is of the get, which exits at
once. On Windows the ancestors MUST come from one snapshot of the process list (the pid, the parent and the exe of
each), a parent that started after its child or a shell whose parent is gone ending the chain.

#### Scenario: The holder of a lease
- **WHEN** a get records its lease
- **THEN** the lease names the nearest ancestor that is no shell or wrapper with its start time
- **AND** the status tells whether that holder is alive
  [@test] crates/bd-lease/src/lease_test.rs (`the_status_tells_whether_the_holder_of_a_lease_is_alive`)

#### Scenario: On Windows
- **WHEN** a get runs on Windows, under a `bash` or a `cmd` of the agent
- **THEN** the lease names the agent, read from the snapshot of the process list
- **AND** a parent pid that a younger process got since ends the chain there, as does a shell or wrapper whose parent
  is gone (a bash script of Git for Windows), and a process whose start the system won't tell (a service of another
  user) is no holder
  [@test] crates/sync-utils/src/process_scan_test.rs (`the_chain_skips_the_runners_of_windows_and_ends_at_a_younger_parent_or_a_runner_whose_parent_is_gone`)
  [@test] crates/sync-utils/src/process_scan_test.rs (`the_ancestors_of_this_process_are_read_on_every_platform`)

### Requirement: Reclaimed: The session that holds the slot is told by its process

The session that holds it MUST be told by its process: refused unless the holder (pid and start time) is an ancestor of
bd, on Windows too. The check MUST read the state, no git, with a process scan only in such a slot; a chain of
ancestors cut below the init process MUST refuse nothing.

#### Scenario: The holder is an ancestor
- **WHEN** the holder recorded with its pid and start time is an ancestor of bd
- **THEN** the command is not refused
  [@test] crates/sync-utils/src/process_scan_test.rs (`an_ancestor_is_a_process_above_this_one_with_its_start_time`)

#### Scenario: A chain cut below the init process
- **WHEN** the chain of the ancestors ends at a parent younger than its child, past a link whose start the system
  won't tell or not, or on Windows at a shell or wrapper whose parent is no longer in the list (bd run by a bash
  script of Git for Windows)
- **THEN** the holder is neither found nor denied, and the command is not refused
  [@test] crates/sync-utils/src/process_scan_test.rs (`the_chain_skips_the_runners_of_windows_and_ends_at_a_younger_parent_or_a_runner_whose_parent_is_gone`)

#### Scenario: A chain that ends at a program whose parent is gone
- **WHEN** on Windows the chain ends at a program that is no shell or wrapper whose parent is no longer in the list
  (`explorer` under the `userinit` that started it)
- **THEN** the chain is whole, and a live holder of another session is not an ancestor, so the command is refused
  [@test] crates/sync-utils/src/process_scan_test.rs (`the_chain_skips_the_runners_of_windows_and_ends_at_a_younger_parent_or_a_runner_whose_parent_is_gone`)
