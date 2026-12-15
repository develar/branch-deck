use crate::runtime::Message;
use crate::session::session_test::{ScriptedHost, auth_built, report, snapshot, watched};
use crate::session::{SessionKey, Sessions};
use domain_types::branch_integration::{BranchIntegrationInfo, BranchIntegrationStatus, IntegrationConfidence};
use domain_types::session::{RepositoryView, SyncReason, SyncState};
use domain_types::{ProgressReporter, SyncEvent};
use std::sync::Arc;

const ARCHIVED: &str = "test/archived/2026-12-15/old";

fn events() -> Vec<SyncEvent> {
  let mut events = auth_built();
  events.insert(
    1,
    SyncEvent::ArchivedBranchesFound {
      branch_names: vec![ARCHIVED.to_string()],
      newly_archived: Vec::new(),
    },
  );
  events
}

fn detected() -> SyncEvent {
  SyncEvent::BranchIntegrationDetected {
    info: BranchIntegrationInfo {
      name: ARCHIVED.to_string(),
      summary: "Old feature".to_string(),
      status: BranchIntegrationStatus::Integrated {
        integrated_at: Some(1),
        confidence: IntegrationConfidence::High,
        commit_count: 1,
        commit: None,
      },
    },
  }
}

async fn synced() -> (Arc<ScriptedHost>, Sessions, SessionKey) {
  let host = Arc::new(ScriptedHost::default());
  host.push(events(), Ok(report(false, &[])));
  let (sessions, key) = watched(&host).await;
  sessions.sync(&key, SyncReason::Manual).wait().await.unwrap();
  (host, sessions, key)
}

async fn delivered(sessions: &Sessions, key: &SessionKey, reporter: &dyn ProgressReporter) -> RepositoryView {
  reporter.send(detected()).unwrap();
  sessions.apply(key, |_| {}).version().await.unwrap();
  snapshot(sessions, key).await
}

#[tokio::test]
async fn archive_results_update_the_table_after_sync_has_finished() {
  let (host, sessions, key) = synced().await;
  let before = snapshot(&sessions, &key).await;
  assert_eq!(before.sync, SyncState::Idle);
  assert_eq!(before.sections.archived.unchecked, vec![ARCHIVED.to_string()]);
  let reporter = host.reporters.lock().unwrap()[0].archive_reporter();
  reporter.start(&[ARCHIVED.to_string()]).unwrap();
  sessions.apply(&key, |_| {}).version().await.unwrap();
  let pending = snapshot(&sessions, &key).await;
  assert_eq!(pending.sync, SyncState::Idle);
  assert_eq!(pending.sections.archived.unchecked, Vec::<String>::new());

  let after = delivered(&sessions, &key, reporter.as_ref()).await;
  assert_eq!(after.sync, SyncState::Idle);
  assert_eq!(after.sections.archived.unchecked, Vec::<String>::new());
  assert!(after.sections.archived.integration.contains_key(ARCHIVED));
  assert_eq!(host.runs(), 1);
}

#[tokio::test]
async fn a_background_result_never_restores_a_deleted_archive() {
  let (host, sessions, key) = synced().await;
  let reporter = host.reporters.lock().unwrap()[0].archive_reporter();
  assert!(snapshot(&sessions, &key).await.sections.archived.names.contains(&ARCHIVED.to_string()));
  sessions.apply(&key, |state| state.remove_archived(ARCHIVED)).version().await.unwrap();

  let after = delivered(&sessions, &key, reporter.as_ref()).await;
  assert_eq!(after.sections.archived.names, Vec::<String>::new());
  assert!(after.sections.archived.integration.is_empty());
}

#[tokio::test]
async fn a_new_sync_cancels_the_previous_archive_reporter() {
  let (host, sessions, key) = synced().await;
  host.push(events(), Ok(report(false, &[])));
  let previous = host.reporters.lock().unwrap()[0].archive_reporter();
  sessions.sync(&key, SyncReason::Manual).wait().await.unwrap();

  assert!(previous.send(detected()).is_err());
  let current = host.reporters.lock().unwrap()[1].archive_reporter();
  current.send(detected()).unwrap();
  sessions.apply(&key, |_| {}).version().await.unwrap();
  assert!(snapshot(&sessions, &key).await.sections.archived.integration.contains_key(ARCHIVED));
}

#[tokio::test]
async fn closing_the_session_cancels_its_archive_reporter() {
  let (host, sessions, key) = synced().await;
  let run = host.reporters.lock().unwrap()[0].clone();
  let reporter = run.archive_reporter();

  assert_eq!(sessions.close_worktree(&key.worktree), 1);
  let (reply, closed) = tokio::sync::oneshot::channel();
  run.mailbox.send(Message::Snapshot(reply)).unwrap();
  closed.await.unwrap();
  assert!(reporter.send(detected()).is_err());
}

#[tokio::test]
async fn an_unfinished_background_check_becomes_unchecked_when_the_scan_ends() {
  let (host, sessions, key) = synced().await;
  let reporter = host.reporters.lock().unwrap()[0].archive_reporter();
  reporter.start(&[ARCHIVED.to_string()]).unwrap();
  sessions.apply(&key, |_| {}).version().await.unwrap();
  assert_eq!(snapshot(&sessions, &key).await.sections.archived.unchecked, Vec::<String>::new());
  drop(reporter);
  sessions.apply(&key, |_| {}).version().await.unwrap();
  let ended = snapshot(&sessions, &key).await;
  assert_eq!(ended.sync, SyncState::Idle);
  assert_eq!(ended.sections.archived.unchecked, vec![ARCHIVED.to_string()]);
}
