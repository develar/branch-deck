---
name: brd agents
description: Requirements for brd agents, the headless Claude Code agents of a lead, each a directory of the agents directory whose prompts a supervisor of brd in a session of its own runs as claude -p of a fixed session, recording the start and the end of every run.
style: plain-1
targets:
  - crates/bd-agents/src/agents_command.rs
  - crates/bd-agents/src/agents_dir.rs
  - crates/bd-agents/src/records.rs
  - crates/bd-agents/src/supervisor.rs
  - crates/bd-agents/src/transcript.rs
  - crates/bd-cli/src/lib.rs
  - crates/bd-cli/src/schema.rs
---

# brd agents

Status: Implemented
Date: 2026-12-11

## Purpose

A lead session runs many headless Claude Code workers on one host, each a `claude -p` of a fixed session in its own
checkout that the lead resumes with a new prompt after each run. `brd agents` keeps each worker as a directory of
records and runs it by a supervisor that is brd itself, in a session of its own, so no edit of a script, no lost ssh
link and no closed terminal window stops or orphans a worker, and every run has a record of its start and its end that
the lead reads instead of parsing logs and transcripts.

## Goals

- A worker runs detached from the terminal that started it, one run at a time, each recorded with its result.
- The state of a worker survives its supervisor, a crash of it, and a new brd installed while it runs.

## Non-goals

- Windows: the supervisor needs a session of its own (`setsid`).
- A daemon: a supervisor lives only while its agent has a prompt to run.

## Requirements

### Requirement: spawn: An agent is a directory of its own under the agents directory

`brd agents spawn NAME --brief FILE` MUST make `<agents dir>/NAME/` with its `agent.json` (the checkout of `--dir`, else
the current directory; `--effort`, `high` by default; `--model`; the `claude` of the `PATH`; each `--env KEY=VALUE`),
queue the text of the brief as its first prompt and start its supervisor. The agents directory MUST be `--agents-dir`,
else `BRD_AGENTS_DIR`, else `~/.branch-deck/agents`.

#### Scenario: A spawn makes the agent and runs its brief
- **WHEN** `brd agents spawn w1 --brief brief.md --dir <checkout>` runs
- **THEN** `<agents dir>/w1/agent.json` names the checkout, the effort `high` and the `claude` found
- **AND** the supervisor runs the brief as run 1, and the answer names the agent, its session id and its directory
  [@test] crates/bd-agents/src/spawn_test.rs (`a_spawn_makes_the_agent_and_runs_its_brief`)

#### Scenario: A taken name, a bad name and an empty brief are refused
- **WHEN** a spawn names an agent that exists, a name with a character outside `A-Z a-z 0-9 . _ -`, or a brief that is
  missing or empty
- **THEN** it refuses with `agent_exists` (exit 4) or `invalid_arguments` (exit 2), and nothing is written
  [@test] crates/bd-agents/src/spawn_test.rs (`a_taken_name_a_bad_name_and_an_empty_brief_are_refused`)

### Requirement: spawn: The first run starts a session of a fixed id in the checkout

A run MUST execute `claude -p` in the checkout of the agent with `--session-id <id> --name <name>` until its transcript
holds the `system/init` record of that session, `--resume <id>` after it, and `--model`, `--effort`,
`--dangerously-skip-permissions --output-format stream-json --verbose` and the prompt; its stdin MUST be null, its
stdout appended to the transcript of the generation and its stderr to `supervisor.log`.

#### Scenario: The first run starts the session, the second resumes it
- **WHEN** the first run of an agent and then a second one run
- **THEN** the first passes `--session-id <id> --name <name>`, the second `--resume <id>`, both in the checkout
- **AND** the transcript `gen1.jsonl` holds the records of both
  [@test] crates/bd-agents/src/spawn_test.rs (`the_first_run_starts_the_session_and_the_second_resumes_it`)

#### Scenario: A first run that made no session starts it again
- **WHEN** the first run exits before claude wrote its init record
- **THEN** the next run passes `--session-id` again
  [@test] crates/bd-agents/src/spawn_test.rs (`a_first_run_that_made_no_session_starts_it_again`)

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
  [@test] crates/bd-agents/src/supervisor_test.rs (`a_second_supervisor_exits_at_once`)

### Requirement: Supervisor: Each run is a record written as it starts and replaced at its end

The supervisor MUST write `runs/<n>.json` as a run starts (its number, generation, session, kind, prompt file, start)
and replace it at the end with the end, the exit code or the signal, the duration, the text of the last `result` record
of the transcript, `is_error`, the cost and the context tokens, then append the line of the end to `ends.jsonl`.

#### Scenario: The record of an ended run
- **WHEN** a run ends whose claude printed a result and exited 0
- **THEN** its record holds the exit 0, the duration, the result text, the cost and the context of the last turn
- **AND** `ends.jsonl` names the agent and the run after the record was written
  [@test] crates/bd-agents/src/spawn_test.rs (`a_spawn_makes_the_agent_and_runs_its_brief`)

