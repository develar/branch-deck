# Proposal

## Why

A queued resume of the scripts is a tmux window that sleeps in a loop until the log of the worker ends with an `end`
line (`run-after.sh`): a process per queued prompt, which polls every 30 s and dies with the window.

## What Changes

- `brd agents resume NAME --prompt FILE [--effort E] [--model M]` copies the text of the prompt into the queue of the
  agent and makes sure its supervisor runs: an idle agent runs it at once, a busy one when the runs queued before it
  ended. The supervisor takes the next prompt as it ends a run; no process waits for a queued prompt.
- `--effort` and `--model` of a resume apply to its run only.

Capabilities: `cli/agents`.
