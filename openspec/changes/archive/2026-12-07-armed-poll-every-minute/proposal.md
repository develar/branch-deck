# Proposal

## Why

A marked pull request was listed only by the poll of the review requests, every five minutes: a review bot approves
within minutes, so the start by its approval came up to five minutes late.

## What Changes

- While an open pull request of the session is marked Safe Push When Approved (`ReadinessDigest::armed`), the scheduler
  lists the pull requests a minute after the last list, a window focused or not (`refresh::armed_list_due`); a list that
  came meanwhile moves the timer, and off GitHub, offline or under the rate limit it lists nothing.
- A digest that stopped asking anything (no subject, no wait, no mark) is told to the scheduler too.

Capabilities: `branch/patronus`.
