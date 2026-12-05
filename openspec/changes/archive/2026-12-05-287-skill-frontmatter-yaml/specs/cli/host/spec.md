## ADDED Requirements

### Requirement: version, schema, skill: The frontmatter of the skill is YAML

The frontmatter of `SKILL.md` MUST be YAML that a strict parser reads: `name: brd-host` and a description of 160
bytes at most, both strings.

#### Scenario: The frontmatter of the skill
- **WHEN** a harness parses the frontmatter of `SKILL.md` as YAML
- **THEN** it reads `name` as `brd-host` and a `description` of 160 bytes at most, both strings
  [@test] crates/bd-host/src/skill_test.rs (`the_skill_names_itself_bd_host_with_a_short_description`)
