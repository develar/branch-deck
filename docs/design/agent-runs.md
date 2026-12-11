# Agent Runs: Headless Claude Code Agents under a Supervisor of brd

**Status:** Implemented
**Updated:** 2026-12-11
**Tags:** [brd, agents, claude, supervisor]

## Problem

A lead session runs many headless Claude Code workers on one host, each `claude -p` of a fixed session in its own
checkout, resumed with a new prompt after each run. Until `brd agents` it drove them with shell scripts in tmux
windows: a launcher per run, a queued resume as a window that slept in a loop until the worker's log said `end`, a
waiter that grepped every log every 30 s, and ssh pipelines over the transcripts for the status.

Each part failed. bash reads a script by byte offset, so a launcher edited while workers ran it made them run a fragment
after `claude` returned (`sions: command not found`, once nearly a rotation of a session without its handoff). The ends
were found 30 s late, and every queued prompt was a process. tmux was the only supervisor: a lost ssh link or a closed
window ended or orphaned a worker. The context of a session grew without bound (920k tokens), and the rotation that
kept it small was more script.

## Solution Overview

`brd agents` ([its spec](../../openspec/specs/cli/agents/spec.md)) keeps each agent as a directory of records, and runs
it by a supervisor that is `brd` itself: `brd agents supervise NAME`, started detached in a session of its own by the
command that queued a prompt. The supervisor runs the queue of one agent, one `claude -p` at a time, and writes the
record of each run as it starts and as it ends. Nothing sleeps for a queued prompt: the supervisor takes it as it ends
the run before. A binary has no byte offset to lose, and between two runs the supervisor hands over to the binary that
is installed then.

There is no daemon. A supervisor lives only while its agent has work, and the files are the whole state: any `brd`
reads them, a waiter watches them, and a supervisor that died leaves a run that the next one adopts or closes, started by the next
command that reads the agent.

## Design

### The files

```
<agents dir>/                  --agents-dir, BRD_AGENTS_DIR, else ~/.branch-deck/agents
  ends.jsonl                   one line per ended run, {"name","run","ended_at"}, appended after its record
  cursors/<cursor>.json        what the waiter of <cursor> was told
  <name>/
    agent.json                 the checkout, effort, model, claude, env, rotate_at, program, generations
    agent.lock                 the lock of a change of agent.json and of the queue
    supervisor.lock            the flock the live supervisor holds for its whole life
    queue/<seq>.json           a queued prompt, its text copied at the resume
    runs/<n>.json              the record of run n: written as it starts, replaced at its end
    runs/<n>.prompt.md         the text that run n gave claude
    runs/<n>.stop              the signal a stop sent the claude of run n, written before it sent it
    gen<g>.jsonl               the stream-json transcript of generation g (an imported one stays where it was)
    gen<g>.handoff.md          the handoff generation g wrote
    supervisor.log             the start, end and rotation lines, and the stderr of claude
```

Each JSON file carries `"schema": 1` and keeps the fields it does not know (`#[serde(flatten)] other`): a `brd` of
another version reads what this one wrote, and its rewrite keeps what a newer one added. A change that an older `brd`
would misread (a new kind of run, a new rotation) raises the schema, and a `brd` refuses a file of a higher schema than
its own with an error naming the file (`records::read_json`; `newer_state`, exit 4, of every command): the supervisor stops and the commands fail loudly, rather
than read half of it. A file is replaced whole by a rename, so a reader sees one whole record.

### The supervisor

```mermaid
sequenceDiagram
    participant L as brd agents spawn / resume
    participant S as brd agents supervise
    participant C as claude -p
    L->>L: queue/<seq>.json (under agent.lock)
    L->>S: start (setsid, stdin and stdout null, stderr the log)
    S->>S: flock supervisor.lock (held: exit 0)
    S->>S: runs/<n>.json without end, the entry out of the queue
    S->>C: spawn in the checkout, stdout appended to gen<g>.jsonl
    C-->>S: exit
    S->>S: runs/<n>.json with its end, then a line of ends.jsonl
    S->>S: more queued: start a fresh supervisor of agent.program and exit
```

- **One per agent** by a non-blocking flock of `supervisor.lock`; a second one exits at once. Every command that
  queues starts one, so no command asks whether one runs. With an empty queue the supervisor releases the lock and
  looks once more: a resume that queued after its look started a supervisor that found the lock held, and either that
  one or this look takes the prompt.
- **A session of its own** (`setsid` before the exec): no hangup of the terminal or of the ssh link of the caller
  reaches the supervisor or its claude, and claude has no controlling terminal. It stays in the cgroup of the caller:
  where logind kills the processes of a closed session (`KillUserProcesses=yes`, not the default of most
  distributions), the supervisors of an ssh session die with it; there `systemd-run --user --scope brd agents …` is
  the form that survives.
- **The hand-over**: after a run with more queued, the supervisor starts `agent.program` (the binary of the last spawn
  or resume, by the path it was started from) and exits, so a `brd` installed while a run went on supervises the next
  one. The running run ends under the old binary, which writes a record the new one reads.
