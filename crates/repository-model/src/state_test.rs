use crate::branch_table::BranchTable;
use crate::derive::derive_budget_test::synced_facts;
use crate::facts::FactResult;
use crate::facts::FactStore;
use crate::patch::{PatchRejected, apply_patch, diff_views};
use crate::review_request_facts::review_request_facts_test::at;
use crate::state::patch_bytes_test::json_bytes;
use crate::state::{Joined, View, new_epoch};
use crate::table::table_test::{grouped, grouping, remote_status, run_sync, sync_events};
use crate::table::{OperationPatch, TableState};
use crate::warm_start::frame_of;
use crate::warm_start::warm_start_test::{answered_facts, github, key, synced_state};
use domain_types::actions::{ActionBlocker, ActionId, Availability};
use domain_types::commit::SubjectParts;
use domain_types::error::{ApiError, ErrorCode};
use domain_types::fixtures::pull_request;
use domain_types::landing::Subject;
use domain_types::operation::{Intent, OperationId, OperationStep, Origin, Resource, RunningOperation};
use domain_types::pull_request::PullRequestsResult;
use domain_types::rewrite::{AutosquashPlan, FixupKind, PlannedFixup, PlannedGroup};
use domain_types::session::{BranchChange, BranchRemote, FactState, RepositoryView, SyncState, SyncStep, TableChanges, Version, ViewPatch};
use domain_types::{BranchSyncStatus, CommitSyncStatus, ProgressReporter, SyncEvent};
use git_executor::git_command_executor::GitCommandExecutor;
use pretty_assertions::assert_eq;
use std::collections::BTreeMap;
use sync_core::sync::{SyncOptions, SyncReport, sync_branches};
use test_utils::git_test_utils::TestRepo;
use test_utils::sync_fixtures::{TestReporter, integrated_branch_info};

/// The view a window holds after `patches`, from an empty one of `epoch`
fn fold(epoch: u32, patches: Vec<ViewPatch>) -> RepositoryView {
  let mut view = View::new(epoch).snapshot();
  for patch in patches {
    apply_patch(&mut view, patch).unwrap();
  }
  view
}

/// A patch carries only the parts that differ from the ones sent last; a window that applies the patches holds the
/// snapshot, and a state that did not change sends nothing
#[test]
fn a_patch_carries_only_the_parts_that_changed() {
  let mut state = TableState::with_prefix("user");
  let mut view = View::new(7);
  run_sync(&mut state, sync_events(CommitSyncStatus::Created, BranchSyncStatus::Created));
  let first = view.diff(&state, &FactStore::new()).unwrap();
  assert_eq!((first.base, first.next), (Version { epoch: 7, seq: 0 }, Version { epoch: 7, seq: 1 }));
  assert_eq!(first.changes.branches.keys().collect::<Vec<_>>(), ["auth", "ui"]);
  assert_eq!(view.diff(&state, &FactStore::new()), None);

  state.apply(SyncEvent::RemoteStatusUpdate(remote_status("ui", &["copy-u1"])));
  let second = view.diff(&state, &FactStore::new()).unwrap();
  let remote = BranchChange {
    remote: Some(BranchRemote {
      status: Some(remote_status("ui", &["copy-u1"])),
    }),
    ..BranchChange::default()
  };
  let expected = TableChanges {
    branches: BTreeMap::from([("ui".to_string(), remote)]),
    ..TableChanges::default()
  };
  assert_eq!(second.changes, expected, "the untouched parts keep their identity");
  assert_eq!(fold(7, vec![first, second]), view.snapshot());
}

