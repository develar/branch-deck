//! The install of an RPM update through the package manager of the system, as `install.sh` does it: `dnf install`, else
//! `zypper install --allow-unsigned-rpm`, else `rpm -U`, as root through `pkexec`. The RPM of a release has no GPG
//! signature, and `rpm -U`, which the updater plugin runs, refuses an unsigned package where `%_pkgverify_level` is
//! `all`: the default of RPM 6 (Fedora 43 and later). Their dnf 5 skips the check of a local file
//! (`localpkg_gpgcheck`); dnf 4 and zypper run where RPM 4 checks only digests by default, and both refuse the package
//! where an administrator enforces signatures, as `install.sh` does too. The update is verified anyway, by its
//! minisign signature (`Update::verify`). `skip_if_unavailable` of every repository lets dnf install the local file
//! while a repository is unreachable (a VPN, a proxy): Fedora's repositories set it off. `rpm -U` stays the last resort
//! of a system with neither. Contract: [Title Bar](../../openspec/specs/repository/title-bar/spec.md) ("Main menu: An
//! RPM update installs through the package manager of the system").

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// The command a user runs when the app cannot install its update
pub const MANUAL_UPDATE: &str = "curl -fsSL https://raw.githubusercontent.com/develar/branch-deck/master/install.sh | sh";

/// The package manager an RPM update installs with
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RpmManager {
  Dnf,
  Zypper,
  Rpm,
}

impl RpmManager {
  #[must_use]
  pub const fn name(self) -> &'static str {
    match self {
      Self::Dnf => "dnf",
      Self::Zypper => "zypper",
      Self::Rpm => "rpm",
    }
  }
}

/// The program `pkexec` runs for the install and its arguments
#[derive(Debug, PartialEq, Eq)]
pub struct RpmInstall {
  pub manager: RpmManager,
  /// The absolute path, so that polkit asks for a fixed program
  pub program: PathBuf,
  pub args: Vec<OsString>,
}

