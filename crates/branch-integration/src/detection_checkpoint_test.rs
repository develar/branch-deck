use crate::detection_notes::{NOTES_REF, deserialize_from_cache};
use crate::detector::{CHECKPOINT_SIZE, DetectConfig, detect_integrated_branches};
use crate::strategy::DetectionStrategy;
use domain_types::{ProgressReporter, SyncEvent};
use git_executor::git_command_executor::GitCommandExecutor;
use git_ops::notes::read_notes;
use std::collections::HashSet;
use std::sync::{Mutex, PoisonError};
use test_utils::history::{HistoryCommit, HistoryStream};
use test_utils::sync_fixtures::{TestReporter, setup_test_repos};

/// A session that closes at the first result it is sent
#[derive(Default)]
struct Interrupted {
  reported: Mutex<Vec<String>>,
}

impl ProgressReporter for Interrupted {
  fn send(&self, event: SyncEvent) -> anyhow::Result<()> {
    if let SyncEvent::BranchIntegrationDetected { info } = event {
      self.reported.lock().unwrap_or_else(PoisonError::into_inner).push(info.name);
      anyhow::bail!("The session was interrupted");
    }
    Ok(())
  }
}

fn config<'a>(active: &'a HashSet<String>, progress: &'a dyn ProgressReporter) -> DetectConfig<'a> {
  DetectConfig {
    active_branches: active,
    progress,
    strategy: DetectionStrategy::Rebase,
    retention_days: 7,
  }
}

#[test]
fn a_completed_detection_stays_cached_when_its_reporter_interrupts_the_scan() {
  let (_upstream, repo, _) = setup_test_repos();
  let base = repo.head();
  let tip = repo.create_commit("Add a feature", "feature.rs", "// feature");
  let archived = format!("user/archived/{}/feature", sync_utils::timestamp::utc_today());
  repo.create_branch_at(&archived, &tip).unwrap();
  repo.reset_hard(&base).unwrap();
  let git = GitCommandExecutor::new();
  let progress = Interrupted::default();
  let active = HashSet::new();

  let error = detect_integrated_branches(&git, repo.path_str(), "user", "origin/master", config(&active, &progress)).unwrap_err();
  assert_eq!(error.to_string(), "The session was interrupted");
  assert_eq!(*progress.reported.lock().unwrap(), vec![archived.clone()]);
  let notes = read_notes(&git, repo.path_str(), NOTES_REF, &[&tip]).unwrap();
  assert_eq!(deserialize_from_cache(&notes[&tip]).unwrap().check.unwrap().baseline, base);

  let git = GitCommandExecutor::new().with_process_stats("resumed detection");
  let resumed = TestReporter::new();
  detect_integrated_branches(&git, repo.path_str(), "user", "origin/master", config(&active, &resumed)).unwrap();
  assert!(
    resumed
      .get_events()
      .iter()
      .any(|event| matches!(event, SyncEvent::BranchIntegrationDetected { info } if info.name == archived))
  );
  assert_eq!(
    git.process_stats().unwrap().counts(),
    vec![("for-each-ref".into(), 1), ("log".into(), 1), ("rev-parse".into(), 1)]
  );
}

/// A long scan writes its results as it goes, so the end of the process loses only the last ones; a short one writes once
#[test]
fn a_long_detection_writes_its_results_every_checkpoint() {
  let (_upstream, repo, _) = setup_test_repos();
  repo.create_branch_at("scratch", &repo.head()).unwrap();
  let date = sync_utils::timestamp::utc_today();
  let mut history = HistoryStream::on_branch("refs/heads/scratch");
  for index in 0..=CHECKPOINT_SIZE {
    let commit = history.commit(&HistoryCommit::new(format!("Feature {index}"), &[(format!("feature{index}.rs").as_str(), "// feature")]));
    history.reset_at(&format!("refs/heads/user/archived/{date}/feature-{index}"), commit);
  }
  let tips = history.write(repo.path()).unwrap();
  let git = GitCommandExecutor::new().with_process_stats("long detection");
  let progress = TestReporter::new();
  let active = HashSet::new();

  detect_integrated_branches(&git, repo.path_str(), "user", "origin/master", config(&active, &progress)).unwrap();
  let writes = git.process_stats().unwrap().counts().into_iter().find(|(command, _)| command == "fast-import");
  assert_eq!(writes, Some(("fast-import".into(), 2)));
  let tips: Vec<&str> = tips.iter().flatten().map(String::as_str).collect();
  assert_eq!(read_notes(&git, repo.path_str(), NOTES_REF, &tips).unwrap().len(), CHECKPOINT_SIZE + 1);
}
