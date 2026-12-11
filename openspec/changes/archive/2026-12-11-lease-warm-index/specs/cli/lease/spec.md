## ADDED Requirements

### Requirement: Get: A proof holds only while the fsmonitor daemon of its return runs

The proof MUST record the stat of the socket of git's fsmonitor daemon of the slot (`fsmonitor--daemon.ipc` in its git
dir) after the `status` of the return, and MUST hold only while that socket did not move and a daemon listens on it
(`git fsmonitor--daemon status`). Another daemon answers the token in the index with every file, so the get MUST run
the `status`, which writes the index.

#### Scenario: The daemon of the return runs on
- **GIVEN** git's fsmonitor daemon listened on its socket at the return of the slot
- **WHEN** a get reserves the slot while that daemon listens on the same socket
- **THEN** the proof holds, and the get runs no `status`
  [@test] crates/bd-lease/src/clean_proof_test.rs (`a_fsmonitor_daemon_that_stopped_or_started_anew_since_the_return_runs_the_status`)

#### Scenario: A daemon that stopped or started anew
- **WHEN** the daemon stopped since the return, its socket left in place as a reboot or a kill leaves it, or a daemon
  started anew with a new socket, or the proof of an older brd names no socket
- **THEN** the proof refuses ("the fsmonitor daemon is not the one of the return"), and the get runs the `status`
  [@test] crates/bd-lease/src/clean_proof_test.rs (`a_fsmonitor_daemon_that_stopped_or_started_anew_since_the_return_runs_the_status`)

### Requirement: Get: A checkout of every file ends with a status that writes the index

After a checkout of every file (a new slot without a clone, or a reused slot whose diff git refused) and after the seed,
without the clones lock, a get MUST run one `status` that writes the index (`WarmIndex`): the token of the checkout is
older than the files it wrote, and its index has no untracked cache. A failure of that `status` MUST NOT fail the get.

#### Scenario: A new slot by a full checkout
- **WHEN** a get adds a slot by a full checkout
- **THEN** its last step is the `status` that writes the index
- **AND** a later get that moves the slot by the diff runs no such `status`
  [@test] crates/bd-lease/src/lease_test.rs (`a_new_slot_by_a_full_checkout_writes_a_status_into_its_index`)
  [@test] crates/bd-cli/src/process_budget_test.rs (`a_lease_get_that_removes_an_unfinished_slot`)

## MODIFIED Requirements

### Requirement: Get: A get prints each step on stderr as it starts

A get MUST print each step on stderr as it starts, with the time since the get began (`brd lease get: [<time>]
<step>`): the reserves, the waits, the stop of the Bazel servers, the replay of the file events of a slot, the `status`
of a slot, the delete of the trash, the clone, the refresh of its index, the checkout, the download of the files of
Git LFS, the seed and the `status` after a full checkout. The JSON goes to stdout at the end, its `steps` each with
when it started (`at_ms`).

#### Scenario: The steps of a get
- **WHEN** a get runs
- **THEN** its steps arrive on stderr in order and the JSON on stdout at the end
- **AND** the core tells the same steps to its caller (`LeaseGetParams::progress`)
- **AND** the answer lists them in that order, each with when it started
  [@test] crates/bd-lease/src/clones_lock_test.rs (`the_steps_of_a_get_arrive_in_order`)

#### Scenario: A step names when it started
- **WHEN** a step starts 3 min 12 s after the get began
- **THEN** its line is `brd lease get: [3 min 12 s] <step>`, so a slow step shows in the gap to the next line
  [@test] crates/bd-lease/src/clones_lock_test.rs (`a_step_on_stderr_names_when_it_started`)

### Requirement: Get: A get of a free slot runs a fixed number of git processes

A get of a free slot MUST run a fixed number of git processes: the repository, the source HEAD, the pool config, one
`status` unless the proof of the return spares it, one `fsmonitor--daemon status` when the proof recorded a daemon,
and the HEAD of the slot, plus one `reset` when the slot is at another commit. A return that finds the slot clean MUST
run one `check-ignore` more on macOS, for its proof.

#### Scenario: The git of a get and a return
- **WHEN** a get leases a free slot and its return runs
- **THEN** they run the fixed processes
  [@test] crates/bd-cli/src/process_budget_test.rs (`a_lease_get_and_return`)

#### Scenario: A slot written since its return
- **WHEN** a tracked file of a free slot was written since its return, with the same content
- **THEN** the get runs the one `status` on macOS too, finds the slot clean and reuses it
  [@test] crates/bd-cli/src/process_budget_test.rs (`a_lease_get_of_a_slot_written_since_its_return`)
