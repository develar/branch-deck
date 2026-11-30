use crate::client::{GitHubPullRequestDto, PreMergeCheckResponse, PreMergeCommitDto};
use crate::fake_patronus::{FakePatronus, start_fake};
use crate::review::{REVIEW_CHECK_UNAVAILABLE, ReviewSubject, to_requirement};
use crate::service::PatronusService;
use crate::service_test::{service, token};
use domain_types::patronus::{PatronusAvailability, ReviewPathsSource, ReviewerApprovalState};
use pretty_assertions::assert_eq;
use std::sync::Arc;
use std::sync::atomic::Ordering;

fn commits() -> Vec<PreMergeCommitDto> {
  vec![PreMergeCommitDto {
    hash: "tip".to_string(),
    is_merge_commit: false,
    message: "AIR-1 fix".to_string(),
    author_name: "Me".to_string(),
    author_email: "me@jetbrains.com".to_string(),
    commiter_name: "Me".to_string(),
    commiter_email: "me@jetbrains.com".to_string(),
    author_date: "2026-10-14T09:30:00Z".to_string(),
    committer_date: "2026-10-14T09:30:00Z".to_string(),
    changed_paths: vec!["plugins/air/src/A.kt".to_string()],
  }]
}

fn subject(commits: &[PreMergeCommitDto]) -> ReviewSubject<'_> {
  ReviewSubject {
    repository: "https://git.jetbrains.team/ij/ultimate.git",
    space_name: Some("ultimate"),
    target_branch: "master",
    source_branch: "me/virtual/AIR-1",
    commits,
    base: "base",
  }
}

/// A Patronus whose pre-check wants approvals, and the service asking it
async fn approvals_required() -> (Arc<FakePatronus>, PatronusService, Vec<PreMergeCommitDto>) {
  let (fake, client) = start_fake().await;
  let (service, _) = service(client, token("t"));
  fake.review_required.store(true, Ordering::SeqCst);
  (fake, service, commits())
}

#[tokio::test]
async fn no_merge_request_is_looked_up_when_no_approval_is_needed() {
  let (fake, client) = start_fake().await;
  let (service, _) = service(client, token("t"));
  let commits = commits();
  let requirement = service.review_requirement(&subject(&commits), false).await.unwrap();
  assert!(!requirement.required);
  assert_eq!((fake.check_calls.load(Ordering::SeqCst), fake.merge_request_calls.load(Ordering::SeqCst)), (1, 0));

  // the same commits: cached
  service.review_requirement(&subject(&commits), false).await.unwrap();
  assert_eq!(fake.check_calls.load(Ordering::SeqCst), 1);
  // Patronus finds the repository by its URL
  assert_eq!(
    *fake.checked_repositories.lock().unwrap(),
    [serde_json::json!("https://git.jetbrains.team/ij/ultimate.git")]
  );
}

/// Off Space a branch has no merge request of Space: none is looked up, whatever the pre-check wants
#[tokio::test]
async fn no_merge_request_is_looked_up_off_space() {
  let (fake, service, commits) = approvals_required().await;
  let subject = ReviewSubject {
    repository: "https://github.com/JetBrains/ultimate.git",
    space_name: None,
    ..subject(&commits)
  };
  let requirement = service.review_requirement(&subject, false).await.unwrap();
  assert!(requirement.required);
  assert_eq!(requirement.merge_request, None);
  assert_eq!((fake.check_calls.load(Ordering::SeqCst), fake.merge_request_calls.load(Ordering::SeqCst)), (1, 0));
  assert_eq!(*fake.checked_repositories.lock().unwrap(), [serde_json::json!("https://github.com/JetBrains/ultimate.git")]);
}

#[tokio::test]
async fn names_the_missing_approvals_and_checks_again_with_the_merge_request() {
  let (fake, service, commits) = approvals_required().await;

  let without = service.review_requirement(&subject(&commits), false).await.unwrap();
  assert!(without.required);
  assert_eq!(without.merge_request, None);
  assert_eq!(without.groups[0].name, "Air Plugin Release Team");
  assert!(without.groups[0].reviewers[0].suggested);

  // a merge request opened since and approved: a recheck finds it, and the check with its key passes
  *fake.merge_request.lock().unwrap() = Some(serde_json::json!({"projectKey": "IJ", "reviewKey": "IJ-CR-2", "url": "https://jetbrains.team/p/ij/reviews/2"}));
  fake.review_approved.store(true, Ordering::SeqCst);
  let with = service.review_requirement(&subject(&commits), true).await.unwrap();
  assert!(!with.required);
  assert_eq!(with.merge_request.map(|merge_request| merge_request.review_key).as_deref(), Some("IJ-CR-2"));
  assert_eq!(*fake.checked_review_keys.lock().unwrap(), [None, None, Some("IJ-CR-2".to_string())]);
  assert_eq!(fake.merge_request_calls.load(Ordering::SeqCst), 2);
}

