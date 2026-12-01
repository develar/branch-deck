## MODIFIED Requirements

### Requirement: Invocation: The settings of the app are read once through its loader

The settings of the app (its prefix) MUST be read once as `brd` starts, through the loader of the app
(`app_settings::file::SettingsFile::load`), with the same defaults: a missing file, one that does not parse and a field
of the wrong type are the defaults.

#### Scenario: The settings file of the app
- **WHEN** `brd` starts
- **THEN** it reads the prefix of the settings file of the app
  [@test] crates/bd-core/src/context_test.rs (`the_prefix_of_the_app_is_read_from_its_settings_file`)

#### Scenario: A settings file that does not parse
- **WHEN** the file is missing, does not parse (it was cut) or has a field of the wrong type
- **THEN** `brd` takes the defaults, as the app does
  [@test] crates/bd-core/src/context_test.rs (`a_settings_file_that_is_cut_gives_the_defaults`)

### Requirement: `brd safe-push`: A profile that skips the review starts without the approvals

A start through the API (no open pull request to start from) whose merge profile is known to skip the review (the
robot list or the options of the last robot say `skipsReview`, `patronus.review.approval.check.skip`) MUST start
without them, as the app's start does (`skipsApprovals`).

#### Scenario: The merge profile skips the review
- **GIVEN** no open pull request to start from, and a merge profile known to skip the review
- **WHEN** the Safe Push starts
- **THEN** it starts through the API without the approvals
  [@test] crates/bd-remote/src/safe_push_test.rs (`a_profile_that_skips_the_review_starts_without_the_approvals_through_the_api`)
  [@test] crates/domain-policy/src/land_test.rs (`the_default_profile_is_the_last_robots_while_offered_and_a_profile_is_confirmed`)
