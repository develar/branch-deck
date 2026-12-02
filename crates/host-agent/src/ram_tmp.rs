//! The RAM disk of a host for the temporary files of its runs (openspec/specs/cli/host/spec.md, "serve:
//! branchdeck.hostRamDisk gives each run a TMPDIR in memory"). With `branchdeck.hostRamDisk` (`4G`) in the git config of
//! the host, the first run that finds no disk makes one APFS volume in memory at `Home::ram_tmp_dir`, under the flock of
//! `Home::ram_tmp_lock_file`, so two runs never make two: `hdiutil attach -nomount ram://<sectors>`, an APFS container
//! and a volume on it, and `mount_apfs -o nobrowse,noowners`, which keeps Spotlight off it and gives its files to the
//! user (the root of a new volume is root's otherwise). Each run gets a `TMPDIR` of its own there, which the end of the
//! run removes, and the hourly cleanup removes the one of a run that lost its supervisor. A test of git writes and
//! removes thousands of small files in `TMPDIR`: a whole run of the tests of Branch Deck took 10 % less on the Studio
//! (docs/contributing/rust-tests.md, "Numbers").
//!
//! A disk that cannot be made, or that has less than `MIN_FREE` free, leaves `TMPDIR` as it was, and the line of the run
//! says why. A new size applies to a disk made after it: after a restart of the Mac, or a detach of the device that
//! `Home::ram_tmp_device_file` names. Only on macOS: elsewhere the setting changes nothing, and the line of the run says
//! so

use crate::files::{private_dir, remove_entry};
use crate::home::Home;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use sync_utils::size::format_size;

/// The free bytes below which a run keeps its `TMPDIR`; a quarter of a smaller disk
const MIN_FREE: u64 = 512 << 20;

/// The `TMPDIR` of the run `run` on the RAM disk of the host and the line that says so, or the line of why the run
/// keeps its `TMPDIR`; `None` when `setting` (`branchdeck.hostRamDisk` as written) is unset or 0
pub(crate) fn for_run(home: &Home, setting: Option<&str>, run: &str) -> Option<Result<(PathBuf, String), String>> {
  let setting = setting?.trim();
  let bytes = match sync_utils::size::parse_size(setting) {
    Ok(0) => return None,
    Ok(bytes) => bytes,
    Err(why) => return Some(Err(kept(setting, &why))),
  };
  let dir = if is_run_name(run) {
    platform::mounted(home, bytes).and_then(|mount| run_dir(&mount, run))
  } else {
    Err(format!("the run {run:?} has no name for a directory"))
  };
  Some(dir.map_err(|why| kept(setting, &why)))
}

/// The line of a run that keeps its `TMPDIR`
fn kept(setting: &str, why: &str) -> String {
  format!("branchdeck.hostRamDisk {setting}: {why}; TMPDIR stays as it was")
}

/// Whether `run` is one entry of a directory, never the directory itself or its parent
fn is_run_name(run: &str) -> bool {
  !run.is_empty() && !run.starts_with('.') && !run.contains('/')
}

/// The directory of the run `run` on the disk at `mount`, made with the mode 0700, and its line; the reason when the
/// disk has too little free space
fn run_dir(mount: &Path, run: &str) -> Result<(PathBuf, String), String> {
  let space = lease_pool::free_space::volume_space(mount).ok_or_else(|| format!("cannot read the free space of {}", mount.display()))?;
  let (free, total) = (format_size(space.available), format_size(space.total));
  if space.available < MIN_FREE.min(space.total / 4) {
    return Err(format!("the RAM disk at {} has {free} free of {total}", mount.display()));
  }
  let dir = mount.join(run);
  private_dir(&dir).map_err(|error| format!("cannot make {}: {error}", dir.display()))?;
  let line = format!("TMPDIR on the RAM disk of the host: {} ({free} free of {total})", dir.display());
  Ok((dir, line))
}

