use std::time::Duration;

use host_link::proto::{BackgroundRun, RunSpec};
use pretty_assertions::assert_eq;

use super::*;
use crate::run::{ExitRecord, KEEP};

fn spec(run: &str) -> RunSpec {
  RunSpec {
    run: run.to_owned(),
    repo: "~/repo".to_owned(),
    affinity: "h".to_owned(),
    commit: "a".repeat(40),
    command: vec!["true".to_owned()],
    fetch: vec![],
    ..RunSpec::default()
  }
}

/// A run a day after its end goes, and a run that goes on or that ended now stays
#[test]
fn a_run_goes_a_day_after_its_end() {
  let dir = tempfile::tempdir().expect("a temporary directory");
  let home = Home::new(dir.path().to_path_buf());
  let now = SystemTime::now();
  let runs = Runs::new(home.runs_dir());
  let _goes_on = runs.create(&spec("goes-on")).expect("a run that goes on");
  let (ended_long_ago, _) = runs.create(&spec("2000-3")).expect("an old run");
  ended_long_ago.write_exit(&ExitRecord::Code { code: 0 }).expect("its end");
  fs::File::options()
    .write(true)
    .open(ended_long_ago.path().join("exit.json"))
    .and_then(|file| file.set_modified(now - KEEP - Duration::from_secs(60)))
    .expect("an old end");
  let (ended_now, _) = runs.create(&spec("3000-4")).expect("a new run");
  ended_now.write_exit(&ExitRecord::Code { code: 0 }).expect("its end");

  assert_eq!(clean(&home, now), vec!["removed the run 2000-3, which ended a day ago".to_owned()]);
  let mut left: Vec<String> = runs.list().iter().filter_map(|run| run.spec().ok()).map(|spec| spec.run).collect();
  left.sort();
  assert_eq!(left, ["3000-4", "goes-on"]);
}

/// The end of a background run forgets it, as its client left it to the host; one that goes on stays as it is
#[test]
fn an_ended_background_run_counts_as_forgotten() {
  let dir = tempfile::tempdir().expect("a temporary directory");
  let home = Home::new(dir.path().to_path_buf());
  let runs = Runs::new(home.runs_dir());
  let background = |run: &str| RunSpec {
    background: Some(Box::new(BackgroundRun { weight: 200, key: None })),
    ..spec(run)
  };
  let (goes_on, _lock) = runs.create(&background("1-1")).expect("a run that goes on");
  let (ended, _) = runs.create(&background("1-2")).expect("a run");
  let (of_a_client, _) = runs.create(&spec("1-3")).expect("a run of a client");
  for run in [&ended, &of_a_client] {
    run.write_exit(&ExitRecord::Code { code: 0 }).expect("its end");
  }
  assert_eq!(clean(&home, SystemTime::now()), Vec::<String>::new());
  assert_eq!([&goes_on, &ended, &of_a_client].map(RunDir::is_forgotten), [false, true, false]);
}

/// The repository list keeps each repository of a pack once
#[test]
fn the_repository_list_keeps_each_repository_once() {
  let dir = tempfile::tempdir().expect("a temporary directory");
  let home = Home::new(dir.path().to_path_buf());
  let repo = dir.path().join("repo");
  assert_eq!(repos(&home), Vec::<PathBuf>::new());
  remember_repo(&home, &repo).expect("listed");
  remember_repo(&home, &repo).expect("listed once");
  assert_eq!(fs::read_to_string(home.repos_file()).expect("the list"), format!("{}\n", repo.display()));
  assert_eq!(repos(&home), [repo]);
}
