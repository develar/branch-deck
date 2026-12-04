## MODIFIED Requirements

### Requirement: Load on Patronus: The poll runs every minute while a window is focused

The poll MUST run every minute while a window of the session is focused (the focus of the window's demand); while none
is, every 5 minutes and only while a robot that pushes (not a dry run) runs, so its merge is told without the window. A
focus MUST poll at once, unless the last poll is less than 50 s old; then the minute counts from the last poll, so a
focus that comes and goes never pushes the poll back.

#### Scenario: A focused window
- **WHEN** a window of the session is focused while a robot runs
- **THEN** the running robots are polled every minute
  [@test] crates/remote-facts/src/scheduler_test.rs (`polls_the_running_robots_of_the_branches_every_minute_while_the_window_is_focused`)

#### Scenario: A blur and a focus
- **WHEN** the window loses the focus, then gets it again
- **THEN** the poll every minute stops on the blur
- **AND** the focus polls at once, unless the last poll is less than 50 s old
  [@test] crates/remote-facts/src/scheduler_test.rs (`stops_on_blur_and_asks_at_once_on_focus`)

#### Scenario: A focus that comes and goes
- **WHEN** the window loses the focus and gets it again within 50 s of the last poll, again and again
- **THEN** the next poll is a minute after the last one
  [@test] crates/remote-facts/src/scheduler_test.rs (`a_flapping_focus_does_not_push_the_poll_back`)

#### Scenario: No window is focused
- **WHEN** no window of the session is focused
- **THEN** a robot that pushes is polled every 5 minutes, so its merge is told without the window
- **AND** a dry run is not polled at all
  [@test] crates/remote-facts/src/scheduler_test.rs (`polls_a_robot_that_pushes_every_five_minutes_while_the_window_is_not_focused_a_dry_run_not_at_all`)

