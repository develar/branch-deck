# Proposal

## Why

The series of the heavy turn kept a dry backfill: the runs behind the head that a backfill would have started, a dry
run that nothing acted on, to tell before any admission changed whether a backfill pays. In the 7 days to 2026-12-03 of
the Studio it found 9 starts in 8050 waiting minutes, and 0 in the last day: every waiting run needs more than the room
the holders leave, as the measures of the commands are 10 to 18 of the 20 cores. A real backfill would have nothing to
start, so the dry one goes with its state, its fields and its line.

The same summary named `brd-host serve` an outsider of 8.8 cores in 344 minutes of a week. A process counts its own
CPU time and the time of its reaped children; `serve` reaps the supervisor of each run, whose command's whole CPU time
comes in with it, and the subtraction of the gone children removed only the supervisor's total of the snapshot before.

## What Changes

- The dry backfill goes: `DryBackfill`, `DryState`, `BACKFILL_WALL`, `TurnMinute::backfills`/`dry_holders`,
  `SeriesTotals::backfill_minutes`/`backfill_runs`, its words in the line of the summary, `host_estimate::head_start`
  and the passed walls the minute read. The minutes of past days that carry the fields still read.
- A process that reaped a process of a run since the snapshot before counts only its own CPU time for that interval;
  each snapshot marks the processes of the runs, and the series passes the supervisors every minute.
- The design doc names the sections that the code cited as "design 4.1", the rejected ways of the short lane, and what
  an admission counts of a holder (`TurnEntry::need`).

Capabilities: `cli/host`.
