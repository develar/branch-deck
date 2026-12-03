# Proposal

## Why

The "N fixups" badge of a row, "Squash N Fixups…" of the unassigned card and the item of the branch menu went away after
a reload of a warm window (F5, a dev reload, a restart of the content process of WebKit), and never came for a range
whose fixups were all `(b) fixup! X`, as `brd` and the agents write them. The page read the plan itself
(`get_autosquash_plan`, several git processes) on a guess that a run had ended, which a reload catching up from the same
seed is not, and only when its own marker rule, which read only leading markers, found a fixup. The popover read the
plan once more, and Rust offered Squash Fixups for every branch while the page decided its presence.

## What Changes

- The sync plans the fixups of the commits it walked (`plan_autosquash` of the commits by reference, no git process,
  nothing without a marker, `first_marker` before or after the prefix) and sends `SyncEvent::Fixups` right after the
  grouping. The plan is a section of the table (`TableSections.fixups`): the patches, the catch-up of a reload and the
  frame of the warm start carry it; a failed sync restores it with the table.
- Rust offers Squash Fixups only of a branch a fixup of the plan folds into (`Row.has_fixups`).
- The badge, the button of the unassigned card, the branch menu, "Squash into “X”", the tooltip of the marker and the
  confirmation read that one plan; the command `get_autosquash_plan`, the page's read and the popover's read are gone.
- The marker of a prefixed fixup is apart from its subject (`SubjectParts.autosquash`), as of `fixup! (b) X`.

Capabilities: `commit/fixups`.
