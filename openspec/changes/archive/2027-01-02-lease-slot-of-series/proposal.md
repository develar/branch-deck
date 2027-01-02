## Why

On 2027-01-02 the fleet of accio on app30 gave 237 later rounds of its series a slot, and 10 of them got the slot the
series had parked from: a get took the slot returned last, so the next get of anybody took it minutes after the round
ended. The first build after a get is the dearest of a round.

## What Changes

- A slot records the series its last lease worked on, by `--at refs/branch-deck/series/<name>` and `brd lease park`.
- A get placed at a series takes the slot of that series back.
- Every other get takes the slot returned last of those no series worked in, as before, and the slot of another series
  only after them, the one returned longest ago first.
- The shrink and the eviction of a get of a series keep its slot for it.

## Impact

- `cli/lease`; `crates/lease-pool`, `crates/git-ops/src/series.rs`; Git Operations. No flag and no setting: a caller of
  series changes nothing. A brd before the field drops it on its next write, which brings back the old order.
