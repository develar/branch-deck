# Design: Host profiles, `brd-host hosts`, and `--no-repo`

Enduring architecture decisions are recorded in `docs/design/host-runs.md`:

- `Reply::Hello` carries an optional `profile: Option<HostProfile>` without bumping `SCHEMA_VERSION`, keeping wire compatibility in both directions.
- Client caches profiles in `~/.config/brd-host/profiles/<alias>.json` (0600, write-on-change) separate from `hosts/<alias>.json` so host-file rewrites never clobber cached profiles.
- `host-client` unifies repository and directory workspaces under `RunWorkspace` (`Checkout` | `Directory`) and stores `--no-repo` run files in `~/.config/brd-host/client-runs/`.
- `host-agent` splits `supervise.rs` preparation into `prepare_repo_run` and `prepare_no_repo_run` sharing the common pre/post execution, heavy turn, sampling, staging, and cleanup pipeline.
- Multi-host CLI commands share `host_client::hosts::for_each_host` over `futures_util::future::join_all` in a single Tokio runtime.
