//! The process test of `brd sweep-trash` (openspec/specs/cli/lease/spec.md, "Clean rules: A return leaves its trash to a
//! sweeper"): the binary that a return starts, on a trash with the directories of a gone run, of a run that left its
//! trash and of a run that lives
#![expect(clippy::tests_outside_test_module, reason = "a Cargo integration test has no #[cfg(test)] module")]

use pretty_assertions::assert_eq;
use std::process::{Command, Stdio};

/// The binary under test: nextest's of the run, which it remaps for a build run elsewhere, else cargo's of the build
static BRD: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| std::env::var("NEXTEST_BIN_EXE_brd").unwrap_or_else(|_| env!("CARGO_BIN_EXE_brd").to_owned()));

/// `brd sweep-trash <root> --min-free <bytes>` deletes the trash of the gone run and the left trash, keeps the trash of the run that lives,
/// prints nothing and exits with 0
#[test]
fn the_sweeper_deletes_the_gone_and_the_left_trash_and_exits() {
  let dir = tempfile::tempdir().expect("a temporary directory");
  let root = dir.path().join("trash");
  let pid = std::process::id();
  let started = sync_utils::process_scan::process_started(pid).unwrap_or(0);
  let live = format!("{pid}-{started}-live");
  // no process has the pid 0 with the start time 1
  for run in ["0-1-gone", "left-0-1-stopped", live.as_str()] {
    std::fs::create_dir_all(root.join(run).join("0")).expect("a trash directory");
    std::fs::write(root.join(run).join("0/trace.zip"), "trace").expect("a file in the trash");
  }

  let output = Command::new(&*BRD)
    .arg("sweep-trash")
    .arg(&root)
    // a minimum that every volume has: the throttle stays
    .args(["--min-free", "1"])
    .stdin(Stdio::null())
    .output()
    .expect("brd sweep-trash runs");

  assert_eq!(
    (output.status.code(), output.stdout.as_slice()),
    (Some(0), &b""[..]),
    "{}",
    String::from_utf8_lossy(&output.stderr)
  );
  let names: Vec<String> = std::fs::read_dir(&root)
    .expect("the trash stays")
    .flatten()
    .map(|entry| entry.file_name().to_string_lossy().into_owned())
    .collect();
  assert_eq!(names, vec![live]);
}
