//! `brd install`: lets coding agents find it. It puts a `brd` command into `~/.local/bin` (macOS, Linux: a symlink to the
//! app binary, which runs the CLI under that name) and a skill into the user skill directories of the agents, which says
//! when to use brd and to start with `brd workspace`. A Pi with an agent directory also gets the extension
//! `extensions/branch-deck/` (`pi/index.ts`, openspec/specs/cli/pi-extension/spec.md). The `PermissionRequest` hook of Unattended Mode is in the user
//! settings of Claude Code only while the mode is on (`app_settings::claude_hook`): an install while it is off removes
//! the hook an earlier install wrote, one while it is on writes it anew for this brd, each deciding by the mode under the
//! lock of a switch (`app_settings::unattended::refresh_hook`), and `--uninstall` turns the mode off through the switch
//! of `brd unattended off` (`set_unattended`), which removes it, so no mode stays on without its hook. On
//! macOS and Linux it also links `~/.local/bin/brd-host` to the `brd-host` that the app carries beside its binary: the
//! app bundle (`BranchDeck.app/Contents/MacOS/brd-host`), the deb and rpm packages (`/usr/bin/brd-host`,
//! docs/design/host-runs.md). The app's Help menu runs the same install.
//!
//! Settings → Tools → IntelliJ IDEA writes the app file of an IDE with Air, `~/.air/apps/branch-deck.yaml`
//! (docs/design/ide-embedding.md, `docs/design/ide-embedding/protocol/air-app.schema.json`): the IDE starts this binary
//! as `brd mcp` for each project and shows the page in its tool window; Remove deletes the file (`install_ide_app`).

use crate::agent_help::skill_text;
use crate::unattended::{ORIGIN, hook_command};
use app_settings::claude_hook::{HookTarget, claude_settings_file, has_hook};
use app_settings::file::SETTINGS_FILE_NAME;
use app_settings::service::SettingsService;
use app_settings::unattended::{UnattendedError, denials_file, refresh_hook, set_unattended};
use bd_core::bd_command::{BdCommand, CLI_NAME, app_binary, bd_command, display, io_error, running_binary};
#[cfg(unix)]
use bd_core::bd_command::{LINK_DIR, links_to};
use bd_core::context::{Environment, counted_git};
use bd_core::error::CliError;
use bd_core::output::SchemaVersion;
use domain_types::error::ErrorCode;
use lease_pool::agent_workspace::{AgentDefaults, agent_defaults};
use schemars::JsonSchema;
use serde::Serialize;
use std::path::{Path, PathBuf};
use sync_utils::agent_files::{Bundle, Found, PI_ENTRY};
use sync_utils::agent_skills::{pi_extension_dirs, skill_dirs};
use sync_utils::atomic_file::{AtomicWrite, write_atomically};
use sync_utils::fs_retry;

/// The name of the skill: its directory and its `name`
pub const SKILL_NAME: &str = "branch-deck";
const SKILL_FILE_NAME: &str = "SKILL.md";

/// The Pi extension of this build, in `extensions/<SKILL_NAME>/` of each Pi
pub const PI_EXTENSION: Bundle = Bundle {
  marker: ".branch-deck.sha256",
  files: &[
    (PI_ENTRY, include_str!("../pi/index.ts")),
    ("lease.ts", include_str!("../pi/lease.ts")),
    ("patronus-wait.ts", include_str!("../pi/patronus-wait.ts")),
  ],
};

/// An agent that installs brd reads it: long sessions went on for a night without the extension that was there
const PI_RELOAD_NOTE: &str = "An open session of Pi has this extension only after `/reload` or when it is opened again: tell the user.";

/// The binary of the remote runs that the app carries beside the app binary: in the app bundle on macOS, in `/usr/bin` of
/// the deb and rpm packages on Linux
#[cfg(unix)]
const BD_HOST: &str = "brd-host";
#[cfg(unix)]
const LEGACY_BD_HOST: &str = "bd-host";

#[derive(Debug, Default, clap::Args)]
pub struct InstallArgs {
  /// Remove the `brd` symlink, the skills, the Pi extension and the hook of Unattended Mode instead
  #[arg(long)]
  pub uninstall: bool,
}