#### Scenario: A claude that fails
- **WHEN** claude exits 1 without a result, or is killed by a signal
- **THEN** the record holds the exit 1 or the signal, and no result
  [@test] crates/bd-agents/src/spawn_test.rs (`a_claude_that_fails_or_is_killed_ends_without_a_result`)

### Requirement: Supervisor: The binary installed now supervises the next run

Between two runs the supervisor MUST hand over to a new `brd agents supervise` of its program path and exit, so a
`brd` installed while a run goes on supervises the next run; every file of the agents directory MUST carry its schema
and keep the fields it does not know on a rewrite, so a `brd` of another version reads it. A file of a higher schema
than its own MUST be refused with `newer_state` (exit 4), naming the file and the newer `brd`, never read in part.

#### Scenario: The next run starts from the program path
- **WHEN** a run ends and a prompt is queued
- **THEN** a new supervisor process of the program path runs it, and the one of the ended run exits

#### Scenario: A record of a newer brd is read
- **WHEN** a record holds a field this `brd` does not know
- **THEN** it reads the record, and a rewrite of it keeps the fields it does not know
  [@test] crates/bd-agents/src/supervisor_test.rs (`a_record_with_fields_of_a_newer_brd_is_read_and_a_rewrite_keeps_them`)

#### Scenario: A file of a higher schema
- **WHEN** a run record or `agent.json` carries a schema higher than the one of this `brd`
- **THEN** reading it fails with an error that names the file and the newer `brd`, and `brd agents list` refuses with
  `newer_state` (exit 4), not `internal`
- **AND** an error of an operation the system does not support (`ENOSYS`, `EOPNOTSUPP`) stays `internal`
  [@test] crates/bd-agents/src/supervisor_test.rs (`a_file_of_a_higher_schema_is_refused_by_name`)
  [@test] crates/bd-agents/src/supervisor_test.rs (`an_error_of_an_operation_the_system_does_not_support_stays_internal`)

### Requirement: Supervisor: A run whose supervisor died is adopted or closed

A supervisor that starts and finds a run without its end MUST wait for the claude of that run while it lives (its pid
with its start time) and then record its end with the result of the transcript; when that claude is gone it MUST
record the end with `lost: true` and no exit code.

#### Scenario: The claude of a dead supervisor still runs
- **WHEN** a supervisor starts and the run without its end has a live claude
- **THEN** it records the end once that claude exits, with the result of the transcript
  [@test] crates/bd-agents/src/supervisor_test.rs (`the_claude_of_a_dead_supervisor_is_waited_for_and_its_end_recorded`)

#### Scenario: The claude of a dead supervisor is gone
- **WHEN** a supervisor starts and the claude of the run without its end is gone
- **THEN** the run ends as `lost`, and the queue goes on
  [@test] crates/bd-agents/src/supervisor_test.rs (`the_run_of_a_dead_supervisor_whose_claude_is_gone_ends_as_lost`)

### Requirement: result: The result of a run is printed whole

`brd agents result NAME [--run N]` MUST print the text of the result of run N, else of the last ended run, with its
exit and duration, `--json` the record; an unknown agent MUST refuse with `unknown_agent` and a run that has not ended
or does not exist with `invalid_arguments`.

#### Scenario: The result of the last run and of a run by number
- **WHEN** `brd agents result w1` and `brd agents result w1 --run 1` run after two runs
- **THEN** the first prints the result of run 2, the second that of run 1
  [@test] crates/bd-agents/src/spawn_test.rs (`the_result_of_the_last_run_and_of_a_run_by_number`)

#### Scenario: An unknown agent and a run that is not there
- **WHEN** the agent or the run does not exist
- **THEN** it refuses with `unknown_agent` (exit 2) or `invalid_arguments` (exit 2)
  [@test] crates/bd-agents/src/spawn_test.rs (`an_unknown_agent_and_a_run_that_is_not_there_are_refused`)

### Requirement: list: The agents of the directory

`brd agents list` MUST print every agent of the agents directory, one line each with its name, `running`, `queued` or
`idle`, and its checkout; `--json` the list.

#### Scenario: The list of two agents
- **WHEN** one agent runs and another is idle
- **THEN** the list names both with their state, sorted by name
  [@test] crates/bd-agents/src/spawn_test.rs (`the_list_names_each_agent_with_its_state`)

## User Experience

- The commands print lines for a person; `--json` prints one object of `brd schema agents`, and an error is the JSON
  error of brd.
- The log of an agent, `supervisor.log`, has a line per start and end, `=== <UTC time> start <name> run=<n> …` and
  `=== <UTC time> end <name> run=<n> exit=<code>`, and the stderr of claude.

## References

- [Agent Runs](../../../../docs/design/agent-runs.md)
- [Agent CLI](../../../../docs/contributing/agent-cli.md#brd-agents)
