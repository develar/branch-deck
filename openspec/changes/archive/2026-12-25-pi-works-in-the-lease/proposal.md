# Proposal

## Why

Pi has one directory for a session, so an agent of junie-pi starts each command with `cd <lease> && `: more than half of
its bash calls in two months, and one that forgets it changes the shared checkout. And the skill can only ask not to run
`git stash` in a lease, whose stash every worktree shares.

## What Changes

- After `brd lease get` the Pi extension puts the calls of the session into the worktree, until it is given back.
- It blocks `git stash`, `rebase`, `cherry-pick` and `worktree add` in a worktree of the pool, with the command of brd to
  use instead.

The extension changes the message of the agent as it ends, not the call in `tool_call`: extensions of junie-pi come
first, so its permissions would check a command that starts in the shared checkout while it runs in the lease. A trial in
Brave `on`, `auto` and `off` showed that a moved call is decided as the same call with a `cd` that the agent wrote. It
also showed that an agent which is not told of the `cd` takes it for its own mistake and tries again, so it is told.

Capabilities: `cli/pi-extension`, `cli/workspace`.
