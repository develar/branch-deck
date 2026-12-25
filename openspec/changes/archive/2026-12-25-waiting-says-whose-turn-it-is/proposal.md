# Proposal

## Why

"8 waiting" in the header of a stack counted eight branches that waited for nobody: the Safe Push of the whole stack,
one click away, lands them. The same word counted reviews, a failed Patronus, a missing right and branches with nothing
to land, so nobody could tell whose turn it was.

## What Changes

- Four new kinds of a node: lands together, can't land, no answer, nothing to land. Waiting is for others alone.
- Each count of a header says in its hover what it means and what moves it.
- The overview lists the new kinds apart, the filter takes a branch by the subject it lands with.

Capabilities: `branch/branch-row`, `branch/stack-island`, `branch/branch-filter`, `repository/landing-overview`.
