# Proposal

## Why

An agent folds a fixup into a commit or amends it, and the row of the commit looks the same: the user cannot tell that
the commit was fixed already. The committer date cannot tell it either: the replay of Update Project writes the current
date into every local commit, so a rebase would read as a change.

## What Changes

- Each sync compares the commits ahead of the baseline with the versions of them the last sync of the same worktree and
  branch saw (a new store of the object cache, `commit_changes`), never with their virtual copies. A new message or new
  changed lines (`patch-id --verbatim` of the diff without context) is a change, at the committer time of the new
  version; a rebase keeps the time.
- `Commit.changedTime` carries it to the page; the meta line says "changed <time>" after the author time, and the
  popover of the time lists Authored, Changed and Committed.

Capabilities: `commit/commit-row`.
