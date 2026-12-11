## ADDED Requirements

### Requirement: import: The agents of a directory of the scripts are adopted with their sessions

`brd agents import --from DIR [NAMES…]` MUST make an agent of each `NAME.session` of DIR with its `NAME.jsonl` (the
names given, else all): its session id, its transcript kept at its path, each `NAME.gen<N>.session` and `.jsonl` as
generation N, the checkout of the last `system/init` record of the transcript, and the effort and model of the last
start line of `NAME.log`. It MUST change nothing in DIR and skip an agent imported before.

#### Scenario: The import of an idle agent with an earlier generation
- **WHEN** DIR holds `w1.session`, `w1.jsonl`, `w1.gen1.session`, `w1.gen1.jsonl` and a log whose last line is an end
- **THEN** w1 is imported idle in generation 2 with the session id of `w1.session` and the transcript `DIR/w1.jsonl`
- **AND** a resume of w1 runs `--resume <that id>` in the checkout of the transcript
  [@test] crates/bd-agents/src/import_test.rs (`the_import_adopts_an_idle_agent_with_its_generations_and_changes_nothing_of_the_scripts`)

#### Scenario: A second import
- **WHEN** the import runs again
- **THEN** it skips w1 and says it was imported before, and skips `w1.gen1` named as an agent: a generation of w1
  [@test] crates/bd-agents/src/import_test.rs (`the_import_adopts_an_idle_agent_with_its_generations_and_changes_nothing_of_the_scripts`)

### Requirement: import: A run in flight is adopted and ended when its log says so

When the last `=== ` line of `NAME.log` is no `end` and a claude whose arguments name the session lives, the import
MUST record that run as adopted and start the supervisor, which MUST record its end once the log gets its `end` line
(its exit from a `claude exit N` line after the start, else 0; its result from the transcript), then run the prompts
queued meanwhile; a claude of the session that is gone 30 s without the end line ends it as lost.

#### Scenario: The end of an adopted run
- **WHEN** w1 is imported while its script runs, a resume is queued, and then the script writes its end line
- **THEN** the adopted run, which names the pid of the script's claude, ends with the result of the transcript, a wait
  reports it, and the queued prompt runs next
  [@test] crates/bd-agents/src/import_test.rs (`a_run_in_flight_is_adopted_and_ends_when_the_log_of_its_script_says_so`, `the_exit_of_a_script_run_is_its_claude_exit_line`)

### Requirement: import: A script that died is closed, one that rotates or waits is skipped

With no `end` line and no claude of the session (the script died), the import MUST import the agent idle with that
run closed as lost, but skip it within 10 s of the start line, as the script may be starting its claude. It MUST skip
an agent whose last line is a `rotate` (its script then moves its session files aside) or for which a `run-after.sh`
waits.

#### Scenario: An agent in the rotation of its script
- **WHEN** the last line of the log of w1 is `rotate w1 ctx=… gen=1: handoff first`
- **THEN** the import skips w1 as rotating and writes nothing; once the script moved the files and its next run ended,
  w1 is imported in generation 2 with the new session
  [@test] crates/bd-agents/src/import_test.rs (`an_agent_in_the_rotation_of_its_script_is_skipped_until_its_next_run_started`)

#### Scenario: A script that died during its run
- **WHEN** the last line of the log of w1 is an old start and no claude of its session lives
- **THEN** w1 is imported idle with run 1 closed as lost, and a resume runs at once; a start line of a few seconds ago
  skips w1 as starting
  [@test] crates/bd-agents/src/import_test.rs (`a_run_whose_script_died_is_closed_as_lost_and_the_agent_imported_idle`)

#### Scenario: A run-after.sh that waits
- **WHEN** a `run-after.sh` of the agent waits for the end of its run
- **THEN** the import skips the agent and names the pid of the waiter
  [@test] crates/bd-agents/src/import_test.rs (`an_agent_with_a_waiting_run_after_script_is_skipped`)

### Requirement: Supervisor: No claude starts beside another claude of its session

Before it starts the claude of a run, the supervisor MUST look for a live claude whose arguments name the session of
the run; while one lives, the run MUST end not started, its error naming that claude's pid, so two claudes never
write one session and one transcript.

#### Scenario: A claude of the session started by hand
- **WHEN** a prompt of w1 is due while a claude of its session that no record names runs
- **THEN** the run ends not started with the pid of that claude, no claude starts, and the next run after it is gone
  runs
  [@test] crates/bd-agents/src/supervisor_test.rs (`no_claude_starts_while_another_claude_of_the_session_lives`)

## MODIFIED Requirements

### Requirement: Supervisor: A run whose supervisor died is adopted or closed

A supervisor that starts and finds a run without its end MUST wait for the claude of that run while it lives (its pid
with its start time, else the claude whose arguments name its session) and then record its end with the result of the
transcript; when that claude is gone it MUST record the end with no exit code at the last write of the transcript, with
`lost: true` unless the transcript holds the result of the run.

#### Scenario: The claude of a dead supervisor still runs
- **WHEN** a supervisor starts and the run without its end has a live claude
- **THEN** it records the end once that claude exits, with the result of the transcript
  [@test] crates/bd-agents/src/supervisor_test.rs (`the_claude_of_a_dead_supervisor_is_waited_for_and_its_end_recorded`)

#### Scenario: A supervisor that died before it recorded the pid of claude
- **WHEN** a supervisor starts and the run without its end has no pid, while a claude of its session runs
- **THEN** it records that claude, waits for it, and records the end with the result of the transcript
  [@test] crates/bd-agents/src/supervisor_test.rs (`the_claude_of_a_supervisor_that_died_before_it_recorded_the_pid_is_found_by_its_session`)

#### Scenario: The claude of a dead supervisor is gone
- **WHEN** a supervisor starts and the claude of the run without its end is gone
- **THEN** the run ends as `lost`, and the queue goes on
  [@test] crates/bd-agents/src/supervisor_test.rs (`the_run_of_a_dead_supervisor_whose_claude_is_gone_ends_as_lost`)
- **AND** its end is the last write of its transcript; one whose transcript holds its result is not lost
  [@test] crates/bd-agents/src/supervisor_test.rs (`a_lost_run_ends_at_the_last_write_of_its_transcript_and_one_with_a_result_is_not_lost`)
