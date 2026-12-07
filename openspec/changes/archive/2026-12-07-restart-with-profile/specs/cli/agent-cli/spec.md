## ADDED Requirements

### Requirement: `brd safe-push`: `--profile` replaces the Safe Push running on the last commit when told

A `--profile` other than the one the Safe Push of the branch runs with on its last commit MUST replace it, as the app's
restart with another profile: refused with `robot_running` ("the start with --profile replaces it, as a restart with
that profile") unless `--cancel-running`, which cancels it before the start with the profile (`canceled`).

#### Scenario: Another profile while the Safe Push runs on the last commit
- **GIVEN** the Safe Push of the branch runs on its last commit with Broad Change
- **WHEN** `brd safe-push <branch> --profile default` runs, then with `--cancel-running`
- **THEN** the first refuses with `robot_running`, the second cancels the robot and starts with the profile; `--profile broad` is refused by the robot
  [@test] crates/bd-remote/src/safe_push_test.rs (`a_profile_replaces_the_safe_push_running_on_the_last_commit_when_told`)
