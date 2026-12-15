## MODIFIED Requirements

### Requirement: version, schema, skill: skill install writes the skill from the binary

`brd-host skill install [--dir <dir>] [--force]` MUST write the files carried by the binary into `~/.claude/skills/brd-host/` and `~/.agents/skills/brd-host/`, and into `~/.junie/skills/brd-host/` only when `~/.junie` is a directory. `--dir` MUST target only the named directory; otherwise every selected directory is attempted, and the command returns the first refusal after all attempts. The marker lists each file's SHA-256.

#### Scenario: An install of the skill
- **WHEN** `brd-host skill install` runs
- **THEN** each selected directory gets `SKILL.md`, `references/spec.md`, `references/design.md` of this build, and the marker `.brd-host-skill.sha256` with the SHA-256 of each file
  [@test] crates/bd-host/src/skill_test.rs (`skill_install_replaces_a_copy_of_another_build_and_keeps_local_edits`, `junie_is_only_included_when_its_configuration_directory_exists`)

#### Scenario: An edited copy does not block the others
- **WHEN** a default destination has local edits and `brd-host skill install` runs without `--force`
- **THEN** the other selected directories are still installed, and the command returns the refusal for the edited copy
  [@test] crates/bd-host/src/skill_test.rs (`install_attempts_every_agent_directory_after_an_edited_copy`)

### Requirement: upgrade: upgrade replaces an unedited copy of the skill

`upgrade` MUST refresh every installed copy of the skill from another build that has no local edits, and say so; missing copies and copies with local edits stay.

#### Scenario: A copy of the skill of another build
- **WHEN** `upgrade` finds installed copies of another build without local edits
- **THEN** it replaces each copy and says so
  [@test] crates/bd-host/src/skill_test.rs (`a_refresh_replaces_only_an_unedited_copy_of_another_build`, `refresh_updates_each_agent_directory`)