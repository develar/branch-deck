use std::path::{Path, PathBuf};

/// The user skill directories of the agents installed for this home. Junie is included only when configured.
pub fn skill_dirs(home: &Path) -> Vec<PathBuf> {
  let mut dirs = vec![home.join(".claude/skills"), home.join(".agents/skills")];
  if home.join(".junie").is_dir() {
    dirs.push(home.join(".junie/skills"));
  }
  dirs
}

/// The `extensions/` of each Pi of this home, of its distribution `junie-pi` too: only where its agent directory exists
pub fn pi_extension_dirs(home: &Path) -> Vec<PathBuf> {
  [".pi/agent", ".junie-pi/agent"]
    .into_iter()
    .map(|dir| home.join(dir))
    .filter(|dir| dir.is_dir())
    .map(|dir| dir.join("extensions"))
    .collect()
}
