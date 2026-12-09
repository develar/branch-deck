# Proposal

## Why

The pool config of the leases caps every cargo at 6 jobs, and the cap multiplies with the count of leases: a dozen
leases that build at once still run 72 jobs on the 18 cores of the Mac, and the heavy runs of the host beside them
slow down whatever their turn reserved.

## What Changes

- With `branchdeck.hostJobserver` in the global git config, `serve` keeps one pool of that many job tokens for the
  whole machine: a FIFO of GNU make's jobserver protocol, a generation per `serve`, named by the link
  `~/.cache/brd-host/jobserver`, which a shell names in `CARGO_MAKEFLAGS=--jobserver-auth=fifo:<link>`.
- A restart makes a new generation; a build keeps the one it opened. A build killed while it holds tokens never gives
  them back, so once a minute `serve` counts its tokens and, after 3 checks with tokens out while the host was busy
  with fewer cores than that, makes a new generation with all of them. Without `serve` a build that opens the link
  runs on its implicit token; without the key, or when the start fails, the link goes.
- The environment of the agent sessions and the removal of the cap of the pool are the user's, after a day with the
  pool live; nothing changes until then.

Capabilities: `cli/host`.
