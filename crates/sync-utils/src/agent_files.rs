//! The files an install writes into a directory of its own for an agent: the skill of brd-host, a Pi extension. A marker in
//! the directory lists the SHA-256 of each file as the install wrote it, in the format of `shasum -a 256`. So an install
//! tells a copy of another build, which it replaces, from a copy with local edits, which it keeps. The build of a copy
//! is the SHA-256 of its marker. Two builds have no order: the copy of the running binary always wins

use crate::fs_retry;
use sha2::{Digest as _, Sha256};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::Path;

/// The file that Pi loads from a directory of `extensions/`
pub const PI_ENTRY: &str = "index.ts";

/// The directory of the references in a skill directory
const REFERENCES: &str = "references/";

/// The suffix of a file while it is written. The rename gives it its name
const PART: &str = ".part";

/// The hex digits of a build in an answer
const BUILD_DIGITS: usize = 12;

/// The files of a build: the name of its marker, and each path with its text
#[derive(Debug, PartialEq, Eq)]
pub struct Bundle {
  pub marker: &'static str,
  pub files: &'static [(&'static str, &'static str)],
}

/// The copy in a directory
#[derive(Debug, PartialEq, Eq)]
pub enum Found {
  /// No file and no marker
  Missing,
  /// The files of this build
  Current,
  /// The files of another build, as its marker lists them: the paths of that build, and the build
  Other { paths: Vec<String>, build: String },
  /// Files that differ from their marker, or files without a marker. The text names them
  Edited(String),
}

impl Bundle {
  /// The build: the first hex digits of the SHA-256 of its marker
  #[must_use]
  pub fn build(&self) -> String {
    build_of(self.marker_text().as_bytes())
  }

  /// The copy in `dir`. The files of this build with their text count as current, with a marker or without one
  ///
  /// # Errors
  /// A file that cannot be read
  pub fn found_in(&self, dir: &Path) -> io::Result<Found> {
    let mut present = false;
    let mut current = true;
    for (path, text) in self.files {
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
    let marker_name = self.marker;
    let Some(bytes) = read(&dir.join(marker_name))? else {
      return Ok(if present { Found::Edited(format!("no {marker_name}")) } else { Found::Missing });
    };
    let marker = parse_marker(&String::from_utf8_lossy(&bytes));
    if marker.is_empty() {
      return Ok(Found::Edited(format!("{marker_name} lists no file")));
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
  #[must_use]
  pub fn marked(&self, dir: &Path) -> Vec<String> {
    fs::read_to_string(dir.join(self.marker)).map_or_else(|_| Vec::new(), |marker| parse_marker(&marker).into_keys().collect())
  }

  /// Writes the files of this build, then the marker, each through a part file beside it. Removes each path of `old`
  /// that this build lacks
  ///
  /// # Errors
  /// A file that cannot be written or removed
  pub fn write(&self, dir: &Path, old: &[String]) -> io::Result<()> {
    for (path, text) in self.files {
      write_whole(&dir.join(path), text.as_bytes())?;
    }
    for path in old {
      if self.files.iter().all(|(own, _)| own != path) {
        remove(&dir.join(path))?;
      }
    }
    write_whole(&dir.join(self.marker), self.marker_text().as_bytes())
  }

  /// Removes the files `paths` and the marker, then `dir` when nothing else is in it
  ///
  /// # Errors
  /// A file that cannot be removed
  pub fn remove(&self, dir: &Path, paths: &[String]) -> io::Result<()> {
    for path in paths.iter().map(String::as_str).chain([self.marker]) {
      remove(&dir.join(path))?;
    }
    // a file of the user keeps its directory
    let _ = fs_retry::remove_dir(dir.join(REFERENCES));
    let _ = fs_retry::remove_dir(dir);
    Ok(())
  }

  /// The marker of this build: one line `<sha256>  <path>` per file
  fn marker_text(&self) -> String {
    self.files.iter().fold(String::new(), |mut marker, (path, text)| {
      let _ = writeln!(marker, "{}  {path}", sha256_of(text.as_bytes()));
      marker
    })
  }
}

fn build_of(marker: &[u8]) -> String {
  let mut build = sha256_of(marker);
  build.truncate(BUILD_DIGITS);
  build
}

/// The lines `<sha256>  <path>` of a marker, by path. A line of another shape, or a path that no file of a bundle can have,
/// counts as no line
fn parse_marker(text: &str) -> BTreeMap<String, String> {
  text
    .lines()
    .filter_map(|line| line.split_once("  "))
    .filter(|(sha256, path)| sha256.len() == 64 && is_bundle_path(path))
    .map(|(sha256, path)| (path.to_owned(), sha256.to_owned()))
    .collect()
}

/// Whether a path can name a file of a bundle: `SKILL.md`, `<name>.ts` or `references/<name>.md`, with a name of ASCII letters,
/// digits, `.`, `_` and `-` that does not start with a dot
fn is_bundle_path(path: &str) -> bool {
  if path == "SKILL.md" {
    return true;
  }
  path
    .strip_suffix(".ts")
    .or_else(|| path.strip_prefix(REFERENCES).and_then(|name| name.strip_suffix(".md")))
    .is_some_and(|stem| !stem.is_empty() && !stem.starts_with('.') && stem.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-')))
}

fn sha256_of(bytes: &[u8]) -> String {
  Sha256::digest(bytes).iter().fold(String::with_capacity(64), |mut text, byte| {
    let _ = write!(text, "{byte:02x}");
    text
  })
}

/// The bytes of `path`, or `None` when it is missing
fn read(path: &Path) -> io::Result<Option<Vec<u8>>> {
  match fs::read(path) {
    Ok(bytes) => Ok(Some(bytes)),
    Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
    Err(error) => Err(error),
  }
}

fn remove(path: &Path) -> io::Result<()> {
  match fs_retry::remove_file(path) {
    Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
    _ => Ok(()),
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
