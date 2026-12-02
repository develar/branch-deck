## ADDED Requirements

### Requirement: serve: branchdeck.hostRamDisk gives each run a TMPDIR in memory

With `branchdeck.hostRamDisk` (a size, such as `4G`) in the git config of the host, the agent MUST give each prepare
step and the command of a run `TMPDIR` of a directory of its own, `~/.cache/brd-host/ram-tmp/<run>`, on one RAM disk of
the host, before `[host.env]`, which MUST still decide, and the log of the run MUST name it with the free space of the
disk. On macOS the first run that finds no disk MUST make it: an APFS volume of that size in memory, which Spotlight does
not index and whose files are of the user, under a flock, so two runs never make two. The end of a run MUST remove its
directory, and the hourly cleanup MUST remove the directory of each run that ended. A size that does not parse, a disk
that cannot be made or has less than 512 MiB free (a quarter of a smaller disk), and a host but macOS MUST leave
`TMPDIR` as it was, and the log of the run MUST say why. Without the key, or with 0, nothing changes. A new size applies
to a disk made after it.

#### Scenario: Two runs on a host with a RAM disk
- **WHEN** the host has `branchdeck.hostRamDisk` 4G and two runs start on macOS
- **THEN** each gets `TMPDIR=~/.cache/brd-host/ram-tmp/<run>` on one volume in memory, with the line `TMPDIR on the RAM
  disk of the host: <dir> (<free> free of <total>)`
- **AND** the end of each run removes its directory, and the hourly cleanup the one of a run that ended without it
  [@test] crates/host-agent/src/ram_tmp_test.rs (`a_run_gets_a_tmpdir_of_its_own_on_one_ram_disk_and_its_end_removes_it`)

#### Scenario: [host.env] sets TMPDIR
- **WHEN** the host has a RAM disk and `[host.env]` of the commit sets `TMPDIR`
- **THEN** the command gets the `TMPDIR` of `[host.env]`
  [@test] crates/host-agent/src/run_env_test.rs (`the_tmpdir_of_the_ram_disk_goes_to_the_command_under_the_config_of_the_commit`, `the_variables_of_the_run_and_of_the_config_go_on_top_of_the_base`)

#### Scenario: A host that gives no RAM disk
- **WHEN** the key is unset or 0, its size does not parse, or the host is not macOS
- **THEN** the run keeps its `TMPDIR`; a bad size and a host but macOS add the line `branchdeck.hostRamDisk <size>:
  <why>; TMPDIR stays as it was`
  [@test] crates/host-agent/src/ram_tmp_test.rs (`a_host_without_the_setting_gives_no_tmpdir_and_a_bad_size_says_why`, `a_run_gets_a_tmpdir_of_its_own_on_one_ram_disk_and_its_end_removes_it`)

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
| Agent | `~/.config/brd-host/agent/identity.crt`, `identity.key` | The certificate and the key of the agent |
| Agent | `~/.config/brd-host/agent/clients` | The allow list: one `<64 hex> <name>` line per client |
| Agent | `~/.cache/brd-host/runs/<run>/` | `spec.json`, `events.log`, `exit.json` (the end, its phases, `lost` and `cancelled`), `supervisor.log`, `outputs/`, `changes.patch`, `queue.json` (the place and the wait of a heavy run in the queue of the heavy turn), `slot.json` (the slot of the run and how its lend chose it), `pack.json` and `fetched.json` (the bytes of its packs and of its fetches), `admitted` (a run of `admit_now` that its supervisor admitted) |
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
