---
name: brd-host
description: Requirements for brd-host, the binary of the remote runs. The client runs a command of a checkout on a host, in a warm host slot that the host lends to that run only, streams its output, and brings back the fetched files, the outputs and the changes. A run to a set of hosts goes to the member that the estimates of the members rank first. The heavy runs of a host run one at a time. The agent serves the runs under launchd on macOS or systemd on Linux, lends the slots through the lend table of the pool, keeps the minimum free space of the host and trims its pools on request, so the host needs no app and no bd, and replaces its own binary on an upgrade. The CLI, the refusal codes with their exit codes, the report of a run on a descriptor and the hello as JSON.
style: plain-1
targets:
  - crates/bd-host/src/main.rs
  - crates/bd-host/src/cli.rs
  - crates/bd-host/src/schema.rs
  - crates/bd-host/src/skill.rs
  - crates/bd-host/skill/SKILL.md
  - crates/host-agent/src/table.rs
  - crates/host-link/src/lib.rs
  - crates/host-client/src/lib.rs
  - crates/host-agent/src/lib.rs
  - crates/lease-pool/src/host_slots.rs
  - crates/lease-pool/src/host_refs.rs
  - crates/lease-pool/src/host_git.rs
  - crates/lease-pool/src/host_runs.rs
  - crates/lease-pool/src/host_turn.rs
  - crates/host-agent/src/turn.rs
  - crates/host-agent/src/here.rs
  - crates/host-agent/src/jobserver.rs
  - crates/host-agent/src/service.rs
  - crates/git-ops/src/host_client.rs
  - crates/git-ops/src/host_objects.rs
  - crates/git-ops/src/worktree_snapshot.rs
  - .branchdeck.toml
  - src-tauri/tauri.macos-bd-host.conf.json
  - src-tauri/tauri.linux-bd-host.conf.json
  - scripts/build-bd-host.mjs
  - crates/bd-host/src/report_fd.rs
  - crates/lease-pool/src/host_brew.rs
  - crates/pool-disk/src/report.rs
  - crates/pool-disk/src/trim_report.rs
  - crates/host-agent/src/keeper.rs
  - crates/host-link/src/heavy.rs
  - crates/host-agent/src/supervise.rs
  - crates/host-agent/src/ram_tmp.rs
  - crates/host-agent/src/cores.rs
  - crates/sync-utils/src/agent_files.rs
  - crates/sync-utils/src/agent_skills.rs
  - crates/lease-pool/src/host_cores.rs
  - crates/lease-pool/src/host_history.rs
  - crates/host-agent/src/history.rs
  - crates/sync-utils/src/cores.rs
  - crates/host-client/src/choose.rs
  - crates/host-client/src/unfinished.rs
  - crates/lease-pool/src/host_estimate.rs
  - crates/lease-pool/src/host_series.rs
  - crates/lease-pool/src/host_marks.rs
  - crates/host-agent/src/series.rs
  - crates/host-agent/src/outsiders.rs
  - crates/host-agent/src/estimate.rs
  - crates/host-agent/src/admit.rs
  - crates/host-agent/src/objects.rs
  - crates/host-client/src/artifacts.rs
  - crates/host-link/src/profile.rs
  - crates/host-agent/src/profile.rs
  - crates/host-client/src/hosts.rs
  - crates/bd-host/src/hosts_cli.rs
---

# brd-host

Status: Draft
Date: 2026-10-28

## Purpose

`brd-host` runs a command of a checkout on another machine of the user, the host, and it is the agent on that host
too. It replaced yonder of the IntelliJ monorepo, whose agent yonderd was retired on 2026-10-28. The client and the
agent call the lease pool and git in process, so no `brd` child runs on either end. The why and the slot model are in
[Host Runs](../../../../docs/design/host-runs.md). The lend table and the git of the host are in
[brd lease](../lease/spec.md), "Host slots", "Host objects" and "Host runs".

`brd-host setup --local` makes the machine of the client its own host, whose agent listens on the loopback address
only. A set of hosts (`brd-host set`) names several hosts: a run to its name goes to the member where it would end
first by what each member tells of it, and a member that a person works on takes a run only at once.

A run ships the working tree as one commit, the committed HEAD with `--head`, or an arbitrary commit with `--commit`. Only the commits that the host lacks
travel, as a thin pack. The output streams back. The exit code is the one of the command, or 75 when the host did not
run it. A caller such as bt reads one JSON report of the run on a descriptor of its choice, so stdout carries only
the stdout of the command.

This spec is a draft of the port. A requirement names the test that will cover it as `Test (planned): <file>
(<name>)`. The test lands with its code, and the line then becomes a test link.

## Goals

- One binary for both ends, outside `brd` and the app. The app binary does not grow.
- A host needs no app and no `brd`: the agent keeps the minimum free space of its pools by itself and trims them on
  request (`brd-host trim`), so nothing sends an agent there for the app.
- No `brd` process and no JSON of a child process between the agent and the pool, or between the client and git.
- A machine contract that a caller reads without parsing the words: the refusal codes, the exit codes, the report and
  the hello as JSON, and `brd-host schema` that prints them.

## Non-goals

- A host without a service manager: on a Linux that did not boot with systemd the agent runs only by hand
  (`brd-host serve`), without `upgrade`.
- Windows: brd-host, its client and its agent run on macOS and Linux only. The Windows app does not bundle it.
- A choice of the slot by the distance between trees, and a spare count of slots on the client Mac.

## Requirements

### Requirement: The link: The ends talk over TLS 1.3 with self-signed certificates

The client and the agent MUST talk with TLS 1.3 only, over TCP or, for a host of `"via": "ssh"`, through ssh, on the
rustls provider that the app links (`aws-lc-rs`). Each end has a self-signed certificate. The SHA-256 of the
certificate is its fingerprint.

#### Scenario: Each end has one identity
- **WHEN** an end needs its certificate for the first time, also from several calls at the same time
- **THEN** one self-signed identity is created, and later calls load it
  [@test] crates/host-link/src/identity_test.rs (`first_calls_at_the_same_time_answer_one_identity`, `an_identity_is_created_once_and_loaded_after`)

### Requirement: The link: The client refuses an agent of another fingerprint

The client MUST refuse an agent that shows another fingerprint than its host file (`untrusted`).

#### Scenario: A host with another certificate
- **WHEN** the agent shows another fingerprint than the host file of the client
- **THEN** the client refuses it with `untrusted`
  [@test] crates/host-link/src/channel_test.rs (`a_host_with_another_certificate_is_untrusted`)

### Requirement: The link: The agent refuses a client outside its allow list

The agent MUST refuse a client whose fingerprint its allow list does not name, and it reads the list at each
handshake.

#### Scenario: A client outside the allow list
- **WHEN** a client whose fingerprint the allow list does not name connects
- **THEN** the agent refuses it
  [@test] crates/host-link/src/channel_test.rs (`a_client_outside_the_allow_list_gets_no_reply`)

#### Scenario: A client removed from the list
- **GIVEN** a client that the allow list named at an earlier handshake
- **WHEN** the list no longer names it and it connects again
- **THEN** the agent reads the list at this handshake and refuses it
  [@test] crates/host-link/src/channel_test.rs (`a_kept_configuration_resumes_no_session_and_a_removed_client_is_refused`)

#### Scenario: The lines of the allow list
- **WHEN** the agent reads its allow list
- **THEN** it takes the fingerprints and the names of the lines
  [@test] crates/host-link/src/allow_test.rs (`the_list_skips_comments_and_keeps_the_names`, `a_name_with_a_control_character_is_refused`)

### Requirement: The link: One connection carries one hello and one request

The default port SHALL be 7742, and the protocol host-link schema 1. One connection MUST carry one hello and one
request.

#### Scenario: A connection of a request
- **WHEN** a client connects to the agent
- **THEN** the connection carries one hello and one request, and their messages have the shapes of the protocol
  [@test] crates/host-link/src/proto_test.rs (`a_request_and_a_reply_have_a_tagged_json_shape`, `a_start_carries_the_run_spec_inline_without_a_ref`)

### Requirement: The link: A frame is a kind byte, a length and a payload of a limit

A frame MUST be a kind byte, a big-endian u32 length and the payload: a message of at most 1 MiB of JSON, or a byte
chunk of at most 64 KiB. An empty chunk keeps a byte stream alive. An end frame completes it.

#### Scenario: A byte stream
- **WHEN** an end sends a byte stream
- **THEN** it goes as chunks of at most 64 KiB, an empty chunk keeps it alive, and an end frame completes it
  [@test] crates/host-link/src/channel_test.rs (`the_frames_go_to_tls_in_one_write_per_full_buffer_and_at_a_flush`, `a_frame_over_its_limit_is_refused_at_its_sender_and_send_bytes_cuts_into_chunks`)
  [@test] crates/host-agent/tests/serve/follow.rs (`a_fetch_of_many_small_files_takes_few_tls_records`, `a_fetch_of_a_file_larger_than_a_frame_brings_it_whole`)

### Requirement: The link: A frame outside the protocol is a protocol error

A frame of an unknown kind, a frame over its limit, or a message that the protocol does not allow there MUST be a
protocol error.

#### Scenario: A frame over its limit or of an unknown kind
- **WHEN** an end reads a frame of an unknown kind, a frame over its limit, or a message that the protocol does not
  allow there
- **THEN** it is a protocol error
  [@test] crates/host-link/src/channel_test.rs (`a_frame_over_its_limit_or_of_an_unknown_kind_is_a_protocol_error`)

### Requirement: The link: A piece of output carries its bytes and its line end

`Reply::Output` and an event of `events.log` MUST carry one piece of one stream: a line without its line end, or a part
of a line. A part is at most 64 KiB, cut between two characters. `partial` MUST tell that no line end comes after the
piece. `base64` MUST hold the bytes of a piece that is not UTF-8, beside its lossy `text`.

#### Scenario: The JSON of a piece
- **WHEN** the agent sends a piece
- **THEN** it is `{"reply": "output", "stream", "text", "partial", "base64", "end"}`, with `partial` only when it is
  true and `base64` only for a piece that is not UTF-8
  [@test] crates/host-link/src/proto_test.rs (`a_piece_keeps_its_bytes_and_an_older_end_reads_it`, `a_request_and_a_reply_have_a_tagged_json_shape`)
  [@test] crates/host-agent/tests/serve/follow.rs (`a_follow_of_an_ended_run_gives_the_bytes_of_each_stream`)

#### Scenario: A follow from an offset inside a line
- **WHEN** a follow goes on from the offset after a partial piece, as after a lost connection
- **THEN** the next piece goes on with that line, and the client adds no line end between them
  [@test] crates/host-agent/tests/serve/follow.rs (`a_follow_of_an_ended_run_gives_the_bytes_of_each_stream`)
  [@test] crates/host-client/src/run_test.rs (`the_output_sink_gets_the_bytes_of_each_stream`)

#### Scenario: base64 that does not decode
- **WHEN** a piece has `base64` that does not decode
- **THEN** it is an error of the protocol, and the run refuses with `link`
  [@test] crates/host-link/src/proto_test.rs (`a_piece_keeps_its_bytes_and_an_older_end_reads_it`)
  [@test] crates/host-client/src/run_test.rs (`a_piece_whose_base64_does_not_decode_refuses_with_link`)

### Requirement: The link: A field that an older end ignores stays within the schema

A new field that an older end ignores MUST stay within schema 1, so `brd-host upgrade` takes the next binary over the
link. An older client MUST read a piece as a line: it ignores `partial` and `base64`. An older agent sends neither, so
each of its pieces MUST be a whole line. Only a client and an agent of this build or later keep every byte.

#### Scenario: An older client and an agent of this build
- **WHEN** a client of an older build reads a piece of an agent of this build
- **THEN** it reads `text`, ignores `partial` and `base64`, and writes a line end after each piece as before
  [@test] crates/host-link/src/proto_test.rs (`a_piece_keeps_its_bytes_and_an_older_end_reads_it`)

#### Scenario: A client of this build and an older agent
- **WHEN** a client of this build reads a piece of an agent of an older build, or `serve` of this build reads an event
  of an older supervisor
- **THEN** the piece is a whole line, and the hello of another build names `brd-host upgrade <alias>`
  [@test] crates/host-link/src/proto_test.rs (`a_piece_keeps_its_bytes_and_an_older_end_reads_it`)
  [@test] crates/host-agent/src/run_test.rs (`the_log_gives_complete_events_with_their_end_offsets`)
  [@test] crates/host-client/src/host_test.rs (`another_schema_refuses_and_another_build_runs_with_a_hint`)

### Requirement: The link: A pack names a run or a base, never a ref

`Request::Pack` MUST name its target as `{"run": "<id>"}` or `{"base": "<name>"}`, never a ref name. The agent lands
it as `refs/branch-deck/host/run/<id>` or `refs/branch-deck/host/base/<name>` (`lease_pool::host_refs`). `RunSpec`
has no ref.

#### Scenario: The target of a pack
- **WHEN** the client sends a pack
- **THEN** `Request::Pack` names `{"run": "<id>"}` or `{"base": "<name>"}`, and the agent lands it as
  `refs/branch-deck/host/run/<id>` or `refs/branch-deck/host/base/<name>`
- **AND** neither the request nor `RunSpec` carries a ref name
  [@test] crates/host-link/src/proto_test.rs (`a_pack_names_a_run_or_a_base_and_never_a_ref`)

### Requirement: The link: A run id and a base name are host ref names

A run id and a base name MUST have the rules of a host ref name: 1 to 128 characters of `A-Z a-z 0-9 . _ -`, the
first a letter or a digit, no `..`, no `.lock` at the end.

#### Scenario: A safe and an unsafe name
- **WHEN** a run id or a base name is checked
- **THEN** 1 to 128 characters of `A-Z a-z 0-9 . _ -` that start with a letter or a digit pass
- **AND** a name with `..` or `.lock` at the end is refused
  [@test] crates/host-link/src/proto_test.rs (`a_run_id_names_one_directory_and_one_ref`)
  [@test] crates/sync-utils/src/host_ref_name_test.rs (`a_host_ref_name_is_one_safe_component`)

### Requirement: The link: A refusal of the agent carries a code of the table

A refusal of the agent MUST be `{"reply": "refused", "code", "message"}` with a code of the table "Refusal codes". A
client that does not know the code MUST take it as `agent_error`, and the message names the code, so a code of a newer
build is no protocol error. A message MUST name the host of the agent as `<host>`, and the client MUST put its alias
there.

#### Scenario: A refusal of a known code
- **WHEN** the agent refuses a request
- **THEN** its reply is `{"reply": "refused", "code", "message"}` with a code of the table
  [@test] crates/host-link/src/refusal_test.rs (`a_refusal_prints_its_code_and_an_unknown_code_of_an_agent_is_an_agent_error`)

#### Scenario: A code of a newer build
- **WHEN** the reply names a code that the client does not know
- **THEN** the client takes it as `agent_error`, and the message names the code
  [@test] crates/host-link/src/refusal_test.rs (`a_refusal_prints_its_code_and_an_unknown_code_of_an_agent_is_an_agent_error`)

#### Scenario: A message that names the host
- **WHEN** a message of the agent names its own host as `<host>`, as in `brd-host follow <host> <run>`, which the agent
  cannot know the alias of
- **THEN** the client says it with its alias of the host: `brd-host follow studio <run>`
  [@test] crates/host-link/src/refusal_test.rs (`a_message_of_the_agent_gets_the_alias_of_the_client_for_its_host`)

### Requirement: The link: A connection that fails has one of four codes

A connection that fails MUST be `unreachable`, `untrusted`, `timed_out` or `link`.

#### Scenario: No agent on the port
- **WHEN** no agent listens on the port
- **THEN** the connection is `unreachable`
  [@test] crates/host-link/src/channel_test.rs (`a_port_without_an_agent_is_unreachable`)

#### Scenario: A silent agent
- **WHEN** the agent does not answer the handshake, or says nothing after it
- **THEN** the connection is `unreachable` at the deadline of the handshake, or the read is `timed_out` at its own
  deadline
  [@test] crates/host-link/src/channel_test.rs (`a_silent_agent_cuts_the_handshake_at_its_deadline`, `a_read_of_a_silent_agent_ends_at_its_deadline`)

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

#### Scenario: A heartbeat that goes out late
- **WHEN** a heartbeat of a request or of a follow goes out more than 30 s after it was due, as a `serve` that the
  host holds sends it
- **THEN** the log of the agent says `late heartbeats: <n> since the last line, the last the heartbeat of the follow of
  the run <run> by <client> went out <ms> ms late`, at most once a minute
  [@test] crates/host-agent/tests/serve/follow.rs (`a_heartbeat_that_goes_out_late_says_so_in_the_log_of_the_agent`)

### Requirement: The link: The handshakes of the agent have a deadline and a cap

A TLS handshake MUST have 3 s in all. The agent MUST take at most 128 handshakes at a time, 8 of one peer address, and
64 of an address whose client passed a handshake in the last hour.

#### Scenario: A slow handshake and a socket over the cap
- **WHEN** a handshake takes longer than 3 s, or a socket comes over the cap
- **THEN** the handshake is cut at the deadline, and the socket over the cap closes at once
  [@test] crates/host-agent/tests/serve/link.rs (`a_slow_handshake_is_cut_at_the_deadline_and_a_socket_over_the_cap_closes_at_once`)
  [@test] crates/host-agent/src/serve_test.rs (`a_peer_gets_its_own_cap_of_handshakes_within_the_total_cap`)

#### Scenario: The machine of the user
- **WHEN** a client of the allow list passed a handshake from an address, as each agent of one machine of the user does
  from its one address
- **THEN** that address gets 64 handshakes at a time for an hour from its last one that passed, and an address whose
  client never passed one keeps 8
  [@test] crates/host-agent/src/serve_test.rs (`an_address_whose_client_passed_a_handshake_gets_the_cap_of_a_trusted_peer_for_an_hour`)

### Requirement: The link: A write of the client after the hello has the read deadline

After the hello, each write of the client MUST have the read deadline, so a large pack to a slow reader does not fail
at the short connect deadline.

#### Scenario: A large pack to a slow reader
- **WHEN** the client connects to an agent and writes a large pack, which waits for the reads of the agent
- **THEN** each write after the hello has the read deadline, not the connect deadline, and the pack comes whole
  [@test] crates/host-client/src/run_test.rs (`after_its_hello_a_connection_writes_with_the_read_deadline_and_a_large_pack_comes_whole`)

### Requirement: The link: A connection that Local Network privacy refuses goes through nc

On macOS a connection that Local Network privacy refuses (`EHOSTUNREACH`) MUST go again through `/usr/bin/nc`, which
the client starts responsible for itself. The client MUST read the stdout and write the stdin of `nc` as the connection,
and the end of the connection MUST end `nc`. TLS stays end to end.

#### Scenario: A refused connection
- **WHEN** a connection on macOS fails with `EHOSTUNREACH`
- **THEN** it goes again through `/usr/bin/nc`, which the client starts responsible for itself
- **AND** the relay carries the handshake and the frames over the pipes of `nc`, so TLS stays end to end
  [@test] crates/host-link/src/channel_test.rs (`a_relayed_connection_carries_the_handshake_and_the_frames`)
  [@test] crates/host-link/src/relay_test.rs (`the_relay_carries_bytes_both_ways_and_ends_with_the_peer`, `local_network_privacy_is_a_cause_only_of_host_unreachable_on_a_local_address_that_the_relay_cannot_pass`)
  [@test] crates/host-link/src/disclaim_test.rs (`a_disclaimed_child_gets_its_arguments_and_its_pipes`, `a_command_that_changes_the_environment_is_refused`)

### Requirement: The link: The process remembers an address that takes the relay

The process MUST remember the address that Local Network privacy refused, so its next connection takes the relay at
once.

#### Scenario: A second connection to a refused address
- **GIVEN** a connection to an address that Local Network privacy refused
- **WHEN** the process connects to that address again
- **THEN** the connection takes the relay at once
  [@test] crates/host-link/src/channel_test.rs (`a_remembered_refusal_of_an_address_takes_the_relay_at_once`)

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

### Requirement: The link: The runs of one run are a field that an older agent ignores

`Request::Runs` MUST take an optional `run`, which an agent of the feature `estimate` MUST answer with that run alone. An
older agent ignores the field and answers every run, so a client MUST find its run in the list either way.

#### Scenario: The runs of one run
- **WHEN** a wait asks for the state of its run
- **THEN** it sends `{"request": "runs", "run": "<run>"}`, which an agent of the build before reads as the request of
  every run
- **AND** the request of every run keeps its shape, `{"request": "runs"}`
  [@test] crates/host-link/src/proto_test.rs (`the_runs_of_one_run_are_an_optional_field_that_an_older_agent_ignores`)

### Requirement: The bundle: brd-host is a binary of its own

`brd-host` MUST be a binary of its own: neither `brd` nor the app binary links a crate of the remote runs, so the app
binary does not grow (the architecture test, `crates/bd-cli/src/architecture_test.rs`).

#### Scenario: The crates of the binaries
- **WHEN** `brd` or the app binary is built
- **THEN** it links no crate of the remote runs

### Requirement: The bundle: The release build of the app on macOS and Linux carries brd-host

The release build of the app MUST carry it beside the app binary: as `BranchDeck.app/Contents/MacOS/brd-host` on macOS,
as `/usr/bin/brd-host` in the deb and rpm packages on Linux. The Tauri config `src-tauri/tauri.macos-bd-host.conf.json`
or `src-tauri/tauri.linux-bd-host.conf.json` names it as `externalBin`, and its build command
(`scripts/build-bd-host.mjs`) builds it for the target triple of the build. CI and `pnpm install-app` pass that
config with `--config`.

#### Scenario: A release build on macOS
- **WHEN** CI or `pnpm install-app` builds the app on macOS with `--config src-tauri/tauri.macos-bd-host.conf.json`
- **THEN** `scripts/build-bd-host.mjs` builds `brd-host` for the target triple of the build
- **AND** the bundle has it as `BranchDeck.app/Contents/MacOS/brd-host`

#### Scenario: A release build on Linux
- **WHEN** CI builds the app on Linux with `--config src-tauri/tauri.linux-bd-host.conf.json`
- **THEN** `scripts/build-bd-host.mjs` builds `brd-host` for the target triple of the build
- **AND** the deb and rpm packages have it as `/usr/bin/brd-host`, without the target triple in its name

### Requirement: The bundle: The config of brd-host is not the platform config of every build

The config that names `brd-host` MUST NOT be `tauri.macos.conf.json` or `tauri.linux.conf.json`, because Tauri merges
that file into every build of its platform, `cargo build` of the app too, and that build then needs the binary first.
The Windows build keeps its own config for `brd.exe`.

#### Scenario: A build of the app without the config
- **WHEN** `cargo build` builds the app on macOS or Linux
- **THEN** it does not need `brd-host` first
- **AND** the Windows build keeps its own config for `brd.exe`

### Requirement: The bundle: brd install links brd-host to the binary that the app carries

`brd install` MUST link `~/.local/bin/brd-host` to that binary ([Agent CLI](../agent-cli/spec.md), "`brd install`").
An AppImage MUST get no link, because its `brd-host` is in the mount, which goes when the app quits.

#### Scenario: An install from the app bundle
- **WHEN** `brd install` runs from the app bundle on macOS, or from the deb or rpm package on Linux
- **THEN** `~/.local/bin/brd-host` links to the `brd-host` beside the app binary
  [@test] crates/bd-cli/src/install_test.rs (`install_links_the_brd_host_of_the_app_bundle_and_keeps_a_binary_there`)

#### Scenario: An install from an AppImage
- **WHEN** `brd install` runs from an AppImage
- **THEN** `~/.local/bin/brd-host` is no symlink
  [@test] crates/bd-cli/src/install_test.rs (`install_links_to_the_appimage`)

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

### Requirement: The files: Each line of the log of the agent starts with its local time

Each line that `serve`, a supervisor or the watchdog writes to the log of the agent (`~/Library/Logs/brd-host.log`) and
to `supervisor.log` MUST start with the local time of the host to the millisecond, `2026-11-19 07:10:02.123`, and MUST
reach the file in one write, so a stall of a run can be set against the other lines and the system log, and the lines of
several processes never mix.

#### Scenario: A line of the log
- **WHEN** the agent writes a line to its log
- **THEN** the line is `<yyyy-mm-dd hh:mm:ss.mmm> brd-host: <message>`, or `… brd-host supervise <run>: <message>` for a
  line of a supervisor after the end of its run
  [@test] crates/host-agent/src/log_test.rs (`a_line_of_the_log_starts_with_the_local_time_to_the_millisecond`, `a_panic_after_the_end_of_a_run_reaches_the_log_of_the_agent_with_the_id_of_the_run`)
  [@test] crates/host-agent/tests/serve.rs (`the_give_back_of_a_forgotten_run_writes_its_lines_to_the_log_of_the_agent`)

### Requirement: The files: The directories and files of brd-host are private

Each directory that brd-host makes MUST have the mode 0700, and each file 0600. A removal and a rename MUST go
through `sync_utils::fs_retry`.

#### Scenario: A new directory and a new file
- **WHEN** brd-host makes a directory or a file
- **THEN** the directory has the mode 0700, and the file 0600
  [@test] crates/host-agent/tests/serve/system.rs (`the_files_of_the_agent_are_private`)
  [@test] crates/lease-pool/src/host_turn_test.rs (`the_table_of_the_turn_is_private`)

### Requirement: The files: A host file without via is a host over TCP

A host file without `via` MUST read as `"via": "tcp"`, and the client MUST write a host file of `tcp` without the field,
so the file of a host over TCP keeps its shape for every build. An unknown `via` MUST be `bad_host_file`.

#### Scenario: A host file of a build before via
- **WHEN** the client reads a host file without `via`
- **THEN** it reaches the host over TCP, and a later write of the file has no `via`
- **AND** a host file of `"via": "ssh"` reads back as it was written
  [@test] crates/host-client/src/config_test.rs (`a_host_file_without_via_reads_as_tcp_and_only_ssh_is_written`)

### Requirement: The files: The records and patches of old runs go

A record, a host, a patch, a log, an end and a lock of a run older than 7 days MUST go at the next run, wait or fetch of the
checkout.

#### Scenario: A record older than 7 days
- **GIVEN** a run record, a host, a patch, a log, an end and a lock of the checkout older than 7 days
- **WHEN** the next run, wait or fetch of the checkout starts
- **THEN** they go
  [@test] crates/host-client/src/record_test.rs (`a_run_record_names_what_a_fetch_takes_and_old_records_go`)

### Requirement: run: The command line of run

`brd-host run` MUST take the alias of a host or the name of a set of hosts, the options of its synopsis and, after `--`, the command with its
arguments. `--fetch` MUST be repeatable, `--nice` MUST take 0 to 19, `--max` and `--max-queue` a duration as `brd-host
wait` takes it, and `--cwd` MUST come only with `--no-repo`.

#### Scenario: The synopsis of run
- **WHEN** a caller runs `brd-host run`
- **THEN** it takes this command line

```sh
brd-host run <alias|set> [--no-repo [--cwd <dir>]] [--head | --commit <rev>] [--apply] [--fetch <dir>]... [--no-outputs] [--heavy] [--exclusive]
                  [--measure-as <class>] [--group <group>] [--priority high|normal|low] [--nice <0-19>] [--repo <path>]
                  [--affinity <key>] [--no-pin] [--max <duration>] [--max-queue <duration>] [--artifacts <dir|manifest>]
                  [--expect-commit <commit>] [--run-id <id>] [--report-fd <n>] -- <command> <args>
brd-host snapshot
```

### Requirement: run: The working tree ships as one commit

`run` MUST ship the working tree: HEAD plus the tracked and untracked changes that git does not ignore, as one commit
(`git_ops::host_client::working_tree_commit`). The index, the files and the refs of the checkout MUST stay as they
are, and no ref names the commit.

#### Scenario: A run of a checkout with changes
- **GIVEN** a checkout with tracked and untracked changes
- **WHEN** `run` ships it
- **THEN** HEAD and the changes that git does not ignore go as one commit
- **AND** the index, the files and the refs of the checkout stay as they are, and no ref names the commit
  [@test] crates/host-client/src/run_test.rs (`the_working_tree_ships_as_one_commit_and_the_same_tree_sends_no_pack`)

### Requirement: run: The same tree on the same HEAD is the same commit

The author and the committer of that commit MUST be `bd-host <bd-host@bd-host.invalid>` at the date of the
committer of HEAD, and its message names HEAD. So the same tree on the same HEAD is the same commit, and a second run
of it sends no pack.

#### Scenario: A second run of the same tree
- **GIVEN** a run of a tree on a HEAD
- **WHEN** a second run ships the same tree on the same HEAD
- **THEN** it is the same commit, and the second run sends no pack
  [@test] crates/host-client/src/run_test.rs (`the_working_tree_ships_as_one_commit_and_the_same_tree_sends_no_pack`)

### Requirement: run: With --head a run ships the committed HEAD of a clean checkout

With `--head`, `run` MUST ship the committed HEAD and refuse a checkout with tracked or untracked changes
(`local_changes`, exit 75).

#### Scenario: --head on a checkout with local changes
- **WHEN** `run --head` starts in a checkout with tracked or untracked changes
- **THEN** it refuses with `local_changes`, exit 75
  [@test] crates/host-client/src/run_test.rs (`head_refuses_a_checkout_with_local_changes`)

### Requirement: run: With --commit a run ships an arbitrary commit without scanning the working tree

With `--commit <rev>`, `run` MUST peel `<rev>^{commit}` and ship that commit without scanning the working tree, reading
`.branchdeck.toml` and `heavy` scripts from that commit's tree. Incompatible flags (`--head`, `--apply`, `--no-repo`,
`--expect-commit`) and empty revisions MUST refuse with `usage` (exit 2), and unknown or non-commit revisions with
`git_failed` (exit 75).

#### Scenario: --commit resolves revisions from a dirty working tree and reads target commit config
- **WHEN** `run --commit <rev>` starts in a checkout with tracked and untracked changes, naming a SHA, short SHA, ref,
  or annotated tag
- **THEN** it resolves `<rev>^{commit}` without running `git status`, ships that commit, and reads `.branchdeck.toml`
  and any script inspected for `heavy` from that commit's tree
  [@test] crates/git-ops/src/host_client_test.rs (`snapshot_commit_resolves_revisions_without_scanning_a_dirty_working_tree`)
  [@test] crates/host-client/src/run_test.rs (`commit_option_ships_arbitrary_commit_from_dirty_tree_reads_its_config_and_refuses_conflicts`)

#### Scenario: --commit refuses incompatible flags and invalid revisions
- **WHEN** `--commit` is combined with `--head`, `--apply`, `--no-repo`, or `--expect-commit`, or given an empty
  revision, or given an unknown/non-commit revision
- **THEN** incompatible flags and empty revisions refuse with `usage` (exit 2), and unknown or non-commit revisions
  refuse with `git_failed` (exit 75)
  [@test] crates/host-client/src/run_test.rs (`commit_option_ships_arbitrary_commit_from_dirty_tree_reads_its_config_and_refuses_conflicts`)
  [@test] crates/bd-host/src/cli_test.rs (`commit_flag_parses_disables_working_tree_and_refuses_incompatible_flags`)

### Requirement: run: With --run-id a run uses a caller-chosen id for idempotent starts

With `--run-id <id>`, `run` MUST validate `<id>` by `is_run_id`, refuse invalid ids and host sets with `usage` (exit 2),
and send `<id>` as `RunSpec::run`. On a duplicate id (`run_exists`, exit 75), `run` MUST report `run: "<id>"` in
`RunReport` and MUST neither overwrite existing local run files nor leave new local records behind. On a lost `Start`
reply, it MUST NOT send `Cancel` and MUST exit 255 with `run: "<id>"`.

#### Scenario: --run-id starts with the chosen id and deduplicates repeats without clobbering local files
- **WHEN** `run --run-id <id>` starts a run on a host, and a second `run --run-id <id>` targets the same host
- **THEN** the first run sends `<id>` as `spec.run` and writes local run files only after `Start` succeeds
- **AND** the second run refuses with `run_exists` (exit 75) with `run: "<id>"` in `RunReport`, leaving any existing
  `<id>.json`, `<id>.host`, `<id>.end.json`, and client origin untouched and creating no local record if none existed
  [@test] crates/host-client/src/run_test.rs (`run_id_option_sets_spec_run_validates_format_and_preserves_local_files_on_run_exists`)

#### Scenario: --run-id refuses invalid ids and host sets with usage
- **WHEN** `--run-id` is invalid (`!is_run_id`) or passed to a host set
- **THEN** `run` refuses with `usage` (exit 2) before contacting the host and writes `RunReport` to `--report-fd`
  [@test] crates/host-client/src/run_test.rs (`run_id_option_sets_spec_run_validates_format_and_preserves_local_files_on_run_exists`)
  [@test] crates/bd-host/src/cli_test.rs (`run_id_flag_parses_validates_format_and_reports_usage_on_report_fd`)

#### Scenario: Lost Start reply with --run-id does not cancel the run and exits 255
- **WHEN** `run --run-id <id>` sends `Request::Start` and the reply is lost due to a link drop or timeout
- **THEN** the client does not send `Request::Cancel`, exits 255 (`Refused`), and populates `run: "<id>"` in `RunReport`
  so the caller can probe with `wait` or retry `run --run-id`
  [@test] crates/host-client/src/run_test.rs (`run_id_lost_start_reply_does_not_cancel_and_exits_refused`)

### Requirement: run: The client asks the host which commits it has

The client MUST ask the host which commits it has (`Have`): the shipped commit (HEAD or `--commit`) and its first-parent
ancestors at the distances 1, 2, 4 … 16 first, then up to 65536 only when the host has none of them, and its merge bases
with `origin/master`, `master`, `origin/main` and `main`.

#### Scenario: A host without a near commit
- **WHEN** the host has none of the commit and its ancestors at the distances 1, 2, 4 … 16
- **THEN** the client asks again with the ancestors up to 65536 and the merge bases with `origin/master`, `master`,
  `origin/main` and `main`
  [@test] crates/host-client/src/run_test.rs (`a_host_without_a_near_commit_gets_the_far_candidates_then_refuses_behind`)
  [@test] crates/git-ops/src/host_client_test.rs (`candidates_finds_merge_bases_for_origin_main_and_main`)

### Requirement: run: A host without a candidate commit refuses the run with behind

A host that has none of the candidate commits MUST refuse the run with `behind` (exit 75), and the message gives the
commit count of the history.

#### Scenario: A host that has none of the candidates
- **WHEN** the host has none of the far candidates either
- **THEN** it refuses the run with `behind`, exit 75, and the message gives the commit count of the history
  [@test] crates/host-client/src/run_test.rs (`a_host_without_a_near_commit_gets_the_far_candidates_then_refuses_behind`)

### Requirement: run: The steps of a run come in their order

The order of a run MUST be: the commit and `Have`; the run record; `Start`; `Follow` beside the other steps; the pack
on a connection of its own, with an empty chunk every 15 s while it builds; the base sync; `Fetch` and `Forget`; with
`--apply`, the apply of the patch. Up to `Start`, nothing runs on the host.

#### Scenario: A run from its commit to its fetch
- **WHEN** a run goes through
- **THEN** the commit and `Have`, the run record, `Start`, `Follow`, the pack, the base sync, `Fetch` and `Forget`
  come in this order, and with `--apply` the apply of the patch comes last
  [@test] crates/host-client/src/run_test.rs (`a_run_starts_follows_packs_syncs_the_base_and_fetches_in_order`)

#### Scenario: A pack that takes long to build
- **WHEN** the pack builds for longer than 15 s
- **THEN** its connection gets an empty chunk every 15 s
  [@test] crates/host-client/src/run_test.rs (`the_pack_builds_after_the_start_and_keeps_its_connection_alive`)

### Requirement: run: The base syncs once per run after the pack

The base sync MUST send the local `origin/master`, else `master`, else `origin/main`, else `main`, once per run after
the pack. A failure of the base sync MUST be only one warning line.

#### Scenario: The base of a run
- **WHEN** the pack of a run went
- **THEN** the base sync sends the local `origin/master`, else `master`, else `origin/main`, else `main`, once
  [@test] crates/host-client/src/run_test.rs (`a_run_starts_follows_packs_syncs_the_base_and_fetches_in_order`)
  [@test] crates/git-ops/src/host_client_test.rs (`candidates_finds_merge_bases_for_origin_main_and_main`)

#### Scenario: A failed base sync
- **WHEN** the base sync fails
- **THEN** it is one warning line, and the run goes on

### Requirement: run: A failed pack cancels the run

A failed pack MUST cancel the run, stop the follow and refuse with the code of the pack. The message says whether the
cancel came. A connection that breaks during the pack MUST refuse with `link` or `timed_out` (exit 75).

#### Scenario: The agent refuses the pack
- **WHEN** the pack fails
- **THEN** the client cancels the run, stops the follow and refuses with the code of the pack
- **AND** the message says whether the cancel came
  [@test] crates/host-client/src/run_test.rs (`a_failed_pack_cancels_the_run_and_refuses_with_its_code`)

#### Scenario: The link breaks during the pack
- **WHEN** the connection breaks during the pack
- **THEN** the client cancels the started run and refuses with `link` or `timed_out` (exit 75)
  [@test] crates/host-client/src/run_test.rs (`a_link_lost_during_the_pack_cancels_the_started_run_with_a_link_refusal`)

### Requirement: run: --artifacts sends the prebuilt files that the host lacks

`run --artifacts <path>` MUST take a directory, whose content is the set, or a manifest, a JSON array of `{"path",
"file"}`, each file or directory relative to the manifest. The client MUST hash each file by its SHA-256 before the start
and send beside the pack only the objects that the host lacks (`HaveObjects`), each once in a zstd stream. A set has no
limit of its size or count. A path that is neither, or a set that cannot be read or laid out, MUST refuse with `usage`.

#### Scenario: A run of a set whose host has some objects
- **WHEN** a run of a set of two binaries of one content and a file that the host has goes
- **THEN** the start carries the set, the client asks for the objects once and sends the binary alone, and the phases
  of the client are `hash` first and `objects`
- **AND** to a host that has every object it sends none
  [@test] crates/host-client/src/run_test.rs (`a_run_of_an_artifact_set_sends_only_the_objects_that_the_host_lacks`)
  [@test] crates/host-client/src/artifacts_test.rs (`a_manifest_names_the_files_of_the_set_and_each_gets_its_sha256`)

#### Scenario: The command of a run of artifacts
- **WHEN** `brd-host run <alias> --artifacts <manifest> -- <command>` runs a tool of the set
- **THEN** the command finds the tool under `$BD_HOST_ARTIFACTS` and runs it, and a second run of it sends no object
  [@test] crates/bd-host/tests/cli.rs (`a_run_of_artifacts_finds_them_on_the_host_and_another_tree_refuses_with_tree_changed`)

