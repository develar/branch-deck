use crate::armed::{by_approval, disarm_plan, disarm_request};
use domain_types::fixtures::listed_auth as listed;
use domain_types::landing::{PlannedEffect, Subject};
use domain_types::operation::{Intent, PullRequestField, Resource};
use domain_types::patronus::PatronusPushMode;
use domain_types::pull_request::{ArmScope, PullRequestState};
use pretty_assertions::assert_eq;

/// Cancel Safe Push When Approved takes the mark off an open marked pull request, does nothing of one without it, and
/// has no plan of one not open or one the listing lacks; it holds the mark of the pull request
#[test]
fn cancel_safe_push_when_approved_takes_the_mark_off_an_open_marked_pull_request() {
  let marked = listed(|it| it.armed = Some(ArmScope::Own));
  let plan = disarm_plan(&marked, 7).unwrap();
  assert_eq!((plan.effects, plan.blockers), (vec![PlannedEffect::DisarmPullRequest { number: 7 }], Vec::new()));
  assert_eq!(disarm_plan(&listed(|_| {}), 7).unwrap().effects, []);
  assert!(disarm_plan(&listed(|it| it.state = PullRequestState::Merged), 7).is_none());
  assert!(disarm_plan(&marked, 8).is_none());
  let request = disarm_request(7);
  assert_eq!(request.intent, Intent::DisarmPullRequest { number: 7 });
  assert_eq!(
    request.resources,
    [Resource::PullRequest {
      number: 7,
      field: PullRequestField::Mark
    }]
  );
}

/// The start an approval makes is a Safe Push of the default profile that lands the pull request as approved
#[test]
fn the_start_by_an_approval_is_a_safe_push_that_pushes_nothing_for_an_older_baseline() {
  let land = by_approval(Subject::branch("auth"));
  assert_eq!(
    (land.mode, land.by_approval, land.when_approved, land.create_pull_request),
    (PatronusPushMode::RebaseAutosquash, true, None, false)
  );
}

/// The listing of `pull_request` into the session of `key`
async fn list(sessions: &repository_model::session::Sessions, key: &repository_model::session::SessionKey, pull_request: domain_types::pull_request::PullRequest) {
  let mut listed = domain_types::pull_request::PullRequestsResult::unavailable(domain_types::pull_request::PullRequestAvailability::Available {
    owner: "acme".to_owned(),
    name: "monorepo".to_owned(),
  });
  listed.pull_requests.insert("auth".to_owned(), pull_request);
  let ticket = sessions.begin(key).await.unwrap();
  sessions.apply_facts(key, ticket, repository_model::facts::FactResult::PullRequests(listed)).await.unwrap();
}

/// A marked open pull request keeps its session watched without a window, its unmark lets the session go
#[tokio::test]
async fn a_marked_pull_request_keeps_its_session_watched_until_it_is_unmarked() {
  let sessions = crate::registry::registry_test::sessions();
  let key = repository_model::session::SessionKey {
    worktree: "/repo".to_owned(),
    prefix: "user".to_owned(),
  };
  // the session open, held as an operation does: no window subscribes
  let _open = sessions.hold(&key);
  let keeping = crate::armed::Keeping::default();
  let subscribers = || sessions.open_sessions().into_iter().find(|open| open.key == key).map_or(0, |open| open.subscribers);
  let mut marked = domain_types::fixtures::pull_request("auth", 7);
  marked.armed = Some(ArmScope::Own);
  list(&sessions, &key, marked.clone()).await;
  crate::armed::keep_watched(&sessions, &key, &keeping).await;
  assert_eq!(subscribers(), 1);
  // a second answer keeps the one subscription
  crate::armed::keep_watched(&sessions, &key, &keeping).await;
  assert_eq!(subscribers(), 1);
  marked.armed = None;
  list(&sessions, &key, marked).await;
  crate::armed::keep_watched(&sessions, &key, &keeping).await;
  tokio::task::yield_now().await;
  assert_eq!(subscribers(), 0);
}
