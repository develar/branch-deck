use crate::rpm_install::{MANUAL_UPDATE, RpmInstall, RpmManager, is_rpm, last_line, rpm_install_command, rpm_install_outcome};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// A system that has the programs of `installed` in /usr/bin
fn system(installed: &'static [&'static str]) -> impl Fn(&'static str) -> Option<PathBuf> {
  move |name| installed.contains(&name).then(|| PathBuf::from(format!("/usr/bin/{name}")))
}

fn args(args: &[&str]) -> Vec<OsString> {
  args.iter().map(OsString::from).collect()
}

const PACKAGE: &str = "/tmp/branch-deck-update1/package.rpm";

#[test]
fn an_rpm_update_installs_through_dnf_where_it_is_installed() {
  assert_eq!(
    rpm_install_command(system(&["dnf", "zypper", "rpm"]), Path::new(PACKAGE)),
    Some(RpmInstall {
      manager: RpmManager::Dnf,
      program: PathBuf::from("/usr/bin/dnf"),
      args: args(&["install", "-y", "--setopt=*.skip_if_unavailable=True", PACKAGE]),
    })
  );
}

#[test]
fn an_rpm_update_installs_through_zypper_without_dnf_allowing_the_unsigned_package() {
  assert_eq!(
    rpm_install_command(system(&["zypper", "rpm"]), Path::new(PACKAGE)),
    Some(RpmInstall {
      manager: RpmManager::Zypper,
      program: PathBuf::from("/usr/bin/zypper"),
      args: args(&["--non-interactive", "install", "--allow-unsigned-rpm", PACKAGE]),
    })
  );
}

#[test]
fn an_rpm_update_installs_through_rpm_only_without_dnf_and_zypper() {
  assert_eq!(
    rpm_install_command(system(&["rpm"]), Path::new(PACKAGE)),
    Some(RpmInstall {
      manager: RpmManager::Rpm,
      program: PathBuf::from("/usr/bin/rpm"),
      args: args(&["-U", PACKAGE]),
    })
  );
  assert_eq!(rpm_install_command(system(&[]), Path::new(PACKAGE)), None);
}

#[test]
fn the_exit_code_of_pkexec_and_the_manager_decides_the_reason_of_a_failed_install() {
  assert_eq!(rpm_install_outcome(RpmManager::Dnf, Some(0), ""), Ok(()));
  // zypper installed the package: a reboot is needed, a repository was skipped, a script of the package failed
  for code in [102, 106, 107] {
    assert_eq!(rpm_install_outcome(RpmManager::Zypper, Some(code), "Repository 'oss' is invalid"), Ok(()), "zypper {code}");
  }
  assert_eq!(
    rpm_install_outcome(RpmManager::Dnf, Some(126), "Error executing command as another user: Request dismissed"),
    Err("The authorization dialog was dismissed".to_string())
  );
  assert_eq!(
    rpm_install_outcome(RpmManager::Dnf, Some(127), "Error executing command as another user: No authentication agent found."),
    Err(format!(
      "The system did not authorize the install: Error executing command as another user: No authentication agent found. Update with: {MANUAL_UPDATE}"
    ))
  );
  assert_eq!(
    rpm_install_outcome(RpmManager::Zypper, Some(7), "System management is locked by the application with pid 1234 (packagekitd)."),
    Err("Another program is using the package manager: System management is locked by the application with pid 1234 (packagekitd)".to_string())
  );
  assert_eq!(
    rpm_install_outcome(RpmManager::Dnf, Some(1), "Error: Failed to download metadata for repo 'fedora'"),
    Err(format!(
      "dnf could not install the package (exit code 1): Error: Failed to download metadata for repo 'fedora'. Update with: {MANUAL_UPDATE}"
    ))
  );
  assert_eq!(
    rpm_install_outcome(RpmManager::Rpm, None, ""),
    Err(format!("rpm was stopped before it installed the package. Update with: {MANUAL_UPDATE}"))
  );
}

#[test]
fn the_reason_names_the_last_line_of_the_error_output_and_only_an_rpm_is_installed() {
  assert_eq!(last_line(b"Updating metadata\nError: nothing provides libfoo\n\n"), "Error: nothing provides libfoo");
  assert_eq!(last_line(b""), "");

  let mut rpm = vec![0xED, 0xAB, 0xEE, 0xDB];
  rpm.resize(97, 0);
  assert!(is_rpm(&rpm));
  assert!(!is_rpm(&rpm[..96]));
  assert!(!is_rpm(
    b"\x7fELF and the rest of an AppImage, long enough to be checked as one of the packages of the updater"
  ));
}
