//! The pull requests of a session: the listings and the app's writes in their order, the rule of a fact without an
//! answer, the pull requests the app created

use crate::facts::{Observation, Seq};
use crate::pull_request_facts::{CREATED_KEEP, PullRequestSubject, PullRequestWrite, PullRequestsFact, PushedHead};
use domain_types::error::{ApiError, ErrorCode};
use domain_types::fixtures::pull_request;
use domain_types::pull_request::{
  KnownMergedPullRequests, MergedPullRequest, PullRequest, PullRequestAvailability, PullRequestState, PullRequestsResult, Reviewer, ReviewerState, TokenSource, ViewerPermission,
};
use domain_types::session::FactState;
use pretty_assertions::assert_eq;
use std::collections::BTreeMap;
use std::time::Duration;

fn at(seq: u32, seconds: u64) -> Observation {
  Observation {
    seq: Seq(seq),
    inputs: 0,
    at: Duration::from_secs(seconds),
    observed_at: 1_700_000_000 + u32::try_from(seconds).unwrap(),
  }
}

fn available() -> PullRequestAvailability {
  PullRequestAvailability::Available {
    owner: "acme".to_owned(),
    name: "monorepo".to_owned(),
  }
}

fn listing(pull_requests: &[PullRequest]) -> PullRequestsResult {
  PullRequestsResult {
    pull_requests: pull_requests
      .iter()
      .map(|pull_request| (pull_request.head_ref_name.trim_start_matches("user/virtual/").to_owned(), pull_request.clone()))
      .collect(),
    ..PullRequestsResult::unavailable(available())
  }
}

fn reviewer(login: &str, state: ReviewerState) -> Reviewer {
  Reviewer {
    login: login.to_owned(),
    state,
    requested: false,
  }
}

fn names(map: &BTreeMap<String, PullRequest>) -> Vec<(&str, u32)> {
  map.iter().map(|(name, pull_request)| (name.as_str(), pull_request.number)).collect()
}

/// A listing that started before a retarget, a request of reviewers and a close answers after them: each pull request
/// stays as the write left it, the others take the listing; the listing after the writes takes all
#[test]
fn a_late_listing_keeps_the_retarget_the_reviewers_and_the_close_written_after_it_started() {
  let mut fact = PullRequestsFact::default();
  let (auth, login, docs, ui) = (pull_request("auth", 1), pull_request("login", 2), pull_request("docs", 3), pull_request("ui", 4));
  fact.answer(at(1, 10), listing(&[auth.clone(), login.clone(), docs.clone(), ui.clone()]));
  // the listing numbered 2 starts, then the writes apply
  assert!(fact.write(
    Seq(3),
    Duration::from_secs(11),
    "user",
    PullRequestWrite::Retargeted {
      number: 1,
      base: "user/virtual/core".to_owned()
    }
  ));
  assert!(fact.write(
    Seq(4),
    Duration::from_secs(11),
    "user",
    PullRequestWrite::ReviewersRequested {
      number: 2,
      requested: vec!["Alice".to_owned()]
    }
  ));
  assert!(fact.write(Seq(5), Duration::from_secs(11), "user", PullRequestWrite::Closed { number: 3 }));
  let mut ui_listed = ui;
  ui_listed.title = "Renamed".to_owned();
  assert!(fact.answer(at(2, 12), listing(&[auth.clone(), login.clone(), docs.clone(), ui_listed.clone()])));
  let view = fact.view();
  assert_eq!(view.pull_requests["auth"].base_ref_name, "user/virtual/core");
  assert_eq!(
    view.pull_requests["login"].reviewers,
    vec![Reviewer {
      requested: true,
      ..reviewer("Alice", ReviewerState::Requested)
    }]
  );
  assert_eq!(view.pull_requests["docs"].state, PullRequestState::Closed);
  assert_eq!(view.pull_requests["ui"], ui_listed);

  // a listing that started after the writes is what GitHub says
  fact.answer(at(6, 13), listing(&[auth.clone(), login, docs.clone(), ui_listed]));
  assert_eq!(fact.view().pull_requests["auth"], auth);
  assert_eq!(fact.view().pull_requests["docs"], docs);
}