/// `brd install`
#[derive(Debug, Serialize, JsonSchema)]
pub struct InstallOutput {
  pub schema: SchemaVersion,
  /// The command the skills name: the `brd` symlink (macOS, Linux) or `brd.exe` next to the app (Windows)
  pub brd: String,
  /// Whether `brd` on `PATH` is this one; the skills name it by its full path either way
  pub on_path: bool,
  /// Legacy symlinks to this app that were removed
  pub removed_legacy: Vec<String>,
  /// The skill files written, or removed with --uninstall
  pub skills: Vec<String>,
  /// The Pi extension of each Pi with an agent directory (`~/.pi/agent`, `~/.junie-pi/agent`): written, or removed with
  /// --uninstall. A session of Pi loads it at its start or `/reload`
  pub pi_extensions: Vec<String>,
  /// Why a Pi extension stayed as it was: it has local edits, or cannot be written. The rest is installed all the same
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub pi_extension_errors: Vec<String>,
  /// What the user must do for the sessions of Pi that are open; omitted when no extension was written
  #[serde(skip_serializing_if = "Option::is_none")]
  pub pi_extension_note: Option<&'static str>,
  pub uninstalled: bool,
  /// The `brd-host` command in `~/.local/bin` (macOS, Linux): the symlink to the `brd-host` of the app bundle or the
  /// package, or a binary there that stays, such as the one that `brd-host upgrade` wrote; `null` when the app carries
  /// none (an `AppImage`, Windows). With --uninstall, the symlink that went
  pub bd_host: Option<String>,
  /// The settings of Claude Code whose `PermissionRequest` hook of Unattended Mode the install changed: removed while the
  /// mode is off and with --uninstall, written anew for this brd while it is on; `null` when it changed none
  pub hook_file: Option<String>,
  /// Why that file could not be changed (no JSON object, `hooks` of another type), which stays as it was while the rest
  /// is installed; omitted when it could
  #[serde(skip_serializing_if = "Option::is_none")]
  pub hook_error: Option<String>,
  /// `--uninstall` turned Unattended Mode off, as `brd unattended off` does: it was on, and no mode stays on without
  /// its hook
  pub unattended_off: bool,
  /// How agents work in a repository without its own value, by the global git config (`brd workspace`, Settings →
  /// Agents); omitted with --uninstall
  #[serde(skip_serializing_if = "Option::is_none")]
  pub agents: Option<AgentDefaults>,
}

