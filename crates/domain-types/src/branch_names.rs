//! The names of the branches Branch Deck manages under the user's prefix (`{prefix}/virtual/<name>`,
//! `{prefix}/stack/<root>`, `BranchKind`), the prefix itself, a group name made valid for a ref, and the check of a
//! name the user types for a branch (`check_branch_name`).

use anyhow::ensure;
use serde::{Deserialize, Serialize};

/// Namespace of a Branch Deck managed branch under the user's branch prefix
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BranchKind {
  /// `{prefix}/virtual/{name}`: branches rebuilt by sync
  Virtual,
  /// `{prefix}/unapplied/{name}`: branches removed from HEAD by unapply
  Unapplied,
  /// `{prefix}/archived/{YYYY-MM-DD}/{name}`: virtual branches a sync archived (the name here includes the date)
  Archived,
  /// `{prefix}/stack/{root}`: the whole stack of `root` as one branch, which a sync builds for a stack that forks
  Stack,
  /// `{prefix}/review/{name}/head` and `{prefix}/review/{name}/base`: the remote branches of the shown review of the
  /// virtual branch `name`, never local, never an input of a sync (docs/design/landing.md, "Show: a review after landing")
  Review,
}

impl BranchKind {
  const fn segment(self) -> &'static str {
    match self {
      Self::Virtual => "virtual",
      Self::Unapplied => "unapplied",
      Self::Archived => "archived",
      Self::Stack => "stack",
      Self::Review => "review",
    }
  }
}

/// Build `{prefix}/{kind}/{name}`, e.g. "user", Virtual, "feature-auth" -> "user/virtual/feature-auth".
/// The name must already be sanitized.
pub fn qualified_branch_name(branch_prefix: &str, kind: BranchKind, branch_name: &str) -> anyhow::Result<String> {
  let prefix = branch_prefix.trim_end_matches('/').trim();
  ensure!(!prefix.is_empty(), "branch prefix cannot be blank");

  let name = branch_name.trim_end_matches('/').trim();
  ensure!(!name.is_empty(), "branch name cannot be blank");

  // Validate that the branch name is already sanitized
  ensure!(
    is_sanitized(name),
    "Branch name must be pre-sanitized. Got '{name}', expected '{}'",
    sanitize_branch_name(name)
  );

  // the rules look tips up by these names for every row of every patch of a view: one allocation of the exact size
  let segment = kind.segment();
  let mut full_name = String::with_capacity(prefix.len() + segment.len() + name.len() + 2);
  for part in [prefix, "/", segment, "/", name] {
    full_name.push_str(part);
  }
  Ok(full_name)
}

/// Build the virtual branch name `{prefix}/virtual/{name}`
pub fn to_final_branch_name(branch_prefix: &str, branch_name: &str) -> anyhow::Result<String> {
  qualified_branch_name(branch_prefix, BranchKind::Virtual, branch_name)
}

/// Build the stack branch name `{prefix}/stack/{root}`: all commits of the stack of `root` in one branch
pub fn to_stack_branch_name(branch_prefix: &str, root: &str) -> anyhow::Result<String> {
  qualified_branch_name(branch_prefix, BranchKind::Stack, root)
}

/// The remote branches of the shown review of the virtual branch `branch`: `({prefix}/review/<branch>/head,
/// {prefix}/review/<branch>/base)`
pub fn review_branch_names(branch_prefix: &str, branch: &str) -> anyhow::Result<(String, String)> {
  let namespace = qualified_branch_name(branch_prefix, BranchKind::Review, branch)?;
  Ok((format!("{namespace}/head"), format!("{namespace}/base")))
}

/// The virtual branch a shown review reviews, by the full name of its head (`{prefix}/review/<branch>/head`, exactly);
/// `None` for any other branch
pub fn reviewed_branch<'a>(head: &'a str, branch_prefix: &str) -> Option<&'a str> {
  strip_branch_namespace(head, branch_prefix, BranchKind::Review)?
    .strip_suffix("/head")
    .filter(|name| !name.is_empty())
}

