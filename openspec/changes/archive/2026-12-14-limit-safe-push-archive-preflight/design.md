## Decision

The caller selects the archive scope through `SyncOptions::check_all_archives`.
The default remains a full check.
Safe Push selects the archives that its metadata names, including numeric name suffixes.
Archive housekeeping and companion needs retain their current checks.

The lasting description is in `docs/design/git-operations.md` and `docs/contributing/agent-cli.md`.
