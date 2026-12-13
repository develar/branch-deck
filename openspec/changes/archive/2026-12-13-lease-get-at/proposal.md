# Proposal

## Why

A get places the slot at the HEAD of the checkout that runs it. In a pool whose shared checkout sits behind its remote
for hours (the accio pool), every worker starts with `git fetch origin && git switch --detach origin/main` after the
get: 900 gets and 492 such switches in three days (issue 336). The get already knows the revision and can fetch it.

## What Changes

- `brd lease get --at <rev>` places the slot at `<rev>` instead of the HEAD of the checkout; `source_head` of the output
  is the commit placed, and `-b` starts its branch there.
- A rev that names a remote-tracking ref (`origin/main`) is fetched first, through the baseline fetch (`fetch.lock`);
  a fetch that fails refuses the get with `git_error`, never a slot at a stale copy.
- `branchdeck.leaseAt` of the git config is the default of `--at`; `--at HEAD` is the old behaviour and ignores it. A
  host slot of `brd-host` ignores the setting.
