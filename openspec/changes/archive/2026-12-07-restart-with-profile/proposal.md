# Proposal

## Why

A Safe Push already running on the last commit refused every start, so a change that turned out to need another merge
profile (Broad Change for a change too wide for its owners) had to be canceled in Patronus by hand before a new start.

## What Changes

- A Safe Push with a profile the user chose, other than the one its own Safe Push runs with on the last commit, cancels
  that robot first and starts with the profile; "Safe Push With Profile…" stays offered while it runs.
- `brd safe-push --profile` does the same once `--cancel-running` approves the cancel.

Capabilities: `branch/patronus`, `cli/agent-cli`.
