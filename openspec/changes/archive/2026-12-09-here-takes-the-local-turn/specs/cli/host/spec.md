## ADDED Requirements

### Requirement: here: A command of a checkout takes the heavy turn of this machine and runs in the checkout

`brd-host here -- <command>` MUST wait for the heavy turn of this machine as a heavy run of the checkout does, then run
the command where its caller is, in a process group of its own with the jobs and the `TMPDIR` of a run, and exit with
its code, its measures apart from a run's. Its end MUST end the group and give the turn back; a wait past its time
MUST refuse with `heavy_timeout` and leave the queue.

#### Scenario: A command on a quiet host
- **WHEN** `brd-host here -- <command>` starts in a checkout and no heavy run holds the host
- **THEN** the command runs in the checkout and `here` exits with its code
- **AND** the turn holds no run of it afterwards
  [@test] crates/host-agent/src/here_test.rs (`a_command_here_takes_the_turn_runs_in_its_checkout_and_gives_the_turn_back`)

#### Scenario: A command behind a holder of the whole host
- **GIVEN** a heavy run that holds the whole host
- **WHEN** `brd-host here` waits for the turn longer than `--max-wait`
- **THEN** it refuses with `heavy_timeout`, the command never runs, and its ticket leaves the queue
  [@test] crates/host-agent/src/here_test.rs (`a_command_here_waits_for_a_holder_of_the_whole_host_until_its_time_is_up`)

#### Scenario: The measures of a lease
- **WHEN** the command of `here` in a lease ends
- **THEN** its measure goes under the main repository of the lease, the parent of its common `.git` directory
  [@test] crates/host-agent/src/here_test.rs (`the_measures_of_a_checkout_go_under_its_main_repository`)

#### Scenario: The command runs where its caller is, in a group of its own
- **GIVEN** `branchdeck.hostJobs` 3
- **WHEN** `brd-host here` runs a command in a directory of the checkout that leaves a process behind
- **THEN** the command runs in that directory, in a process group of its own, with 3 jobs
- **AND** the process it left is ended with the group
  [@test] crates/host-agent/src/here_test.rs (`a_command_here_runs_in_the_working_directory_in_a_group_of_its_own_with_the_jobs_of_the_host`)

#### Scenario: The measures of a command here
- **WHEN** a command of `here` ends
- **THEN** its measure goes under a key of its own, which a run of the same command does not read
  [@test] crates/host-agent/src/here_test.rs (`the_measures_of_a_command_here_are_apart_from_a_run_of_it`)

#### Scenario: A stop signal while it waits
- **GIVEN** a heavy run that holds the whole host
- **WHEN** `here` waits for the turn and gets SIGINT
- **THEN** its ticket leaves the queue, the command never runs, and `here` exits 130
  [@test] crates/host-agent/src/here_test.rs (`a_stop_signal_in_the_wait_leaves_the_queue_and_exits_130`)
