//! The commits of a range that carry the patch of given commits, as `--cherry-mark` of a symmetric difference marks
//! them, without the patch ids of the whole range: a monorepo baseline above an old remote branch is a hundred
//! thousand commits, whose patch ids cost minutes (docs/design/git-operations.md, "Patch equivalents").
//!
//! A commit with the patch of another changes the same paths, so it changes any one of them: one walk of the range
//! limited to one path of each commit finds the candidates, by the changed-path Bloom filters of the commit graph where
//! the repository has them; only the candidates that change the same set of paths get a patch id. Git compares the same
//! way, the paths first. No author filter: a squash merge or a cherry-pick by another author is found.

use crate::landed_pairing::{PatchContext, PatchIdMode, PathSets, changed_path_sets, patch_ids};
use anyhow::Result;
use git_executor::git_command_executor::GitCommandExecutor;
use std::collections::{BTreeSet, HashMap, HashSet};

/// What `patch_equivalents` finds of the commits it is given
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct PatchEquivalents {
  /// By commit, the commits of the range with its patch id, newest first; never the commit itself
  pub equivalents: HashMap<String, Vec<String>>,
  /// The first equivalent in the upstream walk, including when commit times are equal
  pub newest_equivalent: Option<String>,
  /// The commits that the range itself has (merged), of those whose paths the walk was limited to
  pub in_range: HashSet<String>,
  /// The commits it could not look for: without a path (a merge, an empty commit) or with one the stdin of
  /// `log --stdin` cannot carry
  pub unchecked: HashSet<String>,
}

/// `\x01` starts a commit; with `--name-only -z` its id is followed by a NUL, a newline and each path NUL-terminated
const CANDIDATE_FORMAT: &str = "--format=%x01%H";

/// For each of `commits` that has one, the non-merge commits of `upstream_revs` (revisions as `rev-list` reads them, an
/// exclusion as `^<rev>`) with its patch id (`patch-id --stable` of the diff with git's default context, which hashes
/// the blobs of a binary file since git 2.40), newest first; many to one, as `--cherry-mark` marks. A commit that
/// changes no path (a merge, an empty commit) or a path with a line break, which the stdin of `log --stdin` cannot
/// carry, has none.
///
/// At most four processes: one `diff-tree --stdin --name-only` of `commits`, one `log --stdin` of `upstream_revs` limited
/// to the longest path of each commit, with the paths of each candidate, and one `diff-tree --stdin -p` and one
/// `patch-id` of the commits and the candidates with the same set of paths. None without `commits`; the walk stops the
/// work when no commit has a path, the patch ids when no candidate has the paths of a commit
pub fn patch_equivalents(git_executor: &GitCommandExecutor, repo_path: &str, commits: &[&str], upstream_revs: &[&str]) -> Result<PatchEquivalents> {
  if commits.is_empty() {
    return Ok(PatchEquivalents::default());
  }
  let commit_paths = changed_path_sets(git_executor, repo_path, commits)?;
  let commit_paths: PathSets = commit_paths.into_iter().filter(|(_, paths)| paths.iter().all(|path| fits_stdin(path))).collect();
  let unchecked: HashSet<String> = commits
    .iter()
    .filter(|commit| !commit_paths.contains_key(**commit))
    .map(|commit| (*commit).to_string())
    .collect();
  // the longest path of each commit: a rarer name keeps the walk and the false hits of a Bloom filter small
  let limiting: BTreeSet<&[u8]> = commit_paths
    .values()
    .filter_map(|paths| paths.iter().max_by_key(|path| path.len()))
    .map(Vec::as_slice)
    .collect();
  if limiting.is_empty() {
    return Ok(PatchEquivalents {
      unchecked,
      ..PatchEquivalents::default()
    });
  }

  let candidates = read_candidates(git_executor, repo_path, upstream_revs, &limiting)?;
  let in_range: HashSet<String> = candidates.iter().filter(|(id, _)| commit_paths.contains_key(id)).map(|(id, _)| id.clone()).collect();
  let sets: HashSet<&BTreeSet<Vec<u8>>> = commit_paths.values().collect();
  let candidates: Vec<(String, BTreeSet<Vec<u8>>)> = candidates.into_iter().filter(|(_, paths)| sets.contains(paths)).collect();
  if candidates.is_empty() {
    return Ok(PatchEquivalents {
      equivalents: HashMap::new(),
      newest_equivalent: None,
      in_range,
      unchecked,
    });
  }
  let candidate_sets: HashSet<&BTreeSet<Vec<u8>>> = candidates.iter().map(|(_, paths)| paths).collect();
  let matched: Vec<&str> = commits
    .iter()
    .copied()
    .filter(|commit| commit_paths.get(*commit).is_some_and(|paths| candidate_sets.contains(paths)))
    .collect();

  let patch_of = patch_ids(
    git_executor,
    repo_path,
    matched.iter().copied().chain(candidates.iter().map(|(id, _)| id.as_str())),
    PatchContext::Default,
    PatchIdMode::Stable,
  )?;
  // newest first, in the order of the walk
  let mut by_patch: HashMap<&str, Vec<String>> = HashMap::new();
  for (candidate, _) in &candidates {
    if let Some(patch) = patch_of.get(candidate) {
      by_patch.entry(patch.as_str()).or_default().push(candidate.clone());
    }
  }
  let equivalents: HashMap<String, Vec<String>> = matched
    .into_iter()
    .filter_map(|commit| {
      let equivalents = by_patch.get(patch_of.get(commit)?.as_str())?;
      // a commit of the range is no equivalent of itself
      let equivalents: Vec<String> = equivalents.iter().filter(|candidate| candidate.as_str() != commit).cloned().collect();
      (!equivalents.is_empty()).then(|| (commit.to_string(), equivalents))
    })
    .collect();
  let equivalent_ids: HashSet<&str> = equivalents.values().flatten().map(String::as_str).collect();
  let newest_equivalent = candidates.into_iter().map(|(id, _)| id).find(|id| equivalent_ids.contains(id.as_str()));
  Ok(PatchEquivalents {
    equivalents,
    newest_equivalent,
    in_range,
    unchecked,
  })
}

