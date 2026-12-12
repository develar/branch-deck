# Proposal

## Why

The prompt of a rebase without brd named, for each conflicting file, the ids of the commits of both sides, then
described up to 10 upstream commits with their author and both dates. When the rebase stops git shows the files of the
commit it stops at, and `git log <base>..<upstream> -- <path>` lists the upstream commits of a file: the prompt
restated what git tells. The prompts with brd said "Each run prints one JSON object", which brd's own output and help
say, and the conflict-fix prompt wrote the whole brd command twice before it named the short `brd`.

## What Changes

- Without brd the conflict prompt lists the files of the first conflict (at most 20) and the `git log` that lists the
  upstream commits of a file; no commits per file, no descriptions of upstream commits.
- The update prompt with brd drops "Each run prints one JSON object".
- The conflict-fix prompt names the brd command once, in its first paragraph, then `brd`.

Capabilities: `repository/update-project`, `branch/conflict-fix`.
