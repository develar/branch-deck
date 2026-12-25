# Proposal

## Why

The heavy turn added up the levels of its runs, the cores of their heavy phases, as if all of them burst at once, and most
runs end within the 10 min for which that counts. On a host of 128 cores the holders counted 140 to 148 cores and used
54 to 57 on 2026-12-25, while about 11 runs waited, a type run 28 min for 8.5 min of work.

## What Changes

- Runs side by side count the sum of the means of their last runs and one joint burst, the root of the sum of the
  squares of their levels above their means. One run alone counts its level, as before.
- An entry of the turn has the `mean` of its command beside `expected`; without it (no measure, the whole host, a rewrite
  by an older build) it counts as before.
- `brd-host runs` says the cores held together, and a minute of the series has them (`held`) and the mean of each holder.
- No new setting; the load outside the heavy runs stays the last sample of the host (measured in
  `docs/design/host-runs.md`).

Capabilities: `cli/host`.
