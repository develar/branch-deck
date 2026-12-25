# Proposal

## Why

Two tests that failed now and then showed faults of the code, not of the tests:

- A session that closed while a window was subscribing ended nothing: the host left the end out for a window without an
  answer, and nobody told it later. The window kept a view that no patch moved any more.
- An agent of brd-host that runs inside a run passed the commit and the slot of that run on to a run without a
  repository.

## What Changes

- The window gets its answer, then `subscriptionEnded`. The end of a session is told within the publish lock, so its
  windows hear of it in their order.
- A run gets only its own `BD_HOST_*` variables.

Capabilities: `repository/backend-protocol`, `cli/host`.
