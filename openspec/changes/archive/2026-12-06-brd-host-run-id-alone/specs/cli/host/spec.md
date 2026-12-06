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

### Requirement: follow, cancel, fetch, forget, runs: runs lists the runs that the agent keeps

`brd-host runs [<alias>] [--json]`, also `brd-host status`, MUST list the runs that the agent keeps, the finished and forgotten ones too, each
with its state, its start, its affinity, commit, command and the steps of 0.1 s or more, and for a finished run its
exit and how long it took, or the refusal that ended it, then the heavy turn of the host. An agent without the feature
`heavy` has no heavy turn to list. Without an alias it MUST list every host of the client, each after a line `<alias>:`.

#### Scenario: The runs of a host
- **WHEN** `brd-host runs <alias>` runs while a run goes on
- **THEN** it lists that run as `<run>  running, started <YYYY-MM-DD HH:MM:SS>` with its affinity, commit, command and
  the steps of 0.1 s or more
  [@test] crates/bd-host/tests/cli.rs (`follow_cancel_fetch_forget_and_runs_answer_the_runs_of_the_agent`)
  [@test] crates/host-client/src/phases_test.rs (`a_run_line_says_its_state_its_start_and_how_long_a_finished_run_took`)

#### Scenario: The cores of a run
- **WHEN** `brd-host runs <alias>` runs after the command of a run started
- **THEN** its line says `, cores <mean> mean, <peak> peak` after its start and its time, with ` so far` while it
  runs
- **AND** `--json` has them as `cores` of `RunInfo`: `{"mean", "peak"}`; a run before its command and an older agent
  send none
  [@test] crates/host-client/src/phases_test.rs (`a_run_line_says_the_mean_and_the_peak_cores_of_its_command`)
  [@test] crates/host-agent/tests/serve/heavy.rs (`heavy_runs_of_a_measure_share_the_cores_and_a_run_without_one_waits_for_the_whole_host`)

#### Scenario: The finished runs of a host
- **WHEN** `brd-host runs <alias>` runs after a run ended
- **THEN** it lists the run as `<run>  finished, exit <code>, started <YYYY-MM-DD HH:MM:SS>, took <duration>`, the
  start in the time zone of the client, with `, its files kept` while nobody forgot it, and without `took` from an
  agent that sends no end
- **AND** `--json` has the run as `RunInfo` with `ended_ms`, and `forgotten` once its client forgot it; a run that lost
  its supervisor has no `ended_ms` and no `took`, as the agent saw the loss later
  [@test] crates/host-agent/src/run_test.rs (`a_lost_run_has_no_time_of_its_end`)
  [@test] crates/bd-host/tests/cli.rs (`follow_cancel_fetch_forget_and_runs_answer_the_runs_of_the_agent`)
  [@test] crates/host-client/src/phases_test.rs (`a_run_line_says_its_state_its_start_and_how_long_a_finished_run_took`)
  [@test] crates/host-link/src/proto_test.rs (`the_end_and_the_forget_of_a_run_info_are_optional_fields_within_the_schema`)

#### Scenario: A run that a refusal ended
- **WHEN** `brd-host runs <alias>` runs after a refusal of the agent ended a run, such as `superseded`
- **THEN** it lists the run as `<run>  finished, refused <code>, started …`, and on the next line `    <code>: <message>`
  with the alias of the host for `<host>`
- **AND** `--json` has the refusal as `refused` of `RunInfo`: `{"code", "message"}`, the code by its name; an older
  agent sends none
  [@test] crates/host-client/src/phases_test.rs (`a_refused_run_says_its_code_and_its_message_with_the_alias`)
  [@test] crates/host-link/src/proto_test.rs (`the_end_and_the_forget_of_a_run_info_are_optional_fields_within_the_schema`)
  [@test] crates/host-agent/tests/serve/heavy.rs (`a_later_heavy_run_of_the_same_checkout_and_command_supersedes_the_waiting_one`)

#### Scenario: The heavy turn of a host
- **WHEN** `brd-host runs <alias>` runs while heavy runs hold cores of the heavy turn and another waits for it
- **THEN** after the runs it says `heavy turn: <held> of <cores> cores held` (`heavy turn: free, <cores> cores` without
  a holder; `heavy turn: <n> run(s) hold the whole host; no run of this build counted its cores yet` while only the
  holder of the build before holds it), then `  run <id> of <repository> holds <cores> for <time> (measured): <command>` for each holder, with
  `(live, above its measure)` when it uses more, `holds the whole host for <time> (no measure)` or `(measured
  <cores>)` for one that takes the whole host, and `holds <cores> for <time> (no measure: it held the whole host, or the
  cores of a run without one, for its first 10 min, now its live use of the last 5 min)` for one without a measure
  past its grace, `holds <cores> for <time> (no measure: the host reserves the cores it assumes of a run without one
  until a run of it, or of its program, measures it, or the most it used since its start)` for one of the assumed
  cores in its grace, `(measured <cores>: it
  held that for its first 10 min, now its live use of the last 5 min)` for one of a measure; `  run <id> of <repository> waits <time> for <cores> (measured):
  <command>`, `for <cores> (measured by the runs of its program)`, `for <cores> (no measure yet: the cores the host
  assumes of a run without one)`, or `for the whole host (no measure; a command whose text changes every run never
  gets one: `--measure-as <class>` gives it one)` of an entry of a build before, of a run of a class `for the whole host (no measure of the class <class>
  yet)`, for each run that waits; and `  run <id> of <repository>, not heavy,
  uses <cores>: <command>` for each run that is not heavy whose command runs; a holder or a waiting run of `--group`
  is `run <id> of <repository> in the group <group> …`
