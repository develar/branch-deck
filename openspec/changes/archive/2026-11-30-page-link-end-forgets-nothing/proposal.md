# Proposal

## Why

The requirement "Windows: The life of a place reaches the window registry" says that the end of a WebSocket forgets
nothing. Air no longer links a page over a WebSocket. A native page of `air-ide` links through its web view, so the
requirement names a link that does not exist.

## What Changes

- The requirement names the end of a page link. The behaviour of Branch Deck stays the same: only `viewClosed`
  forgets the page and the window.

Capabilities: `repository/ide-embedding`.
