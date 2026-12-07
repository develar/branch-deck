# Proposal

## Why

A get that reuses a free slot runs one `status` of it to make sure that nobody changed the slot without a lease. In a
repository of 1.46 million index entries that `status` takes 1.4 to 1.5 s on a host at a load of 20 on 20 cores, and
2.4 to 5 s at a load of 50 to 90. About 80 % of it is the untracked phase, which walks 319 thousand cached directories.
Nearly every get reuses a free slot, and the return of that slot ran a `status` that found it clean already.

## What Changes

- A return whose `status` found nothing records a proof of the clean slot (`Slot::clean_proof`, macOS only): the mark of
  the event log of the volume taken before that `status`, the mark of the slot, the stat of its index after the
  `status` and of `info/exclude` and of the global ignore file of git before it, and the paths the return changes
  itself that git ignores (one `check-ignore`).
- The get that reserves the slot takes the proof out of the state and replays the file events of the slot since the
  mark, outside the pool lock, up to the event of a cookie it writes in `.cookies` of the pool directory. When no event
  falls outside the ignored paths, no ignore file changed, and the marks and stats hold, it skips the `status`.
- A mark more than 15 million events behind the log is refused before any replay: its replay would run past the
  deadline of 2 s.
- Any other answer runs the `status` as before: a change, a `.gitignore`, a `git add`, a commit, `info/exclude`, a
  refusal of the history, the deadline, no event log.
- A new step `ProveClean` of the get, and `LeaseGetParams::proof_deadline`.

Capabilities: `cli/lease`.
