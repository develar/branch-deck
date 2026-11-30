## MODIFIED Requirements

### Requirement: Agent skill: The pipes of an exited child are read half a second more

Once the child exited its pipes MUST be read half a second more, not to their end: a child another thread spawned
meanwhile may have inherited them (a process group makes std fork on macOS) and would hold them open as long as it
runs. The half second MUST count only the wait for the pipes, not the time the action spends on a line: what came
meanwhile is still read.

#### Scenario: A neighbour holds the pipes
- **GIVEN** a child another thread spawned holds the pipes of the action's child
- **WHEN** the action's child exits
- **THEN** its pipes are read half a second more, and the action does not wait for the neighbour
  [@test] crates/sync-utils/src/child_process_test.rs (`a_child_that_exited_does_not_wait_for_a_neighbour_that_holds_its_pipes`)

#### Scenario: A line that takes longer than the wait
- **WHEN** the action spends longer on the lines than the half second after its child exits
- **THEN** every line the child and what holds its pipes wrote still reaches the action
  [@test] crates/sync-utils/src/child_process_test.rs (`an_on_line_slower_than_the_wait_after_the_child_exits_still_gets_every_line`)