- **AND** `--json` has the turn as `heavy`: the `cores`, the `holders`, the `queue` and the `light` runs, without the
  runs whose process is gone, and the first holder as `holder` too, which a client of the build before reads; an entry
  of a run of `--group` names it as `group`, an entry without one is of the group of its `affinity`
- **AND** a reply of an agent of the build before, with one `holder` and no `cores`, says `heavy turn: run <id> of
  <repository> holds it <time>: <command>`, then `  run <id> of <repository> waits <time>: <command>`
  [@test] crates/bd-host/tests/cli.rs (`runs_shows_who_holds_the_heavy_turn_and_who_waits_for_how_long`, `follow_cancel_fetch_forget_and_runs_answer_the_runs_of_the_agent`)
  [@test] crates/host-agent/src/turn_test.rs (`the_lines_of_the_heavy_turn_name_the_cores_of_each_holder_waiting_run_and_light_run`, `the_lines_of_a_heavy_turn_of_the_build_before_name_the_holder_and_each_waiting_run`)
  [@test] crates/lease-pool/src/host_turn_test.rs (`a_run_of_a_class_names_its_class_on_its_entry`, `the_queue_takes_turns_between_groups_and_each_group_keeps_its_order`)
  [@test] crates/host-agent/tests/serve/heavy.rs (`the_heavy_queue_takes_turns_between_the_groups_of_its_runs`)

#### Scenario: runs without an alias
- **WHEN** `brd-host runs` or `brd-host status` runs without an alias
- **THEN** it lists the runs of every host of the client, each host after a line `<alias>:`, and with `--json` one
  object `{"schema", "hosts": [{"alias", "report": {"runs", "heavy"}}]}`, a host that did not answer with its `refusal`
  [@test] crates/bd-host/tests/cli.rs (`a_run_id_alone_finds_its_host_and_its_checkout_from_anywhere`)
  [@test] crates/bd-host/src/cli_test.rs (`a_run_names_its_host_without_an_alias_and_status_is_runs`)

### Requirement: wait: The command line of wait

`brd-host wait [<alias>] <run> [--max <duration>]` MUST wait for the end of a run of the host for at most `--max`, 9 min
by default, under the 10 min after which the tool of an agent ends a call. It MUST finish the run in the checkout that
started it, whose record says which files come back, and its stdout MUST stay empty. A wait in the background with a long `--max`, such
as `4h`, MUST behave the same without a terminal or stdin.

#### Scenario: The synopsis of wait
- **WHEN** a caller runs `brd-host wait`
- **THEN** it takes this command line, and `--max` takes seconds (`90`) or numbers with `h`, `m` and `s` in this order
  (`90s`, `9m`, `1h30m`), from 1 s to 24 h
- **AND** any other duration refuses with `usage` (2)
  [@test] crates/bd-host/src/cli_test.rs (`max_takes_seconds_minutes_and_hours_and_refuses_the_rest`)

```sh
brd-host wait [<alias>] <run> [--max <duration>]
```

#### Scenario: A wait in the background
- **WHEN** a harness runs `brd-host wait <alias> <run> --max 4h` in the background, without stdin and with its stdout
  and stderr in one file, and the run ends within it
- **THEN** the file holds only the lines of the states of the run before the summary, and the wait exits with the exit
  code of the command
- **AND** a SIGHUP of the harness before the end leaves the wait with 130, and the run goes on
  [@test] crates/bd-host/tests/cli.rs (`a_wait_in_the_background_says_only_its_states_and_its_summary_and_exits_with_the_command`)

## ADDED Requirements

### Requirement: follow, cancel, fetch, forget, runs: A run id names its host and its checkout

`wait`, `follow`, `cancel`, `withdraw`, `fetch` and `forget` MUST take the run without an alias: the host that
`<run>.host` of its checkout names, else `runs/<run>.json` of the client, else the one host of the client, else
`usage`. They MUST act in the checkout of the run when the working directory does not know it. A host without a run
MUST refuse with `usage`.

#### Scenario: A wait from outside the checkout of the run
- **WHEN** `brd-host wait <run>` runs in a directory outside every checkout after a run of this client
- **THEN** it says `brd-host: the run <run> is of the checkout <root>, so this wait finishes it there`, waits on the
  host of the run, finishes the run in that checkout and exits with the exit code of its command
- **AND** `brd-host follow <alias>` without a run refuses with `usage` (2): `<alias> is a host, not a run: …; the runs
  of this checkout without an end: <run> on <alias>`
  [@test] crates/bd-host/tests/cli.rs (`a_run_id_alone_finds_its_host_and_its_checkout_from_anywhere`)

#### Scenario: A run without an alias and without a note
- **WHEN** a run without an alias is named neither by its checkout nor by the client
- **THEN** the one host file of the client is its host, and with several the command refuses with `usage` and names
  them: `neither this checkout nor this client knows the host of the run <run>: name it, `brd-host <command> <alias>
  <run>` with one of …`
  [@test] crates/host-client/src/choose_test.rs (`a_run_without_an_alias_goes_to_its_noted_host_else_the_one_host`)