/// A window applies a patch only to the view at its base, in the same epoch, and all of it or nothing; any other view
/// asks for a snapshot
#[test]
fn a_patch_applies_only_to_the_view_at_its_base_in_its_epoch() {
  let mut state = TableState::with_prefix("user");
  let mut view = View::new(3);
  run_sync(&mut state, sync_events(CommitSyncStatus::Created, BranchSyncStatus::Created));
  let first = view.diff(&state, &FactStore::new()).unwrap();
  state.apply(SyncEvent::RemoteStatusUpdate(remote_status("ui", &[])));
  let second = view.diff(&state, &FactStore::new()).unwrap();

  let mut window = View::new(3).snapshot();
  assert_eq!(
    apply_patch(&mut window, second.clone()),
    Err(PatchRejected::MissingBase { view: 0, base: 1 }),
    "a lost patch"
  );
  let mut foreign = View::new(4).snapshot();
  assert_eq!(apply_patch(&mut foreign, first.clone()), Err(PatchRejected::ForeignEpoch { view: 4, patch: 3 }));
  apply_patch(&mut window, first.clone()).unwrap();
  assert_eq!(apply_patch(&mut window, first), Err(PatchRejected::MissingBase { view: 1, base: 0 }), "a patch twice");

  let mut incomplete = second.clone();
  incomplete.changes.branches.insert("new".to_string(), BranchChange::default());
  let before = window.clone();
  assert_eq!(apply_patch(&mut window, incomplete), Err(PatchRejected::IncompleteBranch("new".to_string())));
  assert_eq!(window, before, "a rejected patch changes nothing");
  apply_patch(&mut window, second).unwrap();
  assert_eq!(window, view.snapshot());
  assert_ne!(new_epoch(), new_epoch(), "each session has its own epoch");
}

fn operation(id: &str, number: u32) -> RunningOperation {
  RunningOperation {
    id: OperationId(id.to_string()),
    intent: Intent::RequestReview {
      subject: Subject::branch("auth"),
      reviewers: Vec::new(),
      push_first: false,
    },
    resources: vec![Resource::Ref { name: format!("pr-{number}") }],
    step: OperationStep::Checking,
    origin: Origin::ThisProcess,
    moves: Vec::new(),
    joined: 0,
  }
}

/// The operations of the session are a part of the view by id: a patch carries the one that came, changed its step or
/// was joined, and the id of the one that ended; a sync never touches them
#[test]
fn a_patch_carries_the_operations_that_came_changed_or_ended_by_id() {
  let mut state = TableState::with_prefix("user");
  let mut view = View::new(7);
  let facts = FactStore::new();
  let mut patches = vec![view.diff(&state, &facts)].into_iter().flatten().collect::<Vec<_>>();
  state.apply_operation(OperationPatch::Admitted(operation("a", 1)));
  state.apply_operation(OperationPatch::Admitted(operation("b", 2)));
  let admitted = view.diff(&state, &facts).unwrap();
  assert_eq!(admitted.changes.operations.keys().map(|id| id.0.as_str()).collect::<Vec<_>>(), ["a", "b"]);

  let step = OperationStep::Queued {
    behind: OperationId("a".to_string()),
  };
  state.apply_operation(OperationPatch::Step {
    id: OperationId("b".to_string()),
    step: step.clone(),
  });
  let stepped = view.diff(&state, &facts).unwrap();
  let b = RunningOperation { step, ..operation("b", 2) };
  assert_eq!(stepped.changes.operations, BTreeMap::from([(b.id.clone(), b.clone())]));
  state.apply_operation(OperationPatch::Joined(OperationId("b".to_string())));
  let joined = view.diff(&state, &facts).unwrap();
  let b = RunningOperation { joined: 1, ..b };
  assert_eq!(joined.changes.operations, BTreeMap::from([(b.id.clone(), b.clone())]));

  state.apply_operation(OperationPatch::Ended(OperationId("a".to_string())));
  run_sync(&mut state, sync_events(CommitSyncStatus::Created, BranchSyncStatus::Created));
  let ended = view.diff(&state, &facts).unwrap();
  assert_eq!(ended.changes.removed_operations, [OperationId("a".to_string())]);
  assert_eq!(ended.changes.operations, BTreeMap::new());
  patches.extend(vec![admitted, stepped, joined, ended]);
  assert_eq!(fold(7, patches).operations, BTreeMap::from([(b.id.clone(), b)]));
  assert_eq!(view.snapshot().operations.len(), 1);
}

/// A table synced once with every commit and branch unchanged, and the view of a window that has it
fn synced_unchanged() -> (TableState, View) {
  let mut state = TableState::with_prefix("user");
  let mut view = View::new(1);
  run_sync(&mut state, sync_events(CommitSyncStatus::Unchanged, BranchSyncStatus::Unchanged));
  view.diff(&state, &FactStore::new()).unwrap();
  (state, view)
}

