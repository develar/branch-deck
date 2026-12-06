# Proposal

## Why

In 14 days of transcripts 149 heavy runs of agents gave up after 2 h in the queue of the Studio with `heavy_timeout`:
the estimate that a run to a set prints (`starts in ~7 h 9 min after 6 runs`) was there before the start, but a run to
one host never asked for it, and the agent learnt the length of the queue only at its end.

## What Changes

- `brd-host run --max-queue <duration>` asks the host for its estimate before the start and refuses with the new code
  `long_queue` (75), nothing started, when the run would start later; 10 min count for each run of an unknown length,
  as the rank of a set counts them. A run to a set skips the members past the bound and refuses when none is left.
- A host without the feature `estimate` takes the run as without the bound, with a line. The protocol is unchanged:
  the client asks `Request::Estimate` only of an agent whose hello names the feature.
- The skill and Studio Runs name the flag.

Capabilities: `cli/host`.