/// Removes the `TMPDIR` of the run `run` on the RAM disk after the end of the run. A missing one is no failure
pub(crate) fn remove_run(home: &Home, run: &str) -> io::Result<()> {
  if !is_run_name(run) {
    return Ok(());
  }
  remove_entry(&home.ram_tmp_dir().join(run))
}

/// Removes the `TMPDIR` of each run on the RAM disk that `live` does not name, such as one of a run that lost its
/// supervisor. Answers a line for each removal and each failure
pub(crate) fn sweep(home: &Home, live: &dyn Fn(&str) -> bool) -> Vec<String> {
  let Ok(entries) = fs::read_dir(home.ram_tmp_dir()) else {
    return Vec::new();
  };
  entries
    .filter_map(Result::ok)
    .filter_map(|entry| {
      let name = entry.file_name().to_str().map(str::to_owned)?;
      // the entries of the volume itself, such as `.fseventsd`
      if !is_run_name(&name) || live(&name) {
        return None;
      }
      let path = entry.path();
      Some(match remove_entry(&path) {
        Ok(()) => format!("removed {}, the TMPDIR of a run that ended", path.display()),
        Err(error) => format!("cannot remove {}, the TMPDIR of a run that ended: {error}", path.display()),
      })
    })
    .collect()
}

#[cfg(target_os = "macos")]
mod platform {
  use crate::child;
  use crate::files::{open_private, private_dir, try_flock, write_private};
  use crate::home::Home;
  use std::ffi::OsStr;
  use std::fs;
  use std::os::unix::fs::MetadataExt;
  use std::path::{Path, PathBuf};
  use std::thread;
  use std::time::{Duration, Instant};

  const HDIUTIL: &str = "/usr/bin/hdiutil";
  const DISKUTIL: &str = "/usr/sbin/diskutil";
  const MOUNT_APFS: &str = "/sbin/mount_apfs";

  /// The name of the volume, as `diskutil list` shows it
  const VOLUME: &str = "brd-host-tmp";

  /// How long one call of `hdiutil`, `diskutil` or `mount_apfs` may take
  const STEP: Duration = Duration::from_mins(1);

  /// How long a run waits for another that makes the disk
  const LOCK_WAIT: Duration = Duration::from_mins(2);

  /// How often a run looks at the flock of the make again
  const LOCK_POLL: Duration = Duration::from_millis(100);

  /// The mount point of the RAM disk, after its make when no disk is mounted there
  pub(super) fn mounted(home: &Home, bytes: u64) -> Result<PathBuf, String> {
    let mount = home.ram_tmp_dir();
    if is_mounted(&mount) {
      return Ok(mount);
    }
    let cache = home.cache_dir();
    private_dir(&cache).map_err(|error| format!("cannot make {}: {error}", cache.display()))?;
    let lock_file = home.ram_tmp_lock_file();
    let lock = open_private(&lock_file).map_err(|error| format!("cannot open {}: {error}", lock_file.display()))?;
    let deadline = Instant::now() + LOCK_WAIT;
    while !try_flock(&lock).map_err(|error| format!("cannot lock {}: {error}", lock_file.display()))? {
      if Instant::now() >= deadline {
        return Err(format!("another run held {} for {} s", lock_file.display(), LOCK_WAIT.as_secs()));
      }
      thread::sleep(LOCK_POLL);
    }
    // the run that held the flock may have made it
    if is_mounted(&mount) {
      return Ok(mount);
    }
    private_dir(&mount).map_err(|error| format!("cannot make {}: {error}", mount.display()))?;
    make(home, &mount, bytes)?;
    Ok(mount)
  }

  /// Whether a volume is mounted at `mount`: its device is not the one of its parent
  fn is_mounted(mount: &Path) -> bool {
    match (fs::metadata(mount), mount.parent().map(fs::metadata)) {
      (Ok(own), Some(Ok(parent))) => own.dev() != parent.dev(),
      _ => false,
    }
  }