/// The install of `package` with the first manager `find` finds: dnf, zypper, then rpm; `None` without any
#[must_use]
pub fn rpm_install_command(find: impl Fn(&'static str) -> Option<PathBuf>, package: &Path) -> Option<RpmInstall> {
  let (manager, program, args): (_, _, &[&str]) = if let Some(dnf) = find("dnf") {
    (RpmManager::Dnf, dnf, &["install", "-y", "--setopt=*.skip_if_unavailable=True"])
  } else if let Some(zypper) = find("zypper") {
    (RpmManager::Zypper, zypper, &["--non-interactive", "install", "--allow-unsigned-rpm"])
  } else {
    (RpmManager::Rpm, find("rpm")?, &["-U"])
  };
  let mut args: Vec<OsString> = args.iter().map(OsString::from).collect();
  args.push(package.as_os_str().to_owned());
  Some(RpmInstall { manager, program, args })
}

/// Whether `pkexec <manager> …` that exited with `exit` (`None`: by a signal) installed the package, else the reason
/// the toast "Cannot install the update" shows; `detail` is the last line of its error output. pkexec exits 126 when
/// the user dismissed its dialog and 127 when the user is not authorized or no authentication agent runs; its text
/// may be translated, so only the code decides. zypper exits 102 (a reboot is needed) and 106 (a repository was
/// skipped) after it installed the package.
pub fn rpm_install_outcome(manager: RpmManager, exit: Option<i32>, detail: &str) -> Result<(), String> {
  // the reason is a sentence of its own, followed by the command of a manual update
  let detail = detail.trim_end_matches('.');
  let with_detail = |reason: String| if detail.is_empty() { reason } else { format!("{reason}: {detail}") };
  match (manager, exit) {
    (_, Some(0)) | (RpmManager::Zypper, Some(102 | 106 | 107)) => Ok(()),
    (_, Some(126)) => Err("The authorization dialog was dismissed".to_string()),
    (_, Some(127)) => Err(format!(
      "{}. Update with: {MANUAL_UPDATE}",
      with_detail("The system did not authorize the install".to_string())
    )),
    (RpmManager::Zypper, Some(7)) => Err(with_detail("Another program is using the package manager".to_string())),
    (_, exit) => {
      let reason = match exit {
        Some(code) => format!("{} could not install the package (exit code {code})", manager.name()),
        None => format!("{} was stopped before it installed the package", manager.name()),
      };
      Err(format!("{}. Update with: {MANUAL_UPDATE}", with_detail(reason)))
    }
  }
}

/// The last line of the output of a process that is not empty
#[must_use]
pub fn last_line(output: &[u8]) -> String {
  String::from_utf8_lossy(output)
    .lines()
    .map(str::trim)
    .rfind(|line| !line.is_empty())
    .unwrap_or_default()
    .to_string()
}

/// Whether `bytes` start with the lead of an RPM package, as the updater plugin checks it
#[must_use]
pub fn is_rpm(bytes: &[u8]) -> bool {
  bytes.len() > 96 && bytes.starts_with(&[0xED, 0xAB, 0xEE, 0xDB])
}

/// Installs the downloaded RPM `bytes` as root through `pkexec` and the package manager of the system. No timeout: the
/// user may take a while to type the password
#[cfg(target_os = "linux")]
#[tracing::instrument(skip_all)]
pub fn install_rpm(bytes: &[u8]) -> Result<(), domain_types::error::ApiError> {
  use domain_types::error::ApiError;
  use sync_utils::child_process::{ToolDir, ToolLookup, find_tool, windowless_command};
  use tracing::{info, warn};

  // an app started from the desktop may have a short PATH
  const SYSTEM_DIRS: &[ToolDir] = &[ToolDir::Absolute("/usr/bin"), ToolDir::Absolute("/usr/sbin"), ToolDir::Absolute("/bin")];
  let find = |name: &'static str| {
    find_tool(&ToolLookup {
      name,
      before_path: &[],
      after_path: SYSTEM_DIRS,
      login_shell: false,
    })
  };

  if !is_rpm(bytes) {
    return Err(ApiError::internal("The downloaded update is not an RPM package"));
  }
  let Some(pkexec) = find("pkexec") else {
    return Err(ApiError::internal(format!(
      "pkexec is not installed, so the update cannot ask for root. Update with: {MANUAL_UPDATE}"
    )));
  };
  // dropped, and so removed, after the install
  let dir = tempfile::Builder::new()
    .prefix("branch-deck-update")
    .tempdir()
    .map_err(|e| ApiError::internal(format!("Cannot create a temporary directory for the update: {e}")))?;
  let package = dir.path().join("package.rpm");
  std::fs::write(&package, bytes).map_err(|e| ApiError::internal(format!("Cannot write the update to {}: {e}", package.display())))?;
  let Some(install) = rpm_install_command(find, &package) else {
    return Err(ApiError::internal(format!("Neither dnf, zypper nor rpm is installed. Update with: {MANUAL_UPDATE}")));
  };

  info!(program = %install.program.display(), args = ?install.args, "installing the update through pkexec");
  let output = windowless_command(&pkexec)
    .arg(&install.program)
    .args(&install.args)
    .output()
    .map_err(|e| ApiError::internal(format!("Cannot run {}: {e}", pkexec.display())))?;
  let code = output.status.code();
  // a reinstall or a downgrade exits 0 too: the output tells them apart
  info!(
    ?code,
    stdout = %String::from_utf8_lossy(&output.stdout),
    stderr = %String::from_utf8_lossy(&output.stderr),
    "{} exited",
    install.manager.name()
  );
  if install.manager == RpmManager::Zypper && code == Some(107) {
    warn!("zypper installed the update, but a script of the package failed");
  }
  rpm_install_outcome(install.manager, code, &last_line(&output.stderr)).map_err(ApiError::internal)
}
