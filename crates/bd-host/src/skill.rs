//! The agent skill of brd-host (openspec/specs/cli/host/spec.md, "version, schema, skill"): `skill/SKILL.md`, the spec and the
//! design doc of this build, which `brd-host skill install` writes into the agent skill directories under the user's
//! home. The binary carries the files, so the install works outside this repository. The same install writes the Pi
//! extension `pi/index.ts` into the extension directory of each Pi of the user.
//!
//! The marker `.brd-host-skill.sha256` in the directory lists the SHA-256 of each file as the install wrote it, in
//! the format of `shasum -a 256`. So an install tells a copy of another build, which it replaces, from a copy with
//! local edits, which it keeps unless `--force`. The build of a copy is the SHA-256 of its marker. Two builds have no
//! order: the copy of the running binary always wins

use host_link::digest::{Sha256, is_sha256};
use host_link::refusal::{Code, Refusal};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use sync_utils::agent_skills::skill_dirs;
use sync_utils::fs_retry;

/// What an install writes into a directory of its own: the name in the messages, and each path with its text of this build
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Bundle {
  name: &'static str,
  files: &'static [(&'static str, &'static str)],
}

static SKILL_BUNDLE: Bundle = Bundle {
  name: "skill",
  files: &[
    ("SKILL.md", SKILL),
    ("references/spec.md", include_str!("../../../openspec/specs/cli/host/spec.md")),
    ("references/design.md", include_str!("../../../docs/design/host-runs.md")),
  ],
};

/// The Pi extension that wakes a session at the end of a run
static PI_BUNDLE: Bundle = Bundle {
  name: "Pi extension",
  files: &[(PI_ENTRY, include_str!("../pi/index.ts"))],
};

/// The file that Pi loads from a directory of `extensions/`
const PI_ENTRY: &str = "index.ts";

/// The agent directories of Pi and of its distribution `junie-pi` under the home, which hold `extensions/`
const PI_AGENT_DIRS: [&str; 2] = [".pi/agent", ".junie-pi/agent"];

/// The marker of an installed copy
const MARKER: &str = ".brd-host-skill.sha256";

/// The directory of the references in the skill directory
const REFERENCES: &str = "references/";

/// The suffix of a file while it is written. The rename gives it its name
const PART: &str = ".brd-host-part";

/// The hex digits of a build in an answer
const BUILD_DIGITS: usize = 12;

/// The text of `SKILL.md` of this build
pub(crate) const SKILL: &str = include_str!("../skill/SKILL.md");

/// A directory of an install and what it gets
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Target {
  dir: PathBuf,
  bundle: &'static Bundle,
}

impl Target {
  pub(crate) const fn skill(dir: PathBuf) -> Self {
    Self { dir, bundle: &SKILL_BUNDLE }
  }

  const fn pi(dir: PathBuf) -> Self {
    Self { dir, bundle: &PI_BUNDLE }
  }
}

/// The directories of the user: the skill directories, Junie only when `~/.junie` exists as a directory, and the
/// extension directory of each Pi whose agent directory exists
pub(crate) fn user_targets() -> Option<Vec<Target>> {
  std::env::home_dir().filter(|home| !home.as_os_str().is_empty()).map(|home| user_targets_at(&home))
}

fn user_targets_at(home: &Path) -> Vec<Target> {
  let skills = skill_dirs(home).into_iter().map(|dir| Target::skill(dir.join("brd-host")));
  let agents = PI_AGENT_DIRS.iter().map(|dir| home.join(dir)).filter(|dir| dir.is_dir());
  skills.chain(agents.map(|dir| Target::pi(dir.join("extensions/brd-host-wake")))).collect()
}

/// The build of a bundle of this binary: the first hex digits of the SHA-256 of its marker
fn build(bundle: &Bundle) -> String {
  build_of(marker_text(bundle).as_bytes())
}

/// What an install did
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Installed {
  /// The directory had no copy
  Fresh,
  /// The directory had an unedited copy of the build that this field names
  Replaced(String),
  /// The directory had a copy with local edits, and the install had `force`
  ReplacedEdited,
  /// The directory has the files of this build
  Current,
}

