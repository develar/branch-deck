## RENAMED Requirements

- FROM: `### Requirement: run: The niceness of a run is 10 by default`
- TO: `### Requirement: run: The niceness of a run is 0 for a heavy run and 10 for another by default`

## MODIFIED Requirements

### Requirement: run: The niceness of a run is 0 for a heavy run and 10 for another by default

`--nice` SHALL be, by default, 0 for a heavy run, whose heavy turn reserved the cores of its command, and 10 for a run
that is not heavy or whose agent predates heavy turns: the niceness of the prepare steps and the command. A named
`--nice` MUST win whatever the weight.

#### Scenario: A run without --nice
- **WHEN** `run` has no `--nice`
- **THEN** the prepare steps and the command of a heavy run run with the niceness 0, and of another run with the
  niceness 10
- **AND** a heavy run to an agent that predates heavy turns runs with the niceness 10, as it gets no turn
- **AND** a run with `--nice` runs with its niceness, heavy or not
  [@test] crates/host-client/src/run_test.rs (`a_heavy_run_without_a_niceness_runs_at_0_and_a_light_one_at_10`)
