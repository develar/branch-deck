## MODIFIED Requirements

### Requirement: `brd group`, `rename`, `restack`, `unstack`, `stack-together`: `brd restack` and `brd unstack` set or clear the stack parent

`brd restack` and `brd unstack` MUST set or clear the stack parent of the branch, an issue branch and an issue group
included, and rewrite only the commits whose prefix declares another parent. `brd unstack` makes the branch a root
with the branches stacked on it; `brd take-out <branch>`, with the same options, makes it a root alone: the branches
stacked on it go onto its parent, roots of a root, in one rewrite with one undo token.

#### Scenario: A restack and an unstack
- **WHEN** `brd restack` or `brd unstack` runs on a branch
- **THEN** its stack parent is set or cleared, and only the commits whose prefix declares another parent are rewritten
  [@test] crates/sync-core/src/regroup_test.rs (`restacks_and_unstacks_a_branch`)
  [@test] crates/bd-rewrite/src/rewrite_test.rs (`rename_restack_unstack_and_undo`)

#### Scenario: A take out
- **WHEN** `brd take-out <branch>` runs on a branch others are stacked on
- **THEN** the branch is a root, the branches stacked on it are on its parent, and its `undo_token` undoes both
- **AND** on a branch nothing is stacked on it is `invalid_plan`
  [@test] crates/bd-rewrite/src/rewrite_test.rs (`take_out_restacks_the_children_onto_the_parent_and_undoes_once`)
