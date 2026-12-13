# Proposal

## Why

The first answer of a code search in a fresh lease of the IntelliJ monorepo (1.47 million index entries) waited for a
full `git status` of the slot (JetBrains/accio#3196): 11–14 s on a Linux host, almost a minute on a loaded Mac. The get
of the lease ran the same walk once more for its own `status`. A slot is a linked worktree that shares the
repository's config, so the repository's `core.fsmonitor` decides for every slot, and idea-1 sets none.

## What Changes

- `branchdeck.leaseFsmonitor` (`auto`, the default; a git boolean forces it): the pool keeps git's own fsmonitor
  daemon on macOS in the slots of a repository of 100 000 index entries or more; on Linux and Windows only with
  `true`: on Linux each daemon is another inotify group (about one watch per four index entries), and a long-lived one
  over idea-1 left about 800 readers of its fdinfo in D state on a shared host; Windows is untested. A repository that sets `core.fsmonitor`
  decides for itself, and the pool starts no daemon there.
- The end of a get and of a return start the daemon of the slot detached when none watches it
  (`fsmonitor--daemon start --start-timeout=0`), without waiting.
- While the daemon watches, the gits of the pool in the slot (the `status` of the get and of the return, the move)
  name it with `-c core.fsmonitor=true -c core.untrackedCache=true`, so the index they write keeps its token and the
  untracked cache, and the next `status` of a tool that asks the daemon stats only what changed. Before it watches
  they run as configured: a git that names a daemon that is not up starts one and waits for its watches.
- The pool writes no git config.
- A trim of a slot and an adopt with `--move` stop git's fsmonitor daemon of the worktree first
  (`fsmonitor--daemon stop`, at most 10 s, where the git dir holds its socket): on Linux (git 2.56.1) the daemon of a
  linked worktree outlives a rename, a delete and a `worktree prune` of its worktree, and watches it until a reboot.
