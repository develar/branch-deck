# Proposal

## Why

A stale readiness made the step wait (`StaleReadiness`) also where the rows don't read the readiness: while GitHub
can't list the pull requests (signed out, row 11 with the start without review beside), `needs_readiness` is false,
so the session never asks the subject, and Safe Push stayed disabled with "Waits for Patronus to check the approvals
again" for an answer nobody asks.

## What Changes

- A stale answer holds the action back only where the rows read the readiness (`asks`); elsewhere the step is decided
  as without it.

Capabilities: `branch/next-step`.
