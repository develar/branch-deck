## MODIFIED Requirements

### Requirement: Copying: A failed or failing robot offers Start in Air and both prompts

A failed robot (not for missing approvals) and a running robot whose required check failed or is retrying a check whose
finished attempts all failed MUST offer "Start in Air" first, then both prompts, after its restart or cancel and before
"Open in Patronus", on the branch menu, robot details and the
[landing overview](../../../../../../specs/repository/landing-overview/spec.md#overview).

#### Scenario: The actions of a failed robot
- **GIVEN** a failed robot, not for missing approvals
- **WHEN** Rust offers its actions
- **THEN** they are the restart, "Start in Air", "Copy Prompt for Agent", "Copy Prompt with CI Details", then "Open in Patronus"
  [@test] crates/domain-policy/src/actions_test.rs (`a_robot_restarts_once_patronus_tells_why_it_failed_and_its_approvals_count`)

#### Scenario: A robot that failed for missing approvals
- **GIVEN** a robot that failed for missing approvals
- **WHEN** Rust offers its actions
- **THEN** they have neither "Start in Air" nor a prompt
  [@test] crates/domain-policy/src/actions_test.rs (`a_robot_restarts_once_patronus_tells_why_it_failed_and_its_approvals_count`)

#### Scenario: A running robot whose required check failed
- **GIVEN** a running robot whose required check failed
- **WHEN** Rust offers its actions
- **THEN** "Start in Air" and both prompts come after the cancel
  [@test] crates/domain-policy/src/actions_test.rs (`a_robot_restarts_once_patronus_tells_why_it_failed_and_its_approvals_count`)

#### Scenario: A running robot retries a check that failed every attempt so far
- **GIVEN** a running robot whose required check has failed on every finished attempt and is being retried
- **WHEN** Rust offers its actions and the user opens the robot details
- **THEN** "Start in Air" and both prompts come after the cancel, and the card can open the failed build
  [@test] crates/domain-policy/src/actions_test.rs (`a_running_robot_with_a_failing_check_offers_the_prompts`)
  [@test] tests/e2e/patronus/patronus-actions.spec.ts (`should name the check of a running Safe Push that failed every attempt so far on its row and in its card, and tell it once`)

#### Scenario: A running robot whose checks did not fail
- **GIVEN** a running robot whose checks did not fail
- **WHEN** the user opens the branch menu
- **THEN** it has "Cancel Safe Push" and no "Copy Prompt for Agent"
  [@test] tests/e2e/patronus/robot-prompt.spec.ts (`should copy the prompt from the menu of the branch, with the TeamCity build and the count of the commits the robot tested`)

#### Scenario: Every form of the robot's actions
- **GIVEN** a failed robot
- **WHEN** the user opens the branch menu, the robot details or the landing overview
- **THEN** each offers the actions of the robot as Rust offers them (`getRobotActionItems`)
  [@test] tests/e2e/patronus/robot-prompt.spec.ts (`should copy the prompt from the menu of the branch, with the TeamCity build and the count of the commits the robot tested`, `should offer both prompts in the details of the failed robot, the one with the CI details in the menu of its split button`)
  [@test] tests/e2e/landing/landing-overview.spec.ts (`should restart a failed robot from the overview, and open the pull request it was started from`)