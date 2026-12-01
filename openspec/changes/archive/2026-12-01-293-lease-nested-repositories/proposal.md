# Proposal

## Why

`brd lease get` failed every time in a repository whose main checkout holds an untracked nested worktree or repository
(a linked worktree under `.claude/worktrees/<name>/`, a `git init`): the clone of the source copied it, and the clean of
the clone, `clean -fd`, never removes a nested repository, so all four passes found it and the get was rolled back. The
branch of `-b` was already created by the checkout, so a retry with the same name was `branch_exists`, and the slot
stayed `unfinished` and registered until the next get that adds a slot. A copy of a linked worktree also names the admin
directory of the original in its `.git` file: a git in the copy would write the index and HEAD of the source's worktree,
and an ignored one stayed in the slot as warm output.

## What Changes

- A clone leaves out the linked worktrees of the repository inside its template (read from the admin directories,
  without git) and the pool when it lies inside the template.
- The clean of a clone removes the nested repositories it copied (`clean -ffd`); a discard keeps `clean -fd`, and a
  nested repository there fails it with its path.
- The branch of `-b` comes last, after the seed, in one ref transaction with HEAD: a get that fails before leaves no
  branch; a branch created beside the get since its check is `branch_exists`.
- A get whose add fails under the clones lock removes its slot itself, registration and entry, as the next get would.

Capabilities: `cli/lease`.
