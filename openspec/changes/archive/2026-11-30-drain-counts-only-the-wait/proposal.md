# Proposal

## Why

`run_child_lines` read the pipes of a child that exited for 500 ms of the wall clock, the time of its `on_line`
included: an `on_line` that took long used the half second up while the last lines waited in the queue, and they were
lost. The run of git had the same defect and lost the report of a push (the fix before this one).

## What Changes

- After the child exits, the half second is counted only while the run waits for its pipes; the time of `on_line`
  does not count.

Capabilities: `repository/cli-tools`.
