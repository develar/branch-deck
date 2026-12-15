# UI Theme: Islands Layering, Palette and the Radius Scale

**Status:** Implemented  
**Updated:** 2026-12-14  
**Tags:** [ui, theme, shadcn, tailwind, radius, palette]

## Problem

Branch Deck runs inside a JetBrains-centric workflow, and the stock shadcn Rhea preset looked foreign next to IntelliJ.
The preset had two problems:

- **Corners too round.** At `--radius: 0.625rem`, cards were 24px, popovers 22px, and buttons, inputs and badges 18px.
- **No shared container style.** The main window mixed three container styles:
  - shadcn `Card`;
  - a hand-rolled `CollapsibleCard` (`rounded-lg ring-1 ring-border`, no shadow);
  - a raw `rounded-lg border bg-muted` header.

  The archived branches block visibly differed from the table above it.

The first pass fixed both but kept the shadcn colours, and the window still read as a web page next to the IDE:

- **Achromatic greys.** The neutrals had chroma 0. The canvas `#F5F5F5` was so close to white that the islands needed a
  shadow, and the dark text was near-white.
- **A green accent everywhere.** Primary was Tailwind green-500, with white text on it at 2.2:1. It coloured every push
  label, every folder icon and the selection, and it was the hue of `success`, so a selected commit read as "passed".
- **Dark popovers in the island colour**, so a menu over a table was told apart only by its ring.

The goal is the look and feel of the IntelliJ Islands Light and Dark themes while staying on stock shadcn components, so a
later `npx shadcn@latest add --overwrite` keeps working. No shadcn preset or tweakcn theme comes close. The nearest stock
base colour, `zinc`, has the lightness and chroma of the IntelliJ greys, but its hue is 286, not about 265.

## Solution Overview

**Coherence over copying.** We take the proportions, the layering and the colours of Islands and express them only
through shadcn tokens. We do not copy IntelliJ pixel values into individual components. Every radius comes from one
token, every colour is an IntelliJ value in `src/index.css`, and every top-level block is the same `Card`.

## Design

### Layering

```mermaid
flowchart TD
    W["Window canvas: body bg-canvas"] --> H["Toolbar on the canvas, the title bar: ConfigurationHeader"]
    W --> T["Branch table island: Card"]
    W --> U["Unassigned commits island: Card"]
    W --> A["Archived branches island: CollapsibleCard built on Card"]
    W --> S["Activity side panel island: Card beside the others"]
    T --> R["Rows: hover bg-muted, a translucent tint"]
    T --> P["Inner panels: rounded-lg, e.g. NestedPanel, InfoCard"]
```

- **Window canvas.** `body` is `bg-canvas` (base layer of `src/index.css`), the IntelliJ `MainWindow.background`.
- **Toolbar.** The one block on the canvas that is not an island: `ConfigurationHeader`, 40px high, is the title bar
  of the main window, as the IntelliJ main toolbar lies on the main window background
  ([Title Bar](../../openspec/specs/repository/title-bar/spec.md)). The islands scroll under it in their own container.
- **Islands.** Every other top-level block on the canvas is a `Card` (`bg-card`, `ring-foreground/5`, no shadow).
  Examples are the tables, the collapsible sections, alerts and the sub-window context cards.
- **Dark mode.** The same tokens give islands (`#191A1C`) darker than the canvas (`#26282C`), which is what Islands Dark
  does. Popovers (`#26282C`) are lighter than the island under them. There are no `dark:` overrides. The dark values
  apply under `:root[data-theme="dark"]` of `src/index.css`, the attribute `useTheme` sets in every window by
  Settings → Appearance → Theme (System follows `prefers-color-scheme`, Light and Dark fix it), and the `dark` variant
  matches the same attribute ([Settings](../../openspec/specs/repository/settings/spec.md)).
- **White fields.** `--background` stays white (the island colour in dark), so outline buttons and bordered fields
  (`bg-background border-input`) read as fields on an island and on the canvas.

The first-run repository step inside the welcome island is a full-width borderless button: its number, action-colored
title, adjacent folder icon and description form one target. The shared button supplies subtle hover, pressed and
keyboard-focus feedback. Every step uses the same number and content columns, padding and spacing, so selection does
not shift the row horizontally. Hosts without a folder dialog keep an informational step with that same layout.

On the first use, the welcome island shows an ordered two-step overview. The prefix step starts as a compact,
noninteractive hint: "After selecting a repository, set a personal prefix if needed." Its neutral number badge and
muted title give the active repository action priority. Selecting a repository retains number 1 and shows
"Repository selected" with a success check beside the title, accessible completion text and the full wrapping path.
Step 2 says "Checking branch prefix…" until the session answers, then expands only if the prefix is missing. Its input receives
focus after an in-app selection, but not when resuming at launch. A usable prefix completes the walkthrough without
an extra click; Ready to Sync remains a separate card. After completion, a later repository needing a prefix has the
standalone step 1. Every welcome state ends with "Once your repository and branch prefix are ready, you can sync and
start organizing your commits." See [Onboarding](../../openspec/specs/repository/onboarding/spec.md#welcome-card).

Welcome step colors consistently describe progress: active numbers and titles use `primary`, upcoming steps use
muted numbers and titles, and completed steps keep a neutral number and title with a `success` check. The active
title rule also applies while checking a prefix, in standalone prefix setup, and on hosts without a folder picker.

The empty repository popup keeps the same popover surface and padding as a populated selector, with wrapping text
that explains how to add a repository; its message is not a selectable repository. On hosts with a folder dialog,
"Add Repository…" stays below both empty and populated lists in a footer separated by a border. Only the repository
list scrolls. The full-width, left-aligned ghost button uses the compact 24px `xs` size, small text and a plus icon;
it is a separate Tab stop outside the listbox, activated by Enter or Space. Escape returns focus to the selector.
The existing adjacent folder button remains another entry point to the same folder dialog and validation flow.

### Looks
Settings → Appearance → Look picks the look of every window of the app: Default, Classic or IDE
(`appSettings.look`). `useTheme` sets it as `data-look` on the root before the first render and on every change; a view
of the IDE always shows the IDE look, since `startAirPage` reports its host (`setLookHost`) before the main of the page
and `shownLook` resolves the setting ([Settings](../../openspec/specs/repository/settings/spec.md)). The colours stay
the theme's: a look is the density and the surfaces only.

- **Tokens per look.** A density or a surface is a token with its classic value on `:root` and its IDE value under
  `[data-look="ide"]`; a component names the token once.
- **The `ide:` variant** (`@custom-variant ide` of `src/index.css`) is only for a structural swap: a ring versus a
  divider, pills versus tabs, a head shown versus `sr-only`, the arrow of a tooltip. Never an `ide:` twin of a utility,
  which a caller's class could not beat through `cn`. Where both sides of a swap are sets of utilities (a joined
  `ToggleGroup`: one outlined row in the classic look, the segmented control of IntelliJ in the IDE look), the classic
  side is `not-ide:`, so neither beats the other by the order of the stylesheet.
- **The controls** of `src/components/ui/*` name the tokens of the look: a `Card` (`--bd-card-*`), an alert
  (`--bd-alert-y`, a box versus a strip), a badge (`--bd-chip-*`), a key cap (`--bd-kbd-*`), a field
  (`border-field-border`), the hover and the press of an outline and a secondary button (`outline-hover`,
  `secondary-hover`: solid in the classic look), a tooltip (`--bd-tooltip-*`), a menu (`--bd-popup-*`, `--bd-menu-*`;
  `--menu-separator` and `--menu-shadow` are the look's too), the stroke and the colour of an icon (`--bd-icon-stroke`,
  `--icon-foreground`: the colour of its text in the classic look, the muted icon colour of IntelliJ in the IDE look).
  Structural swaps of the controls: a popup zooms and fades in the classic look and opens at once in the IDE look
  (`POPUP_MOTION` of `src/lib/popup-motion.ts`, all `not-ide:`, with the fade of expanded content and of the rows of a
  list), the check of a menu item after its text (classic) or in a slot before it (IDE), the shortcut of a menu item in
  key caps (classic) or as text (IDE), the hover delays (300 ms of a hover popover and a status of a row in the classic
  look, the 500 ms of IntelliJ in the IDE look: `useRowTooltipDelay`). `MenuItems` shows every icon of a menu in the
  classic look and only those of the landmark actions in the IDE look (`menuIcon`).
- **The branch table** and the tables of the kept branches name the row tokens: the height of the controls of a row
  (`--bd-row-control-h`), the gap of its parts, the words of its Status cell (`--bd-row-text`), the padding of a cell
  (`--bd-cell-x`, `--bd-actions-start`, `--bd-tree-end`), the inset of a table in its card (`--bd-table-*`), the bar of
  the filter (`--bd-bar-*`); the gap between the cards of the window (`--bd-card-gap`). The column heads are a
  structural swap: shown in the classic look, with the selection bar in their place while branches are selected, for
  a screen reader only in the IDE look (`ide:sr-only`; `useShownLook` puts the selection bar), the help of the graph
  after the head "Branch Name" in the classic look and in the filter bar in the IDE look. The IDE look right-aligns the
  state and the push in their tracks (`ide:justify-end`). The toggle of a row is the folder button (classic) or the
  branch icon that turns into a chevron (IDE), the name of a branch `--bd-row-name-text`, the tint of an expanded row
  `--bd-open-row`; the active row is highlighted (`aria-selected`) only in the IDE look. A status chip shows its icon
  (classic) or the stripe of its tone (IDE, `StatusChip` `stripe`); an issue row its dot or its folder.
