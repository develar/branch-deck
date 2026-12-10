use pretty_assertions::assert_eq;

use super::*;

/// A host without `branchdeck.hostRamDisk`, or with 0, gives a run no `TMPDIR`; a size that does not parse keeps the
/// `TMPDIR` of the run, and its line says why
#[test]
fn a_host_without_the_setting_gives_no_tmpdir_and_a_bad_size_says_why() {
  let dir = tempfile::tempdir().expect("a temporary directory");
  let home = Home::new(dir.path().to_path_buf());
  assert_eq!(for_run(&home, None, "1-2"), None);
  assert_eq!(for_run(&home, Some("0"), "1-2"), None);
  let line = for_run(&home, Some("4X"), "1-2").expect("a line").expect_err("no TMPDIR");
  assert!(line.starts_with("branchdeck.hostRamDisk 4X: the size \"4X\" has no unit"), "{line}");
  assert!(line.ends_with("; TMPDIR stays as it was"), "{line}");
  assert!(!home.ram_tmp_dir().exists(), "no disk without a size");
}

/// Each run gets a `TMPDIR` of its own on one RAM disk, which the end of the run removes, and the cleanup removes the
/// one of a run that ended without it; on a system but macOS the line of the run says that the setting changes nothing
#[test]
fn a_run_gets_a_tmpdir_of_its_own_on_one_ram_disk_and_its_end_removes_it() {
  let dir = tempfile::tempdir().expect("a temporary directory");
  let home = Home::new(dir.path().to_path_buf());
  #[cfg(target_os = "macos")]
  {
    use std::os::unix::fs::MetadataExt;
    /// Detaches the disk of the test before its home goes, whatever the outcome
    struct Detach<'a>(&'a Home);
    impl Drop for Detach<'_> {
      fn drop(&mut self) {
        if let Err(why) = platform::detach(self.0)
          && !std::thread::panicking()
        {
          panic!("cannot detach the RAM disk of the test: {why}");
        }
      }
    }

    let (first, line) = for_run(&home, Some("64M"), "1-a").expect("a TMPDIR").expect("on the RAM disk");
    let _detach = Detach(&home);
    let mount = home.ram_tmp_dir();
    assert_eq!(first, mount.join("1-a"));
    assert!(line.starts_with(&format!("TMPDIR on the RAM disk of the host: {} (", first.display())), "{line}");
    let device = |path: &Path| fs::metadata(path).expect("its metadata").dev();
    assert_ne!(device(&first), device(&home.cache_dir()), "a volume of its own");
    let (second, _) = for_run(&home, Some("64M"), "1-b").expect("a TMPDIR").expect("on the RAM disk");
    assert_eq!(device(&second), device(&first), "one disk for both runs");
    assert!(home.ram_tmp_device_file().is_file(), "the device of the disk is kept for its detach");

    fs::write(first.join("file"), "x").expect("a file of the run");
    remove_run(&home, "1-a").expect("the end of the run");
    assert!(!first.exists(), "the end of a run removes its TMPDIR");
    remove_run(&home, "").expect("no run");
    assert!(mount.is_dir(), "a run without a name removes nothing");

    private_dir(&mount.join("1-c")).expect("the TMPDIR of a run that lost its supervisor");
    let lines = sweep(&home, &|run| run == "1-b");
    assert_eq!(lines, [format!("removed {}, the TMPDIR of a run that ended", mount.join("1-c").display())]);
    assert!(second.is_dir(), "the TMPDIR of a live run stays");
  }
  #[cfg(not(target_os = "macos"))]
  {
    let line = for_run(&home, Some("64M"), "1-a").expect("a line").expect_err("no TMPDIR");
    assert_eq!(line, "branchdeck.hostRamDisk 64M: a RAM disk of the runs is macOS only; TMPDIR stays as it was");
    assert_eq!(sweep(&home, &|_| false), Vec::<String>::new());
  }
}
