## MODIFIED Requirements

### Requirement: `brd safe-push`: `--profile` takes an id, a name or `none`

`--profile` MUST take an id or a name (any case) or `none`, another value is `invalid_arguments` that lists them.
Without it the profile of the last robot of the branch MUST be the default, the default checks of a start from the
`/patronus` comment of its open pull request; a profile it names MUST start through the API beside that pull request
(`besidePullRequest` of `plan.confirmations`), and `approvals_missing` MUST say that such a start counts none of its
approvals.

#### Scenario: A profile by its name
- **WHEN** `--profile` names a profile by its name, in any case
- **THEN** that profile is used
- **AND** another value is `invalid_arguments` that lists the profiles
  [@test] crates/bd-remote/src/safe_push_test.rs (`a_dry_run_takes_a_profile_by_name_and_checks_no_review`)

#### Scenario: No `--profile`
- **WHEN** no `--profile` is given
- **THEN** the profile of the last robot of the branch is the default
- **AND** `--profile none` drops it
  [@test] crates/bd-remote/src/safe_push_test.rs (`the_profile_of_the_last_robot_is_the_default_and_none_drops_it`)
  [@test] crates/bd-remote/src/scenario_test.rs (`the_safe_push_profile_cases_answer_alike_in_the_app_and_bd`)

#### Scenario: A profile beside an open pull request
- **WHEN** `--profile broad` names a profile of a branch with an open pull request into the target
- **THEN** the robot starts through the API with it, and the pull request gets no comment
  [@test] crates/bd-remote/src/safe_push_test.rs (`a_profile_beside_an_open_pull_request_starts_through_the_api`)

### Requirement: `brd safe-push`: `--without-approvals` starts anyway on either route

`--without-approvals` MUST start anyway, the counterpart of the app's Safe Push without review: with a `--profile`
that skips the review (`--profile broad`), through the API, beside an open pull request too.

#### Scenario: The user says to start without the approvals
- **GIVEN** the readiness is `missing`
- **WHEN** the Safe Push starts with `--without-approvals` and a `--profile` that skips the review (`--profile broad`)
- **THEN** it starts through the API, beside an open pull request too
  [@test] crates/bd-remote/src/safe_push_test.rs (`missing_approvals_refuse_the_safe_push_unless_told_to_start_anyway`)
