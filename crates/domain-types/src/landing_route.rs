//! How the work of a repository lands into master (openspec/specs/branch/landing-routes/spec.md): by a robot of Patronus, by a
//! push of the copy into the branch of the baseline, or by a merge of its pull request on GitHub. The setting of the
//! repository that names it (`branchdeck.landing`, `LandingSetting`), what the sync reads of git for it
//! (`LandingRemote`), and the route `domain_policy::landing_route::route` decides with the facts of GitHub
//! (`LandingRoute`, each with its gate).

use crate::error::ApiError;
use crate::reason::Reason;
use serde::{Deserialize, Serialize};

/// The git config key of the route (`patronus`, `push`, `pull-request`)
pub const LANDING_CONFIG_KEY: &str = "branchdeck.landing";

/// The code-owner groups whose approval starts a Safe Push by itself (Safe Push When Approved), comma-separated as the
/// user names them ("Air Plugin, Air Plugin Release Team"); unset or empty: none
pub const AUTO_SAFE_PUSH_GROUPS_CONFIG_KEY: &str = "branchdeck.autoSafePushGroups";

/// The groups of a value of `branchdeck.autoSafePushGroups`, trimmed, the empty ones left out
#[must_use]
pub fn auto_safe_push_groups(value: &str) -> Vec<String> {
  value.split(',').map(str::trim).filter(|group| !group.is_empty()).map(str::to_string).collect()
}

/// Why the pull request of a coding agent's commit does not apply under the Push route (`branchdeck.agentPullRequest`,
/// `LandingSetting::agent_pull_request_off`)
pub const AGENT_PULL_REQUEST_OFF_UNDER_PUSH: &str = "The route into master is Push (branchdeck.landing): the work lands without a pull request";

/// The route a repository names (`branchdeck.landing`); unset, the route is Patronus for a repository on Space or its
/// GitHub mirror, and the pull request elsewhere (`domain_policy::landing_route::route`)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum LandingSetting {
  /// A Safe Push of Patronus lands it: the robot rebases it onto the target, runs the checks and pushes
  Patronus,
  /// A push of the copy into the branch of the baseline on its remote lands it, as a fast-forward; only the repository's
  /// own config names it (`git config --local`), never the global one
  Push,
  /// A merge of its pull request on GitHub lands it
  PullRequest,
}

impl LandingSetting {
  /// The value of the config, as git keeps it; `None` for another (trimmed, any case)
  #[must_use]
  pub fn parse(value: &str) -> Option<Self> {
    match value.trim().to_ascii_lowercase().as_str() {
      "patronus" => Some(Self::Patronus),
      "push" => Some(Self::Push),
      "pull-request" => Some(Self::PullRequest),
      _ => None,
    }
  }

  /// The route of a repository that names none: Patronus where `origin` pushes to Space or to the GitHub mirror of the
  /// committed Space settings (`LandingRemote::patronus_default`; the monorepo must not lose Safe Push to a missing
  /// key), the pull request elsewhere; never a push, which only the user names
  #[must_use]
  pub const fn default_for(patronus_default: bool) -> Self {
    if patronus_default { Self::Patronus } else { Self::PullRequest }
  }

  /// Patronus lands the repository under `setting` (`None`: unset; `LandingRemote::patronus` in production): one on
  /// Space or the GitHub mirror of the committed Space settings (`patronus_default`) always, as Patronus knows it
  /// whatever the route; another one of github.com (`patronus_host`) only where the setting names Patronus
  #[must_use]
  pub fn patronus_lands(setting: Option<Self>, patronus_host: bool, patronus_default: bool) -> bool {
    patronus_default || (patronus_host && setting == Some(Self::Patronus))
  }

  /// Why a coding agent pushes no branch and opens no pull request of its commits after the pick under this route, even
  /// with `branchdeck.agentPullRequest` on: a push of the copy lands the work into master without one. `None` where the
  /// rule applies. `brd workspace`, `brd lease get` and Settings → Agents all take it from here; the route is the
  /// effective one of the repository, where a `push` only the global config names is unset
  #[must_use]
  pub const fn agent_pull_request_off(self) -> Option<&'static str> {
    match self {
      Self::Push => Some(AGENT_PULL_REQUEST_OFF_UNDER_PUSH),
      Self::Patronus | Self::PullRequest => None,
    }
  }

  /// The value Branch Deck writes
  #[must_use]
  pub const fn config_value(self) -> &'static str {
    match self {
      Self::Patronus => "patronus",
      Self::Push => "push",
      Self::PullRequest => "pull-request",
    }
  }
}