- **The environment of a run** is the supervisor's, with `PATH` of the spawn and each `--env`, without the variables of
  a Claude Code session (`CLAUDECODE`): a lead that is itself a session of Claude Code starts its agents through it.
- **A crash**: a supervisor that starts finds the runs without their end. A claude that lives (its pid with its start
  time, `process_scan::process_started`) is waited for, by a look every 2 s since it is no child of this process; then
  the run ends with the facts of the transcript, its exit unknown. A run without a pid (the supervisor died between the
  start of claude and the record of its pid) adopts the claude whose arguments name its session, as the import finds
  the claude of a script. A claude that is gone ends the run at the last write
  of its transcript, as `lost` unless the transcript holds its result.
- **Nobody left to adopt**: a supervisor killed with its run, or between two runs, or a hand-over whose new binary
  failed before it took the lock, leaves work that no next spawn or resume may come for. So every command that reads an
  agent (`list`, `result`, `wait`, `status`) first starts a supervisor (`supervisor::revive`) when the last run has no end and its
  supervisor (pid with start time) is gone, or prompts are queued and it is gone. A start beside a supervisor that took
  over and is not in the record yet changes nothing, by the flock.

### The run of claude

`claude -p (--session-id <sid> --name <name> | --resume <sid>) [--model M] --effort E --dangerously-skip-permissions
--output-format stream-json --verbose <prompt>`, as the scripts ran it, in the checkout, its stdin null. A session
starts with `--session-id` until its transcript holds the `system/init` record of that id (`Generation::session_started`),
so a first run that failed before claude made the session starts it again. Before the start the supervisor scans the
processes for a claude whose arguments name the session (`import::claude_of_session`): while one lives (a script run
started by hand, a script that started its claude after an import, the claude of a supervisor that died before it
recorded the pid) the run ends not started with its pid, as two claudes would write one session and one transcript. The prompt is one argument, so a prompt is
at most 128 KiB on Linux (`MAX_ARG_STRLEN`), as it was for the scripts.

### The transcript

