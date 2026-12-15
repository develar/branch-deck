use crate::sync::{ArchiveChecks, DeferredArchiveDetection, SyncOptions, sync_branches};
use branch_integration::detection_notes::{NOTES_REF, deserialize_from_cache};
use domain_types::SyncEvent;
use domain_types::branch_integration::BranchIntegrationStatus;
use git_ops::notes::read_notes;
use history_rewrite::needs::need_core;
use history_rewrite::repository_lock::RewriteOptions;
use test_utils::process_budget::{FIRST_SYNC, alpha_and_beta_on_origin, assert_processes, counting, with_added_processes};
use test_utils::sync_fixtures::TestReporter;
use tokio::sync::oneshot;

/// The options of the app's sync, and the archive checks it hands over
fn deferring() -> (SyncOptions, oneshot::Receiver<DeferredArchiveDetection>) {
  let (deferred, pending) = oneshot::channel();
  let options = SyncOptions {
    archive_checks: ArchiveChecks::Deferred(deferred),
    ..SyncOptions::default()
  };
  (options, pending)
}

#[tokio::test]
async fn app_sync_defers_unrelated_archives_without_scanning_them() {
  let (repo, _) = alpha_and_beta_on_origin();
  let tip = repo.head();
  let archived = format!("test/archived/{}/unrelated", sync_utils::timestamp::utc_today());
  repo.create_branch_at(&archived, &tip).unwrap();
  let git = counting();
  let progress = TestReporter::new();
  let (options, pending) = deferring();

  let report = sync_branches(&git, repo.path_str(), "test", progress.clone(), options).await.unwrap();
  assert_eq!(report.branches.len(), 2);
  assert!(!progress.get_events().iter().any(|event| matches!(event, SyncEvent::BranchIntegrationDetected { .. })));
  assert_processes(&git, &with_added_processes(FIRST_SYNC, &[("log", 1)]));

  // The background scan must use the baseline that the foreground sync read.
  repo.git(&["update-ref", "refs/remotes/origin/master", &tip]);
  pending.await.unwrap().run(repo.git_executor(), repo.path_str(), "test", &progress).unwrap();
  assert!(progress.get_events().iter().any(|event| matches!(event,
    SyncEvent::BranchIntegrationDetected { info } if info.name == archived && matches!(info.status, BranchIntegrationStatus::NotIntegrated { .. })
  )));
  let notes = read_notes(repo.git_executor(), repo.path_str(), NOTES_REF, &[&tip]).unwrap();
  assert_eq!(deserialize_from_cache(&notes[&tip]).unwrap().check.unwrap().baseline, report.baseline_commit);
}

#[tokio::test]
async fn app_sync_checks_required_archives_before_deferring_the_rest() {
  let (repo, _) = alpha_and_beta_on_origin();
  let prefix = format!("test/archived/{}/", sync_utils::timestamp::utc_today());
  let required = format!("{prefix}required");
  let unrelated = format!("{prefix}unrelated");
  repo.create_branch_at(&required, "HEAD^").unwrap();
  repo.create_branch_at(&unrelated, &repo.head()).unwrap();
  need_core(repo.git_executor(), repo.path_str(), "alpha", &["required"], &RewriteOptions::default()).unwrap();
  let progress = TestReporter::new();
  let (options, pending) = deferring();

  sync_branches(repo.git_executor(), repo.path_str(), "test", progress.clone(), options).await.unwrap();
  let names = |events: Vec<SyncEvent>| {
    events
      .into_iter()
      .filter_map(|event| {
        if let SyncEvent::BranchIntegrationDetected { info } = event {
          Some(info.name)
        } else {
          None
        }
      })
      .collect::<Vec<_>>()
  };
  assert_eq!(names(progress.get_events()), vec![required]);
  let background = TestReporter::new();
  pending.await.unwrap().run(repo.git_executor(), repo.path_str(), "test", &background).unwrap();
  assert_eq!(names(background.get_events()), vec![unrelated]);
}
