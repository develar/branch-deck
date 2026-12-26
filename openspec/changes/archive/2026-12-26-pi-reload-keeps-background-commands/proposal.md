# Proposal

## Why

An update of the extension reaches an open session of Pi by `/reload`. The extension took it for the end of the session:
it stopped the background commands and told the agent that the session was closed. The process goes on over a reload, so
a test run of many minutes was lost for nothing.

## What Changes

- On `/reload` the extension hands its background commands to the one that Pi loads next, and that one tells their ends.
- An exit, `/new`, `/resume` and `/fork` stop them as before.

Capabilities: `cli/pi-extension`.
