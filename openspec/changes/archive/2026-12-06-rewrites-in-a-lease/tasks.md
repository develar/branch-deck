# Tasks

- [x] `CommitsAhead::read_for` of the home branch; `FoldRange::read_for`, `select_squash`, the drop read it
- [x] `detached` through `prepare_squash`, `prepare_plan`, `write_plan`, `check_target`, `prepare_drop_commits` and
  `check_drop`; `PreparedRewrite::apply` moves through `RewriteTarget::add_move`; the undo of a drop moves a detached HEAD
- [x] `brd fold`, `squash` and `drop` take `lease_home_ref` (renamed from `reword_home_ref`); `--sync` refused in a
  detached lease
- [x] Tests of the cores, the commands, the lease (fold, squash, drop, then `lease pick`) and the process budgets; the
  specs, the docs and the help
