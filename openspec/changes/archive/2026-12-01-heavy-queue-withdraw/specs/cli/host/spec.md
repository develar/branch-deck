## ADDED Requirements

### Requirement: follow, cancel, fetch, forget, runs: withdraw takes a waiting run of its checkout out of the queue

`brd-host withdraw <host> <run> [--reason <text>]` MUST take a heavy run that waits in the queue of the host out of it
when the checkout of the request (`--affinity`, else this checkout) started it, under the lock of every admission, and
say so. A holder, a run of another checkout or of an older client, and a kept run that does not wait MUST refuse with
`not_withdrawable` and change nothing; a run the agent does not keep MUST refuse with `unknown_run`.

#### Scenario: A waiting run of this checkout
- **WHEN** `brd-host withdraw studio <run> --reason 'its head is stale'` names a run of this checkout that waits for the
  heavy turn
- **THEN** it leaves the queue, the runs behind it move up, and the command prints `withdrew run <run> from the heavy
  queue, where it waited <time> at place <n>: it ends with `withdrawn` at its next look and runs nothing, and the runs
  behind it move up`
- **AND** a second withdraw prints `run <run> was withdrawn already: it ends with `withdrawn` at its next look`, and a
  run that a later run superseded says so
  [@test] crates/lease-pool/src/host_turn_test.rs (`a_withdraw_of_its_checkout_takes_a_waiting_run_out_and_its_next_look_ends_it`)
  [@test] crates/host-agent/tests/serve/heavy.rs (`the_checkout_of_a_waiting_heavy_run_withdraws_it_and_a_holder_or_another_checkout_cannot`)
  [@test] crates/host-link/src/proto_test.rs (`withdraw_is_a_request_of_the_run_the_checkout_and_an_optional_reason`)

#### Scenario: A holder, another checkout, an ended run and an older agent
- **WHEN** the run holds the turn, waits for another checkout, has ended, or the agent has no feature `withdraw`
- **THEN** a holder refuses with `not_withdrawable`: `run <run> holds the heavy turn: its command runs or is about to,
  and a run that took the turn is never withdrawn; it runs to its end`; a run of another checkout with `run <run> waits
  in the heavy queue for the checkout <affinity>, not <affinity of the request>: only the checkout that started a run
  withdraws it; nothing changed`; an ended run with `run <run> has ended: nothing to withdraw`
- **AND** a run the agent does not keep refuses with `unknown_run`, and an older agent with `agent_failed` and the
  upgrade before the request
  [@test] crates/lease-pool/src/host_turn_test.rs (`a_holder_another_checkout_and_an_unknown_run_are_never_withdrawn`)
  [@test] crates/host-agent/tests/serve/heavy.rs (`the_checkout_of_a_waiting_heavy_run_withdraws_it_and_a_holder_or_another_checkout_cannot`)
  [@test] crates/host-client/src/run_test.rs (`withdraw_names_the_checkout_and_the_reason_and_an_agent_before_it_refuses`)

### Requirement: serve: A withdrawn heavy run ends with withdrawn before its lend

A heavy run that its checkout withdrew from the queue MUST end at its next look with `withdrawn` before its lend, in the
phase `heavy` only, its message naming who withdrew it and why. A supervisor of an older build MUST still run nothing:
it ends the run as superseded by itself.

#### Scenario: A withdrawn run
- **WHEN** the checkout of a waiting heavy run withdraws it with a reason
- **THEN** the run ends with `withdrawn` (exit 75), in the phase `heavy` only, with the message `run <run> was withdrawn
  from the heavy queue before it started by the checkout <affinity> of the client <12 hex>: <reason>; nothing ran; do
  not run it again, here or on the client`, the reason as one line of at most 300 characters (`no reason given`
  without one), and `brd-host runs` lists it as `finished, refused withdrawn` with that message
  [@test] crates/host-agent/tests/serve/heavy.rs (`the_checkout_of_a_waiting_heavy_run_withdraws_it_and_a_holder_or_another_checkout_cannot`)
  [@test] crates/host-agent/src/turn_test.rs (`a_withdrawn_run_names_who_withdrew_it_and_why_in_one_line`)

#### Scenario: A table that an older build rewrote
- **WHEN** a supervisor of an older build rewrites the heavy turn after a withdraw and drops who and why
- **THEN** the withdrawn run, superseded by itself in the table, still ends with `withdrawn`, its message saying that
  who and why are lost
  [@test] crates/lease-pool/src/host_turn_test.rs (`a_holder_another_checkout_and_an_unknown_run_are_never_withdrawn`)
  [@test] crates/host-agent/src/turn_test.rs (`a_withdrawn_run_names_who_withdrew_it_and_why_in_one_line`)

## MODIFIED Requirements

### Requirement: serve: A later heavy run of the same checkout and command supersedes the waiting one

