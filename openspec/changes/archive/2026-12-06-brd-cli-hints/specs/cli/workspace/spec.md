## ADDED Requirements

### Requirement: The skill says to parse stdout alone

The skill MUST say that every command prints its JSON on stdout and its progress and logs on stderr, so an agent
parses stdout alone and never pipes `2>&1` into a parser.

#### Scenario: A script reads the answer
- **WHEN** an agent pipes the answer of a command into a parser
- **THEN** it pipes stdout alone, never `2>&1`
  [@test] crates/bd-cli/src/agent_help_test.rs (`the_skill_says_to_parse_stdout_alone`)
