# Proposal

## Why

The user typed `Editor Core` into Settings → Landing → "Start by itself once approved by" and the rows kept Create Pull
Request…: nothing was written. A field of Settings took its typing back on Escape, the key the footer of the window
names for Close, so Esc, Esc closed the window with the field empty; and the groups had to be typed by hand, as Patronus
names them, with an example group as the placeholder that looked like a value.

## What Changes

- **Escape saves.** Escape in a field of Settings closes the window as ⌘W does, saving valid typing first; typing the
  backend would refuse keeps the window open with what is wrong. The window losing the focus saves the typing too.
- **The groups are offered.** The field of the groups names no example; under it are the groups Patronus names for the
  branches of the open sessions of the repository (`get_review_groups`) that the field doesn't name, each a button that
  adds it and saves at once.
- **Always for.** The toast of "⋯ › Patronus › Safe Push When Approved" offers "Always for <group>" for the missing
  groups the user didn't name (`PlannedEffect::ArmPullRequest::always_for`): a click names them in
  `branchdeck.autoSafePushGroups` of the repository, and the rows of those groups become Safe Push When Approved.

Capabilities: `repository/settings`, `repository/onboarding`, `branch/patronus`.
