# Proposal

## Why

The skill that `brd install` writes to `~/.claude/skills` and `~/.agents/skills` had a frontmatter that is not YAML
(#287): its `description` was a plain scalar with `: ` ("…in a Git repository: `brd workspace`…"), which a strict
parser reads as a nested mapping. Pi, which parses the frontmatter with the `yaml` npm package, skipped the skill with
"Nested mappings are not allowed in compact mappings". The tests read the frontmatter as text, line by line, and did
not see it.

## What Changes

- The `description` of the skill is a double-quoted YAML string, quoted by the helper that already quotes
  `allowed-tools` (`yaml_quoted`), so a quote or a backslash a later text adds is escaped too.
- The tests of the skills of `brd` and `brd-host` parse the frontmatter as YAML (`serde-saphyr`, now a workspace
  dependency) and read each value as a string, so a frontmatter that stops being YAML fails them.

Capabilities: `cli/workspace`, `cli/host`.
