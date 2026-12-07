# Proposal

## Why

A return deleted its trash before it answered. The slot was free already, but the caller of the return waited for the
delete. In the transcripts of the agents on this Mac from 2026-11-06 to 2026-12-07 (650 returns), a branch-deck return
that freed more than 20 GB took 26.6 s at the median and 108 s at p90, against 3.5 s for one that freed less than 100 MB.
In the idea-1 pool a return that freed 5 to 20 GB took 29.9 s at the median, against 8.1 s. The delete also took the
disk from the builds and the tests that ran beside it.

## What Changes

- A return of `brd` names the trash of its run a left one (`Trash::abandon`) and starts `brd sweep-trash <root>`, a
  hidden command, in a process group of its own, at the lowest priority, and does not wait for it. It answers with the
  pid of the sweeper (`trash_sweeper`). The `freed_bytes` of its rules then count only what it deleted itself in the
  slot (`Cleaned::deferred`).
- The sweeper throttles its disk I/O on macOS (`IOPOL_THROTTLE`). It sweeps under the lock `<root>.lock`, one sweeper
  per trash, until no directory of a gone run that it can delete is left.
- Every sweep claims a directory by a rename before it deletes it, so two sweeps never delete one directory side by
  side. What a sweep does not delete goes back as a `left-…` directory.
- The sweeper ends its throttle once the volume has less free space than 1.5 times `branchdeck.leaseMinFree`. A get
  below the minimum waits for a sweeper on its volume, up to 2 minutes, before it reclaims, trims, shrinks or evicts.
  The keeper ends its relief and its prune ahead there.
- A sweeper that cannot start, and a return without a known binary (a test, the E2E server), delete the trash before
  the answer, as before. A get below the minimum free space, the shrink, the prune, a clean and a reclaim keep their own
  delete: they need the space now.

Capabilities: `cli/lease`.