/// A line of the stdin of `log --stdin`: git reads it up to the line end and drops a carriage return before it
fn fits_stdin(path: &[u8]) -> bool {
  !path.contains(&b'\n') && !path.ends_with(b"\r")
}

/// The non-merge commits of `revs` that change any of `paths`, newest first, each with every path it changes
/// (`--full-diff`): one `log --stdin` with the revisions, `--` and the paths on its stdin, so neither their number nor
/// their length meets the limit of a command line. `--full-history`: a copy on a side branch of a merge that the
/// simplification of history would leave out is a candidate too
fn read_candidates(git_executor: &GitCommandExecutor, repo_path: &str, revs: &[&str], paths: &BTreeSet<&[u8]>) -> Result<Vec<(String, BTreeSet<Vec<u8>>)>> {
  let mut input = Vec::new();
  for rev in revs {
    input.extend_from_slice(rev.as_bytes());
    input.push(b'\n');
  }
  input.extend_from_slice(b"--\n");
  for path in paths {
    input.extend_from_slice(path);
    input.push(b'\n');
  }
  // the paths are names, not globs
  let output = git_executor
    .cmd(
      &[
        "--literal-pathspecs",
        "log",
        "--no-merges",
        "--full-history",
        "--full-diff",
        "--no-renames",
        "--name-only",
        "-z",
        CANDIDATE_FORMAT,
        "--stdin",
      ],
      repo_path,
    )
    .stdin(&input)
    .bytes()?;
  Ok(parse_candidates(&output))
}

/// `\x01<id>\0\n<path>\0<path>\0…` per commit
fn parse_candidates(output: &[u8]) -> Vec<(String, BTreeSet<Vec<u8>>)> {
  output
    .split(|&b| b == b'\x01')
    .filter(|record| !record.is_empty())
    .filter_map(|record| {
      let mut fields = record.split(|&b| b == 0);
      let id = String::from_utf8_lossy(fields.next()?).into_owned();
      let paths = fields
        .map(|field| field.strip_prefix(b"\n").unwrap_or(field))
        .filter(|field| !field.is_empty())
        .map(<[u8]>::to_vec)
        .collect();
      Some((id, paths))
    })
    .collect()
}

#[cfg(test)]
#[path = "patch_equivalents_test.rs"]
mod patch_equivalents_test;
