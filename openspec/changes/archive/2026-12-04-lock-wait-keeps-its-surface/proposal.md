# Proposal

## Why

The stop of the wait of a squash of the fixups (`repository-lock.spec.ts`) failed in 3 of 6 full local `pnpm e2e` runs
of 2026-12-04: after Stop Waiting the Squash of the popover was not there, or the focus came to the page after it had
come to Squash. Stop Waiting gave the focus back to Squash, but `withRowProgress` closed the popover after every run
that squashed nothing, a stopped wait too: the test passed only while its assertions came before the exit animation of
the popover ended, and the focus went to its trigger after that. With the assertion after that exit the test fails 6 of
6 times. The confirmation of an unapply closed the same way: the next press needed a new open, against the requirement
that the focus goes back to the button that waited for the next press.

## What Changes

- A rewrite whose wait for the repository lock the user stopped tells its surface (`RewriteRunSpec.onStopped`, after the
  info toast); `withRowProgress` gives its action a `stopped` to call, and keeps the form then: nothing changed.
- The popover of the squash of the fixups stays after a stopped wait, with the plan of the table again and Squash
  focused; the confirmation of an unapply comes again from its progress row, Unapply Branch focused. A failure closes
  both as before.
- The tests of a wait beside its button assert the focus once the exit of their surface would have ended; the squash of
  the fixups squashes on the next press, and a new test stops the wait of an unapply and unapplies on the next press.

Capabilities: `branch/move-commits`, `commit/fixups`, `branch/unapply`.
