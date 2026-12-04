# Proposal

## Why

The test of the stack island at line 439 (`stack-island.spec.ts`) failed once under load: S on the island header,
pressed about 130 ms after the refusal of the start before it, opened no popover within 5 s. A start pressed while the
view shows a start of the row that runs is dropped by the page (`requestSafePush`: "a second ask has nothing to add"),
and the answer of an operation could reach the page before the patch that took it out of the view: the guard queued its
end at the actor of the session and answered without waiting for it, so a window that heard the refusal could still
show the start running.

## What Changes

- `RunningGuard::finish` answers once the session sent the patch of the end of the operation (the version its
  `Applied` answers), so the answer of every intent comes after the view that no longer shows it.

Capabilities: `branch/patronus`.
