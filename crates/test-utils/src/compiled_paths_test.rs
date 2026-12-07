use crate::git_command_test::collect_rust_files;
use std::fs;

/// A path that the compiler wrote into a binary: the checkout and the target directory of its build
/// (docs/contributing/rust-tests.md, "Paths of the checkout")
const COMPILED: [&str; 3] = [
  concat!("env!(", "\"CARGO_MANIFEST_DIR\")"),
  concat!("env!(", "\"CARGO_BIN_EXE_"),
  concat!("env!(", "\"CARGO\")"),
];

/// Code reads the paths of the checkout and its binaries from the environment of the run, the compiled ones only as
/// the fallback of a run without them: a test binary built in one checkout and run in another by nextest
/// (`--workspace-remap`, `--target-dir-remap`) would read the files of the build, or none. A compiled path stays where
/// the compiler reads it, in a `build.rs` and in `include_str!`/`include_bytes!`
#[test]
fn code_reads_the_paths_of_the_checkout_from_the_run() {
  let manifest = std::path::PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap_or_else(|| env!("CARGO_MANIFEST_DIR").into()));
  let root = manifest.parent().unwrap().parent().unwrap();
  let mut files = Vec::new();
  for dir in ["crates", "src-tauri"] {
    collect_rust_files(&root.join(dir), &mut files);
  }
  let mut offenders = Vec::new();
  for path in files.iter().filter(|path| !path.ends_with("build.rs")) {
    for (number, line) in fs::read_to_string(path).unwrap().lines().enumerate() {
      let compiled_now = COMPILED.iter().any(|compiled| {
        line.match_indices(compiled).any(|(at, _)| {
          let before = line[..at].trim_end();
          // the fallback of a run without the variable (`|| env!(…)`, `|_| env!(…)`), a file the compiler includes
          !(before.ends_with("||") || before.ends_with("|_|") || before.contains("include_str!(") || before.contains("include_bytes!("))
        })
      });
      if compiled_now {
        offenders.push(format!("{}:{}: {}", path.strip_prefix(root).unwrap().display(), number + 1, line.trim()));
      }
    }
  }
  assert!(
    offenders.is_empty(),
    "read CARGO_MANIFEST_DIR, NEXTEST_BIN_EXE_<name> or CARGO of the run first, the compiled path only as the fallback \
     (`std::env::var_os(\"CARGO_MANIFEST_DIR\").unwrap_or_else(|| env!(\"CARGO_MANIFEST_DIR\").into())`):\n{}",
    offenders.join("\n")
  );
}