/// A sync that groups and builds the table as it was sends only the toggles of the sync state, also with a patch after
/// every event; a branch the sync drops leaves the view
#[test]
fn an_unchanged_resync_sends_only_the_sync_state() {
  let (mut state, mut view) = synced_unchanged();

  let mut patches = Vec::new();
  state.begin_sync();
  patches.extend(view.diff(&state, &FactStore::new()));
  for event in sync_events(CommitSyncStatus::Unchanged, BranchSyncStatus::Unchanged) {
    state.apply(event);
    patches.extend(view.diff(&state, &FactStore::new()));
  }
  state.finish_sync(Ok(()));
  patches.extend(view.diff(&state, &FactStore::new()));
  let syncs: Vec<_> = patches.iter().map(|patch| patch.changes.sync.clone()).collect();
  let only_sync = patches.iter().all(|patch| {
    TableChanges {
      sync: None,
      ..patch.changes.clone()
    }
    .is_empty()
  });
  assert!(only_sync, "{patches:#?}");
  let running = |step| Some(SyncState::Running { step });
  assert_eq!(syncs, [running(SyncStep::Grouping), running(SyncStep::Building), Some(SyncState::Idle)]);

  state.begin_sync();
  state.apply(grouping(vec![grouped("ui", &["u1"])]));
  let dropped = view.diff(&state, &FactStore::new()).unwrap();
  assert_eq!(
    (dropped.changes.removed_branches, dropped.changes.order),
    (vec!["auth".to_string()], Some(vec!["ui".to_string()]))
  );
}

/// The sync after the one that wrote the mapping notes groups the same commits with their notes: a window shows them as
/// before, so no patch carries them again (141 branches of commits were 53 KB of each second sync); another subject does
#[test]
fn a_grouping_that_reads_the_notes_of_the_copies_resends_no_commit() {
  let (mut state, mut view) = synced_unchanged();

  let with_notes = |mut branch: domain_types::GroupedBranchInfo| {
    for commit in &mut branch.commits {
      commit.note = Some(format!("v-commit-v1:copy-{}", commit.id));
      commit.mapped_commit_id = Some(format!("copy-{}", commit.id));
    }
    branch
  };
  state.begin_sync();
  state.apply(grouping(vec![with_notes(grouped("auth", &["a2", "a1"])), with_notes(grouped("ui", &["u1"]))]));
  let patch = view.diff(&state, &FactStore::new()).unwrap();
  assert!(patch.changes.branches.values().all(|change| change.commits.is_none()), "{patch:#?}");

  let mut reworded = grouped("ui", &["u1"]);
  reworded.commits[0].message = "Another subject".to_string();
  state.apply(grouping(vec![with_notes(grouped("auth", &["a2", "a1"])), reworded]));
  let patch = view.diff(&state, &FactStore::new()).unwrap();
  assert_eq!(patch.changes.branches.keys().collect::<Vec<_>>(), ["ui"], "{patch:#?}");
  assert!(patch.changes.branches["ui"].commits.is_some());
}

/// The events of one sync of `repo` and its report
async fn sync_of(git: &GitCommandExecutor, path: &str, reporter: impl ProgressReporter + Clone + 'static) -> SyncReport {
  sync_branches(git, path, "user-name", reporter, SyncOptions::default()).await.unwrap()
}

/// The events of a sync of `branch_table_large` in 16 ms: its 432 events take about 300 ms, more than one per ms
const EVENTS_PER_PATCH: usize = 16;

/// What a window gets of one sync of the 141 branches of `branch_table_large`, with a patch after every `batch` events
/// (the 16 ms merge of the session): the patches and the events they replace
async fn patches_of_sync(git: &GitCommandExecutor, path: &str, state: &mut TableState, view: &mut View, batch: usize) -> (Vec<ViewPatch>, Vec<SyncEvent>) {
  let reporter = TestReporter::new();
  sync_of(git, path, reporter.clone()).await;
  let events = reporter.get_events();
  let mut patches = Vec::new();
  state.begin_sync();
  patches.extend(view.diff(state, &FactStore::new()));
  for events in events.chunks(batch) {
    for event in events {
      state.apply(event.clone());
    }
    patches.extend(view.diff(state, &FactStore::new()));
  }
  state.finish_sync(Ok(()));
  patches.extend(view.diff(state, &FactStore::new()));
  (patches, events)
}

