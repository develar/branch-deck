# Proposal

## Why

On Fedora 45 (X11, the proprietary NVIDIA driver, WebKitGTK 2.54.3) the window of Branch Deck stayed fully
transparent, and with the system title bar (`BRANCH_DECK_NATIVE_TITLE_BAR=1`) the window showed its frame and menu over
an empty area: the DMA-BUF frames of WebKitGTK paint nothing there, whether the window is RGBA or not. The user had to
start it as `env WEBKIT_DMABUF_RENDERER_FORCE_SHM=1 branch-deck`.

## What Changes

- On Linux the app sets `WEBKIT_DMABUF_RENDERER_FORCE_SHM=1` before any thread and before GTK, unless the user set it
  (`=0` keeps the DMA-BUF frames) or `WEBKIT_DISABLE_DMABUF_RENDERER`. WebKit keeps its GPU rendering and hands each
  frame to the window through shared memory.

Capabilities: `repository/title-bar`.
