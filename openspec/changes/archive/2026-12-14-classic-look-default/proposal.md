# Proposal

## Why

The classic look is complete: the controls of `src/components/ui/*`, the branch table and the window around it name
the tokens of the look, and the classic look matches 1.46 but for what both looks share. Default can show it in the app.

## What Changes

- Default of Settings → Appearance → Look is the classic look in the app (`APP_DEFAULT_LOOK`); a view of the IDE keeps
  the IDE look whatever the setting.
- The specs say the density of each look: the height of a branch row, the dividers of the tree (classic only), a row
  of the pull requests.
- The classic look resets the height and the underline of a tab of `html-kit.js`; the commits of an expanded row start
  at the branch name in both looks (`--bd-rail-inset` from the gap of a row); Sync keeps its icon alone on a header
  narrower than 1152px.
- An e2e test of the names of an issue family in both looks (template `issue_family`), the tooltip per look.
- The docs: two looks in UI Theme, the IDE embedding and the Frontend Rules.

Capabilities: `repository/settings`, `branch/branch-row`, `branch/unapply`, `repository/review-requests`.
