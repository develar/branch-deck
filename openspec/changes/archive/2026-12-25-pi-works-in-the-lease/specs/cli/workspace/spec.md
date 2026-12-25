## ADDED Requirements

### Requirement: The skill lets the Pi extension choose the directory

The skill MUST tell an agent whose shell forgets the directory to start each command with `cd <path> && `, unless a
`[branch-deck]` note, which the [Pi extension](../pi-extension/spec.md) writes, says that its calls start there already.

#### Scenario: Junie with and without the extension
- **WHEN** an agent of Junie works in its lease
- **THEN** it writes the `cd` itself, or leaves it to the extension that told it so
  [@test] crates/bd-cli/src/agent_help_test.rs (`the_skill_keeps_the_agent_to_its_lease_also_when_brd_fails_and_in_a_sandbox`)
