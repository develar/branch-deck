## ADDED Requirements

### Requirement: setup: On Linux the agent setup writes and starts a systemd user unit

On a Linux that booted with systemd, `brd-host setup --agent` MUST turn on the linger of the user, write the user unit
`~/.config/systemd/user/brd-host.service`, and reload, enable and restart it through `systemctl --user`. Its line MUST
name `systemd`, and `restarted` for a unit that was active, else `bootstrapped`. A linger that does not turn on MUST
NOT stop the setup, and its line MUST get a warning. A failed `systemctl` MUST refuse with `launchd_failed`.

#### Scenario: The setup of an agent under systemd
- **WHEN** `brd-host setup --agent` runs on a Linux with systemd
- **THEN** `loginctl enable-linger` runs when `loginctl show-user` does not say `yes`, so the agent runs after the last
  logout
- **AND** the unit is written, and `systemctl --user` runs `daemon-reload`, `enable` and `restart` of it, with
  `XDG_RUNTIME_DIR=/run/user/<uid>` when the session has none
- **AND** the line names `bootstrapped` and `systemd`, and a setup again of an active unit answers `restarted`
  [@test] crates/host-agent/src/setup_test.rs (`the_agent_setup_under_systemd_turns_the_linger_on_writes_the_unit_and_starts_it`)

#### Scenario: The unit of the agent
- **WHEN** the agent setup writes the unit
- **THEN** its `ExecStart` is `~/.local/bin/brd-host serve --port <port>`, then `--bind <address>` for a bind address,
  with the `PATH` of the agent
- **AND** `Restart=always` starts it again 1 s after each exit with no limit of the restarts, `KillMode=process` keeps
  the runs of a restart, and the output goes to the end of `~/.local/state/brd-host/brd-host.log`
- **AND** an upgrade reads the binary, the port and the bind back, so the new binary finds the unit of its setup the
  same
  [@test] crates/host-agent/src/service_test.rs (`the_unit_runs_serve_on_the_port_again_after_each_exit_and_keeps_the_runs_of_a_restart`, `the_unit_quotes_a_path_with_a_space_and_escapes_the_specifiers_and_the_variables`, `a_unit_of_another_shape_has_no_values_and_a_file_names_its_manager`)

#### Scenario: A linger that does not turn on, and a failed systemctl
- **WHEN** `loginctl enable-linger` fails
- **THEN** the setup goes on, and its line has a warning with `sudo loginctl enable-linger <user>`, which `brd-host
  setup` says on stderr
- **AND** a `systemctl` call that fails refuses with `launchd_failed`
  [@test] crates/host-agent/src/setup_test.rs (`a_linger_that_does_not_turn_on_is_a_warning_and_a_failed_systemctl_refuses`)

#### Scenario: A local setup on Linux
- **WHEN** `brd-host setup --local` runs on a Linux with systemd
- **THEN** the unit runs the copy of the local host with `--bind 127.0.0.1`
  [@test] crates/bd-host/tests/cli.rs (`setup_local_makes_this_machine_its_own_host_on_the_loopback_and_a_run_goes_there`)

### Requirement: upgrade: A host without launchd or systemd refuses the upgrade

An `upgrade` of a host that is neither macOS nor an agent with the feature `systemd` MUST refuse with `agent_failed`
before any binary goes. An agent on a host without a service manager MUST refuse an upgrade request with
`upgrade_failed`.

#### Scenario: An upgrade of a Linux host without systemd
- **WHEN** `brd-host upgrade <alias>` runs against an agent on Linux without the feature `systemd`
- **THEN** it refuses with `agent_failed`, and no request goes
  [@test] crates/host-client/src/upgrade_test.rs (`a_linux_host_without_systemd_is_refused_and_one_without_the_package_takes_a_linux_binary`)

#### Scenario: An agent without a service manager
- **WHEN** an agent that no service manager runs gets an upgrade request
- **THEN** it refuses with `upgrade_failed`
  [@test] crates/host-agent/src/upgrade_test.rs (`the_binary_of_the_launch_agent_is_the_program_of_its_plist`)

## MODIFIED Requirements

### Requirement: The files: Each end keeps its files at the paths of the table

