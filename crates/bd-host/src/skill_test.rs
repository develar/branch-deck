use pretty_assertions::assert_eq;
use std::fs;

use super::*;

/// A copy of another build in `dir`: its own files with their marker. Answers its build
fn install_other(dir: &Path, files: &[(&str, &str)]) -> String {
  let mut marker = String::new();
  for (path, text) in files {
    write_whole(&dir.join(path), text.as_bytes()).expect("written");
    let _ = writeln!(marker, "{}  {path}", sha256_of(text.as_bytes()));
  }
  write_whole(&dir.join(MARKER), marker.as_bytes()).expect("written");
  build_of(marker.as_bytes())
}

fn text(dir: &Path, path: &str) -> String {
  fs::read_to_string(dir.join(path)).expect("readable")
}

#[test]
fn junie_is_only_included_when_its_configuration_directory_exists() {
  let home = tempfile::tempdir().expect("a temporary home");
  let claude = home.path().join(".claude/skills/brd-host");
  let agents = home.path().join(".agents/skills/brd-host");
  let junie = home.path().join(".junie/skills/brd-host");

  let skills = [claude, agents, junie].map(Target::skill);
  assert_eq!(user_targets_at(home.path()), skills[..2]);
  assert!(!home.path().join(".junie").exists(), "skill discovery does not create Junie's configuration");

  fs::create_dir_all(home.path().join(".junie")).expect("Junie's configuration directory");
  assert_eq!(user_targets_at(home.path()), skills);
}

/// Each Pi whose agent directory exists gets the extension beside its own ones, and a later build replaces it
#[test]
fn a_pi_with_an_agent_directory_gets_the_extension() {
  let home = tempfile::tempdir().expect("a temporary home");
  fs::create_dir_all(home.path().join(".junie-pi/agent/extensions")).expect("the directory of junie-pi");
  let targets = user_targets_at(home.path());
  let pi = Target::pi(home.path().join(".junie-pi/agent/extensions/brd-host-wake"));
  assert_eq!(targets.last(), Some(&pi));
  assert_eq!(targets.len(), 3, "a Pi without an agent directory gets nothing: {targets:?}");

  assert_eq!(install(&pi, false), Ok(Installed::Fresh));
  assert_eq!(text(&pi.dir, "index.ts"), PI_BUNDLE.files[0].1);
  assert!(!pi.dir.join("SKILL.md").exists());

  let old = install_other(&pi.dir, &[("index.ts", "old")]);
  assert_eq!(
    refresh(&pi),
    Some(format!(
      "brd-host: replaced the Pi extension of build {old} with build {} in {}",
      build(&PI_BUNDLE),
      pi.dir.display()
    ))
  );
  assert_eq!(text(&pi.dir, "index.ts"), PI_BUNDLE.files[0].1);
}

#[test]
fn install_attempts_every_agent_directory_after_an_edited_copy() {
  let home = tempfile::tempdir().expect("a temporary home");
  fs::create_dir_all(home.path().join(".junie")).expect("Junie's configuration directory");
  let targets = user_targets_at(home.path());
  fs::create_dir_all(&targets[0].dir).expect("Claude skill directory");
  fs::write(targets[0].dir.join("SKILL.md"), "my own words").expect("edited skill");

  let results = install_all(&targets, false);

  assert_eq!(results.len(), 3);
  assert!(matches!(&results[0].1, Err(refusal) if refusal.code == Code::SkillEdited));
  assert_eq!(results[1].1, Ok(Installed::Fresh));
  assert_eq!(results[2].1, Ok(Installed::Fresh));
  assert_eq!(text(&targets[0].dir, "SKILL.md"), "my own words");
  assert_eq!(text(&targets[1].dir, "SKILL.md"), SKILL);
  assert_eq!(text(&targets[2].dir, "SKILL.md"), SKILL);
}

#[test]
fn refresh_updates_each_agent_directory() {
  let home = tempfile::tempdir().expect("a temporary home");
  fs::create_dir_all(home.path().join(".junie")).expect("Junie's configuration directory");
  let targets = user_targets_at(home.path());
  for target in &targets {
    install_other(&target.dir, &[("SKILL.md", "old")]);
  }

  let said = refresh_all(&targets);

  assert_eq!(said.len(), 3);
  for target in &targets {
    assert_eq!(text(&target.dir, "SKILL.md"), SKILL);
  }
}

