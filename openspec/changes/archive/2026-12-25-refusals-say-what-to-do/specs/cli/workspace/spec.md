## ADDED Requirements

### Requirement: `brd workspace` says what to do here in plain rules

`rules` MUST hold short sentences an agent follows as they are, only for what applies in this place: the shared checkout
sends it to its lease, a lease says how to land and return, a changed home or build config says what it asks. A rule
that is off MUST NOT be named. Without a working tree `rules` MUST be empty.

#### Scenario: The rules follow the place and the settings
- **WHEN** an agent runs `brd workspace` in the shared checkout, then in its lease
- **THEN** the first `rules` say not to edit there, and the second to work only in that worktree, how to land and how to
  return it
- **AND** with the lease and the subject branch off no rule names a lease or a prefix
- **AND** the pull request rule says whether to push without asking, to ask, or not to push
  [@test] crates/bd-lease/src/workspace_test.rs (`the_rules_say_only_what_applies_here`)
