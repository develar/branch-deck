# Proposal

## Why

After git exited, the run of a git with progress read the rest of its pipes for 500 ms counted on the wall clock, the
time of its own handlers of the lines included. A handler that takes long (the update of the refs of a session on a
line of a push, a few git processes on Windows) used the half second up while the report of `git push --porcelain`
waited in the queue: the run ended without it, and a push that the remote took read as refused (`LeaseRejected`, "the
remote branch moved"). The Windows job of CI failed so (`a_rebuild_onto_a_new_baseline_while_the_push_sends_…`).

## What Changes

- After git exits, the half second is counted only while the run waits for the pipes; the time of the handlers does
  not count.

Capabilities: `repository/update-project`.
