# Proposal

## Why

At row 7 of the next step (the approvals count only in a pull request the branch doesn't have) the menu's "Patronus ›"
said only that "Safe Push With Profile…" can't start: the start with a profile that skips the code-owner review (Large
Scale Change, Emergency) was only in the footer of the pull request dialog, so a user who looked for it in the menu,
where the profiles are chosen, found no way to it.

## What Changes

- "Patronus ›" offers "Safe Push Without Review…" below "Safe Push With Profile…" wherever Rust offers it (rows 7 and
  11 while GitHub lists no pull request): the same item as the dialog's (`getSafePushWithoutReviewItem`), the popover of
  the start without review at the row's slot. "Safe Push With Profile…" stays, disabled with the reason of the step.
- The review window finds it through the menu: its fallback to the item of the dialog goes.

Capabilities: `branch/next-step`, `branch/patronus`, `branch/branch-row`.
