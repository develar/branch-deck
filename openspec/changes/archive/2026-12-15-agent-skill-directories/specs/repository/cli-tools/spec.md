## MODIFIED Requirements

### Requirement: Status: The skill of the agents is the oldest copy against the bundled one

The skill of the agents (`teamcity-cli`, `youtrack-cli`) MUST be the `version:` of the oldest `<skill>/SKILL.md` in `~/.claude/skills` and `~/.agents/skills`, and in `~/.junie/skills` only when `~/.junie` is a directory, against the version of `<tool> skill list`.

#### Scenario: Two copies of the skill
- **GIVEN** `~/.claude/skills` and `~/.agents/skills` each hold a `<skill>/SKILL.md`
- **WHEN** the status is read
- **THEN** the skill of the agents is the `version:` of the oldest copy, against the version of `<tool> skill list`
  [@test] crates/cli-tools/src/status_test.rs (`the_skill_of_each_cli_is_the_oldest_copy_of_the_agents_against_the_bundled_one_beside_the_action`)

#### Scenario: A Junie copy
- **GIVEN** `~/.junie` is a directory and `~/.junie/skills` holds a `<skill>/SKILL.md`
- **WHEN** the status is read
- **THEN** the version in the Junie copy is included when picking the oldest version
  [@test] crates/sync-utils/src/agent_skills_test.rs (`junie_is_only_included_when_its_configuration_directory_exists`)
  [@test] crates/cli-tools/src/status_test.rs (`the_skill_of_each_cli_is_the_oldest_copy_of_the_agents_against_the_bundled_one_beside_the_action`)