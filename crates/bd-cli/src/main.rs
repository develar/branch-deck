//! `bd` as a console binary of its own, for Windows: the app binary is a GUI-subsystem program there, without a console
//! for the JSON output. macOS and Linux run the CLI from the app binary (`branch-deck cli`, or symlinked as `bd`).

fn main() {
  raise_open_files();
  std::process::exit(bd_cli::run(std::env::args_os().skip(1)));
}

/// As the app binary raises it (`src-tauri/src/main.rs`), for a `brd` built on its own: Windows has no such limit
#[expect(clippy::print_stderr, reason = "before the log of brd is set up")]
fn raise_open_files() {
  if let Err(error) = sync_utils::open_files::raise_open_files() {
    eprintln!("cannot raise the open-files limit: {error}");
  }
}
