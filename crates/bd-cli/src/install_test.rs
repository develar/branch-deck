#[cfg(unix)]
use crate::fixture_test::assert_covered;
use crate::fixture_test::environment;
#[cfg(unix)]
use crate::fixture_test::run_json;
use crate::install::{
  IDE_APPS_DIR, IdeAppStatus, IdeAppStyles, ide_app_args, ide_app_binary, ide_app_status, ide_app_text, install_ide_app, refuse_temporary_location, uninstall_ide_app,
};
#[cfg(unix)]
use crate::install::{InstallStatus, PI_EXTENSION, SKILL_NAME, install_status};
use bd_core::bd_command::app_binary_path;
#[cfg(unix)]
use bd_core::bd_command::{BdCommand, bd_command};
use bd_core::context::Environment;
use domain_types::error::ErrorCode;
use pretty_assertions::assert_eq;
use serde_json::{Value, json};
use std::path::Path;
use std::path::PathBuf;
use tempfile::TempDir;

/// A home directory and an app binary in it, with `~/.local/bin` on `PATH`
#[cfg(unix)]
fn home_with_app() -> (TempDir, PathBuf) {
  let home = tempfile::tempdir().unwrap();
  let home_path = std::fs::canonicalize(home.path()).unwrap();
  let app = home_path.join("BranchDeck.app/Contents/MacOS/branch-deck");
  std::fs::create_dir_all(app.parent().unwrap()).unwrap();
  std::fs::write(&app, "app").unwrap();
  (home, app)
}

#[cfg(unix)]
fn run_install(home: &Path, app: &Path, args: &[&str]) -> (i32, Value) {
  run_install_with(home, app, args, false)
}

/// `brd install` that answers 0 and links `~/.local/bin/brd` to `app`: its output
#[cfg(unix)]
fn install_linked(home: &Path, app: &Path) -> Value {
  let (exit_code, output) = run_install(home, app, &["install"]);
  assert_eq!(exit_code, 0, "{output}");
  assert_eq!(std::fs::read_link(home.join(".local/bin/brd")).unwrap(), app);
  output
}

