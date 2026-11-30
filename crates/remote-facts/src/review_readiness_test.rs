use crate::review_readiness::{ReadinessRepository, branch_review_readiness, is_fresh, kept_review_readiness, source_branch};
use domain_types::patronus::{
  BranchReviewReadiness, MissingApprovalsReason, PatronusReviewRequirement, ReviewReadiness, ReviewReadinessBranch, ReviewStart, ReviewerApprovalState,
};
use domain_types::pull_request::{Reviewer, ReviewerState};
use object_cache::cache::ObjectCache;
use object_cache::review_answer::ReviewAnswer;
use patronus::fake_patronus::{FakePatronus, start_fake};
use patronus::service::PatronusService;
use patronus::token::{Token, TokenLookup, TokenStamp};
use pretty_assertions::assert_eq;
use serde_json::json;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use sync_core::github_repository::GitHubRepository;
use sync_core::patronus::PatronusRepository;
use test_log::test;
use test_utils::git_test_utils::TestRepo;

/// A branch of one commit on `baseline`, a Patronus that evaluates pull request #7 (the code owner is asked, hasn't
/// approved), the cache of the test
struct Setup {
  repo: TestRepo,
  tip: String,
  fake: Arc<FakePatronus>,
  service: PatronusService,
  cache: ObjectCache,
  _cache_dir: tempfile::TempDir,
}

async fn setup() -> Setup {
  let repo = TestRepo::new();
  repo.create_commit("Base", "base.txt", "base");
  let path = repo.path().to_str().unwrap();
  repo.git_executor().execute_command(&["branch", "baseline"], path).unwrap();
  repo.create_commit("IJPL-1 fix", "platform/A.kt", "a");
  let tip = repo.git_executor().execute_command(&["rev-parse", "HEAD"], path).unwrap();

  let (fake, client) = start_fake().await;
  fake.review_required.store(true, Ordering::SeqCst);
  *fake.pull_request_review.lock().unwrap() = Some(json!({
    "approvalRequired": true,
    "reviewerGroups": [{"groupName": "IJPL Code Platform", "paths": ["platform/A.kt"], "requiredApprovals": 1, "collectedApprovals": 0, "approved": false, "selfApprovalAllowed": false,
      "reviewers": [{"spaceUsername": "ikorennoy", "fullName": "Ilya Korennoy", "githubUsername": "ikorennoy", "isAvailable": true, "isSuggested": true, "approvalState": "REVIEWING"}]}],
  }));
  let service = PatronusService::new(client, |_| {
    TokenLookup::Found(Token {
      value: "t".to_string(),
      stamp: TokenStamp::Env,
    })
  });
  let cache_dir = tempfile::tempdir().unwrap();
  let cache = test_utils::process_budget::cache_in(cache_dir.path());
  Setup {
    repo,
    tip,
    fake,
    service,
    cache,
    _cache_dir: cache_dir,
  }
}

pub(crate) fn space() -> PatronusRepository {
  sync_core::patronus::parse_patronus_repository("ssh://git@git.jetbrains.team/ij/ultimate.git").expect("a Space repository")
}

pub(crate) fn github() -> GitHubRepository {
  GitHubRepository {
    owner: "acme".to_string(),
    name: "monorepo".to_string(),
  }
}

fn branch(tip: &str, start: ReviewStart, reviewers: Vec<Reviewer>) -> ReviewReadinessBranch {
  ReviewReadinessBranch {
    branch_name: "IJPL-1".to_string(),
    source: None,
    pull_request_head: None,
    tip: tip.to_string(),
    start,
    reviewers,
    author: Some("me".to_string()),
  }
}

fn reviewer(login: &str, state: ReviewerState, requested: bool) -> Reviewer {
  Reviewer {
    login: login.to_string(),
    state,
    requested,
  }
}

impl Setup {
  async fn readiness(&self, branches: &[ReviewReadinessBranch], recheck: bool) -> Vec<BranchReviewReadiness> {
    self.readiness_in(branches, recheck, true).await
  }

  /// The answers the cache keeps of `branches`, without Patronus (`kept_review_readiness`)
  async fn kept(&self, branches: &[ReviewReadinessBranch]) -> Vec<Option<BranchReviewReadiness>> {
    let (space, github) = (space(), github());
    let repository = ReadinessRepository {
      space: &space,
      github: Some(&github),
      target: "master",
      baseline: "baseline",
      branch_prefix: "me",
    };
    let path = self.repo.path().to_str().unwrap();
    kept_review_readiness(self.repo.git_executor(), path, &self.cache, &self.service, &repository, branches).await
  }

