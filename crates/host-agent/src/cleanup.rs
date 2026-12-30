//! The hourly cleanup of `serve`: it ends each run that lost its supervisor, removes the `TMPDIR` of each run that ended
//! from the RAM disk of the host (`ram_tmp`) and the files of its artifact set, and the staged objects that a stop of the
//! agent left (`objects`), finishes each forget that was cut short,
//! removes each run a day after its end and each forgotten run past the last `KEPT_FORGOTTEN` (a forget removes them
//! too), each after its line in the history (`history`), and the months of the history past 90 days. It
//! also keeps the repository list of the packs and the runs, from which the keeper of the host slots and
//! `Request::Slots` start. Branch Deck owns the refs of the packs and the git maintenance: the give-back of a run
//! deletes its ref, the keeper deletes a ref that no run uses, and an ingest and a give-back start the deferred
//! maintenance

use crate::files::{private_dir, write_private};
use crate::history::History;
use crate::home::Home;
use crate::run::{KEPT_FORGOTTEN, RunDir, Runs};
use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::SystemTime;

/// Ends the lost runs and removes the expired runs. Answers a log line for each change
pub(crate) fn clean(home: &Home, now: SystemTime) -> Vec<String> {
  let runs = Runs::new(home.runs_dir());
  let mut lines: Vec<String> = runs
    .list()
    .iter()
    .filter(|run| run.end_if_lost())
    .map(|run| format!("ended the run {}, which lost its supervisor", run.path().display()))
    .collect();
  // the TMPDIR on the RAM disk of a run that ended, whose supervisor did not live to remove it; a run whose end does not
  // read stays
  let live: std::collections::BTreeSet<String> = runs
    .list()
    .iter()
    .filter(|run| !matches!(run.exit(), Ok(Some(_))))
    .filter_map(|run| run.path().file_name().and_then(|name| name.to_str()).map(str::to_owned))
    .collect();
  lines.extend(crate::ram_tmp::sweep(home, &|run| live.contains(run)));
  // the files of the artifact set of a run that ended, whose supervisor did not live to remove them, and the staged
  // objects of uploads that a stop of the agent cut
  for run in runs.list().iter().filter(|run| matches!(run.exit(), Ok(Some(_)))) {
    match crate::objects::remove_tree(run) {
      Ok(true) => lines.push(format!("removed the files of the artifact set of the run {}, which ended", run.path().display())),
      Ok(false) => {}
      Err(error) => lines.push(format!("cannot remove the files of the artifact set of the run {}: {error}", run.path().display())),
    }
  }
  lines.extend(crate::objects::Store::of(home).sweep_staging(now));
  // a forget that was cut short goes on from where it stopped, one that is done changes nothing, and one that goes on
  // in a request keeps its run till the next round. The client of a background run left it to the host, so its end
  // forgets it: a day of them would fill the list of the runs
  let left_to_the_host = |run: &RunDir| matches!(run.exit(), Ok(Some(_))) && run.spec().is_ok_and(|spec| spec.background.is_some());
  for run in runs.list().iter().filter(|run| run.is_forgotten() || left_to_the_host(run)) {
    if let Err(error) = run.try_forget() {
      lines.push(format!("cannot finish the forget of the run {}: {error}", run.path().display()));
    }
  }
  let history = History::new(home);
  lines.extend(
    runs
      .remove_expired(now, &history)
      .into_iter()
      .map(|run| format!("removed the run {run}, which ended a day ago")),
  );
  lines.extend(
    runs
      .remove_forgotten_past(KEPT_FORGOTTEN, &history)
      .into_iter()
      .map(|run| format!("removed the run {run}, past the last {KEPT_FORGOTTEN} forgotten runs")),
  );
  lines.extend(history.expire(crate::run::epoch_ms(now)));
  lines
}

/// One writer of the repository list in this process, so two threads never lose an entry of each other
static REPOS: Mutex<()> = Mutex::new(());

/// Adds `repo` to the repository list, once
pub(crate) fn remember_repo(home: &Home, repo: &Path) -> io::Result<()> {
  let _guard = REPOS.lock().unwrap_or_else(PoisonError::into_inner);
  let mut known = repos(home);
  if known.iter().any(|known| known == repo) {
    return Ok(());
  }
  known.push(repo.to_path_buf());
  private_dir(&home.cache_dir())?;
  let mut text = String::new();
  for repo in &known {
    let _ = writeln!(text, "{}", repo.display());
  }
  write_private(&home.repos_file(), text.as_bytes())
}

/// The repositories that a pack or a run went to: one path per line of the repository list
pub(crate) fn repos(home: &Home) -> Vec<PathBuf> {
  fs::read_to_string(home.repos_file()).map_or_else(|_| Vec::new(), |text| text.lines().filter(|line| !line.is_empty()).map(PathBuf::from).collect())
}

#[cfg(test)]
#[path = "cleanup_test.rs"]
mod cleanup_test;