pub fn install(environment: &Environment, args: &InstallArgs) -> Result<InstallOutput, CliError> {
  let home = home_of(environment)?;
  let target = app_binary(environment)?;
  let skill_files: Vec<PathBuf> = skill_dirs(home).into_iter().map(|dir| dir.join(SKILL_NAME).join(SKILL_FILE_NAME)).collect();
  let hook_file = claude_settings_file(home);

  if args.uninstall {
    let mut removed = Vec::new();
    for file in &skill_files {
      let skill_dir = file.parent().unwrap_or(file);
      let skill_dir_type = std::fs::symlink_metadata(skill_dir).ok().map(|metadata| metadata.file_type());
      if file.exists() {
        fs_retry::remove_file(file).map_err(|e| io_error(file, &e))?;
        if let Some(file_type) = skill_dir_type.as_ref().filter(|file_type| file_type.is_symlink()) {
          fs_retry::remove_entry(skill_dir, file_type).map_err(|e| io_error(skill_dir, &e))?;
        } else {
          // the directory is the skill's own
          let _ = fs_retry::remove_dir(skill_dir);
        }
        removed.push(display(file));
      } else if let Some(file_type) = skill_dir_type.as_ref().filter(|file_type| file_type.is_symlink()) {
        fs_retry::remove_entry(skill_dir, file_type).map_err(|e| io_error(skill_dir, &e))?;
        removed.push(display(file));
      }
    }
    let (pi_extensions, pi_extension_errors) = change_pi_extensions(home, true);
    let brd = uninstall_command(home, &target)?;
    let removed_legacy = remove_legacy_links(home, &target)?;
    let bd_host = uninstall_bd_host(home, &target)?;
    let had_hook = has_hook(&hook_file);
    let hook = HookTarget {
      file: hook_file.clone(),
      command: hook_command(&BdCommand {
        program: target,
        subcommand: None,
      }),
      claude: None,
    };
    let (unattended_off, hook_error) = turn_off(environment, &hook);
    let hook_removed = had_hook && !has_hook(&hook_file);
    return Ok(InstallOutput {
      schema: SchemaVersion,
      on_path: false,
      brd: display(&brd),
      removed_legacy: removed_legacy.iter().map(|link| display(link)).collect(),
      skills: removed,
      pi_extensions,
      pi_extension_errors,
      pi_extension_note: None,
      uninstalled: true,
      bd_host: bd_host.as_deref().map(display),
      hook_file: hook_removed.then(|| display(&hook_file)),
      hook_error,
      unattended_off,
      agents: None,
    });
  }

  refuse_temporary_location(&target)?;
  let brd = install_command(home, &target)?;
  let removed_legacy = remove_legacy_links(home, &target)?;
  let bd_host = install_bd_host(home, environment, &target)?;
  let text = skill_text(
    &BdCommand {
      program: brd.clone(),
      subcommand: None,
    }
    .for_shell(),
  );
  for file in &skill_files {
    let dir = file.parent().unwrap_or(file);
    std::fs::create_dir_all(dir).map_err(|e| io_error(dir, &e))?;
    std::fs::write(file, &text).map_err(|e| io_error(file, &e))?;
  }
  let (pi_extensions, pi_extension_errors) = change_pi_extensions(home, false);
  let (hook_changed, hook_error) = refresh(environment, &hook_file, &brd);
  Ok(InstallOutput {
    schema: SchemaVersion,
    on_path: on_path(environment, &brd),
    brd: display(&brd),
    removed_legacy: removed_legacy.iter().map(|link| display(link)).collect(),
    skills: skill_files.iter().map(|file| display(file)).collect(),
    pi_extension_note: (!pi_extensions.is_empty()).then_some(PI_RELOAD_NOTE),
    pi_extensions,
    pi_extension_errors,
    uninstalled: false,
    bd_host: bd_host.as_deref().map(display),
    hook_file: hook_changed.then(|| display(&hook_file)),
    hook_error,
    unattended_off: false,
    agents: Some(agent_defaults(counted_git(environment).ok().as_ref())),
  })
}

/// Writes the extension of this build for each Pi of `home`, or removes it. A copy with local edits stays. Answers the
/// files, and why one stayed
fn change_pi_extensions(home: &Path, remove: bool) -> (Vec<String>, Vec<String>) {
  let mut files = Vec::new();
  let mut errors = Vec::new();
  for dir in pi_extension_dirs(home).into_iter().map(|dir| dir.join(SKILL_NAME)) {
    let file = display(&dir.join(PI_ENTRY));
    let changed = PI_EXTENSION.found_in(&dir).and_then(|found| match found {
      Found::Edited(edits) => Err(std::io::Error::other(format!("it has local edits ({edits}); delete the directory to get it anew"))),
      Found::Missing if remove => Ok(false),
      _ if remove => PI_EXTENSION.remove(&dir, &PI_EXTENSION.marked(&dir)).map(|()| true),
      Found::Other { paths, .. } => PI_EXTENSION.write(&dir, &paths).map(|()| true),
      // the current files too: a marker that is lost comes back
      Found::Missing | Found::Current => PI_EXTENSION.write(&dir, &[]).map(|()| true),
    });
    match changed {
      Ok(true) => files.push(file),
      Ok(false) => {}
      Err(error) => errors.push(format!("{file} stays: {error}")),
    }
  }
  (files, errors)
}

