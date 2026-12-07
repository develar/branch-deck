## MODIFIED Requirements
### Requirement: wait: wait says each state of the run as it changes

A wait MUST watch the run on one connection (`Request::Watch`), and ask for `Request::Runs` every 5 s only of an agent
without the feature `watch`. It MUST say one line `brd-host: <hh:mm:ss> run <run> <state>` for each state it sees,
the first at once, and nothing else. The state comes from the ended steps and the heavy turn that `Reply::Runs` of any agent carries, as
the table below names it.

#### Scenario: A wait from the heavy turn to the end
- **WHEN** a heavy run goes from the heavy turn through its slot and its command to its end during one wait
- **THEN** the wait says one line for each state it saw, with the local time
- **AND** it says neither the output of the run nor the lines of the heavy turn
  [@test] crates/host-client/src/wait_test.rs (`a_wait_says_each_state_of_the_run_then_takes_its_log_fetches_and_forgets_it_by_its_record`)
  [@test] crates/host-client/src/state_test.rs (`the_state_of_a_run_comes_from_its_ended_steps_and_the_heavy_queue`)

#### Scenario: One connection of a watch
- **WHEN** the agent has the feature `watch`
- **THEN** the wait opens one `Request::Watch` and asks no `Runs`; the agent answers `Reply::Runs` of the run and the
  heavy turn at once, again at each change of the files of the run and at least every 5 s, and once with its end,
  after which it closes the connection; a run that it does not keep refuses with `unknown_run`
- **AND** a watch whose link breaks opens another one and says each state once; past the `--max` the wait leaves with
  `still_running` and drops the connection
  [@test] crates/host-client/src/wait_test.rs (`a_wait_watches_the_run_on_one_connection_when_the_agent_can`, `a_watch_whose_link_breaks_watches_again_and_says_each_state_once`, `a_watch_past_the_max_leaves_the_run_going_with_still_running`)
  [@test] crates/host-agent/tests/serve/follow.rs (`a_watch_says_the_state_of_a_run_on_one_connection_until_its_end`)

#### Scenario: A wait for a run of an artifact set
- **WHEN** a run of an artifact set waits for its files in its phase `artifacts`
- **THEN** its info says that it has a set (`RunInfo::artifacts`, `false` from an older agent), and the wait says that it waits for the files of its set, not for a host
  slot; once `artifacts` ended, its states are those of any run
  [@test] crates/host-client/src/state_test.rs (`the_state_of_a_run_comes_from_its_ended_steps_and_the_heavy_queue`)
  [@test] crates/host-agent/tests/serve/artifacts.rs (`a_run_whose_objects_never_come_ends_with_artifacts_missing_before_its_slot`)

| The run | State |
|---|---|
| of an artifact set, before `artifacts` ended | `waits for the files of its artifact set on <alias>` |
| in the queue of the heavy turn, behind `n` runs | `waits for the heavy turn of <alias>, <n> runs ahead: …` (`first in its queue`, `1 run ahead`) |
| not heavy, no step ended, while an exclusive run holds the host | `waits for the end of a measurement that holds <alias>` |
| else, before `slot` ended | `waits for a host slot of <alias>` |
| `slot` ended | `checks out its commit and prepares on <alias>` |
| `prepare` ended | `runs its command on <alias>` |
| `command` ended | `ended its command; <alias> stages its files` |
| the run ended | `ended on <alias>` |

### Requirement: upgrade: The agent keeps the previous binary and swaps by a rename

After the checks the agent MUST keep the binary as `~/.local/bin/brd-host.previous`, put the new one at
`~/.local/bin/brd-host` by a rename, answer, wait up to 20 s for its other requests, and exit. launchd starts the new
binary.

#### Scenario: A binary that passes the checks
- **WHEN** the binary passes the checks
- **THEN** the agent keeps the binary as `~/.local/bin/brd-host.previous` and puts the new one at
  `~/.local/bin/brd-host` by a rename
- **AND** it answers, waits up to 20 s for its other requests, and exits, and launchd starts the new binary
  [@test] crates/host-agent/src/upgrade_test.rs (`the_agent_checks_the_binary_keeps_the_previous_one_and_swaps_by_rename`)
  [@test] crates/host-agent/tests/serve/upgrade.rs (`an_upgrade_swaps_the_binary_and_ends_serve_and_a_run_and_the_watchdog_see_the_next_serve`)

#### Scenario: An upload of an object at an upgrade
- **WHEN** a `PutObject` goes on as the upgrade answers
- **THEN** the agent waits for it within the 20 s, the object goes into the store, and the agent exits after it
  [@test] crates/host-agent/tests/serve/upgrade.rs (`an_upgrade_waits_for_the_upload_of_an_object_that_goes_on`)
