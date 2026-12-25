## MODIFIED Requirements

### Requirement: `brd help update`: It prints the session workflow

`brd help update` MUST print the update as a loop an agent follows in at most 4,000 bytes: run it, edit only the copies at
`edit`, `session.next`, build and test; `ask_user` as the only reason to ask the user; how to take a side whole, stop,
undo and look again; and that a copy is written as UTF-8 without a BOM in Windows PowerShell. What a rare round asks is
the `hint` of the round and of its files, and what a refusal asks its `advice`.

#### Scenario: The text of `brd help update`
- **WHEN** `brd help update` runs
- **THEN** it prints the steps in their order and when to ask the user
- **AND** it never sends the agent to git rebase, stash, reset or checkout
  [@test] crates/bd-cli/src/agent_help_test.rs (`every_text_for_an_agent_is_within_its_limit`, `every_ban_and_every_decision_of_the_user_is_in_a_text`)

## REMOVED Requirements

### Requirement: `brd help update`: `brd help agent` only names it, and the two name every option

**Reason**: `brd update --help` lists the options.
**Migration**: None.
