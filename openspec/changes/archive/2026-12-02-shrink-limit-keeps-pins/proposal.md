# Proposal

## Why

On 2026-12-01 the accio pool of the Studio kept 4 slots under `branchdeck.hostSlots` 6 and `branchdeck.hostSlotsMax` 8 while two pins and two light runs held every slot and an edit-loop run waited: a shrink to 4 of an earlier day left `limit: 4` in the lend table, and under a limit a fill kept `min(limit, hostSlots)` and none for the pins. `brd-host slots` printed `limit 4` without saying that a shrink set it or how to raise it.

## What Changes

- A fill keeps the count of the pins (the live pins and one beside them, from `branchdeck.hostSlots` up to `branchdeck.hostSlotsMax`, while the volume has room), never past the limit of the last shrink: a limit caps the pins and no longer switches them off.
- A shrink records when it set its limit (`limit_at_ms`); the first line of the table of `brd-host slots` says `limit N (kept by the shrink of <age> ago; `brd-host slots --local -C <repo> --shrink N` on the host raises it)`, or `a shrink` for a limit of a build before.

Capabilities: `cli/lease`, `cli/host`.
