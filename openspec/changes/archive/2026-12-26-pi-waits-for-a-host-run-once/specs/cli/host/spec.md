## MODIFIED Requirements

### Requirement: hosts: hosts lists registered sets and hosts from cache or via parallel refresh

`brd-host hosts [--refresh] [--json]` MUST list registered host sets and hosts with OS/arch, cores/RAM, capabilities and
notes from local cache without network calls by default. With `--refresh`, it and other multi-host commands MUST probe
all hosts concurrently in deterministic alias order, marking unreachable hosts without interrupting the others.
`brd-host list` MUST be the same command: agents look for it under that name.

#### Scenario: Local cached overview without network
- **WHEN** `brd-host hosts [--json]` or `brd-host list` runs without `--refresh`
- **THEN** it reads sets, host files and cached profiles locally without contacting any host
  [@test] crates/host-client/src/hosts_test.rs (`hosts_cached_reads_sets_and_profiles_without_network`)
  [@test] crates/bd-host/src/cli_test.rs (`hosts_command_parses_flags_and_formats_report_and_hello_profile`)

#### Scenario: Parallel refresh and multi-host fan-out tolerate unreachable hosts
- **WHEN** `brd-host hosts --refresh [--json]` or `for_each_host` polls multiple hosts and one is unreachable
- **THEN** all hosts are polled concurrently in deterministic sorted alias order, reachable caches update, and an
  unreachable host keeps its prior cached profile with its refusal reported
  [@test] crates/host-client/src/hosts_test.rs (`for_each_host_runs_in_parallel_and_preserves_order`, `hosts_refreshed_updates_reachable_and_marks_unreachable`)
  [@test] crates/bd-host/tests/cli.rs (`hosts_lists_cached_and_refreshed_profiles_with_partial_unreachability`)

### Requirement: version, schema, skill: skill install writes the Pi extension

Without `--dir`, `brd-host skill install` MUST also write the Pi extension of the binary into
`extensions/brd-host-wake/` of `~/.pi/agent` and of `~/.junie-pi/agent`, each only when that directory exists. The
extension MUST have a marker of its own, and the rules of the skill for an edited copy and for `upgrade` hold for it.
The line of a changed extension MUST say that an open session of Pi has it after `/reload`.

#### Scenario: An install for Pi
- **WHEN** `brd-host skill install` runs and `~/.junie-pi/agent` is a directory
- **THEN** `~/.junie-pi/agent/extensions/brd-host-wake/` gets `index.ts` of this build and its marker, and a Pi without its agent directory gets nothing
- **AND** the answer names `/reload` for the open sessions
  [@test] crates/bd-host/src/skill_test.rs (`a_pi_with_an_agent_directory_gets_the_extension`)

### Requirement: version, schema, skill: The Pi extension wakes the session

When the result of a bash call of Pi names a run that goes on (`still_running`), the extension MUST hold `brd-host wait
<host> <run> --max 4h` in the background, say so in that result, and give the end of the run to the session as one
message that starts a turn, or comes between two calls of the turn that runs. A session without a UI MUST stay as it was.

#### Scenario: The end of a run that went on
- **WHEN** a bash call of a session ends with `still_running`, and the run ends later
- **THEN** the session gets one message with the exit or the refusal, and with what the wait said: the path of the log and the last lines
- **AND** the line of that run in a later output starts no other wait
  [@test] scripts/pi-extension.test.mjs (`the end of a run that goes on wakes the session once`)
  [@test] crates/bd-host/tests/cli.rs (`wait_waits_for_a_run_past_its_max_and_the_next_one_ends_it`)

#### Scenario: The wait ends before the run
- **WHEN** the wait ends with `still_running`, or without the host (`unreachable`, `link`, `timed_out`, `ssh_failed`, `interrupted`)
- **THEN** the extension asks again after 10 s, and after each failure in twice the time, 10 min at most
- **AND** any other refusal, or a wait without a report, is told as the end
  [@test] scripts/pi-extension.test.mjs (`a wait whose run goes on asks again, and another refusal is an end`, `a wait without a report says so instead of asking for ever`)

#### Scenario: A session that is opened again
- **WHEN** a session with runs it waits for is reloaded, or closed and resumed
- **THEN** it waits for them again, and tells an end that came meanwhile
  [@test] scripts/pi-extension.test.mjs (`a session opened again goes on waiting`)

#### Scenario: A session without a UI
- **WHEN** a subagent or `pi -p` leaves a run going
- **THEN** the extension adds nothing to the result and starts no wait
  [@test] scripts/pi-extension.test.mjs (`a session without a person changes nothing`)

#### Scenario: A hidden line, and off
- **WHEN** the agent calls the tool `brd_host_wake` with a host and a run, or the user runs `/host-wake off`
- **THEN** the session waits for that run, or leaves every wait while the runs go on
  [@test] scripts/pi-extension.test.mjs (`the tool waits for a run whose line the call hid, and off leaves every wait`)
