# Proposal

## Why

The Safe Push pressed during Update Project (`patronus-actions.spec.ts`, the tests at 1247 and 1276) failed now and
then from 2026-11-24: its land intent answered, the popover of JIRA-456 opened instead of a start and said "Patronus
didn't answer the review check (Cannot read the commits of the branch: … fatal: bad object <tip>)". The tip was the
copy the sync of the update was writing: a sync told each copy (`CommitSynced`) as `fast-import` answered its id, while
the copy was readable by other git processes only after the writer of its branch ended. The session asked the review
check of the tip the row showed at once, its `git log` failed, and the readiness stayed unavailable through the end of
the sync, whose tip was the same: the land decision asked to confirm (`ReviewUnknown`) instead of starting. The same
copy reached every reader of the table (the files of a copy, the review of a branch) before it existed.

## What Changes

- A sync tells the copies of a branch (`CommitSynced`) once its `CommitChain` flushed them: when the branch is built,
  or before the commit that failed it (`ToldCopies` of `branch_processor.rs`).
- The progress of a row keeps counting each commit as it is copied, by a new event without the copy
  (`SyncEvent::CommitCopied`).

Capabilities: `branch/patronus`.
