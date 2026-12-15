use super::agent_skills::skill_dirs;
use pretty_assertions::assert_eq;
use std::fs;

#[test]
fn junie_is_only_included_when_its_configuration_directory_exists() {
  let home = tempfile::tempdir().expect("a temporary home");
  let claude = home.path().join(".claude/skills");
  let agents = home.path().join(".agents/skills");
  let junie = home.path().join(".junie/skills");

  assert_eq!(skill_dirs(home.path()), [claude.clone(), agents.clone()]);
  assert!(!home.path().join(".junie").exists(), "skill discovery does not create Junie's configuration");

  fs::create_dir_all(home.path().join(".junie")).expect("Junie's configuration directory");
  assert_eq!(skill_dirs(home.path()), [claude, agents, junie]);
}