brd-host MUST keep the files of the client, of the agent and of a checkout at the paths of the table below, each with
the content that the table names. In a lease of the pool, whose `notes.local` links to the notes of the lease, the log
and the patch of a run MUST go to `notes.local/brd-host/` instead, in the pool directory, which the summary names.

#### Scenario: The files of each end
- **WHEN** brd-host writes a file of its own
- **THEN** the file is at its path of the table, with its content

| End | File | Content |
|---|---|---|
| Client | `~/.config/brd-host/identity.crt`, `identity.key` | The certificate and the key of the client, made at the first call, mode 0600 |
| Client | `~/.config/brd-host/hosts/<alias>.json` | `{"alias", "fingerprint", "port", "hostname", "addresses", "repo"}` |
| Client | `~/.config/brd-host/sets/<name>.json` | A set of hosts (`brd-host set`): `{"name", "members": [{"alias", "idle_only"}]}`, `idle_only` left out when false |
| Client | `~/.config/brd-host/bases/<alias>/<affinity>` | The commit of the base of this affinity on that host after the last base sync |
| Client | `~/.config/brd-host/runs/<run>.json` | Where a run went: `{"alias", "checkout"}`, the host that took it and the root of the checkout that started it, written before its start and kept 7 days |
| Agent | `~/.config/brd-host/agent/identity.crt`, `identity.key` | The certificate and the key of the agent |
| Agent | `~/.config/brd-host/agent/clients` | The allow list: one `<64 hex> <name>` line per client |
| Agent | `~/.cache/brd-host/runs/<run>/` | `spec.json`, `events.log`, `exit.json` (the end, its phases, `lost` and `cancelled`), `supervisor.log`, `outputs/`, `changes.patch`, `artifacts/` (the files of the artifact set of the run, from its phase `artifacts` to its end), `queue.json` (the place and the wait of a heavy run in the queue of the heavy turn), `slot.json` (the slot of the run and how its lend chose it), `pack.json` and `fetched.json` (the bytes of its packs and of its fetches), `admitted` (a run of `admit_now` that its supervisor admitted) |
| Agent | `~/.cache/brd-host/objects/` | The object store of the artifact sets: `<sha256>`, one file of the mode 0400 per content, its time of change its last use; `.staging/` with the objects that arrive |
| Agent | `~/.cache/brd-host/history/` | `<YYYY-MM>.jsonl`, one line per ended run in the month of its end by UTC, and `bases-<YYYY-MM>.jsonl`, one line per pack of a base, each kept 90 days |
| Agent | `~/.cache/brd-host/` | `repos`, `login-env.json`, `listening.json`, `upgrade.json`, `upgrade.lock`, `slots/<lease id>.prepared`, `heavy/turn.json` and `heavy/turn.lock` (the heavy turn of the host, in a directory of its own), `heavy/cores.json` and `heavy/cores.lock` (the measures of the commands), `heavy/host.json` (the busy cores of the host every 2 s, with the most of the last 30 s), `heavy/exclusive.json` (the exclusive run that holds the turn), `heavy/drain.json` (the exclusive run that drains the host, since when), `heavy/heavy.json` (the heavy turn of the build before, which this build only reads), `runs/<run>/cores.json` (the cores of the command of a run), `ram-tmp/<run>/` (the `TMPDIR` of a run on the RAM disk of `branchdeck.hostRamDisk`, the mount point of the disk), `ram-tmp.lock` (the flock of its make) and `ram-tmp.device` (its device, for a detach) |
| Agent | `~/.local/bin/brd-host`, on a local host `~/.local/share/brd-host/agent/brd-host` | The binary that the LaunchAgent or the systemd unit runs, and `<binary>.previous` after an upgrade |
| Agent | `~/Library/LaunchAgents/com.jetbrains.brd-host.plist`, `~/Library/Logs/brd-host.log` | The LaunchAgent and its log, on macOS |
| Agent | `~/.config/systemd/user/brd-host.service`, `~/.local/state/brd-host/brd-host.log` | The user unit of systemd and its log, on Linux |
| Checkout | `<git dir>/branch-deck/host/runs/<run>.json`, `<run>.patch` | The run record and the patch of `--apply`; in a lease the patch is `notes.local/brd-host/<run>.patch` |
| Checkout | `<git dir>/branch-deck/host/runs/<run>.host` | The alias of the host that the run went to, one line, beside the record, which refuses a field that it does not know |
| Checkout | `<git dir>/branch-deck/host/runs/<run>.log`, `<run>.end.json`, `<run>.lock` | The output of the run from its first byte, which its end writes; how the run ended here (`{"exit", "command_exit", "refusal", "phases", "fetched", "applied_files", "forgotten"}`); the lock that one process of the checkout holds while it finishes the run |

