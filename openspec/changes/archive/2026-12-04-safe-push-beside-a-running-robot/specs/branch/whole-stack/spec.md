## MODIFIED Requirements

### Requirement: The whole stack in the app: The robot of a branch of the stack holds the whole stack

The robot of a branch of the stack MUST hold the whole stack's restart ("A Safe Push of auth is running: wait until it
merges", the `landingMember` of the view); its start is enabled and asks to keep that robot running (the rule of Rust,
`domain_policy::land::start_beside`, the view's `landing.beside` of the stack), after a stack branch the sync did not
build and the robot on its commit, which refuse it (`start_refusal`, `landing.start`).

#### Scenario: A robot of a branch of the stack runs
- **WHEN** a robot of a branch of the stack runs
- **THEN** the restart of the whole stack waits for it, "A Safe Push of auth is running: wait until it merges", the `landingMember` of the view
- **AND** its start asks to keep that robot running
  [@test] crates/repository-model/src/patronus_view_test.rs (`the_robot_of_the_whole_stack_lands_every_branch_of_it`)
  [@test] crates/domain-policy/src/land_test.rs (`the_whole_stack_says_its_build_first_and_its_own_robot_holds_or_is_replaced`)
  [@test] tests/e2e/stack-island/whole-stack.spec.ts (`should refuse the restart of the failed robot of the whole stack once Safe Pushes of its branches landed every branch of it, on every surface that offers it`)

#### Scenario: The order of the start refusals
- **WHEN** the start of the whole stack is refused (`domain_policy::land::start_refusal`, `landing.start`)
- **THEN** a stack branch the sync did not build comes first, then the robot on its commit; then it asks to keep running a robot of a branch of it that lands a part
  [@test] crates/domain-policy/src/land_test.rs (`a_whole_stack_waits_for_its_build_its_last_commit_then_a_member_that_lands_a_part`)
