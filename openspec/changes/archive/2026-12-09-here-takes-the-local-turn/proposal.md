# Proposal

## Why

The builds and the tests that agent sessions start in their own leases (`cargo nextest run --workspace`, `cargo clippy
--workspace`) run beside the heavy runs of the host of the machine without a turn: the reservation of a heavy run is
exact against the other heavy runs and void against them. On 2026-12-09 a landing of accio on the Mac took 1387 s for
record suites that the quiet Studio runs in 207 s. `brd-host run local` queues such a command, but in a host slot,
which builds the commit again; the lease has the build already.

## What Changes

- `brd-host here [--measure-as <class>] [--group <group>] [--priority <level>] [--max-wait <duration>] -- <command>`
  waits for the heavy turn of the host of this machine as a heavy run of it, then runs the command in the working
  directory of the caller, in a process group of its own, with the jobs of `branchdeck.hostJobs`, the `TMPDIR` of a
  run and the niceness of `--nice`, and exits with the code of the command. It is no lane and has no budget of its
  own: its group, its affinity and its lane are those of a run of the checkout.
- Its process is the run to the turn: its end takes it out of the table. Its samples go to the turn while it holds, and
  its measure to the measures of the command under the main repository of the checkout, under a key of their own
  apart from a run of the same command, which runs in a slot under another environment.
- A stop signal while it waits leaves the queue and exits 130; one while the command runs goes to its group, and what
  the command leaves there is ended. A wait whose time is up refuses with `heavy_timeout`.

Capabilities: `cli/host`.
