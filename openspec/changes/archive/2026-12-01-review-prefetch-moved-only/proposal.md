# Proposal

## Why

Every commit of the table superseded the read ahead of the review plans in flight, also the sync on each focus of a
window, which moves nothing. Its query of accio was killed, and since the head of the branch counts as read only once
its plan is read, the same commit started the same query again. On the IntelliJ monorepo the cold `accio tests
--resolved` of one plan held 13.8 GB at 4 to 6 cores for more than 3 minutes, and was killed and started again on the
same head at 18:00, 18:04 and 18:07 on 2026-12-01.

## What Changes

- A watched branch remembers its head in the last table the read ahead saw (`Watch::seen`). A commit supersedes the
  read ahead in flight only when it moved a watched branch that no window shows, or one left the table; otherwise it
  supersedes and reads nothing.

Capabilities: `branch/review-plan`.
