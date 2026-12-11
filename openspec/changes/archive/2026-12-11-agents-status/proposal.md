# Proposal

## Why

The status of the workers is an ssh pipeline over their jsonl and logs: whether a worker runs, its last answer, its
context, its cost, its lease; a stop is a kill of a tmux window, which kills the runs of brd-host the worker waits for.

## What Changes

- `brd agents status [NAMES…] [--json]`: per agent `idle`, `running` or `queued N`, the start of the current run, the
  context of the last turn, the cost, the generation, the first line of the last result, the lease its name holds in
  the pool of its checkout's repository and its unfinished runs of brd-host; then the load line of the host.
- `brd agents stop NAME [--force] [--grace D]`: the queue dropped, then SIGTERM to the claude of the run, SIGKILL after
  the grace; refused with `host_runs_held` while the agent has runs of brd-host without their end, unless `--force`.

Capabilities: `cli/agents`.
