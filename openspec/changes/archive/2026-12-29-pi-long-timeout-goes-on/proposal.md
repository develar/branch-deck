# Proposal

## Why

An agent gives a build a timeout, Pi ends the build with every process at that time, and the work is lost. In four days
of sessions 86 of 218 timeouts were 120 seconds or longer, and they took 593 of the 714 minutes. The advice to use
`background: true` was in the prompt all the time.

## What Changes

- A timeout of 120 seconds or more ends only the call: the command goes on in the background, for an hour at most.
- A shorter timeout ends the command as before, and its error names `background: true`.
- A command with `brd lease get` ends at its timeout, as the session must learn of the lease from the call.

Capabilities: `cli/pi-extension`.