- **The window** names the window tokens: the views on the canvas with a margin in the classic look, edge to edge on
  the card colour in the IDE look (`--bd-view-bg`, `--bd-canvas-*`, `--bd-island-gap*`), the gaps of the title bar
  (`--bd-title-*`), the head of a view (`--bd-view-head-*`), the header of a collapsible card (`--bd-section-*`), a row of
  a list of pull requests (`--bd-list-row-*`). Structural swaps: the views as pills (classic) or underline tabs (IDE),
  Sync with its label (classic) or the icon alone (IDE), Activity beside the landing indicator (classic) or after Sync
  (IDE), the icons of lucide (classic) or of the IntelliJ New UI (IDE, `PlatformIcons.tsx`), filter chips apart or
  segmented, the toolbar dividers and the hairline under the title bar only in the IDE look, What Landed as an island
  above the branches (classic) or a group at the top of the branch card (IDE), Your Turn and Waiting for You as the
  other islands (classic) or in the warning tone (IDE) (`useShownLook` where the swap is a prop).
- **Default** is the classic look in the app: the window of 1.46, with the functions both looks share since (Landing's
  Now section, the toast panel, Expand all and Collapse all, Review Changes in a row, the count of the commits beside
  the name and of the branches in the view switcher, the review title bar that drops its labels when narrow); a view of
  the IDE shows the IDE look, the layout of 1.47.

### Palette

`src/index.css` holds the IntelliJ Islands values (`ManyIslandsLight.theme.json`, `ManyIslandsDark.theme.json`), each
with its IntelliJ key in a comment:

| Token | Light | Dark | IntelliJ key |
| --- | --- | --- | --- |
| `--canvas` | `#E9EAEE` | `#26282C` | `MainWindow.background` |
| `--card`, `--background` | `#FFFFFF` | `#191A1C` | `ToolWindow.background`, the island |
| `--popover` | `#FFFFFF` | `#26282C` | `Popup.background` |
| `--foreground` | `#000000` | `#D1D3D9` | text-default |
| `--muted-foreground` | `#5F6269` | `#9FA2A8` | muted text |
| `--border` | `#E9EAEE` | `#33353B` | `*.separatorColor` |
| `--input` | `#D1D3D9` | `#40434A` | `Component.borderColor` |
| `--primary` | `#3871E1` | `#71A1FE` | `Button.default`; the dark-theme link |
| `--success` | `#338555` | `#6DB083` | success text |
| `--warning` | `#A56906` | `#D59637` | warning text |
| `--warning-surface` | `#FFF6E9` (14% lifted `--warning`) | `#2E281E` (11% `--warning`) | `FileColor.Yellow` / `yellow-160` (light), `yellow-20` (dark) |
| `--destructive` | `#C54E58` | `#F57E84` | error text |
| `--info` | `#8250DF` | `#AB7DF8` | none: GitHub's merged violet |

- **`muted`, `secondary` and `accent`** are one translucent tint of the foreground, 5% in light and 7% in dark
  (`--bd-tint`), as the IntelliJ hovers are (`#00000008` on a list, `#00000012` on a toolbar) and as the JetBrains genui
  mapping does. One hover then reads on a white island and on the canvas.
- **The accent** is one token, `--primary` in `src/index.css`, with no choice in the app: `Button.default` `#3871E1`
  of ManyIslandsLight in light (white text), the dark-theme link `#71A1FE` in dark (dark text). `--ring` follows it.
- Contrast on the island: `primary` 4.6:1 with white text, the status colours 4.5:1 and more, muted text 6.1:1
  (light) and 6.8:1 (dark).

### Radius scale

The Rhea preset derives all radii from `--radius` through the multipliers in the `@theme inline` block of
`src/index.css`. `--radius` is `0.25rem`:

| Utility | Multiplier | Value | Used by | Islands counterpart |
| --- | --- | --- | --- | --- |
| `rounded-4xl`, capped at 24px | 2.6× | 10.4px | `Card`, `Dialog` | `Island.arc` 20, a 10px radius |
| `rounded-3xl` | 2.2× | 8.8px | `Popover`, `Tooltip`, menu | popup |
| `rounded-2xl` | 1.8× | 7.2px | button, input, select, badge, status chip, toast | `Button.arc` 8, a 4px radius |
| `rounded-xl` | 1.4× | 5.6px | menu items | `Banner.arc` 12, a 6px radius |
| `rounded-lg` | 1× | 4px | `kbd`, inner panels in app code | `Component.arc` 8, a 4px radius |

Rows are the shadcn utilities. Islands arcs are diameters, so an arc of 20 is a 10px radius.

### Diffs

A diff ([Diff View](diff-view.md)) looks as IntelliJ's diff in Islands Light and Islands Dark, unless a difference
below has its reason. It renders in the light DOM with the classes of `src/components/diff/diff-view.css`, on the
`--diff-*` tokens of `src/index.css`, which are the values of IntelliJ's schemes (`expUI_lightScheme.xml`,
`IslandSchemeDark.xml` and its parent Darcula in `DefaultColorSchemesManager.xml`):

- **Types.** IntelliJ's diff keys: inserted green, deleted grey, modified blue, conflict red. The pale form of each is
  the colour mixed 0.6 with the editor background (`TextDiffTypeImpl.getIgnoredColor`); the tokens hold the computed
  values. Split colours a block by its type on both sides, and each inner range by its own type
  (`SimpleDiffChangeUi`). The empty side of an inserted or a deleted range is a bar 2 px wide, one line high, that
  takes no width (`DiffEmptyHighlighterRenderer`). Unified and Inline colour a deleted line grey and an inserted line
  green, their words likewise (`DiffDrawUtil.createUnifiedChunkHighlighters`). A merge colours a block by its kind; a
  resolved conflict has no background, and a dotted line (2 px on, 2 px off) above and below it.
- **Pale and full.** A block with inner ranges, also an empty list of them, has pale lines and full words; a block
  without inner ranges has full lines; a whitespace-only block is pale with nothing strong.
- **Quiet.** Our own, with no precedent in IntelliJ: `--diff-quiet` is the colour of a line the marks of the diff
  call quiet (it changed in its formatting alone, [Quiet Changes](../../openspec/specs/commit/quiet-changes/spec.md)),
  and of the note before such lines, which reads as their first row. One colour whatever the type of the line: Inline
  shows such a line once, where it is neither inserted nor deleted, and Unified and Split play both its forms down
  alike. It is a faint sand (light `#f5f1e6`, dark `#2a2820`), weaker than the pale form of every type and no hue of
  one: grey is a deleted line, green an inserted one, blue a modified one, and the paler grey the eye would expect
  of "nothing here" cannot be told from a deleted line of Inline. The text of a quiet line is not dimmed: a reader
  opens such lines to check the mark. `--diff-line-number-changed` is 4.4:1 on it in the light theme and 6.5:1 in
  the dark one. Never a `dark:` variant: the token has a value per theme.
- **A renamed name.** The name at a site of a rename of the marks is no change to read word by word, so it has no
  colour of a change and no token of its own: the quiet colour a step nearer the text (`--diff-quiet` with 12% of
  `--foreground`), which shows on a quiet line and on the pale form of every type, and a dotted line along its
  lower edge (`--foreground` at 60%, 2 px on and 2 px off), which no changed range has, so the mark does not rest
  on its colour. The line is a layer of the background, never a text decoration: the syntax underlines a
  reassigned variable (`tu`), a name a change often renames, and both lines show then. The old name that the row of
  a pair of Inline strikes through before the new one has the same colour, without the dotted line: the strike says
  which of the two it is. A hit of the find keeps its own colour on a name.
- **Moved.** Our own too: `--diff-moved` is the colour of a line that moved within its file, where it left and
  where it stands now, and of the note at each end; `--diff-moved-pale` (the colour mixed 0.6 with the editor
  background, as the pale form of a type) the colour of a line of a move that was edited on the way, its edited words
  in the full colour: the rule of pale and full, in a colour of its own. Both ends have the one colour, since they
  are the same lines; their line numbers and their notes tell them apart. It is a violet (light `#e4d1f7` and
  `#f4edfc`, dark `#43345a` and `#2a2435`): the one hue no line of a diff has (green inserted, grey deleted, blue
  modified, red conflict, sand quiet, amber a hit of the find), as far from each of them as they are from each other
  to an eye that sees colour (5 to 12 in OKLab × 100 in the light theme, 8 to 11 in the dark one). A violet and a
  blue of one lightness are one colour to red-green colour blindness (1.0 to 1.5 from the modified blue of the light
  theme), and no pastel hue is free of that for every eye, so the colour is not the only sign: a rail 2 px wide
  runs down the start of the lines of a move and of its notes (`--diff-moved` with 55% of `--foreground`, 6.6:1 on
  the line in the light theme, 3.5:1 in the dark one), which no other line has, and the note says the words. The
  words of the note are `--foreground` at 80% into the colour (13:1 light, 5.7:1 dark): the muted words of other
  notes are 3.5:1 on it. `--diff-line-number-changed` is 3.5:1 on the full colour in the light theme and 5.0:1 in
  the dark one. The row a jump between the ends lands on has a ring of `--ring` that fades (it stays under reduced
  motion).
