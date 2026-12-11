## ADDED Requirements

### Requirement: status: One line per agent with its state and its facts

`brd agents status [NAMES…]` MUST print one line per agent: `running`, `queued N` or `idle`, the start of the current
run, the context tokens of the last turn, the cost of its sessions, its generation, the first line of its last result,
its leases and its runs of brd-host without their end (as `stop` finds them); then the load of the host (1, 5, 15
minutes, the cores). `--json` MUST print the same as an object.

#### Scenario: A running agent and an idle one
- **WHEN** w1 runs its second run and w2 is idle after one run
- **THEN** w1's line says `running` with the start of run 2, w2's `idle` with the first line of its result
- **AND** both name their context, cost and generation, and the last line is the load of the host
  [@test] crates/bd-agents/src/status_test.rs (`the_status_names_a_running_agent_and_an_idle_one_with_their_facts_and_the_load`)

### Requirement: status: The leases of an agent are those of its name and of its claudes in every pool of the machine

The leases of an agent MUST be each lease of a pool of this machine (the pool of the repository of its checkout, and
each pool whose slots live under `~/.branch-deck/pool`) whose holder is its name, or whose get ran for one of its
claudes (`holder_pid` with its start time) under another name.

#### Scenario: The lease of an agent
- **WHEN** the pool of the agent's repository has a lease whose holder is the agent's name
- **THEN** its line names the path of that lease
  [@test] crates/bd-agents/src/status_test.rs (`the_status_names_the_lease_that_the_name_of_the_agent_holds`, `a_checkout_below_its_top_level_finds_its_repository`)

#### Scenario: A lease under another name and one of another pool
- **WHEN** a claude of w1 took a lease under another name, and another pool of the machine has a lease of w1
- **THEN** the status names both leases and their runs of brd-host, and a stop refuses naming both runs
  [@test] crates/bd-agents/src/status_test.rs (`the_leases_of_an_agent_are_those_of_its_claudes_under_another_name_and_in_every_pool_of_the_machine`)

### Requirement: stop: A stop drops the queue and ends the current run gracefully

`brd agents stop NAME` MUST drop the queued prompts of the agent and name them, then send SIGTERM to the claude of
its current run (by its pid and start time), SIGKILL after `--grace` (30 s), and return once the end of that run was
recorded; a stop of an idle agent MUST change nothing but the queue and say so. When the supervisor of the run is
gone, the stop MUST start one after it dropped the queue, which records the end, so the stop never waits out the grace.

#### Scenario: The stop of a running agent
- **WHEN** `brd agents stop w1` runs while w1 runs with a prompt queued
- **THEN** the queued prompt is dropped and named, claude gets SIGTERM, and the answer comes after the run's end
- **AND** a stop of the idle agent then says that no run went on
  [@test] crates/bd-agents/src/status_test.rs (`a_stop_drops_the_queue_and_ends_the_run_with_sigterm`)

#### Scenario: The stop of a run whose supervisor died
- **WHEN** `brd agents stop w1 --grace 120s` runs while the claude of a run lives and its supervisor is gone
- **THEN** claude gets SIGTERM, a supervisor the stop started records the end with signal 15, not lost, and the stop
  answers without a SIGKILL
  [@test] crates/bd-agents/src/status_test.rs (`a_stop_of_an_agent_whose_supervisor_died_starts_one_that_records_the_end`)

### Requirement: stop: A run that a stop signalled ends with its signal

The end of a run whose claude a stop signalled and whose exit no supervisor saw (its supervisor was gone) MUST hold the
signal the stop sent, at the time it sent it, never `lost`, whichever supervisor records it: the one the stop started,
or one that a later reader starts.

#### Scenario: A stop that cannot start a supervisor
- **WHEN** the supervisor of the run is gone, its program too, and `brd agents stop w1 --grace 1s` runs
- **THEN** claude gets SIGTERM and the stop answers after the grace
- **AND** the supervisor that the next reader starts records the end with signal 15, not lost
  [@test] crates/bd-agents/src/status_test.rs (`a_run_that_a_stop_ended_while_no_supervisor_could_start_is_recorded_stopped_not_lost`)