/// The hook of Unattended Mode in the settings of Claude Code `file` as the mode has it, read under the lock of a switch
/// (`refresh_hook`): removed while it is off (an earlier install wrote it), written for `brd` while it is on. Answers
/// whether the file changed, and why it could not; a settings file that cannot be changed stays as it is and the rest
/// is installed all the same
fn refresh(environment: &Environment, file: &Path, brd: &Path) -> (bool, Option<String>) {
  let hook = HookTarget {
    file: file.to_path_buf(),
    command: hook_command(&BdCommand {
      program: brd.to_path_buf(),
      subcommand: None,
    }),
    claude: None,
  };
  match refresh_hook(app_data_of(environment), &hook) {
    Ok(refresh) => (refresh.changed, None),
    Err(e) => (false, Some(hook_error(&e))),
  }
}

/// The app data directory of the environment when it exists: without it the mode is off, and nothing creates it
fn app_data_of(environment: &Environment) -> Option<&Path> {
  environment.app_data.as_deref().filter(|app_data| app_data.is_dir())
}

/// `--uninstall`: the mode off through the switch of `brd unattended off`, which removes `hook` after the setting, when
/// the app has a settings file; else the hook removed as the mode is off. Answers whether the mode was on, and why the
/// hook or the mode stayed
fn turn_off(environment: &Environment, hook: &HookTarget) -> (bool, Option<String>) {
  let Some(app_data) = app_data_of(environment).filter(|app_data| app_data.join(SETTINGS_FILE_NAME).is_file()) else {
    return (false, refresh_hook(app_data_of(environment), hook).err().map(|e| hook_error(&e)));
  };
  let settings = match SettingsService::open(app_data.to_path_buf()) {
    Ok(settings) => settings,
    Err(e) => return (false, Some(format!("Cannot open the settings of Branch Deck to turn off Unattended Mode: {e}"))),
  };
  match set_unattended(&settings, &denials_file(app_data), false, ORIGIN, Some(hook)) {
    Ok(switch) => (switch.changed, switch.warning),
    Err(e) => (false, Some(format!("Cannot turn off Unattended Mode: {e}"))),
  }
}

/// The words of `hook_error`
fn hook_error(error: &UnattendedError) -> String {
  match error {
    UnattendedError::Hook(e) => format!("Cannot add the hook of Unattended Mode to {e}"),
    UnattendedError::Unhook(e) => format!("Cannot remove the hook of Unattended Mode from {e}"),
    other => format!("Cannot change the hook of Unattended Mode: {other}"),
  }
}

/// Whether the skill is installed, without writing anything (Settings → Agents)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallStatus {
  /// The command the skills name, as `brd install` would write it; `None` while no skill is installed
  pub bd: Option<String>,
  /// The skill files that exist
  pub skills: Vec<String>,
}

pub fn install_status(environment: &Environment) -> InstallStatus {
  let skills: Vec<String> = environment.home.as_deref().map_or_default(|home| {
    skill_dirs(home)
      .into_iter()
      .map(|dir| dir.join(SKILL_NAME).join(SKILL_FILE_NAME))
      .filter(|file| file.is_file())
      .map(|file| display(&file))
      .collect()
  });
  let bd = if skills.is_empty() {
    None
  } else {
    bd_command(environment).ok().map(|command| command.display())
  };
  InstallStatus { bd, skills }
}

/// Refuse a symlink to an app that macOS runs translocated, from a read-only copy under `AppTranslocation/` (an app
/// started from Downloads or a disk image), which goes when the app quits
pub fn refuse_temporary_location(target: &Path) -> Result<(), CliError> {
  if target.components().any(|component| component.as_os_str() == "AppTranslocation") {
    return Err(CliError::new(
      ErrorCode::InstallRefused,
      "Branch Deck runs from a temporary location: move it to Applications, then install the Agent CLI",
    ));
  }
  Ok(())
}

