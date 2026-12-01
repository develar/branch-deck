# Proposal

## Why

accio 0.51.2 ends a `--no-build` query that no usable index answers with exit 3 (its answer `available: false`
printed whole), where it exited 0 before. The lookups failed on any non-zero exit before they read the answer, so an
index of an older format, a missing one or one being built showed in the review as "accio did not answer: accio exited
with code 3" instead of its reason ("…from an older accio…: run accio index").

## What Changes

- Exit 3 of accio is no index, its reason read from the answer it printed (a reason of none when it does not parse);
  exit 0 with `available: false` stays no index for an accio before 0.51.2.

Capabilities: `commit/symbol-navigation`.