#### Scenario: The log of a run in a lease
- **WHEN** a wait finishes a run in a lease whose `notes.local` links to the notes of the lease
- **THEN** the log is `notes.local/brd-host/<run>.log`, by that path in the summary, and the end stays in the git
  directory
  [@test] crates/host-client/src/wait_test.rs (`a_wait_in_a_lease_puts_the_log_into_the_notes_of_the_lease`)

### Requirement: setup: The agent setup writes the identity, the allow list and the LaunchAgent

`brd-host setup --agent` MUST make the identity of the agent when it has none, add the client to the allow list, and
on macOS write the LaunchAgent `com.jetbrains.brd-host` (`KeepAlive`, `AbandonProcessGroup`, `~/.local/bin/brd-host
serve --port <port>`, then `--bind <address>` for a bind address), and bootstrap or restart it. It MUST print one JSON
line `{"fingerprint", "port", "launchd", "service", "warning"}`.

#### Scenario: The setup of the agent
- **WHEN** `brd-host setup --agent --client <fingerprint> --name <name>` runs on the host
- **THEN** the agent has its identity, the allow list names the client, and the LaunchAgent `com.jetbrains.brd-host`
  is written and bootstrapped or restarted
- **AND** it prints one JSON line of the fingerprint, the port, what the manager did (`launchd`: `bootstrapped`,
  `restarted` or `none`, under that key for the clients of earlier builds), the manager (`service`: `launchd`,
  `systemd` or `none`), and `warning` only when it has one
  [@test] crates/host-agent/src/setup_test.rs (`the_agent_setup_writes_the_identity_the_allow_list_and_the_launch_agent`, `a_setup_line_has_the_json_shape_of_the_spec`)

#### Scenario: The setup of an agent with a bind address
- **WHEN** the agent setup has a bind address, as the one of `setup --local` has the loopback address
- **THEN** the LaunchAgent runs `serve --port <port> --bind <address>`
- **AND** an upgrade reads the bind back, so the new binary finds the LaunchAgent of its setup the same
  [@test] crates/host-agent/src/service_test.rs (`the_plist_of_a_bind_runs_serve_on_that_address_only`)

#### Scenario: A host without a service manager
- **WHEN** the agent setup runs on a host without launchd or systemd
- **THEN** it makes the identity and the allow list, starts no agent, and prints `"launchd": "none"` and
  `"service": "none"`
  [@test] crates/host-agent/src/setup_test.rs (`the_agent_setup_writes_the_identity_the_allow_list_and_the_launch_agent`)

### Requirement: upgrade: upgrade sends this executable over the link

`upgrade` MUST send its own executable, or `--binary`, over the link to an agent with the feature `upgrade` on macOS,
or on Linux with the feature `systemd`. It MUST refuse a binary of another platform than the hello names before it
sends it (the Mach-O or ELF header; a universal Mach-O binary is of macOS only), and send nothing when the agent runs
that build already, unless `--force`.

#### Scenario: An upgrade of an agent of another build
- **WHEN** `brd-host upgrade <alias>` runs against an agent with the feature `upgrade` and another build, on macOS or
  on Linux with the feature `systemd`
- **THEN** it sends its own executable, or `--binary`, over the link
  [@test] crates/host-client/src/upgrade_test.rs (`upgrade_sends_this_executable_once_and_refuses_another_platform`, `a_linux_host_without_systemd_is_refused_and_one_without_the_package_takes_a_linux_binary`)

#### Scenario: A binary of another platform
- **WHEN** the Mach-O or ELF header of the binary names another platform than the hello
- **THEN** `upgrade` refuses before it sends it
  [@test] crates/host-client/src/upgrade_test.rs (`upgrade_sends_this_executable_once_and_refuses_another_platform`)

