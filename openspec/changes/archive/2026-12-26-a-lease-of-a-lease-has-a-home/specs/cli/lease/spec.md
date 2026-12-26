## ADDED Requirements

### Requirement: Get: A get in a lease takes the home of that lease

A get that runs in a lease whose HEAD is detached MUST give the new lease the home of the first one, its checkout and its
branch. It MUST NOT when the commit of the new lease holds a commit of the first that is not on the home branch: a pick
would land the work of the other session. The new lease then has no home, and `no_home_branch` MUST name the commands
that land the first lease, then this one.

#### Scenario: Nothing of the first lease is in the new one
- **GIVEN** a lease without commits of its own, or with some and a get with `--at master`
- **WHEN** `brd lease get` runs in it
- **THEN** `home` is the one of the first lease, and `brd lease follow` and `brd lease pick --return` work in the new one
- **AND** the commits of the first lease stay there
  [@test] crates/bd-lease/src/lease_pick_test.rs (`a_lease_of_a_lease_lands_on_the_home_branch_of_the_first`)
  [@test] crates/bd-cli/src/process_budget_test.rs (`a_lease_get_in_a_lease`)

#### Scenario: The new lease holds unlanded commits of the first
- **WHEN** a lease has commits that have not landed, and `brd lease get` runs in it
- **THEN** `home.branch` of the new one is null, and its follow and its pick are `no_home_branch`
- **AND** the two commands of the message land the commits of both
  [@test] crates/bd-lease/src/lease_pick_test.rs (`a_lease_of_the_unlanded_commits_of_a_lease_has_no_home_and_says_what_lands_it`)

## MODIFIED Requirements

### Requirement: Pick: The home branch is checked under the repository lock

The branch MUST be checked under the repository lock with the rest of the pick's witness: when the home checkout has
another branch checked out, nothing lands, `home_branch_switched` (exit 4) names both branches, and the agent asks the
user. A lease cut from a detached HEAD that is no lease has no branch to land on: `no_home_branch` (exit 4). Outside a leased slot:
`no_lease` (exit 2).

#### Scenario: A home that switched its branch
- **WHEN** the home checkout has another branch checked out
- **THEN** nothing lands and `home_branch_switched` names both branches
- **AND** inside the lease `brd workspace` shows the switch (`home.switched_to`)
  [@test] crates/bd-lease/src/lease_pick_test.rs (`a_lease_pick_refuses_a_home_that_switched_its_branch`)

#### Scenario: No home branch, or no lease
- **WHEN** the lease was cut from a detached HEAD that is no lease, or `brd lease pick` runs outside a leased slot
- **THEN** it is refused with `no_home_branch` (exit 4), or `no_lease` (exit 2)
  [@test] crates/bd-lease/src/lease_pick_test.rs (`the_get_names_the_home_of_the_lease_and_the_commands_of_the_session`, `a_lease_pick_outside_a_lease_is_refused`)
