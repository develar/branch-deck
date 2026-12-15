use std::path::{Path, PathBuf};

/// The user skill directories of the agents installed for this home. Junie is included only when configured.
pub fn skill_dirs(home: &Path) -> Vec<PathBuf> {
  let mut dirs = vec![home.join(".claude/skills"), home.join(".agents/skills")];
  if home.join(".junie").is_dir() {
    dirs.push(home.join(".junie/skills"));
  }
  dirs
}
