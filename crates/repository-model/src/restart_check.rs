//! The checks that a step offers only what runs. `foreign_starts`: no row offers the start of another subject, whose own
//! row alone knows whether it can start (openspec/specs/branch/next-step/spec.md, "The table"). `refused_restarts`:
//! every restart a step offers runs (openspec/specs/branch/landing-plan/spec.md, "States: An edge says
//! where the branch it needs stands"): the restart of a row (`offered_restart`) and of each edge of a step
//! (`EdgeAction::Restart`) is the restart the actions of its robot offer enabled (`state::actions_now`), so no surface
//! offers a restart its click refuses. The tests of the crates that derive steps assert both (`derive_test`, the scenario
//! table of bd-remote); only a dev-dependency builds it

use crate::facts::FactStore;
use crate::state::actions_now;
use crate::table::TableState;
use domain_policy::next_step::offered_restart;
use domain_types::actions::{ActionId, Availability};
use domain_types::landing::{EdgeAction, EdgeState, LandingEdge};
use domain_types::next_step::{NextStepView, StepKind};
use std::collections::BTreeMap;

/// The restarts `steps` (the next steps of the session `state` and `facts`) offer that the actions of their robot
/// refuse, each in words: who offers the restart of which robot, and the action of the robot; empty where every one runs
#[must_use]
pub fn refused_restarts(state: &TableState, facts: &FactStore, steps: &BTreeMap<String, NextStepView>) -> Vec<String> {
  let actions = actions_now(state, facts);
  let mut refused = Vec::new();
  let mut check = |robot_id: &str, by: &str| {
    let restart = actions
      .get(&format!("robot:{robot_id}"))
      .and_then(|actions| actions.iter().find(|action| matches!(action.id, ActionId::RestartRobot | ActionId::PushAndRestartRobot)));
    if !restart.is_some_and(|restart| restart.availability == Availability::Enabled) {
      refused.push(format!("{by} offers the restart of {robot_id}, which its robot refuses: {restart:?}"));
    }
  };
  for (key, view) in steps {
    if let Some(robot_id) = offered_restart(&view.step) {
      check(robot_id, key);
    }
    let edges: &[LandingEdge] = match &view.step.kind {
      StepKind::NeedsBranch { edges, .. } | StepKind::AfterLanding { edges, .. } | StepKind::LandsWith { edges, .. } => edges,
      _ => &[],
    };
    for action in edges.iter().flat_map(|edge| &edge.actions) {
      if let EdgeAction::Restart { robot } = action {
        check(&robot.robot_id, &format!("an edge of {key}"));
      }
    }
  }
  refused
}

/// The rows of `steps` whose slot would start another subject: a need whose first edge is a cycle, which only the start
/// of the subject built on both lands (`StepKind::LandsWith` says it as a state); empty where none does
#[must_use]
pub fn foreign_starts(steps: &BTreeMap<String, NextStepView>) -> Vec<&str> {
  let starts = |view: &NextStepView| matches!(&view.step.kind, StepKind::NeedsBranch { edges, .. } if edges.first().is_some_and(|edge| edge.state == EdgeState::Cycle));
  steps.iter().filter(|(_, view)| starts(view)).map(|(key, _)| key.as_str()).collect()
}
