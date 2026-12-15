use crate::detection_notes::{NOTES_REF, deserialize_from_cache};
use crate::detector::{DetectConfig, detect_integrated_branches};
use crate::strategy::DetectionStrategy;
use domain_types::{ProgressReporter, SyncEvent};
use git_executor::git_command_executor::GitCommandExecutor;
use git_ops::notes::read_notes;
use std::collections::HashSet;
use std::sync::{Mutex, PoisonError};
use test_utils::sync_fixtures::{TestReporter, setup_test_repos};

struct Interrupted {
  git: GitCommandExecutor,
  repo: String,
  tip: String,
  reported: Mutex<Vec<String>>,
}

impl ProgressReporter for Interrupted {
  fn send(&self, event: SyncEvent) -> anyhow::Result<()> {
    if let SyncEvent::BranchIntegrationDetected { info } = event {
      let notes = read_notes(&self.git, &self.repo, NOTES_REF, &[&self.tip])?;
      assert!(notes.contains_key(&self.tip), "a published result must already be durable");
      self.reported.lock().unwrap_or_else(PoisonError::into_inner).push(info.name);
      anyhow::bail!("The session was interrupted");
    }
    Ok(())
  }
}

#[test]
fn a_completed_detection_is_cached_before_its_reporter_can_interrupt_the_scan() {
  let (_upstream, repo, _) = setup_test_repos();
  let base = repo.head();
  let tip = repo.create_commit("Add a feature", "feature.rs", "// feature");
  let archived = format!("user/archived/{}/feature", sync_utils::timestamp::utc_today());
  repo.create_branch_at(&archived, &tip).unwrap();
  repo.reset_hard(&base).unwrap();
  let progress = Interrupted {
    git: GitCommandExecutor::new(),
    repo: repo.path_str().to_string(),
    tip: tip.clone(),
    reported: Mutex::new(Vec::new()),
  };
  let active = HashSet::new();
  let config = |progress| DetectConfig {
    active_branches: &active,
    progress,
    strategy: DetectionStrategy::Rebase,
    retention_days: 7,
  };

  let error = detect_integrated_branches(&progress.git, repo.path_str(), "user", "origin/master", config(&progress)).unwrap_err();
  assert_eq!(error.to_string(), "The session was interrupted");
  assert_eq!(*progress.reported.lock().unwrap(), vec![archived.clone()]);
  let notes = read_notes(&progress.git, repo.path_str(), NOTES_REF, &[&tip]).unwrap();
  assert_eq!(deserialize_from_cache(&notes[&tip]).unwrap().check.unwrap().baseline, base);

  let git = GitCommandExecutor::new().with_process_stats("resumed detection");
  let resumed = TestReporter::new();
  detect_integrated_branches(&git, repo.path_str(), "user", "origin/master", config(&resumed)).unwrap();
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
