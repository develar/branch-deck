# Proposal

## Why

The `bash` of Pi can wait for `brd robot --wait` in the background, but the agent then has to start each `next` itself,
and the wait ends with the session.

## What Changes

- The Pi extension of Branch Deck has a tool `patronus_wait`: it answers once the robot was read, wakes the session at
  each event, and goes on by itself.
- The wait outlives a restart of Pi and a compaction.
- The same file works from `.pi/extensions/` of a checkout that has `tools/patronus-watch.cmd`.

Capabilities: `cli/robot-watch`.
