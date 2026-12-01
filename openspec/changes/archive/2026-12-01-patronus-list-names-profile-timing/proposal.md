# Proposal

## Why

With the new API of Patronus the only one Branch Deck asks (`patronus-new-api-only`, `patronus-progress-one-request`),
the timing requirements still said that the estimate of the CI costs a request per running check and that a list never
names the merge profile.

## What Changes

- The estimate of the CI costs one request of Patronus per robot, which asks TeamCity for each running check.
- A list names the merge profile where Patronus put it; a null one is unknown, and a later list keeps a profile known
  before.

Capabilities: `branch/patronus`.
