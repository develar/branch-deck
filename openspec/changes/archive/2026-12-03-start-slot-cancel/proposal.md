## Why

A Safe Push started while the row's step is no start ("Create Pull Request…" of a Safe Push without review, "Request
Review…", a root's own start) showed nothing of it in the slot: no "Checking…", no "Pushing 45%", and no way to stop
it but Stop Waiting while it waited for the repository lock. The engine checked a stop only at some effects, so a stop
during the checks still canceled the robot the start replaced.

## What Changes

- The slot of a row or of an island header shows a start of its subjects that runs whatever its step (one rule,
  `SlotAction`).
- Cancel comes beside the start until its robot starts, while it waits, checks or pushes (`start_actions` offers
  `cancel-start`); it replaces the start's Stop Waiting.
- The engine checks a stop before every effect until the robot starts: a stop during the checks makes no effect.
- The toast of a canceled start says what was done before it: the robot it replaced, the push.
