# Proposal

## Why

A lease can be handed out with an index that git's fsmonitor daemon no longer answers. In a repository of about 1.4
million files and 320 thousand directories, with `core.fsmonitor=true` and `core.untrackedCache=true`, a `status` that
may not write the index (`GIT_OPTIONAL_LOCKS=0`, as tools run it beside an agent) took 14.7 s in a fresh lease: 8.8 s
for the stat of every file, 4.4 s for the walk of every directory. The index held the token of a daemon that ran before
a reboot five days earlier. The daemon of now answers that token with every file, and a `status` that may not write
never stores a new token, so each one paid the full scan. On a copy of that index, the first `status` that may write
took 12.3 s and each later one 1.0 to 1.2 s.

Two paths of a get leave such an index:

- On macOS a get skips the `status` of a free slot when the proof of its return holds. The proof covers the files, the
  index and the ignore files, but not the daemon that wrote the token into the index.
- A checkout of every file (a new slot without a clone, or a reused slot whose diff git refused) writes an index whose
  token is older than the files it wrote and that has no untracked cache yet.

## What Changes

- The return records the stat of the socket of the fsmonitor daemon of the slot (`fsmonitor--daemon.ipc` in its git
  dir) in the proof. The proof holds only while that socket did not move and a daemon listens on it
  (`git fsmonitor--daemon status`). A daemon that stopped, or one that started anew, refuses the proof: the get runs its
  `status`, which writes the index.
- After a checkout of every file and the seed, without the clones lock, the get runs one `status` that writes the index
  (the step `WarmIndex`). A failure of it is a warning, never a failure of the get.

Capabilities: `cli/lease`.
