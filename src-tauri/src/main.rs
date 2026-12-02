// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::ffi::{OsStr, OsString};
use std::path::Path;

use bd_core::bd_command::CLI_NAME;

/// The argument of the bridge of an IDE: `branch-deck ide`, which the app file of the IDE names
const IDE_ARG: &str = "ide";

fn main() {
  raise_open_files();
  // `branch-deck cli <command>`, or the binary symlinked as `brd`: the agent CLI, without starting Tauri
  let mut args = std::env::args_os();
  let program = args.next();
  if program.as_deref().is_some_and(is_agent_cli) {
    std::process::exit(bd_cli::run(args));
  }
  let mut args = args.peekable();
  if args.peek().is_some_and(|arg| arg == "cli") {
    args.next();
    std::process::exit(bd_cli::run(args));
  }
  // `branch-deck ide`: the bridge of an IDE with Air on the stdin and the stdout, without starting Tauri; `brd mcp` with
  // the arguments after it (`-v`), its alias
  if args.peek().is_some_and(|arg| arg == IDE_ARG) {
    args.next();
    std::process::exit(bd_cli::run(bridge_args(args)));
  }
  force_webkit_shm_frames();
  branch_deck_lib::run();
}

/// On Linux `WebKitGTK` hands its frames over through shared memory: its DMA-BUF frames paint nothing on some drivers
/// (Fedora 45, X11, the proprietary NVIDIA driver, `WebKitGTK` 2.54: the window stayed transparent, and empty with the
/// system title bar). Before any thread, as `set_var` needs, and before GTK: the UI process of `WebKit` reads it at its
/// first view and its web process inherits it. A variable the user set stays as it is (`=0` keeps DMA-BUF frames)
#[cfg(target_os = "linux")]
#[expect(unsafe_code, reason = "`set_var` is unsafe in edition 2024")]
fn force_webkit_shm_frames() {
  // the frames through shared memory, not as DMA-BUF buffers; the DMA-BUF renderer off is a choice of the renderer too
  const WEBKIT_FORCE_SHM: &str = "WEBKIT_DMABUF_RENDERER_FORCE_SHM";
  const WEBKIT_DISABLE_DMABUF: &str = "WEBKIT_DISABLE_DMABUF_RENDERER";
  if forces_shm_frames(std::env::var_os(WEBKIT_FORCE_SHM).as_deref(), std::env::var_os(WEBKIT_DISABLE_DMABUF).as_deref()) {
    // SAFETY: no thread runs yet: the arguments were read, the open-files limit raised, and Tauri starts after this
    unsafe { std::env::set_var(WEBKIT_FORCE_SHM, "1") };
  }
}

/// Elsewhere the webview is not `WebKitGTK`
#[cfg(not(target_os = "linux"))]
const fn force_webkit_shm_frames() {}

/// Whether the app sets `WEBKIT_DMABUF_RENDERER_FORCE_SHM`, from the values of it and of
/// `WEBKIT_DISABLE_DMABUF_RENDERER` in the environment: only where the user chose neither
#[cfg_attr(all(not(target_os = "linux"), not(test)), expect(dead_code, reason = "only WebKitGTK reads the variables"))]
const fn forces_shm_frames(force_shm: Option<&OsStr>, disable_dmabuf: Option<&OsStr>) -> bool {
  force_shm.is_none() && disable_dmabuf.is_none()
}

/// Before any thread and any git: launchd starts the app with 256 open files, and a git of a repository of many packs
/// keeps that many open, so its push has no pipe left for its `pack-objects`. A limit that stays is no reason to stop;
/// no log is set up yet, so its error goes to stderr
#[expect(clippy::print_stderr, reason = "before the log of the app or of brd is set up")]
fn raise_open_files() {
  if let Err(error) = sync_utils::open_files::raise_open_files() {
    eprintln!("cannot raise the open-files limit: {error}");
  }
}

/// The arguments of `brd` that run the bridge with `rest`, the arguments after `ide`
fn bridge_args(rest: impl Iterator<Item = OsString>) -> impl Iterator<Item = OsString> {
  std::iter::once(OsString::from("mcp")).chain(rest)
}

fn is_agent_cli(program: &OsStr) -> bool {
  Path::new(program).file_stem().is_some_and(|name| name == CLI_NAME)
}

#[cfg(test)]
mod tests {
  use super::{bridge_args, forces_shm_frames, is_agent_cli};
  use std::ffi::{OsStr, OsString};

  #[test]
  fn branch_deck_ide_is_brd_mcp_with_the_arguments_after_it() {
    let args: Vec<OsString> = bridge_args([OsString::from("-v")].into_iter()).collect();
    assert_eq!(args, [OsString::from("mcp"), OsString::from("-v")]);
  }

  #[test]
  fn only_the_brd_executable_name_starts_the_cli() {
    assert!(is_agent_cli(OsStr::new("brd")));
    assert!(is_agent_cli(OsStr::new("brd.exe")));
    assert!(!is_agent_cli(OsStr::new("bd")));
    assert!(!is_agent_cli(OsStr::new("branch-deck")));
  }

  #[test]
  fn webkit_draws_through_shared_memory_unless_the_user_chose_a_renderer() {
    assert!(forces_shm_frames(None, None));
    assert!(!forces_shm_frames(Some(OsStr::new("0")), None));
    assert!(!forces_shm_frames(Some(OsStr::new("1")), None));
    assert!(!forces_shm_frames(None, Some(OsStr::new("1"))));
    assert!(!forces_shm_frames(None, Some(OsStr::new("0"))));
  }
}