/// The `brd` symlink in `~/.local/bin` to `target`. A symlink there is replaced; anything else is refused
#[cfg(unix)]
fn install_command(home: &Path, target: &Path) -> Result<PathBuf, CliError> {
  let dir = home.join(LINK_DIR);
  let link = dir.join(CLI_NAME);
  if links_to(&link, target) {
    return Ok(link);
  }
  match std::fs::symlink_metadata(&link) {
    Ok(metadata) if metadata.file_type().is_symlink() => fs_retry::remove_file(&link).map_err(|e| io_error(&link, &e))?,
    Ok(_) => {
      return Err(CliError::new(
        ErrorCode::InstallRefused,
        format!("{} exists and is not a symlink: remove it, or put brd on PATH yourself", link.display()),
      ));
    }
    Err(_) => std::fs::create_dir_all(&dir).map_err(|e| io_error(&dir, &e))?,
  }
  std::os::unix::fs::symlink(target, &link).map_err(|e| io_error(&link, &e))?;
  Ok(link)
}

/// Windows has `brd.exe` next to the app already, and a symlink would need developer mode
#[cfg(not(unix))]
#[expect(clippy::unnecessary_wraps, reason = "the signature of the unix variant, which can fail")]
fn install_command(_home: &Path, target: &Path) -> Result<PathBuf, CliError> {
  Ok(target.to_path_buf())
}

/// Remove the `brd` symlink if it is ours: it points at `target`, or at a binary of the app that is gone. Returns its path
#[cfg(unix)]
fn uninstall_command(home: &Path, target: &Path) -> Result<PathBuf, CliError> {
  let link = home.join(LINK_DIR).join(CLI_NAME);
  let ours = links_to(&link, target) || std::fs::read_link(&link).is_ok_and(|points_to| !points_to.exists() && points_to.file_name().is_some_and(|name| name == "branch-deck"));
  if ours {
    fs_retry::remove_file(&link).map_err(|e| io_error(&link, &e))?;
  }
  Ok(link)
}

#[cfg(not(unix))]
#[expect(clippy::unnecessary_wraps, reason = "the signature of the unix variant, which can fail")]
fn uninstall_command(_home: &Path, target: &Path) -> Result<PathBuf, CliError> {
  Ok(target.to_path_buf())
}

/// Remove the old `bd` symlink only when it points at this app, and the old `bd-host` symlink only when it points at
/// the `bd-host` beside the app binary
#[cfg(unix)]
fn remove_legacy_links(home: &Path, target: &Path) -> Result<Vec<PathBuf>, CliError> {
  let mut removed = Vec::new();
  let link = home.join(LINK_DIR).join("bd");
  if links_to(&link, target) {
    fs_retry::remove_file(&link).map_err(|e| io_error(&link, &e))?;
    removed.push(link);
  }
  let link = home.join(LINK_DIR).join(LEGACY_BD_HOST);
  let old_binary = target.with_file_name(LEGACY_BD_HOST);
  let ours = links_to(&link, &old_binary) || std::fs::read_link(&link).is_ok_and(|points_to| points_to == old_binary);
  if ours {
    fs_retry::remove_file(&link).map_err(|e| io_error(&link, &e))?;
    removed.push(link);
  }
  Ok(removed)
}

#[cfg(not(unix))]
#[expect(clippy::unnecessary_wraps, reason = "the signature of the unix variant, which can fail")]
const fn remove_legacy_links(_home: &Path, _target: &Path) -> Result<Vec<PathBuf>, CliError> {
  Ok(Vec::new())
}

/// The `brd-host` symlink in `~/.local/bin` to the `brd-host` beside the app binary `target`, which the app bundle
/// carries on macOS and the deb and rpm packages on Linux. A symlink there is replaced. A binary there stays:
/// `brd-host upgrade` or `brd-host setup` wrote it, and the agent of a host runs it. Answers the command, or `None` when
/// the app carries no `brd-host`. An `AppImage` carries one in its mount, which goes when the app quits, so it gets no
/// symlink
#[cfg(unix)]
fn install_bd_host(home: &Path, environment: &Environment, target: &Path) -> Result<Option<PathBuf>, CliError> {
  if environment.appimage.is_some() {
    return Ok(None);
  }
  let binary = target.with_file_name(BD_HOST);
  if !binary.is_file() {
    return Ok(None);
  }
  let dir = home.join(LINK_DIR);
  let link = dir.join(BD_HOST);
  if links_to(&link, &binary) {
    return Ok(Some(link));
  }
  match std::fs::symlink_metadata(&link) {
    Ok(metadata) if metadata.file_type().is_symlink() => fs_retry::remove_file(&link).map_err(|e| io_error(&link, &e))?,
    Ok(_) => return Ok(Some(link)),
    Err(_) => std::fs::create_dir_all(&dir).map_err(|e| io_error(&dir, &e))?,
  }
  std::os::unix::fs::symlink(&binary, &link).map_err(|e| io_error(&link, &e))?;
  Ok(Some(link))
}

