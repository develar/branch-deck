# Proposal

## Why

On 2026-12-01 two diagnostic `find` runs of one checkout, runs that are not heavy, held two of the four host slots of accio on the Studio for more than 5 hours at 0 cores, and an edit-loop run of another lease waited for a slot behind them. A run that is not heavy takes no heavy turn and had no bound at all: nothing gave its slot back but its own end. Of the 2 001 runs that are not heavy in the Studio's history up to 2026-12-02, the longest command ran 80 min, and none ran 2 h.

## What Changes

- The command of a run that is not heavy has 2 h (`tuning::light_max`). Past it, the supervisor sends its group the SIGINT of a cancel, the SIGINT again and the SIGKILL after the grace, stages the run and ends it with the new refusal `light_timeout` (exit 255, the command ran), and the slot goes back. A heavy run has no such limit; a longer command is one.
- A supervisor of a build before keeps running a command that is not heavy to its end.

Capabilities: `cli/host`.