/// B15 and B2 of docs/design/rust-domain-authority.md on the 141 rows of `branch_table_large`: the patches of a first
/// sync, merged as in 16 ms, and its snapshot cost no more than its events; a sync that changes nothing costs at most
/// 1 KiB, the toggles of the sync state, also with a patch after every event (the second sync turns the statuses of the
/// first, `Created`, into `Unchanged`, so the third measures it). A window folding the patches holds the snapshot
#[tokio::test]
async fn the_patches_of_a_large_table_cost_less_than_its_events() {
  let directory = tempfile::TempDir::new().unwrap();
  test_utils::repo_template::templates::branch_table_large().build(directory.path()).unwrap();
  let path = directory.path().to_str().unwrap();
  let git = GitCommandExecutor::new();
  let mut state = TableState::with_prefix("user");
  let mut view = View::new(new_epoch());
  let epoch = view.version().epoch;

  let (first, events) = patches_of_sync(&git, path, &mut state, &mut view, EVENTS_PER_PATCH).await;
  assert_eq!(state.order().len(), 141);
  let event_bytes = json_bytes(&events);
  assert!(json_bytes(&first) <= event_bytes, "patches {} > events {event_bytes}", json_bytes(&first));
  assert!(json_bytes(&[view.snapshot()]) <= event_bytes);
  let (second, events) = patches_of_sync(&git, path, &mut state, &mut view, EVENTS_PER_PATCH).await;
  assert!(json_bytes(&second) <= json_bytes(&events));
  let (third, _) = patches_of_sync(&git, path, &mut state, &mut view, 1).await;
  assert!(json_bytes(&third) <= 1024, "{} bytes: {third:#?}", json_bytes(&third));

  let patches = first.into_iter().chain(second).chain(third).collect();
  assert_eq!(fold(epoch, patches), view.snapshot());
}

/// Moves `test/virtual/auth` as another process would, once the sync grouped the commits and before it builds them
#[derive(Clone)]
struct MovingReporter {
  events: TestReporter,
  git: GitCommandExecutor,
  path: String,
  moved_to: String,
}

impl ProgressReporter for MovingReporter {
  fn send(&self, event: SyncEvent) -> anyhow::Result<()> {
    if matches!(event, SyncEvent::BranchesGrouped { .. }) {
      self.git.execute_command(&["branch", "--force", "test/virtual/auth", &self.moved_to], &self.path)?;
    }
    self.events.send(event)
  }
}

/// A virtual branch another process moved while the sync built it asks for one more sync (`SyncReport::retry`), which
/// builds it; its row says the error until then
#[tokio::test]
async fn a_branch_moved_by_another_process_asks_for_a_retry() {
  let repo = TestRepo::new();
  let base = repo.create_commit("Initial commit", "README.md", "# Test");
  repo.create_commit("(auth) Add login", "login.txt", "login");
  let git = GitCommandExecutor::new();
  let reporter = MovingReporter {
    events: TestReporter::new(),
    git: git.clone(),
    path: repo.path_str().to_string(),
    moved_to: base,
  };
  let report = sync_branches(&git, repo.path_str(), "test", reporter.clone(), SyncOptions::default()).await.unwrap();
  assert!(report.retry);
  let mut state = TableState::with_prefix("user");
  run_sync(&mut state, reporter.events.get_events());
  let auth = state.branch("auth").unwrap();
  assert_eq!((auth.sync.status, auth.sync.has_error), (domain_types::session::BranchStatus::Error, true));

  let events = TestReporter::new();
  let retried = sync_branches(&git, repo.path_str(), "test", events.clone(), SyncOptions::default()).await.unwrap();
  assert!(!retried.retry);
  run_sync(&mut state, events.get_events());
  assert_eq!(state.branch("auth").unwrap().sync.status, domain_types::session::BranchStatus::Updated);
}

