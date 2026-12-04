# Proposal

## Why

The night of 2026-12-04 a heavy accio run of a checkout without a pin took the heavy turn of the Studio, waited 1 h for
a slot and ended `slot_timeout: … 0 of 8 lent (), 0 run(s) ahead`: all 8 accio slots were idle under the pins of 8
other leases, and no heavy run was admitted while it held the turn. A pin lives 6 h after its last run, and in the
week to 2026-12-03 the accio checkouts with a run in the last 6 h were 10 (p50), 18 (p90) and 21 (max) against 8 slots,
above 8 in 93 of 168 hours; a fill could not add a slot.

## What Changes

- A pin of a lease is a preference, not a reserve: a run without a pin of its own that finds no idle unpinned slot takes
  the idle pinned slot whose pin was used longest ago, unless a queued run of the pin waits for it or it is the pin of
  the lease of the run (`SlotChoice::Yielded`). The old pin goes before a pinning run pins the slot.
- The lend names the pin it took (the lease, the affinity, how long idle) in the log of the run; `slot.json` and the
  line of the run carry `pinned` and `yielded_idle_ms`, `RunSlot` the idle time, and `brd-host stats` counts the yields
  of a repository with the median idle time of the pins taken.
- A queued run names the idle pinned slots it cannot take and why, in its wait line and its `slot_timeout`.
- `brd-host slots` says that the host lends at most N slots of the repository instead of `limit N`, which stays the
  word of the slot limit of the pool.
- No one admission for the cores and the slot: the waits for a slot of the week were the three `slot_timeout` this ends.

Capabilities: `cli/host`, `cli/lease`.
