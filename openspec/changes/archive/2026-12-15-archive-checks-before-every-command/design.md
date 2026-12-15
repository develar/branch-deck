## Decision

`bd_core::sync_command::sync` is the sync before a command, with `SyncOptions::check_all_archives` false;
`sync_in_full` is `brd sync`. A command reads no archive the metadata does not name, and the archived branches of its
output are the ones it checked. Which archive the metadata names is one function beside `integrated_children`, which
reads their results.

`git_ops::paths::name_only_records` reads the commits of a `log -z --name-only` whose format starts with `%x00`: the
lookup of patch equivalents, `commits_touching` and the missing commits of a conflict view share it. Excluding the paths with `0x01` on the branch side was
not enough, since the walk lists every path of a candidate.

The lasting description is in `docs/design/git-operations.md`, `docs/design/integration-detection.md` and
`docs/contributing/agent-cli.md`.
