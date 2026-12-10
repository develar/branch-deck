# Proposal

## Why

Only the macOS app bundle carried `brd-host`. A Linux machine that should be a host had no packaged binary, so its user
built `brd-host` by hand and kept it up to date by hand.

## What Changes

- The deb and rpm packages carry `brd-host` as `/usr/bin/brd-host`, beside `/usr/bin/branch-deck`. The Linux release
  build gets it through its own Tauri config, `src-tauri/tauri.linux-bd-host.conf.json`.
- `brd install` links `~/.local/bin/brd-host` to it on Linux, as on macOS. An AppImage gets no link: its `brd-host` is
  in the mount, which goes when the app quits.
- `install.sh` says where `brd-host` is after it installs the Agent CLI.

Capabilities: `cli/agent-cli`, `cli/host`.