  /// `readiness`, of a repository reviewed on GitHub (`acme/monorepo`) or, without `on_github`, only on Space
  async fn readiness_in(&self, branches: &[ReviewReadinessBranch], recheck: bool, on_github: bool) -> Vec<BranchReviewReadiness> {
    let (space, github) = (space(), github());
    let repository = ReadinessRepository {
      space: &space,
      github: on_github.then_some(&github),
      target: "master",
      baseline: "baseline",
      branch_prefix: "me",
    };
    let path = self.repo.path().to_str().unwrap();
    branch_review_readiness(self.repo.git_executor(), path, &self.cache, &self.service, &repository, branches, recheck)
      .await
      .unwrap()
  }

  fn checks(&self) -> u32 {
    self.fake.check_calls.load(Ordering::SeqCst)
  }
}

#[test(tokio::test(flavor = "multi_thread"))]
async fn the_answer_about_a_pull_request_is_kept_until_a_review_changes() {
  let setup = setup().await;
  let requested = vec![
    reviewer("ikorennoy", ReviewerState::Requested, true),
    reviewer("junie-jetbrains", ReviewerState::Approved, false),
  ];
  let from_pull_request = branch(&setup.tip, ReviewStart::PullRequest { number: 7 }, requested.clone());

  let [answer] = <[BranchReviewReadiness; 1]>::try_from(setup.readiness(std::slice::from_ref(&from_pull_request), false).await).unwrap();
  assert_eq!((answer.branch_name.as_str(), answer.tip.as_str()), ("IJPL-1", setup.tip.as_str()));
  let ReviewReadiness::Missing { groups, not_counted, reason } = &answer.readiness else {
    panic!("{answer:?}")
  };
  assert_eq!(reason, &MissingApprovalsReason::ApprovalsMissing);
  assert_eq!(groups[0].requested[0].full_name.as_deref(), Some("Ilya Korennoy"));
  assert_eq!(not_counted[0].login.as_deref(), Some("junie-jetbrains"));
  let requirement = answer.requirement.unwrap();
  assert_eq!(requirement.groups[0].reviewers[0].approval_state, Some(ReviewerApprovalState::Reviewing));
  assert_eq!(*setup.fake.checked_pull_requests.lock().unwrap(), [json!({"repository": "acme/monorepo", "number": 7})]);
  // the pre-check got the commit with its path, from the object cache's diff-tree
  assert_eq!(setup.checks(), 1);

  // the same paths and reviews: kept, also after a sync onto a new baseline
  setup.readiness(std::slice::from_ref(&from_pull_request), false).await;
  assert_eq!(setup.checks(), 1);

  // a review: asked once
  let approved = branch(
    &setup.tip,
    ReviewStart::PullRequest { number: 7 },
    vec![reviewer("ikorennoy", ReviewerState::Approved, false), requested[1].clone()],
  );
  setup.readiness(std::slice::from_ref(&approved), false).await;
  setup.readiness(std::slice::from_ref(&approved), false).await;
  assert_eq!(setup.checks(), 2);

  // a recheck always asks, and keeps the answer
  setup.readiness(std::slice::from_ref(&approved), true).await;
  assert_eq!(setup.checks(), 3);
}

/// A background ask that answers after a recheck beside it keeps the answer of the recheck, which asked Patronus later
#[test(tokio::test(flavor = "multi_thread"))]
async fn a_background_answer_after_a_recheck_beside_it_keeps_the_answer_of_the_recheck() {
  let setup = setup().await;
  let (entered_tx, mut entered) = tokio::sync::mpsc::unbounded_channel::<()>();
  let (release_tx, release) = std::sync::mpsc::channel::<()>();
  let release = std::sync::Mutex::new(release);
  let hooked = AtomicU32::new(0);
  *setup.fake.review_hook.lock().unwrap() = Some(Arc::new(move |_: &serde_json::Value| {
    if hooked.fetch_add(1, Ordering::SeqCst) == 0 {
      // the background check: asked before the approval, answered after the recheck
      entered_tx.send(()).unwrap();
      release.lock().unwrap().recv().unwrap();
      None
    } else {
      Some((200, json!({"approvalRequired": false, "reviewerGroups": []})))
    }
  }));
  let from_pull_request = branch(&setup.tip, ReviewStart::PullRequest { number: 7 }, Vec::new());
  let branches = std::slice::from_ref(&from_pull_request);
  let (background, rechecked) = tokio::join!(setup.readiness(branches, false), async {
    entered.recv().await.unwrap();
    let rechecked = setup.readiness(branches, true).await;
    release_tx.send(()).unwrap();
    rechecked
  });
  assert!(matches!(background[0].readiness, ReviewReadiness::Missing { .. }), "{background:?}");
  assert_eq!(rechecked[0].readiness, ReviewReadiness::NotRequired);

  // the next background ask reads the answer of the recheck, not the older one
  let kept = setup.readiness(branches, false).await;
  assert_eq!(setup.checks(), 2);
  assert_eq!(kept[0].readiness, ReviewReadiness::NotRequired);
}

