## MODIFIED Requirements

### Requirement: Host slots: A give-back stops the processes of the run

A give-back MUST stop the processes in the slot that started after the lend and those that its run detached and that work
there (SIGTERM, up to 10 s, then SIGKILL, each only while its pid has its start), and leave its Bazel servers and older
processes. Then it MUST discard the changes (`reset --hard`, `clean -fd`, only when `status` shows any; ignored files
stay as the warm cache). Without a process scan (Windows) it goes on with `processes_checked: false`.

#### Scenario: A process of the run and an older one
- **WHEN** a process of the run and a process older than the lend are in the slot
- **THEN** the give-back stops the process of the run and leaves the older one
  [@test] crates/bd-lease/src/host_slots_test.rs (`the_give_back_stops_the_processes_of_the_run_and_quarantines_the_slot_for_an_older_one`)

#### Scenario: A process that the run detached to another directory
- **WHEN** a process whose environment names the run (`BD_HOST_RUN`) works in `/` and names the slot or a path in it in
  an argument (`--project <slot>`)
- **THEN** the give-back stops it before the slot is cleaned, and one that outlives SIGKILL quarantines the slot
- **AND** a process of the run that works elsewhere and names no path of the slot goes on, and so does a process that
  names the slot without the variable
  [@test] crates/host-agent/tests/serve/detached.rs (`the_give_back_ends_a_detached_process_that_works_in_the_slot`)
  [@test] crates/sync-utils/src/process_scan_test.rs (`an_argument_names_a_directory_and_the_paths_below_it`)
