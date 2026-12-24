# Proposal

## Why

A `status` beside an `index.lock` answers and writes no index, without a word. A lock that a killed git left in a slot
so kept the index of the slot cold: the refreshed stat data, the fsmonitor token and the untracked cache of each
`status` of the pool were lost. Only the checkout of a get removed such a lock, so it stayed through a return, and
through a get whose slot was at the commit already.

## What Changes

- Every `status` of the pool, and a get whose slot is at the commit already, removes an `index.lock` that no process
  owns first.
- The lock of a live process stays: the pool waits at most 3 s for it there and goes on.

Capabilities: `cli/lease`.