/// The repository of a listing and what the token may do there go with the listing: a failure GitHub recovers from
/// keeps them as the pull requests, one without a listing to stand on has none, never "no access"
#[test]
fn the_permission_of_the_token_goes_with_the_listing() {
  let mut fact = PullRequestsFact::default();
  let listed = |permission| PullRequestsResult {
    viewer_permission: permission,
    ..listing(&[pull_request("auth", 1)])
  };
  assert!(fact.answer(at(1, 10), listed(Some(ViewerPermission::Maintain))));
  let held = |fact: &PullRequestsFact| (fact.view().repository.clone(), fact.view().viewer_permission);
  assert_eq!(held(&fact), (Some("acme/monorepo".to_owned()), Some(ViewerPermission::Maintain)));
  fact.answer(at(2, 11), PullRequestsResult::unavailable(PullRequestAvailability::Error { message: "offline".to_owned() }));
  assert_eq!(held(&fact), (Some("acme/monorepo".to_owned()), Some(ViewerPermission::Maintain)));
  assert!(fact.answer(at(3, 12), listed(Some(ViewerPermission::Read))));
  assert_eq!(fact.view().viewer_permission, Some(ViewerPermission::Read));
  fact.answer(at(4, 13), PullRequestsResult::unavailable(PullRequestAvailability::SignedOut));
  assert_eq!(held(&fact), (None, None));
}

/// Before the first answer the pull requests are loading; a listing that fails without one is unavailable with the
/// reason, never an empty listing; a write of a pull request the session doesn't have changes nothing
#[test]
fn a_failed_listing_is_unavailable_never_empty() {
  let mut fact = PullRequestsFact::default();
  assert_eq!(fact.view().head.state, FactState::Loading);
  assert_eq!(fact.view().head.value, None);
  let error = PullRequestAvailability::Error { message: "offline".to_owned() };
  assert!(fact.answer(at(1, 10), PullRequestsResult::unavailable(error.clone())));
  assert_eq!(fact.view().head.value, Some(error));
  assert_eq!(
    fact.view().head.state,
    FactState::Unavailable {
      reason: ApiError::new(ErrorCode::NetworkError, "offline")
    }
  );
  assert!(!fact.write(Seq(2), Duration::from_secs(11), "user", PullRequestWrite::Closed { number: 7 }));
  // GitHub is not where the branches are: an answer, nothing listed
  fact.answer(at(3, 12), PullRequestsResult::unavailable(PullRequestAvailability::NotGitHub));
  assert_eq!(fact.view().head.state, FactState::Fresh);
}

/// A failure GitHub recovers from (an error, the rate limit) after a listing keeps it, stale with the reason; once the
/// token is gone no listing stands
#[test]
fn a_failed_refresh_after_a_listing_keeps_it_stale() {
  let mut fact = PullRequestsFact::default();
  fact.answer(at(1, 10), listing(&[pull_request("auth", 1)]));
  assert_eq!(fact.view().head.state, FactState::Fresh);
  let limited = PullRequestAvailability::RateLimited { retry_at: 1_800_000_000 };
  assert!(fact.answer(at(2, 20), PullRequestsResult::unavailable(limited.clone())));
  assert_eq!(fact.view().head.value, Some(limited));
  assert!(matches!(fact.view().head.state, FactState::Stale { reason: Some(_) }));
  assert_eq!(names(&fact.view().pull_requests), vec![("auth", 1)]);

  let rejected = PullRequestAvailability::NotAuthenticated { source: TokenSource::BranchDeck };
  fact.answer(at(3, 30), PullRequestsResult::unavailable(rejected));
  assert!(matches!(fact.view().head.state, FactState::Unavailable { .. }));
  assert_eq!(names(&fact.view().pull_requests), vec![]);
  // and a failure after it is no listing either
  fact.answer(at(4, 40), PullRequestsResult::unavailable(PullRequestAvailability::Error { message: "offline".to_owned() }));
  assert!(matches!(fact.view().head.state, FactState::Unavailable { .. }));
}