#### Scenario: An agent that runs that build already
- **WHEN** the agent runs that build already
- **THEN** `upgrade` sends nothing, unless `--force`
  [@test] crates/host-client/src/upgrade_test.rs (`upgrade_sends_this_executable_once_and_refuses_another_platform`)

### Requirement: upgrade: The agent checks the binary before the swap

The agent MUST check the size and the SHA-256 of the binary (`bad_binary`), run `<staged> version --json` within 10 s
and refuse another schema or a binary without the feature `upgrade` (`bad_binary`), refuse a lower version without
`force` (`downgrade`), and refuse another LaunchAgent or systemd unit than the one on the host (`plist_changed`).

#### Scenario: A binary that fails a check
- **WHEN** the binary of an upgrade has another size or SHA-256, or its `version --json` does not answer within 10 s
  as an agent of this schema with `upgrade`
- **THEN** the agent refuses with `bad_binary`
  [@test] crates/host-agent/src/upgrade_test.rs (`the_agent_checks_the_binary_keeps_the_previous_one_and_swaps_by_rename`)

#### Scenario: A lower version or another LaunchAgent
- **WHEN** the binary has a lower version and the request has no `force`, or it would write another LaunchAgent or
  systemd unit
- **THEN** the agent refuses with `downgrade`, or with `plist_changed`
- **AND** the new binary reads the definition with `check --plist <file>`, a plist or a unit (`.service`), as the flag
  keeps its name for the binaries of earlier builds
  [@test] crates/host-agent/src/upgrade_test.rs (`the_agent_checks_the_binary_keeps_the_previous_one_and_swaps_by_rename`, `a_build_finds_the_systemd_unit_of_its_setup_the_same`, `an_upgrade_under_systemd_checks_the_unit_and_its_watchdog_restarts_the_unit`)

### Requirement: upgrade: The agent keeps the previous binary and swaps by a rename

After the checks the agent MUST keep the binary as `~/.local/bin/brd-host.previous`, put the new one at
`~/.local/bin/brd-host` by a rename, answer, wait up to 20 s for its other requests, and exit. launchd (`KeepAlive`) or
systemd (`Restart=always`) starts the new binary.

#### Scenario: A binary that passes the checks
- **WHEN** the binary passes the checks
- **THEN** the agent keeps the binary as `~/.local/bin/brd-host.previous` and puts the new one at
  `~/.local/bin/brd-host` by a rename
- **AND** it answers, waits up to 20 s for its other requests, and exits, and launchd or systemd starts the new binary
  [@test] crates/host-agent/src/upgrade_test.rs (`the_agent_checks_the_binary_keeps_the_previous_one_and_swaps_by_rename`)
  [@test] crates/host-agent/tests/serve/upgrade.rs (`an_upgrade_swaps_the_binary_and_ends_serve_and_a_run_and_the_watchdog_see_the_next_serve`)

#### Scenario: An upload of an object at an upgrade
- **WHEN** a `PutObject` goes on as the upgrade answers
- **THEN** the agent waits for it within the 20 s, the object goes into the store, and the agent exits after it
  [@test] crates/host-agent/tests/serve/upgrade.rs (`an_upgrade_waits_for_the_upload_of_an_object_that_goes_on`)

### Requirement: upgrade: A watchdog brings back the previous binary

A watchdog MUST wait for the new binary to listen, for the drain plus 60 s. Else it MUST rename the previous binary
back, restart the LaunchAgent (`launchctl kickstart -k`) or the systemd unit (`systemctl --user restart
brd-host.service`), and write `~/.cache/brd-host/upgrade.json` with the outcome.

#### Scenario: A new binary that does not listen
- **WHEN** the new binary does not listen within the drain plus 60 s
- **THEN** the watchdog renames the previous binary back and restarts the LaunchAgent or the systemd unit
- **AND** it writes `~/.cache/brd-host/upgrade.json` with the outcome
  [@test] crates/host-agent/src/upgrade_test.rs (`the_watchdog_brings_back_the_previous_binary_when_the_new_one_does_not_listen`, `an_upgrade_under_systemd_checks_the_unit_and_its_watchdog_restarts_the_unit`)

