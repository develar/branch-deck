# Proposal

## Why

A test of git writes and removes thousands of small files in `TMPDIR`. On the Studio a whole run of the tests of Branch Deck took 10 % less with `TMPDIR` on a RAM disk (200.0 / 195.7 s → 176.5 / 175.9 s, sys 1,619 / 1,601 s → 1,432 / 1,425 s; docs/contributing/rust-tests.md, "Numbers"). `[host.env]` of a repository cannot name such a disk: it applies on every host, and the disk is one of a host. A launchd job beside the agent would be one more thing to set up on each host.

## What Changes

- `branchdeck.hostRamDisk` (a size, `4G`) in the git config of a host: the first run that finds no disk makes one APFS volume of that size in memory at `~/.cache/brd-host/ram-tmp/` (`nobrowse`, `noowners`), under a flock; each run gets `TMPDIR` of its own there, before `[host.env]`, which still decides; the end of the run removes it, and the hourly cleanup the one of a run that ended without it.
- A size that does not parse, a disk that cannot be made or has too little free space, and a host but macOS keep `TMPDIR`, and the line of the run says why.

Capabilities: `cli/host`.
