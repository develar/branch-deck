use std::path::Path;

use crate::static_files::workspace_root_of;

/// A directory with a `Cargo.toml` of a workspace, and `crates/a` in it
fn workspace(dir: &Path) -> std::path::PathBuf {
  std::fs::create_dir_all(dir.join("crates/a")).unwrap();
  std::fs::write(dir.join("Cargo.toml"), "[workspace]\nmembers = [\"crates/*\"]\n").unwrap();
  std::fs::write(dir.join("crates/a/Cargo.toml"), "[package]\nname = \"a\"\n").unwrap();
  dir.to_path_buf()
}

/// The server of a checkout names the checkout of its executable, the package directory of a run beside it no other
#[test]
fn the_checkout_is_the_one_above_the_executable() {
  let dir = tempfile::tempdir().unwrap();
  let built = workspace(&dir.path().join("built"));
  let other = workspace(&dir.path().join("other"));
  let executable = built.join("target/debug/test-server");
  assert_eq!(workspace_root_of(&executable, Some(&other.join("crates/a"))), Some(built));
}

/// A test binary that nextest runs in another checkout than its build (`--target-dir-remap`, a prebuilt run on a host)
/// lies outside every checkout: its checkout is the one above `CARGO_MANIFEST_DIR` of the run, none without it
#[test]
fn an_executable_outside_every_checkout_is_of_the_checkout_of_the_run() {
  let dir = tempfile::tempdir().unwrap();
  let checkout = workspace(&dir.path().join("checkout"));
  let executable = dir.path().join("artifacts/target/debug/deps/backend_host-0123");
  assert_eq!(workspace_root_of(&executable, Some(&checkout.join("crates/a"))), Some(checkout));
  assert_eq!(workspace_root_of(&executable, None), None);
}
