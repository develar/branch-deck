# Proposal

## Why

A user took three commits out of a stack into a branch of their own. The remote branch of the whole stack still had them,
so its Safe Push was refused: "the remote has 3 commits the branch lacks: push it from its row to replace them". The
stack branch has no row, and nothing was at risk: the commits were on the other branch, also on the remote.

## What Changes

- A commit of the user on a remote branch that another local branch of theirs has, virtual or unapplied, moved there. A
  push replaces it as an older version, without `--force` and without a question.
- Every surface says where the commits are: the push description, the popover of a Safe Push, `moved_commits` of `brd`.
- A commit of someone else, and one no branch has, is dropped as before: the push asks.
- The home of the commits must exist as the push goes; one deleted since changes the plan.

Capabilities: `repository/outgoing`, `branch/whole-stack`.