#### Scenario: A directory
- **WHEN** `brd-host run <alias> --artifacts <directory>` goes, or a manifest names a directory
- **THEN** the command finds its whole content at the root of `$BD_HOST_ARTIFACTS`, or below the path of its entry, with
  its links as they are, never followed, its executable bits and its empty directories
- **AND** a run after an edit of one file sends that file and the listing alone
  [@test] crates/bd-host/tests/cli.rs (`a_run_of_a_directory_finds_its_content_with_its_links_and_an_edit_sends_one_file`)
  [@test] crates/host-client/src/artifacts_test.rs (`a_directory_is_a_set_with_its_links_and_empty_directories`)

#### Scenario: Many small files
- **WHEN** the host lacks many small objects of a set and its agent has the feature `artifact_trees`
- **THEN** the start names the listing of the set alone, the listing goes before the objects, and the small objects share
  a stream
- **AND** an agent without the feature gets the set in the start and one object a stream
  [@test] crates/host-client/src/run_test.rs (`an_agent_of_artifact_trees_gets_the_listing_first_and_the_small_objects_in_one_stream`)
  [@test] crates/host-client/src/artifacts_test.rs (`small_objects_share_a_parcel_and_an_older_agent_gets_one_at_a_time`)

#### Scenario: A long upload
- **WHEN** the upload of the objects takes longer than 10 s
- **THEN** a line every 10 s says how much of it went
  [@test] crates/host-client/src/run_test.rs (`a_long_upload_of_an_artifact_set_says_how_far_it_is`)

#### Scenario: A file that changes during the upload
- **WHEN** a file of the set is not as its hash found it when the upload reads it
- **THEN** the upload ends with an error that names the file, and the store gets no part of its stream
  [@test] crates/host-client/src/artifacts_test.rs (`the_contents_of_a_parcel_end_with_an_error_at_a_file_that_changed`)

#### Scenario: A manifest of another shape
- **WHEN** the manifest is no JSON array of `{"path", "file"}`, names a file that cannot be read, a path outside the set
  or one path twice
- **THEN** the run refuses with `usage`, and nothing goes to the host
  [@test] crates/host-client/src/artifacts_test.rs (`a_manifest_of_another_shape_or_a_missing_file_refuses_with_usage`)

#### Scenario: A measurement holds the files back
- **WHEN** the agent has the feature `artifact_hold`
- **THEN** the client asks `TakesFiles` after the start and sends no file before its answer; after 2 s it says once that
  the files go once no measurement holds the host
- **AND** a call whose `--max` ends in that wait cancels the run and refuses with `slot_timeout` (75): nothing ran
  [@test] crates/host-client/src/run_test.rs (`a_measurement_holds_the_files_back_and_the_max_of_the_call_ends_that_wait`)

### Requirement: run: A run of artifacts goes only to an agent that takes its set and to a host that runs its binaries

A run of `--artifacts` MUST refuse before the start, exit 75, with `predates` an agent that cannot take its set, so no
older agent runs the command without the files, and with `platform` a host that runs none of the native binaries (Mach-O,
ELF) of the set while the client does. In a set of hosts a member that does not fit MUST take no such run, the first one
neither; when none fits, the run MUST refuse with the code of the first member.

#### Scenario: An older agent and another platform
- **WHEN** a run of an artifact set goes to an agent without the feature `artifacts`, or to one of another system or
  processor than its binaries
- **THEN** it refuses with `predates` or `platform`, exit 75, and the host got no start and no object
  [@test] crates/host-client/src/run_test.rs (`a_run_of_an_artifact_set_refuses_an_older_agent_and_another_platform_before_the_start`)
  [@test] crates/host-client/src/artifacts_test.rs (`only_an_agent_of_the_features_of_the_set_takes_it`)

#### Scenario: Data for a host of another platform
- **WHEN** a set without native binaries goes to a host of another system or processor, or one that has binaries of that
  host too
- **THEN** the run goes there
  [@test] crates/host-client/src/artifacts_test.rs (`a_set_goes_to_another_platform_unless_its_binaries_run_only_here`, `a_native_binary_names_its_platforms_by_its_header`)

#### Scenario: A set that an older agent cannot take
- **WHEN** a set of a link, of a file over 2 GiB or of more than 4096 files goes to an agent without `artifact_trees`
- **THEN** the run refuses with `predates`, which says why and names `brd-host upgrade <alias>`
  [@test] crates/host-client/src/artifacts_test.rs (`only_an_agent_of_the_features_of_the_set_takes_it`)
  [@test] crates/host-link/src/proto_test.rs (`a_set_of_any_size_can_be_laid_out_and_names_why_an_older_agent_cannot_take_it`)

#### Scenario: A set whose members do not fit
- **WHEN** a run of an artifact set goes to a set of hosts
- **THEN** a member that does not fit takes no run, the first one neither, and the line of the plan says why
- **AND** a set where none fits starts nothing and refuses with the `predates` or `platform` of its first member
  [@test] crates/host-client/src/choose_test.rs (`a_member_unfit_for_an_artifact_set_takes_no_run_of_one_the_first_neither`, `a_run_of_an_artifact_set_to_a_set_that_no_member_fits_refuses_with_the_first_one`)

### Requirement: run: --expect-commit refuses a run of another tree with tree_changed

`run --expect-commit <commit>` MUST compare the commit that the run ships with the one named and refuse another one with
`tree_changed`, exit 75, before it asks the host anything, so artifacts built of one tree never run with the sources of
another.

#### Scenario: A change after the snapshot
- **WHEN** a run of `--expect-commit` of the commit of `brd-host snapshot` goes, then the tree changes and the same run
  goes again
- **THEN** the first one runs, and the second refuses with `tree_changed`, exit 75, and nothing went to the host
  [@test] crates/host-client/src/run_test.rs (`a_run_of_another_tree_than_its_expected_commit_refuses_with_tree_changed`)
  [@test] crates/bd-host/tests/cli.rs (`a_run_of_artifacts_finds_them_on_the_host_and_another_tree_refuses_with_tree_changed`)

### Requirement: run: A run goes to the repository of the same name

The run MUST go to the repository of the same name as the local one beside the repository of the host file, else to
the one of the host file. `--repo` names another one.

#### Scenario: A repository of the same name beside the one of the host file
- **WHEN** the host has a repository of the same name as the local one beside the repository of the host file
- **THEN** the run goes to it, else to the one of the host file
  [@test] crates/host-client/src/run_test.rs (`the_repository_of_a_run_is_the_one_of_the_same_name_beside_the_host_file`)

#### Scenario: --repo
- **WHEN** `run` has `--repo <path>`
- **THEN** the run goes to that repository

### Requirement: run: The affinity of a run names its lend and its base

`--affinity` SHALL name the affinity of the lend, by default `checkout-<12 hex>` of the local checkout path. The base
of the pack MUST go to `base:<affinity>`.

#### Scenario: A run without --affinity
- **WHEN** `run` has no `--affinity`
- **THEN** the affinity of the lend is `checkout-<12 hex>` of the local checkout path
- **AND** the base of the pack goes to `base:<affinity>`

### Requirement: run: The niceness of a run is 0 for a heavy run and 10 for another by default

`--nice` SHALL be, by default, 0 for a heavy run, whose heavy turn reserved the cores of its command, and 10 for a run
that is not heavy or whose agent predates heavy turns: the niceness of the prepare steps and the command. A named
`--nice` MUST win whatever the weight.

#### Scenario: A run without --nice
- **WHEN** `run` has no `--nice`
- **THEN** the prepare steps and the command of a heavy run run with the niceness 0, and of another run with the
  niceness 10
- **AND** a heavy run to an agent that predates heavy turns runs with the niceness 10, as it gets no turn
- **AND** a run with `--nice` runs with its niceness, heavy or not
  [@test] crates/host-client/src/run_test.rs (`a_heavy_run_without_a_niceness_runs_at_0_and_a_light_one_at_10`)

### Requirement: run: --no-outputs leaves the outputs of [host] alone

`--no-outputs` MUST leave the outputs of `[host]` alone.

#### Scenario: A run with --no-outputs
- **WHEN** `run` has `--no-outputs`
- **THEN** the outputs of `[host]` are left alone: none comes back, and no local copy is replaced

### Requirement: run: --fetch brings back the new entries of a directory

`--fetch <dir>` (repeatable) MUST bring back the new entries of `<dir>`, relative to the slot root.

#### Scenario: A run with --fetch
- **WHEN** `run` has one or more `--fetch <dir>`
- **THEN** the new entries of each `<dir>`, relative to the slot root, come back

### Requirement: run: A heavy run is heavy by --heavy or by heavy of [host] of its commit

A run MUST be heavy with `--heavy`, else when a pattern of `heavy` of `[host]` of the shipped commit matches its
command, and its `Start` MUST carry `heavy`. Its line MUST say why it is heavy. An agent without the feature `heavy`
MUST get no run of a commit whose `[host]` has `heavy`: the client refuses before the start.

#### Scenario: A heavy run
- **WHEN** a run starts with `--heavy`, or the first pattern of `heavy` that matches its command is `<pattern>`
- **THEN** its `Start` has `"heavy": true`, and after the line of the run comes `brd-host: a heavy run by --heavy: on
  <alias> it waits until the cores that its command used before are free beside the other heavy runs, or the whole
  host without a measure`, or `by `<pattern>` of [host]`
- **AND** a run whose command no pattern matches and that has no `--heavy` is no heavy run, and its `Start` has no
  `heavy`
  [@test] crates/host-client/src/run_test.rs (`a_run_is_heavy_by_a_pattern_of_its_commit_or_by_heavy_and_says_why`)
  [@test] crates/bd-host/src/cli_test.rs (`the_command_line_of_bt_gives_niceness_0_and_no_outputs`)
  [@test] crates/host-link/src/proto_test.rs (`a_heavy_run_and_the_heavy_turn_are_optional_fields_within_the_schema`)

#### Scenario: An agent without the feature heavy
- **WHEN** a `--heavy` run of a commit without `heavy` in `[host]` starts on an agent whose hello has no feature `heavy`
- **THEN** the client says `brd-host: the agent on <alias> predates heavy runs, so this one runs beside the others:
  `brd-host upgrade <alias>` sends this build`, and the run goes on as one that is not heavy
  [@test] crates/host-client/src/run_test.rs (`a_run_is_heavy_by_a_pattern_of_its_commit_or_by_heavy_and_says_why`)

#### Scenario: A commit with heavy and an agent without the feature
- **WHEN** a run, heavy or not, of a commit whose `[host]` has `heavy`, even empty, starts on an agent whose hello has no
  feature `heavy`, which would refuse every run of that commit
- **THEN** the client refuses before `Start` with `bad_config` (exit 75): `the agent on <alias> predates `heavy` of
  [host] of .branchdeck.toml, so it refuses every run of this commit: `brd-host upgrade <alias>` sends this build`
  [@test] crates/host-client/src/run_test.rs (`a_commit_with_heavy_on_an_agent_before_heavy_runs_refuses_before_the_start`)
  [@test] crates/host-link/src/config_test.rs (`the_known_keys_are_the_fields_of_serde_and_heavy_needs_its_feature`)

### Requirement: run: An exclusive run is a measurement that holds a quiet host

`--exclusive` MUST make a run heavy and exclusive: a measurement such as an A/B or a benchmark, never an ordinary
check. Its `Start` MUST carry `heavy` and `exclusive`, and its line MUST say what it waits for and what it holds. An
agent without the feature `exclusive` would run it beside the others, so the client MUST refuse before the start.

#### Scenario: An exclusive run
- **WHEN** a run starts with `--exclusive`
- **THEN** its `Start` has `"heavy": true` and `"exclusive": true`, and after the line of the run comes `brd-host: an
  exclusive run by --exclusive: on <alias> it waits for a quiet host without another heavy run, and while it runs no
  heavy run is admitted and each new run that is not heavy waits for its end`
  [@test] crates/host-client/src/run_test.rs (`an_exclusive_run_is_a_heavy_one_and_an_agent_before_it_refuses_before_the_start`)
  [@test] crates/bd-host/src/cli_test.rs (`the_command_line_of_bt_gives_niceness_0_and_no_outputs`)

#### Scenario: An agent without the feature exclusive
- **WHEN** an exclusive run starts on an agent whose hello has no feature `exclusive`
- **THEN** the client refuses before `Start` with `bad_config` (exit 75): `the agent on <alias> predates exclusive runs,
  so it would run this measurement beside the others: `brd-host upgrade <alias>` sends this build`
  [@test] crates/host-client/src/run_test.rs (`an_exclusive_run_is_a_heavy_one_and_an_agent_before_it_refuses_before_the_start`)

### Requirement: run: --measure-as gives a run the measures of a class

`--measure-as <class>` MUST make a run heavy whose measures the host reads and keeps by the class, not by the command,
so a command whose text changes every run gets a measure. Its `Start` MUST carry `heavy` and `measure_as`. An agent
without the feature `measure_as` would measure the run by its command, so the client MUST refuse before the start.

#### Scenario: A run of a class
- **WHEN** a run starts with `--measure-as <class>`
- **THEN** its `Start` has `"heavy": true` and `"measure_as": "<class>"`, and after the line of the run comes `brd-host: a
  heavy run by --measure-as: on <alias> it waits until the cores that the runs of the class <class> used before are free
  beside the other heavy runs, or the whole host without a measure`
- **AND** a run without it has no `measure_as`, and its measures are those of its command
  [@test] crates/host-client/src/run_test.rs (`a_run_of_a_class_is_heavy_and_an_agent_before_it_refuses_before_the_start`)
  [@test] crates/bd-host/src/cli_test.rs (`measure_as_names_the_class_of_the_measures`)
  [@test] crates/host-link/src/proto_test.rs (`the_class_of_the_measures_is_an_optional_field_of_a_start_and_an_estimate`)

#### Scenario: The key of the measures of a class
- **WHEN** the host keeps or reads the measures of a run of a class
- **THEN** their key is the SHA-256 of the words `<measure-as>` and `<class>` (`host_link::heavy::measure_key`), whatever
  the command, its environment and its fetch directories, so no command has the key of a class
- **AND** the admission, the record of a measure, the estimate, the queue record and the history of the run all take
  that key
  [@test] crates/host-link/src/heavy_test.rs (`the_measure_key_of_a_class_is_of_the_class_alone`)

#### Scenario: An agent without the feature measure_as
- **WHEN** a run of `--measure-as` starts on an agent whose hello has no feature `measure_as`
- **THEN** the client refuses before `Start` with `bad_config` (exit 75): `the agent on <alias> predates --measure-as,
  so it would measure this run by its command and give it the whole host every time: `brd-host upgrade <alias>` sends
  this build`
  [@test] crates/host-client/src/run_test.rs (`a_run_of_a_class_is_heavy_and_an_agent_before_it_refuses_before_the_start`)

#### Scenario: A class that no name may be
- **WHEN** `--measure-as` names a class of other than 1 to 128 letters, digits, `.`, `_` and `-`, the first a letter or
  a digit, such as `gate/2`
- **THEN** the client refuses with `usage` (exit 2) before it asks the host anything, and an agent refuses such a start
  or estimate with `bad_request`
  [@test] crates/host-client/src/run_test.rs (`a_run_of_a_class_is_heavy_and_an_agent_before_it_refuses_before_the_start`)
  [@test] crates/host-agent/tests/serve/heavy.rs (`runs_of_a_class_share_its_measure_whatever_their_command`)

### Requirement: run: --group names the group of a run in the heavy queue

`--group <group>`, else `BRD_HOST_GROUP` when it is not empty, else the live session that holds the lease of the
checkout, MUST name the group of a run in the heavy queue, else its affinity, and its `Start` and `Estimate` MUST carry
it as `group`. An agent without the feature `group` MUST get no `group`: it queues the run first come first, so the
client does not refuse, and a heavy run says so.

#### Scenario: A run of a group
- **WHEN** a run starts with `--group <group>`, or with `BRD_HOST_GROUP=<group>` set once by an orchestrator for all its
  agents
- **THEN** its `Start` and its `Estimate` have `"group": "<group>"`, the flag over the variable
- **AND** a run without either, or with an empty variable, takes the default group of its checkout (below)
  [@test] crates/bd-host/src/cli_test.rs (`group_names_the_group_of_the_run_by_the_flag_or_the_environment`)
  [@test] crates/host-client/src/run_test.rs (`a_run_of_a_group_names_it_in_the_start_and_an_agent_before_groups_queues_it_first_come_first`)
  [@test] crates/host-client/src/choose_test.rs (`the_estimate_of_a_run_of_a_group_names_its_group`)
  [@test] crates/host-link/src/proto_test.rs (`the_group_of_a_run_is_an_optional_field_of_a_start_and_an_estimate`)

#### Scenario: The default group of a run in a lease
- **WHEN** a run without `--group` and `BRD_HOST_GROUP` starts in a slot of `brd lease` whose holder lives (its
  `holder_pid` and `holder_started`, the coding agent that took the lease, whose subagents take their leases so too)
- **THEN** its group is `session-<12 hex>` of that holder, so the runs of all the leases of one session take one turn
  between the turns of other groups
- **AND** a checkout that is no slot, a slot without a lease or whose holder is gone has no `group`, and its group is
  its affinity; a pool whose state cannot be read says so in one line and counts as none
  [@test] crates/bd-host/src/cli_test.rs (`a_run_takes_its_group_from_the_lease_and_names_its_priority`)
  [@test] crates/lease-pool/src/lease_test.rs (`the_live_holder_of_a_slot_is_the_session_of_its_lease_while_it_lives`)

#### Scenario: An agent without the feature group
- **WHEN** a run of a group starts on an agent whose hello has no feature `group`
- **THEN** its `Start` has no `group`, the run goes on, and a heavy one says `brd-host: the agent on <alias> predates
  the groups of the heavy queue, so this run of the group <group> waits first come first: `brd-host upgrade <alias>`
  sends this build`
- **AND** an older agent that gets `group` in an estimate ignores it and estimates the end of its queue, where it
  queues the run
  [@test] crates/host-client/src/run_test.rs (`a_run_of_a_group_names_it_in_the_start_and_an_agent_before_groups_queues_it_first_come_first`)

#### Scenario: A group that no name may be
- **WHEN** `--group` or `BRD_HOST_GROUP` names a group of other than 1 to 128 letters, digits, `.`, `_` and `-`, the
  first a letter or a digit, such as `a b`
- **THEN** the client refuses with `usage` (exit 2) before it asks the host anything, and an agent refuses such a start
  or estimate with `bad_request`
  [@test] crates/host-client/src/run_test.rs (`a_run_of_a_group_names_it_in_the_start_and_an_agent_before_groups_queues_it_first_come_first`)
  [@test] crates/host-link/src/heavy_test.rs (`a_group_is_named_by_the_rule_of_a_host_ref_name`)
  [@test] crates/host-agent/tests/serve/heavy.rs (`the_heavy_queue_takes_turns_between_the_groups_of_its_runs`)

### Requirement: run: --priority names the priority of a heavy run inside its group

`--priority high|normal|low` MUST name the priority of a run inside its group of the heavy queue, which its `Start`
and `Estimate` MUST carry as `priority`; without it the run keeps the priority of the waiting run it supersedes, else
normal. A low run MUST yield to the runs of other groups. A named priority on an agent without the feature `priority`
MUST refuse with `bad_config` before the start.

#### Scenario: A run of a priority
- **WHEN** a run starts with `--priority high`
- **THEN** its `Start` and its `Estimate` have `"priority": "high"`, and a run without the flag has no `priority`
- **AND** a level other than `high`, `normal` and `low` refuses with `usage`
  [@test] crates/bd-host/src/cli_test.rs (`a_run_takes_its_group_from_the_lease_and_names_its_priority`)
  [@test] crates/host-client/src/run_test.rs (`a_run_of_a_priority_names_it_in_the_start_and_an_agent_before_priorities_refuses_it`)
  [@test] crates/host-link/src/proto_test.rs (`the_priority_of_a_run_is_an_optional_field_of_a_start_and_an_estimate_and_prioritize_a_request`)

#### Scenario: A run of the priority low
- **WHEN** a heavy run starts with `--priority low`
- **THEN** its join says `priority low: the runs of other groups that join go ahead of it, at most 8 times`, and
  `brd-host runs` says `, priority low: yields to the runs of other groups` of it while it waits
  [@test] crates/host-agent/src/turn_test.rs (`the_lines_name_a_priority_and_prioritize_says_where_the_run_moved`)
  [@test] crates/host-agent/tests/serve/heavy.rs (`a_low_heavy_run_yields_to_a_later_run_of_another_group`)

#### Scenario: An agent without the feature priority
- **WHEN** a run of `--priority` starts on an agent whose hello has no feature `priority`
- **THEN** the client refuses with `bad_config` (exit 75) before the start: `the agent on <alias> predates the
  priorities of the heavy queue, so it would queue this run first come first: `brd-host upgrade <alias>` sends this
  build`
  [@test] crates/host-client/src/run_test.rs (`a_run_of_a_priority_names_it_in_the_start_and_an_agent_before_priorities_refuses_it`)

### Requirement: run: pin of [host] pins a slot of the host to the lease

A run in a slot of a lease of a commit whose `[host]` has `pin = true` MUST ask for the pin of its lease
(`RunSpec::pin`, `the lease <holder>`) and note its host beside its records (`<alias>.pin`); `--no-pin`, a checkout of no
lease and a commit without the key MUST ask for none. An agent without the feature `pin` MUST be refused before the start.

#### Scenario: A run of a lease in a repository of pin
- **WHEN** a run of a lease starts in a repository of `pin = true` in `[host]`
- **THEN** its `Start` has `"pin": "the lease <holder>"`, and `<alias>.pin` beside its records names the affinity
- **AND** a commit without the key asks for no pin, and an agent without the feature `pin` refuses with `bad_config`
  (exit 75) before the start, naming the upgrade
  [@test] crates/host-client/src/run_test.rs (`a_run_of_a_lease_pins_its_slot_in_a_repository_of_pin_and_an_agent_before_pins_refuses_it`)
  [@test] crates/host-link/src/config_test.rs (`pin_of_host_pins_the_slots_of_the_leases_and_needs_the_feature`)

### Requirement: run: Ctrl+C before the start runs nothing on the host

Ctrl+C before `Start` MUST run nothing on the host and exit 130 (`interrupted`).

#### Scenario: Ctrl+C before Start
- **WHEN** the user presses Ctrl+C before `Start`
- **THEN** nothing runs on the host, and `run` exits 130 (`interrupted`)
  [@test] crates/host-client/src/run_test.rs (`ctrl_c_before_the_start_reaches_no_host`)

### Requirement: run: Ctrl+C after the start cancels the run and follows it

Ctrl+C after `Start` MUST send `Cancel` and stop the pack, and the output follows to the end of the run; SIGTERM and
SIGHUP MUST count as Ctrl+C. A `Cancel` whose connection fails MUST connect again for up to 120 s.

#### Scenario: Ctrl+C after Start
- **WHEN** the user presses Ctrl+C after `Start`
- **THEN** the client sends `Cancel` and stops the pack
- **AND** the output follows to the end of the run
  [@test] crates/host-client/src/run_test.rs (`ctrl_c_cancels_the_run_and_follows_it_to_its_end`)

#### Scenario: A failed Cancel
- **WHEN** the connection of a `Cancel` fails
- **THEN** it connects again for up to 120 s
  [@test] crates/host-client/src/run_test.rs (`a_failed_cancel_connects_again`)

#### Scenario: SIGTERM after Start
- **WHEN** a tool or a closed terminal sends the client SIGTERM or SIGHUP after `Start`
- **THEN** the client sends `Cancel` as for Ctrl+C, says `brd-host: Ctrl+C, SIGTERM or SIGHUP: cancelling the run …`, and
  follows the output to the end of the run
  [@test] crates/bd-host/tests/cli.rs (`sigterm_to_the_client_cancels_the_run_on_the_host`)

### Requirement: run: --max waits for the end as wait does

With `--max <duration>` a run MUST follow no output: after its pack it MUST wait for the end of the run as `brd-host
wait` does, at most `--max` from the start of the call, and finish the run as a wait does, its output into
`<run>.log`, then say the summary of a wait. Past `--max` it MUST refuse with `still_running` (124), send no cancel,
and drop the base sync, and the run goes on. It MUST NOT leave before the pack reached the host.

#### Scenario: A run that goes on past --max
- **WHEN** a run with `--max` goes on past it
- **THEN** the call exits 124 with `still_running`, sends no cancel and no follow, and the run goes on
- **AND** the pack reached the host before the call left
  [@test] crates/host-client/src/run_test.rs (`run_max_leaves_past_its_max_without_a_cancel_and_never_before_its_pack`)
  [@test] crates/bd-host/tests/cli.rs (`run_max_leaves_a_run_going_and_a_wait_ends_it`)

#### Scenario: A run that ends in time
- **WHEN** a run with `--max` ends before it
- **THEN** its output goes to the log of the run and not to stdout, its files come, its end is written, the run is
  forgotten, and the call exits with the exit code of the command
  [@test] crates/host-client/src/run_test.rs (`run_max_finishes_a_run_that_ends_in_time_as_a_wait_does`)

#### Scenario: Ctrl+C during a run with --max
- **WHEN** the user presses Ctrl+C during a run with `--max`
- **THEN** the run is cancelled on the host and the call waits for its end, as without `--max`; a second Ctrl+C leaves
  with 130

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

### Requirement: run: A second Ctrl+C stops the follow at once

A second press of Ctrl+C MUST stop the follow at once with 130, and the run goes on on the host.

#### Scenario: A second Ctrl+C
- **GIVEN** a run whose Ctrl+C sent `Cancel`
- **WHEN** the user presses Ctrl+C again
- **THEN** the follow stops at once with 130, and the run goes on on the host
  [@test] crates/host-client/src/run_test.rs (`a_second_ctrl_c_stops_the_follow_at_once`)

### Requirement: run: stdout holds only the stdout of the command

The stdout of `brd-host run` MUST hold only the bytes of the stdout of the command. A line MUST come when it ends,
and a line longer than 64 KiB in parts of at most 64 KiB. The stderr of the command and every line of brd-host MUST go
to the stderr.

#### Scenario: The streams of a run
- **WHEN** a run prints
- **THEN** stdout holds only the stdout of the command, each line when it ends
- **AND** the stderr of the command and every line of brd-host go to the stderr
  [@test] crates/bd-host/tests/cli.rs (`stdout_holds_only_the_command_and_the_lines_of_brd_host_go_to_stderr`)

### Requirement: run: The output of a run keeps every byte of the command

The stdout of the command MUST reach the stdout of `brd-host run` byte for byte. The stderr MUST hold every byte of the
stderr of the command in its order. The only byte that brd-host adds to it is a line end before a line of its own. A
cut MUST add no line end, and each line end, carriage return and byte that is not UTF-8 MUST stay. A last stdout line
without a line end MUST stay without one.

#### Scenario: A line of 200 KiB without a line end
- **WHEN** the command prints one stdout line of 200 KiB without a line end
- **THEN** stdout gets its bytes, with no line end between them or after them
  [@test] crates/bd-host/tests/cli.rs (`a_line_of_200_kib_without_a_line_end_reaches_stdout_byte_for_byte`)
  [@test] crates/host-agent/src/supervise_test.rs (`a_long_line_comes_in_partial_pieces`)

#### Scenario: A character across the bound of an event
- **WHEN** a character of 4 bytes starts 1, 2 or 3 bytes before the bound of an event, 64 KiB
- **THEN** stdout and stderr get its bytes unchanged
  [@test] crates/bd-host/tests/cli.rs (`a_character_across_the_bound_of_an_event_reaches_stdout_and_stderr_unchanged`)
  [@test] crates/host-agent/src/supervise_test.rs (`a_character_across_the_bound_goes_whole_into_the_next_piece`)
  [@test] crates/host-agent/src/run_test.rs (`a_cut_keeps_each_character_whole`)

#### Scenario: Short lines and a long line
- **WHEN** the command prints short lines, an empty line, a line of CR LF, a line of 150 KiB, bytes that are not UTF-8
  and a last line without a line end
- **THEN** stdout gets every byte and every line end, and its last line stays without one
- **AND** the stderr gets every byte of the command in its order, and a line end before the line of the phases
  [@test] crates/bd-host/tests/cli.rs (`short_lines_and_a_long_line_keep_every_line_end`)
  [@test] crates/host-agent/src/supervise_test.rs (`a_line_comes_without_its_line_end_and_a_last_line_without_one_comes_partial`)

### Requirement: run: The lines of brd-host name the run, the slot and the phases

The lines of brd-host MUST start with `brd-host: `: the line of the run first, the line of the slot right before the
command, and the line of the phases at the end.

#### Scenario: The lines of a run on its stderr
- **WHEN** a run goes through
- **THEN** `brd-host: run <id> of <commit> on <alias>` comes first
- **AND** `brd-host: running in <slot> (slot <n>): load …, nice …, … open files, git <version>, the login environment of <shell> from <age> ago` comes right before the command
- **AND** `brd-host: phases: pack 3.1s, upload 2.0s, slot 0.1s, … total 10m13s` comes at the end
  [@test] crates/bd-host/tests/cli.rs (`stdout_holds_only_the_command_and_the_lines_of_brd_host_go_to_stderr`)

### Requirement: run: A line of brd-host starts a line of its own

A line of brd-host on the stderr MUST start a line of its own. When the stderr of the command stopped inside a line,
brd-host MUST end that line first. The log of the agent MUST do the same before a line of the agent and before a piece
of another pipe in the same stream.

#### Scenario: A last line of the command without a line end
- **WHEN** the stderr of the command ends without a line end
- **THEN** a line end comes before the line of the phases
  [@test] crates/bd-host/tests/cli.rs (`short_lines_and_a_long_line_keep_every_line_end`)

#### Scenario: Two sources in one stream of the log
- **WHEN** a line of the agent, or a piece of another pipe, comes while a pipe has an open line in a stream of the log
- **THEN** the log ends that line first, and a pipe goes on with its own open line without a line end
  [@test] crates/host-agent/src/run_test.rs (`a_long_piece_becomes_several_events_and_another_source_ends_an_open_line`)

#### Scenario: A client without an output sink
- **WHEN** a client has no output sink, as in a test
- **THEN** the stdout collects as bytes, and `say` gets each stderr line, a line without its end before the next line
  of the client
  [@test] crates/host-client/src/run_test.rs (`without_a_sink_the_stdout_collects_and_say_gets_each_stderr_line`)

### Requirement: run: A lost follow connects again from its offset

A follow that lost its connection MUST connect again with waits from 1 s up to 30 s and go on from the last offset it
showed.

#### Scenario: A follow that lost its connection
- **WHEN** the connection of a follow breaks
- **THEN** it connects again with waits from 1 s up to 30 s
- **AND** it goes on from the last offset it showed
  [@test] crates/host-client/src/run_test.rs (`a_lost_follow_connects_again_from_its_offset_and_an_unknown_run_is_255`)
  [@test] crates/host-agent/tests/serve/follow.rs (`a_follow_from_an_offset_in_the_middle_of_a_run_goes_on_from_there`)

### Requirement: run: A follow without a reply for 10 min times out with 255

After 10 min without a reply a follow MUST refuse with `timed_out` (exit 255) and name `brd-host follow`, also when
each new connection was `unreachable`.

#### Scenario: An agent that ends during the follow
- **WHEN** the follow gets no reply for 10 min, also when each new connection was `unreachable`
- **THEN** it refuses with `timed_out`, exit 255 and not 75, and names `brd-host follow`
  [@test] crates/host-client/src/run_test.rs (`an_agent_that_ends_during_the_follow_times_out_with_255_and_not_75`)

### Requirement: run: An unknown run after the start exits 255

A follow that the agent answers with `unknown_run` after the start MUST exit 255, never 75: whether the command ran is
unknown.

#### Scenario: The agent no longer keeps the run
- **WHEN** the agent answers a follow after the start with `unknown_run`
- **THEN** the follow exits 255, never 75
  [@test] crates/host-client/src/run_test.rs (`a_lost_follow_connects_again_from_its_offset_and_an_unknown_run_is_255`)

### Requirement: run: A refusal of the client after the start never exits 75

Any other refusal of the client after the start, before it saw the end of the run, MUST exit 255. A code whose exit is
always 75, such as `untrusted` from a new connection, becomes `link` and keeps its name in the message. Only a second
Ctrl+C keeps `interrupted` (exit 130).

#### Scenario: A refusal after the start
- **WHEN** the client refuses after the start, before it saw the end of the run
- **THEN** it exits 255
  [@test] crates/host-client/src/run_test.rs (`a_refusal_of_the_client_after_the_start_never_exits_75`)

#### Scenario: A code whose exit is always 75
- **WHEN** a new connection after the start refuses with a code whose exit is always 75, such as `untrusted`
- **THEN** the refusal becomes `link`, exit 255, and the message keeps the name of the code
  [@test] crates/host-client/src/run_test.rs (`a_refusal_of_the_client_after_the_start_never_exits_75`)

#### Scenario: A second Ctrl+C after the start
- **WHEN** a second Ctrl+C stops the follow after the start
- **THEN** the refusal stays `interrupted` (exit 130)

### Requirement: run: A run to a set goes to the member that ranks first

A run to the name of a set MUST ask every member at once what it would meet there (`Request::Estimate`), 3 s each,
and MUST run on the member that ranks first by `start_in_ms + unknown_ahead × 10 min + expected_wall_ms`, a tie going to
the earlier member, after one line of the plan on the stderr. Its report MUST name the member that ran it.
`--exclusive` and `--run-id` with a set MUST refuse with `usage`.

#### Scenario: The rank of the members
- **WHEN** a run goes to a set of hosts
- **THEN** the members rank by when the run would end there: its start, 10 min per run of an unknown length before it,
  and its wall, a wall that a member does not know being the longest that another one knows
- **AND** a tie goes to the earlier member, and a member without an estimate ranks last
  [@test] crates/host-client/src/choose_test.rs (`the_members_of_a_set_rank_by_when_the_run_would_end_there`)

#### Scenario: The line of the plan
- **WHEN** the client chose the member
- **THEN** the stderr says what each member told and the choice: `brd-host: studio: starts in ~12 min, runs ~4 min;
  local: starts now, runs ~6 min, only at once; chose local`
- **AND** the report of the run names the member that ran it
  [@test] crates/host-client/src/choose_test.rs (`the_plan_of_a_run_names_what_each_member_told_and_the_choice`)
  [@test] crates/bd-host/tests/cli.rs (`a_run_to_a_set_of_hosts_says_its_plan_and_a_wait_to_the_set_goes_to_its_member`)

#### Scenario: The members are asked at once
- **WHEN** the client asks the members
- **THEN** it asks each of them at once, within 3 s, and reads the feature `estimate` from the hello of the same
  connection
- **AND** an agent without the feature gets no request, and one that does not answer in 3 s has no estimate
  [@test] crates/host-client/src/choose_test.rs (`the_members_are_asked_at_once_and_one_without_estimates_or_an_answer_has_none`)

### Requirement: run: A heavy run goes to a member only with its measure there

The first member of a set MUST be eligible for every run, but a member whose estimate tells a slot limit of 0, the
first one too. For a heavy run, another member MUST be eligible only with its
own measure of the command, or of its class with `--measure-as`; for a run that is not heavy, every member that
answered. A member whose agent lacks the feature `measure_as` MUST have no estimate of a run of a class.

#### Scenario: A new heavy command
- **WHEN** a heavy run goes to a set whose other members have no measure of its command
- **THEN** it runs on the first member, and the line of the plan says that a heavy run does not go to the others
- **AND** an exclusive run to a set refuses with `usage` (2)
  [@test] crates/host-client/src/choose_test.rs (`a_heavy_run_without_a_measure_stays_on_the_first_member_and_an_exclusive_one_refuses`)

#### Scenario: A run of a class to a set
- **WHEN** a run of `--measure-as <class>` goes to a set
- **THEN** each member is asked by the class, and its measure of the class decides
- **AND** a member whose agent lacks the feature `measure_as` gets no request and has no estimate: `no estimate: its
  agent predates --measure-as, so it knows no measure of the class (`brd-host upgrade <alias>`)`
  [@test] crates/host-client/src/choose_test.rs (`a_run_of_a_class_asks_by_its_class_and_a_member_before_classes_has_no_estimate`)

#### Scenario: A member without a slot for the repository
- **WHEN** a member of a set tells `slots` 0 in its estimate, as a laptop of `branchdeck.hostSlots 0`
- **THEN** no run goes there, the first member of the set neither, and the line of the plan says `<alias>: it keeps no
  slot for the runs of this repository (`branchdeck.hostSlots` or the limit of `brd-host slots --local --shrink` is 0
  there), so no run goes there`; a set whose every member is so refuses with `no_host` before anything ran
- **AND** a member of an agent before `slots` ranks as before
  [@test] crates/host-client/src/choose_test.rs (`a_member_without_a_slot_for_the_repository_takes_no_run_the_first_neither`)

### Requirement: run: A busy member of a set sends the run to the next one

A member of `idle_only` MUST get the start that admits at once or refuses (`RunSpec::admit_now`), and its `busy` MUST send
the run to the next eligible member by the rank, with a line that says so. Of two clients that race for one free member
of `idle_only`, only one MUST run there; a run that every member refused MUST end with the refusal of the first member.

#### Scenario: A busy member
- **WHEN** the member that ranks first takes runs only at once and answers the start with `busy`
- **THEN** the run goes to the next member, and the stderr says `brd-host: <member>: <message>; the run goes to <next>`
- **AND** `<run>.host` of the checkout names the member that took the run
  [@test] crates/host-client/src/choose_test.rs (`a_busy_member_that_takes_runs_only_at_once_sends_the_run_to_the_next_one`)

#### Scenario: Two clients and one free member
- **WHEN** two clients start a run to the set at once, and both rank the free member first
- **THEN** its agent admits one, and the other run goes to the next member
  [@test] crates/host-client/src/choose_test.rs (`two_clients_that_race_for_a_free_member_get_one_admission`)

#### Scenario: Every member busy
- **WHEN** every member that the run tries answers `busy`
- **THEN** the run ends with the refusal `busy` of the first member of the set (exit 75): nothing ran anywhere, and the
  caller runs it to the set again later, never as a plain command here
  [@test] crates/host-client/src/choose_test.rs (`a_run_that_every_member_refuses_with_busy_ends_with_the_refusal_of_the_first_member`)

### Requirement: run: --no-repo runs commands without a git repository or host slot

