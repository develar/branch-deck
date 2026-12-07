## ADDED Requirements
### Requirement: serve: The object store keeps each object by the SHA-256 of its content

The agent MUST keep each object of the artifact sets in `~/.cache/brd-host/objects/<sha256>`, mode 0400.
`HaveObjects` MUST answer the objects that the store lacks. `PutObject` MUST decompress its zstd stream into a staged
file of its own and rename it into the store only with the size and the SHA-256 of the request, else refuse with
`bad_request`; an object that the store has MUST be read to its end and dropped.

#### Scenario: An object and its repeat
- **WHEN** a client asks for an object that the store lacks, sends it, and asks again
- **THEN** the store has it, read-only, and the second `HaveObjects` names it no more, so a repeat sends nothing
- **AND** a second `PutObject` of it is read to its end and answers that the store has it already
  [@test] crates/host-agent/tests/serve/artifacts.rs (`an_object_goes_into_the_store_once_and_only_with_its_own_sha256`)
  [@test] crates/host-link/src/proto_test.rs (`the_requests_of_the_objects_and_their_reply_have_a_tagged_json_shape`)

#### Scenario: An object of another SHA-256 or size
- **WHEN** the stream of a `PutObject` decompresses to another SHA-256 or size than the request, or does not decompress
- **THEN** the agent refuses with `bad_request`, and the store keeps no part of it
  [@test] crates/host-agent/src/objects_test.rs (`an_object_goes_in_by_its_stream_with_its_size_and_sha256_only`)
  [@test] crates/host-agent/tests/serve/artifacts.rs (`an_object_goes_into_the_store_once_and_only_with_its_own_sha256`)

#### Scenario: A staged object that a stop left
- **WHEN** the hourly cleanup finds a staged object older than an hour
- **THEN** it removes it
  [@test] crates/host-agent/src/objects_test.rs (`the_cleanup_removes_a_staged_object_that_a_stop_left`)

### Requirement: serve: A run of an artifact set lays out its files before its heavy turn

A run of an artifact set MUST wait for the objects of its set in the phase `artifacts`, before its heavy turn and its
lend: up to 30 min, and up to 2 min without a new object or a chunk of one (`artifacts_missing`). Then it MUST copy each
object into `runs/<run>/artifacts/<path>` with its executable bit, a copy and never a link, and the end of the run MUST
remove the tree.

#### Scenario: The files of a run
- **WHEN** a run of an artifact set starts and its client sends the objects after the start
- **THEN** its command finds a copy of each file under `BD_HOST_ARTIFACTS`, the executable ones executable, and its
  phases are `artifacts`, then those of a run that is not heavy
- **AND** a write of the command to its copy leaves the object as it was, and the tree goes at the end of the run
  [@test] crates/host-agent/tests/serve/artifacts.rs (`a_run_finds_the_copies_of_its_objects_in_bd_host_artifacts_and_the_tree_goes_at_its_end`)
  [@test] crates/host-agent/src/objects_test.rs (`the_tree_of_a_run_is_a_copy_of_its_objects_that_the_run_may_change`)

#### Scenario: Objects that never come
- **WHEN** no object of the set comes for 2 min, or the set is not whole within 30 min
- **THEN** the run ends with `artifacts_missing` before its heavy turn and its slot, and nothing ran
  [@test] crates/host-agent/tests/serve/artifacts.rs (`a_run_whose_objects_never_come_ends_with_artifacts_missing_before_its_slot`)
  [@test] crates/host-agent/src/objects_test.rs (`a_set_whose_objects_do_not_come_ends_with_artifacts_missing`)

#### Scenario: A set that cannot be laid out
- **WHEN** a start names a path of a set outside it or not in its one form, one path twice or inside another, a name
  that is no SHA-256, a file over 2 GiB, or more than 4096 files
- **THEN** the agent refuses the start with `bad_request`
  [@test] crates/host-link/src/proto_test.rs (`an_artifact_set_names_inner_paths_once_and_its_objects_once_each`, `the_artifact_set_is_an_optional_field_of_a_start_and_a_spec_without_it_parses`)

### Requirement: serve: The budget of the object store evicts the objects used longest ago

Before an object stages the agent MUST make room: past `branchdeck.hostObjectCacheMaxSize` of its global git config
(20 GiB by default), and while the volume would keep less than `branchdeck.leaseMinFree` with the object, the objects
used longest ago that no run that goes on names go. A hit of `HaveObjects` and a lay-out MUST count as a use, and a
volume without room even then MUST refuse with `agent_error`.

#### Scenario: A store past its budget
- **WHEN** a new object would take the store past its budget
- **THEN** the objects used longest ago go first, a hit counting as a use, and the log of the agent names how many
  went and their bytes
