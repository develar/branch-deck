//! The host profile loaded by the agent on each `Request::Hello`: auto-detected hardware facts (`cores`, `memory_mib`)
//! combined with optional operator metadata from `~/.config/brd-host/agent/profile.toml`.
//!
//! A missing or invalid `profile.toml` never fails `Hello`: an invalid or unreadable file logs a warning and falls back
//! to hardware facts only.

use crate::home::Home;
use crate::log::log;
use crate::sys::total_memory_mib;
use host_link::profile::HostProfile;
use std::io;

/// Loads the host profile from auto-detected hardware facts and `~/.config/brd-host/agent/profile.toml`
pub(crate) fn load(home: &Home) -> HostProfile {
  let cores = std::thread::available_parallelism().ok().and_then(|count| u32::try_from(count.get()).ok());
  let memory_mib = total_memory_mib();
  let path = home.profile_file();
  let text = match std::fs::read_to_string(&path) {
    Ok(text) => text,
    Err(error) if error.kind() == io::ErrorKind::NotFound => return HostProfile::hardware_only(cores, memory_mib),
    Err(error) => {
      log(&format!("cannot read host profile {}: {error}", path.display()));
      return HostProfile::hardware_only(cores, memory_mib);
    }
  };
  match HostProfile::from_toml(&text, cores, memory_mib) {
    Ok(profile) => profile,
    Err(error) => {
      log(&format!("ignoring invalid host profile {}: {error}", path.display()));
      HostProfile::hardware_only(cores, memory_mib)
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::sys::parse_proc_meminfo_mib;
  use pretty_assertions::assert_eq;

  #[test]
  fn loads_hardware_facts_without_profile_file_and_gracefully_degrades_on_corrupt_file() {
    let dir = tempfile::tempdir().unwrap();
    let home = Home::new(dir.path().to_path_buf());

    let missing = load(&home);
    assert!(missing.cores.is_some_and(|cores| cores >= 1), "{missing:?}");
    if cfg!(any(target_os = "macos", target_os = "linux")) {
      assert!(missing.memory_mib.is_some_and(|mib| mib >= 128), "{missing:?}");
    }
    assert_eq!((missing.summary, missing.capabilities, missing.notes), (None, Vec::new(), None));

    std::fs::create_dir_all(home.identity_dir()).unwrap();
    std::fs::write(
      home.profile_file(),
      "summary = \"Test Host\"\ncapabilities = [\"Fast-Net\", \"windows-vm\"]\nnotes = \"Line 1\"\n",
    )
    .unwrap();
    let valid = load(&home);
    assert_eq!(valid.summary.as_deref(), Some("Test Host"));
    assert_eq!(valid.capabilities, vec!["fast-net", "windows-vm"]);
    assert_eq!(valid.notes.as_deref(), Some("Line 1"));
    assert_eq!(valid.cores, missing.cores);
    assert_eq!(valid.memory_mib, missing.memory_mib);

    std::fs::write(home.profile_file(), "not valid toml = = =\n").unwrap();
    let corrupt = load(&home);
    assert_eq!(corrupt.cores, missing.cores);
    assert_eq!(corrupt.memory_mib, missing.memory_mib);
    assert_eq!((corrupt.summary, corrupt.capabilities, corrupt.notes), (None, Vec::new(), None));
  }

  #[test]
  fn proc_meminfo_parser_extracts_memtotal_in_mib() {
    let sample = "MemTotal:       773120000 kB\nMemFree:        123456 kB\n";
    assert_eq!(parse_proc_meminfo_mib(sample, "MemTotal:"), Some(755_000));
    assert_eq!(parse_proc_meminfo_mib("MemFree: 1024 kB\n", "MemTotal:"), None);
    assert_eq!(parse_proc_meminfo_mib("MemTotal: 0 kB\n", "MemTotal:"), None);
  }
}
