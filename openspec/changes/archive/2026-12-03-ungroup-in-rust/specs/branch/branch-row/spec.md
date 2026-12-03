## RENAMED Requirements

- FROM: `### Requirement: Branch menu: Presence by what only the page holds stays the page's`
- TO: `### Requirement: Branch menu: Rust decides the presence of every item

The presence of every item of the branch menu MUST be Rust's: "Squash N Fixups…" only of a branch a fixup of the plan
of the table folds into (openspec/specs/commit/fixups/spec.md), "Ungroup" only of one a move back of whose commits
moves something (openspec/specs/branch/move-commits/spec.md). The page MUST only word the items by the facts of the
view, as Ungroup by where its commits go back.

#### Scenario: The items Rust offers by the commits of the branch
- **WHEN** the menu of a branch opens
- **THEN** "Squash N Fixups…" is there where Rust offers it, counted by the plan of the table, and "Ungroup" where Rust
  offers it, named by where Rust says its commits go back
  [@test] src/hooks/useBranchContextActions.test.ts (`lists Squash N Fixups… after the rewrites of the commits where Rust offers it, counted by the plan of the table`)
  [@test] src/hooks/useBranchContextActions.test.ts (`is offered where Rust offers it, named by where a move back takes the commits, as Rust names it`)
  [@test] crates/domain-policy/src/actions_test.rs (`squash_fixups_is_offered_only_where_a_fixup_folds_into_the_branch`)
  [@test] crates/domain-policy/src/actions_test.rs (`ungroup_is_offered_only_where_a_move_back_moves_something`)

### Requirement: Branch menu: Rust decides the presence of every item

The presence of every item of the branch menu MUST be Rust's: "Squash N Fixups…" offered only of a branch a fixup of
the plan of the table folds into (openspec/specs/commit/fixups/spec.md), "Ungroup" only of one a move back of whose
commits moves something (openspec/specs/branch/move-commits/spec.md). The page MUST only word the items by the facts of
the view: Ungroup by where its commits go back, the hover of Take Out of Stack by the open pull request of the whole
stack that no longer matches it.

#### Scenario: The items Rust offers by the commits of the branch
- **WHEN** the menu of a branch opens
- **THEN** "Squash N Fixups…" is there where Rust offers it, counted by the plan of the table, and "Ungroup" where Rust
  offers it, named by where Rust says its commits go back
  [@test] src/hooks/useBranchContextActions.test.ts (`lists Squash N Fixups… after the rewrites of the commits where Rust offers it, counted by the plan of the table`)
  [@test] src/hooks/useBranchContextActions.test.ts (`is offered where Rust offers it, named by where a move back takes the commits, as Rust names it`)
  [@test] crates/domain-policy/src/actions_test.rs (`squash_fixups_is_offered_only_where_a_fixup_folds_into_the_branch`)
  [@test] crates/domain-policy/src/actions_test.rs (`ungroup_is_offered_only_where_a_move_back_moves_something`)
