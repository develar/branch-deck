# Tasks

- [x] `lease_pool::trash_sweep`: `TrashSweeper`, `sweep_trash`, the lock beside the root, `throttle_io` on macOS
- [x] `Trash::empty_by`: the return leaves its trash to the sweeper, and deletes it itself when the sweeper cannot start
- [x] The claims of `Trash::sweep` and `sweep_gone_until`, and the give-back of what they do not delete
- [x] `brd sweep-trash`, hidden; `trash_sweeper` in the output of `brd lease return`
- [x] The wait of a get below the minimum for a sweeper, the end of the throttle below 1.5 times the minimum
- [x] The tests and `docs/design/git-operations.md`
