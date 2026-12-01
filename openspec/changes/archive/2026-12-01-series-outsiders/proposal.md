# Proposal

## Why

On 2026-12-01 the head of the heavy queue of the Studio waited 61 of 189 minutes for load outside the heavy runs (12 cores at the median), and nothing told what that load was: the series keeps the busy cores, not who used them, so the next starvation could only be guessed.

## What Changes

- A minute of the series whose load outside the heavy runs reaches 4.0 cores names the processes outside every run that used the most since the minute before, at most 5 (`TurnMinute::outsiders`): pid, command, cores, working directory. The supervisors of the runs, the Bazel servers of the lent slots and their descendants are left out, as a run counts them.
- The summary of `brd-host stats` sums them by command (`SeriesTotals::outsiders`).

Capabilities: `cli/host`.
