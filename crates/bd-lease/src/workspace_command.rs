//! `brd workspace`: where a coding agent works and how it writes a commit subject, asked before its first edit
//! (openspec/specs/cli/workspace/spec.md). The core is `lease_pool::agent_workspace`; this module turns it into the rules and the
//! next commands of the agent

use crate::lease_command::{IdleOutput, LeaseHomeOutput, lease_next, refusal_error};
use bd_core::bd_command::{GlobalFlags, shell_word};
use bd_core::context::Environment;
use bd_core::error::CliError;
use bd_core::output::SchemaVersion;
use domain_types::error::ErrorCode;
use git_executor::git_command_executor::GitCommandExecutor;
use git_ops::lease_slot::NOTES_LINK;
use lease_pool::agent_workspace::{ActiveLease, AgentWorkspace, WorkspaceKind, agent_workspace};
use lease_pool::lease::{LeaseRefusal, Rebinder};
use schemars::JsonSchema;
use serde::Serialize;
use std::path::Path;
use sync_core::repository_config::{ConfigScope, ConfigSetting};

/// `brd workspace`
#[derive(Debug, Serialize, JsonSchema)]
pub struct WorkspaceOutput {
  pub schema: SchemaVersion,
  /// Where brd runs: `main` (the shared checkout), `linked` (a worktree of its own outside the pool), `lease` (a leased
  /// slot of the pool) or `none` (no working tree: nothing to edit)
  pub kind: WorkspaceKindOutput,
  /// Work in a lease of your own and land each commit with `brd lease pick` (`branchdeck.agentLease`, on by default)
  pub lease: AgentRule,
  /// Start each commit subject with `(branch)` (`branchdeck.agentSubjectBranch`, on by default); off: write the
  /// subject as the repository does
  pub subject_branch: AgentRule,
  /// The landing of a commit includes its pull request: after the pick, push its branch and open the pull request brd
  /// prints, without asking (`branchdeck.agentPullRequest`, off by default); off: ask the user first; off with a reason
  /// (the Push route of the repository): no push and no pull request
  pub pull_request: AgentRule,
  /// The top level of the working tree
  #[serde(skip_serializing_if = "Option::is_none")]
  pub top_level: Option<String>,
  /// Where brd runs below the top level, `/`-separated: continue there in the lease; empty at the top level
  pub subdir: String,
  /// The checkout your commits land on: the main worktree, or the source of this lease (`home.checkout`)
  #[serde(skip_serializing_if = "Option::is_none")]
  pub shared_checkout: Option<String>,
  /// In a lease: where its commits land (`brd lease pick`)
  #[serde(skip_serializing_if = "Option::is_none")]
  pub home: Option<LeaseHomeOutput>,
  /// The lease of this slot, for `brd lease return --lease-id`
  #[serde(skip_serializing_if = "Option::is_none")]
  pub lease_id: Option<String>,
  /// The holder of this slot's lease
  #[serde(skip_serializing_if = "Option::is_none")]
  pub holder: Option<String>,
  /// The holder process of this slot's lease was gone, and your session became it: a resumed session works in its
  /// slot, so the lease is no longer idle and no get takes it over; omitted otherwise
  #[serde(default, skip_serializing_if = "std::ops::Not::not")]
  pub holder_rebound: bool,
  /// The local changes of the shared checkout, which a lease does not have: ask the user when the task needs them
  #[serde(skip_serializing_if = "Option::is_none")]
  pub local_changes: Option<usize>,
  /// The ready leases of the pool: a session that lost its path finds its own by `holder`, never takes another's
  pub active_leases: Vec<ActiveLeaseOutput>,
  /// What to do here, in short sentences: follow them. Only what applies in this place with the rules above; what the
  /// user says in the session wins. Empty without a working tree
  pub rules: Vec<String>,
  /// What to run next, in order; empty: work where you are
  pub next: Vec<String>,
  /// The command whose `path` is where your notes, logs, patches and briefs go, never a directory of the shared
  /// checkout nor /tmp: in a lease with notes `brd -C <path> notes` (`notes.local` links there, and they outlive the
  /// return), else `brd notes --holder <your name>`; omitted without a working tree
  #[serde(skip_serializing_if = "Option::is_none")]
  pub notes: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum WorkspaceKindOutput {
  Main,
  Linked,
  Lease,
  None,
}

/// One rule of the agent: whether it applies here, and why
#[derive(Debug, Serialize, JsonSchema)]
pub struct AgentRule {
  /// Whether to follow it here
  pub on: bool,
  /// The git config that sets it: `local` (this repository), `worktree`, `command` (`git -c`), `global`, `system`;
  /// `default` when none does
  pub source: RuleSource,
  /// The value set is not a boolean; the default applies
  #[serde(skip_serializing_if = "Option::is_none")]
  pub invalid: Option<String>,
  /// Why the rule is set but does not apply here
  #[serde(skip_serializing_if = "Option::is_none")]
  pub reason: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RuleSource {
  Default,
  System,
  Global,
  Local,
  Worktree,
  Command,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct ActiveLeaseOutput {
  pub lease_id: String,
  pub holder: String,
  /// The slot, its top level
  pub path: String,
  /// Whether the process the lease was got for still runs; omitted for a lease of an older bd
  #[serde(skip_serializing_if = "Option::is_none")]
  pub holder_alive: Option<bool>,
  /// Its holder is gone: `idle` (a get takes it over once its work landed), `idle_with_work` with what a check found,
  /// which no get touches: tell the user, or `busy`: a process of another session works in its slot, so its session
  /// lives as another process: never return it
  #[serde(skip_serializing_if = "Option::is_none")]
  pub idle: Option<IdleOutput>,
}

/// `brd workspace` in `directory`, else in the current directory: no working tree is an answer, not an error; the
/// commands it names of a lease carry `flags`, the global options of the command line
pub fn workspace(environment: &Environment, directory: Option<&Path>, flags: &GlobalFlags) -> Result<WorkspaceOutput, CliError> {
  workspace_with(&bd_core::context::counted_git(environment)?, environment, directory, flags)
}

/// `workspace` with the git of the caller
pub fn workspace_with(git: &GitCommandExecutor, environment: &Environment, directory: Option<&Path>, flags: &GlobalFlags) -> Result<WorkspaceOutput, CliError> {
  let directory = directory.map_or_else(|| environment.cwd.clone(), |directory| environment.cwd.join(directory));
  if !directory.is_dir() {
    return Err(CliError::new(ErrorCode::NotARepository, format!("No such directory: {}", directory.display())));
  }
  let rebinder = Rebinder::of_system(&environment.cwd, environment.lock_timeout);
  let answer = agent_workspace(git, &directory.to_string_lossy(), environment.home.as_deref(), &rebinder).map_err(|error| match error.downcast_ref::<LeaseRefusal>() {
    Some(refusal) => refusal_error(refusal),
    None => CliError::from(error),
  })?;
  Ok(workspace_output(answer, flags))
}

fn workspace_output(answer: AgentWorkspace, flags: &GlobalFlags) -> WorkspaceOutput {
  let kind = match answer.kind {
    WorkspaceKind::Main => WorkspaceKindOutput::Main,
    WorkspaceKind::Linked => WorkspaceKindOutput::Linked,
    WorkspaceKind::Lease => WorkspaceKindOutput::Lease,
    WorkspaceKind::None => WorkspaceKindOutput::None,
  };
  let lease_reason = match kind {
    _ if !answer.lease.value => None,
    WorkspaceKindOutput::None => Some("No working tree here: nothing to edit".to_string()),
    WorkspaceKindOutput::Linked => Some("A worktree of its own already: work here, no lease and no pick".to_string()),
    WorkspaceKindOutput::Main => answer.pool_unusable.as_ref().map(|why| format!("The lease pool can't be used: {why}; work here")),
    WorkspaceKindOutput::Lease => None,
  };
  let lease = rule(&answer.lease, lease_reason);
  let subject_branch = rule(&answer.subject_branch, None);
  let pull_request_reason = answer.pull_request.value.then(|| answer.pull_request_off.clone()).flatten();
  let pull_request = rule(&answer.pull_request, pull_request_reason);

  let top_level = answer.top_level.clone().unwrap_or_default();
  let this_lease = answer.this_lease.as_ref();
  // a lease with notes has their link in its worktree (`lease_notes`)
  let lease_notes = this_lease.is_some() && Path::new(&top_level).join(NOTES_LINK).symlink_metadata().is_ok();
  let next = match kind {
    WorkspaceKindOutput::Main if lease.on => vec![format!("brd lease get --holder <your name> -C {}", shell_word(&top_level))],
    WorkspaceKindOutput::Lease => this_lease.map_or_else(Vec::new, |lease| lease_next(&top_level, &lease.home, &lease.lease_id, pull_request.on, lease_notes, flags)),
    _ => Vec::new(),
  };
  let notes = match kind {
    WorkspaceKindOutput::None => None,
    _ if lease_notes => Some(format!("brd -C {} notes", shell_word(&top_level))),
    _ => Some(format!("brd notes --holder <your name> -C {}", shell_word(&top_level))),
  };
  let home = this_lease.map(|lease| LeaseHomeOutput::new(&lease.home, answer.home_switched.clone(), answer.build_config_changed));
  let rules = rules_here(&Place {
    kind,
    top_level: &top_level,
    lease: &lease,
    subject_branch: &subject_branch,
    pull_request: &pull_request,
    local_changes: answer.local_changes.unwrap_or(0),
    home: home.as_ref(),
  });
  WorkspaceOutput {
    schema: SchemaVersion,
    kind,
    lease,
    subject_branch,
    pull_request,
    top_level: answer.top_level,
    subdir: answer.subdir,
    shared_checkout: answer.shared_checkout,
    home,
    lease_id: this_lease.map(|lease| lease.lease_id.clone()),
    holder: this_lease.map(|lease| lease.holder.clone()),
    holder_rebound: answer.holder_rebound,
    local_changes: answer.local_changes,
    active_leases: answer.active_leases.into_iter().map(active_lease).collect(),
    rules,
    next,
    notes,
  }
}

/// What decides the `rules` of `brd workspace`
struct Place<'a> {
  kind: WorkspaceKindOutput,
  top_level: &'a str,
  lease: &'a AgentRule,
  subject_branch: &'a AgentRule,
  pull_request: &'a AgentRule,
  local_changes: usize,
  home: Option<&'a LeaseHomeOutput>,
}

/// The `rules` of `brd workspace`: a rule that is off is not named, so an agent reads only what it must do here
fn rules_here(place: &Place<'_>) -> Vec<String> {
  let mut rules = Vec::new();
  match place.kind {
    WorkspaceKindOutput::None => return rules,
    WorkspaceKindOutput::Main if place.lease.on => {
      rules.push("Do not edit here, other sessions share this checkout. Run the command of `next` and work only in the `path` it prints.".to_string());
      if place.local_changes > 0 {
        rules.push(format!(
          "That worktree lacks the uncommitted files of this checkout ({}). If the task needs them, ask the user.",
          place.local_changes
        ));
      }
    }
    WorkspaceKindOutput::Lease => {
      rules.push(format!("Edit, build and commit only in {}.", place.top_level));
      rules.push("When a commit builds and passes its tests, land it at once: the first command of `next`.".to_string());
      rules.push("`brd lease follow` takes the commits of others. Never git stash, rebase, merge, cherry-pick or worktree add.".to_string());
      if let Some(home) = place.home {
        if home.switched_to.is_some() {
          rules.push("The shared checkout has another branch checked out now. Ask the user before you land.".to_string());
        }
        if !home.build_config_changed.is_empty() {
          rules.push("The build settings of the shared branch changed. Land or follow before your next build.".to_string());
        }
      }
      rules.push("When the task is done, land the rest and give the worktree back: `brd lease pick --return`.".to_string());
    }
    WorkspaceKindOutput::Main | WorkspaceKindOutput::Linked => rules.push("Work here. Stage only the files you changed, never `git add -A`.".to_string()),
  }
  if place.subject_branch.on {
    rules.push(
      "Start each commit subject with `(branch) `: a readable name of a few words, no issue id. Reuse a branch of `brd status --brief` that fits. After it, \
       write the subject as this repository does."
        .to_string(),
    );
  }
  if place.pull_request.on {
    rules.push("After a commit has landed, push its branch and run the `gh pr create` that the push prints. You need not ask for these two; a Safe Push, `brd land` and a forced push need the user's yes.".to_string());
  } else if place.pull_request.reason.is_some() {
    rules.push("Work lands here without a pull request: do not push a branch or open one.".to_string());
  } else {
    rules.push("Ask the user before you push or open a pull request.".to_string());
  }
  rules.push("Logs and notes go into the `path` that the command of `notes` prints, never into the checkout or /tmp.".to_string());
  rules
}

fn rule(setting: &ConfigSetting<bool>, reason: Option<String>) -> AgentRule {
  AgentRule {
    on: setting.value && reason.is_none(),
    source: match setting.scope {
      None => RuleSource::Default,
      Some(ConfigScope::System) => RuleSource::System,
      Some(ConfigScope::Global) => RuleSource::Global,
      Some(ConfigScope::Local) => RuleSource::Local,
      Some(ConfigScope::Worktree) => RuleSource::Worktree,
      Some(ConfigScope::Command) => RuleSource::Command,
    },
    invalid: setting.invalid.clone(),
    reason,
  }
}

fn active_lease(lease: ActiveLease) -> ActiveLeaseOutput {
  ActiveLeaseOutput {
    lease_id: lease.lease_id,
    holder: lease.holder,
    path: lease.path,
    holder_alive: lease.holder_alive,
    idle: lease.idle.as_ref().map(IdleOutput::of_status),
  }
}
