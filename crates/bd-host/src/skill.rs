//! The agent skill of brd-host (openspec/specs/cli/host/spec.md, "version, schema, skill"): `skill/SKILL.md`, the spec and the
//! design doc of this build, which `brd-host skill install` writes into the agent skill directories under the user's
//! home. The binary carries the files, so the install works outside this repository. The same install writes the Pi
//! extension `pi/index.ts` into the extension directory of each Pi of the user.
//!
//! The marker `.brd-host-skill.sha256` tells a copy of another build, which an install replaces, from a copy with local
//! edits, which it keeps unless `--force` (`sync_utils::agent_files`)

use host_link::refusal::{Code, Refusal};
use std::io;
use std::path::{Path, PathBuf};
use sync_utils::agent_files::{self, Found, PI_ENTRY};
use sync_utils::agent_skills::{pi_extension_dirs, skill_dirs};

/// What an install writes into a directory of its own: the name in the messages, and the files of this build
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Bundle {
  name: &'static str,
  copy: agent_files::Bundle,
}

static SKILL_BUNDLE: Bundle = Bundle {
  name: "skill",
  copy: agent_files::Bundle {
    marker: MARKER,
    files: &[
      ("SKILL.md", SKILL),
      ("references/spec.md", include_str!("../../../openspec/specs/cli/host/spec.md")),
      ("references/design.md", include_str!("../../../docs/design/host-runs.md")),
    ],
  },
};

/// The Pi extension that wakes a session at the end of a run
static PI_BUNDLE: Bundle = Bundle {
  name: "Pi extension",
  copy: agent_files::Bundle {
    marker: MARKER,
    files: &[(PI_ENTRY, include_str!("../pi/index.ts"))],
  },
};

/// The marker of an installed copy
const MARKER: &str = ".brd-host-skill.sha256";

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
  let extensions = pi_extension_dirs(home).into_iter().map(|dir| Target::pi(dir.join("brd-host-wake")));
  skills.chain(extensions).collect()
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

/// Writes the files of this build into the directory. A copy with local edits refuses with `skill_edited`, unless `force`
pub(crate) fn install(target: &Target, force: bool) -> Result<Installed, Refusal> {
  let Target { dir, bundle } = target;
  let write = |old: &[String]| bundle.copy.write(dir, old).map_err(|error| file_refusal(target, &error));
  match bundle.copy.found_in(dir).map_err(|error| file_refusal(target, &error))? {
    Found::Current => Ok(Installed::Current),
    Found::Missing => write(&[]).map(|()| Installed::Fresh),
    Found::Other { paths, build } => write(&paths).map(|()| Installed::Replaced(build)),
    Found::Edited(_) if force => write(&bundle.copy.marked(dir)).map(|()| Installed::ReplacedEdited),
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
  match bundle.copy.found_in(dir) {
    Ok(Found::Missing | Found::Current) => None,
    Ok(Found::Other { paths, build: old }) => Some(bundle.copy.write(dir, &paths).map_or_else(
      |error| warning(&file_refusal(target, &error).message),
      |()| {
        format!(
          "brd-host: replaced the {} of build {old} with build {} in {}{}",
          bundle.name,
          bundle.copy.build(),
          dir.display(),
          reload_hint(target)
        )
      },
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
  let (dir, name, build) = (target.dir.display(), target.bundle.name, target.bundle.copy.build());
  let hint = reload_hint(target);
  match installed {
    Installed::Fresh => format!("installed the brd-host {name} of build {build} in {dir}{hint}"),
    Installed::Replaced(old) => format!("replaced the brd-host {name} of build {old} with build {build} in {dir}{hint}"),
    Installed::ReplacedEdited => format!("replaced the edited brd-host {name} with build {build} in {dir}{hint}"),
    Installed::Current => format!("the brd-host {name} of build {build} in {dir} is current"),
  }
}

/// What the user must do for the sessions that are open: Pi loads an extension at the start of a session
fn reload_hint(target: &Target) -> &'static str {
  if target.bundle == &PI_BUNDLE {
    "; an open session of Pi has it after `/reload`"
  } else {
    ""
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

#[cfg(test)]
#[path = "skill_test.rs"]
mod skill_test;
