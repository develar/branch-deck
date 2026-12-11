---
name: brd agents
description: Requirements for brd agents, the headless Claude Code agents of a lead, each a directory of the agents directory whose prompts a supervisor of brd in a session of its own runs as claude -p of a fixed session, recording the start and the end of every run.
style: plain-1
targets:
  - crates/bd-agents/src/agents_command.rs
  - crates/bd-agents/src/agents_dir.rs
  - crates/bd-agents/src/records.rs
  - crates/bd-agents/src/rotation.rs
  - crates/bd-agents/src/supervisor.rs
  - crates/bd-agents/src/transcript.rs
  - crates/bd-agents/src/wait.rs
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
- **THEN** the run ends and its end is recorded, its claude in the process group of its supervisor's session, not the
  spawner's
  [@test] crates/bd-cli/tests/agents.rs (`the_spawner_exits_and_the_run_goes_on_in_a_session_of_its_own_until_its_end`)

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
  [@test] crates/bd-cli/tests/agents.rs (`the_next_run_is_supervised_by_a_fresh_process_of_the_program_of_the_agent`)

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
record the end with no exit code at the last write of the transcript, with `lost: true` unless the transcript holds the
result of the run.

#### Scenario: The claude of a dead supervisor still runs
- **WHEN** a supervisor starts and the run without its end has a live claude
- **THEN** it records the end once that claude exits, with the result of the transcript
  [@test] crates/bd-agents/src/supervisor_test.rs (`the_claude_of_a_dead_supervisor_is_waited_for_and_its_end_recorded`)

#### Scenario: The claude of a dead supervisor is gone
- **WHEN** a supervisor starts and the claude of the run without its end is gone
- **THEN** the run ends as `lost`, and the queue goes on
  [@test] crates/bd-agents/src/supervisor_test.rs (`the_run_of_a_dead_supervisor_whose_claude_is_gone_ends_as_lost`)
- **AND** its end is the last write of its transcript; one whose transcript holds its result is not lost, and its
  log line says `exit=unknown`, not `lost`
  [@test] crates/bd-agents/src/supervisor_test.rs (`a_lost_run_ends_at_the_last_write_of_its_transcript_and_one_with_a_result_is_not_lost`)

### Requirement: Supervisor: A command that reads an agent starts the supervisor of work without one

`list`, `result` and `wait` MUST start a supervisor first when the last run of the agent has no end and its supervisor
is gone, or prompts are queued and it is gone, so a supervisor that died leaves no run unended and no queue
stalled, and a wait gets the end rather than `idle`.

#### Scenario: Work that no supervisor does
- **WHEN** prompts are queued, or the last run has no end, and the supervisor of the last run is gone
- **THEN** `brd agents list`, `result` or `wait` starts a supervisor, which runs the queue or closes the run, and the
  wait reports that end
- **AND** with a live supervisor they start none
  [@test] crates/bd-agents/src/supervisor_test.rs (`a_reader_starts_a_supervisor_for_a_run_or_a_queue_that_none_supervises`)

#### Scenario: A supervisor killed during its run
- **WHEN** the supervisor of a run is killed (`kill -9`), its claude ends with a result, and no spawn or resume follows
- **THEN** `brd agents wait` starts a supervisor, which records the end with the result, no exit code and not lost, and
  the wait reports that end
  [@test] crates/bd-cli/tests/agents.rs (`a_wait_starts_a_supervisor_for_the_run_of_a_killed_one_and_reports_its_end`)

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

### Requirement: wait: It prints the ends its cursor was not told and exits

`brd agents wait [NAMES…]` MUST block until at least one run of those agents (every agent without names) ended that
its cursor was not told of, then print each such end, one line each with the name, the run, the exit, the duration, and
the first `--lines` (5) lines of the result, mark them told for the cursor and exit 0; `--json` prints the ends.

#### Scenario: The end of a run
- **WHEN** `brd agents wait w1` runs and run 1 of w1 ends
- **THEN** it prints `w1 run 1: exit 0 after <duration>` and the first lines of the result under it, and exits 0
- **AND** a second wait of the same cursor does not print that end again
  [@test] crates/bd-agents/src/wait_test.rs (`the_end_of_a_run_wakes_the_waiter_and_a_second_wait_is_not_told_again`)

#### Scenario: Ends that came before the wait
- **WHEN** two runs ended since the last wait of the cursor
- **THEN** the wait prints both at once without blocking
  [@test] crates/bd-agents/src/wait_test.rs (`ends_that_came_before_the_wait_are_printed_at_once`)

### Requirement: wait: A watch of the agents directory wakes the waiter

