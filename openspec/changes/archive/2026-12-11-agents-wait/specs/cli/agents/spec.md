## ADDED Requirements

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

## MODIFIED Requirements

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
