## Why

Only Safe Push left unrelated archives out of its sync. `brd push`, `brd land`, `brd request-review`, `brd pick`,
`brd shown` and the rewrites run the same sync first and still wait for the first check of every cold archive.

The lookup by path left a branch commit with a path that holds `0x01` to the full check, but a baseline commit with
such a path broke the parse of the candidates all the same, and the commits a conflict of an update attributes had the
same parse.

## What changes

Every command but `brd sync` checks only the archives that stack, parked or landing metadata names. `brd sync` and the
app keep the full check.

The walks of `log -z --name-only` start each commit with an empty field, which no path is, so a path holds any byte but
NUL and a line break.

## Capabilities

- `cli/agent-cli`: the sync before every command checks only the archives its metadata names.
- `branch/branch-row`: a path with `0x01` is looked for by path.

## Impact

`bd_core::sync_command::sync` and `sync_in_full`, `history_rewrite::stack_parents::may_archive_any`,
`git_ops::paths::name_only_records`, `git_ops::conflict_analysis::list_missing_commits`.
