## ADDED Requirements

### Requirement: The environment of a run and `[host]`: The variables of another run do not go on

The variables `BD_HOST_*` of a run that the agent itself runs in MUST NOT reach a run that it starts: a run gets only its
own.

#### Scenario: An agent inside a run
- **GIVEN** an agent whose environment has the `BD_HOST_COMMIT` and `BD_HOST_SLOT` of another run
- **WHEN** it starts a run with `--no-repo`
- **THEN** the command has neither
  [@test] crates/host-agent/src/run_env_test.rs (`a_run_without_a_repository_takes_no_commit_or_slot_of_the_run_its_agent_is_in`)