- **Gutter.** The colour of a line fills its line number as well (`DiffLineMarkerRenderer`): no bar beside the code.
  The line numbers are a point smaller than the code, 12 px, in `LINE_NUMBERS_COLOR` (`--diff-line-number`). The
  number of a changed line is our own, `--diff-line-number-changed`: `LINE_NUMBERS_COLOR` is made for the editor
  background and is lost on the colour of a line (1.4:1 on a deleted line of the light scheme, 1.1:1 and 1.04:1 on a
  deleted and a modified line of the dark one, where the number of a deleted row of Inline could not be read); the
  token is at least 3:1 against every line colour of its scheme, pale or full.
- **Folds.** `DIFF_SEPARATORS_BACKGROUND`, with a 1-px line of `DIFF_SEPARATOR_WAVE` above and below the row. IntelliJ
  draws a squiggle across the middle; the text of our fold stands there, so the lines go to the edges.
- **Selection and find.** `SELECTION_BACKGROUND` for a selection and for the current hit, as IntelliJ's find selects
  it; `TEXT_SEARCH_RESULT_ATTRIBUTES` for the other hits, with the 1-px box of Islands Dark.
- **Kept apart from IntelliJ** ([Diff View](diff-view.md)): Split aligns its sides with filler rows instead of the
  24-px curved divider, and its sides have a 1-px divider.
- **File cards** of a review ([Diff View](diff-view.md), "File cards") lie on the canvas as islands do, in both themes
  (`--diff-card-gap`); their border is an opaque ring, `--foreground` 8% into the canvas (`--diff-card-border`). The
  header of a file is a band between the card and the canvas (`--diff-file-header`, the card with 60% of the canvas),
  one formula for both themes, the ring's line under it; a header stuck over the rows of its file casts the one
  shadow of an island, the exception of decision 4, `--foreground` 12% in the light theme and black at 55% in the dark
  (a shadow of the light text colour lit the rows up). The ticks of the map of the files beside them are `--foreground`
  26% into the canvas (`--diff-map-tick`), a step 55% (`--diff-map-step`), one formula for both themes, since
  `--border` is the canvas itself in the light theme.
- **The words of a review are islands too**: the overview at the top of the diffs and the opening of each step are
  cards of prose (`.dv-prose`: the card colour, the ring and the radius of a file card), never text on the gap
  between the cards, so a chip of code and a Look closely callout in them have a surface, as the rule below asks. The
  column of the diffs is one canvas: the bar of the step above it lies on it (`bg-canvas`), the overview keeps its
  card while the diffs load. A white band of the bar over a canvas of text read as a block sawn in two.
- **Inline strikes its deleted parts through**, still grey and still left out of a copy. Inline, the default layout
  ([Diff View](diff-view.md), "The row model"), has no precedent in
  IntelliJ: it puts the deleted run beside the inserted one in one line, where only the colour would tell them apart.
  A strikethrough is the convention of tracked changes, it matches the icon of the mode, and it does not depend on
  telling colours apart. Split and Unified show each side on its own line, as IntelliJ does, without it.
- **Font.** JetBrains Mono at 13 px, its real italic faces for the italic of the schemes; the row height comes from
  the font metrics and the zoom: the size of the IntelliJ editor and of the UI text beside it, at the cost of about
  8% of the columns of a split view.
- **Ligatures** are on by default, with a switch in Settings → Diffs. IntelliJ has them off by default
  (Settings → Editor → Font → Enable ligatures); on is the user's choice. It is safe in a diff: a ligature of
  JetBrains Mono keeps the width of its cells, so the arithmetic of the layout and the wraps holds; and the bound of
  a changed range inside a ligature splits the text run, so a changed character inside `!=` or `->` stays visible as
  a character of its own. `tests/e2e/commit-files/diff-font.spec.ts` measures both, `!=` to `!==` included.

The syntax colours are the IntelliJ editor schemes: the `--syntax-*` tokens of `src/index.css`, by the roles of
`src/lib/diff/islands-themes.ts`.

### Key Decisions

1. **Decision**: Change one token, `--radius`, and never radius classes in `src/components/ui/*`.
   **Rationale**: The scale stays proportional across all components and survives `shadcn add --overwrite`. The
   `// local customisation` list in the ui files does not grow.

2. **Decision**: Accept controls at about 7px instead of the 4px of IntelliJ buttons.
   **Rationale**: Matching IntelliJ exactly would need per-component overrides. A consistent scale matters more than
   pixel parity.

3. **Decision**: The canvas is its own token, `--canvas`, and `muted` is a translucent tint.
   **Rationale**: The IntelliJ canvas is darker than any hover on an island. A solid `muted` equal to the canvas would
   make every ghost hover on the canvas invisible and every row hover heavy. Changing `--background` instead would turn
   the fields grey.

4. **Decision**: No `Card` shadow, only the ring (`card.tsx` is locally customised).
   **Rationale**: Islands has no shadow; an island stands out by the contrast of `#E9EAEE` and white. The faint
   `ring-foreground/5` reads as a soft edge, not a line, and it keeps islands distinct in dark mode.
   **Exception**: the sticky header of a file card in a review casts a shadow while the rows of its file scroll under
   it (`--diff-header-shadow`, `--foreground` 12%, black at 55% in the dark theme): it lies over content that goes on below it, which no island does,
   and only the shadow tells a stuck header from one in its place.

5. **Decision**: The exact IntelliJ greys, not a stock base colour.
   **Rationale**: `zinc` is close in lightness and chroma but warmer (hue 286 instead of 265); next to the IDE the
   difference shows. The values are tokens either way, so the ui files don't change.

6. **Decision**: The IntelliJ blue is the one primary, and `info` is violet.
   **Rationale**: One accent as in Islands, readable with white text, and no longer the hue of `success`. Blue would
   have collided with the old blue `info` (merged, landed), so `info` takes the violet GitHub uses for merged.

### Rules for UI changes

- **A new top-level block is a `Card`**:
  - use `gap-0 py-0` with your own padding, `px-4 py-2.5 sm:px-6` for a header row (40px, an IntelliJ tool window
    header), as in `UnassignedCommitListCard`;
  - for a collapsible section, use `CollapsibleCard`;
  - never put a `bg-muted` or `bg-background` div directly on the canvas, because it vanishes into or clashes with the
    window.
- **Every window's top row is its title bar** (`WindowTitleBar`, [Title Bar](../../openspec/specs/repository/title-bar/spec.md)),
  on the canvas, never an island: on the left where the user is (the repository, the stack and the robot that lands
  it while it runs, the list and the commit, the request), on the right the view of the window (Inline/Unified/Split) and the actions on its object (`ActionButton`).
  An option set of the row (the scopes of the stack bar) is a `ToggleGroup`, as the shadcn rule for 2 to 7 choices
  asks, so it reads as a control. A
  sub-window is a `WindowPage`: the row, the islands, the footer with the position and the keys only. A preview dialog
  keeps its actions in its footer. A review is a window, never a dialog: a review is a task of minutes beside the
  branch table, a dialog would cover it; a preview is a glance (Quick Look), a dialog. The actions on the object are in
  the row in every review window, the decisions on a pull request (Request Changes…, Approve and Safe Push…, Approve)
  too: what the window is for stays in one place in each tab, as the branch review's push and Safe Push do. The
  Inline/Unified/Split toggle is in the header of the block whose diffs it switches: the title bar of a window that
  is its diffs (the branch and the commit review), the end of the tabs of the pull request review, where it shows
  only with the changes and leaves the row to the decisions.
- **Flat IDE surfaces & Air `html-kit.js` (`src/lib/html-kit.ts`, `src/platform/air/vendor/`):** Both the desktop app and
  the Air IDE page load Air's `html-kit.js` inside `@layer air-kit` (between Tailwind's `base` and `components`/`utilities`
  layers) while keeping root `html` at `16px` so Tailwind `rem` scales and `@container` breakpoints stay exact. Top-level
  `Card` blocks, `Alert` bars, headers (`WindowTitleBar` with `.ide-header`), and filter bars (`BranchFilterBar` with
  `.ide-bar`) sit flush edge-to-edge separated by hairline `--divider` borders instead of floating rounded card islands;
  main scrollers fill their height with `bg-card`, `Badge` uses `.ide-chip`, and controls read `html-kit.js` tokens
  (`--control-bg`, `--button-bg`, `--button-border`, `--action-hover`, `--action-pressed`, `--selection-bg`,
  `--selection-fg`). `scripts/sync-html-kit.mjs` (`pnpm sync:html-kit`) copies `html-kit.js` and `ide-style-variables.js`
  from `ultimate` until `html-kit.js` is extracted into its own standalone package.
