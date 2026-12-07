# Proposal

## Why

On github.com a branch with an open pull request into the target starts its Safe Push only by a `/patronus merge`
comment, which can't choose a merge profile: "Safe Push With Profile…" was disabled there, a chosen profile refused,
`brd safe-push --profile` `invalid_arguments`, and "Safe Push Without Review…" offered only to a branch without a pull
request. A change that needs Broad Change or an emergency profile had no way to land once someone reviewed it on
GitHub.

## What Changes

- A profile the user chooses, and a Safe Push without review, start through the API beside the open pull request; the
  default checks still start from its comment. The popover offers the profile beside a pull request too and says the
  route: "Starts through the API with the profile, not from #7: #7 gets no comment, and Branch Deck closes it once
  merged."
- Patronus counts none of the approvals of the pull request for a start through the API: the popover warns while the
  start doesn't skip them (`besidePullRequest`), and a profile the last robot ran with that didn't skip the review
  refuses (`profileCountsNoApprovals`). The comment's refusal of a profile (`profileOnComment`, `commentRoute`) is gone.
- Rows 8 to 10 of the next step (approvals missing in an open pull request) offer "Safe Push Without Review…" too.
- A merged robot closes the open pull request of its own branch unless it started from it, with "Landed in master with
  the Safe Push of this branch." and "closes its pull request #7" in the toast.
- `brd safe-push --profile` beside an open pull request starts through the API; `approvals_missing` says where the
  approvals count and that `--profile` counts none of them.

Capabilities: `branch/patronus`, `branch/next-step`, `cli/agent-cli`.
