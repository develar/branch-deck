# Proposal

## Why

A lead that runs headless Claude Code workers drives them with shell scripts: a launcher in a tmux window per worker,
a queued resume as a tmux window that sleeps in a loop until the worker's log says `end`, a waiter that greps the logs
every 30 s, and ad hoc ssh pipelines over the transcripts for the status. Each of them failed:

- bash reads a script by byte offset: a launcher edited while workers ran it made them run a fragment after `claude`
  returned (`sions: command not found`, once nearly a rotation of a session without its handoff);
- the ends are found by polling the log lines every 30 s, and a queued resume is a process that sleeps;
- tmux is the only supervisor: a lost ssh link or a closed window kills or orphans a worker;
- the status of a worker (running or not, its context, its cost, its last answer) is a pipeline over its jsonl.

## What Changes

A new capability `cli/agents`: `brd agents`, the headless agents of a lead, each a directory of its own under the agents
directory (`--agents-dir`, `BRD_AGENTS_DIR`, else `~/.branch-deck/agents`). This change brings the agent, its
supervisor, its runs and their results:

- `brd agents spawn NAME --brief FILE [--effort E] [--model M] [--dir CHECKOUT]` makes the agent and starts its
  supervisor detached: a `brd agents supervise NAME` process in a session of its own, which runs `claude -p` with a fixed
  session id and a stream-json transcript and records each run as it starts and as it ends;
- one supervisor per agent by a flock; between two runs it hands over to the binary at its program path, so a `brd`
  installed while a run goes on supervises the next one; a run whose supervisor died is adopted while its `claude` lives
  and closed as lost once it is gone;
- `brd agents result NAME [--run N]` prints the result of a run, `brd agents list` the agents.

The new crate `bd-agents` holds the family (its commands) and the supervisor; it runs no git. The later changes
`agents-resume`, `agents-rotation`, `agents-wait`, `agents-status` and `agents-import` build on it.

Capabilities: `cli/agents` (new).
