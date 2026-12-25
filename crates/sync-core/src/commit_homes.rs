//! The local branches that have the commits of the user, by identity (`CommitKey`): a commit of the user a push of one
//! branch would drop is not lost while another branch of theirs has it, it moved there, and the push replaces it
//! (`RemoteStatusUpdate::moved_commits`, docs/design/remote-status.md, Decision 12). Of the virtual branches and the
//! unapplied ones, which their refs keep; an archived branch goes with its retention, so it keeps nothing.
//!
//! The answer depends on branches the key of a remembered status does not name, so it is read over the status, never
//! kept with it (`remote_status::CachedStatus`). A sync knows the commits of its branches; every other reader asks git,
//! once per operation and only when a push would drop a commit of the user: a sync one walk of the unapplied branches
//! for the commits none of its branches has, any other reader one `for-each-ref` and one walk.

use anyhow::Result;
use branch_integration::common::ListedBranch;
use domain_types::branch_names::{BranchKind, managed_prefix, strip_branch_namespace};
use domain_types::commit::Commit;
use domain_types::{CommitHome, DroppedCommit, MovedRemoteCommit};
use git_executor::git_command_executor::GitCommandExecutor;
use git_ops::copy_commit::read_virtual_commits;
use git_ops::landed_pairing::CommitKey;
use git_ops::revs::ref_tips;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;
use tracing::{debug, warn};

/// Commit identity -> the branches that have it, the preferred first
type Homes = HashMap<CommitKey, Vec<CommitHome>>;

/// Where the branches to walk come from
enum Walked {
  /// The unapplied branches a sync listed, each with its tip
  Listed(Vec<(CommitHome, String)>),
  /// The refs of the virtual and the unapplied branches under this prefix
  Refs(String),
}

/// The branches the commits of the user live in, of one operation
pub struct CommitHomes {
  /// Known without git: the commits a sync grouped
  grouped: Homes,
  walked: Walked,
  /// The commit or ref below every branch
  baseline: String,
  /// The answer of git, read by the first commit `grouped` has no home for
  read: OnceLock<Homes>,
}

