## ADDED Requirements

### Requirement: wait: It prints the ends its cursor was not told and exits

`brd agents wait [NAMES…]` MUST block until at least one run of those agents (every agent without names) ended that
its cursor was not told of, then print each such end, one line each with the name, the run, the exit, the duration, and
the first `--lines` (5) lines of the result, mark them told for the cursor and exit 0; `--json` prints the ends.

#### Scenario: The end of a run
- **WHEN** `brd agents wait w1` runs and the run of w1 ends
- **THEN** it prints `w1 run 2 exit 0` with the duration and the first lines of the result, and exits 0
- **AND** a second wait of the same cursor does not print that end again

#### Scenario: Ends that came before the wait
- **WHEN** two runs ended since the last wait of the cursor
- **THEN** the wait prints both at once without blocking

### Requirement: wait: A watch of the agents directory wakes the waiter

The waiter MUST be woken by the watch of the agents directory, which the line of `ends.jsonl` changes, and look at
the ends again every 2 s without an event (`sync_utils::dir_watch::RECHECK`); it MUST NOT sleep between looks.
`--timeout D` (`30s`, `10m`, `4h`) MUST end it with exit 124 and `timed_out` when no end came.

#### Scenario: A timeout
- **WHEN** `brd agents wait --timeout 1s` runs and no run ends
- **THEN** it exits 124 and says `timed_out`

### Requirement: wait: Each cursor is told of each end once

`--cursor C` (`default`) MUST name what a waiter was told, in `cursors/C.json` under its lock: two waiters of two
cursors MUST each see every end, and a new cursor MUST start at the runs ended when it was first used.

#### Scenario: Two waiters of two cursors
- **WHEN** a waiter of cursor a and one of cursor b wait, and a run ends
- **THEN** both print that end

#### Scenario: A new cursor
- **WHEN** a wait of a new cursor runs after earlier runs ended
- **THEN** it blocks until a run ends after it, and an agent made later is told from its first run

### Requirement: wait: A wait with nothing to wait for answers at once

When none of the agents it waits for runs or has a queued prompt, and no end is untold, the wait MUST exit 0 at once
and name them `idle`, so it never blocks for an end that cannot come; an unknown name MUST refuse with `unknown_agent`.

#### Scenario: Every agent idle
- **WHEN** `brd agents wait w1` runs while w1 is idle and its ends were told
- **THEN** it exits 0 at once and names w1 idle
