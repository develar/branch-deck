## Why

After the user cancels a Safe Push, the app tells it canceled up to a minute after Patronus stopped it (five minutes
without the focus, never for a dry run without the focus): a canceling robot is polled as a running one. A case of
2026-12-04: canceled at 06:50:41, Patronus finished the cancel at 06:51:32, the app saw it at 06:52:05. Meanwhile a
start of the same commit is refused.

## What Changes

- A robot the session saw start canceling is polled every five seconds, a window focused or not, a dry run too, for
  three minutes since, while Patronus answers the poll; then as a running one. An earlier poll replaces a later one the
  timer waits for.
- The running robots asked before are asked whether they will fail at most every 50 s, so the polls of a cancel cost
  no read of the problems of every other running robot each.