`brd-host run <alias> --no-repo [--cwd <dir>] -- <command>` (`feature::NO_REPO`) MUST run on the host without a git
pack or host slot from any local directory, defaulting to `~` when `--cwd` is omitted. It MUST preserve mTLS, login
environment, streaming, `--max`, `wait`/`follow`/`cancel`/`withdraw`, `--heavy`/`--exclusive`, `--artifacts`, `--fetch`,
`Runs`, `Stats`, and keeper restarts.

#### Scenario: Running outside git with default home, explicit cwd, fetch, wait, and heavy turn
- **WHEN** `brd-host run <alias> --no-repo [--cwd <dir>]` runs from a directory outside any git repository
- **THEN** the command runs in `~` or `<dir>` with `BD_HOST_RUN`/`BD_HOST_AFFINITY` (without `BD_HOST_COMMIT`/`BD_HOST_SLOT`),
  supports `--fetch`, `--heavy`, `Cancel`, `Runs`, `Stats`, and lookup by run id from another directory, and the keeper
  ignores `no_repo` runs on restart
  [@test] crates/host-link/src/proto_test.rs (`no_repo_and_cwd_are_optional_fields_of_a_start_and_a_spec_without_them_parses`)
  [@test] crates/host-agent/tests/serve/no_repo.rs (`no_repo_run_executes_in_home_or_cwd_with_fetch_runs_and_stats`, `no_repo_heavy_run_takes_heavy_turn_and_can_be_cancelled`, `keeper_restart_with_existing_no_repo_run_does_not_open_empty_repo`)
  [@test] crates/host-agent/src/keeper_test.rs (`seed_repos_ignores_no_repo_and_empty_repo_runs`)
  [@test] crates/host-client/src/run_test.rs (`no_repo_run_works_outside_git_fetches_finds_from_another_dir_and_refuses_older_agent`)
  [@test] crates/bd-host/tests/cli.rs (`no_repo_runs_outside_git_supports_cwd_fetch_wait_and_hints_without_flag`)

### Requirement: run: --no-repo enforces host, flag, and compatibility rules

`--no-repo` MUST refuse host sets and repository-only flags (`--head`, `--commit`, `--apply`, `--repo`, `--no-pin`,
`--expect-commit`) with `usage` (exit 2), and `run <alias>` outside a git repository without `--no-repo` MUST refuse
with a hint naming `--no-repo`. An agent without `feature::NO_REPO` MUST refuse with `predates` (exit 75), and invalid
agent specs with `bad_request`.

#### Scenario: Invalid flags, sets, missing flag outside git, and older agents are refused
- **WHEN** `--no-repo` is used on a set or with repository-only flags, `--cwd` is passed without `--no-repo`, `run` is
  called outside git without `--no-repo`, or the agent lacks `feature::NO_REPO`
- **THEN** the client refuses with `usage` (with a `--no-repo` hint outside git) or `predates` (exit 75), and the agent
  refuses invalid `no_repo`/`cwd` specs with `bad_request`
  [@test] crates/host-agent/tests/serve/no_repo.rs (`no_repo_run_rejects_invalid_combinations`)
  [@test] crates/host-client/src/run_test.rs (`no_repo_refuses_host_set_and_incompatible_options`, `no_repo_run_works_outside_git_fetches_finds_from_another_dir_and_refuses_older_agent`)
  [@test] crates/bd-host/src/cli_test.rs (`no_repo_and_cwd_flags_validate_combinations_and_hint_outside_git`)
  [@test] crates/bd-host/tests/cli.rs (`no_repo_runs_outside_git_supports_cwd_fetch_wait_and_hints_without_flag`)

### Requirement: run: --background starts a long command that holds back no other run