- **AND** the objects of a run that goes on stay, over the budget
  [@test] crates/host-agent/tests/serve/artifacts.rs (`past_its_budget_the_store_evicts_the_object_used_longest_ago_at_the_staging`)
  [@test] crates/host-agent/src/objects_test.rs (`past_its_budget_the_store_evicts_the_objects_used_longest_ago_but_those_of_a_run`)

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

### Requirement: The environment of a run and `[host]`: A prepare step and the command get the environment in order

A prepare step and the command MUST get, in this order: the environment of the agent; the login environment of the
user; the directory of the git of the host right before `/usr/bin` in `PATH`; `BD_HOST_RUN`, `BD_HOST_AFFINITY`,
`BD_HOST_COMMIT`, `BD_HOST_SLOT`, and `BD_HOST_ARTIFACTS` for a run of an artifact set; and `[host.env]`.

#### Scenario: The environment of a command
- **WHEN** a prepare step or the command of a run starts
- **THEN** it gets the environment of the agent, then the login environment of the user, then the directory of the git
  of the host right before `/usr/bin` in `PATH`, then `BD_HOST_RUN`, `BD_HOST_AFFINITY`, `BD_HOST_COMMIT` and
  `BD_HOST_SLOT`, then `[host.env]`
- **AND** a run of an artifact set gets `BD_HOST_ARTIFACTS`, the tree of its files in its run directory
  [@test] crates/host-agent/tests/serve/system.rs (`a_run_gets_the_login_environment_a_raised_open_files_limit_and_its_niceness`)
  [@test] crates/host-agent/src/run_env_test.rs (`a_run_of_an_artifact_set_finds_its_files_in_bd_host_artifacts`)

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
| `plist_changed` | 255 | The new binary would write another LaunchAgent than the one on the host: `brd-host setup` installs it. |
| `upgrade_failed` | 255 | The agent cannot stage, keep or swap its binary, or start the watchdog, or another upgrade runs. |
| `rolled_back` | 255 | The new agent did not listen in time, and the previous binary answers. |
| `agent_failed` | 255 | The binary for a host cannot be read or is of another platform, the host is not macOS for `upgrade`, or `setup --agent` on the host failed. |
| `ssh_failed` | 255 | An ssh call of `setup <alias>` failed or ran past its deadline. |
| `launchd_failed` | 255 | A `launchctl` call of `setup` failed. |
| `skill_edited` | 255 | `skill install` found a copy with local edits, without `--force`. |

#### Scenario: The exit after the start
- **WHEN** a code whose row has two exits refuses
- **THEN** its exit is the one of how far the run came
  [@test] crates/host-link/src/refusal_test.rs (`the_exit_of_a_code_follows_how_far_the_run_came`)

### Requirement: stats: The summary splits the waits from the work and groups the commands

The summary MUST give the waits (`artifacts`, `heavy`, `exclusive`, `git`, `slot`, `pack_wait`) against the work by phase, the heavy
queue, the outcomes by exit and refusal, the runs that ended before their command, the cores, per command the runs,
the failures and the p50 and p90 of its wait and its command for the 30 that waited longest and the rest in one
entry, the same split by group of the heavy queue, and the bytes by day.

#### Scenario: A day of runs
- **WHEN** the agent sums the runs of a window
- **THEN** the summary has each of these, a timeout or a cancel counts as no failure of a command, and only the 30
  commands that waited longest come one by one
  [@test] crates/lease-pool/src/host_history_test.rs (`the_summary_splits_the_waits_from_the_work_and_groups_the_commands`, `the_commands_past_the_thirty_that_waited_longest_are_one_entry`, `a_day_is_its_utc_date`)

#### Scenario: The runs of a class
- **WHEN** the summary counts runs of `--measure-as <class>` with other command lines
- **THEN** they are one command, with the class as `measure_as` and the command line of the last run, and its line ends
  with `: --measure-as <class>` instead of the command line
  [@test] crates/lease-pool/src/host_history_test.rs (`the_runs_of_a_class_are_one_command_named_by_the_class`)

#### Scenario: The waits and the work by group
- **WHEN** the agent sums runs of groups of the heavy queue: of `--group`, from several checkouts, and runs without one
- **THEN** `groups` has per group, its `--group` else the affinity of its runs, the runs, the heavy runs, the waits,
  the wait for the heavy turn and the work, the longest wait first, the groups past the 30 that waited longest in
  `other_groups`