/// The copy in a directory
#[derive(Debug, PartialEq, Eq)]
enum Found {
  /// No file and no marker
  Missing,
  /// The files of this build
  Current,
  /// The files of another build, as its marker lists them: the paths of that build, and the build
  Other { paths: Vec<String>, build: String },
  /// Files that differ from their marker, or files without a marker. The text names them
  Edited(String),
}

/// Writes the files of this build into the directory. A copy with local edits refuses with `skill_edited`, unless `force`
pub(crate) fn install(target: &Target, force: bool) -> Result<Installed, Refusal> {
  match found_in(target).map_err(|error| file_refusal(target, &error))? {
    Found::Current => Ok(Installed::Current),
    Found::Missing => write(target, &[]).map(|()| Installed::Fresh),
    Found::Other { paths, build } => write(target, &paths).map(|()| Installed::Replaced(build)),
    Found::Edited(_) if force => write(target, &marked(&target.dir)).map(|()| Installed::ReplacedEdited),
    Found::Edited(edits) => Err(Refusal::new(Code::SkillEdited, edited_text(target, &edits))),
  }
}

/// Attempts an install in every selected directory, so an edited copy does not block the others.
pub(crate) fn install_all(targets: &[Target], force: bool) -> Vec<(&Target, Result<Installed, Refusal>)> {
  targets.iter().map(|target| (target, install(target, force))).collect()
}

/// Replaces a copy of another build in the directory with the one of this build, for `brd-host upgrade`. A missing copy stays
/// missing, and a copy with local edits stays. Answers the line to say, or `None` when nothing changed
pub(crate) fn refresh(target: &Target) -> Option<String> {
  let Target { dir, bundle } = target;
  match found_in(target) {
    Ok(Found::Missing | Found::Current) => None,
    Ok(Found::Other { paths, build: old }) => Some(write(target, &paths).map_or_else(
      |refusal| warning(&refusal.message),
      |()| format!("brd-host: replaced the {} of build {old} with build {} in {}", bundle.name, build(bundle), dir.display()),
    )),
    Ok(Found::Edited(edits)) => Some(format!("brd-host: {}", edited_text(target, &edits))),
    Err(error) => Some(warning(&file_refusal(target, &error).message)),
  }
}

/// Refreshes each selected directory without installing a missing copy.
pub(crate) fn refresh_all(targets: &[Target]) -> Vec<String> {
  targets.iter().filter_map(refresh).collect()
}

/// The answer of `brd-host skill install`
pub(crate) fn installed_text(target: &Target, installed: &Installed) -> String {
  let (dir, name, build) = (target.dir.display(), target.bundle.name, build(target.bundle));
  match installed {
    Installed::Fresh => format!("installed the brd-host {name} of build {build} in {dir}"),
    Installed::Replaced(old) => format!("replaced the brd-host {name} of build {old} with build {build} in {dir}"),
    Installed::ReplacedEdited => format!("replaced the edited brd-host {name} with build {build} in {dir}"),
    Installed::Current => format!("the brd-host {name} of build {build} in {dir} is current"),
  }
}

fn edited_text(target: &Target, edits: &str) -> String {
  format!(
    "the {} in {} has local edits ({edits}), so it stays; `brd-host skill install --force` replaces it",
    target.bundle.name,
    target.dir.display()
  )
}

fn warning(message: &str) -> String {
  format!("brd-host: warning: {message}")
}

fn file_refusal(target: &Target, error: &io::Error) -> Refusal {
  Refusal::new(
    Code::Config,
    format!("cannot read or write the {} in {}: {error}", target.bundle.name, target.dir.display()),
  )
}

