# Proposal

## Why

`brd lease trim` took the free slots past the limit with no look at what is in them. A free slot marked dirty (changes
made without a lease, maybe their only copy) and a named one never returned (a worktree that `brd lease adopt` kept
where it was) went first, while the eviction of a get keeps both. Nor did the trim check that the directory at the path
of a slot is still that slot: a worktree of another repository, or a checkout a person made there, went into the trash
and was deleted.

## What Changes

- The trim and the disk report (`trims_next`) pass over a free slot marked dirty and a named one never returned, as the
  eviction does. A slot whose add never finished still goes.
- The removal of a slot (`SlotRemoval::remove`, for the trim, the eviction and the removal of the slots whose add never
  finished) moves only a linked worktree of the pool's repository, or, for a slot whose add never finished, a directory
  with no `.git`. Another directory stays as it is.

Capabilities: `cli/lease`.
