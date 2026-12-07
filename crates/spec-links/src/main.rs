//! `spec-links`: the check of the links of the specs and the design docs to the code of this repository
//! (`pnpm lint:specs`, the crate's `lib.rs`), run from anywhere in the repository; exit 1 with each problem on a line.
//! `spec-links affected` reads changed paths from stdin, one per line from the root, and prints the E2E spec files they
//! reach as JSON (`spec_links::affected`, `pnpm e2e:affected`).

use std::io::{Read, Write};
use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
  let root = std::path::PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap_or_else(|| env!("CARGO_MANIFEST_DIR").into())).join("../..");
  if std::env::args().nth(1).as_deref() == Some("affected") {
    return affected(&root);
  }
  let problems = spec_links::check_all(&root);
  if problems.is_empty() {
    return ExitCode::SUCCESS;
  }
  let mut stderr = std::io::stderr().lock();
  for problem in &problems {
    let _ = writeln!(stderr, "{problem}");
  }
  let _ = writeln!(
    stderr,
    "{} broken link(s) of the specs: a [@test] link names a test that exists, a target a file, a rule its spec, a presenter is a target, a link into a spec its heading, the requirements of a group together, no path of the old layout, openspec validate --strict passes, AGENTS.md within its budget (crates/spec-links)",
    problems.len()
  );
  ExitCode::FAILURE
}

/// `spec-links affected`: the changed paths of stdin, the selection as JSON on stdout
fn affected(root: &Path) -> ExitCode {
  let mut input = String::new();
  if let Err(error) = std::io::stdin().read_to_string(&mut input) {
    let _ = writeln!(std::io::stderr(), "spec-links affected: stdin: {error}");
    return ExitCode::from(2);
  }
  let changed: Vec<String> = input.lines().map(str::trim).filter(|line| !line.is_empty()).map(str::to_string).collect();
  let selection = spec_links::affected::select(root, &changed);
  let _ = writeln!(std::io::stdout().lock(), "{}", selection.to_json());
  ExitCode::SUCCESS
}
