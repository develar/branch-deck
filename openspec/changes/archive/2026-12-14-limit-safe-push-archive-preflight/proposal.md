## Why

Safe Push waits for a full archive check before it can prepare a start.
Thousands of unrelated archives can block a start that needs none of them.

## What changes

Limit the Safe Push sync to archives named by stack, parked, or landing metadata.
Keep numeric archive versions and the checks of declared needs.
Keep the full archive check for explicit Sync and the app.

## Capabilities

- `cli/agent-cli`: prepare Safe Push without checking unrelated archives.

## Impact

The change affects the sync options and the Safe Push caller.
