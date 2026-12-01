# Proposal

## Why

launchd starts the app with a soft open-files limit of 256, and every git it starts inherits it. git keeps as many pack
files open as its limit lets it: in idea-1, with 933 packs, `git push` had no descriptor left for the pipe of its
`pack-objects` ("cannot create standard output pipe for pack-objects: Too many open files"), and the push of a Safe
Push failed. A terminal gives `brd` a far higher limit, so only the app failed. The agent of brd-host already raised
its own limit for the same reason.

## What Changes

- The app binary (also as `brd`, `branch-deck cli` and `branch-deck ide`) and the console `brd.exe` raise their soft
  open-files limit at the start, before any thread and any git, to 65536 or the hard limit when that is lower
  (`sync_utils::open_files`); Windows has no such limit.
- The agent of brd-host raises it through the same function; its `sys` keeps no copy.

Capabilities: `cli/agent-cli`.
