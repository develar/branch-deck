# Proposal

## Why

The review of the pin preference (2026-12-04) found two words wrong. `brd-host slots` said that the host lends at most N
slots of the repository, but a shrink takes no slot from a live run, so the table may hold more than N for a while and
a lend takes any of them: the limit only keeps a fill from adding a slot past it. And a run that waited for its pin and
found the pin gone left its wait in the code, which no requirement or test named.

## What Changes

- `brd-host slots` says `the host keeps at most N slots (a fill adds none past it; …)`; the guide says that a lent slot
  past the limit stays until a shrink finds it free.
- The requirement of a pin names the end of the wait of a run whose pin went, with its test.
- The design doc says how the slot records tell the waits for a pin apart, with no field of their own.

Capabilities: `cli/host`, `cli/lease`.