/// The Windows app carries no `brd-host`
#[cfg(not(unix))]
#[expect(clippy::unnecessary_wraps, reason = "the signature of the unix variant, which can fail")]
const fn install_bd_host(_home: &Path, _environment: &Environment, _target: &Path) -> Result<Option<PathBuf>, CliError> {
  Ok(None)
}

/// Remove the `brd-host` symlink if it is ours: it points at the `brd-host` beside `target`, or at a `brd-host` that is
/// gone. A binary there stays. Answers the removed symlink
#[cfg(unix)]
fn uninstall_bd_host(home: &Path, target: &Path) -> Result<Option<PathBuf>, CliError> {
  let link = home.join(LINK_DIR).join(BD_HOST);
  let ours = links_to(&link, &target.with_file_name(BD_HOST))
    || std::fs::read_link(&link).is_ok_and(|points_to| !points_to.exists() && points_to.file_name().is_some_and(|name| name == BD_HOST));
  if !ours {
    return Ok(None);
  }
  fs_retry::remove_file(&link).map_err(|e| io_error(&link, &e))?;
  Ok(Some(link))
}

#[cfg(not(unix))]
#[expect(clippy::unnecessary_wraps, reason = "the signature of the unix variant, which can fail")]
const fn uninstall_bd_host(_home: &Path, _target: &Path) -> Result<Option<PathBuf>, CliError> {
  Ok(None)
}

/// Whether the first `brd` on `PATH` is `brd`
fn on_path(environment: &Environment, brd: &Path) -> bool {
  let Some(path) = &environment.path else {
    return false;
  };
  let name = brd.file_name().unwrap_or_default();
  let wanted = std::fs::canonicalize(brd).ok();
  std::env::split_paths(path)
    .map(|dir| dir.join(name))
    .find(|candidate| candidate.is_file())
    .is_some_and(|found| std::fs::canonicalize(found).ok() == wanted)
}

/// The directory of the app files of an IDE with Air, under the home directory
pub const IDE_APPS_DIR: &str = ".air/apps";
/// The id of Branch Deck as an app of the IDE: the name of its file, of its tool window and of its origin
pub const IDE_APP_ID: &str = "branch-deck";
/// The icons of the tool window, beside the app file: the file names `icons/branch-deck.svg`, and the IDE takes
/// `<name>_dark.svg` for a dark theme
const IDE_ICONS: [(&str, &str); 2] = [("branch-deck.svg", "#6C707E"), ("branch-deck_dark.svg", "#CED0D6")];
const IDE_ICONS_DIR: &str = "icons";

/// The app file of the IDE as Settings → Tools found it: `current` when it is the file an install writes now, so it
/// starts this binary
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdeAppStatus {
  pub file: String,
  pub current: bool,
}

/// The field `styles` of the app file: the variables of the theme of the IDE that Air sends the views. The user may edit
/// it in the file, and an install keeps that value
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdeAppStyles {
  /// Every variable: the status tones of the IDE too, whose info is the color of a link and no violet of merged
  All,
  /// The surfaces, the text, the borders and the radii of the IDE; the status tones stay the page's
  Neutral,
  /// No variable: the page shows its own theme, light or dark as the IDE
  None,
}

impl IdeAppStyles {
  /// What an install writes when the file names no value: the page is one surface with the IDE, and merged stays violet
  pub const DEFAULT: Self = Self::Neutral;

  const fn as_str(self) -> &'static str {
    match self {
      Self::All => "all",
      Self::Neutral => "neutral",
      Self::None => "none",
    }
  }

  /// The value of the top-level line `styles:` of the app file `text`, when it names one of the three values
  pub fn of_file(text: &str) -> Option<Self> {
    let line = text.lines().find_map(|line| line.strip_prefix("styles:"))?;
    let value = line.split('#').next().unwrap_or_default().trim().trim_matches(['"', '\'']);
    [Self::All, Self::Neutral, Self::None].into_iter().find(|styles| styles.as_str() == value)
  }
}

