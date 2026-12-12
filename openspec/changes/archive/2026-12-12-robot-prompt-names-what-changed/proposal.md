# Proposal

## Why

"Copy Prompt for Agent" gave every commit of the branch, for a stacked branch also every commit of each ancestor, each
"— tested", and the commits that are gone: dozens of lines that tell the agent nothing it can't read in `git log`. It also
named three hashes of Patronus and TeamCity only to say that none of them is local, repeated a failed check as a
problem of Patronus, and listed `teamcity` commands that `brd robot --full` already runs. The agent needs what failed,
where to fix it, what of the branch the robot did not test as it is now, and where the details are.

## What Changes

- The commits the robot tested as they are now are counted per branch, never listed; only a commit changed or added
  since the robot ran is listed, by its local hash; those no longer in the branch are one count.
- One sentence says TeamCity's hashes are not local, instead of the revisions Patronus and TeamCity built.
- A problem of TeamCity's checks is left out while a failed check names it, but in the full version with its details.
- A failed check has no build configuration id.
- With brd the fast prompt names only `brd robot --full` for the details; without, the commands of the `teamcity` CLI.
- The repository, the branch to fix and brd are one paragraph.

Capabilities: `branch/safe-push-failure-prompt`.
