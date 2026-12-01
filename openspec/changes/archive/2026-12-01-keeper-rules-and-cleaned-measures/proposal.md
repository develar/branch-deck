# Proposal

## Why

`brd-host disk studio` showed 178.5 GiB in the four accio slots on 2026-12-01 while three of them were empty: the keeper had cleaned them, and the report kept the measures of 5 days before as the walk budget ended before it reached them. The line of a relief of the host slots said what it freed, not which rule took each slot, so a cleaned warm slot could not be told from a cold one.

## What Changes

- A host slot that the keeper cleaned after its saved measure (`HostSlot::cleaned_at`) is walked in full before every other walk of the report (`SlotWalk::Cleaned`), whatever the history says.
- The line of the relief of every pool names each slot with the rule that took it (`ReliefRule`): the coldest idle slot, or a pinned one below half of the minimum.

Capabilities: `cli/lease`.
