# Tasks

- [x] `worktrees_under` and the skips of a clone (`clone_skips_of`): the linked worktrees and the pool inside the template; a whole skip wins in `CloneSkips::new`
- [x] `clean -ffd` for the clean of a clone, `clean -fd` for a discard, the path left named in the error
- [x] `checkout_slot` and `move_reused_slot` without a branch; `attach_new_branch` at the end of the get, `branch_exists` on a race
- [x] The add that failed under the clones lock removes its slot (`remove_unfinished_slots`)
- [x] Tests: the worktrees and the nested repository of a source, the failed add without a branch, the budget of a get on a branch, the LFS failure without a branch
