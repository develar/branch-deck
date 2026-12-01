## MODIFIED Requirements

### Requirement: Timing: The estimate of the CI is read only while the details are open

The estimate of the CI is precise but costs Patronus a request of TeamCity per running check: it MUST be read only
while the details of the robot are open ([above](#load-on-patronus)), and used only while they are.

#### Scenario: The details open and close
- **WHEN** the details of a running robot open, then close
- **THEN** the estimate of the CI is read and used only while they are open

### Requirement: Timing: The answers that name the merge profile carry it onto the robot

The merge profile decides the checks of a robot, and so how long it runs (a Large Scale Change runs for hours, the
default checks for minutes). The answers that name it MUST carry it onto the robot at no cost: a list (`mergeProfile`,
null for a robot it names none of), a poll (`fetch-updates` answers a robot with its options once its status changed,
so every robot polled to its finish), the details (`GET /robots/{id}`) and a start.

#### Scenario: A poll names the profile
- **WHEN** a poll answers a robot whose status changed
- **THEN** the robot has the merge profile of its options
  [@test] crates/patronus/src/service_test.rs (`polls_only_running_robots_with_their_known_status`)

#### Scenario: A start names the profile
- **WHEN** a robot starts
- **THEN** it has the profile it was started with, also before Patronus wrote it into the robot's options
  [@test] crates/patronus/src/actions_test.rs (`starts_a_robot_on_the_pushed_branch_and_keeps_the_branch`)

### Requirement: Timing: A later list keeps the merge profile of the robot

A later list MUST keep the merge profile: the robot merges, the profile isn't overwritten with "not known".

#### Scenario: A list after a poll, the details or the start named the profile
- **GIVEN** a poll, the details or the start named the merge profile of a robot
- **WHEN** a list that names none (a null `mergeProfile`) answers the robot
- **THEN** the robot keeps the profile
  [@test] crates/repository-model/src/facts_test.rs (`keeps_the_merge_profile_a_poll_the_details_or_the_start_named_when_a_list_which_never_names_it_answers_the_robot`)