/// Whether `base`, the base of a pull request, is the base of a shown review of anyone's prefix (`<prefix>/review/<branch>/base`):
/// a reviewer tells a shown review by it, which has its author's prefix
pub fn is_review_base(base: &str) -> bool {
  base.ends_with("/base") && base.split('/').skip(1).any(|segment| segment == "review")
}

/// Strip `{prefix}/{kind}/` from a full branch name, e.g. "user/virtual/feature-auth" -> "feature-auth"
pub fn strip_branch_namespace<'a>(full_branch_name: &'a str, branch_prefix: &str, kind: BranchKind) -> Option<&'a str> {
  full_branch_name
    .strip_prefix(branch_prefix.trim_end_matches('/'))?
    .strip_prefix('/')?
    .strip_prefix(kind.segment())?
    .strip_prefix('/')
}

/// The prefix a managed branch that is pushed or unapplied is under, by its full name alone: `jane` of
/// `jane/virtual/auth`, `jane/stack/auth` and `jane/unapplied/auth`; `None` for any other branch
#[must_use]
pub fn managed_prefix(full_branch_name: &str) -> Option<&str> {
  [BranchKind::Virtual, BranchKind::Stack, BranchKind::Unapplied]
    .into_iter()
    .filter_map(|kind| full_branch_name.find(&format!("/{}/", kind.segment())))
    .min()
    .map(|end| &full_branch_name[..end])
    .filter(|prefix| !prefix.is_empty())
}

/// The kind of a branch Branch Deck writes under `branch_prefix`, by its full name (without `refs/heads/`):
/// `jane/virtual/auth` is `Virtual`, `jane/archived/2026-10-01/auth` `Archived`; `None` for any other branch
pub fn managed_branch_kind(full_branch_name: &str, branch_prefix: &str) -> Option<BranchKind> {
  [BranchKind::Virtual, BranchKind::Unapplied, BranchKind::Archived, BranchKind::Stack, BranchKind::Review]
    .into_iter()
    .find(|&kind| strip_branch_namespace(full_branch_name, branch_prefix, kind).is_some_and(|name| !name.is_empty()))
}

/// The branch a kept branch was, by its full name: `docs` of `jane/unapplied/docs` and of `jane/archived/2026-10-01/docs`
/// (the date of the archive comes first); `None` outside the kept namespaces of the prefix
pub fn kept_branch_name<'a>(full_branch_name: &'a str, branch_prefix: &str) -> Option<&'a str> {
  if let Some(name) = strip_branch_namespace(full_branch_name, branch_prefix, BranchKind::Unapplied) {
    return Some(name);
  }
  let (_, name) = strip_branch_namespace(full_branch_name, branch_prefix, BranchKind::Archived)?.split_once('/')?;
  (!name.is_empty()).then_some(name)
}

/// The branch of the remote a baseline names, the part after its remote (`origin/master` -> `master`, a local `master`
/// -> `master`): the target the page names the readiness by (`baselineOnRemote` of `src/lib/stack.ts`), and the base of
/// a pull request whose base is unknown (empty). The target of a start is the sync's (the branch the baseline tracks,
/// `sync_core::patronus::target_branch_of`)
pub fn baseline_on_remote(baseline: &str) -> &str {
  baseline.split_once('/').map_or(baseline, |(_, branch)| branch)
}

/// As `qualified_branch_name` builds `{prefix}/virtual/{name}`: `jane/` and ` jane ` are `jane`
/// (`normalizeBranchPrefix` of `src/lib/branch-prefix.ts`)
pub fn normalize_branch_prefix(prefix: &str) -> &str {
  prefix.trim().trim_end_matches('/').trim()
}

/// Whether git takes a normalized prefix as the leading part of a ref name: not empty, no whitespace, none of
/// `~^:?*[\`, no `..` and no `@{`; a `/` separates the parts (`isValidBranchPrefix` of `src/lib/branch-prefix.ts`)
pub fn is_valid_branch_prefix(prefix: &str) -> bool {
  !prefix.is_empty() && !prefix.chars().any(|c| c.is_whitespace() || matches!(c, '~' | '^' | ':' | '?' | '*' | '[' | '\\')) && !prefix.contains("..") && !prefix.contains("@{")
}

