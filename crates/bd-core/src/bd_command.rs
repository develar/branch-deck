//! How to run the brd of this binary: the command the outputs, the help texts and the skills name (`BdCommand`), and a
//! word quoted for the user's shell. `brd install` writes the symlink these read

use crate::context::Environment;
use crate::error::CliError;
use domain_types::error::{AGENT_CLI_NAME, ErrorCode};
use std::path::{Path, PathBuf};
use sync_utils::paths::display_path;

/// The agent CLI executable name and its Windows console executable name
pub const CLI_NAME: &str = AGENT_CLI_NAME;
pub const CLI_EXE: &str = "brd.exe";

/// Where the `brd` symlink goes, under the home directory
#[cfg(unix)]
pub const LINK_DIR: &str = ".local/bin";

/// How to run the `brd` of this binary, without writing anything: the `brd` symlink in `~/.local/bin` when it points at
/// this binary, else the binary itself, with the `cli` subcommand on macOS and Linux, where the bare app binary starts
/// the app (on Windows `brd.exe` next to the app, the console binary)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BdCommand {
  pub program: PathBuf,
  /// `cli` when `program` is the app binary
  pub subcommand: Option<&'static str>,
}

impl BdCommand {
  /// `program [cli]` with the path as it is
  pub fn display(&self) -> String {
    let program = display(&self.program);
    match self.subcommand {
      Some(subcommand) => format!("{program} {subcommand}"),
      None => program,
    }
  }

  /// The command for the user's shell, run as written: on macOS and Linux a POSIX shell, the path single-quoted when it
  /// needs it; on Windows PowerShell, `& '<path>'` (a quoted path needs the call operator there)
  pub fn for_shell(&self) -> String {
    let program = shell_word(&display(&self.program));
    let program = if cfg!(windows) { format!("& {program}") } else { program };
    match self.subcommand {
      Some(subcommand) => format!("{program} {subcommand}"),
      None => program,
    }
  }

  /// `for_shell` with `-C <repository>` and `flags`, the repository quoted the same way (`in_worktree`)
  pub fn for_shell_in(&self, repository: &str, flags: &GlobalFlags) -> String {
    in_worktree(&self.for_shell(), repository, flags)
  }
}

/// The global options of the command line that change what a command acts on, which every command brd names for a
/// worktree carries (`in_worktree`), so that the command, run as written, acts on what the one that named it did:
/// `--prefix`, the branches it acts on. The others do not: `-C` is the worktree each command names itself, `--full-ids`
/// and `--no-cache` change only how it prints and reads, `-v` its log. A command of the lease pool that acts on no branch
/// (`lease get`, `return`, `notes`) takes none
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GlobalFlags {
  /// `--prefix` as the command line gave it
  pub prefix: Option<String>,
}

impl GlobalFlags {
  /// The flags of a command line whose `--prefix` is `prefix`
  #[must_use]
  pub fn of(prefix: Option<&str>) -> Self {
    Self {
      prefix: prefix.map(str::to_owned),
    }
  }
}

/// The flags as the command line takes them, each word quoted for the shell and after a space; nothing without one
impl std::fmt::Display for GlobalFlags {
  fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    match &self.prefix {
      Some(prefix) => write!(f, " --prefix {}", shell_word(prefix)),
      None => Ok(()),
    }
  }
}

/// `<program> -C <dir>` and `flags`, the dir quoted for the shell: the one place a command that brd names for a worktree
/// gets its `-C` and the global options of the command line that named it (`GlobalFlags`). `RepoContext::bd` is this for
/// the context's repository, so a command there is `context.bd` and its arguments, never a second `-C`; a command of
/// another worktree (a lease, the home checkout) is `RepoContext::bd_in`, or `in_worktree(CLI_NAME, dir, flags)` where
/// no context is
pub fn in_worktree(program: &str, dir: &str, flags: &GlobalFlags) -> String {
  format!("{program} -C {}{flags}", shell_word(dir))
}

/// A word for the user's shell: as it is when plain, else single-quoted, where nothing expands: for a POSIX shell a
/// quote is `'\''`, for PowerShell `''`
pub fn shell_word(word: &str) -> String {
  let plain = !word.is_empty() && word.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/' | ':' | '@' | '+'));
  if plain {
    word.to_string()
  } else if cfg!(windows) {
    format!("'{}'", word.replace('\'', "''"))
  } else {
    format!("'{}'", word.replace('\'', r"'\''"))
  }
}

