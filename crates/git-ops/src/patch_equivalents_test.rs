use crate::patch_equivalents::{PatchEquivalents, patch_equivalents};
use std::collections::{HashMap, HashSet};
use test_utils::git_test_utils::TestRepo;
use test_utils::history::{HistoryCommit, numbered_lines};
use test_utils::process_budget::{assert_processes, counting};

const OTHER: &str = "Other Person <other@example.com>";

/// A repository whose `master` has `f.txt`, `g.txt` and the binary `bin.dat`, with the branch `feature` at it
fn base() -> (TestRepo, String) {
  let (repo, [base]) = TestRepo::with_commits(&[HistoryCommit::new(
    "Initial",
    &[("f.txt", &numbered_lines(&[])), ("g.txt", "g\n"), ("dir/a b.txt", "a\n"), ("bin.dat", "\0one")],
  )]);
  repo.git(&["branch", "feature", &base]);
  (repo, base)
}

fn change(message: &str, files: &[(&str, &str)]) -> HistoryCommit {
  HistoryCommit::new(message, files)
}

fn equivalents(repo: &TestRepo, commits: &[&str], revs: &[&str]) -> PatchEquivalents {
  patch_equivalents(repo.git_executor(), repo.path_str(), commits, revs).unwrap()
}

/// The equivalents of `own` of `feature` among the commits of `master` above it
fn copies_on_master(repo: &TestRepo, own: &str) -> HashMap<String, Vec<String>> {
  equivalents(repo, &[own], &["master", "^feature"]).equivalents
}

/// What `own` of `feature` finds among the commits of `master` above it, with a candidate of its paths: the four
/// processes of a match
fn matched_on_master(repo: &TestRepo, own: &str) -> PatchEquivalents {
  let git = counting();
  let found_now = patch_equivalents(&git, repo.path_str(), &[own], &["master", "^feature"]).unwrap();
  assert_processes(&git, &[("diff-tree", 2), ("log", 1), ("patch-id", 1)]);
  found_now
}

fn found(pairs: &[(&str, &[&str])]) -> HashMap<String, Vec<String>> {
  pairs
    .iter()
    .map(|(commit, equivalents)| ((*commit).to_string(), equivalents.iter().map(|id| (*id).to_string()).collect()))
    .collect()
}

#[test]
fn a_copy_by_another_author_has_the_patch_and_one_of_other_paths_has_not() {
  let (repo, _) = base();
  let lines = numbered_lines(&[(3, "changed")]);
  let [own] = repo.commits_on("refs/heads/feature", &[change("Change f", &[("f.txt", &lines)])]);
  let [_wider, _revert, newer_copy] = repo.commits_on(
    "refs/heads/master",
    &[
      change("Change f and g", &[("f.txt", &lines), ("g.txt", "g2\n")]),
      // a squash merge by another author, after a revert of the wider change
      change("Squashed", &[("f.txt", &numbered_lines(&[])), ("g.txt", "g\n")]).by(OTHER),
      change("Squashed again", &[("f.txt", &lines)]).by(OTHER),
    ],
  );
  let found_now = matched_on_master(&repo, &own);
  assert_eq!(found_now.equivalents, found(&[(&own, &[&newer_copy])]));
  assert_eq!(found_now.newest_equivalent.as_deref(), Some(newer_copy.as_str()));
  assert!(found_now.in_range.is_empty());
}

#[test]
fn every_copy_is_listed_newest_first_and_the_commit_itself_is_in_the_range() {
  let (repo, base) = base();
  let lines = numbered_lines(&[(5, "five")]);
  let [own] = repo.commits_on("refs/heads/feature", &[change("Change f", &[("f.txt", &lines)])]);
  let [first, _revert, second] = repo.commits_on(
    "refs/heads/master",
    &[
      change("Copy", &[("f.txt", &lines)]),
      change("Revert", &[("f.txt", &numbered_lines(&[]))]),
      change("Copy again", &[("f.txt", &lines)]),
    ],
  );
  let found_now = equivalents(&repo, &[&own], &["master", "^feature"]);
  assert_eq!(found_now.equivalents, found(&[(&own, &[&second, &first])]));
  assert_eq!(found_now.newest_equivalent.as_deref(), Some(second.as_str()));

  // merged: the range has the commit itself, which is no equivalent of itself
  let merged = equivalents(&repo, &[&own], &[&own, &format!("^{base}")]);
  assert_eq!(merged.in_range, HashSet::from([own]));
  assert_eq!(merged.equivalents, HashMap::new());
}

