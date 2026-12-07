# Proposal

## Why

A note of a parked branch with a web address in it ("The build team prepares a better fix (https://…)") could be neither
read nor followed. The name cell cut it to the row without a hover, the address was plain text, and the hover of the
Status cell was a text tooltip: no link in it, nothing to click or select. The same held for every text that links its
issue keys (`LinkedText`): a web address in a commit subject or body, a toast, the hover of a node was no link. And a
link inside a popup that keeps its clicks from the row under it (the hover of a landing node) opened nothing in the
app: the opener of Tauri opens a link only from a click that reaches `window`.

## What Changes

- The web addresses of a text are links as written, without the punctuation of the sentence after them or a bracket
  they did not open; an issue key inside an address leaves it whole (`parseTextSegments`).
- A link opens through the opener itself and takes its click: the row, the header or the popup it is in gets none.
- The name cell of a parked branch cut to the row tells the whole note in its hover; the hover of "Parked" in the
  Status cell is a popover, its links to follow and its text to select.
- The E2E mock of Tauri opens a link from `window` as the opener of Tauri does, so a test sees a stopped click.

Capabilities: `branch/parked-branches`, `commit/commit-row`.
