## Implementation

- [x] Limit the sync of every command but `brd sync` to the archives its metadata names.
- [x] Share the parse of the archive names with `integrated_children`.
- [x] Read `log -z --name-only` by an empty field before each commit, for the candidates, `commits_touching` and the missing commits.
- [x] Cover a path with `0x01` on both sides and in `commits_touching`.
