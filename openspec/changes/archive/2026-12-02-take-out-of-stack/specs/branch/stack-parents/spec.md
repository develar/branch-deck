## MODIFIED Requirements

### Requirement: Restack, unstack, Stack Together and rename: Stack Together is one rewrite of `restack_core`

`brd stack-together <branch> <branch>...` and the app's selection-bar action MUST use the same `restack_core` as Stack
On and Unstack, through one `RewriteIntent::StackTogether` with one stack-parent update and one undo. So MUST
`brd take-out <branch>` and Take Out of Stack, through one `RewriteIntent::TakeOut`: the line of the branch goes, the
branches stacked on it get their lines onto its parent (of a root, their lines go), and the levels of the branch go
from every prefix, `(core/auth/login)` cut to `(login)`.

#### Scenario: Every named branch in one rewrite
- **WHEN** Stack Together runs on several branches
- **THEN** it is one rewrite of every named branch, with one stack-parent update and one undo
  [@test] crates/operations/src/rewrite_test.rs (`stack_together_is_one_rewrite_of_every_named_branch`)
  [@test] crates/bd-rewrite/src/rewrite_test.rs (`stack_together_stacks_branches_oldest_first_and_undoes_once`)

#### Scenario: The cost of a restack
- **WHEN** Stack Together runs
- **THEN** it uses the same number of git processes as a restack
  [@test] crates/bd-cli/src/process_budget_test.rs (`stack_together_uses_the_same_number_of_git_processes_as_restack`)

#### Scenario: A take out in one rewrite
- **WHEN** `brd take-out` runs on a branch in the middle of a stack, `--dry-run` first
- **THEN** the dry run prints the stack parents it would write and moves nothing
- **AND** the take out is one rewrite with one undo, its children on its parent
  [@test] crates/bd-rewrite/src/rewrite_test.rs (`take_out_restacks_the_children_onto_the_parent_and_undoes_once`)

#### Scenario: The cost of a take out
- **WHEN** a take out runs
- **THEN** it uses the same number of git processes as an unstack that writes the stack parents
  [@test] crates/bd-cli/src/process_budget_test.rs (`take_out_uses_the_same_number_of_git_processes_as_unstack`)

### Requirement: App: Stack On and Unstack from write the map

Stack On, Unstack from and Take Out of Stack in the branch menu MUST write the map, and rewrite only as `brd restack`,
`brd unstack` and `brd take-out` do. Their toast names a count only when commits moved: "Stacked ABC-2 on ABC-1".

#### Scenario: An issue branch is stacked without a rewrite
- **WHEN** the user stacks an issue branch with Stack On in the branch menu
- **THEN** the map is written and no commit is rewritten
- **AND** the toast says "Stacked ABC-2 on ABC-1", without a count, and its Undo unstacks it
  [@test] tests/e2e/stacked-branches/stacked-branches.spec.ts (`should stack an issue branch without a rewrite and undo it`)

### Requirement: App: A dragged branch stacks on a chip and unstacks on the zone

A dragged branch MUST stack the same way when dropped on the "Stack on ‹name›" chip of a row, and leave its stack when
dropped on the stack-off zone of the drag bar ([Move Commits](../move-commits/spec.md#drag-and-drop)): Take Out of
Stack of a branch others are stacked on, the root included ("Take auth Out of Stack"), else Unstack ("Unstack docs from
oauth"), as its menu offers them. The chip refuses the branch's parent and a branch stacked on it, as the menu does not
offer them.

#### Scenario: Drop on the chip, then on the stack-off zone
- **WHEN** a dragged branch is dropped on the "Stack on ‹name›" chip of a row
- **THEN** it is stacked on that row's branch
- **AND** dropped on the stack-off zone of the drag bar, it is unstacked
  [@test] tests/e2e/stacked-branches/stacked-branches.spec.ts (`should stack a dragged branch dropped on the Stack on chip of a row, refuse a cycle there, and unstack it on the stack-off zone`)

#### Scenario: The root of a stack dropped on the stack-off zone
- **WHEN** the root of a stack is dragged
- **THEN** the zone says "Take auth Out of Stack", and a drop there makes the branches stacked on it roots
  [@test] tests/e2e/stacked-branches/stacked-branches.spec.ts (`should take the root of a stack out of it on the stack-off zone, its children roots then`)

#### Scenario: The chip refuses a cycle
- **WHEN** the branch is dragged over the chip of its parent, or of a branch stacked on it
- **THEN** the chip refuses it
  [@test] tests/e2e/stacked-branches/stacked-branches.spec.ts (`should stack a dragged branch dropped on the Stack on chip of a row, refuse a cycle there, and unstack it on the stack-off zone`)