/// The value of `styles` that an install of the app file `file` writes: the value the file has, else the default
fn ide_app_styles_of(file: &Path) -> IdeAppStyles {
  std::fs::read_to_string(file)
    .ok()
    .and_then(|text| IdeAppStyles::of_file(&text))
    .unwrap_or(IdeAppStyles::DEFAULT)
}

/// Writes `~/.air/apps/branch-deck.yaml` and its icons for this binary, replacing what is there but the value of
/// `styles` (`IdeAppStyles`); the IDE watches the directory and shows the app at once. Answers the file
///
/// # Errors
/// No home directory, a binary the command can't tell or one that macOS runs translocated, a failed write
pub fn install_ide_app(environment: &Environment) -> Result<String, CliError> {
  let home = home_of(environment)?;
  let target = ide_app_binary(environment)?;
  refuse_temporary_location(&target)?;
  let file = ide_app_file(home);
  let icons = file.with_file_name(IDE_ICONS_DIR);
  std::fs::create_dir_all(&icons).map_err(|e| io_error(&icons, &e))?;
  for (name, color) in IDE_ICONS {
    let icon = icons.join(name);
    write_atomically(&icon, ide_icon(color).as_bytes(), AtomicWrite::default()).map_err(|e| io_error(&icon, &e))?;
  }
  let text = ide_app_text(&target, &ide_app_args(&target), ide_app_styles_of(&file));
  // the IDE reads the file whenever it changes: never a cut one
  write_atomically(&file, text.as_bytes(), AtomicWrite::default()).map_err(|e| io_error(&file, &e))?;
  Ok(display(&file))
}

/// Deletes `~/.air/apps/branch-deck.yaml` and its icons; the IDE closes the views of the app. Answers the file when it
/// was there
///
/// # Errors
/// No home directory, a failed removal
pub fn uninstall_ide_app(environment: &Environment) -> Result<Option<String>, CliError> {
  let file = ide_app_file(home_of(environment)?);
  let icons = file.with_file_name(IDE_ICONS_DIR);
  for (name, _) in IDE_ICONS {
    let icon = icons.join(name);
    if icon.exists() {
      fs_retry::remove_file(&icon).map_err(|e| io_error(&icon, &e))?;
    }
  }
  // the directory may hold the icons of other apps
  let _ = fs_retry::remove_dir(&icons);
  if !file.exists() {
    return Ok(None);
  }
  fs_retry::remove_file(&file).map_err(|e| io_error(&file, &e))?;
  Ok(Some(display(&file)))
}

/// The app file of the IDE when it exists, without writing anything; it is current when it is what an install writes
/// now with the value of `styles` it has
pub fn ide_app_status(environment: &Environment) -> Option<IdeAppStatus> {
  let file = ide_app_file(environment.home.as_deref()?);
  let text = std::fs::read_to_string(&file).ok()?;
  let styles = IdeAppStyles::of_file(&text).unwrap_or(IdeAppStyles::DEFAULT);
  let current = ide_app_binary(environment).is_ok_and(|target| text == ide_app_text(&target, &ide_app_args(&target), styles));
  Some(IdeAppStatus { file: display(&file), current })
}

/// The binary the IDE runs as the bridge: the app binary on every platform (`branch-deck.exe` on Windows too, whose stdio
/// behind the pipes of the IDE serves as a console program's does), the `.AppImage` file of an `AppImage`; `brd` only where
/// no app binary is beside it (a cargo build)
///
/// # Errors
/// The binary of this process cannot be told
pub fn ide_app_binary(environment: &Environment) -> Result<PathBuf, CliError> {
  let executable = running_binary(environment)?;
  if executable.file_stem().is_some_and(|stem| stem == CLI_NAME) {
    let app = executable.with_file_name(if cfg!(windows) { "branch-deck.exe" } else { "branch-deck" });
    if app.is_file() {
      return Ok(app);
    }
  }
  Ok(executable)
}