/// The characters `sanitize_branch_name` makes hyphens
const PROBLEMATIC: [char; 9] = [' ', '~', '^', ':', '?', '*', '[', ']', '\\'];

/// Whether `sanitize_branch_name` leaves `name` as it is, without building the sanitized copy: no `.` or `/` at either
/// end, none of `PROBLEMATIC`, no hyphen at either end and no two in a row (the ones it collapses or drops)
fn is_sanitized(name: &str) -> bool {
  name.trim_matches('.').trim_matches('/').len() == name.len() && !name.contains(PROBLEMATIC) && !name.starts_with('-') && !name.ends_with('-') && !name.contains("--")
}

/// Sanitizes a branch name to make it valid for Git references
/// Git reference names cannot contain spaces, certain special characters, etc.
pub fn sanitize_branch_name(name: &str) -> String {
  // Problematic characters become hyphens; neither they nor hyphens are dots or slashes,
  // so trimming dots and slashes first gives the same result as trimming after the replacement.
  let trimmed = name.trim_matches('.').trim_matches('/');
  let mut result = String::with_capacity(trimmed.len());
  for c in trimmed.chars() {
    let c = if PROBLEMATIC.contains(&c) { '-' } else { c };
    // Collapse consecutive hyphens and never start with one
    if c == '-' && (result.is_empty() || result.ends_with('-')) {
      continue;
    }
    result.push(c);
  }
  // Never end with a hyphen (at most one trailing hyphen remains after collapsing)
  if result.ends_with('-') {
    result.pop();
  }
  result
}

/// What a typed branch name may be
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct BranchNameRules {
  /// Only a branch name, not `parent/branch` (a rename)
  #[serde(default)]
  pub leaf_only: bool,
}

/// What a typed branch name is; the page words each (`src/presenters/branch-name.ts`)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum BranchNameState {
  /// Nothing typed yet
  Empty,
  Valid,
  /// Under two characters
  TooShort,
  /// A character other than a letter, a digit, `-`, `_`, `.`, `/` or a space, or a leading `.`
  InvalidChars,
  /// A `/` in a name that names only a branch (`BranchNameRules::leaf_only`)
  LeafOnly,
  /// The grouping would rename it (`sanitize_branch_name`: `-`, `.` or `/` at an end, `--`), or it has `..` or `//`,
  /// so the virtual branch would not get this name
  InvalidRef,
}

/// The check of a typed branch name: what it is, and the name the branch gets (`sanitized`)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct BranchNameCheck {
  pub state: BranchNameState,
  /// The name trimmed, its runs of whitespace turned into `-`
  pub sanitized: String,
}

/// The parameters of `validate_branch_name`
#[derive(Debug, Clone, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct ValidateBranchNameParams {
  pub name: String,
  #[serde(default)]
  pub rules: BranchNameRules,
}

/// Checks a branch name the user types (the "Move to…" form, a rename): spaces may be typed, they become `-`; the rest
/// must be a name the grouping keeps as it is, so the branch gets exactly that name
pub fn check_branch_name(name: &str, rules: BranchNameRules) -> BranchNameCheck {
  let sanitized = name.split_whitespace().collect::<Vec<_>>().join("-");
  let state = if name.is_empty() {
    BranchNameState::Empty
  } else if rules.leaf_only && name.contains('/') {
    BranchNameState::LeafOnly
  } else if sanitized.chars().count() < 2 {
    BranchNameState::TooShort
  } else if !name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ' ' | '/')) || name.trim().starts_with('.') {
    BranchNameState::InvalidChars
  } else if sanitize_branch_name(&sanitized) != sanitized || sanitized.contains("//") || sanitized.contains("..") {
    BranchNameState::InvalidRef
  } else {
    BranchNameState::Valid
  };
  BranchNameCheck { state, sanitized }
}

#[cfg(test)]
#[path = "branch_names_test.rs"]
mod branch_names_test;
