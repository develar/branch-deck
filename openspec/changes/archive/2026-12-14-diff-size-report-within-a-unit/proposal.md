# Proposal

## Why

Under a CSS zoom (`html { zoom }`, the zoom of the E2E tests) Chromium 160 reports the content box of a
`ResizeObserver` as the border box over the zoom, unfloored, in a float: 618.991455 for a border box of 680.890625 at
110%, where Chromium 159 and WebKit report its floor to a layout unit, 618.984375. The diffs read the size as they mount
by the floor (`observedContentBox`), so the first report of Chromium 160 said a size a fraction of a unit apart and laid
the document out again. No arithmetic of one read matches both reports exactly: the quotient in a double differs from
the engine's float.

## What Changes

- A report of the size of the diffs within a layout unit of the size they have (`sameSize` of `src/lib/laid-out.ts`,
  `SAME_SIZE`) is that size and lays out nothing; a size a unit away or more is a resize.
- The read as the view mounts stays the floor of the report of WebKit, the engine of the app.
