# Proposal

## Why

brd took the mtime of `logs/HEAD` as the last move of the HEAD of a slot. A `git gc` writes the reflogs of all worktrees
again, so for an hour after it every idle lease was `not_quiet`: 16 of 16 in one pool of 27 slots. A get then added a
slot, and `brd lease reclaim --idle` returned nothing.

## What Changes

- The last move of the HEAD of a slot is the time of the last entry of its reflog, never past the mtime of the file.

Capabilities: `cli/lease`.
