# Proposal

## Why

A Mac client copies its own Mach-O binary to a host, and a Linux host cannot run it. The Linux package of Branch Deck
puts brd-host at `/usr/bin/brd-host`, so the host has a binary of its own platform already.

## What Changes

- The probe of `setup <alias>` reads the platform of the host and the SHA-256 of the brd-host of its package. Without
  `--binary`, for a host of another platform than this executable, the host copies its package binary to
  `~/.local/bin/brd-host`; without the package the setup refuses with `agent_failed` and names `install.sh`.
- A link at `~/.local/bin/brd-host`, such as the one of `brd install`, counts as no binary: the setup puts a file of
  its own there, so the service never runs the file of a package or of the bundle of the app.
- `Request::UpgradeFromPackage { force }` (feature `package_upgrade`, Linux only): the agent copies
  `/usr/bin/brd-host` into a staged file and installs it through the checks, the previous binary and the watchdog of
  an upgrade. The package of the build that runs changes nothing without `force`. The client sends it without
  `--binary` when this executable is of another platform than the host.

Capabilities: `cli/host`.
