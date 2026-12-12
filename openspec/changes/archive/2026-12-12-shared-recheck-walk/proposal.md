# Proposal

## Why

Each sync after the baseline moved rechecked every `NotIntegrated` archived branch with a cherry-mark walk of its own,
`log --cherry-mark <baseline>...<tip> ^<since>`: the patch ids of the same new baseline commits taken once per branch.
In a monorepo with 63 such branches that was 29–118 s of a sync.

## What Changes

- The rechecks of a detection are grouped by the baseline their notes were checked against; each group is one
  `patch_equivalents` of the orphaned commits of its notes against `<baseline> ^<since>` (one walk limited to their
  paths, the patch ids of the commits with the same paths) and one `log --no-walk` of the newest equivalents.
- An orphaned commit the walk lists itself is merged; one with an equivalent is integrated, the newest equivalent of
  the branch's orphaned commits its integration commit.
- A recheck whose orphaned commits the walk cannot all look for (no path) scans as before; a full detection is as
  before.

Capabilities: `branch/stacked-branches`.