### Requirement: stop: A prompt that a stop dropped never runs

A stop MUST drop the queue and read the current run under the lock of the agent, under which the supervisor takes a
prompt out of the queue and records its run: the stop either sees that run and ends it, or the prompt left the queue
before it and never runs, nor does the handoff run of a rotation before it. A handoff written before a stop ended its
run still rotates, and the next prompt gets the continuation.

#### Scenario: A prompt dropped as its run starts
- **WHEN** a stop drops the queued prompt after the supervisor read the queue and before it recorded the run
- **THEN** the supervisor records no run and starts no claude
  [@test] crates/bd-agents/src/supervisor_test.rs (`a_prompt_that_a_stop_dropped_before_its_record_does_not_run`)

#### Scenario: A prompt dropped before its handoff run
- **WHEN** the context is past the threshold and a stop drops the prompt after the supervisor read the queue
- **THEN** no handoff run is recorded or started, and the session stays
  [@test] crates/bd-agents/src/rotation_test.rs (`a_prompt_that_a_stop_dropped_gets_no_handoff_run`)

#### Scenario: A stop during the handoff run
- **WHEN** the handoff run wrote its handoff and `brd agents stop w1` ends it, dropping the prompt
- **THEN** the prompt never runs, and the next prompt starts generation 2 after the continuation
  [@test] crates/bd-agents/src/status_test.rs (`a_stop_during_a_handoff_run_leaves_its_continuation_to_the_next_prompt`)

### Requirement: stop: A stop refuses while the agent holds runs of brd-host

While a checkout of the agent has a run of brd-host without its end (`<run>.host` without `<run>.end.json` in
`branch-deck/host/runs/` of its git directory), or its run records cannot be read, a stop MUST refuse with
`host_runs_held` (exit 4) naming them; `--force` MUST stop it anyway. Its checkouts are its directory, its leases, and
the directory of each brd-host client under one of its claudes; a run started elsewhere whose client is gone is not
seen.

#### Scenario: A refused stop and a forced one
- **WHEN** the lease of w1 holds a run of brd-host without its end and `brd agents stop w1` runs
- **THEN** it refuses with `host_runs_held` naming the run, and nothing is stopped
- **AND** `brd agents stop w1 --force` stops it
  [@test] crates/bd-agents/src/status_test.rs (`a_stop_refuses_while_the_agent_holds_runs_of_brd_host_and_force_stops_it`)

#### Scenario: Run records that cannot be read
- **WHEN** the run records of the checkout of w1 cannot be read and `brd agents stop w1` runs
- **THEN** it refuses with `host_runs_held`, saying it cannot know the runs there, and the status names them unreadable
  [@test] crates/bd-agents/src/status_test.rs (`a_stop_refuses_when_the_run_records_of_a_checkout_cannot_be_read`)

## MODIFIED Requirements

### Requirement: Supervisor: A command that reads an agent starts the supervisor of work without one

`list`, `result`, `wait` and `status` MUST start a supervisor first when the last run of the agent has no end and its
supervisor is gone, or prompts are queued and it is gone, so a supervisor that died leaves no run unended and no queue
stalled, and a wait gets the end rather than `idle`.

#### Scenario: Work that no supervisor does
- **WHEN** prompts are queued, or the last run has no end, and the supervisor of the last run is gone
- **THEN** `brd agents list`, `result`, `wait` or `status` starts a supervisor, which runs the queue or closes the run, and the
  wait reports that end
- **AND** with a live supervisor they start none
  [@test] crates/bd-agents/src/supervisor_test.rs (`a_reader_starts_a_supervisor_for_a_run_or_a_queue_that_none_supervises`)

#### Scenario: A supervisor killed during its run
- **WHEN** the supervisor of a run is killed (`kill -9`), its claude ends with a result, and no spawn or resume follows
- **THEN** `brd agents wait` starts a supervisor, which records the end with the result, no exit code and not lost, and
  the wait reports that end
  [@test] crates/bd-cli/tests/agents.rs (`a_wait_starts_a_supervisor_for_the_run_of_a_killed_one_and_reports_its_end`)
