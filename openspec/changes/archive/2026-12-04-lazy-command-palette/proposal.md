# Proposal

## Why

Every start of the main window loaded the dialog of the command palette with Base UI's Combobox (about 55 KB of the
75 assets the start asks for), which no start shows: the palette opens on ⌘K. The start also downloaded the upright
InterVariable face twice (352 KB each), as its preload named the file without the `?v=4.1` the stylesheet asks for.

## What Changes

- The dialog of the palette is a chunk of its own (`CommandPaletteDialog`), which the first open loads; ⌘K and the
  state of an open stay in the start (`CommandPalette`). The first open shows the palette once the chunk loaded, with
  the branch at hand of the key and the focus in the search.
- The preload of the font names the URL of the stylesheet.

Capabilities: `repository/command-palette`.
