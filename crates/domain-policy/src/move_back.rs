//! Where a move back takes commits, for the app and `bd` alike (openspec/specs/branch/move-commits/spec.md, "Context
//! menus: The branch menu offers Ungroup", "Context menus: The commit menu offers Move to…, Move to Existing and the way
//! back"): Ungroup of a branch, the way back of a selection and a drop on the unassigned commits, each a move back of
//! commits (`history_rewrite::move_plan::plan_move` without a target), which does what this names.
//!
//! - `way_back`: a commit with a `(prefix)` loses it and goes where its key groups it (`SubjectParts::issue_key`, the
//!   key of the rest: a stripped `(ABC-1) X` names the key of its prefix, which goes with the prefix): the issue group
//!   of the key, else its issue branch, else, without a key, the unassigned commits. A commit without one that the issue
//!   groups put into a branch leaves the group for the issue branch of its key. Any other commit is where its key groups
//!   it already: no way back
//! - `ways_back`: the commits of a branch a move back takes into a branch, by id, which the view sends with its structure
//!   (`BranchStructure::ways_back`): one with a prefix it does not list goes to the unassigned commits. A map of every
//!   commit would make the first patches of a large table cost more than its events (B15 of
//!   docs/design/rust-domain-authority.md): a prefix branch without keys, the most common, sends nothing
//! - `ungroups`: Ungroup is offered of a branch whose commits have a way back, never of an issue branch, whose commits
//!   are where their key groups them

use domain_types::BranchOrigin;
use domain_types::commit::{Commit, SubjectParts};
use domain_types::session::WayBack;
use std::collections::BTreeMap;

/// Where a move back takes a commit
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Back {
  /// Its prefix goes, and no key groups it: the unassigned commits
  Unassigned,
  /// Into a branch
  Into(WayBack),
}

/// Where a move back takes the commit whose subject Rust split into `parts`, over the issue groups (issue key -> branch
/// name); `None` for a commit already where its key groups it
#[must_use]
pub fn way_back(parts: &SubjectParts, issue_groups: &BTreeMap<String, String>) -> Option<Back> {
  let key = parts.issue_key.as_deref();
  if parts.prefix.is_some() {
    return Some(key.map_or(Back::Unassigned, |key| {
      Back::Into(WayBack {
        to: issue_groups.get(key).map_or(key, String::as_str).to_string(),
        leaves_issue_group: false,
      })
    }));
  }
  let key = key.filter(|key| issue_groups.contains_key(*key))?;
  Some(Back::Into(WayBack {
    to: key.to_string(),
    leaves_issue_group: true,
  }))
}

/// The commits of `commits` a move back takes into a branch, by id
#[must_use]
pub fn ways_back(commits: &[Commit], issue_groups: &BTreeMap<String, String>) -> BTreeMap<String, WayBack> {
  commits
    .iter()
    .filter_map(|commit| match way_back(&commit.subject_parts, issue_groups)? {
      Back::Into(way) => Some((commit.id.clone(), way)),
      Back::Unassigned => None,
    })
    .collect()
}

/// Whether Ungroup of a branch of `origin` moves any of `commits` back
#[must_use]
pub fn ungroups(origin: BranchOrigin, commits: &[Commit], issue_groups: &BTreeMap<String, String>) -> bool {
  origin != BranchOrigin::Issue && commits.iter().any(|commit| way_back(&commit.subject_parts, issue_groups).is_some())
}
