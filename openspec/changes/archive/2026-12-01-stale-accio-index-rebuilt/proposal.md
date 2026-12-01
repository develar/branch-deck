# Proposal

## Why

An update of accio leaves the index of a repository in an older format, which accio no longer opens: the review then
showed no usages until the user ran `accio index` by hand, and only once they knew to. The repository has an index, so
its owner chose accio for it; the rebuild is accio's own maintenance after its update, incremental, and nothing the user
should have to know of.

## What Changes

- The app's search rebuilds a stale index of a repository (accio says `state` `incomplete` or `unopenable` in its
  answer `available: false`, from `answers.unavailable` 1 of `accio versions`) once per repository and build of accio:
  `accio index --quiet --layer --project <root>` at the lowest priority. Never an index that is missing, being built
  or of a newer accio, never from an accio that says no state, never by `brd`.
- While it runs, the queries answer no index, "accio is rebuilding the index of this repository; the review asks it
  again once it is built".
- The plan of a window whose index did not answer while it is rebuilt is sent whole, then read again once the rebuild
  ends; a newer plan of the window or its close ends the wait.

Capabilities: `commit/symbol-navigation`, `branch/review-plan`.
