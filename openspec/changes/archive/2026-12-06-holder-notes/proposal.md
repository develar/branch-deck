# Proposal

## Why

Branch Deck gave notes only to a lease: `notes.local` of a leased worktree links to the notes of the lease in the pool
directory, which outlive the return (`brd lease notes`). A session without a lease, a lead that coordinates its lanes
from the shared checkout or an investigation, had no place, and the skill never said where notes go; its line "Your own
files ignored by git … in the shared checkout (a plan, notes) … editing them there is allowed" read as leave to keep
them in the shared checkout. On 2026-12-06 sessions of a monorepo kept 36 GB of notes in `notes.local/` of its shared
checkout, where the copies of trees with build files broke `bazel query //...`, and lost a lead's briefs when another
session deleted the directory; then they made `~/agent-jobs/` of their own.

## What Changes

- `brd notes --holder <name>` makes the notes of a holder without a lease once, `holder-<name>/` with its record in
  `notes` of the pool directory, and finds them again from the shared checkout or any lease: no link, nothing in a
  checkout or in `info/exclude`. `brd notes` in a lease names the notes of the lease. The name is plain (lowercase
  letters, digits, `.`, `_`, `-`); notes of that name of another repository of a shared pool directory are refused.
- The notes of a holder expire `branchdeck.leaseNotesKeep` after their last use, the later of the last `brd notes` and
  the newest write in them, through `brd lease trim` and the keeper of a host; `brd lease disk` counts them. Their
  record has no `slot`, so no brd before reads (and expires) it.
- `brd lease notes` lists them in `holder_notes`, apart from the notes of the leases; `--holder` and `--lease-id
  holder-<name>` find them.
- `brd workspace` names the command of the notes (`notes`); the skill says that notes, logs, patches and briefs go into
  the `path` of `brd notes`, never a directory of the shared checkout nor /tmp, and keeps only the plan of the harness
  in the shared checkout.

Capabilities: `cli/lease`, `cli/workspace`.
