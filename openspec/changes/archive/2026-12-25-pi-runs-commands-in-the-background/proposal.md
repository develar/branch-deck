# Proposal

## Why

The `bash` of Pi waits for its command, so an agent of junie-pi that waits for a robot, a build or a log sleeps and asks
again: about 90 hours of `sleep` in the sessions of two months. Claude Code runs such a command in the background and
wakes at its end.

## What Changes

- `brd install` writes a Pi extension that gives `bash` the parameter `background`: the call returns at once, the end of
  the command wakes the session with its exit code, its log and its last lines.
- `brd robot <branch> --wait` answers when the robot has ended or can only fail; `brd safe-push` names it in `next`.
- The files with a marker that `brd-host skill install` writes are now `sync_utils::agent_files`, for both installs.

It is a parameter of `bash` and no tool of its own: junie-pi checks the command of a `bash` call against the permissions
of the user, and lets a tool it does not know pass unread.

Capabilities: `cli/agent-cli`, `cli/pi-extension`.
