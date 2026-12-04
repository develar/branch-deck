## Why

A group that gives way to the lanes of other sessions runs everything at `--priority low`, and that changes nothing:
the priority orders only the runs of one group, and a group all of one priority is no order. `high` across groups
stays rejected (it inflates, decision 15 of docs/design/host-runs.md); `low` does not inflate, only the one who yields
sets it.

## What Changes

- A run that is not low steps back over the low runs of other groups that wait directly before its place by the turns
  of the groups, behind the same floors (the head, its own group, a run passed 8 times); a low run joins behind every
  run that is not low. The budget of 8 bounds the yield.
- The join, `brd-host runs` and `brd-host prioritize` say that a low run yields; the history of a heavy run keeps its
  priority.
- No new field of the protocol: an older agent orders `low` inside the group only.