- **Several toasts are one panel (`ToastStack` of `src/components/ui/toast.tsx`):** the open toasts are its rows, the
  newest at the bottom, with a `divider` between them. One toast shows whole: the newest, or the one the user opened.
  Each other toast is folded to one line of its icon, title and close button (`data-folded`), and a click on the line
  opens it. So three toasts take the room of one and two lines in a short tool window of the IDE. A hover only pauses
  their time. The viewport scrolls a panel taller than the window (`max-h-dvh`).
- **An option set is the stock `ToggleGroup`** (`src/components/ui/toggle-group.tsx`), as the shadcn rule for 2 to 7
  choices asks: the views of the main window, the layouts of a diff (Inline · Unified · Split, the default first) and the scopes of the
  stack bar of a review (`outline`, `sm`, `spacing={0}`, `.segmented`), the chips of a filter of a list (`FilterChips`: the state chips of the branch table, the kinds of
  Activity, the owners of the files of a review; `spacing={0}`, `.segmented`, wrapping). Joined outline groups sit on
  `bg-control`, and the chosen item uses `html-kit.js` selection tokens (`bg-selection text-selection-foreground`). `ChoiceChip` stays for a chip that
  puts a name into an input (Move to…, the AI suggestions).
- **Window buttons** are the platform's, never a generic set: Windows' caption buttons (46×40, Segoe Fluent), GNOME's
  and KDE's as IntelliJ draws them (a 47×40 cell, its icons; the `window-button-*` tokens of `src/index.css` are their
  colours, the one exception to the semantic palette), in the order and on the sides of the desktop's layout; they dim
  in an inactive window. A Linux window is rounded as the desktop's are (12px GNOME, 8px KDE): GTK draws the shadow
  around that radius, the page clips its canvas to it (`data-window-rounded`), square when maximized, tiled or
  fullscreen.
- **A file is the same object everywhere**: its row gives the width to its name (no hover-only button reserving room,
  the owner in the hover), and its actions are one builder (`fileMenuItems`) behind the right click of every row and
  header that shows a file (one menu each, never around a diff), and ⌘C on a focused row.
- **Don't recolour a top-level `Card` or `Alert`** with `bg-muted`. A `bg-muted` override makes the island invisible on the
  canvas.
- **Nested panels inside a card** use `rounded-lg` (4px): `InfoCard`, code boxes, diff frames and warning boxes.
  `rounded-xl` is the most they get. They must stay visibly less round than the 10px island around them.
  - A section with a header inside an island (the conflict viewer and the amend preview in the expanded row) is a
    `NestedPanel` (`src/components/shared/NestedPanel.tsx`): `rounded-lg border border-border bg-card`, without the ring
    and the shadow of a `Card`, its optional header a `SectionCardHeader` row. Never a `Card` inside a `Card`.
  - A section shown both in the row and as a sub-window page is a `SectionPanel`: a `NestedPanel` in the row, a `Card`
    island on the page (`island`).
- **Never hardcode a radius** (`rounded-[12px]`, `rounded-md` on a card). To change the overall feel, change `--radius`
  and check every component.
- **Colours** use semantic tokens only, as in the Code Style section of `AGENTS.md`.
- **A colour means one thing** (statuses, chips, badges, callouts, their icons):
  - `info` (violet): already in the baseline: merged, landed, integrated;
  - `success`: approved, passed, clean;
  - `warning`: attention without a failure: blocked, outdated, a push that drops remote commits;
  - `destructive`: a failure or a conflict;
  - `primary` (blue): the user's actions and selection: Sync, the icon of a routine push, a selected or drop-target row.
    An action that repeats on every row colours only its icon, so a fully coloured label means "look here"; the folder
    icons are neutral;
  - neutral (a `secondary` badge, muted text): a count or a routine state, such as the `SectionCardHeader` count;
  - one fact gets one colour in a row: the node of a branch has the colour of its next step, so its pull request chip
    colours only its icon and its number is neutral.
- **The normal state is quiet**: a state that needs no action shows nothing in a list (a branch up to date with its
  remote has no status text and no push), so the states that need the user stand out; a surface of details (the
  branch preview) still says it. A count under a column head is a number, right-aligned in tabular figures (Commits),
  not "2 commits" on every row; a sentence keeps the words (a tooltip, a toast).