/// A fresh install writes each file and the marker; an install of another build replaces it and removes the files of
/// that build only; a copy with local edits refuses with `skill_edited`, and `--force` replaces it
#[test]
fn skill_install_replaces_a_copy_of_another_build_and_keeps_local_edits() {
  let home = tempfile::tempdir().expect("a temporary directory");
  let dir = home.path().join("skills/brd-host");
  assert_eq!(install(&Target::skill(dir.clone()), false), Ok(Installed::Fresh));
  for (path, expected) in SKILL_BUNDLE.files {
    assert_eq!(text(&dir, path), *expected, "{path}");
  }
  let marker = text(&dir, MARKER);
  assert_eq!(marker.lines().count(), SKILL_BUNDLE.files.len(), "{marker}");
  assert!(marker.starts_with(&format!("{}  SKILL.md\n", sha256_of(SKILL.as_bytes()))), "{marker}");
  assert_eq!(install(&Target::skill(dir.clone()), false), Ok(Installed::Current));

  let other = home.path().join("other");
  let old = install_other(&other, &[("SKILL.md", "old"), ("references/gone.md", "old reference")]);
  fs::write(other.join("notes.md"), "mine").expect("written");
  assert_ne!(old, build(&SKILL_BUNDLE));
  assert_eq!(install(&Target::skill(other.clone()), false), Ok(Installed::Replaced(old)));
  assert_eq!(text(&other, "SKILL.md"), SKILL);
  assert!(!other.join("references/gone.md").exists(), "the file of the old build stays");
  assert_eq!(text(&other, "notes.md"), "mine", "a file of the user goes");

  fs::write(dir.join("SKILL.md"), "my own words").expect("written");
  let refusal = install(&Target::skill(dir.clone()), false).expect_err("refused");
  assert_eq!(refusal.code, Code::SkillEdited);
  assert!(refusal.message.contains("local edits (SKILL.md)"), "{}", refusal.message);
  assert!(refusal.message.contains("`brd-host skill install --force`"), "{}", refusal.message);
  assert_eq!(text(&dir, "SKILL.md"), "my own words");
  assert_eq!(install(&Target::skill(dir.clone()), true), Ok(Installed::ReplacedEdited));
  assert_eq!(text(&dir, "SKILL.md"), SKILL);
}

#[test]
fn a_copy_without_a_marker_or_with_a_missing_file_counts_as_edited() {
  let home = tempfile::tempdir().expect("a temporary directory");
  let dir = home.path();
  fs::write(dir.join("SKILL.md"), "written by hand").expect("written");
  let refusal = install(&Target::skill(dir.to_owned()), false).expect_err("refused");
  assert!(refusal.message.contains(&format!("no {MARKER}")), "{}", refusal.message);

  install(&Target::skill(dir.to_owned()), true).expect("installed");
  fs::remove_file(dir.join("references/design.md")).expect("removed");
  let refusal = install(&Target::skill(dir.to_owned()), false).expect_err("refused");
  assert!(refusal.message.contains("references/design.md is missing"), "{}", refusal.message);
}

#[test]
fn a_marker_path_that_no_skill_file_can_have_counts_as_no_line() {
  let sha256 = "a".repeat(64);
  let paths = [
    "SKILL.md",
    "references/spec.md",
    "index.ts",
    "../escape.md",
    "/abs.md",
    "C:x.md",
    "references/../x.md",
    "references/.hidden.md",
    "references/a/b.md",
    "references/a\\b.md",
    "references/.md",
    "notes.md",
    "references/spec.txt",
  ];
  let marker: String = paths.iter().map(|path| format!("{sha256}  {path}\n")).chain(["not a line\n".to_owned()]).collect();
  assert_eq!(parse_marker(&marker).into_keys().collect::<Vec<_>>(), ["SKILL.md", "index.ts", "references/spec.md"]);
}

/// The refresh of `brd-host upgrade` replaces only an unedited copy of another build, and installs no missing one
#[test]
fn a_refresh_replaces_only_an_unedited_copy_of_another_build() {
  let home = tempfile::tempdir().expect("a temporary directory");
  let dir = home.path().join("brd-host");
  assert_eq!(refresh(&Target::skill(dir.clone())), None);
  assert!(!dir.exists(), "a refresh installs a missing skill");

  let old = install_other(&dir, &[("SKILL.md", "old")]);
  assert_eq!(
    refresh(&Target::skill(dir.clone())),
    Some(format!(
      "brd-host: replaced the skill of build {old} with build {} in {}",
      build(&SKILL_BUNDLE),
      dir.display()
    ))
  );
  assert_eq!(text(&dir, "SKILL.md"), SKILL);
  assert_eq!(refresh(&Target::skill(dir.clone())), None);

  fs::write(dir.join("SKILL.md"), "my own words").expect("written");
  let said = refresh(&Target::skill(dir.clone())).expect("a line");
  assert!(said.starts_with("brd-host: the skill in "), "{said}");
  assert!(said.contains("local edits (SKILL.md)"), "{said}");
  assert_eq!(text(&dir, "SKILL.md"), "my own words");
}

/// The frontmatter that an agent harness reads, as YAML that a strict parser reads (#287): the name of the directory
/// and a description within the budget of 160 bytes, both strings
#[test]
fn the_skill_names_itself_bd_host_with_a_short_description() {
  let skill = SKILL.replace("\r\n", "\n");
  let block = skill
    .strip_prefix("---\n")
    .and_then(|rest| rest.split_once("\n---\n"))
    .map(|(block, _)| block)
    .expect("a frontmatter");
  let fields: BTreeMap<String, String> = serde_saphyr::from_str(block).unwrap_or_else(|error| panic!("the frontmatter is no YAML: {error}\n{block}"));
  assert_eq!(fields.keys().map(String::as_str).collect::<Vec<_>>(), ["description", "name"]);
  assert_eq!(fields["name"], "brd-host");
  let description = &fields["description"];
  assert!(!description.is_empty() && description.len() <= 160, "{} bytes: {description}", description.len());
}
