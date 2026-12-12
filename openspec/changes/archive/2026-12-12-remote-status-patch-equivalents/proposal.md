# Proposal

## Why

The remote status of a branch whose remote branch was pushed weeks ago took minutes in every sync of a monorepo: the
walk of the commits behind, `rev-list --cherry-mark --left-only <remote>...<local>` without `^baseline`, takes the patch
id of every baseline commit above the remote branch (180 000 commits in six weeks of a monorepo, 48–243 s),
and the branch is rebuilt on each new baseline, so no cached status holds.

## What Changes

- The remote side is one `rev-list <remote> ^<local>` without patch ids; the copies the branch and its ancestors have
  come from the walk of the branch above the baseline, as before.
- A remote commit without a copy there is looked for in `<local> ^<remote>` by `patch_equivalents` (git-ops): one walk
  limited to the longest path of each such commit, then the patch ids of the commits of it with the same paths. Any
  author: a squash merge by someone else stays landed.
- What the status tells does not change.

Capabilities: `repository/outgoing`.