/// A start through the API sends no pull request: the answer without one is the verdict
#[test(tokio::test(flavor = "multi_thread"))]
async fn a_rest_start_is_checked_without_the_pull_request() {
  let setup = setup().await;
  let answers = setup.readiness(&[branch(&setup.tip, ReviewStart::Rest, Vec::new())], false).await;
  assert!(
    matches!(
      answers[0].readiness,
      ReviewReadiness::Missing {
        reason: MissingApprovalsReason::NoPullRequestContext,
        ..
      }
    ),
    "{answers:?}"
  );
  assert_eq!(*setup.fake.checked_pull_requests.lock().unwrap(), [serde_json::Value::Null]);
}

#[test(tokio::test(flavor = "multi_thread"))]
async fn a_failed_check_is_unavailable_and_not_kept() {
  let setup = setup().await;
  setup.fake.set_status(503);
  let from_pull_request = branch(&setup.tip, ReviewStart::PullRequest { number: 7 }, Vec::new());
  let answers = setup.readiness(&[from_pull_request.clone(), from_pull_request.clone()], false).await;
  assert!(matches!(answers[0].readiness, ReviewReadiness::Unavailable { .. }), "{answers:?}");
  assert_eq!(answers[1].readiness, answers[0].readiness);
  // one shared backoff: the second branch of the batch is not asked
  assert_eq!(setup.checks(), 1);

  setup.fake.set_status(200);
  let answers = setup.readiness(std::slice::from_ref(&from_pull_request), true).await;
  assert!(matches!(answers[0].readiness, ReviewReadiness::Missing { .. }), "{answers:?}");
  assert_eq!(setup.checks(), 2);
}

#[test]
fn an_answer_with_the_evaluation_holds_a_day_one_without_it_minutes() {
  let evaluated = ReviewAnswer {
    fetched_at: 1_000_000,
    answer: PatronusReviewRequirement {
      required: true,
      merge_request: None,
      groups: vec![domain_types::patronus::PatronusReviewerGroup {
        name: "Air".to_string(),
        reviewers: Vec::new(),
        paths: Vec::new(),
        branch_wide: false,
        paths_source: domain_types::patronus::ReviewPathsSource::Patronus,
        required_approvals: Some(1),
        collected_approvals: Some(0),
        approved: Some(false),
        self_approval_allowed: Some(false),
      }],
      skipped: false,
    },
  };
  assert!(is_fresh(&evaluated, 1_000_000 + 23 * 3600));
  assert!(!is_fresh(&evaluated, 1_000_000 + 25 * 3600));

  let mut required = evaluated;
  required.answer.groups[0].approved = None;
  assert!(is_fresh(&required, 1_000_000 + 60));
  assert!(!is_fresh(&required, 1_000_000 + 180));
  let not_required = ReviewAnswer {
    answer: PatronusReviewRequirement {
      required: false,
      groups: Vec::new(),
      ..required.answer.clone()
    },
    ..required
  };
  assert!(is_fresh(&not_required, 1_000_000 + 300));
  assert!(!is_fresh(&not_required, 1_000_000 + 900));
}

#[tokio::test]
async fn a_tip_gone_since_the_page_sent_it_makes_only_its_branch_unavailable() {
  let setup = setup().await;
  let gone = branch("0123456789abcdef0123456789abcdef01234567", ReviewStart::Rest, Vec::new());
  let answers = setup.readiness(&[branch(&setup.tip, ReviewStart::Rest, Vec::new()), gone], false).await;
  assert!(matches!(answers[0].readiness, ReviewReadiness::Missing { .. }), "{answers:?}");
  assert!(matches!(answers[1].readiness, ReviewReadiness::Unavailable { .. }), "{answers:?}");
}

