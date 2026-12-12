# Proposal

## Why

The landing overview was a popover under the header button. In the short tool window of the IDE it had little room:
its sections scrolled in a few lines.

## What Changes

- The overview is the Overview view of the main window, a tab after Landing: Branches · Reviews · Landing · Overview.
  A click on the header button shows it, as do ⌘4, View → Overview and the palette. A hover shows the counts of the
  button as its tooltip. The list of the palette is at most 38rem high, so its fourth view and every command still show
  without a scroll in the window of the start.
- The view has the room of the window. A step and a click on a name show the branches with the row, as before.
- Show Plan and Show Statistics are removed: Landing is the tab beside the overview. Landing keeps its sections, Plan
  and Statistics.
- The header buttons, the filter bar and the Refresh buttons use the icons of the IntelliJ Platform New UI.

Capabilities: `repository/command-palette`, `repository/landing-overview`, `repository/main-views`, `repository/title-bar`.
