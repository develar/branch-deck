## MODIFIED Requirements

### Requirement: UI: The branch menu offers Unstack of a stacked branch

The branch menu MUST offer "Unstack from <parent>" in "Stack ›" for a stacked branch (the rewrite `unstack` of the
engine, with an undo); the branches stacked on it go along.

#### Scenario: Unstack a stacked branch
- **WHEN** the user chooses "Unstack from <parent>" in "Stack ›" of a stacked branch
- **THEN** the rewrite `unstack` runs, with an undo
  [@test] tests/e2e/stacked-branches/stacked-branches.spec.ts (`should stack a branch on another one and unstack it`)
  [@test] crates/sync-core/src/stack_operations_test.rs (`unstack_removes_the_line_and_the_parent_levels`)

### Requirement: UI: The branch menu offers Collapse Stack or Expand Stack

The branch menu MUST offer "Collapse Stack" (⌥←) or "Expand Stack" (⌥→) in "Stack ›" on a branch of a stack while no
filter is active.

#### Scenario: A branch of a stack without a filter
- **GIVEN** no filter is active
- **WHEN** the user opens "Stack ›" of the menu of a branch of a stack
- **THEN** it offers "Collapse Stack" (⌥←), or "Expand Stack" (⌥→) for a collapsed one

### Requirement: UI: A drag takes the fixes of a stack problem too

A drag MUST take the fixes too (`stackOnDrop`, `stackOffDrop`).

#### Scenario: A drag of a branch with a problem
- **WHEN** the user drags a branch with a stack problem
- **THEN** the rewrites the problem blocks are refused by the reason Rust gives, and its fixes (`stackOnDrop`,
  `stackOffDrop`) run
  [@test] src/lib/branch-drop.test.ts (`blocks the rewrites of a branch with a stack problem by the reason Rust gives, and runs the fixes it offers`)

## ADDED Requirements

### Requirement: UI: Take Out of Stack takes one branch out of its stack

"Stack ›" of a branch others are stacked on, the root included, MUST offer "Take Out of Stack" (the rewrite `takeOut`
of the engine, with an undo): the branch becomes a root, the branches stacked on it go onto its parent, roots of a
root. A leaf offers only its Unstack. Its hover and its toast say where those branches go; the hover of a root whose
whole stack has an open pull request says that it no longer matches the stack.

#### Scenario: A branch in the middle of a stack
- **GIVEN** `oauth` is stacked on `login`, `login` on `auth`
- **WHEN** the user chooses "Take Out of Stack" in "Stack ›" of `login`
- **THEN** `login` is a root, `oauth` is stacked on `auth`
- **AND** the toast says "Took login out of the stack · oauth is stacked on auth", and its Undo brings the stack back
  [@test] tests/e2e/stacked-branches/stacked-branches.spec.ts (`should take a branch out of its stack from Stack ›, the stack around it whole, and bring it back with Undo`)
  [@test] crates/sync-core/src/stack_operations_test.rs (`take_out_of_a_middle_branch_restacks_its_children_onto_its_parent`)

#### Scenario: The root of a stack that forks
- **GIVEN** `login` and `oauth` are stacked on `auth`, `docs` on `login`
- **WHEN** the user takes `auth` out of its stack
- **THEN** `auth`, `login` and `oauth` are roots, `docs` stays on `login`
  [@test] crates/sync-core/src/stack_operations_test.rs (`take_out_of_a_root_makes_its_children_roots_and_splits_a_fork`)

#### Scenario: Offered where it differs from Unstack
- **WHEN** the menu of a root with branches on it, of a branch in the middle and of a leaf opens
- **THEN** the root offers Take Out of Stack and no Unstack, the branch in the middle both, the leaf only Unstack
  [@test] crates/domain-policy/src/actions_test.rs (`a_rewrite_needs_commits_and_no_error_of_the_sync_never_a_sync_and_the_fixes_of_a_stack_problem_run_while_it_blocks_the_rest`)
  [@test] src/hooks/useBranchContextActions.test.ts (`gathers Take Out of Stack, Unstack, Push with Children and the collapse before the whole stack, as Rust offers them`)

#### Scenario: A branch nothing is stacked on
- **WHEN** `brd take-out` runs on a branch no branch is stacked on
- **THEN** it is `invalid_plan`, and its message names Unstack
  [@test] crates/sync-core/src/stack_operations_test.rs (`take_out_refuses_a_branch_nothing_is_stacked_on`)
