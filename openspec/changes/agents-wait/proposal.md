# Proposal

## Why

The lead learns of an end by `wait-event.sh`: a loop that greps the last lines of every log every 30 s and records
what it reported in one `.seen` file, so two waiters swallow each other's ends.

## What Changes

- `brd agents wait [NAMES…] [--timeout D] [--cursor C] [--lines N]` blocks until a run ended that the cursor was not
  told of, prints each such end (name, run, exit, duration, the first lines of its result) and exits.
- The supervisor appends each end to `ends.jsonl` after its record; the waiter watches the agents directory
  (`sync_utils::dir_watch`, with its look every 2 s as the guarantee), never a poll of 30 s.
- Each cursor keeps what it was told, so two waiters with two cursors each see every end.

Capabilities: `cli/agents`.