- **AND** its line is `<n> run(s), <n> heavy, waited <time> (<time> for the heavy turn), worked <time>: <group>` under
  `groups by their wait:`, and the rest `<n> other group(s): <n> run(s), waited <time>, worked <time>`
  [@test] crates/lease-pool/src/host_history_test.rs (`the_summary_sums_the_waits_and_the_work_by_group`, `the_lines_of_a_summary`)
  [@test] crates/host-agent/src/history_test.rs (`a_run_leaves_its_line_in_the_month_of_its_end_as_its_directory_goes`)

#### Scenario: The cost of the exclusive commands
- **WHEN** the agent sums a window with exclusive runs
- **THEN** the summary has `exclusive_costs`, per exclusive command the most first: its runs, the time they held the
  heavy turn (their phases after `heavy`), the time they drained the host, its runs without a drain of record, the other
  runs whose wait in `heavy` or `exclusive` overlapped a drain or a hold, the time of the overlap, the time its runs
  waited for the holders before their drains, the heavy runs that waited behind them then, and its outcomes
- **AND** its line is `<n> run(s) held the host <time> and drained it <time>, <n> run(s) waited <time> in them; before
  the drains they waited <time> for the holders, while <n> run(s) waited <time> behind them, outcomes exit <code> <n>,
  …: <command>` under `exclusive commands by their cost:`, the part after `;` only with such a wait
  [@test] crates/lease-pool/src/host_history_test.rs (`the_summary_gives_the_cost_of_each_exclusive_command`)

#### Scenario: The idle cores by the series
- **WHEN** the agent sums a window that holds minutes of the series of the heavy turn
- **THEN** the summary has `series`: the minutes, the minutes in which heavy runs waited, their mean idle cores, the
  same by cause with the most idle core minutes first; its line is `heavy turn by the minute in the last <days> day(s):
  <n> min recorded, heavy runs waited in <n>, <cores> cores idle on average: <cause> <n> min at <cores>, …`, `<days>`
  at most the 30 that the series keeps, and a minute without a cause is `the run that can start fitted`
- **AND** a window without a minute, and an agent of an older build, give no `series`
  [@test] crates/lease-pool/src/host_series_test.rs (`the_summary_of_the_minutes_gives_the_idle_cores_by_cause`)
  [@test] crates/host-agent/src/history_test.rs (`the_summary_reads_the_lines_of_its_window_and_the_ended_runs_that_the_agent_keeps`)

### Requirement: disk: The reply carries the disk report as JSON

The reply MUST carry the report as JSON (`pool_disk::report::DiskReport`), so the protocol keeps no second shape of
it, with the object store of the artifact sets: its objects, their bytes and its budget (`objects`).

#### Scenario: The reply of Request::Disk
- **WHEN** the agent answers `Request::Disk`
- **THEN** the reply is the JSON of `pool_disk::report::DiskReport`, `objects` with the store, which its lines name
  [@test] crates/host-link/src/proto_test.rs (`a_request_and_a_reply_have_a_tagged_json_shape`)
  [@test] crates/pool-disk/src/report_test.rs (`lines_name_the_slot_cache_source_age_and_elapsed_time`)
  [@test] crates/host-agent/tests/serve/artifacts.rs (`a_run_finds_the_copies_of_its_objects_in_bd_host_artifacts_and_the_tree_goes_at_its_end`)

### Requirement: trim: A trim deletes the free slots past the limit

A trim MUST delete the free slots past `--max`, else `branchdeck.leaseMaxSlots` of each repository there, the ones
returned longest ago first, with their Bazel output bases, and the output bases of gone workspaces
(`lease_pool::host_slots::trim`), and the objects of the store of the artifact sets that no run that goes on names. A host
slot is a lease and stays.

#### Scenario: The free slots past the limit
- **WHEN** a pool of the host has more free slots than `--max`, else `branchdeck.leaseMaxSlots` of its repository
- **THEN** the trim deletes the ones past it, returned longest ago first, with their Bazel output bases
- **AND** it deletes the output bases of gone workspaces
- **AND** a host slot stays
  [@test] crates/bd-host/tests/cli.rs (`trim_plans_and_deletes_the_free_slots_of_the_host`)

#### Scenario: The objects that no run names
- **WHEN** the store of the host has objects that no run that goes on names
- **THEN** the trim deletes them, a plan only counts them, and the report names how many and their bytes
  [@test] crates/host-agent/src/objects_test.rs (`past_its_budget_the_store_evicts_the_objects_used_longest_ago_but_those_of_a_run`)
  [@test] crates/pool-disk/src/trim_report_test.rs (`a_trim_report_counts_each_slot_with_its_output_bases_and_names_only_the_pools_it_touched`)
  [@test] crates/host-agent/tests/serve/artifacts.rs (`a_run_finds_the_copies_of_its_objects_in_bd_host_artifacts_and_the_tree_goes_at_its_end`)
