# Proposal

## Why

The transcripts of the first night with the Pi extension, 57 sessions, show what it gets wrong. An end of a background
command waited for the end of the turn: 21 of 82 came more than a minute late, one 66 minutes. 26 of 87 commands ended
in `| tail` or the like, so a failed e2e run came as exit 0. A session took the leases of others for its own, since
`brd workspace` names them. And an agent that had to stop one command ran `pkill`, which ended another one too.

## What Changes

- The end of a background command comes between the calls of the turn that goes on.
- The start and the end say whose exit code a pipe gives, and the end says when a run of brd-host goes on.
- A lease is the session's by its time and its holder, not by the output of the command.
- `touch <log>.stop` stops one background command. A file instead of `kill <pid>`: it works on Windows too, ends all of the
  processes, and cannot hit another command.

Capabilities: `cli/pi-extension`.
