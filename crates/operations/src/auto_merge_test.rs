use crate::auto_merge::{disable_plan, disable_request};
use domain_types::fixtures::listed_auth as listed;
use domain_types::landing::PlannedEffect;
use domain_types::operation::{Intent, PullRequestField, Resource};
use domain_types::pull_request::{MergeMethod, PullRequestState};
use domain_types::reason::Reason;
use pretty_assertions::assert_eq;

/// Cancel Auto-Merge disables the auto-merge of an open pull request that has one, does nothing of one without it,
/// refuses a merged one and has no plan of a closed one or one the listing lacks; it holds the auto-merge of the pull
/// request, which its enable holds too
#[test]
fn cancel_auto_merge_disables_the_auto_merge_of_an_open_pull_request_that_has_one() {
  let auto = listed(|it| it.auto_merge = Some(MergeMethod::Rebase));
  let plan = disable_plan(&auto, 7).unwrap();
  assert_eq!((plan.effects, plan.blockers), (vec![PlannedEffect::DisableAutoMerge { number: 7 }], Vec::new()));
  assert_eq!(disable_plan(&listed(|_| {}), 7).unwrap().effects, []);
  let merged = listed(|it| it.state = PullRequestState::Merged);
  assert_eq!(disable_plan(&merged, 7).unwrap().blockers, [Reason::PullRequestMerged { number: 7 }]);
  assert!(disable_plan(&listed(|it| it.state = PullRequestState::Closed), 7).is_none());
  assert!(disable_plan(&auto, 8).is_none());
  let request = disable_request(7);
  assert_eq!(request.intent, Intent::DisableAutoMerge { number: 7 });
  assert_eq!(
    request.resources,
    [Resource::PullRequest {
      number: 7,
      field: PullRequestField::AutoMerge
    }]
  );
}
