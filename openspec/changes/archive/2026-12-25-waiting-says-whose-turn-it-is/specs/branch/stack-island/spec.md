## ADDED Requirements

### Requirement: Header: A count says what moves its branches

The hover of a count MUST say what its state means and what moves it, and of a state that is no move of the user
(together, waiting, can't land, no answer) the words of the node of its first branch. Branches that land with their
whole stack or a branch they need MUST count as "8 land together", never as waiting.

#### Scenario: Branches the whole stack lands
- **GIVEN** a stack whose branch bridge lands through the pull request of the whole stack
- **WHEN** the user hovers "land together" in the header
- **THEN** it says that they wait for nobody, and why bridge lands with the stack
  [@test] tests/e2e/stack-island/whole-stack.spec.ts (`should count the approvals of the whole stack in its pull request: the header says so apart from the branches', and a branch without its own points to it`)
  [@test] src/lib/stack-state.test.ts (`says in the hint of each count what moves it, and counts no row with nothing to land`)
  [@test] crates/domain-policy/src/landing_node_test.rs (`waits_for_others_the_reviewers_a_base_that_may_be_meant_and_is_the_users_step_otherwise`)

## MODIFIED Requirements

### Requirement: Header: The states count the branches by the nodes of their rows

After the name, among the actions of the header (after the button of the pull request of the whole stack, before
the push), the header MUST say where the branches of the stack are on their way into master, by the nodes of their
rows as they show them, as the stack chip counts them (`summarizeStackState` over the whole stack,
`getStackStateChips`), the strongest first in the colours of the nodes.

#### Scenario: The counts of the header
- **WHEN** the branches of the stack are in several states
- **THEN** the header counts them, the strongest first in the colours of the nodes: "1 to fix", "4 landing" with the ring of the robot, "2 waiting"; a branch with nothing to land counts nowhere
  [@test] tests/e2e/stack-island/stack-island.spec.ts (`should say what the stack holds in the header, each state a way to its first branch`)

#### Scenario: The kind a row shows
- **WHEN** a branch counts
- **THEN** its kind is the one Rust decides with the move that runs on the row laid over it (`getNodeKindNow`, `presentNodeKind`)
  [@test] src/presenters/landing-node.test.ts (`counts the kind a row shows without its words: the move that runs and the push from its click laid over the node`)
