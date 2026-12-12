## MODIFIED Requirements

### Requirement: The whole stack in the app: The header of its island counts it as the root's

The header of its island MUST count the robot of the whole stack as no branch's: while it runs every branch it lands
is landing, which its chip in the header says in place of the count "7 landing" ([Stack Island](../stack-island/spec.md#header)),
with its ring, its time and its actions.

#### Scenario: The count of the header
- **WHEN** the robot of the whole stack runs
- **THEN** the header shows its chip with its ring and its time in place of the count "7 landing"
- **AND** its hover offers its actions, a click opens it in Patronus, also of a collapsed island
  [@test] tests/e2e/stack-island/whole-stack.spec.ts (`should show the running robot of the whole stack in the header of its island with its time and actions, in place of its count, collapsed too`)
