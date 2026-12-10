## ADDED Requirements

### Requirement: The link: A host of via ssh reaches its agent through ssh -W

For a host file of `"via": "ssh"`, each connection MUST go once through `ssh <the options of setup> -W 127.0.0.1:<port>
<alias>`, whose stdin and stdout carry TLS end to end, within 20 s. It MUST try no cached address and no lookup, and
MUST leave the host file as it is. A failure that is not `untrusted` MUST be `unreachable` and name what ssh said.

#### Scenario: A connection of a host of via ssh
- **WHEN** the client connects to a host of `"via": "ssh"`
- **THEN** it starts ssh with the options of every ssh call of setup, then `-W 127.0.0.1:<port> <alias>`
- **AND** the handshake and the hello go over the stdin and stdout of ssh, and the hello names `127.0.0.1:<port>`
- **AND** no cached address or address of the host name is tried, and the host file stays as it is
  [@test] crates/host-client/src/host_test.rs (`a_host_of_via_ssh_reaches_its_agent_through_ssh_w`, `a_host_of_via_ssh_tries_no_address_and_keeps_its_host_file`)

#### Scenario: ssh that fails
- **WHEN** ssh cannot log in, or cannot forward to the port, and ends before the handshake
- **THEN** the connection is `unreachable`, and the message names the ssh command and the lines that ssh wrote on its
  stderr
  [@test] crates/host-client/src/host_test.rs (`ssh_that_fails_is_unreachable_and_the_refusal_says_what_ssh_said`)
  [@test] crates/host-link/src/relay_test.rs (`a_missing_ssh_is_an_error_that_names_it`)

### Requirement: The files: A host file without via is a host over TCP

A host file without `via` MUST read as `"via": "tcp"`, and the client MUST write a host file of `tcp` without the field,
so the file of a host over TCP keeps its shape for every build. An unknown `via` MUST be `bad_host_file`.

#### Scenario: A host file of a build before via
- **WHEN** the client reads a host file without `via`
- **THEN** it reaches the host over TCP, and a later write of the file has no `via`
- **AND** a host file of `"via": "ssh"` reads back as it was written
  [@test] crates/host-client/src/config_test.rs (`a_host_file_without_via_reads_as_tcp_and_only_ssh_is_written`)

### Requirement: setup: --via names how the link reaches the agent

`brd-host setup <alias> --via ssh` MUST write `"via": "ssh"` into the host file, and `--via tcp` MUST write a host over
TCP. A setup without `--via` MUST keep the `via` of the host file there is, else `tcp`. The hello of the setup MUST go
the way of the host file that it wrote.

#### Scenario: A setup with --via ssh, and a later one without --via
- **WHEN** the user runs `brd-host setup studio --via ssh`, then `brd-host setup studio`
- **THEN** both write `"via": "ssh"`, and the hello of each setup goes through ssh
- **AND** `brd-host setup studio --via tcp` writes a host over TCP
  [@test] crates/host-client/src/setup_test.rs (`setup_with_via_ssh_writes_the_way_and_a_later_setup_without_via_keeps_it`)

## MODIFIED Requirements

### Requirement: The link: The ends talk over TLS 1.3 with self-signed certificates

The client and the agent MUST talk with TLS 1.3 only, over TCP or, for a host of `"via": "ssh"`, through ssh, on the
rustls provider that the app links (`aws-lc-rs`). Each end has a self-signed certificate. The SHA-256 of the
certificate is its fingerprint.

