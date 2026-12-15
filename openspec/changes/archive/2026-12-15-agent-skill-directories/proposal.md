# Agent skill directories

## Why

Branch Deck currently installs agent skills into Claude Code and `.agents` only, while Junie has its own user skill directory. The duplicated directory lists also let `brd-host` become stale in one agent's directory, and Settings → Tools misses an older Junie copy.

## What changes

- Share one agent skill directory selector across `brd install`, `brd-host`, and Settings → Tools.
- Include Junie's `~/.junie/skills` only when `~/.junie` already exists as a directory, matching accio's `default_agents` rule.
- Make `brd-host skill install` and `upgrade` process each selected destination independently.