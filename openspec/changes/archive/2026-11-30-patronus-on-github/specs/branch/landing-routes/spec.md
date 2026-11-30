## MODIFIED Requirements

### Requirement: Setting: Unset, the route follows the host of `origin`

Unset, the route MUST be Patronus when the push URL of `origin` is on Space (`git.jetbrains.team`) or is the
github.com repository that the committed Space settings (`.space/repository-settings.json`) name as their mirror, and
the pull request elsewhere; never a push. This is an exception to "a rule changes only by an explicit value"
([Agent Workspace](../../cli/workspace/spec.md)): the host of `origin` does not change by itself, and the monorepo MUST
NOT lose Safe Push to a missing key, on Space or on GitHub.

#### Scenario: Unset on Space and elsewhere
- **GIVEN** `branchdeck.landing` is unset
- **WHEN** the push URL of `origin` is on Space (`git.jetbrains.team`), or is the GitHub mirror of the committed Space settings
- **THEN** the route is Patronus
- **AND** elsewhere it is the pull request, never a push
  [@test] crates/domain-policy/src/landing_route_test.rs (`the_setting_names_the_route_and_unset_it_follows_the_host`)
  [@test] crates/sync-core/src/repo_facts_test.rs (`the_landing_remote_is_read_with_the_facts_of_a_sync`)

#### Scenario: Patronus lands the mirror always and another repository of GitHub only by the setting
- **WHEN** Patronus is asked whether it lands the repository
- **THEN** it lands one on Space or the GitHub mirror of the Space settings under every route
- **AND** another repository of github.com only where `branchdeck.landing` names Patronus, and none elsewhere
  [@test] crates/domain-policy/src/landing_route_test.rs (`patronus_lands_the_mirror_always_and_github_only_by_the_setting`)
  [@test] crates/sync-core/src/patronus_test.rs (`patronus_lands_space_and_its_github_mirror_and_github_only_by_the_setting`)

### Requirement: Setting: Patronus named for another host is refused

Patronus named for an `origin` neither on Space nor on github.com MUST be refused (`notPatronus`). On github.com it
MUST be the route: the Space settings may be gone, and Patronus finds the repository by its URL.

#### Scenario: Patronus for another host
- **GIVEN** `branchdeck.landing` is `patronus`
- **WHEN** the push URL of `origin` is neither on Space nor on github.com
- **THEN** the route is refused (`notPatronus`)
- **AND** for a github.com `origin` the route is Patronus
  [@test] crates/domain-policy/src/landing_route_test.rs (`the_setting_names_the_route_and_unset_it_follows_the_host`)

### Requirement: Setting: One function names the default route

One function MUST name the default (`LandingSetting::default_for`), for the rule and for Settings, whose read of the
repository's settings tells it with its reason (`RepositoryConfig.landingDefault`: the route and whether `origin`
pushes to Space or to its GitHub mirror) from the push URL of `origin` it reads for the detected GitHub repository,
and for a github.com `origin` one `cat-file` of the committed Space settings.

#### Scenario: Settings tells the default and its reason
- **WHEN** Settings reads the repository's settings with the route unset
- **THEN** `RepositoryConfig.landingDefault` names the route of `LandingSetting::default_for` and whether `origin` pushes to Space or to its GitHub mirror
- **AND** it comes from the push URL of `origin` read for the detected GitHub repository, and for a github.com `origin` from the Space settings
  [@test] crates/sync-core/src/repository_config_test.rs (`the_default_route_follows_the_host_of_origin_in_the_one_read_of_its_push_url`)
