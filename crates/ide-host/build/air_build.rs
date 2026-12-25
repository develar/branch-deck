//! The Air build of the page as the build script of ide-host reads it (`build.rs`), a module of its own so that its
//! test (`src/air_build_test.rs`) runs it against builds replaced while it reads them.
//!
//! Each build of the page (`vite build --mode air`, the plugin `airBuild` of vite.config.ts) goes into a directory of
//! its own, `target/dist-air.builds/<time>-<pid>/`, written once; `dist-air` is a link to the newest, replaced by one
//! rename of a new link (a junction on Windows, removed first), and every publish touches `air-build.stamp` of the
//! crate. The build script resolves the link once and copies the files of that build into `OUT_DIR`, whose copies
//! rustc reads: a build of the page beside a cargo build (the global setup of the e2e tests beside nextest, clippy or
//! the e2e server) never gives it half a build. A publish removes an old build by moving it aside with one rename first
//! (`removed-<name>`), so a copy that finds its build still at its path once it is done read every file of it.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The prefix of the link a publish creates beside the builds before it renames it into the place of `dist-air`: one
/// there while `dist-air` is missing is a publish between its two steps (Windows), which the copy waits for
pub(crate) const PUBLISH_LINK_PREFIX: &str = "link-";

/// How long a copy waits between two attempts: the next build is moved in at once, not written meanwhile
const ATTEMPT_WAIT: Duration = Duration::from_millis(25);

/// How old a publish link may be (`link-<pid>-<time in ms>`): one older is of a publish that stopped between its two
/// steps, which no copy waits for; the next publish removes it (`STALE_LINK_MS` of `scripts/air-dist.mjs`, the same)
const STALE_PUBLISH_LINK: Duration = Duration::from_secs(60);

/// The paths the build script reruns on: the stamp, which every publish touches and which is in the repository, so the
/// script never reruns on every build while no build of the page is there; and the build itself when there is one, so
/// a build of the page in place (a directory, as `BRANCH_DECK_AIR_DIST` may name) is read again too
pub(crate) fn rerun_paths(dist: &Path, stamp: &Path) -> Vec<PathBuf> {
  let mut paths = vec![stamp.to_path_buf()];
  if dist.is_dir() {
    paths.push(dist.to_path_buf());
  }
  paths
}

/// The files of the build `dist` names copied into `copies`, by their path in it, sorted; none without a build (none
/// yet, a link to a build `cargo clean` removed, or the link of a publish that stopped between its steps a minute ago).
/// The link is resolved once, so the copy is of one build. A build is written once and leaves its path only by one
/// rename aside, before its files are removed, so one still at its path after the copy was whole for every read of it;
/// one gone from it (pruned, or a build in place moved aside) or whose files went while they were copied (a directory
/// written in place), and a `dist` missing while a fresh publish link waits in `builds`, are copied again after a short
/// wait, for at most `patience`
pub(crate) fn copy_build(dist: &Path, builds: &Path, copies: &Path, patience: Duration) -> Result<Vec<(String, PathBuf)>, String> {
  let deadline = Instant::now() + patience;
  loop {
    remove_copies(copies)?;
    let attempt = match std::fs::canonicalize(dist) {
      Ok(root) if root.is_dir() => copy_tree(&root, copies).and_then(|files| {
        seam::copied(&root);
        still_in_place(&root).map(|()| files)
      }),
      Ok(_) => return Ok(Vec::new()),
      Err(error) if error.kind() == ErrorKind::NotFound && !publishing(builds) => return Ok(Vec::new()),
      Err(error) => Err(error),
    };
    match attempt {
      Ok(mut files) => {
        files.sort();
        return Ok(files);
      }
      // any error: macOS answers EINVAL, not ENOENT, for a link that a publish replaces while it is resolved
      Err(_) if Instant::now() < deadline => std::thread::sleep(ATTEMPT_WAIT),
      Err(error) => return Err(format!("cannot copy the Air build {}: {error}; `pnpm build:air` builds it again", dist.display())),
    }
  }
}

/// The build `root` is still at its path, as it was when its copy began: else (pruned, or `dist-air` of a build in place
/// moved aside and its path now the link to another) the copy may lack files removed while it read them
fn still_in_place(root: &Path) -> std::io::Result<()> {
  match std::fs::canonicalize(root) {
    Ok(path) if path == root => Ok(()),
    Ok(_) => Err(std::io::Error::new(ErrorKind::NotFound, "the build went while it was copied")),
    Err(error) => Err(error),
  }
}

/// A publish link younger than `STALE_PUBLISH_LINK` waits in `builds`: `dist-air` is between the two steps of a publish
fn publishing(builds: &Path) -> bool {
  let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
  std::fs::read_dir(builds).is_ok_and(|entries| {
    entries.flatten().any(|entry| {
      let name = entry.file_name();
      let name = name.to_string_lossy();
      let time = name
        .strip_prefix(PUBLISH_LINK_PREFIX)
        .and_then(|rest| rest.rsplit('-').next())
        .and_then(|time| time.parse::<u64>().ok());
      time.is_some_and(|time| now.saturating_sub(Duration::from_millis(time)) <= STALE_PUBLISH_LINK)
    })
  })
}

fn remove_copies(copies: &Path) -> Result<(), String> {
  match std::fs::remove_dir_all(copies) {
    Ok(()) => Ok(()),
    Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
    Err(error) => Err(format!("cannot remove the copy {} of the Air build: {error}", copies.display())),
  }
}

/// Every file under `root` copied to its path from `root` under `copies`, with that path in `/`
fn copy_tree(root: &Path, copies: &Path) -> std::io::Result<Vec<(String, PathBuf)>> {
  let mut files = Vec::new();
  let mut dirs = vec![root.to_path_buf()];
  while let Some(dir) = dirs.pop() {
    for entry in std::fs::read_dir(&dir)? {
      let path = entry?.path();
      if path.is_dir() {
        dirs.push(path);
        continue;
      }
      let Ok(relative) = path.strip_prefix(root) else {
        continue;
      };
      let copy = copies.join(relative);
      std::fs::create_dir_all(copy.parent().unwrap_or(copies))?;
      std::fs::copy(&path, &copy)?;
      let name = relative.components().map(|part| part.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/");
      files.push((name, copy));
    }
  }
  Ok(files)
}

/// The seam of the tests: a hook between the copy of a build and the check that it is still in place (one that only a
/// test sets; the build script never does)
pub(crate) mod seam {
  type Copied = std::cell::RefCell<Option<Box<dyn FnMut(&std::path::Path)>>>;

  thread_local! {
    static COPIED: Copied = const { std::cell::RefCell::new(None) };
  }

  /// Every copy of a build on this thread calls `copied` with the build once its files are copied
  #[cfg(all(test, unix))]
  pub(crate) fn after_copy(copied: impl FnMut(&std::path::Path) + 'static) {
    COPIED.with(|cell| *cell.borrow_mut() = Some(Box::new(copied)));
  }

  pub(super) fn copied(root: &std::path::Path) {
    COPIED.with(|cell| {
      if let Some(copied) = cell.borrow_mut().as_mut() {
        copied(root);
      }
    });
  }
}
