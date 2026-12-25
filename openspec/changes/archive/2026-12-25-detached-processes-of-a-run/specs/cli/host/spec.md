## ADDED Requirements

### Requirement: serve: A process belongs to the run that its environment names

A process whose environment has `BD_HOST_RUN=<run>` MUST belong to that run, also when it left the process group and the
session of the command, has the init of the system as its parent and works in another directory. No name and no argument
of a program MUST make a process one of a run. The agent MUST read an environment once per process, by its pid and
start, and again while the process is less than 10 s old or once its program changed.

#### Scenario: A process that detached
- **WHEN** the command of a run starts a process that goes on in a process group of its own under the init of the
  system, in `/`, and that computes
- **THEN** its CPU counts in `cores.json` of the run and in the live cores of the run in the heavy turn, so it is no load
  outside the runs, and so does the CPU of its descendants
  [@test] crates/host-agent/tests/serve/detached.rs (`a_detached_process_counts_in_its_run_and_outlives_it_until_a_cancel`)
  [@test] crates/host-agent/src/outsiders_test.rs (`a_detached_process_is_of_the_run_that_its_environment_names`)

#### Scenario: The command ended and a process that it detached lives
- **WHEN** the command of a run exits by itself while such a process lives
- **THEN** the run ends at once with the exit of the command and leaves the process alone, and its log says `brd-host:
  <n> detached process(es) of the run go on after its command: <pid> (<command>), …; …`
- **AND** the process stays the run's while it lives: a cancel of the run ends it, and a minute of the heavy turn names
  it with the run; its cores count as load outside the runs from then on, as the run holds none any more
