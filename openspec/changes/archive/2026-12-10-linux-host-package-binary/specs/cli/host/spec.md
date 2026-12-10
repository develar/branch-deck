## ADDED Requirements

### Requirement: setup: A host of another platform takes the brd-host of its package

Without `--binary`, when this executable is of another platform than the host, `setup <alias>` MUST copy the brd-host
of the package of the host, `/usr/bin/brd-host`, to `~/.local/bin/brd-host` there when the SHA-256 differs, and send
none of its own binary. A host without the package MUST refuse with `agent_failed` before a copy. A binary that
`--binary` names MUST go whatever its platform.

#### Scenario: A Mac client and a Linux host with the package
- **WHEN** `brd-host setup <alias>` runs on a Mac against a Linux host whose package has another build than
  `~/.local/bin/brd-host`
- **THEN** the probe reads the platform of the host (`uname -sm`), and the SHA-256 of `~/.local/bin/brd-host` and of
  `/usr/bin/brd-host`
- **AND** the host copies `/usr/bin/brd-host` to `~/.local/bin/brd-host` through `.new` and `mv -f`, and this
  executable does not go
- **AND** a host whose `~/.local/bin/brd-host` is that build already copies nothing
  [@test] crates/host-client/src/setup_test.rs (`a_linux_host_takes_the_brd_host_of_its_package_for_a_binary_of_another_platform`, `the_probe_reads_the_platform_and_the_builds_of_the_host`)

#### Scenario: A host of another platform without the package
- **WHEN** the host is of another platform than this executable and has no `/usr/bin/brd-host`
- **THEN** the setup refuses with `agent_failed` after the probe, and names `install.sh` and `--binary`
  [@test] crates/host-client/src/setup_test.rs (`a_host_of_another_platform_without_a_package_is_refused_before_a_copy`)

#### Scenario: A binary that --binary names
- **WHEN** `--binary` names the binary
- **THEN** it goes to the host as before, whatever its platform
  [@test] crates/host-client/src/setup_test.rs (`a_linux_host_takes_the_brd_host_of_its_package_for_a_binary_of_another_platform`)

### Requirement: upgrade: A host of another platform takes the brd-host of its package

Without `--binary`, when this executable is of another platform than the hello names and the agent has the feature
`package_upgrade`, `upgrade` MUST send `Request::UpgradeFromPackage` instead of the binary. The agent MUST install a
copy of `/usr/bin/brd-host` of its host through the checks, the previous binary and the watchdog of an upgrade, and
refuse with `upgrade_failed` without the package. The package of the build that runs MUST change nothing without
`--force`.

#### Scenario: A Mac client and a Linux host with the package
- **WHEN** `brd-host upgrade <alias>` runs on a Mac against a Linux agent with `package_upgrade`
- **THEN** the agent takes the brd-host of its package, and the upgrade ends at the hello of that build
- **AND** a package of the build that runs is current: the answer names that build twice, and the agent stays
- **AND** a binary that `--binary` names of another platform refuses, and never falls back to the package
  [@test] crates/host-client/src/upgrade_test.rs (`a_linux_host_takes_the_brd_host_of_its_package_for_this_executable_of_another_platform`)
  [@test] crates/host-agent/tests/serve/upgrade.rs (`an_upgrade_from_the_package_keeps_the_build_that_runs_and_installs_the_package_with_force`)

#### Scenario: The checks of the package
- **WHEN** the agent takes the brd-host of its package
- **THEN** the binary goes through the checks of an upgrade, the current binary stays as `<binary>.previous`, and the
  package stays as it is
- **AND** a host without the package refuses with `upgrade_failed`
  [@test] crates/host-agent/src/upgrade_test.rs (`the_binary_of_the_package_goes_through_the_checks_of_an_upgrade`)
  [@test] crates/host-agent/tests/serve/upgrade.rs (`an_upgrade_from_the_package_keeps_the_build_that_runs_and_installs_the_package_with_force`)

## MODIFIED Requirements

### Requirement: setup: setup prepares a host over ssh

`brd-host setup <alias>` MUST prepare a host over ssh, run by the user only: copy `--binary`, else this executable, to
`~/.local/bin/brd-host` of the host when the host has no file of that build there (another SHA-256, or a link); run `~/.local/bin/brd-host setup --agent --client <the fingerprint of this client> --name <name>` there; and write the host file from its answer.

#### Scenario: A setup of a host
- **WHEN** the user runs `brd-host setup <alias>`
- **THEN** it copies `--binary`, else this executable, to `~/.local/bin/brd-host` of the host when the host has no
  file of that build there: another build, or a link such as the one of `brd install`
- **AND** it runs the agent setup there and writes the host file from its answer
  [@test] crates/host-client/src/setup_test.rs (`setup_copies_the_binary_runs_the_agent_setup_and_writes_the_host_file`)

### Requirement: setup: The agent setup puts the binary in place by a rename

When no file is at `~/.local/bin/brd-host`, or only a link, such as the link of `brd install` to the app or to the
package, the agent setup MUST first copy this executable there by a rename. So the service never runs a file that
cargo writes again, that a shrink of a slot deletes, or that is in the bundle of the app or in a package. A file that is
there stays.

#### Scenario: No binary at the path of the LaunchAgent
- **WHEN** the agent setup runs and `~/.local/bin/brd-host` is missing, or a link
- **THEN** it first copies this executable there by a rename
  [@test] crates/host-agent/src/setup_test.rs (`the_agent_setup_writes_the_identity_the_allow_list_and_the_launch_agent`, `a_link_at_the_path_of_the_service_gives_way_to_a_copy`)

#### Scenario: A binary at the path of the LaunchAgent
- **WHEN** `~/.local/bin/brd-host` is there
- **THEN** the file stays
