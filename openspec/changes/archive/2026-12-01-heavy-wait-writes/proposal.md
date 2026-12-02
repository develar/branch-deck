# Proposal

## Why

On 2026-12-01 every supervisor that waited in the heavy queue of the Studio burned 0.16 to 0.33 of a core in the
kernel, about 1.5 cores for 10 waiters, with fseventsd at 67 to 84 %. The head of the queue took `turn.lock` at each
look; the take writes the holder record of the lock into the directory of the table, renames it in and deletes it, and
the watch of the wait woke for every name of the directory but the table. So the take of its own look woke the head at
once again: about 60 looks a second for 2 h (407 thousand writes of the record), each of them a wake of every other run
that waited. A waiting lend of the host slots takes `host-slots.lock` at each look and woke itself the same way.

## What Changes

- A look of a run of the heavy queue reads the table without the lock and takes the lock only when that table admits
  the run, starts the drain of an exclusive head or changes its entry; the take decides again under the lock. A look
  that changes nothing writes nothing, the head's too.
- A wait on a table (`TableWake`: the heavy turn, a lend, a host-object call that waits for an upgrade of git) names
  the locks of its directory, and an event of a lock, its holder record or the temporary file of the record wakes it
  not (`WatchedDir::wake_of_except`, `atomic_file::temporary_of`, `repository_lock::holder_name`).

Capabilities: `cli/host`, `cli/lease`.
