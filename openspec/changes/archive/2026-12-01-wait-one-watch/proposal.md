# Proposal

## Why

Each `brd-host wait` asked the agent for its runs every 5 s, each time on a new connection: some 20 agents of one Mac cost the Studio 4 handshakes a second from one address, over its cap of 8 handshakes of one peer at a time (13 closed in one minute on 2026-12-01).

## What Changes

- `Request::Watch { run }` (feature `watch`): the agent answers `Reply::Runs` of the run and the heavy turn at once, again at each change of the files of the run (a kqueue of its directory) and at least every 5 s (`WATCH_SECONDS`), and once with its end, then closes the connection. The reads and the wait are on the blocking pool.
- `brd-host wait` and `run --max` watch the run on one connection, connect again after a lost link, and ask for `Runs` every 5 s only of an agent without the feature.

Capabilities: `cli/host`.
