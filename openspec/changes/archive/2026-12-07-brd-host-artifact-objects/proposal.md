# Proposal

## Why

On 2026-12-07 the Studio stood 11.5 of its 20 cores idle in 472 of 561 minutes of waits: the compile of each run set
its reserve, and the runs went one by one. A replay of the week gave 409 h of waits with the build on the client
against 880 h. A client that builds its tests itself needs a host that keeps its prebuilt files and runs a command over
them, without knowing what they are.

## What Changes

- host-link: the feature `artifacts`, `RunSpec::artifacts` (an optional field, schema 1), `Request::HaveObjects` and
  `Reply::Objects`, `Request::PutObject` with a zstd stream of the object; the refusal codes `predates`, `platform`,
  `tree_changed` and `artifacts_missing`, 75 each.
- The agent keeps an object store, `~/.cache/brd-host/objects/<sha256>`, with a budget
  (`branchdeck.hostObjectCacheMaxSize`, 20 GiB) that evicts the objects used longest ago at the staging, and the
  minimum free space of `branchdeck.leaseMinFree`.
- A run of an artifact set waits for its objects in the phase `artifacts` before its heavy turn and its lend, copies
  them into its run directory and finds them in `BD_HOST_ARTIFACTS`; the end of the run removes the tree.
- `brd-host disk` counts the store, and `brd-host trim` deletes the objects that no run that goes on names.

Capabilities: `cli/host`.