- **A note inside a form, a popover or a panel is a `Callout`** (`src/components/shared/Callout.tsx`), never a
  hand-rolled tinted box:
  - `tone` is `info`, `success`, `warning` or `destructive`; the box is `rounded-lg border-<tone>/20 bg-<tone>/10 p-3`;
  - a `size-4` lead icon (the tone's icon, or `icon` for a concept such as `FileDiffIcon`), the `title` in the tone's
    colour, muted details as children; a one-sentence callout passes only the `title`.
- **The state of a whole block is an `Alert`**: the repository path error, a branch that failed to sync or is blocked,
  the empty window. Its `destructive` variant is tinted like `success`, `warning` and `info`; call sites add no colour
  overrides.
- **Code inside a sentence is an `InlineCode`** (`src/components/shared/InlineCode.tsx`; in a body the spans Rust
  found, `CodeText`): a name the grammar found only in the code font, a span in backticks or of tokens Rust joined (`CodeSpan.joined`) a chip of
  `bg-muted` whose halo (`ring-2 ring-muted`) takes no width, so the punctuation around it keeps its place; at
  the size of its text: JetBrains Mono has the x-height and cap height of Inter (0.55 and 0.73 em), so the same size is
  the same height, and a smaller one only shrinks the code: a code name in a row of `text-sm` is `text-sm` too. Code
  breaks only after `/` (not inside `//`) and before dotted names, except a chain of short final extensions such as
  `.spec.md` or `.tar.gz` (`BreakableCode`; a name set apart, too long for its line, at its camelCase humps), never
  inside a word, and the punctuation
  that touches it stays on its line (`CodeGlue`: a link of code is a button, an atomic inline a line breaks around).
  A command on its own line is a `pre` block (`rounded-md bg-muted px-3 py-2 font-mono text-sm`), which preserves its
  lines and shows word changes in the review.
- **The focus is one look, the `bd-focus` token** (`src/index.css`): a solid 2px outline of the ring colour, 2px off
  the box, in every window and on every focusable element, so "where the keys are" reads the same in the main window,
  a review and Settings. It is drawn under the state variant of the caller (`focus-visible:bd-focus`,
  `group-focus-visible/tree-item:bd-focus`, `focus-visible:after:bd-focus`, `focus-within:bd-focus`); `bd-focus-inset`
  only moves it inside the box (`--bd-focus-offset`, not inherited, so a button of an inset row keeps its outline
  outside). Where each element draws it:
  - inside text or a line (a link of a story, a title of the contents, a toggle of a fold, a button, a chip): outside
    its rounded box;
  - a row of a list or a tree, which holds the selection or opens what it names (a branch row, the files and the
    commits of the rail of a pull request, a review request, a file mark, a ranked row of Landing), a header of a card
    (with the corners of the card), a vertical tab, an item of a joined toggle group: inside, so the rows around keep
    their place and no `overflow` cuts it;
  - a field (input, textarea, select, combobox, input group): inside, so its border becomes a 2px border of the ring
    colour; an invalid field draws it in the destructive colour (`[--bd-focus-color:var(--destructive)]`);
  - a list whose keys move an active option (`aria-activedescendant`, the commits of a range review): on that option;
    a list without arrows (the commit table of a branch): on the list itself.

  **Why an outline of the ring colour**: the old halo (`ring-ring/30`) stood at about 1.5:1 against the card and 1.4:1
  on a selected row, below the 3:1 of WCAG 1.4.11; the solid ring colour is about 4.5:1 on the card and 3.7:1 on a
  selected row (more in the dark theme). An outline, not a `box-shadow` ring: Windows' forced colors keeps it, it
  follows the radius, and it never mixes with the rings of a card, of an invalid field or of a drop target.

  **Focus, hover and selection are three marks**: the outline is the focus only, `bg-muted` the hover, `bg-primary/15`
  the selection; a focused row has no tint of its own, so the row under the pointer and the row of the keys never
  look the same. A menu, the options of a combobox and the symbol chooser are the exception: the pointer and the keys
  share one highlight there (`focus:bg-selection` / `focus:text-selection-foreground` in menus, `focus:bg-accent` and
  `data-highlighted` in comboboxes and symbol choosers), as in every menu. A drop target is dashed
  (`outline-dashed outline-primary`), never the solid outline of the focus. The block a mark of a section showed in
  the story is tinted (`animate-story-highlight`, the warning colour fading), never outlined like a focus.

  `pnpm lint:arch` (`focus-ring`) refuses a ring, an outline or a shadow under a focus variant and the ring colour
  anywhere; `focus-visible:outline-none` passes, and beside the token it wins (Tailwind sorts it later), so an element
  has one or the other. A description that opens on hover opens on the focus from the keyboard too (the mark of a
  story, a row's card by `I`).
- **A disclosure is a `Disclosure`** (`src/components/shared/Disclosure.tsx`): a chevron before its title at the size of
  the text around it, the content opening below, so it grows downward; a folded part of a body, a commit that follows
  a step up, what the overview folds. The folded parts of a body are one line, one chevron ("More: The cause, Tests"),
  each name a toggle; an opened part is headed by its label as the toggle that folds it.
- **Help of a section is a `HelpPopover` right after its title** (`src/components/shared/HelpPopover.tsx`), as the
  context help of IntelliJ: after the title, its count and note, never among the actions, where it reads as one more
  command and its popup hangs over the card edge:
  - the trigger is an `InfoIcon` (`size-3.5`, `cursor-help`) button, so never inside another button:
    `SectionCardHeader` and `CollapsibleCard` take it as `help`; `CollapsibleCard` keeps it outside its toggle, whose
    `::after` covers the rest of the row (one button, one tab stop, the whole row toggles);
  - the popup is `w-80 p-3 text-xs`, `align="start"`; it starts with a `PopoverTitle` (`text-sm`, the section's name
    as its title reads: "Archived Branches") and an optional muted `PopoverDescription` line, then 1–3 short
    paragraphs; `HelpSection` (a `PopoverSectionTitle` head) only for a second kind of content, `HelpList` for a list,
    `HelpKeys` for keys (a `dl` grid, `KbdGroup` beside the label, "Click" as text, modifiers from `@/lib/platform`);
  - a trigger of its own (the AI toggle) uses `HelpPopoverContent` with the same title; a failure titles it in
    `destructive`.
- **A popover is one anatomy**: a `PopoverTitle` (`text-sm`), the sections under a `PopoverSectionTitle` (muted
  `text-xs font-medium`: help, the Activity days, the Robots groups), a footer after `border-t border-border pt-3`.
- **A collapsible card leads with its chevron** (`ChevronRightIcon`, turning 90° open), as every disclosure of the
  app (the stack chip, the file rows, the groups of a form); `CollapsibleCard` draws it, its callers don't.
- **A dialog is a `PreviewDialogFrame`** (`src/components/shared/PreviewDialogFrame.tsx`): a header with a visible
  `text-base` title, a body that alone scrolls, a footer of key hints and `xs` buttons. `width` is `sm` for a picker,
  `md` for a question or a help text, `form` for a form with a text field and several actions (the pull request),
  `lg` (default) for a preview. Its one column is the dialog's width (`minmax(0,1fr)`), so no row widens it past the
  card; a footer that doesn't fit wraps, a text `start` beside the actions first. Escape is a key hint (`Esc Close`),
  not a button.
- **A form below a row is an `InlineForm`** (`src/components/shared/InlineForm.tsx`, `InlineInputDialog` for one input):
  - a visible `text-sm font-medium` title and, only where it adds something, a muted description;
  - the content is at most `max-w-3xl`, an input `max-w-md`; Cancel and the submit are `xs` buttons, the submit of a
    delete `destructive`;
  - a confirmation without an input passes `focusSubmit`, so Enter confirms;
  - the action runs through `withRowProgress` in `src/stores/inline-row-action.ts` (the action toasts its outcome, with
    Undo or of what it did, an error through `notifyError`), as an operation the form started (`inlineSurface`,
    [Running Operations](operations.md)): the progress row with its busy state while it runs, the form again with its
    input after a failure of a form with an input (`keepFormOnFailure`), and of every form after a wait for the lock
    that Stop Waiting stopped (`stopped`, nothing changed);
  - closing gives the focus back to the opener, or to the row (`BranchRowElement` is focusable).
- **Type sizes** come from the scale in `src/index.css`, one role per step. No arbitrary sizes (`text-[13px]`,
  `text-[10px]`, `text-[0.875em]`):
  - `text-xs` (12/16px): meta lines, column headers, key hints, help popovers;
  - `text-sm` (13/20px, the IntelliJ UI font size): rows, controls, labels, short text, the commit subjects of the
    lists and the commit card of a row's mark (`CommitCard`, its body `CommitBodyView` at the size `card`);
  - `text-md` (14/22px): reading text, the commit bodies of the commit and branch previews and the description of a
    pull request in its overview (`CommitBodyView` at the size `reading`), at most `max-w-prose` wide (65ch, about 80
    characters), and the document of a review (its overview, the opening of a step: a `ReadingColumn`), whose story's
    lead is a step larger (`text-base`). 13px suits a row label, not paragraphs a user reads;
  - `text-base` (16/24px): dialog titles, also the subject in the commit preview header, the branch name in the
    branch preview header and the title of a pull request in its review (`font-medium`, as the subject of a commit
    preview); a commit as the heading of what follows it (`CommitHeader` `heading` in `CommitCard`: a commit of the
    branch preview) is `text-md`, never smaller than its body. One header names a commit everywhere, its size by its
    place (`CommitHeader`: `compact` the subject line alone of a row of a sidebar, `CommitRow`; `row`, `card`,
    `heading`, `document`, `title`), the "⋯" of the commit at the end of its meta line. Island titles are `text-sm font-semibold` (`SectionCardHeader`). The one exception is the Welcome card title,
    `text-base font-semibold`: it greets once, above an otherwise empty window, so it is the size of a dialog title,
    never `text-lg`.
  - `text-lg` (18/28px) only for the headline of the document of a review and the subject of the commit a review shows
    alone (`CommitHeader` `document`): one step above the titles of its openings (`text-base font-semibold`); What
    Changes, its file names and its section headings are `text-sm font-semibold`, never weaker or larger inside a file;
    the directory of a file is muted. Its open parts and labels are `font-semibold`, and the steps of its contents
    `font-medium`, at the `text-md` of its prose; its facts and meta lines are `text-xs` muted.
- **Reading column**: prose a person reads in a wide pane (the overview of a review, the opening of a step) is a
  `ReadingColumn` (`src/components/shared/ReadingColumn.tsx`): one measure,
  `max-w-measure` (`--container-measure`, 65ch of `text-md`, about 80 characters), in the middle of its pane, its
  lines wrapped to avoid a short last one (`text-pretty`). Every block in it fills it and sets no width of its own,
  so headings, paragraphs and their facts end at one edge; a number or a bar hangs in the gutter (`-ml-*`), so the
  text keeps the edge. A column pressed to the left of a wide card with a second, narrower measure inside it reads
  as a third of the screen with ragged edges. In What Changes, file sections sit behind a muted quote line
  (`border-l-2 border-border pl-3`), with addition and removal bars on that same line. Dialogs, popovers and cards
  measure themselves.
  - A custom step takes a t-shirt name (`text-md`): `cn` (tailwind-merge) merges any other `text-*` class as a colour
    and drops it next to `text-foreground` (`src/lib/type-scale.test.ts`). A size outside the scale is a `bd-` utility
    (`bd-window-control-glyph`, the 10px Windows caption glyph; `bd-avatar-initials`, the initials in a 20px avatar
    circle).
- **Fonts**: Inter for text, JetBrains Mono for `font-mono` (hashes, paths, code) and never for the words around
  code: "New API: getRightEdgeLineEnds" sets the name in the code font and its label in Inter. `calt` is off so `->`
  stays two characters; `body` is `antialiased`. JetBrains Mono, not the system `ui-monospace`: it is the same on every platform,
  matches Inter's metrics (SF Mono is 4% lower and exists only on macOS), and is the font of the IntelliJ editor the
  code comes from.
- **Density** is the density of the look ("Looks" above):
  - a branch row is 36px in the classic look, 26px in the IDE look: every cell of the branch tables has the vertical
    padding `--bd-cell-y` (6px, 2px), which the lanes of the graph and the family guide span (`StackLanes`,
    `FamilyGuide`);
  - the rows of the branch table and of the kept branches (Unapplied, Archived: `KeptBranchTable`, `bd-branch-rows`):
    in the classic look a divider between them and the column heads shown; in the IDE look IntelliJ tree rows, no line
    between them, a highlight with rounded ends on hover and selection, the column heads for screen readers only
    (`sr-only`), the table inset by `px-1.5 py-1`. The lists inside a row keep `divide-y`;
  - a two-line commit row is 50px (`bd-padding-list-item`, `py-1.5`, the subject 2px above the meta line);
  - island header rows are 40px; the table header is `text-xs font-medium text-muted-foreground` without a fill;
  - the name cell starts its lane column at 1.25rem, so a lane-0 node lines up with the header text; every other cell
    keeps `px-6` or `px-4`.
- **Menus** (`context-menu.tsx`, `dropdown-menu.tsx`, `menubar.tsx`, `MenuItems.tsx`): in the classic look the shadcn
  menu of 1.46: `rounded-2xl`, a ring of the card, `shadow-lg`, `p-1`, 28px items with `focus:bg-accent`, an icon on
  every item and on a submenu, the check after the text, key caps for the shortcuts, separators from edge to edge, a zoom
  in and out. In the IDE look the IntelliJ popup: `rounded-3xl` (8 px), `ring-popup-border`, `shadow-menu`, `p-1.5`
  padding, 26px `rounded-lg` items with `focus:bg-selection focus:text-selection-foreground`, `16px`
  `text-icon-foreground` (`#6C707E` light / `#CED0D6` dark) leading icons of 1.5 stroke (1 px at 16×16) shown only on
  landmark actions (never on submenus) with a reserved icon column whenever any item in that menu level has a shown icon
  or checkmark, the check in a slot before the text, inset `bg-menu-separator` dividers, flat borderless `text-sm`
  muted shortcuts, no animation.
- **Tooltips** (`tooltip.tsx`, `kbd.tsx`): in the classic look the inverted chip with its arrow, open at once (300 ms on
  a status of a row, as a hover popover) and zoomed in. In the IDE look the IntelliJ native tooltip surface:
  `rounded-3xl` (8 px), `border-button-border`, `bg-popover` with `text-popover-foreground`, `shadow-menu`, `px-3 py-2`
  padding, `text-sm leading-snug` left-aligned text, and no arrow; keycaps (`Kbd`) inside it use the standard muted
  keycap styling on the popover surface. In the IDE look tooltips and hover-opened popovers wait 500 ms before opening
  (matching IntelliJ Platform `ide.tooltip.initialReshowDelay`) with `timeout = 0` so moving between triggers never skips
  the delay, and open and close instantly with no animation.
- **Motion**: in the classic look menus, tooltips, popovers, selects, comboboxes and dialogs zoom and fade, the
  accordion slides, expanded rows, collapsible cards, the rows of a list of pull requests and the Landed and Your Turn
  islands fade or slide in (`src/lib/popup-motion.ts`); in the IDE look all of them open and close without animation.
  Under `prefers-reduced-motion` any enter and exit animations and transitions are off (`[class*="animate-in"]`,
  `[class*="animate-out"]`, `transition-duration: 0s`). The progress indicators (`animate-spin`, `animate-carousel`,
  `animate-robot-ring` of a running Patronus robot, `animate-pulse`) keep running.
- **Live counters are `tabular-nums`** ("Pushing 45%", the fetch percent, "syncing 3/10", download bytes, "3 / 12", the
  time of a running robot "18m · ~22m"), so
  the text does not jitter while it counts. A hash inside a sentence is in the monospace font (`InlineCode plain`).
- **Icons, one per concept** (lucide):
  - `UserCheckIcon` is a review the user is asked for (the Your Turn card, its Activity entry, the Review item);
  - `CopyIcon` copies, `SettingsIcon` opens Settings (the menu item, ☰, the toolbar, "Notification Settings…", the
    hints that open a page), `ExternalLinkIcon` opens the browser, `AppWindowIcon` opens a Branch Deck window;
  - `CircleXIcon` is an error, `TriangleAlertIcon` a warning or a conflict, in the colour of its tone;
  - `GitMergeIcon` means merged and nothing else; a commit (the merge base, the merged-by line) is
    `GitCommitHorizontalIcon`;
  - message and title icons are `size-4`, the help icon `size-3.5`.
- **A `Tooltip` is not hoverable** (`disableHoverablePopup` in `src/components/ui/tooltip.tsx`): it closes when the
  pointer leaves its trigger and lets clicks through, as IntelliJ tooltips do. In the dense rows the tooltip of a
  button can open over the form of the row above; a hoverable one stayed open there and swallowed the click.
- **An icon-only button has a `Tooltip`** and an `aria-label`; a label repeated on every row names its object
  ("Expand feature-auth"). Text is a `Tooltip`, rich content a `Popover`; never a native `title`.
- **Hover descriptions**: a popover that describes on hover a trigger with a click action of its own (a push button
  and the push of an island header, a status chip that opens its pull request or robot, a landing node, the AI toggle)
  is a `HoverDescription` (`src/components/shared/HoverDescription.tsx`): the click does the action and neither pins
  nor closes the description, which follows the pointer and shows what the click changed (the progress of the push,
  then why its button is disabled; the new state of the toggle). Base UI takes a press on the trigger of a
  hover-opened popover as a toggle: within 500 ms of the open it pinned it, so it stayed after the pointer left; later
  it closed it, and the pointer that stayed on the button opened it no more. A click opens a popover only where that
  is the action: the question before a push that drops remote commits (opened by the click itself), a help icon, a
  time, a chip without an item. A `Tooltip` closes on the click (`closeOnClick` of Base UI) and
  opens again when the pointer comes back: the click of a button with a tooltip often opens what it would cover, a
  menu or a dialog.
- **States**:
  - empty: one muted `text-sm` line where the content would be ("No commits found"), no icon; only the empty window
    is an `Alert`;
  - loading: an inline `Spinner` (`size-4`) and "Loading …" in a muted `text-sm` line, never a centred spinner in a
    tall box;
  - copy: through `copyText` (`src/lib/clipboard.ts`); a copy button says "Copied" in place (`CopyButton`, a labelled
    button in its label: "Copy Prompt for Agent"), a menu item copies without a toast.
- **Toasts** show above an open dialog (the viewport is `z-[60]`, the dialog overlay `z-50`) and their text is
  selectable; what they say is in [UX Writing](../contributing/ux-writing.md).
- **Anything that opens on hover or click is a button**: a help icon, a hash or a time with a popover, the AI toggle.
  Base UI triggers render a `button` by default; never a `span` trigger with `nativeButton={false}`, which the keyboard
  cannot reach.
- **Focus**: `outline-none focus-visible:bd-focus` with a radius (`rounded-sm` on inline text, `rounded-lg` on a row or a
  header), `bd-focus-inset` on a row, a header and a field; the shadcn controls draw the same token (their
  `// local customisation` header says so).
- **`data-state` is Base UI's open/closed vocabulary** (set by hand where E2E reads it); the domain state of a component
  is `data-status` (`data-status="upToDate"` on Update Project, `data-status="force"` on an outgoing row).
- **One busy indicator per operation**: the control that started it shows the spinner and the progress (Update
  "Updating 42%" with its bar for all its steps, the spinner and "45%" on the Safe Push of the slot, as on the compact push, the island header's push of
  its stack, also of its stack branch alone, "Pushing the whole stack 45%"), the header Sync every sync, also the one an applied update waits for as its last step; the other controls of it are disabled without one, and no text beside them repeats it ("Syncing…" next to
  the spinning Sync). An action started from a menu, a key or a toast has no control left: the "⋯" of its object's row
  shows the spinner, its hover the busy state ("Unstacking tool-events…"); a button that started one and stays shows it
  in place of its icon, with the busy state as its label (`MenuItemButton surface`). A row the operation works on shows its own part (the branch a stack push pushes now, a branch
  the sync rebuilds), never the whole of it again.
- **`Spinner` has no fixed size**: inside a `Button` it is `data-icon="inline-start"` and the button sizes it, like any
  icon; a standalone spinner passes `size-4` (`size-3` in `text-xs`). Never `LoaderCircleIcon animate-spin`.
- **Type hierarchy**: weight marks titles and names, never content, so the names stand out in a long list:
  - `font-semibold`: a card title (`SectionCardHeader`, the Landed header);
  - `font-medium`: a name, the identity of a row (the branch name in `BranchNameCell`, an issue key, a landed
    branch), the name of a file above its diff, and a commit subject only where it is a title (the commit preview
    header, the commit card, a commit as a heading: every `CommitHeader` but a row's);
  - regular `text-foreground`: content, the commit subject of every list (`CommitSubject` in `CommitHeader`), as the
    IntelliJ Git log shows subjects;
  - `text-xs text-muted-foreground`: meta (the commit meta line, the subject next to a branch name, column headers).
- **Two text colours**: `text-foreground` for text (a commit body too) and `text-muted-foreground` for what is secondary
  (meta, directories, hashes, section labels of a panel); no opacity steps between them (`text-foreground/85`). A label
  inside a message is the author's words: `font-semibold` in the text colour, in a commit body as in the story of a
  review. Islands has one secondary grey (`text-secondary`, #73767C); ours is its `text-muted` (#5F6269 light, #9FA2A8
  dark), which keeps a 12px line readable on the dark card.
- **One look per role** in the commit and review windows (the previews, the reviews of a commit, a branch and a pull
  request, the conflict windows, the uncommitted changes):
  - a changed file is a `FilePathLabel`: the status letter, the name in the colour of its status, "← old" of a rename,
    then the directory muted in the same size right after the name, as IntelliJ lists a change: the name whole while
    the directory gives way, cut at its start down to its last folder, and below that out of sight on a line of its
    own, never drawn under the name or cut to its last letters; the header of a file above its diff adds
    `font-semibold`, a tree row shows the directory whole or not at all and puts the letter in the slot of a folder
    icon;
  - the status colours are the VCS colours of IntelliJ: added `success`, deleted muted and struck through, the rest
    `primary`, the one use of `primary` that is neither an action nor a selection; a file says its status once (no badge
    beside the letter);
  - a commit as the heading of what follows it is a `CommitCard` with its `heading` header (above); a state with a commit in it ("“X” does not
    apply cleanly onto master", `ConflictCommitContext`) is a title of a state, `text-sm font-medium` as an
    `AlertTitle`;
  - the head of a section inside an island ("Files 4", "Commits 4", a branch of a stack in the commit column) is a
    `SectionLabel`, muted `text-xs font-medium` with its count, as `PopoverSectionTitle`;
  - line counts are coloured (`text-success`, `text-destructive`) for one file wherever it is listed and for a commit
    or a pull request where it is the heading (every `CommitHeader` but a row's: the preview headers, the commit card, a commit as a heading; the chips of a pull request); a
    row of a list and a sum (a directory, a section) keeps them muted;
  - the time of a commit is absolute: the meta line says it with the committer time on hover (`TimeWithPopover`), a
    one-line list (the commits of a pull request) says it short (`formatCompactTimestamp`: "Today
    2:32 PM", "Yesterday", "Oct 3"); only the age of an event is relative ("waiting 2 days", "landed 2 hours ago");
  - a hash is `font-mono` and muted, in a window title too (`WindowTitle` part `{ text, mono: true }`); in a narrow
    list where the subject needs the width (the commits of the review sidebar) it shows on hover only, as the heading
    of the shown commit has it;
  - every sub-window title is a `WindowTitle` in `text-sm`, the last part in the foreground ("Your Turn › 2 of 5").
- **Spacing**:
  - islands are 8px apart and 8px from the window edges, as the 6px Islands gap on the spacing scale: `gap-2` in
    `BranchCreator` and `WindowPage`, a full-width `Container` with `px-2` (`pb-2` under the toolbar of the main
    window), `px-2 pb-2` under the row of a sub-window;
  - islands take the full window width, as IntelliJ tool windows do; the one block beside them is a side panel.
- **A side panel** (Activity, [Activity](../../openspec/specs/repository/activity/spec.md#side-panel)) is an island of its own
  to the right of the islands, under the toolbar, which stays the full width: a `Card` with a 40px header (the title,
  its actions, Close), 8px from the islands, the window edge and the bottom. The 8px gap is its divider
  (`ResizableHandle`, transparent), dragged to a width that is kept (`useDefaultLayout`, as the sidebar of a review).
  It opens only where the islands keep their minimum beside it (`MIN_ISLANDS_WIDTH`, 768 CSS px, plus the panel's own
  320 px); without the room, what would open it opens its window instead, never a squeezed table.

- **The views of the main window** ([Main Views](../../openspec/specs/repository/main-views/spec.md)): the switcher after the
  repository in the toolbar, the stock `ToggleGroup`, the shown view pressed; each view its own scroller of islands
  under the toolbar, both kept mounted.
- **Charts** (Landing, [Main Views](../../openspec/specs/repository/main-views/spec.md#user-experience)): shadcn Charts on
  Recharts (`src/components/ui/chart.tsx`, lazy), the series in the chart palette `--chart-1…4` (dataviz reference
  slots and a neutral for an end without an outcome, validated for colour-blind separation on both cards; never the
  status tokens for a series), one colour per entity across the charts (the user in the ink of the text, never in the
  hue of another entity; everyone else as context in `--chart-context`, a lighter step of the blue), the week of now
  muted and named "This week", bars ≤ 24px with a 2px card gap and a 4px rounded data end, hairline solid grid, one
  key component (`ChartKey`, left-aligned, from two series), values in the text tokens, a table twin per chart, the
  ranked lists of the failures in one form (`RankedList`). The islands are as tall as their content: the figures on
  the full width in a subgrid of five rows, the charts in two columns. A figure's comparison is the one place for a
  status colour, with its arrow and words.

### Branch columns

The branch table and every stack island are cards of their own, each a `<table>`, read under the one row of column
heads of the table. So their columns must stand at the same place in every card, and the island header's actions over
the rows' actions. A column is as wide as its widest content in any card; no cell holds a place for content that no row
shows.

- **Tracks**: each kind of item in a column is a track: `commits`; inside Status `state` (the robot or the status
  text), `pr`, `landed`; inside Actions `push`, `step`, `more` (`BRANCH_TRACKS`, `src/lib/branch-columns.ts`). Each item
  is a `ColumnTrack`: an outer box at least `--bd-track-<kind>` wide, its content measured at its natural width.
- **One measurement**: `ColumnRegistry` (one per view, `BranchColumnsRoot` around the table and its islands) observes
  the content of every item with one `ResizeObserver` and writes the widest per track as `--bd-track-<kind>` on the
  root. The observer reports a frame's sizes before it paints, so the columns are in place in every painted frame; a
  check of the alignment polls. A collapse that removes rows writes once (a microtask). WebKit renders a commit of
  React that waited in a microtask after the observer's callback in the same rendering update: an item that commit
  resizes would be an observation that update skips, a ResizeObserver loop, so the observer is made by `observeSize`
  (src/lib/observe-size.ts): on a change in the delivery of a report the items no deeper than the elements the update
  reported last leave it at once and are observed anew at the next task or frame, their widths in a report a frame
  later.
- **Empty is free**: a track that no row of any card fills is 0 wide, and so is its gutter (`--bd-gap-<kind>`, 8px
  while the track has content): a view without Patronus has no step column, a pushed view no push column.
- **Caps**: `state` and `step` are at most 10rem, `landed` 12rem; their text truncates, the hover says it. The state a
  step waits in ("Lands after stills-codec", `data-step-wait`) is at most 16rem: it stands for the step, whose slot is
  empty then, and a truncated "Lands after stills-co…" told nothing. The labels of
  the steps fit (`openspec/specs/branch/next-step/spec.md`); the cap is a backstop. A step with actions beside its slot (`data-beside-slot`:
  Open in Patronus and Forget This Start of a start whose answer was lost, Cancel of a start before its robot starts) is as
  wide as they are, as buttons don't truncate: capped, they lay over the "⋯" of the row, which took their clicks. They
  come before the button: the track stands at the end of the row, so after it they moved the button about 100 px from
  under the pointer that pressed it, and Cancel came there (`fixedEdge` of `SafePushButton`).
- **Late facts move no column**: the answers of the remote come after the first rows (the pull request chips, the
  steps, the robots), so until they are in ([Facts without an answer](../../openspec/specs/branch/next-step/spec.md#facts-without-an-answer))
  each track is at least as wide as once they were in the last time (the floors of `ColumnRegistry.setLayout`, the
  `tracks` of `settledLayout` in the repository state, `useSettledLayout`): a start or a switch back stands where the settled view
  of the last time stood, and the answers fill the places they had. The widths are kept as laid out, fractions too: a
  floor rounded up stands a fraction wider than the content it holds the place of, and a track rounded up moves its
  neighbours by that fraction a frame after the content, when the report of the observer comes. The floors go in the
  commit that renders the settling answer, the items read as laid out then (`setLayout(null, …)`), not as the observer
  last reported them, so their drop moves nothing for a frame either. Once they are in, the floors go: the view follows
  its content (a track that has less to show than the last time narrows then, once) and keeps its widths for the next
  start. A repository's first start has no floors; within a window a repository settles once, so a late fact after it
  (a new branch waiting for its readiness) moves only what it changes. Your Turn above the table holds its height the
  same way ([Review Requests](../../openspec/specs/repository/review-requests/spec.md#card)), the second header line of a stack
  island its line (`stackLines` of `settledLayout`, [Stack Island](../../openspec/specs/branch/stack-island/spec.md)), the
  sections of the branch preview a muted line (`PendingSection`) and its footer push, like the push of the review
  window's title bar, its place, disabled with why ([Branch Preview](../../openspec/specs/branch/branch-preview/spec.md)), and the
  unassigned commits card renders with the rows (no lazy chunk: one came seconds later under load and moved the table).
- **A running sync moves no column**: while a sync runs a track only widens (`held` of `ColumnRegistry.setLayout`,
  from `isSyncing`), as the texts of a run ("syncing 3/7…" to "created") change the widths of the items, and each
  width the root writes restyles every element of the view, as its variables are inherited. The view follows its
  content once, as the sync ends, the items read as laid out in that commit: the commit of the end of a run brings the
  steps of its rows too, so the narrowing of the run and the widening of the steps are one write. Before the
  observer's first report the registry writes nothing: a track without its variable is as wide as 0px, and a write of
  the zeros was one more restyle of every row. In Chromium the first sync of `pnpm perf:table` (141 rows, about 6,700
  elements) restyled the whole view six times, 12–17 ms each on an M5 Max: the rows as they mounted, the zeros, the
  widths measured, the state narrowing as the last rows of the run ended ("syncing 0/1…" to "created"), the steps of
  the end of the run and the robots; it restyles it four times now, as often as the tree of s0a did, whose rows
  mounted once at the end of the sync ([Rendering Performance](rendering-performance.md#the-main-thread-of-a-sync)).
- **A read is confirmed**: the observer compares an item with the size it reported last, never with a width the registry
  read from the layout itself as the floors went or the hold ended. An item read other than reported is observed anew,
  and the root of the view too: the next report of the root comes with the report of every item of that rendering update
  (an observed item is compared with 0), so an item that the observer doesn't report with it is 0 wide (`unconfirmed` of
  `ColumnRegistry`). Without it a step that said "Checking…" in the commit of the end of the first sync, and nothing
  again before the observer looked (a commit between the frame callbacks and the reports of a rendering update, traced
  frame by frame), was never reported: the step track kept the 100px of "Checking…" while no row showed a step, and at
  768px no subject had its 6rem (9 of 20 runs of `column-widths.spec.ts` in Chromium under a load of 70 on the Mac
  Studio, 2026-10-30; none in WebKit, which times its frames otherwise). `data-wide` comes from the reports of the root
  alone, so it is right in the first frame and after each report.
- **Live values hold their own width**: a running robot is at least `13ch` and never under the cap of its track
  (`data-live-width`: "1h 57m · usually ~1h 39m" painted over the pull request chip under `max-w-40`), the compact push `min-w-16` (`⟳ 100%`),
  Push with Children of a row the widest it gets while it pushes (`⟳ 100% with children`, invisible in its cell),
  the Safe Push of a slot its width at rest while its start runs, so
  a tick of a time or a percent changes no column. A label that changes in place is `WidestLabel`
  (`src/components/shared/`), which holds the width of the widest it shows: "Copied" of every Copy button (Copy Pull
  Request Link of the pull request popover, Copy Prompt, Copy Prompt for Agent) and the percent of Update. A narrower
  "Copied" let the actions of the pull request popover fit on one line, the popover shrank from under the pointer that
  clicked and its hover closed it, and moved the footers of the dialogs. A minimum lives on the element that changes, never in the column:
  a column minimum costs its width where nothing shows (the 328px Actions column of October 2026 was two of them).
- **Labels**: the label of a group's column (Status, Actions) is the minimum of the group's items in every row
  (`ColumnLabel`, `--bd-group-<group>`), so a narrow group doesn't widen the table's column alone; Commits labels its
  track itself. The items stand at the end of the group, as the row does, so an item that comes or goes moves only what
  stands before it: at its start, "⋯" stood 19.4 px before the end of the row while no row of the view showed a push
  or a step (the head "Actions" wider than "⋯"), and moved there as the last push of the view ended, under the pointer
  that pressed it.
- **Per card**: the lane column of the stack graph stays the card's own (`--bd-lane-count`); the archived table keeps
  its own columns (Status and Integrated mean other things) and only its "⋯" lines up, 16px from the edge.
- **Room, not a container query**: what a row shows only where the view has the room (the words "with children" of
  Push with Children, from 56rem) reads `data-wide` of the root (`group-data-wide/branch-view:inline`), which
  `ColumnRegistry` sets from the same `ResizeObserver`: the content box of the root against 56 times the font size of
  the root element (`WIDE_REM`, both in CSS px at any page zoom), changed only when the width crosses it, so a resize
  on either side restyles nothing. A query container restyled the rows at every width: with `@container/branch-view`
  on the root (2026-10-26 to s15-1) a layout of the view after its width changed (`relayoutMs` of
  `pnpm perf:table --project=webkit`, 141 rows) took 110.91 ms in WebKit against 6.68 ms in the tree of s0a, and on
  the Studio in turns 111.5 and 125.6 ms against 6.25 and 7.59 ms with the flag (a load of 9 to 13); Chromium paid
  nothing (0.71 ms). A text of a row laid out faster inside that container (0.37–0.40 ms against 2.63–2.84 without
  it, 2.39 in the tree of s0a): its containment, which the root keeps without the query (**Contained**). The container
  of a cell stays one (the subject of `branch-summary-slot`, dropped without room): its query restyles that cell
  alone, and the tree of s0a had it too.
- **Contained**: the root contains its layout and its inline size (`contain-inline-size contain-layout`, the
  containment of a query container without its query), as the width of the view comes from the window and never
  from its rows. A text of a row that changes its width then lays out the view and stops there; without it the change
  went up through every box of the window to its root, the four of the panel group around `main` (the Activity side
  panel, `ResizablePanelGroup`, from 2026-10-22) among them, and the layout that followed laid the islands out again
  too. In WebKit (`pnpm perf:table --project=webkit`, 141 rows, the Mac Studio, two tours in turns with the tree of
  s0a, the second under another run's load) a wider text takes 1.40 and 1.74 ms against 2.53 and 2.89, a text of the
  same width 1.23 and 1.50 against 1.82 and 2.20, a relayout of the view 4.67 and 5.38 against 6.72 and 7.21;
  Chromium the same as before (0.18 ms a text). The view lays out as it did: every table, row and track has the same
  box with and without the containment at 768, 900, 1100 and 1516 px in both engines (the tables give up a subject
  before they outgrow the view).
- **Why measured, not CSS subgrid**: one grid with every card, table and row a subgrid lines the columns up without
  code, but its track sizing reruns over every item of every card on any change. At 141 rows (`pnpm perf:table`,
  `tests/perf/branch-table.perf.ts`, the `branch_table_large` template) a text change cost 8.5–12.7 ms in WebKit, the
  engine of the app on macOS, against ~1 ms for the tables, and a resize 15 ms against 3.8. The tables with measured
  tracks cost what the tables did: 0.9 ms for a tick, 4 ms for a text that changes its width, plus one relayout when it
  changes the widest item of a track.

### Verification

Every visual change gets before and after screenshots in light and dark:

- build `dist/` and start `test-server`;
- write a throwaway Playwright spec with `deviceScaleFactor: 2`, `colorScheme` set to both, and the fixtures
  `setupRepo("archived_branches" | "unassigned" | "conflict_branches")`;
- check that nothing vanishes on the canvas and that nested panels stay less round than the islands.

A change the README images show (the main window, the review window) regenerates them: `pnpm screenshots:readme`
(`tests/screenshots/readme.shot.ts`, WebKit at 2x) rewrites `docs/screenshots/`.

Class changes also change the HTML snapshots. Run `pnpm e2e-up`, then review that the snapshot diff only touches classes.

## Alternatives Considered

- **Copy IntelliJ values per component** (4px buttons, 10px cards):
  - Why not: it means per-component overrides in `src/components/ui/*`, which are lost on every `--overwrite`, and the
    proportions drift apart over time.
- **Switch to the Nova style** (`base-nova`, like the JetBrains genui renderer):
  - Why not: Rhea was chosen for its compact density and Inter, and the radius token alone reaches the target.
- **shadcn preset radius "small"** (~0.45rem):
  - Why not: it still gives 19px cards and 13px controls, far rounder than Islands.
- **Stock `zinc` base colour** (`baseColor: zinc`):
  - Why not: warmer than the IntelliJ greys (hue 286 instead of 265), and hand-written tokens cost nothing more.
- **Keep the green accent and use it less**:
  - Why not: green stays the hue of `success`, and white on it stays below AA.
- **A choice of accent palettes** (the former "Theme…" dialog, inherited from Nuxt UI: the IntelliJ blue and the
  Tailwind palettes):
  - Why not: the contrast of the tokens is checked for one accent, as Islands has one; a picked palette could fall
    below AA or take the hue of a status colour (green `success`, violet `info`).

## References

- Tokens and scale: `src/index.css` (`--radius`, the `@theme inline` radius multipliers, the palette, `body` in the base
  layer).
- Islands containers:
  - `src/components/ui/card.tsx`;
  - `src/components/shared/CollapsibleCard.tsx`;
  - `src/components/shared/NestedPanel.tsx`;
  - `src/components/shared/Callout.tsx`, `src/components/shared/HelpPopover.tsx`, `src/components/shared/InlineCode.tsx`,
    `src/components/shared/PreviewDialogFrame.tsx`;
  - `src/components/repository/ConfigurationHeader.tsx`;
  - `src/components/branch/BranchCreator.tsx`.
- IntelliJ Islands theme: `community/platform/platform-resources/src/themes/islands/ManyIslandsLight.theme.json` and
  `ManyIslandsDark.theme.json` in the IntelliJ monorepo (`Island.arc`, `Button.arc`, `Component.arc`, `Banner.arc`,
  `main-window-bg`, `tool-window-bg`, the `gray-*` and `blue-*` palette).
- JetBrains genui, the IntelliJ theme mapped to shadcn tokens:
  `plugins/editor/frontend/genui/jcef/web-bundle/src/host/style-variables.ts` and `src/catalog/styles/catalog.css`.
- Related docs: [e2e-testing.md](e2e-testing.md) for the snapshot workflow.
