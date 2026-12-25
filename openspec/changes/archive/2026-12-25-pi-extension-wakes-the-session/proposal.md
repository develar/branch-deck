# Proposal

## Why

The rule of one `brd-host wait --max 4h` in the background needs a harness that runs a command there and wakes the agent
at its exit. The bash tool of Pi runs none, so its agents sit in one foreground wait of 9 min after another.

## What Changes

- A Pi extension, `crates/bd-host/pi/index.ts`, holds the wait of a run that a bash call left going and wakes the session
  with its end. A session without a UI (`pi -p`, a subagent) is left as it was.
- `brd-host skill install` writes it for each Pi of the user, with the marker and the rules of the skill, and `upgrade`
  refreshes it.
- The skill, the guide and Studio Runs name it.

Capabilities: `cli/host`.
