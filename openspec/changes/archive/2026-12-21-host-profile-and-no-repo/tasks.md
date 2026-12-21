# Tasks

- [x] Add `HostProfile`, `profile.toml` validation, `feature::PROFILE`, agent hardware/profile loader, and client profile cache (`~/.config/brd-host/profiles/<alias>.json`).
- [x] Implement `brd-host hosts [--refresh] [--json]`, parallel multi-host fan-out (`for_each_host`), and extend `hello` and `schema`.
- [x] Refactor run preparation (`RunWorkspace`, `supervise.rs`, `Client::run`) and implement `brd-host run --no-repo [--cwd <dir>]` under `feature::NO_REPO`.
- [x] Tighten `crates/bd-host/skill/SKILL.md` and update `openspec/specs/cli/host/spec.md`, `docs/design/host-runs.md`, `docs/contributing/studio-runs.md`, and `docs/contributing/platform-checks.md`.
