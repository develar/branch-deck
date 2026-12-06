# Proposal

## Why

An agent in a lease of the pool (a detached HEAD, `brd lease get` without `-b`) could only `brd reword`: `brd fold`,
`brd squash` and `brd drop` were `detached_head`. In 14 days of agent sessions `fold` was refused so 57 times, and
after the refusal the agent rewrote the history with raw git (`reset --soft` and `commit --amend`, `rebase -i
--autosquash`, which does not see a `(prefix) fixup!`), whose rewritten commits brd then no longer knows on `lease
return` (`unlanded_commits`).

## What Changes

- `brd fold`, `brd squash` and `brd drop` work in a lease as `brd reword` does: the commits ahead of its home branch
  (`refs/heads/<home>`, one `log`, no baseline to look for) take the place of the commits ahead of the baseline, and a
  detached HEAD moves itself (`option no-deref`, compare-and-swap) and stays detached; the drop moves it with its
  files, and every undo moves it back.
- A fixup of a commit the home branch has is an orphan; a commit the home branch has is `not_ahead_of_baseline` for a
  squash (and `drop_in_home` for a drop, as before).
- `--sync` of `brd reword` and `brd squash` on the detached HEAD of a lease is refused before anything is written
  (`detached_head`, next step `brd lease pick`), not after the rewrite as the error of its sync.
- Outside a lease a detached HEAD stays `detached_head`; the app's cores pass no home branch.

Capabilities: `cli/agent-cli`, `commit/drop`, `commit/squash`, `commit/fixups`.
