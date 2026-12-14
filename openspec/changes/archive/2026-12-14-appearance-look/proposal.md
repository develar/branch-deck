# Proposal

## Why

1.47.0 replaced the look of every window with the compact look of IntelliJ, and kept nothing of the roomy look before
it. In the app it reads too dense; in a view of the IDE it is right. The windows need both looks, and a choice.

## What Changes

- Settings → Appearance → Look: Default · Classic · IDE (`appSettings.look`, Default by default), in every window at
  once, by `data-look` of the root (`useTheme`).
- A view of the IDE always shows the IDE look, whatever the setting: `startAirPage` reports the host before the main
  of the page (`setLookHost`), `shownLook` resolves the setting.
- The `ide:` variant of `src/index.css`, for the structural swaps of the later steps.
- Default stays the IDE look in the app until the classic look is complete; Classic shows the same look until then.

Capabilities: `repository/settings`, `repository/ide-embedding`.
