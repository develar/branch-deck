# Proposal

## Why

In 14 days of transcripts agents typed `brd-host status` 9 times (clap suggested `stats`), `brd-host runs` without an
alias 23 times and `brd-host follow <alias>` without a run 5 times. A wait also ran in the wrong directory: a subagent's
shell goes back to the main checkout between calls, and a wait there found no record of the run of its lease and
fetched nothing.

## What Changes

- The client notes where each run went, `~/.config/brd-host/runs/<run>.json`: its host and the root of its checkout,
  kept 7 days.
- `wait`, `follow`, `cancel`, `withdraw`, `fetch` and `forget` take the run without an alias: the host of the checkout
  or of the note, else the one host of the client. `wait`, `withdraw` and `fetch` act in the checkout of the run when
  the working directory is another one, or no checkout at all.
- One word that names a host is a command line without its run: `usage`, naming the runs of the checkout without an
  end.
- `runs` without an alias lists every host; `status` is `runs`.
- No change of the protocol: everything is on the client.

Capabilities: `cli/host`.
