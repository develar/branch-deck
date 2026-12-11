# Proposal

## Why

On Windows with Git Bash, a `brd` that a bash script runs in a slot that a get took over is refused as
`lease_reclaimed`, although the session that holds the lease runs it (#326). The bash of Git for Windows runs another
program of MSYS by a fork that starts the program and exits, so every process below a bash script has a bash above it
whose parent is gone. The chain of the ancestors read a parent no longer in the list as the end of the chain, so the
holder above the cut was denied instead of unknown.

## What Changes

- On Windows a shell or wrapper whose parent is no longer in the process list ends the chain of the ancestors not
  whole: the holder is neither found nor denied, and `lease_reclaimed` refuses nothing there, as for a parent younger
  than its child.
- A program that is no shell or wrapper still ends the chain whole at a gone parent (`explorer` under the `userinit`
  that started it, the services under an `smss`), so a session under it still tells another session's holder apart and
  refuses it. macOS and Linux are unchanged: an orphan goes to the init process there.
- Walking the pid table of MSYS (its `ps`, `/proc/<pid>/ppid`) was not taken: a process per check, only under MSYS.

Capabilities: `cli/lease`.