/// The view of a seeded session is what the rules derive of the frame, `cached`, at the first version of its epoch; a
/// window that holds it catches up by one patch to the view sent since, one that holds the current view gets nothing,
/// any other the snapshot. The seed seeds every window that holds it while the session lives: a reload of a window
/// that got the table of this run installs the seed again, and the session can't tell whether the page before it saw
/// that table (a channel to a page that went away never fails a send), so it catches up from the seed too
#[test]
fn a_seeded_view_is_the_frame_at_the_first_version_and_a_window_that_holds_it_catches_up() {
  let frame = frame_of(&key(), None, &synced_state(), &answered_facts());
  let (mut state, facts) = frame.seed();
  let mut view = View::seeded(5, &state, &facts);
  let seed = view.snapshot();
  assert_eq!(seed.version, Version { epoch: 5, seq: 0 });
  assert!(seed.cached);
  assert_eq!(seed.order, ["auth", "ui"]);
  assert_eq!(seed.facts.robots.head.state, FactState::Cached);
  assert_eq!(view.join(Some(seed.version)), Joined::Holds);

  run_sync(&mut state, sync_events(CommitSyncStatus::Created, BranchSyncStatus::Updated));
  view.diff(&state, &facts).unwrap();
  state.apply(SyncEvent::RemoteStatusUpdate(remote_status("ui", &["copy-u1"])));
  view.diff(&state, &facts).unwrap();
  let Joined::CatchUp(catch_up) = view.join(Some(seed.version)) else {
    panic!("a window that holds the seed catches up");
  };
  assert_eq!((catch_up.base, catch_up.next), (seed.version, Version { epoch: 5, seq: 2 }));
  assert_eq!(catch_up.changes.cached, Some(false));
  let mut window = seed.clone();
  apply_patch(&mut window, *catch_up.clone()).unwrap();
  assert_eq!(window, view.snapshot());
  // a reload of that window holds the seed again: the same catch-up
  assert_eq!(view.join(Some(seed.version)), Joined::CatchUp(catch_up));
  assert_eq!(view.join(Some(view.version())), Joined::Holds);
  assert_eq!(view.join(Some(Version { epoch: 4, seq: 0 })), Joined::Snapshot(Box::new(view.snapshot())));
  assert_eq!(view.join(None), Joined::Snapshot(Box::new(view.snapshot())));
}

/// A root no branch is built on any more whose stack branch still has an open pull request (the stack no longer forks)
/// offers the close of that pull request under `stack:<root>`, as a whole stack does, which the page shows while it no
/// longer matches the stack; on the frame of an earlier run it waits for the first sync
#[test]
fn the_pull_request_of_a_stack_that_is_no_more_closes_and_waits_for_the_first_sync_on_the_frame() {
  let state = synced_state();
  let mut facts = answered_facts();
  let listing = PullRequestsResult {
    pull_requests: [("ui".to_owned(), pull_request("ui", 7))].into(),
    stack_pull_requests: [("auth".to_owned(), pull_request("stack/auth", 12))].into(),
    ..PullRequestsResult::unavailable(github())
  };
  facts.apply(at(4), FactResult::PullRequests(listing));
  let close = |view: &RepositoryView| {
    let actions = view.actions.get("stack:auth")?;
    actions
      .iter()
      .find(|action| action.id == ActionId::CloseStackPullRequest)
      .map(|action| action.availability.clone())
  };
  let fresh = View::opened(1, &state, &facts).snapshot();
  assert_eq!(fresh.branches["auth"].structure.whole_stack, None, "auth heads no stack");
  assert_eq!(close(&fresh), Some(Availability::Enabled));
  let (seeded, seeded_facts) = frame_of(&key(), None, &state, &facts).seed();
  assert_eq!(
    close(&View::seeded(2, &seeded, &seeded_facts).snapshot()),
    Some(Availability::Disabled { reason: ActionBlocker::Cached })
  );
}

