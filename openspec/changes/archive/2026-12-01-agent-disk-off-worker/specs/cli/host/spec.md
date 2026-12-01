## MODIFIED Requirements

### Requirement: The link: Every read and every write has a deadline

Every read and every write MUST have a deadline. The deadline MUST be a timeout of the channel (`tokio::time::timeout`),
not one of the socket, so it holds through the relay too. A request that waits MUST get `Reply::Heartbeat` every 15 s,
and the client resets its read deadline at each one. A heartbeat MUST be a message of the protocol, not a keepalive of
TCP: the relay through `nc` carries no keepalive of the socket, and a run that is quiet must differ from a link that is
dead.

#### Scenario: A request that waits
- **WHEN** a request waits on the agent, such as a follow whose thread is held in a file read or a `Have` while git
  upgrades
- **THEN** it gets `Reply::Heartbeat` every 15 s, and the client resets its read deadline at each one
  [@test] crates/host-agent/tests/serve/link.rs (`heartbeats_go_on_while_the_follow_thread_is_held_in_a_file_read`)
  [@test] crates/host-agent/tests/serve/lend.rs (`a_have_sends_heartbeats_while_it_waits_for_an_upgrade_of_git`)
  [@test] crates/host-client/src/run_test.rs (`heartbeats_keep_a_waiting_request_alive`)

#### Scenario: A request beside one that reads a slow disk
- **WHEN** a `Runs`, `Slots`, `Cancel`, `Forget`, `Withdraw`, start, follow or fetch reads a disk that a loaded host
  holds, on an agent of one worker thread
- **THEN** it reads on the blocking pool and heartbeats meanwhile, and a follow beside it gets its heartbeats every 15 s
  all the while
  [@test] crates/host-agent/tests/serve/follow.rs (`a_follow_keeps_its_heartbeats_while_a_runs_waits_for_the_disk`)
