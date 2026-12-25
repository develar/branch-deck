use crate::exits::{action_exits, exits};
use domain_types::actions::ActionBlocker;
use domain_types::exit::Exit;
use domain_types::landing::Subject;
use domain_types::next_step::StepBlocker;
use domain_types::reason::Reason;
use domain_types::stack::StackBranchState;

fn show(branch: &str) -> Exit {
  Exit::ShowBranch { branch: branch.to_string() }
}

fn unpark(branch: &str) -> Exit {
  Exit::Unpark { branch: branch.to_string() }
}

fn blocked() -> Reason {
  Reason::Blocked {
    branch: "login".to_string(),
    by: Some("auth".to_string()),
  }
}

/// A refusal goes to what it names: the parent that blocks, the branch parked with it, the remote commits of its subject
#[test]
fn a_refusal_goes_to_the_object_it_names() {
  assert_eq!(exits(&blocked()), [show("auth")]);
  let parked = |with: Option<&str>| Reason::Parked {
    branch: "login".to_string(),
    with: with.map(str::to_string),
    note: String::new(),
  };
  assert_eq!(exits(&parked(None)), [unpark("login")]);
  assert_eq!(exits(&parked(Some("auth"))), [unpark("auth")], "the parent it is parked with holds it");
  let subject = Subject::whole_stack("air");
  assert_eq!(
    exits(&Reason::DropsRemote {
      subject: subject.clone(),
      behind: 3
    }),
    [Exit::ReviewRemoteCommits { subject }]
  );
}

/// A whole stack that can't land at once lands in pieces, after what lifts the reason itself
#[test]
fn a_whole_stack_that_can_t_land_at_once_lands_in_pieces() {
  let pieces = Exit::LandInPieces { root: "air".to_string() };
  let parked = Reason::StackParked {
    root: "air".to_string(),
    member: "docs".to_string(),
  };
  assert_eq!(exits(&parked), [unpark("docs"), pieces.clone()]);
  let not_built = |state, blocked_by: Option<&str>| Reason::StackNotBuilt {
    root: "air".to_string(),
    state,
    blocked_by: blocked_by.map(str::to_string),
    conflict: None,
    error: None,
  };
  assert_eq!(exits(&not_built(StackBranchState::Blocked, Some("docs"))), [show("docs"), pieces.clone()]);
  assert_eq!(exits(&not_built(StackBranchState::Conflict, None)), std::slice::from_ref(&pieces));
  assert_eq!(exits(&not_built(StackBranchState::Stale, None)), [Exit::Sync, pieces]);
}

/// A disabled item of a menu has the ways out of its reason, of the next step too; what goes on by itself has none
#[test]
fn a_disabled_action_has_the_ways_out_of_its_reason() {
  assert_eq!(action_exits(&ActionBlocker::Rule { reason: blocked() }), [show("auth")]);
  let step = |blocker| ActionBlocker::Step { blocker };
  assert_eq!(action_exits(&step(StepBlocker::Rule { reason: blocked() })), [show("auth")]);
  assert_eq!(action_exits(&step(StepBlocker::Syncing)), []);
  assert_eq!(action_exits(&ActionBlocker::Draft { number: 7 }), [Exit::OpenPullRequest { number: 7 }]);
  assert_eq!(action_exits(&ActionBlocker::Syncing), []);
}