#### Scenario: A new binary that listens
- **WHEN** the new binary listens in time
- **THEN** the watchdog sees the next `serve`
  [@test] crates/host-agent/tests/serve/upgrade.rs (`an_upgrade_swaps_the_binary_and_ends_serve_and_a_run_and_the_watchdog_see_the_next_serve`)

### Requirement: Refusal codes: Each code has one name and one exit

Each code MUST be one variant of the refusal type of `host-link`, with its name and exit in one table that
`brd-host schema` prints, so a code cannot have two exits.

#### Scenario: The table of the codes
- **WHEN** brd-host refuses with a code
- **THEN** the code has the exit and the words of its row of the table
  [@test] crates/host-link/src/refusal_test.rs (`every_refusal_code_has_one_name_and_one_exit`)

| Code | Exit | When |
|---|---|---|
| `usage` | 2 | An alias that is not `[0-9A-Za-z._-]+`, a run without a command, a working directory in no git checkout, a descriptor of `--report-fd` that is not open, a fetch without a record and without `--fetch`. A command line that clap refuses exits 2 too. |
| `interrupted` | 130 | Ctrl+C before the start, or a second Ctrl+C during the follow. |
| `config` | 75 | No home directory, or an identity, a record or a file of brd-host that cannot be read or written. |
| `no_host` | 75 | No host file and no set of hosts for the name. The message names `brd-host setup <alias>` and `brd-host set <name> <alias>…`. |
| `bad_host_file` | 75 | A host file that is not JSON of its shape, or that names another alias. |
| `unreachable` | 75 | No address answers. The message names each address and the lookup, and Local Network privacy when the relay cannot pass it. |
| `untrusted` | 75 | The agent shows another certificate than the pin, or it refuses the certificate of the client. |
| `schema` | 75 | The agent speaks another schema of host-link. |
| `predates` | 75 | A run with `--artifacts` to an agent without the feature `artifacts`: nothing was sent. `brd-host upgrade <alias>` sends this build; a caller may build and run on the host as before. |
| `platform` | 75 | A run with `--artifacts` to a host of another system or processor than the client: its files would not run there. Nothing was sent. |
| `timed_out` | 75, 255 after the start | No reply within the deadline of the request; for a follow, 10 min over all reconnects. |
| `link` | 75, 255 after the start | The connection closed, or a reply came that the protocol does not allow there. |
| `local_changes` | 75 | `--head` with tracked or untracked changes. |
| `tree_changed` | 75 | `run --expect-commit`: the snapshot of the checkout is another commit than the one named, so the artifacts were built of another tree. Nothing was sent; build again. |
| `behind` | 75 | The host has none of the candidate commits. |
| `git_failed` | 75 | A git call of the client failed: the snapshot, the candidates or the pack. The message has the words of git. |
| `bad_request` | 75, 255 after the start | A request that the agent does not accept, such as a fetch of a run that goes on. |
| `bad_run_id` | 75 | A run id that cannot name a directory. |
| `run_exists` | 75 | A start with the id of a kept run. |
| `unknown_run` | 255 | No kept run has the id. After a start: the run is gone, and whether its command ran is unknown. |
| `repo_missing` | 75 | The repository path is no git repository on the host. |
| `pack_failed` | 75 | The agent cannot land the pack: no pack, or git refused it. |
| `pack_missing` | 75 | The pack of the commit did not come within 30 min, or sent no chunk for 2 min. |
| `artifacts_missing` | 75 | The objects of the artifact set of the run did not reach the store of the host within 30 min, or no new one came for 2 min: nothing ran. |
| `slot_timeout` | 75 | The run got no host slot within an hour. |
| `no_slots` | 75 | The host keeps no slot for the runs of the repository: `branchdeck.hostSlots` of its git config is 0, or the last `brd-host slots --local --shrink` kept 0, so a run would wait for a slot forever. The message names each and how to raise it. |
| `heavy_timeout` | 75 | The heavy run got no heavy turn of the host within 2 hours, on an agent before `abandoned`: other heavy runs held it. Run it there again later, or through a set of hosts whose other members can take it; never as a plain command where the client runs. |
| `abandoned` | 75 | No client followed, watched or asked for this heavy run for 2 hours while it waited for the heavy turn: nothing ran. Its client is gone; run it again only if it is still wanted, never as a plain command where the client runs. |
| `superseded` | 75 | A later heavy run of the same checkout and command, or of another commit with the same measures, came while this one waited for the heavy turn: nothing ran. Never run it again, here or there: the message names the later run and its `brd-host follow`. |
| `withdrawn` | 75 | The checkout of this heavy run withdrew it while it waited for the heavy turn (`brd-host withdraw`): nothing ran. Never run it again, here or there: the message names who withdrew it and why. |
| `not_withdrawable` | 255 | A withdraw of a run that does not wait in the heavy queue: it holds the turn, its command ran or runs, it ended, it is not heavy, or another checkout started it. Nothing changed, and the run goes on; the message says which. |
| `light_timeout` | 255 | The command of a run that is not heavy ran for 2 hours, the most such a run holds a slot of the host: the agent interrupted it and gave the slot back. A longer command is a heavy run (`--heavy`, or a pattern of `heavy` in `[host]`), which takes the heavy turn and has no such limit. |
| `busy` | 75 | A member of a set that takes runs only at once (`idle_only`) had no room for the run now: nothing ran, and the client goes to the next member. |
| `long_queue` | 75 | `run --max-queue`: the estimate of the host, of every member of a set, says that the run would start later than the bound, 10 min counted for each run ahead of an unknown length: nothing was started. Run it again later or through a set of hosts; a heavy one never as a plain command where the client runs. |
| `still_running` | 124 | The run goes on past `--max` of `wait` or `run --max`, or another brd-host of the checkout finishes it; nothing was cancelled. The next `brd-host wait <alias> <run>` waits again. |
| `lease_failed` | 75 | The lend failed. The message has the error of the pool. |
| `old_git` | 75 | The git of the host is below the floor of Branch Deck, and Homebrew cannot upgrade it. The message is the hint of Branch Deck. |
| `checkout_failed` | 75 | The commit cannot be checked out in the slot. |
| `bad_config` | 75 | `[host]` of `.branchdeck.toml` of the commit does not parse, has an unknown key or a value of the wrong shape. |
| `prepare_failed` | 75 | A prepare step exited with another code than 0. |
| `spawn_failed` | 75 | The command cannot start. |
| `agent_error` | 75, 255 after the command started | The agent cannot read or write its own files, or a supervisor got lost. |
| `fetch_failed` | 255 | The fetch did not copy every file. The run stays on the host for `brd-host fetch` and `brd-host forget`. |
| `apply_failed` | 255 | The changes do not apply to the working tree, or they did not come because the fetch failed. |
| `bad_binary` | 255 | The binary of an upgrade has another size or SHA-256, or `version --json` does not answer as an agent of this schema with `upgrade`. |
| `downgrade` | 255 | The binary of an upgrade has a lower version, and the request has no `force`. |
| `plist_changed` | 255 | The new binary would write another LaunchAgent or systemd unit than the one on the host: `brd-host setup` installs it. |
| `upgrade_failed` | 255 | The agent cannot stage, keep or swap its binary, or start the watchdog, another upgrade runs, the host has no service manager, or the package of the host has no brd-host. |
| `rolled_back` | 255 | The new agent did not listen in time, and the previous binary answers. |
| `agent_failed` | 255 | The binary for a host cannot be read or is of another platform, the host has neither launchd nor systemd for `upgrade`, a host of another platform has no package for `setup`, or `setup --agent` on the host failed. |
| `ssh_failed` | 255 | An ssh call of `setup <alias>` failed or ran past its deadline. |
| `launchd_failed` | 255 | A `launchctl` or `systemctl` call of `setup` failed, or the agent that it started does not listen. |
| `skill_edited` | 255 | `skill install` found a copy with local edits, without `--force`. |

#### Scenario: The exit after the start
- **WHEN** a code whose row has two exits refuses
- **THEN** its exit is the one of how far the run came
  [@test] crates/host-link/src/refusal_test.rs (`the_exit_of_a_code_follows_how_far_the_run_came`)

## REMOVED Requirements

### Requirement: upgrade: A host that is not macOS refuses the upgrade

**Reason**: A Linux host with systemd upgrades as a macOS host does.

**Migration**: "upgrade: A host without launchd or systemd refuses the upgrade" refuses a host without a service
manager.
