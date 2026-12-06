# Proposal

## Why

The skill of brd-host asked an agent to wait for a long run in foreground calls of `brd-host wait --max 9m`, under the
10 min of a tool call. In 14 days of transcripts that was some 4 000 waits and about 416 h of blocked turns, with 113
`until … 124` loops and 154 polls of `brd-host runs | grep finished` that the agents wrote themselves. A harness that
runs a command in the background and wakes the agent at its exit (Claude Code `run_in_background`) needs no bound.

## What Changes

- The skill, Studio Runs and AGENTS.md: on 124, one `brd-host wait <host> <run> --max 4h` in the background, other
  work meanwhile; the foreground waits of 9 min stay the way of a harness without background commands. Never a
  `brd-host run` in the background, a poll of a marker file, of `brd-host runs` or of the output of a background wait.
- The refusal `still_running` names the background wait.
- A process test runs a wait as a harness does in the background: no stdin, no terminal, its output into a file.

Capabilities: `cli/host`.
