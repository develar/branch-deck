//! Safe Push When Approved (openspec/specs/branch/patronus/spec.md, "Safe Push When Approved"; docs/design/landing.md,
//! "Safe Push when approved"): the user presses Safe Push once, the pull request of the subject is opened (or the open
//! one taken) and marked, and the app starts the Safe Push from its `/patronus merge` comment once a new approval of its
//! head arrives. Patronus judges the approvals at the start, as for a comment of the user.
//!
//! - The mark lives in the body of the pull request (`arm_mark`, `with_arm`, `arm_of`): a line the reviewers read,
//!   "Branch Deck starts Safe Push once this is approved.", and an HTML comment with its scope that GitHub doesn't show.
//!   So `brd`, another clone and the app after a restart read the same mark, and Cancel Safe Push When Approved takes
//!   it out.
//! - Whose approvals start it by itself is the user's word (`branchdeck.autoSafePushGroups`): the step of a subject
//!   whose every missing group is one of them arms (`arms_by_default`, row 7″); another team's approval is the user's
//!   call, the opt-in of "⋯" arms it anyway (`ArmScope::Any`), and its toast offers to name the groups it waits for
//!   (`always_for`). A mark of the user's groups holds once the change needs another group (`scope_holds`).
//! - The start is due once the pull request has an approval of its head newer than the last Safe Push of the subject
//!   (`approval_is_new`), and fires only when its plan asks nothing of the user (`fire`): no wait, no refusal, no push
//!   (new commits the approval didn't see wait for the user's push), no confirmation but those an armed start accepts.
//!   A robot that fails for approvals Patronus doesn't count leaves the mark: the next new approval starts it again.

use domain_types::landing::{AlwaysFor, Confirmation, FactWait, LandDecision, PlannedEffect};
use domain_types::operation::Plan;
use domain_types::patronus::{PatronusPushMode, PatronusReviewRequirement, PatronusRobot};
use domain_types::pull_request::{ARM_LINE, ARM_MARK, ArmScope, PullRequest};
use domain_types::reason::Reason;

/// The mark of `scope` (`ArmScope::mark`): the line the reviewers read, then the HTML comment Branch Deck reads
#[must_use]
pub fn arm_mark(scope: ArmScope) -> String {
  scope.mark()
}

/// The scope the mark of `body` names (`ArmScope::of_body`); `None` without a mark, or of a mark of another word
#[must_use]
pub fn arm_of(body: &str) -> Option<ArmScope> {
  ArmScope::of_body(body)
}

/// `body` with the mark of `scope` as its first lines (one mark there already replaced), or without any mark (`None`):
/// the rest of the text as it is
#[must_use]
pub fn with_arm(body: &str, scope: Option<ArmScope>) -> String {
  let kept: Vec<&str> = body.lines().filter(|line| line.trim() != ARM_LINE && !line.trim_start().starts_with(ARM_MARK)).collect();
  let rest = kept.join("\n");
  let rest = rest.trim_start_matches('\n');
  match scope {
    Some(scope) if rest.is_empty() => arm_mark(scope),
    Some(scope) => format!("{}\n\n{rest}", arm_mark(scope)),
    None => rest.to_string(),
  }
}

/// The groups whose approval is missing as Patronus named them: of an answer that requires approvals, its groups but
/// those that approved the pull request already; `None` while Patronus requires none or didn't answer
#[must_use]
pub fn missing_groups(requirement: Option<&PatronusReviewRequirement>) -> Option<Vec<String>> {
  let requirement = requirement.filter(|requirement| requirement.required)?;
  let groups: Vec<String> = requirement
    .groups
    .iter()
    .filter(|group| group.approved != Some(true))
    .map(|group| group.name.clone())
    .collect();
  (!groups.is_empty()).then_some(groups)
}

/// Whether `group` is one of the groups the user named (`branchdeck.autoSafePushGroups`), in any case
fn named(group: &str, named: &[String]) -> bool {
  named.iter().any(|name| name.trim().eq_ignore_ascii_case(group.trim()))
}

/// Of `groups`, those the user didn't name (`auto_groups`, in any case), in their order: what Settings offers to add to
/// `branchdeck.autoSafePushGroups`
#[must_use]
pub fn not_named(groups: Vec<String>, auto_groups: &[String]) -> Vec<String> {
  groups.into_iter().filter(|group| !named(group, auto_groups)).collect()
}

/// Safe Push arms by itself (row 7″): every group whose approval is missing (`missing_groups`) is one the user named;
/// none named, or none missing, arms nothing
#[must_use]
pub fn arms_by_default(missing: Option<&[String]>, auto_groups: &[String]) -> bool {
  missing.is_some_and(|missing| !missing.is_empty() && missing.iter().all(|group| named(group, auto_groups)))
}

