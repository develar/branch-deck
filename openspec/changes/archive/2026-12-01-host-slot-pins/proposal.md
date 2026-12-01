# Proposal

## Why

On the Studio, 7 days, accio: 534 runs with a slot, 255 (47.8 %) on their own warm slot, 236 found their slot taken by another checkout. Four slots served about eight series and thrashed. The keeper made it worse: the idle clean emptied slots after 6 h, and the relief below `branchdeck.leaseMinFree` cleaned the idle slots of the repository whose fill tripped it, nine times in a day, while branch-deck and idea-1 kept 480 GiB of slots.

## What Changes

- **A pin** (`[host] pin = true`, opt-in per repository; `RunSpec::pin`, feature `pin`): each run of a lease pins a slot to its checkout; its later runs wait for that slot alone, saying which run of the lease holds it, and a run of another checkout never takes it. `--no-pin` runs in another slot, cold. A pin lives while its slot is lent and 6 h after its last run; the end of the lease unpins it on each host of its pins (`Request::Unpin`, `cancel-unfinished`).
- **Hot slots**: the idle clean never touches the slot of a live pin, and the relief takes it only below half of the minimum.
- **One relief of every pool**: the relief of the host slots runs over every pool of the volume, the slot used longest ago first whatever its repository (`relieve_across`).
- **A pool sized to its pins**: a fill keeps the live pins and one unpinned slot beside them, up to `branchdeck.hostSlotsMax`, while the volume keeps `branchdeck.hostSlotReserve` (60 GiB) per new slot beside the minimum.

## Decisions

- **Opt-in per repository**, as branch-deck and idea-1 agents would else wait for their own slots too.
- **A run of a pin waits behind its own gate**: one series, one tree; a focused test of another commit in the tree would undo the warm state of the gate. `--no-pin` is the escape.
- **The pin is keyed by the affinity of the checkout**, the path of the slot of the lease, and lives by the lease: a later lease of the same slot finds the tree of its repository warm.

Capabilities: `cli/host`, `cli/lease`.
