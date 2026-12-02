# Proposal

## Why

On 2026-12-02 agents of the IntelliJ monorepo kept failing to return their leases on Linux: `brd lease return` refused `slot_busy` for four processes of IDE CLI whose working directory was the slot, `--stop-own` did not end them, and the agent asked the user to run `kill -TERM`. IDE CLI starts its daemons detached (`setsid`), so they run below no command of the holder and are `other`; only the Bazel servers of a slot had a stop of their own. IDE CLI keeps a guardian with a router below it for each root (the slot), a shared IntelliJ server that may serve the main checkout too, and a host of the user that only kept the working directory of the `ide` command that started it (CLI-442 of YouTrack).

## What Changes

- A repository declares the daemons of its slots in `[slot]` of `.branchdeck.toml` of its main worktree, never of a slot: `servers`, which a return, the get of a free slot, a reclaim and a trim ask to exit with SIGTERM as they ask a Bazel server, and `ignore`, which keep no slot busy and are never signalled. A rule names a program by the file name of its `argv[0]` and a prefix of its arguments; a process with a terminal or an unknown start is never declared. A table that does not parse declares nothing, and the return names why (`config_warning`).
- Only a declared server whose parent is no declared server of the slot is signalled; the return waits for every declared server. Work that a declared server runs below it is `other` and keeps the slot busy.
- A return that stopped a server scans the slot once more: a server that a supervisor started again keeps the slot busy.
- `processes` name the kinds `slot_server` and `ignored` with their `rule`, `stopped_servers` the `rule` and `argv` of a declared server; a refusal of processes that are no command of the holder says where a daemon that serves only the slot is declared and to ask the user, never to kill it. A slot busy with commands of the holder beside servers and ignored daemons names the return with `--stop-own`.

Capabilities: `cli/lease`.
