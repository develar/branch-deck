## ADDED Requirements

### Requirement: Main menu: An RPM update installs through the package manager of the system

An update of an RPM install MUST install as `install.sh` does: through `pkexec` with dnf, else zypper
(`--allow-unsigned-rpm`), else `rpm -U`, after the check of its minisign signature. The release's RPM has no GPG
signature, which `rpm -U` refuses where RPM checks signatures (RPM 6, Fedora 43 and later). A failed install MUST say
why and keep the downloaded update ready to install again.

#### Scenario: Fedora with dnf
- **GIVEN** an RPM install on a system with dnf
- **WHEN** the user installs the downloaded update
- **THEN** `pkexec dnf install -y --setopt=*.skip_if_unavailable=True <package>` installs it, and the app restarts
  [@test] src-tauri/src/rpm_install_test.rs (`an_rpm_update_installs_through_dnf_where_it_is_installed`)

#### Scenario: zypper, then rpm
- **GIVEN** an RPM install on a system without dnf
- **WHEN** the user installs the downloaded update
- **THEN** zypper installs it with `--allow-unsigned-rpm`, and only a system with neither dnf nor zypper runs `rpm -U`
  [@test] src-tauri/src/rpm_install_test.rs (`an_rpm_update_installs_through_zypper_without_dnf_allowing_the_unsigned_package`)
  [@test] src-tauri/src/rpm_install_test.rs (`an_rpm_update_installs_through_rpm_only_without_dnf_and_zypper`)

#### Scenario: The authorization dialog is dismissed
- **WHEN** the user dismisses the authorization dialog of the install
- **THEN** "Cannot install the update" says "The authorization dialog was dismissed"
- **AND** the downloaded update stays ready to install
  [@test] src-tauri/src/rpm_install_test.rs (`the_exit_code_of_pkexec_and_the_manager_decides_the_reason_of_a_failed_install`)
  [@test] src-tauri/src/rpm_install_test.rs (`the_reason_names_the_last_line_of_the_error_output_and_only_an_rpm_is_installed`)
  [@test] src-tauri/src/auto_update.rs (`a_failed_install_keeps_the_downloaded_update_ready_and_says_why`)
