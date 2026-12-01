## RENAMED Requirements

- FROM: `### Requirement: Starting a Safe Push or a Dry Run: With the New Patronus API a list names the profile`
- TO: `### Requirement: Starting a Safe Push or a Dry Run: A list names the profile`

## MODIFIED Requirements

### Requirement: Starting a Safe Push or a Dry Run: The default of the last robot is Rust's

The default of the last robot MUST be Rust's (`domain_policy::land::default_profile`, the profiles a start offers
`offered_profiles`, which `prepare` answers with the plan, its `alternatives`): the profile an answer named on the robot
(the list, a poll, a start, its details while a surface shows them); a start reads no robot for it.

#### Scenario: The default while it is offered
- **WHEN** the profile of the last robot is offered
- **THEN** it is the default, and another profile is confirmed
  [@test] crates/domain-policy/src/land_test.rs (`the_default_profile_is_the_last_robots_while_offered_and_a_profile_is_confirmed`)
  [@test] crates/bd-remote/src/scenario_test.rs (`the_safe_push_profile_cases_answer_alike_in_the_app_and_bd`)

### Requirement: Starting a Safe Push or a Dry Run: A list names the profile

A list SHALL name the profile of a robot where Patronus put it (`mergeProfile`: id, name, `skipsReview`; behind its
`robot.list.merge.profile.enabled` flag, on in production), and the last robot MUST NOT be read for the default
profile and whether it skips the review (`domain_policy::land::default_profile` takes the profile the list named; the
start options name no default).

#### Scenario: A list names the merge profile
- **WHEN** a list names the profile of a robot
- **THEN** the default profile and whether it skips the review come with the list, without a read of the last robot
  [@test] crates/patronus/src/service_test.rs (`a_list_names_the_merge_profile_patronus_put_on_a_robot`)
  [@test] crates/patronus/src/actions_test.rs (`start_options_keep_the_emergency_profiles_apart`)

#### Scenario: A null merge profile
- **WHEN** the list has a null `mergeProfile`
- **THEN** the profile stays unknown, as a list without it, never "none"

## REMOVED Requirements

### Requirement: Load on Patronus: `brd robot` reads the setting from the app's settings file

**Reason**: the switch "New Patronus API" is gone: `brd robot` reads the progress of a running robot in one request

**Migration**: `Load on Patronus: The progress of the running checks is asked only with open details`
