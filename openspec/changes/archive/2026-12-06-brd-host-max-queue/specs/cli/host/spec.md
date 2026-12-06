## MODIFIED Requirements

### Requirement: run: The command line of run

`brd-host run` MUST take the alias of a host or the name of a set of hosts, the options of its synopsis and, after `--`, the command with its
arguments. `--fetch` MUST be repeatable, `--nice` MUST take 0 to 19, and `--max` and `--max-queue` a duration as `brd-host
wait` takes it.

#### Scenario: The synopsis of run
- **WHEN** a caller runs `brd-host run`
- **THEN** it takes this command line

```sh
brd-host run <alias|set> [--head] [--apply] [--fetch <dir>]... [--no-outputs] [--heavy] [--exclusive]
                  [--measure-as <class>] [--group <group>] [--nice <0-19>] [--repo <path>] [--affinity <key>]
                  [--max <duration>] [--max-queue <duration>] [--report-fd <n>] -- <command> <args>
```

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
| `timed_out` | 75, 255 after the start | No reply within the deadline of the request; for a follow, 10 min over all reconnects. |
| `link` | 75, 255 after the start | The connection closed, or a reply came that the protocol does not allow there. |
| `local_changes` | 75 | `--head` with tracked or untracked changes. |
| `behind` | 75 | The host has none of the candidate commits. |
| `git_failed` | 75 | A git call of the client failed: the snapshot, the candidates or the pack. The message has the words of git. |
| `bad_request` | 75, 255 after the start | A request that the agent does not accept, such as a fetch of a run that goes on. |
| `bad_run_id` | 75 | A run id that cannot name a directory. |
| `run_exists` | 75 | A start with the id of a kept run. |
| `unknown_run` | 255 | No kept run has the id. After a start: the run is gone, and whether its command ran is unknown. |
| `repo_missing` | 75 | The repository path is no git repository on the host. |
| `pack_failed` | 75 | The agent cannot land the pack: no pack, or git refused it. |
| `pack_missing` | 75 | The pack of the commit did not come within 30 min, or sent no chunk for 2 min. |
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

## ADDED Requirements

### Requirement: run: --max-queue refuses a run that would start later than the bound

With `--max-queue <duration>` a run MUST ask the host for its estimate (`Request::Estimate`, 3 s) before its start and
refuse with `long_queue` (75), nothing started, when the run would start later than the bound, 10 min counted for each
run ahead of an unknown length. A run to a set MUST skip each member whose estimate is so, and refuse when none is left.
A host without an estimate MUST take the run as without the bound, with a line.

#### Scenario: A host that would start the run later
- **WHEN** a run with `--max-queue 1h` goes to a host whose estimate starts it in 50 min after 2 runs of an unknown length
- **THEN** the run refuses with `long_queue` (75) before its start, and the message names the estimate and `brd-host
  runs <alias>`
- **AND** an estimate within the bound starts the run, and an agent without the feature `estimate` starts it with
  `brd-host: --max-queue: the agent on <alias> predates estimates, so the run goes into its queue without the bound`
  [@test] crates/host-client/src/choose_test.rs (`max_queue_refuses_a_run_that_its_host_would_start_later_and_starts_one_within_it`)
  [@test] crates/bd-host/src/cli_test.rs (`the_command_line_of_bt_gives_niceness_0_and_no_outputs`)

#### Scenario: A set whose members would start the run later
- **WHEN** a run with `--max-queue` goes to a set
- **THEN** a member whose estimate starts it later takes no run, and the run goes to the next member by the rank
- **AND** when every member that may take it is so, the run refuses with `long_queue` (75) and nothing starts anywhere
  [@test] crates/host-client/src/choose_test.rs (`max_queue_to_a_set_skips_the_members_past_it_and_refuses_when_none_is_left`)