/// What the route is decided on of git, as a sync reads it with its listing and its config (no process of its own):
/// the setting, and where the remotes push. A table read before any sync has the default
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct LandingRemote {
  /// `branchdeck.landing`; `None` unset
  pub setting: Option<LandingSetting>,
  /// The push URL of `origin` is on a host whose repositories Patronus lands: Space, or github.com, where Space mirrors
  /// them. `branchdeck.landing=patronus` is refused elsewhere
  pub patronus_host: bool,
  /// The push URL of `origin` is a repository on Space, or the github.com repository the committed Space settings name
  /// as their mirror: unset, the route is Patronus (`LandingSetting::default_for`)
  #[serde(default)]
  pub patronus_default: bool,
  /// Patronus knows the repository, so its starts are offered from the first view of a session, waiting for its answer,
  /// and none ever where it doesn't know it: that answer needs no request. In production Patronus lands it: on Space,
  /// as the mirror of the Space settings, or on github.com where the setting names Patronus; it is a field of its own
  /// only for the test seam of the E2E server (`SyncOptions::test_patronus`), whose fake Patronus knows repositories
  /// whose `origin` is a local path, which `patronus_host`, the route, keeps saying Patronus lands nothing of
  #[serde(default)]
  pub patronus: bool,
  /// The GitHub repository the branches end up in, as git names it without a request (`LocalGitHub`): what the slots of
  /// the pull request and of the merge are offered by from the first view
  #[serde(default)]
  pub github: LocalGitHub,
  /// `owner/name` of the github.com repository the push URL of the baseline's remote names; `None` for another host,
  /// and for a local baseline
  pub push_repository: Option<String>,
  /// The branch of the baseline on its remote (`master` of `origin/master`), which a push lands into; `None` for a
  /// local baseline
  pub target: Option<String>,
  /// The remote of the baseline (`origin` of `origin/master`), whose push URL a push into the target goes by; `None`
  /// for a local baseline
  #[serde(default)]
  pub remote: Option<String>,
  /// `branchdeck.autoSafePushGroups`: the code-owner groups whose approval starts a Safe Push by itself (Safe Push When
  /// Approved), as the user named them; empty by default, so nothing starts by itself
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  #[cfg_attr(feature = "specta", specta(optional))]
  pub auto_safe_push_groups: Vec<String>,
}

/// The GitHub repository the branches end up in, as git names it without a request (`sync_core::github_repository`):
/// `branchdeck.githubRepository`, else the github.com repository `origin` pushes to, else the mirror the committed Space
/// settings of a Space `origin` name. The listing of the pull requests answers the same with no request for a repository
/// not on GitHub, so its answer is known at the first view; a mirror (`LandingRemote::push_repository` another) merges
/// nothing
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum LocalGitHub {
  /// Not read with the remotes (the grouping of a `brd` command): the listing of the pull requests tells
  #[default]
  Unread,
  /// Nothing names one: the branches are not on GitHub
  None,
  /// `owner/name`
  Repository { name: String },
}

impl LocalGitHub {
  /// The repository it names
  #[must_use]
  pub fn repository(&self) -> Option<&str> {
    match self {
      Self::Repository { name } => Some(name),
      Self::Unread | Self::None => None,
    }
  }
}

/// The route of a repository into master, each with its gate (`domain_policy::landing_route::route`)
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum LandingRoute {
  /// A Safe Push of Patronus; refused where `origin` is neither on Space nor on github.com
  Patronus { gate: RouteGate },
  /// A push of the copy into the target on `remote` (the remote of the baseline; `None` for a local baseline, which the
  /// gate refuses), by the write access and the rules of the target as GitHub tells them
  Push { gate: RouteGate, remote: Option<String> },
  /// A merge of the pull request on GitHub, by the user's write access; without it the route stays and others merge
  PullRequest { merge: RouteGate },
}

impl Default for LandingRoute {
  /// The route of a table read before any sync (the default `LandingRemote`): the pull request, waiting for what GitHub
  /// tells of the permission
  fn default() -> Self {
    Self::PullRequest {
      merge: RouteGate::Wait {
        fact: RouteFact::Permission,
        failed: None,
      },
    }
  }
}

/// Whether a route may land now
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum RouteGate {
  /// Nothing known holds it: what is not known of the remote, the server answers
  Open,
  /// A fact of GitHub has no answer yet, or its read `failed`: never read as "no"
  Wait { fact: RouteFact, failed: Option<ApiError> },
  /// It may land once the user accepts `confirmations`, in their order
  Confirm { confirmations: Vec<Reason> },
  /// It can't land: `reason`
  Refused { reason: Reason },
}

/// The facts of GitHub a gate reads
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum RouteFact {
  /// What the token may do in the repository (the listing of the pull requests)
  Permission,
  /// The rules of the target (`branch_rules`)
  TargetRules,
}

#[cfg(test)]
#[path = "landing_route_test.rs"]
mod landing_route_test;
