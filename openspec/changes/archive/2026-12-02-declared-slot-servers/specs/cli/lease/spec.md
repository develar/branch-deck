## ADDED Requirements

### Requirement: Return: The repository declares the daemons of a slot

A repository MAY declare the daemons that a tool of it starts in a slot in the `[slot]` table of `.branchdeck.toml` in
its main worktree: `servers`, each serving only the slot it works in, and `ignore`, each keeping no slot busy (a daemon
of the user that only kept the working directory of the command that started it, or one that exits by itself). A rule
MUST be `{ program = "<file name>", args = ["<first>", …] }`: a process matches when the file name of its `argv[0]` (its
command name when its argv can't be read) is `program` and `args` is a prefix of its other arguments; there MUST be no
pattern of the command line. A process with a controlling terminal or with an unknown start MUST match no rule. The
table MUST be read from the main worktree of the repository of the pool only, never from a slot, whose file the last
lease may have changed; a bare repository declares nothing. A table that does not parse (an unknown key, a rule that
is no table, a `program` with a directory) MUST declare nothing, and the return MUST name why in `config_warning`;
another table of the file stays unread, and the `[lease]` rules stay in force.

#### Scenario: A rule matches the program and its first arguments
- **GIVEN** `servers = [{ program = "language-daemon", args = ["guardian"] }]`
- **WHEN** a process runs `/opt/tools/bin/language-daemon guardian -- …`, another runs `language-daemon embedded`, and
  a third is `rg '/language-daemon guardian ' .`
- **THEN** only the first is a server of the slot
  [@test] crates/lease-pool/src/slot_config_test.rs (`a_rule_matches_the_file_name_of_the_program_and_the_first_arguments_never_a_text_of_the_line`)

#### Scenario: A shell of the user
- **WHEN** a process that a rule names has a controlling terminal, or its start is unknown
- **THEN** no rule declares it
  [@test] crates/lease-pool/src/slot_config_test.rs (`a_process_with_a_terminal_or_without_a_known_start_is_never_declared`)

#### Scenario: Where the table is read
- **WHEN** `.branchdeck.toml` of the main worktree has `[slot]` beside `[lease]`, or a `[slot]` that does not parse
- **THEN** the first declares its rules and the `[lease]` rules stay in force; the second declares nothing, with the
  reason as the warning
  [@test] crates/lease-pool/src/slot_config_test.rs (`the_slot_table_declares_servers_and_ignored_processes_beside_the_lease_rules`, `an_unknown_key_or_a_program_with_a_directory_is_an_error`, `the_table_is_read_from_the_main_worktree_of_the_pool_and_one_that_does_not_parse_declares_nothing`)

### Requirement: Return: A return stops the servers the repository declares

The return, the get of a free slot, the takeover, the reclaim and the trim MUST treat a process of the slot that
`[slot] servers` declares as they treat a Bazel server of it: it keeps the slot not busy, and once nothing else refuses
it is asked to exit with SIGTERM, only while its pid has the start time of the scan, and waited for up to 30 s, then
named in `stopped_servers` with its `rule` and `argv`. Only a declared server whose parent is no declared server of the
slot MUST be signalled (the guardian, not the router it ends with it); the wait MUST cover every declared server. A
process below a declared server that no rule declares (a build it runs) MUST keep the slot busy, and nothing is
signalled. A declared server that does not exit MUST keep the slot busy, named `kind: slot_server` with its `rule`. A
process that `[slot] ignore` declares MUST keep no slot busy and MUST never be signalled; a listing of the processes
(`brd lease status --processes`, a refusal) names it `kind: ignored`. Without a process scan (Windows) no declared
process is found.

#### Scenario: A guardian with its router and an ignored host
- **WHEN** a declared guardian with a declared router below it and an ignored host work in the slot, and nothing else
  refuses the return
- **THEN** the return signals the guardian, which ends the router, names both in `stopped_servers` with their rules,
  leaves the host running, and frees the slot
  [@test] crates/bd-lease/src/lease_test.rs (`a_return_stops_the_declared_servers_of_the_slot_and_leaves_an_ignored_daemon`)

#### Scenario: The work of a declared server
- **WHEN** a process that no rule declares runs below a declared server in the slot
- **THEN** the return refuses as `slot_busy`, the server `kind: slot_server`, and no process is signalled
  [@test] crates/bd-lease/src/lease_test.rs (`the_work_of_a_declared_server_keeps_the_slot_busy_and_nothing_is_signalled`)

#### Scenario: A declared server that does not exit
- **WHEN** a declared server ignores SIGTERM
- **THEN** the return refuses as `slot_busy` after the wait, each server `kind: slot_server`, the message saying it did
  not exit on SIGTERM
  [@test] crates/bd-lease/src/lease_test.rs (`a_declared_server_that_does_not_exit_or_comes_back_keeps_the_slot_busy`)

#### Scenario: A free slot
- **WHEN** a get reuses a free slot, or a trim deletes one, with a declared server and an ignored daemon in it
- **THEN** it stops the server and leases or deletes the slot; the daemon gets no signal
  [@test] crates/bd-lease/src/lease_test.rs (`a_get_stops_the_declared_server_of_a_free_slot_and_leases_it`)
  [@test] crates/bd-lease/src/trim_test.rs (`a_free_slot_with_only_declared_daemons_in_it_goes`)

### Requirement: Return: A return scans the slot again after it stopped servers

A return that stopped a server of the slot MUST scan the processes once more before it acts on the slot, and refuse as
`slot_busy` with any process there but an ignored one: a supervisor may start a server again as it ends, and the reset
of the slot would run under it.

#### Scenario: A server that comes back
- **WHEN** a declared server ends on SIGTERM and another one starts in the slot as it ends
- **THEN** the return refuses as `slot_busy`, naming the new one `kind: slot_server`, and the lease stays `ready`
  [@test] crates/bd-lease/src/lease_test.rs (`a_declared_server_that_does_not_exit_or_comes_back_keeps_the_slot_busy`)

## MODIFIED Requirements

### Requirement: Return: A return signals no other process

The return MUST NOT signal any other process than the servers of the slot (its Bazel servers, and the servers that
`[slot] servers` declares, only those whose parent is no declared server): any other process in the slot refuses as
`slot_busy` before a server is signalled, and the message says that the return stops the servers itself. Only
`--stop-own` MUST end a process, and only a command of the holder. A server that does not exit MUST keep the slot busy
(`slot_busy`, the message saying it did not exit on SIGTERM, on `bazel shutdown` on Windows). When a process that is no
command of the holder, no server and not ignored keeps the slot busy, the message MUST say that a daemon that serves
only the slot is declared in `[slot]` of `.branchdeck.toml` in the main worktree, to ask the user, and never to kill it.

#### Scenario: Another process and a server that does not exit
- **WHEN** another process is in the slot, or a server does not exit within 30 s
- **THEN** the return refuses as `slot_busy`, and no other process is signalled
  [@test] crates/bd-lease/src/lease_test.rs (`a_return_signals_no_other_process_and_a_server_that_does_not_exit_keeps_the_slot_busy`)

### Requirement: Return: A slot busy only with commands of the holder names the return that ends them

A `slot_busy` of a return whose processes are commands of the holder (`kind: holder`) beside only servers of the slot
and ignored processes MUST name `brd lease return --workspace <slot> --stop-own` as the first of `next_steps`; with a
process of another session it MUST name none.

#### Scenario: Only commands of the holder
- **WHEN** a background command of the holder is the only process in the slot, and the return runs without `--stop-own`
- **THEN** `next_steps` starts with the return with `--stop-own`
  [@test] crates/bd-lease/src/lease_test.rs (`a_background_command_of_the_holder_is_named_holder_and_keeps_the_slot_without_stop_own`)

#### Scenario: A process of another session
- **WHEN** a process of another session is in the slot beside them
- **THEN** `next_steps` is empty
  [@test] crates/bd-lease/src/lease_test.rs (`stop_own_never_ends_a_process_of_another_session`)

### Requirement: Return: Without a process scan the servers are found by their output base

Where no process scan runs (Windows), the return, the get of a free slot, the takeover and the reclaim MUST find the
Bazel servers of the slot by their output base; other processes MUST stay unchecked (`processes_checked: false`), and
no server that `[slot] servers` declares is found.

#### Scenario: A server told by its output base
- **GIVEN** a workspace that is the slot or a directory right in it with `MODULE.bazel`, `WORKSPACE.bazel` or
  `WORKSPACE`
- **WHEN** its `bazel-out` link (`<ws>/bazel-out`, or `<ws>/out/bazel-out` with `--symlink_prefix=out/bazel-`; a
  junction or a symlink, never a directory) names `<output base>/execroot/<name>/bazel-out`
- **AND** the pid in `<output base>/server/server.pid.txt` runs and started before the file was written
- **THEN** that pid is a server of the slot
  [@test] crates/lease-pool/src/bazel_servers_test.rs (`a_server_is_told_by_the_pid_file_of_the_output_base_its_bazel_out_link_leads_to`)

#### Scenario: No running pid or no link
- **WHEN** the pid is gone, or the system gave it to a later process, or the link of a workspace is missing or named
  otherwise
- **THEN** there is no server, and a server of that workspace keeps running
  [@test] crates/lease-pool/src/bazel_servers_test.rs (`no_server_is_told_without_a_running_pid_of_the_pid_file`)