/// The table of `user` after its first sync (`sync_events`), the facts its rows read, the view of it and its snapshot
fn first_synced_view() -> (TableState, FactStore, View, RepositoryView) {
  let mut state = TableState::with_prefix("user");
  // the steps of the rows, which the actions are offered by, read the table of the sync
  let facts = synced_facts(&BranchTable::default());
  let mut view = View::new(3);
  run_sync(&mut state, sync_events(CommitSyncStatus::Created, BranchSyncStatus::Created));
  view.diff(&state, &facts).unwrap();
  let before = view.snapshot();
  (state, facts, view, before)
}

/// The plan of a fixup of `auth`'s `a1`: its fixup `a2`
fn auth_fixups() -> AutosquashPlan {
  AutosquashPlan {
    groups: vec![PlannedGroup {
      target: "a1".to_owned(),
      target_subject: "(auth) Add login".to_owned(),
      target_parts: SubjectParts::default(),
      branch: Some("auth".to_owned()),
      folded: vec![PlannedFixup {
        commit_id: "a2".to_owned(),
        subject: "fixup! (auth) Add login".to_owned(),
        subject_parts: SubjectParts::default(),
        kind: FixupKind::Fixup,
      }],
    }],
    orphans: Vec::new(),
  }
}

/// Whether the view offers Squash Fixups of `branch`
fn offers_squash(view: &RepositoryView, branch: &str) -> bool {
  let actions = view.actions.get(branch).unwrap_or_else(|| panic!("no actions of {branch}: {:?}", view.actions.keys()));
  actions.iter().any(|action| action.id == ActionId::SquashFixups)
}

/// The plan of the fixups is a section of the table the sync that planned it commits: its patch carries it, a window
/// that catches up from a seed gets it, the frame keeps it, a sync without fixups clears it; Squash Fixups is offered
/// only of the branch a fixup folds into
#[test]
fn the_plan_of_the_fixups_comes_with_the_table_of_each_sync_and_its_frame() {
  let (mut state, facts, mut view, before) = first_synced_view();
  assert!(!offers_squash(&before, "auth"));

  let mut events = sync_events(CommitSyncStatus::Unchanged, BranchSyncStatus::Unchanged);
  events.insert(1, SyncEvent::Fixups { plan: auth_fixups() });
  run_sync(&mut state, events);
  let patch = view.diff(&state, &facts).unwrap();
  assert_eq!(patch.changes.fixups, Some(auth_fixups()));
  let planned = view.snapshot();
  assert_eq!(planned.sections.fixups, auth_fixups());
  assert!(offers_squash(&planned, "auth"));
  assert!(!offers_squash(&planned, "ui"));
  // the catch-up of a window that holds the view before brings the plan
  let catch_up = diff_views(&before, &planned);
  let mut window = before;
  apply_patch(&mut window, catch_up).unwrap();
  assert_eq!(window.sections.fixups, auth_fixups());

  // the frame of the table seeds the plan, the rows of the next start show it before their first sync
  let (seeded, seeded_facts) = frame_of(&key(), None, &state, &facts).seed();
  let start = View::seeded(4, &seeded, &seeded_facts).snapshot();
  assert_eq!(start.sections.fixups, auth_fixups());
  assert!(offers_squash(&start, "auth"));

  // a failed sync restores the plan of the table before it
  state.begin_sync();
  state.apply(grouping(vec![grouped("auth", &["a3", "a2", "a1"])]));
  state.apply(SyncEvent::Fixups { plan: AutosquashPlan::default() });
  state.finish_sync(Err(ApiError::new(ErrorCode::Internal, "the sync failed")));
  assert_eq!(state.parts.sections.fixups, auth_fixups());

  // a sync that finds no fixup sends the empty plan, which clears it
  let mut events = sync_events(CommitSyncStatus::Unchanged, BranchSyncStatus::Unchanged);
  events.insert(1, SyncEvent::Fixups { plan: AutosquashPlan::default() });
  run_sync(&mut state, events);
  let patch = view.diff(&state, &facts).unwrap();
  assert_eq!(patch.changes.fixups, Some(AutosquashPlan::default()));
  assert!(!offers_squash(&view.snapshot(), "auth"));
}