A heavy run new to the queue MUST supersede each waiting run of its repository and affinity with the same command by
what it runs (`host_link::heavy::run_key`), or of another commit with the same key of its measures: it takes the
place of the first, and each ends with `superseded` before its lend. A holder of the turn MUST never be superseded.
The later run MUST say whom it replaced and which other runs of its checkout wait.

#### Scenario: The same checkout and command
- **WHEN** a heavy run waits for the turn, and a later heavy run of the same repository, affinity and command starts
- **THEN** the later run takes the place of the waiting one in the queue, and its log says `replaces run <id>, which
  waited <time> for the heavy turn with the same checkout and command, or of another commit with the same measures: it
  ends with `superseded` and runs nothing, and
  this run takes its place in the queue`
- **AND** the waiting run ends at its next look with `superseded` (exit 75), in the phase `heavy` only, with the message
  `run <id> was superseded by run <later id> of the same checkout and command, or of another commit with the same
  measures, before it started: nothing ran; do not
  run it again, here or on the client; follow <later id>: `brd-host follow <host> <later id>``, which its client and
  `brd-host follow` say with the alias, and `brd-host runs` lists it as `finished, refused superseded`
  [@test] crates/host-agent/tests/serve/heavy.rs (`a_later_heavy_run_of_the_same_checkout_and_command_supersedes_the_waiting_one`)
  [@test] crates/lease-pool/src/host_turn_test.rs (`a_later_run_of_the_same_checkout_and_command_supersedes_the_waiting_one`)
  [@test] crates/host-agent/src/turn_test.rs (`a_later_run_says_whom_it_replaces_and_who_else_of_its_checkout_waits`)
  [@test] crates/host-link/src/heavy_test.rs (`the_key_of_a_run_drops_the_wrappers_and_keeps_the_environment`)

#### Scenario: The gate of an amended head
- **WHEN** a heavy run waits, and a later heavy run of the same repository and affinity starts on another commit with
  the same key of its measures (the class of `--measure-as`, else of its command), whatever its command
- **THEN** it supersedes the waiting run as a run of the same command does, and keeps its priority unless it names one
- **AND** a later run of the same commit with another command of the class, such as an A/B of two `--base`, supersedes
  nothing, and a waiting run that names no commit, of an older client, is superseded by the same command only
  [@test] crates/lease-pool/src/host_turn_test.rs (`a_run_of_another_commit_supersedes_a_waiting_run_of_its_measures_and_keeps_its_priority`)
  [@test] crates/lease-pool/src/host_estimate_test.rs (`an_estimate_places_a_run_by_its_priority_and_its_commit_as_the_queue_places_it`)

#### Scenario: Another command or another checkout
- **WHEN** a later heavy run starts with another command of the same checkout and commit, or the same command of
  another checkout
- **THEN** both wait, each in its place
- **AND** a later run of the same checkout with another command says `run <id> of this checkout also waits for the heavy
  turn, <time>: <command>. Both run, one after the other; if this run replaces it, withdraw it: `brd-host withdraw
  <host> <id> --reason <why>``
  [@test] crates/lease-pool/src/host_turn_test.rs (`a_later_run_of_the_same_checkout_and_command_supersedes_the_waiting_one`, `another_command_another_checkout_and_the_holder_are_never_superseded`)
  [@test] crates/host-agent/src/turn_test.rs (`a_later_run_says_whom_it_replaces_and_who_else_of_its_checkout_waits`)
  [@test] crates/host-agent/tests/serve/heavy.rs (`a_later_heavy_run_of_the_same_checkout_and_command_supersedes_the_waiting_one`)

#### Scenario: A run that started
- **WHEN** a later heavy run of the same checkout and command starts while the run that holds the turn runs
- **THEN** the holder runs on, and the later run waits for it; an entry without an affinity and a key, of an older
  build, is never superseded
  [@test] crates/lease-pool/src/host_turn_test.rs (`another_command_another_checkout_and_the_holder_are_never_superseded`)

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
| `heavy_timeout` | 75 | The heavy run got no heavy turn of the host within 2 hours: other heavy runs held it. Run it there again later, or through a set of hosts whose other members can take it; never as a plain command where the client runs. |
| `superseded` | 75 | A later heavy run of the same checkout and command, or of another commit with the same measures, came while this one waited for the heavy turn: nothing ran. Never run it again, here or there: the message names the later run and its `brd-host follow`. |
| `withdrawn` | 75 | The checkout of this heavy run withdrew it while it waited for the heavy turn (`brd-host withdraw`): nothing ran. Never run it again, here or there: the message names who withdrew it and why. |
| `not_withdrawable` | 255 | A withdraw of a run that does not wait in the heavy queue: it holds the turn, its command ran or runs, it ended, it is not heavy, or another checkout started it. Nothing changed, and the run goes on; the message says which. |
| `busy` | 75 | A member of a set that takes runs only at once (`idle_only`) had no room for the run now: nothing ran, and the client goes to the next member. |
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
