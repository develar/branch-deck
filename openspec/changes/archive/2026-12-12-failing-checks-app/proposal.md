# Proposal

## Why

`brd status` names the checks of a running robot that failed every attempt so far, but the app said only that the
robot runs: the user wants to be told at once, in the window, while Patronus retries the check for an hour or more.

## What Changes

- The session reads the failing checks of every running robot of the repository after each answer of a list or a
  poll, at most every 50 s, so only while a robot runs: one request per running robot, and one per newly failed
  attempt, once per process.
- The Status cell of the robot's row names them in `warning` instead of the time left ("18m · Air Tests failing"),
  the robot card lists each with its first failed tests, and a row a running Safe Push of another subject lands says
  them beside "lands with oauth".
- Each failing check is told once: a `warning` toast with "Cancel Safe Push", an OS notification in the background,
  an entry in Activity.
- `brd status` names the failing checks of the robot that lands a branch (`lands_with`) too.

Capabilities: `branch/patronus`, `cli/agent-cli`.
