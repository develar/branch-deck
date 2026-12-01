# Proposal

## Why

A client cuts its link after 120 s without a reply, and its line `the agent on studio did not answer in time` cannot tell an agent that held its heartbeats from a link or a client that lost them. On 2026-11-30 and 2026-12-01 nothing in the log of the agent said which.

## What Changes

- A heartbeat of a request (`with_heartbeats`) or of a follow that goes out more than 30 s after it was due counts in the line `late heartbeats` of the log of the agent, once a minute, with the request or the run and its client (`serve::note_heartbeat`; `BD_HOST_TEST_LATE_HEARTBEAT_MS` for the tests).

Capabilities: `cli/host`.
