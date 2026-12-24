# Proposal

## Why

In a repository of 1.4 million files the first `git status` of a fresh lease took 14 to 28 s, and each later one that
may not write the index took as long again. git's fsmonitor daemon loses events of a large checkout, drops its tokens
and gives a new one, so the token that the checkout wrote into the index is dead as the get ends. The daemon runs on, on
the same socket, so the record of its socket in the proof of the return saw nothing. The same happens right after a
return.

## What Changes

- The end of a get asks the fsmonitor whether it vouches for the index of the slot (one `ls-files -f` of the top-level
  files) and runs one `status` that writes the index (`WarmIndex`) when it does not.
- The proof of a clean return no longer records the socket of the daemon: it tells whether the slot is clean, the end of
  the get whether its index is warm. A proven slot with a dead token gets one `status`, after its checkout.

Capabilities: `cli/lease`.