The waiter MUST be woken by the watch of the agents directory, which the line of `ends.jsonl` changes, and look at
the ends again every 2 s without an event (`sync_utils::dir_watch::RECHECK`); while its watch runs it MUST NOT sleep.
`--timeout D` (`30s`, `10m`, `4h`) MUST end it with exit 124 and `timed_out` when no end came.

#### Scenario: A timeout
- **WHEN** `brd agents wait --timeout 1s` runs and no run ends
- **THEN** it exits 124 and says `timed_out`
  [@test] crates/bd-agents/src/wait_test.rs (`a_wait_that_times_out_exits_124`, `a_duration_is_a_number_and_a_unit`)

### Requirement: wait: Each cursor is told of each end once

`--cursor C` (`default`) MUST name what a waiter was told, in `cursors/C.json` under its lock: two waiters of two
cursors MUST each see every end, and a new cursor MUST start at the runs ended when it was first used. A cursor MUST
be told at most once: the ends are marked told before the waiter prints them, so a waiter killed between the two loses
them for that cursor.

#### Scenario: Two waiters of two cursors
- **WHEN** a waiter of cursor a and one of cursor b wait, and a run ends
- **THEN** both print that end
  [@test] crates/bd-agents/src/wait_test.rs (`two_waiters_of_two_cursors_each_see_every_end`)

#### Scenario: A new cursor
- **WHEN** a wait of a new cursor runs after earlier runs ended
- **THEN** it does not print the ends before it, and an agent made later is told from its first run
  [@test] crates/bd-agents/src/wait_test.rs (`a_new_cursor_starts_at_the_ends_there_are_and_tells_of_an_agent_made_later`)

### Requirement: wait: A wait with nothing to wait for answers at once

When none of the agents it waits for runs, has a queued prompt or an end whose line is not in `ends.jsonl` yet, and no
end is untold, the wait MUST exit 0 at once and name them `idle`, so it never blocks for an end that cannot come; an
unknown name MUST refuse with `unknown_agent`.

#### Scenario: Every agent idle
- **WHEN** `brd agents wait w1` runs while w1 is idle and its ends were told
- **THEN** it exits 0 at once and names w1 idle
  [@test] crates/bd-agents/src/wait_test.rs (`every_agent_idle_answers_at_once_and_an_unknown_name_is_refused`)

### Requirement: resume: A prompt runs now on an idle agent, else after the prompts queued before it

`brd agents resume NAME --prompt FILE` MUST copy the text of the file into the queue of the agent and start its
supervisor when none runs; the answer MUST say `started` when the agent was idle with an empty queue, else `queued`
with the number of runs ahead of it. A missing or empty prompt file MUST refuse with `invalid_arguments`, an unknown
agent with `unknown_agent`.

#### Scenario: A resume of an idle agent runs at once
- **WHEN** `brd agents resume w1 --prompt p.md` runs on an idle agent
- **THEN** the answer says `started`, and the next run of w1 runs the text of p.md in its session
  [@test] crates/bd-agents/src/resume_test.rs (`a_resume_of_an_idle_agent_runs_at_once_in_its_session`)

#### Scenario: Two resumes of a busy agent run in their order
- **WHEN** two resumes come while a run of w1 goes on
- **THEN** they answer `queued` with 1 and 2 runs ahead, and run one after the other in that order after it
  [@test] crates/bd-agents/src/resume_test.rs (`two_resumes_of_a_busy_agent_run_in_their_order_after_it`)

#### Scenario: A resume of an unknown agent or of an empty prompt
- **WHEN** a resume names no agent, or a prompt file that is empty
- **THEN** it refuses with `unknown_agent` or `invalid_arguments`, and queues nothing
  [@test] crates/bd-agents/src/resume_test.rs (`a_resume_of_an_unknown_agent_or_of_an_empty_prompt_is_refused`)

#### Scenario: The text is the one of the resume
- **WHEN** the prompt file changes after the resume, before its run
- **THEN** the run gets the text the file had at the resume
  [@test] crates/bd-agents/src/resume_test.rs (`the_text_of_a_queued_prompt_is_the_one_of_its_resume`)

### Requirement: resume: The supervisor takes the queue as it ends a run, and no process waits for it

The prompts of the queue MUST run in the order of their resumes, each started by the supervisor as it ends the run
before it; no process MUST sleep or poll for a queued prompt. A resume that finds no supervisor MUST start one, and a
supervisor that found the queue empty MUST look at it again after it released its lock.

#### Scenario: A resume as the supervisor leaves
- **WHEN** a resume queues its prompt while the supervisor of the agent releases its lock after an empty look
- **THEN** the prompt runs, by the supervisor that the resume started or by the look of the leaving one
  [@test] crates/bd-agents/src/resume_test.rs (`a_resume_as_the_supervisor_leaves_runs_by_its_look_after_the_release`)

