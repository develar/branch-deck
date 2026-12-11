## ADDED Requirements

### Requirement: status: One line per agent with its state and its facts

`brd agents status [NAMES…]` MUST print one line per agent: `running`, `queued N` or `idle`, the start of the current
run, the context tokens of the last turn, the cost of its sessions, its generation, the first line of its last result,
the lease that its name holds in the pool of its checkout's repository and its runs of brd-host without their end;
then the load of the host (1, 5, 15 minutes, the cores). `--json` MUST print the same as an object.

#### Scenario: A running agent and an idle one
- **WHEN** w1 runs its second run and w2 is idle after one run
- **THEN** w1's line says `running` with the start of run 2, w2's `idle` with the first line of its result
- **AND** both name their context, cost and generation, and the last line is the load of the host

#### Scenario: The lease of an agent
- **WHEN** the pool of the agent's repository has a lease whose holder is the agent's name
- **THEN** its line names the path of that lease

### Requirement: stop: A stop drops the queue and ends the current run gracefully

`brd agents stop NAME` MUST drop the queued prompts of the agent and name them, then send SIGTERM to the claude of
its current run (by its pid and start time), SIGKILL after `--grace` (30 s), and return once the end of that run was
recorded; a stop of an idle agent MUST change nothing and say so.

#### Scenario: The stop of a running agent
- **WHEN** `brd agents stop w1` runs while w1 runs with a prompt queued
- **THEN** the queued prompt is dropped and named, claude gets SIGTERM, and the answer comes after the run's end

### Requirement: stop: A stop refuses while the agent holds runs of brd-host

While a checkout of the agent (its directory, and each lease its name holds) has a run of brd-host without its end
(`<run>.host` without `<run>.end.json` in `branch-deck/host/runs/` of its git directory), a stop MUST refuse with
`host_runs_held` (exit 4) naming them, as the end of claude ends their waits; `--force` MUST stop it anyway.

#### Scenario: A refused stop and a forced one
- **WHEN** the lease of w1 holds a run of brd-host without its end and `brd agents stop w1` runs
- **THEN** it refuses with `host_runs_held` naming the run, and nothing is stopped
- **AND** `brd agents stop w1 --force` stops it