- **AND** one that works in the slot of the run ends before the slot is cleaned or lent again
  ([the give-back](../lease/spec.md#requirement-host-slots-a-give-back-stops-the-processes-of-the-run))
  [@test] crates/host-agent/tests/serve/detached.rs (`a_detached_process_counts_in_its_run_and_outlives_it_until_a_cancel`, `the_give_back_ends_a_detached_process_that_works_in_the_slot`)

#### Scenario: A run inside a run and a pid that the system gave again
- **WHEN** a command of a run starts another run on the host, or a process of a run is gone and its pid is another
  process's
- **THEN** a process belongs to the run that its own environment names, the inner one, and the other process to none by
  the pid: what was read is kept by the pid and the start, and each signal goes to a process whose environment was read
  again right before and that has the start of that look
  [@test] crates/lease-pool/src/host_marks_test.rs (`the_environment_of_a_settled_process_is_read_once`, `a_process_that_ran_another_program_since_is_read_again`, `a_reused_pid_is_another_process`, `a_look_reads_no_process_from_before_and_an_unread_one_again`, `a_process_is_of_the_run_its_environment_names`)

#### Scenario: How the environment is read, and where it is not
- **WHEN** the agent reads the environment of a process of its user
- **THEN** it reads what the process got at its last `exec`: on macOS by `sysctl(KERN_PROCARGS2)`, on Linux from
  `/proc/<pid>/environ`
- **AND** it does not see a program of macOS itself (`/bin/sh`, `/usr/bin/yes`), whose environment the system hides, a
  process of another user (`sudo`), and one that got another environment (`env -i`, a container, a service manager):
  such a process is the run's only by its process group or its parents, as before
- **AND** no agent runs on Windows, so a command there has no such rule
  [@test] crates/sync-utils/src/process_scan_test.rs (`the_environment_comes_from_the_procargs_buffer_past_the_arguments`, `an_environment_reads_the_first_variable_of_a_whole_name`, `the_environment_of_a_live_process_is_read`)

## MODIFIED Requirements

### Requirement: stats: serve keeps a series of the heavy turn by the minute

While a heavy run holds cores or waits, a writer of `serve` MUST append one minute a minute to
`history/turn-<YYYY-MM-DD>.jsonl`: the busy cores, the holders, the head and its fit, and why no run started. The
sampler MUST hand it each sample without a wait. A day MUST stop at 4 MiB; the cleanup MUST remove the days past 30. A
minute MUST read with the fields of an older build that this one does not know.

#### Scenario: A minute of the heavy turn
- **WHEN** a heavy run holds cores, a second one waits for the whole host, and a minute passes
- **THEN** the series of the day has a minute that names the holder, what it counts and its last sample, the head, its
  need and whether it fits, the cores of the host, the mean and the most busy cores of the minute and the busy cores
  outside the heavy runs, and the cause `whole_host`
- **AND** a turn without a heavy run writes no minute
- **AND** the writer runs on a thread of its own: the sampler hands it each sample through a queue of 64 without a
  wait, so a writer that lags, fails or panics leaves each sample of `host.json` fresh; a failure is said in the log
  once per state, a panic ends the minute and not the writer
- **AND** a cause or a drain state of a later build reads as `other`, so a minute and a summary of a later agent read
- **AND** a minute and a summary of a build that kept the dry backfill (`backfills`, `dry_holders`, `backfill_minutes`,
  `backfill_runs`) read, their dry starts left out
  [@test] crates/host-agent/tests/serve/heavy.rs (`serve_writes_the_series_of_the_heavy_turn_while_heavy_runs_hold_or_wait`)
  [@test] crates/lease-pool/src/host_series_test.rs (`a_minute_names_the_holders_the_head_and_why_no_run_started`, `a_value_of_a_later_build_reads_as_other`, `a_minute_of_the_dry_backfill_still_reads`)
  [@test] crates/host-agent/src/series_test.rs (`the_samples_of_a_minute_give_their_mean_and_their_most`, `a_slow_or_failing_series_leaves_the_samples_of_the_host_fresh`, `the_writer_of_the_series_says_a_failure_once_per_state_and_outlives_a_panic`)

#### Scenario: Why no run started
- **WHEN** a minute judges the run that can start: the head, or the run that may pass an exclusive head whose drain
  ended
- **THEN** its cause is `exclusive` while an exclusive run holds, `drain`, `pending` or `quiet` for an exclusive head
  that drains, waits for the holders, or waits for a quiet host with no run behind it to pass, `whole_host` for a run of
  the whole host, `whole_holder` for a holder whose command runs and that counts the whole host, `slots` when it would
  fit but for the holders before their command, else `cores`
- **AND** a run that fits has no cause: it starts at its next look
  [@test] crates/lease-pool/src/host_series_test.rs (`a_minute_names_the_holders_the_head_and_why_no_run_started`, `a_minute_names_the_phase_of_an_exclusive_run`)

#### Scenario: The days of the series
- **WHEN** minutes come on two UTC days, a day holds 4 MiB, and the hourly cleanup runs
- **THEN** each day has its own file, a full day takes no more minutes, a read gives the minutes of its window, and a day more than 30 days old goes while the history of the runs stays
  [@test] crates/host-agent/src/series_test.rs (`the_series_keeps_a_file_a_day_bounded_by_its_bytes_and_its_age`)

#### Scenario: A minute of a load outside the heavy runs
- **WHEN** the load outside the heavy runs of a minute reaches 4.0 cores
- **THEN** the minute names the processes outside every run that used the most since the minute before, at most 5,
  each from 0.1 core up, with its pid, its command (80 characters at most), its cores and its working directory
  (`outsiders`); the supervisors of the runs, the Bazel servers of the lent slots, the processes whose environment
  names one of those runs and every descendant of any are no outsiders
- **AND** a process whose environment names a run that ended is an outsider with the id of that run (`run`), and the
  summary names it apart, `<command> (left by an ended run)`
- **AND** a process that reaped a process of a run since the minute before (a root of a run or its descendant then)
  counts only its own CPU time for that minute, so `serve`, which reaps the supervisor of each run, is no outsider by
  the command of the run
- **AND** the summary of `brd-host stats` names the commands of the outsiders of its minutes, the most core minutes
  first: `outside the runs, in the minutes of a load of 4.0 or more: <command> <n> min at <cores>, …`
  [@test] crates/host-agent/src/outsiders_test.rs (`a_busy_process_outside_every_run_is_named_and_one_of_a_run_is_not`, `the_descendants_of_a_process_of_a_run_are_the_runs`, `a_parent_is_no_outsider_by_the_cpu_time_of_a_run_that_it_reaped`, `a_detached_process_is_of_the_run_that_its_environment_names`)
  [@test] crates/lease-pool/src/host_series_test.rs (`the_summary_sums_the_outsiders_of_the_minutes_by_their_command`)

### Requirement: serve: A run measures the cores of its command

The supervisor of every run MUST sample the CPU of its command group, of the Bazel servers of its slot, of the processes
of the run by their environment and of the descendants of all, each with its reaped children, every 10 s, and at the end
measure the mean, the peak and the level of work. A command of 10 s or more MUST add its measure to the last 5 of its repository and command, by a key
without the paths of the directories that the run fetches.

#### Scenario: The samples of a run
- **WHEN** the command of a run runs
- **THEN** each sample rewrites `cores.json` of the run and notes the live cores in the heavy turn: of a holder as its
  `live`, of a run that is not heavy in `light`
- **AND** at the end its log says `the command used <mean> cores on average and <peak> at its peak, of the <cores> of
  the host`: the mean is the larger of the sampled CPU and the CPU of the reaped children of the supervisor over the
  wall time, the peak the most of one sample, and the level of work, in `level` of `cores.json` of the run, the live
  cores at or above which 30 % of the core seconds of its samples ran
- **AND** a process that started before the command, such as a Bazel server of the slot that a later sample finds,
  counts from that sample on, and a sample counts at most the cores of the machine
- **AND** a process that started and ended between two samples, a compiler or a test, counts in the process that
  reaped it, and a process that a sample saw alive counts once after its reap: its time at that sample is a credit
  that the growth of an ancestor that a sample looks at pays off
  [@test] crates/host-agent/src/cores_test.rs (`the_samples_count_the_cpu_of_the_command_group_and_the_end_its_measure`, `a_process_older_than_the_command_counts_only_from_its_first_sample`, `a_sample_counts_at_most_the_cores_of_the_machine`, `a_child_that_ends_between_two_samples_counts_in_the_process_that_reaped_it`, `a_child_seen_alive_counts_once_after_its_parent_reaped_it`)
  [@test] crates/sync-utils/src/process_scan_test.rs (`the_cpu_time_of_a_process_grows_while_it_computes`, `the_cpu_times_of_a_process_count_its_reaped_children`)
  [@test] crates/sync-utils/src/cores_test.rs (`cores_read_and_write_with_one_decimal_and_are_the_mean_of_a_cpu_time`)
  [@test] crates/host-agent/tests/serve/heavy.rs (`heavy_runs_of_a_measure_share_the_cores_and_a_run_without_one_waits_for_the_whole_host`)

#### Scenario: The measure follows the command
- **WHEN** a run of a command ends, a cancelled one too
- **THEN** its measure joins the last 5 of the command, and the next run expects the second largest of their levels of
  work, each at least its mean (the largest of up to 4), so a command that got heavier is expected heavier at its next
  run, and one that got lighter frees its cores within a few runs
- **AND** a run that builds on 17 cores for minutes and runs on one core for hours expects 17, not its mean; a steady
  run its level, about its mean
- **AND** a measure without a level, of an older build or that a supervisor of one rewrote, counts its mean
- **AND** a command of less than 10 s adds no measure, and a command without a measure for 30 days is forgotten
  [@test] crates/lease-pool/src/host_cores_test.rs (`the_expectation_of_a_command_follows_its_last_runs`, `a_command_without_a_measure_for_30_days_is_forgotten`, `the_level_of_work_of_a_bursty_run_is_its_bursts_and_of_a_steady_one_its_level`, `the_expectation_of_a_command_is_of_the_levels_of_its_runs_and_of_the_mean_without_one`)

#### Scenario: The key of the measures of a command
- **WHEN** two runs of a command differ only by the directories that they fetch (`--fetch`), such as `zsh -lc "mkdir
  -p out/air/light1 && … > out/air/light1/run.json"` with `--fetch out/air/light1` and the same with `light5`
- **THEN** both add to and read the same measures: the key of the measures (`host_link::heavy::measure_key`) is the
  key of the supersede with each path of a fetched directory, in a word or in the script of a shell, as one word
- **AND** a path that the run does not fetch stays in the key, as no word of a command tells an output from an input,
  and a command that names no fetched directory keeps the key of the supersede
- **AND** a heavy run that waits reads the measures again at each look, so a measure that came while it waited counts
  at its next look
  [@test] crates/host-link/src/heavy_test.rs (`the_measure_key_of_a_command_puts_its_fetched_directories_as_one_word`)
  [@test] crates/host-agent/src/turn_test.rs (`a_measure_that_comes_while_a_run_waits_counts_at_its_next_look`)

### Requirement: follow, cancel, fetch, forget, runs: cancel interrupts a run on the host

`brd-host cancel <alias> <run>` MUST ask the agent to interrupt the run: SIGINT to the process group of the command,
SIGINT again 1 s later to each process of the group but the command that started as it came (1 s before it or later),
SIGINT again at that look and at each look 1 s apart to each process of the group that started a program after a SIGINT
reached it, SIGKILL after 120 s, or no command when it has not started. It MUST return when the agent has the request.

#### Scenario: A cancel of a running command
- **WHEN** `brd-host cancel <alias> <run>` runs while the command runs
- **THEN** the agent sends SIGINT to the process group of the command
- **AND** `cancel` returns when the agent has the request
  [@test] crates/bd-host/tests/cli.rs (`follow_cancel_fetch_forget_and_runs_answer_the_runs_of_the_agent`)

#### Scenario: A process that started as the SIGINT came
- **WHEN** a process of the group started as the SIGINT of a cancel came, so it never saw it (a shell that got the
  SIGINT between two commands starts the next one before its trap), and it still runs 1 s later
- **THEN** it gets SIGINT, and the line of the run says `brd-host: SIGINT again to the processes that started as the
  SIGINT came: <pid> (<command>)`, so the run ends without the SIGKILL of the grace time
- **AND** the command itself, a process that started more than 1 s before the SIGINT and one of another group get none
  [@test] crates/host-agent/tests/serve/signals.rs (`a_process_that_started_as_the_sigint_came_gets_it_again_and_the_run_ends_without_the_grace`)
  [@test] crates/host-agent/src/supervise_test.rs (`a_process_that_started_as_the_sigint_came_is_a_newcomer`)

#### Scenario: A process that started a program after the SIGINT reached it
- **WHEN** a process of the group got the SIGINT of a cancel or the SIGINT again and then started another program, so
  that program never saw it (a fork of a shell takes the SIGINT before its `exec` as the shell's trap, which the `exec`
  drops, and a loaded host delays the `exec` past the first look)
- **THEN** at the next look, 1 s after the SIGINT or 1 s after the look before, it gets SIGINT, and the line of the run
  says `brd-host: SIGINT again to the processes that started a program after the SIGINT reached them: <pid>
  (<command>)`, so the run ends without the SIGKILL of the grace time
- **AND** a process that runs the program that a SIGINT reached, and a process that started after the first look, get
  none
  [@test] crates/host-agent/tests/serve/signals.rs (`a_process_that_started_a_program_after_the_sigint_reached_it_gets_it_again_and_the_run_ends_without_the_grace`)
  [@test] crates/host-agent/src/supervise_test.rs (`a_process_that_started_a_program_after_the_sigint_reached_it_gets_it_again`)

#### Scenario: A command that outlives SIGINT
- **WHEN** the command still runs 120 s after the SIGINT of a cancel
- **THEN** the agent sends SIGKILL to its process group

#### Scenario: A cancel and the processes that the command detached
- **WHEN** a cancel, a stop signal or the limit of a run that is not heavy ended the command, and processes that it
  detached live, which their environment names as the run's
- **THEN** before the end of the run each gets SIGTERM, and SIGKILL when it runs 5 s later, and the log says `brd-host:
  ended <n> detached process(es) of the run: <pid> (<command>), …`, or `could not end …` for one that outlives SIGKILL
- **AND** a process of another run, one whose environment names no run, a Bazel server and the daemons of git get no
  signal
  [@test] crates/host-agent/tests/serve/detached.rs (`a_cancel_ends_the_detached_processes_of_its_run_alone`)
  [@test] crates/sync-utils/src/process_scan_test.rs (`a_run_ends_no_bazel_server_and_no_daemon_of_git`)

#### Scenario: A cancel of a run that has ended
- **WHEN** `brd-host cancel <alias> <run>` names a run that ended, that lost its supervisor or that the agent keeps no
  more, and a process that it detached lives
- **THEN** the agent ends the process the same way before it answers, and the answer names it: `the run <run> has ended
  already; the cancel ended 1 detached process(es) of the run: <pid> (<command>)`
- **AND** without such a process the answer is `the run <run> has ended already`, or `unknown_run` for a run that the
  agent does not keep
  [@test] crates/host-agent/tests/serve/detached.rs (`a_detached_process_counts_in_its_run_and_outlives_it_until_a_cancel`)

#### Scenario: A cancel before the command started
- **WHEN** `brd-host cancel <alias> <run>` runs before the command started
- **THEN** no command starts