/// The integration of the archived branch `name`, as its detection reports it
fn detected(name: &str) -> SyncEvent {
  let mut info = integrated_branch_info();
  name.clone_into(&mut info.name);
  SyncEvent::BranchIntegrationDetected { info }
}

/// The archived branches a run that committed reported no integration of are unchecked in the section of its table: the
/// patch of the run carries them, a window that catches up from a seed gets them (a reload ends no run there), the frame
/// keeps them, a later result takes its name out, and a failed sync restores them
#[test]
fn the_archived_branches_a_run_reported_no_integration_of_are_unchecked_in_its_table() {
  let (detected_name, failed) = ("user/archived/2026-12-01/a", "user/archived/2026-12-01/b");
  let found = || SyncEvent::ArchivedBranchesFound {
    branch_names: vec![detected_name.to_owned(), failed.to_owned()],
    newly_archived: Vec::new(),
  };
  let (mut state, facts, mut view, before) = first_synced_view();

  // while the run detects, a name without a result waits for it
  state.begin_sync();
  for event in sync_events(CommitSyncStatus::Unchanged, BranchSyncStatus::Unchanged) {
    state.apply(event);
  }
  state.apply(found());
  state.apply(detected(detected_name));
  assert_eq!(state.sections().archived.unchecked, Vec::<String>::new());
  state.finish_sync(Ok(()));
  assert_eq!(state.sections().archived.unchecked, [failed]);
  let patch = view.diff(&state, &facts).unwrap();
  assert_eq!(patch.changes.archived.and_then(|archived| archived.unchecked), Some(vec![failed.to_owned()]));
  let committed = view.snapshot();
  // the catch-up of a window that holds the view before brings them
  let catch_up = diff_views(&before, &committed);
  let mut window = before;
  apply_patch(&mut window, catch_up).unwrap();
  assert_eq!(window.sections.archived.unchecked, [failed]);

  // the frame of the table seeds them: the next start shows them as the run left them
  let (seeded, seeded_facts) = frame_of(&key(), None, &state, &facts).seed();
  assert_eq!(View::seeded(4, &seeded, &seeded_facts).snapshot().sections.archived.unchecked, [failed]);

  // a failed sync restores them, though it reported the branch meanwhile
  state.begin_sync();
  state.apply(found());
  state.apply(detected(failed));
  assert_eq!(state.sections().archived.unchecked, Vec::<String>::new(), "a result takes the name out");
  state.finish_sync(Err(ApiError::new(ErrorCode::Internal, "the sync failed")));
  assert_eq!(state.sections().archived.unchecked, [failed]);

  // a run that reports it leaves none unchecked
  run_sync(&mut state, vec![found(), detected(detected_name), detected(failed)]);
  assert_eq!(state.sections().archived.unchecked, Vec::<String>::new());
  let patch = view.diff(&state, &facts).unwrap();
  assert_eq!(patch.changes.archived.and_then(|archived| archived.unchecked), Some(Vec::new()));
}

/// The patch between two views of a session brings the one to the other, the parts that went included; the views
/// alike patch nothing
#[test]
fn the_patch_between_two_views_brings_the_one_to_the_other() {
  let mut state = TableState::with_prefix("user");
  let mut view = View::new(3);
  run_sync(&mut state, sync_events(CommitSyncStatus::Created, BranchSyncStatus::Created));
  state.apply_operation(OperationPatch::Admitted(operation("push-ui", 1)));
  view.diff(&state, &FactStore::new()).unwrap();
  let from = view.snapshot();

  run_sync(&mut state, vec![grouping(vec![grouped("ui", &["u2", "u1"])])]);
  state.apply_operation(OperationPatch::Ended(OperationId("push-ui".to_owned())));
  state.apply_operation(OperationPatch::Admitted(operation("push-auth", 2)));
  view.diff(&state, &answered_facts()).unwrap();
  let to = view.snapshot();
  let patch = diff_views(&from, &to);
  assert_eq!((patch.base, patch.next), (from.version, to.version));
  assert_eq!(patch.changes.removed_branches, ["auth"]);
  let mut window = from;
  apply_patch(&mut window, patch).unwrap();
  assert_eq!(window, to);
  assert!(diff_views(&to, &to).changes.is_empty());
}
