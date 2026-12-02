## MODIFIED Requirements

### Requirement: Pull requests: Every branch with children offers Push with Children

Every branch with branches stacked on it MUST offer it, in "Stack ›" of the branch menu, first among the actions of
the stack ([Branch Row](../branch-row/spec.md#branch-menu)), also while a sync runs: the push waits for the sync and
computes what to push on the branches as it leaves them.

#### Scenario: The branch menu of a parent
- **WHEN** the user opens "Stack ›" of the branch menu of a branch with branches stacked on it
- **THEN** it offers Push with Children there, labelled by what it pushes, and the landing group keeps only the push of the branch
  [@test] src/hooks/useBranchContextActions.test.ts (`is offered in Stack › where Rust offers it, with its label of what it pushes, and the stack push over it`)

#### Scenario: A sync runs
- **GIVEN** a sync runs
- **WHEN** the user runs Push with Children
- **THEN** the push waits for the sync and computes what to push on the branches as it leaves them
  [@test] tests/e2e/stacked-branches/stacked-branches.spec.ts (`should offer Push with Children while a sync runs and when the root is pushed`)
