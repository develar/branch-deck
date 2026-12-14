# Proposal

## Why

The classic look kept part of the IDE layout of 1.47 for both looks: the stripe of a status chip in place of its icon,
the branch icon with its chevron in place of the folder, instant menus and popups, the menu icons of landmark actions
only, the IntelliJ icons of the header, the warning tone of Your Turn, the landed group inside the branch card. The
classic look is the window of 1.46; the IDE look is the layout of 1.47.

## What Changes

- The classic look shows what 1.46 showed: a status chip with its icon, the folder button of a row, popups that zoom
  and fade (tooltips, menus, popovers, selects, comboboxes, dialogs, the accordion), expanded content that fades in, every
  icon of a menu with key caps and the check after the text, the lucide icons of the header, Your Turn and Waiting for
  You as the other islands, Landed as an island above the branches, Activity beside the landing indicator, the help of
  the graph after the column head, the hover delays of 1.46. The IDE look keeps all of these as 1.47 made them.
- Both looks keep the functions of 1.47: the Overview view, the toast panel, Expand all and Collapse all, Review Changes
  in a row, the count of the commits beside the name and of the branches in the view switcher.
- The tokens of the look carry the values (`--bd-menu-*`, `--bd-icon-stroke`, `--icon-foreground`, `--bd-row-name-*`,
  `--bd-open-row`, `--bd-rail-inset`); the structural swaps are `not-ide:` and `useShownLook()`.

Capabilities: `branch/branch-row`, `branch/pull-requests`.
