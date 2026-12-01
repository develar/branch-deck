# Proposal

## Why

A heavy run waited for the turn up to 2 h from its join and then ended with `heavy_timeout`, whoever waited for it. On 2026-11-30 and 2026-12-01 the Studio and the local host ended 17 such runs, reviewed gates of live agents among them; none ran anything, and each went to the back of the queue when it was started again. Under a queue that holds more work than the host does, an expiry adds no capacity: it only throws the wait away. The bound protected against one thing, a waiting run whose client is gone; the end of a lease cancels those of a lease since 2026-11-25 (decision 14), and the rest are a client killed outside a lease.

## What Changes

- The agent notes each contact of a client with a run in `contact` of its run directory (`RunDir::note_contact`, at most twice a minute): each loop of a follow, each `Runs` of the run, so each reply of a watch of `brd-host wait`.
- The supervisor of a waiting heavy run waits while a client was in contact within 2 h (`tuning::heavy_wait`), counted from its start or its last contact, whichever is later (`slots::wait_in_looks_until`); a run that no client was in contact with for 2 h ends with the new refusal `abandoned` (exit 75) and runs nothing. A supervisor of a build before still ends a wait of 2 h with `heavy_timeout`.

## Decisions

- **The bound counts from the last contact, not from the join**: a live client never loses its place, and an orphan leaves after 2 h, as before.
- Rejected: **from the head of the group** — a head can wait for hours behind hour-long holders, and it tells no orphan from a live client; **no bound at all** — an orphan outside a lease would run once for nobody.

Capabilities: `cli/host`.