/// `patch-id` hashes the `index` line of a binary diff (git 2.40): `Binary files … differ` alone would match the other
/// change of the file
#[test]
fn two_changes_of_one_binary_file_differ_by_their_content() {
  let (repo, _) = base();
  let [own] = repo.commits_on("refs/heads/feature", &[change("Icon", &[("bin.dat", "\0two")])]);
  let [_other, _undo, same] = repo.commits_on(
    "refs/heads/master",
    &[
      change("Another icon", &[("bin.dat", "\0three")]),
      change("Undo", &[("bin.dat", "\0one")]),
      change("The icon", &[("bin.dat", "\0two")]),
    ],
  );
  assert_eq!(equivalents(&repo, &[&own], &["master", "^feature"]).equivalents, found(&[(&own, &[&same])]));
}

#[test]
fn a_copy_on_a_side_branch_of_a_merge_the_simplification_of_history_drops_is_found() {
  let (repo, base) = base();
  let lines = numbered_lines(&[(2, "two")]);
  let [own] = repo.commits_on("refs/heads/feature", &[change("Change f", &[("f.txt", &lines)])]);
  repo.git(&["branch", "side", &base]);
  let [copy] = repo.commits_on("refs/heads/side", &[change("Copy", &[("f.txt", &lines)])]);
  // the first parent gets the same content with another file: the merge is TREESAME to it for f.txt
  repo.commits_on("refs/heads/master", &[change("Same content, wider", &[("f.txt", &lines), ("g.txt", "g3\n")])]);
  repo.checkout("master").unwrap();
  repo.merge_no_ff("side", "Merge side").unwrap();
  assert_eq!(copies_on_master(&repo, &own), found(&[(&own, &[&copy])]));
}

#[test]
fn a_path_with_a_space_is_a_name() {
  let (repo, _) = base();
  let [own] = repo.commits_on("refs/heads/feature", &[change("Change a b", &[("dir/a b.txt", "b\n")])]);
  let [copy] = repo.commits_on("refs/heads/master", &[change("Copy", &[("dir/a b.txt", "b\n")])]);
  assert_eq!(copies_on_master(&repo, &own), found(&[(&own, &[&copy])]));
}

#[test]
fn a_merge_or_no_commit_runs_no_walk() {
  let (repo, base) = base();
  let git = counting();
  assert_eq!(patch_equivalents(&git, repo.path_str(), &[], &["master"]).unwrap(), PatchEquivalents::default());
  assert_processes(&git, &[]);

  repo.git(&["branch", "side", &base]);
  repo.commits_on("refs/heads/side", &[change("Side", &[("g.txt", "side\n")])]);
  repo.checkout("feature").unwrap();
  let merge = repo.merge_no_ff("side", "Merge side").unwrap();
  let git = counting();
  assert_eq!(
    patch_equivalents(&git, repo.path_str(), &[&merge], &["master"]).unwrap(),
    PatchEquivalents {
      unchecked: HashSet::from([merge.clone()]),
      ..PatchEquivalents::default()
    }
  );
  // a merge has no paths against its first parent in `diff-tree --stdin`: no walk
  assert_processes(&git, &[("diff-tree", 1)]);
}

#[test]
fn no_candidate_with_the_paths_reads_no_patch() {
  let (repo, _) = base();
  let [own] = repo.commits_on("refs/heads/feature", &[change("Change f", &[("f.txt", &numbered_lines(&[(1, "one")]))])]);
  repo.commits_on("refs/heads/master", &[change("Wider", &[("f.txt", &numbered_lines(&[(1, "one")])), ("g.txt", "g4\n")])]);
  let git = counting();
  let found_now = patch_equivalents(&git, repo.path_str(), &[&own], &["master", "^feature"]).unwrap();
  assert_eq!(found_now, PatchEquivalents::default());
  assert_processes(&git, &[("diff-tree", 1), ("log", 1)]);
}

/// A path may hold any byte but NUL and a line break: `\x01` neither ends nor starts a commit of the walk, on either side
#[test]
fn a_path_with_control_bytes_is_looked_for() {
  let (repo, _) = base();
  let [own] = repo.commits_on("refs/heads/feature", &[change("Control path", &[("a\u{1}b.txt", "new\n")])]);
  let [copy, _wider] = repo.commits_on(
    "refs/heads/master",
    &[
      change("Copy", &[("a\u{1}b.txt", "new\n")]),
      // a newer candidate whose other path reads as a commit of the walk when `\x01` starts one
      change("Wider", &[("a\u{1}b.txt", "wider\n"), (&format!("\u{1}{own}"), "x\n")]),
    ],
  );
  let found_now = matched_on_master(&repo, &own);
  assert_eq!(found_now.equivalents, found(&[(&own, &[&copy])]));
  assert!(found_now.unchecked.is_empty());
}