/// A listing that answers the same pull requests changes nothing (the page keeps every object); an older answer than
/// the last one is dropped
#[test]
fn a_listing_of_the_same_pull_requests_changes_nothing() {
  let mut fact = PullRequestsFact::default();
  let pull_requests = [pull_request("auth", 1), pull_request("login", 2)];
  assert!(fact.answer(at(1, 10), listing(&pull_requests)));
  assert!(!fact.answer(at(2, 20), listing(&pull_requests)));
  assert_eq!(fact.view().head.seq, 2);
  assert!(!fact.answer(at(1, 30), listing(&[])));
  assert_eq!(names(&fact.view().pull_requests), vec![("auth", 1), ("login", 2)]);
}

/// A pull request the app created is there at once and stays while the search doesn't list it (or lists a closed one),
/// until it lists it or `CREATED_KEEP` passed; one of a whole stack goes to the stacks
#[test]
fn a_created_pull_request_stays_until_the_search_lists_it() {
  let mut fact = PullRequestsFact::default();
  fact.answer(at(1, 10), listing(&[]));
  let created = pull_request("auth", 9);
  assert!(fact.write(
    Seq(2),
    Duration::from_secs(10),
    "user",
    PullRequestWrite::Created {
      pull_request: Box::new(created.clone())
    }
  ));
  fact.answer(at(3, 20), listing(&[]));
  assert_eq!(names(&fact.view().pull_requests), vec![("auth", 9)]);
  let mut closed = pull_request("auth", 5);
  closed.state = PullRequestState::Closed;
  fact.answer(at(4, 30), listing(&[closed.clone()]));
  assert_eq!(names(&fact.view().pull_requests), vec![("auth", 9)]);
  fact.answer(at(5, 40), listing(&[created]));
  fact.answer(at(6, 50), listing(&[closed]));
  assert_eq!(names(&fact.view().pull_requests), vec![("auth", 5)]);

  let mut stack = pull_request("air", 12);
  stack.head_ref_name = "user/stack/air".to_owned();
  fact.write(Seq(7), Duration::from_secs(60), "user", PullRequestWrite::Created { pull_request: Box::new(stack) });
  assert_eq!(names(&fact.view().stack_pull_requests), vec![("air", 12)]);
  fact.answer(at(8, 60 + CREATED_KEEP.as_secs() + 1), listing(&[]));
  assert_eq!(names(&fact.view().stack_pull_requests), vec![]);
}

/// The rules are read for the bases of the open pull requests someone approved, a whole stack's too; an unknown base is
/// the target of the baseline
#[test]
fn the_rules_are_of_the_bases_of_the_approved_open_pull_requests() {
  let mut fact = PullRequestsFact::default();
  let approved = |branch: &str, number: u32, base: &str| PullRequest {
    base_ref_name: base.to_owned(),
    reviewers: vec![reviewer("alice", ReviewerState::Approved)],
    ..pull_request(branch, number)
  };
  let mut merged = approved("ui", 4, "release");
  merged.state = PullRequestState::Merged;
  let mut result = listing(&[approved("auth", 1, "master"), approved("login", 2, "user/virtual/auth"), pull_request("docs", 3), merged]);
  result.stack_pull_requests.insert("air".to_owned(), approved("air", 5, "main"));
  fact.answer(at(1, 10), result.clone());
  // a pull request into a virtual branch is checked against the target it is retargeted into (D11)
  assert_eq!(fact.approved_bases(Some("origin/master"), "user"), vec!["main", "master"]);
  // a base GitHub didn't name is the target of the baseline, none without a table
  result.pull_requests.insert("ui".to_owned(), approved("ui", 6, ""));
  fact.answer(at(2, 20), result);
  assert_eq!(fact.approved_bases(Some("origin/release"), "user"), vec!["main", "master", "release"]);
  assert_eq!(fact.approved_bases(None, "user"), vec!["main", "master"]);
}

