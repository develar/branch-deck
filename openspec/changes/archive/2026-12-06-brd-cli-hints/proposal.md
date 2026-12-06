# Proposal

## Why

Fourteen days of agent transcripts showed calls that brd's answers could have saved:

- A return by `--lease-id` of a lease returned already (or of an id no slot holds) said that the checkout it ran in
  "holds no lease of this repository's pool", which reads as a wrong directory: agents went looking for the lease.
- Agents ran `brd lease get … 2>&1 | python -c 'json.load(…)'`, and 28 % failed: the steps of the get are on stderr,
  and `2>&1` mixed them into the JSON. stdout holds only the JSON already; the skill did not say so.
- `unchecked_tree` said "run the build and the tests" without the command that records a check, so agents searched
  for the tool that writes `bd-checks.jsonl`.
- `brd lease status` was parsed by ad-hoc scripts (84 times) that guessed the nesting of `lease`.

A `slot_busy` of only the commands of the caller's own session already names `brd lease return --stop-own` in
`next_steps` (since 2026-11-23), and a return by `--lease-id` from the shared checkout already works; nothing changes
there.

## What Changes

- A return by `--lease-id` without `--workspace`, when no slot of the pool holds the lease, is `no_lease` whose message
  names the lease: returned already, or no lease of this pool, with `brd lease status` and `brd lease notes`.
- The skill says that stdout holds the JSON and stderr the progress: parse stdout alone, never `2>&1` into a parser.
- `unchecked_tree` with a record of the worktree has `next_steps`: its check run again in the worktree
  (`cd <dir> && bt build …`), then the pick. Without one, the message names the newest green record of another
  worktree of the repository, the check tool that records a run.
- `brd lease status --brief` prints one flat object per slot (`lease_status_brief`); `--holder <name>` keeps the
  slots of that holder.

Capabilities: `cli/lease`, `cli/pick`, `cli/workspace`.
