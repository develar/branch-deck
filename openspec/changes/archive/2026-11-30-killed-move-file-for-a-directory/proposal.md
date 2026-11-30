# Proposal

## Why

On Linux the finish of a move killed between its files and its index refused itself where a file of the move took the
place of a directory: the small index merged the paths the kill had written already, and git, which compares names by
case there (`core.ignoreCase=false`), took the new file for an untracked one in the way of the deleted paths under it
("would be removed by merge"). The exact check then found every path blocked, and the branch moved back. CI on Linux
failed `a_move_killed_*` since 2026-11-24.

## What Changes

- A path an interrupted move wrote already does not merge: the small index has its new entry, neither tree has it.
- A deleted file whose place a directory of the new tree took counts as written.

Capabilities: `repository/update-project`.