/// The listing after a push shows the pushed commit, or still an old head of a pushed branch
#[test]
fn a_listing_shows_the_pushed_head_or_an_old_one() {
  let result = listing(&[pull_request("auth", 1)]);
  let head = |subject: PullRequestSubject, tip: Option<&str>| PushedHead {
    subject,
    tip: tip.map(str::to_owned),
  };
  assert!(!head(PullRequestSubject::Branch("auth".to_owned()), Some("auth-tip")).shows_old_head(&result));
  assert!(head(PullRequestSubject::Branch("auth".to_owned()), Some("new")).shows_old_head(&result));
  assert!(!head(PullRequestSubject::Branch("docs".to_owned()), Some("new")).shows_old_head(&result));
  assert!(!head(PullRequestSubject::Stack("auth".to_owned()), Some("new")).shows_old_head(&result));
  assert!(!head(PullRequestSubject::Branch("auth".to_owned()), None).shows_old_head(&result));
}

/// The merge methods of the repository go with the listing as the permission does; a merge by the click marks the pull
/// request merged at once (it lands its subject before a listing shows it) and ends its auto-merge, whose enable and
/// cancel go into it too; a listing before them keeps them
#[test]
fn a_merge_and_the_auto_merge_go_into_the_pull_request_at_once_and_the_methods_with_the_listing() {
  use domain_types::pull_request::{MergeMethod, MergeMethods};
  let mut fact = PullRequestsFact::default();
  let methods = MergeMethods {
    rebase: true,
    auto_merge: true,
    ..MergeMethods::default()
  };
  let listed = PullRequestsResult {
    merge_methods: Some(methods),
    ..listing(&[pull_request("auth", 1)])
  };
  assert!(fact.answer(at(1, 10), listed.clone()));
  assert_eq!(fact.view().merge_methods, Some(methods));
  let auth = |fact: &PullRequestsFact| fact.view().pull_requests["auth"].clone();
  let auto = PullRequestWrite::AutoMerge {
    number: 1,
    method: Some(MergeMethod::Rebase),
  };
  assert!(fact.write(Seq(2), Duration::from_secs(11), "user", auto));
  assert_eq!(auth(&fact).auto_merge, Some(MergeMethod::Rebase));
  assert!(fact.write(Seq(3), Duration::from_secs(12), "user", PullRequestWrite::Merged { number: 1 }));
  assert_eq!((auth(&fact).state, auth(&fact).auto_merge), (PullRequestState::Merged, None));
  // a listing that started before the merge keeps it
  fact.answer(at(2, 13), listed);
  assert_eq!(auth(&fact).state, PullRequestState::Merged);
}

