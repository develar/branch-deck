# Proposal

## Why

junie-pi cuts the output of a command after 10,000 characters, and `brd help worktrees` had 26,118, `brd help update`
10,988, `brd help agent` 10,271, `brd safe-push --help` 16,849: an agent read a contract without its middle. The texts were
long because they named every refusal in advance, told how brd works inside and repeated a rule in several places.

## What Changes

- Every text for an agent says which command to run in which situation, and has a limit that a test keeps.
- What a refusal asks is its `advice`, what applies in a checkout the `rules` of `brd workspace`; no text repeats them.
- The recipe of a review moves from the skill to `brd review-plan --help`.
- `brd help lease pick` prints the help of a nested command.
- The skill starts also before a stash, a rebase, a merge, a cherry-pick and a push.
- A dry run of `brd lease pick` that conflicts names the pick that opens the conflict.

The new texts were compared with the old ones on six tasks with `junie-pi -p` and two models: 12 of 12 tasks done against
11 of 12, no `git stash` or rebase against two.

Capabilities: `cli/agent-cli`, `cli/workspace`, `cli/update`, `cli/pick`.