/// The whole stack is asked as its stack branch (`source`), under the key the caller gives (the app's `stack:<root>`):
/// a repository only on Space looks up the merge request of the stack branch. A source that is not a stack branch of
/// the prefix is not asked
#[test(tokio::test(flavor = "multi_thread"))]
async fn the_whole_stack_is_asked_as_its_stack_branch_under_the_key_of_the_caller() {
  let setup = setup().await;
  let stack = |source: &str| ReviewReadinessBranch {
    branch_name: "stack:IJPL-1".to_string(),
    source: Some(source.to_string()),
    ..branch(&setup.tip, ReviewStart::Rest, Vec::new())
  };
  let answers = setup.readiness_in(&[stack("me/stack/IJPL-1"), stack("me/virtual/IJPL-1")], false, false).await;
  assert_eq!(answers[0].branch_name, "stack:IJPL-1");
  assert!(matches!(answers[0].readiness, ReviewReadiness::Missing { .. }), "{answers:?}");
  assert_eq!(*setup.fake.merge_request_sources.lock().unwrap(), ["me/stack/IJPL-1"]);
  assert_eq!(
    answers[1].readiness,
    ReviewReadiness::Unavailable {
      reason: domain_types::patronus::UnavailableReadinessReason::Error,
      message: "me/virtual/IJPL-1 is not a stack branch of me".to_string(),
    }
  );
}

/// The kept answers come from the cache alone, the pre-check never asked: none before an answer was kept, the answer of
/// the same reviews after it, none for other reviews, which Patronus decides on again
#[test(tokio::test(flavor = "multi_thread"))]
async fn the_kept_answers_come_from_the_cache_without_asking_patronus() {
  let setup = setup().await;
  let requested = vec![reviewer("ikorennoy", ReviewerState::Requested, true)];
  let from_pull_request = branch(&setup.tip, ReviewStart::PullRequest { number: 7 }, requested);
  assert_eq!(setup.kept(std::slice::from_ref(&from_pull_request)).await, vec![None]);
  assert_eq!(setup.checks(), 0);

  let asked = setup.readiness(std::slice::from_ref(&from_pull_request), false).await;
  assert_eq!(setup.checks(), 1);
  let reviewed = branch(
    &setup.tip,
    ReviewStart::PullRequest { number: 7 },
    vec![reviewer("ikorennoy", ReviewerState::Approved, false)],
  );
  let kept = setup.kept(&[from_pull_request, reviewed]).await;
  assert_eq!(kept, vec![Some(asked[0].clone()), None]);
  assert_eq!(setup.checks(), 1);
}

/// The pull request of someone else a review window shows is asked about as its head branch, a branch of no prefix,
/// from the pull request with its reviews; the answer comes back under the key of the request
#[test(tokio::test(flavor = "multi_thread"))]
async fn a_pull_request_of_someone_else_is_asked_about_as_its_head_branch() {
  let setup = setup().await;
  let request = ReviewReadinessBranch {
    branch_name: "request:7".to_string(),
    pull_request_head: Some("alice/feature".to_string()),
    author: Some("alice".to_string()),
    ..branch(
      &setup.tip,
      ReviewStart::PullRequest { number: 7 },
      vec![reviewer("ikorennoy", ReviewerState::Requested, true)],
    )
  };
  assert_eq!(source_branch("me", &request), Ok("alice/feature".to_string()));
  assert!(
    source_branch(
      "me",
      &ReviewReadinessBranch {
        pull_request_head: None,
        ..request.clone()
      }
    )
    .is_err(),
    "no virtual branch of the prefix"
  );

  let [answer] = <[BranchReviewReadiness; 1]>::try_from(setup.readiness(std::slice::from_ref(&request), false).await).unwrap();
  assert_eq!((answer.branch_name.as_str(), answer.tip.as_str()), ("request:7", setup.tip.as_str()));
  assert!(matches!(answer.readiness, ReviewReadiness::Missing { .. }), "{answer:?}");
  assert_eq!(*setup.fake.checked_pull_requests.lock().unwrap(), [json!({"repository": "acme/monorepo", "number": 7})]);
  assert_eq!(*setup.fake.checked_tips.lock().unwrap(), std::slice::from_ref(&setup.tip));

  // kept until a review changes: the approval of the code owner asks again
  setup.readiness(std::slice::from_ref(&request), false).await;
  assert_eq!(setup.checks(), 1);
  let approved = ReviewReadinessBranch {
    reviewers: vec![reviewer("ikorennoy", ReviewerState::Approved, false)],
    ..request
  };
  setup.readiness(std::slice::from_ref(&approved), false).await;
  assert_eq!(setup.checks(), 2);
}
