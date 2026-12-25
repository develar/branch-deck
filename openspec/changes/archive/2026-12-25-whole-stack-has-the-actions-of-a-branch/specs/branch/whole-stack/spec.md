## ADDED Requirements

### Requirement: The whole stack in the app: It has every action of a branch that applies to it

The whole stack MUST offer every action of a branch under the same `ActionId`, in the same state, unless it can't apply
to a stack: a rewrite, a park or a need of the commits of one branch, a review after landing, a retarget, a stack of
GitHub, its own push (Push with Children takes the stack branch along). Its menu MUST show every action Rust offers it.

#### Scenario: The same actions in the same state
- **WHEN** a branch and a whole stack have the same next step
- **THEN** Rust offers both the same starts, the pull request, the review and the cancels, enabled and refused alike
  [@test] crates/domain-policy/src/actions_test.rs (`a_whole_stack_offers_every_action_of_a_branch_that_applies_to_it_in_the_same_state`)

#### Scenario: No offered action is lost by a menu
- **WHEN** Rust offers an action of a branch or of a whole stack
- **THEN** the menu of that subject has it
  [@test] src/hooks/subjectActions.test.ts (`shows every action Rust offers of the branch`)
  [@test] src/hooks/subjectActions.test.ts (`shows every action Rust offers of the whole stack, each once`)

#### Scenario: A key of the row never meets an item of the stack
- **WHEN** the menu of a branch has "Stack ›" with the actions of the whole stack
- **THEN** their ids are the stack's (`stack:safe-push`) and they hint no key, so S on the row starts the branch
  [@test] src/hooks/subjectActions.test.ts (`names the items of the whole stack as its own in the menu of a branch, so a key of the row never meets them, and copies its names`)

#### Scenario: The auto-merge of the pull request of the whole stack
- **GIVEN** GitHub merges #12 of the whole stack by itself once its checks pass
- **WHEN** the user chooses "Cancel Auto-Merge" in the "⋯" of the island
- **THEN** GitHub merges it no more by itself
  [@test] tests/e2e/landing/merge-pull-request.spec.ts (`should cancel the auto-merge of the whole stack from the ⋯ of its island`)

### Requirement: The whole stack in the app: Safe Push Without Review of the whole stack

While the approvals of the whole stack are missing, its "Create pull request" dialog and "Patronus ›" MUST offer "Safe
Push Without Review…", as [of a branch](../patronus/spec.md#safe-push-without-review): the popover of its Safe Push at
the header (at the root's row without an island), a profile that skips the review to choose, the start through the API.

#### Scenario: From the pull request dialog
- **GIVEN** the code owners of the whole air stack have not approved, and it has no pull request
- **WHEN** the user chooses "Safe Push Without Review…" in the dialog the header opens, and the profile Broad Change
- **THEN** one robot starts from the stack branch with the profile, and no pull request is created
  [@test] tests/e2e/stack-island/whole-stack.spec.ts (`should start the whole stack without review from the pull request dialog its header opens, the popover at the header`)

#### Scenario: From ⋯ and from the review window
- **WHEN** the user chooses it in "Patronus ›" of the "⋯", or in the dialog of the review window
- **THEN** the popover opens at the header of the island in the main window
  [@test] tests/e2e/stack-island/whole-stack.spec.ts (`should offer Safe Push Without Review… of the whole stack in Patronus › of the island's ⋯, and in the dialog of its review window`)

### Requirement: The whole stack in the app: Copy › of the whole stack

"Copy ›" of the whole stack MUST copy the names of its stack branch, `user/stack/air` and `stack/air`, and the link of
its pull request; the names are disabled with the reason while no sync built the stack branch. A straight chain has no
stack branch, so no names.

#### Scenario: The names and the link
- **WHEN** the user chooses the items of "Copy ›" in the "⋯" of the island, or under "Whole Stack" of a branch's menu
- **THEN** the clipboard has `user-name/stack/air`, `stack/air` and the link of #12, and "Copy ›" of the branch itself copies the branch
  [@test] tests/e2e/stack-island/whole-stack.spec.ts (`should copy the names of the stack branch from Copy › of the island's ⋯ and of the menu of a branch of the stack, the link of its pull request beside them`)

#### Scenario: No stack branch yet
- **WHEN** no sync built the stack branch
- **THEN** its names are disabled with "No sync built the stack branch of the whole air stack yet"
  [@test] src/hooks/subjectActions.test.ts (`disables the copies of the names of a stack branch no sync built, with why`)

## MODIFIED Requirements

### Requirement: The whole stack in the app: The actions it lists

The list MUST hold "Safe Push Whole Stack", "Dry Run Whole Stack", "Patronus ›" with the rarer starts, "Open Pull Request
#12" and, while it is open and matches the stack, "Request Review…", else "Create Pull Request of the Stack…", Push with
Children (the island's; the root's menu has it beside its push), "Review Whole Stack", the actions of its robot, and
"Copy ›".

#### Scenario: A whole stack with its pull request
- **GIVEN** the pull request of the whole stack is open and matches the stack
- **WHEN** the actions of the whole stack are listed
- **THEN** they hold "Safe Push Whole Stack", "Dry Run Whole Stack", "Open Pull Request #12", "Request Review…", Push with Children, "Review Whole Stack" and the actions of its robot
  [@test] tests/e2e/stack-island/whole-stack.spec.ts (`should create the pull request of the whole stack from the island's menu and the root's menu, and open it from both`)

#### Scenario: A whole stack without a pull request
- **GIVEN** the whole stack has no pull request
- **WHEN** the actions of the whole stack are listed
- **THEN** they hold "Create Pull Request of the Stack…" in place of "Request Review…"
  [@test] tests/e2e/stack-island/whole-stack.spec.ts (`should create the pull request of the whole stack from the island's menu and the root's menu, and open it from both`)
