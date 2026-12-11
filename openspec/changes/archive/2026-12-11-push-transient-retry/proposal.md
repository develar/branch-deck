# Proposal

## Why

A remote with a mirror often refuses a push for a moment: the mirror fails to take or to fetch the push, or a ref lock
fails. A second attempt of the same push usually goes. Patronus also refuses a start right after the push while its
copy of the pushed branch lags. Today the user starts the push or the start again by hand.

## What Changes

- A leased push that the remote refuses for a moment (`sync_core::push::transient_refusal`) goes again after 5 s,
  15 s and 30 s, only while every lease is proven to hold. The progress of the push tells each attempt. A refusal of
  a hook, a protected branch or a pack too large goes once, as before.
- A start that Patronus refuses because it lacks the pushed branch (400, `rev-parse failed: … is not an object`) goes
  again for about a minute. No other failed start is repeated.

Capabilities: `repository/outgoing`, `branch/patronus`.