/// `run_install` with Unattended Mode `unattended` in the settings file of the app data directory `app-data` of the
/// home (none while it is off), which brd reads under the lock of a switch
#[cfg(unix)]
fn run_install_with(home: &Path, app: &Path, args: &[&str], unattended: bool) -> (i32, Value) {
  let app_data = home.join("app-data");
  if unattended {
    std::fs::create_dir_all(&app_data).unwrap();
    std::fs::write(app_data.join("settings.json"), r#"{"appSettings":{"unattended":true}}"#).unwrap();
  } else {
    let _ = std::fs::remove_file(app_data.join("settings.json"));
  }
  let mut environment = environment(home);
  environment.app_data = Some(app_data);
  environment.home = Some(home.to_path_buf());
  environment.executable = Some(app.to_path_buf());
  environment.path = Some(std::env::join_paths([home.join(".local/bin"), PathBuf::from("/usr/bin")]).unwrap());
  run_json(&environment, args)
}

#[cfg(unix)]
fn read_json(file: &Path) -> Value {
  serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap()
}

#[cfg(unix)]
fn legacy_link(home: &Path, name: &str) -> PathBuf {
  let link = home.join(".local/bin").join(name);
  std::fs::create_dir_all(link.parent().unwrap()).unwrap();
  link
}

#[cfg(unix)]
fn assert_legacy_link_removed(output: &Value, link: &Path) {
  assert_eq!(output["removed_legacy"], json!([link.to_str().unwrap()]));
  assert!(std::fs::symlink_metadata(link).is_err(), "the old symlink is removed");
}

#[cfg(unix)]
fn assert_legacy_file_preserved(home: &Path, app: &Path, path: &Path, contents: &str, args: &[&str]) {
  let (exit_code, output) = run_install(home, app, args);
  assert_eq!(exit_code, 0, "{output}");
  assert_eq!(output["removed_legacy"], json!([]));
  assert_eq!(std::fs::read_to_string(path).unwrap(), contents);
}

#[cfg(unix)]
fn skill_files(home: &Path) -> Vec<String> {
  sync_utils::agent_skills::skill_dirs(home)
    .into_iter()
    .map(|dir| dir.join(SKILL_NAME).join("SKILL.md").to_string_lossy().into_owned())
    .collect()
}

#[cfg(unix)]
#[test_log::test]
fn installs_the_command_and_the_skills_and_uninstalls_them() {
  let (home, app) = home_with_app();
  let home = std::fs::canonicalize(home.path()).unwrap();
  let link = home.join(".local/bin/brd");
  // the agent rules of the empty global config of a test (`environment`): the defaults
  let mut status_environment = environment(&home);
  status_environment.home = Some(home.clone());
  status_environment.executable = Some(app.clone());
  assert_eq!(install_status(&status_environment), InstallStatus { bd: None, skills: Vec::new() });

  let (exit_code, output) = run_install(&home, &app, &["install"]);
  assert_eq!(exit_code, 0, "{output}");
  assert_eq!(
    output,
    json!({
      "schema": 2,
      "brd": link.to_str().unwrap(),
      "on_path": true,
      "removed_legacy": [],
      "skills": skill_files(&home),
      "pi_extensions": [],
      "uninstalled": false,
      "bd_host": null,
      "hook_file": null,
      "unattended_off": false,
      "agents": { "lease": true, "subject_branch": true, "pull_request": false }
    })
  );
  assert_eq!(std::fs::read_link(&link).unwrap(), app);
  assert_eq!(
    install_status(&status_environment),
    InstallStatus {
      bd: Some(link.to_str().unwrap().to_string()),
      skills: skill_files(&home),
    }
  );
  let (_, schema) = run_install(&home, &app, &["schema", "--all"]);
  assert_covered(&schema["outputs"]["install"], &schema["outputs"]["install"], &output, "install");
  let skill = std::fs::read_to_string(&skill_files(&home)[0]).unwrap();
  assert!(skill.starts_with("---\nname: branch-deck\ndescription: "), "{skill}");
  assert!(skill.contains(&format!("brd is `{}`", link.display())), "{skill}");
  assert!(skill.contains(&format!("\nallowed-tools: \"Bash({}:*)\"\n---\n", link.display())), "{skill}");
  assert!(skill.contains("`brd help agent`"), "{skill}");
  assert!(skill.contains("`brd help worktrees`"), "{skill}");
  assert!(skill.contains("Run `brd workspace` and follow its `rules`"), "{skill}");
  assert_eq!(std::fs::read_to_string(&skill_files(&home)[1]).unwrap(), skill);
  // `brd help skill` prints the same skill
  let mut out = Vec::new();
  let mut environment = environment(&home);
  environment.home = Some(home.clone());
  environment.executable = Some(link.clone());
  assert_eq!(crate::run_with(["help", "skill"].map(std::ffi::OsString::from), &environment, &mut out), 0);
  assert_eq!(String::from_utf8(out).unwrap(), skill);

  // again, from the link: nothing changes; a symlink elsewhere is replaced
  let (exit_code, output) = run_install(&home, &link, &["install"]);
  assert_eq!((exit_code, &output["brd"]), (0, &json!(link.to_str().unwrap())), "{output}");
  std::fs::remove_file(&link).unwrap();
  std::os::unix::fs::symlink("/old/branch-deck", &link).unwrap();
  install_linked(&home, &app);

  let legacy = home.join(".local/bin/bd");
  std::os::unix::fs::symlink(&app, &legacy).unwrap();
  let (exit_code, output) = run_install(&home, &app, &["install", "--uninstall"]);
  assert_eq!(exit_code, 0, "{output}");
  assert_eq!(output["removed_legacy"], json!([legacy.to_str().unwrap()]));
  assert_eq!((&output["skills"], &output["uninstalled"]), (&json!(skill_files(&home)), &json!(true)));
  assert!(std::fs::symlink_metadata(&link).is_err(), "the symlink is removed");
  assert!(std::fs::symlink_metadata(&legacy).is_err(), "the old symlink is removed");
  assert!(!home.join(".claude/skills/branch-deck").exists());
  assert_eq!(install_status(&status_environment).skills, Vec::<String>::new());
  assert!(home.join(".claude/skills").exists(), "only the skill's own directory goes");
  assert_eq!(output["hook_file"], json!(null));
  assert!(
    !home.join(".claude/settings.json").exists(),
    "the mode never on: the settings of Claude Code are never written"
  );
}

/// Each Pi with an agent directory gets the extension; a copy with local edits stays, at an uninstall too, and says so
#[cfg(unix)]
#[test_log::test]
fn a_pi_with_an_agent_directory_gets_the_extension_and_keeps_local_edits() {
  let (home, app) = home_with_app();
  let home = std::fs::canonicalize(home.path()).unwrap();
  std::fs::create_dir_all(home.join(".junie-pi/agent")).unwrap();
  let file = home.join(".junie-pi/agent/extensions/branch-deck/index.ts");
  let name = file.to_str().unwrap();

  let (_, output) = run_install(&home, &app, &["install"]);
  assert_eq!((&output["pi_extensions"], output.get("pi_extension_errors")), (&json!([name]), None), "{output}");
  assert!(output["pi_extension_note"].as_str().unwrap().contains("`/reload`"), "{output}");
  assert_eq!(std::fs::read_to_string(&file).unwrap(), PI_EXTENSION.files[0].1);
  assert!(!home.join(".pi").exists());

  std::fs::write(&file, "my own").unwrap();
  for args in [&["install"][..], &["install", "--uninstall"]] {
    let (exit_code, output) = run_install(&home, &app, args);
    assert_eq!((exit_code, &output["pi_extensions"]), (0, &json!([])), "{output}");
    assert_eq!(output.get("pi_extension_note"), None, "{output}");
    assert!(output["pi_extension_errors"][0].as_str().unwrap().contains("local edits (index.ts)"), "{output}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "my own");
  }

  std::fs::write(&file, PI_EXTENSION.files[0].1).unwrap();
  let (_, output) = run_install(&home, &app, &["install", "--uninstall"]);
  assert_eq!(output["pi_extensions"], json!([name]), "{output}");
  assert!(!file.parent().unwrap().exists());
}

#[cfg(unix)]
#[test_log::test]
fn installs_the_branch_deck_skill_for_junie_when_its_configuration_exists() {
  let (home, app) = home_with_app();
  let home = std::fs::canonicalize(home.path()).unwrap();
  std::fs::create_dir_all(home.join(".junie")).unwrap();
  let junie_skill = home.join(".junie/skills/branch-deck/SKILL.md");

  let (exit_code, output) = run_install(&home, &app, &["install"]);
  assert_eq!(exit_code, 0, "{output}");
  assert_eq!(
    output["skills"],
    json!([
      home.join(".claude/skills/branch-deck/SKILL.md").to_str().unwrap(),
      home.join(".agents/skills/branch-deck/SKILL.md").to_str().unwrap(),
      junie_skill.to_str().unwrap(),
    ])
  );
  assert_eq!(
    std::fs::read_to_string(&junie_skill).unwrap(),
    std::fs::read_to_string(home.join(".claude/skills/branch-deck/SKILL.md")).unwrap()
  );

  let (exit_code, output) = run_install(&home, &app, &["install", "--uninstall"]);
  assert_eq!(exit_code, 0, "{output}");
  assert!(!junie_skill.exists(), "uninstall removes Junie's skill");
  assert!(output["skills"].as_array().unwrap().iter().any(|file| file == junie_skill.to_str().unwrap()));
}

#[cfg(unix)]
#[test_log::test]
fn uninstalls_a_junie_symlink_to_the_agents_skill() {
  let (home, app) = home_with_app();
  let home = std::fs::canonicalize(home.path()).unwrap();
  let agents_skill = home.join(".agents/skills/branch-deck");
  std::fs::create_dir_all(&agents_skill).unwrap();
  std::fs::write(agents_skill.join("SKILL.md"), "skill").unwrap();
  let junie_skill = home.join(".junie/skills/branch-deck");
  std::fs::create_dir_all(junie_skill.parent().unwrap()).unwrap();
  std::os::unix::fs::symlink(&agents_skill, &junie_skill).unwrap();

  let (exit_code, output) = run_install(&home, &app, &["install", "--uninstall"]);

  assert_eq!(exit_code, 0, "{output}");
  assert!(!agents_skill.exists(), "uninstall removes the installed target");
  assert!(std::fs::symlink_metadata(&junie_skill).is_err(), "uninstall removes the Junie symlink");
  assert!(
    output["skills"]
      .as_array()
      .unwrap()
      .iter()
      .any(|file| file == home.join(".junie/skills/branch-deck/SKILL.md").to_str().unwrap()),
    "uninstall reports Junie's destination"
  );
}

/// The hook of Unattended Mode is in the settings of Claude Code only while the mode is on: an install while it is off
/// removes the hook an earlier install wrote, one while it is on writes it anew for this brd, `--uninstall` turns the
/// mode off and removes it; a settings file that cannot be changed stays as it is and the rest is installed
#[cfg(unix)]
#[test_log::test]
fn an_install_keeps_the_hook_of_unattended_mode_as_the_mode_has_it() {
  let (home, app) = home_with_app();
  let home = std::fs::canonicalize(home.path()).unwrap();
  let link = home.join(".local/bin/brd");
  let settings = home.join(".claude/settings.json");
  std::fs::create_dir_all(settings.parent().unwrap()).unwrap();
  // the hook of an earlier install, a command line of the shell form, beside a value of the user
  let earlier = json!({
    "model": "opus",
    "hooks": { "PermissionRequest": [{ "matcher": "*", "hooks": [{ "type": "command", "command": format!("{} hook permission-request", link.display()) }] }] }
  });
  std::fs::write(&settings, serde_json::to_string_pretty(&earlier).unwrap()).unwrap();

  let (exit_code, output) = run_install(&home, &app, &["install"]);
  assert_eq!((exit_code, &output["hook_file"]), (0, &json!(settings.to_str().unwrap())), "{output}");
  assert_eq!(read_json(&settings), json!({ "model": "opus" }), "off: the hook of the earlier install is gone");
  let (_, output) = run_install(&home, &app, &["install"]);
  assert_eq!(output["hook_file"], json!(null), "and nothing more to remove");

  // on: the install writes the hook of this brd in its place
  std::fs::write(&settings, serde_json::to_string_pretty(&earlier).unwrap()).unwrap();
  let (exit_code, output) = run_install_with(&home, &app, &["install"], true);
  assert_eq!((exit_code, &output["hook_file"]), (0, &json!(settings.to_str().unwrap())), "{output}");
  assert_eq!(
    read_json(&settings)["hooks"]["PermissionRequest"],
    json!([{ "matcher": "*", "hooks": [{ "type": "command", "command": link.to_str().unwrap(), "args": ["hook", "permission-request"], "onFailure": "continue" }] }])
  );
  // the mode is on: the uninstall turns it off, as `brd unattended off`, and the hook goes with it
  let (exit_code, output) = run_install_with(&home, &app, &["install", "--uninstall"], true);
  assert_eq!((exit_code, &output["hook_file"]), (0, &json!(settings.to_str().unwrap())), "{output}");
  assert_eq!(output["unattended_off"], json!(true), "{output}");
  assert_eq!(read_json(&settings), json!({ "model": "opus" }));
  assert_eq!(read_json(&home.join("app-data/settings.json")), json!({}), "the mode is off in the settings of the app");
  let (_, output) = run_install(&home, &app, &["install", "--uninstall"]);
  assert_eq!((&output["hook_file"], &output["unattended_off"]), (&json!(null), &json!(false)), "{output}");

  // a file that is no JSON object stays, and the rest is installed
  std::fs::write(&settings, "{ \"model\": ").unwrap();
  let output = install_linked(&home, &app);
  assert!(skill_files(&home).iter().all(|file| Path::new(file).is_file()));
  let error = output["hook_error"].as_str().unwrap_or_default();
  assert!(
    error.starts_with(&format!("Cannot remove the hook of Unattended Mode from {}: it is no JSON object", settings.display())),
    "{output}"
  );
  assert_eq!(std::fs::read_to_string(&settings).unwrap(), "{ \"model\": ", "the file stays as it was");
}

#[cfg(unix)]
#[test_log::test]
fn a_file_in_the_way_is_refused() {
  let (home, app) = home_with_app();
  let home = std::fs::canonicalize(home.path()).unwrap();
  std::fs::create_dir_all(home.join(".local/bin")).unwrap();
  std::fs::write(home.join(".local/bin/brd"), "another brd").unwrap();

  let (exit_code, output) = run_install(&home, &app, &["install"]);
  assert_eq!((exit_code, &output["error"]["code"]), (4, &json!("install_refused")), "{output}");
  assert_eq!(std::fs::read_to_string(home.join(".local/bin/brd")).unwrap(), "another brd");

  // not on PATH: still installed, and the skill names the full path
  std::fs::remove_file(home.join(".local/bin/brd")).unwrap();
  let mut environment = environment(&home);
  environment.home = Some(home);
  environment.executable = Some(app);
  environment.path = Some("/usr/bin".into());
  let (exit_code, output) = run_json(&environment, &["install"]);
  assert_eq!((exit_code, &output["on_path"]), (0, &json!(false)), "{output}");
}

#[cfg(unix)]
#[test_log::test]
fn install_removes_the_legacy_bd_link_only_when_it_points_at_the_app() {
  let (home, app) = home_with_app();
  let home = std::fs::canonicalize(home.path()).unwrap();
  let legacy = legacy_link(&home, "bd");
  std::os::unix::fs::symlink(&app, &legacy).unwrap();

  let (exit_code, output) = run_install(&home, &app, &["install"]);
  assert_eq!(exit_code, 0, "{output}");
  assert_legacy_link_removed(&output, &legacy);
  assert_eq!(std::fs::read_link(home.join(".local/bin/brd")).unwrap(), app);
}

#[cfg(unix)]
#[test_log::test]
fn install_and_uninstall_leave_a_foreign_bd_file_alone() {
  let (home, app) = home_with_app();
  let home = std::fs::canonicalize(home.path()).unwrap();
  let legacy = legacy_link(&home, "bd");
  std::fs::write(&legacy, "beads").unwrap();

  assert_legacy_file_preserved(&home, &app, &legacy, "beads", &["install"]);
  assert_legacy_file_preserved(&home, &app, &legacy, "beads", &["install", "--uninstall"]);
}

/// On macOS and Linux the install links `~/.local/bin/brd-host` to the `brd-host` beside the app binary (the app bundle,
/// `/usr/bin` of a deb or rpm package), keeps a binary there that an upgrade wrote, and removes only its own symlink
#[cfg(unix)]
#[test_log::test]
fn install_links_the_brd_host_of_the_app_bundle_and_keeps_a_binary_there() {
  let (home, app) = home_with_app();
  let home = std::fs::canonicalize(home.path()).unwrap();
  let link = home.join(".local/bin/brd-host");
  let (exit_code, output) = run_install(&home, &app, &["install"]);
  assert_eq!((exit_code, &output["bd_host"]), (0, &json!(null)), "an app without brd-host: {output}");
  assert!(std::fs::symlink_metadata(&link).is_err(), "no symlink without a brd-host of the app");

  let brd_host = app.with_file_name("brd-host");
  std::fs::write(&brd_host, "brd-host").unwrap();
  let (exit_code, output) = run_install(&home, &app, &["install"]);
  assert_eq!((exit_code, &output["bd_host"]), (0, &json!(link.to_str().unwrap())), "{output}");
  assert_eq!(std::fs::read_link(&link).unwrap(), brd_host);

  let legacy = legacy_link(&home, "bd-host");
  let legacy_target = app.with_file_name("bd-host");
  std::os::unix::fs::symlink(&legacy_target, &legacy).unwrap();
  let (exit_code, output) = run_install(&home, &app, &["install"]);
  assert_eq!(exit_code, 0, "{output}");
  assert_legacy_link_removed(&output, &legacy);

  let (exit_code, output) = run_install(&home, &app, &["install", "--uninstall"]);
  assert_eq!((exit_code, &output["bd_host"]), (0, &json!(link.to_str().unwrap())), "{output}");
  assert!(std::fs::symlink_metadata(&link).is_err(), "the symlink is removed");

  // a foreign old binary and the binary of an upgrade stay
  std::fs::write(&legacy, "foreign").unwrap();
  assert_legacy_file_preserved(&home, &app, &legacy, "foreign", &["install"]);
  assert_legacy_file_preserved(&home, &app, &legacy, "foreign", &["install", "--uninstall"]);

  std::fs::write(&link, "upgraded").unwrap();
  let (exit_code, output) = run_install(&home, &app, &["install"]);
  assert_eq!((exit_code, &output["bd_host"]), (0, &json!(link.to_str().unwrap())), "{output}");
  let (exit_code, output) = run_install(&home, &app, &["install", "--uninstall"]);
  assert_eq!((exit_code, &output["bd_host"]), (0, &json!(null)), "{output}");
  assert_eq!(std::fs::read_to_string(&link).unwrap(), "upgraded");
}

/// The command of the app's prompts: the installed link when it is this app's, else the app binary with `cli`, which
/// without `cli` would start the app
#[cfg(unix)]
#[test_log::test]
fn the_brd_command_is_the_link_to_this_app_or_the_app_with_cli() {
  let (home, app) = home_with_app();
  let home = std::fs::canonicalize(home.path()).unwrap();
  let mut environment = environment(&home);
  environment.home = Some(home.clone());
  environment.executable = Some(app.clone());

  let command = bd_command(&environment).unwrap();
  assert_eq!(
    command,
    BdCommand {
      program: app.clone(),
      subcommand: Some("cli")
    }
  );
  assert_eq!(command.display(), format!("{} cli", app.display()));
  let mut out = Vec::new();
  assert_eq!(crate::run_with(["help", "skill"].map(std::ffi::OsString::from), &environment, &mut out), 0);
  assert!(String::from_utf8(out).unwrap().contains(&format!("brd is `{} cli`", app.display())));

  // a link to another binary is not this app's brd
  let link = home.join(".local/bin/brd");
  std::fs::create_dir_all(link.parent().unwrap()).unwrap();
  std::os::unix::fs::symlink("/old/branch-deck", &link).unwrap();
  assert_eq!(bd_command(&environment).unwrap().subcommand, Some("cli"));
  std::fs::remove_file(&link).unwrap();
  std::os::unix::fs::symlink(&app, &link).unwrap();
  let command = bd_command(&environment).unwrap();
  assert_eq!(
    command,
    BdCommand {
      program: link.clone(),
      subcommand: None
    }
  );
  assert_eq!(command.for_shell(), link.display().to_string());

  // a path with a space or a quote is quoted for a POSIX shell
  let spaced = BdCommand {
    program: "/Applications/Branch Deck.app/Contents/MacOS/it's".into(),
    subcommand: Some("cli"),
  };
  assert_eq!(spaced.for_shell(), r"'/Applications/Branch Deck.app/Contents/MacOS/it'\''s' cli");

  // a binary named brd, e.g. a cargo build, is the CLI itself, also one with its version in the name: no `cli`
  for (name, subcommand) in [("brd", None), ("brd-8f9d28c54", None), ("brd-1.55.0", None), ("brdx", Some("cli"))] {
    let brd = home.join("target/debug").join(name);
    std::fs::create_dir_all(brd.parent().unwrap()).unwrap();
    std::fs::write(&brd, "brd").unwrap();
    environment.executable = Some(brd.clone());
    assert_eq!(bd_command(&environment).unwrap(), BdCommand { program: brd, subcommand }, "{name}");
  }
}

/// An `.AppImage` runs its binary from a mount under `/tmp` that goes when the app quits: the link goes to the `.AppImage` file
#[test_log::test]
fn the_link_target_is_the_appimage_not_its_mount() {
  let mounted = Path::new("/tmp/.mount_BranchXyz/usr/bin/branch-deck");
  let appimage = Path::new("/home/me/Applications/Branch-Deck.AppImage");
  assert_eq!(app_binary_path(mounted, Some(appimage)), appimage);
  assert_eq!(app_binary_path(mounted, None), mounted);
}

/// A translocated app (started from Downloads or a disk image) runs from a copy that goes when it quits
#[test_log::test]
fn a_translocated_app_is_refused() {
  let translocated = Path::new("/private/var/folders/x1/abc/T/AppTranslocation/6A1B-42/d/Branch Deck.app/Contents/MacOS/branch-deck");
  let error = refuse_temporary_location(translocated).unwrap_err();
  assert_eq!(
    (error.code, error.message.as_str()),
    (
      ErrorCode::InstallRefused,
      "Branch Deck runs from a temporary location: move it to Applications, then install the Agent CLI"
    )
  );
  refuse_temporary_location(Path::new("/Applications/Branch Deck.app/Contents/MacOS/branch-deck")).unwrap();
}

#[cfg(unix)]
#[test_log::test]
fn install_links_to_the_appimage() {
  let (home, app) = home_with_app();
  let home = std::fs::canonicalize(home.path()).unwrap();
  let appimage = home.join("Branch-Deck.AppImage");
  std::fs::write(&appimage, "appimage").unwrap();
  // the `brd-host` of the mount and a file beside the `.AppImage` get no symlink: the mount goes when the app quits
  std::fs::write(app.with_file_name("brd-host"), "brd-host").unwrap();
  std::fs::write(appimage.with_file_name("brd-host"), "brd-host").unwrap();
  let mut environment = environment(&home);
  environment.home = Some(home.clone());
  environment.executable = Some(app);
  environment.appimage = Some(appimage.clone());

  let (exit_code, output) = run_json(&environment, &["install"]);
  assert_eq!((exit_code, &output["brd"]), (0, &json!(home.join(".local/bin/brd").to_str().unwrap())), "{output}");
  assert_eq!(std::fs::read_link(home.join(".local/bin/brd")).unwrap(), appimage);
  assert_eq!(output["bd_host"], json!(null), "{output}");
  assert!(std::fs::symlink_metadata(home.join(".local/bin/brd-host")).is_err(), "no brd-host symlink for an AppImage");
}

/// The YAML of `text` as the IDE reads it: as JSON
fn read_yaml(text: &str) -> Value {
  serde_saphyr::from_str(text).unwrap()
}

#[test]
fn the_ide_app_file_is_the_example_of_the_contract_with_the_command_of_this_binary() {
  let example = std::fs::read_to_string(
    PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap_or_else(|| env!("CARGO_MANIFEST_DIR").into()))
      .join("../../docs/design/ide-embedding/protocol/examples/branch-deck.yaml"),
  )
  .unwrap();
  let mut expected = read_yaml(&example);
  let command = "/Applications/BranchDeck.app/Contents/MacOS/branch-deck";
  // the example names `ide` for each OS: the file of this binary has its command and the same arguments
  assert_eq!(expected["server"]["args"], json!({ "mac": ["ide"], "windows": ["ide"] }));
  expected["server"]["command"] = command.into();
  expected["server"]["args"] = json!(["ide"]);
  let text = ide_app_text(Path::new(command), &["ide"], IdeAppStyles::DEFAULT);
  assert_eq!(read_yaml(&text), expected);
  // the tool window has one frame, the main view, which switches Branches, Reviews and Landing itself: no tab of its
  // own, no title action; Activity opens as a window where the side panel has no room
  let views = &read_yaml(&text)["views"];
  assert_eq!(views["main"]["toolWindow"], json!({ "anchor": "bottom", "title": "Branch Deck" }));
  assert!(!text.contains("toolWindowTab"), "{text}");
  assert_eq!(views["activity"]["place"], "window");
  // the Settings window merges its row into the title bar of the IDE, as the desktop app draws it beside the traffic lights
  assert_eq!(
    read_yaml(&text)["views"]["settings"]["window"],
    json!({ "width": 880, "height": 640, "titleBar": "overlay" })
  );

  // a Windows path keeps its backslashes
  let windows = r"C:\Program Files\Branch Deck\branch-deck.exe";
  let file = read_yaml(&ide_app_text(Path::new(windows), &["ide"], IdeAppStyles::DEFAULT));
  assert_eq!((&file["server"]["command"], &file["server"]["args"]), (&windows.into(), &json!(["ide"])));
}

/// The IDE runs the bridge `branch-deck ide` with the app binary on every platform, Windows too (the GUI-subsystem
/// binary serves its stdio behind the pipes of the IDE); `brd mcp` only where no app binary is beside `brd`
#[test]
fn the_ide_runs_the_bridge_with_the_app_binary_on_every_platform_and_mcp_with_brd_alone() {
  assert_eq!(ide_app_args(Path::new("/Applications/BranchDeck.app/Contents/MacOS/branch-deck")), ["ide"]);
  assert_eq!(ide_app_args(Path::new(r"C:\Program Files\BranchDeck\branch-deck.exe")), ["ide"]);
  assert_eq!(ide_app_args(Path::new("/opt/branch-deck/brd")), ["mcp"]);
  // brd beside the app (brd.exe on Windows) names the app
  let (_dir, _home, mut environment) = app_in_new_home();
  let app = environment.executable.clone().unwrap();
  environment.executable = Some(app.with_file_name(if cfg!(windows) { "brd.exe" } else { "brd" }));
  std::fs::write(environment.executable.as_ref().unwrap(), "brd").unwrap();
  if cfg!(windows) {
    std::fs::write(app.with_file_name("branch-deck.exe"), "app").unwrap();
  }
  let named = ide_app_binary(&environment).unwrap();
  assert_eq!(named.file_stem().unwrap(), "branch-deck");
  let alone = tempfile::tempdir().unwrap();
  let brd = alone.path().join(if cfg!(windows) { "brd.exe" } else { "brd" });
  std::fs::write(&brd, "brd").unwrap();
  environment.executable = Some(brd);
  assert_eq!(ide_app_binary(&environment).unwrap().file_stem().unwrap(), "brd");
}

/// The app binary of Branch Deck in a new home directory, with `brd.exe` beside it, which Windows runs: the directory
/// that holds the home, the home and the environment of the binary
fn app_in_new_home() -> (TempDir, PathBuf, Environment) {
  let dir = tempfile::tempdir().unwrap();
  let home = std::fs::canonicalize(dir.path()).unwrap();
  let app = home.join("BranchDeck/branch-deck");
  std::fs::create_dir_all(app.parent().unwrap()).unwrap();
  std::fs::write(&app, "app").unwrap();
  std::fs::write(app.with_file_name("brd.exe"), "brd").unwrap();
  let mut environment = environment(&home);
  environment.home = Some(home.clone());
  environment.executable = Some(app);
  (dir, home, environment)
}

#[test]
fn installs_the_ide_app_for_this_binary_and_removes_it() {
  let (_dir, home, environment) = app_in_new_home();
  let target = ide_app_binary(&environment).unwrap();
  let apps = home.join(IDE_APPS_DIR);
  let file = apps.join("branch-deck.yaml");
  let icons = apps.join("icons");
  assert_eq!(ide_app_status(&environment), None);

  assert_eq!(install_ide_app(&environment).unwrap(), file.to_string_lossy());
  let text = std::fs::read_to_string(&file).unwrap();
  assert_eq!(text, ide_app_text(&target, &ide_app_args(&target), IdeAppStyles::DEFAULT));
  assert_eq!(read_yaml(&text)["server"]["command"], Value::from(target.to_string_lossy().into_owned()));
  for icon in ["branch-deck.svg", "branch-deck_dark.svg"] {
    assert!(std::fs::read_to_string(icons.join(icon)).unwrap().starts_with("<svg "), "{icon}");
  }
  let installed = IdeAppStatus {
    file: file.to_string_lossy().into_owned(),
    current: true,
  };
  assert_eq!(ide_app_status(&environment), Some(installed.clone()));
  assert_eq!(read_yaml(&text)["server"]["args"], json!(["ide"]), "the bridge, on every platform");

  // the file an earlier Branch Deck wrote for this binary (`cli mcp`, `mcp` on Windows) is not current, and stays as it
  // is until an install writes it anew
  let earlier = if cfg!(windows) { vec!["mcp"] } else { vec!["cli", "mcp"] };
  std::fs::write(&file, ide_app_text(&target, &earlier, IdeAppStyles::DEFAULT)).unwrap();
  assert_eq!(
    ide_app_status(&environment),
    Some(IdeAppStatus {
      current: false,
      ..installed.clone()
    })
  );
  assert_eq!(read_yaml(&std::fs::read_to_string(&file).unwrap())["server"]["args"], json!(earlier));

  // the file of another Branch Deck: an install writes it anew
  std::fs::write(&file, ide_app_text(Path::new("/old/branch-deck"), &["cli", "mcp"], IdeAppStyles::DEFAULT)).unwrap();
  assert_eq!(
    ide_app_status(&environment),
    Some(IdeAppStatus {
      current: false,
      ..installed.clone()
    })
  );
  install_ide_app(&environment).unwrap();
  assert_eq!(ide_app_status(&environment), Some(installed));

  // the icons of another app stay
  std::fs::write(icons.join("other.svg"), "<svg/>").unwrap();
  assert_eq!(uninstall_ide_app(&environment).unwrap(), Some(file.to_string_lossy().into_owned()));
  assert!(!file.exists());
  assert!(!icons.join("branch-deck.svg").exists() && !icons.join("branch-deck_dark.svg").exists());
  assert!(icons.join("other.svg").exists());
  assert_eq!(ide_app_status(&environment), None);
  assert_eq!(uninstall_ide_app(&environment).unwrap(), None);
}

#[test]
fn an_install_keeps_the_styles_the_user_set_in_the_ide_app_file() {
  let (_dir, home, environment) = app_in_new_home();
  let file = home.join(IDE_APPS_DIR).join("branch-deck.yaml");
  install_ide_app(&environment).unwrap();
  assert_eq!(read_yaml(&std::fs::read_to_string(&file).unwrap())["styles"], Value::from("neutral"));
  let current = Some(IdeAppStatus {
    file: file.to_string_lossy().into_owned(),
    current: true,
  });

  // the user sets the field in the file: it is still the file of this binary, and an install keeps the value
  for (line, styles) in [("styles: all", "all"), ("styles: \"none\"   # the page's own theme", "none")] {
    let text = std::fs::read_to_string(&file).unwrap();
    let before = text.lines().find(|it| it.starts_with("styles:")).unwrap().to_owned();
    std::fs::write(&file, text.replace(&before, line)).unwrap();
    // a comment on the line is no text that an install writes, so only the plain line is current before the install
    assert_eq!(ide_app_status(&environment).map(|status| status.current), Some(!line.contains('#')), "{line}");
    install_ide_app(&environment).unwrap();
    assert_eq!(read_yaml(&std::fs::read_to_string(&file).unwrap())["styles"], Value::from(styles), "{line}");
    assert_eq!(ide_app_status(&environment), current, "{line}");
  }

  // a value that Air does not know: an install writes the default
  let text = std::fs::read_to_string(&file).unwrap().replace("styles: none", "styles: blue");
  std::fs::write(&file, text).unwrap();
  assert_eq!(ide_app_status(&environment).map(|status| status.current), Some(false));
  install_ide_app(&environment).unwrap();
  assert_eq!(read_yaml(&std::fs::read_to_string(&file).unwrap())["styles"], Value::from("neutral"));
  assert_eq!(ide_app_status(&environment), current);
}
