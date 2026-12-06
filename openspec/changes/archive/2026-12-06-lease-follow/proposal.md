# Proposal

## Why

Agents in a lease want to bring their unlanded commits onto the current tip of the home branch without landing them:
to build on a newer `master`, or to resolve a conflict before the pick. `brd update` in a lease is refused as
`lease_follows_home` (38 refusals in 14 days of agent sessions), and `brd lease pick` moves the lease onto the tip
only together with landing, so agents ran a raw `git rebase master` in the lease (about 1 200 times).

## What Changes

- `brd lease follow [--lock-wait <secs>]`: the update of the lease onto the tip of its home branch, without a fetch and
  without landing, the update that the conflict of `brd lease pick` already runs (`update_lease_onto`). A conflict
  opens a resolve session in the lease (`brd update --continue`, `--abort`); nothing is written in the home checkout.
  Its output is `lease_follow`, as `brd update` prints it.
- The refusal `lease_follows_home` of `brd update` names `brd -C <lease> lease follow` in `next_steps`.
- The help of `brd help worktrees`, the skill, AGENTS.md and the docs name the follow in place of a `git rebase`.

Capabilities: `cli/lease`, `cli/update`, `cli/workspace`.
