//! The ways out of a refusal as commands of `brd` (`error.next_steps`): the rule is that of the app
//! (`domain_policy::exits`), this only words each as the command that does it. A page in the browser is no step of an
//! agent, and the push over remote commits has a refusal of its own (`drops_refusal`), which names both pushes.

use crate::safe_push_command::Refusal;
use bd_core::bd_command::shell_word;
use bd_core::context::RepoContext;
use domain_policy::exits::exits;
use domain_types::exit::Exit;
use domain_types::reason::Reason;

/// The command of each way out of `reason`, a refusal of the branch `name`, and whether the user approves it first
pub(crate) fn exit_commands(context: &RepoContext, reason: &Reason, name: &str) -> Vec<(String, bool)> {
  let bd = &context.bd;
  exits(reason)
    .into_iter()
    .filter_map(|exit| match exit {
      Exit::Unpark { branch } => Some((format!("{bd} unpark {}", shell_word(&branch)), true)),
      Exit::UpdateProject => Some((format!("{bd} update"), true)),
      Exit::PushAlone => Some((format!("{bd} push {}", shell_word(name)), true)),
      Exit::Sync => Some((format!("{bd} sync"), false)),
      Exit::ShowBranch { .. } => Some((format!("{bd} status"), false)),
      Exit::LandInPieces { .. } => Some((format!("{bd} plan"), false)),
      Exit::OpenPullRequest { .. } | Exit::OpenRobot { .. } | Exit::ReviewRemoteCommits { .. } | Exit::ShowReview => None,
    })
    .collect()
}

/// `refusal` of the branch `name` with the commands of the ways out of `reason`
pub(crate) fn with_exits(context: &RepoContext, refusal: Refusal, reason: &Reason, name: &str) -> Refusal {
  exit_commands(context, reason, name)
    .into_iter()
    .fold(refusal, |refusal, (command, needs_approval)| refusal.with_next_step(command, needs_approval))
}