/// The brd of this binary, see `BdCommand`
pub fn bd_command(environment: &Environment) -> Result<BdCommand, CliError> {
  let target = app_binary(environment)?;
  #[cfg(unix)]
  if let Some(home) = &environment.home {
    let link = home.join(LINK_DIR).join(CLI_NAME);
    if links_to(&link, &target) {
      return Ok(BdCommand { program: link, subcommand: None });
    }
  }
  let subcommand = cli_subcommand(&target);
  Ok(BdCommand { program: target, subcommand })
}

/// `cli` when `target`, the binary of `app_binary`, is the app binary, which needs it to run the CLI; `None` for a binary
/// named `brd` (a cargo build, `brd.exe` on Windows) or `brd-<version>` (one that `~/.local/bin/brd` links to), which is
/// the CLI itself: with a `cli` before it, it refuses the command
pub fn cli_subcommand(target: &Path) -> Option<&'static str> {
  let stem = target.file_stem().unwrap_or_default().to_string_lossy();
  let is_cli = stem.strip_prefix(CLI_NAME).is_some_and(|version| version.is_empty() || version.starts_with('-'));
  (!cfg!(windows) && !is_cli).then_some("cli")
}

/// The command `brd help skill` names, quoted for a shell: `bd_command`, or `brd` when the binary is unknown
pub fn skill_command(environment: &Environment) -> String {
  bd_command(environment).map_or_else(|_| CLI_NAME.to_string(), |command| command.for_shell())
}

/// `path` without the `\\?\` prefix that `canonicalize` gives on Windows, when it is shorter than 260 characters: every
/// command brd prints names the program, and many tools refuse the verbatim form
pub fn without_verbatim(path: &Path) -> PathBuf {
  PathBuf::from(display_path(path))
}

/// The binary the command runs: on macOS and Linux the app binary (a `brd` symlink resolves to it), on Windows `brd.exe`
/// next to the app, the console binary
pub fn app_binary(environment: &Environment) -> Result<PathBuf, CliError> {
  let executable = running_binary(environment)?;
  if cfg!(windows) {
    let cli = executable.with_file_name(CLI_EXE);
    if !cli.is_file() {
      return Err(CliError::new(ErrorCode::InstallRefused, format!("No {CLI_EXE} next to {}", executable.display())));
    }
    return Ok(cli);
  }
  Ok(executable)
}

/// The binary of this process as the file system resolves it, the `.AppImage` file when the app runs from one
///
/// # Errors
/// The binary cannot be told or resolved
pub fn running_binary(environment: &Environment) -> Result<PathBuf, CliError> {
  let executable = environment
    .executable
    .as_deref()
    .ok_or_else(|| CliError::new(ErrorCode::InstallRefused, "Can't tell where the brd binary is"))?;
  let executable = without_verbatim(&std::fs::canonicalize(executable).map_err(|e| io_error(executable, &e))?);
  // an `APPIMAGE` that is gone is not the app's
  let appimage = environment
    .appimage
    .as_deref()
    .and_then(|path| std::fs::canonicalize(path).ok())
    .map(|path| without_verbatim(&path));
  Ok(app_binary_path(&executable, appimage.as_deref()))
}

/// The app binary of the running `executable`: the `.AppImage` file when the app runs from one (`appimage`, the `APPIMAGE`
/// variable), not the binary in its mount under `/tmp/.mount_*`, which goes when the app quits
pub fn app_binary_path(executable: &Path, appimage: Option<&Path>) -> PathBuf {
  appimage.unwrap_or(executable).to_path_buf()
}

/// Whether `link` is a symlink that resolves to `target`
#[cfg(unix)]
pub fn links_to(link: &Path, target: &Path) -> bool {
  std::fs::symlink_metadata(link).is_ok_and(|metadata| metadata.file_type().is_symlink()) && std::fs::canonicalize(link).is_ok_and(|resolved| resolved == target)
}

pub fn display(path: &Path) -> String {
  path.to_string_lossy().into_owned()
}

pub fn io_error(path: &Path, error: &std::io::Error) -> CliError {
  CliError::new(ErrorCode::InstallRefused, format!("{}: {error}", path.display()))
}
