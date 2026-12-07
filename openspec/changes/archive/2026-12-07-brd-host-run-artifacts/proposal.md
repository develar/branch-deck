# Proposal

## Why

A client that builds a test suite in its own lease sends the binaries to the host instead of building them there. A
test set of Branch Deck is 523 files, 2.46 GB, and an edit of one file relinks 9 of them, 1.9 GB, over a Wi-Fi of some
18 MB/s: only the objects that the host lacks may travel, compressed.

## What Changes

- `brd-host run --artifacts <manifest>`: the client hashes the files of a JSON manifest of `{"path", "file"}` before the
  start, starts the run with the set, and beside the pack sends the objects that the host lacks, zstd -3, four at a
  time. The phases of the client get `hash` and `objects`.
- Only an agent with the feature `artifacts` on the system and the processor of the client takes such a run: the client
  refuses `predates` and `platform` before the start, and in a set such a member takes no run of a set.
- `brd-host snapshot` prints the commit that a run of the working tree ships, and `run --expect-commit <commit>` refuses
  a run of another tree with `tree_changed` before it asks the host anything.
- The skill names `--artifacts`, `--expect-commit`, `snapshot` and the new codes.

Capabilities: `cli/host`.