A run's records are those after the length the transcript had as it started (`transcript_from`). Its end takes the
last `result` record (`result`, `is_error`, `total_cost_usd`, the cost of the session so far) and the context of the
last assistant turn of the main thread (input, cache read and cache creation tokens; a turn with a `parent_tool_use_id`
is a subagent's). The facts of a session now come from the end of the file read backwards in chunks of 1 MiB, so a
transcript of hundreds of megabytes costs a read of its tail.

### The rotation

A session whose context grows past a few hundred thousand tokens gets slow and costly turns and loses its early facts,
so the supervisor rotates it before a prompt (`rotation.rs`), as the scripts did. When the last assistant turn of the
main thread had more context than `rotate_at` of the agent (450000 by default), it first runs a handoff run of kind
`handoff` in the old session at effort `medium`: the handoff request (`--handoff-request`, else the built-in text the
scripts' `handoff-request.md` had) with `@HANDOFF@` replaced by `gen<g>.handoff.md`. A handoff written, not empty and
newer than the start of that run, makes generation g+1: the old session id, transcript and handoff stay in
`agent.json`, a new session id and `gen<g+1>.jsonl` start, and the prompt runs after the continuation (`--continuation`,
else a built-in text with `@NAME@`, `@HANDOFF@` and `@TRANSCRIPT@`). No handoff keeps the old session: the record of the
prompt's run holds `rotation.kept` with the reason, the log a line, and the next prompt tries again. A handoff run is
no end of a wait: the waiter learns of the rotation from the end of the prompt's run. The continuation comes from the
state, not from the call that rotated (`rotation::pending_rotation`): while the current generation is past the first,
made no session, and the one before it has its handoff, the next prompt that runs starts after it, so a supervisor
that died between the rotation and the run of its prompt loses no continuation.

### The waiters

`brd agents wait` tells a waiter of each end once per cursor. The supervisor appends `{"name","run","ended_at"}` to
`ends.jsonl` after it replaced the record, so a waiter that sees the line reads a whole record. A cursor,
`cursors/<name>.json`, keeps the last run of each agent it told of; its read, compare and write run under
`cursors/<name>.lock`, so two waiters of one cursor split the ends and two waiters of two cursors each see all of
them. A new cursor starts at the ends there are: its first wait waits for a new one. A cursor is told at most once:
it marks the ends told before the waiter prints them, so a waiter killed between the two (the timeout of the tool that
ran it) loses them for that cursor; `brd agents status` and `result` still read every run. A cursor keeps the last run
per name, so an agent removed by hand and spawned again under its name has its first runs, up to that number, untold.
`ends.jsonl` grows by one line per run and is never compacted, and every look of a waiter reads it whole: thousands of
runs are a few hundred KB.

The waiter watches the agents directory (`sync_utils::dir_watch`, inotify or `FSEvents`): an append to `ends.jsonl`
wakes it, and it looks again every 2 s without an event, as every watch of Branch Deck does ("A watch is a hint",
[Async Patterns](async-patterns.md)). Each look reads the ends, then the records: a wait of agents that neither run
nor have a prompt queued answers `idle` at once, since no end can come, but an agent whose last end is not among the
ends read yet counts as running for 10 s, the time the supervisor takes between the record and the line.

### Status and stop

`brd agents status` reads the records and the tails of the transcripts: the context of the last turn of the current
generation, the cost as the sum of the last `total_cost_usd` of each generation (Claude Code reports the cost of a
session so far). The leases of an agent are those of the pools of this machine (`lease_pool::trim::machine_pools_of`:
the pool of the repository of its checkout, and each one whose slots live under `~/.branch-deck/pool`), read from their
state files, that its name holds or that one of its claudes took under another name (`Lease::holder_pid` with its
start time: the get records the process it ran for, the claude of the run). Its runs of brd-host are the run records
without their end (`lease_pool::host_cancel::unfinished_runs`, as the return of a lease reads them) in its checkout, in
each of its leases, and in the directory of each `brd-host` process whose parents lead to one of its claudes: a run
that it started elsewhere while the client lives. A run started elsewhere whose client is gone is not seen;
`brd-host runs <host>` lists every run of a host. Records that cannot be read count as runs held.

`brd agents stop` refuses while any of those runs is unfinished: the end of claude leaves them without a client, and a
heavy one would hold its place in the queue of the host. A stop drops the queue and reads the current run under the
lock of the agent, under which the supervisor takes a prompt out of the queue and writes the record of its run: either
the stop sees that run and ends it, or the prompt left the queue before and never runs, nor the handoff run of a
rotation before it, which checks the entry under the same lock and leaves it queued. When the supervisor of the run is
gone, the stop starts one (`supervisor::revive`, the queue empty by then), which adopts the claude and records its end
after the signal. It then signals the claude of the run by its pid and its start time, after it wrote the signal to
`runs/<n>.stop`: a supervisor that never saw the exit of that claude (it adopted it, found it gone, or started only at
the next reader because the program of the agent is gone) records the run ended by that signal at its time, not lost.
A handoff that the session wrote before a stop ended its handoff run still rotates; the prompt is dropped, and the next
prompt gets the continuation ([The rotation](#the-rotation)). `status` starts the supervisor of work without one, as `list` does.

### The import

`brd agents import --from <dir>` adopts the workers of the scripts (`import.rs`) without a restart, which would lose the
run in flight and the context of the session. Each `NAME.session` beside a `NAME.jsonl` is an agent: its session id,
its transcript kept at its path (the script may still append to it, and the next runs append there too), each
`NAME.gen<N>.session` and `.jsonl` as generation N, `NAME.handoff.md` as the handoff of the last of them, the checkout
of the last init record of the transcript, the effort and the model of the last start line of `NAME.log`. The
directory is only read. A log whose last `=== ` line is no `end` has a run in flight, as `run-after.sh` of the scripts
tests it. When that line is a `rotate`, the script is in its handoff run and then moves `NAME.session` and
`NAME.jsonl` aside for the new session: an import then would keep the old session id on the path of the new
transcript, and a resume would start a second claude on the session, so the agent is skipped until its next run
started. A run in flight is adopted only when a claude whose arguments name the session lives (a process scan): run 1
of kind `adopted`, with its pid and the length of the log. Its supervisor watches the directory of the log and ends the
run at the script's `=== <time> end NAME` line, its exit the `claude exit N` line before it, else 0, its result the last
result written to the transcript since the import; a claude that is gone 30 s without that line ends it as lost. A
resume of the agent meanwhile is queued and runs after it. Without such a claude the script died with its run (a
closed tmux window, a kill): the agent is imported idle with run 1 closed as lost, so no supervisor waits for an end
that will never come; within 10 s of the start line the script may still be starting its claude, and the agent is
skipped. A `run-after.sh` that still waits for the agent (a process whose arguments name the script and the agent)
would start a run of the script beside the supervisor at the next `end` line, so the agent is skipped until it is
closed.

### Key Decisions

1. **The supervisor is brd, per agent, without a daemon.** A daemon for all agents would be one more process to keep
   alive and upgrade; a supervisor per agent lives only while it has work, and the flock makes it single.
2. **Records, not log lines.** The scripts' state was the last `=== ` line of a log; the records hold the end, the
   result and the facts, which `brd agents result` and the waiters read without parsing a log or a transcript.
3. **A waiter is a process of the caller, woken by a watch.** No supervisor knows its waiters; the line of an end is
   the event, and a cursor of its own makes each waiter independent of the others.
4. **The text of a prompt is copied at the resume.** A queued prompt runs what the file said when it was queued; an edit
   of the file after it changes no queued run.

## References

- [Agent CLI](../contributing/agent-cli.md#brd-agents)
- `crates/bd-agents/` (`supervisor.rs`, `records.rs`, `transcript.rs`, `agents_command.rs`)
