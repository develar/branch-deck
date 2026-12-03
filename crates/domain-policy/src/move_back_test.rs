use crate::move_back::{Back, ungroups, way_back, ways_back};
use domain_types::BranchOrigin;
use domain_types::commit::{Commit, SubjectParts};
use domain_types::fixtures;
use domain_types::session::WayBack;
use pretty_assertions::assert_eq;
use std::collections::BTreeMap;

/// A subject as Rust splits it: its `(prefix)` and the issue key of the rest
fn parts(prefix: Option<&str>, issue_key: Option<&str>) -> SubjectParts {
  SubjectParts {
    prefix: prefix.map(str::to_string),
    issue_key: issue_key.map(str::to_string),
    rest: "Add tokens".to_string(),
    ..SubjectParts::default()
  }
}

fn commit(id: &str, prefix: Option<&str>, issue_key: Option<&str>) -> Commit {
  Commit {
    subject_parts: parts(prefix, issue_key),
    ..fixtures::commit(id)
  }
}

fn groups(entries: &[(&str, &str)]) -> BTreeMap<String, String> {
  entries.iter().map(|(key, branch)| ((*key).to_string(), (*branch).to_string())).collect()
}

fn into(to: &str, leaves_issue_group: bool) -> WayBack {
  WayBack {
    to: to.to_string(),
    leaves_issue_group,
  }
}

/// A prefix goes and its commit goes where its key groups it (the issue group of the key, its issue branch, the
/// unassigned commits without a key); a commit without one that the issue groups put into a branch leaves the group
/// for the issue branch of its key; any other commit has no way back
#[test]
fn a_commit_goes_back_where_its_key_groups_it_without_the_prefix() {
  let issue_groups = groups(&[("ABC-1", "parser")]);
  let cases = [
    (
      "a prefix and the key of an issue group",
      parts(Some("lexer"), Some("ABC-1")),
      Some(Back::Into(into("parser", false))),
    ),
    (
      "a prefix and a key of no issue group",
      parts(Some("lexer"), Some("ABC-2")),
      Some(Back::Into(into("ABC-2", false))),
    ),
    ("a prefix without a key", parts(Some("lexer"), None), Some(Back::Unassigned)),
    // the backend copies `(ABC-1) Add tokens` as `ABC-1 Add tokens`; without the prefix the commit has no key
    ("an issue prefix, no key of its own", parts(Some("ABC-1"), None), Some(Back::Unassigned)),
    ("no prefix, the key of an issue group", parts(None, Some("ABC-1")), Some(Back::Into(into("ABC-1", true)))),
    ("no prefix, a key of no issue group", parts(None, Some("ABC-3")), None),
    ("no prefix and no key", parts(None, None), None),
  ];
  for (case, parts, expected) in cases {
    assert_eq!(way_back(&parts, &issue_groups), expected, "{case}");
  }
}

/// Ungroup of a prefix branch and of an issue group moves their commits back; of an issue branch, and of a branch whose
/// commits are all where their key groups them, it is not offered
#[test]
fn ungroup_is_offered_only_of_a_branch_whose_commits_have_a_way_back() {
  let issue_groups = groups(&[("ABC-5", "grammar"), ("ABC-1", "ABC-1")]);
  let cases = [
    ("a prefix branch", BranchOrigin::Prefix, vec![commit("a", Some("lexer"), None)], true),
    ("an issue group", BranchOrigin::IssueGroup, vec![commit("a", None, Some("ABC-5"))], true),
    ("an issue branch", BranchOrigin::Issue, vec![commit("a", None, Some("ABC-1"))], false),
    ("nothing to move back", BranchOrigin::IssueGroup, vec![commit("a", None, Some("ABC-8"))], false),
  ];
  for (case, origin, commits, expected) in cases {
    assert_eq!(ungroups(origin, &commits, &issue_groups), expected, "{case}");
  }
}

/// The view lists only the commits a move back takes into a branch: one that goes to the unassigned commits, the most
/// common, and one without a way back cost it nothing
#[test]
fn the_ways_back_of_a_branch_list_only_the_commits_it_takes_into_a_branch() {
  let commits = [
    commit("a", Some("lexer"), None),
    commit("b", Some("lexer"), Some("ABC-1")),
    commit("c", None, Some("ABC-8")),
  ];
  let expected = BTreeMap::from([("b".to_string(), into("parser", false))]);
  assert_eq!(ways_back(&commits, &groups(&[("ABC-1", "parser")])), expected);
}