#### Scenario: Each end has one identity
- **WHEN** an end needs its certificate for the first time, also from several calls at the same time
- **THEN** one self-signed identity is created, and later calls load it
  [@test] crates/host-link/src/identity_test.rs (`first_calls_at_the_same_time_answer_one_identity`, `an_identity_is_created_once_and_loaded_after`)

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
| Client | `~/.config/brd-host/hosts/<alias>.json` | `{"alias", "fingerprint", "port", "hostname", "addresses", "repo", "via"}`, `via` left out for `tcp` |
| Client | `~/.config/brd-host/sets/<name>.json` | A set of hosts (`brd-host set`): `{"name", "members": [{"alias", "idle_only"}]}`, `idle_only` left out when false |
| Client | `~/.config/brd-host/bases/<alias>/<affinity>` | The commit of the base of this affinity on that host after the last base sync |
| Client | `~/.config/brd-host/runs/<run>.json` | Where a run went: `{"alias", "checkout"}`, the host that took it and the root of the checkout that started it, written before its start and kept 7 days |
| Agent | `~/.config/brd-host/agent/identity.crt`, `identity.key` | The certificate and the key of the agent |
| Agent | `~/.config/brd-host/agent/clients` | The allow list: one `<64 hex> <name>` line per client |
| Agent | `~/.cache/brd-host/runs/<run>/` | `spec.json`, `events.log`, `exit.json` (the end, its phases, `lost` and `cancelled`), `supervisor.log`, `outputs/`, `changes.patch`, `artifacts/` (the files of the artifact set of the run, from its phase `artifacts` to its end), `queue.json` (the place and the wait of a heavy run in the queue of the heavy turn), `slot.json` (the slot of the run and how its lend chose it), `pack.json` and `fetched.json` (the bytes of its packs and of its fetches), `admitted` (a run of `admit_now` that its supervisor admitted) |
| Agent | `~/.cache/brd-host/objects/` | The object store of the artifact sets: `<sha256>`, one file of the mode 0400 per content, its time of change its last use; `.staging/` with the objects that arrive |
| Agent | `~/.cache/brd-host/history/` | `<YYYY-MM>.jsonl`, one line per ended run in the month of its end by UTC, and `bases-<YYYY-MM>.jsonl`, one line per pack of a base, each kept 90 days |
| Agent | `~/.cache/brd-host/` | `repos`, `login-env.json`, `listening.json`, `upgrade.json`, `upgrade.lock`, `slots/<lease id>.prepared`, `heavy/turn.json` and `heavy/turn.lock` (the heavy turn of the host, in a directory of its own), `heavy/cores.json` and `heavy/cores.lock` (the measures of the commands), `heavy/host.json` (the busy cores of the host every 2 s, with the most of the last 30 s), `heavy/exclusive.json` (the exclusive run that holds the turn), `heavy/drain.json` (the exclusive run that drains the host, since when), `heavy/heavy.json` (the heavy turn of the build before, which this build only reads), `runs/<run>/cores.json` (the cores of the command of a run), `ram-tmp/<run>/` (the `TMPDIR` of a run on the RAM disk of `branchdeck.hostRamDisk`, the mount point of the disk), `ram-tmp.lock` (the flock of its make) and `ram-tmp.device` (its device, for a detach) |
| Agent | `~/.local/bin/brd-host`, on a local host `~/.local/share/brd-host/agent/brd-host` | The binary that the LaunchAgent runs, and `<binary>.previous` after an upgrade |
| Agent | `~/Library/LaunchAgents/com.jetbrains.brd-host.plist`, `~/Library/Logs/brd-host.log` | The LaunchAgent and its log |
| Checkout | `<git dir>/branch-deck/host/runs/<run>.json`, `<run>.patch` | The run record and the patch of `--apply`; in a lease the patch is `notes.local/brd-host/<run>.patch` |
| Checkout | `<git dir>/branch-deck/host/runs/<run>.host` | The alias of the host that the run went to, one line, beside the record, which refuses a field that it does not know |
| Checkout | `<git dir>/branch-deck/host/runs/<run>.log`, `<run>.end.json`, `<run>.lock` | The output of the run from its first byte, which its end writes; how the run ended here (`{"exit", "command_exit", "refusal", "phases", "fetched", "applied_files", "forgotten"}`); the lock that one process of the checkout holds while it finishes the run |

#### Scenario: The log of a run in a lease
- **WHEN** a wait finishes a run in a lease whose `notes.local` links to the notes of the lease
- **THEN** the log is `notes.local/brd-host/<run>.log`, by that path in the summary, and the end stays in the git
  directory
  [@test] crates/host-client/src/wait_test.rs (`a_wait_in_a_lease_puts_the_log_into_the_notes_of_the_lease`)

### Requirement: setup: The command line of setup

`brd-host setup` MUST take either the alias of a host, with `--repo <path>`, `--port`, `--name <name>`,
`--binary <path>` and `--via tcp|ssh`, or `--local` with an optional alias (`local` by default) and the same options
but `--via`, or `--agent` with `--client <fingerprint>`, `--name <name>` and `--port`. `--port` MUST be 7742 by
default.

#### Scenario: The synopsis of setup
- **WHEN** a caller runs `brd-host setup`
- **THEN** it takes one of these command lines
  [@test] crates/bd-host/src/cli_test.rs (`setup_takes_an_alias_or_local_or_agent`)

```sh
brd-host setup <alias> [--repo <path>] [--port 7742] [--name <name>] [--binary <path>] [--via tcp|ssh]
brd-host setup --local [<alias>] [--repo <path>] [--port 7742] [--name <name>] [--binary <path>]
brd-host setup --agent --client <fingerprint> --name <name> [--port 7742]
```
