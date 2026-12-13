

### Requirement: Get: A proof holds only while the fsmonitor daemon of its return runs

The proof MUST record the stat of the socket of git's fsmonitor daemon of the slot (`fsmonitor--daemon.ipc` in its git
dir) after the `status` of the return, and MUST hold only while that socket did not move and a daemon listens on it
(`git fsmonitor--daemon status`), and not where it recorded no socket and a daemon the pool keeps watches now. Another
daemon answers the token in the index with every file, so the get MUST run the `status`, which writes the index.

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

#### Scenario: A daemon that came up after the return
- **GIVEN** no daemon ran at the `status` of the return, and the pool started one at its end
- **WHEN** a get reserves the slot while that daemon watches it
- **THEN** the proof refuses, and the get runs the `status`, which writes the daemon's token into the index
- **AND** the get asks `fsmonitor--daemon status` once, for the proof and the `status` together
  [@test] crates/bd-lease/src/clean_proof_test.rs (`a_daemon_that_came_up_after_the_return_refuses_a_proof_that_names_no_socket`)
  [@test] crates/bd-cli/src/process_budget_test.rs (`a_lease_return_and_get_beside_the_fsmonitor_daemon_of_the_slot`)