/// The merged pull requests of a listing, with their merge commits, stay beside the view (and so out of the frame, which
/// holds the view): a listing that differs only in them changes no part of it. A failure GitHub recovers from keeps
/// them with the listing; a sign-out drops them
#[test]
fn the_merged_pull_requests_of_a_listing_stay_out_of_the_view_and_the_frame() {
  let merged = MergedPullRequest {
    number: 7,
    head_ref_name: "user/virtual/auth".to_owned(),
    head_ref_oid: "1".repeat(40),
    merge_commit: "2".repeat(40),
    merge_author_email: Some("1+user@users.noreply.github.com".to_owned()),
    merged_at: 1_700_000_500,
  };
  let auth = pull_request("auth", 1);
  let with_merged = PullRequestsResult {
    merged_pull_requests: vec![merged.clone()],
    ..listing(std::slice::from_ref(&auth))
  };
  let mut fact = PullRequestsFact::default();
  let mut without = PullRequestsFact::default();
  fact.answer(at(1, 10), listing(std::slice::from_ref(&auth)));
  without.answer(at(1, 10), listing(std::slice::from_ref(&auth)));
  assert!(!fact.answer(at(2, 11), with_merged), "the merged ones change no part of the view");
  assert_eq!(fact.view().pull_requests, without.view().pull_requests);
  assert!(!serde_json::to_string(fact.view()).unwrap().contains(&merged.merge_commit));
  assert_eq!(fact.merged(), Some(&KnownMergedPullRequests::new(vec![merged.clone()])));

  fact.answer(at(3, 12), PullRequestsResult::unavailable(PullRequestAvailability::Error { message: "offline".to_owned() }));
  assert_eq!(fact.merged(), Some(&KnownMergedPullRequests::new(vec![merged])), "a failure keeps the last listing");
  fact.answer(at(4, 13), PullRequestsResult::unavailable(PullRequestAvailability::SignedOut));
  assert_eq!(fact.merged(), None);
}

/// A listing that started before a shown-review write keeps the write (both an update and a close); a listing that
/// started after the write takes what GitHub says
#[test]
fn a_late_listing_keeps_a_shown_review_written_after_it_started() {
  use domain_types::pull_request::{ShownReview, ShownState};
  let shown_of = |branch: &str, number: u32, head: &str, landed: &[&str]| ShownReview {
    pull_request: PullRequest {
      head_ref_name: format!("user/review/{branch}/head"),
      base_ref_name: format!("user/review/{branch}/base"),
      head_ref_oid: head.to_owned(),
      ..pull_request(branch, number)
    },
    reviewers: vec!["alice".to_owned()],
    landed: landed.iter().map(|it| (*it).to_owned()).collect(),
    state: ShownState::InReview {
      waiting: vec!["alice".to_owned()],
    },
    base_missing: false,
    prefix_missing: false,
    created_at: 1,
  };
  let stale_auth = shown_of("auth", 10, "s1", &[]);
  let stale_login = shown_of("login", 11, "l1", &[]);
  let extended_auth = shown_of("auth", 10, "h2", &["s1", "s2"]);
  let with_shown = |entries: &[(&str, ShownReview)]| PullRequestsResult {
    shown_reviews: entries.iter().map(|(branch, review)| ((*branch).to_owned(), review.clone())).collect(),
    ..listing(&[])
  };

  let mut fact = PullRequestsFact::default();
  fact.answer(at(1, 10), with_shown(&[("auth", stale_auth.clone()), ("login", stale_login.clone())]));
  // listing 2 starts before these writes apply
  assert!(fact.write(
    Seq(3),
    Duration::from_secs(11),
    "user",
    PullRequestWrite::Shown {
      branch: "auth".to_owned(),
      review: Some(Box::new(extended_auth.clone()))
    }
  ));
  assert!(fact.write(
    Seq(4),
    Duration::from_secs(11),
    "user",
    PullRequestWrite::Shown {
      branch: "login".to_owned(),
      review: None
    }
  ));

  // stale listing 2 must not roll back the extended review or resurrect the closed one
  fact.answer(at(2, 12), with_shown(&[("auth", stale_auth.clone()), ("login", stale_login.clone())]));
  assert_eq!(fact.view().shown_reviews.get("auth"), Some(&extended_auth));
  assert_eq!(fact.view().shown_reviews.get("login"), None);

  // newer listing 5 supersedes the writes
  fact.answer(at(5, 13), with_shown(&[("auth", stale_auth.clone()), ("login", stale_login.clone())]));
  assert_eq!(fact.view().shown_reviews.get("auth"), Some(&stale_auth));
  assert_eq!(fact.view().shown_reviews.get("login"), Some(&stale_login));
}