### Requirement: resume: The effort and the model of a resume apply to its run

`--effort` and `--model` of a resume MUST apply to its run only; a run without them MUST take those of the agent.

#### Scenario: A run of another model
- **WHEN** a resume passes `--model m2 --effort low`, and the next one passes neither
- **THEN** its run passes `--model m2 --effort low` to claude, and the next one those of the spawn
  [@test] crates/bd-agents/src/resume_test.rs (`the_effort_and_the_model_of_a_resume_apply_to_its_run_only`)

### Requirement: Rotation: Past the threshold the next run first asks the old session for a handoff

Before it runs a prompt in a session whose last assistant turn had more context (input, cache read and cache creation
tokens) than the threshold of the agent (`--rotate-at`, 450000 by default), the supervisor MUST run a handoff run in
that session with effort `medium`: the text of `--handoff-request FILE` of the spawn or a resume, else the built-in
request, `@HANDOFF@` in it replaced by the path of `gen<g>.handoff.md` of the agent. A handoff run is no end of a wait.

#### Scenario: A context past the threshold
- **WHEN** a prompt is taken and the last turn of the session had 500000 tokens of context, the threshold 450000
- **THEN** a handoff run of kind `handoff` resumes the old session with the request naming `gen1.handoff.md`
- **AND** the prompt runs after it
  [@test] crates/bd-agents/src/rotation_test.rs (`a_context_past_the_threshold_asks_for_a_handoff_then_starts_a_fresh_session_that_reads_it`)

#### Scenario: A context under the threshold
- **WHEN** the last turn had 100000 tokens
- **THEN** the prompt runs in the session without a handoff run
  [@test] crates/bd-agents/src/rotation_test.rs (`a_context_under_the_threshold_runs_in_the_session`)

### Requirement: Rotation: A written handoff starts a fresh session that reads it

When the handoff run left `gen<g>.handoff.md` non-empty and newer than its start, the supervisor MUST keep generation
g (its session id, transcript and handoff in `agent.json`), start generation g+1 with a new session id and transcript
`gen<g+1>.jsonl`, and run the prompt there after the continuation (`--continuation FILE`, else the built-in text) that
names the handoff and the old transcript.

#### Scenario: The rotation of a session
- **WHEN** the handoff run wrote its handoff
- **THEN** the prompt runs with `--session-id <new>` and a text that names `gen1.handoff.md` and `gen1.jsonl`
- **AND** `agent.json` keeps generation 1 with its session id, and the run's record names the rotation 1 to 2
  [@test] crates/bd-agents/src/rotation_test.rs (`a_context_past_the_threshold_asks_for_a_handoff_then_starts_a_fresh_session_that_reads_it`)

### Requirement: Rotation: A fresh session that no run started gets the continuation

The continuation MUST go to the first prompt that runs in a generation past the first while that generation made no
session and the one before it has its handoff, so a rotation that its prompt's run did not follow (its supervisor died
first) never starts the fresh session without it; the record of that run MUST name the rotation.

#### Scenario: A rotation whose prompt never ran
- **WHEN** generation 2 made no session, generation 1 has its handoff, and a prompt is queued
- **THEN** the prompt runs with `--session-id <new>` after the continuation, and its record names the rotation 1 to 2
- **AND** the prompt after it resumes that session without the continuation
  [@test] crates/bd-agents/src/rotation_test.rs (`a_rotation_whose_prompt_never_ran_gives_its_continuation_to_the_next_prompt`)

### Requirement: Rotation: No handoff written keeps the old session and says so

When the handoff run wrote no handoff (missing, empty, or not newer than its start), the supervisor MUST run the prompt
in the old session, and the record of that run, the log and `wait` MUST say that the rotation kept the session because
no handoff was written.

#### Scenario: A handoff run that wrote nothing
- **WHEN** the handoff run ends without writing its file
- **THEN** the prompt resumes the old session, and its record holds `rotation.kept` with the reason
- **AND** the line of `wait` says `rotation kept the session: no handoff written`
  [@test] crates/bd-agents/src/rotation_test.rs (`a_handoff_run_that_wrote_nothing_keeps_the_old_session_and_says_so`)

## User Experience

- The commands print lines for a person; `--json` prints one object of `brd schema agents`, and an error is the JSON
  error of brd.
- The log of an agent, `supervisor.log`, has a line per start and end, `=== <UTC time> start <name> run=<n> …` and
  `=== <UTC time> end <name> run=<n> exit=<code>` (`signal N`, `lost`, or `unknown` for a claude nobody saw exit
  whose transcript held its result: the word of the record), and the stderr of claude.

## References

- [Agent Runs](../../../../docs/design/agent-runs.md)
- [Agent CLI](../../../../docs/contributing/agent-cli.md#brd-agents)
