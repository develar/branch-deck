## MODIFIED Requirements

### Requirement: The skill's description starts with the first edit and fits the limit

The skill's frontmatter MUST be YAML that a strict parser reads, its `description` and `allowed-tools` double-quoted
strings: a plain scalar with `: ` is a nested mapping to such a parser, and a harness that parses the frontmatter as
YAML skips the skill. The skill's description MUST start with the first edit ("Use before the first edit or commit in a
Git repository: `brd workspace` …") and stay within the 1024 characters of the Agent Skills format.

#### Scenario: The description of the skill
- **WHEN** the skill is written
- **THEN** its description starts with "Use before the first edit or commit in a Git repository: `brd workspace` …"
- **AND** it has 1024 characters at most
  [@test] crates/bd-cli/src/agent_help_test.rs (`the_skill_frontmatter_is_yaml_and_its_description_starts_with_the_first_edit_and_fits_the_limit`)

#### Scenario: A strict YAML parser reads the frontmatter
- **WHEN** a harness parses the frontmatter of the skill as YAML
- **THEN** it reads `name`, `description` and `allowed-tools`, each a string as written, also when the command of brd
  holds ` #`, a quote or a backslash
  [@test] crates/bd-cli/src/agent_help_test.rs (`the_skill_frontmatter_is_yaml_and_its_description_starts_with_the_first_edit_and_fits_the_limit`, `the_skill_allows_every_brd_command_as_named`)
