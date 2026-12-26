# Proposal

## Why

The transcripts of the first night with Pi show where the texts of brd-host lead an agent wrong. An end of a run waited
for the end of the turn, up to 45 minutes. A subagent that followed "9m, under a 10m tool limit" made 18 waits in 131
minutes, one that passed 50m made 6 in 156. `brd-host list` was tried in four sessions and does not exist. Three long
sessions worked all night without the extension that `brd install` had written, since nothing asked for a `/reload`.

## What Changes

- The end of a run comes between the calls of the turn that goes on.
- The skill has a rule for a session of Pi (`run --max 60s`, then the extension wakes it) and one for its subagent (one
  `wait --max 55m`), and says why `run` in the background loses the run.
- `brd-host list` is `brd-host hosts`.
- `brd install` and `brd-host skill install` ask for the `/reload` of open sessions.

Capabilities: `cli/host`, `cli/agent-cli`.
