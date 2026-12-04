## ADDED Requirements

### Requirement: Load on Patronus: A canceling robot is polled every five seconds

A robot of the poll the session saw start canceling (a cancel of the app, of a start that replaces it, or one a list or
a poll told) MUST be polled every five seconds, a window focused or not, a dry run too, for three minutes since the
session saw it start (`ROBOTS_CANCELING_WINDOW`), while a window watches the session and Patronus answers the poll;
then as a running one. A second cancel starts the three minutes again; a session opened again sees a robot that still
cancels start anew. An earlier poll the rules ask MUST replace a later one the timer waits for, and a poll MUST be due
five seconds after the last one while that one polled a cancel.

#### Scenario: A canceled robot
- **WHEN** the user cancels a robot
- **THEN** it is polled five seconds later and every five seconds after, without the focus and of a dry run too
- **AND** three minutes after the cancel started it is polled as a running one
  [@test] crates/domain-policy/src/refresh_test.rs (`a_canceling_robot_is_polled_every_five_seconds_focused_or_not_for_three_minutes_after_the_session_saw_it_start`)
  [@test] crates/domain-policy/src/refresh_test.rs (`a_poll_of_a_cancel_is_due_five_seconds_after_the_last_one_started_in_the_window`)
  [@test] crates/remote-facts/src/scheduler_test.rs (`polls_a_canceling_robot_every_five_seconds_focused_or_not_for_three_minutes`)

#### Scenario: A second cancel and the end of the cancels
- **WHEN** a second robot starts canceling
- **THEN** the three minutes start again
- **AND** once none cancels, the running robots are polled at their cadence
  [@test] crates/domain-policy/src/refresh_test.rs (`the_session_sees_a_cancel_start_when_a_canceling_robot_is_new_to_the_digest`)
  [@test] crates/remote-facts/src/scheduler_test.rs (`a_second_cancel_extends_the_window_and_a_finished_cancel_ends_it`)

#### Scenario: Patronus does not answer
- **WHEN** a poll of a cancel gets no answer of Patronus
- **THEN** the next poll asks at the cadence of the running robots, and an answered one at that of the cancel again
  [@test] crates/remote-facts/src/scheduler_test.rs (`an_unanswered_poll_of_a_cancel_falls_back_to_the_cadence_of_the_running_robots`)

## MODIFIED Requirements

### Requirement: Load on Patronus: The running robots are asked whether they will fail

After each list and each poll the session answers, the running robots (not a canceling one) of the branches, the whole
stacks and the watched ones that are not known failing yet MUST be asked whether they will fail ([Failing](#failing)):
`GET /robots/{id}/problems` of each, in parallel, in one read of the session, through the request policy below; when
each of them was asked before, at most every 50 s (`robots_failing_read_due`): the polls of a cancel answer every five
seconds.

#### Scenario: A list or a poll answered
- **WHEN** a list or a poll answers
- **THEN** the problems of each running robot of the table and the watched ones not known failing yet are asked
  [@test] crates/repository-model/src/facts_test.rs (`the_poll_asks_about_the_running_robots_of_the_table_and_the_watched_ones`)

#### Scenario: A required check of a running robot failed
- **WHEN** the problems of a running robot say a required check failed
- **THEN** the robot is failing
  [@test] crates/patronus/src/actions_test.rs (`a_running_robot_whose_required_check_failed_is_failing`)

#### Scenario: The polls of a cancel
- **WHEN** a canceling robot is polled every five seconds while another robot runs
- **THEN** the running one is asked whether it will fail at most every 50 s
  [@test] crates/domain-policy/src/refresh_test.rs (`the_running_robots_asked_before_are_asked_whether_they_will_fail_at_most_every_fifty_seconds`)
  [@test] crates/remote-facts/src/scheduler_test.rs (`fast_polls_ask_whether_the_running_robots_fail_at_most_every_fifty_seconds`)

### Requirement: Restart and cancel: Cancel is offered for a running robot

Cancel MUST be offered for a running robot; the robot is canceling until its checks stopped, and polled every five
seconds meanwhile ([A canceling robot is polled every five seconds](#requirement-load-on-patronus-a-canceling-robot-is-polled-every-five-seconds)).

#### Scenario: A running robot is canceled
- **WHEN** the user cancels a running robot
- **THEN** it is canceling until its checks stopped
