# Proposal

## Why

The Air team turns off self-approval in the monorepo: every change of `plugins/air` needs an approval in its GitHub pull
request, which a review bot gives within minutes, or a person when the bot asks for one. Patronus checks the approvals
once, at the start of a robot from the pull request's `/patronus merge` comment. So each Safe Push became: create the
pull request, wait, come back, comment; dozens of times a day.

## What Changes

- **Safe Push When Approved.** Where every group whose approval is missing is one the user named
  (`branchdeck.autoSafePushGroups`, Settings → Landing), Safe Push opens the pull request (or takes the open one) and
  marks it in its body; the app starts the Safe Push from its comment once a new approval of its head arrives, with no
  click. Patronus judges the approvals at that start, as at any start of the user.
- Another team's approval stays the user's call: rows 7 to 10 as before, and "⋯ › Patronus › Safe Push When Approved"
  marks it anyway. Cancel Safe Push When Approved takes the mark off.
- The start by an approval pushes nothing a push would dismiss the approval with: no push for an older baseline; new
  commits the approval didn't see wait for the user's push. A plan that asks the user (a robot to cancel or to start
  beside) starts nothing.
- `brd safe-push --when-approved` marks it too, and `approvals_missing` names it; the app starts it.

Capabilities: `branch/patronus`, `branch/next-step`, `cli/agent-cli`, `repository/settings`.
