# Proposal

## Why

A git maintenance that is killed leaves `objects/maintenance.lock`, and every later `git maintenance run` finds it, does
nothing and exits with 0. In idea-1 the lock of 2026-10-31 stood for 55 days: 2820 packs and 1.9M loose objects, each
git several times slower, a sync up to 85 s, while each give-back said that it started the maintenance.

## What Changes

- A lock older than 24 h that no process owns is removed, and the maintenance starts.
- While another lock is there nothing is started, and nothing is told as started.
- The return names a lock older than 24 h and what became of it (`maintenance_lock`); the supervisor of a run of
  `brd-host` logs it.

Capabilities: `cli/lease`.
