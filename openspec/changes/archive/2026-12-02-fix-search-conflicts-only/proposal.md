# Proposal

## Why

On 2026-12-02 the conflict view of `session-graph-radial` in idea-1 (13 branches) said "Looking for a fix…" for 22 s.
The answer to the conflict, a restack on `user-app-tooling`, was verified after 4 s; the other 18 s the search read the
dangling references of all 13 branches (2.5–3 s a read: `diff-tree`, about 1000 blobs, their syntax trees) and tried
candidates for the dangling references of other branches. The view shows none of them: it offers the component of its
branch, and the landing gate proves a dangling reference before a Safe Push. The lines of the search's progress were
`debug`, so the log did not say where the time went.

## What Changes

- `FixBudget::dangling`: the app's search (off) fixes the conflicts only and reads no dangling reference, in the
  check of the grouping, after the conflicts or in a check of a component; `brd check --fix` (on) is as before.
- The app logs each line of the progress of the search at `info`.

Capabilities: `branch/conflict-fix`.