impl CommitHomes {
  /// Of a sync: the commits it grouped, by branch, and the unapplied branches it listed
  pub fn of_sync<'a>(branches: impl IntoIterator<Item = (&'a String, &'a Vec<Commit>)>, unapplied: &[ListedBranch], branch_prefix: &str, baseline: &str) -> Self {
    let mut grouped = Homes::new();
    for (branch, commits) in branches {
      for commit in commits {
        let key = CommitKey::from_message(&commit.author_email, commit.author_timestamp, &commit.message);
        grouped.entry(key).or_default().push(CommitHome {
          branch: branch.clone(),
          unapplied: false,
        });
      }
    }
    let listed = unapplied
      .iter()
      .filter_map(|listed| {
        let branch = strip_branch_namespace(&listed.name, branch_prefix, BranchKind::Unapplied)?.to_string();
        Some((CommitHome { branch, unapplied: true }, listed.tip.clone()))
      })
      .collect();
    Self {
      grouped,
      walked: Walked::Listed(listed),
      baseline: baseline.to_string(),
      read: OnceLock::new(),
    }
  }

  /// Of the refs under `branch_prefix` as they are when the first commit asks
  #[must_use]
  pub fn of_refs(branch_prefix: &str, baseline: &str) -> Self {
    Self {
      grouped: Homes::new(),
      walked: Walked::Refs(branch_prefix.to_string()),
      baseline: baseline.to_string(),
      read: OnceLock::new(),
    }
  }

  /// `of_refs` of the prefix the managed branch `full_name` is under (`jane` of `jane/virtual/auth`)
  pub(crate) fn beside(full_name: &str, baseline: &str) -> Self {
    match managed_prefix(full_name) {
      Some(prefix) => Self::of_refs(prefix, baseline),
      None => Self {
        grouped: Homes::new(),
        walked: Walked::Listed(Vec::new()),
        baseline: baseline.to_string(),
        read: OnceLock::new(),
      },
    }
  }

  /// Splits `dropped`, the remote commits a push of the branch `full_name` (`jane/virtual/auth`, `jane/stack/auth`)
  /// would drop, into the ones of the user (`my_email`) another local branch has and the rest, each in its order.
  /// Someone else's commit never moves: a copy of it here is no word of theirs
  pub(crate) fn split(
    &self,
    git_executor: &GitCommandExecutor,
    repository_path: &str,
    full_name: &str,
    my_email: Option<&str>,
    dropped: Vec<DroppedCommit>,
  ) -> (Vec<MovedRemoteCommit>, Vec<DroppedCommit>) {
    let own = managed_prefix(full_name).and_then(|prefix| strip_branch_namespace(full_name, prefix, BranchKind::Virtual));
    let mut moved = Vec::new();
    let mut rest = Vec::new();
    for commit in dropped {
      let home = my_email
        .is_some_and(|my_email| commit.author_email.eq_ignore_ascii_case(my_email))
        .then(|| CommitKey::from_subject(&commit.author_email, commit.author_time, &commit.subject))
        .and_then(|key| self.home_of(git_executor, repository_path, &key, own));
      match home {
        Some(home) => moved.push(MovedRemoteCommit { commit, home: home.clone() }),
        None => rest.push(commit),
      }
    }
    (moved, rest)
  }

  /// The branch that has the commit, but `own`: a virtual branch before an unapplied one
  fn home_of(&self, git_executor: &GitCommandExecutor, repository_path: &str, key: &CommitKey, own: Option<&str>) -> Option<&CommitHome> {
    let other = |homes: &'_ Homes| -> Option<usize> { homes.get(key)?.iter().position(|home| home.unapplied || Some(home.branch.as_str()) != own) };
    if let Some(index) = other(&self.grouped) {
      return self.grouped.get(key)?.get(index);
    }
    let read = self.read.get_or_init(|| {
      self.read(git_executor, repository_path).unwrap_or_else(|error| {
        // a commit without a proven home stays one a push drops, which the user decides
        warn!(error = %format!("{error:#}"), "cannot tell which branches have the commits a push would drop");
        Homes::new()
      })
    });
    read.get(key)?.get(other(read)?)
  }

  fn read(&self, git_executor: &GitCommandExecutor, repository_path: &str) -> Result<Homes> {
    let branches = match &self.walked {
      Walked::Listed(listed) => listed.clone(),
      Walked::Refs(prefix) => {
        let namespaces = [format!("refs/heads/{prefix}/virtual/"), format!("refs/heads/{prefix}/unapplied/")];
        let tips = ref_tips(git_executor, repository_path, &[namespaces[0].as_str(), namespaces[1].as_str()])?;
        let mut branches: Vec<(CommitHome, String)> = tips
          .into_iter()
          .filter_map(|(reference, tip)| {
            let (index, branch) = namespaces
              .iter()
              .enumerate()
              .find_map(|(index, namespace)| Some((index, reference.strip_prefix(namespace)?)))?;
            Some((
              CommitHome {
                branch: branch.to_string(),
                unapplied: index == 1,
              },
              tip,
            ))
          })
          .collect();
        branches.sort_by(|(one, _), (other, _)| one.branch.cmp(&other.branch));
        branches
      }
    };
    if branches.is_empty() {
      return Ok(Homes::new());
    }
    debug!(branches = branches.len(), "walking the local branches for the commits a push would drop");
    let tips: Vec<&str> = branches.iter().map(|(_, tip)| tip.as_str()).collect();
    let commits = read_virtual_commits(git_executor, repository_path, &tips, &self.baseline)?;
    // the commits of a stacked branch above the baseline are those of its parents too: the shortest chain that has a
    // commit is the branch it belongs to
    let mut chains: Vec<(CommitHome, Vec<&str>)> = branches
      .iter()
      .map(|(home, tip)| {
        let mut chain = Vec::new();
        let mut next = commits.get_key_value(tip.as_str());
        while let Some((id, commit)) = next {
          chain.push(id.as_str());
          next = commits.get_key_value(commit.parent.as_str());
        }
        (home.clone(), chain)
      })
      .collect();
    chains.sort_by_key(|(home, chain)| (home.unapplied, chain.len()));
    let mut homes = Homes::new();
    let mut owned: HashSet<&str> = HashSet::new();
    for (home, chain) in &chains {
      for id in chain {
        if owned.insert(id) {
          let commit = &commits[*id];
          let key = CommitKey::from_message(&commit.author_email, commit.author_timestamp, &commit.message);
          homes.entry(key).or_default().push(home.clone());
        }
      }
    }
    Ok(homes)
  }
}

#[cfg(test)]
#[path = "commit_homes_test.rs"]
mod commit_homes_test;