`brd-host run <alias> --no-repo --background <weight> [--key <key>] -- <command>` (`feature::BACKGROUND`) MUST start a
background run ([serve](#requirement-serve-a-background-run-holds-its-processes-and-yields-its-cores)) of the weight 1 to
10000. An older agent, which would interrupt it after 2 h, MUST get no start: `predates` (exit 75). `--key` without
`--background`, `--background` without `--no-repo`, and one with a flag of a heavy run or `--priority` MUST refuse with
`usage`.

#### Scenario: The start of a background run
- **WHEN** an orchestrator starts a worker with `--background 200 --key review-4711`
- **THEN** the start names the weight and the key (`RunSpec::background`), and `brd-host runs --json` has
  both on the run
- **AND** an agent without the feature refuses with `predates` before anything goes, and the wrong flags with `usage`
  [@test] crates/host-link/src/proto_test.rs (`a_background_run_and_its_key_are_optional_fields_of_a_start_and_of_a_run_info`)
  [@test] crates/host-client/src/run_test.rs (`a_background_run_sends_its_weight_and_key_and_refuses_an_older_agent`)

### Requirement: here: A command of a checkout takes the heavy turn of this machine and runs in the checkout

`brd-host here -- <command>` MUST wait for the heavy turn of this machine as a heavy run of the checkout does, then run
the command where its caller is, in a process group of its own with the jobs and the `TMPDIR` of a run, and exit with
its code, its measures apart from a run's. Its end MUST end the group and give the turn back; a wait past its time
MUST refuse with `heavy_timeout` and leave the queue.

#### Scenario: A command on a quiet host
- **WHEN** `brd-host here -- <command>` starts in a checkout and no heavy run holds the host
- **THEN** the command runs in the checkout and `here` exits with its code
- **AND** the turn holds no run of it afterwards
  [@test] crates/host-agent/src/here_test.rs (`a_command_here_takes_the_turn_runs_in_its_checkout_and_gives_the_turn_back`)

#### Scenario: A command behind a holder of the whole host
- **GIVEN** a heavy run that holds the whole host
- **WHEN** `brd-host here` waits for the turn longer than `--max-wait`
- **THEN** it refuses with `heavy_timeout`, the command never runs, and its ticket leaves the queue
  [@test] crates/host-agent/src/here_test.rs (`a_command_here_waits_for_a_holder_of_the_whole_host_until_its_time_is_up`)

#### Scenario: The measures of a lease
- **WHEN** the command of `here` in a lease ends
- **THEN** its measure goes under the main repository of the lease, the parent of its common `.git` directory
  [@test] crates/host-agent/src/here_test.rs (`the_measures_of_a_checkout_go_under_its_main_repository`)

#### Scenario: The command runs where its caller is, in a group of its own
- **GIVEN** `branchdeck.hostJobs` 3
- **WHEN** `brd-host here` runs a command in a directory of the checkout that leaves a process behind
- **THEN** the command runs in that directory, in a process group of its own, with 3 jobs
- **AND** the process it left is ended with the group
  [@test] crates/host-agent/src/here_test.rs (`a_command_here_runs_in_the_working_directory_in_a_group_of_its_own_with_the_jobs_of_the_host`)

#### Scenario: The measures of a command here
- **WHEN** a command of `here` ends
- **THEN** its measure goes under a key of its own, which a run of the same command does not read
  [@test] crates/host-agent/src/here_test.rs (`the_measures_of_a_command_here_are_apart_from_a_run_of_it`)

#### Scenario: A stop signal while it waits
- **GIVEN** a heavy run that holds the whole host
- **WHEN** `here` waits for the turn and gets SIGINT
- **THEN** its ticket leaves the queue, the command never runs, and `here` exits 130
  [@test] crates/host-agent/src/here_test.rs (`a_stop_signal_in_the_wait_leaves_the_queue_and_exits_130`)

### Requirement: snapshot: snapshot prints the commit that a run of the working tree ships

`brd-host snapshot` MUST print the commit that `run` of the working tree of the checkout would ship now: HEAD of a clean
tree, else the commit of the working tree on it, the same for the same tree on the same HEAD, with the git of that
commit alone and no ref, index or file of the checkout changed.

#### Scenario: A clean and a changed tree
- **WHEN** `brd-host snapshot` runs in a clean checkout, then after a change of a file
- **THEN** it prints HEAD, then the commit of the changed tree, and the same commit again for the same tree
- **AND** its git is `rev-parse`, `log`, `config` and `status`, and for a changed tree `hash-object`, `fast-import` and
  the `update-ref` that drops its temporary ref
  [@test] crates/host-client/src/run_test.rs (`a_run_of_another_tree_than_its_expected_commit_refuses_with_tree_changed`)
  [@test] crates/bd-host/tests/cli.rs (`a_run_of_artifacts_finds_them_on_the_host_and_another_tree_refuses_with_tree_changed`)

### Requirement: The fetch, the outputs and the changes: A fetch takes only what the run record asks for

A fetch MUST take only what the run record asks for: the staged entries below a `--fetch` directory, the files of an
output of `[host]` that the record names, and the patch of a record with `changes`.

#### Scenario: The files of a fetch
- **WHEN** the client fetches the files of a run
- **THEN** it takes the staged entries below a `--fetch` directory, the files of an output of `[host]` that the record
  names, and the patch of a record with `changes`, and nothing else
  [@test] crates/host-client/src/fetch_test.rs (`a_fetch_takes_only_what_the_record_names_and_never_writes_through_a_link`)

### Requirement: The fetch, the outputs and the changes: A path outside the fetch is skipped

A path that is absolute, has `..` or `\`, is outside those, or is inside a `.git` directory in any case (`.GIT`,
`.git.`, `git~1`) MUST be skipped, and the fetch then fails with `fetch_failed` (exit 255). A `:` in a part MUST be a
character of its name, as in the trace of a test `module::test`, but on a client on Windows, where it names a drive
or a stream of NTFS and the path is skipped.

#### Scenario: A path that the fetch must not write
- **WHEN** the agent names a path that is absolute, has `..` or `\`, is outside what the record asks for, or is inside
  a `.git` directory in any case (`.GIT`, `.git.`, `git~1`)
- **THEN** the fetch skips it and then fails with `fetch_failed` (exit 255)
  [@test] crates/host-client/src/fetch_test.rs (`a_fetch_takes_only_what_the_record_names_and_never_writes_through_a_link`)

#### Scenario: A path with a colon
- **WHEN** the agent names a path whose part has a `:`, such as `traces/sync_core::push_test::a_push/trace.json`
- **THEN** a client on macOS or Linux writes it under that name, and a client on Windows skips it
  [@test] crates/host-client/src/fetch_test.rs (`a_colon_in_a_fetched_path_is_a_character_of_its_name_but_on_windows`)

### Requirement: The fetch, the outputs and the changes: A write of a fetch follows no link and is whole

A write of a fetch MUST NOT follow a local link, but `notes.local` at the root of the checkout while it links to the
notes of a lease of the same repository: an absolute target without `.` or `..`, a directory and no link, right in
`$GIT_COMMON_DIR/branch-deck/notes/`. Each file MUST go to `<name>.bd-host-part` first and take its name only at the
size that the agent named.

#### Scenario: A local link on the path of a file
- **WHEN** a path of the fetch goes through a local link: to a directory outside the notes of the repository, to a link,
  by a target with `..` or a relative one, to the notes under another name than `notes.local` at the root, or a link
  inside the notes of the lease
- **THEN** no write follows the link
  [@test] crates/host-client/src/fetch_test.rs (`a_fetch_takes_only_what_the_record_names_and_never_writes_through_a_link`, `a_link_that_is_no_notes_of_a_lease_of_the_repository_takes_no_write`, `a_link_inside_the_notes_of_a_lease_takes_no_write`, `a_relative_link_to_the_notes_of_a_lease_takes_no_write`)

#### Scenario: The notes of a lease
- **WHEN** a run of a lease passes `--fetch notes.local`, and `notes.local` links to the notes of that lease
- **THEN** the files of `notes.local` of the slot go into the notes of the lease
  [@test] crates/host-client/src/fetch_test.rs (`a_fetch_writes_through_notes_local_into_the_notes_of_a_lease_of_its_repository`)

#### Scenario: A file that comes
- **WHEN** a file of the fetch comes
- **THEN** it goes to `<name>.bd-host-part` first, and takes its name only at the size that the agent named

### Requirement: The fetch, the outputs and the changes: The run forgets itself after every file came

The run MUST forget itself on the host only when the client saw its end and every file came.

#### Scenario: A fetch that did not take every file
- **WHEN** the client did not see the end of the run, or a file did not come
- **THEN** the run stays on the host

### Requirement: The fetch, the outputs and the changes: The first file of an output replaces its local copy

The first file of an output MUST remove the local file or directory of that output. An output that the run did not
make brings nothing, so the local copy of an earlier run stays.

#### Scenario: An output that the run made
- **WHEN** the first file of an output comes
- **THEN** the local file or directory of that output is removed first
  [@test] crates/host-client/src/fetch_test.rs (`the_first_file_of_an_output_replaces_its_local_copy`)

#### Scenario: An output that the run did not make
- **WHEN** the run did not make an output
- **THEN** it brings nothing, and the local copy of an earlier run stays

### Requirement: The fetch, the outputs and the changes: --apply applies the changes all or nothing

With `--apply`, the patch of the changes that the command made MUST go to `<git dir>/branch-deck/host/runs/<run>.patch`
(in a lease `notes.local/brd-host/<run>.patch`) and apply to the files of the working tree, not to the index, all or nothing (`git_ops::host_client::apply_patch`). A
patch that does not apply MUST refuse with `apply_failed` (exit 255), name the patch, and leave the working tree as it
was.

#### Scenario: A patch that applies
- **WHEN** a run with `--apply` brings back the changes of the command
- **THEN** the patch goes to `<git dir>/branch-deck/host/runs/<run>.patch` and applies to the files of the working
  tree, not to the index
  [@test] crates/host-client/src/run_test.rs (`apply_brings_the_changes_back_all_or_nothing`)

#### Scenario: A patch that does not apply
- **WHEN** the patch does not apply
- **THEN** `run` refuses with `apply_failed` (exit 255) and names the patch
- **AND** the working tree stays as it was
  [@test] crates/host-client/src/run_test.rs (`apply_brings_the_changes_back_all_or_nothing`)

### Requirement: The report of a run: The report goes to its descriptor on every way out

With `--report-fd <n>`, `run` MUST write one JSON object and a line end to the descriptor `n` on every way out after
the parse of its command line: a run that exited, a refusal and an interrupt. It MUST write nothing else there, and it
closes the descriptor after the object.

#### Scenario: Every way out of a run
- **WHEN** a run with `--report-fd <n>` exits, refuses or is interrupted after the parse of its command line
- **THEN** the descriptor `n` gets one JSON object and a line end, and nothing else
- **AND** the descriptor is closed after the object
  [@test] crates/bd-host/tests/cli.rs (`the_report_goes_to_its_descriptor_on_every_way_out`)

### Requirement: The report of a run: A descriptor that is not open refuses with usage

A descriptor of `--report-fd` that is not open MUST refuse with `usage` (exit 2) before anything runs.

#### Scenario: A closed descriptor
- **WHEN** `run --report-fd <n>` starts and the descriptor `n` is not open
- **THEN** it refuses with `usage` (exit 2), and nothing runs
  [@test] crates/bd-host/tests/cli.rs (`the_report_goes_to_its_descriptor_on_every_way_out`)

### Requirement: The report of a run: A machine caller names its run options in full

A machine caller such as bt MUST name its run options in full, because the defaults of `run` are the ones of a
person: `brd-host run <alias> --nice 0 --no-outputs --fetch out/bt-runs --report-fd 3 -- <command…>`, with `--repo <path>` when it names a repository.

#### Scenario: The command line of bt
- **WHEN** bt runs a command on a host
- **THEN** it passes `--nice 0 --no-outputs --fetch out/bt-runs --report-fd 3`, and `--repo <path>` when it names a
  repository
- **AND** without `--head` the run ships the working tree, HEAD plus the local changes as one commit
- **AND** niceness 0 keeps the CPU for the run
- **AND** without `--no-outputs`, an output of `[host]` would replace its local copy
  [@test] crates/bd-host/src/cli_test.rs (`the_command_line_of_bt_gives_niceness_0_and_no_outputs`)

### Requirement: The report of a run: A caller reads the exit of the command from the report

A machine caller MUST read `command_exit` of the report, because a failed fetch exits 255 after the command ran.

#### Scenario: A failed fetch after the command
- **WHEN** the command ran and the fetch failed
- **THEN** `brd-host` exits 255, and `command_exit` of the report is the exit code of the command

### Requirement: The report of a run: The report has the shape of the golden JSON

The report MUST have the shape of the golden JSON below.

```json golden=run-report
{
  "schema": 1,
  "alias": "studio",
  "run": "1793181600000-4242",
  "commit": "8d4b3790b5c0e7f1a2d3c4b5a6978877665544aa",
  "head": "8d4b3790b5c0e7f1a2d3c4b5a6978877665544aa",
  "working_tree": false,
  "repository": "~/projects/idea-1",
  "exit": 0,
  "command_exit": 0,
  "refusal": null,
  "phases": [
    { "name": "pack", "ms": 3100 },
    { "name": "upload", "ms": 2000 },
    { "name": "slot", "ms": 120 },
    { "name": "pack_wait", "ms": 0 },
    { "name": "checkout", "ms": 4200 },
    { "name": "prepare", "ms": 0 },
    { "name": "command", "ms": 600000 },
    { "name": "measure", "ms": 300 },
    { "name": "stage", "ms": 800 },
    { "name": "fetch", "ms": 900 },
    { "name": "total", "ms": 612000 }
  ],
  "fetched": ["out/bt-runs/20261028-100000-0001/summary.json"],
  "applied_files": null
}
```

#### Scenario: The report of a run that exited
- **WHEN** a run exits
- **THEN** its report has the shape of the golden JSON
  [@test] crates/host-client/src/report_test.rs (`the_report_of_a_run_is_the_golden_json_of_the_spec`)

### Requirement: The report of a run: The exits of the report

`exit` MUST be the exit code of `brd-host`. `command_exit` MUST be the exit code of the command, `null` when it did
not run or its end is unknown; a command that a signal ended answers 128 plus the signal number.

#### Scenario: A command that ran to its end
- **WHEN** the command exited
- **THEN** `exit` is the exit code of `brd-host`, and `command_exit` the exit code of the command
  [@test] crates/host-client/src/report_test.rs (`the_report_of_a_run_is_the_golden_json_of_the_spec`)

#### Scenario: A command that did not run or whose end is unknown
- **WHEN** the command did not run, or its end is unknown
- **THEN** `command_exit` is `null`

#### Scenario: A command that a signal ended
- **WHEN** a signal ended the command
- **THEN** `command_exit` is 128 plus the signal number

#### Scenario: A run that goes on past --max
- **WHEN** a run with `--max` leaves the run going
- **THEN** `exit` is 124, `refusal` has the code `still_running`, and `command_exit` is `null`

### Requirement: The report of a run: The refusal and the ids of the report

`refusal` MUST be `null`, or `{"code", "message"}` with a code of the table below. `run`, `commit` and `head` MUST be
`null` before the client knows them.

#### Scenario: A refusal before the client knew the run
- **WHEN** a run refuses before the client knows all of its run, commit and head
- **THEN** `refusal` is `{"code", "message"}` with a code of the table
- **AND** each of `run`, `commit` and `head` that the client did not know is `null`
  [@test] crates/host-client/src/report_test.rs (`a_refusal_reports_its_code_its_exit_and_what_the_client_knew`)

### Requirement: The report of a run: The phases, the fetched files and the applied files

`phases` MUST list the steps in their order, each with its milliseconds. `fetched` MUST list the files that came back,
relative to the checkout root with `/`. `applied_files` MUST be the count of the files that `--apply` changed, `null`
without `--apply`.

#### Scenario: The lists of a report
- **WHEN** a run exits
- **THEN** `phases` lists its steps in their order with their milliseconds, and `fetched` the files that came back,
  relative to the checkout root with `/`
- **AND** `applied_files` is the count of the files that `--apply` changed, `null` without `--apply`
  [@test] crates/host-client/src/report_test.rs (`the_report_of_a_run_is_the_golden_json_of_the_spec`)

### Requirement: The report of a run: The phases are the steps of both ends in their order

The steps MUST be `hash`, `pack`, `upload` and `objects` of the client; `artifacts`, `heavy`, `exclusive`, `git`, `slot`,
`pack_wait`, `checkout`, `prepare`, `command`, `measure` and `stage` of the host; `fetch` and `total` of the client. A run
that ends early has only the steps up to its last one; a step that a run does not need it does not have.

#### Scenario: The steps of a run
- **WHEN** a run goes through
- **THEN** its phases are `pack`, `upload`, `slot`, `pack_wait`, `checkout`, `prepare`, `command`, `measure`, `stage`,
  `fetch` and `total`, with `heavy` first of the host for a heavy run, and `git` only when it waited for an upgrade of
  git, and `hash`, `objects` and `artifacts` first of their ends for a run of an artifact set
- **AND** only a heavy run has `heavy`, only a run that is not heavy and waited for an exclusive run `exclusive`, and only
  a run of an artifact set `hash`, `objects` and `artifacts`
- **AND** `measure` is the measure of the cores outside the command: the cores of the host and the first look at the
  Bazel servers of the slot before it, the last sample and the record of the measure after it, so a volume that hangs
  those looks shows in a step and not in the gap before `total`
  [@test] crates/host-client/src/phases_test.rs (`the_phases_are_the_steps_of_both_ends_in_their_order`)
  [@test] crates/host-agent/tests/serve.rs (`serve_answers_a_run_on_the_loopback_with_a_real_pool`)
  [@test] crates/host-agent/tests/serve/heavy.rs (`heavy_runs_of_the_host_run_one_at_a_time_and_a_run_that_is_not_heavy_goes_beside_them`)
  [@test] crates/bd-host/tests/cli.rs (`a_run_of_artifacts_finds_them_on_the_host_and_another_tree_refuses_with_tree_changed`)

#### Scenario: A run that ends early
- **WHEN** a run ends before its last step
- **THEN** its phases have only the steps up to its last one
  [@test] crates/host-client/src/phases_test.rs (`the_phases_are_the_steps_of_both_ends_in_their_order`)

### Requirement: follow, cancel, fetch, forget, runs: follow shows a run from its first line

`brd-host follow <alias> <run>` MUST follow the output of a run from its first line, with the bytes of each stream as
`run` writes them, and exit with the exit code of the command at its end. The first Ctrl+C, SIGTERM or SIGHUP MUST leave
the follow at once with 130, and the run goes on.

#### Scenario: A follow of a run
- **WHEN** `brd-host follow <alias> <run>` runs
- **THEN** it shows the output of the run from its first line, with the bytes of each stream as `run` writes them
- **AND** it exits with the exit code of the command at the end of the run
  [@test] crates/bd-host/tests/cli.rs (`follow_of_an_ended_run_gives_the_bytes_of_its_stdout`)
  [@test] crates/host-agent/tests/serve/follow.rs (`a_follow_of_an_ended_run_gives_the_bytes_of_each_stream`)
  [@test] crates/host-client/src/run_test.rs (`the_output_sink_gets_the_bytes_of_each_stream`)

#### Scenario: A follow of a finished run
- **WHEN** `brd-host follow <alias> <run>` runs after the run ended and its client forgot it
- **THEN** it shows what the host keeps of its log and exits with the exit code of the command, not `unknown_run`
  [@test] crates/bd-host/tests/cli.rs (`follow_cancel_fetch_forget_and_runs_answer_the_runs_of_the_agent`)
  [@test] crates/host-agent/tests/serve.rs (`serve_answers_a_run_on_the_loopback_with_a_real_pool`)

#### Scenario: Ctrl+C during a follow
- **WHEN** the user presses Ctrl+C during `brd-host follow`, or a tool sends it SIGTERM or SIGHUP
- **THEN** the follow leaves at once with 130 and `interrupted: Ctrl+C, SIGTERM or SIGHUP left the follow of the run <run>, which
  goes on on <alias>: `brd-host follow <alias> <run>` follows it again`, sends no cancel, and the run goes on on the host
  [@test] crates/host-client/src/run_test.rs (`ctrl_c_leaves_a_follow_and_the_run_goes_on`)
  [@test] crates/bd-host/tests/cli.rs (`sigterm_to_a_follow_leaves_it_and_the_run_goes_on`)

### Requirement: follow, cancel, fetch, forget, runs: cancel interrupts a run on the host

`brd-host cancel <alias> <run>` MUST ask the agent to interrupt the run: SIGINT to the process group of the command,
SIGINT again 1 s later to each process of the group but the command that started as it came (1 s before it or later),
SIGINT again at that look and at each look 1 s apart to each process of the group that started a program after a SIGINT
reached it, SIGKILL after 120 s, or no command when it has not started. It MUST return when the agent has the request.

#### Scenario: A cancel of a running command
- **WHEN** `brd-host cancel <alias> <run>` runs while the command runs
- **THEN** the agent sends SIGINT to the process group of the command
- **AND** `cancel` returns when the agent has the request
  [@test] crates/bd-host/tests/cli.rs (`follow_cancel_fetch_forget_and_runs_answer_the_runs_of_the_agent`)

#### Scenario: A process that started as the SIGINT came
- **WHEN** a process of the group started as the SIGINT of a cancel came, so it never saw it (a shell that got the
  SIGINT between two commands starts the next one before its trap), and it still runs 1 s later
- **THEN** it gets SIGINT, and the line of the run says `brd-host: SIGINT again to the processes that started as the
  SIGINT came: <pid> (<command>)`, so the run ends without the SIGKILL of the grace time
- **AND** the command itself, a process that started more than 1 s before the SIGINT and one of another group get none
  [@test] crates/host-agent/tests/serve/signals.rs (`a_process_that_started_as_the_sigint_came_gets_it_again_and_the_run_ends_without_the_grace`)
  [@test] crates/host-agent/src/supervise_test.rs (`a_process_that_started_as_the_sigint_came_is_a_newcomer`)

#### Scenario: A process that started a program after the SIGINT reached it
- **WHEN** a process of the group got the SIGINT of a cancel or the SIGINT again and then started another program, so
  that program never saw it (a fork of a shell takes the SIGINT before its `exec` as the shell's trap, which the `exec`
  drops, and a loaded host delays the `exec` past the first look)
- **THEN** at the next look, 1 s after the SIGINT or 1 s after the look before, it gets SIGINT, and the line of the run
  says `brd-host: SIGINT again to the processes that started a program after the SIGINT reached them: <pid>
  (<command>)`, so the run ends without the SIGKILL of the grace time
- **AND** a process that runs the program that a SIGINT reached, and a process that started after the first look, get
  none
  [@test] crates/host-agent/tests/serve/signals.rs (`a_process_that_started_a_program_after_the_sigint_reached_it_gets_it_again_and_the_run_ends_without_the_grace`)
  [@test] crates/host-agent/src/supervise_test.rs (`a_process_that_started_a_program_after_the_sigint_reached_it_gets_it_again`)

#### Scenario: A command that outlives SIGINT
- **WHEN** the command still runs 120 s after the SIGINT of a cancel
- **THEN** the agent sends SIGKILL to its process group

#### Scenario: A cancel and the processes that the command detached
- **WHEN** a cancel, a stop signal or the limit of a run that is not heavy ended the command, and processes that it
  detached live, which their environment names as the run's
- **THEN** before the end of the run each gets SIGTERM, and SIGKILL when it runs 5 s later, and the log says `brd-host:
  ended <n> detached process(es) of the run: <pid> (<command>), …`, or `could not end …` for one that outlives SIGKILL
- **AND** a process of another run, one whose environment names no run, a Bazel server and the daemons of git get no
  signal
  [@test] crates/host-agent/tests/serve/detached.rs (`a_cancel_ends_the_detached_processes_of_its_run_alone`)
  [@test] crates/sync-utils/src/process_scan_test.rs (`a_run_ends_no_bazel_server_and_no_daemon_of_git`)

#### Scenario: A cancel of a run that has ended
- **WHEN** `brd-host cancel <alias> <run>` names a run that ended, that lost its supervisor or that the agent keeps no
  more, and a process that it detached lives
- **THEN** the agent ends the process the same way before it answers, and the answer names it: `the run <run> has ended
  already; the cancel ended 1 detached process(es) of the run: <pid> (<command>)`
- **AND** without such a process the answer is `the run <run> has ended already`, or `unknown_run` for a run that the
  agent does not keep
- **AND** the command of a run that lost its supervisor ends too, by this cancel or by the give-back of its slot
  [@test] crates/host-agent/tests/serve/detached.rs (`a_detached_process_counts_in_its_run_and_outlives_it_until_a_cancel`)
  [@test] crates/host-agent/tests/serve/signals.rs (`a_killed_supervisor_ends_the_run_for_cancel_and_follow`)

#### Scenario: A cancel before the command started
- **WHEN** `brd-host cancel <alias> <run>` runs before the command started
- **THEN** no command starts

### Requirement: follow, cancel, fetch, forget, runs: prioritize changes the priority of a waiting run

`brd-host prioritize <host> <run> high|normal|low` MUST give a heavy run that waits in the queue of the host that
priority inside its group and order the runs of its group again, as a join does, and say where it moved; a low one
MUST yield from then on to the runs of other groups that join, and say so. A holder MUST
change nothing, and a run that the turn does not name MUST refuse with `unknown_run`.

#### Scenario: A waiting run
- **WHEN** `brd-host prioritize studio <run> high` names a run that waits behind runs of its group
- **THEN** it moves ahead of those of a lower priority, never ahead of the head or of a turn of another group, and the
  command prints `run <run> waits with the priority high in its group: place <n> of the queue, was <m>, ahead of
  <runs>; the runs of other groups keep their turns`; its later looks keep the order
  [@test] crates/lease-pool/src/host_turn_test.rs (`prioritize_moves_a_queued_run_inside_its_group_and_leaves_a_holder_as_it_is`)
  [@test] crates/host-agent/src/turn_test.rs (`the_lines_name_a_priority_and_prioritize_says_where_the_run_moved`)

#### Scenario: A waiting run made low
- **WHEN** `brd-host prioritize studio <run> low` names a run that waits
- **THEN** it moves behind the runs of its group of a higher priority, and the command prints `run <run> waits with the
  priority low in its group: place <n> of the queue, was <m>; it yields to the runs of other groups that join, at most
  8 times`; the runs of other groups that join later go ahead of it, and a run made normal again no longer yields
  [@test] crates/host-agent/src/turn_test.rs (`the_lines_name_a_priority_and_prioritize_says_where_the_run_moved`)

#### Scenario: A holder, an unknown run and an older agent
- **WHEN** the run holds the turn, the turn does not name it, or the agent has no feature `priority`
- **THEN** a holder prints `run <run> holds the heavy turn already: its priority orders nothing`, an unknown run
  refuses with `unknown_run`, and an older agent refuses with `agent_failed` and the upgrade before the request
  [@test] crates/host-agent/src/turn_test.rs (`the_lines_name_a_priority_and_prioritize_says_where_the_run_moved`)
  [@test] crates/host-client/src/run_test.rs (`a_run_of_a_priority_names_it_in_the_start_and_an_agent_before_priorities_refuses_it`)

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

### Requirement: follow, cancel, fetch, forget, runs: cancel-unfinished cancels the runs of a checkout without an end

`brd-host cancel-unfinished [--max <duration>] [--json]` MUST cancel each run of the checkout whose record has
`<run>.host` and no `<run>.end.json`, on that host, as `cancel` does: the hosts in parallel, each within `--max` (5 s
by default). A run that the agent took, ended or does not know is cancelled; its record goes under its lock. A
run unknown within 120 s of its record, and every other run, stays. It MUST exit 0 when no such run stays, else 255.

#### Scenario: The runs of a checkout without an end
- **GIVEN** a checkout with a run that ended, runs without an end on one host, runs of a host that no agent serves,
  and a record without `<run>.host`
- **WHEN** `brd-host cancel-unfinished` runs in it
- **THEN** only the runs without an end get a cancel, each on the host of its record, and a run of a host that refused
  the link gets the refusal of the run before it without a try
- **AND** a run whose cancel the agent took, that ended there or that the agent does not know (`unknown_run`) is in
  `cancelled` with the answer of the agent, and its `<run>.json` and `<run>.host` go, under its `<run>.lock` when that
  file exists; the lock file stays
- **AND** a run whose `<run>.lock` another process holds is cancelled, but its records stay, and its answer says so
- **AND** a run that the agent does not know, whose `<run>.host` is younger than 120 s, stays in `not_cancelled` with
  `unknown_run` and its records: `Client::run` writes them before it sends the start, which can still come
- **AND** a host that does not answer within `--max` keeps its runs in `not_cancelled` with `timed_out`, beside the
  refusals of the other runs, and their records stay
  [@test] crates/host-client/src/unfinished_test.rs (`only_the_runs_without_an_end_are_cancelled_and_a_silent_host_keeps_its_runs_past_max`)
  [@test] crates/bd-host/tests/cli.rs (`a_return_of_a_lease_cancels_only_its_runs_without_an_end_and_a_silent_host_holds_it_within_the_bound`)

#### Scenario: A checkout without run records
- **WHEN** the checkout has no run directory
- **THEN** it connects to no host, makes no directory and answers no run
  [@test] crates/host-client/src/unfinished_test.rs (`a_checkout_without_run_records_connects_to_no_host`)

#### Scenario: The answer
- **WHEN** `cancel-unfinished` ends
- **THEN** with `--json` it prints `{"schema", "cancelled": [{"run", "host", "answer"}], "not_cancelled": [{"run",
  "host", "code", "message"}]}`, else one line per run, `cancelled the run <run> on <host>: <answer>` or `cannot cancel
  the run <run> on <host>: <code>: <message>`, or `no run of this checkout waits for its end here`
  [@test] crates/bd-host/src/cli_test.rs (`cancel_unfinished_says_a_line_per_run_and_takes_a_max`)

### Requirement: follow, cancel, fetch, forget, runs: cancel-unfinished unpins the checkout on the hosts of its pins

`brd-host cancel-unfinished`, which each end of a lease runs, MUST send `Request::Unpin` of the checkout to each host of
its `<alias>.pin` and forget the note once the host took it; a host that does not answer MUST keep its note.

#### Scenario: The end of a lease with pins
- **WHEN** a lease ends whose checkout pinned slots on two hosts, one of which does not answer
- **THEN** the answering host gets the unpin, its note goes, and the other note stays for the next end
  [@test] crates/host-client/src/unfinished_test.rs (`the_end_of_a_lease_unpins_its_slot_on_each_host_of_its_pins`)

### Requirement: follow, cancel, fetch, forget, runs: fetch copies the files of a failed fetch

`brd-host fetch <alias> <run> [--fetch <dir>]...` MUST copy the files of a run whose fetch failed, by the run record
of the checkout of the working directory. An explicit `--fetch` MUST replace the directories of the record.

#### Scenario: A fetch by the run record
- **WHEN** `brd-host fetch <alias> <run>` runs in the checkout of the run
- **THEN** it copies the files of the run that its run record names

#### Scenario: A fetch with --fetch
- **WHEN** `brd-host fetch` has `--fetch <dir>`
- **THEN** those directories replace the directories of the record

#### Scenario: A fetch without a run record
- **WHEN** the checkout has no run record of the run
- **THEN** only the `--fetch` directories come, and without `--fetch` the fetch refuses with `usage`

### Requirement: follow, cancel, fetch, forget, runs: forget removes the files of a run, and the host keeps its end

`brd-host forget <alias> <run>` MUST remove the files of an ended run on the host (its stage, its outputs and its
changes) and keep its spec, its end, its phases and the last 1 MiB of its log. The host MUST keep an ended run for
24 h at most, and of the forgotten runs only the last 100 by their end. A forget cut short MUST be finished by the next
forget or the hourly cleanup, which also forgets each background run that ended, as its client left it to the host.

#### Scenario: A background run that ended
- **WHEN** the hourly cleanup finds a background run that ended and that no client forgot
- **THEN** the run counts as forgotten, among the last 100
  [@test] crates/host-agent/src/cleanup_test.rs (`an_ended_background_run_counts_as_forgotten`)

#### Scenario: A forget of an ended run
- **WHEN** `brd-host forget <alias> <run>` runs for an ended run
- **THEN** the files of the run are gone from the host, and the host keeps its end and the tail of its log
- **AND** a fetch of it refuses with `bad_request` (its files are gone), and a second forget answers `the run <run>
  was forgotten already`
  [@test] crates/host-agent/src/run_test.rs (`a_forgotten_run_keeps_its_end_and_its_log_and_its_files_go`)
  [@test] crates/host-agent/tests/serve.rs (`serve_answers_a_run_on_the_loopback_with_a_real_pool`)
  [@test] crates/bd-host/tests/cli.rs (`follow_cancel_fetch_forget_and_runs_answer_the_runs_of_the_agent`)

#### Scenario: The log of a forgotten run
- **WHEN** the log of a forgotten run is longer than 1 MiB
- **THEN** it keeps its last 1 MiB from the start of an event, after the line `brd-host: the run was forgotten, and its
  log keeps its last 1024 KiB: the first <n> bytes of its log are gone`
- **AND** a follow that opened the log before the cut reads it whole, and a follow from an offset of the log before
  the cut goes on there, or at that line for an offset in the part that went
  [@test] crates/host-agent/tests/serve/follow.rs (`a_follow_across_the_forget_that_cuts_the_log_keeps_its_bytes_and_its_offsets`)
  [@test] crates/host-agent/src/run_test.rs (`the_log_of_a_forgotten_run_keeps_its_tail_from_the_start_of_an_event`)

#### Scenario: More forgotten runs than the host keeps
- **WHEN** a forget or the hourly cleanup finds more than 100 forgotten runs
- **THEN** the ones past the last 100 by their end go, and a run that ended and that nobody forgot stays
  [@test] crates/host-agent/src/run_test.rs (`the_forgotten_runs_past_the_latest_by_their_end_go`)

#### Scenario: A forget cut short
- **WHEN** a forget stopped after it marked the run, with files or the log of the run left as they were
- **THEN** the run counts as forgotten, and the next forget or the hourly cleanup finishes the removal and cuts the log
  once
- **AND** two forgets of one run at once cut its log once, the cleanup skipping a run whose forget goes on
  [@test] crates/host-agent/src/run_test.rs (`a_forget_cut_short_is_finished_by_the_next_one`, `two_forgets_of_one_run_at_once_cut_its_log_once_and_the_record_names_the_log`)

#### Scenario: An ended run that nobody forgets
- **WHEN** a run ended and nobody forgot it
- **THEN** the host keeps it with its files for 24 h
  [@test] crates/host-agent/src/run_test.rs (`a_run_that_ended_a_day_ago_is_removed`)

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
- **THEN** after the runs it says `heavy turn: <held> of <cores> cores held`, what the holders count together, at most the
  sum of what each holds (`heavy turn: free, <cores> cores` without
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

### Requirement: follow, cancel, fetch, forget, runs: the list of the runs stays within one message

The list of `brd-host runs` is one message of the agent, at most 1 MiB. Past it the runs that ended first MUST stay out
of the list, which MUST say how many. A run that goes on MUST be in it.

#### Scenario: More runs than one message holds
- **WHEN** `brd-host runs <alias>` runs on a host whose kept runs take more than 1 MiB
- **THEN** it lists each run that goes on and the last ended ones, and says how many it leaves out, `left_out` with `--json`
  [@test] crates/host-agent/tests/serve/background.rs (`the_list_of_the_runs_stays_within_one_message_and_names_what_goes_on`)

### Requirement: follow, cancel, fetch, forget, runs: runs names the repository and the slot of each run

`RunInfo` of `brd-host runs --json` MUST name the repository of the run with `~/` expanded, as the history line and
`stats` name it (`repo`), and, once a lend gave it a slot, the slot (`slot`): its number `n`, how the lend chose it
(`choice`), `waited`, `cleaned` and, for a miss, why (`missed`). A forgotten run MUST keep its slot; an older agent
sends neither field.

#### Scenario: The slot of a run
- **WHEN** `brd-host runs <alias> --json` runs after the lend of a run
- **THEN** its `RunInfo` has `"repo": "<repository>"` and `"slot": {"n": <n>, "choice": "<choice>"}`, with
  `"waited": true` after a wait in the queue of the slots of any cause (busy slots, runs before it, a fill, an upgrade
  of git), `"cleaned": true` after a clean, and for `idle` `"missed": "<cause>"`; `choice` is `affinity` for the idle
  slot whose last lend had the affinity of the run, `idle` for the idle slot used longest ago, which another affinity
  used last or no run did; a choice or a cause of a later build reads as `other` on an agent of this build
- **AND** a run before its lend, a run that got no slot, and a run of an older agent or supervisor have no `slot`,
  and a reply of an older agent no `repo`: the client shows nothing for them
  [@test] crates/host-agent/tests/serve.rs (`serve_answers_a_run_on_the_loopback_with_a_real_pool`)
  [@test] crates/host-agent/src/run_test.rs (`a_forgotten_run_keeps_its_end_and_its_log_and_its_files_go`)
  [@test] crates/host-link/src/proto_test.rs (`the_end_and_the_forget_of_a_run_info_are_optional_fields_within_the_schema`)

### Requirement: follow, cancel, fetch, forget, runs: A fetch or a forget of a running run refuses

A fetch or a forget of a run that goes on MUST refuse with `bad_request`. A run id that the agent does not keep MUST
refuse with `unknown_run`.

#### Scenario: A run that goes on
- **WHEN** a caller fetches or forgets a run that goes on
- **THEN** the command refuses with `bad_request`
  [@test] crates/bd-host/tests/cli.rs (`follow_cancel_fetch_forget_and_runs_answer_the_runs_of_the_agent`)

#### Scenario: A run that the agent does not keep
- **WHEN** a command names a run id that the agent does not keep
- **THEN** it refuses with `unknown_run`
  [@test] crates/bd-host/tests/cli.rs (`follow_cancel_fetch_forget_and_runs_answer_the_runs_of_the_agent`)

### Requirement: follow, cancel, fetch, forget, runs: The exit codes of these commands

Each of these commands MUST exit 0, or 255 with a refusal, or 2 for a usage error.

#### Scenario: The exits of a command
- **WHEN** one of these commands ends
- **THEN** it exits 0, or 255 with a refusal, or 2 for a usage error
  [@test] crates/bd-host/tests/cli.rs (`follow_cancel_fetch_forget_and_runs_answer_the_runs_of_the_agent`)

### Requirement: follow, cancel, fetch, forget, runs: The name of a set goes to the host of the run

`wait`, `cancel`, `follow`, `fetch` and `forget` MUST take the name of a set for the alias, and MUST go to the member that
`<run>.host` of the checkout of the working directory names. A host file of the name MUST come first. A set without that
file MUST refuse with `usage` and name its members.

#### Scenario: A wait to the name of a set
- **WHEN** a wait names a set and a run that went to one of its members
- **THEN** it waits for the run on that member
- **AND** a run whose host this checkout does not name refuses with `usage` (2), naming the members
  [@test] crates/host-client/src/choose_test.rs (`a_busy_member_that_takes_runs_only_at_once_sends_the_run_to_the_next_one`)
  [@test] crates/bd-host/tests/cli.rs (`a_run_to_a_set_of_hosts_says_its_plan_and_a_wait_to_the_set_goes_to_its_member`)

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

### Requirement: wait: The command line of wait

`brd-host wait [<alias>] <run> [--max <duration>] [--report-fd <n>]` MUST wait for the end of a run of the host for at most `--max`, 9 min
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
brd-host wait [<alias>] <run> [--max <duration>] [--report-fd <n>]
```

#### Scenario: A wait in the background
- **WHEN** a harness runs `brd-host wait <alias> <run> --max 4h` in the background, without stdin and with its stdout
  and stderr in one file, and the run ends within it
- **THEN** the file holds only the lines of the states of the run before the summary, and the wait exits with the exit
  code of the command
- **AND** a SIGHUP of the harness before the end leaves the wait with 130, and the run goes on
  [@test] crates/bd-host/tests/cli.rs (`a_wait_in_the_background_says_only_its_states_and_its_summary_and_exits_with_the_command`)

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
| else of an artifact set, before `artifacts` ended | `waits for the files of its artifact set on <alias>` |
| in the queue of the heavy turn, behind `n` runs | `waits for the heavy turn of <alias>, <n> runs ahead: …` (`first in its queue`, `1 run ahead`) |
| of an artifact set before `artifacts` ended, or not heavy before `exclusive` ended, while an exclusive run holds the host | `waits for the end of a measurement that holds <alias>` |
| else, before `slot` ended | `waits for a host slot of <alias>` |
| `slot` ended | `checks out its commit and prepares on <alias>` |
| `prepare` ended | `runs its command on <alias>` |
| `command` ended | `ended its command; <alias> stages its files` |
| the run ended | `ended on <alias>` |

### Requirement: wait: wait finishes an ended run as run does

At the end of the run a wait MUST take its output into `<run>.log` of the checkout by one `Follow` from its first byte,
before the forget cuts the log on the host, and then finish the run by its record as `run` does: copy its files, apply
its changes, write its end (`<run>.end.json`) and forget it. It MUST then say a summary and exit as `run` would: with
the exit code of the command, or the exit of the refusal by how far the run came (`superseded` 75).

#### Scenario: The end of a run with its record
- **WHEN** the run of a wait ends and the checkout has its record
- **THEN** the wait takes the log, copies the files of the record, forgets the run, writes its end and exits with the
  exit code of the command
- **AND** the summary says `brd-host: run <run> on <alias> exited with <code> after <time> on the host` (`ended with
  <code>` for a refusal), the phases, the copied files, `brd-host: the output of the run: <log> (<n> lines)`, and the
  last 30 lines of the output as they are
  [@test] crates/host-client/src/wait_test.rs (`a_wait_says_each_state_of_the_run_then_takes_its_log_fetches_and_forgets_it_by_its_record`)
  [@test] crates/bd-host/tests/cli.rs (`wait_waits_for_a_run_past_its_max_and_the_next_one_ends_it`)

#### Scenario: A fetch that fails
- **WHEN** the fetch of the end of a wait fails
- **THEN** the wait exits 255, writes no end and keeps the run on the host, and the next wait copies its files again
  [@test] crates/host-client/src/wait_test.rs (`a_wait_whose_fetch_failed_copies_the_files_again_on_the_next_wait`)

#### Scenario: A run that the agent refused
- **WHEN** the agent ended the run with a refusal, such as `superseded`
- **THEN** the wait exits with the exit of that refusal, copies no file, and forgets the run
  [@test] crates/host-client/src/wait_test.rs (`a_superseded_run_exits_75_with_the_refusal_of_the_agent`)

#### Scenario: A checkout without the record
- **WHEN** a wait runs in a checkout that has no record of the run
- **THEN** it says so, takes the log, and neither copies a file nor forgets the run
  [@test] crates/host-client/src/wait_test.rs (`a_wait_in_another_checkout_says_so_and_fetches_nothing`)

### Requirement: wait: One process of a checkout finishes a run

The process that finishes a run in its checkout, a `wait` or the `run` of the run, MUST hold the lock `<run>.lock`
from before its fetch to its end file, so the changes of a run never apply twice. A wait while another process holds
it MUST finish nothing, and a wait or a `run` after the end file MUST answer from it.

#### Scenario: A wait after the end
- **WHEN** a wait runs after an earlier call wrote the end of the run
- **THEN** it says the summary from the end file and exits with its exit, and asks the host only to forget a run that
  is not forgotten
  [@test] crates/host-client/src/wait_test.rs (`a_second_wait_after_the_end_answers_from_the_end_file_and_only_forgets`)

#### Scenario: Another process finishes the run
- **WHEN** a wait runs while another process of the checkout holds the lock of the run
- **THEN** it asks the host nothing and exits 124 with `still_running` at its `--max`
  [@test] crates/host-client/src/wait_test.rs (`a_wait_while_another_process_finishes_the_run_exits_124_and_asks_nothing`)

#### Scenario: A run that a wait finished first
- **WHEN** a wait of the checkout finished the run while its `brd-host run` followed it
- **THEN** the run reports the end of the wait and sends no fetch and no forget, and a run that finished itself writes
  its end
  [@test] crates/host-client/src/run_test.rs (`a_run_that_a_wait_finished_first_reports_its_end_and_fetches_nothing`)

### Requirement: wait: Past --max the run goes on

Past its `--max` a wait MUST leave the run going, send no cancel, and refuse with `still_running` (124), naming the
state of the run and `brd-host wait <alias> <run>`, when the host answered in this call. A wait whose host answered no
poll in the whole `--max` MUST refuse with `timed_out` (255): the run can go on there, and a host that is down does not
keep an agent waiting call after call. `--max` bounds the wait for the end, not the fetch after it.

#### Scenario: A run that goes on past --max
- **WHEN** the run goes on past the `--max` of a wait
- **THEN** the wait exits 124 with `still_running`, the run goes on, and the next wait says its state at once and ends it
  [@test] crates/host-client/src/wait_test.rs (`a_wait_past_its_max_leaves_the_run_going_and_exits_124_and_the_next_one_ends_it`)
  [@test] crates/bd-host/tests/cli.rs (`wait_waits_for_a_run_past_its_max_and_the_next_one_ends_it`)

#### Scenario: A host that never answers
- **WHEN** no poll of a wait gets an answer before its `--max`
- **THEN** the wait exits 255 with `timed_out`
  [@test] crates/host-client/src/wait_test.rs (`a_wait_whose_host_never_answers_exits_255_with_timed_out`)

### Requirement: wait: Ctrl+C leaves a wait

The first Ctrl+C, SIGTERM or SIGHUP MUST leave a wait with 130 and `interrupted: Ctrl+C, SIGTERM or SIGHUP left the
wait of the run <run>, which goes on on <alias>: `brd-host wait <alias> <run>` waits again`, and send no cancel.

#### Scenario: Ctrl+C during a wait
- **WHEN** the user presses Ctrl+C during a wait, or a tool sends it SIGTERM or SIGHUP
- **THEN** the wait leaves with 130, sends no cancel, and the run goes on
  [@test] crates/host-client/src/wait_test.rs (`ctrl_c_leaves_a_wait_and_the_run_goes_on`)

### Requirement: wait: --report-fd writes the report of the run

With `--report-fd <n>`, `wait` MUST write one `RunReport` JSON object (`schema: 1`) and a line end to descriptor `n` on
every exit path after argument parsing, matching `run --report-fd`: completion, cached `RunEnd`, `still_running` (124),
`interrupted` (130), `unknown_run` (255), and fetch or usage refusals. A closed descriptor MUST refuse with `usage` (2).

#### Scenario: wait --report-fd writes RunReport on every exit path
- **WHEN** a caller runs `brd-host wait [<alias>] <run> --report-fd <n>` and the wait finishes, reads a cached `RunEnd`,
  times out (`still_running`, 124), is interrupted (130), or refuses (`unknown_run`, failed fetch, or `usage`)
- **THEN** descriptor `n` receives one `RunReport` (`schema: 1`) JSON line with `exit`, `command_exit`, `refusal`,
  `phases`, `fetched`, `applied_files`, and metadata from the local `RunRecord` (or `RunInfo` when absent)
- **AND** legacy `RunRecord` files without optional metadata fields still deserialize with defaults
  [@test] crates/host-client/src/wait_test.rs (`wait_report_covers_every_exit_path_and_record_shape`)
  [@test] crates/host-client/src/record_test.rs (`a_run_record_names_what_a_fetch_takes_and_old_records_go`)
  [@test] crates/bd-host/tests/cli.rs (`wait_report_fd_writes_run_report_for_still_running_completion_and_cached_end`)

#### Scenario: wait --report-fd refuses a closed descriptor with usage
- **WHEN** `brd-host wait [<alias>] <run> --report-fd <n>` starts with a negative or closed descriptor `n`
- **THEN** it refuses with `usage` (exit 2) before contacting any host
  [@test] crates/bd-host/src/cli_test.rs (`wait_report_fd_parses_refuses_closed_fd_and_writes_report_on_refusal`)
  [@test] crates/bd-host/tests/cli.rs (`wait_report_fd_writes_run_report_for_still_running_completion_and_cached_end`)

### Requirement: set: The command line of set

`brd-host set <name> <alias>... [--idle-only <alias>]... [--json]` MUST write the set of hosts `<name>` with its members
in their order, the members of `--idle-only` taking runs only at once; without aliases it MUST print the set.

#### Scenario: The synopsis of set
- **WHEN** a caller runs `brd-host set`
- **THEN** it takes this command line, and prints `set <name>: <member>, <member> (only at once); <path>` or, with
  `--json`, the set as its file holds it
  [@test] crates/bd-host/tests/cli.rs (`a_run_to_a_set_of_hosts_says_its_plan_and_a_wait_to_the_set_goes_to_its_member`)

```sh
brd-host set <name> [<alias>]... [--idle-only <alias>]... [--json]
```

### Requirement: set: A set names its members and never an alias

A set MUST name at least one member, each a host file, once. Its name MUST NOT be the alias of a host file, which
refuses with `usage`, and `idle_only` MUST stay in the file of the set, never in a host file.

#### Scenario: A set and its file
- **WHEN** `set` writes a set
- **THEN** the set reads back as it was written, and its name is no host
- **AND** the alias of a host file, a member twice or no member refuses with `usage`, and a member without a host file
  with `no_host`
  [@test] crates/host-client/src/config_test.rs (`a_set_of_hosts_names_its_members_and_never_an_alias`)

### Requirement: hello: hello prints the answer of the agent

`brd-host hello <alias> [--json]` MUST connect, send the hello and print the answer of the agent. With `--json` it
MUST print one JSON object of the shape of the golden JSON below on stdout.

```json golden=hello
{
  "schema": 1,
  "alias": "studio",
  "address": "192.168.1.20:7742",
  "agent": {
    "version": "0.37.0",
    "build": "5e1f0c3a9b7d4e2f8a6c1b3d5e7f9a0b2c4d6e8f1a3b5c7d9e0f2a4b6c8d0e1f",
    "schema": 1,
    "os": "macos",
    "arch": "aarch64",
    "features": ["upgrade", "disk", "trim"],
    "profile": {
      "cores": 24,
      "memory_mib": 196608,
      "summary": "Mac Studio",
      "capabilities": ["macos", "xcode"]
    }
  },
  "client": {
    "version": "0.37.0",
    "build": "5e1f0c3a9b7d4e2f8a6c1b3d5e7f9a0b2c4d6e8f1a3b5c7d9e0f2a4b6c8d0e1f",
    "schema": 1
  },
  "same_build": true
}
```

#### Scenario: hello --json
- **WHEN** `brd-host hello <alias> --json` gets the answer of the agent
- **THEN** it prints one JSON object of the shape of the golden JSON on stdout
  [@test] crates/host-client/src/report_test.rs (`the_hello_is_the_golden_json_of_the_spec`)

### Requirement: hello: The hello names the build and the version of each end

`build` MUST be the SHA-256 of the binary, which names a build. `version` MUST be the version of Branch Deck.
`same_build` MUST tell whether both ends run the same build.

#### Scenario: Both ends of one build
- **WHEN** the client and the agent run the same binary
- **THEN** both `build` are its SHA-256, and `same_build` is `true`
  [@test] crates/host-client/src/report_test.rs (`the_hello_is_the_golden_json_of_the_spec`)

### Requirement: hello: A refusal of hello --json has its own shape

A refusal MUST print `{"schema": 1, "alias", "refusal": {"code", "message"}}` with `--json` and exit 255.

#### Scenario: A hello that the host refuses
- **WHEN** `brd-host hello <alias> --json` gets no answer of the agent, or a refusal
- **THEN** it prints `{"schema": 1, "alias", "refusal": {"code", "message"}}` and exits 255
  [@test] crates/host-client/src/report_test.rs (`the_hello_is_the_golden_json_of_the_spec`)

### Requirement: hello: A hello of another schema refuses

A hello of another schema MUST refuse with `schema` (exit 75 for a run).

#### Scenario: An agent of another schema
- **WHEN** the agent answers the hello with another schema
- **THEN** the client refuses with `schema`, exit 75 for a run
  [@test] crates/host-client/src/host_test.rs (`another_schema_refuses_and_another_build_runs_with_a_hint`)

### Requirement: hello: A hello of another build runs with a hint

A hello of the same schema and another build MUST let the run go on, with one line that names
`brd-host upgrade <alias>`, says that runs work across builds, and that the upgrade waits for the user, so an agent
that reads only the output neither stops nor upgrades on its own.

#### Scenario: An agent of another build
- **WHEN** the agent answers the hello with the same schema and another build
- **THEN** the run goes on, with the line `brd-host: <alias> runs another build of brd-host (<version> <build>, this
  client <build>); runs work across builds, so this is no error: `brd-host upgrade <alias>` sends this one, only after
  the user agrees`
  [@test] crates/host-client/src/host_test.rs (`another_schema_refuses_and_another_build_runs_with_a_hint`)

### Requirement: hello: The agent reports its hardware and profile.toml in hello

`Reply::Hello` MUST carry an optional `profile` (`feature::PROFILE`) with auto-detected `cores` and `memory_mib` plus
`summary`, `capabilities` and `notes` from `~/.config/brd-host/agent/profile.toml`, reloaded on every `Hello` without
restarting the agent. A missing or malformed `profile.toml` MUST NOT fail `Hello`, falling back to hardware facts only.

#### Scenario: Valid profile.toml is validated, normalized, and reloaded without restart
- **WHEN** `~/.config/brd-host/agent/profile.toml` is created or edited on the host
- **THEN** `HostProfile` normalizes and deduplicates valid capability tags (`[a-z0-9][a-z0-9._-]*`), rejects unknown
  TOML keys, invalid tags, and `notes` over 32 KiB, and the next `Hello` returns the updated profile without restart
  [@test] crates/host-link/src/profile_test.rs (`valid_profile_toml_normalizes_and_deduplicates`, `empty_profile_and_whitespace_fields_become_none`, `unknown_toml_key_is_rejected`, `invalid_capability_tags_are_rejected`, `notes_limit_is_enforced_at_32_kib`)
  [@test] crates/host-link/src/proto_test.rs (`a_hello_round_trips_an_optional_host_profile`)
  [@test] crates/host-agent/tests/serve/link.rs (`hello_reports_hardware_and_reloads_profile_toml_without_restart`)

#### Scenario: Malformed profile.toml falls back to hardware facts
- **WHEN** `~/.config/brd-host/agent/profile.toml` has invalid TOML or fails validation
- **THEN** the agent logs a warning and still answers `Hello` with its auto-detected `cores` and `memory_mib`
  [@test] crates/host-agent/tests/serve/link.rs (`hello_reports_hardware_and_reloads_profile_toml_without_restart`)

### Requirement: hello: The client caches host profiles separately from host files

On every successful `Hello`, the client MUST cache `os`, `arch`, `version` and `profile` in
`~/.config/brd-host/profiles/<alias>.json` (mode 0600), writing only when the cached data changed and never modifying
`hosts/<alias>.json`. Older agents without `profile` MUST still succeed.

#### Scenario: Profile cache writes only on change and leaves host files untouched
- **WHEN** the client connects to a host and receives `Reply::Hello`
- **THEN** it writes `~/.config/brd-host/profiles/<alias>.json` with mode 0600 only when changed, leaves
  `hosts/<alias>.json` untouched, and works when an older agent omits `profile`
  [@test] crates/host-client/src/config_test.rs (`cached_profile_reads_writes_with_0600_and_skips_unchanged_writes`)
  [@test] crates/host-client/src/host_test.rs (`hello_caches_profile_without_touching_host_file_and_works_with_older_agent`)

### Requirement: hosts: hosts lists registered sets and hosts from cache or via parallel refresh

`brd-host hosts [--refresh] [--json]` MUST list registered host sets and hosts with OS/arch, cores/RAM, capabilities and
notes from local cache without network calls by default. With `--refresh`, it and other multi-host commands MUST probe
all hosts concurrently in deterministic alias order, marking unreachable hosts without interrupting the others.
`brd-host list` MUST be the same command: agents look for it under that name.

#### Scenario: Local cached overview without network
- **WHEN** `brd-host hosts [--json]` or `brd-host list` runs without `--refresh`
- **THEN** it reads sets, host files and cached profiles locally without contacting any host
  [@test] crates/host-client/src/hosts_test.rs (`hosts_cached_reads_sets_and_profiles_without_network`)
  [@test] crates/bd-host/src/cli_test.rs (`hosts_command_parses_flags_and_formats_report_and_hello_profile`)

#### Scenario: Parallel refresh and multi-host fan-out tolerate unreachable hosts
- **WHEN** `brd-host hosts --refresh [--json]` or `for_each_host` polls multiple hosts and one is unreachable
- **THEN** all hosts are polled concurrently in deterministic sorted alias order, reachable caches update, and an
  unreachable host keeps its prior cached profile with its refusal reported
  [@test] crates/host-client/src/hosts_test.rs (`for_each_host_runs_in_parallel_and_preserves_order`, `hosts_refreshed_updates_reachable_and_marks_unreachable`)
  [@test] crates/bd-host/tests/cli.rs (`hosts_lists_cached_and_refreshed_profiles_with_partial_unreachability`)

### Requirement: slots: The command line of slots

`brd-host slots` MUST take either the alias of a host or `--local`. `-C <repo>`, `--shrink <n>` and `--sizes`
MUST come only with `--local`, and `--json` with either.

#### Scenario: The synopsis of slots
- **WHEN** a caller runs `brd-host slots`
- **THEN** it takes one of these command lines

```sh
brd-host slots <alias> [--json]
brd-host slots --local [-C <repo>] [--shrink <n>] [--sizes] [--json]
```

### Requirement: slots: slots asks the agent for its lend tables

`brd-host slots <alias>` MUST ask the agent for the lend table of each repository that it served since its first
`Start` (`Request::Slots`): each slot, its state, its run, its affinity, its last use, and the queue. It MUST write
nothing. It MUST mark `(abandoned)` only the slots that the agent named so: the pid of a lend is a process of the host,
which the client cannot look up.

#### Scenario: The slots of a host
- **WHEN** `brd-host slots <alias>` runs
- **THEN** it shows, for each repository that the agent served since its first `Start`, each slot with its state, its
  run, its affinity and its last use, and the queue
- **AND** nothing is written
  [@test] crates/host-link/src/proto_test.rs (`the_slots_of_the_agent_carry_the_lend_table_as_the_pool_writes_it`)

#### Scenario: A lent slot of a live run on the host
- **WHEN** a run of the host holds a slot, and its supervisor is no process of the client
- **THEN** `brd-host slots <alias>` shows the slot lent without `(abandoned)`, and marks a slot `(abandoned)` only when
  the agent named it; an agent of an older build names none, and no slot gets the mark
  [@test] crates/host-agent/src/table_test.rs (`the_lines_mark_the_slots_that_the_machine_of_the_table_found_abandoned`)
  [@test] crates/host-agent/tests/serve.rs (`two_runs_of_one_affinity_run_in_parallel_and_a_third_waits_for_a_slot`)

### Requirement: slots: The reply carries each table as the pool writes it

The reply MUST carry each table as the JSON of its `host-slots.json`, so the protocol keeps no second shape of the
table, and beside it `abandoned`: the numbers of the slots whose run or step is gone by the processes of the host
(`lease_pool::host_slots::is_abandoned`), as the agent judged them there. The field MUST be optional, so the reply of
an older agent parses and marks no slot.

#### Scenario: The reply of Request::Slots
- **WHEN** the agent answers `Request::Slots`
- **THEN** each table is the JSON of its `host-slots.json`, with `abandoned` when the agent judged a slot so
- **AND** a reply without `abandoned` parses with none
  [@test] crates/host-link/src/proto_test.rs (`the_slots_of_the_agent_carry_the_lend_table_as_the_pool_writes_it`, `the_abandoned_slots_come_from_the_agent_and_an_older_agent_names_none`)

### Requirement: slots: --local reads the table without the agent

`--local` MUST read the table of the repository of `-C` on this machine, without the agent, and judge the abandoned
slots by the processes of this machine, whose table it is.

#### Scenario: The table of this machine
- **WHEN** `brd-host slots --local -C <repo>` runs
- **THEN** it shows the lend table of that repository on this machine, without the agent, with `(abandoned)` for a slot
  whose run is gone here
  [@test] crates/bd-host/tests/cli.rs (`slots_shows_the_lend_table_and_shrinks_it_without_the_agent`)
  [@test] crates/host-agent/src/table_test.rs (`the_lines_of_a_table_name_the_limit_the_queue_and_each_slot`, `the_lines_mark_the_slots_that_the_machine_of_the_table_found_abandoned`)

### Requirement: slots: --shrink gives the slots past a limit back in its own process

`--shrink <n>` MUST give the host slots past `n` back to the pool in its own process
(`lease_pool::host_slots::shrink`), also without a running `serve`, and keep `n`, with its time, as the limit of
later fills. The table MUST say that the host keeps at most that many slots (a lent slot past it stays) and that a
fill adds none past it, with the age of the shrink and the command that raises it; `limit` stays the word of the slot
limit of the pool (`brd-host disk`).

#### Scenario: A shrink without the agent
- **WHEN** `brd-host slots --local --shrink <n>` runs, also without a running `serve`
- **THEN** the host slots past `n` go back to the pool
- **AND** `n` stays the limit of later fills
  [@test] crates/bd-host/tests/cli.rs (`slots_shows_the_lend_table_and_shrinks_it_without_the_agent`)

#### Scenario: The line of the limit
- **WHEN** `brd-host slots` shows a table with the limit of a shrink
- **THEN** its first line says `the host keeps at most <n> slots (a fill adds none past it; kept by the shrink of <age>
  ago; `brd-host slots --local -C <repo> --shrink N` on the host raises it)`, and `kept by a shrink` for a limit of a
  build before, which kept no time
  [@test] crates/host-agent/src/table_test.rs (`the_limit_of_a_shrink_says_when_the_shrink_set_it_and_how_to_raise_it`, `the_lines_of_a_table_name_the_limit_the_queue_and_each_slot`)

### Requirement: slots: --sizes measures the directories of the clean rules

`--sizes` MUST measure the directories that the clean rules of each slot name.

#### Scenario: The sizes of the slots
- **WHEN** `brd-host slots --local --sizes` runs
- **THEN** each slot shows the sizes of the directories that its clean rules name
  [@test] crates/host-agent/src/table_test.rs (`the_sizes_measure_the_directories_of_the_clean_rules_of_each_slot`)

### Requirement: disk: The command line of disk

`brd-host disk` MUST take an optional alias of a host, `--fresh` and `--json`.

#### Scenario: The synopsis of disk
- **WHEN** a caller runs `brd-host disk`
- **THEN** it takes this command line

```sh
brd-host disk [<alias>] [--fresh] [--json]
```

### Requirement: disk: disk asks the agent what the pools of its host hold

`brd-host disk <alias>` MUST ask the agent what the lease pools of its host hold on disk (`Request::Disk`, feature
`disk`, every agent of this build has it): the agent answers the report of `brd lease disk --all` for its home
(`pool_disk`, by the first repository of its list that opens), and heartbeats while it walks.

#### Scenario: The disk of a host
- **WHEN** `brd-host disk <alias>` runs against an agent of this build
- **THEN** the agent answers the report of `brd lease disk --all` for its home, and heartbeats while it walks
  [@test] crates/host-link/src/proto_test.rs (`a_request_and_a_reply_have_a_tagged_json_shape`, `an_agent_on_macos_has_the_upgrade_and_every_agent_the_disk_the_trim_and_the_heavy_turn`)
  [@test] crates/host-client/src/run_test.rs (`runs_cancel_slots_disk_trim_and_stats_answer_the_replies_of_the_agent`)

### Requirement: disk: The reply carries the disk report as JSON

The reply MUST carry the report as JSON (`pool_disk::report::DiskReport`), so the protocol keeps no second shape of
it, with the object store of the artifact sets: its objects, their bytes and its budget (`objects`).

#### Scenario: The reply of Request::Disk
- **WHEN** the agent answers `Request::Disk`
- **THEN** the reply is the JSON of `pool_disk::report::DiskReport`, `objects` with the store, which its lines name
  [@test] crates/host-link/src/proto_test.rs (`a_request_and_a_reply_have_a_tagged_json_shape`)
  [@test] crates/pool-disk/src/report_test.rs (`lines_name_the_slot_cache_source_age_and_elapsed_time`)
  [@test] crates/host-agent/tests/serve/artifacts.rs (`a_run_finds_the_copies_of_its_objects_in_bd_host_artifacts_and_the_tree_goes_at_its_end`)

### Requirement: disk: --fresh walks every slot again

`--fresh` MUST walk every slot again.

#### Scenario: disk --fresh
- **WHEN** `brd-host disk <alias> --fresh` runs
- **THEN** the agent walks every slot again

### Requirement: disk: Without an alias disk asks every host

Without an alias `disk` MUST ask every host of the client (`hosts/<alias>.json`), one after the other.

#### Scenario: disk without an alias
- **WHEN** `brd-host disk` runs without an alias
- **THEN** it asks every host of `hosts/<alias>.json`, one after the other

### Requirement: disk: An agent without the feature gets no request

A client MUST check the feature in the hello first: an agent without it gets no request (it would close the
connection on one it does not know) and its host names `agent_failed` with `brd-host upgrade <alias>`.

#### Scenario: An agent of an older build
- **WHEN** the hello of an agent has no feature `disk`
- **THEN** the client sends it no request, and the host names `agent_failed` with `brd-host upgrade <alias>`
  [@test] crates/host-client/src/run_test.rs (`disk_trim_and_stats_of_an_agent_without_the_feature_send_no_request`)

### Requirement: disk: disk prints the reports of the hosts

`--json` MUST print `{"schema", "hosts": [{"alias", "report"} or {"alias", "refusal": {"code", "message"}}]}`;
without it each host MUST be its lines: the free space and the minimum, each pool with its bytes, its slots, its limit
and the free slots past it, the output bases of the main worktree and of gone slots.

#### Scenario: disk --json
- **WHEN** `brd-host disk --json` runs
- **THEN** it prints `{"schema", "hosts": [...]}` with the report or the refusal of each host
  [@test] crates/bd-host/tests/cli.rs (`disk_reports_the_pools_of_the_host`)

#### Scenario: disk without --json
- **WHEN** `brd-host disk` runs without `--json`
- **THEN** each host is its lines: the free space and the minimum, each pool with its bytes, its slots, its limit and
  the free slots past it, the output bases of the main worktree and of gone slots
  [@test] crates/bd-host/tests/cli.rs (`disk_reports_the_pools_of_the_host`)

### Requirement: disk: A host that answers nothing does not stop the others

A host that answers nothing MUST be named and the others go on; the command fails with its refusal only when no host
answered.

#### Scenario: One host of several answers nothing
- **WHEN** one host answers nothing and another answers
- **THEN** the silent host is named, and the others go on

#### Scenario: No host answers
- **WHEN** no host answers
- **THEN** the command fails with its refusal

### Requirement: trim: The command line of trim

`brd-host trim` MUST take an optional alias of a host, `--max <n>`, `--plan` and `--json`.

#### Scenario: The synopsis of trim
- **WHEN** a caller runs `brd-host trim`
- **THEN** it takes this command line

```sh
brd-host trim [<alias>] [--max <n>] [--plan] [--json]
```

### Requirement: trim: trim asks the agent to trim every pool of its host

`brd-host trim <alias>` MUST ask the agent to trim every pool of its host (`Request::Trim`, feature `trim`, every
agent of this build has it), as `brd lease trim` trims the pools of this machine ([brd lease](../lease/spec.md#trim)).

#### Scenario: A trim of a host
- **WHEN** `brd-host trim <alias>` runs against an agent of this build
- **THEN** the agent trims every pool of its host, as `brd lease trim` trims the pools of this machine
  [@test] crates/host-client/src/run_test.rs (`runs_cancel_slots_disk_trim_and_stats_answer_the_replies_of_the_agent`)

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

### Requirement: trim: A signal ends trim at once, and the trim goes on on the host

The first Ctrl+C, SIGTERM or SIGHUP MUST end `brd-host trim` at once with 130 and the line `brd-host: Ctrl+C, SIGTERM or SIGHUP
ends this process; the trim goes on on the host`.

#### Scenario: SIGTERM during a trim
- **WHEN** `brd-host trim <alias>` gets SIGTERM while it waits for the host
- **THEN** it ends at once with 130 and says that the trim goes on on the host
  [@test] crates/bd-host/tests/cli.rs (`sigterm_ends_a_trim_or_an_upgrade_at_once_and_says_what_goes_on_on_the_host`)

### Requirement: trim: --plan names what would go and deletes nothing

`--plan` MUST name what would go and delete nothing.

#### Scenario: trim --plan
- **WHEN** `brd-host trim <alias> --plan` runs
- **THEN** it names what would go, and nothing is deleted
  [@test] crates/bd-host/tests/cli.rs (`trim_plans_and_deletes_the_free_slots_of_the_host`)

### Requirement: trim: The agent heartbeats, refuses during a git upgrade and logs a trim

The agent MUST heartbeat while it deletes, refuse while a live process upgrades git (`GitUpgrading`), and write one
line of its log with the peer and what went.

#### Scenario: A trim that deletes
- **WHEN** the agent deletes the slots of a trim
- **THEN** it heartbeats while it deletes, and writes one line of its log with the peer and what went

#### Scenario: A trim while git upgrades
- **WHEN** a live process upgrades git on the host
- **THEN** the agent refuses the trim (`GitUpgrading`)

### Requirement: trim: The reply carries the trim report as JSON

The reply MUST carry `pool_disk::trim_report::TrimReport` as JSON.

#### Scenario: The reply of Request::Trim
- **WHEN** the agent answers `Request::Trim`
- **THEN** the reply is the JSON of `pool_disk::trim_report::TrimReport`
  [@test] crates/host-client/src/run_test.rs (`runs_cancel_slots_disk_trim_and_stats_answer_the_replies_of_the_agent`)

### Requirement: trim: Without an alias trim asks every host

Without an alias `trim` MUST ask every host of the client, one after the other; an agent without the feature gets no
request and its host names `agent_failed` with `brd-host upgrade <alias>`, as for `disk`.

#### Scenario: trim without an alias
- **WHEN** `brd-host trim` runs without an alias
- **THEN** it asks every host of the client, one after the other

#### Scenario: An agent without the feature trim
- **WHEN** the hello of an agent has no feature `trim`
- **THEN** the client sends it no request, and the host names `agent_failed` with `brd-host upgrade <alias>`
  [@test] crates/host-client/src/run_test.rs (`disk_trim_and_stats_of_an_agent_without_the_feature_send_no_request`)

### Requirement: trim: trim prints the reports of the hosts

`--json` MUST print `{"schema", "hosts": [{"alias", "report"} or {"alias", "refusal": {"code", "message"}}]}`, the
shape of `disk`; without it each host MUST be its lines: what went (with `--plan`: what would go) and the free space
after, then each pool it touched with its slots, its limit, each deleted slot with its bytes and each busy one.

#### Scenario: trim without --json
- **WHEN** `brd-host trim` runs without `--json`
- **THEN** each host is its lines: what went (with `--plan`: what would go) and the free space after
- **AND** each pool it touched with its slots, its limit, each deleted slot with its bytes and each busy one
  [@test] crates/pool-disk/src/trim_report_test.rs (`a_trim_report_counts_each_slot_with_its_output_bases_and_names_only_the_pools_it_touched`)

#### Scenario: trim --json
- **WHEN** `brd-host trim --json` runs
- **THEN** it prints the shape of `disk`, with the report or the refusal of each host

### Requirement: stats: The command line of stats

`brd-host stats` MUST take an optional alias of a host, `--days <n>` of 1 to 90 (7 by default) and `--json`; a count
of days outside them is a usage error.

#### Scenario: The synopsis of stats
- **WHEN** a caller runs `brd-host stats`
- **THEN** it takes this command line, and `--days 91` exits 2
  [@test] crates/bd-host/tests/cli.rs (`stats_summarizes_the_runs_that_ended_on_the_host`)

```sh
brd-host stats [<alias>] [--days <n>] [--json]
```

### Requirement: stats: The agent keeps a line of each ended run for 90 days

`serve` MUST append the line of an ended run to `history/<YYYY-MM>.jsonl` of the month of its end as its run
directory goes, by its age or past the kept forgotten runs, read before the removal and written after it, once per
run; the hourly cleanup MUST remove a month whose every line is more than 90 days old.

#### Scenario: A run directory goes
- **WHEN** the run directory of an ended run goes, a day after its end or past the kept forgotten runs
- **THEN** its line is in the month of its end: the run, the repository, the affinity, the commit, the command in one
  line of at most 200 characters, the key of its measures, its group of `--group`, `heavy`, `exclusive`, its start and end, its exit and
  refusal, `lost`, its phases, its cores, its bytes, its queue and its slot
- **AND** a run that goes on stays and has no line
  [@test] crates/host-agent/src/history_test.rs (`a_run_leaves_its_line_in_the_month_of_its_end_as_its_directory_goes`, `a_forgotten_run_past_the_kept_ones_leaves_its_line_with_its_whole_output`)

#### Scenario: The months past 90 days
- **WHEN** the hourly cleanup runs
- **THEN** a month of the history, of runs or of bases, whose every line is more than 90 days old goes, and the other
  files stay
  [@test] crates/host-agent/src/history_test.rs (`the_months_of_the_history_past_ninety_days_go`)

### Requirement: stats: The agent counts the bytes of a run and of a base

A pack MUST add the bytes that came to `pack.json` of its run, a fetch the bytes that it sent to `fetched.json`, and
the output of a run MUST count its log with what a forget cut of it; a pack of a base MUST add a line to
`history/bases-<YYYY-MM>.jsonl`.

#### Scenario: A pack, a fetch and a base
- **WHEN** a pack of a run lands, a fetch sends the files of a run, or a pack of a base lands
- **THEN** `pack.json` and `fetched.json` of the run hold the bytes and the count of its packs and fetches, and the
  history a line of the base with its bytes
  [@test] crates/host-agent/tests/serve.rs (`a_run_waits_for_its_pack_checks_out_by_the_diff_and_gives_its_slot_back`)
  [@test] crates/host-agent/tests/serve/pack.rs (`a_pack_after_the_end_of_its_run_lands_and_marks_no_run`)
  [@test] crates/host-agent/src/history_test.rs (`a_run_leaves_its_line_in_the_month_of_its_end_as_its_directory_goes`, `a_forgotten_run_past_the_kept_ones_leaves_its_line_with_its_whole_output`)

### Requirement: stats: A heavy run writes its place and its wait in the queue

The supervisor of a heavy run MUST write `queue.json` after its wait for the heavy turn, whatever its end: its place
as the rule of the queue gave it, the holders then, the cores of the host, its expected cores, its need, whether it was
short and how often short runs passed it (`passes.json`), and its wait behind others and for the load of the host; an
exclusive run MUST also write the parts in which it drained the host and waited for the holders before, and their
starts.

#### Scenario: Two heavy runs
- **GIVEN** a heavy run that holds the turn
- **WHEN** a second heavy run waits for it, and both end
- **THEN** `queue.json` of the first names the place 0, no holder and no wait, and that of the second the place 0, one
  holder and its wait behind it
- **AND** a run that is not heavy has no `queue.json`
  [@test] crates/host-agent/tests/serve/heavy.rs (`heavy_runs_of_the_host_run_one_at_a_time_and_a_run_that_is_not_heavy_goes_beside_them`)
  [@test] crates/host-agent/src/history_test.rs (`the_watch_of_a_heavy_run_writes_its_place_and_its_wait_in_the_queue`)

#### Scenario: What a look of the wait finds
- **WHEN** a look finds the run behind a holder or a run before it, or at the head of the queue with no holder
- **THEN** the span until the next look counts behind the others, or for the load of the host, the need follows the
  measure as the heavy turn counts it, and the mark of the run in the queue names its class and its passes
- **AND** for an exclusive head in its drain the span counts for the load of the host and for its drain too
  (`drain_ms`), and the first look of the drain gives `drain_at_ms`; for an exclusive head that waits for the holders
  before its drain it counts behind them and for that wait too (`pending_ms`, `pending_at_ms`); a run that is not
  exclusive writes none of them
- **AND** a need of a later build reads as `other`
  [@test] crates/lease-pool/src/host_history_test.rs (`a_run_in_the_queue_waits_behind_others_or_for_the_load_of_the_host`, `the_clock_of_the_queue_splits_the_wait_by_the_spot_of_each_look`, `the_need_of_a_heavy_run_follows_its_measure`, `a_need_of_a_later_build_reads_as_other`)
  [@test] crates/host-agent/src/history_test.rs (`the_watch_of_a_heavy_run_writes_its_place_and_its_wait_in_the_queue`, `the_watch_of_an_exclusive_run_writes_its_drain`, `the_watch_of_an_exclusive_run_writes_its_wait_for_the_holders`)

### Requirement: stats: A run writes its slot and how its lend chose it

A lend MUST say how it chose the slot (`affinity`, `idle` with why it missed the slot of its affinity, `yielded` for
the idle slot of a pin of another lease), whether it waited in the queue of the slots, whether a clean came since the
last run of the slot, and whether the run got or kept a pin; the supervisor MUST write it to `slot.json`, and the line
of the run MUST carry it as `slot`.

#### Scenario: Each kind of choice
- **WHEN** a run gets the slot that no run used, a run of the same affinity waits for it and gets it as it comes
  free, the next run of that affinity gets it at once, and a run of another affinity waits for it and gets it
- **THEN** their lends say `idle`, `affinity` after a wait, `affinity`, and `idle` after a wait; a repeat of a lend
  that the run holds already says no choice, which no supervisor asks for
- **AND** the line of the run has `"slot": {"n": <n>, "choice": "<choice>", "waited": true}`, `waited` only after a
  wait; a line of a supervisor of a build before it has no `slot`, and a choice of a later build reads as `other`
  [@test] crates/bd-lease/src/host_slots_test.rs (`a_lend_says_whether_it_got_the_slot_of_its_affinity_and_whether_it_waited`)
  [@test] crates/host-agent/src/history_test.rs (`a_run_leaves_its_line_in_the_month_of_its_end_as_its_directory_goes`)
  [@test] crates/lease-pool/src/host_history_test.rs (`the_summary_counts_per_repository_the_runs_that_got_the_slot_of_their_affinity`)

#### Scenario: Two idle slots
- **WHEN** two slots are idle, one of them used last by the affinity of the run and the other idle longer
- **THEN** the lend takes the slot of the affinity and says `affinity`; a run of an affinity that neither had takes
  the slot idle longest and says `idle`, though another affinity used the other one later
  [@test] crates/bd-lease/src/host_slots_test.rs (`a_lend_names_the_slot_of_its_affinity_over_one_idle_longer_and_else_the_one_idle_longest`)

#### Scenario: A clean since the last run of the slot
- **WHEN** the slot of an affinity is cleaned after the give-back of its run, by hand, by the clean after a run once
  one is due, by the idle clean, or by a relief, and the next run of that affinity gets it
- **THEN** its lend says `affinity` and `cleaned`, and the line has `"cleaned": true`; the run after a give-back with
  no clean says no `cleaned`; a table whose give-back wrote no `returned` (a build before it) counts the clean of the
  second of the last lend or later
- **AND** a last run of the affinity that ended before its checkout (a refusal while it waited for its pack, a cancel)
  leaves the files of the checkout before it, and the next lend says `affinity` without `cleaned`: the table does not
  tell it
  [@test] crates/bd-lease/src/host_slots_test.rs (`a_lend_of_the_slot_of_its_affinity_says_whether_a_clean_came_since_its_last_run`)
  [@test] crates/lease-pool/src/host_history_test.rs (`the_summary_counts_per_repository_the_runs_that_got_the_slot_of_their_affinity`)

#### Scenario: A lend that took the slot of a pin
- **WHEN** no idle slot without a pin is left and a run of another checkout takes the idle slot of a pin
- **THEN** its lend says `yielded`, why it missed the slot of its affinity, whether it pinned the slot, and how long the
  pin it took was idle; the line has `"choice": "yielded"`, `"pinned": true` for a run that pinned it and
  `"yielded_idle_ms"`
- **AND** the summary counts the yields of a repository and the median time the pins they took were idle: `; <n> took
  the idle slot of a pin of another lease, idle p50 <time>` in the line of its slots
  [@test] crates/bd-lease/src/host_slots_test.rs (`a_run_of_another_checkout_takes_the_idle_pin_used_longest_ago_once_no_unpinned_slot_is_idle`)
  [@test] crates/lease-pool/src/host_history_test.rs (`the_summary_counts_the_runs_that_took_the_idle_slot_of_a_pin`)

#### Scenario: Why a lend missed the slot of its affinity
- **WHEN** a lend of `idle` or `yielded` finds no idle slot whose last lend had the affinity of the run
- **THEN** it says `missed`: `lent` when a slot of the affinity is lent to another run of the same checkout,
  `unavailable` when one is not ready for a run (its give-back, clean, shrink or fill, a quarantine, a lease not
  `ready`), else `no_slot`; a repeat says none
  [@test] crates/bd-lease/src/host_slots_test.rs (`a_lend_that_misses_the_slot_of_its_affinity_says_why`)

### Requirement: stats: serve keeps a series of the heavy turn by the minute

While a heavy run holds cores or waits, a writer of `serve` MUST append one minute a minute to
`history/turn-<YYYY-MM-DD>.jsonl`: the busy cores, the holders, the head and its fit, and why no run started. The
sampler MUST hand it each sample without a wait. A day MUST stop at 4 MiB; the cleanup MUST remove the days past 30. A
minute MUST read with the fields of an older build that this one does not know.

#### Scenario: A minute of the heavy turn
- **WHEN** a heavy run holds cores, a second one waits for the whole host, and a minute passes
- **THEN** the series of the day has a minute that names the holder, what it counts, the mean of its command and its last
  sample, what the holders count together (`held`), the head, its need and whether it fits, the cores of the host, the mean and the most busy cores of the minute and the busy cores
  outside the heavy runs, and the cause `whole_host`
- **AND** a turn without a heavy run writes no minute
- **AND** the writer runs on a thread of its own: the sampler hands it each sample through a queue of 64 without a
  wait, so a writer that lags, fails or panics leaves each sample of `host.json` fresh; a failure is said in the log
  once per state, a panic ends the minute and not the writer
- **AND** a cause or a drain state of a later build reads as `other`, so a minute and a summary of a later agent read
- **AND** a minute and a summary of a build that kept the dry backfill (`backfills`, `dry_holders`, `backfill_minutes`,
  `backfill_runs`) read, their dry starts left out
  [@test] crates/host-agent/tests/serve/heavy.rs (`serve_writes_the_series_of_the_heavy_turn_while_heavy_runs_hold_or_wait`)
  [@test] crates/lease-pool/src/host_series_test.rs (`a_minute_names_the_holders_the_head_and_why_no_run_started`, `a_value_of_a_later_build_reads_as_other`, `a_minute_of_the_dry_backfill_still_reads`)
  [@test] crates/host-agent/src/series_test.rs (`the_samples_of_a_minute_give_their_mean_and_their_most`, `a_slow_or_failing_series_leaves_the_samples_of_the_host_fresh`, `the_writer_of_the_series_says_a_failure_once_per_state_and_outlives_a_panic`)

#### Scenario: Why no run started
- **WHEN** a minute judges the run that can start: the head, or the run that may pass an exclusive head whose drain
  ended
- **THEN** its cause is `exclusive` while an exclusive run holds, `drain`, `pending` or `quiet` for an exclusive head
  that drains, waits for the holders, or waits for a quiet host with no run behind it to pass, `whole_host` for a run of
  the whole host, `whole_holder` for a holder whose command runs and that counts the whole host, `slots` when it would
  fit but for the holders before their command, else `cores`
- **AND** a run that fits has no cause: it starts at its next look
  [@test] crates/lease-pool/src/host_series_test.rs (`a_minute_names_the_holders_the_head_and_why_no_run_started`, `a_minute_names_the_phase_of_an_exclusive_run`)

#### Scenario: The days of the series
- **WHEN** minutes come on two UTC days, a day holds 4 MiB, and the hourly cleanup runs
- **THEN** each day has its own file, a full day takes no more minutes, a read gives the minutes of its window, and a day more than 30 days old goes while the history of the runs stays
  [@test] crates/host-agent/src/series_test.rs (`the_series_keeps_a_file_a_day_bounded_by_its_bytes_and_its_age`)

#### Scenario: A minute of a load outside the heavy runs
- **WHEN** the load outside the heavy runs of a minute reaches 4.0 cores
- **THEN** the minute names the processes outside every run that used the most since the minute before, at most 5,
  each from 0.1 core up, with its pid, its command (80 characters at most), its cores and its working directory
  (`outsiders`); the supervisors of the runs, the Bazel servers of the lent slots, the processes whose environment
  names one of those runs and every descendant of any are no outsiders
- **AND** a process whose environment names a run that ended is an outsider with the id of that run (`run`), and the
  summary names it apart, `<command> (left by an ended run)`
- **AND** a process that reaped a process of a run since the minute before (a root of a run or its descendant then)
  counts only its own CPU time for that minute, so `serve`, which reaps the supervisor of each run, is no outsider by
  the command of the run
- **AND** the summary of `brd-host stats` names the commands of the outsiders of its minutes, the most core minutes
  first: `outside the runs, in the minutes of a load of 4.0 or more: <command> <n> min at <cores>, …`
  [@test] crates/host-agent/src/outsiders_test.rs (`a_busy_process_outside_every_run_is_named_and_one_of_a_run_is_not`, `the_descendants_of_a_process_of_a_run_are_the_runs`, `a_parent_is_no_outsider_by_the_cpu_time_of_a_run_that_it_reaped`, `a_detached_process_is_of_the_run_that_its_environment_names`)
  [@test] crates/lease-pool/src/host_series_test.rs (`the_summary_sums_the_outsiders_of_the_minutes_by_their_command`)

### Requirement: stats: stats asks the agent for the summary of its runs

`brd-host stats <alias>` MUST ask the agent for the summary of the runs that ended in the last `--days` days
(`Request::Stats`, feature `stats`): the agent sums the lines of the history in that window and the ended runs that
it still keeps, heartbeats while it reads, and answers the summary as JSON (`lease_pool::host_history::StatsReport`).

#### Scenario: The summary of a host
- **WHEN** `brd-host stats <alias>` runs against an agent of this build
- **THEN** the agent answers the summary of its history and of the ended runs that it keeps, no run that goes on, and
  skips a line that does not parse
  [@test] crates/host-link/src/proto_test.rs (`a_request_and_a_reply_have_a_tagged_json_shape`, `an_agent_on_macos_has_the_upgrade_and_every_agent_the_disk_the_trim_and_the_heavy_turn`)
  [@test] crates/host-client/src/run_test.rs (`runs_cancel_slots_disk_trim_and_stats_answer_the_replies_of_the_agent`)
  [@test] crates/host-agent/src/history_test.rs (`the_summary_reads_the_lines_of_its_window_and_the_ended_runs_that_the_agent_keeps`)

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

### Requirement: stats: The end of a run says whether a cancel interrupted its command

When the supervisor sent the command group the SIGINT of a cancel or a stop signal, it MUST write `"cancelled": true`
into `exit.json`, whatever code the command then exited with, and the line MUST carry it; a cancel after the command
exited MUST leave the run complete. Such a run MUST count as no failure, as an outcome of its own, and in no spread.

#### Scenario: A cancel of a command that traps SIGINT
- **WHEN** a cancel interrupts a command that exits 7 in its trap, or one that ignores SIGINT and gets SIGKILL (137)
- **THEN** `exit.json` has `"cancelled": true` beside the exit code of the command, and the line `"cancelled": true`
- **AND** a run that no cancel interrupted has no `cancelled`; a line of a build before it tells a cancel only by the
  exit 130
- **AND** in the outcomes of the summary it is `cancelled at exit <code> <runs>`, apart from the same exit that no
  cancel caused
  [@test] crates/host-agent/tests/serve/signals.rs (`a_cancel_interrupts_the_command_group`, `a_command_that_ignores_sigint_gets_sigkill_after_the_grace_time`)
  [@test] crates/host-agent/tests/serve.rs (`serve_answers_a_run_on_the_loopback_with_a_real_pool`)
  [@test] crates/host-agent/src/history_test.rs (`the_line_of_a_run_whose_command_a_cancel_interrupted_says_so_whatever_its_exit`, `a_run_leaves_its_line_in_the_month_of_its_end_as_its_directory_goes`)
  [@test] crates/lease-pool/src/host_history_test.rs (`the_summary_counts_per_repository_the_runs_that_got_the_slot_of_their_affinity`)

#### Scenario: A cancel after the command exited
- **WHEN** a cancel comes after the command exited, while the supervisor ends the processes that it left in its group
- **THEN** the run ends with the exit of the command and no `cancelled`
  [@test] crates/host-agent/tests/serve/signals.rs (`a_cancel_after_the_command_exited_leaves_its_run_complete`)

### Requirement: stats: The summary counts the runs that got the slot of their affinity

Per repository, the summary MUST count the runs whose line names their slot, the warm hits, the hits on a slot cleaned
since, the runs that waited, and the misses by cause; per command of the repository, the 10 with the most runs and the
rest in one entry, it MUST give its runs and hits and, for the warm hits, the cleaned hits and the misses, the runs whose
command ran to its end with the p50 and p90 of their `command`, `checkout` and `prepare`.

#### Scenario: The slots of two repositories
- **WHEN** the agent sums a window whose lines name their slots in two repositories
- **THEN** the summary has `slots`, one entry per repository by its path as written with `~/` expanded (two spellings
  of one repository, a symlink or a trailing `/`, are two entries): `repo`, `runs`, `affinity`, `cleaned`, `waited`,
  `misses` (`first`, `taken`, `lent`, `unavailable`, `other`) and `commands`, each with `command_key`, `command`,
  `measure_as`, `runs`, `affinity`, `cleaned` and the buckets `warm`, `after_clean` and `missed`
  (`{"runs", "command_ms", "checkout_ms", "prepare_ms"}`, the spreads `{"p50", "p90"}`, none without a run whose
  command ran to its end: a cancel whatever its exit, a refusal or a lost supervisor leaves a run out), and
  `other_commands` (`{"commands", "runs"}`) past the 10
- **AND** a miss of `no_slot` is `first` when no line of the window whose lend came earlier (the end of its phase
  `slot`, not its start: a heavy run waits before its lend) names a slot of its affinity in the repository, so a
  checkout whose last run came before the window counts as first, else `taken`; a cause or a choice of a later build
  is `other`, and a report of an agent before the causes names the runs on another slot without them
- **AND** its lines, after the heavy queue, are `slots of <repo>: <runs> run(s) with a slot: <n> warm on the slot of
  their checkout (<percent> %), <n> on it cleaned since, <n> on another slot (<n> first of their checkout in the
  window, <n> whose slot another checkout took since, <n> whose slot another run of their checkout had, <n> whose slot
  was not ready, <n> of another cause); <n> waited in the queue of the slots`, then per command `<runs> run(s), <hits>
  on the slot of their checkout; warm <n> run(s), command p50 <time> p90 <time>, checkout p50 <time>, prepare p50
  <time>; after a clean …; missed …: <command>` and `<n> other command(s): <n> run(s)`, a part of no run left out
- **AND** a bucket of fewer than 5 runs prints `<n> run(s), too few for a p50`, and the JSON keeps its spreads with
  its runs
- **AND** the buckets compare the runs of one command, not of one size of change: a miss of a small change can take
  less than a hit of a large one
- **AND** a window without a slot of record, and an agent of an older build, give no `slots`
  [@test] crates/lease-pool/src/host_history_test.rs (`the_summary_counts_per_repository_the_runs_that_got_the_slot_of_their_affinity`, `the_lends_of_a_repository_name_the_commands_with_the_most_runs_and_the_rest_in_one_entry`, `the_first_run_of_a_checkout_is_the_first_lend_not_the_first_start`, `the_slots_of_a_report_without_the_causes_of_its_misses_read_without_them`)

### Requirement: stats: An agent without the feature gets no request

A client MUST check the feature `stats` in the hello first: an agent without it gets no request, and its host names
`agent_failed` with `brd-host upgrade <alias>`.

#### Scenario: An agent of an older build
- **WHEN** the hello of an agent has no feature `stats`
- **THEN** the client sends it no request, and the host names `agent_failed` with `brd-host upgrade <alias>`
  [@test] crates/host-client/src/run_test.rs (`disk_trim_and_stats_of_an_agent_without_the_feature_send_no_request`)

### Requirement: stats: stats prints the summaries of the hosts

Without an alias `stats` MUST ask every host of the client, one after the other, and a host that answers nothing MUST
be named while the others go on; `--json` MUST print `{"schema", "hosts": [{"alias", "report"} or {"alias",
"refusal"}]}`, and without it each host MUST be the lines of its summary.

#### Scenario: stats with and without --json
- **WHEN** `brd-host stats --json` and `brd-host stats` run
- **THEN** the first prints the summary of each host as JSON, and the second its lines: the runs, the waits and the
  work, the queue, the outcomes, the cores, the commands by their wait and the bytes
  [@test] crates/bd-host/tests/cli.rs (`stats_summarizes_the_runs_that_ended_on_the_host`)
  [@test] crates/lease-pool/src/host_history_test.rs (`the_lines_of_a_summary`)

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

### Requirement: setup: setup prepares a host over ssh

`brd-host setup <alias>` MUST prepare a host over ssh, run by the user only: copy `--binary`, else this executable, to
`~/.local/bin/brd-host` of the host when the host has no file of that build there (another SHA-256, or a link); run `~/.local/bin/brd-host setup --agent --client <the fingerprint of this client> --name <name>` there; and write the host file from its answer.

#### Scenario: A setup of a host
- **WHEN** the user runs `brd-host setup <alias>`
- **THEN** it copies `--binary`, else this executable, to `~/.local/bin/brd-host` of the host when the host has no
  file of that build there: another build, or a link such as the one of `brd install`
- **AND** it runs the agent setup there and writes the host file from its answer
  [@test] crates/host-client/src/setup_test.rs (`setup_copies_the_binary_runs_the_agent_setup_and_writes_the_host_file`)

### Requirement: setup: A host of another platform takes the brd-host of its package

Without `--binary`, when this executable is of another platform than the host, `setup <alias>` MUST copy the brd-host
of the package of the host, `/usr/bin/brd-host`, to `~/.local/bin/brd-host` there when the SHA-256 differs, and send
none of its own binary. A host without the package MUST refuse with `agent_failed` before a copy. A binary that
`--binary` names MUST go whatever its platform.

#### Scenario: A Mac client and a Linux host with the package
- **WHEN** `brd-host setup <alias>` runs on a Mac against a Linux host whose package has another build than
  `~/.local/bin/brd-host`
- **THEN** the probe reads the platform of the host (`uname -sm`), and the SHA-256 of `~/.local/bin/brd-host` and of
  `/usr/bin/brd-host`
- **AND** the host copies `/usr/bin/brd-host` to `~/.local/bin/brd-host` through `.new` and `mv -f`, and this
  executable does not go
- **AND** a host whose `~/.local/bin/brd-host` is that build already copies nothing
  [@test] crates/host-client/src/setup_test.rs (`a_linux_host_takes_the_brd_host_of_its_package_for_a_binary_of_another_platform`, `the_probe_reads_the_platform_and_the_builds_of_the_host`)

#### Scenario: A host of another platform without the package
- **WHEN** the host is of another platform than this executable and has no `/usr/bin/brd-host`
- **THEN** the setup refuses with `agent_failed` after the probe, and names `install.sh` and `--binary`
  [@test] crates/host-client/src/setup_test.rs (`a_host_of_another_platform_without_a_package_is_refused_before_a_copy`)

#### Scenario: A binary that --binary names
- **WHEN** `--binary` names the binary
- **THEN** it goes to the host as before, whatever its platform
  [@test] crates/host-client/src/setup_test.rs (`a_linux_host_takes_the_brd_host_of_its_package_for_a_binary_of_another_platform`)

### Requirement: setup: --via names how the link reaches the agent

`brd-host setup <alias> --via ssh` MUST write `"via": "ssh"` into the host file, and `--via tcp` MUST write a host over
TCP. A setup without `--via` MUST keep the `via` of the host file there is, else `tcp`. The hello of the setup MUST go
the way of the host file that it wrote.

#### Scenario: A setup with --via ssh, and a later one without --via
- **WHEN** the user runs `brd-host setup studio --via ssh`, then `brd-host setup studio`
- **THEN** both write `"via": "ssh"`, and the hello of each setup goes through ssh
- **AND** `brd-host setup studio --via tcp` writes a host over TCP
  [@test] crates/host-client/src/setup_test.rs (`setup_with_via_ssh_writes_the_way_and_a_later_setup_without_via_keeps_it`)

### Requirement: setup: Each ssh call of setup has a deadline

Each ssh call of `setup` MUST have 30 s, the copy 120 s (`ssh_failed`).

#### Scenario: An ssh call past its deadline
- **WHEN** an ssh call runs past 30 s, or the copy past 120 s
- **THEN** the setup refuses with `ssh_failed`
  [@test] crates/host-client/src/setup_test.rs (`setup_copies_the_binary_runs_the_agent_setup_and_writes_the_host_file`)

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
  the runs of a restart, `Delegate=yes` and `DelegateSubgroup=agent` let `serve` group its background runs, and the output goes to the end of `~/.local/state/brd-host/brd-host.log`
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

### Requirement: setup: The agent setup refuses a bad name and a failed launchctl

A client name with a control character MUST refuse with `bad_request`, and a failed `launchctl` with
`launchd_failed`.

#### Scenario: A client name with a control character
- **WHEN** the name of the client has a control character
- **THEN** the agent setup refuses with `bad_request`
  [@test] crates/host-agent/src/setup_test.rs (`the_agent_setup_writes_the_identity_the_allow_list_and_the_launch_agent`)

#### Scenario: A failed launchctl
- **WHEN** a `launchctl` call of the agent setup fails
- **THEN** it refuses with `launchd_failed`

### Requirement: setup: The agent setup puts the binary in place by a rename

When no file is at `~/.local/bin/brd-host`, or only a link, such as the link of `brd install` to the app or to the
package, the agent setup MUST first copy this executable there by a rename. So the service never runs a file that
cargo writes again, that a shrink of a slot deletes, or that is in the bundle of the app or in a package. A file that is
there stays.

#### Scenario: No binary at the path of the LaunchAgent
- **WHEN** the agent setup runs and `~/.local/bin/brd-host` is missing, or a link
- **THEN** it first copies this executable there by a rename
  [@test] crates/host-agent/src/setup_test.rs (`the_agent_setup_writes_the_identity_the_allow_list_and_the_launch_agent`, `a_link_at_the_path_of_the_service_gives_way_to_a_copy`)

#### Scenario: A binary at the path of the LaunchAgent
- **WHEN** `~/.local/bin/brd-host` is there
- **THEN** the file stays

### Requirement: setup: setup --local makes this machine its own host

`brd-host setup --local [<alias>]` MUST make this machine its own host without ssh: put `--binary`, else this
executable, at `~/.local/share/brd-host/agent/brd-host` when another build is there, run the agent setup in process
with that binary and the loopback address as its bind, and write the host file of `127.0.0.1` with the fingerprint of
the agent. `~/.local/bin/brd-host` MUST stay as it is.

#### Scenario: A local setup
- **WHEN** the user runs `brd-host setup --local`
- **THEN** the allow list of the agent of this machine names this client, the LaunchAgent binds `127.0.0.1`, and the
  host file `local.json` names `127.0.0.1`, the port and the fingerprint of the agent
- **AND** no ssh runs, and the hello answers as after `setup <alias>`
  [@test] crates/host-client/src/setup_test.rs (`a_local_setup_pins_the_agent_of_this_machine_on_the_loopback_without_ssh_and_a_request_goes_there`, `a_local_setup_refuses_a_bad_alias_before_the_agent_setup_and_an_agent_setup_without_its_line`)
  [@test] crates/bd-host/tests/cli.rs (`setup_local_makes_this_machine_its_own_host_on_the_loopback_and_a_run_goes_there`)

#### Scenario: The binary of a local host
- **WHEN** `~/.local/share/brd-host/agent/brd-host` is missing or another build
- **THEN** the setup puts a copy of the binary there by a rename, and the LaunchAgent runs that copy
- **AND** a file of the same build stays
- **AND** `~/.local/bin/brd-host` stays as it is: it is the client of this machine, which `brd install` links to the
  bundle of the app, so the client follows the app and launchd never runs a file of the bundle
- **AND** `brd-host upgrade <alias>` replaces the copy, as it replaces the binary of the LaunchAgent of any host
  [@test] crates/host-agent/src/setup_test.rs (`a_local_setup_runs_a_copy_of_its_own_outside_the_path_binds_the_loopback_address_and_leaves_the_client_alone`)
  [@test] crates/bd-host/tests/cli.rs (`setup_local_makes_this_machine_its_own_host_on_the_loopback_and_a_run_goes_there`)

#### Scenario: A run on a local host
- **WHEN** a run goes to the alias of a local host
- **THEN** it connects to `127.0.0.1`, which macOS Local Network privacy never refuses, so no relay through `nc` starts
- **AND** no pack travels when the repository of the host is the repository of the checkout
  [@test] crates/bd-host/tests/cli.rs (`setup_local_makes_this_machine_its_own_host_on_the_loopback_and_a_run_goes_there`)

### Requirement: setup: The agent of a local host keeps this machine as a host

The agent of a local host MUST be the agent of every host: its keeper relieves every pool of this machine below
`branchdeck.leaseMinFree` and prunes ahead of it below one and a half of it, runs `brew upgrade git` below the floor of
the git of a host, and `serve` holds the power assertions while a run goes on. No other machine reaches it.

#### Scenario: The keeper of a local host
- **WHEN** the agent of a local host runs
- **THEN** its keeper fills the host slots of the repositories of its runs, relieves every pool of this machine below
  `branchdeck.leaseMinFree`, prunes ahead of it below one and a half of it, and upgrades the git of Homebrew below the
  floor, as on any host
- **AND** it listens on the loopback address only, so a connection from another machine finds no agent

### Requirement: upgrade: The command line of upgrade

`brd-host upgrade` MUST take the alias of a host, `--binary <path>` and `--force`.

#### Scenario: The synopsis of upgrade
- **WHEN** a caller runs `brd-host upgrade`
- **THEN** it takes this command line

```sh
brd-host upgrade <alias> [--binary <path>] [--force]
```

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

### Requirement: upgrade: A host of another platform takes the brd-host of its package

Without `--binary`, when this executable is of another platform than the hello names and the agent has the feature
`package_upgrade`, `upgrade` MUST send `Request::UpgradeFromPackage` instead of the binary. The agent MUST install a
copy of `/usr/bin/brd-host` of its host through the checks, the previous binary and the watchdog of an upgrade, and
refuse with `upgrade_failed` without the package. The package of the build that runs MUST change nothing without
`--force`.

#### Scenario: A Mac client and a Linux host with the package
- **WHEN** `brd-host upgrade <alias>` runs on a Mac against a Linux agent with `package_upgrade`
- **THEN** the agent takes the brd-host of its package, and the upgrade ends at the hello of that build
- **AND** a package of the build that runs is current: the answer names that build twice, and the agent stays
- **AND** a binary that `--binary` names of another platform refuses, and never falls back to the package
  [@test] crates/host-client/src/upgrade_test.rs (`a_linux_host_takes_the_brd_host_of_its_package_for_this_executable_of_another_platform`)
  [@test] crates/host-agent/tests/serve/upgrade.rs (`an_upgrade_from_the_package_keeps_the_build_that_runs_and_installs_the_package_with_force`)

#### Scenario: The checks of the package
- **WHEN** the agent takes the brd-host of its package
- **THEN** the binary goes through the checks of an upgrade, the current binary stays as `<binary>.previous`, and the
  package stays as it is
- **AND** a host without the package refuses with `upgrade_failed`
  [@test] crates/host-agent/src/upgrade_test.rs (`the_binary_of_the_package_goes_through_the_checks_of_an_upgrade`)
  [@test] crates/host-agent/tests/serve/upgrade.rs (`an_upgrade_from_the_package_keeps_the_build_that_runs_and_installs_the_package_with_force`)

### Requirement: upgrade: A signal ends upgrade at once, and the host keeps a binary that came whole

The first Ctrl+C, SIGTERM or SIGHUP MUST end `brd-host upgrade` at once with 130 and the line `brd-host: Ctrl+C, SIGTERM or
SIGHUP ends this process; the host goes on with an upgrade whose binary came whole`.

#### Scenario: SIGTERM during an upgrade
- **WHEN** `brd-host upgrade <alias>` gets SIGTERM while it waits for the host
- **THEN** it ends at once with 130 and says that the host goes on with an upgrade whose binary came whole
  [@test] crates/bd-host/tests/cli.rs (`sigterm_ends_a_trim_or_an_upgrade_at_once_and_says_what_goes_on_on_the_host`)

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

### Requirement: upgrade: An agent runs upgrade only after the user agrees

An agent MUST run `upgrade` only after the user agrees.

#### Scenario: An agent that wants a new build on a host
- **WHEN** an agent wants to upgrade a host
- **THEN** it runs `brd-host upgrade <alias>` only after the user agrees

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

### Requirement: upgrade: The client connects again after the upgrade

The client MUST connect again every 1 s to 5 s for up to 110 s: the previous build at the end refuses with
`rolled_back`, no answer with `unreachable`. A run goes on through the restart.

#### Scenario: The previous build answers at the end
- **WHEN** the previous build answers at the end of the wait
- **THEN** the upgrade refuses with `rolled_back`

#### Scenario: No answer at the end
- **WHEN** no agent answers within 110 s
- **THEN** the upgrade refuses with `unreachable`

#### Scenario: A run during the upgrade
- **WHEN** a run goes on while the agent restarts
- **THEN** the run goes on through the restart
  [@test] crates/host-agent/tests/serve/upgrade.rs (`an_upgrade_swaps_the_binary_and_ends_serve_and_a_run_and_the_watchdog_see_the_next_serve`)

### Requirement: upgrade: upgrade and setup warn of slots off the home volume of a macOS agent

After an upgrade or a setup of a macOS agent, the client MUST ask the lend tables of the host (`Request::Slots`) and
warn on stderr of each slot below `/Volumes/`, on another volume than the home of the agent, with the two ways out. The
ad-hoc signed agent is a new code identity after each upgrade, and macOS keeps Full Disk Access for an identity, so its
runs on such a volume hang in their checkout. A failed look says nothing.

#### Scenario: A slot on another volume
- **WHEN** an upgrade or a setup of a macOS agent ends, and a repository of the host has a slot below `/Volumes/`
- **THEN** stderr gets `brd-host: warning: slots on <alias> are on another volume than the home of the agent: <repo>
  (<paths>). …` with the two ways out: the pools on the home volume (`git config --unset branchdeck.leasePool` in the
  repository on the host), or Full Disk Access given again to `~/.local/bin/brd-host`
  [@test] crates/host-agent/src/table_test.rs (`the_slots_off_the_home_volume_get_the_warning_of_an_upgrade`)

#### Scenario: Every slot on the home volume
- **WHEN** every slot of the host is on the home volume
- **THEN** the upgrade and the setup say no warning
  [@test] crates/host-agent/src/table_test.rs (`the_slots_off_the_home_volume_get_the_warning_of_an_upgrade`)

### Requirement: upgrade: upgrade replaces an unedited copy of the skill

`upgrade` MUST refresh every installed copy of the skill from another build that has no local edits, and say so; missing copies and copies with local edits stay.

#### Scenario: A copy of the skill of another build
- **WHEN** `upgrade` finds installed copies of another build without local edits
- **THEN** it replaces each copy and says so
  [@test] crates/bd-host/src/skill_test.rs (`a_refresh_replaces_only_an_unedited_copy_of_another_build`, `refresh_updates_each_agent_directory`)

### Requirement: serve: The commands of the agent are commands of brd-host

`serve` and the commands that the agent starts itself (`supervise`, `check --plist`, `watchdog`, `dump-env`, all
hidden) MUST be commands of `brd-host` on macOS and Linux (`host_agent::command`). A refusal of one of them MUST exit
by its code before any run, such as 75 for `lease_failed`.

#### Scenario: A refusal of a command of the agent
- **WHEN** `serve`, `supervise`, `check --plist`, `watchdog` or `dump-env` refuses
- **THEN** it exits by the exit code of its refusal before any run, such as 75 for `lease_failed`

### Requirement: serve: serve prints where it listens

`brd-host serve [--port 7742] [--bind <address>]` MUST listen on every address, or on `--bind` only, and print one
JSON line `{"listening": "<address>", "fingerprint": "<64 hex>"}`, then log on stderr.

#### Scenario: The start of serve
- **WHEN** `brd-host serve` starts
- **THEN** it prints one JSON line `{"listening": "<address>", "fingerprint": "<64 hex>"}`, then logs on stderr
  [@test] crates/host-agent/tests/serve.rs (`serve_answers_a_run_on_the_loopback_with_a_real_pool`)

### Requirement: serve: serve answers the protocol, supervises each start and keeps the slots

`serve` MUST answer the requests of the protocol, start one supervisor per `Start`, and run the keeper thread.

#### Scenario: A run on the loopback
- **WHEN** a client starts a run against `serve`
- **THEN** `serve` answers its requests and starts one supervisor for the `Start`
  [@test] crates/host-agent/tests/serve.rs (`serve_answers_a_run_on_the_loopback_with_a_real_pool`)

### Requirement: serve: A follow gets a new event as the supervisor writes it

A follow MUST send a new event of its run as the supervisor writes it: on macOS a change of the run directory wakes it
(a kqueue), elsewhere it looks every 200 ms.

#### Scenario: A new event of a run
- **WHEN** the supervisor writes a new event of a run
- **THEN** the follow sends it: on macOS a change of the run directory wakes it (a kqueue), elsewhere it looks every
  200 ms
  [@test] crates/host-agent/tests/serve/link.rs (`a_new_event_is_pushed_to_the_follow_on_macos_and_polled_elsewhere`)

### Requirement: serve: A follow ends a run that lost its supervisor

A run that lost its supervisor changes no file, so the follow MUST look at it at least every 1 s and end it; a cancel,
a forget and the list of the runs (`Request::Runs`, which `brd-host runs` shows) MUST end it too, and the hourly cleanup
ends the rest. A run is alive while a process holds the flock of its `lock`, so a pid that another process took since
keeps no run going, and a lost heavy run holds no cores of the heavy turn.

#### Scenario: A killed supervisor
- **WHEN** the supervisor of a run is killed
- **THEN** the follow looks at the run at least every 1 s and ends it, for a cancel too
  [@test] crates/host-agent/tests/serve/signals.rs (`a_killed_supervisor_ends_the_run_for_cancel_and_follow`)

#### Scenario: The list of the runs after a killed supervisor
- **WHEN** `brd-host runs` lists a run whose supervisor was killed
- **THEN** the run reads as finished, not as running, refused `agent_error` with `the supervisor of the run ended
  without an exit code: it was killed, or the host restarted, so whether the command ran to its end is unknown; run it
  again`
  [@test] crates/host-agent/tests/serve/signals.rs (`a_killed_supervisor_ends_its_run_in_the_list_of_the_runs`)

### Requirement: serve: Heavy runs share the cores of the host by their measure

Before its lend, a heavy run MUST take its cores of the heavy turn in the phase `heavy`, waiting while a client
keeps in contact, and free them after its give-back. Only the head of the queue MUST be admitted, or a run past an exclusive head: while it
fits beside the holders and the load of the host, or on a free turn of a quiet host or after 15 min. A new run MUST
join by its group's turn, a short one ahead of those it may pass. Runs side by side MUST count
their means and one joint burst.

#### Scenario: Two heavy runs and one that is not heavy
- **WHEN** a heavy run without a measure holds the turn, a second heavy run starts, and a run that is not heavy starts
- **THEN** the second waits for the turn without a slot, and its command starts only after the first gave the turn back
- **AND** the run that is not heavy runs beside the first at once
- **AND** the first gives the turn back after the give-back of its slot
  [@test] crates/host-agent/tests/serve/heavy.rs (`heavy_runs_of_the_host_run_one_at_a_time_and_a_run_that_is_not_heavy_goes_beside_them`)
  [@test] crates/lease-pool/src/host_turn_test.rs (`heavy_runs_take_the_turn_one_at_a_time_first_come_first`, `a_waiting_run_takes_the_turn_once_the_holder_leaves`, `a_wait_without_the_event_takes_the_turn_at_its_next_look`, `a_wait_whose_time_is_up_answers_its_place_and_keeps_its_ticket`, `a_holder_holds_the_turn_from_the_moment_it_took_it`)

#### Scenario: Heavy runs of a measure
- **WHEN** heavy runs whose commands have a measure wait, on a host of `<cores>` cores (`branchdeck.hostCores` of the
  global git config of the host, else the cores that the system counts)
- **THEN** each in its order is admitted while what it and the holders use together, by their expected cores and their
  means (the next scenario), and the busy cores outside the heavy runs fit `<cores>`, and runs beside them
- **AND** a holder in its first 10 min counts the larger of its expected cores and the live cores of its last sample,
  so a command that got heavier holds more at once
  [@test] crates/lease-pool/src/host_turn_test.rs (`heavy_runs_of_a_measure_share_the_cores_while_they_fit`, `the_live_use_of_a_holder_and_of_the_runs_that_are_not_heavy_count`)
  [@test] crates/host-agent/tests/serve/heavy.rs (`heavy_runs_of_a_measure_share_the_cores_and_a_run_without_one_waits_for_the_whole_host`)

#### Scenario: Bursty runs side by side
- **WHEN** heavy runs whose commands have a measure ask for the turn beside holders of one
- **THEN** the runs count together the sum of their means (the 80th percentile of the means of the last 5 runs of each,
  `mean` of its entry) and the root of the sum of the squares of what each expects above its mean, rounded up to 0.1: on
  a host of 128 cores 15 runs of a mean of 6.0 that expect 15.0 hold 124.9 and a 16th waits
- **AND** one run alone counts its expected cores, and two gates of a mean of 1.0 that expect 16.0 never run at once on
  20 cores
- **AND** a holder that counts its last 5 min counts the mean of the most of each half minute of them as its mean
- **AND** a run without a measure, one of the whole host, and an entry whose `mean` a supervisor of an older build dropped
  as it rewrote `turn.json` count all their cores, as that build counts them; a look of a run that waits puts its `mean`
  back
  [@test] crates/lease-pool/src/host_turn_test.rs (`bursty_runs_count_the_sum_of_their_means_and_one_joint_burst`, `two_gates_that_build_on_most_of_a_small_host_take_turns`, `an_entry_whose_mean_an_older_build_dropped_counts_its_level`, `a_holder_past_its_grace_counts_the_mean_of_its_last_5_min`)
  [@test] crates/lease-pool/src/host_cores_test.rs (`the_expectation_of_a_command_has_the_mean_of_its_last_runs_beside_their_level`)

#### Scenario: A holder past its grace
- **WHEN** a heavy run that is not exclusive holds the turn, 10 min passed since its admission, and its supervisor
  noted its live cores at each sample of the last 5 min, none more than 1 min after the one before (`recent` of its
  entry, the most of each half minute)
- **THEN** it counts the most of those samples, and of its last sample, instead of its expected cores, or of the whole
  host without a measure or with one of `<cores>` or more, and the head of the queue is admitted beside it while it
  fits
- **AND** a burst counts at its next sample: what it holds rises with it; a holder quiet for longer than 5 min that
  bursts then runs over the runs admitted beside it, the risk taken
- **AND** before those 10 min, while its samples span less than 5 min, when its last sample is more than 1 min old, or
  when the most of them leaves less than a fifth of the host beside it, it counts as before; past those 10 min never
  less than the most of its samples of the last 5 min, its last sample too, so a holder of a measure whose peak passes
  its measure counts that peak
- **AND** a supervisor of an older build that rewrites `turn.json` drops `recent`: the holder counts as before until a
  new window spans 5 min
- **AND** a run of the queue without a measure takes the cores the host assumes of one (below), and the measure at the
  end of the run is as before
  [@test] crates/lease-pool/src/host_turn_test.rs (`a_holder_without_a_measure_holds_the_whole_host_in_its_grace_and_then_its_use_of_the_last_5_min`, `a_holder_of_a_measure_counts_its_measure_in_its_grace_and_then_its_use_of_the_last_5_min`, `a_holder_without_a_measure_holds_the_whole_host_still_without_a_window_that_leaves_room`, `a_holder_of_a_measure_past_its_grace_counts_at_least_the_most_of_its_last_5_min`, `the_window_of_the_live_use_keeps_the_most_of_each_half_minute_of_the_last_5_min`)

#### Scenario: Runs of a class
- **WHEN** a run of `--measure-as <class>` ended with a measure, and later runs of the class with other commands wait
- **THEN** they are admitted by the measure of the class, beside each other while they fit
- **AND** a run of a class without a measure takes the cores the host assumes of one, says `<cores> of its <cores of
  the host> cores, as the class <class> has no measure yet (…)` in the line of its wait, and its entry of the turn
  names its class (`measure_as`)
  [@test] crates/host-agent/tests/serve/heavy.rs (`runs_of_a_class_share_its_measure_whatever_their_command`)
  [@test] crates/lease-pool/src/host_runs_test.rs (`the_turn_line_names_the_wait_the_cores_of_each_holder_and_the_runs_ahead`)

#### Scenario: A run that takes the whole host
- **WHEN** a heavy run whose command measured `<cores>` or more, or an entry of a build before the assumed cores without
  a measure, comes to the head of the queue
- **THEN** it waits until no heavy run holds cores, and no heavy run is admitted beside it
- **AND** the runs after it wait behind it, even one that would fit: no run of the queue overtakes its head; only a short
  run new to the queue goes ahead of it, at most 4 times, so none waits forever
  [@test] crates/lease-pool/src/host_turn_test.rs (`a_run_without_a_measure_takes_the_whole_host_and_the_head_of_the_queue_goes_first`, `a_run_without_a_measure_takes_a_busy_free_turn_after_the_load_bound_ahead_of_later_smaller_runs`, `a_run_is_passed_at_most_four_times_and_each_class_keeps_its_order`)
  [@test] crates/host-agent/tests/serve/heavy.rs (`heavy_runs_of_a_measure_share_the_cores_and_a_run_without_one_waits_for_the_whole_host`)

#### Scenario: A short run
- **WHEN** a heavy run joins the queue that is not exclusive, whose command has a measure below `<cores>`, and whose
  last passed runs took at most 2 min: the 80th percentile of the walls of the last 5 runs of the command whose exit
  was 0, of 3 at least (`walls.json` of the heavy turn)
- **THEN** it joins before the first entry from which every entry to the end may be passed: a run that is not short,
  that short runs passed fewer than 4 times, and no exclusive head whose drain began; else at the end; and it is
  admitted as the head of the queue is, beside the holders while it fits
- **AND** each run that it went ahead of counts a pass in `passes.json` of the heavy turn, which builds 1.24 to 1.27
  rewrite without the fields they do not know, keeping these; a run that supersedes a waiting one takes its passes; the short runs keep their order among themselves,
  and so do the others; the join leaves the holders as they are
- **AND** it counts the earliest join of the runs it went ahead of for its 15 min in the queue, so a head that it
  passed on a busy free turn waits no new bound
- **AND** a failed or cancelled run adds no wall; a run without a measure, one that measured `<cores>` or more, and an
  exclusive run are never short; a short run behind an exclusive head whose drain ended starts past it as before
- **AND** its log says `a short run, ~<time> by its last passed runs: goes ahead of <n> run(s) that wait for the heavy
  turn, each passed at most 4 times: run <id> of <repository> (passed <n> time(s)), …`, and `brd-host runs` says
  `run <id> of <repository> waits <time> for <cores> (measured, short: ~<time>)` of it and `, passed by <n> short
  run(s) (at most 4)` of a run that it passed
  [@test] crates/lease-pool/src/host_turn_test.rs (`a_short_run_goes_ahead_of_the_runs_that_wait_for_more_and_runs_beside_the_holder`, `a_run_is_passed_at_most_four_times_and_each_class_keeps_its_order`, `the_passes_of_a_superseded_run_go_to_the_run_that_takes_its_place`, `a_run_without_a_measure_an_exclusive_one_or_one_without_three_passed_walls_is_not_short`, `a_short_run_takes_the_earliest_join_of_the_runs_it_passed_for_the_load_bound`, `a_table_that_an_older_build_rewrote_keeps_the_passes`, `a_short_run_waits_behind_an_exclusive_head_that_drains_and_passes_it_as_before_once_the_drain_ended`)
  [@test] crates/lease-pool/src/host_cores_test.rs (`the_wall_of_a_command_is_of_its_last_passed_runs_over_three_at_least`)
  [@test] crates/host-agent/src/turn_test.rs (`a_short_run_says_whom_it_went_ahead_of_and_the_lines_mark_both`, `the_lines_of_the_heavy_turn_mark_a_short_run_and_the_runs_it_passed`)
  [@test] crates/host-agent/tests/serve/heavy.rs (`a_short_heavy_run_goes_ahead_of_a_run_that_waits_for_the_whole_host`)

#### Scenario: The busy cores of the host
- **WHEN** the host is busy with cores that no holder uses: runs that are not heavy, processes of no run
- **THEN** an admission counts the larger of the live cores of the runs that are not heavy and the busy cores of the
  host by the last sample of the agent (every 2 s, `host.json` of the heavy turn), less the live cores of the holders
  and of the background runs;
  a sample older than 10 s counts as none
- **AND** a run that takes the whole host is admitted only on a quiet host, busy with at most a fifth of its cores (at
  least 1) outside the heavy runs; a run of a measure on a free turn while it fits beside that load, or on a quiet host
  [@test] crates/lease-pool/src/host_turn_test.rs (`the_busy_cores_of_the_host_outside_the_holders_hold_a_heavy_run_back`)

#### Scenario: A busy free turn
- **WHEN** the head of the queue waits on a free turn for a quiet host, or for room beside the busy cores of the host
  outside the heavy runs, which the runs that are not heavy keep busy, as they wait for no heavy run
- **THEN** once it has waited 15 min since it joined the queue, it is admitted whatever that load, a run without a
  measure too, and takes what it needs, the whole host or its measure
- **AND** the later runs, smaller ones that would fit beside the load too, wait behind it as before
- **AND** an exclusive run, a measurement, still waits for its quiet host and its quiet window
  [@test] crates/lease-pool/src/host_turn_test.rs (`a_run_without_a_measure_takes_a_busy_free_turn_after_the_load_bound_ahead_of_later_smaller_runs`)

#### Scenario: A lock of the table that another process holds
- **WHEN** a look of a heavy run that waits finds `turn.lock` held by another process for 2 s
- **THEN** the look ends without an answer and the next look comes as before: the run keeps its place in the queue, and
  a run that has no place yet asks for one again; the wait goes on up to its 2 h, and a cancel ends it as before
- **AND** at once, and once a minute while the lock stays held, its log says `the heavy turn of the host is locked by
  <holder> for <n> s (<path of the lock>); this run keeps its place in the queue and looks again`, or `this run asks
  again for its place in the queue`; `<holder>` is the holder of the record of the lock, else `another process of the
  host`
- **AND** a process that is gone holds no lock: the system frees it with the process
- **AND** a look of a run of the queue reads the table without the lock, so it waits for no lock and writes nothing;
  only a look that the table admits, that starts the drain of an exclusive head, or of a run whose expectation
  changed takes it, and the take decides again under the lock
- **AND** a take of the lock, its holder record (`turn.lock.holder`) and the temporary file of the record wake no run
  that waits: the take of a look of the run itself never wakes it again
  [@test] crates/host-agent/src/turn_test.rs (`a_held_lock_of_the_table_retries_and_the_run_keeps_its_place_in_the_queue`)
  [@test] crates/lease-pool/src/host_turn_test.rs (`a_look_that_changes_nothing_takes_no_lock`)
  [@test] crates/lease-pool/src/table_wake_test.rs (`a_take_of_the_lock_of_the_table_ends_no_wait`)
  [@test] crates/sync-utils/src/host_cpu_test.rs (`the_busy_cores_are_the_busy_part_of_the_ticks_between_two_readings`, `the_ticks_of_proc_stat_count_the_work_as_busy_and_idle_and_iowait_as_not`, `the_ticks_of_this_host_grow`)
  [@test] crates/host-agent/tests/serve/heavy.rs (`serve_samples_the_busy_cores_of_the_host_for_the_heavy_turn`)

#### Scenario: The holder of the build before
- **WHEN** the supervisor of a heavy run of the build before an upgrade holds `heavy.json`, the table of one holder
- **THEN** it holds the whole host for the runs of this build, which wait for it, and `brd-host runs` names it first
  [@test] crates/lease-pool/src/host_turn_test.rs (`the_holder_of_the_build_before_holds_the_whole_host`)

#### Scenario: The line of the wait
- **WHEN** a heavy run waits for the turn
- **THEN** at once and then once a minute its log says `run <id> waits <time> for the heavy turn of the host, <need>,
  <time> left: <holders>, the host is busy with <cores> of <cores of the host> cores outside the heavy runs, <n> runs
  ahead: <id> of <repository> (<command>), …; a wait, not a hang: do not cancel it and do not run it on the client;
  `brd-host runs <host>` shows the heavy turn`
- **AND** `<need>` is `<cores> of its <cores of the host> cores`, `all its <cores of the host> cores, as the command
  has no measure yet (a command whose text changes every run never gets one: `--measure-as <class>` gives it one)`,
  of a run of a class `all its <cores of the host> cores, as the class <class> has no measure yet`, or `all its <cores
  of the host> cores, as the command measured <cores>`; each holder is `run <id>
  of <repository> holds <cores> for <time> (<command>, measured)`, `(<command>, live, above its measure)`, `holds
  the whole host for <time> (<command>, no measure)`, or past its grace `(<command>, no measure: it held the whole host
  for its first 10 min, now its live use of the last 5 min)` and `(<command>, measured <cores>: it held that for its
  first 10 min, now its live use of the last 5 min)`; without a holder `no heavy run holds cores`; without a fresh
  sample of the host, `runs that are not heavy use <cores>` instead of the busy cores, and only when they use cores
- **AND** a run of `--group` is `run <id> in the group <group> waits …`, and a holder or a run ahead of one `<id> of
  <repository> in the group <group>`
- **AND** after the wait it says `took the heavy turn of the host after <n> s`, and with a fresh sample of the host `,
  the host busy with <cores> of its <cores of the host> cores`, the sample that its admission read
  [@test] crates/lease-pool/src/host_runs_test.rs (`the_turn_line_names_the_wait_the_cores_of_each_holder_and_the_runs_ahead`)
  [@test] crates/host-agent/src/turn_test.rs (`a_heavy_run_says_its_wait_at_once_and_a_stop_ends_it`)
  [@test] crates/lease-pool/src/host_turn_test.rs (`the_command_of_an_entry_is_one_line_of_at_most_200_characters`)
  [@test] crates/host-agent/tests/serve/heavy.rs (`the_line_of_a_heavy_wait_comes_again_with_the_time_waited_and_the_time_left`)

#### Scenario: A cancel in the heavy queue
- **WHEN** a heavy run that waits for the turn gets a cancel
- **THEN** its wait ends within 2 s with the exit code 130 before its lend, and its ticket leaves the queue
  [@test] crates/host-agent/tests/serve/heavy.rs (`a_cancel_in_the_heavy_queue_ends_the_run_before_its_lend_and_its_ticket_leaves`)
  [@test] crates/lease-pool/src/host_turn_test.rs (`a_run_that_leaves_the_queue_waits_no_more`)

#### Scenario: A killed heavy run
- **WHEN** the supervisor of a heavy run that holds cores is gone, or the process of a ticket ahead
- **THEN** the next heavy run is admitted at its next look, within 5 s, without a keeper
  [@test] crates/host-agent/tests/serve/heavy.rs (`a_killed_heavy_run_frees_the_turn_for_the_next_one`)
  [@test] crates/lease-pool/src/host_turn_test.rs (`a_gone_holder_frees_the_turn_and_a_gone_ticket_leaves_the_queue`)

#### Scenario: A wait with and without a client
- **WHEN** a heavy run waits for the turn while a client follows it, watches it (`brd-host wait`) or asks for it
  (`Runs` of the run), each a contact that `contact` of its run directory records at most twice a minute
- **THEN** it keeps its place past 2 h, and takes the turn once it is free
- **AND** a run that no client was in contact with for 2 h, counted from its start or its last contact, ends with
  `abandoned` (exit 75), in the phase `heavy` only, with `no client was in contact with run <run> for 2 h while it
  waited for the heavy turn (no `brd-host run`, `wait` or `follow` of it): it ends with `abandoned` and ran nothing.
  <the line of its wait>. Its client is gone: run it again only if it is still wanted; …`, and its ticket leaves the
  queue; a supervisor of a build before ends a wait of 2 h with `heavy_timeout`
  [@test] crates/host-agent/tests/serve/heavy.rs (`a_waiting_heavy_run_lasts_while_a_client_is_in_contact_and_ends_abandoned_without_one`)

#### Scenario: A table of another schema
- **WHEN** `turn.json` has a schema other than the one of this build, or none, as an agent of another build wrote it
- **THEN** each take, leave and read of the turn refuses, and the run ends with `agent_error`, never with a free turn
  [@test] crates/lease-pool/src/host_turn_test.rs (`a_table_of_another_schema_refuses`)

### Requirement: serve: The heavy queue takes turns between the groups of its runs

A new heavy run MUST NOT pass the head, a run of its own group, or a run that 8 runs of the turns are ahead of, nor,
when low, a run that is not low; behind the last of those it MUST join before the first run with more runs of its
group ahead than its own group has waiting, else last. A run that is not low MUST then step back over the low runs of
other groups directly before that place. The turns MUST keep none of the short lane's state.

#### Scenario: A group of many runs and a later run of another group
- **GIVEN** a group of many waiting heavy runs from checkouts of their own, such as the agents of one orchestrating
  session, none of them with 8 runs of the turns ahead of it
- **WHEN** a heavy run of another group, or of a checkout without a group, joins the queue later
- **THEN** it waits behind the first waiting run of that group, not behind all of them, also when a short run waits at
  the end of the queue, and the runs of each group keep their order
- **AND** it passes every run from its place to the end, a short run there too, and the head of the queue alone is
  admitted, as before
  [@test] crates/lease-pool/src/host_turn_test.rs (`the_queue_takes_turns_between_groups_and_each_group_keeps_its_order`, `a_short_run_at_the_end_of_the_queue_keeps_the_turns_of_the_groups`)
  [@test] crates/host-agent/tests/serve/heavy.rs (`the_heavy_queue_takes_turns_between_the_groups_of_its_runs`)

#### Scenario: Runs without a group
- **WHEN** heavy runs of other checkouts join without `--group`, each checkout with at most one run waiting, also a
  checkout whose run took the turn from the head of the queue and that joins again
- **THEN** each is of the group of its checkout, and they wait first come first exactly as before the groups
- **AND** a second waiting run of one checkout waits behind the first waiting runs of the other checkouts
  [@test] crates/lease-pool/src/host_turn_test.rs (`without_groups_the_runs_of_checkouts_with_one_run_waiting_each_are_first_come_first`)

#### Scenario: How often a run is passed
- **WHEN** runs of other groups join while a run waits, any count of groups, while the head can start or not
- **THEN** at most 8 runs of the turns get ahead of it, counting those that wait ahead of it and those that took the
  turn ahead of it; a joining run passes it only when a run whose round is above the count of the joining group's
  waiting runs stands at or ahead of it behind the joining run's barriers, so a run of round 0 behind a run of a later
  round is passed too, within its budget, and a run with no run of a later round ahead of it is passed by none
- **AND** a run of the turns that leaves the queue without the turn (a cancel, a start of `admit_now` refused `busy`,
  the end of its process, a write of the table that failed) counts none: the count is derived from `groups.json`,
  which names the runs that each run went ahead of and whether it took the turn
- **AND** the runs that a low run yields to count in the same 8: a low run passed 8 times is passed by none
- **AND** with the 4 passes of the short lane a run waits at most 12 runs longer than first come first; behind long
  runs that wait goes on while its client is in contact, and only a run that no client follows or waits for ends
  with `abandoned` after 2 h
  [@test] crates/lease-pool/src/host_turn_test.rs (`a_run_is_passed_by_the_turns_at_most_eight_times_whatever_the_count_of_groups`, `a_first_waiting_run_behind_a_run_of_a_later_round_is_passed_within_its_budget`, `a_run_of_the_turns_that_is_gone_or_whose_table_write_failed_counts_no_pass`)
  [@test] crates/lease-pool/src/host_estimate_test.rs (`the_estimate_places_a_run_where_the_join_puts_it_over_generated_queues`)

#### Scenario: The short lane, the head, the supersede and the starts at once
- **WHEN** a short run, an exclusive head, a run that supersedes or a start of `admit_now` meets the turns of the groups
- **THEN** a run of the turns adds no pass of the short lane (`passes.json`), sets no join of its own from another run
  and counts its load bound from its own join; a short run still joins ahead of the runs it may pass, a backlog that
  the turns passed too, and no run of the turns goes ahead of the head (index 0 of the queue)
- **AND** a run that supersedes a run of its group takes its place, the runs it went ahead of, and the passes that runs
  of the turns made of it, so a run that an agent starts again is not passed 8 more times; one of another group takes
  its own turn, and the passes of the run it replaces end with it; an exclusive run, its drain and its pass, and a start
  of `admit_now` keep their rules
  [@test] crates/lease-pool/src/host_turn_test.rs (`the_short_lane_the_head_and_the_supersede_keep_their_rules_beside_the_turns`, `a_run_that_supersedes_a_run_of_another_group_takes_its_own_turn`, `a_run_that_supersedes_a_run_of_its_group_keeps_the_passes_of_its_place`, `a_short_run_goes_ahead_of_the_runs_that_wait_for_more_and_runs_beside_the_holder`, `a_heavy_run_that_fits_starts_past_an_exclusive_run_whose_drain_ended`)
  [@test] crates/host-agent/tests/serve/admit.rs (`of_two_starts_that_admit_at_once_on_a_free_host_one_runs_and_the_other_is_busy`)

#### Scenario: A table that an older build rewrote
- **WHEN** a supervisor of an older build rewrites `turn.json` without `group`, and `passes.json` without the fields it
  does not know, as builds 1.24 to 1.27 do
- **THEN** no turn changes, as the groups and their passes are in `groups.json`, which no older build reads or writes,
  and only the lines lose the group
- **AND** a run that `groups.json` does not name is of the group of its entry, its `--group`, else its affinity, else
  alone: the queue goes on and no run is lost
- **AND** no `groups.json` of any build makes the turn refuse: the file of the first build of the groups (no `schema`,
  a number of `passes` per run), which a host that ran it has and its supervisors write again after an upgrade, keeps
  its groups and the runs each went ahead of, and the passes of the runs that took the turn count no more: as each
  live supervisor of that build rewrites the file in its shape at its leave, the loss repeats through the window of
  the upgrade, until the last of them ends; a
  file of a later schema, after a downgrade, and one that does not parse name no group and no pass, and every waiting
  run gets its whole budget of 8 again; the next join writes the file of this schema; a field of a mark that the build
  does not know is ignored
- **AND** of those two the log of the agent (`~/Library/Logs/brd-host.log`) and the log of the run that read it say
  `<path> has the schema <n> of a later build of brd-host, and this one reads 1: …` or `<path> does not parse (…): …`
  [@test] crates/lease-pool/src/host_turn_test.rs (`a_rewrite_by_an_older_build_changes_no_turn_and_without_the_groups_a_run_is_of_its_checkout`, `the_groups_of_the_queue_name_their_schema_and_a_file_of_a_later_build_or_that_does_not_parse_starts_anew`, `the_groups_of_the_first_build_of_the_groups_keep_their_turns_after_an_upgrade`, `a_mark_of_the_groups_with_a_field_or_a_value_this_build_does_not_read_keeps_its_group_and_passes`)
  [@test] crates/host-agent/src/turn_test.rs (`a_note_of_the_groups_of_the_queue_reaches_the_line_of_the_run_and_the_log_of_the_agent`)
  [@test] crates/host-agent/src/log_test.rs (`a_note_of_the_heavy_queue_reaches_the_log_of_the_agent`)

#### Scenario: A priority inside a group
- **WHEN** a run of `--priority high` joins after runs of its group that wait with `normal`, or `brd-host prioritize`
  changes the priority of a waiting run
- **THEN** after its turn places it, the runs of its group and its class (short, exclusive or neither) are ordered by
  priority over their own places, first come first within one priority, and the join says `by its priority, goes ahead
  of <n> run(s) of its group: <runs>`
- **AND** the head keeps its place, the runs of other groups keep their turns (a low run yields to them as they join,
  below), a long run never takes the place of a short one, no pass of the turns or of the short lane counts, and the run keeps its own join
- **AND** the priority is in `groups.json`; `brd-host runs` says `, priority <level> in its group` of a waiting run whose
  priority is not normal, and an estimate places a run by the same order
  [@test] crates/lease-pool/src/host_turn_test.rs (`a_high_run_goes_ahead_of_the_normal_runs_of_its_group_never_of_another_group_nor_the_head`, `the_priority_never_moves_a_long_run_into_the_place_of_a_short_one`)
  [@test] crates/lease-pool/src/host_estimate_test.rs (`an_estimate_places_a_run_by_its_priority_and_its_commit_as_the_queue_places_it`)
  [@test] crates/host-agent/src/turn_test.rs (`the_lines_name_a_priority_and_prioritize_says_where_the_run_moved`)

#### Scenario: A low run yields to the runs of other groups
- **GIVEN** runs of the priority low (`--priority low`, `brd-host prioritize`) of a group, such as every run of an
  orchestrating session that gives way to the lanes of other sessions
- **WHEN** a run of another group that is not low joins
- **THEN** it goes ahead of the low runs of other groups that wait directly before its place by the turns, and names
  each in `groups.json` as a run it went ahead of: one pass each
- **AND** it never goes ahead of the head, of a run of its own group, of a run passed 8 times, nor of a run that is not
  low behind a low run in the middle of the queue, such as one that a low short run went ahead of
- **AND** a low run that joins goes behind every run that is not low, and the low runs of two groups take turns among
  themselves; with no low run in the queue a run that is not low takes its place as before
- **AND** a run that supersedes a low run of its group takes its place and its passes, and stays low unless it names
  another priority; an estimate places a run of each priority as the join does; the history of a heavy run keeps the
  priority it waited with (`queue.priority`, none for normal)
  [@test] crates/lease-pool/src/host_turn_test.rs (`a_low_run_yields_to_the_runs_of_other_groups_at_most_eight_times`, `the_yield_of_low_runs_keeps_the_turns_and_the_budget_over_generated_queues`)
  [@test] crates/lease-pool/src/host_estimate_test.rs (`the_estimate_places_a_run_where_the_join_puts_it_over_generated_queues`)
  [@test] crates/host-agent/src/history_test.rs (`the_watch_of_a_heavy_run_writes_its_place_and_its_wait_in_the_queue`)
  [@test] crates/host-agent/tests/serve/heavy.rs (`a_low_heavy_run_yields_to_a_later_run_of_another_group`)

### Requirement: serve: A heavy run of the lane of the host goes ahead of the other heavy runs

A heavy run whose class of measures `branchdeck.hostLaneClasses` (global config) matches MUST join ahead of every
waiting run that is not of the lane, the head too, behind the runs of the lane, an exclusive head whose drain began,
and a run passed 8 times; each run it goes ahead of MUST count a pass. It MUST fit up to `branchdeck.hostLaneCores`
(below the cores of the host) past the host beside the holders, never beside a holder of the whole host.

#### Scenario: A landing beside a gate
- **GIVEN** a host of 20 cores with `branchdeck.hostLaneCores` 8, a gate that holds 16 and two runs that wait
- **WHEN** a run of the lane that needs 12 joins
- **THEN** it takes the turn at once, where a run of no lane that needs 12 waits
- **AND** a second run of the lane waits ahead of the two runs, a third behind it, and a later run of another group
  behind the lane
- **AND** a look of a run of the lane puts its lane back on its entry after a rewrite of an older build dropped it
  [@test] crates/lease-pool/src/host_turn_test.rs (`a_run_of_the_lane_joins_ahead_of_the_queue_and_fits_up_to_its_cores_past_the_host`)
  [@test] crates/host-link/src/heavy_test.rs (`a_class_is_of_the_lane_that_a_pattern_of_the_host_names`)
  [@test] crates/host-agent/src/turn_test.rs (`the_lines_name_a_priority_and_prioritize_says_where_the_run_moved`)

#### Scenario: A stream of landings
- **GIVEN** a gate that waits behind a holder
- **WHEN** 9 runs of the lane join one after another
- **THEN** the first 8 wait ahead of the gate and the ninth behind it
  [@test] crates/lease-pool/src/host_turn_test.rs (`a_stream_of_lane_runs_passes_a_waiting_run_at_most_8_times`)

#### Scenario: A holder of the whole host
- **WHEN** a run of the lane joins while a run without a measure or an exclusive run holds the turn
- **THEN** it waits for that holder, whatever `branchdeck.hostLaneCores`
  [@test] crates/lease-pool/src/host_turn_test.rs (`a_run_of_the_lane_waits_for_a_holder_of_the_whole_host_and_for_an_exclusive_one`)

#### Scenario: The keys of the lane
- **WHEN** `branchdeck.hostLaneCores` names more than the cores of the host, or a repository's own config names
  `branchdeck.hostLaneClasses` or `branchdeck.hostLaneCores`
- **THEN** the cores past the host are one core fewer than the host, and the keys of the repository are not read
  [@test] crates/host-agent/src/supervise_test.rs (`the_cores_of_the_lane_stay_below_the_host`)
  [@test] crates/git-ops/src/lease_slot_test.rs (`the_keys_of_the_machine_come_from_the_global_config_alone`)

### Requirement: serve: A heavy run without a measure takes the measure of its program or the cores the host assumes

A heavy run whose command has no measure MUST take the measure of its program, under which each measure MUST go too;
without one, the cores the host assumes of one (half of its cores by default), not the whole host. A holder of them
MUST hold the most it used of the last 5 min when that is more.

#### Scenario: The measure of its program
- **WHEN** a heavy run starts whose command has no measure, such as `scripts/bench gate --base <commit>` on a new
  commit, and runs of its program (`scripts/bench gate`) ended with a measure
- **THEN** it is admitted by the measure of its program, as by a measure of its own, and `brd-host runs` says `for
  <cores> (measured by the runs of its program)` while it waits
- **AND** its own measure wins once a run of its command has one; a run of a class of `--measure-as` names no program;
  a wall is of its command alone, so its program makes no run short
  [@test] crates/host-link/src/heavy_test.rs (`the_program_of_a_command_is_its_first_word_and_subcommand_or_the_work_of_its_script`)
  [@test] crates/lease-pool/src/host_cores_test.rs (`a_command_without_a_measure_takes_the_measure_of_its_program`)
  [@test] crates/host-agent/src/turn_test.rs (`a_run_is_expected_by_its_command_its_program_or_the_cores_the_host_assumes`)

#### Scenario: No measure at all
- **WHEN** a heavy run starts whose command and program have no measure, on a host of `<cores>` cores
- **THEN** it takes the cores the host assumes of one: `branchdeck.hostUnmeasuredCores` of the global git config of the
  host, a number of cores below `<cores>`, else half of `<cores>`; it is admitted beside the holders while they fit,
  and on a free turn without waiting for a quiet host
- **AND** its entry of the turn has `expected` of those cores and `expectation: assumed`, and the line of its wait
  says `<cores> of its <cores> cores, as the command has no measure yet (the host reserves the cores it assumes of a
  run without one until a run of it, or of its program, measures it)`
- **AND** as a holder it holds the most it used of the last 5 min when that is more, in its grace too, so a run that
  the default misjudged keeps the next runs out from its next sample; past its grace it counts as any holder
  [@test] crates/lease-pool/src/host_turn_test.rs (`a_run_without_a_measure_takes_the_cores_the_host_assumes_of_one`)
  [@test] crates/host-agent/tests/serve/heavy.rs (`heavy_runs_without_a_measure_take_the_cores_the_host_assumes_of_one`)
  [@test] crates/host-agent/src/turn_test.rs (`a_run_is_expected_by_its_command_its_program_or_the_cores_the_host_assumes`)

#### Scenario: Older builds, an exclusive run and the history
- **WHEN** a supervisor of an older build rewrites the turn, the holder of the build before holds it, or a run is
  exclusive
- **THEN** a rewrite drops `expectation` and counts `expected` as a measure; the holder of the build before, without a
  measure, still holds the whole host; an exclusive run still waits for a quiet host
- **AND** the history names the need `assumed`, which `brd-host stats` does not count as one for the whole host
  [@test] crates/lease-pool/src/host_turn_test.rs (`a_run_without_a_measure_takes_the_cores_the_host_assumes_of_one`, `the_holder_of_the_build_before_holds_the_whole_host`)
  [@test] crates/lease-pool/src/host_history_test.rs (`the_need_of_a_heavy_run_follows_its_measure`)

### Requirement: serve: An exclusive run holds a quiet host alone

An exclusive run MUST be admitted only without a holder, with no run that is not heavy in its command, and when every
sample of the host of the last 30 s is quiet. While it holds, no heavy run MUST be admitted, and each new run that is
not heavy MUST wait for its end before its lend, in the step `exclusive`, up to 1 h. The holder MUST also be in
`exclusive.json`, which no older build rewrites. No heavy run MUST pass it before the end of its drain.

#### Scenario: The admission of an exclusive run
- **WHEN** an exclusive run comes to the head of the queue
- **THEN** it waits until no heavy run holds cores and no run that is not heavy is in its command, of any repository
  (a run that is not heavy is in `light` of the turn from the start of its command to its end, at 0 cores in a lull
  too), and then until every sample of the host of the last 30 s is quiet (`host.json` keeps their most); a window of
  less than 30 s, or a lull of one sample, does not admit it, and the wait goes on up to its 2 h
- **AND** then no heavy run is admitted beside it, one of a measure that would fit neither
- **AND** the line of its wait says `all its <cores> cores of a quiet host, as an exclusive run`, the busy cores of the
  host outside the heavy runs, `waits for run <id> of <repository> to end: <command>` (`waits for <n> runs to end: run
  <id> of <repository> (<command>), …`) and `the host was busy with up to <cores> of <cores of the host> cores in the
  last 30 s`, so the run sees what keeps it out
  [@test] crates/lease-pool/src/host_turn_test.rs (`an_exclusive_run_waits_for_a_quiet_host_and_holds_it_alone`, `an_exclusive_run_waits_for_the_runs_in_their_command_and_a_quiet_window`, `the_window_of_the_host_keeps_the_samples_of_the_last_30_s`)
  [@test] crates/lease-pool/src/host_runs_test.rs (`the_lines_of_an_exclusive_run_and_of_a_run_that_waits_for_it`, `the_wait_of_an_exclusive_run_names_the_runs_in_their_command_and_the_window`)
  [@test] crates/host-agent/tests/serve/heavy.rs (`an_exclusive_run_waits_for_a_run_in_its_command_to_end`)

#### Scenario: A new run while an exclusive run drains the host
- **WHEN** a run that is not heavy starts while an exclusive run is at the head of the queue and no heavy run holds
  cores, so it waits for the runs in their command to end
- **THEN** the new run waits before its lend, in the step `exclusive`, and its log says `run <id> waits <time> for a
  measurement: run <id> of <repository> waits for the host to drain (<command>); this run starts when the measurement
  ends, or in at most <time>`
- **AND** 5 min after the start of the drain (`heavy/drain.json`) the bar lifts and the new runs start again, while the
  exclusive run waits on and the heavy runs behind it that fit start past it; once it holds the host they wait for its
  end; behind a heavy holder it drains nothing
  [@test] crates/lease-pool/src/host_turn_test.rs (`a_draining_exclusive_run_bars_new_runs_for_at_most_the_bound`)
  [@test] crates/lease-pool/src/host_runs_test.rs (`the_lines_of_an_exclusive_run_and_of_a_run_that_waits_for_it`)
  [@test] crates/host-agent/tests/serve/heavy.rs (`a_new_run_waits_while_an_exclusive_run_drains_the_host_for_at_most_the_bound`)

#### Scenario: A heavy run past an exclusive run whose drain ended
- **WHEN** an exclusive run at the head of the queue cannot start, and its drain of 5 min has ended without a quiet
  host, as runs that are not heavy run on for hours
- **THEN** the first heavy run behind it that is not exclusive starts past it once the admission of the head of the
  queue admits that run: beside the holders and the busy cores outside them, or on a free turn of a quiet host or after
  its own 15 min in the queue; the runs after it follow in their order
- **AND** no run passes it before its drain ends: behind a heavy holder, where its drain has not begun, and while it
  drains; a run that does not fit does not pass, and a later smaller run waits behind it
- **AND** the exclusive run keeps its place at the head, no run passes it while it can start, its drain does not start
  again, and it starts once no heavy run holds cores, no run that is not heavy is in its command and the host was quiet
  for 30 s
- **AND** the line of its wait ends `; it drains the host once no heavy run holds cores, and no heavy run starts past
  it before its drain ends`, `; it drains the host for <time> more: the new runs that are not heavy wait for it, and no
  heavy run starts past it`, or `; its drain ended <time> ago without a quiet host: the heavy runs behind it that fit
  start past it, and it starts once the host is quiet`
- **AND** the line of a run behind it names it `<id> of <repository> (<command>, exclusive)` and ends `; run <id>
  drains the host once no heavy run holds cores, and no run starts past it before its drain ends`, `; run <id> drains
  the host for <time> more, and no run starts past it before then`, or `; the drain of run <id> ended <time> ago
  without a quiet host: the heavy runs behind it start past it in their order while they fit`
- **AND** a holder that passed it is `run <id> of <repository> holds <cores> for <time> (<command>, measured, past the
  exclusive run <id>)` in a line, and its log after the wait says `took the heavy turn of the host after <n> s, past the
  exclusive run <id> of <repository> at the head of the queue, whose drain ended without a quiet host`, at once too
  [@test] crates/lease-pool/src/host_turn_test.rs (`a_heavy_run_that_fits_starts_past_an_exclusive_run_whose_drain_ended`, `no_run_passes_an_exclusive_run_before_its_drain_ends_nor_one_that_does_not_fit`)
  [@test] crates/lease-pool/src/host_runs_test.rs (`the_turn_line_names_the_drain_of_an_exclusive_head_and_the_run_that_passed_it`)
  [@test] crates/host-agent/src/turn_test.rs (`the_line_after_the_wait_names_the_exclusive_run_that_the_run_passed`)

#### Scenario: A run that is not heavy and an exclusive run
- **WHEN** a run that is not heavy starts while an exclusive run holds the turn
- **THEN** at once and then once a minute its log says `run <id> waits <time> for a measurement: run <id> of
  <repository> holds the host for <time> (<command>); a measurement holds the host; this run starts when it ends`
- **AND** it takes its slot once the exclusive run gave the turn back, with the step `exclusive` first of the host;
  after 1 h it refuses with `slot_timeout`; a run of another repository waits the same
  [@test] crates/host-agent/tests/serve/heavy.rs (`a_run_that_is_not_heavy_waits_for_an_exclusive_run_and_starts_after_it`, `a_run_of_another_repository_waits_for_an_exclusive_run`)
  [@test] crates/host-agent/src/turn_test.rs (`a_run_that_is_not_heavy_waits_for_the_end_of_an_exclusive_run`)

#### Scenario: A table that an older build rewrote
- **WHEN** a supervisor of a build before `exclusive` rewrites `turn.json` at a sample of its run and drops the field
  `exclusive` of the holder
- **THEN** the runs that are not heavy still wait, as they read the holder from `exclusive.json`, and `brd-host runs`
  still names the measurement; the next look of the exclusive run puts the field back, and its end removes the file
  [@test] crates/lease-pool/src/host_turn_test.rs (`an_exclusive_holder_outlives_a_rewrite_of_the_table_by_an_older_build`)

#### Scenario: brd-host runs and an exclusive run
- **WHEN** `brd-host runs` shows the heavy turn while an exclusive run holds it or waits
- **THEN** a holder is `run <id> of <repository> holds the whole host for a measurement for <time> (exclusive):
  <command>`, and a waiting one `waits <time> for a quiet host (exclusive)`
- **AND** at the head of the queue a waiting one says its drain from `head_drain` of the reply: `(exclusive; it drains
  the host once no heavy run holds cores, and no run starts past it before then)`, `(exclusive; it drains the host for
  <time> more, and no run starts past it before then)`, or `(exclusive; its drain ended <time> ago without one, and the
  heavy runs behind it start past it while they fit)`; a reply of an agent before the pass has no `head_drain`
- **AND** a holder that started past it says so: `run <id> of <repository> holds <cores> for <time> (measured, past the
  exclusive run <id>): <command>`
  [@test] crates/lease-pool/src/host_runs_test.rs (`the_lines_of_an_exclusive_run_and_of_a_run_that_waits_for_it`)
  [@test] crates/host-agent/src/turn_test.rs (`a_run_that_is_not_heavy_waits_for_the_end_of_an_exclusive_run`, `the_lines_of_the_heavy_turn_name_the_drain_of_an_exclusive_head_and_who_passed_it`)

### Requirement: serve: A run measures the cores of its command

The supervisor of every run MUST sample the CPU of its command group, of the Bazel servers of its slot, of the processes
of the run by their environment and of the descendants of all, each with its reaped children, every 10 s, and at the end
measure the mean, the peak and the level of work. A command of 10 s or more MUST add its measure to the last 5 of its repository and command, by a key
without the paths of the directories that the run fetches.

#### Scenario: The samples of a run
- **WHEN** the command of a run runs
- **THEN** each sample rewrites `cores.json` of the run and notes the live cores in the heavy turn: of a holder as its
  `live`, of a run that is not heavy in `light`
- **AND** at the end its log says `the command used <mean> cores on average and <peak> at its peak, of the <cores> of
  the host`: the mean is the larger of the sampled CPU and the CPU of the reaped children of the supervisor over the
  wall time, the peak the most of one sample, and the level of work, in `level` of `cores.json` of the run, the live
  cores at or above which 30 % of the core seconds of its samples ran
- **AND** a process that started before the command, such as a Bazel server of the slot that a later sample finds,
  counts from that sample on, and a sample counts at most the cores of the machine
- **AND** a process that started and ended between two samples, a compiler or a test, counts in the process that
  reaped it, and a process that a sample saw alive counts once after its reap: its time at that sample is a credit
  that the growth of an ancestor that a sample looks at pays off
  [@test] crates/host-agent/src/cores_test.rs (`the_samples_count_the_cpu_of_the_command_group_and_the_end_its_measure`, `a_process_older_than_the_command_counts_only_from_its_first_sample`, `a_sample_counts_at_most_the_cores_of_the_machine`, `a_child_that_ends_between_two_samples_counts_in_the_process_that_reaped_it`, `a_child_seen_alive_counts_once_after_its_parent_reaped_it`)
  [@test] crates/sync-utils/src/process_scan_test.rs (`the_cpu_time_of_a_process_grows_while_it_computes`, `the_cpu_times_of_a_process_count_its_reaped_children`)
  [@test] crates/sync-utils/src/cores_test.rs (`cores_read_and_write_with_one_decimal_and_are_the_mean_of_a_cpu_time`)
  [@test] crates/host-agent/tests/serve/heavy.rs (`heavy_runs_of_a_measure_share_the_cores_and_a_run_without_one_waits_for_the_whole_host`)

#### Scenario: The measure follows the command
- **WHEN** a run of a command ends, a cancelled one too
- **THEN** its measure joins the last 5 of the command, and the next run expects the second largest of their levels of
  work, each at least its mean (the largest of up to 4), so a command that got heavier is expected heavier at its next
  run, and one that got lighter frees its cores within a few runs
- **AND** a run that builds on 17 cores for minutes and runs on one core for hours expects 17, not its mean; a steady
  run its level, about its mean
- **AND** a measure without a level, of an older build or that a supervisor of one rewrote, counts its mean
- **AND** a command of less than 10 s adds no measure, and a command without a measure for 30 days is forgotten
  [@test] crates/lease-pool/src/host_cores_test.rs (`the_expectation_of_a_command_follows_its_last_runs`, `a_command_without_a_measure_for_30_days_is_forgotten`, `the_level_of_work_of_a_bursty_run_is_its_bursts_and_of_a_steady_one_its_level`, `the_expectation_of_a_command_is_of_the_levels_of_its_runs_and_of_the_mean_without_one`)

#### Scenario: The key of the measures of a command
- **WHEN** two runs of a command differ only by the directories that they fetch (`--fetch`), such as `zsh -lc "mkdir
  -p out/air/light1 && … > out/air/light1/run.json"` with `--fetch out/air/light1` and the same with `light5`
- **THEN** both add to and read the same measures: the key of the measures (`host_link::heavy::measure_key`) is the
  key of the supersede with each path of a fetched directory, in a word or in the script of a shell, as one word
- **AND** a path that the run does not fetch stays in the key, as no word of a command tells an output from an input,
  and a command that names no fetched directory keeps the key of the supersede
- **AND** a heavy run that waits reads the measures again at each look, so a measure that came while it waited counts
  at its next look
  [@test] crates/host-link/src/heavy_test.rs (`the_measure_key_of_a_command_puts_its_fetched_directories_as_one_word`)
  [@test] crates/host-agent/src/turn_test.rs (`a_measure_that_comes_while_a_run_waits_counts_at_its_next_look`)

### Requirement: serve: A process belongs to the run that its environment names

A process whose environment has `BD_HOST_RUN=<run>` MUST belong to that run, also when it left the process group and the
session of the command, has the init of the system as its parent and works in another directory. No name and no argument
of a program MUST make a process one of a run. The agent MUST read an environment once per process, by its pid and
start, and again while the process is less than 10 s old or once its program changed.

#### Scenario: A process that detached
- **WHEN** the command of a run starts a process that goes on in a process group of its own under the init of the
  system, in `/`, and that computes
- **THEN** its CPU counts in `cores.json` of the run and in the live cores of the run in the heavy turn, so it is no load
  outside the runs, and so does the CPU of its descendants
  [@test] crates/host-agent/tests/serve/detached.rs (`a_detached_process_counts_in_its_run_and_outlives_it_until_a_cancel`)
  [@test] crates/host-agent/src/outsiders_test.rs (`a_detached_process_is_of_the_run_that_its_environment_names`)

#### Scenario: The command ended and a process that it detached lives
- **WHEN** the command of a run exits by itself while such a process lives
- **THEN** the run ends at once with the exit of the command and leaves the process alone, and its log says `brd-host:
  <n> detached process(es) of the run go on after its command: <pid> (<command>), …; …`
- **AND** the process stays the run's while it lives: a cancel of the run ends it, and a minute of the heavy turn names
  it with the run; its cores count as load outside the runs from then on, as the run holds none any more
- **AND** one that works in the slot of the run ends before the slot is cleaned or lent again
  ([the give-back](../lease/spec.md#requirement-host-slots-a-give-back-stops-the-processes-of-the-run))
  [@test] crates/host-agent/tests/serve/detached.rs (`a_detached_process_counts_in_its_run_and_outlives_it_until_a_cancel`, `the_give_back_ends_a_detached_process_that_works_in_the_slot`)

#### Scenario: A run inside a run and a pid that the system gave again
- **WHEN** a command of a run starts another run on the host, or a process of a run is gone and its pid is another
  process's
- **THEN** a process belongs to the run that its own environment names, the inner one, and the other process to none by
  the pid: what was read is kept by the pid and the start, and each signal goes to a process whose environment was read
  again right before and that has the start of that look
  [@test] crates/lease-pool/src/host_marks_test.rs (`the_environment_of_a_settled_process_is_read_once`, `a_process_that_ran_another_program_since_is_read_again`, `a_reused_pid_is_another_process`, `a_look_reads_no_process_from_before_and_an_unread_one_again`, `a_process_is_of_the_run_its_environment_names`)

#### Scenario: How the environment is read, and where it is not
- **WHEN** the agent reads the environment of a process of its user
- **THEN** it reads what the process got at its last `exec`: on macOS by `sysctl(KERN_PROCARGS2)`, on Linux from
  `/proc/<pid>/environ`
- **AND** it does not see a program of macOS itself (`/bin/sh`, `/usr/bin/yes`), whose environment the system hides, a
  process of another user (`sudo`), and one that got another environment (`env -i`, a container, a service manager):
  such a process is the run's only by its process group or its parents, as before
- **AND** no agent runs on Windows, so a command there has no such rule
  [@test] crates/sync-utils/src/process_scan_test.rs (`the_environment_comes_from_the_procargs_buffer_past_the_arguments`, `an_environment_reads_the_first_variable_of_a_whole_name`, `the_environment_of_a_live_process_is_read`)

### Requirement: serve: A background run holds its processes and yields its cores

A background run MUST take no heavy turn and no slot, MUST have no limit of time, and MUST add no measure. No admission
of a heavy run MUST count its live cores. Its end, by its command, a cancel or the loss of its supervisor, MUST come only
once none of its processes lives; where systemd delegated the group of the unit, that includes a process that no
environment and no parent leads to.

#### Scenario: A process that a background run left
- **WHEN** the command of a background run ends while a process that it detached lives, or a cancel ends the run
- **THEN** the process ends before the exit of the run is written, unlike one of any other run
- **AND** the command goes on past the 2 h of a run that is not heavy, and `brd-host runs` names it as `in the background`
  [@test] crates/host-agent/tests/serve/background.rs (`a_background_run_has_no_limit_and_leaves_no_process`, `the_kernel_group_of_a_background_run_holds_every_process_of_it`)

#### Scenario: A background run that lost its supervisor
- **WHEN** the supervisor of a background run is killed, and a client lists the runs, follows the run or starts another
  one of its key
- **THEN** the agent ends the processes of the run first, and only then the run is lost and its key free; while one of
  them lives, the run goes on
  [@test] crates/host-agent/tests/serve/background.rs (`a_lost_background_run_ends_its_processes_before_its_key_is_free`, `the_kernel_group_of_a_background_run_holds_every_process_of_it`)

#### Scenario: The cores of the background runs
- **WHEN** background runs keep the cores of a host busy and a heavy run asks for the turn
- **THEN** the admission takes their live cores from the busy cores of the host, so the heavy run starts as on a host
  without them; an exclusive run still waits for a host that is quiet with them
- **AND** under systemd each has its weight against the 10000 of all other runs together, also after a restart of `serve`
  [@test] crates/lease-pool/src/host_turn_test.rs (`the_cores_of_the_background_runs_hold_no_heavy_run_back`)

### Requirement: serve: One background run of a key goes on, and none starts on a host without room

While a run of a key goes on, `serve` MUST refuse the start of another of the key with `key_busy` and name the run. A host
with less than a tenth of its memory available, or whose volume of the working directory has less free space than
`branchdeck.leaseMinFree`, MUST refuse a background run with `busy`.

#### Scenario: Two starts of one key
- **WHEN** several starts of background runs of one key come at once
- **THEN** exactly one starts, and each other one refuses with `key_busy` (exit 75), whose message names the one that goes
  on; a start of its run id again still refuses with `run_exists`
- **AND** the key is free once that run ended, and a run of another key starts beside it
  [@test] crates/host-agent/tests/serve/background.rs (`one_run_of_a_key_goes_on_at_a_time`)

#### Scenario: A host that takes no background run
- **WHEN** a background run starts on a host short of memory or of disk, or names a turn, a slot or a wrong weight
- **THEN** the first refuses with `busy`, which says what the host is short of, and the second with `bad_request`
- **AND** `serve` changes only the group of a unit that systemd delegated to it
  [@test] crates/host-agent/src/background_test.rs (`a_host_short_of_memory_or_disk_starts_no_background_run`, `a_background_run_has_a_weight_and_takes_no_turn_and_no_slot`, `only_a_process_of_the_agent_group_of_a_delegated_unit_has_groups`)

### Requirement: serve: A starved run adds no measure of its command

Beside each sample of a run, the supervisor MUST note the busy cores of the whole host by the sample of `serve`, less
the live cores of the run, weighted by the time of the sample. At the end a run whose mean of them and its own mean
exceed the cores of the host (`branchdeck.hostCores`) MUST add no measure and no wall of its command and MUST say why
in one line of its log; a run without a sample of the host adds its measure as before.

#### Scenario: A run beside a busy host
- **WHEN** the rest of the host used more cores on average beside a run than the cores of the host leave for its mean
- **THEN** its log says `this run adds no measure of its command: the rest of the host used <outside> cores on average
  beside its <mean>, past the <cores> of the host, so its time tells the load and not the command`
- **AND** `cores.json` and `walls.json` of the heavy turn get nothing of it, so the admissions and the estimates read
  the measures before it
- **AND** a run of the same command beside a host with room, or without a sample of the host, adds its measure
  [@test] crates/host-agent/tests/serve/heavy.rs (`a_run_starved_by_the_rest_of_the_host_adds_no_measure_of_its_command`)
  [@test] crates/lease-pool/src/host_cores_test.rs (`a_run_beside_more_load_than_the_host_leaves_room_for_is_starved`)

#### Scenario: The rest of the host beside a run
- **WHEN** the supervisor notes the busy cores of the host beside the samples of a run
- **THEN** each sample counts the busy cores of the host less the run's own over its time, and a run that used more
  than the host counted adds none
- **AND** one note counts per sample, and a sample without a fresh sample of the host counts nothing
  [@test] crates/host-agent/src/cores_test.rs (`the_rest_of_the_host_beside_a_run_is_its_busy_cores_less_the_run_by_the_time_of_each_sample`)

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

### Requirement: serve: A run of a pin waits for its one slot and says why

A run of a pin MUST say at once why it waits for its slot, with the run of its lease that holds it and for how long,
and wait for it as long as a run of its lease holds it, never ending with `slot_timeout` behind its own lease. A run
that waits for a slot of the pool MUST name the idle pinned slots it cannot take and why, and a run that takes the idle
slot of the pin of another lease MUST say whose.

#### Scenario: The next run of a lease behind its gate
- **WHEN** the gate of a lease holds its pinned slot and the next run of the lease starts
- **THEN** that run says `waits for slot <n> of <repository>, pinned to this lease, which its run <gate> holds for
  <time>: one series, one warm tree; `--no-pin` runs it in another slot, cold`, a run of another checkout runs in the
  other slot meanwhile, and the waiting run runs in the pinned slot after the gate
- **AND** `brd-host slots` names the pin of a slot while it lives: `pinned to <affinity> (the lease <holder>) for <time>`
  [@test] crates/host-agent/tests/serve.rs (`the_runs_of_a_pin_wait_for_its_one_slot_and_another_checkout_takes_the_other`)
  [@test] crates/lease-pool/src/host_runs_test.rs (`the_queue_line_names_the_wait_the_runs_ahead_the_lent_slots_the_quarantine_an_upgrade_of_git_and_the_pins_it_cannot_take`)
  [@test] crates/host-agent/src/table_test.rs (`the_lines_name_the_pin_of_a_slot_while_it_lives`)

#### Scenario: A run that takes the idle slot of a pin
- **WHEN** the only slot is idle under the pin of a lease whose run ended, and a run of another checkout starts
- **THEN** it runs in that slot and its log says `the idle slot of the pin of the lease <holder> (<affinity>), idle
  <n> min: no idle slot without a pin was left`; `brd-host runs` names its slot with the choice `yielded` and the time
  the pin was idle, and the pin is gone
  [@test] crates/host-agent/tests/serve.rs (`a_run_of_another_checkout_takes_the_idle_slot_of_a_pin_and_says_so`)

#### Scenario: The idle pinned slots a waiting run cannot take
- **WHEN** a run that waits for a slot of the pool finds idle pinned slots it cannot take
- **THEN** its wait line and its `slot_timeout` end with `; idle but pinned: slot <n> to the lease <holder>, whose
  queued run <run> waits for it` and `slot <n> to the lease of this run, which asked for no pin`
  [@test] crates/lease-pool/src/host_runs_test.rs (`the_queue_line_names_the_wait_the_runs_ahead_the_lent_slots_the_quarantine_an_upgrade_of_git_and_the_pins_it_cannot_take`)

### Requirement: serve: The supervisor lends a slot and waits for one up to 1 h

The supervisor MUST lend a slot through `lease_pool::host_slots::lend_waiting` with its own pid and the affinity of
the spec, up to 1 h (`slot_timeout`). It MUST write the queue line to the log once a minute
(`lease_pool::host_runs::queue_line`).

#### Scenario: Runs of one affinity
- **WHEN** two runs of one affinity start and a third comes while no slot is free
- **THEN** the two run in parallel, and the third waits for a slot
  [@test] crates/host-agent/tests/serve.rs (`two_runs_of_one_affinity_run_in_parallel_and_a_third_waits_for_a_slot`)

#### Scenario: A run in the queue
- **WHEN** a run waits in the queue
- **THEN** the supervisor writes the queue line to the log once a minute

#### Scenario: No slot within 1 h
- **WHEN** the run gets no slot within 1 h
- **THEN** it ends with `slot_timeout`

#### Scenario: A failed lend
- **WHEN** the lend fails
- **THEN** the run refuses with `lease_failed`
  [@test] crates/host-agent/tests/serve/lend.rs (`a_failed_lend_refuses_the_run_with_lease_failed`)

### Requirement: serve: A host without a slot for the repository refuses its runs at once

A host whose slot limit for the repository is 0, the smaller of `branchdeck.hostSlots` and the limit of the last
`brd-host slots --local --shrink`, MUST refuse the start of a run with `no_slots` before the run exists, and a run that
finds it 0 before its heavy turn or while it waits for a slot MUST end with `no_slots`, so it never holds cores of the
heavy turn for a slot that never comes.

#### Scenario: A slot limit of 0
- **WHEN** a run starts on a host whose `branchdeck.hostSlots` of the repository is 0, or whose last shrink kept 0
- **THEN** the agent refuses the start with `no_slots` (exit 75): `the host keeps no slot for the runs of <repo>:
  <why>; a run there would wait for a slot forever, so nothing ran`, `<why>` each limit at 0: ``branchdeck.hostSlots`
  is 0 (`git -C <repo> config branchdeck.hostSlots 4` on the host raises it)`` and ``the last shrink kept 0 slots
  (`brd-host slots --local -C <repo> --shrink 4` on the host raises it)``, joined by `, and `
- **AND** no run directory is made, and the run takes no heavy turn
- **AND** a supervisor that finds the limit 0 before its heavy turn, or while it waits for a slot of a host that has
  none, ends the run with the same refusal, not with a wait until `slot_timeout`
  [@test] crates/host-agent/tests/serve/lend.rs (`a_host_without_a_slot_for_the_repository_refuses_the_run_at_once_with_no_slots`)
  [@test] crates/bd-lease/src/host_slots_test.rs (`a_slot_limit_of_0_names_each_limit_and_how_to_raise_it`)

### Requirement: serve: A git below the floor ends the run with old_git

A lend that git refuses below its floor MUST end the run with `old_git` and the hint of Branch Deck.

#### Scenario: A git below the floor
- **WHEN** the git of the host is below the floor, and the lend refuses it
- **THEN** the run ends with `old_git` and the hint of Branch Deck
  [@test] crates/host-agent/tests/serve/lend.rs (`a_git_below_the_floor_ends_the_run_with_old_git_and_the_hint_of_bd`)

#### Scenario: Homebrew upgrades git
- **WHEN** Homebrew upgrades the git of the host while a run lends a slot
- **THEN** the run waits, and its command gets the git of the host
  [@test] crates/host-agent/tests/serve/lend.rs (`a_run_waits_while_homebrew_upgrades_git_and_its_command_gets_the_git_of_the_host`)

### Requirement: serve: A cancel in the queue ends the wait within 2 s

A cancel of a run in the queue MUST end its wait within 2 s.

#### Scenario: A cancel of a run that waits for a slot
- **WHEN** a run waits in the queue of the host slots and gets a cancel
- **THEN** its wait ends within 2 s, before its command
  [@test] crates/host-agent/tests/serve.rs (`a_cancel_in_the_queue_of_the_host_slots_ends_the_run_before_its_command`)

### Requirement: serve: The supervisor waits for the pack of its commit

The supervisor MUST wait for the pack of its commit when the repository lacks it: up to 30 min, and up to 2 min
without a chunk (`pack_missing`).

#### Scenario: A commit that the repository lacks
- **WHEN** the repository lacks the commit of a run
- **THEN** the supervisor waits for its pack, and the chunks of the pack keep the run waiting
  [@test] crates/host-agent/tests/serve.rs (`a_run_waits_for_its_pack_checks_out_by_the_diff_and_gives_its_slot_back`)
  [@test] crates/host-agent/tests/serve/pack.rs (`the_chunks_of_a_pack_keep_its_run_waiting_and_a_start_without_them_ends_at_the_stall`)

#### Scenario: A pack that never comes or stalls
- **WHEN** the pack does not come within 30 min, or sends no chunk for 2 min
- **THEN** the run ends with `pack_missing`
  [@test] crates/host-agent/tests/serve/pack.rs (`a_start_whose_pack_never_comes_ends_with_pack_missing`, `the_chunks_of_a_pack_keep_its_run_waiting_and_a_start_without_them_ends_at_the_stall`)

### Requirement: serve: The object store keeps each object by the SHA-256 of its content

The agent MUST keep each object of the artifact sets in `~/.cache/brd-host/objects/<sha256>`, mode 0400. `PutObject`,
and `PutObjects` for many objects in one stream, MUST decompress each into a staged file of its own and rename them into
the store only with the size and the SHA-256 of the request, else refuse with `bad_request` and store none. An object
that the store has MUST be read to its end and dropped.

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

#### Scenario: Many objects in one stream
- **WHEN** a `PutObjects` names objects, one of them empty and one that the store has
- **THEN** the store has them all at the end of the stream
- **AND** a stream with one object of another SHA-256, one that ends early or one that goes on after its last object is
  refused with `bad_request`, and the store keeps none of its objects
  [@test] crates/host-agent/src/objects_test.rs (`the_objects_of_one_stream_go_in_together_or_none_does`)

#### Scenario: A staged object that a stop left
- **WHEN** the hourly cleanup finds a staged object older than an hour
- **THEN** it removes it
  [@test] crates/host-agent/src/objects_test.rs (`the_cleanup_removes_a_staged_object_that_a_stop_left`)

### Requirement: serve: A run of an artifact set lays out its files before its heavy turn

A run of an artifact set MUST wait for its objects in the phase `artifacts`, before its heavy turn and its lend: up to
30 min, and up to 2 min without a chunk of one (`artifacts_missing`). It MUST copy each into
`runs/<run>/artifacts/<path>`, never link it, and make the links of the set last. The tree goes at the end of the run.
No upload MUST run beside an exclusive run: the run waits for it first, in the step `exclusive`, then holds the next back.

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

#### Scenario: A set in a listing
- **WHEN** a start names the listing of a set of more than 4096 files with links and empty directories
- **THEN** its command finds every file, link and directory, and the store keeps the listing and the objects that it
  names while the run goes on
  [@test] crates/host-agent/tests/serve/artifacts.rs (`a_run_of_a_listing_finds_a_tree_of_any_size_with_its_links`)
  [@test] crates/host-agent/src/objects_test.rs (`a_listing_lays_out_links_and_empty_directories_and_its_objects_stay_for_the_run`)

#### Scenario: A set that cannot be laid out
- **WHEN** a set names a path outside it or not in its one form, one path twice or inside a file or a link of the set, or
  a name that is no SHA-256
- **THEN** the agent refuses the start with `bad_request`, or ends the run with it when the set came in a listing
  [@test] crates/host-link/src/proto_test.rs (`a_listing_holds_a_set_whose_paths_go_through_no_link`)
  [@test] crates/host-link/src/proto_test.rs (`an_artifact_set_names_inner_paths_once_and_its_objects_once_each`, `the_artifact_set_is_an_optional_field_of_a_start_and_a_spec_without_it_parses`)

#### Scenario: The files of a run and a measurement
- **WHEN** a run of an artifact set starts while an exclusive run holds the host
- **THEN** it says `waits <time> for a measurement: …`, and `TakesFiles` answers with heartbeats until the exclusive run
  ended, then `Done`; for a run that ended before it answers `artifacts_missing`
- **AND** an exclusive run that comes during the upload waits for it, and names the run as `takes the files of its
  artifact set, then <command>`
  [@test] crates/host-agent/tests/serve/heavy.rs (`a_run_of_an_artifact_set_takes_its_files_after_a_measurement_and_holds_the_next_one_back`)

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

### Requirement: serve: The supervisor checks out the commit by the diff

The supervisor MUST check out the commit by the diff (`lease_pool::host_slots::checkout`), and write the reason of a
forced checkout to the log.

#### Scenario: The checkout of a run
- **WHEN** the commit of a run is in the repository
- **THEN** the supervisor checks it out in the slot by the diff
- **AND** a forced checkout writes its reason to the log
  [@test] crates/host-agent/tests/serve.rs (`a_run_waits_for_its_pack_checks_out_by_the_diff_and_gives_its_slot_back`)

### Requirement: serve: The supervisor gives the slot back on every way out

On every way out, after `exit.json`, the supervisor MUST give the slot back (`give_back_run`), which also deletes the
run ref. No signal cuts the give-back. Each line of the supervisor after `exit.json` (the give-back, a quarantine, the
heavy turn, their failures, a panic) MUST go to the log of the agent with the id of the run too: a client forgets the
run once it ended, and `supervisor.log` goes with its directory.

#### Scenario: The end of a run
- **WHEN** a run ends in any way
- **THEN** after `exit.json` the supervisor gives the slot back and deletes the run ref, and no signal cuts it
  [@test] crates/host-agent/tests/serve.rs (`a_run_waits_for_its_pack_checks_out_by_the_diff_and_gives_its_slot_back`)

#### Scenario: The give-back of a forgotten run
- **WHEN** a client forgets a run as soon as it ended, as `brd-host run` does
- **THEN** the log of the agent has the line of its give-back, `brd-host supervise <run>: gave back the slot <n>, …`
  [@test] crates/host-agent/tests/serve.rs (`the_give_back_of_a_forgotten_run_writes_its_lines_to_the_log_of_the_agent`)

#### Scenario: A panic after the end of a run
- **WHEN** the supervisor panics after `exit.json`, such as in the git of its give-back
- **THEN** the log of the agent has one line `brd-host supervise <run>: panicked: panicked at <place>: <message>`, and
  `supervisor.log` has the panic as before
  [@test] crates/host-agent/src/log_test.rs (`a_panic_after_the_end_of_a_run_reaches_the_log_of_the_agent_with_the_id_of_the_run`)

#### Scenario: A pack after the end of its run
- **WHEN** a pack comes after its run ended
- **THEN** it lands, and it marks no run
  [@test] crates/host-agent/tests/serve/pack.rs (`a_pack_after_the_end_of_its_run_lands_and_marks_no_run`)

### Requirement: serve: The command of a run that is not heavy has 2 h

A run that is not heavy holds its host slot without the heavy turn. Its command MUST get the signals of a cancel once
it has run for 2 h: the SIGINT, the SIGINT again a second later, the SIGKILL after the grace. The run MUST then stage
and end with `light_timeout` without `cancelled`, so its slot goes back. A heavy run MUST have no such limit.

#### Scenario: A command that is not heavy runs past its limit
- **WHEN** the command of a run that is not heavy runs for its limit, and a heavy run waits for its slot
- **THEN** the log says `brd-host: the command ran for <limit>, the most of a run that is not heavy; SIGINT`, the
  command gets the SIGINT, and the run ends with `light_timeout` (exit 255), whose message names the limit, the exit of
  the command and `brd-host run --heavy` for a longer command
- **AND** `exit.json` says no `cancelled`, and the heavy run gets the slot and runs past the same time to its end
  [@test] crates/host-agent/tests/serve/signals.rs (`a_command_that_is_not_heavy_is_interrupted_at_its_limit_and_its_slot_goes_back`)

### Requirement: serve: The changes of a command leave out the prepare steps

With changes asked for, the supervisor MUST take the tree of the slot after the prepare steps (`snapshot_run`), and
after the command the patch from it (`changes_run`).

#### Scenario: A run with changes asked for
- **WHEN** a run asks for its changes
- **THEN** the supervisor takes the tree of the slot after the prepare steps, and after the command the patch from it
  [@test] crates/host-agent/tests/serve.rs (`the_changes_of_a_command_come_back_as_a_patch_without_the_prepare_steps`)

### Requirement: serve: The keeper wakes once a minute and at each start

The keeper MUST wake once a minute and at each `Start` of a repository, and run `ensure_host_git`, `reclaim`,
`reclaim_refs` (`lease_pool::host_runs::reclaim_all`) and `fill` in process, one repository at a time, then one
relief (`keep_free`) over the repositories, each repository's preceded by the clean of its host slots idle since their
last run (`clean_idle_slots`).

#### Scenario: A round of the keeper
- **WHEN** a minute passed, or a `Start` of a repository came
- **THEN** the keeper runs `ensure_host_git`, `reclaim`, `reclaim_refs` and `fill` in process for each repository, one
  at a time, then one relief over the repositories
  [@test] crates/host-agent/tests/serve/lend.rs (`the_keeper_fills_the_slots_and_backs_off_after_a_failed_fill`)

### Requirement: serve: A failed fill backs off

A failed fill MUST wait 1, 5, then 15 minutes.

#### Scenario: Fills that fail
- **WHEN** a fill fails, and again
- **THEN** the next fill waits 1, 5, then 15 minutes
  [@test] crates/host-agent/tests/serve/lend.rs (`the_keeper_fills_the_slots_and_backs_off_after_a_failed_fill`)

### Requirement: serve: The relief raises the free space once per volume

Below `branchdeck.leaseMinFree` of the host, the relief MUST raise the free space by the steps of a get there, without
a get ([brd lease](../lease/spec.md), "Host slots"), once per volume: the repositories of a host share one, so the
first repository on it measures and relieves its pools, and the others of the round take none of those steps.

#### Scenario: Repositories on one volume
- **GIVEN** a host whose free space is below `branchdeck.leaseMinFree`, with several repositories on one volume
- **WHEN** the relief runs
- **THEN** the first repository on the volume measures and relieves its pools by the steps of a get, without a get
- **AND** the others of the round take none of those steps
  [@test] crates/host-agent/tests/serve/lend.rs (`the_keeper_keeps_the_minimum_free_space_once_per_volume_and_waits_after_a_relief_that_left_it_low`)

### Requirement: serve: The relief prunes ahead of the minimum

Above `branchdeck.leaseMinFree` of the host but below one and a half of it, the relief MUST prune ahead of the minimum
([brd lease](../lease/spec.md), "Host slots: The keeper prunes ahead of the minimum"), once per volume, the leased
slots largest first by `disk/`. A prune ahead that freed nothing MUST make the next one wait 10 minutes; a volume
below the minimum is relieved at once.

#### Scenario: A volume between the minimum and one and a half of it
- **WHEN** the relief finds a volume that has the minimum but less than one and a half of it
- **THEN** it prunes the leased slots by the cargo rules of their leases and cleans the free slots but the one of each
  pool's next get, up to one and a half of the minimum
  [@test] crates/bd-lease/src/host_slots_test.rs (`the_keeper_prunes_ahead_of_the_minimum_and_keeps_the_free_slot_of_the_next_get`)

#### Scenario: A prune ahead that freed nothing
- **WHEN** a prune ahead freed nothing, as each free slot is clean and each leased slot was pruned within its age
- **THEN** the next prune ahead waits 10 minutes, and one that freed bytes lets the next run at once
  [@test] crates/host-agent/src/keeper_test.rs (`a_prune_ahead_that_freed_nothing_makes_the_next_one_wait`)
  [@test] crates/bd-lease/src/host_slots_test.rs (`the_keeper_prunes_ahead_of_the_minimum_and_keeps_the_free_slot_of_the_next_get`)

### Requirement: serve: A prune ahead that ends below the minimum starts no wait

A prune ahead that ends below the minimum MUST NOT make the next relief wait, MUST NOT name a wait in its line, and MUST
relieve no host slot: the next round runs the whole relief.

#### Scenario: A prune ahead that ends below the minimum
- **WHEN** builds write faster than a prune ahead deletes, and the volume ends below the minimum
- **THEN** the relief relieves no host slot in that round, starts no wait, and its line names no wait
- **AND** the next round measures the volume below the minimum and runs the whole relief, the idle host slots among it
  [@test] crates/bd-lease/src/host_slots_test.rs (`a_prune_ahead_that_ends_below_the_minimum_leaves_the_host_slots_to_the_next_round`)
  [@test] crates/host-agent/src/keeper_test.rs (`a_prune_ahead_that_ends_below_the_minimum_leaves_the_relief_to_the_next_round`)

### Requirement: serve: The relief then relieves the idle host slots

Below the minimum still, each repository MUST relieve its idle host slots, used longest ago first: their clean rules
with keep 0, then their Bazel output bases, until the volume has the minimum.

#### Scenario: A volume still below the minimum
- **WHEN** the volume is still below the minimum after those steps
- **THEN** each repository relieves its idle host slots, used longest ago first: their clean rules with keep 0, then
  their Bazel output bases, until the volume has the minimum
  [@test] crates/host-agent/tests/serve/lend.rs (`the_keeper_keeps_the_minimum_free_space_once_per_volume_and_waits_after_a_relief_that_left_it_low`)

### Requirement: serve: The relief runs alone and logs what it deleted

The relief MUST run on a thread of its own, one at a time, and write one line of the log per repository whose relief
took a step, with what each step deleted (the trash that earlier deletes left, each leased slot it pruned with its
holder and what it freed, each leased slot where cargo builds, each host slot with what it freed) and the free space after. The line of a prune ahead MUST
name its threshold, and a prune ahead that freed nothing MUST write no line.

#### Scenario: A relief that took a step
- **WHEN** the relief of a repository took a step
- **THEN** the log gets one line for that repository with what each step deleted, each host slot with what it freed,
  and the free space after
  [@test] crates/host-agent/tests/serve/lend.rs (`the_keeper_keeps_the_minimum_free_space_once_per_volume_and_waits_after_a_relief_that_left_it_low`)

#### Scenario: The line of a prune ahead
- **WHEN** a prune ahead of the minimum pruned leased slots, passed over one where cargo builds, and cleaned a free slot
- **THEN** the line reads `the volume of the pools of <repository> had <size> free, less than <size>, one and a half of
  `branchdeck.leaseMinFree` <size>, below which the keeper prunes ahead of it: the prune of the leased slots by the cargo
  rules of their leases freed <slot> (<holder>) <size>, left the leased slot(s) <slot> (<holder>) as cargo builds there,
  the shrink freed <size> of <n> free slot(s); now <size> free`, without a leased slot that freed nothing
- **AND** a prune ahead that deleted the trash that earlier deletes left names it first: `deleted the trash that
  earlier deletes left, <size>`
  [@test] crates/host-agent/src/keeper_test.rs (`the_line_of_a_prune_ahead_names_the_threshold_and_each_leased_slot_with_its_holder`)
  [@test] crates/host-agent/src/keeper_test.rs (`a_prune_ahead_that_ends_below_the_minimum_leaves_the_relief_to_the_next_round`)

### Requirement: serve: A relief that left the volume low makes the next one wait

A relief that leaves a volume below the minimum after every step MUST say so, name what holds the space and what a
person can do, and the next one waits 15 minutes; without a minimum it deletes nothing. So a host that only runs keeps
its disk without the app and without `brd`.

#### Scenario: A volume below the minimum after every step
- **WHEN** a relief leaves a volume below the minimum after every step
- **THEN** it says so, and the next relief waits 15 minutes
- **AND** the line goes on with `the pools that hold the most: <repository> <size> in <n> slot(s) (largest: <slot>
  <size>, …); …`, the three largest pools and the three largest slots of each by `disk/`, without a walk, then
  `The relief deleted all it may: the rest is held by leases, the host slots of runs among them. A person frees more by
  returning the leases that `brd lease status` names on the host, by `brd-host trim <host> --max <n>`, which deletes the
  free slots past n, or by moving a pool to a larger volume: `git -C <repository> config branchdeck.leasePool <dir>` on
  the host, whose new slots go there`
  [@test] crates/host-agent/tests/serve/lend.rs (`the_keeper_keeps_the_minimum_free_space_once_per_volume_and_waits_after_a_relief_that_left_it_low`)
  [@test] crates/host-agent/src/keeper_test.rs (`the_line_of_a_volume_still_low_names_the_largest_pools_and_slots_and_what_a_person_can_do`)

#### Scenario: A host without a minimum
- **WHEN** the host has no `branchdeck.leaseMinFree`
- **THEN** the relief deletes nothing

### Requirement: serve: serve keeps the host awake

`serve` MUST hold the power assertions of `caffeinate -i -s -w <pid>` while a client has a connection after its
hello, and each supervisor for its whole life. Elsewhere than on macOS nothing holds them.

#### Scenario: A connection and a run on macOS
- **WHEN** a client has a connection after its hello, or a supervisor runs
- **THEN** on macOS `caffeinate -i -s -w <pid>` holds the power assertions for them
- **AND** elsewhere nothing holds them
  [@test] crates/host-agent/tests/serve/system.rs (`serve_and_the_supervisor_keep_the_host_awake`)

### Requirement: serve: An estimate says when a run would start there

`Request::Estimate` (feature `estimate`) MUST answer `has_commit`, `warm`, `cores`, `expected_cores`, `expected_wall_ms`,
`start_in_ms`, `unknown_ahead`, `os` and `slots`, read without a lock. A heavy run MUST take its place in the queue as a new run
would, and the holders and the runs before it MUST end after the walls of their commands, admitted by the rule of the
turn, the load outside the heavy runs the most of the last 30 s.

#### Scenario: The shapes of an estimate
- **WHEN** a client asks an agent for an estimate
- **THEN** the request and the reply are `{"request": "estimate", "repo", "affinity", "commit", "command", "fetch",
  "heavy", "measure_as", "group"}` and `{"reply": "estimate", …}`, `measure_as` left out without a class (feature
  `measure_as`), `group` without a group, and the fields of a measure without one; the measures of a class count for
  a run of it
- **AND** `slots` is the slot limit of the repository, the smaller of `branchdeck.hostSlots` and the limit of the last
  shrink, left out by an agent before it and when the limit cannot be read
  [@test] crates/host-agent/tests/serve/lend.rs (`a_host_without_a_slot_for_the_repository_refuses_the_run_at_once_with_no_slots`)
  [@test] crates/host-link/src/proto_test.rs (`an_estimate_and_its_reply_have_a_tagged_json_shape`, `the_class_of_the_measures_is_an_optional_field_of_a_start_and_an_estimate`, `the_group_of_a_run_is_an_optional_field_of_a_start_and_an_estimate`)

#### Scenario: The queue played forward
- **WHEN** a heavy run would wait for holders and for runs of the queue
- **THEN** its start is when the runs before it end by the walls of their commands, the ones that fit starting together
- **AND** a run of an unknown wall, and an exclusive run that a busy host keeps out, count in `unknown_ahead`, and a run
  of the whole host on a busy free turn waits for the bound of 15 min
  [@test] crates/lease-pool/src/host_estimate_test.rs (`an_estimate_plays_the_queue_forward_by_the_walls_of_the_commands`, `an_exclusive_run_ahead_on_a_busy_host_counts_apart`)

#### Scenario: A short run in the estimate
- **WHEN** the run is short by the walls of its passed runs and its measure
- **THEN** the estimate places it ahead of the long runs that it may pass, by the place function of the queue
- **AND** the wall of a command is the one of its passed runs, else of its measures, the failed and cancelled ones too
  [@test] crates/lease-pool/src/host_estimate_test.rs (`a_short_run_is_placed_ahead_of_the_long_runs_as_the_queue_places_it`)
  [@test] crates/lease-pool/src/host_cores_test.rs (`the_wall_of_a_command_is_of_its_last_passed_runs_over_three_at_least`)

#### Scenario: A run of a group in the estimate
- **WHEN** the run is of a group, its `group` else its affinity
- **THEN** the estimate places it as the join does, by the one function of the join applied to a copy of the table and
  of its files (`host_turn::join_queue`): behind the first waiting run of a group of many, not behind all of them, and
  of a run it supersedes as the join does too
  [@test] crates/lease-pool/src/host_estimate_test.rs (`a_run_of_another_group_is_placed_by_the_turns_as_the_queue_places_it`, `the_estimate_places_a_run_where_the_join_puts_it_over_generated_queues`)

### Requirement: serve: A start that admits at once or refuses with busy

The supervisor of a run of `RunSpec::admit_now` MUST take the heavy turn in one look under the lock of the table, and
a run that is not heavy MUST find no measurement; else the run MUST end with `busy` before its lend, its ticket out of the
queue at once. The start MUST answer once the supervisor decided, up to 30 s, so `busy` is its reply.

#### Scenario: Two starts that admit at once on a free host
- **WHEN** two starts of `admit_now` of runs of the whole host come at once
- **THEN** one gets `started` and runs, and the other `busy` (exit 75), with the phase `heavy` only and nothing run
- **AND** once the first gave the turn back, the next start of `admit_now` runs
  [@test] crates/host-agent/tests/serve/admit.rs (`of_two_starts_that_admit_at_once_on_a_free_host_one_runs_and_the_other_is_busy`)
  [@test] crates/host-agent/src/admit_test.rs (`a_start_that_admits_at_once_answers_the_decision_of_its_supervisor`)

### Requirement: serve: branchdeck.hostJobs gives each command its jobs

With `branchdeck.hostJobs` in the git config of the host, the agent MUST set `CARGO_BUILD_JOBS`, `NEXTEST_TEST_THREADS`
and `BRD_HOST_JOBS` of each prepare step and command to it, before `[host.env]`, which MUST still decide.

#### Scenario: The jobs of a host
- **WHEN** the host has `branchdeck.hostJobs` 6 and `[host.env]` sets `NEXTEST_TEST_THREADS` to 2
- **THEN** the command gets `CARGO_BUILD_JOBS=6`, `NEXTEST_TEST_THREADS=2` and `BRD_HOST_JOBS=6`
- **AND** a host without the key sets none of them
  [@test] crates/host-agent/src/run_env_test.rs (`the_jobs_of_the_host_go_to_the_command_under_the_config_of_the_commit`, `the_variables_of_the_run_and_of_the_config_go_on_top_of_the_base`)

### Requirement: serve: The jobserver of the machine

With `branchdeck.hostJobserver` naming a count of tokens (at most 4096), `serve` MUST keep a FIFO of that many tokens
open and point `~/.cache/brd-host/jobserver` at it once its tokens are in, a new FIFO, `jobserver.<pid>.<n>`, per
`serve` and per refill, removing the path of the one before; a build that opened an older one MUST keep its tokens
there. Without the key, and when the start fails, the link and the FIFO it named MUST go.

#### Scenario: The tokens of the machine
- **WHEN** `serve` starts with `branchdeck.hostJobserver` 4
- **THEN** a client of `~/.cache/brd-host/jobserver` takes 4 tokens and then would wait, and a token it gives back is
  there for the next client
  [@test] crates/host-agent/src/jobserver_test.rs (`the_link_names_a_generation_with_its_tokens`)

#### Scenario: A restart while a build holds a token
- **GIVEN** a build that holds a token of the jobserver
- **WHEN** `serve` starts again
- **THEN** the link names a new FIFO with its own tokens, the path of the old one goes, and the build gives its token
  back to the old one
  [@test] crates/host-agent/src/jobserver_test.rs (`a_restart_makes_a_new_generation_and_an_old_build_keeps_its_own`)

#### Scenario: No key, a failed start, and too many tokens
- **WHEN** `serve` starts without the key, or its generation cannot be made, or the key names more than 4096 tokens
- **THEN** without the key or on the failure the link and the FIFO it named go, so no client names a pool that nobody
  keeps; more than 4096 tokens are 4096
  [@test] crates/host-agent/src/jobserver_test.rs (`no_key_and_a_failed_start_remove_the_link`)

### Requirement: serve: The jobserver makes again the tokens that killed builds held

Once a minute `serve` MUST count the tokens in its FIFO of the jobserver, read and written back at once: after 3 checks
in a row with tokens out while the whole host was busy with fewer cores than the tokens out over its last 30 s, it MUST
make a new generation with all the tokens and point the link at it.

#### Scenario: A build killed while it holds tokens
- **GIVEN** a jobserver of 4 tokens and a client that took 3 and was killed
- **WHEN** 3 checks in a row find 3 tokens out and the host busy with 2.5 cores
- **THEN** the link names a new generation with 4 tokens, and the path of the short one goes; a check that finds the
  host busy with as many cores as the tokens out, or without a sample of the host, starts the count again
  [@test] crates/host-agent/src/jobserver_test.rs (`tokens_a_killed_client_held_come_back_in_a_new_generation`)

### Requirement: serve: branchdeck.hostRamDisk gives each run a TMPDIR in memory

With `branchdeck.hostRamDisk` (a size, `4G`) in the git config of the host, a run MUST get `TMPDIR` of its own,
`~/.cache/brd-host/ram-tmp/<run>`, on one RAM disk, before `[host.env]`, which MUST still decide, and its log MUST name
it. The first run on macOS that finds no disk MUST make it under a flock: an APFS volume of that size in memory, out of
Spotlight, its files of the user. The end of a run and the hourly cleanup MUST remove the directory of an ended run.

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

### Requirement: serve: a host that gives no RAM disk keeps the TMPDIR of a run

Without `branchdeck.hostRamDisk`, with 0, with a size that does not parse, a disk that cannot be made or that has less
than 512 MiB free (a quarter of a smaller disk), and on a host but macOS, a run MUST keep its `TMPDIR`; but for no key
or 0, the log of the run MUST say why. A new size MUST apply only to a disk made after it.

#### Scenario: A host that gives no RAM disk
- **WHEN** the key is unset or 0, its size does not parse, or the host is not macOS
- **THEN** the run keeps its `TMPDIR`; a bad size and a host but macOS add the line `branchdeck.hostRamDisk <size>:
  <why>; TMPDIR stays as it was`
  [@test] crates/host-agent/src/ram_tmp_test.rs (`a_host_without_the_setting_gives_no_tmpdir_and_a_bad_size_says_why`, `a_run_gets_a_tmpdir_of_its_own_on_one_ram_disk_and_its_end_removes_it`)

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

### Requirement: The environment of a run and `[host]`: The variables of another run do not go on

The variables `BD_HOST_*` of a run that the agent itself runs in MUST NOT reach a run that it starts: a run gets only its
own.

#### Scenario: An agent inside a run
- **GIVEN** an agent whose environment has the `BD_HOST_COMMIT` and `BD_HOST_SLOT` of another run
- **WHEN** it starts a run with `--no-repo`
- **THEN** the command has neither
  [@test] crates/host-agent/src/run_env_test.rs (`a_run_without_a_repository_takes_no_commit_or_slot_of_the_run_its_agent_is_in`)

### Requirement: The environment of a run and `[host]`: The login environment is captured at the start and when old

The agent MUST capture the login environment of the user by `<shell> -l -i -c 'exec brd-host dump-env <file>'` within
30 s, at the start of `serve` and again when an hour old.

#### Scenario: The capture of the login environment
- **WHEN** `serve` starts, or its login environment is an hour old
- **THEN** it captures the login environment by `<shell> -l -i -c 'exec brd-host dump-env <file>'`, within 30 s
  [@test] crates/host-agent/tests/serve/system.rs (`a_run_gets_the_login_environment_a_raised_open_files_limit_and_its_niceness`)

### Requirement: The environment of a run and `[host]`: The soft open-files limit is raised

The soft open-files limit of a prepare step and the command MUST be 65536, or the hard limit when that is lower.

#### Scenario: The limits of a command
- **WHEN** a prepare step or the command of a run starts
- **THEN** its soft open-files limit is 65536, or the hard limit when that is lower
  [@test] crates/host-agent/tests/serve/system.rs (`a_run_gets_the_login_environment_a_raised_open_files_limit_and_its_niceness`)

### Requirement: The environment of a run and `[host]`: A command never runs above the agent

A prepare step and the command MUST run at the niceness of the spec, or at the niceness of the agent when that is
higher: a process without privilege may not lower its niceness, so a niceness MUST never fail the start of a run. The
line before the command MUST name the niceness the command runs at, the agent's for a spec without one.

#### Scenario: A niceness below the one of the agent
- **GIVEN** an agent at a niceness above the one of the spec of a run
- **WHEN** the run starts its prepare steps and its command
- **THEN** they start, at the niceness of the agent, and the line before the command names it
  [@test] crates/host-agent/tests/serve/system.rs (`a_run_asked_below_the_niceness_of_the_agent_runs_at_the_agents_and_says_so`)
  [@test] crates/sync-utils/src/child_process_test.rs (`a_child_never_runs_above_its_parent_and_starts_whatever_priority_it_asks_for`)

#### Scenario: A run without a niceness
- **WHEN** the spec of a run names no niceness
- **THEN** its prepare steps and its command run at the niceness of the agent, and the line before the command names it
  [@test] crates/host-agent/tests/serve/system.rs (`a_run_asked_below_the_niceness_of_the_agent_runs_at_the_agents_and_says_so`)

### Requirement: The environment of a run and `[host]`: The agent reads [host] from the commit of the run

The agent MUST read `[host]` of `.branchdeck.toml` from the commit of the run, never from the files of the slot. A
commit whose `.branchdeck.toml` has no `[host]` table has no prepare steps, no environment of its own and no outputs.
The other tables of `.branchdeck.toml` are not the agent's.

```toml
[host]
# the paths that the command makes and that come back; the agent removes each one before the command
outputs = ["tests/results", "playwright-report"]
# the commands of the heavy runs, which the host runs one at a time; `*` matches any characters
heavy = ["cargo nextest run*--workspace*", "pnpm e2e*"]

[host.env]
RUST_BACKTRACE = "1"                   # a text, as it is
PATH = { prepend = ["~/.cargo/bin"] }  # also `append`; a relative entry is below the slot root
E2E_PORT = { port = 3100 }             # 3100 plus the slot number, or the next free TCP port
CI = { unset = true }                  # removed

[[host.prepare]]
name = "pnpm install"
run = ["pnpm", "install", "--frozen-lockfile"]
inputs = ["pnpm-lock.yaml"]            # the fingerprint: `run` and the object id of each input at the commit
creates = ["node_modules"]             # a missing path runs the step again
```

#### Scenario: A commit with a [host] table
- **WHEN** a run starts on a commit whose `.branchdeck.toml` has a `[host]` table
- **THEN** the agent takes the table of that commit, never the one of the files of the slot
  [@test] crates/host-link/src/config_test.rs (`the_host_table_of_branchdeck_toml_parses_and_an_unknown_key_refuses`, `a_commit_gets_the_host_table_of_its_branchdeck_toml_else_the_default`)
  [@test] crates/host-link/src/config_test.rs (`the_host_table_of_this_repository_parses`)

#### Scenario: A commit without a [host] table
- **WHEN** the `.branchdeck.toml` of the commit has no `[host]` table
- **THEN** the run has no prepare steps, no environment of its own and no outputs
  [@test] crates/host-link/src/config_test.rs (`a_commit_gets_the_host_table_of_its_branchdeck_toml_else_the_default`)

### Requirement: The environment of a run and `[host]`: A [host] table that does not parse ends the run

An unknown key or a value of the wrong shape in `[host]` MUST end the run with `bad_config` before the command; the
client reads `[host]` of every run, so it refuses before the start. The message of an unknown key MUST name it, the
keys of this build, and that a later Branch Deck may know it with the updates of both ends.

#### Scenario: An unknown key or a bad value
- **WHEN** the `[host]` table of the commit has an unknown key or a value of the wrong shape
- **THEN** the run ends with `bad_config` before the command
  [@test] crates/host-link/src/config_test.rs (`the_host_table_of_branchdeck_toml_parses_and_an_unknown_key_refuses`, `a_typo_or_a_bad_value_is_an_error_that_names_the_file`)
  [@test] crates/host-client/src/run_test.rs (`a_config_that_does_not_parse_starts_no_run`)

#### Scenario: A key of a later Branch Deck
- **WHEN** `[host]`, a table of `[host.env]` or a step of `[[host.prepare]]` has a key that this build does not know
- **THEN** the message is `.branchdeck.toml [host]: unknown key `<key>`: a typo, or a key of a later Branch Deck than
  this brd-host, which knows <its keys>; `brd install` updates brd-host on this Mac, and `brd-host upgrade <alias>` the
  agent of a host`
  [@test] crates/host-link/src/config_test.rs (`an_unknown_key_names_itself_the_keys_of_this_build_and_the_update_of_brd_host`, `the_known_keys_are_the_fields_of_serde_and_heavy_needs_its_feature`)

### Requirement: The environment of a run and `[host]`: heavy names the commands of the heavy runs

`heavy` of `[host]` MUST be a list of patterns, none empty. A pattern MUST match a command's words joined by one space,
whole, `*` any characters, the rest literal: as written after a leading `env` and `NAME=value` words, or by what it
runs (`pnpm` without its options, `playwright test` by any runner). A shell MUST count as itself and by what it runs:
its `-c` script, a shell in it, a script of the working tree read once, 64 at most, `$0` as the shell sets it. One
it cannot read is heavy.

#### Scenario: The patterns of heavy
- **WHEN** `heavy` is `["cargo nextest run*--workspace*", "pnpm e2e*", "pnpm test"]`
- **THEN** `cargo nextest run --no-fail-fast --workspace`, `pnpm e2e-up` and `env DEBUG_E2E=1 pnpm e2e x.spec.ts`
  are heavy runs, and `cargo nextest run -p host-link`, `pnpm test:unit` and `env -i pnpm e2e` are not
  [@test] crates/host-link/src/config_test.rs (`a_heavy_pattern_matches_the_whole_command_line_after_env_and_its_assignments`, `a_pattern_matches_its_literal_ends_and_never_lets_them_overlap`)

#### Scenario: A command by what it runs
- **WHEN** `heavy` is `["playwright test*", "pnpm e2e*"]`
- **THEN** `npx playwright test x.spec.ts`, `npx -y playwright test`, `npx -p @playwright/test playwright test`,
  `/usr/local/bin/npx playwright test`, `pnpm exec playwright test`, `pnpm playwright test`, a path of the binary,
  `pnpm -C web e2e`, `pnpm --dir=web e2e`, `pnpm --filter app -r e2e`, `pnpm --loglevel error e2e`,
  `pnpm --registry https://registry.example e2e`, `pnpm --no-proxy e2e`, whose option pnpm 10 reads as a flag and pnpm
  12 with a value, and `/opt/homebrew/bin/pnpm -C . e2e` are heavy runs
- **AND** `npx playwright install webkit`, `pnpm -C web test:unit`, `pnpm --registry https://x test:unit` and
  `pnpm --silent test:unit e2e-pins`, whose flag takes no value, are not, and `pnpm exec playwright test*`, written
  with its runner, still matches `pnpm exec playwright test`
  [@test] crates/host-link/src/config_test.rs (`a_command_is_matched_by_what_it_runs_without_the_options_of_pnpm_and_the_runner_of_playwright`, `the_host_table_of_this_repository_parses`)

#### Scenario: A shell that wraps a heavy command
- **WHEN** the command is `zsh -c 'pnpm install; pnpm e2e > e2e.log 2>&1'`, `bash -lc` with a script whose line runs
  `pnpm e2e`, a shell in such a script, or `zsh probe/run.sh` whose file runs `pnpm e2e`
- **THEN** the run is heavy by `pnpm e2e*`, and its line says `by `pnpm e2e*` of [host] in its script`
- **AND** so is `env FOO=1 zsh -c 'pnpm e2e'`, `./probe/run.sh` whose first line is `#!/bin/zsh` or that has no first
  line `#!` (a shell runs such a text itself), `. ./lib.sh` of such a file, `bash ./tool.py` after `./tool.py` with
  `#!/usr/bin/python3`, and `bash -c 'out="$(pnpm e2e)"'`
- **AND** `zsh -c "echo 'pnpm e2e'"`, `zsh -c 'cargo nextest run -p host-link'`, `zsh -l`, `bash -s -- x`, a binary of
  the tree run by its path and `source ~/.cargo/env` are no heavy runs
  [@test] crates/host-link/src/heavy_test.rs (`a_heavy_command_in_the_script_of_a_shell_makes_the_run_heavy`, `a_script_without_a_heavy_command_and_a_table_without_heavy_make_no_heavy_run`)
  [@test] crates/host-link/src/heavy_test.rs (`a_script_splits_into_its_commands_and_their_words_as_a_shell_splits_it`, `a_shell_comes_before_the_commands_it_runs`)

#### Scenario: A script file the client cannot read
- **WHEN** a shell of the command runs a script file outside the shipped working tree, absent from it, or over 256 KiB,
  or a shell is nested deeper than four shells
- **THEN** the run is heavy, and its line says `by its script `<path>`, which brd-host cannot read for `heavy` of [host]`
  [@test] crates/host-link/src/heavy_test.rs (`a_script_file_the_checkout_cannot_give_makes_the_run_heavy`, `a_script_file_is_read_from_the_working_tree_inside_it_and_within_its_size`)

#### Scenario: A script that runs itself again
- **WHEN** a text of the working tree without a first line `#!`, a polyglot wrapper, runs itself again under bash with
  `exec /bin/bash "$0" "$@"` (also `"${0}"`, or `exec bash $0` of a script with `#!/bin/sh`), and no pattern names it
  or a command in it
- **THEN** the run is no heavy run: that `$0` is the file itself, read already
- **AND** a pattern that names the wrapper (`./tools/wrapper.cmd*--lane*`), a heavy command in it (`pnpm e2e`) and a
  shell in it whose script the client cannot read (`exec /bin/bash "$root/bazel.cmd"`) still make the run heavy
- **AND** the `$0` of a script of `-c` is the word after that script, as a shell sets it: `bash -c 'bash "$0"'
  tools/e2e.cmd` in the file runs `tools/e2e.cmd`, `bash -c 'exec bash "$0"' "$0"` the file again, and without a word
  `$0` is the name of the shell
- **AND** a `$0` that is no script of a shell (`echo "$0"`) changes nothing, a sourced file has the `$0` of the script
  that sources it, a `$0` ends with its script (`bash -c './tools/wrapper.cmd; bash "$0"'`), and a `$0` that names no
  file (the name of a shell, `bash $0` as the command of the run) is a script that the client cannot read
  [@test] crates/host-link/src/heavy_test.rs (`dollar_zero_in_a_script_file_is_the_file_itself`)

#### Scenario: A pattern that names the wrapper
- **WHEN** `heavy` names the wrapper, `./probe/run.sh*`, `zsh -c *` or `./node_modules/.bin/playwright test*`, and what
  the wrapper runs is light (`echo hi`, the shim of the binary)
- **THEN** the run of the wrapper is heavy by that pattern, in the command of the run and in a script
  [@test] crates/host-link/src/heavy_test.rs (`a_pattern_that_names_the_wrapper_catches_it`, `a_shell_comes_before_the_commands_it_runs`)

#### Scenario: A script that reads itself, and the depth
- **WHEN** a script sources itself 40 times or calls itself 20 times, a tree of scripts has more files than 64, or a
  chain of scripts run by their paths goes past four
- **THEN** the self-reading script is read once, the tree counts as heavy after 64 reads, and the script past the
  depth counts as heavy
  [@test] crates/host-link/src/heavy_test.rs (`a_script_is_read_once_and_the_reads_are_bounded`, `a_script_past_the_depth_counts_as_heavy`)

### Requirement: The environment of a run and `[host]`: A prepare step runs when its fingerprint changed

A prepare step MUST run before the command when its fingerprint differs from the one of its last success in the slot,
or when a path of `creates` is missing. A step without `inputs` runs once per slot.

#### Scenario: Changed inputs or a missing created path
- **WHEN** the fingerprint of a step differs from the one of its last success in the slot, or a path of its `creates`
  is missing
- **THEN** the step runs before the command
  [@test] crates/host-agent/src/prepare_test.rs (`a_prepare_step_runs_when_its_inputs_change_or_a_created_path_is_missing`)

#### Scenario: A step without inputs
- **WHEN** a step has no `inputs`
- **THEN** it runs once per slot

### Requirement: The environment of a run and `[host]`: A failed prepare step ends the run

A prepare step that exits with another code than 0 MUST end the run with `prepare_failed`.

#### Scenario: A step that fails
- **WHEN** a prepare step exits with another code than 0
- **THEN** the run ends with `prepare_failed`

### Requirement: The environment of a run and `[host]`: The fingerprints are keyed by the generation of the slot

The fingerprints MUST be keyed by the `generation` of the slot, so a give-back that discarded changes or a clean runs
each step again.

#### Scenario: A slot of a new generation
- **WHEN** a give-back discarded changes of the slot, or a clean ran in it
- **THEN** each step runs again at the next run

### Requirement: version, schema, skill: version prints the build

`brd-host version [--json]` MUST print the version of Branch Deck, the schema of the protocol, the features and the
SHA-256 of the binary: `{"version", "schema", "features", "sha256"}`.

#### Scenario: version --json
- **WHEN** `brd-host version --json` runs
- **THEN** it prints `{"version", "schema", "features", "sha256"}` of this build
  [@test] crates/host-link/src/proto_test.rs (`the_version_line_names_the_build_and_a_check_adds_the_launch_agent`)

### Requirement: version, schema, skill: The shapes of an upgrade stay within the schema

The hello, `Request::Upgrade`, `Reply::Upgraded` and the version line MUST keep their shapes within the schema, so an
agent takes the next binary over the link.

#### Scenario: An agent of an older build of the schema
- **WHEN** a client of a newer build of the same schema upgrades an agent
- **THEN** the hello, `Request::Upgrade`, `Reply::Upgraded` and the version line have the shapes that the agent knows
  [@test] crates/host-link/src/proto_test.rs (`a_hello_names_the_binary_and_the_features_of_this_build`, `an_upgrade_and_its_reply_have_a_tagged_json_shape`)

### Requirement: version, schema, skill: schema prints the machine contract

`brd-host schema` MUST print one JSON object: the protocol schema and port, every refusal code of the table below with
its exit code and words, the exit codes, and the JSON schemas of the report, the hello and the hosts report.

#### Scenario: brd-host schema
- **WHEN** `brd-host schema` runs
- **THEN** it prints one JSON object with the protocol schema and port, every refusal code with its exit code and
  words, the exit codes, and the JSON schemas of the report, the hello and the hosts report
  [@test] crates/bd-host/src/schema_test.rs (`schema_lists_every_code_and_the_shapes_of_the_report_and_the_hello`)
  [@test] crates/bd-host/tests/cli.rs (`schema_and_version_answer_one_json_object`)

### Requirement: version, schema, skill: skill install writes the skill from the binary

`brd-host skill install [--dir <dir>] [--force]` MUST write the files carried by the binary into `~/.claude/skills/brd-host/` and `~/.agents/skills/brd-host/`, and into `~/.junie/skills/brd-host/` only when `~/.junie` is a directory. `--dir` MUST target only the named directory; otherwise every selected directory is attempted, and the command returns the first refusal after all attempts. The marker lists each file's SHA-256.

#### Scenario: An install of the skill
- **WHEN** `brd-host skill install` runs
- **THEN** each selected directory gets `SKILL.md`, `references/spec.md`, `references/design.md` of this build, and the marker `.brd-host-skill.sha256` with the SHA-256 of each file
  [@test] crates/bd-host/src/skill_test.rs (`skill_install_replaces_a_copy_of_another_build_and_keeps_local_edits`, `junie_is_only_included_when_its_configuration_directory_exists`)

#### Scenario: An edited copy does not block the others
- **WHEN** a default destination has local edits and `brd-host skill install` runs without `--force`
- **THEN** the other selected directories are still installed, and the command returns the refusal for the edited copy
  [@test] crates/bd-host/src/skill_test.rs (`install_attempts_every_agent_directory_after_an_edited_copy`)

### Requirement: version, schema, skill: skill install writes the Pi extension

Without `--dir`, `brd-host skill install` MUST also write the Pi extension of the binary into
`extensions/brd-host-wake/` of `~/.pi/agent` and of `~/.junie-pi/agent`, each only when that directory exists. The
extension MUST have a marker of its own, and the rules of the skill for an edited copy and for `upgrade` hold for it.
The line of a changed extension MUST say that an open session of Pi has it after `/reload`.

#### Scenario: An install for Pi
- **WHEN** `brd-host skill install` runs and `~/.junie-pi/agent` is a directory
- **THEN** `~/.junie-pi/agent/extensions/brd-host-wake/` gets `index.ts` of this build and its marker, and a Pi without its agent directory gets nothing
- **AND** the answer names `/reload` for the open sessions
  [@test] crates/bd-host/src/skill_test.rs (`a_pi_with_an_agent_directory_gets_the_extension`)

### Requirement: version, schema, skill: The Pi extension wakes the session

When the result of a bash call of Pi names a run that goes on (`still_running`), the extension MUST hold `brd-host wait
<host> <run> --max 4h` in the background, say so in that result, and give the end of the run to the session as one
message that starts a turn, or comes between two calls of the turn that runs. A session without a UI MUST stay as it was.

#### Scenario: The end of a run that went on
- **WHEN** a bash call of a session ends with `still_running`, and the run ends later
- **THEN** the session gets one message with the exit or the refusal, and with what the wait said: the path of the log and the last lines
- **AND** the line of that run in a later output starts no other wait
  [@test] scripts/pi-extension.test.mjs (`the end of a run that goes on wakes the session once`)
  [@test] crates/bd-host/tests/cli.rs (`wait_waits_for_a_run_past_its_max_and_the_next_one_ends_it`)

#### Scenario: A run of another machine
- **WHEN** a bash call shows `still_running` of a `brd-host` that ran on another machine, as `ssh <machine> 'brd-host run
  local …'` does, and the host of that alias here has no such run, or no host here has the alias
- **THEN** the extension starts no wait, and says so in the result; a host that does not answer is waited for as before
  [@test] scripts/pi-extension.test.mjs (`a run of a brd-host of another machine is not waited for here`)

#### Scenario: The wait ends before the run
- **WHEN** the wait ends with `still_running`, or without the host (`unreachable`, `link`, `timed_out`, `ssh_failed`, `interrupted`)
- **THEN** the extension asks again after 10 s, and after each failure in twice the time, 10 min at most
- **AND** any other refusal, or a wait without a report, is told as the end
  [@test] scripts/pi-extension.test.mjs (`a wait whose run goes on asks again, and another refusal is an end`, `a wait without a report says so instead of asking for ever`)

#### Scenario: A session that is opened again
- **WHEN** a session with runs it waits for is reloaded, or closed and resumed
- **THEN** it waits for them again, and tells an end that came meanwhile
  [@test] scripts/pi-extension.test.mjs (`a session opened again goes on waiting`)

#### Scenario: A session without a UI
- **WHEN** a subagent or `pi -p` leaves a run going
- **THEN** the extension adds nothing to the result and starts no wait
  [@test] scripts/pi-extension.test.mjs (`a session without a person changes nothing`)

#### Scenario: A hidden line, and off
- **WHEN** the agent calls the tool `brd_host_wake` with a host and a run, or the user runs `/host-wake off`
- **THEN** the session waits for that run, or leaves every wait while the runs go on
  [@test] scripts/pi-extension.test.mjs (`the tool waits for a run whose line the call hid, and off leaves every wait`)

### Requirement: version, schema, skill: The frontmatter of the skill is YAML

The frontmatter of `SKILL.md` MUST be YAML that a strict parser reads: `name: brd-host` and a description of 160
bytes at most, both strings.

#### Scenario: The frontmatter of the skill
- **WHEN** a harness parses the frontmatter of `SKILL.md` as YAML
- **THEN** it reads `name` as `brd-host` and a `description` of 160 bytes at most, both strings
  [@test] crates/bd-host/src/skill_test.rs (`the_skill_names_itself_bd_host_with_a_short_description`)

### Requirement: version, schema, skill: An install keeps a copy with local edits

A copy whose files differ from the marker has local edits: an install MUST refuse with `skill_edited` (exit 255), and
`--force` replaces it.

#### Scenario: A copy with local edits
- **WHEN** the files of the installed copy differ from its marker
- **THEN** `brd-host skill install` refuses with `skill_edited` (exit 255)
  [@test] crates/bd-host/src/skill_test.rs (`skill_install_replaces_a_copy_of_another_build_and_keeps_local_edits`, `a_copy_without_a_marker_or_with_a_missing_file_counts_as_edited`)

#### Scenario: --force
- **WHEN** `brd-host skill install --force` finds a copy with local edits
- **THEN** it replaces the copy

### Requirement: version, schema, skill: skill print prints SKILL.md

`brd-host skill print` MUST print `SKILL.md`.

#### Scenario: brd-host skill print
- **WHEN** `brd-host skill print` runs
- **THEN** it prints `SKILL.md` of this build

### Requirement: Refusal codes: A refusal names its code on the stderr

A refusal MUST say `brd-host: <code>: <message>` on the stderr. A caller MUST act on the code and the exit code, never
on the message.

#### Scenario: A refusal on the stderr
- **WHEN** brd-host refuses
- **THEN** the stderr says `brd-host: <code>: <message>`
- **AND** a caller acts on the code and the exit code, never on the message

### Requirement: Refusal codes: The exit of a refusal says whether the host ran the command

Exit 75 MUST mean that the host did not run the command, so the caller can run it locally. A refusal of `run` before
`Start`, and a refusal of the agent whose phases have no `command`, MUST exit 75. Exit 124 MUST mean that the run goes
on past the `--max` of a wait, and nothing was cancelled (`still_running`). Any other refusal MUST exit 255, except
`usage` (2) and `interrupted` (130).

#### Scenario: A refusal before the command
- **WHEN** `run` refuses before `Start`, or the agent refuses a run whose phases have no `command`
- **THEN** it exits 75, and the caller can run the command locally
  [@test] crates/host-link/src/refusal_test.rs (`the_exit_of_a_code_follows_how_far_the_run_came`)

#### Scenario: Any other refusal
- **WHEN** any other refusal comes
- **THEN** it exits 255, except `usage` (2), `still_running` (124) and `interrupted` (130)
  [@test] crates/host-link/src/refusal_test.rs (`the_exit_of_a_code_follows_how_far_the_run_came`)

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
| `predates` | 75 | A run with `--artifacts` to an agent without the feature `artifacts`, or without `artifact_trees` for a set that needs it: nothing was sent. `brd-host upgrade <alias>` sends this build; a caller may build and run on the host as before. |
| `platform` | 75 | A run with `--artifacts` whose native binaries are of the system and the processor of the client and none of those of the host: they would not run there. Nothing was sent. |
| `timed_out` | 75, 255 after the start | No reply within the deadline of the request; for a follow, 10 min over all reconnects. |
| `link` | 75, 255 after the start | The connection closed, or a reply came that the protocol does not allow there. |
| `local_changes` | 75 | `--head` with tracked or untracked changes. |
| `tree_changed` | 75 | `run --expect-commit`: the snapshot of the checkout is another commit than the one named, so the artifacts were built of another tree. Nothing was sent; build again. |
| `behind` | 75 | The host has none of the candidate commits. |
| `git_failed` | 75 | A git call of the client failed: the snapshot, the candidates or the pack. The message has the words of git. |
| `bad_request` | 75, 255 after the start | A request that the agent does not accept, such as a fetch of a run that goes on. |
| `bad_run_id` | 75 | A run id that cannot name a directory. |
| `run_exists` | 75 | A start with the id of a kept run. |
| `key_busy` | 75 | `run --key`: another background run of the key goes on, and the message names it. Nothing was started. |
| `unknown_run` | 255 | No kept run has the id. After a start: the run is gone, and whether its command ran is unknown. |
| `repo_missing` | 75 | The repository path is no git repository on the host. |
| `pack_failed` | 75 | The agent cannot land the pack: no pack, or git refused it. |
| `pack_missing` | 75 | The pack of the commit did not come within 30 min, or sent no chunk for 2 min. |
| `artifacts_missing` | 75 | The objects of the artifact set of the run did not reach the store of the host within 30 min, or no new one came for 2 min: nothing ran. |
| `slot_timeout` | 75 | The run got no host slot within an hour, or a measurement held back the files of its artifact set for that hour or for the whole `--max` of the call: nothing ran. |
| `no_slots` | 75 | The host keeps no slot for the runs of the repository: `branchdeck.hostSlots` of its git config is 0, or the last `brd-host slots --local --shrink` kept 0, so a run would wait for a slot forever. The message names each and how to raise it. |
| `heavy_timeout` | 75 | The heavy run got no heavy turn of the host within 2 hours, on an agent before `abandoned`: other heavy runs held it. Run it there again later, or through a set of hosts whose other members can take it; never as a plain command where the client runs. |
| `abandoned` | 75 | No client followed, watched or asked for this heavy run for 2 hours while it waited for the heavy turn: nothing ran. Its client is gone; run it again only if it is still wanted, never as a plain command where the client runs. |
| `superseded` | 75 | A later heavy run of the same checkout and command, or of another commit with the same measures, came while this one waited for the heavy turn: nothing ran. Never run it again, here or there: the message names the later run and its `brd-host follow`. |
| `withdrawn` | 75 | The checkout of this heavy run withdrew it while it waited for the heavy turn (`brd-host withdraw`): nothing ran. Never run it again, here or there: the message names who withdrew it and why. |
| `not_withdrawable` | 255 | A withdraw of a run that does not wait in the heavy queue: it holds the turn, its command ran or runs, it ended, it is not heavy, or another checkout started it. Nothing changed, and the run goes on; the message says which. |
| `light_timeout` | 255 | The command of a run that is not heavy ran for 2 hours, the most such a run holds a slot of the host: the agent interrupted it and gave the slot back. A longer command is a heavy run (`--heavy`, or a pattern of `heavy` in `[host]`), which takes the heavy turn and has no such limit. |
| `busy` | 75 | A member of a set that takes runs only at once (`idle_only`) had no room for the run now: nothing ran, and the client goes to the next member. Or a host short of memory or of disk took no background run (`run --background`): start it again later. |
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

## Testing / Local Run

- `cargo nextest run -p host-link -p host-client -p host-agent -p brd-host` runs the unit tests and the process tests
  on 127.0.0.1, with `TestRepo` pools in a temporary home directory. No fake `brd` exists.
- The live check is `brd-host hello studio`, then a run with a dirty tree and `--apply`, a run with a base, and five
  parallel runs, from a lease of this repository.

## Open Questions / Risks

- A slot serves several checkouts. Ignored outputs of another branch stay, and a tool that trusts timestamps can build
  stale output.
- A daemon that leaves the slot directory escapes the process scan of the give-back when its environment does not name
  the run or no argument names a path of the slot.
- A run with no slot whose last fill failed waits in the queue like any other run. A refusal at once
  (`lease_failed`) needs a fact of the last fill in the lend table.
- A cancel during the checkout or the scan of a slot waits for that step to end, because the pool runs that git in
  process.
- The budget of 8 runs of the turns trades fairness for a bound: once 8 runs of other groups got ahead of the runs of
  a deep backlog, the next runs of other groups wait behind those again, as behind the short lane's budget of 4. A
  passed run waits up to 12 runs longer than first come first, which its client waits through: a waiting run ends only
  with `abandoned`, once no client was in contact for 2 h. No
  cap of holders or cores per group: the admission by cores decides.
- A low run yields within the same budget of 8, so a group that runs everything at `low` waits behind up to 8 runs of
  other groups per run, which behind runs of an hour is hours; and `order_by_priority` can move a spent run of a group
  back behind a newcomer of a higher priority of that group, where it stays a floor for the other groups.

## References

- [Host Runs](../../../../docs/design/host-runs.md): why, the slot model, the processes, the upgrade.
- [brd lease](../lease/spec.md): "Host slots", "Host objects", "Host runs".
- [Git Operations](../../../../docs/design/git-operations.md): "Host slots".
