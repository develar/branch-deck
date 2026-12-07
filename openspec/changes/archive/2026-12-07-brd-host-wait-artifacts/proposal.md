# Proposal

## Why

A run of an artifact set waits for its files in its phase `artifacts`, before the heavy turn and its slot, but a wait
said that it waited for a host slot: `RunInfo` named no set, and no step had ended.

## What Changes

- `RunInfo::artifacts`, optional: the run has an artifact set, so its first step is `artifacts`.
- A wait says `waits for the files of its artifact set on <alias>` until `artifacts` ended.
- The drain of an upgrade waits for an upload of an object that goes on, as for any other request: its test.

Capabilities: `cli/host`.
