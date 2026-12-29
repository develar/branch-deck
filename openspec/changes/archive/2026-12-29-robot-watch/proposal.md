# Proposal

## Why

A Safe Push runs for 3 to 5 hours. A test that the change broke often fails in the first hour, but Patronus retries it
for hours, and the agent that waits learns of it at the end. An agent that asks Patronus itself wakes for every flaky
test instead.

## What Changes

- `brd robot --wait` ends at the first failure that the change caused, while the robot still runs, and prints what
  happened. Code sorts the failures by the history of the test in TeamCity, without a model.
- `next` waits on from there. Nothing is told twice, and a message that got lost is told again.
- `--robot` takes a URL too, and without a branch the wait works for any robot and in any directory.
- `patronus-watch` is the same wait as a small binary for a checkout without Branch Deck.

Capabilities: `cli/robot-watch` (new), `cli/agent-cli`.
