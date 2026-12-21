# Proposal: Host profiles, `brd-host hosts`, parallel fan-out, and `--no-repo`

## Why

Agents need a single entry point (`brd-host`) to discover available remote machines (macOS, Linux, Windows VMs), read machine-specific capabilities and constraints, and run both repository builds/tests and arbitrary non-repository commands (downloads, VM commands, diagnostics) without falling back to manual `ssh` or machine-specific skills.

## What Changes

- **Capability `cli/host`**:
  - Add per-host profiles (`~/.config/brd-host/agent/profile.toml` + auto-detected `cores` and `memory_mib`) reported in `Reply::Hello` under `feature::PROFILE` and cached on the client in `~/.config/brd-host/profiles/<alias>.json`.
  - Add `brd-host hosts [--refresh] [--json]` and parallel multi-host fan-out (`for_each_host`) shared by `hosts --refresh`, `runs`, `disk`, `trim`, and `stats`.
  - Add `brd-host run <host> --no-repo [--cwd <dir>]` under `feature::NO_REPO` to run commands without a git repository or host slot while preserving mTLS, streaming, `wait`/`follow`/`cancel`/`withdraw`, `--heavy`/`--exclusive`, `--artifacts`, and `--fetch`.
  - Update `brd-host schema` with the `hosts` report schema and tighten `SKILL.md` to lead with `brd-host hosts` and `--no-repo`.
