//! `brd lease get --at <rev>` and `branchdeck.leaseAt`: the commit a slot is placed at, in place of the HEAD of the
//! checkout that runs the get. A rev that names a remote-tracking ref (`origin/main`) is fetched first, so a pool whose
//! shared checkout sits behind its remote starts every lease on the tip (docs/design/git-operations.md, "Lease placement").

use crate::lease::LeaseRefusal;
use anyhow::{Result, anyhow, bail};
use git_executor::git_command_executor::GitCommandExecutor;
use sync_core::baseline::{BaselineUpstream, fetch_baseline};
use tracing::debug;

/// The rev that places the slot at the HEAD of the source, as before: no fetch, the way to ignore `branchdeck.leaseAt`
pub const SOURCE_HEAD: &str = "HEAD";

/// The commit `rev` names in `source`, after the fetch of its remote branch when it names a remote-tracking ref
pub fn resolve_at(git_executor: &GitCommandExecutor, source: &str, rev: &str) -> Result<String> {
  if rev.is_empty() || rev.starts_with('-') {
    bail!(LeaseRefusal::UnknownAt(rev.to_string()));
  }
  if rev != SOURCE_HEAD
    && let Some(upstream) = remote_branch_of(git_executor, source, rev)?
  {
    debug!(rev, remote = %upstream.remote, "fetching the revision a lease is placed at");
    fetch_baseline(git_executor, source, &upstream, &mut |_| {}, &|| false).map_err(|error| {
      anyhow!(LeaseRefusal::FetchFailed {
        rev: rev.to_string(),
        reason: format!("{error:#}"),
      })
    })?;
  }
  let (output, code) = git_executor.execute_command_with_status(&["rev-parse", "--verify", "--quiet", "--end-of-options", &format!("{rev}^{{commit}}")], source)?;
  match output.lines().next().map(str::trim).filter(|id| code == 0 && !id.is_empty()) {
    Some(id) => Ok(id.to_string()),
    None => bail!(LeaseRefusal::UnknownAt(rev.to_string())),
  }
}

/// The remote branch behind `rev` when it is a remote-tracking ref (`refs/remotes/<remote>/<branch>`), `None` for
/// anything else: a local branch, a tag, a commit id (`rev` never starts with `-`: `resolve_at` refuses it)
fn remote_branch_of(git_executor: &GitCommandExecutor, source: &str, rev: &str) -> Result<Option<BaselineUpstream>> {
  let (output, code) = git_executor.execute_command_with_status(&["rev-parse", "--symbolic-full-name", rev], source)?;
  let Some(tracking_ref) = output.lines().next().map(str::to_string).filter(|name| code == 0 && name.starts_with("refs/remotes/")) else {
    return Ok(None);
  };
  let remotes = git_executor.execute_command(&["remote"], source)?;
  let by_length = |remote: &&str| std::cmp::Reverse(remote.len());
  let mut remotes: Vec<&str> = remotes.lines().map(str::trim).filter(|remote| !remote.is_empty()).collect();
  remotes.sort_by_key(by_length);
  let remote_of = |name: &str| {
    remotes.iter().find_map(|remote| {
      name
        .strip_prefix(&format!("refs/remotes/{remote}/"))
        .map(|branch| ((*remote).to_string(), branch.to_string()))
    })
  };
  let Some((remote, branch)) = remote_of(&tracking_ref) else {
    return Ok(None);
  };
  Ok(Some(BaselineUpstream {
    remote,
    remote_ref: format!("refs/heads/{branch}"),
    tracking_ref,
    name: rev.to_string(),
  }))
}
