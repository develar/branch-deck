## MODIFIED Requirements

### Requirement: `brd install`: It writes the `branch-deck` skill for the agents

`brd install` MUST write `branch-deck` into `~/.claude/skills/` and `~/.agents/skills/`, and into `~/.junie/skills/` only when `~/.junie` is a directory. `--uninstall` MUST remove it from those same directories. `brd help skill` MUST print the same text.

#### Scenario: The skill files
- **GIVEN** the home has no `.junie` directory
- **WHEN** `brd install` runs
- **THEN** the skill `branch-deck` is in `~/.claude/skills/` and `~/.agents/skills/`
- **AND** `brd help skill` prints the same text
  [@test] crates/bd-cli/src/install_test.rs (`installs_the_command_and_the_skills_and_uninstalls_them`)

#### Scenario: Junie is configured
- **GIVEN** `~/.junie` is a directory
- **WHEN** `brd install` runs, then `brd install --uninstall`
- **THEN** the same skill is written to and removed from `~/.junie/skills/`
  [@test] crates/bd-cli/src/install_test.rs (`installs_the_branch_deck_skill_for_junie_when_its_configuration_exists`)
  [@test] crates/bd-cli/src/install_test.rs (`uninstalls_a_junie_symlink_to_the_agents_skill`)