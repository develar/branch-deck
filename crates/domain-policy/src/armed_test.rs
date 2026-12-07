use super::*;
use domain_types::fixtures::{pull_request, robot};
use domain_types::landing::{FactWait, LandFact, StartRoute};
use domain_types::patronus::{PatronusReviewerGroup, PatronusRobotStatus};

fn group(name: &str, approved: Option<bool>) -> PatronusReviewerGroup {
  PatronusReviewerGroup {
    name: name.to_string(),
    reviewers: Vec::new(),
    paths: Vec::new(),
    branch_wide: false,
    required_approvals: None,
    collected_approvals: None,
    approved,
    self_approval_allowed: None,
  }
}

fn requirement(required: bool, groups: Vec<PatronusReviewerGroup>) -> PatronusReviewRequirement {
  PatronusReviewRequirement {
    required,
    merge_request: None,
    groups,
    skipped: false,
  }
}

fn names(names: &[&str]) -> Vec<String> {
  names.iter().map(|name| (*name).to_string()).collect()
}

#[test]
fn the_mark_is_the_first_lines_of_the_body_and_its_scope_reads_back() {
  let body = with_arm("Fixes the busy state.", Some(ArmScope::Own));
  assert_eq!(
    body,
    "Branch Deck starts Safe Push once this is approved.\n<!-- branch-deck: safe-push when approved; scope=own -->\n\nFixes the busy state."
  );
  assert_eq!(arm_of(&body), Some(ArmScope::Own));
  // marked again with another scope: one mark, the new scope
  let again = with_arm(&body, Some(ArmScope::Any));
  assert_eq!(again.matches(ARM_MARK).count(), 1);
  assert_eq!(again.matches(ARM_LINE).count(), 1);
  assert_eq!(arm_of(&again), Some(ArmScope::Any));
  // taken out, the text stays as it was
  assert_eq!(with_arm(&again, None), "Fixes the busy state.");
  assert_eq!(arm_of("Fixes the busy state."), None);
  // an empty body holds the mark alone
  assert_eq!(arm_of(&with_arm("", Some(ArmScope::Own))), Some(ArmScope::Own));
  assert_eq!(with_arm(&with_arm("", Some(ArmScope::Own)), None), "");
}

#[test]
fn a_mark_of_another_word_or_without_its_end_names_no_scope() {
  assert_eq!(arm_of("<!-- branch-deck: safe-push when approved; scope=later -->"), None);
  assert_eq!(arm_of("<!-- branch-deck: safe-push when approved; scope=own"), None);
  assert_eq!(arm_of("<!-- branch-deck: safe-push when approved;scope=any-->"), Some(ArmScope::Any));
}

#[test]
fn the_missing_groups_are_those_of_an_answer_that_requires_approvals_but_the_approved_ones() {
  assert_eq!(missing_groups(None), None);
  assert_eq!(missing_groups(Some(&requirement(false, vec![group("Air Plugin", None)]))), None);
  let answer = requirement(true, vec![group("Air Plugin", None), group("IJPL Code Platform", Some(true))]);
  assert_eq!(missing_groups(Some(&answer)), Some(names(&["Air Plugin"])));
  assert_eq!(missing_groups(Some(&requirement(true, Vec::new()))), None);
}

#[test]
fn safe_push_arms_by_itself_only_where_every_missing_group_is_one_the_user_named() {
  let auto = names(&["air plugin "]);
  // (missing, arms)
  let rows: [(Option<Vec<String>>, bool); 5] = [
    (Some(names(&["Air Plugin"])), true),
    (Some(names(&["Air Plugin", "IJPL Code Platform"])), false),
    (Some(names(&["IJPL Code Platform"])), false),
    (Some(Vec::new()), false),
    (None, false),
  ];
  for (missing, arms) in rows {
    assert_eq!(arms_by_default(missing.as_deref(), &auto), arms, "{missing:?}");
  }
  assert!(!arms_by_default(Some(&names(&["Air Plugin"])), &[]), "nothing named arms nothing");
}

#[test]
fn a_mark_of_the_user_s_groups_holds_for_a_group_the_user_did_not_name_an_opt_in_never() {
  let auto = names(&["Air Plugin"]);
  let missing = names(&["Air Plugin", "IJPL Code Platform"]);
  assert_eq!(scope_holds(ArmScope::Own, Some(&missing), &auto), names(&["IJPL Code Platform"]));
  assert_eq!(scope_holds(ArmScope::Any, Some(&missing), &auto), [] as [String; 0]);
  assert_eq!(scope_holds(ArmScope::Own, None, &auto), [] as [String; 0]);
}

#[test]
fn an_approval_is_new_only_after_the_last_safe_push_of_the_subject_a_dry_run_left_out() {
  let mut dry_run = robot("dry", Some("air"), PatronusRobotStatus::Success, 300);
  dry_run.push_mode = PatronusPushMode::DryRun;
  let failed = robot("failed", Some("air"), PatronusRobotStatus::Failure, 200);
  assert_eq!(last_safe_push([&dry_run, &failed]), Some(200));
  assert_eq!(last_safe_push([&dry_run]), None);

  let mut approved = pull_request("air", 7);
  assert!(!approval_is_new(&approved, None), "no approval");
  approved.approved_at = Some(250);
  assert!(approval_is_new(&approved, None));
  assert!(approval_is_new(&approved, Some(200)), "approved after the robot that failed for approvals");
  assert!(!approval_is_new(&approved, Some(250)), "the start saw it");
  assert!(!approval_is_new(&approved, Some(300)));
}

fn started() -> LandDecision {
  LandDecision {
    effects: vec![PlannedEffect::StartRobot {
      route: StartRoute::Comment { number: 7 },
    }],
    pull_request: Some(7),
    ..LandDecision::default()
  }
}

#[test]
fn a_plan_that_asks_nothing_of_the_user_starts_but_the_approvals_patronus_judges_and_what_a_stack_lands() {
  assert_eq!(fire(&started()), Fire::Start);
  let accepted = LandDecision {
    confirmations: vec![Confirmation::ApprovalsJudgedAtStart, Confirmation::LandsMoreThanRow { count: 2 }],
    ..started()
  };
  assert_eq!(fire(&accepted), Fire::Start);
  assert_eq!(accepted_confirmations(&accepted.confirmations), accepted.confirmations);
}

#[test]
fn a_wait_a_refusal_a_push_or_a_confirmation_keeps_the_mark_and_starts_nothing() {
  let waits = LandDecision {
    waits: vec![FactWait {
      fact: LandFact::Readiness,
      failed: None,
    }],
    ..started()
  };
  assert_eq!(fire(&waits), Fire::Wait);
  let refused = LandDecision {
    blockers: vec![Reason::Draft { number: 7 }],
    ..started()
  };
  assert_eq!(fire(&refused), Fire::Wait);
  let pushes = LandDecision {
    effects: vec![
      PlannedEffect::Push {
        branches: vec!["air".to_string()],
        force: false,
      },
      PlannedEffect::StartRobot {
        route: StartRoute::Comment { number: 7 },
      },
    ],
    ..started()
  };
  assert_eq!(fire(&pushes), Fire::NeedsPush);
  let cancels = LandDecision {
    confirmations: vec![Confirmation::CancelsRobot { robot_id: "r1".to_string() }],
    ..started()
  };
  assert_eq!(
    fire(&cancels),
    Fire::Confirm {
      confirmations: vec![Confirmation::CancelsRobot { robot_id: "r1".to_string() }]
    }
  );
  assert_eq!(fire(&LandDecision::default()), Fire::Wait, "no start in the plan");
}
