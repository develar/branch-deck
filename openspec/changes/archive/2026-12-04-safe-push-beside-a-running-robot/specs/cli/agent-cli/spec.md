## MODIFIED Requirements

### Requirement: `brd safe-push`: A Safe Push starts beside a running one of another subject when told

A running Safe Push of another subject that lands the same commits (the whole stack, a branch built on the branch, a
branch it is built on) is a confirmation of the plan (`keepsRobotRunning`, the line of the app's popover): `brd`
accepts it only by `--keep-running` and MUST refuse a Safe Push start without it with `robot_running`, after the
blockers of the plan, the refusal offering it as a step that needs the approval. With it the start MUST cancel nothing
and MUST push the branches that robot only lands, never the branch a robot runs on. A robot on the last commit MUST
still refuse. `--keep-running` goes with `--cancel-running` (its own robot of an older commit canceled, the other kept),
and `brd land` takes it for the Safe Push it runs.

#### Scenario: A branch beside the Safe Push of its whole stack
- **GIVEN** a Safe Push of the whole stack runs
- **WHEN** the Safe Push of a branch of it starts without `--keep-running`
- **THEN** it refuses with `robot_running`, the steps `brd robot <root> --whole-stack` and the start with
  `--keep-running`
  [@test] crates/bd-remote/src/safe_push_test.rs (`a_safe_push_starts_beside_a_running_robot_of_the_whole_stack_only_when_told_to_keep_it_running`)

#### Scenario: Told to keep it running
- **WHEN** the Safe Push starts with `--keep-running`
- **THEN** the robot starts from the branch, nothing is canceled, and the branches the robot of the whole stack lands
  are pushed
- **AND** `brd robot <branch>` names the new robot, `brd robot <root> --whole-stack` the robot of the whole stack
  [@test] crates/bd-remote/src/safe_push_test.rs (`a_safe_push_starts_beside_a_running_robot_of_the_whole_stack_only_when_told_to_keep_it_running`)
  [@test] crates/domain-policy/src/land_test.rs (`a_safe_push_beside_a_robot_that_lands_it_with_more_asks_to_keep_it_running_and_pushes_what_that_robot_holds_by_its_span`)
  [@test] crates/bd-remote/src/scenario_test.rs (`the_landing_cases_answer_alike_in_the_app_and_bd`)

#### Scenario: With --cancel-running or a Dry Run
- **WHEN** `--keep-running` comes with `--cancel-running`, `--patronus-dry-run` or `--create-pull-request`
- **THEN** with `--patronus-dry-run` or `--create-pull-request` it is `invalid_arguments`, exit 2; with `--cancel-running` it runs
  [@test] crates/bd-remote/src/safe_push_test.rs (`a_safe_push_starts_beside_a_running_robot_of_the_whole_stack_only_when_told_to_keep_it_running`)

#### Scenario: A Dry Run keeps no robot running
- **WHEN** a Dry Run with the allowance would push into what a running Safe Push lands
- **THEN** it is refused as before (`held`)
  [@test] crates/domain-policy/src/land_test.rs (`a_safe_push_beside_a_robot_that_lands_it_with_more_asks_to_keep_it_running_and_pushes_what_that_robot_holds_by_its_span`)
