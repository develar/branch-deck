## MODIFIED Requirements

### Requirement: Setting: Patronus named for another host is refused

Patronus named for an `origin` neither on Space nor on github.com MUST be refused (`notPatronus`). On github.com it
MUST be the route: the Space settings may be gone, and Patronus finds the repository by its alias.

#### Scenario: Patronus for another host
- **GIVEN** `branchdeck.landing` is `patronus`
- **WHEN** the push URL of `origin` is neither on Space nor on github.com
- **THEN** the route is refused (`notPatronus`)
- **AND** for a github.com `origin` the route is Patronus
  [@test] crates/domain-policy/src/landing_route_test.rs (`the_setting_names_the_route_and_unset_it_follows_the_host`)
