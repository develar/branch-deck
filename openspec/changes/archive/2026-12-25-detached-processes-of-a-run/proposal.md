# Proposal

## Why

The agent took a process for a run's only by the process group of the command or by its parents. A process that
detaches (`nohup`, a session of its own, the init of the system as its parent, `/` as its directory) has neither, so its
cores looked like load outside the runs, a cancel left it running, and a give-back left it working in a slot that the
next run got. A tool that knew that switched its background work off in a run (JetBrains/accio#1846: no background
index under `BD_HOST_RUN`), and then answered from an incomplete index.

## What Changes

- A process belongs to the run that `BD_HOST_RUN` of its environment names, on macOS and Linux: its CPU counts in the
  cores of the run and in the heavy turn.
- A cancel ends those processes too, also of a run that has ended.
- A run still ends with the exit of its command and waits for none of them; a process that it left is named with it.
- The give-back of a slot ends those that work in the slot, by their directory or a path in an argument.

Capabilities: `cli/host`, `cli/lease`.