/// The arguments that run the bridge with `target`: `ide` for the app binary on every platform, `mcp` for `brd`
pub fn ide_app_args(target: &Path) -> Vec<&'static str> {
  if target.file_stem().is_some_and(|stem| stem == CLI_NAME) {
    vec!["mcp"]
  } else {
    vec!["ide"]
  }
}

/// The app file that starts `command` with `args`, its field `styles` set to `styles`, as
/// `docs/design/ide-embedding/protocol/examples/branch-deck.yaml` has it for each OS; each string is a JSON string, which
/// YAML reads as it is (a Windows path keeps its backslashes)
pub fn ide_app_text(command: &Path, args: &[&str], styles: IdeAppStyles) -> String {
  let quote = |text: &str| serde_json::Value::from(text).to_string();
  let args = args.iter().map(|arg| quote(arg)).collect::<Vec<_>>().join(", ");
  let command = quote(&display(command));
  let styles = styles.as_str();
  format!(
    r#"# Branch Deck writes this file (Settings → Tools → IntelliJ IDEA) and deletes it (Remove there); an install writes it anew.
# An install keeps the value of styles: all (every variable of the theme of the IDE), neutral (no status tones) or none.
format: 1
id: {IDE_APP_ID}
name: Branch Deck
icon: {IDE_ICONS_DIR}/branch-deck.svg
server:
  command: {command}
  args: [{args}]
  env: {{}}
  start: onFirstView
projects:
  require: [git]
views:
  main: {{ resource: ui://branch-deck/main, place: toolWindow, toolWindow: {{ anchor: bottom, title: Branch Deck }} }}
  activity: {{ resource: ui://branch-deck/activity, place: window, window: {{ width: 560, height: 640 }} }}
  review: {{ resource: ui://branch-deck/review, place: editor, instances: many }}
  settings: {{ resource: ui://branch-deck/settings, place: window, window: {{ width: 880, height: 640, titleBar: overlay }} }}
  conflicting-files: {{ resource: ui://branch-deck/conflicting-files, place: dialog, dialog: {{ width: 720, height: 520 }} }}
  missing-commits: {{ resource: ui://branch-deck/missing-commits, place: dialog }}
actions:
  - id: sync
    text: Sync Virtual Branches
    icon: AllIcons.Actions.Refresh
    groups: [Vcs.MainMenu]
    shortcut: {{ mac: "meta alt Y", other: "ctrl alt Y" }}
    run: {{ tool: sync }}
  - id: command-palette
    text: Branch Deck Command Palette
    icon: AllIcons.Actions.Search
    run: {{ tool: open_command_palette }}
  - id: settings
    text: Branch Deck Settings
    icon: AllIcons.General.Settings
    run: {{ view: settings }}
agent:
  tools: none
styles: {styles}
"#
  )
}

/// The icon of the tool window in `color`, 16 px: the branches of the app icon
fn ide_icon(color: &str) -> String {
  format!(
    r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" fill="none">
  <g stroke="{color}" stroke-linecap="round">
    <path d="M5.1 14.3V9"/>
    <path d="M5.1 9C5.1 6.4 9.4 5.9 9.4 2.4"/>
    <path d="M5.1 13.1C5.1 11 7.3 9 10.8 9"/>
  </g>
  <g fill="{color}">
    <circle cx="5.1" cy="14.3" r="1.3"/>
    <circle cx="5.1" cy="9" r="1"/>
    <circle cx="9.4" cy="2.3" r="1.3"/>
    <circle cx="10.8" cy="9" r="1.3"/>
  </g>
</svg>
"#
  )
}

fn ide_app_file(home: &Path) -> PathBuf {
  home.join(IDE_APPS_DIR).join(format!("{IDE_APP_ID}.yaml"))
}

fn home_of(environment: &Environment) -> Result<&Path, CliError> {
  environment
    .home
    .as_deref()
    .ok_or_else(|| CliError::new(ErrorCode::InstallRefused, "No home directory to install into"))
}
