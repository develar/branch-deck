# Proposal

## Why

A Safe Push stayed disabled with "Waits for Patronus to check the approvals again" for 25 minutes after the network to
Patronus broke off and came back: the readiness the session kept went `Stale` with why while Patronus didn't answer
for the repository, and when it answered again the session made it `Stale` of being read (`FactRecord::asked_again`)
though its inputs hadn't changed. The scheduler asks only new inputs, and had the answer of these, so nothing asked,
and the step waited until the repository was opened again.

## What Changes

- Once Patronus answers again, a readiness answer of the inputs its subject has now is `Fresh` again, its action
  enabled, with nothing asked; one whose ask moved meanwhile (a new tip, start or review) stays `Stale` and is asked
  with the new inputs, as before.

Capabilities: `branch/next-step`.