/// The missing groups a mark of `scope` doesn't cover: of the user's groups (`ArmScope::Own`) those the user didn't name,
/// none of an opt-in (`ArmScope::Any`); while Patronus names none, none
#[must_use]
pub fn scope_holds(scope: ArmScope, missing: Option<&[String]>, auto_groups: &[String]) -> Vec<String> {
  match (scope, missing) {
    (ArmScope::Own, Some(missing)) => missing.iter().filter(|group| !named(group, auto_groups)).cloned().collect(),
    _ => Vec::new(),
  }
}

/// "Always for" of a mark of `scope`: of an opt-in (`ArmScope::Any`), the missing groups the user didn't name and the
/// line `branchdeck.autoSafePushGroups` holds with them after those the user named; `None` of a mark of the user's
/// groups, and while Patronus names no missing group the user didn't name
#[must_use]
pub fn always_for(scope: ArmScope, missing: Option<&[String]>, auto_groups: &[String]) -> Option<AlwaysFor> {
  if scope != ArmScope::Any {
    return None;
  }
  let groups: Vec<String> = missing?.iter().filter(|group| !named(group, auto_groups)).cloned().collect();
  if groups.is_empty() {
    return None;
  }
  let value = auto_groups
    .iter()
    .map(|group| group.trim())
    .chain(groups.iter().map(String::as_str))
    .collect::<Vec<_>>()
    .join(", ");
  Some(AlwaysFor { groups, value })
}

/// When the last Safe Push of the subject started, of `robots`, the robots of the subject: a Dry Run lands nothing
#[must_use]
pub fn last_safe_push<'a>(robots: impl IntoIterator<Item = &'a PatronusRobot>) -> Option<u32> {
  robots
    .into_iter()
    .filter(|robot| robot.push_mode != PatronusPushMode::DryRun)
    .map(|robot| robot.start_time)
    .max()
}

/// The marked pull request has an approval of its head newer than the last Safe Push of the subject (`last_start`): a
/// start of it is due. An approval the last start had seen, which Patronus judged then, starts nothing again
#[must_use]
pub const fn approval_is_new(pull_request: &PullRequest, last_start: Option<u32>) -> bool {
  match (pull_request.approved_at, last_start) {
    (Some(approved), Some(started)) => approved > started,
    (Some(_), None) => true,
    (None, _) => false,
  }
}

/// What the start of a marked pull request does once its approval is new (`fire`)
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fire {
  /// It starts: nothing in its plan asks the user
  Start,
  /// A fact has no answer yet, or a refusal the row says: the mark stays, a later answer decides again
  Wait,
  /// Commits of the branch the pull request lacks: the approval didn't see them, the user's push sends them for review
  NeedsPush,
  /// The plan asks the user what the mark didn't accept: it is the user's start (the popover)
  Confirm { confirmations: Vec<Confirmation> },
}

/// Whether an armed start accepts `confirmation` on the user's behalf: Patronus judges the approvals at the start (the
/// reason of the mark), and the branches a stacked branch lands with it, which its press accepted already; never a
/// robot it would cancel or start beside, a profile, a review nobody could answer
const fn accepted(confirmation: &Confirmation) -> bool {
  matches!(confirmation, Confirmation::ApprovalsJudgedAtStart | Confirmation::LandsMoreThanRow { .. })
}

/// What the start of a marked pull request does by its decision (of `Land::by_approval`)
#[must_use]
pub fn fire(decision: &LandDecision) -> Fire {
  fire_of(&decision.waits, &decision.blockers, &decision.effects, &decision.confirmations)
}

/// `fire` of the plan of the start (`operations::land`)
#[must_use]
pub fn fire_plan(plan: &Plan) -> Fire {
  fire_of(&plan.waits, &plan.blockers, &plan.effects, &plan.confirmations)
}

fn fire_of(waits: &[FactWait], blockers: &[Reason], effects: &[PlannedEffect], confirmations: &[Confirmation]) -> Fire {
  if !waits.is_empty() || !blockers.is_empty() {
    return Fire::Wait;
  }
  if effects.iter().any(|effect| matches!(effect, PlannedEffect::Push { .. } | PlannedEffect::Retarget { .. })) {
    return Fire::NeedsPush;
  }
  let asked: Vec<Confirmation> = confirmations.iter().filter(|confirmation| !accepted(confirmation)).cloned().collect();
  if !asked.is_empty() {
    return Fire::Confirm { confirmations: asked };
  }
  if PlannedEffect::start_route_in(effects).is_none() {
    return Fire::Wait;
  }
  Fire::Start
}

/// The confirmations of a plan an armed start accepts, as its run accepts them
#[must_use]
pub fn accepted_confirmations(confirmations: &[Confirmation]) -> Vec<Confirmation> {
  confirmations.iter().filter(|confirmation| accepted(confirmation)).cloned().collect()
}

#[cfg(test)]
#[path = "armed_test.rs"]
mod armed_test;
