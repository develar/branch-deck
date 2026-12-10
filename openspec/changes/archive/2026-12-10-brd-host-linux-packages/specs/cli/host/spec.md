## RENAMED Requirements

- FROM: `### Requirement: The bundle: The release build of the app on macOS carries brd-host`
- TO: `### Requirement: The bundle: The release build of the app on macOS and Linux carries brd-host`

- FROM: `### Requirement: The bundle: The config of brd-host is not the macOS config of every build`
- TO: `### Requirement: The bundle: The config of brd-host is not the platform config of every build`

- FROM: `### Requirement: The bundle: brd install links brd-host to the binary of the bundle`
- TO: `### Requirement: The bundle: brd install links brd-host to the binary that the app carries`

## MODIFIED Requirements

### Requirement: The bundle: The release build of the app on macOS and Linux carries brd-host

The release build of the app MUST carry it beside the app binary: as `BranchDeck.app/Contents/MacOS/brd-host` on macOS,
as `/usr/bin/brd-host` in the deb and rpm packages on Linux. The Tauri config `src-tauri/tauri.macos-bd-host.conf.json`
or `src-tauri/tauri.linux-bd-host.conf.json` names it as `externalBin`, and its build command
(`scripts/build-bd-host.mjs`) builds it for the target triple of the build. CI and `pnpm install-app` pass that
config with `--config`.

#### Scenario: A release build on macOS
- **WHEN** CI or `pnpm install-app` builds the app on macOS with `--config src-tauri/tauri.macos-bd-host.conf.json`
- **THEN** `scripts/build-bd-host.mjs` builds `brd-host` for the target triple of the build
- **AND** the bundle has it as `BranchDeck.app/Contents/MacOS/brd-host`

#### Scenario: A release build on Linux
- **WHEN** CI builds the app on Linux with `--config src-tauri/tauri.linux-bd-host.conf.json`
- **THEN** `scripts/build-bd-host.mjs` builds `brd-host` for the target triple of the build
- **AND** the deb and rpm packages have it as `/usr/bin/brd-host`, without the target triple in its name

### Requirement: The bundle: The config of brd-host is not the platform config of every build

The config that names `brd-host` MUST NOT be `tauri.macos.conf.json` or `tauri.linux.conf.json`, because Tauri merges
that file into every build of its platform, `cargo build` of the app too, and that build then needs the binary first.
The Windows build keeps its own config for `brd.exe`.

#### Scenario: A build of the app without the config
- **WHEN** `cargo build` builds the app on macOS or Linux
- **THEN** it does not need `brd-host` first
- **AND** the Windows build keeps its own config for `brd.exe`

### Requirement: The bundle: brd install links brd-host to the binary that the app carries

`brd install` MUST link `~/.local/bin/brd-host` to that binary ([Agent CLI](../agent-cli/spec.md), "`brd install`").
An AppImage MUST get no link, because its `brd-host` is in the mount, which goes when the app quits.

#### Scenario: An install from the app bundle
- **WHEN** `brd install` runs from the app bundle on macOS, or from the deb or rpm package on Linux
- **THEN** `~/.local/bin/brd-host` links to the `brd-host` beside the app binary
  [@test] crates/bd-cli/src/install_test.rs (`install_links_the_brd_host_of_the_app_bundle_and_keeps_a_binary_there`)

#### Scenario: An install from an AppImage
- **WHEN** `brd install` runs from an AppImage
- **THEN** `~/.local/bin/brd-host` is no symlink
  [@test] crates/bd-cli/src/install_test.rs (`install_links_to_the_appimage`)