  /// Makes a disk of `bytes` in memory, an APFS volume on it, and mounts it at `mount`; detaches the device again when
  /// a later step fails, so no memory stays taken
  fn make(home: &Home, mount: &Path, bytes: u64) -> Result<(), String> {
    let image = format!("ram://{}", bytes.div_ceil(512));
    let attached = call(HDIUTIL, &["attach".as_ref(), "-nomount".as_ref(), image.as_ref()])?;
    let device = attached
      .split_whitespace()
      .next()
      .filter(|device| device.starts_with("/dev/disk"))
      .ok_or_else(|| format!("`hdiutil attach` named no device: {}", attached.trim()))?
      .to_owned();
    if let Err(why) = volume(&device, mount) {
      let _ = call(HDIUTIL, &["detach".as_ref(), "-force".as_ref(), device.as_ref()]);
      return Err(why);
    }
    let file = home.ram_tmp_device_file();
    write_private(&file, format!("{device}\n").as_bytes()).map_err(|error| format!("cannot write {}: {error}", file.display()))
  }

  /// The APFS container on `device`, its volume and the mount of it at `mount`
  fn volume(device: &str, mount: &Path) -> Result<(), String> {
    let container = apfs_disk(&call(DISKUTIL, &["apfs".as_ref(), "createContainer".as_ref(), device.as_ref()])?)?;
    let volume = apfs_disk(&call(
      DISKUTIL,
      &[
        "apfs".as_ref(),
        "addVolume".as_ref(),
        container.as_ref(),
        "APFS".as_ref(),
        VOLUME.as_ref(),
        "-nomount".as_ref(),
      ],
    )?)?;
    let volume = format!("/dev/{volume}");
    call(MOUNT_APFS, &["-o".as_ref(), "nobrowse,noowners".as_ref(), volume.as_ref(), mount.as_os_str()]).map(drop)
  }

  /// The disk of the last `Disk from APFS operation: disk9s1` line of the output of `diskutil apfs`
  pub(super) fn apfs_disk(output: &str) -> Result<String, String> {
    output
      .lines()
      .rev()
      .filter_map(|line| line.trim().strip_prefix("Disk from APFS operation:"))
      .map(str::trim)
      .find(|disk| !disk.is_empty())
      .map(str::to_owned)
      .ok_or_else(|| format!("`diskutil apfs` named no disk: {}", output.trim()))
  }

  /// The stdout of `<program> <args>`, or why it failed
  fn call(program: &str, args: &[&OsStr]) -> Result<String, String> {
    let output = child::run(Path::new(program), args, STEP)?;
    if output.status.success() {
      return Ok(output.stdout);
    }
    let shown: Vec<_> = args.iter().map(|arg| arg.to_string_lossy()).collect();
    Err(format!("`{program} {}` exited with {}: {}", shown.join(" "), output.status, output.diagnostic()))
  }

  /// Detaches the RAM disk of `home`, which frees its memory, and forgets its device
  #[cfg(test)]
  pub(super) fn detach(home: &Home) -> Result<(), String> {
    let file = home.ram_tmp_device_file();
    let device = fs::read_to_string(&file).map_err(|error| format!("cannot read {}: {error}", file.display()))?;
    call(HDIUTIL, &["detach".as_ref(), "-force".as_ref(), device.trim().as_ref()])?;
    sync_utils::fs_retry::remove_file(&file).map_err(|error| format!("cannot remove {}: {error}", file.display()))
  }
}

#[cfg(not(target_os = "macos"))]
mod platform {
  use crate::home::Home;
  use std::path::PathBuf;

  pub(super) fn mounted(_home: &Home, _bytes: u64) -> Result<PathBuf, String> {
    Err("a RAM disk of the runs is macOS only".to_owned())
  }
}

#[cfg(test)]
#[path = "ram_tmp_test.rs"]
mod ram_tmp_test;