/// The copy in the directory. The files of this build with their text count as current, with a marker or without one
fn found_in(Target { dir, bundle }: &Target) -> io::Result<Found> {
  let mut present = false;
  let mut current = true;
  for (path, text) in bundle.files {
    match read(&dir.join(path))? {
      Some(bytes) => {
        present = true;
        current &= bytes == text.as_bytes();
      }
      None => current = false,
    }
  }
  if current {
    return Ok(Found::Current);
  }
  let Some(bytes) = read(&dir.join(MARKER))? else {
    return Ok(if present { Found::Edited(format!("no {MARKER}")) } else { Found::Missing });
  };
  let marker = parse_marker(&String::from_utf8_lossy(&bytes));
  if marker.is_empty() {
    return Ok(Found::Edited(format!("{MARKER} lists no file")));
  }
  let mut edited = Vec::new();
  for (path, sha256) in &marker {
    match read(&dir.join(path))? {
      Some(bytes) if sha256_of(&bytes) == *sha256 => {}
      Some(_) => edited.push(path.clone()),
      None => edited.push(format!("{path} is missing")),
    }
  }
  if !edited.is_empty() {
    return Ok(Found::Edited(edited.join(", ")));
  }
  Ok(Found::Other {
    paths: marker.into_keys().collect(),
    build: build_of(&bytes),
  })
}

/// The paths that the marker of `dir` lists. None without a readable marker
fn marked(dir: &Path) -> Vec<String> {
  fs::read_to_string(dir.join(MARKER)).map_or_else(|_| Vec::new(), |marker| parse_marker(&marker).into_keys().collect())
}

/// The marker of this build: one line `<sha256>  <path>` per file
fn marker_text(bundle: &Bundle) -> String {
  bundle.files.iter().fold(String::new(), |mut marker, (path, text)| {
    let _ = writeln!(marker, "{}  {path}", sha256_of(text.as_bytes()));
    marker
  })
}

fn build_of(marker: &[u8]) -> String {
  let mut build = sha256_of(marker);
  build.truncate(BUILD_DIGITS);
  build
}

/// Writes the files of this build, then the marker, each through a part file beside it. Removes each path of `old`
/// that this build lacks
fn write(target: &Target, old: &[String]) -> Result<(), Refusal> {
  let Target { dir, bundle } = target;
  let refusal = |error: io::Error| file_refusal(target, &error);
  for (path, text) in bundle.files {
    write_whole(&dir.join(path), text.as_bytes()).map_err(refusal)?;
  }
  for path in old {
    if bundle.files.iter().all(|(own, _)| own != path) {
      match fs_retry::remove_file(dir.join(path)) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(refusal(error)),
      }
    }
  }
  write_whole(&dir.join(MARKER), marker_text(bundle).as_bytes()).map_err(refusal)
}

/// The lines `<sha256>  <path>` of a marker, by path. A line of another shape, or a path that no file of a bundle can have,
/// counts as no line
fn parse_marker(text: &str) -> BTreeMap<String, String> {
  text
    .lines()
    .filter_map(|line| line.split_once("  "))
    .filter(|(sha256, path)| is_sha256(sha256) && is_skill_path(path))
    .map(|(sha256, path)| (path.to_owned(), sha256.to_owned()))
    .collect()
}

/// Whether a path can name a file of a bundle: `SKILL.md`, `index.ts`, or `references/<name>.md` with a name of ASCII letters,
/// digits, `.`, `_` and `-` that does not start with a dot
fn is_skill_path(path: &str) -> bool {
  if path == "SKILL.md" || path == PI_ENTRY {
    return true;
  }
  path
    .strip_prefix(REFERENCES)
    .and_then(|name| name.strip_suffix(".md"))
    .is_some_and(|stem| !stem.is_empty() && !stem.starts_with('.') && stem.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-')))
}

fn sha256_of(bytes: &[u8]) -> String {
  let mut digest = Sha256::default();
  digest.update(bytes);
  digest.hex()
}

/// The bytes of `path`, or `None` when it is missing
fn read(path: &Path) -> io::Result<Option<Vec<u8>>> {
  match fs::read(path) {
    Ok(bytes) => Ok(Some(bytes)),
    Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
    Err(error) => Err(error),
  }
}

fn write_whole(path: &Path, bytes: &[u8]) -> io::Result<()> {
  if let Some(parent) = path.parent() {
    fs::create_dir_all(parent)?;
  }
  let mut part = path.as_os_str().to_owned();
  part.push(PART);
  fs::write(&part, bytes)?;
  fs_retry::rename(&part, path)
}

#[cfg(test)]
#[path = "skill_test.rs"]
mod skill_test;
