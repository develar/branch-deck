## RENAMED Requirements

- FROM: `### Requirement: `brd install`: On macOS it links the `brd-host` of the app bundle`
- TO: `### Requirement: `brd install`: It links the `brd-host` that the app carries`

## MODIFIED Requirements

### Requirement: `brd install`: It links the `brd-host` that the app carries

On macOS and Linux it MUST also link `~/.local/bin/brd-host` to the `brd-host` that the app carries beside the app
binary ([brd-host](../host/spec.md), "The bundle"): the app bundle on macOS, `/usr/bin/brd-host` of the deb and rpm
packages on Linux. A binary there MUST stay, because `brd-host upgrade` wrote it and the agent of a host runs it.

#### Scenario: The link of `brd-host`
- **WHEN** `brd install` runs on macOS or Linux
- **THEN** `~/.local/bin/brd-host` links to the `brd-host` beside the app binary, replacing a symlink there
- **AND** `bd_host` names the command, `null` when the app carries none
- **AND** a binary there stays
  [@test] crates/bd-cli/src/install_test.rs (`install_links_the_brd_host_of_the_app_bundle_and_keeps_a_binary_there`)

#### Scenario: An AppImage
- **GIVEN** `APPIMAGE` is set on Linux
- **WHEN** `brd install` runs
- **THEN** `~/.local/bin/brd-host` is no symlink and `bd_host` is `null`, as its `brd-host` is in the mount, which goes
  when the app quits
  [@test] crates/bd-cli/src/install_test.rs (`install_links_to_the_appimage`)

#### Scenario: Uninstall
- **WHEN** `brd install --uninstall` runs on macOS or Linux
- **THEN** it removes only that symlink, or one to a `brd-host` that is gone, and a binary there stays
  [@test] crates/bd-cli/src/install_test.rs (`install_links_the_brd_host_of_the_app_bundle_and_keeps_a_binary_there`)