/// A branch reviewed in a pull request is checked with it, never with a merge request, and the answer is not cached
#[tokio::test]
async fn a_check_with_a_pull_request_sends_it_and_reads_the_evaluation() {
  let (fake, service, commits) = approvals_required().await;
  *fake.pull_request_review.lock().unwrap() = Some(serde_json::json!({
    "approvalRequired": true,
    "reviewerGroups": [{"groupName": "IJPL Code Platform", "paths": ["platform/A.kt"], "requiredApprovals": 1, "collectedApprovals": 0, "approved": false, "selfApprovalAllowed": false,
      "reviewers": [
        {"spaceUsername": "ikorennoy", "fullName": "Ilya Korennoy", "githubUsername": "ikorennoy", "isAvailable": true, "isSuggested": true, "approvalState": "REVIEWING"},
        {"spaceUsername": null, "fullName": "Bot Member", "githubUsername": "bot", "isAvailable": true, "isSuggested": false, "approvalState": "NOT_ELIGIBLE"},
      ]}],
  }));
  let pull_request = GitHubPullRequestDto {
    repository: "acme/monorepo",
    number: 1078,
  };
  let requirement = service.review_check(&subject(&commits), Some(pull_request), false).await.unwrap();
  let group = &requirement.groups[0];
  assert_eq!(
    (group.required_approvals, group.collected_approvals, group.approved, group.self_approval_allowed),
    (Some(1), Some(0), Some(false), Some(false))
  );
  assert_eq!(group.reviewers[0].approval_state, Some(ReviewerApprovalState::Reviewing));
  assert_eq!(
    (group.reviewers[1].username.as_deref(), group.reviewers[1].approval_state),
    (None, Some(ReviewerApprovalState::NotEligible))
  );
  assert_eq!(
    *fake.checked_pull_requests.lock().unwrap(),
    [serde_json::json!({"repository": "acme/monorepo", "number": 1078})]
  );

  service.review_check(&subject(&commits), None, false).await.unwrap();
  assert_eq!(fake.checked_pull_requests.lock().unwrap()[1], serde_json::Value::Null);
  assert_eq!((fake.check_calls.load(Ordering::SeqCst), fake.merge_request_calls.load(Ordering::SeqCst)), (2, 0));
}

/// Patronus names the paths of an owner group, none of a branch-wide group (it reviews every changed path), and none
/// at all while its flag is off
#[test]
fn a_branch_wide_group_comes_without_paths_and_reviews_every_file() {
  let response: PreMergeCheckResponse = serde_json::from_value(serde_json::json!({
    "approvalRequired": true,
    "reviewerGroups": [
      {"groupName": "Platform Core", "reviewers": [], "paths": ["platform/Util.kt", "platform/Main.kt"], "branchWide": false},
      {"groupName": "Release Managers", "reviewers": [], "branchWide": true},
      {"groupName": "Older Server", "reviewers": []},
    ],
  }))
  .unwrap();
  let groups: Vec<_> = to_requirement(&response, None)
    .groups
    .into_iter()
    .map(|group| (group.name, group.paths, group.branch_wide, group.paths_source))
    .collect();
  assert_eq!(
    groups,
    [
      (
        "Platform Core".to_string(),
        vec!["platform/Main.kt".to_string(), "platform/Util.kt".to_string()],
        false,
        ReviewPathsSource::Patronus
      ),
      ("Release Managers".to_string(), Vec::new(), true, ReviewPathsSource::Patronus),
      ("Older Server".to_string(), Vec::new(), false, ReviewPathsSource::Unknown),
    ]
  );
}

/// A 503 backs the background checks off, so a batch of rows doesn't ask again at once; a recheck still asks
#[tokio::test]
async fn an_unavailable_check_backs_off_the_background_checks() {
  let (fake, service, commits) = approvals_required().await;
  fake.set_status(503);
  let error = service.review_check(&subject(&commits), None, true).await.unwrap_err();
  assert_eq!(
    error,
    PatronusAvailability::Error {
      message: REVIEW_CHECK_UNAVAILABLE.to_string()
    }
  );
  service.review_check(&subject(&commits), None, true).await.unwrap_err();
  assert_eq!(fake.check_calls.load(Ordering::SeqCst), 1);
  fake.set_status(200);
  assert!(service.review_check(&subject(&commits), None, false).await.unwrap().required);
  assert_eq!(fake.check_calls.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn a_required_review_is_asked_again_on_a_recheck() {
  let (fake, service, commits) = approvals_required().await;
  service.review_requirement(&subject(&commits), false).await.unwrap();
  service.review_requirement(&subject(&commits), false).await.unwrap();
  assert_eq!(fake.check_calls.load(Ordering::SeqCst), 1, "cached for two minutes");

  // the merge request was opened in the web UI meanwhile
  *fake.merge_request.lock().unwrap() = Some(serde_json::json!({"projectKey": "IJ", "reviewKey": "IJ-CR-1", "url": "u"}));
  let rechecked = service.review_requirement(&subject(&commits), true).await.unwrap();
  assert_eq!(rechecked.merge_request.map(|merge_request| merge_request.review_key).as_deref(), Some("IJ-CR-1"));
  assert_eq!(fake.merge_request_calls.load(Ordering::SeqCst), 2, "no merge request is asked again on a recheck");
}

#[tokio::test]
async fn an_unavailable_review_check_is_not_asked_again_by_itself() {
  let (fake, client) = start_fake().await;
  let (service, _) = service(client, token("t"));
  fake.set_status(503);
  let commits = commits();
  let error = service.review_requirement(&subject(&commits), false).await.unwrap_err();
  assert_eq!(error, "The review check of Patronus is unavailable right now");
  assert_eq!(fake.check_calls.load(Ordering::SeqCst), 1);
}
