## ADDED Requirements

### Requirement: spawn: An agent is a directory of its own under the agents directory

`brd agents spawn NAME --brief FILE` MUST make `<agents dir>/NAME/` with its `agent.json` (the checkout of `--dir`, else
the current directory; `--effort`, `high` by default; `--model`; the `claude` of the `PATH`; each `--env KEY=VALUE`),
queue the text of the brief as its first prompt and start its supervisor. The agents directory MUST be `--agents-dir`,
else `BRD_AGENTS_DIR`, else `~/.branch-deck/agents`.

#### Scenario: A spawn makes the agent and runs its brief
- **WHEN** `brd agents spawn w1 --brief brief.md --dir <checkout>` runs
- **THEN** `<agents dir>/w1/agent.json` names the checkout, the effort `high` and the `claude` found
- **AND** the supervisor runs the brief as run 1, and the answer names the agent, its session id and its directory

#### Scenario: A taken name, a bad name and an empty brief are refused
- **WHEN** a spawn names an agent that exists, a name with a character outside `A-Z a-z 0-9 . _ -`, or a brief that is
  missing or empty
- **THEN** it refuses with `agent_exists` (exit 4) or `invalid_arguments` (exit 2), and nothing is written

### Requirement: spawn: The first run starts a session of a fixed id in the checkout

A run MUST execute `claude -p` in the checkout of the agent with `--session-id <id> --name <name>` until its transcript
holds the `system/init` record of that session, `--resume <id>` after it, and `--model`, `--effort`,
`--dangerously-skip-permissions --output-format stream-json --verbose` and the prompt; its stdin MUST be null, its
stdout appended to the transcript of the generation and its stderr to `supervisor.log`.

#### Scenario: The first run starts the session, the second resumes it
- **WHEN** the first run of an agent and then a second one run
- **THEN** the first passes `--session-id <id> --name <name>`, the second `--resume <id>`, both in the checkout
- **AND** the transcript `gen1.jsonl` holds the records of both

#### Scenario: A first run that made no session starts it again
- **WHEN** the first run exits before claude wrote its init record
- **THEN** the next run passes `--session-id` again

### Requirement: Supervisor: One supervisor of a session of its own runs the runs of an agent

The supervisor MUST be a `brd agents supervise NAME` process that the spawn starts in a session of its own (`setsid`)
and does not wait for, so that the end of the spawner, of its terminal or of its ssh link ends neither the supervisor
nor its claude. At most one supervisor of an agent MUST run, by the flock of `supervisor.lock`; a second one exits at
once and changes nothing.

#### Scenario: The spawner exits and the run goes on
- **WHEN** `brd agents spawn` exits while the first run goes on
- **THEN** the run ends and its end is recorded, its supervisor in a session other than the spawner's

#### Scenario: A second supervisor exits at once
- **WHEN** a supervisor starts while another holds the lock of the agent
- **THEN** it exits 0 and runs nothing

### Requirement: Supervisor: Each run is a record written as it starts and replaced at its end

The supervisor MUST write `runs/<n>.json` as a run starts (its number, generation, session, kind, prompt file, start)
and replace it at the end with the end, the exit code or the signal, the duration, the text of the last `result` record
of the transcript, `is_error`, the cost and the context tokens, then append the line of the end to `ends.jsonl`.

#### Scenario: The record of an ended run
- **WHEN** a run ends whose claude printed a result and exited 0
- **THEN** its record holds the exit 0, the duration, the result text, the cost and the context of the last turn
- **AND** `ends.jsonl` names the agent and the run after the record was written

#### Scenario: A claude that fails
- **WHEN** claude exits 1 without a result, or is killed by a signal
- **THEN** the record holds the exit 1 or the signal, and no result

### Requirement: Supervisor: The binary installed now supervises the next run

Between two runs the supervisor MUST hand over to a new `brd agents supervise` of its program path and exit, so a
`brd` installed while a run goes on supervises the next run; every file of the agents directory MUST carry its schema
and be read with unknown fields ignored, so a `brd` of another version reads it.

#### Scenario: The next run starts from the program path
- **WHEN** a run ends and a prompt is queued
- **THEN** a new supervisor process of the program path runs it, and the one of the ended run exits

#### Scenario: A record of a newer brd is read
- **WHEN** a record holds a field this `brd` does not know
- **THEN** it reads the record, and a rewrite of it keeps what it knows

### Requirement: Supervisor: A run whose supervisor died is adopted or closed

A supervisor that starts and finds a run without its end MUST wait for the claude of that run while it lives (its pid
with its start time) and then record its end with the result of the transcript; when that claude is gone it MUST
record the end with `lost: true` and no exit code.

#### Scenario: The claude of a dead supervisor still runs
- **WHEN** a supervisor starts and the run without its end has a live claude
- **THEN** it records the end once that claude exits, with the result of the transcript

#### Scenario: The claude of a dead supervisor is gone
- **WHEN** a supervisor starts and the claude of the run without its end is gone
- **THEN** the run ends as `lost`, and the queue goes on

### Requirement: result: The result of a run is printed whole

`brd agents result NAME [--run N]` MUST print the text of the result of run N, else of the last ended run, with its
exit and duration, `--json` the record; an unknown agent MUST refuse with `unknown_agent` and a run that has not ended
or does not exist with `invalid_arguments`.

#### Scenario: The result of the last run and of a run by number
- **WHEN** `brd agents result w1` and `brd agents result w1 --run 1` run after two runs
- **THEN** the first prints the result of run 2, the second that of run 1

#### Scenario: An unknown agent and a run that is not there
- **WHEN** the agent or the run does not exist
- **THEN** it refuses with `unknown_agent` (exit 2) or `invalid_arguments` (exit 2)

### Requirement: list: The agents of the directory

`brd agents list` MUST print every agent of the agents directory, one line each with its name, `running`, `queued` or
`idle`, and its checkout; `--json` the list.

#### Scenario: The list of two agents
- **WHEN** one agent runs and another is idle
- **THEN** the list names both with their state, sorted by name
