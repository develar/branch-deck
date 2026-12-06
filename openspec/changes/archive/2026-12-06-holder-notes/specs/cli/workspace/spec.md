## ADDED Requirements

### Requirement: `brd workspace` names where the notes go

`notes` MUST be the command whose `path` is where the notes of the session go: in a lease with notes
`brd -C <top level> notes`, else `brd notes --holder <your name> -C <top level>`; without a working tree it is omitted.

#### Scenario: The notes in each place
- **WHEN** an agent runs `brd workspace` in the shared checkout, in its lease, in a worktree of its own and outside a
  working tree
- **THEN** `notes` is `brd notes --holder <your name> -C <top level>`, `brd -C <slot> notes`, the first again, and
  omitted
  [@test] crates/bd-lease/src/workspace_test.rs (`workspace_names_where_the_notes_go`)

### Requirement: The skill says where the notes of a session go

The skill MUST say that notes, logs, patches and briefs go into the `path` of `brd notes` (in a lease `notes.local`,
which outlives the return), without a lease `brd notes --holder <your name>`, which its lanes may write into too, and
never into a directory of the shared checkout nor /tmp.

#### Scenario: The notes of a session
- **WHEN** the agent reads the skill
- **THEN** it writes its notes into the `path` of `brd notes`, never into the shared checkout nor /tmp
  [@test] crates/bd-cli/src/agent_help_test.rs (`the_skill_says_where_the_notes_of_a_session_go`)

## MODIFIED Requirements

### Requirement: The agent's own ignored files stay in the shared checkout

The skill MUST say that the plan its harness keeps in the shared checkout, ignored by git, is not `local_changes` and
SHALL allow it to be updated there at its path, never copied into the lease or committed. Its notes go where
`brd notes` says (below), never into the shared checkout.

#### Scenario: The agent's plan in the shared checkout
- **GIVEN** the lease on and a plan the harness keeps in the shared checkout, ignored by git
- **WHEN** the agent updates it
- **THEN** it is not `local_changes`, and it updates it there at its path
- **AND** never copies it into the lease or commits it
  [@test] crates/bd-cli/src/agent_help_test.rs (`the_skill_keeps_the_agents_plan_in_the_shared_checkout`)
