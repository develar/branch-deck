# Proposal

## Why

A run without `--nice` ran at 10 whatever its weight. A heavy run holds the heavy turn, which reserved the cores its
command measured, yet at niceness 10 it yielded those cores to every process of the host outside the turn: the builds
and tests that agent sessions start in their own leases. On this Mac a landing of accio took 1387 s for record suites
that take 207 s on the quiet Studio, most of it from that work beside the run (2026-12-09).

## What Changes

- A run that names no `--nice` gets the niceness of its weight, decided by the client: 0 for a heavy run (`heavy` of
  `[host]`, `--heavy`, `--exclusive`, `--measure-as`), whose turn reserved its cores, else 10, as before.
- `--nice` still wins, whatever the weight; the agent still runs a command at its own niceness when that is higher.
- The client always sends a niceness, so an agent of any version runs the command at it: no upgrade of a host needed.

Capabilities: `cli/host`.
